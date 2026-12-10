//! Sylvite addition: renaming an instance in the app renames its folder too. The marker file moves along,
//! so a later rename in Explorer is still recognised.

use super::create_instance::resolve_instance_path;
use crate::state::State;
use crate::state::instances::adapters::sqlite::instance_rows;
use crate::state::instances::watcher;

/// Renames the instance's folder to match `new_name`, resolved like a new instance's folder. Fails without
/// changing anything if the instance is running or the rename fails; the caller should then stop the edit.
pub(crate) async fn rename_instance_folder_for_name_change(
    instance_id: &str,
    new_name: &str,
    state: &State,
) -> crate::Result<()> {
    let Some(instance) =
        instance_rows::get_instance_by_id(instance_id, &state.pool).await?
    else {
        return Ok(());
    };

    let running = state
        .process_manager
        .get_all()
        .into_iter()
        .any(|process| process.instance_id == instance_id);
    if running {
        return Err(crate::ErrorKind::InputError(
            "Can't rename this instance's folder while it's running — stop it first."
                .to_string(),
        )
        .into());
    }

    let (new_path, new_full_path) =
        resolve_instance_path(new_name, None, Some(instance_id), state).await?;

    if new_path == instance.path {
        // Sanitizes/collision-resolves to the exact folder name it already
        // has (e.g. renaming "Final Station" to "final station" — Modrinth
        // doesn't distinguish those on disk either way) — nothing to move.
        return Ok(());
    }

    let old_path = instance.path;
    let old_full_path = state.directories.instances_dir().join(&old_path);

    // Stop watching first: on Windows the watcher's handle blocks the rename.
    watcher::unwatch_instance_folder(
        instance_id,
        &old_path,
        &state.file_watcher,
        &state.directories,
    )
    .await;

    // Sylvite addition: retry briefly, since the watch handle may not be released at once.
    let mut last_err = None;
    let mut renamed = false;
    for attempt in 0..5u32 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(
                150 * u64::from(attempt),
            ))
            .await;
        }
        match crate::util::io::rename_or_move(&old_full_path, &new_full_path)
            .await
        {
            Ok(()) => {
                renamed = true;
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }

    if !renamed {
        // The rename didn't happen — re-establish the watch we just dropped
        // so a failed rename doesn't also silently stop live-update
        // tracking for this instance until the next launch.
        watcher::watch_instance_folder(
            instance_id,
            &old_path,
            &state.file_watcher,
            &state.directories,
        )
        .await;
        // last_err is always Some here — the loop above only exits with
        // renamed still false after every attempt has recorded an error.
        return Err(last_err
            .expect("rename retry loop always records an error on failure")
            .into());
    }

    instance_rows::update_instance_path(instance_id, &new_path, &state.pool)
        .await?;

    watcher::watch_instance_folder(
        instance_id,
        &new_path,
        &state.file_watcher,
        &state.directories,
    )
    .await;

    Ok(())
}
