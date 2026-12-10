//! Sylvite: one-time reversion of the removed shared folders feature. Restores a private copy of everything
//! still linked to `shared_profiles/<id>/`, judged from what's linked on disk, so it's safe on every launch.
//! A shared folder's data is only deleted once every member instance is confirmed unlinked; any failure
//! leaves it for the next launch.

use crate::state::State;
use crate::util::link;
use async_walkdir::WalkDir;
use futures::StreamExt;
use std::collections::HashSet;
use std::path::Path;

enum LinkKind {
    Dir,
    File,
}

struct LinkedItem {
    relative_path: &'static str,
    kind: LinkKind,
}

const LINKED_ITEMS: &[LinkedItem] = &[
    LinkedItem {
        relative_path: "saves",
        kind: LinkKind::Dir,
    },
    LinkedItem {
        relative_path: "config",
        kind: LinkKind::Dir,
    },
    LinkedItem {
        relative_path: "resourcepacks",
        kind: LinkKind::Dir,
    },
    LinkedItem {
        relative_path: "options.txt",
        kind: LinkKind::File,
    },
    LinkedItem {
        relative_path: "servers.dat",
        kind: LinkKind::File,
    },
];

const LINK_STATE_FILE_NAME: &str = ".studio-shared-links.json";

#[derive(Default, serde::Deserialize)]
struct LinkState {
    #[serde(default)]
    linked_files: HashSet<String>,
}

async fn read_link_state(instance_full_path: &Path) -> LinkState {
    let Ok(bytes) =
        crate::util::io::read(instance_full_path.join(LINK_STATE_FILE_NAME))
            .await
    else {
        return LinkState::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Best-effort cleanup of the sidecar marker once every file-kind item it
/// tracked has been restored — nothing reads this file once this module's
/// job is done, but leaving it behind in every instance's folder forever
/// would just be silent litter.
async fn remove_link_state(instance_full_path: &Path) {
    let _ = crate::util::io::remove_file(
        instance_full_path.join(LINK_STATE_FILE_NAME),
    )
    .await;
}

/// Restores a private copy of `item`. `Ok(false)` if it wasn't linked, `Err` if restoring failed.
async fn revert_item(
    instance_full_path: &Path,
    item: &LinkedItem,
    link_state: &LinkState,
    state: &State,
) -> crate::Result<bool> {
    let local_path = instance_full_path.join(item.relative_path);

    match item.kind {
        LinkKind::Dir => {
            if !link::is_link(&local_path).await {
                return Ok(false);
            }
            let target = link::read_link_target(&local_path).await?;
            link::remove_link(&local_path).await?;

            if tokio::fs::try_exists(&target).await.unwrap_or(false) {
                copy_dir_recursive(&target, &local_path, state).await?;
            } else {
                crate::util::io::create_dir_all(&local_path).await?;
            }
            Ok(true)
        }
        LinkKind::File => {
            if !link_state.linked_files.contains(item.relative_path) {
                return Ok(false);
            }
            if let Ok(bytes) = tokio::fs::read(&local_path).await {
                tokio::fs::remove_file(&local_path).await.map_err(|e| {
                    anyhow::Error::new(crate::ErrorKind::FSError(format!(
                        "Failed to unlink {}: {e}",
                        local_path.display()
                    )))
                })?;
                tokio::fs::write(&local_path, bytes).await.map_err(|e| {
                    anyhow::Error::new(crate::ErrorKind::FSError(format!(
                        "Failed to restore a private copy of {}: {e}",
                        local_path.display()
                    )))
                })?;
            }
            Ok(true)
        }
    }
}

/// Copied from the removed `api::shared_profile`. Skips symlinks and tolerates files vanishing mid-copy.
async fn copy_dir_recursive(
    source: &Path,
    target: &Path,
    state: &State,
) -> crate::Result<()> {
    crate::util::io::create_dir_all(target).await?;

    let mut walker = WalkDir::new(source);
    while let Some(entry) = walker.next().await {
        let entry = entry.map_err(|error| {
            anyhow::Error::new(crate::ErrorKind::FSError(format!(
                "Failed to read shared folder path: {error}"
            )))
        })?;
        let entry_path = entry.path();
        let relative_path = entry_path.strip_prefix(source)?;
        let target_path = target.join(relative_path);
        let file_type = entry.file_type().await?;

        if file_type.is_dir() {
            crate::util::io::create_dir_all(&target_path).await?;
        } else if file_type.is_file() {
            if let Err(error) = crate::util::fetch::copy(
                &entry_path,
                &target_path,
                &state.io_semaphore,
            )
            .await
            {
                if tokio::fs::try_exists(&entry_path).await.unwrap_or(true) {
                    return Err(error);
                }
                tracing::warn!(
                    "Shared folder reversion: source vanished mid-copy, skipping {}",
                    entry_path.display()
                );
            }
        }
    }

    Ok(())
}

/// Restores every linked item of one instance. `true` only if nothing is left linked afterwards.
async fn revert_instance(
    state: &State,
    instance_id: &str,
    instance_path: &str,
) -> bool {
    let instance_full_path =
        state.directories.instances_dir().join(instance_path);

    crate::state::instances::watcher::unwatch_instance_folder(
        instance_id,
        instance_path,
        &state.file_watcher,
        &state.directories,
    )
    .await;

    let link_state = read_link_state(&instance_full_path).await;
    for item in LINKED_ITEMS {
        if let Err(error) =
            revert_item(&instance_full_path, item, &link_state, state).await
        {
            tracing::warn!(
                "Shared folder reversion: failed to restore '{}' for instance {instance_id}, will retry next launch: {error}",
                item.relative_path
            );
        }
    }
    remove_link_state(&instance_full_path).await;

    crate::state::instances::watcher::watch_instance_folder(
        instance_id,
        instance_path,
        &state.file_watcher,
        &state.directories,
    )
    .await;

    // Re-check reality rather than trusting the loop above — exactly the
    // same "never trust an attempt, only what's actually there" principle
    // the original feature's own reconciliation used.
    let still_linked_dir = {
        let mut any = false;
        for item in LINKED_ITEMS {
            if matches!(item.kind, LinkKind::Dir)
                && link::is_link(instance_full_path.join(item.relative_path))
                    .await
            {
                any = true;
                break;
            }
        }
        any
    };
    let still_linked_file =
        crate::util::io::read(instance_full_path.join(LINK_STATE_FILE_NAME))
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<LinkState>(&bytes).ok())
            .is_some_and(|state| !state.linked_files.is_empty());

    !still_linked_dir && !still_linked_file
}

/// Runs once at startup: reverts every instance still linked to an old shared folder, then removes emptied
/// shared folders. Failures are logged and retried next launch; nothing is ever deleted unsafely.
pub(crate) async fn revert_all(state: &State) {
    let has_table: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'studio_shared_profiles'",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap_or(0);
    if has_table == 0 {
        return;
    }

    let profile_ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM studio_shared_profiles")
            .fetch_all(&state.pool)
            .await
            .unwrap_or_default();
    if profile_ids.is_empty() {
        return;
    }

    tracing::info!(
        "Reverting {} Sylvite shared folder(s) back to private per-instance copies (feature removed)",
        profile_ids.len()
    );

    for profile_id in profile_ids {
        let members: Vec<(String, String)> = sqlx::query_as(
            "SELECT sisp.instance_id, i.path
             FROM studio_instance_shared_profiles sisp
             JOIN instances i ON i.id = sisp.instance_id
             WHERE sisp.shared_profile_id = ?",
        )
        .bind(&profile_id)
        .fetch_all(&state.pool)
        .await
        .unwrap_or_default();

        let mut all_members_clear = true;
        for (instance_id, instance_path) in &members {
            let fully_reverted =
                revert_instance(state, instance_id, instance_path).await;
            if fully_reverted {
                let _ = sqlx::query(
                    "DELETE FROM studio_instance_shared_profiles WHERE instance_id = ?",
                )
                .bind(instance_id)
                .execute(&state.pool)
                .await;
            } else {
                all_members_clear = false;
                tracing::warn!(
                    "Shared folder reversion: instance {instance_id} still has at least one item linked after retrying — its shared folder's data will be kept and this will be retried next launch"
                );
            }
        }

        if !all_members_clear {
            continue;
        }

        // Re-confirm from the database (not the `members` list above, which
        // could be stale if something else touched this profile
        // concurrently) that nothing still references this shared folder
        // before deleting its actual data.
        let remaining: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM studio_instance_shared_profiles WHERE shared_profile_id = ?",
        )
        .bind(&profile_id)
        .fetch_one(&state.pool)
        .await
        .unwrap_or(1);
        if remaining != 0 {
            continue;
        }

        let shared_dir = state.directories.shared_profile_dir(&profile_id);
        if let Err(error) = crate::util::io::remove_dir_all(&shared_dir).await
            && tokio::fs::try_exists(&shared_dir).await.unwrap_or(false)
        {
            tracing::warn!(
                "Shared folder reversion: every instance was detached, but couldn't remove the now-unused shared data at {}: {error}",
                shared_dir.display()
            );
            continue;
        }

        let _ = sqlx::query("DELETE FROM studio_shared_profiles WHERE id = ?")
            .bind(&profile_id)
            .execute(&state.pool)
            .await;
    }
}
