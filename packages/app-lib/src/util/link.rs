//! Sylvite addition: linking helpers, kept so `shared_folder_reversion` can find and undo old links.
//! Directories use a junction on Windows (no admin needed) or a symlink elsewhere; files use hard links.
//! Removing a link never touches the data it points to.

use std::path::{Path, PathBuf};

/// True if `path` is currently a link created by this module (a directory
/// junction/symlink, or a hard-linked file) rather than a real, private
/// folder/file — used to decide whether an instance is already sharing
/// before linking/unlinking it.
pub async fn is_link(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref().to_path_buf();
    tokio::task::spawn_blocking(move || is_link_sync(&path))
        .await
        .unwrap_or(false)
}

fn is_link_sync(path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if metadata.file_type().is_symlink() {
        return true;
    }
    // Windows note: `is_symlink()` already covers junctions on current Rust
    // (both are surfaced as reparse points), but check the raw attribute too
    // as a defensive fallback in case that ever changes — cheap and can only
    // ever turn a false negative into a correct `true`.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Where a directory link at `path` points.
pub async fn read_link_target(
    path: impl AsRef<Path>,
) -> crate::Result<PathBuf> {
    let path = path.as_ref();
    tokio::fs::read_link(path).await.map_err(|e| {
        anyhow::Error::new(crate::ErrorKind::FSError(format!(
            "Failed to resolve shared folder link at {}: {e}",
            path.display()
        )))
    })
}

/// Removes a directory junction/symlink or hard-linked file left over from
/// the old shared-folder feature at `path` — only the link/reparse point/hard
/// link entry itself, never the shared data on the other end of it. Does
/// nothing (returns `Ok`) if `path` doesn't exist.
pub async fn remove_link(path: impl AsRef<Path>) -> crate::Result<()> {
    let path = path.as_ref().to_path_buf();
    tokio::task::spawn_blocking(move || remove_link_sync(&path))
        .await
        .map_err(|e| {
            anyhow::anyhow!("shared folder unlink task panicked: {e}")
        })??;
    Ok(())
}

fn remove_link_sync(path: &Path) -> crate::Result<()> {
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(());
    }

    let is_dir_link = {
        #[cfg(windows)]
        {
            // A junction reports as a directory; `remove_dir` removes only the link.
            path.is_dir()
        }
        #[cfg(not(windows))]
        {
            false
        }
    };

    let result = if is_dir_link {
        std::fs::remove_dir(path)
    } else {
        std::fs::remove_file(path)
    };

    result.map_err(|e| {
        anyhow::Error::new(crate::ErrorKind::FSError(format!(
            "Failed to remove shared folder link at {}: {e}",
            path.display()
        )))
    })
}
