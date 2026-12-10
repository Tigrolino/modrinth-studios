//! Windows side of `studio_apply_pinned_icon`. A pinned shortcut shows its own icon, independent of the
//! running window's, so this writes an `.ico` and points `IconLocation` at it in every taskbar and Start
//! menu shortcut whose target is this exact exe. Never touches the exe; failures only mean the icon
//! doesn't update. Returns a short summary for the console log.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellLink,
};
use windows::core::{Interface, PCWSTR};

use crate::api::Result;

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// The two Windows-managed, per-user folders whose `.lnk` files can affect
/// the icon someone sees for this app outside of the running window itself:
/// a taskbar pin, and a Start-menu entry (which uses the same icon
/// resolution as Start-menu search/tiles).
fn candidate_shortcut_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let appdata = PathBuf::from(appdata);
        dirs.push(
            appdata
                .join("Microsoft")
                .join("Internet Explorer")
                .join("Quick Launch")
                .join("User Pinned")
                .join("TaskBar"),
        );
        dirs.push(
            appdata
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    dirs
}

fn contains_bytes_ci(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && needle.len() <= haystack.len()
        && haystack
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

/// Whether `lnk_path`'s target is (very likely) `exe_path` — see the module
/// doc comment for why this reads raw bytes instead of using
/// `IShellLinkW::GetPath`.
fn shortcut_targets_exe(lnk_path: &Path, exe_path: &Path) -> bool {
    let Ok(raw) = std::fs::read(lnk_path) else {
        return false;
    };
    let exe_str = exe_path.to_string_lossy();

    let utf16le_needle: Vec<u8> = exe_str
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let ansi_needle: Vec<u8> = exe_str.bytes().collect();

    contains_bytes_ci(&raw, &utf16le_needle)
        || contains_bytes_ci(&raw, &ansi_needle)
}

/// Points `lnk_path`'s `IconLocation` at `icon_path`. Returns whether it got all the way through.
unsafe fn set_shortcut_icon(
    lnk_path: &Path,
    icon_path: &Path,
) -> std::result::Result<(), &'static str> {
    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }
            .map_err(|_| "CoCreateInstance(ShellLink) failed")?;
    let persist_file: IPersistFile = shell_link
        .cast()
        .map_err(|_| "cast to IPersistFile failed")?;

    let lnk_wide = to_wide_null(lnk_path.as_os_str());
    unsafe { persist_file.Load(PCWSTR(lnk_wide.as_ptr()), STGM_READWRITE) }
        .map_err(|_| "IPersistFile::Load failed")?;

    let icon_wide = to_wide_null(icon_path.as_os_str());
    unsafe { shell_link.SetIconLocation(PCWSTR(icon_wide.as_ptr()), 0) }
        .map_err(|_| "IShellLinkW::SetIconLocation failed")?;

    unsafe { persist_file.Save(PCWSTR(lnk_wide.as_ptr()), true) }
        .map_err(|_| "IPersistFile::Save failed")?;

    Ok(())
}

pub fn apply_pinned_icon(studio_dir: &Path, bytes: Vec<u8>) -> Result<String> {
    std::fs::create_dir_all(studio_dir)?;

    // A fresh file name per write, since the shell icon cache keys partly on path.
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let icon_path = studio_dir.join(format!("pinned-icon-{unique}.ico"));
    std::fs::write(&icon_path, &bytes)?;

    // If this can't be resolved, there's nothing safe to match against.
    let Ok(exe_path) = std::env::current_exe() else {
        return Ok(format!(
            "wrote {} but couldn't resolve current_exe(), so no shortcut was checked",
            icon_path.display()
        ));
    };

    // Safe to call even if COM is already initialized on this thread (e.g.
    // by WebView2) — a mismatched/redundant init or uninit here can't do
    // anything worse than this specific operation silently not applying.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };

    let mut lnk_count = 0u32;
    let mut matched_count = 0u32;
    let mut updated_count = 0u32;
    let mut last_error: Option<&'static str> = None;

    for dir in candidate_shortcut_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_lnk = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
            if !is_lnk {
                continue;
            }
            lnk_count += 1;
            if !shortcut_targets_exe(&path, &exe_path) {
                continue;
            }
            matched_count += 1;
            match unsafe { set_shortcut_icon(&path, &icon_path) } {
                Ok(()) => updated_count += 1,
                Err(e) => last_error = Some(e),
            }
        }
    }

    // Tell Explorer to refresh its icon cache.
    if updated_count > 0 {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }

    unsafe { CoUninitialize() };

    // Cleanup runs last and deliberately after every shortcut update has
    // already been attempted: if a COM call above failed partway through
    // for a shortcut still pointing at an *older* icon file, deleting that
    // older file first would turn "stale icon" into "broken icon" for it.
    if let Ok(entries) = std::fs::read_dir(studio_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path == icon_path {
                continue;
            }
            let is_old_copy = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("pinned-icon-"));
            if is_old_copy {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    Ok(format!(
        "exe={} icon={} lnk_scanned={lnk_count} target_matched={matched_count} icon_updated={updated_count}{}",
        exe_path.display(),
        icon_path.display(),
        last_error
            .map(|e| format!(" last_error={e}"))
            .unwrap_or_default(),
    ))
}
