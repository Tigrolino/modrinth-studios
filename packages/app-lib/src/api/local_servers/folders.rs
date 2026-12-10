//! Where each server on this PC keeps its files.
//!
//! Sylvite's own notes about a server (settings, analytics) stay in
//! `<config dir>/local_servers/data/<id>/`. The server's files and its
//! backups live in folders named after the server, by default
//! `<config dir>/servers/<name>` and `<config dir>/server_backups/<name>`,
//! and can be moved anywhere, like another disk. `folders.json` remembers
//! where each one is. Folders inside Sylvite's data folder are saved as
//! `{data}/...`, so they still work after that folder moves (it can be
//! changed in the app's settings) or is copied to another PC.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, OnceCell};

use crate::State;

const INDEX_FILE: &str = "folders.json";
const DATA_VARIABLE: &str = "{data}";
const DEFAULT_PARENTS: [&str; 2] = ["servers", "server_backups"];
const DATA_DIR: &str = "data";
const OLD_SERVER_FOLDER: &str = "server";
const OLD_BACKUPS_FOLDER: &str = "backups";

static INDEX_LOCK: Mutex<()> = Mutex::const_new(());
static MIGRATED: OnceCell<()> = OnceCell::const_new();

/// The two folders of one server.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ServerFolders {
    pub server: PathBuf,
    pub backups: PathBuf,
    /// The server folder was there before Sylvite, so it keeps its name
    /// when the server is renamed.
    #[serde(default)]
    pub existing: bool,
}

pub async fn servers_root() -> crate::Result<PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.config_dir.join("local_servers"))
}

/// Where new servers go unless another place is picked.
pub async fn default_server_parent() -> crate::Result<PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.config_dir.join("servers"))
}

/// Where new servers keep backups unless another place is picked.
pub async fn default_backups_parent() -> crate::Result<PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.config_dir.join("server_backups"))
}

fn check_id(id: &str) -> crate::Result<()> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("Unknown server");
    }
    Ok(())
}

/// Sylvite's notes about a server, kept apart from the server's files.
pub async fn data_dir(id: &str) -> crate::Result<PathBuf> {
    check_id(id)?;
    Ok(servers_root().await?.join(DATA_DIR).join(id))
}

/// The folder holding every server's notes.
pub async fn data_root() -> crate::Result<PathBuf> {
    Ok(servers_root().await?.join(DATA_DIR))
}

async fn config_dir() -> crate::Result<PathBuf> {
    Ok(State::get().await?.directories.config_dir.clone())
}

/// `{data}/servers/x` for a folder inside Sylvite's data folder; other
/// folders stay as they are.
fn to_stored(path: &Path, data: &Path) -> PathBuf {
    match path.strip_prefix(data) {
        Ok(relative) => PathBuf::from(DATA_VARIABLE).join(relative),
        Err(_) => path.to_path_buf(),
    }
}

/// The real folder behind a saved path. A full path into a data folder
/// that has since moved is found again in the current one.
fn from_stored(path: &Path, data: &Path) -> PathBuf {
    if let Ok(relative) = path.strip_prefix(DATA_VARIABLE) {
        return data.join(relative);
    }
    if path.exists() {
        return path.to_path_buf();
    }
    let parts: Vec<_> = path.components().collect();
    for (index, part) in parts.iter().enumerate() {
        let name = part.as_os_str().to_string_lossy();
        if DEFAULT_PARENTS.contains(&name.as_ref()) {
            let mut moved = data.to_path_buf();
            for rest in &parts[index..] {
                moved.push(rest.as_os_str());
            }
            if moved.exists() {
                return moved;
            }
        }
    }
    path.to_path_buf()
}

async fn read_index() -> BTreeMap<String, ServerFolders> {
    let (Ok(root), Ok(data)) = (servers_root().await, config_dir().await)
    else {
        return BTreeMap::new();
    };
    let stored: BTreeMap<String, ServerFolders> =
        tokio::fs::read(root.join(INDEX_FILE))
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
    stored
        .into_iter()
        .map(|(id, folders)| {
            let real = ServerFolders {
                server: from_stored(&folders.server, &data),
                backups: from_stored(&folders.backups, &data),
                existing: folders.existing,
            };
            (id, real)
        })
        .collect()
}

async fn write_index(
    index: &BTreeMap<String, ServerFolders>,
) -> crate::Result<()> {
    let root = servers_root().await?;
    let data = config_dir().await?;
    let stored: BTreeMap<&String, ServerFolders> = index
        .iter()
        .map(|(id, folders)| {
            (
                id,
                ServerFolders {
                    server: to_stored(&folders.server, &data),
                    backups: to_stored(&folders.backups, &data),
                    existing: folders.existing,
                },
            )
        })
        .collect();
    tokio::fs::create_dir_all(&root).await?;
    let tmp = root.join(format!("{INDEX_FILE}.tmp"));
    tokio::fs::write(&tmp, serde_json::to_vec_pretty(&stored)?).await?;
    tokio::fs::rename(&tmp, root.join(INDEX_FILE)).await?;
    Ok(())
}

/// The folders of a server.
pub async fn get(id: &str) -> crate::Result<ServerFolders> {
    check_id(id)?;
    migrate().await;
    read_index()
        .await
        .remove(id)
        .context("This server doesn't exist anymore")
}

/// Remembers (or forgets, with `None`) where a server's folders are.
pub async fn set(
    id: &str,
    folders: Option<ServerFolders>,
) -> crate::Result<()> {
    check_id(id)?;
    let _guard = INDEX_LOCK.lock().await;
    let mut index = read_index().await;
    match folders {
        Some(folders) => index.insert(id.to_string(), folders),
        None => index.remove(id),
    };
    write_index(&index).await
}

/// A server name made safe to use as a folder name.
pub fn folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(
                c,
                '/' | '\\'
                    | '?'
                    | '*'
                    | ':'
                    | '\''
                    | '"'
                    | '|'
                    | '<'
                    | '>'
                    | '!'
            ) || c.is_control()
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if trimmed.is_empty() {
        "Server".to_string()
    } else {
        trimmed
    }
}

/// `parent/name`, or `parent/name (2)` and so on when that's taken.
pub async fn free_child(parent: &Path, name: &str) -> PathBuf {
    let base = folder_name(name);
    let mut candidate = parent.join(&base);
    let mut n = 2;
    while tokio::fs::try_exists(&candidate).await.unwrap_or(true) {
        candidate = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    candidate
}

/// Moves a folder, copying it when it goes to another disk.
pub async fn move_dir(from: &Path, to: &Path) -> anyhow::Result<()> {
    if from == to {
        return Ok(());
    }
    if tokio::fs::try_exists(to).await.unwrap_or(false) {
        bail!("{} already exists", to.display());
    }
    if let Some(parent) = to.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    if !tokio::fs::try_exists(from).await.unwrap_or(false) {
        tokio::fs::create_dir_all(to).await?;
        return Ok(());
    }
    if tokio::fs::rename(from, to).await.is_ok() {
        return Ok(());
    }
    let (source, target) = (from.to_path_buf(), to.to_path_buf());
    tokio::task::spawn_blocking(move || copy_tree(&source, &target))
        .await?
        .with_context(|| {
            format!("Couldn't copy the files to {}", to.display())
        })?;
    tokio::fs::remove_dir_all(from).await.with_context(|| {
        format!("Copied, but couldn't remove {}", from.display())
    })?;
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Deletes a folder in the background, after first moving it aside so it
/// disappears at once.
pub async fn remove_dir_soon(dir: &Path) -> anyhow::Result<()> {
    if !tokio::fs::try_exists(dir).await.unwrap_or(false) {
        return Ok(());
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let aside = dir.with_file_name(format!(
        ".{name}.deleting-{}",
        chrono::Utc::now().timestamp_millis()
    ));
    if tokio::fs::rename(dir, &aside).await.is_ok() {
        tokio::spawn(async move {
            if let Err(error) = tokio::fs::remove_dir_all(&aside).await {
                tracing::warn!("Couldn't clear {}: {error}", aside.display());
            }
        });
        return Ok(());
    }
    tokio::fs::remove_dir_all(dir)
        .await
        .with_context(|| format!("Couldn't delete {}", dir.display()))
}

/// Moves servers from the old layout (`local_servers/<id>/` holding
/// `sylvite-server.json`, `server/` and `backups/`) to the new one, once.
pub async fn migrate() {
    MIGRATED
        .get_or_init(|| async {
            if let Err(error) = migrate_old_layout().await {
                tracing::warn!(
                    "Couldn't move servers to their new folders: {error:#}"
                );
            }
            let _guard = INDEX_LOCK.lock().await;
            let index = read_index().await;
            if !index.is_empty()
                && let Err(error) = write_index(&index).await
            {
                tracing::warn!(
                    "Couldn't update the server folder list: {error:#}"
                );
            }
        })
        .await;
}

async fn migrate_old_layout() -> crate::Result<()> {
    let root = servers_root().await?;
    let Ok(mut entries) = tokio::fs::read_dir(&root).await else {
        return Ok(());
    };
    let mut old = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let id = entry.file_name().to_string_lossy().to_string();
        if id != DATA_DIR
            && check_id(&id).is_ok()
            && entry.file_type().await.is_ok_and(|t| t.is_dir())
            && tokio::fs::try_exists(path.join(super::META_FILE))
                .await
                .unwrap_or(false)
        {
            old.push((id, path));
        }
    }
    for (id, path) in old {
        if let Err(error) = migrate_one(&id, &path).await {
            tracing::warn!("Couldn't move server {id}: {error:#}");
        }
    }
    Ok(())
}

async fn migrate_one(id: &str, old: &Path) -> crate::Result<()> {
    let name = tokio::fs::read(old.join(super::META_FILE))
        .await
        .ok()
        .and_then(|bytes| {
            serde_json::from_slice::<serde_json::Value>(&bytes).ok()
        })
        .and_then(|meta| meta["name"].as_str().map(str::to_string))
        .unwrap_or_else(|| "Server".to_string());
    let data = data_dir(id).await?;
    tokio::fs::create_dir_all(&data).await?;
    let mut entries = tokio::fs::read_dir(old).await?;
    while let Some(entry) = entries.next_entry().await? {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if entry.file_type().await.is_ok_and(|t| t.is_file()) {
            tokio::fs::rename(entry.path(), data.join(&file_name)).await?;
        }
    }
    let server = free_child(&default_server_parent().await?, &name).await;
    move_dir(&old.join(OLD_SERVER_FOLDER), &server).await?;
    let backups = free_child(&default_backups_parent().await?, &name).await;
    move_dir(&old.join(OLD_BACKUPS_FOLDER), &backups).await?;
    set(
        id,
        Some(ServerFolders {
            server,
            backups,
            existing: false,
        }),
    )
    .await?;
    let _ = tokio::fs::remove_dir_all(old).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_folder_paths_use_the_variable() {
        let data = PathBuf::from("/home/me/sylvite");
        let inside = data.join("servers").join("My server");
        let stored = to_stored(&inside, &data);
        assert!(stored.starts_with(DATA_VARIABLE));
        assert_eq!(
            from_stored(&stored, &PathBuf::from("/new/place")),
            PathBuf::from("/new/place")
                .join("servers")
                .join("My server")
        );
        let elsewhere = PathBuf::from("/mnt/disk2/My server");
        assert_eq!(to_stored(&elsewhere, &data), elsewhere);
    }
}
