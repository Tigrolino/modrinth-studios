//! Modrinth Studios addition: downloads a server and runs its installer.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use modrinth_sandbox::SandboxEnv;
use sha1_smol::Sha1;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::runner::{self, console_java, supervisor};
use super::software::{
    Download, InstallPlan, Installer, Launch, ServerSoftware,
};

/// What the installer needs to know, without the app's global state.
pub struct InstallContext<'a> {
    pub env: &'a SandboxEnv,
    pub sandboxed: bool,
    pub client: &'a reqwest::Client,
    pub id: &'a str,
    /// The server folder.
    pub dir: &'a Path,
    pub software: ServerSoftware,
    pub game_version: &'a str,
    pub java: Option<PathBuf>,
}

/// Downloads everything in `plan`, runs its installer if it has one, and
/// returns how to start the server.
pub async fn install(
    ctx: &InstallContext<'_>,
    plan: &InstallPlan,
) -> anyhow::Result<Launch> {
    tokio::fs::create_dir_all(ctx.dir).await?;
    for folder in ctx.software.content_folders() {
        tokio::fs::create_dir_all(ctx.dir.join(folder)).await?;
    }

    let count = plan.downloads.len();
    for (index, download) in plan.downloads.iter().enumerate() {
        download_file(ctx, download, index, count).await?;
    }

    if let Some(installer) = &plan.installer {
        run_installer(ctx, installer).await?;
    }

    let launch = match &plan.launch {
        Some(launch) => launch.clone(),
        None => find_launch(
            ctx.dir,
            ctx.software,
            &plan.build,
            ctx.game_version,
        )
        .await
        .context(
            "The installer finished, but the server it made couldn't be found",
        )?,
    };

    #[cfg(unix)]
    if let Launch::Native { exe } = &launch {
        use std::os::unix::fs::PermissionsExt;
        let path = ctx.dir.join(exe);
        let mut perms = tokio::fs::metadata(&path).await?.permissions();
        perms.set_mode(0o755);
        tokio::fs::set_permissions(&path, perms).await?;
    }

    Ok(launch)
}

async fn download_file(
    ctx: &InstallContext<'_>,
    download: &Download,
    index: usize,
    count: usize,
) -> anyhow::Result<()> {
    let sup = supervisor();
    let name = download.file.as_str();
    let target = ctx.dir.join(name);
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let partial = target.with_extension("part");

    let mut response = ctx
        .client
        .get(&download.url)
        .send()
        .await
        .with_context(|| format!("Couldn't download {name}"))?;
    if !response.status().is_success() {
        bail!(
            "Couldn't download {name}: the server answered {}",
            response.status()
        );
    }
    let total = response.content_length();
    let mut file = tokio::fs::File::create(&partial).await?;
    let mut sha256 = Sha256::new();
    let mut sha1 = Sha1::new();
    let mut done: u64 = 0;
    let mut last_report = 0u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .with_context(|| format!("The download of {name} was interrupted"))?
    {
        sha256.update(&chunk);
        sha1.update(&chunk);
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        if done - last_report >= 2 * 1024 * 1024 || Some(done) == total {
            last_report = done;
            let file_fraction =
                total.map_or(0.0, |t| done as f32 / t.max(1) as f32);
            sup.install_progress(
                ctx.id,
                format!(
                    "Downloading {name} ({:.1} MB{})",
                    done as f64 / 1_048_576.0,
                    total.map_or(String::new(), |t| format!(
                        " of {:.1} MB",
                        t as f64 / 1_048_576.0
                    ))
                ),
                Some(
                    ((index as f32 + file_fraction) / count.max(1) as f32)
                        * 0.8,
                ),
            );
        }
    }
    file.flush().await?;
    drop(file);

    let got256 =
        crate::util::content_hash::encode_hex(sha256.finalize().as_slice());
    let got1 = sha1.digest().to_string();
    let bad = download
        .sha256
        .as_ref()
        .is_some_and(|want| !want.eq_ignore_ascii_case(&got256))
        || download
            .sha1
            .as_ref()
            .is_some_and(|want| !want.eq_ignore_ascii_case(&got1));
    if bad {
        let _ = tokio::fs::remove_file(&partial).await;
        bail!(
            "{name} didn't download correctly (its checksum is wrong). Try again."
        );
    }
    tokio::fs::rename(&partial, &target).await?;
    Ok(())
}

async fn run_installer(
    ctx: &InstallContext<'_>,
    installer: &Installer,
) -> anyhow::Result<()> {
    let sup = supervisor();
    let java = console_java(
        ctx.java
            .as_deref()
            .context("No Java was found to run the installer")?,
    );
    let java_home = java.parent().and_then(Path::parent).map(Path::to_path_buf);
    let (jar, args): (&str, Vec<String>) = match installer {
        Installer::ForgeLike { jar } => (jar, vec!["--installServer".into()]),
        Installer::Quilt {
            jar,
            game_version,
            loader,
        } => (
            jar,
            vec![
                "install".into(),
                "server".into(),
                game_version.clone(),
                loader.clone(),
                "--download-server".into(),
                "--install-dir=.".into(),
            ],
        ),
    };
    sup.install_progress(
        ctx.id,
        "Running the installer, this can take a few minutes",
        Some(0.85),
    );
    let mut full_args = vec![
        format!("-Djava.io.tmpdir={}", ctx.dir.join("tmp").display()),
        "-jar".to_string(),
        jar.to_string(),
    ];
    full_args.extend(args);
    let command = runner::sandbox_command(
        java,
        full_args,
        ctx.dir,
        java_home,
        ctx.sandboxed,
        false,
    );
    runner::run_to_end(ctx.env, ctx.id, command).await?;

    // The installer and its log aren't needed once it worked.
    let _ = tokio::fs::remove_file(ctx.dir.join(jar)).await;
    Ok(())
}

/// Finds how to start a Forge or NeoForge server after its installer ran.
async fn find_launch(
    dir: &Path,
    software: ServerSoftware,
    build: &str,
    game_version: &str,
) -> Option<Launch> {
    let base = match software {
        ServerSoftware::NeoForge => {
            format!("libraries/net/neoforged/neoforge/{build}")
        }
        ServerSoftware::Forge => {
            format!("libraries/net/minecraftforge/forge/{game_version}-{build}")
        }
        _ => return None,
    };
    if tokio::fs::try_exists(dir.join(&base).join("win_args.txt"))
        .await
        .unwrap_or(false)
        || tokio::fs::try_exists(dir.join(&base).join("unix_args.txt"))
            .await
            .unwrap_or(false)
    {
        return Some(Launch::ArgsFile { base });
    }

    // Older Forge makes a runnable jar in the server folder instead.
    let mut entries = tokio::fs::read_dir(dir).await.ok()?;
    let mut jars = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".jar")
            && (name.starts_with("forge-") || name.starts_with("neoforge-"))
            && !name.contains("installer")
        {
            jars.push(name);
        }
    }
    let rank = |name: &String| {
        if name.contains("-shim") {
            0
        } else if name.contains("-universal") {
            1
        } else {
            2
        }
    };
    jars.sort_by_key(rank);
    jars.into_iter().next().map(|jar| Launch::Jar { jar })
}
