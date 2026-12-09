//! The whitelist, operators and bans of a server. While it runs, changes go
//! through its console so they apply at once; while stopped, Sylvite edits
//! the JSON files itself.

use std::path::Path;

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlayerList {
    Whitelist,
    Ops,
    Banned,
}

impl PlayerList {
    fn file(self) -> &'static str {
        match self {
            Self::Whitelist => "whitelist.json",
            Self::Ops => "ops.json",
            Self::Banned => "banned-players.json",
        }
    }

    fn command(self, add: bool, name: &str) -> String {
        match (self, add) {
            (Self::Whitelist, true) => format!("whitelist add {name}"),
            (Self::Whitelist, false) => format!("whitelist remove {name}"),
            (Self::Ops, true) => format!("op {name}"),
            (Self::Ops, false) => format!("deop {name}"),
            (Self::Banned, true) => format!("ban {name}"),
            (Self::Banned, false) => format!("pardon {name}"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Player {
    pub name: String,
    pub uuid: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Players {
    pub whitelist: Vec<Player>,
    pub ops: Vec<Player>,
    pub banned: Vec<Player>,
}

async fn read_list(dir: &Path, list: PlayerList) -> Vec<Value> {
    match tokio::fs::read(dir.join(list.file())).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn to_player(value: &Value) -> Option<Player> {
    Some(Player {
        name: value.get("name")?.as_str()?.to_string(),
        uuid: value.get("uuid")?.as_str().unwrap_or_default().to_string(),
    })
}

pub async fn list(dir: &Path) -> Players {
    let get =
        |values: Vec<Value>| values.iter().filter_map(to_player).collect();
    Players {
        whitelist: get(read_list(dir, PlayerList::Whitelist).await),
        ops: get(read_list(dir, PlayerList::Ops).await),
        banned: get(read_list(dir, PlayerList::Banned).await),
    }
}

/// Finds a Java player's exact name and id.
pub async fn lookup(name: &str) -> anyhow::Result<Player> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 16
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        bail!("\"{name}\" isn't a Minecraft player name");
    }
    #[derive(Deserialize)]
    struct Profile {
        id: String,
        name: String,
    }
    let response = crate::util::fetch::REQWEST_CLIENT
        .get(format!(
            "https://api.mojang.com/users/profiles/minecraft/{name}"
        ))
        .send()
        .await
        .context("Couldn't reach Mojang to look up the player")?;
    if response.status() == reqwest::StatusCode::NOT_FOUND
        || response.status() == reqwest::StatusCode::NO_CONTENT
    {
        bail!("No Minecraft player is called \"{name}\"");
    }
    let profile: Profile = response
        .error_for_status()
        .context("Couldn't look up the player")?
        .json()
        .await?;
    let id = profile.id;
    let uuid = if id.len() == 32 {
        format!(
            "{}-{}-{}-{}-{}",
            &id[0..8],
            &id[8..12],
            &id[12..16],
            &id[16..20],
            &id[20..32]
        )
    } else {
        id
    };
    Ok(Player {
        name: profile.name,
        uuid,
    })
}

/// The console command for a change, for a running server.
pub fn command(list: PlayerList, add: bool, name: &str) -> String {
    list.command(add, name.trim())
}

/// Changes a list file of a stopped server.
pub async fn edit_file(
    dir: &Path,
    list: PlayerList,
    add: bool,
    name: &str,
) -> anyhow::Result<()> {
    let mut values = read_list(dir, list).await;
    let same = |value: &Value| {
        value
            .get("name")
            .and_then(Value::as_str)
            .is_some_and(|n| n.eq_ignore_ascii_case(name.trim()))
    };
    if add {
        if values.iter().any(same) {
            return Ok(());
        }
        let player = lookup(name).await?;
        let entry = match list {
            PlayerList::Whitelist => {
                serde_json::json!({ "uuid": player.uuid, "name": player.name })
            }
            PlayerList::Ops => serde_json::json!({
                "uuid": player.uuid,
                "name": player.name,
                "level": 4,
                "bypassesPlayerLimit": false,
            }),
            PlayerList::Banned => serde_json::json!({
                "uuid": player.uuid,
                "name": player.name,
                "created": chrono::Local::now().format("%Y-%m-%d %H:%M:%S %z").to_string(),
                "source": "Sylvite",
                "expires": "forever",
                "reason": "Banned by an operator.",
            }),
        };
        values.push(entry);
    } else {
        values.retain(|value| !same(value));
    }
    tokio::fs::write(
        dir.join(list.file()),
        serde_json::to_vec_pretty(&values)?,
    )
    .await?;
    Ok(())
}
