//! Recognises a Minecraft server that already exists somewhere on this PC,
//! so it can be added to Sylvite without making a new one.

use std::path::{Path, PathBuf};

use anyhow::bail;
use serde::Serialize;

use super::software::ServerSoftware;

/// What Sylvite could tell about an existing server folder. Anything it
/// couldn't tell is left for the person to pick in the setup.
#[derive(Serialize, Clone, Debug, Default)]
pub struct DetectedServer {
    pub folder: PathBuf,
    pub name: String,
    pub software: Option<ServerSoftware>,
    pub game_version: Option<String>,
    pub port: Option<u16>,
}

pub fn detect(folder: &Path) -> anyhow::Result<DetectedServer> {
    if !folder.is_dir() {
        bail!("That folder doesn't exist");
    }
    let files: Vec<String> = std::fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
        .collect();
    let has = |name: &str| files.iter().any(|f| f == name);
    let jar = |prefix: &str| {
        files
            .iter()
            .find(|f| f.starts_with(prefix) && f.ends_with(".jar"))
            .cloned()
    };
    let looks_like_server = has("server.properties")
        || has("eula.txt")
        || has("pumpkin.toml")
        || has("velocity.toml")
        || files.iter().any(|f| f.ends_with(".jar"));
    if !looks_like_server {
        bail!(
            "This folder doesn't look like a Minecraft server. Pick the folder with server.properties in it"
        );
    }

    let libraries = folder.join("libraries").join("net");
    let (software, mut version) = if has("pumpkin.toml")
        || files.iter().any(|f| f.starts_with("pumpkin"))
    {
        (Some(ServerSoftware::Pumpkin), None)
    } else if has("velocity.toml") {
        (Some(ServerSoftware::Velocity), None)
    } else if libraries.join("neoforged").is_dir() {
        (Some(ServerSoftware::NeoForge), None)
    } else if libraries.join("minecraftforge").join("forge").is_dir() {
        let version =
            first_dir(&libraries.join("minecraftforge").join("forge"))
                .and_then(|v| v.split('-').next().map(str::to_string));
        (Some(ServerSoftware::Forge), version)
    } else if let Some(name) = jar("fabric-server") {
        (
            Some(ServerSoftware::Fabric),
            between(&name, "mc.", "-loader"),
        )
    } else if has(".fabric") {
        (Some(ServerSoftware::Fabric), None)
    } else if has(".quilt") || jar("quilt-server").is_some() {
        (Some(ServerSoftware::Quilt), None)
    } else if has("purpur.yml") || jar("purpur").is_some() {
        (
            Some(ServerSoftware::Purpur),
            jar("purpur").and_then(|j| version_in(&j)),
        )
    } else if jar("folia").is_some() {
        (
            Some(ServerSoftware::Folia),
            jar("folia").and_then(|j| version_in(&j)),
        )
    } else if has("leaves.yml") || jar("leaves").is_some() {
        (
            Some(ServerSoftware::Leaves),
            jar("leaves").and_then(|j| version_in(&j)),
        )
    } else if jar("paper").is_some()
        || folder.join("config").join("paper-global.yml").is_file()
    {
        (
            Some(ServerSoftware::Paper),
            jar("paper").and_then(|j| version_in(&j)),
        )
    } else if let Some(name) = jar("spongevanilla") {
        (Some(ServerSoftware::SpongeVanilla), version_in(&name))
    } else if let Some(name) = jar("minecraft_server") {
        (Some(ServerSoftware::Vanilla), version_in(&name))
    } else if has("server.jar") {
        (Some(ServerSoftware::Vanilla), None)
    } else {
        (None, None)
    };

    if version.is_none() {
        version = first_dir(&libraries.join("minecraft").join("server"))
            .and_then(|v| v.split('-').next().map(str::to_string))
            .or_else(|| first_dir(&folder.join("versions")));
    }

    let port = std::fs::read_to_string(folder.join("server.properties"))
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.trim()
                    .strip_prefix("server-port=")
                    .and_then(|port| port.trim().parse().ok())
            })
        });

    Ok(DetectedServer {
        folder: folder.to_path_buf(),
        name: folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Server".into()),
        software,
        game_version: version
            .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())),
        port,
    })
}

/// The newest-looking folder name in `dir`, if there is any.
fn first_dir(dir: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names.pop()
}

fn between(text: &str, start: &str, end: &str) -> Option<String> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(rest[..rest.find(end)?].to_string())
}

/// A Minecraft version like `1.21.4` or `26.1` inside a file name: the first
/// run of numbers joined by dots, with at least one dot.
fn version_in(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        if bytes[start].is_ascii_digit()
            && (start == 0 || !bytes[start - 1].is_ascii_alphanumeric())
        {
            let mut end = start;
            let mut parts = 1;
            while end < bytes.len() {
                if bytes[end].is_ascii_digit() {
                    end += 1;
                } else if bytes[end] == b'.'
                    && bytes.get(end + 1).is_some_and(u8::is_ascii_digit)
                    && parts < 3
                {
                    parts += 1;
                    end += 1;
                } else {
                    break;
                }
            }
            if parts >= 2 {
                return Some(name[start..end].to_string());
            }
            start = end;
        }
        start += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_versions_in_jar_names() {
        assert_eq!(
            version_in("paper-1.21.4-232.jar").as_deref(),
            Some("1.21.4")
        );
        assert_eq!(
            version_in("minecraft_server.1.20.1.jar").as_deref(),
            Some("1.20.1")
        );
        assert_eq!(version_in("paper-26.1-5.jar").as_deref(), Some("26.1"));
        assert_eq!(
            between(
                "fabric-server-mc.1.21.1-loader.0.16.9-launcher.1.0.1.jar",
                "mc.",
                "-loader"
            )
            .as_deref(),
            Some("1.21.1")
        );
    }
}
