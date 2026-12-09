//! Modrinth Studios addition: Minecraft servers hosted on this PC.
//!
//! Each server lives in `<config dir>/local_servers/<id>/`:
//! - `sylvite-server.json`: what Sylvite knows about it (outside the
//!   sandbox, so the server can't change it)
//! - `server/`: the server itself, the only folder it can write to
//!
//! [`software`] knows where to download each server software, [`install`]
//! downloads and installs it, and [`runner`] runs it in the sandbox.

pub mod analytics;
pub mod automation;
pub mod backups;
pub mod extras;
pub mod files;
pub mod install;
pub mod players;
pub mod properties;
pub mod runner;
pub mod software;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, bail};
use chrono::{DateTime, Utc};
use modrinth_sandbox::SandboxEnv;
use serde::{Deserialize, Serialize};

pub use runner::{ProcessStats, ServerEvent, ServerState, port_is_free};
pub use software::{GameVersion, Launch, ServerSoftware};

use crate::State;
use crate::util::fetch::REQWEST_CLIENT;

const META_FILE: &str = "sylvite-server.json";
const PACK_FILE: &str = "modpack.mrpack";
const SERVER_FOLDER: &str = "server";
/// How long a server gets to save and stop before it is closed.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(45);

/// What Sylvite stores about a local server.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LocalServer {
    pub id: String,
    pub name: String,
    pub software: ServerSoftware,
    pub game_version: String,
    /// The software's own build or version.
    #[serde(default)]
    pub build: Option<String>,
    pub memory_mb: u32,
    pub port: u16,
    /// How to start it; `None` until installed.
    #[serde(default)]
    pub launch: Option<Launch>,
    #[serde(default)]
    pub java_major: Option<u32>,
    pub created: DateTime<Utc>,
    /// The last install error, if installing failed.
    #[serde(default)]
    pub install_error: Option<String>,
    /// The exact Fabric, Quilt, NeoForge or Forge version, when a modpack
    /// needs one. `None` picks the newest stable one.
    #[serde(default)]
    pub loader_version: Option<String>,
    /// The port Bedrock players join on, when Geyser is added.
    #[serde(default)]
    pub bedrock_port: Option<u16>,
    /// The modpack the server was made from.
    #[serde(default)]
    pub modpack: Option<extras::ModpackSource>,
    #[serde(default)]
    pub options: automation::ServerOptions,
}

/// A server with its current state, as shown in the app.
#[derive(Serialize, Clone, Debug)]
pub struct LocalServerInfo {
    #[serde(flatten)]
    pub server: LocalServer,
    pub state: ServerState,
    pub installed: bool,
    /// Whether it runs in the sandbox. False only when the sandbox can't
    /// work on this computer.
    pub sandboxed: bool,
    pub folder: PathBuf,
    /// This PC's address on the home network.
    pub lan_ip: Option<String>,
}

/// What the setup screen sends to create a server.
#[derive(Deserialize, Clone, Debug)]
pub struct CreateLocalServer {
    pub name: String,
    pub software: ServerSoftware,
    pub game_version: String,
    #[serde(default)]
    pub memory_mb: Option<u32>,
    #[serde(default)]
    pub port: Option<u16>,
    /// Must be true for Minecraft server software.
    #[serde(default)]
    pub accept_eula: bool,
    /// Extra `server.properties` values, like `motd` or `gamemode`.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    /// Adds Geyser and Floodgate so Bedrock players can join.
    #[serde(default)]
    pub bedrock: bool,
    /// A singleplayer world folder to copy in as the server's world.
    #[serde(default)]
    pub world_from: Option<PathBuf>,
    /// A Modrinth modpack to install. Its software and Minecraft version
    /// replace `software` and `game_version`.
    #[serde(default)]
    pub modpack: Option<extras::ModpackSource>,
    /// Mods and settings to copy from one of the person's instances.
    #[serde(default)]
    pub instance: Option<extras::InstanceSource>,
    /// The exact loader version, for example to match an instance.
    #[serde(default)]
    pub loader_version: Option<String>,
}

/// Changes from the server's settings page. Missing fields stay the same.
#[derive(Deserialize, Clone, Debug, Default)]
pub struct EditLocalServer {
    pub name: Option<String>,
    pub memory_mb: Option<u32>,
    pub port: Option<u16>,
    pub options: Option<automation::ServerOptions>,
}

pub async fn servers_root() -> crate::Result<PathBuf> {
    let state = State::get().await?;
    Ok(state.directories.config_dir.join("local_servers"))
}

async fn server_root(id: &str) -> crate::Result<PathBuf> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("Unknown server");
    }
    Ok(servers_root().await?.join(id))
}

/// The server's own folder, for opening it in the file explorer.
pub async fn server_folder(id: &str) -> crate::Result<PathBuf> {
    Ok(server_root(id).await?.join(SERVER_FOLDER))
}

async fn read_meta(id: &str) -> crate::Result<LocalServer> {
    let path = server_root(id).await?.join(META_FILE);
    let text = tokio::fs::read_to_string(&path)
        .await
        .context("This server doesn't exist anymore")?;
    Ok(serde_json::from_str(&text)?)
}

async fn write_meta(server: &LocalServer) -> crate::Result<()> {
    let root = server_root(&server.id).await?;
    tokio::fs::create_dir_all(&root).await?;
    let tmp = root.join(format!("{META_FILE}.tmp"));
    tokio::fs::write(&tmp, serde_json::to_vec_pretty(server)?).await?;
    tokio::fs::rename(&tmp, root.join(META_FILE)).await?;
    Ok(())
}

/// Whether local servers run in the sandbox. Not on Windows: its sandbox
/// (AppContainer) blocks connections from the same PC, so nobody could join
/// from this PC. There they run contained instead: own folder, own Java,
/// a job object that closes them with Sylvite and caps their memory.
fn use_sandbox(state: &State) -> bool {
    !cfg!(windows) && state.sandbox_env.is_ok()
}

async fn sandbox() -> crate::Result<(SandboxEnv, bool)> {
    let state = State::get().await?;
    if !use_sandbox(&state) && cfg!(windows) {
        return Ok((state.sandbox_env_noop.clone(), false));
    }
    Ok(match &state.sandbox_env {
        Ok(env) => (env.clone(), true),
        Err(reason) => {
            tracing::warn!(
                "Local servers run without the sandbox, it isn't available: {reason}"
            );
            (state.sandbox_env_noop.clone(), false)
        }
    })
}

async fn info(server: LocalServer) -> crate::Result<LocalServerInfo> {
    let folder = server_folder(&server.id).await?;
    extras::migrate_data_dir(&folder).await;
    let sandboxed = use_sandbox(&*State::get().await?);
    Ok(LocalServerInfo {
        state: runner::supervisor().state(&server.id),
        installed: server.launch.is_some(),
        sandboxed,
        folder,
        server,
        lan_ip: extras::lan_ip(),
    })
}

/// Every local server, oldest first.
pub async fn list() -> crate::Result<Vec<LocalServerInfo>> {
    let root = servers_root().await?;
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(&root).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(out);
        }
        Err(e) => return Err(e.into()),
    };
    while let Some(entry) = entries.next_entry().await? {
        if !entry.file_type().await.is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        match read_meta(&id).await {
            Ok(server) => match info(server).await {
                Ok(server) => out.push(server),
                Err(error) => {
                    tracing::warn!("Skipping local server {id}: {error}");
                }
            },
            Err(error) => {
                tracing::warn!("Skipping local server folder {id}: {error}");
            }
        }
    }
    out.sort_by_key(|s| s.server.created);
    Ok(out)
}

pub async fn get(id: &str) -> crate::Result<LocalServerInfo> {
    info(read_meta(id).await?).await
}

/// Minecraft versions a software offers, newest first.
pub async fn versions(
    software: ServerSoftware,
) -> crate::Result<Vec<GameVersion>> {
    software::list_versions(&REQWEST_CLIENT, software).await
}

/// A free port to suggest, starting at Minecraft's usual 25565 and skipping
/// ports other local servers already use.
/// The name of another server on this PC that uses `port`.
async fn port_owner(
    id: Option<&str>,
    port: u16,
) -> crate::Result<Option<String>> {
    Ok(list()
        .await?
        .into_iter()
        .find(|s| Some(s.server.id.as_str()) != id && s.server.port == port)
        .map(|s| s.server.name))
}

pub async fn suggest_port() -> crate::Result<u16> {
    let taken: Vec<u16> =
        list().await?.into_iter().map(|s| s.server.port).collect();
    (25565..25665)
        .find(|p| !taken.contains(p) && port_is_free(*p))
        .context("No free port found between 25565 and 25664")
}

/// Creates a server and starts installing it in the background. Progress
/// arrives as [`ServerEvent::Install`] events and the console.
pub async fn create(
    request: CreateLocalServer,
) -> crate::Result<LocalServerInfo> {
    let loader_version = request.loader_version.clone();
    if request.software.needs_eula() && !request.accept_eula {
        bail!("Minecraft's EULA has to be accepted to run a server");
    }
    if request.bedrock {
        let support = extras::bedrock_support(
            &REQWEST_CLIENT,
            request.software,
            &request.game_version,
        )
        .await;
        if !support.available {
            bail!(
                "{}",
                support.reason.unwrap_or_else(|| {
                    "Bedrock players can't join this server".into()
                })
            );
        }
    }
    let name = request.name.trim();
    if name.is_empty() {
        bail!("Give the server a name");
    }
    let port = match request.port {
        Some(port) if port_owner(None, port).await?.is_none() => port,
        _ => suggest_port().await?,
    };
    let bedrock_port = if request.bedrock {
        Some(suggest_bedrock_port().await?)
    } else {
        None
    };
    let server = LocalServer {
        id: uuid::Uuid::new_v4().simple().to_string(),
        name: name.to_string(),
        software: request.software,
        game_version: request.game_version.clone(),
        build: None,
        memory_mb: request.memory_mb.unwrap_or(4096).clamp(512, 65536),
        port,
        launch: None,
        java_major: None,
        created: Utc::now(),
        install_error: None,
        loader_version,
        bedrock_port,
        modpack: request.modpack.clone(),
        options: automation::ServerOptions::default(),
    };
    write_meta(&server).await?;

    let dir = server_folder(&server.id).await?;
    tokio::fs::create_dir_all(&dir).await?;
    if request.software.needs_eula() {
        properties::accept_eula(&dir).await?;
    }
    if request.software.uses_server_properties() {
        let mut props = request.properties.clone();
        props.insert("server-port".into(), port.to_string());
        props
            .entry("motd".into())
            .or_insert_with(|| format!("{name} (Sylvite)"));
        properties::write(&dir, &props).await?;
    }
    if request.software == ServerSoftware::Pumpkin {
        properties::set_pumpkin_port(&dir, port, bedrock_port).await?;
    }

    spawn_install_prepared(
        server.clone(),
        Some(Prepare {
            modpack: request.modpack.clone(),
            world_from: request.world_from.clone(),
            instance: request.instance.clone(),
        }),
    );
    get(&server.id).await
}

/// Installs a server again, for example after a failed install.
pub async fn reinstall(id: &str) -> crate::Result<()> {
    let server = read_meta(id).await?;
    if runner::supervisor().is_busy(id) {
        bail!("Stop the server first");
    }
    spawn_install(server);
    Ok(())
}

/// Slow first-time setup steps, done in the background after creating.
struct Prepare {
    modpack: Option<extras::ModpackSource>,
    world_from: Option<PathBuf>,
    instance: Option<extras::InstanceSource>,
}

async fn prepare(
    server: &mut LocalServer,
    steps: Prepare,
) -> crate::Result<()> {
    let sup = runner::supervisor();
    let dir = server_folder(&server.id).await?;
    if let Some(source) = &steps.modpack {
        sup.install_progress(&server.id, "Downloading the modpack", Some(0.0));
        let bytes = extras::download_pack(&REQWEST_CLIENT, &source.url).await?;
        let (_, target) = extras::read_pack(&bytes)?;
        server.software = target.software;
        server.game_version = target.game_version;
        server.loader_version = target.loader_version;
        tokio::fs::write(server_root(&server.id).await?.join(PACK_FILE), bytes)
            .await?;
        write_meta(server).await?;
    }
    if let Some(world) = &steps.world_from {
        sup.install_progress(&server.id, "Copying the world", Some(0.0));
        extras::copy_world(world, &dir).await?;
    }
    if let Some(instance) = &steps.instance {
        sup.install_progress(
            &server.id,
            "Copying files from your instance",
            Some(0.0),
        );
        extras::copy_instance(instance, &dir).await?;
    }
    Ok(())
}

fn spawn_install(server: LocalServer) {
    spawn_install_prepared(server, None);
}

fn spawn_install_prepared(mut server: LocalServer, steps: Option<Prepare>) {
    let sup = runner::supervisor();
    sup.clear_console(&server.id);
    sup.set_state(&server.id, ServerState::Installing, None);
    tokio::spawn(async move {
        let id = server.id.clone();
        let result = match steps {
            Some(steps) => match prepare(&mut server, steps).await {
                Ok(()) => install_server(server).await,
                Err(error) => Err(error),
            },
            None => install_server(server).await,
        };
        let sup = runner::supervisor();
        match result {
            Ok(()) => {
                sup.install_progress(&id, "Ready to start", Some(1.0));
                sup.set_state(&id, ServerState::Stopped, None);
            }
            Err(error) => {
                let message = format!("{error:#}");
                tracing::error!(
                    "Installing local server {id} failed: {message}"
                );
                sup.push_line(
                    &id,
                    format!("[Sylvite] Install failed: {message}"),
                );
                if let Ok(mut server) = read_meta(&id).await {
                    server.install_error = Some(message);
                    let _ = write_meta(&server).await;
                }
                sup.set_state(&id, ServerState::Crashed, None);
            }
        }
    });
}

async fn install_server(mut server: LocalServer) -> crate::Result<()> {
    let sup = runner::supervisor();
    let client = &*REQWEST_CLIENT;
    sup.install_progress(
        &server.id,
        format!(
            "Looking up {} for Minecraft {}",
            server.software.display_name(),
            server.game_version
        ),
        Some(0.0),
    );
    let plan = software::resolve(
        client,
        server.software,
        &server.game_version,
        server.loader_version.as_deref(),
    )
    .await?;
    let java_major =
        software::java_major(client, server.software, &server.game_version)
            .await?;
    let java = match java_major {
        Some(major) => {
            sup.install_progress(
                &server.id,
                format!("Getting Java {major}"),
                Some(0.02),
            );
            Some(crate::api::jre::auto_install_java(major).await?)
        }
        None => None,
    };
    let dir = server_folder(&server.id).await?;
    let (env, sandboxed) = sandbox().await?;
    let launch = install::install(
        &install::InstallContext {
            env: &env,
            sandboxed,
            client,
            id: &server.id,
            dir: &dir,
            software: server.software,
            game_version: &server.game_version,
            java,
        },
        &plan,
    )
    .await?;
    let root = server_root(&server.id).await?;
    let pack_path = root.join(PACK_FILE);
    if let Ok(bytes) = tokio::fs::read(&pack_path).await {
        let (index, _) = extras::read_pack(&bytes)?;
        let source = server.modpack.clone().unwrap_or(extras::ModpackSource {
            url: String::new(),
            project_id: None,
            version_id: None,
            title: None,
        });
        let id = server.id.clone();
        extras::install_pack(
            client,
            &dir,
            &bytes,
            &index,
            &source,
            |message, fraction| {
                sup.install_progress(&id, message, Some(0.5 + fraction * 0.4));
            },
        )
        .await?;
        let _ = tokio::fs::remove_file(&pack_path).await;
    }
    if let Some(port) = server.bedrock_port {
        sup.install_progress(
            &server.id,
            "Adding Geyser and Floodgate for Bedrock players",
            Some(0.92),
        );
        extras::install_geyser(
            client,
            &dir,
            server.software,
            &server.game_version,
            port,
        )
        .await?;
    }
    server.build = Some(plan.build);
    server.launch = Some(launch);
    server.java_major = java_major;
    server.install_error = None;
    write_meta(&server).await?;
    Ok(())
}

/// Starts a server. A server whose install failed is installed again
/// instead; start it once that finishes.
pub async fn start(id: &str) -> crate::Result<()> {
    let mut server = read_meta(id).await?;
    let Some(launch) = server.launch.clone() else {
        if runner::supervisor().is_busy(id) {
            bail!("This server is still being set up");
        }
        spawn_install(server);
        return Ok(());
    };
    move_off_busy_ports(&mut server).await?;
    let java_major = server.options.java_major.or(server.java_major);
    let mut java = match (java_major, server.java_major) {
        (Some(major), Some(_)) => {
            Some(crate::api::jre::auto_install_java(major).await?)
        }
        _ => None,
    };
    if server.software == ServerSoftware::Pumpkin {
        let dir = server_folder(id).await?;
        let java_plugins =
            match extras::prepare_java_plugins(&REQWEST_CLIENT, &dir).await {
                Ok(found) => found,
                Err(error) => {
                    tracing::warn!("Couldn't set up PatchBukkit: {error:#}");
                    extras::has_java_plugins(&dir).await
                }
            };
        if java_plugins {
            java = Some(
                crate::api::jre::auto_install_java(extras::PATCHBUKKIT_JAVA)
                    .await?,
            );
        }
    }
    if server.software == ServerSoftware::Pumpkin {
        properties::set_pumpkin_port(
            &server_folder(id).await?,
            server.port,
            server.bedrock_port,
        )
        .await?;
    }
    if let Some(port) = server.bedrock_port {
        extras::configure_geyser(
            &server_folder(id).await?,
            server.software,
            port,
        )
        .await?;
    }
    let (env, sandboxed) = sandbox().await?;
    let result = runner::supervisor()
        .start(
            &env,
            sandboxed,
            runner::StartSpec {
                id: server.id.clone(),
                software: server.software,
                dir: server_folder(id).await?,
                java,
                launch,
                memory_mb: server.memory_mb,
                port: server.port,
                jvm_args: automation::jvm_args(&server.options),
            },
        )
        .await;
    if result.is_ok() {
        automation::spawn_watch(id.to_string(), server.port);
        backups::spawn_auto(
            id.to_string(),
            server_root(id).await?,
            server_folder(id).await?,
        );
    }
    result
}

/// Gives a server new ports when another running server on this PC
/// already uses them, so several servers can run at once.
async fn move_off_busy_ports(server: &mut LocalServer) -> crate::Result<()> {
    let sup = runner::supervisor();
    let running: Vec<LocalServer> = list()
        .await?
        .into_iter()
        .map(|s| s.server)
        .filter(|s| {
            s.id != server.id
                && matches!(
                    sup.state(&s.id),
                    ServerState::Starting
                        | ServerState::Running
                        | ServerState::Stopping
                )
        })
        .collect();
    let mut changed = false;
    if running.iter().any(|s| s.port == server.port) {
        server.port = suggest_port().await?;
        if server.software.uses_server_properties() {
            properties::write(
                &server_folder(&server.id).await?,
                &BTreeMap::from([(
                    "server-port".into(),
                    server.port.to_string(),
                )]),
            )
            .await?;
        }
        changed = true;
    }
    if let Some(bedrock) = server.bedrock_port
        && running.iter().any(|s| s.bedrock_port == Some(bedrock))
    {
        server.bedrock_port = Some(suggest_bedrock_port().await?);
        changed = true;
    }
    if changed {
        write_meta(server).await?;
    }
    Ok(())
}

/// A free UDP port for Bedrock players, starting at 19132.
async fn suggest_bedrock_port() -> crate::Result<u16> {
    let taken: Vec<u16> = list()
        .await?
        .into_iter()
        .filter_map(|s| s.server.bedrock_port)
        .collect();
    (extras::DEFAULT_BEDROCK_PORT..extras::DEFAULT_BEDROCK_PORT + 100)
        .find(|p| {
            !taken.contains(p)
                && std::net::UdpSocket::bind(("0.0.0.0", *p)).is_ok()
        })
        .context("No free port for Bedrock players found")
}

/// Which Java a software and version needs, and whether Sylvite has it.
#[derive(Serialize, Clone, Debug)]
pub struct JavaInfo {
    pub major: Option<u32>,
    pub installed: bool,
}

pub async fn java_info(
    software: ServerSoftware,
    game_version: &str,
) -> crate::Result<JavaInfo> {
    let major =
        software::java_major(&REQWEST_CLIENT, software, game_version).await?;
    let installed = match major {
        Some(major) => !crate::api::jre::find_filtered_jres(Some(major))
            .await
            .unwrap_or_default()
            .is_empty(),
        None => true,
    };
    Ok(JavaInfo { major, installed })
}

pub async fn bedrock_support(
    software: ServerSoftware,
    game_version: &str,
) -> extras::BedrockSupport {
    extras::bedrock_support(&REQWEST_CLIENT, software, game_version).await
}

pub async fn backups_list(id: &str) -> crate::Result<backups::BackupList> {
    Ok(backups::list(id, &server_root(id).await?).await)
}

pub async fn backup_create(
    id: &str,
    name: Option<String>,
) -> crate::Result<String> {
    read_meta(id).await?;
    backups::create(
        id,
        &server_root(id).await?,
        &server_folder(id).await?,
        name,
        false,
    )
    .await
}

pub async fn backup_delete(id: &str, backup_id: &str) -> crate::Result<()> {
    backups::delete(&server_root(id).await?, backup_id).await
}

pub async fn backup_edit(
    id: &str,
    backup_id: &str,
    name: Option<String>,
    locked: Option<bool>,
) -> crate::Result<()> {
    backups::edit(&server_root(id).await?, backup_id, name, locked).await
}

pub async fn backup_restore(id: &str, backup_id: &str) -> crate::Result<()> {
    backups::restore(
        id,
        &server_root(id).await?,
        &server_folder(id).await?,
        backup_id,
    )
    .await
}

pub async fn backup_path(id: &str, backup_id: &str) -> crate::Result<PathBuf> {
    backups::path(&server_root(id).await?, backup_id).await
}

pub async fn backup_set_auto(
    id: &str,
    keep: Option<usize>,
    interval_hours: Option<u32>,
    limit: Option<usize>,
) -> crate::Result<()> {
    backups::set_auto(&server_root(id).await?, keep, interval_hours, limit)
        .await
}

pub async fn stop(id: &str) -> crate::Result<()> {
    runner::supervisor().stop(id, STOP_TIMEOUT).await
}

pub async fn restart(id: &str) -> crate::Result<()> {
    stop(id).await?;
    start(id).await
}

pub fn kill(id: &str) {
    runner::supervisor().kill(id);
}

pub async fn send_command(id: &str, command: &str) -> crate::Result<()> {
    runner::supervisor().send_command(id, command).await
}

/// The last console lines, oldest first.
pub fn console(id: &str) -> Vec<String> {
    runner::supervisor().console(id)
}

pub fn subscribe() -> tokio::sync::broadcast::Receiver<ServerEvent> {
    runner::supervisor().subscribe()
}

/// Stops every running server, for when Sylvite closes.
pub async fn stop_all() {
    runner::supervisor().stop_all(STOP_TIMEOUT).await;
}

pub async fn edit(
    id: &str,
    edit: EditLocalServer,
) -> crate::Result<LocalServerInfo> {
    let mut server = read_meta(id).await?;
    if let Some(name) = edit.name {
        let name = name.trim();
        if name.is_empty() {
            bail!("Give the server a name");
        }
        server.name = name.to_string();
    }
    if let Some(memory) = edit.memory_mb {
        server.memory_mb = memory.clamp(512, 65536);
    }
    if let Some(port) = edit.port
        && port != server.port
    {
        if let Some(owner) = port_owner(Some(id), port).await? {
            bail!("{owner} already uses port {port}");
        }
        if server.software.uses_server_properties() {
            properties::write(
                &server_folder(id).await?,
                &BTreeMap::from([("server-port".into(), port.to_string())]),
            )
            .await?;
        }
        server.port = port;
    }
    let boot_changed = if let Some(mut options) = edit.options {
        automation::validate(&mut options)?;
        let changed = options.boot_start != server.options.boot_start;
        server.options = options;
        changed
    } else {
        false
    };
    write_meta(&server).await?;
    if boot_changed {
        let any = list().await?.iter().any(|s| s.server.options.boot_start);
        automation::set_launch_at_boot(any)?;
    }
    get(id).await
}

/// Adds or removes Geyser and Floodgate so Bedrock players can join.
pub async fn set_bedrock(
    id: &str,
    enabled: bool,
) -> crate::Result<LocalServerInfo> {
    if runner::supervisor().is_busy(id) {
        bail!("Stop the server first");
    }
    let mut server = read_meta(id).await?;
    let dir = server_folder(id).await?;
    if enabled {
        let support = extras::bedrock_support(
            &REQWEST_CLIENT,
            server.software,
            &server.game_version,
        )
        .await;
        if !support.available {
            bail!(
                "{}",
                support.reason.unwrap_or_else(|| {
                    "Bedrock players can't join this server".into()
                })
            );
        }
        let port = match server.bedrock_port {
            Some(port) => port,
            None => suggest_bedrock_port().await?,
        };
        extras::install_geyser(
            &REQWEST_CLIENT,
            &dir,
            server.software,
            &server.game_version,
            port,
        )
        .await?;
        server.bedrock_port = Some(port);
    } else {
        extras::remove_geyser(&dir).await?;
        server.bedrock_port = None;
    }
    write_meta(&server).await?;
    get(id).await
}

/// Marks the files a server's modpack installed as provided by it.
pub async fn repair_pack_content(id: &str) -> crate::Result<bool> {
    let server = read_meta(id).await?;
    let Some(source) = server.modpack else {
        return Ok(false);
    };
    extras::repair_pack_content(
        &REQWEST_CLIENT,
        &server_folder(id).await?,
        &source,
    )
    .await
}

/// Gets Paper and Spigot plugins on a Pumpkin server ready for
/// PatchBukkit, downloading it when needed.
pub async fn prepare_java_plugins(id: &str) -> crate::Result<bool> {
    let server = read_meta(id).await?;
    if server.software != ServerSoftware::Pumpkin {
        return Ok(false);
    }
    extras::prepare_java_plugins(&REQWEST_CLIENT, &server_folder(id).await?)
        .await
}

/// Whitelist, operators and banned players.
pub async fn players(id: &str) -> crate::Result<players::Players> {
    Ok(players::list(&server_folder(id).await?).await)
}

/// Adds or removes a player from one of the lists.
pub async fn edit_players(
    id: &str,
    list: players::PlayerList,
    add: bool,
    name: &str,
) -> crate::Result<()> {
    let sup = runner::supervisor();
    if sup.state(id) == ServerState::Running {
        if add {
            players::lookup(name).await?;
        }
        sup.send_command(id, &players::command(list, add, name))
            .await?;
        // Give the server a moment to write its file.
        tokio::time::sleep(Duration::from_millis(800)).await;
        return Ok(());
    }
    if sup.is_busy(id) {
        bail!("Wait until the server has started or stopped");
    }
    players::edit_file(&server_folder(id).await?, list, add, name).await?;
    Ok(())
}

/// The world folders of a server (the overworld, the Nether and the End).
async fn world_folders(id: &str) -> crate::Result<Vec<PathBuf>> {
    let dir = server_folder(id).await?;
    let level = properties::read(&dir)
        .await
        .ok()
        .and_then(|p| p.get("level-name").cloned())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "world".into());
    if level.contains(['/', '\\']) || level.contains("..") {
        bail!("The world name in server.properties isn't a plain folder name");
    }
    Ok(vec![
        dir.join(&level),
        dir.join(format!("{level}_nether")),
        dir.join(format!("{level}_the_end")),
    ])
}

/// Deletes the world so a new one is made on the next start. A new seed can
/// be given; an empty one picks a random seed.
pub async fn reset_world(id: &str, seed: Option<String>) -> crate::Result<()> {
    if runner::supervisor().is_busy(id) {
        bail!("Stop the server first");
    }
    for folder in world_folders(id).await? {
        if tokio::fs::try_exists(&folder).await? {
            tokio::fs::remove_dir_all(&folder).await?;
        }
    }
    if let Some(seed) = seed {
        properties::write(
            &server_folder(id).await?,
            &BTreeMap::from([("level-seed".into(), seed.trim().to_string())]),
        )
        .await?;
    }
    Ok(())
}

/// Replaces the world with a copy of a singleplayer world.
pub async fn replace_world(id: &str, source: PathBuf) -> crate::Result<()> {
    if runner::supervisor().is_busy(id) {
        bail!("Stop the server first");
    }
    for folder in world_folders(id).await? {
        if tokio::fs::try_exists(&folder).await? {
            tokio::fs::remove_dir_all(&folder).await?;
        }
    }
    let dir = server_folder(id).await?;
    if let Some(level) = world_folders(id).await?.first()
        && level.file_name().is_some_and(|n| n != "world")
    {
        properties::write(
            &dir,
            &BTreeMap::from([("level-name".into(), "world".into())]),
        )
        .await?;
    }
    extras::copy_world(&source, &dir).await?;
    Ok(())
}

pub async fn get_properties(
    id: &str,
) -> crate::Result<BTreeMap<String, String>> {
    properties::read(&server_folder(id).await?).await
}

pub async fn set_properties(
    id: &str,
    changes: BTreeMap<String, String>,
) -> crate::Result<()> {
    let mut server = read_meta(id).await?;
    properties::write(&server_folder(id).await?, &changes).await?;
    // Keep Sylvite's copy of the port in step with the file.
    if let Some(port) = changes.get("server-port").and_then(|p| p.parse().ok())
        && port != server.port
    {
        server.port = port;
        write_meta(&server).await?;
    }
    Ok(())
}

/// Deletes a server and all its files. It has to be stopped first.
pub async fn delete(id: &str) -> crate::Result<()> {
    if runner::supervisor().is_busy(id) {
        bail!("Stop the server before deleting it");
    }
    let had_boot_start = read_meta(id)
        .await
        .map(|server| server.options.boot_start)
        .unwrap_or(false);
    let root = server_root(id).await?;
    let trash = servers_root()
        .await?
        .with_file_name("local_servers_trash")
        .join(format!("{id}-{}", Utc::now().timestamp()));
    let moved = match trash.parent() {
        Some(parent) => {
            tokio::fs::create_dir_all(parent).await.is_ok()
                && tokio::fs::rename(&root, &trash).await.is_ok()
        }
        None => false,
    };
    if moved {
        tokio::spawn(async move {
            if let Err(error) = tokio::fs::remove_dir_all(&trash).await {
                tracing::warn!("Couldn't clear {}: {error}", trash.display());
            }
        });
    } else {
        tokio::fs::remove_dir_all(&root)
            .await
            .context("Couldn't delete the server's files")?;
    }
    runner::supervisor().forget(id);
    if had_boot_start {
        let any = list().await?.iter().any(|s| s.server.options.boot_start);
        automation::set_launch_at_boot(any)?;
    }
    Ok(())
}

/// Memory, CPU and uptime of a running server, plus its folder size.
#[derive(Serialize, Clone, Debug)]
pub struct ServerStats {
    #[serde(flatten)]
    pub process: Option<ProcessStats>,
    pub memory_limit_bytes: u64,
    pub disk_bytes: u64,
}

pub async fn stats(id: &str) -> crate::Result<ServerStats> {
    let server = read_meta(id).await?;
    Ok(ServerStats {
        process: runner::supervisor().stats(id),
        memory_limit_bytes: u64::from(server.memory_mb) * 1024 * 1024,
        disk_bytes: files::folder_size(id).await.unwrap_or(0),
    })
}

/// Names of the servers running right now, for the close pop-up and tray.
pub async fn running() -> crate::Result<Vec<LocalServerInfo>> {
    Ok(list()
        .await?
        .into_iter()
        .filter(|s| {
            matches!(
                s.state,
                ServerState::Starting
                    | ServerState::Running
                    | ServerState::Stopping
                    | ServerState::Installing
            )
        })
        .collect())
}

/// What closing Sylvite does while servers run.
#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq,
)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    /// Show the "servers are still running" pop-up.
    #[default]
    Ask,
    /// Keep the servers running with Sylvite in the tray.
    KeepRunning,
    /// Stop the servers and close.
    StopServers,
}

#[derive(Serialize, Deserialize, Default)]
struct Preferences {
    #[serde(default)]
    close_behavior: CloseBehavior,
}

async fn preferences_path() -> crate::Result<PathBuf> {
    Ok(servers_root().await?.join("preferences.json"))
}

pub async fn close_behavior() -> crate::Result<CloseBehavior> {
    let Ok(text) = tokio::fs::read_to_string(preferences_path().await?).await
    else {
        return Ok(CloseBehavior::Ask);
    };
    Ok(serde_json::from_str::<Preferences>(&text)
        .map(|p| p.close_behavior)
        .unwrap_or_default())
}

pub async fn set_close_behavior(behavior: CloseBehavior) -> crate::Result<()> {
    let path = preferences_path().await?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(
        &path,
        serde_json::to_vec_pretty(&Preferences {
            close_behavior: behavior,
        })?,
    )
    .await?;
    Ok(())
}

/// Analytics samples recorded while the server ran, oldest first.
pub async fn analytics(
    id: &str,
) -> crate::Result<Vec<analytics::AnalyticsSample>> {
    Ok(analytics::load(&server_root(id).await?).await)
}

pub async fn clear_analytics(id: &str) -> crate::Result<()> {
    analytics::clear(&server_root(id).await?).await;
    Ok(())
}
