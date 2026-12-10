//! App-only commands: backgrounds, icons and thin wrappers for Sylvite-only features.

use crate::api::Result;
use tauri::{Manager, Runtime};

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("studio")
        .invoke_handler(tauri::generate_handler![
            studio_set_background_images,
            studio_set_background_folder,
            studio_set_background_videos,
            studio_set_background_video_folder,
            studio_set_app_icon,
            studio_set_splash_background,
            studio_set_generated_app_icon,
            studio_apply_pinned_icon,
            studio_instance_storage_usage,
            studio_instance_storage_usage_single,
            studio_system_storage_overview,
            studio_database_backups,
            studio_clean_database_backups
        ])
        .build()
}

async fn copy_into_studio_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
    source_path: &str,
    dest_stem: &str,
) -> Result<String> {
    let config_dir = app.path().app_config_dir()?;
    let studio_dir = config_dir.join("studio");
    tokio::fs::create_dir_all(&studio_dir).await?;

    let source = std::path::PathBuf::from(source_path);
    let extension =
        source.extension().and_then(|e| e.to_str()).unwrap_or("png");

    // A unique name per copy, so the webview never serves a cached older image at the same URL.
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dest = studio_dir.join(format!("{dest_stem}-{unique}.{extension}"));

    tokio::fs::copy(&source, &dest).await?;

    // Best-effort cleanup of this stem's earlier copies (background-*/
    // icon-*) so repeatedly changing the image doesn't pile up files in the
    // config dir forever. A cleanup failure here must never fail the
    // command — the new image is already safely in place either way.
    if let Ok(mut entries) = tokio::fs::read_dir(&studio_dir).await {
        let prefix = format!("{dest_stem}-");
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path == dest {
                continue;
            }
            let is_old_copy = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix));
            if is_old_copy {
                let _ = tokio::fs::remove_file(&path).await;
            }
        }
    }

    Ok(dest.to_string_lossy().into_owned())
}

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

fn is_image_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        IMAGE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())
    })
}

const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mov", "m4v"];

fn is_video_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        VIDEO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())
    })
}

/// A fresh `$APPCONFIG/studio/<root_name>/<unique>/` folder, after removing earlier batches under that root.
/// Images and videos use separate roots so each pool survives the other being picked.
async fn fresh_batch_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
    root_name: &str,
) -> Result<std::path::PathBuf> {
    let config_dir = app.path().app_config_dir()?;
    let root = config_dir.join("studio").join(root_name);
    if root.exists() {
        // Best-effort: failing to clean up old batches must never block
        // setting the new one.
        let _ = tokio::fs::remove_dir_all(&root).await;
    }

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let batch_dir = root.join(unique.to_string());
    tokio::fs::create_dir_all(&batch_dir).await?;
    Ok(batch_dir)
}

async fn fresh_backgrounds_batch_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<std::path::PathBuf> {
    fresh_batch_dir(app, "backgrounds").await
}

async fn fresh_video_batch_dir<R: Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<std::path::PathBuf> {
    fresh_batch_dir(app, "background-videos").await
}

async fn copy_images_into(
    batch_dir: &std::path::Path,
    sources: &[std::path::PathBuf],
) -> Result<Vec<String>> {
    let mut dest_paths = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        let extension =
            source.extension().and_then(|e| e.to_str()).unwrap_or("png");
        let dest = batch_dir.join(format!("{index}.{extension}"));
        tokio::fs::copy(source, &dest).await?;
        dest_paths.push(dest.to_string_lossy().into_owned());
    }
    Ok(dest_paths)
}

/// Copies picked images into a fresh backgrounds batch (inside the asset scope) and returns their paths.
#[tauri::command]
pub async fn studio_set_background_images<R: Runtime>(
    app: tauri::AppHandle<R>,
    source_paths: Vec<String>,
) -> Result<Vec<String>> {
    let sources: Vec<std::path::PathBuf> = source_paths
        .into_iter()
        .map(std::path::PathBuf::from)
        .filter(|path| is_image_file(path))
        .collect();
    let batch_dir = fresh_backgrounds_batch_dir(&app).await?;
    copy_images_into(&batch_dir, &sources).await
}

/// Like `studio_set_background_images`, for every image directly inside a folder.
#[tauri::command]
pub async fn studio_set_background_folder<R: Runtime>(
    app: tauri::AppHandle<R>,
    folder_path: String,
) -> Result<Vec<String>> {
    let folder = std::path::PathBuf::from(&folder_path);
    let mut sources = Vec::new();
    let mut entries = tokio::fs::read_dir(&folder).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_file() && is_image_file(&path) {
            sources.push(path);
        }
    }
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    // Stable, predictable order for "loop" mode — otherwise this would follow
    // whatever arbitrary order the OS's directory listing happens to return.
    sources.sort();

    let batch_dir = fresh_backgrounds_batch_dir(&app).await?;
    copy_images_into(&batch_dir, &sources).await
}

/// Same idea as `studio_set_background_images`, but for one or more
/// user-picked video files, copied into their own
/// `$APPCONFIG/studio/background-videos/` batch (kept entirely separate from
/// the image pool's folder — see `fresh_batch_dir`'s doc comment for why).
#[tauri::command]
pub async fn studio_set_background_videos<R: Runtime>(
    app: tauri::AppHandle<R>,
    source_paths: Vec<String>,
) -> Result<Vec<String>> {
    let sources: Vec<std::path::PathBuf> = source_paths
        .into_iter()
        .map(std::path::PathBuf::from)
        .filter(|path| is_video_file(path))
        .collect();
    let batch_dir = fresh_video_batch_dir(&app).await?;
    copy_images_into(&batch_dir, &sources).await
}

/// Like `studio_set_background_folder`, for videos.
#[tauri::command]
pub async fn studio_set_background_video_folder<R: Runtime>(
    app: tauri::AppHandle<R>,
    folder_path: String,
) -> Result<Vec<String>> {
    let folder = std::path::PathBuf::from(&folder_path);
    let mut sources = Vec::new();
    let mut entries = tokio::fs::read_dir(&folder).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_file() && is_video_file(&path) {
            sources.push(path);
        }
    }
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    sources.sort();

    let batch_dir = fresh_video_batch_dir(&app).await?;
    copy_images_into(&batch_dir, &sources).await
}

/// Copies a picked app icon into `$APPCONFIG/studio/` (inside the asset scope, safe from the original moving).
#[tauri::command]
pub async fn studio_set_app_icon<R: Runtime>(
    app: tauri::AppHandle<R>,
    source_path: String,
) -> Result<String> {
    copy_into_studio_dir(&app, &source_path, "icon").await
}

/// Copies a picked startup background into `$APPCONFIG/studio/`.
#[tauri::command]
pub async fn studio_set_splash_background<R: Runtime>(
    app: tauri::AppHandle<R>,
    source_path: String,
) -> Result<String> {
    copy_into_studio_dir(&app, &source_path, "splash-background").await
}

/// Writes the accent-tinted icon to `$APPCONFIG/studio/` under a fresh name, since Windows caches taskbar icons by path.
#[tauri::command]
pub async fn studio_set_generated_app_icon<R: Runtime>(
    app: tauri::AppHandle<R>,
    bytes: Vec<u8>,
) -> Result<String> {
    let config_dir = app.path().app_config_dir()?;
    let studio_dir = config_dir.join("studio");
    tokio::fs::create_dir_all(&studio_dir).await?;

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dest = studio_dir.join(format!("generated-icon-{unique}.png"));
    tokio::fs::write(&dest, &bytes).await?;

    if let Ok(mut entries) = tokio::fs::read_dir(&studio_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path == dest {
                continue;
            }
            let is_old_copy = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("generated-icon-"));
            if is_old_copy {
                let _ = tokio::fs::remove_file(&path).await;
            }
        }
    }

    Ok(dest.to_string_lossy().into_owned())
}

/// Applies `bytes` (an `.ico`) to taskbar and Start menu shortcuts of this app. Windows only.
#[tauri::command]
pub async fn studio_apply_pinned_icon<R: Runtime>(
    app: tauri::AppHandle<R>,
    bytes: Vec<u8>,
) -> Result<String> {
    #[cfg(windows)]
    {
        let config_dir = app.path().app_config_dir()?;
        let studio_dir = config_dir.join("studio");
        let summary =
            crate::api::studio_pinned_icon_windows::apply_pinned_icon(
                &studio_dir,
                bytes,
            )?;
        Ok(summary)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, bytes);
        Ok("not windows, no-op".to_string())
    }
}

/// Instance sizes for Settings → Storage.
#[tauri::command]
pub async fn studio_instance_storage_usage()
-> Result<Vec<theseus::instance::InstanceStorageUsage>> {
    Ok(theseus::instance::instance_storage_usage().await?)
}

/// One instance's size, for the instance header.
#[tauri::command]
pub async fn studio_instance_storage_usage_single(
    instance_id: String,
) -> Result<Option<theseus::instance::InstanceStorageUsage>> {
    Ok(theseus::instance::instance_storage_usage_single(&instance_id).await?)
}

/// Sylvite addition: backs the Storage page's Steam-style overview
/// bar at the top — see `theseus::instance::system_storage_overview()` for
/// how the segments are actually computed.
#[tauri::command]
pub async fn studio_system_storage_overview()
-> Result<theseus::instance::SystemStorageOverview> {
    Ok(theseus::instance::system_storage_overview().await?)
}

#[tauri::command]
pub async fn studio_database_backups()
-> Result<theseus::instance::DatabaseBackups> {
    Ok(theseus::instance::database_backups().await?)
}

#[tauri::command]
pub async fn studio_clean_database_backups() -> Result<u64> {
    Ok(theseus::instance::clean_database_backups().await?)
}
