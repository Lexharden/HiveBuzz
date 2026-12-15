//! Comandos de Tauri de los overlays personalizados.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::app::AppState;
use crate::custom_overlays::package::{Inspected, SourceKind, HTML_EXT, PACKAGE_EXT};
use crate::custom_overlays::service::{CustomOverlayInfo, TemplateInfo};
use crate::error::{AppError, Result};
use crate::overlay_config::schema::{file_extensions, OverlayDef};
use crate::paths::{user_dir, user_file};

/// Evento con el progreso de las copias largas (importar, exportar, plantillas, archivos de ajustes).
pub const EVT_PROGRESS: &str = "custom-overlay-progress";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobProgress {
    done: u64,
    total: u64,
    /// `false` en el último aviso: la copia terminó (bien, mal o cancelada).
    active: bool,
}

/// Ejecuta `fut` avisando a la interfaz del progreso de las copias del servicio cada 200 ms.
async fn with_progress<T>(app: &AppHandle, state: &AppState, fut: impl Future<Output = Result<T>>) -> Result<T> {
    let custom = Arc::clone(&state.custom);
    let emitter = app.clone();
    let ticker = tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            if let Some((done, total)) = custom.job_progress() {
                let _ = emitter.emit(EVT_PROGRESS, JobProgress { done, total, active: true });
            }
        }
    });
    let result = fut.await;
    ticker.abort();
    let _ = app.emit(EVT_PROGRESS, JobProgress { done: 0, total: 0, active: false });
    result
}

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
pub async fn import_custom_overlay(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<CustomOverlayView> {
    let path = user_file(&path, &import_exts())?;
    let info = with_progress(&app, &state, state.custom.import(path)).await?;
    Ok(view(&state, info))
}

/// Cancela las copias en curso (no queda nada a medias).
#[tauri::command(async)]
pub fn cancel_custom_overlay_jobs(state: State<'_, AppState>) {
    state.custom.cancel_jobs();
}

/// Copia el archivo elegido para un ajuste `file` a los datos del overlay. Devuelve el valor que hay que guardar.
#[tauri::command]
pub async fn add_custom_overlay_asset(app: AppHandle, state: State<'_, AppState>, id: String, key: String, path: String) -> Result<String> {
    let path = user_file(&path, file_extensions("any").unwrap_or(&[]))?;
    with_progress(&app, &state, state.custom.add_asset(&id, &key, path)).await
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
pub async fn export_custom_overlay(app: AppHandle, state: State<'_, AppState>, id: String, path: String) -> Result<InspectView> {
    let path = user_file(&path, &["hbo"])?;
    Ok(with_progress(&app, &state, state.custom.export(&id, path)).await?.into())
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
/// Duplica un overlay integrado como overlay personalizado, con su configuración actual (ver
/// [`crate::custom_overlays::eject`]). Con `folder`, la copia se escribe allí y se vincula para editarla.
#[tauri::command]
pub async fn eject_overlay(state: State<'_, AppState>, id: String, folder: Option<String>) -> Result<CustomOverlayView> {
    let folder = folder.as_deref().map(user_dir).transpose()?;
    let config = state.overlay_cfg.get(&id).await?;
    let lang = state.prefs.get().language;
    let ejected = crate::custom_overlays::eject::build(&id, &config, &lang)?;
    let info = state.custom.create_from_ejected(ejected, folder).await?;
    Ok(view(&state, info))
}

#[tauri::command]
pub async fn create_custom_overlay_from_template(app: AppHandle, state: State<'_, AppState>, template: String, folder: Option<String>) -> Result<CustomOverlayView> {
    let folder = folder.as_deref().map(user_dir).transpose()?;
    let info = with_progress(&app, &state, state.custom.create_from_template(&template, folder)).await?;
    Ok(view(&state, info))
}
