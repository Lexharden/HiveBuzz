use sqlx::sqlite::SqliteRow;
use sqlx::Row;

use super::Db;
use crate::custom_overlays::{CustomOverlayRow, Source};
use crate::error::{AppError, Result};

fn from_row(r: &SqliteRow) -> Result<CustomOverlayRow> {
    let source: String = r.get("source");
    Ok(CustomOverlayRow {
        id: r.get("id"),
        token: r.get("token"),
        source: Source::parse(&source).ok_or_else(|| AppError::Invalid(format!("origen de overlay desconocido: «{source}»")))?,
        path: r.get("path"),
        manifest: r.get("manifest"),
        created_ms: r.get("created_ms"),
        updated_ms: r.get("updated_ms"),
    })
}

impl Db {
    pub async fn list_custom_overlays(&self) -> Result<Vec<CustomOverlayRow>> {
        let rows = sqlx::query("SELECT id, token, source, path, manifest, created_ms, updated_ms FROM custom_overlays ORDER BY created_ms, id")
            .fetch_all(&self.pool)
            .await?;
        rows.iter().map(from_row).collect()
    }

    pub async fn get_custom_overlay(&self, id: &str) -> Result<Option<CustomOverlayRow>> {
        let row = sqlx::query("SELECT id, token, source, path, manifest, created_ms, updated_ms FROM custom_overlays WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(from_row).transpose()
    }

    pub async fn insert_custom_overlay(&self, o: &CustomOverlayRow) -> Result<()> {
        sqlx::query(
            "INSERT INTO custom_overlays (id, token, source, path, manifest, created_ms, updated_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(&o.id)
        .bind(&o.token)
        .bind(o.source.as_str())
        .bind(&o.path)
        .bind(&o.manifest)
        .bind(o.created_ms)
        .bind(o.updated_ms)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Guarda un manifiesto nuevo (ya validado). Devuelve si el overlay existía.
    pub async fn update_custom_overlay_manifest(&self, id: &str, manifest: &str, now_ms: i64) -> Result<bool> {
        let r = sqlx::query("UPDATE custom_overlays SET manifest = ?2, updated_ms = ?3 WHERE id = ?1")
            .bind(id)
            .bind(manifest)
            .bind(now_ms)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Cambia la carpeta de un overlay vinculado (volver a vincular).
    pub async fn set_custom_overlay_path(&self, id: &str, path: &str, now_ms: i64) -> Result<bool> {
        let r = sqlx::query("UPDATE custom_overlays SET path = ?2, updated_ms = ?3 WHERE id = ?1 AND source = 'linked'")
            .bind(id)
            .bind(path)
            .bind(now_ms)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    /// Nuevo token (la URL anterior deja de funcionar).
    pub async fn set_custom_overlay_token(&self, id: &str, token: &str) -> Result<bool> {
        let r = sqlx::query("UPDATE custom_overlays SET token = ?2 WHERE id = ?1").bind(id).bind(token).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }

    /// Ids de los overlays que tienen estado guardado (sin leer los estados, que pueden ser grandes).
    pub async fn list_custom_overlay_state_ids(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar("SELECT id FROM custom_overlays WHERE state IS NOT NULL ORDER BY id").fetch_all(&self.pool).await?)
    }

    pub async fn get_custom_overlay_state(&self, id: &str) -> Result<Option<String>> {
        let row = sqlx::query("SELECT state FROM custom_overlays WHERE id = ?1").bind(id).fetch_optional(&self.pool).await?;
        Ok(row.and_then(|r| r.get::<Option<String>, _>("state")))
    }

    /// Guarda (o borra, con `None`) el estado propio del overlay.
    pub async fn set_custom_overlay_state(&self, id: &str, state: Option<&str>) -> Result<bool> {
        let r = sqlx::query("UPDATE custom_overlays SET state = ?2 WHERE id = ?1").bind(id).bind(state).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }

    /// Borra el overlay y su configuración.
    pub async fn delete_custom_overlay(&self, id: &str) -> Result<bool> {
        let mut tx = self.pool.begin().await?;
        let r = sqlx::query("DELETE FROM custom_overlays WHERE id = ?1").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM overlay_config WHERE id = ?1").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(r.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, token: &str, source: Source) -> CustomOverlayRow {
        CustomOverlayRow {
            id: id.into(),
            token: token.into(),
            source,
            path: (source == Source::Linked).then(|| "C:/dev/arbol".to_string()),
            manifest: r#"{"sdk":1,"name":"Árbol","entry":"index.html"}"#.into(),
            created_ms: 1,
            updated_ms: 1,
        }
    }

    #[tokio::test]
    async fn insert_list_get_and_update() {
        let db = Db::open_memory().await.expect("db");
        db.insert_custom_overlay(&row("custom-a", "t1", Source::Imported)).await.expect("a");
        db.insert_custom_overlay(&row("custom-b", "t2", Source::Linked)).await.expect("b");
        let all = db.list_custom_overlays().await.expect("list");
        assert_eq!(all.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["custom-a", "custom-b"]);
        assert_eq!(all[1].path.as_deref(), Some("C:/dev/arbol"));

        assert!(db.update_custom_overlay_manifest("custom-a", "{}", 5).await.expect("upd"));
        let a = db.get_custom_overlay("custom-a").await.expect("get").expect("existe");
        assert_eq!((a.manifest.as_str(), a.updated_ms), ("{}", 5));
        assert!(!db.update_custom_overlay_manifest("nada", "{}", 5).await.expect("upd"));
        assert!(db.get_custom_overlay("nada").await.expect("get").is_none());
    }

    #[tokio::test]
    async fn tokens_are_unique_and_can_be_regenerated() {
        let db = Db::open_memory().await.expect("db");
        db.insert_custom_overlay(&row("custom-a", "t1", Source::Imported)).await.expect("a");
        assert!(db.insert_custom_overlay(&row("custom-b", "t1", Source::Imported)).await.is_err(), "token repetido");
        assert!(db.set_custom_overlay_token("custom-a", "t9").await.expect("token"));
        assert_eq!(db.get_custom_overlay("custom-a").await.expect("get").expect("a").token, "t9");
    }

    #[tokio::test]
    async fn only_linked_overlays_change_folder() {
        let db = Db::open_memory().await.expect("db");
        db.insert_custom_overlay(&row("custom-a", "t1", Source::Imported)).await.expect("a");
        db.insert_custom_overlay(&row("custom-b", "t2", Source::Linked)).await.expect("b");
        assert!(!db.set_custom_overlay_path("custom-a", "D:/x", 2).await.expect("path"));
        assert!(db.set_custom_overlay_path("custom-b", "D:/x", 2).await.expect("path"));
        assert_eq!(db.get_custom_overlay("custom-b").await.expect("get").expect("b").path.as_deref(), Some("D:/x"));
    }

    #[tokio::test]
    async fn state_is_saved_cleared_and_deleted_with_the_overlay_and_its_config() {
        let db = Db::open_memory().await.expect("db");
        db.insert_custom_overlay(&row("custom-a", "t1", Source::Imported)).await.expect("a");
        assert_eq!(db.get_custom_overlay_state("custom-a").await.expect("state"), None);
        db.set_custom_overlay_state("custom-a", Some(r#"{"balls":[]}"#)).await.expect("set");
        assert_eq!(db.get_custom_overlay_state("custom-a").await.expect("state").as_deref(), Some(r#"{"balls":[]}"#));
        db.set_custom_overlay_state("custom-a", None).await.expect("clear");
        assert_eq!(db.get_custom_overlay_state("custom-a").await.expect("state"), None);

        db.set_overlay_config("custom-a", r##"{"lightColor":"#ff0000"}"##).await.expect("cfg");
        assert!(db.delete_custom_overlay("custom-a").await.expect("del"));
        assert!(db.get_custom_overlay("custom-a").await.expect("get").is_none());
        assert_eq!(db.get_overlay_config("custom-a").await.expect("cfg"), None, "la configuración se va con el overlay");
        assert!(!db.delete_custom_overlay("custom-a").await.expect("del"));
    }
}
