//! Modrinth Studios addition: extras for servers on this PC.
//!
//! - Geyser + Floodgate, so Bedrock players (phones, consoles, Windows
//!   Bedrock) can join without a Java account.
//! - Installing a Modrinth modpack (`.mrpack`) onto a server.
//! - Copying a singleplayer world in as the server's world.
//! - PatchBukkit, so Pumpkin servers can try to run Paper and Spigot plugins.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use sha1_smol::Sha1;
use tokio::io::AsyncWriteExt;

use super::software::{self, ServerSoftware};

/// The port Bedrock players use unless another server already has it.
pub const DEFAULT_BEDROCK_PORT: u16 = 19132;
const GEYSER_API: &str = "https://download.geysermc.org/v2/projects";
const LABRINTH: &str = "https://api.modrinth.com/v2";
/// Where the hosting panel's Content page keeps track of installed files.
pub const CONTENT_MANIFEST: &str = ".sylvite/content.json";
/// Where the content list lived before the rename to Sylvite.
const OLD_DATA_DIR: &str = ".modrinth-studio";
const DATA_DIR: &str = ".sylvite";

/// Moves Sylvite's data folder in a server from its old name.
pub async fn migrate_data_dir(dir: &Path) {
    let old = dir.join(OLD_DATA_DIR);
    let new = dir.join(DATA_DIR);
    if tokio::fs::try_exists(&old).await.unwrap_or(false)
        && !tokio::fs::try_exists(&new).await.unwrap_or(true)
        && let Err(error) = tokio::fs::rename(&old, &new).await
    {
        tracing::warn!("Could not rename {}: {error}", old.display());
    }
}

/// How Geyser is added to a software.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GeyserKind {
    /// Bukkit plugins from GeyserMC's own downloads.
    Plugin,
    /// Velocity plugins from GeyserMC's own downloads.
    Proxy,
    /// Mods from Modrinth, for one loader and exact Minecraft version.
    Mod(&'static str),
}

fn geyser_kind(software: ServerSoftware) -> Option<GeyserKind> {
    use ServerSoftware as S;
    match software {
        S::Paper | S::Purpur | S::Folia | S::Leaves => Some(GeyserKind::Plugin),
        S::Velocity => Some(GeyserKind::Proxy),
        S::Fabric => Some(GeyserKind::Mod("fabric")),
        S::NeoForge => Some(GeyserKind::Mod("neoforge")),
        _ => None,
    }
}

/// Whether Bedrock players can be let in on a software and version.
#[derive(Serialize, Clone, Debug)]
pub struct BedrockSupport {
    pub available: bool,
    /// Why not, in plain words.
    pub reason: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
struct ModrinthFile {
    url: String,
    filename: String,
    primary: bool,
    hashes: HashMap<String, String>,
}

#[derive(Deserialize, Clone, Debug)]
struct ModrinthDependency {
    project_id: Option<String>,
    dependency_type: String,
}

#[derive(Deserialize, Clone, Debug)]
struct ModrinthVersion {
    project_id: String,
    files: Vec<ModrinthFile>,
    #[serde(default)]
    dependencies: Vec<ModrinthDependency>,
}

async fn modrinth_versions(
    client: &reqwest::Client,
    project: &str,
    loaders: &[&str],
    game_version: Option<&str>,
) -> anyhow::Result<Vec<ModrinthVersion>> {
    let mut url = format!(
        "{LABRINTH}/project/{project}/version?loaders={}",
        urlencoding::encode(&serde_json::to_string(loaders)?)
    );
    if let Some(game_version) = game_version {
        url.push_str("&game_versions=");
        url.push_str(&urlencoding::encode(&serde_json::to_string(&[
            game_version,
        ])?));
    }
    let response = client
        .get(&url)
        .send()
        .await
        .context("Couldn't reach Modrinth")?;
    if !response.status().is_success() {
        bail!("Modrinth answered {} for {project}", response.status());
    }
    Ok(response.json().await?)
}

/// Checks whether Geyser can be added to this software and version.
pub async fn bedrock_support(
    client: &reqwest::Client,
    software: ServerSoftware,
    game_version: &str,
) -> BedrockSupport {
    let unavailable = |reason: String| BedrockSupport {
        available: false,
        reason: Some(reason),
    };
    if software == ServerSoftware::Pumpkin {
        return BedrockSupport {
            available: true,
            reason: None,
        };
    }
    match geyser_kind(software) {
        None => unavailable(
            "Bedrock players can join Paper, Purpur, Folia, Leaves, Velocity, Fabric and NeoForge servers."
                .into(),
        ),
        Some(GeyserKind::Plugin | GeyserKind::Proxy) => BedrockSupport {
            available: true,
            reason: None,
        },
        Some(GeyserKind::Mod(loader)) => {
            let geyser =
                modrinth_versions(client, "geyser", &[loader], Some(game_version))
                    .await;
            let floodgate = modrinth_versions(
                client,
                "floodgate",
                &[loader],
                Some(game_version),
            )
            .await;
            match (geyser, floodgate) {
                (Ok(g), Ok(f)) if !g.is_empty() && !f.is_empty() => {
                    BedrockSupport {
                        available: true,
                        reason: None,
                    }
                }
                (Ok(_), Ok(_)) => unavailable(format!(
                    "Geyser isn't out for Minecraft {game_version} on this software yet."
                )),
                _ => unavailable("Couldn't check Geyser right now.".into()),
            }
        }
    }
}

/// Downloads `url` to `target`, checking its SHA-1 when one is known.
async fn fetch_to(
    client: &reqwest::Client,
    url: &str,
    target: &Path,
    sha1: Option<&str>,
) -> anyhow::Result<()> {
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Couldn't download {name}"))?;
    if !response.status().is_success() {
        bail!("Couldn't download {name}: {}", response.status());
    }
    let partial = target.with_extension("part");
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut hash = Sha1::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .with_context(|| format!("The download of {name} was interrupted"))?
    {
        hash.update(&chunk);
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    drop(file);
    if let Some(expected) = sha1
        && !hash.digest().to_string().eq_ignore_ascii_case(expected)
    {
        let _ = tokio::fs::remove_file(&partial).await;
        bail!("{name} didn't download correctly, try again");
    }
    tokio::fs::rename(&partial, target).await?;
    Ok(())
}

async fn geysermc_download(
    client: &reqwest::Client,
    project: &str,
    platform: &str,
    target: &Path,
) -> anyhow::Result<()> {
    fetch_to(
        client,
        &format!(
            "{GEYSER_API}/{project}/versions/latest/builds/latest/downloads/{platform}"
        ),
        target,
        None,
    )
    .await
}

/// Installs the newest version of a Modrinth project and its required
/// dependencies into `folder`.
async fn install_modrinth_project(
    client: &reqwest::Client,
    folder: &Path,
    project: &str,
    loaders: &[&str],
    game_version: Option<&str>,
    installed: &mut Vec<String>,
) -> anyhow::Result<()> {
    if installed.iter().any(|p| p == project) {
        return Ok(());
    }
    let versions =
        modrinth_versions(client, project, loaders, game_version).await?;
    let version = versions
        .into_iter()
        .next()
        .with_context(|| format!("{project} has no matching version"))?;
    if installed.contains(&version.project_id) {
        return Ok(());
    }
    installed.push(version.project_id.clone());
    let file = version
        .files
        .iter()
        .find(|f| f.primary)
        .or(version.files.first())
        .with_context(|| format!("{project} has no file to download"))?;
    let filename = safe_file_name(&file.filename)
        .with_context(|| format!("{project} has a strange file name"))?;
    fetch_to(
        client,
        &file.url,
        &folder.join(filename),
        file.hashes.get("sha1").map(String::as_str),
    )
    .await?;
    for dependency in &version.dependencies {
        if dependency.dependency_type != "required" {
            continue;
        }
        let Some(id) = dependency.project_id.as_deref() else {
            continue;
        };
        if installed.iter().any(|p| p == id) {
            continue;
        }
        Box::pin(install_modrinth_project(
            client,
            folder,
            id,
            loaders,
            game_version,
            installed,
        ))
        .await?;
    }
    Ok(())
}

fn geyser_config(dir: &Path, software: ServerSoftware) -> Option<PathBuf> {
    Some(match geyser_kind(software)? {
        GeyserKind::Plugin => dir.join("plugins/Geyser-Spigot/config.yml"),
        GeyserKind::Proxy => dir.join("plugins/Geyser-Velocity/config.yml"),
        GeyserKind::Mod("fabric") => {
            dir.join("config/Geyser-Fabric/config.yml")
        }
        GeyserKind::Mod(_) => dir.join("config/Geyser-NeoForge/config.yml"),
    })
}

/// Adds Geyser and Floodgate to a server, plus ViaVersion for Bukkit
/// servers that aren't on the newest Minecraft version.
pub async fn install_geyser(
    client: &reqwest::Client,
    dir: &Path,
    software: ServerSoftware,
    game_version: &str,
    bedrock_port: u16,
) -> anyhow::Result<()> {
    if software == ServerSoftware::Pumpkin {
        return Ok(());
    }
    match geyser_kind(software) {
        None => bail!("Bedrock players can't join this server software"),
        Some(GeyserKind::Plugin) => {
            let plugins = dir.join("plugins");
            geysermc_download(
                client,
                "geyser",
                "spigot",
                &plugins.join("Geyser-Spigot.jar"),
            )
            .await?;
            geysermc_download(
                client,
                "floodgate",
                "spigot",
                &plugins.join("floodgate-spigot.jar"),
            )
            .await?;
            let newest = software::list_versions(client, software)
                .await
                .ok()
                .and_then(|list| list.into_iter().find(|v| v.stable))
                .map(|v| v.id);
            if newest.as_deref() != Some(game_version) {
                install_modrinth_project(
                    client,
                    &plugins,
                    "viaversion",
                    &["paper"],
                    None,
                    &mut Vec::new(),
                )
                .await
                .context("Couldn't add ViaVersion, which Geyser needs on older versions")?;
            }
        }
        Some(GeyserKind::Proxy) => {
            let plugins = dir.join("plugins");
            geysermc_download(
                client,
                "geyser",
                "velocity",
                &plugins.join("Geyser-Velocity.jar"),
            )
            .await?;
            geysermc_download(
                client,
                "floodgate",
                "velocity",
                &plugins.join("floodgate-velocity.jar"),
            )
            .await?;
        }
        Some(GeyserKind::Mod(loader)) => {
            let mods = dir.join("mods");
            let mut installed = existing_projects(client, &mods).await;
            for project in ["geyser", "floodgate"] {
                install_modrinth_project(
                    client,
                    &mods,
                    project,
                    &[loader],
                    Some(game_version),
                    &mut installed,
                )
                .await
                .with_context(|| {
                    format!(
                        "Couldn't add {project} for Minecraft {game_version}"
                    )
                })?;
            }
        }
    }
    configure_geyser(dir, software, bedrock_port).await
}

/// Sets the port Bedrock players join on in Geyser's config and lets
/// Floodgate sign them in, creating the config if Geyser hasn't made one yet.
pub async fn configure_geyser(
    dir: &Path,
    software: ServerSoftware,
    bedrock_port: u16,
) -> anyhow::Result<()> {
    let Some(path) = geyser_config(dir, software) else {
        return Ok(());
    };
    let text = match tokio::fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(parent) = path.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let auth_section = if geyser_is_legacy(dir).await {
                "remote"
            } else {
                "java"
            };
            tokio::fs::write(
                &path,
                format!(
                    "bedrock:\n  port: {bedrock_port}\n{auth_section}:\n  auth-type: floodgate\n"
                ),
            )
            .await?;
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };
    let mut updated =
        set_yaml_value(&text, "bedrock", "port", &bedrock_port.to_string());
    for section in ["java", "remote"] {
        updated = set_yaml_value(&updated, section, "auth-type", "floodgate");
    }
    if updated != text {
        tokio::fs::write(&path, updated).await?;
    }
    Ok(())
}

/// Whether the Geyser mod in `dir/mods` is older than 2.9, which keeps
/// its sign-in setting under `remote:` instead of `java:`.
async fn geyser_is_legacy(dir: &Path) -> bool {
    let Ok(mut entries) = tokio::fs::read_dir(dir.join("mods")).await else {
        return false;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.starts_with("geyser") {
            continue;
        }
        let version = name
            .split(['-', '_'])
            .find(|part| part.starts_with("2.") && part.len() > 2);
        if let Some(version) = version {
            let minor = version
                .split('.')
                .nth(1)
                .and_then(|m| m.parse::<u32>().ok())
                .unwrap_or(u32::MAX);
            return minor < 9;
        }
    }
    false
}

/// Modrinth projects already in a folder, found by the files' hashes.
async fn existing_projects(
    client: &reqwest::Client,
    folder: &Path,
) -> Vec<String> {
    let mut hashes = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(folder).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "jar")
                && let Ok(bytes) = tokio::fs::read(&path).await
            {
                hashes.push(Sha1::from(&bytes).digest().to_string());
            }
        }
    }
    if hashes.is_empty() {
        return Vec::new();
    }
    let response = client
        .post(format!("{LABRINTH}/version_files"))
        .json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" }))
        .send()
        .await;
    let Ok(response) = response else {
        return Vec::new();
    };
    response
        .json::<HashMap<String, ModrinthVersion>>()
        .await
        .map(|found| found.into_values().map(|v| v.project_id).collect())
        .unwrap_or_default()
}

/// Replaces `key:` inside a top-level `section:` of a YAML file.
fn set_yaml_value(text: &str, section: &str, key: &str, value: &str) -> String {
    let header = format!("{section}:");
    let prefix = format!("{key}:");
    let mut in_section = false;
    let mut done = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim_start();
        if indent == 0 && !trimmed.is_empty() && !trimmed.starts_with('#') {
            in_section = trimmed.starts_with(&header);
        }
        if in_section && !done && indent > 0 && trimmed.starts_with(&prefix) {
            out.push(format!("{}{key}: {value}", &line[..indent]));
            done = true;
            continue;
        }
        out.push(line.to_string());
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    result
}

/// A modpack picked in the setup screen.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ModpackSource {
    /// Direct link to the `.mrpack` file.
    pub url: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Deserialize, Debug)]
struct PackEnv {
    #[serde(default)]
    server: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<PackEnv>,
    downloads: Vec<String>,
}

#[derive(Deserialize, Debug)]
pub struct PackIndex {
    files: Vec<PackFile>,
    dependencies: HashMap<String, String>,
}

/// The server software, Minecraft version and loader version a modpack needs.
#[derive(Clone, Debug)]
pub struct PackTarget {
    pub software: ServerSoftware,
    pub game_version: String,
    pub loader_version: Option<String>,
}

pub async fn download_pack(
    client: &reqwest::Client,
    url: &str,
) -> anyhow::Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .await
        .context("Couldn't download the modpack")?;
    if !response.status().is_success() {
        bail!("Couldn't download the modpack: {}", response.status());
    }
    Ok(response.bytes().await?.to_vec())
}

/// Reads `modrinth.index.json` from a `.mrpack`.
pub fn read_pack(bytes: &[u8]) -> anyhow::Result<(PackIndex, PackTarget)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .context("This isn't a Modrinth modpack (.mrpack) file")?;
    let mut text = String::new();
    archive
        .by_name("modrinth.index.json")
        .context("This modpack has no modrinth.index.json")?
        .read_to_string(&mut text)?;
    let index: PackIndex = serde_json::from_str(&text)
        .context("This modpack's modrinth.index.json can't be read")?;
    let game_version = index
        .dependencies
        .get("minecraft")
        .context("This modpack doesn't say which Minecraft version it needs")?
        .clone();
    let deps = &index.dependencies;
    let (software, loader_version) = if let Some(v) = deps.get("neoforge") {
        (ServerSoftware::NeoForge, Some(v.clone()))
    } else if let Some(v) = deps.get("fabric-loader") {
        (ServerSoftware::Fabric, Some(v.clone()))
    } else if let Some(v) = deps.get("quilt-loader") {
        (ServerSoftware::Quilt, Some(v.clone()))
    } else if let Some(v) = deps.get("forge") {
        (ServerSoftware::Forge, Some(v.clone()))
    } else {
        (ServerSoftware::Vanilla, None)
    };
    Ok((
        index,
        PackTarget {
            software,
            game_version,
            loader_version,
        },
    ))
}

/// A relative path that stays inside the folder it's joined to.
fn safe_relative(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in Path::new(&path.replace('\\', "/")).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn safe_file_name(name: &str) -> Option<String> {
    let path = safe_relative(name)?;
    (path.components().count() == 1).then(|| path.to_string_lossy().to_string())
}

const ALLOWED_PACK_HOSTS: &[&str] = &[
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

/// Installs a modpack's server files and overrides into the server folder.
/// `progress` gets a message and a fraction from 0 to 1.
pub async fn install_pack(
    client: &reqwest::Client,
    dir: &Path,
    bytes: &[u8],
    index: &PackIndex,
    source: &ModpackSource,
    progress: impl Fn(String, f32),
) -> anyhow::Result<()> {
    let files: Vec<&PackFile> = index
        .files
        .iter()
        .filter(|f| {
            f.env
                .as_ref()
                .and_then(|e| e.server.as_deref())
                .is_none_or(|s| s != "unsupported")
        })
        .collect();
    let total = files.len().max(1);
    let mut installed = serde_json::Map::new();
    for (i, file) in files.iter().enumerate() {
        let Some(relative) = safe_relative(&file.path) else {
            continue;
        };
        let url = file
            .downloads
            .iter()
            .find(|u| {
                url::Url::parse(u).ok().is_some_and(|u| {
                    u.host_str()
                        .is_some_and(|h| ALLOWED_PACK_HOSTS.contains(&h))
                })
            })
            .with_context(|| {
                format!("{} has no download Sylvite trusts", file.path)
            })?;
        progress(
            format!("Downloading {}", relative.display()),
            i as f32 / total as f32,
        );
        fetch_to(
            client,
            url,
            &dir.join(&relative),
            file.hashes.get("sha1").map(String::as_str),
        )
        .await?;
        if let Some((key, project_id, version_id)) =
            pack_file_entry(&relative, url)
        {
            installed.insert(
                key,
                serde_json::json!({
                    "project_id": project_id,
                    "version_id": version_id,
                    "installed_at": chrono::Utc::now().to_rfc3339(),
                    "from_modpack": true,
                }),
            );
        }
    }

    progress("Copying the modpack's files".into(), 0.98);
    let folder = dir.to_path_buf();
    let bytes = bytes.to_vec();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        for prefix in ["overrides/", "server-overrides/"] {
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i)?;
                if entry.is_dir() {
                    continue;
                }
                let name = entry.name()?.replace('\\', "/");
                let Some(rest) = name.strip_prefix(prefix) else {
                    continue;
                };
                let Some(relative) = safe_relative(rest) else {
                    continue;
                };
                let target = folder.join(relative);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&target)?;
                std::io::copy(&mut entry, &mut out)?;
            }
        }
        Ok(())
    })
    .await??;

    if let (Some(project_id), Some(version_id)) =
        (&source.project_id, &source.version_id)
    {
        let manifest = serde_json::json!({
            "version": 1,
            "files": installed,
            "modpack": {
                "platform": "modrinth",
                "project_id": project_id,
                "version_id": version_id,
                "installed_at": chrono::Utc::now().to_rfc3339(),
            },
        });
        let path = dir.join(CONTENT_MANIFEST);
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(&path, serde_json::to_vec_pretty(&manifest)?).await?;
    }
    Ok(())
}

/// The content list entry for a modpack file from Modrinth's CDN, whose
/// links look like `/data/<project>/versions/<version>/<file>`.
fn pack_file_entry(
    relative: &Path,
    url: &str,
) -> Option<(String, String, String)> {
    let mut parts = relative.components();
    let kind = match parts.next()?.as_os_str().to_str()? {
        "mods" => "mod",
        "plugins" => "plugin",
        _ => return None,
    };
    let filename = parts.next()?.as_os_str().to_str()?.to_string();
    if parts.next().is_some() {
        return None;
    }
    let url = url::Url::parse(url).ok()?;
    if url.host_str()? != "cdn.modrinth.com" {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.collect();
    match segments.as_slice() {
        ["data", project, "versions", version, ..] => Some((
            format!("{kind}:{filename}"),
            (*project).to_string(),
            (*version).to_string(),
        )),
        _ => None,
    }
}

/// Marks the files a modpack installed as provided by it, for servers set
/// up before Sylvite kept track of that. Returns whether anything changed.
pub async fn repair_pack_content(
    client: &reqwest::Client,
    dir: &Path,
    source: &ModpackSource,
) -> anyhow::Result<bool> {
    let path = dir.join(CONTENT_MANIFEST);
    let Ok(text) = tokio::fs::read_to_string(&path).await else {
        return Ok(false);
    };
    let mut manifest: serde_json::Value = serde_json::from_str(&text)?;
    if manifest["modpack"].is_null() || source.url.is_empty() {
        return Ok(false);
    }
    let files = manifest["files"].as_object().cloned().unwrap_or_default();
    if files.values().any(|entry| entry["from_modpack"] == true) {
        return Ok(false);
    }
    let bytes = download_pack(client, &source.url).await?;
    let (index, _) = read_pack(&bytes)?;
    let mut merged = files;
    let mut changed = false;
    for file in &index.files {
        let Some(relative) = safe_relative(&file.path) else {
            continue;
        };
        let on_disk = tokio::fs::try_exists(dir.join(&relative))
            .await
            .unwrap_or(false);
        let Some((key, project_id, version_id)) = file
            .downloads
            .iter()
            .find_map(|url| pack_file_entry(&relative, url))
        else {
            continue;
        };
        if on_disk && !merged.contains_key(&key) {
            merged.insert(
                key,
                serde_json::json!({
                    "project_id": project_id,
                    "version_id": version_id,
                    "installed_at": chrono::Utc::now().to_rfc3339(),
                    "from_modpack": true,
                }),
            );
            changed = true;
        }
    }
    if changed {
        manifest["files"] = serde_json::Value::Object(merged);
        tokio::fs::write(&path, serde_json::to_vec_pretty(&manifest)?).await?;
    }
    Ok(changed)
}

/// Copies a singleplayer world folder in as the server's `world`.
pub async fn copy_world(source: &Path, dir: &Path) -> anyhow::Result<()> {
    if !source.join("level.dat").is_file() {
        bail!("That folder isn't a Minecraft world");
    }
    let source = source.to_path_buf();
    let target = dir.join("world");
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let mut stack = vec![(source.clone(), target)];
        while let Some((from, to)) = stack.pop() {
            std::fs::create_dir_all(&to)?;
            for entry in std::fs::read_dir(&from)? {
                let entry = entry?;
                let name = entry.file_name();
                if name == "session.lock" {
                    continue;
                }
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    stack.push((entry.path(), to.join(&name)));
                } else if kind.is_file() {
                    std::fs::copy(entry.path(), to.join(&name))?;
                }
            }
        }
        Ok(())
    })
    .await?
}

/// Mods and settings to copy from one of the person's instances.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstanceSource {
    /// The instance folder.
    pub path: PathBuf,
    /// Files to copy, relative to the instance (like `mods/sodium.jar`).
    pub files: Vec<String>,
    /// Folders copied whole, like `config`.
    #[serde(default)]
    pub folders: Vec<String>,
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        std::fs::create_dir_all(&to)?;
        for entry in std::fs::read_dir(&from)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push((entry.path(), to.join(entry.file_name())));
            } else if kind.is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name()))?;
            }
        }
    }
    Ok(())
}

/// Copies the picked mods and folders of an instance into a new server.
pub async fn copy_instance(
    source: &InstanceSource,
    dir: &Path,
) -> anyhow::Result<()> {
    let source = source.clone();
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        for file in &source.files {
            let relative = safe_relative(file)
                .with_context(|| format!("Can't copy {file}"))?;
            let from = source.path.join(&relative);
            if !from.is_file() {
                continue;
            }
            let to = dir.join(&relative);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&from, &to)
                .with_context(|| format!("Couldn't copy {file}"))?;
        }
        for folder in &source.folders {
            let relative = safe_relative(folder)
                .with_context(|| format!("Can't copy {folder}"))?;
            let from = source.path.join(&relative);
            if from.is_dir() {
                copy_tree(&from, &dir.join(&relative))
                    .with_context(|| format!("Couldn't copy {folder}"))?;
            }
        }
        Ok(())
    })
    .await?
}

/// Removes the Geyser and Floodgate files Sylvite added. Their settings
/// folders stay, so turning Bedrock on again keeps them.
pub async fn remove_geyser(dir: &Path) -> anyhow::Result<()> {
    for folder in ["plugins", "mods"] {
        let Ok(mut entries) = tokio::fs::read_dir(dir.join(folder)).await
        else {
            continue;
        };
        while let Some(entry) = entries.next_entry().await? {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let is_jar =
                name.ends_with(".jar") || name.ends_with(".jar.disabled");
            if is_jar
                && (name.starts_with("geyser") || name.starts_with("floodgate"))
                && entry.file_type().await?.is_file()
            {
                tokio::fs::remove_file(entry.path()).await?;
            }
        }
    }
    Ok(())
}

/// This PC's address on the home network, like `192.168.1.20`.
pub fn lan_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("8.8.8.8", 80)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

/// Where PatchBukkit looks for Paper, Spigot and Bukkit plugins on a Pumpkin
/// server.
pub const PATCHBUKKIT_JARS: &str =
    "plugins/data/patchbukkit/patchbukkit-plugins";
/// The Java version PatchBukkit needs.
pub const PATCHBUKKIT_JAVA: u32 = 25;
const PATCHBUKKIT_RELEASE: &str =
    "https://api.github.com/repos/Pumpkin-MC/PatchBukkit/releases/latest";

fn patchbukkit_asset() -> Option<&'static str> {
    use std::env::consts::{ARCH, OS};
    Some(match (OS, ARCH) {
        ("windows", "x86_64") => "patchbukkit-X64-Windows.dll",
        ("windows", "aarch64") => "patchbukkit-ARM64-Windows.dll",
        ("linux", "x86_64") => "libpatchbukkit-X64-Linux.so",
        ("linux", "aarch64") => "libpatchbukkit-ARM64-Linux.so",
        ("macos", "aarch64") => "libpatchbukkit-ARM64-macOS.dylib",
        _ => return None,
    })
}

fn is_java_plugin(name: &str) -> bool {
    let name = name.to_lowercase();
    name.ends_with(".jar") || name.ends_with(".jar.disabled")
}

async fn file_names(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(mut entries) = tokio::fs::read_dir(folder).await else {
        return names;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry.file_type().await.is_ok_and(|t| t.is_file()) {
            names.push(entry.file_name().to_string_lossy().to_string());
        }
    }
    names
}

/// Whether a Pumpkin server has Paper or Spigot plugins for PatchBukkit.
pub async fn has_java_plugins(dir: &Path) -> bool {
    file_names(&dir.join(PATCHBUKKIT_JARS))
        .await
        .iter()
        .chain(file_names(&dir.join("plugins")).await.iter())
        .any(|name| is_java_plugin(name) && !name.ends_with(".disabled"))
}

/// Moves Paper and Spigot plugins dropped in a Pumpkin server's `plugins`
/// folder to where PatchBukkit loads them, and downloads PatchBukkit if
/// any are there. Returns whether the server now has Java plugins.
pub async fn prepare_java_plugins(
    client: &reqwest::Client,
    dir: &Path,
) -> anyhow::Result<bool> {
    let plugins = dir.join("plugins");
    let jars = dir.join(PATCHBUKKIT_JARS);
    for name in file_names(&plugins).await {
        if is_java_plugin(&name) {
            tokio::fs::create_dir_all(&jars).await?;
            tokio::fs::rename(plugins.join(&name), jars.join(&name)).await?;
        }
    }
    if !has_java_plugins(dir).await {
        return Ok(false);
    }
    let installed = file_names(&plugins)
        .await
        .iter()
        .any(|name| name.to_lowercase().contains("patchbukkit"));
    if !installed {
        install_patchbukkit(client, &plugins).await?;
    }
    Ok(true)
}

async fn install_patchbukkit(
    client: &reqwest::Client,
    plugins: &Path,
) -> anyhow::Result<()> {
    let wanted = patchbukkit_asset()
        .context("PatchBukkit has no build for this kind of computer")?;
    let release = software::get_json(client, PATCHBUKKIT_RELEASE)
        .await
        .context("Couldn't find the latest PatchBukkit")?;
    let asset = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|asset| asset["name"].as_str() == Some(wanted))
        .context("The latest PatchBukkit has no build for this computer")?;
    let url = asset["browser_download_url"]
        .as_str()
        .context("The latest PatchBukkit has no download link")?;
    let target = plugins.join(wanted);
    fetch_to(client, url, &target, None).await?;
    if let Some(expected) = asset["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
    {
        use sha2::Digest;
        let bytes = tokio::fs::read(&target).await?;
        let got = crate::util::content_hash::encode_hex(
            sha2::Sha256::digest(&bytes).as_slice(),
        );
        if !got.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&target).await;
            bail!("PatchBukkit didn't download correctly, try again");
        }
    }
    Ok(())
}
