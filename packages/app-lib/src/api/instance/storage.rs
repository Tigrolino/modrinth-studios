//! How much disk space each instance uses, for Settings → Storage.

use crate::state::State;
use crate::util::link;
use std::path::Path;

/// Where an instance's space goes, for the Storage page. `other_bytes` is everything not in a named bucket.
#[derive(serde::Serialize, Debug, Clone, Default)]
pub struct StorageBreakdown {
    pub worlds_bytes: u64,
    pub resourcepacks_bytes: u64,
    pub shaderpacks_bytes: u64,
    pub mods_bytes: u64,
    pub replays_bytes: u64,
    pub other_bytes: u64,
}

impl StorageBreakdown {
    pub fn total(&self) -> u64 {
        self.worlds_bytes
            + self.resourcepacks_bytes
            + self.shaderpacks_bytes
            + self.mods_bytes
            + self.replays_bytes
            + self.other_bytes
    }
}

#[derive(serde::Serialize, Debug, Clone)]
pub struct InstanceStorageUsage {
    pub instance_id: String,
    pub name: String,
    pub size_bytes: u64,
    pub breakdown: StorageBreakdown,
}

/// Measures every instance's folder, skipping symlinks so shared or circular links aren't counted.
pub async fn instance_storage_usage() -> crate::Result<Vec<InstanceStorageUsage>>
{
    let state = State::get().await?;
    let instances = crate::state::list_instances(&state.pool).await?;

    // Walk instances concurrently, since the walks are I/O bound.
    let usage =
        futures::future::join_all(instances.into_iter().map(|metadata| {
            let instances_dir = state.directories.instances_dir();
            async move {
                let instance = metadata.instance;
                let full_path = instances_dir.join(&instance.path);
                let breakdown = categorize_instance_dir(&full_path).await;
                let size_bytes = breakdown.total();
                InstanceStorageUsage {
                    instance_id: instance.id,
                    name: instance.name,
                    size_bytes,
                    breakdown,
                }
            }
        }))
        .await;

    Ok(usage)
}

/// The overview bar at the top of the Storage page, in bytes. The segments add up to
/// `total_disk_bytes`; `non_modrinth_bytes` is the remainder of the drive.
#[derive(serde::Serialize, Debug, Clone)]
pub struct SystemStorageOverview {
    pub total_disk_bytes: u64,
    pub free_disk_bytes: u64,
    pub instances_other_bytes: u64,
    pub worlds_bytes: u64,
    pub resourcepacks_bytes: u64,
    pub shaderpacks_bytes: u64,
    pub mods_bytes: u64,
    pub replays_bytes: u64,
    pub non_modrinth_bytes: u64,
}

/// The `(total, available)` space of the disk holding `path`, like `state::dirs`' `get_disk_usage`.
fn disk_totals(path: &Path) -> Option<(u64, u64)> {
    let path = crate::util::io::canonicalize(path).ok()?;
    let disks = sysinfo::Disks::new_with_refreshed_list();

    for disk in &disks {
        if path.starts_with(disk.mount_point()) {
            return Some((disk.total_space(), disk.available_space()));
        }
    }

    None
}

/// Builds the Storage page's system-wide overview bar. Reuses
/// `instance_storage_usage()` rather than re-walking the filesystem a second
/// way, so this never disagrees with what the per-instance list below it
/// shows.
pub async fn system_storage_overview() -> crate::Result<SystemStorageOverview> {
    let state = State::get().await?;

    let instances = instance_storage_usage().await?;

    let mut worlds_bytes = 0u64;
    let mut resourcepacks_bytes = 0u64;
    let mut shaderpacks_bytes = 0u64;
    let mut mods_bytes = 0u64;
    let mut replays_bytes = 0u64;
    let mut instances_other_bytes = 0u64;
    for entry in &instances {
        worlds_bytes += entry.breakdown.worlds_bytes;
        resourcepacks_bytes += entry.breakdown.resourcepacks_bytes;
        shaderpacks_bytes += entry.breakdown.shaderpacks_bytes;
        mods_bytes += entry.breakdown.mods_bytes;
        replays_bytes += entry.breakdown.replays_bytes;
        instances_other_bytes += entry.breakdown.other_bytes;
    }

    let instances_dir = state.directories.instances_dir();
    let (total_disk_bytes, free_disk_bytes) =
        disk_totals(&instances_dir).unwrap_or((0, 0));

    let modrinth_total = worlds_bytes
        + resourcepacks_bytes
        + shaderpacks_bytes
        + mods_bytes
        + replays_bytes
        + instances_other_bytes;

    // `saturating_sub` rather than plain subtraction: `total_disk_bytes`
    // being 0 (disk lookup failed) or a race between the walk above and the
    // disk's live free-space reading could otherwise underflow here.
    let non_modrinth_bytes = total_disk_bytes
        .saturating_sub(free_disk_bytes)
        .saturating_sub(modrinth_total);

    Ok(SystemStorageOverview {
        total_disk_bytes,
        free_disk_bytes,
        instances_other_bytes,
        worlds_bytes,
        resourcepacks_bytes,
        shaderpacks_bytes,
        mods_bytes,
        replays_bytes,
        non_modrinth_bytes,
    })
}

/// `instance_storage_usage()` for one instance. `None` if it doesn't exist.
pub async fn instance_storage_usage_single(
    instance_id: &str,
) -> crate::Result<Option<InstanceStorageUsage>> {
    let state = State::get().await?;
    let Some(metadata) =
        crate::state::get_instance(instance_id, &state.pool).await?
    else {
        return Ok(None);
    };

    let instance = metadata.instance;
    let full_path = state.directories.instances_dir().join(&instance.path);
    let breakdown = categorize_instance_dir(&full_path).await;
    let size_bytes = breakdown.total();

    Ok(Some(InstanceStorageUsage {
        instance_id: instance.id,
        name: instance.name,
        size_bytes,
        breakdown,
    }))
}

/// Iterative (not recursive-async) directory walk — sidesteps the awkward
/// `Box::pin` boilerplate a genuinely recursive `async fn` would need here,
/// and has no risk of stack growth for a very deeply nested folder.
async fn directory_size(root: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];

    while let Some(current) = stack.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(&current).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                // Backstop for links `file_type()` might miss, so shared folders aren't counted.
                if link::is_link(entry.path()).await {
                    continue;
                }
                stack.push(entry.path());
            } else if let Ok(metadata) = entry.metadata().await {
                total += metadata.len();
            }
        }
    }

    total
}

/// Sizes of an instance's top-level folders by bucket (mods, resource packs, shaders, worlds, replays);
/// everything else goes to `other_bytes`. Links are skipped.
async fn categorize_instance_dir(root: &Path) -> StorageBreakdown {
    let mut breakdown = StorageBreakdown::default();

    let Ok(mut entries) = tokio::fs::read_dir(root).await else {
        return breakdown;
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }

        if file_type.is_dir() {
            let path = entry.path();
            if link::is_link(&path).await {
                continue;
            }

            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let size = directory_size(&path).await;
            match name.as_str() {
                "saves" => breakdown.worlds_bytes += size,
                "resourcepacks" => breakdown.resourcepacks_bytes += size,
                "shaderpacks" => breakdown.shaderpacks_bytes += size,
                "mods" => breakdown.mods_bytes += size,
                "replay_recordings" | "flashback" => {
                    breakdown.replays_bytes += size;
                }
                _ => breakdown.other_bytes += size,
            }
        } else if let Ok(metadata) = entry.metadata().await {
            breakdown.other_bytes += metadata.len();
        }
    }

    breakdown
}

/// Copies of the app database made before an update changes it, for Settings → Storage.
/// The newest one is always kept as a safety copy; the rest can be cleaned up.
#[derive(serde::Serialize, Debug, Clone, Default)]
pub struct DatabaseBackups {
    pub count: u64,
    pub total_bytes: u64,
    pub removable_count: u64,
    pub removable_bytes: u64,
    pub folder: String,
}

struct DatabaseBackupFile {
    path: std::path::PathBuf,
    bytes: u64,
    modified: std::time::SystemTime,
}

fn backup_wal_path(path: &Path) -> std::path::PathBuf {
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    std::path::PathBuf::from(wal)
}

/// Every backup in the folder, newest first. Only files the app itself names `app-db-*.db` count.
async fn list_database_backups()
-> crate::Result<(std::path::PathBuf, Vec<DatabaseBackupFile>)> {
    let folder = crate::state::db_backup::app_db_backup_dir()?;
    let mut backups = Vec::new();
    let mut entries = match tokio::fs::read_dir(&folder).await {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok((folder, backups));
        }
        Err(err) => return Err(err.into()),
    };
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("app-db-") || !name.ends_with(".db") {
            continue;
        }
        let metadata = entry.metadata().await?;
        if !metadata.is_file() {
            continue;
        }
        let path = entry.path();
        let wal_bytes = tokio::fs::metadata(backup_wal_path(&path))
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        backups.push(DatabaseBackupFile {
            bytes: metadata.len() + wal_bytes,
            modified: metadata
                .modified()
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
            path,
        });
    }
    backups.sort_by_key(|b| std::cmp::Reverse(b.modified));
    Ok((folder, backups))
}

pub async fn database_backups() -> crate::Result<DatabaseBackups> {
    let (folder, backups) = list_database_backups().await?;
    let removable = backups.iter().skip(1);
    Ok(DatabaseBackups {
        count: backups.len() as u64,
        total_bytes: backups.iter().map(|b| b.bytes).sum(),
        removable_count: removable.clone().count() as u64,
        removable_bytes: removable.map(|b| b.bytes).sum(),
        folder: folder.to_string_lossy().into_owned(),
    })
}

/// Deletes every database backup except the newest. Returns how many bytes were freed.
pub async fn clean_database_backups() -> crate::Result<u64> {
    let (_, backups) = list_database_backups().await?;
    let mut freed = 0;
    for backup in backups.iter().skip(1) {
        for path in [backup.path.clone(), backup_wal_path(&backup.path)] {
            match tokio::fs::remove_file(&path).await {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    tracing::warn!(
                        "Couldn't delete old database backup {}: {err}",
                        path.display()
                    );
                    continue;
                }
            }
        }
        if !backup.path.exists() {
            freed += backup.bytes;
        }
    }
    tracing::info!("Cleaned up old database backups, freed {freed} bytes");
    Ok(freed)
}
