//! Modrinth Studios addition: install CurseForge modpack exports.
//!
//! A CurseForge export (`manifest.json` + `overrides/` in a .zip) only lists
//! its mods as CurseForge project/file numbers, and turning those into files
//! needs CurseForge's API key. Instead, each mod is looked up on Modrinth by
//! its name (from the export's `modlist.html`) and the Modrinth version made
//! for the pack's Minecraft version and loader is used. The result is written
//! as a normal .mrpack, which the regular modpack install then handles.
//!
//! Versions can differ slightly from the original pack, and mods that aren't
//! on Modrinth are reported so they can be added by hand.

use super::{HTTP, safe_file_name};
use anyhow::{Context, bail};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MODRINTH: &str = "https://api.modrinth.com/v2";

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeConversion {
    /// The .mrpack to install (a temporary file).
    pub mrpack_path: PathBuf,
    pub name: String,
    pub game_version: String,
    /// "fabric", "forge", "neoforge", "quilt" or "vanilla".
    pub loader: String,
    pub matched: Vec<MatchedMod>,
    pub missing: Vec<MissingMod>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchedMod {
    /// The name in the CurseForge pack.
    pub name: String,
    /// What it was matched to on Modrinth.
    pub title: String,
    pub slug: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MissingMod {
    pub name: String,
    /// The mod's CurseForge page, for downloading it by hand.
    pub url: String,
}

#[derive(Deserialize, Debug)]
struct Manifest {
    #[serde(rename = "manifestType")]
    manifest_type: Option<String>,
    minecraft: ManifestMinecraft,
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    #[serde(default)]
    files: Vec<ManifestFile>,
    overrides: Option<String>,
}

#[derive(Deserialize, Debug)]
struct ManifestMinecraft {
    version: String,
    #[serde(rename = "modLoaders", default)]
    mod_loaders: Vec<ManifestLoader>,
}

#[derive(Deserialize, Debug)]
struct ManifestLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize, Debug)]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
}

/// The pack's loader: (Modrinth loader name, .mrpack dependency key, version).
#[derive(Debug, Clone, PartialEq)]
struct Loader {
    name: &'static str,
    dependency: Option<&'static str>,
    version: String,
}

fn parse_loader(loaders: &[ManifestLoader]) -> crate::Result<Loader> {
    let Some(loader) = loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| loaders.first())
    else {
        return Ok(Loader {
            name: "vanilla",
            dependency: None,
            version: String::new(),
        });
    };
    let (kind, version) = loader.id.split_once('-').unwrap_or((&loader.id, ""));
    let (name, dependency) = match kind.to_ascii_lowercase().as_str() {
        "fabric" => ("fabric", "fabric-loader"),
        "quilt" => ("quilt", "quilt-loader"),
        "forge" => ("forge", "forge"),
        "neoforge" => ("neoforge", "neoforge"),
        other => {
            bail!("This modpack uses a loader Studio doesn't know ({other})")
        }
    };
    if version.is_empty() {
        bail!("The modpack doesn't say which {name} version it needs");
    }
    Ok(Loader {
        name,
        dependency: Some(dependency),
        version: version.to_string(),
    })
}

/// Project names from `modlist.html`
/// (`<a href="https://www.curseforge.com/projects/123">Name (by Author)</a>`).
fn parse_modlist(html: &str) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    let mut rest = html;
    while let Some(i) = rest.find("/projects/") {
        rest = &rest[i + "/projects/".len()..];
        let digits: String =
            rest.chars().take_while(char::is_ascii_digit).collect();
        let Ok(id) = digits.parse::<u64>() else {
            continue;
        };
        let (Some(open), Some(close)) = (rest.find('>'), rest.find("</a>"))
        else {
            continue;
        };
        if open > close {
            continue;
        }
        let text = super::strip_tags(&rest[open + 1..close]);
        let name = match text.find(" (by ") {
            Some(by) => text[..by].trim().to_string(),
            None => text.trim().to_string(),
        };
        if !name.is_empty() {
            out.entry(id).or_insert(name);
        }
    }
    out
}

/// Lowercase letters and digits only, for comparing names.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

/// A CurseForge name without the tags authors add around it:
/// "Sodium [Fabric]", "Lithium (Fabric/NeoForge)", "[EMF] Entity Model
/// Features", "Balm (Outdated Versions)", "X - Forge", "ShatterLib | OctoLib".
fn clean_name(name: &str) -> String {
    let mut out = name.trim().to_string();
    // "A | B": CurseForge titles often add a second name after a bar.
    if let Some((first, _)) = out.split_once(" | ") {
        out = first.trim().to_string();
    }
    loop {
        let before = out.clone();
        // Leading "[TAG] "
        if out.starts_with('[')
            && let Some(end) = out.find(']')
            && end + 1 < out.len()
        {
            out = out[end + 1..].trim().to_string();
        }
        // Trailing "(...)" or "[...]"
        for (open, close) in [('(', ')'), ('[', ']')] {
            if out.ends_with(close)
                && let Some(start) = out.rfind(open)
                && start > 0
            {
                out = out[..start].trim().to_string();
            }
        }
        // Trailing " - Fabric", " Forge", ...
        for tag in ["fabric", "forge", "neoforge", "quilt", "port"] {
            for pattern in [format!(" - {tag}"), format!(" {tag}")] {
                if out.to_ascii_lowercase().ends_with(&pattern) {
                    out.truncate(out.len() - pattern.len());
                }
            }
        }
        out = out
            .trim()
            .trim_end_matches(['-', ':', '|'])
            .trim()
            .to_string();
        if out == before || out.is_empty() {
            break;
        }
    }
    if out.is_empty() {
        name.trim().to_string()
    } else {
        out
    }
}

/// How well a Modrinth search hit matches a CurseForge name (0 = no match).
fn match_score(name: &str, title: &str, slug: &str) -> u8 {
    let wanted = [normalize(name), normalize(&clean_name(name))];
    let cleaned_title = normalize(&clean_name(title));
    let title = normalize(title);
    let slug = normalize(slug);
    if wanted.iter().any(|w| {
        !w.is_empty() && (*w == title || *w == cleaned_title || *w == slug)
    }) {
        return 3;
    }
    for w in &wanted {
        if w.len() < 4 || title.len() < 4 {
            continue;
        }
        let (short, long) = if w.len() < title.len() {
            (w.as_str(), title.as_str())
        } else {
            (title.as_str(), w.as_str())
        };
        if long.contains(short) && short.len() * 10 >= long.len() * 7 {
            return 1;
        }
    }
    0
}

/// Loaders a mod may be made for to work in this pack.
fn compatible_loaders(loader: &str) -> &'static [&'static str] {
    match loader {
        "quilt" => &["quilt", "fabric"],
        "fabric" => &["fabric"],
        "forge" => &["forge"],
        "neoforge" => &["neoforge"],
        _ => &[],
    }
}

struct Resolved {
    title: String,
    slug: String,
    project_id: String,
    folder: &'static str,
    file_name: String,
    url: String,
    sha1: String,
    sha512: String,
    size: u64,
}

async fn get_json(url: &url::Url) -> crate::Result<Value> {
    let mut attempt = 0u64;
    loop {
        attempt += 1;
        let res = HTTP
            .get(url.clone())
            .timeout(Duration::from_secs(30))
            .send()
            .await;
        let retry = match &res {
            Err(_) => true,
            Ok(r) => r.status().as_u16() == 429 || r.status().is_server_error(),
        };
        if retry && attempt < 4 {
            tokio::time::sleep(Duration::from_millis(1000 * attempt)).await;
            continue;
        }
        return Ok(res?.error_for_status()?.json().await?);
    }
}

/// Finds a CurseForge mod on Modrinth and the file to use for this pack.
async fn resolve(
    name: &str,
    game_version: &str,
    loader: &str,
) -> crate::Result<Option<Resolved>> {
    let mut best: Option<(u8, Value)> = None;
    let mut queries = vec![name.to_string()];
    let cleaned = clean_name(name);
    if cleaned != name && !cleaned.is_empty() {
        queries.push(cleaned);
    }
    for query in queries {
        let facets = json!([[format!("versions:{game_version}")]]).to_string();
        let url = url::Url::parse_with_params(
            &format!("{MODRINTH}/search"),
            &[
                ("query", query.as_str()),
                ("limit", "10"),
                ("facets", facets.as_str()),
            ],
        )
        .context("building a Modrinth search address")?;
        let hits = get_json(&url).await?;
        for hit in hits["hits"].as_array().into_iter().flatten() {
            let kind = hit["project_type"].as_str().unwrap_or_default();
            if !matches!(kind, "mod" | "resourcepack" | "shader") {
                continue;
            }
            if kind == "mod" {
                let categories: Vec<&str> = hit["categories"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if !compatible_loaders(loader)
                    .iter()
                    .any(|l| categories.contains(l))
                {
                    continue;
                }
            }
            let score = match_score(
                name,
                hit["title"].as_str().unwrap_or_default(),
                hit["slug"].as_str().unwrap_or_default(),
            );
            if score > best.as_ref().map_or(0, |(s, _)| *s) {
                best = Some((score, hit.clone()));
            }
        }
        if best.as_ref().is_some_and(|(s, _)| *s == 3) {
            break;
        }
    }
    let Some((_, hit)) = best else {
        return Ok(None);
    };

    let project_id = hit["project_id"].as_str().unwrap_or_default().to_string();
    let kind = hit["project_type"].as_str().unwrap_or("mod");
    let mut params = vec![("game_versions", json!([game_version]).to_string())];
    if kind == "mod" {
        params.push(("loaders", json!(compatible_loaders(loader)).to_string()));
    }
    let url = url::Url::parse_with_params(
        &format!("{MODRINTH}/project/{project_id}/version"),
        &params,
    )
    .context("building a Modrinth version address")?;
    let versions = get_json(&url).await?;
    let versions: Vec<&Value> =
        versions.as_array().into_iter().flatten().collect();
    let Some(version) = versions
        .iter()
        .find(|v| v["version_type"] == "release")
        .or_else(|| versions.first())
    else {
        return Ok(None);
    };
    let files: Vec<&Value> =
        version["files"].as_array().into_iter().flatten().collect();
    let Some(file) = files
        .iter()
        .find(|f| f["primary"] == true)
        .or_else(|| files.first())
    else {
        return Ok(None);
    };
    let file_name = file["filename"].as_str().unwrap_or_default().to_string();
    let url = file["url"].as_str().unwrap_or_default().to_string();
    let sha1 = file["hashes"]["sha1"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let sha512 = file["hashes"]["sha512"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if !safe_file_name(&file_name)
        || !url.starts_with("https://cdn.modrinth.com/")
        || sha1.is_empty()
    {
        return Ok(None);
    }
    Ok(Some(Resolved {
        title: hit["title"].as_str().unwrap_or_default().to_string(),
        slug: hit["slug"].as_str().unwrap_or_default().to_string(),
        project_id,
        folder: match kind {
            "resourcepack" => "resourcepacks",
            "shader" => "shaderpacks",
            _ => "mods",
        },
        file_name,
        url,
        sha1,
        sha512,
        size: file["size"].as_u64().unwrap_or_default(),
    }))
}

/// What a CurseForge export contains, read without touching the network.
struct PackContents {
    manifest: Manifest,
    names: HashMap<u64, String>,
}

fn read_pack(path: &Path) -> crate::Result<PackContents> {
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))
        .context("That file isn't a zip archive")?;
    let manifest: Manifest = {
        let mut entry = zip.by_name("manifest.json").context(
            "That zip isn't a CurseForge modpack (it has no manifest.json)",
        )?;
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        serde_json::from_str(&text)
            .context("The modpack's manifest.json is damaged")?
    };
    if manifest
        .manifest_type
        .as_deref()
        .is_some_and(|t| t != "minecraftModpack")
    {
        bail!("That zip isn't a Minecraft modpack");
    }
    let names = match zip.by_name("modlist.html") {
        Ok(mut entry) => {
            let mut html = String::new();
            entry.read_to_string(&mut html)?;
            parse_modlist(&html)
        }
        Err(_) => HashMap::new(),
    };
    Ok(PackContents { manifest, names })
}

/// Whether a file is a CurseForge modpack export (a zip with a manifest.json).
pub async fn is_curseforge_pack(path: &Path) -> bool {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || read_pack(&path).is_ok())
        .await
        .unwrap_or(false)
}

/// Writes the .mrpack: the index plus every file under the export's
/// overrides folder, moved to `overrides/`.
fn write_mrpack(
    source: &Path,
    overrides: &str,
    index: &Value,
    out: &Path,
) -> crate::Result<()> {
    use std::io::Write;
    let file = std::fs::File::open(source)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = out.with_extension("mrpack.part");
    let mut writer = zip::ZipWriter::new(std::io::BufWriter::new(
        std::fs::File::create(&tmp)?,
    ));
    writer.start_file(
        "modrinth.index.json",
        zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated),
    )?;
    writer.write_all(serde_json::to_string_pretty(index)?.as_bytes())?;

    let prefix = format!("{}/", overrides.trim_matches('/'));
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i)?;
        let Some(rest) = entry
            .name()?
            .replace('\\', "/")
            .strip_prefix(&prefix)
            .map(str::to_owned)
        else {
            continue;
        };
        if rest.is_empty()
            || rest.starts_with('/')
            || rest
                .split('/')
                .any(|part| part == ".." || part.contains(':'))
        {
            continue;
        }
        writer.raw_copy_file_rename(entry, format!("overrides/{rest}"))?;
    }
    writer.finish()?.flush()?;
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// Turns a CurseForge export into an .mrpack in `out_dir`, matching its mods
/// on Modrinth. `on_mod` is called once per mod looked up (for progress).
pub(crate) async fn convert(
    path: &Path,
    out_dir: &Path,
    on_mod: impl Fn(usize) + Send + Sync,
) -> crate::Result<CurseForgeConversion> {
    let source = path.to_path_buf();
    let PackContents { manifest, names } =
        tokio::task::spawn_blocking(move || read_pack(&source)).await??;
    let loader = parse_loader(&manifest.minecraft.mod_loaders)?;
    let game_version = manifest.minecraft.version.clone();
    let name = manifest
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "CurseForge modpack".into());

    let mut seen = HashSet::new();
    let projects: Vec<u64> = manifest
        .files
        .iter()
        .map(|f| f.project_id)
        .filter(|id| seen.insert(*id))
        .collect();
    let total = projects.len();
    let lookups: Vec<(u64, Option<String>, crate::Result<Option<Resolved>>)> =
        futures::stream::iter(projects)
            .map(|id| {
                let name = names.get(&id).cloned();
                let game_version = game_version.clone();
                let loader_name = loader.name;
                let on_mod = &on_mod;
                async move {
                    let result = match &name {
                        Some(n) => resolve(n, &game_version, loader_name).await,
                        None => Ok(None),
                    };
                    on_mod(total);
                    (id, name, result)
                }
            })
            .buffer_unordered(6)
            .collect()
            .await;

    let mut files = Vec::new();
    let mut matched = Vec::new();
    let mut missing = Vec::new();
    let mut used_projects = HashSet::new();
    let mut used_paths = HashSet::new();
    let mut failures = 0;
    for (id, name, result) in lookups {
        let label = name
            .clone()
            .unwrap_or_else(|| format!("CurseForge project {id}"));
        let resolved = match result {
            Ok(resolved) => resolved,
            Err(error) => {
                tracing::warn!(
                    "Looking up {label} on Modrinth failed: {error:#}"
                );
                failures += 1;
                None
            }
        };
        match resolved {
            Some(r) => {
                let path = format!("{}/{}", r.folder, r.file_name);
                // Two CurseForge entries can be the same Modrinth project.
                if used_projects.insert(r.project_id.clone())
                    && used_paths.insert(path.clone())
                {
                    files.push(json!({
                        "path": path,
                        "hashes": { "sha1": r.sha1, "sha512": r.sha512 },
                        "downloads": [r.url],
                        "fileSize": r.size,
                    }));
                }
                matched.push(MatchedMod {
                    name: label,
                    title: r.title,
                    slug: r.slug,
                });
            }
            None => missing.push(MissingMod {
                name: label,
                url: format!("https://www.curseforge.com/projects/{id}"),
            }),
        }
    }
    if total > 0 && failures == total {
        bail!(
            "Modrinth couldn't be reached to look up the modpack's mods. Check your connection and try again."
        );
    }
    matched.sort_by_key(|m| m.name.to_lowercase());
    missing.sort_by_key(|m| m.name.to_lowercase());

    let mut dependencies = serde_json::Map::new();
    dependencies.insert("minecraft".into(), json!(game_version));
    if let Some(key) = loader.dependency {
        dependencies.insert(key.into(), json!(loader.version));
    }
    let summary = match &manifest.author {
        Some(author) if !author.trim().is_empty() => {
            format!(
                "CurseForge modpack by {author}, installed with mods from Modrinth."
            )
        }
        _ => {
            "CurseForge modpack, installed with mods from Modrinth.".to_string()
        }
    };
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": manifest.version.clone().unwrap_or_else(|| "1.0.0".into()),
        "name": name,
        "summary": summary,
        "files": files,
        "dependencies": dependencies,
    });

    // The instance is named after the file, so use the pack's name.
    let file_stem: String = name
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'
                )
            {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_end_matches('.')
        .to_string();
    let file_stem = if file_stem.is_empty() {
        "CurseForge modpack".into()
    } else {
        file_stem
    };
    let out = out_dir.join(format!("{file_stem}.mrpack"));
    let source = path.to_path_buf();
    let overrides = manifest
        .overrides
        .clone()
        .unwrap_or_else(|| "overrides".into());
    let out_clone = out.clone();
    tokio::task::spawn_blocking(move || {
        write_mrpack(&source, &overrides, &index, &out_clone)
    })
    .await??;

    Ok(CurseForgeConversion {
        mrpack_path: out,
        name,
        game_version,
        loader: loader.name.to_string(),
        matched,
        missing,
    })
}

/// Converts a CurseForge modpack export into an .mrpack (in a temporary
/// folder) and reports which mods were found on Modrinth.
pub async fn convert_curseforge_pack(
    path: &Path,
) -> crate::Result<CurseForgeConversion> {
    let pack_name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bar = crate::event::emit::init_loading(
        crate::event::LoadingBarType::PackImport { pack_name },
        1.0,
        "Finding the modpack's mods on Modrinth",
    )
    .await
    .ok();
    let out_dir = std::env::temp_dir()
        .join("modrinth-studio")
        .join("curseforge")
        .join(uuid::Uuid::new_v4().simple().to_string());
    let result = convert(path, &out_dir, |total| {
        if let Some(bar) = &bar {
            let _ = crate::event::emit::emit_loading(
                bar,
                1.0 / total.max(1) as f64,
                Some("Finding the modpack's mods on Modrinth"),
            );
        }
    })
    .await;
    if let Some(bar) = &bar {
        let _ = crate::event::emit::emit_loading(bar, 1.0, Some("Done"));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::test_util::zip_bytes;
    use super::*;

    fn loaders(ids: &[(&str, bool)]) -> Vec<ManifestLoader> {
        ids.iter()
            .map(|(id, primary)| ManifestLoader {
                id: id.to_string(),
                primary: *primary,
            })
            .collect()
    }

    #[test]
    fn loaders_map_to_mrpack_dependencies() {
        let l = parse_loader(&loaders(&[("fabric-0.19.3", true)])).unwrap();
        assert_eq!(
            (l.name, l.dependency, l.version.as_str()),
            ("fabric", Some("fabric-loader"), "0.19.3")
        );
        let l = parse_loader(&loaders(&[
            ("forge-47.2.0", false),
            ("neoforge-20.4.237", true),
        ]))
        .unwrap();
        assert_eq!(
            (l.name, l.dependency, l.version.as_str()),
            ("neoforge", Some("neoforge"), "20.4.237")
        );
        assert_eq!(
            parse_loader(&loaders(&[("quilt-0.26.0", true)]))
                .unwrap()
                .dependency,
            Some("quilt-loader")
        );
        assert_eq!(parse_loader(&[]).unwrap().name, "vanilla");
        assert!(parse_loader(&loaders(&[("liteloader-1.0", true)])).is_err());
        assert!(parse_loader(&loaders(&[("fabric", true)])).is_err());
    }

    #[test]
    fn mod_names_come_from_the_mod_list() {
        let names = parse_modlist(
            r#"<ul><li><a href="https://www.curseforge.com/projects/380617">Dramatic Doors (by Fizzware (Original creator), Kitteh6660 (Fabric port))</a></li>
<li><a href="https://www.curseforge.com/projects/871442">Blackwolf Library - Fabric (by 00theblackwolf00)</a></li>
<li><a href="https://www.curseforge.com/projects/12">Fish &amp; Chips</a></li></ul>"#,
        );
        assert_eq!(names[&380617], "Dramatic Doors");
        assert_eq!(names[&871442], "Blackwolf Library - Fabric");
        assert_eq!(names[&12], "Fish & Chips");
        assert!(parse_modlist("<p>nothing</p>").is_empty());
    }

    #[test]
    fn loader_tags_are_stripped_from_names() {
        assert_eq!(
            clean_name("Blackwolf Library - Fabric"),
            "Blackwolf Library"
        );
        assert_eq!(clean_name("Sodium [Fabric]"), "Sodium");
        assert_eq!(clean_name("Forge Config API Port"), "Forge Config API");
        assert_eq!(
            clean_name("Immersive Portals (Quilt)"),
            "Immersive Portals"
        );
        assert_eq!(
            clean_name("Cloth Config API (Fabric/Forge/NeoForge)"),
            "Cloth Config API"
        );
        assert_eq!(
            clean_name("[EMF] Entity Model Features [Fabric & Forge]"),
            "Entity Model Features"
        );
        assert_eq!(
            clean_name("[ETF] Entity Texture Features - [Fabric & Forge]"),
            "Entity Texture Features"
        );
        assert_eq!(clean_name("FerriteCore (Fabric)"), "FerriteCore");
        assert_eq!(clean_name("Balm (Outdated Versions)"), "Balm");
        assert_eq!(clean_name("ShatterLib | OctoLib"), "ShatterLib");
        assert_eq!(clean_name("Create"), "Create");
        assert_eq!(clean_name("[Only A Tag]"), "[Only A Tag]");
    }

    #[test]
    fn search_hits_are_scored_by_name() {
        assert_eq!(
            match_score("Dramatic Doors", "Dramatic Doors", "dramatic-doors"),
            3
        );
        assert_eq!(
            match_score(
                "Blackwolf Library - Fabric",
                "Blackwolf Library",
                "blackwolf-library"
            ),
            3
        );
        assert_eq!(match_score("AppleSkin", "Some other mod", "appleskin"), 3);
        assert_eq!(
            match_score("Immersive Lanterns", "Immersive Lanterns Fabric", "x"),
            3
        );
        assert_eq!(
            match_score(
                "Sound Physics Remastered",
                "Sound Physics Remastered Fork",
                "x"
            ),
            1
        );
        assert_eq!(
            match_score("Create", "Create: Steam 'n' Rails", "railways"),
            0
        );
        assert_eq!(match_score("Doors", "Dramatic Doors", "dramatic-doors"), 0);
        assert_eq!(
            match_score(
                "[EMF] Entity Model Features [Fabric & Forge]",
                "[EMF] Entity Model Features",
                "entity-model-features"
            ),
            3
        );
        assert_eq!(
            match_score("Lithium (Fabric/NeoForge)", "Lithium", "lithium"),
            3
        );
    }

    #[test]
    fn quilt_packs_also_take_fabric_mods() {
        assert_eq!(compatible_loaders("quilt"), &["quilt", "fabric"]);
        assert_eq!(compatible_loaders("forge"), &["forge"]);
        assert!(compatible_loaders("vanilla").is_empty());
    }

    fn sample_pack(dir: &Path, manifest: Value) -> PathBuf {
        let manifest = serde_json::to_vec(&manifest).unwrap();
        let bytes = zip_bytes(&[
            ("manifest.json", &manifest[..]),
            ("modlist.html", &b"<ul></ul>"[..]),
            ("overrides/config/a.toml", &b"a = 1"[..]),
            ("overrides/mods/local.jar", &b"jar"[..]),
            ("overrides/saves/World/level.dat", &b"lvl"[..]),
            ("other/ignored.txt", &b"x"[..]),
        ]);
        let path = dir.join("My Pack.zip");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[tokio::test]
    async fn packs_without_curseforge_mods_convert_offline() {
        let dir = tempfile::tempdir().unwrap();
        let pack = sample_pack(
            dir.path(),
            json!({
                "manifestType": "minecraftModpack", "name": "Impasse: The Map", "version": "2.0",
                "author": "Someone", "overrides": "overrides",
                "minecraft": { "version": "1.20.1", "modLoaders": [{ "id": "fabric-0.19.3", "primary": true }] },
                "files": []
            }),
        );
        assert!(is_curseforge_pack(&pack).await);
        let out = convert(&pack, dir.path(), |_| {}).await.unwrap();
        assert_eq!(out.name, "Impasse: The Map");
        assert_eq!(
            (out.game_version.as_str(), out.loader.as_str()),
            ("1.20.1", "fabric")
        );
        assert!(out.matched.is_empty() && out.missing.is_empty());
        // The instance is named after the file, so it must be the pack's name.
        assert_eq!(out.mrpack_path.file_stem().unwrap(), "Impasse_ The Map");

        let mut zip = zip::ZipArchive::new(
            std::fs::File::open(&out.mrpack_path).unwrap(),
        )
        .unwrap();
        let mut names: Vec<String> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "modrinth.index.json",
                "overrides/config/a.toml",
                "overrides/mods/local.jar",
                "overrides/saves/World/level.dat"
            ]
        );
        let mut text = String::new();
        zip.by_name("modrinth.index.json")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        let index: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            index["dependencies"],
            json!({ "minecraft": "1.20.1", "fabric-loader": "0.19.3" })
        );
        assert_eq!(index["versionId"], "2.0");
        let mut config = String::new();
        zip.by_name("overrides/config/a.toml")
            .unwrap()
            .read_to_string(&mut config)
            .unwrap();
        assert_eq!(config, "a = 1");
    }

    #[tokio::test]
    async fn other_zips_are_not_modpacks() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("pack.zip");
        std::fs::write(&plain, zip_bytes(&[("pack.mcmeta", &b"{}"[..])]))
            .unwrap();
        assert!(!is_curseforge_pack(&plain).await);
        let not_zip = dir.path().join("x.zip");
        std::fs::write(&not_zip, b"hello").unwrap();
        assert!(!is_curseforge_pack(&not_zip).await);
        assert!(convert(&plain, dir.path(), |_| {}).await.is_err());
    }

    #[tokio::test]
    #[ignore = "live: talks to Modrinth's API"]
    async fn live_curseforge_mods_are_found_on_modrinth() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = serde_json::to_vec(&json!({
            "manifestType": "minecraftModpack", "name": "Live test", "overrides": "overrides",
            "minecraft": { "version": "1.20.1", "modLoaders": [{ "id": "fabric-0.16.10", "primary": true }] },
            "files": [
                { "projectID": 380617, "fileID": 1, "required": true },
                { "projectID": 248787, "fileID": 2, "required": true },
                { "projectID": 999999999, "fileID": 3, "required": true }
            ]
        }))
        .unwrap();
        let modlist = br#"<ul><li><a href="https://www.curseforge.com/projects/380617">Dramatic Doors (by Kitteh6660)</a></li>
<li><a href="https://www.curseforge.com/projects/248787">AppleSkin (by squeek502)</a></li>
<li><a href="https://www.curseforge.com/projects/999999999">Definitely Not A Real Mod Xyzzy (by nobody)</a></li></ul>"#;
        let pack = dir.path().join("live.zip");
        std::fs::write(
            &pack,
            zip_bytes(&[
                ("manifest.json", &manifest[..]),
                ("modlist.html", &modlist[..]),
            ]),
        )
        .unwrap();
        let out = convert(&pack, dir.path(), |_| {}).await.unwrap();
        let found: Vec<&str> =
            out.matched.iter().map(|m| m.slug.as_str()).collect();
        assert!(found.contains(&"dramatic-doors"), "{found:?}");
        assert!(found.contains(&"appleskin"), "{found:?}");
        assert_eq!(out.missing.len(), 1);
        assert!(out.missing[0].url.ends_with("/999999999"));
    }
}
