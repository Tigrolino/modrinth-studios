//! Sylvite addition: a marker file with the instance's id in each instance folder, so a folder renamed
//! outside the app is matched back to its instance.

use crate::state::State;
use crate::state::instances::adapters::sqlite::instance_rows;
use crate::util::io;
use std::collections::HashSet;
use std::path::Path;

const INSTANCE_MARKER_FILE_NAME: &str = ".modrinth-studio-instance.json";

#[derive(serde::Serialize, serde::Deserialize)]
struct InstanceMarker {
    id: String,
}

/// Writes (or overwrites) the marker file for `instance_id` inside
/// `instance_dir`. Best-effort and silent on failure — this is a
/// convenience against one specific external-rename scenario, not
/// something instance creation or startup should ever be blocked by.
pub(crate) async fn write_instance_marker(
    instance_dir: &Path,
    instance_id: &str,
) {
    let marker = InstanceMarker {
        id: instance_id.to_string(),
    };
    let Ok(json) = serde_json::to_vec_pretty(&marker) else {
        return;
    };
    if let Err(e) =
        io::write(instance_dir.join(INSTANCE_MARKER_FILE_NAME), &json).await
    {
        tracing::warn!(
            "Failed to write instance marker for {instance_id}: {e}"
        );
    }
}

async fn read_instance_marker_id(instance_dir: &Path) -> Option<String> {
    let bytes = tokio::fs::read(instance_dir.join(INSTANCE_MARKER_FILE_NAME))
        .await
        .ok()?;
    let marker: InstanceMarker = serde_json::from_slice(&bytes).ok()?;
    Some(marker.id)
}

/// Runs once at startup, before the file watcher. Writes missing marker files, then points instances whose
/// folder is missing at an unknown folder carrying their marker. Folders without a matching marker are left alone.
pub(crate) async fn reconcile_instance_paths(
    state: &State,
) -> crate::Result<()> {
    let instances_dir = state.directories.instances_dir();
    let tracked = instance_rows::list_instances(&state.pool).await?;

    // Sylvite addition: check every instance concurrently, and only write markers that are missing.
    let checked = futures::future::join_all(tracked.iter().map(|instance| {
        let instances_dir = &instances_dir;
        async move {
            let full_path = instances_dir.join(&instance.path);
            let exists = tokio::fs::metadata(&full_path).await.is_ok();
            if exists {
                let already_correct =
                    read_instance_marker_id(&full_path).await.as_deref()
                        == Some(instance.id.as_str());
                if !already_correct {
                    write_instance_marker(&full_path, &instance.id).await;
                }
            }
            (instance.clone(), exists)
        }
    }))
    .await;

    let mut missing = Vec::new();
    let mut tracked_paths: HashSet<String> = HashSet::new();
    for (instance, exists) in checked {
        tracked_paths.insert(instance.path.clone());
        if !exists {
            missing.push(instance);
        }
    }

    if missing.is_empty() {
        return Ok(());
    }

    let Ok(mut entries) = tokio::fs::read_dir(&instances_dir).await else {
        return Ok(());
    };

    while let Ok(Some(entry)) = entries.next_entry().await {
        if missing.is_empty() {
            break;
        }

        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }

        let path = entry.path();
        let Some(folder_name) = path.file_name().and_then(|n| n.to_str())
        else {
            continue;
        };
        if tracked_paths.contains(folder_name) {
            continue;
        }

        let Some(marker_id) = read_instance_marker_id(&path).await else {
            continue;
        };
        let Some(position) =
            missing.iter().position(|instance| instance.id == marker_id)
        else {
            continue;
        };

        let instance = missing.remove(position);
        tracing::info!(
            "Instance '{}' ({}) appears to have been renamed on disk from '{}' to '{folder_name}' — updating its tracked path and name",
            instance.name,
            instance.id,
            instance.path,
        );

        // Sylvite addition: the name follows the renamed folder too.
        if let Err(e) = instance_rows::update_instance_path_and_name(
            &instance.id,
            folder_name,
            folder_name,
            &state.pool,
        )
        .await
        {
            tracing::warn!(
                "Failed to update tracked path for renamed instance {}: {e}",
                instance.id
            );
            continue;
        }

        tracked_paths.insert(folder_name.to_string());

        crate::state::instances::watcher::watch_instance_folder(
            &instance.id,
            folder_name,
            &state.file_watcher,
            &state.directories,
        )
        .await;

        let _ = crate::event::emit::emit_instance(
            &instance.id,
            crate::event::InstancePayloadType::Edited,
        )
        .await;
    }

    Ok(())
}
