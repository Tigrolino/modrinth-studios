//! Modrinth Studios addition: reading and editing `server.properties` and
//! `eula.txt` without losing the lines Sylvite doesn't know about.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Reads `server.properties` into a map. A missing file is an empty map.
pub async fn read(dir: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let text =
        match tokio::fs::read_to_string(dir.join("server.properties")).await {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
    Ok(parse(&text))
}

/// Sets the given keys in `server.properties`, keeping every other line,
/// comment and the order as they were. New keys go at the end.
pub async fn write(
    dir: &Path,
    changes: &BTreeMap<String, String>,
) -> anyhow::Result<()> {
    let path = dir.join("server.properties");
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    tokio::fs::write(&path, merge(&text, changes)).await?;
    Ok(())
}

/// Writes `eula.txt` with `eula=true`. Only call this after the owner
/// accepted Mojang's EULA in the setup screen.
pub async fn accept_eula(dir: &Path) -> anyhow::Result<()> {
    tokio::fs::write(
        dir.join("eula.txt"),
        "# Accepted in Sylvite's server setup (https://aka.ms/MinecraftEULA)\neula=true\n",
    )
    .await?;
    Ok(())
}

/// Sets the Java Edition port and Bedrock port (off when `None`) in
/// Pumpkin's `pumpkin.toml`, keeping its other settings. Pumpkin fills in
/// anything missing when it starts.
pub async fn set_pumpkin_port(
    dir: &Path,
    port: u16,
    bedrock_port: Option<u16>,
) -> anyhow::Result<()> {
    let path = dir.join("pumpkin.toml");
    let mut table: toml::Table = match tokio::fs::read_to_string(&path).await {
        Ok(text) => toml::from_str(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            toml::Table::new()
        }
        Err(e) => return Err(e.into()),
    };
    let networking = table
        .entry("networking")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let java = networking
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("pumpkin.toml is damaged"))?
        .entry("java")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    java.as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("pumpkin.toml is damaged"))?
        .insert("address".into(), format!("0.0.0.0:{port}").into());
    let bedrock = networking
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("pumpkin.toml is damaged"))?
        .entry("bedrock")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
        .as_table_mut()
        .ok_or_else(|| anyhow::anyhow!("pumpkin.toml is damaged"))?;
    bedrock.insert("enabled".into(), bedrock_port.is_some().into());
    if let Some(bedrock_port) = bedrock_port {
        bedrock
            .entry("nethernet")
            .or_insert_with(|| toml::Value::Table(toml::Table::new()))
            .as_table_mut()
            .ok_or_else(|| anyhow::anyhow!("pumpkin.toml is damaged"))?
            .insert("address".into(), format!("0.0.0.0:{bedrock_port}").into());
    }
    tokio::fs::write(&path, toml::to_string(&table)?).await?;
    Ok(())
}

fn split_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with('!')
    {
        return None;
    }
    let (key, value) = trimmed.split_once(['=', ':'])?;
    Some((key.trim(), value.trim_start()))
}

pub fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(split_line)
        .map(|(k, v)| (k.to_string(), unescape(v)))
        .collect()
}

pub fn merge(text: &str, changes: &BTreeMap<String, String>) -> String {
    let mut remaining = changes.clone();
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.lines() {
        match split_line(line) {
            Some((key, _)) if remaining.contains_key(key) => {
                let value = remaining.remove(key).unwrap_or_default();
                let _ = writeln!(out, "{key}={}", escape(&value));
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    for (key, value) in remaining {
        let _ = writeln!(out, "{key}={}", escape(&value));
    }
    out
}

/// Java properties escape a few characters. Minecraft writes `:` and `=`
/// escaped and non-ASCII as `\uXXXX`.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '=' => out.push_str("\\="),
            ':' => out.push_str("\\:"),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
        }
    }
    out
}

fn unescape(value: &str) -> String {
    let mut units: Vec<u16> = Vec::new();
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    let flush = |units: &mut Vec<u16>, out: &mut String| {
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(units));
            units.clear();
        }
    };
    while let Some(c) = chars.next() {
        if c != '\\' {
            flush(&mut units, &mut out);
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                match u16::from_str_radix(&hex, 16) {
                    Ok(unit) => units.push(unit),
                    Err(_) => {
                        flush(&mut units, &mut out);
                        out.push_str(&hex);
                    }
                }
            }
            Some('n') => {
                flush(&mut units, &mut out);
                out.push('\n');
            }
            Some('t') => {
                flush(&mut units, &mut out);
                out.push('\t');
            }
            Some(other) => {
                flush(&mut units, &mut out);
                out.push(other);
            }
            None => {}
        }
    }
    flush(&mut units, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_unknown_lines() {
        let text = "#Minecraft server properties\nmotd=Hi\nserver-port=25565\nfoo=bar\n";
        let changes = BTreeMap::from([
            ("server-port".to_string(), "25570".to_string()),
            ("max-players".to_string(), "8".to_string()),
        ]);
        assert_eq!(
            merge(text, &changes),
            "#Minecraft server properties\nmotd=Hi\nserver-port=25570\nfoo=bar\nmax-players=8\n"
        );
    }

    #[test]
    fn round_trips_special_characters() {
        let changes =
            BTreeMap::from([("motd".to_string(), "Café: a=b".to_string())]);
        let text = merge("", &changes);
        assert_eq!(parse(&text)["motd"], "Café: a=b");
    }
}
