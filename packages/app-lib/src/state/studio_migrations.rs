//! Sylvite addition: Sylvite's own migrations, in `studio-migrations/` and tracked in a separate
//! `studio_migrations` table, so the Modrinth app's migrator (which shares this database) never sees
//! unknown rows in `_sqlx_migrations`. Older installs had them recorded there:
//! `reconcile_legacy_rows()` moves those records out before `sqlx::migrate!()` validates, and
//! `apply_pending()` runs afterwards.
use sqlx::{Executor, Pool, Sqlite};

struct StudioMigration {
    version: i64,
    description: &'static str,
    sql: &'static str,
}

/// The newest of Sylvite's own migrations, so a schema change is noticed even when the version stays the same.
pub(crate) fn latest_version() -> i64 {
    STUDIO_MIGRATIONS
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(0)
}

/// In the order they were first applied.
const STUDIO_MIGRATIONS: &[StudioMigration] = &[
    StudioMigration {
        version: 20260825190000,
        description: "studio-sidebar-closed-default",
        sql: include_str!(
            "../../studio-migrations/20260825190000_studio-sidebar-closed-default.sql"
        ),
    },
    StudioMigration {
        version: 20260826120000,
        description: "studio-playtime-correction",
        sql: include_str!(
            "../../studio-migrations/20260826120000_studio-playtime-correction.sql"
        ),
    },
    StudioMigration {
        version: 20260830120000,
        description: "studio-discord-rpc-settings",
        sql: include_str!(
            "../../studio-migrations/20260830120000_studio-discord-rpc-settings.sql"
        ),
    },
    StudioMigration {
        version: 20260909120000,
        description: "studio-replay-metadata-cache",
        sql: include_str!(
            "../../studio-migrations/20260909120000_studio-replay-metadata-cache.sql"
        ),
    },
];

async fn ensure_table(pool: &Pool<Sqlite>) -> crate::Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS studio_migrations (
			version BIGINT NOT NULL,
			description TEXT NOT NULL,
			applied_at INTEGER NOT NULL,

			PRIMARY KEY (version)
		)",
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn is_recorded(pool: &Pool<Sqlite>, version: i64) -> crate::Result<bool> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM studio_migrations WHERE version = ?",
    )
    .bind(version)
    .fetch_one(pool)
    .await?;

    Ok(count > 0)
}

/// Moves Sylvite's migration records out of `_sqlx_migrations` into `studio_migrations`.
/// Must run before `sqlx::migrate!()`.
pub(crate) async fn reconcile_legacy_rows(
    pool: &Pool<Sqlite>,
) -> crate::Result<()> {
    ensure_table(pool).await?;

    let legacy_table_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_one(pool)
    .await?;
    if legacy_table_count == 0 {
        return Ok(());
    }

    for migration in STUDIO_MIGRATIONS {
        if is_recorded(pool, migration.version).await? {
            continue;
        }

        let mut tx = pool.begin().await?;

        let legacy_applied_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM _sqlx_migrations WHERE version = ? AND success = 1",
        )
        .bind(migration.version)
        .fetch_one(&mut *tx)
        .await?;

        if legacy_applied_count == 0 {
            tx.rollback().await?;
            continue;
        }

        tracing::info!(
            "Backfilling already-applied Sylvite migration {} ({}) into studio_migrations, and removing its now-redundant entry from _sqlx_migrations",
            migration.version,
            migration.description
        );

        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = ?")
            .bind(migration.version)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            "INSERT INTO studio_migrations (version, description, applied_at) VALUES (?, ?, unixepoch())",
        )
        .bind(migration.version)
        .bind(migration.description)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
    }

    Ok(())
}

/// Applies Sylvite migrations not yet in `studio_migrations`. Must run after `sqlx::migrate!()`, since some
/// reference upstream tables.
pub(crate) async fn apply_pending(pool: &Pool<Sqlite>) -> crate::Result<()> {
    ensure_table(pool).await?;

    for migration in STUDIO_MIGRATIONS {
        if is_recorded(pool, migration.version).await? {
            continue;
        }

        tracing::info!(
            "Applying Sylvite migration {} ({})",
            migration.version,
            migration.description
        );

        let mut tx = pool.begin().await?;

        // `tx.execute(raw_sql)` instead of `raw_sql.execute(tx)`, which doesn't compile here (sqlx#3581).
        tx.execute(sqlx::raw_sql(migration.sql)).await?;

        sqlx::query(
            "INSERT INTO studio_migrations (version, description, applied_at) VALUES (?, ?, unixepoch())",
        )
        .bind(migration.version)
        .bind(migration.description)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
    }

    Ok(())
}
