//! Manual per-instance playtime correction, for hours tracked by another launcher. Stored in its own table
//! with the runtime `sqlx::query()` API, and only added to Modrinth's own total for display.

use crate::Result;
use crate::state::State;
use sqlx::Row;

/// Current correction, in seconds. `0` if none has ever been set for this
/// instance.
pub async fn get_correction_seconds(instance_id: &str) -> Result<i64> {
    let state = State::get().await?;

    let row = sqlx::query(
        "SELECT correction_seconds FROM studio_playtime_corrections WHERE instance_id = ?",
    )
    .bind(instance_id)
    .fetch_optional(&state.pool)
    .await?;

    Ok(match row {
        Some(row) => row.try_get::<i64, _>("correction_seconds")?,
        None => 0,
    })
}

/// Sets the correction to an exact value (in seconds) — this overwrites
/// whatever was stored before, it does not add to it. The settings UI always
/// shows the current value and lets it be edited in place, rather than
/// accumulating a little more on every save.
pub async fn set_correction_seconds(
    instance_id: &str,
    seconds: i64,
) -> Result<()> {
    let state = State::get().await?;
    let now = chrono::Utc::now().timestamp();

    sqlx::query(
        "
		INSERT INTO studio_playtime_corrections (instance_id, correction_seconds, modified)
		VALUES (?, ?, ?)
		ON CONFLICT(instance_id) DO UPDATE SET
			correction_seconds = excluded.correction_seconds,
			modified = excluded.modified
		",
    )
    .bind(instance_id)
    .bind(seconds)
    .bind(now)
    .execute(&state.pool)
    .await?;

    Ok(())
}
