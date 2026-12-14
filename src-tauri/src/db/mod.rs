//! Persistencia local en SQLite (`sqlx`) con migraciones.

mod backup;
mod custom_overlays;
mod donors;
mod likers;
mod event_log;
mod gifts;
mod goals;
mod media;
mod overlay_config;
mod profiles;
mod rules;
mod settings;
mod sounds;
mod stats;
mod timers;
mod viewers;

pub use profiles::ProfileRow;
pub use stats::StreamRow;
pub use viewers::{ImportMode, ImportReport, HISTORY_RETENTION_MS};

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

use crate::error::{AppError, Result};

pub use event_log::{spawn_log_writer, spawn_rotation, RETENTION};
pub use settings::{DEFAULT_SERVER_PORT, KEY_LAST_USERNAME, KEY_SERVER_PORT};

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Abre (y crea si falta) la base en `path` y aplica las migraciones.
    pub async fn open(path: &Path) -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await?;
        Self::backup_before_migrating(&pool, path).await;
        Self::migrated(pool).await
    }

    /// Si la base está en una versión del esquema anterior a la de este binario, guarda una copia antes de migrarla:
    /// así, si luego se vuelve a una versión vieja (o la migración sale mal), los datos no se pierden.
    /// Es un mejor esfuerzo: un fallo al copiar se registra y no impide arrancar.
    async fn backup_before_migrating(pool: &SqlitePool, path: &Path) {
        let latest = Self::latest_schema();
        let applied: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations")
            .fetch_one(pool)
            .await
            .ok()
            .flatten();
        let Some(applied) = applied.filter(|v| *v < latest) else { return };
        // Vuelca el WAL al archivo principal para que la copia esté completa.
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(pool).await;
        let mut dest = path.as_os_str().to_owned();
        dest.push(format!(".pre-migracion-{applied}.bak"));
        match std::fs::copy(path, &dest) {
            Ok(_) => tracing::info!(from = applied, to = latest, "copia de la base antes de migrar"),
            Err(e) => tracing::warn!(error = %e, "no se pudo copiar la base antes de migrar"),
        }
    }

    /// Esquema más nuevo que conoce este binario (la última migración embebida).
    pub fn latest_schema() -> i64 {
        sqlx::migrate!("./migrations").migrations.iter().map(|m| m.version).max().unwrap_or(0)
    }

    /// Esquema en el que está la base (la última migración aplicada).
    pub async fn schema_version(&self) -> Result<i64> {
        let v: Option<i64> = sqlx::query_scalar("SELECT MAX(version) FROM _sqlx_migrations").fetch_one(&self.pool).await?;
        Ok(v.unwrap_or(0))
    }

    /// Base en memoria para tests (una sola conexión: cada conexión tendría su propia base).
    pub async fn open_memory() -> Result<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")?;
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;
        Self::migrated(pool).await
    }

    async fn migrated(pool: SqlitePool) -> Result<Self> {
        let migrator = sqlx::migrate!("./migrations");
        if let Err(e) = migrator.run(&pool).await {
            return Err(match e {
                // La base la migró una versión más nueva que este ejecutable (típico: dos instalaciones de HiveBuzz).
                sqlx::migrate::MigrateError::VersionMissing(v) => {
                    let known = migrator.migrations.iter().map(|m| m.version).max().unwrap_or(0);
                    AppError::coded(
                        "db.newerThanApp",
                        format!(
                            "La base de datos la creó una versión más nueva de HiveBuzz (esquema {v}) y este programa \
                             (versión {}) solo conoce hasta el {known}. Cierra esta copia y abre la versión más reciente \
                             (puede haber dos instalaciones: revisa «Aplicaciones instaladas» y los accesos directos).",
                            env!("CARGO_PKG_VERSION"),
                        ),
                    )
                    .with("schema", v.to_string())
                    .with("known", known.to_string())
                    .with("version", env!("CARGO_PKG_VERSION"))
                }
                other => other.into(),
            });
        }
        Ok(Self { pool })
    }

    /// SQL crudo para preparar (o romper a propósito) la base en los tests.
    #[cfg(test)]
    pub async fn exec_for_tests(&self, sql: &str) {
        // Solo se usa con SQL literal de los propios tests.
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string())).execute(&self.pool).await.expect("SQL de prueba");
    }
}

#[cfg(test)]
mod migrate_tests {
    use super::*;

    #[tokio::test]
    async fn database_from_a_newer_version_gives_a_clear_error() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("t.db");
        let db = Db::open(&path).await.expect("primera apertura");
        db.exec_for_tests(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (9999, 'futura', 1, X'00', 0)",
        )
        .await;
        drop(db);
        let err = Db::open(&path).await.err().expect("debe fallar");
        match err {
            AppError::Coded { code, message, .. } => {
                assert_eq!(code, "db.newerThanApp");
                assert!(message.contains("9999") && message.contains(env!("CARGO_PKG_VERSION")));
            }
            other => panic!("error inesperado: {other}"),
        }
    }

    #[tokio::test]
    async fn a_fresh_database_is_at_the_latest_schema() {
        let db = Db::open_memory().await.expect("db");
        assert_eq!(db.schema_version().await.expect("esquema"), Db::latest_schema());
        assert!(Db::latest_schema() >= 13);
    }

    #[tokio::test]
    async fn backs_up_before_applying_pending_migrations() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("t.db");
        // Una base «antigua»: solo con la primera migración aplicada.
        {
            let opts = SqliteConnectOptions::new().filename(&path).create_if_missing(true);
            let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.expect("pool");
            let mut m = sqlx::migrate!("./migrations");
            m.migrations = m.migrations.iter().filter(|x| x.version == 1).cloned().collect();
            m.run(&pool).await.expect("migración 1");
        }
        Db::open(&path).await.expect("abre y migra");
        assert!(dir.path().join("t.db.pre-migracion-1.bak").is_file());
    }
}
