//! Modrinth Studios addition: file access for the hosting panel's file
//! manager, limited to one server's own folder.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail};
use serde::Serialize;

use super::server_folder;

#[derive(Serialize, Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    /// Path from the server folder, starting with `/`.
    pub path: String,
    pub is_file: bool,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: i64,
    pub created: i64,
}

/// Turns a panel path like `/plugins/x.jar` into a real path inside the
/// server folder, refusing anything that would leave it.
pub async fn resolve(id: &str, path: &str) -> crate::Result<PathBuf> {
    let mut out = server_folder(id).await?;
    for component in
        Path::new(path.trim_start_matches(['/', '\\'])).components()
    {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => bail!("That path is outside the server's folder"),
        }
    }
    Ok(out)
}

fn panel_path(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let joined = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/");
    format!("/{joined}")
}

fn seconds(time: std::io::Result<std::time::SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

async fn entry(root: &Path, path: &Path) -> crate::Result<FileEntry> {
    let meta = tokio::fs::metadata(path).await?;
    Ok(FileEntry {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        path: panel_path(root, path),
        is_file: meta.is_file(),
        size: if meta.is_file() { meta.len() } else { 0 },
        modified: seconds(meta.modified()),
        created: seconds(meta.created()),
    })
}

pub async fn list(id: &str, path: &str) -> crate::Result<Vec<FileEntry>> {
    let root = server_folder(id).await?;
    let dir = resolve(id, path).await?;
    let mut entries = tokio::fs::read_dir(&dir)
        .await
        .with_context(|| format!("Couldn't open {path}"))?;
    let mut out = Vec::new();
    while let Some(item) = entries.next_entry().await? {
        if let Ok(e) = entry(&root, &item.path()).await {
            out.push(e);
        }
    }
    out.sort_by(|a, b| {
        a.is_file
            .cmp(&b.is_file)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

pub async fn stat(id: &str, path: &str) -> crate::Result<FileEntry> {
    let root = server_folder(id).await?;
    entry(&root, &resolve(id, path).await?).await
}

pub async fn read(id: &str, path: &str) -> crate::Result<Vec<u8>> {
    let file = resolve(id, path).await?;
    tokio::fs::read(&file)
        .await
        .with_context(|| format!("Couldn't read {path}"))
}

pub async fn write(id: &str, path: &str, bytes: &[u8]) -> crate::Result<()> {
    let file = resolve(id, path).await?;
    if let Some(parent) = file.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&file, bytes)
        .await
        .with_context(|| format!("Couldn't save {path}"))?;
    Ok(())
}

/// Copies a file from elsewhere on this PC into the server, for uploads.
pub async fn copy_in(id: &str, path: &str, source: &Path) -> crate::Result<()> {
    let file = resolve(id, path).await?;
    if let Some(parent) = file.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::copy(source, &file)
        .await
        .with_context(|| format!("Couldn't upload to {path}"))?;
    Ok(())
}

pub async fn create_folder(id: &str, path: &str) -> crate::Result<()> {
    tokio::fs::create_dir_all(resolve(id, path).await?).await?;
    Ok(())
}

pub async fn rename(id: &str, from: &str, to: &str) -> crate::Result<()> {
    let source = resolve(id, from).await?;
    let target = resolve(id, to).await?;
    if source == server_folder(id).await? {
        bail!("The server's folder itself can't be moved");
    }
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::rename(&source, &target)
        .await
        .with_context(|| format!("Couldn't move {from} to {to}"))?;
    Ok(())
}

pub async fn delete(id: &str, paths: &[String]) -> crate::Result<()> {
    let root = server_folder(id).await?;
    for path in paths {
        let target = resolve(id, path).await?;
        if target == root {
            bail!("The server's folder itself can't be deleted here");
        }
        let meta = match tokio::fs::symlink_metadata(&target).await {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if meta.is_dir() {
            tokio::fs::remove_dir_all(&target).await?;
        } else {
            tokio::fs::remove_file(&target).await?;
        }
    }
    Ok(())
}

/// Unpacks a `.zip` into the folder it is in.
pub async fn unzip(id: &str, path: &str) -> crate::Result<()> {
    let archive = resolve(id, path).await?;
    let dest = archive
        .parent()
        .map(Path::to_path_buf)
        .context("Nowhere to unpack to")?;
    tokio::task::spawn_blocking(move || -> crate::Result<()> {
        let file = std::fs::File::open(&archive)?;
        let mut zip = zip::ZipArchive::new(file)
            .context("Only .zip files can be unpacked")?;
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
    .await??;
    Ok(())
}

/// Packs `names` from folder `parent` into the zip `target`.
pub async fn zip(
    id: &str,
    parent: &str,
    names: &[String],
    target: &str,
) -> crate::Result<String> {
    let base = resolve(id, parent).await?;
    let out = resolve(id, target).await?;
    let root = server_folder(id).await?;
    let mut sources = Vec::new();
    for name in names {
        sources.push(resolve(id, &format!("{parent}/{name}")).await?);
    }
    let out_clone = out.clone();
    tokio::task::spawn_blocking(move || -> crate::Result<()> {
        use std::io::Write as _;
        let file = std::fs::File::create(&out_clone)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut stack = sources;
        while let Some(path) = stack.pop() {
            if path == out_clone {
                continue;
            }
            let name = path
                .strip_prefix(&base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                zip.add_directory(format!("{name}/"), options)?;
                for child in std::fs::read_dir(&path)? {
                    stack.push(child?.path());
                }
            } else {
                zip.start_file(name, options)?;
                let bytes = std::fs::read(&path)?;
                zip.write_all(&bytes)?;
            }
        }
        zip.finish()?;
        Ok(())
    })
    .await??;
    Ok(panel_path(&root, &out))
}

/// Total size of the server folder in bytes.
pub async fn folder_size(id: &str) -> crate::Result<u64> {
    let root = server_folder(id).await?;
    Ok(tokio::task::spawn_blocking(move || {
        let mut total = 0;
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                match entry.metadata() {
                    Ok(meta) if meta.is_dir() => stack.push(entry.path()),
                    Ok(meta) => total += meta.len(),
                    Err(_) => {}
                }
            }
        }
        total
    })
    .await?)
}
