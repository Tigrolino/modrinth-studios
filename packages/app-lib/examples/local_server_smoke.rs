//! Modrinth Studios: end-to-end check for local server hosting.
//!
//! Installs a server into a folder, starts it in the sandbox, waits until
//! it's ready, connects to it over localhost, runs a command and stops it.
//!
//! cargo run -p theseus --example local_server_smoke -- <software> <version> <folder> <java.exe>
//!
//! `<java.exe>` is ignored for Pumpkin.
//!
//! Extras, set as environment variables:
//! - `SMOKE_GEYSER=1` adds Geyser + Floodgate and checks the Bedrock port
//! - `SMOKE_PACK=<.mrpack url>` installs a modpack (overrides the software)
//! - `SMOKE_BACKUP=1` makes a backup while running and restores it after
//!
//! The server always starts with Sylvite's default Java flags. Afterwards the
//! whitelist file and the backup slot setting are checked.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use theseus::local_servers::install::{InstallContext, install};
use theseus::local_servers::runner::{ServerState, StartSpec, supervisor};
use theseus::local_servers::{
    ServerSoftware, automation, backups, extras, players, properties, software,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let helper_log = std::env::temp_dir().join("sylvite-smoke-helper.log");
    match modrinth_sandbox::helper::run_default() {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(error) => {
            let _ = std::fs::write(&helper_log, format!("{error:#}"));
            return Err(error);
        }
    }
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_writer(std::io::stderr)
        .init();
    let _ = rustls::crypto::ring::default_provider().install_default();

    let args: Vec<String> = std::env::args().collect();
    let mut software: ServerSoftware =
        serde_json::from_value(serde_json::Value::String(args[1].clone()))?;
    let mut version = args[2].clone();
    let geyser = std::env::var("SMOKE_GEYSER").is_ok();
    let backup = std::env::var("SMOKE_BACKUP").is_ok();
    let mut loader: Option<String> = None;
    let mut pack: Option<Vec<u8>> = None;
    let dir = PathBuf::from(&args[3]);
    let mut java = args.get(4).map(PathBuf::from);
    let port: u16 = 25590;
    let id = "smoke";

    let client = reqwest::Client::builder()
        .user_agent("sylvite-local-server-smoke")
        .build()?;
    let sandboxed = args.get(5).map(String::as_str) != Some("nosandbox");
    let env = if sandboxed {
        modrinth_sandbox::SandboxEnv::new().await?
    } else {
        modrinth_sandbox::SandboxEnv::noop()
    };
    println!("Sandboxed: {sandboxed}");

    let mut events = supervisor().subscribe();
    tokio::spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                theseus::local_servers::ServerEvent::Console {
                    line, ..
                } => {
                    println!("  | {line}");
                }
                other => println!("EVENT {other:?}"),
            }
        }
    });

    if let Ok(url) = std::env::var("SMOKE_PACK") {
        let bytes = extras::download_pack(&client, &url).await?;
        let (_, target) = extras::read_pack(&bytes)?;
        println!("PACK TARGET: {target:?}");
        software = target.software;
        version = target.game_version;
        loader = target.loader_version;
        pack = Some(bytes);
    }

    let versions = software::list_versions(&client, software).await?;
    println!(
        "{} versions, newest: {:?}",
        versions.len(),
        versions.iter().take(5).map(|v| &v.id).collect::<Vec<_>>()
    );
    if version == "latest" {
        version = versions
            .iter()
            .find(|v| v.stable)
            .or(versions.first())
            .map(|v| v.id.clone())
            .unwrap_or_default();
        println!("Using version {version}");
    }
    let java_major = software::java_major(&client, software, &version).await?;
    println!("Java needed: {java_major:?}");
    if java.as_deref() == Some(std::path::Path::new("auto")) {
        java = java_major.and_then(|major| {
            std::fs::read_dir(r"C:\Program Files\Eclipse Adoptium")
                .ok()?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .find(|p| {
                    p.file_name().is_some_and(|n| {
                        n.to_string_lossy()
                            .starts_with(&format!("jdk-{major}."))
                    })
                })
                .map(|p| p.join("bin").join("java.exe"))
        });
        println!("Using Java {java:?}");
    }

    let started = Instant::now();
    let plan =
        software::resolve(&client, software, &version, loader.as_deref())
            .await?;
    println!(
        "Build {} with {} downloads",
        plan.build,
        plan.downloads.len()
    );
    tokio::fs::create_dir_all(&dir).await?;
    if software.needs_eula() {
        properties::accept_eula(&dir).await?;
    }
    if software.uses_server_properties() {
        properties::write(
            &dir,
            &[("server-port".to_string(), port.to_string())]
                .into_iter()
                .collect(),
        )
        .await?;
    }
    if software == ServerSoftware::Pumpkin {
        properties::set_pumpkin_port(&dir, port, None).await?;
    }
    let launch = install(
        &InstallContext {
            env: &env,
            sandboxed,
            client: &client,
            id,
            dir: &dir,
            software,
            game_version: &version,
            java: java.clone(),
        },
        &plan,
    )
    .await?;
    println!("Installed in {:?}: {launch:?}", started.elapsed());
    if let Some(bytes) = &pack {
        let (index, _) = extras::read_pack(bytes)?;
        let source = extras::ModpackSource {
            url: String::new(),
            project_id: Some("test".into()),
            version_id: Some("test".into()),
            title: None,
        };
        extras::install_pack(&client, &dir, bytes, &index, &source, |m, f| {
            println!("  pack {:.0}% {m}", f * 100.0);
        })
        .await?;
        println!("PACK INSTALLED");
    }
    if geyser {
        println!(
            "BEDROCK SUPPORT: {:?}",
            extras::bedrock_support(&client, software, &version).await
        );
        extras::install_geyser(&client, &dir, software, &version, 19140)
            .await?;
        println!("GEYSER INSTALLED");
    }

    let sup = supervisor();
    sup.start(
        &env,
        sandboxed,
        StartSpec {
            id: id.into(),
            software,
            dir: dir.clone(),
            java,
            launch,
            memory_mb: 2048,
            port,
            jvm_args: automation::jvm_args(
                &automation::ServerOptions::default(),
            ),
        },
    )
    .await?;

    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        match sup.state(id) {
            ServerState::Running => break,
            ServerState::Crashed | ServerState::Stopped => {
                anyhow::bail!("server exited before it was ready");
            }
            _ if Instant::now() > deadline => anyhow::bail!("timed out"),
            _ => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
    println!("READY after {:?}", started.elapsed());

    let connected = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_ok();
    println!("LOCALHOST CONNECT: {connected}");
    let ipv6 = tokio::net::TcpStream::connect(("::1", port)).await.is_ok();
    println!("IPV6 LOCALHOST CONNECT: {ipv6}");
    let lan_ip = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").map(|()| s))
        .and_then(|s| s.local_addr())
        .map(|a| a.ip());
    if let Ok(ip) = lan_ip {
        let lan = tokio::net::TcpStream::connect((ip, port)).await.is_ok();
        println!("LAN IP CONNECT: {lan}");
    }
    if let Ok(hold) = std::env::var("SMOKE_HOLD") {
        println!("HOLDING {hold}s");
        tokio::time::sleep(Duration::from_secs(hold.parse().unwrap_or(30)))
            .await;
    }

    if geyser {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let bound = std::net::TcpListener::bind(("0.0.0.0", 19140)).is_err();
        println!("BEDROCK PORT IN USE: {bound}");
    }
    let backup_root = dir.with_extension("root");
    let mut backup_id = None;
    if backup {
        let created =
            backups::create(id, &backup_root, &dir, None, false).await?;
        for _ in 0..900 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if backups::list(id, &backup_root).await.active.is_empty() {
                break;
            }
        }
        let list = backups::list(id, &backup_root).await;
        println!("BACKUPS: {:?}", list.backups);
        backup_id = Some(created);
    }
    if software != ServerSoftware::Velocity {
        sup.send_command(id, "list").await?;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    sup.stop(id, Duration::from_secs(60)).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!("FINAL STATE: {:?}", sup.state(id));
    if let Some(backup_id) = backup_id {
        tokio::fs::write(dir.join("after-backup.txt"), "x").await?;
        backups::restore(id, &backup_root, &dir, &backup_id).await?;
        println!(
            "RESTORED, extra file gone: {}",
            !dir.join("after-backup.txt").exists()
        );
    }
    players::edit_file(&dir, players::PlayerList::Whitelist, true, "Notch")
        .await?;
    let listed = players::list(&dir).await;
    println!("WHITELIST: {:?}", listed.whitelist);
    players::edit_file(&dir, players::PlayerList::Whitelist, false, "Notch")
        .await?;
    println!(
        "WHITELIST AFTER REMOVE: {:?}",
        players::list(&dir).await.whitelist
    );
    backups::set_auto(&backup_root, Some(3), Some(6), Some(42)).await?;
    let list = backups::list(id, &backup_root).await;
    println!("BACKUP SLOTS: {} keep {}", list.limit, list.auto.keep);
    Ok(())
}
