//! Commands for servers hosted on this PC. Forwards engine events as `local-server-event`
//! and keeps servers running when the window closes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::api::Result;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{
    MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WindowEvent};
use theseus::local_servers::{
    self, CloseBehavior, CreateLocalServer, EditLocalServer, GameVersion,
    LocalServerInfo, ServerEvent, ServerSoftware, ServerStats,
    files::FileEntry,
};
use tokio::sync::broadcast::error::RecvError;

pub const EVENT: &str = "local-server-event";
const CLOSE_REQUESTED_EVENT: &str = "local-servers-close-requested";
const TRAY_ID: &str = "local-servers";
const MAIN_WINDOW: &str = "main";

/// Set once the owner chose to close, so the next close goes through.
static CLOSE_CONFIRMED: AtomicBool = AtomicBool::new(false);
/// The saved [`CloseBehavior`], kept here since closing can't wait on disk.
static CLOSE_BEHAVIOR: AtomicU8 = AtomicU8::new(0);

fn behavior_to_u8(behavior: CloseBehavior) -> u8 {
    match behavior {
        CloseBehavior::Ask => 0,
        CloseBehavior::KeepRunning => 1,
        CloseBehavior::StopServers => 2,
    }
}

fn cached_behavior() -> CloseBehavior {
    match CLOSE_BEHAVIOR.load(Ordering::Relaxed) {
        1 => CloseBehavior::KeepRunning,
        2 => CloseBehavior::StopServers,
        _ => CloseBehavior::Ask,
    }
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("local-servers")
        .invoke_handler(tauri::generate_handler![
            local_servers_list,
            local_servers_get,
            local_servers_versions,
            local_servers_suggest_port,
            local_servers_create,
            local_servers_reinstall,
            local_servers_start,
            local_servers_stop,
            local_servers_restart,
            local_servers_kill,
            local_servers_send_command,
            local_servers_console,
            local_servers_edit,
            local_servers_default_locations,
            local_servers_detect_existing,
            local_servers_move_server_folder,
            local_servers_move_backups_folder,
            local_servers_get_properties,
            local_servers_set_properties,
            local_servers_delete,
            local_servers_stats,
            local_servers_running,
            local_servers_fs_list,
            local_servers_fs_stat,
            local_servers_fs_read,
            local_servers_fs_write,
            local_servers_fs_copy_in,
            local_servers_fs_create_folder,
            local_servers_fs_rename,
            local_servers_fs_delete,
            local_servers_fs_unzip,
            local_servers_fs_zip,
            local_servers_get_close_behavior,
            local_servers_set_close_behavior,
            local_servers_close_choice,
            local_servers_analytics,
            local_servers_clear_analytics,
            local_servers_java_info,
            local_servers_bedrock_support,
            local_servers_backups,
            local_servers_backup_create,
            local_servers_backup_delete,
            local_servers_backup_edit,
            local_servers_backup_restore,
            local_servers_backup_set_auto,
            local_servers_players,
            local_servers_edit_players,
            local_servers_reset_world,
            local_servers_replace_world,
            local_servers_set_bedrock,
            local_servers_prepare_java_plugins,
            local_servers_repair_pack_content,
        ])
        .setup(|app, _| {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let boot = std::env::args()
                    .any(|arg| arg == local_servers::automation::BOOT_FLAG);
                local_servers::automation::spawn_crash_restarts();
                if boot {
                    let app = app.clone();
                    tauri::async_runtime::spawn(async move {
                        for _ in 0..50 {
                            if app.get_webview_window(MAIN_WINDOW).is_some() {
                                hide_to_tray(&app);
                                break;
                            }
                            tokio::time::sleep(
                                std::time::Duration::from_millis(200),
                            )
                            .await;
                        }
                    });
                }
                tauri::async_runtime::spawn(
                    local_servers::automation::start_on_launch(boot),
                );
                if let Ok(behavior) = local_servers::close_behavior().await {
                    CLOSE_BEHAVIOR
                        .store(behavior_to_u8(behavior), Ordering::Relaxed);
                }
                let mut events = local_servers::subscribe();
                loop {
                    match events.recv().await {
                        Ok(event) => {
                            if matches!(event, ServerEvent::State { .. })
                                && app.tray_by_id(TRAY_ID).is_some()
                            {
                                refresh_tray(&app).await;
                            }
                            let _ = app.emit(EVENT, event);
                        }
                        Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => break,
                    }
                }
            });
            Ok(())
        })
        .on_event(|app, event| {
            if let RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } = event
                && label == MAIN_WINDOW
                && !CLOSE_CONFIRMED.load(Ordering::Relaxed)
                && !theseus::local_servers::runner::supervisor()
                    .running_ids()
                    .is_empty()
            {
                match cached_behavior() {
                    CloseBehavior::Ask => {
                        api.prevent_close();
                        let _ = app.emit(CLOSE_REQUESTED_EVENT, ());
                    }
                    CloseBehavior::KeepRunning => {
                        api.prevent_close();
                        hide_to_tray(app);
                    }
                    // Closing goes ahead; the app's exit handler stops the
                    // servers once the window is gone.
                    CloseBehavior::StopServers => {}
                }
            }
        })
        .build()
}

/// Hides the window and shows Sylvite in the tray while servers run.
fn hide_to_tray<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.hide();
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.tray_by_id(TRAY_ID).is_none() {
            let mut builder = TrayIconBuilder::with_id(TRAY_ID)
                .tooltip("Sylvite")
                .show_menu_on_left_click(false)
                .on_menu_event(on_tray_menu)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
            if let Err(error) = builder.build(&app) {
                tracing::error!("Couldn't show Sylvite in the tray: {error}");
                show_window(&app);
                return;
            }
        }
        refresh_tray(&app).await;
    });
}

/// Brings the window back and removes the tray icon.
pub fn show_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.remove_tray_by_id(TRAY_ID);
}

async fn refresh_tray<R: Runtime>(app: &AppHandle<R>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let running = local_servers::running().await.unwrap_or_default();
    let menu = (|| -> tauri::Result<Menu<R>> {
        let menu = Menu::new(app)?;
        let summary = match running.len() {
            0 => "No servers running".to_string(),
            1 => "1 server running on this PC".to_string(),
            n => format!("{n} servers running on this PC"),
        };
        menu.append(&MenuItem::with_id(
            app,
            "summary",
            summary,
            false,
            None::<&str>,
        )?)?;
        for server in &running {
            menu.append(&MenuItem::with_id(
                app,
                format!("stop:{}", server.server.id),
                format!("Stop {}", server.server.name),
                true,
                None::<&str>,
            )?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        menu.append(&MenuItem::with_id(
            app,
            "open",
            "Open Sylvite",
            true,
            None::<&str>,
        )?)?;
        menu.append(&MenuItem::with_id(
            app,
            "quit",
            if running.is_empty() {
                "Quit Sylvite"
            } else {
                "Stop all servers and quit"
            },
            true,
            None::<&str>,
        )?)?;
        Ok(menu)
    })();
    match menu {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
            let _ = tray.set_tooltip(Some(match running.len() {
                0 => "Sylvite".to_string(),
                n => format!(
                    "Sylvite: {n} server{} running",
                    if n == 1 { "" } else { "s" }
                ),
            }));
        }
        Err(error) => tracing::warn!("Couldn't update the tray menu: {error}"),
    }
}

fn on_tray_menu<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let id = event.id().as_ref().to_string();
    match id.as_str() {
        "open" => show_window(app),
        "quit" => {
            CLOSE_CONFIRMED.store(true, Ordering::Relaxed);
            let _ = app.remove_tray_by_id(TRAY_ID);
            app.exit(0);
        }
        _ => {
            if let Some(server) = id.strip_prefix("stop:") {
                let server = server.to_string();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = local_servers::stop(&server).await {
                        tracing::warn!(
                            "Couldn't stop local server {server}: {error}"
                        );
                    }
                });
            }
        }
    }
}

#[tauri::command]
async fn local_servers_list() -> Result<Vec<LocalServerInfo>> {
    Ok(local_servers::list().await?)
}

#[tauri::command]
async fn local_servers_get(id: String) -> Result<LocalServerInfo> {
    Ok(local_servers::get(&id).await?)
}

#[tauri::command]
async fn local_servers_versions(
    software: ServerSoftware,
) -> Result<Vec<GameVersion>> {
    Ok(local_servers::versions(software).await?)
}

#[tauri::command]
async fn local_servers_suggest_port() -> Result<u16> {
    Ok(local_servers::suggest_port().await?)
}

#[tauri::command]
async fn local_servers_create(
    request: CreateLocalServer,
) -> Result<LocalServerInfo> {
    Ok(local_servers::create(request).await?)
}

#[tauri::command]
async fn local_servers_reinstall(id: String) -> Result<()> {
    Ok(local_servers::reinstall(&id).await?)
}

#[tauri::command]
async fn local_servers_start(id: String) -> Result<()> {
    Ok(local_servers::start(&id).await?)
}

#[tauri::command]
async fn local_servers_stop(id: String) -> Result<()> {
    Ok(local_servers::stop(&id).await?)
}

#[tauri::command]
async fn local_servers_restart(id: String) -> Result<()> {
    Ok(local_servers::restart(&id).await?)
}

#[tauri::command]
fn local_servers_kill(id: String) {
    local_servers::kill(&id);
}

#[tauri::command]
async fn local_servers_send_command(id: String, command: String) -> Result<()> {
    Ok(local_servers::send_command(&id, &command).await?)
}

#[tauri::command]
fn local_servers_console(id: String) -> Vec<String> {
    local_servers::console(&id)
}

#[tauri::command]
async fn local_servers_edit(
    id: String,
    edit: EditLocalServer,
) -> Result<LocalServerInfo> {
    Ok(local_servers::edit(&id, edit).await?)
}

#[tauri::command]
async fn local_servers_default_locations()
-> Result<local_servers::DefaultLocations> {
    Ok(local_servers::default_locations().await?)
}

#[tauri::command]
async fn local_servers_detect_existing(
    folder: std::path::PathBuf,
) -> Result<local_servers::detect::DetectedServer> {
    Ok(local_servers::detect_existing(folder).await?)
}

#[tauri::command]
async fn local_servers_move_server_folder(
    id: String,
    parent: std::path::PathBuf,
) -> Result<LocalServerInfo> {
    Ok(local_servers::move_server_folder(&id, parent).await?)
}

#[tauri::command]
async fn local_servers_move_backups_folder(
    id: String,
    parent: std::path::PathBuf,
) -> Result<LocalServerInfo> {
    Ok(local_servers::move_backups_folder(&id, parent).await?)
}

#[tauri::command]
async fn local_servers_get_properties(
    id: String,
) -> Result<BTreeMap<String, String>> {
    Ok(local_servers::get_properties(&id).await?)
}

#[tauri::command]
async fn local_servers_set_properties(
    id: String,
    properties: BTreeMap<String, String>,
) -> Result<()> {
    Ok(local_servers::set_properties(&id, properties).await?)
}

#[tauri::command]
async fn local_servers_delete(id: String) -> Result<()> {
    Ok(local_servers::delete(&id).await?)
}

#[tauri::command]
async fn local_servers_stats(id: String) -> Result<ServerStats> {
    Ok(local_servers::stats(&id).await?)
}

#[tauri::command]
async fn local_servers_running() -> Result<Vec<LocalServerInfo>> {
    Ok(local_servers::running().await?)
}

#[tauri::command]
async fn local_servers_fs_list(
    id: String,
    path: String,
) -> Result<Vec<FileEntry>> {
    Ok(local_servers::files::list(&id, &path).await?)
}

#[tauri::command]
async fn local_servers_fs_stat(id: String, path: String) -> Result<FileEntry> {
    Ok(local_servers::files::stat(&id, &path).await?)
}

#[tauri::command]
async fn local_servers_fs_read(
    id: String,
    path: String,
) -> Result<tauri::ipc::Response> {
    Ok(tauri::ipc::Response::new(
        local_servers::files::read(&id, &path).await?,
    ))
}

/// The file's bytes come as the raw request body; `id` and `path` as headers.
#[tauri::command]
async fn local_servers_fs_write(
    request: tauri::ipc::Request<'_>,
) -> Result<()> {
    let header = |name: &str| -> Result<String> {
        let value = request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| anyhow::anyhow!("missing {name}"))?;
        Ok(urlencoding::decode(value)
            .map_err(anyhow::Error::from)?
            .into_owned())
    };
    let id = header("x-server-id")?;
    let path = header("x-path")?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(anyhow::anyhow!("Expected the file's bytes").into());
    };
    Ok(local_servers::files::write(&id, &path, bytes).await?)
}

#[tauri::command]
async fn local_servers_fs_copy_in(
    id: String,
    path: String,
    source: PathBuf,
) -> Result<()> {
    Ok(local_servers::files::copy_in(&id, &path, &source).await?)
}

#[tauri::command]
async fn local_servers_fs_create_folder(
    id: String,
    path: String,
) -> Result<()> {
    Ok(local_servers::files::create_folder(&id, &path).await?)
}

#[tauri::command]
async fn local_servers_fs_rename(
    id: String,
    from: String,
    to: String,
) -> Result<()> {
    Ok(local_servers::files::rename(&id, &from, &to).await?)
}

#[tauri::command]
async fn local_servers_fs_delete(id: String, paths: Vec<String>) -> Result<()> {
    Ok(local_servers::files::delete(&id, &paths).await?)
}

#[tauri::command]
async fn local_servers_fs_unzip(id: String, path: String) -> Result<()> {
    Ok(local_servers::files::unzip(&id, &path).await?)
}

#[tauri::command]
async fn local_servers_fs_zip(
    id: String,
    parent: String,
    names: Vec<String>,
    target: String,
) -> Result<String> {
    Ok(local_servers::files::zip(&id, &parent, &names, &target).await?)
}

#[tauri::command]
async fn local_servers_get_close_behavior() -> Result<CloseBehavior> {
    Ok(local_servers::close_behavior().await?)
}

#[tauri::command]
async fn local_servers_set_close_behavior(
    behavior: CloseBehavior,
) -> Result<()> {
    local_servers::set_close_behavior(behavior).await?;
    CLOSE_BEHAVIOR.store(behavior_to_u8(behavior), Ordering::Relaxed);
    Ok(())
}

/// The answer from the "servers are still running" pop-up.
#[tauri::command]
async fn local_servers_close_choice<R: Runtime>(
    app: AppHandle<R>,
    keep_running: bool,
    remember: bool,
) -> Result<()> {
    let behavior = if keep_running {
        CloseBehavior::KeepRunning
    } else {
        CloseBehavior::StopServers
    };
    if remember {
        local_servers_set_close_behavior(behavior).await?;
    }
    if keep_running {
        hide_to_tray(&app);
    } else {
        CLOSE_CONFIRMED.store(true, Ordering::Relaxed);
        if let Some(window) = app.get_window(MAIN_WINDOW) {
            let _ = window.hide();
            let _ = window.close();
        }
    }
    Ok(())
}

#[tauri::command]
async fn local_servers_analytics(
    id: String,
) -> Result<Vec<local_servers::analytics::AnalyticsSample>> {
    Ok(local_servers::analytics(&id).await?)
}

#[tauri::command]
async fn local_servers_clear_analytics(id: String) -> Result<()> {
    Ok(local_servers::clear_analytics(&id).await?)
}

#[tauri::command]
async fn local_servers_java_info(
    software: ServerSoftware,
    game_version: String,
) -> Result<local_servers::JavaInfo> {
    Ok(local_servers::java_info(software, &game_version).await?)
}

#[tauri::command]
async fn local_servers_bedrock_support(
    software: ServerSoftware,
    game_version: String,
) -> Result<local_servers::extras::BedrockSupport> {
    Ok(local_servers::bedrock_support(software, &game_version).await)
}

#[tauri::command]
async fn local_servers_backups(
    id: String,
) -> Result<local_servers::backups::BackupList> {
    Ok(local_servers::backups_list(&id).await?)
}

#[tauri::command]
async fn local_servers_backup_create(
    id: String,
    name: Option<String>,
) -> Result<String> {
    Ok(local_servers::backup_create(&id, name).await?)
}

#[tauri::command]
async fn local_servers_backup_delete(
    id: String,
    backup_id: String,
) -> Result<()> {
    Ok(local_servers::backup_delete(&id, &backup_id).await?)
}

#[tauri::command]
async fn local_servers_backup_edit(
    id: String,
    backup_id: String,
    name: Option<String>,
    locked: Option<bool>,
) -> Result<()> {
    Ok(local_servers::backup_edit(&id, &backup_id, name, locked).await?)
}

#[tauri::command]
async fn local_servers_backup_restore(
    id: String,
    backup_id: String,
) -> Result<()> {
    Ok(local_servers::backup_restore(&id, &backup_id).await?)
}

#[tauri::command]
async fn local_servers_backup_set_auto(
    id: String,
    keep: Option<usize>,
    interval_hours: Option<u32>,
    limit: Option<usize>,
) -> Result<()> {
    Ok(
        local_servers::backup_set_auto(&id, keep, interval_hours, limit)
            .await?,
    )
}

#[tauri::command]
async fn local_servers_players(
    id: String,
) -> Result<local_servers::players::Players> {
    Ok(local_servers::players(&id).await?)
}

#[tauri::command]
async fn local_servers_edit_players(
    id: String,
    list: local_servers::players::PlayerList,
    add: bool,
    name: String,
) -> Result<()> {
    Ok(local_servers::edit_players(&id, list, add, &name).await?)
}

#[tauri::command]
async fn local_servers_reset_world(
    id: String,
    seed: Option<String>,
) -> Result<()> {
    Ok(local_servers::reset_world(&id, seed).await?)
}

#[tauri::command]
async fn local_servers_replace_world(
    id: String,
    source: PathBuf,
) -> Result<()> {
    Ok(local_servers::replace_world(&id, source).await?)
}

#[tauri::command]
async fn local_servers_set_bedrock(
    id: String,
    enabled: bool,
) -> Result<LocalServerInfo> {
    Ok(local_servers::set_bedrock(&id, enabled).await?)
}

#[tauri::command]
async fn local_servers_repair_pack_content(id: String) -> Result<bool> {
    Ok(local_servers::repair_pack_content(&id).await?)
}

#[tauri::command]
async fn local_servers_prepare_java_plugins(id: String) -> Result<bool> {
    Ok(local_servers::prepare_java_plugins(&id).await?)
}
