//! Sylvite addition: runs local servers and keeps track of them
//! while they run.
//!
//! On macOS and Linux each server runs in Sylvite's sandbox, which can only
//! write to the server's own folder and read its Java. On Windows it runs
//! contained in a job object instead (see `mod.rs` for why). Its console is
//! kept in memory (the last [`CONSOLE_LINES`] lines) and every line and
//! state change is sent out as a [`ServerEvent`].

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, PipeWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use anyhow::{Context, bail};
use dashmap::DashMap;
use modrinth_sandbox::{SandboxCommand, SandboxEnv, SandboxStdio};
use serde::Serialize;
use tokio::sync::{broadcast, oneshot, watch};

use super::software::{Launch, ServerSoftware};

/// How many console lines are kept per server.
pub const CONSOLE_LINES: usize = 2000;

/// Shared AppContainer for every local server, so Windows only asks once
/// for the localhost exemption.
const APP_CONTAINER_NAME: &str = "SylviteServers";

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Stopped,
    Installing,
    Starting,
    Running,
    Stopping,
    Crashed,
}

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ServerEvent {
    Console {
        id: String,
        line: String,
    },
    State {
        id: String,
        state: ServerState,
        exit_code: Option<i32>,
    },
    Install {
        id: String,
        message: String,
        fraction: Option<f32>,
    },
    /// The server's folder reached its storage limit.
    StorageFull {
        id: String,
        name: String,
        limit: String,
        stopped: bool,
    },
}

#[derive(Serialize, Clone, Copy, Debug)]
pub struct ProcessStats {
    pub memory_bytes: u64,
    /// Share of the whole PC's processor, 0 to 100.
    pub cpu_percent: f32,
    pub uptime_secs: u64,
}

/// What is needed to start one server process.
#[derive(Clone, Debug)]
pub struct StartSpec {
    pub id: String,
    pub software: ServerSoftware,
    /// The server folder: the only folder the server may write to.
    pub dir: PathBuf,
    /// Java to run with; not used for native servers.
    pub java: Option<PathBuf>,
    pub launch: Launch,
    pub memory_mb: u32,
    pub port: u16,
    /// Extra Java arguments, put before `-jar`.
    pub jvm_args: Vec<String>,
}

struct Running {
    pid: Option<u32>,
    started: std::time::Instant,
    stdin: std::sync::Mutex<Option<PipeWriter>>,
    kill: std::sync::Mutex<Option<oneshot::Sender<()>>>,
    exited: watch::Receiver<bool>,
    stop_command: &'static str,
}

pub struct Supervisor {
    states: DashMap<String, ServerState>,
    consoles: DashMap<String, VecDeque<String>>,
    running: DashMap<String, Arc<Running>>,
    events: broadcast::Sender<ServerEvent>,
}

static SUPERVISOR: LazyLock<Supervisor> = LazyLock::new(|| Supervisor {
    states: DashMap::new(),
    consoles: DashMap::new(),
    running: DashMap::new(),
    events: broadcast::channel(1024).0,
});

pub fn supervisor() -> &'static Supervisor {
    &SUPERVISOR
}

impl Supervisor {
    pub fn subscribe(&self) -> broadcast::Receiver<ServerEvent> {
        self.events.subscribe()
    }

    pub fn state(&self, id: &str) -> ServerState {
        self.states
            .get(id)
            .map_or(ServerState::Stopped, |s| *s.value())
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.running.contains_key(id)
            || self.state(id) == ServerState::Installing
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.running.iter().map(|e| e.key().clone()).collect()
    }

    pub fn console(&self, id: &str) -> Vec<String> {
        self.consoles
            .get(id)
            .map(|c| c.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_console(&self, id: &str) {
        self.consoles.remove(id);
    }

    pub fn forget(&self, id: &str) {
        self.states.remove(id);
        self.consoles.remove(id);
    }

    pub(super) fn set_state(
        &self,
        id: &str,
        state: ServerState,
        exit_code: Option<i32>,
    ) {
        self.states.insert(id.to_string(), state);
        let _ = self.events.send(ServerEvent::State {
            id: id.to_string(),
            state,
            exit_code,
        });
    }

    pub(super) fn push_line(&self, id: &str, line: String) {
        {
            let mut console = self.consoles.entry(id.to_string()).or_default();
            if console.len() >= CONSOLE_LINES {
                console.pop_front();
            }
            console.push_back(line.clone());
        }
        let _ = self.events.send(ServerEvent::Console {
            id: id.to_string(),
            line,
        });
    }

    pub(super) fn storage_full(
        &self,
        id: &str,
        name: &str,
        limit: String,
        stopped: bool,
    ) {
        let _ = self.events.send(ServerEvent::StorageFull {
            id: id.to_string(),
            name: name.to_string(),
            limit,
            stopped,
        });
    }

    pub(super) fn install_progress(
        &self,
        id: &str,
        message: impl Into<String>,
        fraction: Option<f32>,
    ) {
        let message = message.into();
        self.push_line(id, format!("[Sylvite] {message}"));
        let _ = self.events.send(ServerEvent::Install {
            id: id.to_string(),
            message,
            fraction,
        });
    }

    /// Starts a server in the sandbox. Returns once the process is running;
    /// its state turns to [`ServerState::Running`] when it is ready for
    /// players.
    pub async fn start(
        &self,
        env: &SandboxEnv,
        sandboxed: bool,
        spec: StartSpec,
    ) -> anyhow::Result<()> {
        if self.running.contains_key(&spec.id) {
            bail!("This server is already running");
        }
        if !port_is_free(spec.port) {
            bail!(
                "Port {} is already used by another program or server. Pick a different port in the server's settings.",
                spec.port
            );
        }

        let (executable, args, java_home) = launch_args(&spec)?;
        let command = sandbox_command(
            executable, args, &spec.dir, java_home, sandboxed, true,
        );

        self.clear_console(&spec.id);
        self.set_state(&spec.id, ServerState::Starting, None);
        self.push_line(&spec.id, "[Sylvite] Starting the server".into());

        let mut child = match env.spawn(command).await {
            Ok(child) => child,
            Err(error) => {
                self.set_state(&spec.id, ServerState::Crashed, None);
                return Err(error.context("Couldn't start the server"));
            }
        };

        let job = match contain(&child, Some(spec.memory_mb)) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill().await;
                self.set_state(&spec.id, ServerState::Crashed, None);
                return Err(error);
            }
        };

        let (kill_tx, kill_rx) = oneshot::channel();
        let (exited_tx, exited_rx) = watch::channel(false);
        let running = Arc::new(Running {
            pid: child.id(),
            started: std::time::Instant::now(),
            stdin: std::sync::Mutex::new(child.stdin.take()),
            kill: std::sync::Mutex::new(Some(kill_tx)),
            exited: exited_rx,
            stop_command: spec.software.stop_command(),
        });
        self.running.insert(spec.id.clone(), running);

        for pipe in [child.stdout.take(), child.stderr.take()]
            .into_iter()
            .flatten()
        {
            let id = spec.id.clone();
            std::thread::Builder::new()
                .name(format!("local-server-{id}"))
                .spawn(move || read_lines(&id, pipe))
                .context("Couldn't read the server console")?;
        }

        // Some servers never print a clear "ready" line, so also watch for
        // the port to open.
        {
            let id = spec.id.clone();
            let port = spec.port;
            let mut exited = exited_tx.subscribe();
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = exited.changed() => return,
                        () = tokio::time::sleep(Duration::from_secs(2)) => {}
                    }
                    let sup = supervisor();
                    if sup.state(&id) != ServerState::Starting {
                        return;
                    }
                    if tokio::net::TcpStream::connect(("127.0.0.1", port))
                        .await
                        .is_ok()
                    {
                        if sup.state(&id) == ServerState::Starting {
                            sup.set_state(&id, ServerState::Running, None);
                        }
                        return;
                    }
                }
            });
        }

        if let Ok(root) = super::folders::data_dir(&spec.id).await {
            tokio::spawn(super::analytics::record(
                spec.id.clone(),
                root,
                spec.port,
                u64::from(spec.memory_mb) * 1024 * 1024,
                exited_tx.subscribe(),
            ));
        }

        let id = spec.id.clone();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => status,
                _ = kill_rx => {
                    let _ = child.kill().await;
                    child.wait().await
                }
            };
            drop(job);
            let sup = supervisor();
            let stopping = sup.state(&id) == ServerState::Stopping;
            sup.running.remove(&id);
            let _ = exited_tx.send(true);
            let (code, clean) = match &status {
                Ok(status) => (status.code(), status.success()),
                Err(_) => (None, false),
            };
            sup.push_line(
                &id,
                match code {
                    Some(code) => {
                        format!(
                            "[Sylvite] The server stopped (exit code {code})"
                        )
                    }
                    None => "[Sylvite] The server stopped".to_string(),
                },
            );
            let state = if stopping || clean {
                ServerState::Stopped
            } else {
                ServerState::Crashed
            };
            sup.set_state(&id, state, code);
        });
        Ok(())
    }

    /// Memory, CPU and uptime of a running server, or `None` if it isn't
    /// running.
    pub fn stats(&self, id: &str) -> Option<ProcessStats> {
        let running = self.running.get(id)?.value().clone();
        let uptime_secs = running.started.elapsed().as_secs();
        let Some(pid) = running.pid else {
            return Some(ProcessStats {
                memory_bytes: 0,
                cpu_percent: 0.0,
                uptime_secs,
            });
        };
        static SYSTEM: LazyLock<std::sync::Mutex<sysinfo::System>> =
            LazyLock::new(|| std::sync::Mutex::new(sysinfo::System::new()));
        let mut system = SYSTEM.lock().unwrap_or_else(|e| e.into_inner());
        let pid = sysinfo::Pid::from_u32(pid);
        system.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::Some(&[pid]),
            true,
            sysinfo::ProcessRefreshKind::nothing()
                .with_memory()
                .with_cpu(),
        );
        let cores = std::thread::available_parallelism()
            .map_or(1, std::num::NonZero::get) as f32;
        Some(match system.process(pid) {
            Some(process) => ProcessStats {
                memory_bytes: process.memory(),
                cpu_percent: process.cpu_usage() / cores,
                uptime_secs,
            },
            None => ProcessStats {
                memory_bytes: 0,
                cpu_percent: 0.0,
                uptime_secs,
            },
        })
    }

    /// Types a command into the server console.
    pub async fn send_command(
        &self,
        id: &str,
        command: &str,
    ) -> anyhow::Result<()> {
        let running = self
            .running
            .get(id)
            .map(|r| r.value().clone())
            .context("This server isn't running")?;
        let line = format!("{}\n", command.trim_end_matches(['\r', '\n']));
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let mut stdin =
                running.stdin.lock().unwrap_or_else(|e| e.into_inner());
            let stdin = stdin.as_mut().context("The console is closed")?;
            stdin.write_all(line.as_bytes())?;
            stdin.flush()?;
            Ok(())
        })
        .await??;
        Ok(())
    }

    /// Stops a server the way its own `stop` command does, and forces it
    /// closed if it hasn't stopped within `timeout`.
    pub async fn stop(
        &self,
        id: &str,
        timeout: Duration,
    ) -> anyhow::Result<()> {
        let Some(running) = self.running.get(id).map(|r| r.value().clone())
        else {
            return Ok(());
        };
        self.set_state(id, ServerState::Stopping, None);
        if self.send_command(id, running.stop_command).await.is_err() {
            self.kill(id);
        }
        let mut exited = running.exited.clone();
        let finished =
            tokio::time::timeout(timeout, exited.wait_for(|done| *done))
                .await
                .is_ok();
        if !finished {
            self.push_line(
                id,
                "[Sylvite] The server didn't stop in time, closing it".into(),
            );
            self.kill(id);
            let _ = tokio::time::timeout(
                Duration::from_secs(10),
                exited.wait_for(|done| *done),
            )
            .await;
        }
        Ok(())
    }

    /// Closes a server straight away, without saving.
    pub fn kill(&self, id: &str) {
        if let Some(running) = self.running.get(id) {
            if self.state(id) != ServerState::Stopping {
                self.set_state(id, ServerState::Stopping, None);
            }
            if let Some(kill) = running
                .kill
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                let _ = kill.send(());
            }
        }
    }

    /// Stops every running server, for when Sylvite closes.
    pub async fn stop_all(&self, timeout: Duration) {
        let ids = self.running_ids();
        futures::future::join_all(ids.iter().map(|id| self.stop(id, timeout)))
            .await;
    }
}

fn read_lines(id: &str, pipe: std::io::PipeReader) {
    let sup = supervisor();
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf)
            .trim_end_matches(['\r', '\n'])
            .to_string();
        if sup.state(id) == ServerState::Starting && is_ready_line(&line) {
            sup.set_state(id, ServerState::Running, None);
        }
        sup.push_line(id, line);
    }
}

/// Puts a server in a Windows job object, so it closes when Sylvite does
/// (even if Sylvite crashes) and can't use much more memory than it was
/// given. Dropping the returned job closes the server.
#[cfg(windows)]
fn contain(
    child: &modrinth_sandbox::SandboxChild,
    memory_mb: Option<u32>,
) -> anyhow::Result<job::Job> {
    let pid = child.id().context("The server closed straight away")?;
    job::Job::contain(pid, memory_mb.map(job_memory_limit))
}

#[cfg(not(windows))]
fn contain(
    _child: &modrinth_sandbox::SandboxChild,
    _memory_mb: Option<u32>,
) -> anyhow::Result<()> {
    Ok(())
}

/// The whole process's memory cap: the Java memory plus room for Java
/// itself, threads and native libraries.
fn job_memory_limit(memory_mb: u32) -> u64 {
    let mb = u64::from(memory_mb);
    (mb + (mb / 2).max(1024)) * 1024 * 1024
}

#[cfg(windows)]
mod job {
    use anyhow::Context;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    pub struct Job(HANDLE);

    // The handle is only used to close the job.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn contain(
            pid: u32,
            memory_bytes: Option<u64>,
        ) -> anyhow::Result<Self> {
            unsafe {
                let job = Job(CreateJobObjectW(None, None)
                    .context("Couldn't set up the server's limits")?);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags =
                    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if let Some(bytes) = memory_bytes {
                    info.BasicLimitInformation.LimitFlags |=
                        JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                    info.ProcessMemoryLimit = bytes as usize;
                }
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
                .context("Couldn't set up the server's limits")?;
                let process = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_TERMINATE,
                    false,
                    pid,
                )
                .context("Couldn't set up the server's limits")?;
                let assigned = AssignProcessToJobObject(job.0, process);
                let _ = CloseHandle(process);
                assigned.context("Couldn't set up the server's limits")?;
                Ok(job)
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Lines servers print once players can join.
fn is_ready_line(line: &str) -> bool {
    (line.contains("Done (") && line.contains(")!"))
        || line.contains("You now can connect to the server")
        || line.contains("Server is now running")
}

/// Whether nothing else is listening on `port`.
pub fn port_is_free(port: u16) -> bool {
    std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// Uses `java` instead of `javaw` on Windows, since `javaw` has no console.
pub fn console_java(java: &Path) -> PathBuf {
    let name = java.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.eq_ignore_ascii_case("javaw.exe") {
        let java_exe = java.with_file_name("java.exe");
        if java_exe.exists() {
            return java_exe;
        }
    }
    java.to_path_buf()
}

/// The Java install folder (the one holding `bin`).
fn java_home(java: &Path) -> Option<PathBuf> {
    java.parent()?.parent().map(Path::to_path_buf)
}

fn launch_args(
    spec: &StartSpec,
) -> anyhow::Result<(PathBuf, Vec<String>, Option<PathBuf>)> {
    if let Launch::Native { exe } = &spec.launch {
        let home = spec
            .java
            .as_deref()
            .map(console_java)
            .and_then(|java| java_home(&java));
        return Ok((spec.dir.join(exe), Vec::new(), home));
    }
    let java = console_java(
        spec.java
            .as_deref()
            .context("No Java was found for this server")?,
    );
    let mut args = vec![
        format!("-Xms{}M", (spec.memory_mb / 4).max(256).min(spec.memory_mb)),
        format!("-Xmx{}M", spec.memory_mb),
        // Keep the server's temporary files in its own folder.
        format!("-Djava.io.tmpdir={}", spec.dir.join("tmp").display()),
    ];
    args.extend(spec.jvm_args.iter().cloned());
    match &spec.launch {
        Launch::Jar { jar } => {
            args.push("-jar".into());
            args.push(jar.clone());
        }
        Launch::ArgsFile { base } => {
            let file = if cfg!(windows) {
                "win_args.txt"
            } else {
                "unix_args.txt"
            };
            args.push(format!("@{base}/{file}"));
        }
        Launch::Native { .. } => unreachable!(),
    }
    if spec.software == ServerSoftware::Velocity {
        args.push("--port".into());
        args.push(spec.port.to_string());
    } else {
        args.push("nogui".into());
    }
    let home = java_home(&java);
    Ok((java, args, home))
}

/// Builds the sandbox command for a server or installer in `dir`.
pub(super) fn sandbox_command(
    executable: PathBuf,
    args: Vec<String>,
    dir: &Path,
    java_home: Option<PathBuf>,
    sandboxed: bool,
    pipe_stdin: bool,
) -> SandboxCommand {
    let mut cmd = SandboxCommand::default();
    cmd.is_jvm = java_home.is_some();
    cmd.executable = executable;
    cmd.args = args.into_iter().map(Into::into).collect();
    cmd.working_directory = Some(dir.to_path_buf());
    cmd.ensure_dirs_exist = vec![dir.to_path_buf(), dir.join("tmp")];
    cmd.read_write_paths = vec![dir.to_path_buf()];
    let java_home_env = java_home.clone();
    cmd.read_only_paths = java_home.into_iter().collect();
    cmd.allow_network = true;
    cmd.die_with_parent = true;
    if sandboxed {
        cmd.passthrough_environment =
            modrinth_sandbox::minecraft::MINECRAFT_PASSTHROUGH_ENVIRONMENT
                .iter()
                .map(|name| (*name).into())
                .collect();
    } else {
        cmd.extra_environment = std::env::vars_os()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
    }
    if let Some(home) = java_home_env {
        cmd.extra_environment
            .insert("JAVA_HOME".into(), home.into_os_string().into());
    }
    cmd.stdin = if pipe_stdin {
        SandboxStdio::Pipe
    } else {
        SandboxStdio::Null
    };
    cmd.stdout = SandboxStdio::Pipe;
    cmd.stderr = SandboxStdio::Pipe;
    cmd.app_container_name = APP_CONTAINER_NAME.into();
    cmd.app_container_description =
        "Minecraft servers hosted on this PC by Sylvite".into();
    cmd
}

/// Runs a program (like an installer) in the sandbox until it exits,
/// showing its output in the server's console.
pub(super) async fn run_to_end(
    env: &SandboxEnv,
    id: &str,
    command: SandboxCommand,
) -> anyhow::Result<()> {
    let mut child = env.spawn(command).await?;
    let job = contain(&child, None)?;
    let mut readers = Vec::new();
    for pipe in [child.stdout.take(), child.stderr.take()]
        .into_iter()
        .flatten()
    {
        let id = id.to_string();
        readers.push(std::thread::spawn(move || {
            let sup = supervisor();
            let reader = BufReader::new(pipe);
            for line in reader.split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line)
                    .trim_end_matches('\r')
                    .to_string();
                sup.push_line(&id, line);
            }
        }));
    }
    let status = child.wait().await?;
    drop(job);
    tokio::task::spawn_blocking(move || {
        for reader in readers {
            let _ = reader.join();
        }
    })
    .await?;
    if !status.success() {
        bail!(
            "The installer failed (exit code {})",
            status
                .code()
                .map_or("unknown".to_string(), |c| c.to_string())
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_lines() {
        assert!(is_ready_line(
            "[12:00:00 INFO]: Done (3.204s)! For help, type \"help\""
        ));
        assert!(is_ready_line("[12:00:00 INFO]: Done (1.20s)!"));
        assert!(!is_ready_line("[12:00:00 INFO]: Preparing spawn area"));
    }
}
