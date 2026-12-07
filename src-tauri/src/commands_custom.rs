//! Comandos de Tauri de los overlays personalizados.

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::app::AppState;
use crate::custom_overlays::package::{Inspected, SourceKind, HTML_EXT, PACKAGE_EXT};
use crate::custom_overlays::service::{CustomOverlayInfo, TemplateInfo};
use crate::error::{AppError, Result};
use crate::overlay_config::schema::OverlayDef;
use crate::paths::{user_dir, user_file};

/// Un overlay personalizado con sus URLs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomOverlayView {
    #[serde(flatten)]
    pub info: CustomOverlayInfo,
    /// `None` si su servidor no arrancó.
    pub url: Option<String>,
    pub https_url: Option<String>,
}

/// Resumen de un archivo antes de importarlo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectView {
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub kind: SourceKind,
    pub files: usize,
    pub bytes: u64,
    pub events: Option<Vec<crate::events::EventType>>,
    pub channels: Vec<String>,
    pub settings: usize,
}

impl From<Inspected> for InspectView {
    fn from(i: Inspected) -> Self {
        let m = i.manifest;
        Self {
            name: m.name,
            version: m.version,
            author: m.author,
            description: m.description,
            kind: i.kind,
            files: i.files,
            bytes: i.bytes,
            events: m.subscribe.events,
            channels: m.subscribe.channels,
            settings: m.settings.len(),
        }
    }
}

fn import_exts() -> Vec<&'static str> {
    HTML_EXT.iter().chain(PACKAGE_EXT.iter()).copied().collect()
}

fn view(state: &AppState, info: CustomOverlayInfo) -> CustomOverlayView {
    // Los overlays hablan el idioma de la app (el español es el de fábrica).
    let lang = match state.prefs.get().language.as_str() {
        "es" => String::new(),
        other => format!("?lang={other}"),
    };
    CustomOverlayView {
        url: state.custom_port.map(|p| format!("http://127.0.0.1:{p}/o/{}/{lang}", info.token)),
        https_url: state.custom_https_port.map(|p| format!("https://{}:{p}/o/{}/{lang}", crate::server::tls::OVERLAY_HOST, info.token)),
        info,
    }
}

#[tauri::command(async)]
pub fn list_custom_overlays(state: State<'_, AppState>) -> Vec<CustomOverlayView> {
    state.custom.list().into_iter().map(|i| view(&state, i)).collect()
}

/// Esquema de ajustes, con las etiquetas en el idioma de la interfaz.
#[tauri::command(async)]
pub fn custom_overlay_schema(state: State<'_, AppState>, id: String, lang: String) -> Result<OverlayDef> {
    state.custom.schema(&id, &lang)
}

#[tauri::command]
pub async fn inspect_custom_overlay(state: State<'_, AppState>, path: String) -> Result<InspectView> {
    let path = user_file(&path, &import_exts())?;
    Ok(state.custom.inspect(path).await?.into())
}

#[tauri::command]
pub async fn import_custom_overlay(state: State<'_, AppState>, path: String) -> Result<CustomOverlayView> {
    let path = user_file(&path, &import_exts())?;
    let info = state.custom.import(path).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn link_custom_overlay(state: State<'_, AppState>, path: String) -> Result<CustomOverlayView> {
    let info = state.custom.link(user_dir(&path)?).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn relink_custom_overlay(state: State<'_, AppState>, id: String, path: String) -> Result<CustomOverlayView> {
    let info = state.custom.relink(&id, user_dir(&path)?).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn delete_custom_overlay(state: State<'_, AppState>, id: String) -> Result<()> {
    state.custom.delete(&id).await
}

#[tauri::command]
pub async fn reload_custom_overlay(state: State<'_, AppState>, id: String) -> Result<CustomOverlayView> {
    let info = state.custom.reload(&id).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn reset_custom_overlay_state(state: State<'_, AppState>, id: String) -> Result<()> {
    state.custom.reset_state(&id).await
}

#[tauri::command]
pub async fn regenerate_custom_overlay_url(state: State<'_, AppState>, id: String) -> Result<CustomOverlayView> {
    let info = state.custom.regenerate_token(&id).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn export_custom_overlay(state: State<'_, AppState>, id: String, path: String) -> Result<InspectView> {
    let path = user_file(&path, &["hbo"])?;
    Ok(state.custom.export(&id, path).await?.into())
}

#[tauri::command]
pub async fn open_custom_overlay_folder(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let dir = state.custom.folder(&id)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| {
        AppError::coded("customOverlay.openFolder", format!("no se pudo abrir la carpeta: {e}")).with("detail", e.to_string())
    })
}

#[tauri::command]
pub async fn list_overlay_templates(state: State<'_, AppState>) -> Result<Vec<TemplateInfo>> {
    Ok(state.custom.templates().await)
}

/// Crea un overlay desde una plantilla: tal cual (sin carpeta) o copiado en `folder` y vinculado para editarlo.
#[tauri::command]
pub async fn create_custom_overlay_from_template(state: State<'_, AppState>, template: String, folder: Option<String>) -> Result<CustomOverlayView> {
    let folder = folder.as_deref().map(user_dir).transpose()?;
    let info = state.custom.create_from_template(&template, folder).await?;
    Ok(view(&state, info))
}
