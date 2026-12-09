//! Modrinth Studios addition: where each server software comes from.
//!
//! Every provider uses the project's own official download API. For a
//! software and a Minecraft version, [`resolve`] works out what to download,
//! whether an installer has to run, and how the server is started.

use std::collections::HashSet;

use anyhow::{Context, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Server software Sylvite can install.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ServerSoftware {
    Vanilla,
    Paper,
    Purpur,
    Folia,
    Leaves,
    Velocity,
    Fabric,
    Quilt,
    #[serde(rename = "neoforge")]
    NeoForge,
    Forge,
    #[serde(rename = "arclight_neoforge")]
    ArclightNeoForge,
    ArclightForge,
    ArclightFabric,
    Youer,
    Banner,
    #[serde(rename = "spongevanilla")]
    SpongeVanilla,
    Pumpkin,
}

impl ServerSoftware {
    /// The name shown to people.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Paper => "Paper",
            Self::Purpur => "Purpur",
            Self::Folia => "Folia",
            Self::Leaves => "Leaves",
            Self::Velocity => "Velocity",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
            Self::ArclightNeoForge => "Arclight (NeoForge)",
            Self::ArclightForge => "Arclight (Forge)",
            Self::ArclightFabric => "Arclight (Fabric)",
            Self::Youer => "Youer",
            Self::Banner => "Banner",
            Self::SpongeVanilla => "Sponge",
            Self::Pumpkin => "Pumpkin",
        }
    }

    pub const ALL: &'static [ServerSoftware] = &[
        Self::Vanilla,
        Self::Paper,
        Self::Purpur,
        Self::Folia,
        Self::Leaves,
        Self::Velocity,
        Self::Fabric,
        Self::Quilt,
        Self::NeoForge,
        Self::Forge,
        Self::ArclightNeoForge,
        Self::ArclightForge,
        Self::ArclightFabric,
        Self::Youer,
        Self::Banner,
        Self::SpongeVanilla,
        Self::Pumpkin,
    ];

    /// Console command that shuts the server down cleanly.
    pub fn stop_command(self) -> &'static str {
        match self {
            Self::Velocity => "end",
            _ => "stop",
        }
    }

    /// Whether the Minecraft EULA must be accepted before the server runs.
    pub fn needs_eula(self) -> bool {
        !matches!(self, Self::Velocity | Self::Pumpkin)
    }

    /// Whether the server uses a `server.properties` file.
    pub fn uses_server_properties(self) -> bool {
        !matches!(self, Self::Velocity | Self::Pumpkin)
    }

    /// The folder mods or plugins go in, if any.
    pub fn content_folders(self) -> &'static [&'static str] {
        match self {
            Self::Vanilla | Self::Pumpkin => &[],
            Self::Paper
            | Self::Purpur
            | Self::Folia
            | Self::Leaves
            | Self::Velocity => &["plugins"],
            Self::Fabric | Self::Quilt | Self::NeoForge | Self::Forge => {
                &["mods"]
            }
            Self::ArclightNeoForge
            | Self::ArclightForge
            | Self::ArclightFabric
            | Self::Youer
            | Self::Banner => &["mods", "plugins"],
            Self::SpongeVanilla => &["mods", "plugins"],
        }
    }
}

/// A Minecraft version a software offers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GameVersion {
    pub id: String,
    /// False for snapshots, pre-releases and experimental builds.
    pub stable: bool,
}

/// How a server is started once installed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Launch {
    /// `java -jar <jar>`, the jar relative to the server folder.
    Jar { jar: String },
    /// `java @<base>/win_args.txt` (or `unix_args.txt`), used by modern
    /// Forge and NeoForge.
    ArgsFile { base: String },
    /// A native program, relative to the server folder.
    Native { exe: String },
}

/// One file to download into the server folder.
#[derive(Clone, Debug)]
pub struct Download {
    pub url: String,
    /// Path relative to the server folder.
    pub file: String,
    pub sha256: Option<String>,
    pub sha1: Option<String>,
}

/// An installer to run after downloading.
#[derive(Clone, Debug)]
pub enum Installer {
    /// Forge and NeoForge: `java -jar <jar> --installServer`.
    ForgeLike { jar: String },
    /// Quilt: `java -jar <jar> install server <mc> <loader> ...`.
    Quilt {
        jar: String,
        game_version: String,
        loader: String,
    },
}

/// Everything needed to install one server.
#[derive(Clone, Debug)]
pub struct InstallPlan {
    /// The software's own build or version, shown to the user.
    pub build: String,
    pub downloads: Vec<Download>,
    pub installer: Option<Installer>,
    /// How to start the server. For installers, this is found afterwards.
    pub launch: Option<Launch>,
}

const MOJANG_MANIFEST: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

pub(super) async fn get_json(
    client: &reqwest::Client,
    url: &str,
) -> anyhow::Result<Value> {
    let response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .with_context(|| format!("Couldn't reach {url}"))?;
    let status = response.status();
    if !status.is_success() {
        bail!("{url} answered with {status}");
    }
    response
        .json::<Value>()
        .await
        .with_context(|| format!("{url} sent something unexpected"))
}

async fn get_text(
    client: &reqwest::Client,
    url: &str,
) -> anyhow::Result<String> {
    let response = client
        .get(url)
        .send()
        .await
        .with_context(|| format!("Couldn't reach {url}"))?;
    let status = response.status();
    if !status.is_success() {
        bail!("{url} answered with {status}");
    }
    Ok(response.text().await?)
}

fn str_of<'a>(value: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("missing \"{key}\" in the download info"))
}

/// Lists the Minecraft versions a software offers, newest first.
pub async fn list_versions(
    client: &reqwest::Client,
    software: ServerSoftware,
) -> anyhow::Result<Vec<GameVersion>> {
    use ServerSoftware as S;
    let versions = match software {
        S::Vanilla => {
            let manifest = get_json(client, MOJANG_MANIFEST).await?;
            manifest["versions"]
                .as_array()
                .context("no versions in Mojang's list")?
                .iter()
                .filter_map(|v| {
                    let kind = v["type"].as_str()?;
                    if kind != "release" && kind != "snapshot" {
                        return None;
                    }
                    Some(GameVersion {
                        id: v["id"].as_str()?.to_string(),
                        stable: kind == "release",
                    })
                })
                .collect()
        }
        S::Paper | S::Folia | S::Velocity => {
            let project = fill_project(software);
            let json = get_json(
                client,
                &format!("https://fill.papermc.io/v3/projects/{project}"),
            )
            .await?;
            let groups = json["versions"]
                .as_object()
                .context("no versions in PaperMC's list")?;
            let mut ids: Vec<&str> = groups
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            ids.sort_by(|a, b| compare_versions(b, a));
            ids.into_iter()
                .map(|id| GameVersion {
                    id: id.to_string(),
                    stable: !id.contains('-'),
                })
                .collect()
        }
        S::Purpur => {
            let json =
                get_json(client, "https://api.purpurmc.org/v2/purpur").await?;
            reversed_strings(&json["versions"], |_| true)
        }
        S::Leaves => {
            let json =
                get_json(client, "https://api.leavesmc.org/v2/projects/leaves")
                    .await?;
            reversed_strings(&json["versions"], |_| true)
        }
        S::Fabric => {
            let json =
                get_json(client, "https://meta.fabricmc.net/v2/versions/game")
                    .await?;
            json.as_array()
                .context("no versions in Fabric's list")?
                .iter()
                .filter_map(|v| {
                    Some(GameVersion {
                        id: v["version"].as_str()?.to_string(),
                        stable: v["stable"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        }
        S::Quilt => {
            let json =
                get_json(client, "https://meta.quiltmc.org/v3/versions/game")
                    .await?;
            json.as_array()
                .context("no versions in Quilt's list")?
                .iter()
                .filter_map(|v| {
                    Some(GameVersion {
                        id: v["version"].as_str()?.to_string(),
                        stable: v["stable"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        }
        S::NeoForge => {
            let builds = neoforge_builds(client).await?;
            let mut seen = HashSet::new();
            builds
                .iter()
                .rev()
                .filter_map(|build| {
                    let mc = neoforge_game_version(build)?;
                    seen.insert(mc.clone()).then(|| GameVersion {
                        stable: !build.contains("beta")
                            && !build.contains("alpha"),
                        id: mc,
                    })
                })
                .collect()
        }
        S::Forge => {
            let json = get_json(
                client,
                "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json",
            )
            .await?;
            let promos =
                json["promos"].as_object().context("no Forge versions")?;
            let mut ids: Vec<String> = promos
                .keys()
                .filter_map(|key| key.strip_suffix("-latest"))
                .map(str::to_string)
                .collect();
            ids.sort_by(|a, b| compare_versions(b, a));
            ids.dedup();
            ids.into_iter()
                .map(|id| GameVersion {
                    stable: promos.contains_key(&format!("{id}-recommended")),
                    id,
                })
                .collect()
        }
        S::ArclightNeoForge | S::ArclightForge | S::ArclightFabric => {
            let assets = arclight_assets(client, software).await?;
            let mut seen = HashSet::new();
            assets
                .into_iter()
                .filter(|a| seen.insert(a.game_version.clone()))
                .map(|a| GameVersion {
                    id: a.game_version,
                    stable: !a.prerelease,
                })
                .collect()
        }
        S::Youer | S::Banner => {
            let project = mohist_project(software);
            let json = get_json(
                client,
                &format!("https://api.mohistmc.com/project/{project}/versions"),
            )
            .await?;
            let mut ids: Vec<String> = json
                .as_array()
                .context("no versions in MohistMC's list")?
                .iter()
                .filter_map(|v| v["name"].as_str().map(str::to_string))
                .collect();
            ids.sort_by(|a, b| compare_versions(b, a));
            ids.into_iter()
                .map(|id| GameVersion { id, stable: true })
                .collect()
        }
        S::SpongeVanilla => {
            let json = get_json(
                client,
                "https://dl-api.spongepowered.org/v2/groups/org.spongepowered/artifacts/spongevanilla",
            )
            .await?;
            let mut ids: Vec<String> = json["tags"]["minecraft"]
                .as_array()
                .context("no versions in Sponge's list")?
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            ids.sort_by(|a, b| compare_versions(b, a));
            ids.into_iter()
                .map(|id| GameVersion {
                    stable: !id.contains('-'),
                    id,
                })
                .collect()
        }
        S::Pumpkin => {
            // Pumpkin has no Minecraft version list of its own: each
            // release supports one Minecraft version, named in its tag.
            let releases = pumpkin_releases(client).await?;
            releases
                .into_iter()
                .map(|r| GameVersion {
                    id: r.tag,
                    stable: !r.prerelease,
                })
                .collect()
        }
    };
    Ok(versions)
}

/// Works out how to install `software` for Minecraft `game_version`, using
/// the newest build.
/// `loader` pins the Fabric, Quilt, NeoForge or Forge version, for modpacks
/// that need one exact version. Other software ignores it.
pub async fn resolve(
    client: &reqwest::Client,
    software: ServerSoftware,
    game_version: &str,
    loader: Option<&str>,
) -> anyhow::Result<InstallPlan> {
    use ServerSoftware as S;
    let v = game_version;
    let loader = loader.map(str::trim).filter(|l| !l.is_empty());
    Ok(match software {
        S::Vanilla => {
            let version = mojang_version(client, v).await?;
            let server = &version["downloads"]["server"];
            let url = str_of(server, "url")
                .context("Mojang has no server download for this version")?;
            InstallPlan {
                build: v.to_string(),
                downloads: vec![Download {
                    url: url.to_string(),
                    file: "server.jar".into(),
                    sha256: None,
                    sha1: server["sha1"].as_str().map(str::to_string),
                }],
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "server.jar".into(),
                }),
            }
        }
        S::Paper | S::Folia | S::Velocity => {
            let project = fill_project(software);
            let build = get_json(
                client,
                &format!(
                    "https://fill.papermc.io/v3/projects/{project}/versions/{v}/builds/latest"
                ),
            )
            .await?;
            let download = &build["downloads"]["server:default"];
            let file = format!("{project}.jar");
            InstallPlan {
                build: build["id"].to_string(),
                downloads: vec![Download {
                    url: str_of(download, "url")?.to_string(),
                    file: file.clone(),
                    sha256: download["checksums"]["sha256"]
                        .as_str()
                        .map(str::to_string),
                    sha1: None,
                }],
                installer: None,
                launch: Some(Launch::Jar { jar: file }),
            }
        }
        S::Purpur => {
            let json = get_json(
                client,
                &format!("https://api.purpurmc.org/v2/purpur/{v}"),
            )
            .await?;
            let build = json["builds"]["latest"]
                .as_str()
                .context("Purpur has no build for this version")?;
            InstallPlan {
                build: build.to_string(),
                downloads: vec![Download {
                    url: format!(
                        "https://api.purpurmc.org/v2/purpur/{v}/{build}/download"
                    ),
                    file: "purpur.jar".into(),
                    sha256: None,
                    sha1: None,
                }],
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "purpur.jar".into(),
                }),
            }
        }
        S::Leaves => {
            let build = get_json(
                client,
                &format!(
                    "https://api.leavesmc.org/v2/projects/leaves/versions/{v}/builds/latest"
                ),
            )
            .await?;
            let number = build["build"].to_string();
            InstallPlan {
                downloads: vec![Download {
                    url: format!(
                        "https://api.leavesmc.org/v2/projects/leaves/versions/{v}/builds/{number}/downloads/application"
                    ),
                    file: "leaves.jar".into(),
                    sha256: build["downloads"]["application"]["sha256"]
                        .as_str()
                        .map(str::to_string),
                    sha1: None,
                }],
                build: number,
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "leaves.jar".into(),
                }),
            }
        }
        S::Fabric => {
            let pinned = loader.map(str::to_string);
            let loader = match pinned {
                Some(loader) => loader,
                None => first_stable(
                    &get_json(
                        client,
                        &format!(
                            "https://meta.fabricmc.net/v2/versions/loader/{v}"
                        ),
                    )
                    .await?,
                    |entry| &entry["loader"],
                )
                .context("Fabric doesn't support this Minecraft version")?,
            };
            let installer = first_stable(
                &get_json(
                    client,
                    "https://meta.fabricmc.net/v2/versions/installer",
                )
                .await?,
                |entry| entry,
            )
            .context("no Fabric installer found")?;
            InstallPlan {
                downloads: vec![Download {
                    url: format!(
                        "https://meta.fabricmc.net/v2/versions/loader/{v}/{loader}/{installer}/server/jar"
                    ),
                    file: "fabric-server-launch.jar".into(),
                    sha256: None,
                    sha1: None,
                }],
                build: loader,
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "fabric-server-launch.jar".into(),
                }),
            }
        }
        S::Quilt => {
            let loaders = get_json(
                client,
                &format!("https://meta.quiltmc.org/v3/versions/loader/{v}"),
            )
            .await?;
            let pinned = loader.map(str::to_string);
            let loader = if let Some(pinned) = pinned {
                pinned
            } else {
                loaders
                    .as_array()
                    .and_then(|list| {
                        list.iter()
                            .filter_map(|e| e["loader"]["version"].as_str())
                            .find(|l| !l.contains('-'))
                            .or_else(|| {
                                list.first()?["loader"]["version"].as_str()
                            })
                    })
                    .context("Quilt doesn't support this Minecraft version")?
                    .to_string()
            };
            let installers = get_json(
                client,
                "https://meta.quiltmc.org/v3/versions/installer",
            )
            .await?;
            let installer = installers
                .as_array()
                .and_then(|list| list.first())
                .context("no Quilt installer found")?;
            InstallPlan {
                downloads: vec![Download {
                    url: str_of(installer, "url")?.to_string(),
                    file: "quilt-installer.jar".into(),
                    sha256: None,
                    sha1: installer["hashes"]["sha1"]
                        .as_str()
                        .map(str::to_string),
                }],
                installer: Some(Installer::Quilt {
                    jar: "quilt-installer.jar".into(),
                    game_version: v.to_string(),
                    loader: loader.clone(),
                }),
                build: loader,
                launch: Some(Launch::Jar {
                    jar: "quilt-server-launch.jar".into(),
                }),
            }
        }
        S::NeoForge => {
            let builds = neoforge_builds(client).await?;
            let build = if let Some(pinned) = loader {
                pinned.to_string()
            } else {
                builds
                    .iter()
                    .rev()
                    .filter(|b| neoforge_game_version(b).as_deref() == Some(v))
                    .max_by_key(|b| {
                        // Prefer full releases over betas.
                        !b.contains("beta") && !b.contains("alpha")
                    })
                    .context("NeoForge doesn't support this Minecraft version")?
                    .clone()
            };
            let base =
                "https://maven.neoforged.net/releases/net/neoforged/neoforge";
            let jar = format!("neoforge-{build}-installer.jar");
            InstallPlan {
                downloads: vec![Download {
                    url: format!("{base}/{build}/{jar}"),
                    file: "installer.jar".into(),
                    sha256: None,
                    sha1: get_text(
                        client,
                        &format!("{base}/{build}/{jar}.sha1"),
                    )
                    .await
                    .ok()
                    .map(|s| s.trim().to_string()),
                }],
                installer: Some(Installer::ForgeLike {
                    jar: "installer.jar".into(),
                }),
                build,
                launch: None,
            }
        }
        S::Forge => {
            let json = get_json(
                client,
                "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json",
            )
            .await?;
            let promos = &json["promos"];
            let forge = match loader {
                Some(pinned) => pinned,
                None => promos[format!("{v}-recommended")]
                    .as_str()
                    .or_else(|| promos[format!("{v}-latest")].as_str())
                    .context("Forge doesn't support this Minecraft version")?,
            };
            let full = format!("{v}-{forge}");
            let base =
                "https://maven.minecraftforge.net/net/minecraftforge/forge";
            let jar = format!("forge-{full}-installer.jar");
            InstallPlan {
                downloads: vec![Download {
                    url: format!("{base}/{full}/{jar}"),
                    file: "installer.jar".into(),
                    sha256: None,
                    sha1: get_text(
                        client,
                        &format!("{base}/{full}/{jar}.sha1"),
                    )
                    .await
                    .ok()
                    .map(|s| s.trim().to_string()),
                }],
                installer: Some(Installer::ForgeLike {
                    jar: "installer.jar".into(),
                }),
                build: forge.to_string(),
                launch: None,
            }
        }
        S::ArclightNeoForge | S::ArclightForge | S::ArclightFabric => {
            let asset = arclight_assets(client, software)
                .await?
                .into_iter()
                .find(|a| a.game_version == v)
                .context("Arclight has no build for this Minecraft version")?;
            InstallPlan {
                build: asset.build,
                downloads: vec![Download {
                    url: asset.url,
                    file: "arclight.jar".into(),
                    sha256: asset.sha256,
                    sha1: None,
                }],
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "arclight.jar".into(),
                }),
            }
        }
        S::Youer | S::Banner => {
            let project = mohist_project(software);
            let build = get_json(
                client,
                &format!(
                    "https://api.mohistmc.com/project/{project}/{v}/builds/latest"
                ),
            )
            .await?;
            let id = build["id"].to_string();
            let file = format!("{project}.jar");
            InstallPlan {
                downloads: vec![Download {
                    url: format!(
                        "https://api.mohistmc.com/project/{project}/{v}/builds/{id}/download"
                    ),
                    file: file.clone(),
                    sha256: build["file_sha256"].as_str().map(str::to_string),
                    sha1: None,
                }],
                build: id,
                installer: None,
                launch: Some(Launch::Jar { jar: file }),
            }
        }
        S::SpongeVanilla => {
            let base = "https://dl-api.spongepowered.org/v2/groups/org.spongepowered/artifacts/spongevanilla";
            let mut list = get_json(
                client,
                &format!("{base}/versions?tags=minecraft:{v}&recommended=true&limit=1"),
            )
            .await?;
            if list["artifacts"].as_object().is_none_or(|a| a.is_empty()) {
                list = get_json(
                    client,
                    &format!("{base}/versions?tags=minecraft:{v}&limit=1"),
                )
                .await?;
            }
            let artifact = list["artifacts"]
                .as_object()
                .and_then(|a| a.keys().next())
                .context("Sponge has no build for this Minecraft version")?
                .clone();
            let detail =
                get_json(client, &format!("{base}/versions/{artifact}"))
                    .await?;
            let asset = detail["assets"]
                .as_array()
                .and_then(|assets| {
                    let jar = |classifier: &str| {
                        assets.iter().find(|a| {
                            a["classifier"].as_str() == Some(classifier)
                                && a["extension"].as_str() == Some("jar")
                        })
                    };
                    jar("universal").or_else(|| jar(""))
                })
                .context("Sponge's build has no server jar")?;
            InstallPlan {
                downloads: vec![Download {
                    url: str_of(asset, "downloadUrl")?.to_string(),
                    file: "spongevanilla.jar".into(),
                    sha256: None,
                    sha1: asset["sha1"].as_str().map(str::to_string),
                }],
                build: artifact,
                installer: None,
                launch: Some(Launch::Jar {
                    jar: "spongevanilla.jar".into(),
                }),
            }
        }
        S::Pumpkin => {
            let release = pumpkin_releases(client)
                .await?
                .into_iter()
                .find(|r| r.tag == v)
                .context("That Pumpkin release no longer exists")?;
            let wanted = pumpkin_asset_name()
                .context("Pumpkin has no build for this kind of computer")?;
            let asset = release
                .assets
                .iter()
                .find(|(name, _)| name == wanted)
                .context(
                    "This Pumpkin release has no build for this computer",
                )?;
            let exe = if cfg!(windows) {
                "pumpkin.exe"
            } else {
                "pumpkin"
            };
            InstallPlan {
                build: release.tag.clone(),
                downloads: vec![Download {
                    url: asset.1.clone(),
                    file: exe.into(),
                    sha256: release.checksums.get(wanted).cloned(),
                    sha1: None,
                }],
                installer: None,
                launch: Some(Launch::Native { exe: exe.into() }),
            }
        }
    })
}

/// The Java version a Minecraft version needs, from Mojang's own list.
/// `None` for software that isn't Java.
pub async fn java_major(
    client: &reqwest::Client,
    software: ServerSoftware,
    game_version: &str,
) -> anyhow::Result<Option<u32>> {
    match software {
        ServerSoftware::Pumpkin => Ok(None),
        ServerSoftware::Velocity => {
            // Velocity has its own versions; PaperMC says which Java each
            // needs (4.x needs Java 25).
            let minimum = get_json(
                client,
                &format!(
                    "https://fill.papermc.io/v3/projects/velocity/versions/{game_version}"
                ),
            )
            .await
            .ok()
            .and_then(|v| v["version"]["java"]["version"]["minimum"].as_u64());
            Ok(Some(minimum.map_or(21, |m| m as u32)))
        }
        _ => {
            let fallback = if compare_versions(game_version, "26")
                != std::cmp::Ordering::Less
            {
                25
            } else {
                21
            };
            match mojang_version(client, game_version).await {
                Ok(version) => Ok(Some(
                    version["javaVersion"]["majorVersion"]
                        .as_u64()
                        .map_or(fallback, |m| m as u32),
                )),
                Err(_) => Ok(Some(fallback)),
            }
        }
    }
}

async fn mojang_version(
    client: &reqwest::Client,
    game_version: &str,
) -> anyhow::Result<Value> {
    let manifest = get_json(client, MOJANG_MANIFEST).await?;
    let url = manifest["versions"]
        .as_array()
        .and_then(|list| {
            list.iter().find(|v| v["id"].as_str() == Some(game_version))
        })
        .and_then(|v| v["url"].as_str())
        .with_context(|| {
            format!("Mojang doesn't know Minecraft {game_version}")
        })?
        .to_string();
    get_json(client, &url).await
}

fn fill_project(software: ServerSoftware) -> &'static str {
    match software {
        ServerSoftware::Folia => "folia",
        ServerSoftware::Velocity => "velocity",
        _ => "paper",
    }
}

fn mohist_project(software: ServerSoftware) -> &'static str {
    match software {
        ServerSoftware::Banner => "banner",
        _ => "youer",
    }
}

fn reversed_strings(
    value: &Value,
    keep: impl Fn(&str) -> bool,
) -> Vec<GameVersion> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .rev()
                .filter_map(Value::as_str)
                .filter(|id| keep(id))
                .map(|id| GameVersion {
                    id: id.to_string(),
                    stable: !id.contains('-'),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// First `stable` entry's `version` in a Fabric meta list, or the first one.
fn first_stable(
    list: &Value,
    pick: impl Fn(&Value) -> &Value,
) -> Option<String> {
    let list = list.as_array()?;
    list.iter()
        .map(&pick)
        .find(|e| e["stable"].as_bool() == Some(true))
        .or_else(|| list.first().map(&pick))
        .and_then(|e| e["version"].as_str())
        .map(str::to_string)
}

async fn neoforge_builds(
    client: &reqwest::Client,
) -> anyhow::Result<Vec<String>> {
    let xml = get_text(
        client,
        "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml",
    )
    .await?;
    // The list is simple enough that a pattern is clearer than a parser.
    let pattern = regex::Regex::new(r"<version>([^<]+)</version>")?;
    Ok(pattern
        .captures_iter(&xml)
        .map(|c| c[1].to_string())
        .collect())
}

/// The Minecraft version a NeoForge build is for.
///
/// Old builds drop the leading `1.`: `21.1.268` is for 1.21.1 and
/// `20.4.237` is for 1.20.4. Newer ones follow Minecraft's own numbers:
/// `26.1.2.130` is for 26.1.2 and `26.3.0.119` is for 26.3.
fn neoforge_game_version(build: &str) -> Option<String> {
    let core = build.split('-').next()?;
    let parts: Vec<&str> = core.split('.').collect();
    let major: u32 = parts.first()?.parse().ok()?;
    if major < 25 {
        // Skip ancient 0.x / 1.x test builds.
        if major < 20 || parts.len() < 3 {
            return None;
        }
        let minor = parts[1];
        return Some(if minor == "0" {
            format!("1.{major}")
        } else {
            format!("1.{major}.{minor}")
        });
    }
    if parts.len() < 4 {
        return None;
    }
    let (minor, patch) = (parts[1], parts[2]);
    Some(if patch == "0" {
        format!("{major}.{minor}")
    } else {
        format!("{major}.{minor}.{patch}")
    })
}

struct ArclightAsset {
    game_version: String,
    build: String,
    url: String,
    sha256: Option<String>,
    prerelease: bool,
}

async fn arclight_assets(
    client: &reqwest::Client,
    software: ServerSoftware,
) -> anyhow::Result<Vec<ArclightAsset>> {
    let loader = match software {
        ServerSoftware::ArclightForge => "forge",
        ServerSoftware::ArclightFabric => "fabric",
        _ => "neoforge",
    };
    let prefix = format!("arclight-{loader}-");
    let releases = get_json(
        client,
        "https://api.github.com/repos/IzzelAliz/Arclight/releases?per_page=100",
    )
    .await?;
    let mut out = Vec::new();
    for release in releases.as_array().into_iter().flatten() {
        let prerelease = release["prerelease"].as_bool().unwrap_or(false);
        for asset in release["assets"].as_array().into_iter().flatten() {
            let Some(name) = asset["name"].as_str() else {
                continue;
            };
            let Some(rest) = name
                .strip_prefix(&prefix)
                .and_then(|r| r.strip_suffix(".jar"))
            else {
                continue;
            };
            // "<mc>-<arclight version>", e.g. "26.1.2-1.1.0-SNAPSHOT-9e3febe".
            let Some((game_version, build)) = rest.split_once('-') else {
                continue;
            };
            let Some(url) = asset["browser_download_url"].as_str() else {
                continue;
            };
            out.push(ArclightAsset {
                game_version: game_version.to_string(),
                build: build.to_string(),
                url: url.to_string(),
                sha256: asset["digest"]
                    .as_str()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(str::to_string),
                prerelease,
            });
        }
    }
    Ok(out)
}

struct PumpkinRelease {
    tag: String,
    prerelease: bool,
    /// (asset name, download url)
    assets: Vec<(String, String)>,
    checksums: std::collections::HashMap<String, String>,
}

async fn pumpkin_releases(
    client: &reqwest::Client,
) -> anyhow::Result<Vec<PumpkinRelease>> {
    let releases = get_json(
        client,
        "https://api.github.com/repos/Pumpkin-MC/Pumpkin/releases?per_page=30",
    )
    .await?;
    let mut out = Vec::new();
    for release in releases.as_array().into_iter().flatten() {
        let Some(tag) = release["tag_name"].as_str() else {
            continue;
        };
        let mut assets = Vec::new();
        let mut checksums = std::collections::HashMap::new();
        for asset in release["assets"].as_array().into_iter().flatten() {
            if let (Some(name), Some(url)) = (
                asset["name"].as_str(),
                asset["browser_download_url"].as_str(),
            ) {
                assets.push((name.to_string(), url.to_string()));
                if let Some(digest) = asset["digest"]
                    .as_str()
                    .and_then(|d| d.strip_prefix("sha256:"))
                {
                    checksums.insert(name.to_string(), digest.to_string());
                }
            }
        }
        out.push(PumpkinRelease {
            tag: tag.to_string(),
            prerelease: release["prerelease"].as_bool().unwrap_or(false)
                || tag == "nightly"
                || tag == "canary",
            assets,
            checksums,
        });
    }
    // Real releases first, then the rolling nightly and canary builds.
    out.sort_by_key(|r| r.prerelease);
    Ok(out)
}

/// The Pumpkin build for this computer. The plain X64 build is used over
/// the `v3` one, which needs a newer processor.
fn pumpkin_asset_name() -> Option<&'static str> {
    use std::env::consts::{ARCH, OS};
    Some(match (OS, ARCH) {
        ("windows", "x86_64") => "pumpkin-X64-Windows.exe",
        ("windows", "aarch64") => "pumpkin-ARM64-Windows.exe",
        ("linux", "x86_64") => "pumpkin-X64-Linux",
        ("linux", "aarch64") => "pumpkin-ARM64-Linux",
        ("macos", "x86_64") => "pumpkin-X64-macOS",
        ("macos", "aarch64") => "pumpkin-ARM64-macOS",
        _ => return None,
    })
}

/// Compares version ids like `1.21.10`, `26.3` or `1.21.11-rc1` by their
/// numbers, so `1.21.10` sorts above `1.21.9`.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    fn numbers(id: &str) -> (Vec<u64>, bool) {
        let (core, suffix) = match id.split_once('-') {
            Some((core, _)) => (core, true),
            None => (id, false),
        };
        (
            core.split('.').map(|p| p.parse().unwrap_or(0)).collect(),
            suffix,
        )
    }
    let (na, sa) = numbers(a);
    let (nb, sb) = numbers(b);
    // A pre-release sorts below the release with the same numbers.
    na.cmp(&nb).then(sb.cmp(&sa))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_versions() {
        assert_eq!(
            neoforge_game_version("21.1.268").as_deref(),
            Some("1.21.1")
        );
        assert_eq!(
            neoforge_game_version("20.4.237").as_deref(),
            Some("1.20.4")
        );
        assert_eq!(neoforge_game_version("21.0.167").as_deref(), Some("1.21"));
        assert_eq!(
            neoforge_game_version("26.1.2.130").as_deref(),
            Some("26.1.2")
        );
        assert_eq!(
            neoforge_game_version("26.3.0.119").as_deref(),
            Some("26.3")
        );
        assert_eq!(
            neoforge_game_version("26.3.0.5-beta").as_deref(),
            Some("26.3")
        );
    }

    #[test]
    fn version_order() {
        use std::cmp::Ordering::*;
        assert_eq!(compare_versions("1.21.10", "1.21.9"), Greater);
        assert_eq!(compare_versions("26.1", "1.21.11"), Greater);
        assert_eq!(compare_versions("1.21.11-rc1", "1.21.11"), Less);
    }
}
