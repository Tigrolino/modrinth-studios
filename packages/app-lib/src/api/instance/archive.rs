//! Archived instances. Every archived instance shares one pack file under `<config dir>/archive/`,
//! where each distinct file is stored once with zstd. Nothing is lost: files keep their bytes, paths and
//! modified times, and every new piece is read back and checked against its SHA-256 before the instance's
//! copy is deleted. Pieces it shares with other archived instances are checked the same way, and the
//! folder is compared with what was packed right before it's deleted, so nothing added in the meantime
//! is lost. The index is written twice, so one damaged copy can't lose the archive. The instance's
//! database rows move into the archive in one transaction, so the Modrinth app, which shares the
//! database, never sees a half-empty instance.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use tokio::sync::Mutex;

use crate::ErrorKind;
use crate::event::emit::{emit_instance, emit_loading, init_loading};
use crate::event::{InstancePayloadType, LoadingBarId, LoadingBarType};
use crate::state::State;
use crate::state::instances::adapters::sqlite::instance_rows;

const ARCHIVE_DIR: &str = "archive";
/// An instance folder is renamed to this (plus the instance id) before its database rows are removed,
/// so nothing can write into it any more, and so an interrupted archive can be undone on the next start.
const STAGING_PREFIX: &str = ".sylvite-archiving-";
const MARKER_FILE: &str = ".modrinth-studio-instance.json";
const INDEX_FILE: &str = "index.json";
/// A second copy of the index, written right after it, used if the index can't be read.
const BACKUP_INDEX_FILE: &str = "index.json.bak";
/// Files up to this size are compressed in memory, many at once; bigger ones
/// are streamed one at a time.
const IN_MEMORY_LIMIT: u64 = 64 * 1024 * 1024;
/// How much raw data is compressed at once before it's written out.
const BATCH_BYTES: u64 = 256 * 1024 * 1024;
const ZSTD_LEVEL: i32 = 3;
/// Rows that only make sense while the instance is around.
const SKIPPED_TABLES: [&str; 4] = [
    "processes",
    "install_jobs",
    "install_job_requests",
    "store_operations",
];

static ARCHIVE_LOCK: Mutex<()> = Mutex::const_new(());

/// Instances being archived or restored right now. Nothing may launch or
/// change them until they're done.
static BUSY: std::sync::LazyLock<std::sync::Mutex<HashMap<String, BusyKind>>> =
    std::sync::LazyLock::new(Default::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusyKind {
    Archiving,
    Restoring,
}

/// Whether an instance is being archived or restored right now.
pub fn archive_busy(instance_id: &str) -> Option<BusyKind> {
    BUSY.lock().ok()?.get(instance_id).copied()
}

/// The error to show when something tries to use an instance that's being
/// archived or restored.
pub(crate) fn ensure_not_archive_busy(instance_id: &str) -> crate::Result<()> {
    match archive_busy(instance_id) {
        Some(BusyKind::Archiving) => Err(input_error(
            "This instance is being archived. Wait until it's done, then restore it from the library to play it",
        )),
        Some(BusyKind::Restoring) => Err(input_error(
            "This instance is still being restored. It can be played once it's done",
        )),
        None => Ok(()),
    }
}

struct BusyGuard(String);

impl BusyGuard {
    fn claim(instance_id: &str, kind: BusyKind) -> crate::Result<Self> {
        let mut busy = BUSY
            .lock()
            .map_err(|_| input_error("The archive is unavailable right now"))?;
        if busy.contains_key(instance_id) {
            return Err(input_error(
                "This instance is already being archived or restored",
            ));
        }
        busy.insert(instance_id.to_string(), kind);
        Ok(Self(instance_id.to_string()))
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if let Ok(mut busy) = BUSY.lock() {
            busy.remove(&self.0);
        }
    }
}

/// Reports how far an archive or restore is, as a bar in the download
/// manager.
struct Progress {
    bar: Option<std::sync::Arc<LoadingBarId>>,
    sent: std::sync::Mutex<f64>,
}

impl Progress {
    #[cfg(test)]
    fn none() -> Self {
        Self {
            bar: None,
            sent: std::sync::Mutex::new(0.0),
        }
    }

    async fn start(bar_type: LoadingBarType, title: &str) -> Self {
        let bar = init_loading(bar_type, 100.0, title)
            .await
            .ok()
            .map(std::sync::Arc::new);
        Self {
            bar,
            sent: std::sync::Mutex::new(0.0),
        }
    }

    /// Moves the bar to `fraction` (0 to 1) of the way, never backwards.
    fn set(&self, fraction: f64) {
        let Some(bar) = &self.bar else {
            return;
        };
        let Ok(mut sent) = self.sent.lock() else {
            return;
        };
        let target = fraction.clamp(0.0, 1.0) * 100.0;
        if target > *sent {
            let _ = emit_loading(bar, target - *sent, None);
            *sent = target;
        }
    }

    fn phase(&self, start: f64, span: f64, total: u64) -> Phase<'_> {
        Phase {
            progress: self,
            start,
            span,
            total: total.max(1),
            done: AtomicU64::new(0),
        }
    }
}

/// One step of an archive or restore, counted in bytes.
struct Phase<'a> {
    progress: &'a Progress,
    start: f64,
    span: f64,
    total: u64,
    done: AtomicU64,
}

impl Phase<'_> {
    fn add(&self, bytes: u64) {
        let done = self.done.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.progress
            .set(self.start + self.span * (done as f64 / self.total as f64));
    }

    fn finish(&self) {
        self.progress.set(self.start + self.span);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
struct Blob {
    offset: u64,
    stored: u64,
    size: u64,
    compressed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct FileEntry {
    path: String,
    hash: String,
    size: u64,
    #[serde(default)]
    modified_ms: Option<i64>,
    #[serde(default)]
    readonly: bool,
    /// Where the file was a link to, if it was one. Its contents are stored
    /// either way, so nothing depends on the link's target still existing.
    #[serde(default)]
    link: Option<String>,
}

/// A link to a folder, or a link whose target was already gone.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct LinkEntry {
    path: String,
    target: String,
    dir: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct TableRows {
    table: String,
    columns: Vec<String>,
    /// Each value as an SQL literal, exactly as SQLite's `quote()` wrote it.
    rows: Vec<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ArchivedInstance {
    id: String,
    folder: String,
    archived_at: DateTime<Utc>,
    size: u64,
    /// The instance as the library shows it.
    metadata: serde_json::Value,
    files: Vec<FileEntry>,
    dirs: Vec<String>,
    #[serde(default)]
    links: Vec<LinkEntry>,
    tables: Vec<TableRows>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
struct Index {
    /// The pack file in the archive folder; a new one is made when it's
    /// compacted.
    #[serde(default)]
    pack: String,
    /// How long the pack is; anything after this is an unfinished write.
    #[serde(default)]
    pack_len: u64,
    #[serde(default)]
    blobs: HashMap<String, Blob>,
    #[serde(default)]
    instances: BTreeMap<String, ArchivedInstance>,
}

/// An archived instance, for the library.
#[derive(Serialize, Clone, Debug)]
pub struct ArchivedSummary {
    /// The key in the archive. The instance's own id, unless that instance
    /// was archived more than once.
    pub id: String,
    pub instance_id: String,
    /// Whether an instance with the same id is in the library right now.
    pub in_library: bool,
    pub archived_at: DateTime<Utc>,
    /// How big the instance was.
    pub size: u64,
    pub metadata: serde_json::Value,
}

/// What a restore couldn't bring back exactly.
#[derive(Serialize, Clone, Debug, Default)]
pub struct RestoreReport {
    /// Links (shortcuts to other places) that couldn't be recreated. What
    /// they pointed to is untouched; only the shortcut itself is missing.
    pub links_not_restored: Vec<String>,
}

/// How much space the archive saves.
#[derive(Serialize, Clone, Debug)]
pub struct ArchiveStats {
    pub instances: usize,
    /// What the archived instances would take up as normal folders.
    pub original_bytes: u64,
    /// What the archive file takes up.
    pub archive_bytes: u64,
    /// The folder the archive is in.
    pub folder: PathBuf,
}

async fn archive_dir() -> crate::Result<PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.config_dir.join(ARCHIVE_DIR))
}

/// A key for a new archive entry that never replaces an existing one.
fn free_key(index: &Index, instance_id: &str) -> String {
    if !index.instances.contains_key(instance_id) {
        return instance_id.to_string();
    }
    let stamp = Utc::now().timestamp_millis();
    (0..)
        .map(|n| format!("{instance_id}~archived-{stamp}-{n}"))
        .find(|key| !index.instances.contains_key(key))
        .unwrap_or_default()
}

fn staging_path(instances_dir: &Path, instance_id: &str) -> PathBuf {
    let safe: String = instance_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    instances_dir.join(format!("{STAGING_PREFIX}{safe}"))
}

/// Reads one copy of the index. `None` if that file doesn't exist.
async fn read_index_file(path: &Path) -> crate::Result<Option<Index>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The index, falling back to its backup copy if the main one is missing or
/// can't be read. Fails rather than starting empty while either copy exists.
async fn load_index(dir: &Path) -> crate::Result<Index> {
    let main = read_index_file(&dir.join(INDEX_FILE)).await;
    if let Ok(Some(index)) = main {
        return Ok(index);
    }
    match read_index_file(&dir.join(BACKUP_INDEX_FILE)).await {
        Ok(Some(index)) => {
            tracing::warn!(
                "The archive index couldn't be read ({}), using its backup copy",
                main.as_ref().err().map_or_else(
                    || "missing".to_string(),
                    |error| error.to_string()
                )
            );
            Ok(index)
        }
        Ok(None) => main.map(Option::unwrap_or_default),
        Err(backup_error) => Err(main.err().unwrap_or(backup_error)),
    }
}

/// Replaces `name` in `dir` in one step, so it's never left half-written.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> crate::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    let mut file = File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, dir.join(name))?;
    Ok(())
}

fn save_index(dir: &Path, index: &Index) -> crate::Result<()> {
    std::fs::create_dir_all(dir)?;
    let bytes = serde_json::to_vec(index)?;
    write_atomic(dir, INDEX_FILE, &bytes)?;
    if let Err(error) = write_atomic(dir, BACKUP_INDEX_FILE, &bytes) {
        tracing::warn!("Couldn't update the archive index backup: {error}");
    }
    Ok(())
}

fn input_error(message: impl Into<String>) -> crate::Error {
    ErrorKind::InputError(message.into()).into()
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut reader = BufReader::with_capacity(1 << 20, File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn modified_ms(meta: &std::fs::Metadata) -> Option<i64> {
    let time = meta.modified().ok()?;
    let ms = time.duration_since(UNIX_EPOCH).ok()?.as_millis();
    i64::try_from(ms).ok()
}

fn relative_string(root: &Path, path: &Path) -> crate::Result<String> {
    let relative = path
        .strip_prefix(root)
        .map_err(|_| input_error("A file is outside the instance folder"))?;
    let parts: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    Ok(parts.join("/"))
}

struct Walked {
    files: Vec<(PathBuf, std::fs::Metadata, Option<String>)>,
    dirs: Vec<String>,
    links: Vec<LinkEntry>,
}

/// Every file, empty folder and link in `root`. A link to a file counts as
/// that file, read through the link; links to folders are noted, not
/// followed.
fn walk(root: &Path) -> crate::Result<Walked> {
    let mut walked = Walked {
        files: Vec::new(),
        dirs: Vec::new(),
        links: Vec::new(),
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut has_children = false;
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            has_children = true;
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                let target =
                    std::fs::read_link(&path)?.to_string_lossy().to_string();
                match std::fs::metadata(&path) {
                    Ok(resolved) if resolved.is_file() => {
                        walked.files.push((path, resolved, Some(target)));
                    }
                    Ok(resolved) => walked.links.push(LinkEntry {
                        path: relative_string(root, &path)?,
                        target,
                        dir: resolved.is_dir(),
                    }),
                    Err(_) => walked.links.push(LinkEntry {
                        path: relative_string(root, &path)?,
                        target,
                        dir: false,
                    }),
                }
            } else if meta.is_dir() {
                stack.push(path);
            } else {
                walked.files.push((path, meta, None));
            }
        }
        if !has_children && dir != root {
            walked.dirs.push(relative_string(root, &dir)?);
        }
    }
    Ok(walked)
}

/// Recreates a link. Returns false if the system wouldn't allow it.
fn create_link(target: &str, at: &Path, dir: bool) -> bool {
    #[cfg(windows)]
    let result = if dir {
        std::os::windows::fs::symlink_dir(target, at)
    } else {
        std::os::windows::fs::symlink_file(target, at)
    };
    #[cfg(unix)]
    let result = {
        let _ = dir;
        std::os::unix::fs::symlink(target, at)
    };
    #[cfg(windows)]
    if result.is_err() && dir {
        return create_junction(target, at);
    }
    result.is_ok()
}

/// Windows only lets programs make folder links in developer mode, but a
/// junction does the same job and needs no special rights.
#[cfg(windows)]
fn create_junction(target: &str, at: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let target = Path::new(target);
    let absolute = if target.is_absolute() {
        target.to_path_buf()
    } else {
        match at.parent() {
            Some(parent) => parent.join(target),
            None => return false,
        }
    };
    std::process::Command::new("cmd")
        .raw_arg(format!(
            "/C mklink /J \"{}\" \"{}\"",
            at.display(),
            absolute.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
        && at.exists()
}

/// Puts a file back as the link it was, if what it pointed to still holds
/// exactly the archived contents.
fn restore_file_link(target: &Path, entry: &FileEntry) -> bool {
    let Some(link) = &entry.link else {
        return false;
    };
    let Some(parent) = target.parent() else {
        return false;
    };
    let pointed = parent.join(link);
    if !pointed.is_file()
        || hash_file(&pointed).ok().as_deref() != Some(entry.hash.as_str())
    {
        return false;
    }
    create_link(link, target, false)
}

fn compress_bytes(raw: &[u8]) -> std::io::Result<(Vec<u8>, bool)> {
    let compressed = zstd::bulk::compress(raw, ZSTD_LEVEL)?;
    if compressed.len() as u64 * 100 < raw.len() as u64 * 97 {
        Ok((compressed, true))
    } else {
        Ok((raw.to_vec(), false))
    }
}

/// Writes a blob's original bytes to `out`, returning their SHA-256.
fn unpack_blob(
    pack: &Path,
    blob: &Blob,
    out: &mut dyn Write,
) -> std::io::Result<String> {
    let mut file = File::open(pack)?;
    file.seek(SeekFrom::Start(blob.offset))?;
    let limited = file.take(blob.stored);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut written = 0u64;
    let mut reader: Box<dyn Read> = if blob.compressed {
        Box::new(zstd::stream::read::Decoder::new(limited)?)
    } else {
        Box::new(BufReader::new(limited))
    };
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        out.write_all(&buffer[..read])?;
        written += read as u64;
    }
    if written != blob.size {
        return Err(std::io::Error::other("archived file has the wrong size"));
    }
    Ok(hex(&hasher.finalize()))
}

/// Opens the pack for adding to it, dropping anything an interrupted
/// write left after the last saved length.
fn open_pack_for_append(dir: &Path, index: &mut Index) -> crate::Result<File> {
    std::fs::create_dir_all(dir)?;
    if index.pack.is_empty() {
        index.pack =
            format!("instances-{}.sylvite-archive", Utc::now().timestamp());
    }
    let path = dir.join(&index.pack);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)?;
    let len = file.metadata()?.len();
    if len < index.pack_len {
        return Err(input_error(
            "The archive file is smaller than it should be, so nothing was changed. Archived instances may be damaged",
        ));
    }
    if len > index.pack_len {
        file.set_len(index.pack_len)?;
    }
    Ok(file)
}

struct PackedFiles {
    files: Vec<FileEntry>,
    dirs: Vec<String>,
    links: Vec<LinkEntry>,
    size: u64,
}

/// Puts every file of `root` into the pack, storing only what isn't in it
/// yet, and checks everything new by reading it back.
fn pack_folder(
    dir: &Path,
    root: &Path,
    index: &mut Index,
    progress: &Progress,
) -> crate::Result<PackedFiles> {
    let Walked {
        files: found,
        dirs,
        links,
    } = walk(root)?;
    let hashing = progress.phase(
        0.0,
        0.3,
        found.iter().map(|(_, meta, _)| meta.len()).sum(),
    );
    let hashed: Vec<(PathBuf, std::fs::Metadata, String, Option<String>)> =
        found
            .into_par_iter()
            .map(|(path, meta, link)| {
                let hash = hash_file(&path)?;
                hashing.add(meta.len());
                Ok((path, meta, hash, link))
            })
            .collect::<std::io::Result<_>>()?;
    hashing.finish();

    let mut files = Vec::with_capacity(hashed.len());
    let mut new: Vec<(PathBuf, u64, String)> = Vec::new();
    let mut reused: Vec<(String, Blob)> = Vec::new();
    let mut seen = HashSet::new();
    let mut size = 0;
    for (path, meta, hash, link) in &hashed {
        size += meta.len();
        files.push(FileEntry {
            path: relative_string(root, path)?,
            hash: hash.clone(),
            size: meta.len(),
            modified_ms: modified_ms(meta),
            readonly: meta.permissions().readonly(),
            link: link.clone(),
        });
        if seen.insert(hash.clone()) {
            match index.blobs.get(hash) {
                Some(blob) => reused.push((hash.clone(), *blob)),
                None => new.push((path.clone(), meta.len(), hash.clone())),
            }
        }
    }

    let new_bytes: u64 = new.iter().map(|(_, len, _)| len).sum();
    let writing = progress.phase(0.3, 0.5, new_bytes);
    let mut pack = open_pack_for_append(dir, index)?;
    let pack_path = dir.join(&index.pack);
    let mut offset = index.pack_len;
    let mut written: Vec<(String, Blob)> = Vec::new();

    let (small, large): (Vec<_>, Vec<_>) = new
        .into_iter()
        .partition(|(_, len, _)| *len <= IN_MEMORY_LIMIT);
    let mut batch: Vec<(PathBuf, u64, String)> = Vec::new();
    let mut batch_bytes = 0;
    let mut batches = Vec::new();
    for item in small {
        batch_bytes += item.1;
        batch.push(item);
        if batch_bytes >= BATCH_BYTES {
            batches.push(std::mem::take(&mut batch));
            batch_bytes = 0;
        }
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    for batch in batches {
        let compressed: Vec<(String, Vec<u8>, bool, u64)> = batch
            .into_par_iter()
            .map(|(path, len, hash)| {
                let raw = std::fs::read(&path)?;
                if raw.len() as u64 != len {
                    return Err(std::io::Error::other(format!(
                        "{} changed while it was being archived",
                        path.display()
                    )));
                }
                let (bytes, is_compressed) = compress_bytes(&raw)?;
                writing.add(len);
                Ok((hash, bytes, is_compressed, len))
            })
            .collect::<std::io::Result<_>>()?;
        pack.seek(SeekFrom::Start(offset))?;
        for (hash, bytes, is_compressed, len) in compressed {
            pack.write_all(&bytes)?;
            let blob = Blob {
                offset,
                stored: bytes.len() as u64,
                size: len,
                compressed: is_compressed,
            };
            offset += blob.stored;
            written.push((hash, blob));
        }
    }
    for (path, len, hash) in large {
        pack.seek(SeekFrom::Start(offset))?;
        let mut encoder =
            zstd::stream::write::Encoder::new(&mut pack, ZSTD_LEVEL)?;
        std::io::copy(
            &mut BufReader::with_capacity(1 << 20, File::open(&path)?),
            &mut encoder,
        )?;
        encoder.finish()?;
        writing.add(len);
        let end = pack.stream_position()?;
        let blob = Blob {
            offset,
            stored: end - offset,
            size: len,
            compressed: true,
        };
        offset = end;
        written.push((hash, blob));
    }
    pack.sync_all()?;
    drop(pack);
    writing.finish();

    let verifying = progress.phase(
        0.8,
        0.15,
        new_bytes + reused.iter().map(|(_, blob)| blob.size).sum::<u64>(),
    );
    written.par_iter().chain(reused.par_iter()).try_for_each(
        |(hash, blob)| {
            let check = unpack_blob(&pack_path, blob, &mut std::io::sink())?;
            verifying.add(blob.size);
            if &check == hash {
                Ok(())
            } else {
                Err(std::io::Error::other(
                    "A file didn't read back the same from the archive",
                ))
            }
        },
    )?;

    for (hash, blob) in written {
        index.blobs.insert(hash, blob);
    }
    index.pack_len = offset;
    Ok(PackedFiles {
        files,
        dirs,
        links,
        size,
    })
}

/// Whether `root` still holds exactly what was packed: the same files with the
/// same sizes and modified times, folders and links. Anything added or changed
/// since would be lost when the folder is deleted.
fn unchanged_since_packing(
    root: &Path,
    packed: &PackedFiles,
) -> crate::Result<bool> {
    if !root.is_dir() {
        return Ok(packed.files.is_empty()
            && packed.dirs.is_empty()
            && packed.links.is_empty());
    }
    let walked = walk(root)?;
    if walked.files.len() != packed.files.len()
        || walked.dirs.len() != packed.dirs.len()
        || walked.links.len() != packed.links.len()
    {
        return Ok(false);
    }
    let expected: HashMap<&str, (u64, Option<i64>)> = packed
        .files
        .iter()
        .map(|f| (f.path.as_str(), (f.size, f.modified_ms)))
        .collect();
    for (path, meta, _) in &walked.files {
        let relative = relative_string(root, path)?;
        if expected.get(relative.as_str())
            != Some(&(meta.len(), modified_ms(meta)))
        {
            return Ok(false);
        }
    }
    let dirs: HashSet<&String> = packed.dirs.iter().collect();
    if walked.dirs.iter().any(|dir| !dirs.contains(dir)) {
        return Ok(false);
    }
    let links: HashSet<(&String, &String)> =
        packed.links.iter().map(|l| (&l.path, &l.target)).collect();
    Ok(walked
        .links
        .iter()
        .all(|l| links.contains(&(&l.path, &l.target))))
}

fn set_modified(path: &Path, modified_ms: Option<i64>) {
    let Some(ms) = modified_ms.and_then(|ms| u64::try_from(ms).ok()) else {
        return;
    };
    if let Ok(file) = File::options().write(true).open(path) {
        let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(ms));
    }
}

/// Writes an archived instance's files into `root`, checking each one.
fn unpack_folder(
    dir: &Path,
    index: &Index,
    archived: &ArchivedInstance,
    root: &Path,
    progress: &Progress,
) -> crate::Result<RestoreReport> {
    let pack = dir.join(&index.pack);
    let writing = progress.phase(0.0, 0.9, archived.size);
    std::fs::create_dir_all(root)?;
    for folder in &archived.dirs {
        std::fs::create_dir_all(root.join(folder))?;
    }
    archived
        .files
        .par_iter()
        .try_for_each(|entry| -> crate::Result<()> {
            let blob = index.blobs.get(&entry.hash).ok_or_else(|| {
                input_error(format!(
                    "{} is missing from the archive",
                    entry.path
                ))
            })?;
            let target = root.join(&entry.path);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if restore_file_link(&target, entry) {
                writing.add(entry.size);
                return Ok(());
            }
            let mut file = std::io::BufWriter::with_capacity(
                1 << 20,
                File::create(&target)?,
            );
            let hash = unpack_blob(&pack, blob, &mut file)?;
            file.flush()?;
            drop(file);
            if hash != entry.hash {
                return Err(input_error(format!(
                    "{} didn't come back out of the archive the same",
                    entry.path
                )));
            }
            writing.add(entry.size);
            set_modified(&target, entry.modified_ms);
            if entry.readonly {
                let mut permissions = std::fs::metadata(&target)?.permissions();
                permissions.set_readonly(true);
                std::fs::set_permissions(&target, permissions)?;
            }
            Ok(())
        })?;
    let mut report = RestoreReport::default();
    for link in &archived.links {
        let at = root.join(&link.path);
        if let Some(parent) = at.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if !create_link(&link.target, &at, link.dir) {
            tracing::warn!(
                "Couldn't recreate the link {} -> {} while restoring",
                link.path,
                link.target
            );
            report
                .links_not_restored
                .push(format!("{} → {}", link.path, link.target));
        }
    }
    Ok(report)
}

/// Whether every file in `folder` is in `archived` with the same contents, so
/// deleting the folder can't lose anything.
fn covered_by_archive(
    folder: &Path,
    archived: &ArchivedInstance,
) -> crate::Result<bool> {
    let expected: HashMap<&str, &str> = archived
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.hash.as_str()))
        .collect();
    let walked = walk(folder)?;
    for (path, _, _) in &walked.files {
        let relative = relative_string(folder, path)?;
        match expected.get(relative.as_str()) {
            Some(hash) if hash_file(path)? == *hash => {}
            _ => return Ok(false),
        }
    }
    Ok(true)
}

/// Deletes `folder` only if the archive holds everything in it.
async fn remove_if_covered(folder: &Path, archived: &[ArchivedInstance]) {
    if !folder.is_dir() {
        return;
    }
    let checked = {
        let folder = folder.to_path_buf();
        let archived = archived.to_vec();
        tokio::task::spawn_blocking(move || {
            archived
                .iter()
                .any(|a| covered_by_archive(&folder, a).unwrap_or(false))
        })
        .await
        .unwrap_or(false)
    };
    if checked {
        remove_folder(folder).await;
    } else {
        tracing::warn!(
            "Kept {} because it holds files the archive doesn't",
            folder.display()
        );
    }
}

fn sql_name(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn sql_text(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

struct Schema {
    columns: HashMap<String, Vec<String>>,
    /// For each table, its foreign keys as (parent table, own columns,
    /// parent columns).
    foreign_keys: HashMap<String, Vec<(String, Vec<String>, Vec<String>)>>,
}

async fn read_schema(pool: &SqlitePool) -> crate::Result<Schema> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx%'",
    )
    .fetch_all(pool)
    .await?;
    let mut columns = HashMap::new();
    let mut foreign_keys = HashMap::new();
    for table in tables {
        let names: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM pragma_table_info(?) ORDER BY cid",
        )
        .bind(&table)
        .fetch_all(pool)
        .await?;
        let rows = sqlx::query(
            "SELECT id, \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?) ORDER BY id, seq",
        )
        .bind(&table)
        .fetch_all(pool)
        .await?;
        let mut grouped: BTreeMap<i64, (String, Vec<String>, Vec<String>)> =
            BTreeMap::new();
        for row in rows {
            let id: i64 = row.try_get(0)?;
            let parent: String = row.try_get(1)?;
            let from: String = row.try_get(2)?;
            let to: Option<String> = row.try_get(3)?;
            let entry = grouped
                .entry(id)
                .or_insert_with(|| (parent, Vec::new(), Vec::new()));
            entry.1.push(from);
            entry.2.push(to.unwrap_or_else(|| "rowid".into()));
        }
        foreign_keys.insert(table.clone(), grouped.into_values().collect());
        columns.insert(table, names);
    }
    Ok(Schema {
        columns,
        foreign_keys,
    })
}

/// Every table holding rows of the instance, parents first, each with the
/// condition that picks its rows.
fn instance_tables(
    schema: &Schema,
    instance_id: &str,
) -> Vec<(String, String)> {
    let mut conditions: HashMap<String, Vec<String>> = HashMap::new();
    conditions.insert(
        "instances".into(),
        vec![format!("\"id\" = {}", sql_text(instance_id))],
    );
    loop {
        let mut changed = false;
        for (table, keys) in &schema.foreign_keys {
            if table == "instances" || SKIPPED_TABLES.contains(&table.as_str())
            {
                continue;
            }
            for (parent, own, theirs) in keys {
                if parent == table || !conditions.contains_key(parent) {
                    continue;
                }
                let parent_where = conditions[parent].join(" OR ");
                let own_list = own
                    .iter()
                    .map(|c| sql_name(c))
                    .collect::<Vec<_>>()
                    .join(", ");
                let their_list = theirs
                    .iter()
                    .map(|c| sql_name(c))
                    .collect::<Vec<_>>()
                    .join(", ");
                let condition = format!(
                    "({own_list}) IN (SELECT {their_list} FROM {} WHERE {parent_where})",
                    sql_name(parent)
                );
                let list = conditions.entry(table.clone()).or_default();
                if !list.contains(&condition) {
                    list.push(condition);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (table, columns) in &schema.columns {
        if columns.iter().any(|c| c == "instance_id")
            && !conditions.contains_key(table)
            && !SKIPPED_TABLES.contains(&table.as_str())
        {
            conditions.insert(
                table.clone(),
                vec![format!("\"instance_id\" = {}", sql_text(instance_id))],
            );
        }
    }

    let mut ordered: Vec<String> = Vec::new();
    let mut remaining: Vec<String> = conditions.keys().cloned().collect();
    remaining.sort();
    while !remaining.is_empty() {
        let before = remaining.len();
        remaining.retain(|table| {
            let ready = schema.foreign_keys.get(table).is_none_or(|keys| {
                keys.iter().all(|(parent, _, _)| {
                    parent == table
                        || !conditions.contains_key(parent)
                        || ordered.contains(parent)
                })
            });
            if ready {
                ordered.push(table.clone());
            }
            !ready
        });
        if remaining.len() == before {
            ordered.append(&mut remaining);
        }
    }
    ordered
        .into_iter()
        .map(|table| {
            let condition = conditions[&table].join(" OR ");
            (table, condition)
        })
        .collect()
}

async fn snapshot_rows(
    conn: &mut sqlx::SqliteConnection,
    schema: &Schema,
    tables: &[(String, String)],
) -> crate::Result<Vec<TableRows>> {
    let mut out = Vec::new();
    for (table, condition) in tables {
        let columns = schema.columns.get(table).cloned().unwrap_or_default();
        if columns.is_empty() {
            continue;
        }
        let quoted = columns
            .iter()
            .map(|c| format!("quote({})", sql_name(c)))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT json_array({quoted}) FROM {} WHERE {condition}",
            sql_name(table)
        );
        let rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(&mut *conn)
            .await?;
        let rows = rows
            .into_iter()
            .map(|row| serde_json::from_str::<Vec<String>>(&row))
            .collect::<Result<Vec<_>, _>>()?;
        if !rows.is_empty() {
            out.push(TableRows {
                table: table.clone(),
                columns,
                rows,
            });
        }
    }
    Ok(out)
}

/// Deletes the instance's rows. Run inside the transaction that took the
/// snapshot, so nothing can change in between.
async fn delete_rows(
    conn: &mut sqlx::SqliteConnection,
    tables: &[(String, String)],
) -> crate::Result<()> {
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut *conn)
        .await?;
    for (table, condition) in tables.iter().rev() {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {} WHERE {condition}",
            sql_name(table)
        )))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_rows(
    pool: &SqlitePool,
    schema: &Schema,
    tables: &[TableRows],
    folder: &str,
) -> crate::Result<()> {
    let mut tx = pool.begin().await?;
    for saved in tables {
        let Some(current) = schema.columns.get(&saved.table) else {
            tracing::warn!(
                "Table {} is gone, skipping its archived rows",
                saved.table
            );
            continue;
        };
        let keep: Vec<usize> = (0..saved.columns.len())
            .filter(|&i| current.contains(&saved.columns[i]))
            .collect();
        let names = keep
            .iter()
            .map(|&i| sql_name(&saved.columns[i]))
            .collect::<Vec<_>>()
            .join(", ");
        for row in &saved.rows {
            let values = keep
                .iter()
                .map(|&i| {
                    if saved.table == "instances" && saved.columns[i] == "path"
                    {
                        sql_text(folder)
                    } else {
                        row.get(i).cloned().unwrap_or_else(|| "NULL".into())
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "INSERT OR IGNORE INTO {} ({names}) VALUES ({values})",
                sql_name(&saved.table)
            );
            if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(&mut *tx)
                .await
            {
                if saved.table == "instances" {
                    return Err(error.into());
                }
                tracing::warn!(
                    "Skipped an archived row of {}: {error}",
                    saved.table
                );
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

fn free_folder(instances_dir: &Path, wanted: &str) -> String {
    if !instances_dir.join(wanted).exists() {
        return wanted.to_string();
    }
    (2..)
        .map(|n| format!("{wanted} ({n})"))
        .find(|name| !instances_dir.join(name).exists())
        .unwrap_or_else(|| wanted.to_string())
}

async fn remove_folder(path: &Path) {
    for attempt in 1..=5u64 {
        match tokio::fs::remove_dir_all(path).await {
            Ok(()) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return;
            }
            Err(error) if attempt < 5 => {
                tracing::warn!(
                    "Couldn't remove {} yet: {error}",
                    path.display()
                );
                tokio::time::sleep(Duration::from_millis(400 * attempt)).await;
            }
            Err(error) => {
                tracing::warn!(
                    "Giving up removing {}: {error}",
                    path.display()
                );
            }
        }
    }
}

/// Archives an instance: packs its files into the archive and takes it out
/// of the app. Returns how many bytes it took up.
#[tracing::instrument]
pub async fn archive_instance(instance_id: &str) -> crate::Result<u64> {
    let state = State::get().await?;
    let instance = instance_rows::get_instance_by_id(instance_id, &state.pool)
        .await?
        .ok_or_else(|| input_error("Unknown instance"))?;
    let _busy = BusyGuard::claim(instance_id, BusyKind::Archiving)?;
    archive_claimed(&state, &instance).await
}

async fn archive_claimed(
    state: &State,
    instance: &crate::state::instances::Instance,
) -> crate::Result<u64> {
    let instance_id = instance.id.as_str();
    if crate::state::instance_has_running_process(instance_id, state).await? {
        return Err(input_error(
            "Close the game before archiving this instance",
        ));
    }
    let progress = std::sync::Arc::new(
        Progress::start(
            LoadingBarType::InstanceArchive {
                instance_id: instance_id.to_string(),
                instance_name: instance.name.clone(),
            },
            "Archiving",
        )
        .await,
    );
    let _archive = ARCHIVE_LOCK.lock().await;
    let _install_guards =
        crate::install::runner::cancel_jobs_for_instance_deletion(
            instance_id,
            state,
        )
        .await?;
    let _content_lock = state.instance_locks.lock_content(instance_id).await;
    state.content_store.recover(Some(instance_id)).await?;
    let metadata = serde_json::to_value(super::get(instance_id).await?)?;
    crate::state::instances::watcher::unwatch_instance_folder(
        instance_id,
        &instance.path,
        &state.file_watcher,
        &state.directories,
    )
    .await;

    let dir = archive_dir().await?;
    let root = state.directories.instances_dir().join(&instance.path);
    let packed = {
        let mut index = load_index(&dir).await?;
        let dir = dir.clone();
        let root = root.clone();
        let progress = progress.clone();
        tokio::task::spawn_blocking(move || {
            let packed = if root.is_dir() {
                pack_folder(&dir, &root, &mut index, &progress)?
            } else {
                PackedFiles {
                    files: Vec::new(),
                    dirs: Vec::new(),
                    links: Vec::new(),
                    size: 0,
                }
            };
            Ok::<_, crate::Error>((index, packed))
        })
        .await
        .map_err(|error| input_error(error.to_string()))
        .and_then(|result| result)
    };
    let (mut index, packed) = match packed {
        Ok(packed) => packed,
        Err(error) => {
            rewatch(state, instance_id, &instance.path).await;
            return Err(error);
        }
    };

    if crate::state::instance_has_running_process(instance_id, state).await? {
        rewatch(state, instance_id, &instance.path).await;
        return Err(input_error(
            "The game was started while this instance was being archived, so it was left as it was",
        ));
    }

    let _synced_options_lock = state.synced_options.lock().await;
    let _store_lock = state.content_store.files_lock.lock().await;
    let _store_lease = state.content_store.lease().await;
    let size = packed.size;

    let staged = staging_path(&state.directories.instances_dir(), instance_id);
    let moved = root.is_dir();
    if moved && let Err(error) = tokio::fs::rename(&root, &staged).await {
        rewatch(state, instance_id, &instance.path).await;
        return Err(input_error(format!(
            "Something is still using this instance's files, so it was left as it was. Close anything using it and try again ({error})"
        )));
    }
    let folder_now = if moved { staged.clone() } else { root.clone() };

    let committed: crate::Result<()> = async {
        let (unchanged, packed) = {
            let folder_now = folder_now.clone();
            tokio::task::spawn_blocking(move || {
                unchanged_since_packing(&folder_now, &packed)
                    .map(|ok| (ok, packed))
            })
            .await
            .map_err(|error| input_error(error.to_string()))??
        };
        if !unchanged {
            return Err(input_error(
                "Files in this instance changed while it was being archived, so it was left as it was. Close anything using it and try again",
            ));
        }
        let schema = read_schema(&state.pool).await?;
        let tables = instance_tables(&schema, instance_id);
        let mut tx = state.pool.begin().await?;
        let rows = snapshot_rows(&mut tx, &schema, &tables).await?;
        let key = free_key(&index, instance_id);
        index.instances.insert(
            key.clone(),
            ArchivedInstance {
                id: instance_id.to_string(),
                folder: instance.path.clone(),
                archived_at: Utc::now(),
                size: packed.size,
                metadata,
                files: packed.files,
                dirs: packed.dirs,
                links: packed.links,
                tables: rows,
            },
        );
        save_index(&dir, &index)?;
        let deleted = async {
            delete_rows(&mut tx, &tables).await?;
            tx.commit().await?;
            Ok::<_, crate::Error>(())
        }
        .await;
        if let Err(error) = deleted {
            index.instances.remove(&key);
            save_index(&dir, &index)?;
            return Err(error);
        }
        Ok(())
    }
    .await;
    if let Err(error) = committed {
        if moved && let Err(back) = tokio::fs::rename(&staged, &root).await {
            tracing::error!(
                "Couldn't move {} back to {} ({back}); it will be put back on the next start",
                staged.display(),
                root.display()
            );
        }
        rewatch(state, instance_id, &instance.path).await;
        return Err(error);
    }
    state.instance_locks.remove(instance_id);
    progress.set(0.97);
    remove_folder(&folder_now).await;
    progress.set(1.0);
    emit_instance(instance_id, InstancePayloadType::Removed).await?;
    Ok(size)
}

async fn marker_id(folder: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct Marker {
        id: String,
    }
    let bytes = tokio::fs::read(folder.join(MARKER_FILE)).await.ok()?;
    serde_json::from_slice::<Marker>(&bytes).ok().map(|m| m.id)
}

async fn rewatch(state: &State, instance_id: &str, folder: &str) {
    crate::state::instances::watcher::watch_instance_folder(
        instance_id,
        folder,
        &state.file_watcher,
        &state.directories,
    )
    .await;
}

/// Finishes or undoes archives that were cut off (the app closed or crashed
/// part way). A folder that was set aside goes back if its instance is still
/// in the library, and is only deleted once the archive is known to hold
/// all of it. Runs at startup, before instance folders are reconciled.
pub(crate) async fn recover_interrupted_archives(state: &State) {
    let _archive = ARCHIVE_LOCK.lock().await;
    if let Err(error) = recover_locked(state).await {
        tracing::warn!("Couldn't check for interrupted archives: {error}");
    }
}

async fn recover_locked(state: &State) -> crate::Result<()> {
    let instances_dir = state.directories.instances_dir();
    let Ok(mut entries) = tokio::fs::read_dir(&instances_dir).await else {
        return Ok(());
    };
    let mut index: Option<Index> = None;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(id_part) = name.strip_prefix(STAGING_PREFIX) else {
            continue;
        };
        let staged = entry.path();
        let instance_id = marker_id(&staged)
            .await
            .unwrap_or_else(|| id_part.to_string());
        if archive_busy(&instance_id).is_some() {
            continue;
        }
        if let Some(instance) =
            instance_rows::get_instance_by_id(&instance_id, &state.pool).await?
        {
            let target = instances_dir.join(&instance.path);
            if target.exists() {
                tracing::warn!(
                    "Left {} alone: {} already exists",
                    staged.display(),
                    target.display()
                );
            } else {
                tokio::fs::rename(&staged, &target).await?;
                tracing::info!(
                    "Put {} back after an interrupted archive",
                    instance.path
                );
            }
            continue;
        }
        if index.is_none() {
            index = Some(load_index(&archive_dir_of(state)).await?);
        }
        let archived: Vec<ArchivedInstance> = index
            .as_ref()
            .map(|index| {
                index
                    .instances
                    .values()
                    .filter(|a| a.id == instance_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        remove_if_covered(&staged, &archived).await;
    }
    Ok(())
}

fn archive_dir_of(state: &State) -> PathBuf {
    state.directories.config_dir.join(ARCHIVE_DIR)
}

/// Brings an archived instance back, exactly as it was. `key` is the entry's
/// id in the archive. If an instance with the same id is already in the
/// library, `swap` first archives that one (nothing is deleted), otherwise the
/// restore is refused.
#[tracing::instrument]
pub async fn restore_instance(
    key: &str,
    swap: bool,
) -> crate::Result<RestoreReport> {
    let state = State::get().await?;
    let dir = archive_dir().await?;
    let instance_id = {
        let _archive = ARCHIVE_LOCK.lock().await;
        load_index(&dir)
            .await?
            .instances
            .get(key)
            .map(|archived| archived.id.clone())
            .ok_or_else(|| input_error("This instance isn't in the archive"))?
    };
    let _busy = BusyGuard::claim(&instance_id, BusyKind::Restoring)?;
    if let Some(current) =
        instance_rows::get_instance_by_id(&instance_id, &state.pool).await?
    {
        if !swap {
            return Err(input_error(
                "A copy of this instance is already in your library. Swap them to put that one in the archive and bring this one back",
            ));
        }
        archive_claimed(&state, &current).await?;
    }

    let _archive = ARCHIVE_LOCK.lock().await;
    let mut index = load_index(&dir).await?;
    let archived = index
        .instances
        .get(key)
        .cloned()
        .ok_or_else(|| input_error("This instance isn't in the archive"))?;
    if instance_rows::get_instance_by_id(&instance_id, &state.pool)
        .await?
        .is_some()
    {
        return Err(input_error("This instance is already in your library"));
    }
    let name = archived
        .metadata
        .pointer("/instance/name")
        .and_then(|name| name.as_str())
        .unwrap_or(&archived.folder)
        .to_string();
    let progress = std::sync::Arc::new(
        Progress::start(
            LoadingBarType::InstanceRestore {
                instance_id: instance_id.clone(),
                instance_name: name,
            },
            "Restoring",
        )
        .await,
    );
    let instances_dir = state.directories.instances_dir();
    let same_instance: Vec<ArchivedInstance> = index
        .instances
        .values()
        .filter(|a| a.id == instance_id)
        .cloned()
        .collect();
    let old_folder = instances_dir.join(&archived.folder);
    if marker_id(&old_folder).await.as_deref() == Some(instance_id.as_str()) {
        remove_if_covered(&old_folder, &same_instance).await;
    }
    remove_if_covered(
        &staging_path(&instances_dir, &instance_id),
        &same_instance,
    )
    .await;
    let folder = free_folder(&instances_dir, &archived.folder);
    let root = instances_dir.join(&folder);

    let unpacked = {
        let dir = dir.clone();
        let root = root.clone();
        let index = std::mem::take(&mut index);
        let archived = archived.clone();
        let progress = progress.clone();
        tokio::task::spawn_blocking(move || {
            let result =
                unpack_folder(&dir, &index, &archived, &root, &progress);
            (index, result)
        })
        .await?
    };
    index = unpacked.0;
    let report = match unpacked.1 {
        Ok(report) => report,
        Err(error) => {
            remove_folder(&root).await;
            return Err(error);
        }
    };

    {
        let _synced_options_lock = state.synced_options.lock().await;
        let _store_lock = state.content_store.files_lock.lock().await;
        let schema = read_schema(&state.pool).await?;
        if let Err(error) =
            insert_rows(&state.pool, &schema, &archived.tables, &folder).await
        {
            remove_folder(&root).await;
            return Err(error);
        }
    }
    progress.set(0.95);
    rewatch(&state, &instance_id, &folder).await;

    index.instances.remove(key);
    drop_unused_blobs(&dir, &mut index)?;
    progress.set(1.0);
    emit_instance(&instance_id, InstancePayloadType::Created).await?;
    Ok(report)
}

/// Deletes an archived instance for good.
#[tracing::instrument]
pub async fn delete_archived(key: &str) -> crate::Result<()> {
    let _archive = ARCHIVE_LOCK.lock().await;
    let dir = archive_dir().await?;
    let mut index = load_index(&dir).await?;
    if index.instances.remove(key).is_none() {
        return Ok(());
    }
    drop_unused_blobs(&dir, &mut index)?;
    Ok(())
}

/// Forgets pieces no archived instance uses any more, and rewrites the
/// pack without them once they waste a good part of it.
fn drop_unused_blobs(dir: &Path, index: &mut Index) -> crate::Result<()> {
    let used: HashSet<&String> = index
        .instances
        .values()
        .flat_map(|i| i.files.iter().map(|f| &f.hash))
        .collect();
    index.blobs.retain(|hash, _| used.contains(hash));
    let live: u64 = index.blobs.values().map(|b| b.stored).sum();
    let wasted = index.pack_len.saturating_sub(live);
    if index.instances.is_empty() {
        let old = std::mem::take(&mut index.pack);
        index.pack_len = 0;
        save_index(dir, index)?;
        if !old.is_empty() {
            let _ = std::fs::remove_file(dir.join(old));
        }
        return Ok(());
    }
    if wasted < 64 * 1024 * 1024 || wasted * 4 < index.pack_len {
        save_index(dir, index)?;
        return Ok(());
    }

    let old_path = dir.join(&index.pack);
    match compact_pack(dir, index) {
        Ok((name, blobs, len)) => {
            index.pack = name;
            index.blobs = blobs;
            index.pack_len = len;
            save_index(dir, index)?;
            let _ = std::fs::remove_file(old_path);
        }
        Err(error) => {
            tracing::warn!(
                "Couldn't shrink the archive file, keeping it as it is: {error}"
            );
            save_index(dir, index)?;
        }
    }
    Ok(())
}

/// Copies the pieces still in use into a new pack and checks every one of
/// them there. The old pack is left alone; it's only deleted once the index
/// points at the new one.
fn compact_pack(
    dir: &Path,
    index: &Index,
) -> crate::Result<(String, HashMap<String, Blob>, u64)> {
    let new_name = format!(
        "instances-{}.sylvite-archive",
        Utc::now().timestamp_millis()
    );
    let new_path = dir.join(&new_name);
    let result = (|| -> crate::Result<(HashMap<String, Blob>, u64)> {
        let mut source = File::open(dir.join(&index.pack))?;
        let mut target = std::io::BufWriter::new(File::create(&new_path)?);
        let mut blobs: Vec<(String, Blob)> = index
            .blobs
            .iter()
            .map(|(hash, blob)| (hash.clone(), *blob))
            .collect();
        blobs.sort_by_key(|(_, blob)| blob.offset);
        let mut offset = 0;
        for (_, blob) in &mut blobs {
            source.seek(SeekFrom::Start(blob.offset))?;
            let copied = std::io::copy(
                &mut (&mut source).take(blob.stored),
                &mut target,
            )?;
            if copied != blob.stored {
                return Err(input_error("The archive file ended too early"));
            }
            blob.offset = offset;
            offset += blob.stored;
        }
        target.flush()?;
        target.get_ref().sync_all()?;
        drop(target);
        blobs.par_iter().try_for_each(|(hash, blob)| {
            let check = unpack_blob(&new_path, blob, &mut std::io::sink())?;
            if &check == hash {
                Ok(())
            } else {
                Err(input_error(
                    "A file didn't read back the same from the new archive file",
                ))
            }
        })?;
        Ok((blobs.into_iter().collect(), offset))
    })();
    match result {
        Ok((blobs, len)) => Ok((new_name, blobs, len)),
        Err(error) => {
            let _ = std::fs::remove_file(&new_path);
            Err(error)
        }
    }
}

/// The archived instances, for the library.
pub async fn list_archived() -> crate::Result<Vec<ArchivedSummary>> {
    let state = State::get().await?;
    let dir = archive_dir().await?;
    let index = load_index(&dir).await?;
    let in_library: HashSet<String> =
        instance_rows::list_instances(&state.pool)
            .await?
            .into_iter()
            .map(|instance| instance.id)
            .collect();
    Ok(index
        .instances
        .into_iter()
        .map(|(key, archived)| ArchivedSummary {
            id: key,
            in_library: in_library.contains(&archived.id),
            instance_id: archived.id,
            archived_at: archived.archived_at,
            size: archived.size,
            metadata: archived.metadata,
        })
        .collect())
}

/// How much space the archive saves.
pub async fn archive_stats() -> crate::Result<ArchiveStats> {
    let dir = archive_dir().await?;
    let index = load_index(&dir).await?;
    Ok(ArchiveStats {
        instances: index.instances.len(),
        original_bytes: index.instances.values().map(|i| i.size).sum(),
        archive_bytes: index.pack_len,
        folder: dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sylvite-archive-test-{name}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, path: &str, bytes: &[u8]) {
        let target = root.join(path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, bytes).unwrap();
    }

    #[test]
    fn packs_shared_files_once_and_restores_them_exactly() {
        let archive = temp_dir("pack");
        let one = temp_dir("one");
        let two = temp_dir("two");
        let shared_mod: Vec<u8> =
            (0..200_000u32).map(|i| (i % 251) as u8).collect();
        write(&one, "mods/shared.jar", &shared_mod);
        write(&one, "options.txt", b"fov:70\n");
        std::fs::create_dir_all(one.join("resourcepacks")).unwrap();
        write(&two, "mods/shared.jar", &shared_mod);
        write(&two, "saves/World/level.dat", &[7u8; 5000]);

        let mut index = Index::default();
        let first =
            pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        let after_first = index.pack_len;
        let second =
            pack_folder(&archive, &two, &mut index, &Progress::none()).unwrap();
        assert_eq!(index.blobs.len(), 3);
        assert!(index.pack_len - after_first < 5000);
        assert_eq!(first.dirs, vec!["resourcepacks".to_string()]);

        let archived = ArchivedInstance {
            id: "two".into(),
            folder: "two".into(),
            archived_at: Utc::now(),
            size: second.size,
            metadata: serde_json::Value::Null,
            files: second.files,
            dirs: second.dirs,
            links: second.links,
            tables: Vec::new(),
        };
        let restored = temp_dir("restored");
        unpack_folder(
            &archive,
            &index,
            &archived,
            &restored,
            &Progress::none(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read(restored.join("mods/shared.jar")).unwrap(),
            shared_mod
        );
        assert_eq!(
            std::fs::read(restored.join("saves/World/level.dat")).unwrap(),
            vec![7u8; 5000]
        );

        for dir in [archive, one, two, restored] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn index_falls_back_to_its_backup_copy() {
        let dir = temp_dir("index");
        let index = Index {
            pack: "p".into(),
            pack_len: 42,
            ..Default::default()
        };
        save_index(&dir, &index).unwrap();
        std::fs::write(dir.join(INDEX_FILE), b"{ damaged").unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let loaded = runtime.block_on(load_index(&dir)).unwrap();
        assert_eq!(loaded.pack_len, 42);

        std::fs::write(dir.join(BACKUP_INDEX_FILE), b"{ damaged").unwrap();
        assert!(runtime.block_on(load_index(&dir)).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_short_pack_is_never_padded_or_written_to() {
        let archive = temp_dir("short");
        let one = temp_dir("short-one");
        write(&one, "a.txt", &[1u8; 10_000]);
        let mut index = Index::default();
        pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        let pack = archive.join(&index.pack);
        let len = std::fs::metadata(&pack).unwrap().len();
        File::options()
            .write(true)
            .open(&pack)
            .unwrap()
            .set_len(len / 2)
            .unwrap();
        write(&one, "b.txt", &[2u8; 10_000]);
        assert!(
            pack_folder(&archive, &one, &mut index, &Progress::none()).is_err()
        );
        assert_eq!(std::fs::metadata(&pack).unwrap().len(), len / 2);
        for dir in [archive, one] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn damaged_shared_pieces_stop_the_archive() {
        let archive = temp_dir("reused");
        let one = temp_dir("reused-one");
        let two = temp_dir("reused-two");
        let shared: Vec<u8> = (0..50_000u32).map(|i| (i % 13) as u8).collect();
        write(&one, "mods/shared.jar", &shared);
        write(&two, "mods/shared.jar", &shared);
        let mut index = Index::default();
        pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        let pack = archive.join(&index.pack);
        let mut bytes = std::fs::read(&pack).unwrap();
        bytes[0] ^= 0xff;
        std::fs::write(&pack, bytes).unwrap();
        assert!(
            pack_folder(&archive, &two, &mut index, &Progress::none()).is_err()
        );
        for dir in [archive, one, two] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn notices_files_that_changed_after_packing() {
        let archive = temp_dir("changed");
        let one = temp_dir("changed-one");
        write(&one, "saves/World/level.dat", &[3u8; 4000]);
        let mut index = Index::default();
        let packed =
            pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        assert!(unchanged_since_packing(&one, &packed).unwrap());

        write(&one, "saves/World/new-chunk.mca", &[4u8; 100]);
        assert!(!unchanged_since_packing(&one, &packed).unwrap());
        std::fs::remove_file(one.join("saves/World/new-chunk.mca")).unwrap();
        assert!(unchanged_since_packing(&one, &packed).unwrap());

        write(&one, "saves/World/level.dat", &[3u8; 4001]);
        assert!(!unchanged_since_packing(&one, &packed).unwrap());
        for dir in [archive, one] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn shrinking_the_archive_keeps_every_file() {
        let archive = temp_dir("compact");
        let one = temp_dir("compact-one");
        let two = temp_dir("compact-two");
        write(&one, "big.bin", &vec![9u8; 300_000]);
        let kept: Vec<u8> = (0..120_000u32).map(|i| (i % 97) as u8).collect();
        write(&two, "kept.bin", &kept);
        let mut index = Index::default();
        let first =
            pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        let second =
            pack_folder(&archive, &two, &mut index, &Progress::none()).unwrap();
        let archived = |id: &str, packed: PackedFiles| ArchivedInstance {
            id: id.into(),
            folder: id.into(),
            archived_at: Utc::now(),
            size: packed.size,
            metadata: serde_json::Value::Null,
            files: packed.files,
            dirs: packed.dirs,
            links: packed.links,
            tables: Vec::new(),
        };
        index.instances.insert("one".into(), archived("one", first));
        index
            .instances
            .insert("two".into(), archived("two", second));
        index.instances.remove("one");
        index.blobs.retain(|hash, _| {
            index.instances["two"].files.iter().any(|f| &f.hash == hash)
        });

        let (name, blobs, len) = compact_pack(&archive, &index).unwrap();
        assert!(len < index.pack_len);
        index.pack = name;
        index.blobs = blobs;
        index.pack_len = len;
        let restored = temp_dir("compact-restored");
        unpack_folder(
            &archive,
            &index,
            &index.instances["two"],
            &restored,
            &Progress::none(),
        )
        .unwrap();
        assert_eq!(std::fs::read(restored.join("kept.bin")).unwrap(), kept);
        for dir in [archive, one, two, restored] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn entry(id: &str, packed: PackedFiles) -> ArchivedInstance {
        ArchivedInstance {
            id: id.into(),
            folder: id.into(),
            archived_at: Utc::now(),
            size: packed.size,
            metadata: serde_json::Value::Null,
            files: packed.files,
            dirs: packed.dirs,
            links: packed.links,
            tables: Vec::new(),
        }
    }

    #[test]
    fn archiving_the_same_instance_again_never_replaces_the_first_copy() {
        let mut index = Index::default();
        let first = free_key(&index, "abc");
        assert_eq!(first, "abc");
        index.instances.insert(
            first,
            entry(
                "abc",
                PackedFiles {
                    files: Vec::new(),
                    dirs: Vec::new(),
                    links: Vec::new(),
                    size: 0,
                },
            ),
        );
        let second = free_key(&index, "abc");
        assert_ne!(second, "abc");
        assert!(!index.instances.contains_key(&second));
    }

    #[test]
    fn leftovers_are_only_deleted_when_the_archive_holds_them() {
        let archive = temp_dir("covered");
        let one = temp_dir("covered-one");
        write(&one, "saves/World/level.dat", &[5u8; 3000]);
        write(&one, "options.txt", b"fov:70");
        let mut index = Index::default();
        let packed =
            pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        let archived = entry("one", packed);
        assert!(covered_by_archive(&one, &archived).unwrap());

        write(&one, "options.txt", b"fov:90");
        assert!(!covered_by_archive(&one, &archived).unwrap());
        write(&one, "options.txt", b"fov:70");
        write(&one, "screenshots/new.png", b"png");
        assert!(!covered_by_archive(&one, &archived).unwrap());
        for dir in [archive, one] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[cfg(windows)]
    #[test]
    fn folder_links_come_back_and_their_target_is_never_touched() {
        let archive = temp_dir("links");
        let one = temp_dir("links-one");
        let elsewhere = temp_dir("links-elsewhere");
        write(&elsewhere, "shared/world.dat", b"keep me");
        write(&one, "options.txt", b"fov:70");
        assert!(create_junction(
            &elsewhere.join("shared").to_string_lossy(),
            &one.join("linked")
        ));
        let mut index = Index::default();
        let packed =
            pack_folder(&archive, &one, &mut index, &Progress::none()).unwrap();
        assert_eq!(packed.links.len(), 1);
        assert!(packed.files.iter().all(|f| !f.path.starts_with("linked")));
        let archived = entry("one", packed);

        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(remove_folder(&one));
        assert_eq!(
            std::fs::read(elsewhere.join("shared/world.dat")).unwrap(),
            b"keep me"
        );

        let restored = temp_dir("links-restored");
        let report = unpack_folder(
            &archive,
            &index,
            &archived,
            &restored,
            &Progress::none(),
        )
        .unwrap();
        assert!(report.links_not_restored.is_empty());
        assert_eq!(
            std::fs::read(restored.join("linked/world.dat")).unwrap(),
            b"keep me"
        );
        runtime.block_on(remove_folder(&restored));
        assert_eq!(
            std::fs::read(elsewhere.join("shared/world.dat")).unwrap(),
            b"keep me"
        );
        for dir in [archive, elsewhere] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    async fn test_pool() -> SqlitePool {
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(":memory:")
            .foreign_keys(true);
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();
        pool
    }

    async fn count(pool: &SqlitePool, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM {table}"
        )))
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn instance_rows_come_back_exactly() {
        let pool = test_pool().await;
        for sql in [
            "INSERT INTO instances (id, path, install_stage, launcher_feature_version, name, created, modified) VALUES ('a', 'Pack A', 'installed', 'v1', 'Pack ''A''', 1, 2)",
            "INSERT INTO instances (id, path, install_stage, launcher_feature_version, name, created, modified) VALUES ('b', 'Pack B', 'installed', 'v1', 'B', 1, 2)",
            "INSERT INTO instance_groups (id, name) VALUES ('g', 'Group')",
            "INSERT INTO instance_group_memberships (instance_id, group_id) VALUES ('a', 'g'), ('b', 'g')",
            "INSERT INTO instance_files (id, instance_id, relative_path, file_name, enabled, sha1, size, added_at, modified_at) VALUES ('f1', 'a', 'mods/x.jar', 'x.jar', 1, 'abc', 10, 1, 1), ('f2', 'b', 'mods/y.jar', 'y.jar', 1, 'def', 10, 1, 1)",
            "INSERT INTO hidden_instances (user_id, instance_id, hidden_at) VALUES ('u', 'a', 5)",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }

        let schema = read_schema(&pool).await.unwrap();
        let tables = instance_tables(&schema, "a");
        let mut conn = pool.acquire().await.unwrap();
        let before = snapshot_rows(&mut conn, &schema, &tables).await.unwrap();
        delete_rows(&mut conn, &tables).await.unwrap();
        drop(conn);

        assert_eq!(count(&pool, "instances").await, 1);
        assert_eq!(count(&pool, "instance_files").await, 1);
        assert_eq!(count(&pool, "instance_group_memberships").await, 1);
        assert_eq!(count(&pool, "hidden_instances").await, 0);
        assert_eq!(count(&pool, "instance_groups WHERE id = 'g'").await, 1);

        insert_rows(&pool, &schema, &before, "Pack A")
            .await
            .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let after = snapshot_rows(&mut conn, &schema, &tables).await.unwrap();
        drop(conn);
        assert_eq!(
            serde_json::to_string(&before).unwrap(),
            serde_json::to_string(&after).unwrap()
        );
        assert_eq!(count(&pool, "instance_files").await, 2);
    }
}
