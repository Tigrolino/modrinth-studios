//! Modrinth Studios addition: analytics for servers on this PC, recorded the
//! whole time a server runs (window open, closed or in the tray), not only
//! while its analytics page is open.
//!
//! One sample per minute, kept for 7 days in `analytics.json` next to the
//! server folder. Samples use the same shape as the hosting UI's own
//! collector (`apps/app-frontend/src/features/server-analytics`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use super::runner::supervisor;

const RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MINUTE_MS: i64 = 60_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsSample {
    /// Start of the minute, in milliseconds since 1970.
    pub t: i64,
    pub cpu: Option<f32>,
    pub ram: Option<u64>,
    pub ram_total: Option<u64>,
    pub rx: Option<u64>,
    pub tx: Option<u64>,
    pub players: Option<i32>,
    pub max_players: Option<i32>,
    pub ping: Option<i64>,
    pub up: u8,
}

pub fn file(server_root: &Path) -> PathBuf {
    server_root.join("analytics.json")
}

pub async fn load(server_root: &Path) -> Vec<AnalyticsSample> {
    let cutoff = now_ms() - RETENTION_MS;
    tokio::fs::read(file(server_root))
        .await
        .ok()
        .and_then(|bytes| {
            serde_json::from_slice::<Vec<AnalyticsSample>>(&bytes).ok()
        })
        .map(|samples| samples.into_iter().filter(|s| s.t >= cutoff).collect())
        .unwrap_or_default()
}

pub async fn clear(server_root: &Path) {
    let _ = tokio::fs::remove_file(file(server_root)).await;
}

async fn append(server_root: &Path, sample: AnalyticsSample) {
    let mut samples = load(server_root).await;
    samples.retain(|s| s.t != sample.t);
    samples.push(sample);
    if let Ok(bytes) = serde_json::to_vec(&samples) {
        let tmp = server_root.join("analytics.json.tmp");
        if tokio::fs::write(&tmp, bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, file(server_root)).await;
        }
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Records samples for a running server until `exited` turns true.
pub async fn record(
    id: String,
    server_root: PathBuf,
    port: u16,
    memory_limit: u64,
    mut exited: watch::Receiver<bool>,
) {
    let mut minute = now_ms() / MINUTE_MS * MINUTE_MS;
    let (mut cpu_sum, mut ram_sum, mut count) = (0f32, 0u64, 0u32);
    let mut players: (Option<i32>, Option<i32>, Option<i64>) =
        (None, None, None);
    let mut last_ping = 0i64;

    loop {
        let stopped = tokio::select! {
            _ = exited.wait_for(|done| *done) => true,
            () = tokio::time::sleep(Duration::from_secs(5)) => false,
        };
        if !stopped && let Some(stats) = supervisor().stats(&id) {
            cpu_sum += stats.cpu_percent;
            ram_sum += stats.memory_bytes;
            count += 1;
        }
        let now = now_ms();
        if !stopped && now - last_ping >= MINUTE_MS {
            last_ping = now;
            players = match crate::worlds::get_server_status(
                &format!("127.0.0.1:{port}"),
                None,
            )
            .await
            {
                Ok(status) => (
                    status.players.as_ref().map(|p| p.online),
                    status.players.as_ref().map(|p| p.max),
                    status.ping,
                ),
                Err(_) => (None, None, None),
            };
        }
        if stopped || now - minute >= MINUTE_MS {
            if count > 0 || players.0.is_some() {
                append(
                    &server_root,
                    AnalyticsSample {
                        t: minute,
                        cpu: (count > 0).then(|| {
                            (cpu_sum / count as f32 * 10.0).round() / 10.0
                        }),
                        ram: (count > 0).then(|| ram_sum / u64::from(count)),
                        ram_total: Some(memory_limit),
                        rx: None,
                        tx: None,
                        players: players.0,
                        max_players: players.1,
                        ping: players.2,
                        up: 1,
                    },
                )
                .await;
            }
            minute = now / MINUTE_MS * MINUTE_MS;
            (cpu_sum, ram_sum, count) = (0.0, 0, 0);
        }
        if stopped {
            return;
        }
    }
}
