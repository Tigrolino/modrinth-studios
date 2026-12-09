//! Modrinth Studios addition: backups for servers on this PC.
//!
//! Each backup is a zip of the whole server folder, kept next to it in
//! `<server root>/backups/<backup id>.zip`, with names and settings in
//! `backups/backups.json`. Automatic backups run while the server runs.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use anyhow::{Context, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::runner::{ServerState, supervisor};

const FOLDER: &str = "backups";
const INDEX: &str = "backups.json";
/// Backup slots per server, automatic and manual together, unless changed.
pub const DEFAULT_LIMIT: usize = 20;
/// The most backup slots a server can be given.
pub const MAX_LIMIT: usize = 100;

fn default_limit() -> usize {
    DEFAULT_LIMIT
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Backup {
    pub id: String,
    pub name: String,
    pub created: DateTime<Utc>,
    pub size: u64,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub automated: bool,
    /// Set when making the backup failed.
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AutoBackups {
    /// How many automatic backups to keep; 0 turns them off.
    pub keep: usize,
    pub interval_hours: u32,
}

impl Default for AutoBackups {
    fn default() -> Self {
        Self {
            keep: 0,
            interval_hours: 24,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Index {
    #[serde(default)]
    backups: Vec<Backup>,
    #[serde(default)]
    auto: AutoBackups,
    #[serde(default)]
    last_auto: Option<DateTime<Utc>>,
    #[serde(default = "default_limit")]
    limit: usize,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            backups: Vec::new(),
            auto: AutoBackups::default(),
            last_auto: None,
            limit: DEFAULT_LIMIT,
        }
    }
}

/// What is happening to a server's backups right now.
#[derive(Serialize, Clone, Debug)]
pub struct BackupOperation {
    pub backup_id: String,
    /// `create` or `restore`.
    pub kind: &'static str,
    pub started: DateTime<Utc>,
}

#[derive(Serialize, Clone, Debug)]
pub struct BackupList {
    pub backups: Vec<Backup>,
    pub active: Vec<BackupOperation>,
    pub auto: AutoBackups,
    pub next_auto: Option<DateTime<Utc>>,
    /// Backup slots, automatic and manual together.
    pub limit: usize,
}

static ACTIVE: LazyLock<Mutex<Vec<(String, BackupOperation)>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static INDEX_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));
static AUTO_RUNNING: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn active_for(id: &str) -> Vec<BackupOperation> {
    ACTIVE
        .lock()
        .map(|a| {
            a.iter()
                .filter(|(server, _)| server == id)
                .map(|(_, op)| op.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn set_active(id: &str, op: Option<BackupOperation>, backup_id: &str) {
    if let Ok(mut active) = ACTIVE.lock() {
        active
            .retain(|(server, o)| !(server == id && o.backup_id == backup_id));
        if let Some(op) = op {
            active.push((id.to_string(), op));
        }
    }
}

fn folder(root: &Path) -> PathBuf {
    root.join(FOLDER)
}

fn archive(root: &Path, backup_id: &str) -> anyhow::Result<PathBuf> {
    if backup_id.is_empty()
        || !backup_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        bail!("Unknown backup");
    }
    Ok(folder(root).join(format!("{backup_id}.zip")))
}

async fn read_index(root: &Path) -> Index {
    tokio::fs::read(folder(root).join(INDEX))
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

async fn write_index(root: &Path, index: &Index) -> anyhow::Result<()> {
    let dir = folder(root);
    tokio::fs::create_dir_all(&dir).await?;
    let tmp = dir.join(format!("{INDEX}.tmp"));
    tokio::fs::write(&tmp, serde_json::to_vec_pretty(index)?).await?;
    tokio::fs::rename(&tmp, dir.join(INDEX)).await?;
    Ok(())
}

async fn update_index(
    root: &Path,
    change: impl FnOnce(&mut Index),
) -> anyhow::Result<Index> {
    let _guard = INDEX_LOCK.lock().await;
    let mut index = read_index(root).await;
    change(&mut index);
    write_index(root, &index).await?;
    Ok(index)
}

fn next_auto(index: &Index) -> Option<DateTime<Utc>> {
    if index.auto.keep == 0 {
        return None;
    }
    let interval =
        chrono::Duration::hours(i64::from(index.auto.interval_hours.max(1)));
    Some(
        index
            .last_auto
            .map_or_else(Utc::now, |last| last + interval),
    )
}

pub async fn list(id: &str, root: &Path) -> BackupList {
    let index = read_index(root).await;
    let mut backups = index.backups.clone();
    backups.sort_by_key(|b| std::cmp::Reverse(b.created));
    BackupList {
        backups,
        active: active_for(id),
        next_auto: next_auto(&index),
        limit: index.limit,
        auto: index.auto,
    }
}

/// Starts a backup in the background and returns its id.
pub async fn create(
    id: &str,
    root: &Path,
    server_dir: &Path,
    name: Option<String>,
    automated: bool,
) -> anyhow::Result<String> {
    let index = read_index(root).await;
    let limit = index.limit;
    if index.backups.len() >= limit
        && !automated
        && index.backups.iter().all(|b| !b.automated || b.locked)
    {
        bail!("You have {limit} backups already, delete one first");
    }
    let backup_id = uuid::Uuid::new_v4().simple().to_string();
    let created = Utc::now();
    let backup = Backup {
        id: backup_id.clone(),
        name: name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| {
            let kind = if automated {
                "Automatic backup"
            } else {
                "Backup"
            };
            format!("{kind} {}", created.format("%Y-%m-%d %H:%M"))
        }),
        created,
        size: 0,
        locked: false,
        automated,
        error: None,
    };
    update_index(root, |index| index.backups.push(backup.clone())).await?;
    set_active(
        id,
        Some(BackupOperation {
            backup_id: backup_id.clone(),
            kind: "create",
            started: created,
        }),
        &backup_id,
    );

    let (id, root, server_dir, task_backup) = (
        id.to_string(),
        root.to_path_buf(),
        server_dir.to_path_buf(),
        backup_id.clone(),
    );
    tokio::spawn(async move {
        let result = make_archive(&id, &root, &server_dir, &task_backup).await;
        let (size, error) = match result {
            Ok(size) => (size, None),
            Err(error) => {
                tracing::error!(
                    "Backing up local server {id} failed: {error:#}"
                );
                (0, Some(format!("{error:#}")))
            }
        };
        let _ = update_index(&root, |index| {
            if let Some(b) =
                index.backups.iter_mut().find(|b| b.id == task_backup)
            {
                b.size = size;
                b.error = error;
            }
        })
        .await;
        set_active(&id, None, &task_backup);
        if automated {
            prune_automatic(&root).await;
        }
    });
    Ok(backup_id)
}

async fn make_archive(
    id: &str,
    root: &Path,
    server_dir: &Path,
    backup_id: &str,
) -> anyhow::Result<u64> {
    let sup = supervisor();
    let running = sup.state(id) == ServerState::Running;
    if running {
        let _ = sup.send_command(id, "save-off").await;
        let _ = sup.send_command(id, "save-all flush").await;
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let target = archive(root, backup_id)?;
    tokio::fs::create_dir_all(folder(root)).await?;
    let source = server_dir.to_path_buf();
    let partial = target.with_extension("part");
    let out = partial.clone();
    let result =
        tokio::task::spawn_blocking(move || zip_folder(&source, &out)).await;
    if running {
        let _ = sup.send_command(id, "save-on").await;
    }
    result??;
    tokio::fs::rename(&partial, &target).await?;
    Ok(tokio::fs::metadata(&target).await?.len())
}

fn zip_folder(source: &Path, out: &Path) -> anyhow::Result<()> {
    let file = std::fs::File::create(out)?;
    let mut zip = zip::ZipWriter::new(file);
    let deflated = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(1))
        .large_file(true);
    let stored = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(true);
    let mut stack = vec![source.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let name = path
                .strip_prefix(source)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                zip.add_directory(format!("{name}/"), stored)?;
                stack.push(path);
            } else if kind.is_file() {
                if name.ends_with("session.lock") {
                    continue;
                }
                let mut input = match std::fs::File::open(&path) {
                    Ok(file) => file,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                };
                let compressed =
                    [".jar", ".zip", ".mca", ".png", ".gz", ".dat"]
                        .iter()
                        .any(|ext| name.ends_with(ext));
                zip.start_file(
                    name,
                    if compressed { stored } else { deflated },
                )?;
                std::io::copy(&mut input, &mut zip)?;
            }
        }
    }
    zip.finish()?.flush()?;
    Ok(())
}

async fn prune_automatic(root: &Path) {
    let _ = update_index(root, |index| {
        let keep = index.auto.keep;
        let mut automatic: Vec<_> = index
            .backups
            .iter()
            .filter(|b| b.automated && !b.locked)
            .map(|b| (b.created, b.id.clone()))
            .collect();
        automatic.sort();
        let extra = automatic.len().saturating_sub(keep.max(1));
        let remove: HashSet<String> = automatic
            .into_iter()
            .take(extra)
            .map(|(_, id)| id)
            .collect();
        for id in &remove {
            if let Ok(path) = archive(root, id) {
                let _ = std::fs::remove_file(path);
            }
        }
        index.backups.retain(|b| !remove.contains(&b.id));
    })
    .await;
}

pub async fn delete(root: &Path, backup_id: &str) -> anyhow::Result<()> {
    let path = archive(root, backup_id)?;
    update_index(root, |index| index.backups.retain(|b| b.id != backup_id))
        .await?;
    match tokio::fs::remove_file(path).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

pub async fn edit(
    root: &Path,
    backup_id: &str,
    name: Option<String>,
    locked: Option<bool>,
) -> anyhow::Result<()> {
    update_index(root, |index| {
        if let Some(b) = index.backups.iter_mut().find(|b| b.id == backup_id) {
            if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                b.name = name;
            }
            if let Some(locked) = locked {
                b.locked = locked;
            }
        }
    })
    .await?;
    Ok(())
}

pub async fn set_auto(
    root: &Path,
    keep: Option<usize>,
    interval_hours: Option<u32>,
    limit: Option<usize>,
) -> anyhow::Result<()> {
    update_index(root, |index| {
        if let Some(limit) = limit {
            index.limit = limit.clamp(1, MAX_LIMIT);
        }
        if let Some(keep) = keep {
            if index.auto.keep == 0 && keep > 0 {
                index.last_auto = Some(Utc::now());
            }
            index.auto.keep = keep.min(index.limit);
        }
        if let Some(hours) = interval_hours {
            index.auto.interval_hours = hours.clamp(1, 24 * 30);
        }
    })
    .await?;
    Ok(())
}

/// The zip of a backup, for downloading it.
pub async fn path(root: &Path, backup_id: &str) -> anyhow::Result<PathBuf> {
    let path = archive(root, backup_id)?;
    if !tokio::fs::try_exists(&path).await? {
        bail!("This backup isn't finished or doesn't exist");
    }
    Ok(path)
}

/// Replaces the server folder with a backup. The server has to be stopped.
pub async fn restore(
    id: &str,
    root: &Path,
    server_dir: &Path,
    backup_id: &str,
) -> anyhow::Result<()> {
    let source = path(root, backup_id).await?;
    if supervisor().is_busy(id) {
        bail!("Stop the server before restoring a backup");
    }
    set_active(
        id,
        Some(BackupOperation {
            backup_id: backup_id.to_string(),
            kind: "restore",
            started: Utc::now(),
        }),
        backup_id,
    );
    let dest = server_dir.to_path_buf();
    let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let file = std::fs::File::open(&source)?;
        let mut zip = zip::ZipArchive::new(file)
            .context("This backup's file is damaged")?;
        if dest.exists() {
            for entry in std::fs::read_dir(&dest)? {
                let path = entry?.path();
                if path.is_dir() {
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
        }
        std::fs::create_dir_all(&dest)?;
        for i in 0..zip.len() {
            let mut item = zip.by_index(i)?;
            let Some(relative) = item.enclosed_name() else {
                continue;
            };
            let out = dest.join(relative);
            if item.is_dir() {
                std::fs::create_dir_all(&out)?;
                continue;
            }
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut target = std::fs::File::create(&out)?;
            std::io::copy(&mut item, &mut target)?;
        }
        Ok(())
    })
    .await;
    set_active(id, None, backup_id);
    result?
}

/// Makes automatic backups while the server runs, if they are turned on.
pub fn spawn_auto(id: String, root: PathBuf, server_dir: PathBuf) {
    if let Ok(mut running) = AUTO_RUNNING.lock()
        && !running.insert(id.clone())
    {
        return;
    }
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if !supervisor().is_busy(&id) {
                break;
            }
            let index = read_index(&root).await;
            let due = next_auto(&index).is_some_and(|at| at <= Utc::now());
            if due && supervisor().state(&id) == ServerState::Running {
                let _ = update_index(&root, |index| {
                    index.last_auto = Some(Utc::now());
                })
                .await;
                if let Err(error) =
                    create(&id, &root, &server_dir, None, true).await
                {
                    tracing::warn!(
                        "Automatic backup of {id} failed: {error:#}"
                    );
                }
            }
        }
        if let Ok(mut running) = AUTO_RUNNING.lock() {
            running.remove(&id);
        }
    });
}
