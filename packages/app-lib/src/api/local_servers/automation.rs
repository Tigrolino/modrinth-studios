//! Things Sylvite does for a server by itself: start it with Sylvite or the
//! PC, restart it after a crash or once a day, and stop it when nobody plays.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveTime};
use serde::{Deserialize, Serialize};

use super::runner::{ServerEvent, ServerState, supervisor};

/// The server's "Startup" and "Java & memory" settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ServerOptions {
    /// Starts the server whenever Sylvite opens.
    pub auto_start: bool,
    /// Opens Sylvite in the tray when the PC turns on and starts the server.
    pub boot_start: bool,
    pub restart_on_crash: bool,
    /// Local time of a daily restart, as `HH:MM`.
    pub daily_restart: Option<String>,
    /// Stops the server after this many minutes without players.
    pub stop_when_empty_minutes: Option<u32>,
    /// A Java version picked by hand instead of the one Minecraft needs.
    pub java_major: Option<u32>,
    /// Aikar's garbage collector flags.
    pub performance_flags: bool,
    pub extra_jvm_args: String,
    /// The most space the server's folder may use, in MB. No limit when
    /// missing. Backups don't count, they live in their own folder.
    pub storage_limit_mb: Option<u64>,
    /// Stops the server when it's full, instead of only saying so.
    pub storage_enforce: bool,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            auto_start: false,
            boot_start: false,
            restart_on_crash: true,
            daily_restart: None,
            stop_when_empty_minutes: None,
            java_major: None,
            performance_flags: true,
            extra_jvm_args: String::new(),
            storage_limit_mb: None,
            storage_enforce: false,
        }
    }
}

/// The flag Sylvite is started with when the PC turns on.
pub const BOOT_FLAG: &str = "--sylvite-boot";

/// Java skips any flag it doesn't know instead of refusing to start, since
/// some of these were removed in newer Java versions.
const AIKAR_FLAGS: &[&str] = &[
    "-XX:+IgnoreUnrecognizedVMOptions",
    "-XX:+UseG1GC",
    "-XX:+ParallelRefProcEnabled",
    "-XX:MaxGCPauseMillis=200",
    "-XX:+UnlockExperimentalVMOptions",
    "-XX:+DisableExplicitGC",
    "-XX:+AlwaysPreTouch",
    "-XX:G1NewSizePercent=30",
    "-XX:G1MaxNewSizePercent=40",
    "-XX:G1HeapRegionSize=8M",
    "-XX:G1ReservePercent=20",
    "-XX:G1HeapWastePercent=5",
    "-XX:G1MixedGCCountTarget=4",
    "-XX:InitiatingHeapOccupancyPercent=15",
    "-XX:G1MixedGCLiveThresholdPercent=90",
    "-XX:SurvivorRatio=32",
    "-XX:+PerfDisableSharedMem",
    "-XX:MaxTenuringThreshold=1",
];

/// Extra Java arguments from the options, before `-jar`.
pub fn jvm_args(options: &ServerOptions) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if options.performance_flags {
        args.extend(AIKAR_FLAGS.iter().map(|flag| (*flag).to_string()));
    }
    args.extend(split_args(&options.extra_jvm_args));
    args
}

/// Splits on spaces, keeping "quoted parts" together.
fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn parse_time(text: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(text.trim(), "%H:%M").ok()
}

/// Checks the options before saving them.
pub fn validate(options: &mut ServerOptions) -> anyhow::Result<()> {
    if let Some(time) = &options.daily_restart {
        let time = parse_time(time).ok_or_else(|| {
            anyhow::anyhow!("Write the restart time like 04:00")
        })?;
        options.daily_restart = Some(time.format("%H:%M").to_string());
    }
    if let Some(minutes) = options.stop_when_empty_minutes {
        options.stop_when_empty_minutes = Some(minutes.clamp(1, 24 * 60));
    }
    options.extra_jvm_args = options.extra_jvm_args.trim().to_string();
    if let Some(limit) = options.storage_limit_mb {
        options.storage_limit_mb = Some(limit.clamp(1024, 16 * 1024 * 1024));
    }
    Ok(())
}

/// Servers that got as far as "ready for players" since they last started.
/// Only those are restarted after a crash: one that can't even start would
/// just fail again.
static REACHED_RUNNING: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

static CRASHES: LazyLock<Mutex<HashMap<String, Vec<Instant>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static WATCHED: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
const MAX_CRASH_RESTARTS: usize = 3;

/// Records whether a server reached "running"; true for a crash of one that
/// did, which is worth restarting.
fn crash_should_restart(
    id: &str,
    state: ServerState,
    exit_code: Option<i32>,
) -> bool {
    let mut reached = REACHED_RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    match state {
        ServerState::Running => {
            reached.insert(id.to_string());
            false
        }
        ServerState::Crashed if exit_code.is_some() => reached.remove(id),
        ServerState::Stopped => {
            reached.remove(id);
            false
        }
        _ => false,
    }
}

/// Restarts servers that crash, when they are set to. Runs for as long as
/// Sylvite does; call it once.
pub fn spawn_crash_restarts() {
    tokio::spawn(async move {
        let mut events = supervisor().subscribe();
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    continue;
                }
                Err(_) => break,
            };
            let ServerEvent::State {
                id,
                state,
                exit_code,
            } = event
            else {
                continue;
            };
            if !crash_should_restart(&id, state, exit_code) {
                continue;
            }
            let Ok(server) = super::read_meta(&id).await else {
                continue;
            };
            if !server.options.restart_on_crash || server.launch.is_none() {
                continue;
            }
            let allowed = {
                let mut crashes =
                    CRASHES.lock().unwrap_or_else(|e| e.into_inner());
                let list = crashes.entry(id.clone()).or_default();
                list.retain(|at| at.elapsed() < CRASH_WINDOW);
                list.push(Instant::now());
                list.len() <= MAX_CRASH_RESTARTS
            };
            let sup = supervisor();
            if !allowed {
                sup.push_line(
                    &id,
                    "[Sylvite] The server keeps crashing, so it won't be restarted again. Check the console above.".into(),
                );
                continue;
            }
            sup.push_line(
                &id,
                "[Sylvite] The server crashed. Restarting it in 5 seconds"
                    .into(),
            );
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                if supervisor().state(&id) == ServerState::Crashed
                    && let Err(error) = super::start(&id).await
                {
                    tracing::warn!("Couldn't restart {id}: {error}");
                }
            });
        }
    });
}

/// Starts the servers set to start with Sylvite (or with the PC).
pub async fn start_on_launch(boot: bool) {
    let Ok(servers) = super::list().await else {
        return;
    };
    for info in servers {
        let options = &info.server.options;
        let wanted = options.auto_start || (boot && options.boot_start);
        if wanted
            && info.installed
            && !supervisor().is_busy(&info.server.id)
            && let Err(error) = super::start(&info.server.id).await
        {
            tracing::warn!(
                "Couldn't start {} with Sylvite: {error}",
                info.server.id
            );
        }
    }
}

/// A storage limit for people, like "10 GB" or "512 MB".
pub fn storage_text(limit_mb: u64) -> String {
    if limit_mb >= 1024 && limit_mb.is_multiple_of(1024) {
        format!("{} GB", limit_mb / 1024)
    } else if limit_mb >= 1024 {
        format!("{:.1} GB", limit_mb as f64 / 1024.0)
    } else {
        format!("{limit_mb} MB")
    }
}

/// While a server runs: the daily restart, stopping it when empty and
/// stopping it when its storage is full.
pub fn spawn_watch(id: String, port: u16) {
    {
        let mut watched = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
        if !watched.insert(id.clone()) {
            return;
        }
    }
    tokio::spawn(async move {
        let started_day = Local::now().date_naive();
        let mut empty_since: Option<Instant> = None;
        let started = Local::now().time();
        let mut storage_warned = false;
        let mut storage_full = false;
        let mut rounds: u64 = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let sup = supervisor();
            if !sup.is_busy(&id) {
                break;
            }
            if sup.state(&id) != ServerState::Running {
                continue;
            }
            let Ok(server) = super::read_meta(&id).await else {
                break;
            };
            let options = server.options;
            rounds += 1;

            if let Some(limit_mb) = options.storage_limit_mb
                && rounds.is_multiple_of(2)
            {
                let used = super::files::folder_size(&id).await.unwrap_or(0);
                let limit = limit_mb * 1024 * 1024;
                if used >= limit && !storage_full {
                    storage_full = true;
                    let size = storage_text(limit_mb);
                    if options.storage_enforce {
                        sup.push_line(
                            &id,
                            format!("[Sylvite] The server used all of its {size} of storage, stopping it"),
                        );
                        sup.storage_full(&id, &server.name, size, true);
                        let _ = sup
                            .send_command(&id, "say The server is out of storage and stops now")
                            .await;
                        let _ = super::stop(&id).await;
                        break;
                    }
                    sup.push_line(
                        &id,
                        format!("[Sylvite] The server used all of its {size} of storage"),
                    );
                    sup.storage_full(&id, &server.name, size, false);
                } else if used < limit {
                    storage_full = false;
                }
                if used >= limit / 10 * 9 {
                    if !storage_warned {
                        storage_warned = true;
                        sup.push_line(
                            &id,
                            format!(
                                "[Sylvite] The server used 90% of its {} of storage. It stops when it's full",
                                storage_text(limit_mb)
                            ),
                        );
                    }
                } else {
                    storage_warned = false;
                }
            }

            if let Some(at) =
                options.daily_restart.as_deref().and_then(parse_time)
            {
                let now = Local::now();
                let today = now.date_naive();
                let due = now.time() >= at
                    && !(today == started_day && started >= at);
                if due {
                    let _ = sup
                        .send_command(
                            &id,
                            "say The server restarts in 1 minute",
                        )
                        .await;
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    sup.push_line(&id, "[Sylvite] Daily restart".into());
                    let id = id.clone();
                    tokio::spawn(async move {
                        if let Err(error) = super::restart(&id).await {
                            tracing::warn!(
                                "Daily restart of {id} failed: {error}"
                            );
                        }
                    });
                    break;
                }
            }

            if let Some(minutes) = options.stop_when_empty_minutes {
                let online = crate::worlds::get_server_status(
                    &format!("127.0.0.1:{port}"),
                    None,
                )
                .await
                .ok()
                .and_then(|status| status.players.map(|p| p.online));
                if online == Some(0) {
                    let since = *empty_since.get_or_insert_with(Instant::now);
                    if since.elapsed()
                        >= Duration::from_secs(u64::from(minutes) * 60)
                    {
                        sup.push_line(
                            &id,
                            format!("[Sylvite] Nobody played for {minutes} minutes, stopping"),
                        );
                        let _ = super::stop(&id).await;
                        break;
                    }
                } else if online.is_some() {
                    empty_since = None;
                }
            } else {
                empty_since = None;
            }
        }
        WATCHED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
    });
}

/// Adds or removes Sylvite from the programs Windows starts at sign-in.
#[cfg(windows)]
pub fn set_launch_at_boot(enabled: bool) -> anyhow::Result<()> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_SET_VALUE,
    )?;
    if enabled {
        let exe = std::env::current_exe()?;
        run.set_value(
            "Sylvite",
            &format!("\"{}\" {BOOT_FLAG}", exe.display()),
        )?;
    } else {
        match run.delete_value("Sylvite") {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_launch_at_boot(_enabled: bool) -> anyhow::Result<()> {
    anyhow::bail!("Starting with the PC only works on Windows for now")
}
