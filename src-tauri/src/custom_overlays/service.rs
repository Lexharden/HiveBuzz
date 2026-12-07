//! Servicio de overlays personalizados: catálogo (base de datos + memoria), importar, vincular, plantillas,
//! exportar, estado propio de cada overlay y vigilancia de las carpetas vinculadas (modo desarrollo).
//!
//! Las carpetas vinculadas se vigilan por sondeo ([`WATCH_EVERY`]): una huella de rutas, tamaños y fechas. Para
//! carpetas de como mucho [`package::MAX_FILES`] archivos cuesta muy poco y no depende del sistema operativo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use super::manifest::{Manifest, Size};
use super::package::{self, Inspected};
use super::{CustomOverlayRow, Source, ID_PREFIX};
use crate::actions::clock::Clock;
use crate::db::Db;
use crate::error::{AppError, Result};
use crate::events::EventType;
use crate::overlay::OverlayHub;
use crate::overlay_config::schema::OverlayDef;
use crate::overlay_config::{CustomDefs, OverlayConfigService};
use crate::server::custom::{token_matches, CustomBackend, Resolved, Signal, MAX_STATE_BYTES};

/// Canal del hub con el aviso «cambió la lista de overlays personalizados» (para la interfaz; ningún overlay lo
/// recibe: no está entre los canales públicos).
pub const UI_CHANNEL: &str = "custom-overlays";
/// Cada cuánto se guarda en disco el estado que cambió.
pub const STATE_FLUSH_EVERY: Duration = Duration::from_secs(2);
/// Cada cuánto se miran las carpetas vinculadas.
pub const WATCH_EVERY: Duration = Duration::from_secs(1);
/// Archivos para el creador que se añaden al crear un overlay desde una plantilla en una carpeta.
const SDK_TYPES: &str = include_str!("../../../overlays/sdk/hivebuzz.d.ts");
const SDK_README: &str = include_str!("../../../overlays/sdk/LEEME.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    /// El manifiesto actual tiene errores: se sigue usando la última versión buena.
    Error,
    /// No se encuentra su carpeta.
    Missing,
}

/// Un overlay personalizado tal como lo ve la interfaz.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomOverlayInfo {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub source: Source,
    pub path: Option<String>,
    pub status: Status,
    pub error: Option<String>,
    pub size: Option<Size>,
    pub token: String,
    /// Tipos de evento que recibe (`None` = todos).
    pub events: Option<Vec<EventType>>,
    pub channels: Vec<String>,
    pub settings: usize,
    pub has_state: bool,
    pub created_ms: i64,
}

/// Una plantilla incluida con la app.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

struct Entry {
    row: CustomOverlayRow,
    manifest: Arc<Manifest>,
    status: Status,
    error: Option<String>,
    /// Huella de la carpeta vinculada en la última lectura.
    fingerprint: Option<u64>,
}

struct StateSlot {
    value: Value,
    dirty: bool,
}

pub struct CustomOverlayService {
    db: Db,
    hub: OverlayHub,
    /// Carpeta de los importados (`custom-overlays/<id>/`).
    store_dir: PathBuf,
    /// Plantillas incluidas con la app (si se encontraron los recursos).
    templates_dir: Option<PathBuf>,
    clock: Arc<dyn Clock>,
    entries: RwLock<Vec<Entry>>,
    states: Mutex<HashMap<String, StateSlot>>,
    signals: broadcast::Sender<(String, Signal)>,
    config: OnceLock<OverlayConfigService>,
}

impl CustomOverlayService {
    pub fn new(db: Db, hub: OverlayHub, store_dir: PathBuf, templates_dir: Option<PathBuf>, clock: Arc<dyn Clock>) -> Arc<Self> {
        let (signals, _) = broadcast::channel(64);
        Arc::new(Self {
            db,
            hub,
            store_dir,
            templates_dir,
            clock,
            entries: RwLock::default(),
            states: Mutex::default(),
            signals,
            config: OnceLock::new(),
        })
    }

    /// Enchufa la configuración de overlays (para volver a publicarla cuando cambia un manifiesto).
    pub fn attach_config(&self, config: OverlayConfigService) {
        let _ = self.config.set(config);
    }

    pub fn store_dir(&self) -> &Path {
        &self.store_dir
    }

    /// Carga el catálogo. Las carpetas vinculadas se vuelven a leer (pueden haber cambiado con la app cerrada).
    pub async fn load(&self) -> Result<usize> {
        let rows = self.db.list_custom_overlays().await?;
        let mut entries = Vec::with_capacity(rows.len());
        let mut states = HashMap::new();
        for row in rows {
            if let Some(json) = self.db.get_custom_overlay_state(&row.id).await? {
                match serde_json::from_str::<Value>(&json) {
                    Ok(v @ Value::Object(_)) => {
                        states.insert(row.id.clone(), StateSlot { value: v, dirty: false });
                    }
                    _ => tracing::warn!(overlay = %row.id, "estado de overlay ilegible; se descarta"),
                }
            }
            let stored = serde_json::from_str::<Manifest>(&row.manifest);
            let mut entry = Entry {
                manifest: Arc::new(stored.as_ref().map_or_else(|_| Manifest::fallback(None), Clone::clone)),
                status: if stored.is_ok() { Status::Ok } else { Status::Error },
                error: stored.err().map(|e| format!("manifiesto guardado ilegible: {e}")),
                fingerprint: None,
                row,
            };
            self.refresh_entry(&mut entry).await;
            entries.push(entry);
        }
        let n = entries.len();
        *self.entries.write().unwrap_or_else(PoisonError::into_inner) = entries;
        *self.states.lock().unwrap_or_else(PoisonError::into_inner) = states;
        Ok(n)
    }

    /// Carpeta con los archivos de un overlay.
    fn root_of(&self, row: &CustomOverlayRow) -> PathBuf {
        match (row.source, &row.path) {
            (Source::Linked, Some(p)) => PathBuf::from(p),
            _ => self.store_dir.join(&row.id),
        }
    }

    /// Vuelve a leer el overlay de disco: estado, errores y (si cambió y es válido) el manifiesto guardado.
    /// Devuelve si cambió algo visible.
    async fn refresh_entry(&self, entry: &mut Entry) -> bool {
        let root = self.root_of(&entry.row);
        let linked = entry.row.source == Source::Linked;
        let read_root = root.clone();
        let (fingerprint, read) = tokio::task::spawn_blocking(move || {
            let fp = package::fingerprint(&read_root);
            let read = if fp.is_none() { None } else { Some(package::load_dir(&read_root)) };
            (fp, read)
        })
        .await
        .unwrap_or((None, None));
        let before = (entry.status, entry.error.clone(), Arc::clone(&entry.manifest));
        entry.fingerprint = fingerprint;
        match read {
            None => {
                entry.status = Status::Missing;
                entry.error = None;
            }
            Some(Err(e)) => {
                entry.status = Status::Error;
                entry.error = Some(e.to_string());
            }
            Some(Ok(m)) => {
                entry.status = Status::Ok;
                entry.error = None;
                // Un importado no cambia en disco (salvo a mano): su manifiesto guardado manda. Uno vinculado sí.
                if linked && *entry.manifest != m {
                    match serde_json::to_string(&m) {
                        Ok(json) => {
                            if let Err(e) = self.db.update_custom_overlay_manifest(&entry.row.id, &json, self.clock.now_ms()).await {
                                tracing::warn!(overlay = %entry.row.id, error = %e, "no se pudo guardar el manifiesto");
                            }
                            entry.row.manifest = json;
                        }
                        Err(e) => tracing::warn!(error = %e, "no se pudo serializar el manifiesto"),
                    }
                    entry.manifest = Arc::new(m);
                }
            }
        }
        before.0 != entry.status || before.1 != entry.error || !Arc::ptr_eq(&before.2, &entry.manifest)
    }

    fn info(&self, e: &Entry) -> CustomOverlayInfo {
        let m = &e.manifest;
        CustomOverlayInfo {
            id: e.row.id.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            author: m.author.clone(),
            description: m.description.clone(),
            source: e.row.source,
            path: e.row.path.clone(),
            status: e.status,
            error: e.error.clone(),
            size: m.size,
            token: e.row.token.clone(),
            events: m.subscribe.events.clone(),
            channels: m.subscribe.channels.clone(),
            settings: m.settings.len(),
            has_state: self.states.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&e.row.id),
            created_ms: e.row.created_ms,
        }
    }

    pub fn list(&self) -> Vec<CustomOverlayInfo> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        entries.iter().map(|e| self.info(e)).collect()
    }

    pub fn get(&self, id: &str) -> Result<CustomOverlayInfo> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        entries.iter().find(|e| e.row.id == id).map(|e| self.info(e)).ok_or_else(|| unknown(id))
    }

    /// Esquema de ajustes con las etiquetas en `lang` (para el formulario de la interfaz).
    pub fn schema(&self, id: &str, lang: &str) -> Result<OverlayDef> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        entries.iter().find(|e| e.row.id == id).map(|e| e.manifest.to_def(id, lang)).ok_or_else(|| unknown(id))
    }

    /// Carpeta de un overlay (para abrirla en el explorador).
    pub fn folder(&self, id: &str) -> Result<PathBuf> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        entries.iter().find(|e| e.row.id == id).map(|e| self.root_of(&e.row)).ok_or_else(|| unknown(id))
    }

    /// Lee un `.html` o `.hbo` sin importarlo (resumen para confirmar).
    pub async fn inspect(&self, path: PathBuf) -> Result<Inspected> {
        blocking(move || package::inspect(&path)).await
    }

    /// Importa un `.html` o `.hbo`: se copia a la carpeta de datos de HiveBuzz.
    pub async fn import(&self, path: PathBuf) -> Result<CustomOverlayInfo> {
        let id = new_id();
        let dest = self.store_dir.join(&id);
        let inspected = blocking({
            let dest = dest.clone();
            move || package::install(&path, &dest)
        })
        .await?;
        self.add(id, Source::Imported, None, inspected.manifest, dest).await
    }

    /// Vincula una carpeta del usuario (modo desarrollo: se recarga al guardar).
    pub async fn link(&self, dir: PathBuf) -> Result<CustomOverlayInfo> {
        let dir = canonical_dir(dir).await?;
        let shown = dir.to_string_lossy().into_owned();
        let already = self.entries.read().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.row.path.as_deref() == Some(shown.as_str()));
        if already {
            return Err(AppError::coded("customOverlay.alreadyLinked", "esa carpeta ya está vinculada"));
        }
        let manifest = blocking({
            let dir = dir.clone();
            move || {
                package::collect_dir(&dir)?;
                package::load_dir(&dir)
            }
        })
        .await?;
        self.add(new_id(), Source::Linked, Some(shown), manifest, dir).await
    }

    async fn add(&self, id: String, source: Source, path: Option<String>, manifest: Manifest, root: PathBuf) -> Result<CustomOverlayInfo> {
        let now = self.clock.now_ms();
        let row = CustomOverlayRow {
            id: id.clone(),
            token: crate::secrets::generate_token(),
            source,
            path,
            manifest: serde_json::to_string(&manifest)?,
            created_ms: now,
            updated_ms: now,
        };
        if let Err(e) = self.db.insert_custom_overlay(&row).await {
            if source == Source::Imported {
                let _ = tokio::fs::remove_dir_all(&root).await;
            }
            return Err(e);
        }
        let fingerprint = if source == Source::Linked { blocking(move || Ok(package::fingerprint(&root))).await? } else { None };
        let entry = Entry { row, manifest: Arc::new(manifest), status: Status::Ok, error: None, fingerprint };
        let info = self.info(&entry);
        self.entries.write().unwrap_or_else(PoisonError::into_inner).push(entry);
        self.publish_config(&id).await;
        self.notify_ui();
        Ok(info)
    }

    /// Cambia la carpeta de un overlay vinculado (p. ej. si se movió).
    pub async fn relink(&self, id: &str, dir: PathBuf) -> Result<CustomOverlayInfo> {
        let dir = canonical_dir(dir).await?;
        let shown = dir.to_string_lossy().into_owned();
        blocking({
            let dir = dir.clone();
            move || package::load_dir(&dir).map(|_| ())
        })
        .await?;
        if !self.db.set_custom_overlay_path(id, &shown, self.clock.now_ms()).await? {
            return Err(unknown(id));
        }
        self.with_entry(id, |e| e.row.path = Some(shown)).await?;
        self.reload(id).await
    }

    /// Vuelve a leer el overlay de disco y recarga las páginas abiertas.
    pub async fn reload(&self, id: &str) -> Result<CustomOverlayInfo> {
        self.with_entry(id, |_| ()).await?;
        self.signal(id, Signal::Reload);
        self.publish_config(id).await;
        self.notify_ui();
        self.get(id)
    }

    /// Saca la entrada, la refresca desde disco y la vuelve a poner (para no tener el lock durante la lectura).
    async fn with_entry(&self, id: &str, change: impl FnOnce(&mut Entry)) -> Result<bool> {
        let mut entry = {
            let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
            let i = entries.iter().position(|e| e.row.id == id).ok_or_else(|| unknown(id))?;
            entries.remove(i)
        };
        change(&mut entry);
        let changed = self.refresh_entry(&mut entry).await;
        let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
        entries.push(entry);
        entries.sort_by(|a, b| a.row.created_ms.cmp(&b.row.created_ms).then_with(|| a.row.id.cmp(&b.row.id)));
        Ok(changed)
    }

    /// Borra el overlay, su configuración y su estado. Los archivos de uno importado se borran; la carpeta de uno
    /// vinculado no se toca (es del usuario).
    pub async fn delete(&self, id: &str) -> Result<()> {
        let source = self.get(id)?.source;
        self.db.delete_custom_overlay(id).await?;
        self.entries.write().unwrap_or_else(PoisonError::into_inner).retain(|e| e.row.id != id);
        self.states.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        if source == Source::Imported && is_valid_id(id) {
            if let Err(e) = tokio::fs::remove_dir_all(self.store_dir.join(id)).await {
                tracing::warn!(overlay = id, error = %e, "no se pudieron borrar los archivos del overlay");
            }
        }
        if let Some(cfg) = self.config.get() {
            cfg.forget(id);
        }
        self.signal(id, Signal::Reload);
        self.notify_ui();
        Ok(())
    }

    /// Borra el estado propio del overlay y se lo dice a las páginas abiertas.
    pub async fn reset_state(&self, id: &str) -> Result<()> {
        self.get(id)?;
        self.states.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        self.db.set_custom_overlay_state(id, None).await?;
        self.signal(id, Signal::Reset);
        self.notify_ui();
        Ok(())
    }

    /// Nueva URL: la anterior deja de funcionar (y las páginas abiertas con ella se recargan y fallan).
    pub async fn regenerate_token(&self, id: &str) -> Result<CustomOverlayInfo> {
        let token = crate::secrets::generate_token();
        if !self.db.set_custom_overlay_token(id, &token).await? {
            return Err(unknown(id));
        }
        {
            let mut entries = self.entries.write().unwrap_or_else(PoisonError::into_inner);
            if let Some(e) = entries.iter_mut().find(|e| e.row.id == id) {
                e.row.token = token;
            }
        }
        self.signal(id, Signal::Reload);
        self.notify_ui();
        self.get(id)
    }

    /// Exporta el overlay como paquete `.hbo`.
    pub async fn export(&self, id: &str, dest: PathBuf) -> Result<Inspected> {
        let root = self.folder(id)?;
        blocking(move || package::export_dir(&root, &dest)).await
    }

    // ---- Plantillas -------------------------------------------------------------------------------------

    pub async fn templates(&self) -> Vec<TemplateInfo> {
        let Some(dir) = self.templates_dir.clone() else { return Vec::new() };
        blocking(move || Ok(list_templates(&dir))).await.unwrap_or_default()
    }

    /// Crea un overlay desde una plantilla. Sin carpeta, se importa tal cual; con carpeta, se copia allí (con los
    /// tipos del SDK y una guía) y se vincula para editarla.
    pub async fn create_from_template(&self, template: &str, parent: Option<PathBuf>) -> Result<CustomOverlayInfo> {
        let base = self.templates_dir.clone().ok_or_else(|| AppError::Invalid("no se encontraron las plantillas".into()))?;
        // Solo un id de la lista: nunca una ruta.
        if !self.templates().await.iter().any(|t| t.id == template) {
            return Err(AppError::Invalid(format!("plantilla desconocida: «{template}»")));
        }
        let src = base.join(template);
        match parent {
            None => {
                let id = new_id();
                let dest = self.store_dir.join(&id);
                let inspected = blocking({
                    let dest = dest.clone();
                    move || package::copy_dir(&src, &dest)
                })
                .await?;
                self.add(id, Source::Imported, None, inspected.manifest, dest).await
            }
            Some(parent) => {
                let parent = canonical_dir(parent).await?;
                let name = template.to_string();
                let dest = blocking(move || {
                    let dest = free_folder(&parent, &name)?;
                    package::copy_dir(&src, &dest)?;
                    std::fs::write(dest.join("hivebuzz.d.ts"), SDK_TYPES)?;
                    std::fs::write(dest.join("LEEME.md"), SDK_README)?;
                    Ok(dest)
                })
                .await?;
                self.link(dest).await
            }
        }
    }

    // ---- Estado propio y avisos -----------------------------------------------------------------------

    /// Guarda en la base de datos el estado que cambió.
    pub async fn flush(&self) {
        let dirty: Vec<(String, String)> = {
            let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
            states
                .iter_mut()
                .filter(|(_, s)| s.dirty)
                .filter_map(|(id, s)| {
                    s.dirty = false;
                    serde_json::to_string(&s.value).ok().map(|j| (id.clone(), j))
                })
                .collect()
        };
        for (id, json) in dirty {
            if let Err(e) = self.db.set_custom_overlay_state(&id, Some(&json)).await {
                tracing::warn!(overlay = %id, error = %e, "no se pudo guardar el estado del overlay");
            }
        }
    }

    /// Guarda el estado periódicamente y vigila las carpetas vinculadas.
    pub fn spawn(self: &Arc<Self>) {
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(STATE_FLUSH_EVERY);
            loop {
                tick.tick().await;
                me.flush().await;
            }
        });
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(WATCH_EVERY);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                me.watch_once().await;
            }
        });
    }

    /// Una vuelta de vigilancia: las carpetas vinculadas cuya huella cambió se vuelven a leer y se recargan.
    pub async fn watch_once(&self) {
        let linked: Vec<(String, PathBuf, Option<u64>)> = {
            let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
            entries.iter().filter(|e| e.row.source == Source::Linked).map(|e| (e.row.id.clone(), self.root_of(&e.row), e.fingerprint)).collect()
        };
        for (id, root, before) in linked {
            let now = tokio::task::spawn_blocking(move || package::fingerprint(&root)).await.unwrap_or(None);
            if now == before {
                continue;
            }
            tracing::debug!(overlay = %id, "cambió la carpeta vinculada; se recarga");
            if self.with_entry(&id, |_| ()).await.is_ok() {
                self.signal(&id, Signal::Reload);
                self.publish_config(&id).await;
                self.notify_ui();
            }
        }
    }

    fn signal(&self, id: &str, signal: Signal) {
        let _ = self.signals.send((id.to_string(), signal));
    }

    fn notify_ui(&self) {
        self.hub.publish(UI_CHANNEL, json!(null));
    }

    async fn publish_config(&self, id: &str) {
        if let Some(cfg) = self.config.get() {
            if let Err(e) = cfg.publish_one(id).await {
                tracing::warn!(overlay = id, error = %e, "no se pudo publicar la configuración del overlay");
            }
        }
    }
}

impl CustomDefs for CustomOverlayService {
    fn custom_def(&self, id: &str) -> Option<OverlayDef> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        entries.iter().find(|e| e.row.id == id).map(|e| e.manifest.to_def(id, "es"))
    }

    fn custom_ids(&self) -> Vec<String> {
        self.entries.read().unwrap_or_else(PoisonError::into_inner).iter().map(|e| e.row.id.clone()).collect()
    }
}

impl CustomBackend for CustomOverlayService {
    fn resolve(&self, token: &str) -> Option<Resolved> {
        let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
        // Se comparan todos (sin cortar al encontrarlo): el tiempo no dice nada del token.
        let mut found = None;
        for e in entries.iter() {
            if token_matches(token, &e.row.token) && e.status != Status::Missing {
                found = Some(Resolved { id: e.row.id.clone(), root: self.root_of(&e.row), entry: e.manifest.entry.clone(), manifest: Arc::clone(&e.manifest) });
            }
        }
        found
    }

    fn state(&self, id: &str) -> Option<Value> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner).get(id).map(|s| s.value.clone())
    }

    fn set_state(&self, id: &str, state: Value) -> bool {
        let fits = state.is_object() && serde_json::to_string(&state).is_ok_and(|s| s.len() <= MAX_STATE_BYTES);
        let exists = self.entries.read().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.row.id == id);
        if !fits || !exists {
            return false;
        }
        let first = self.states.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), StateSlot { value: state, dirty: true }).is_none();
        if first {
            self.notify_ui();
        }
        true
    }

    fn signals(&self) -> broadcast::Receiver<(String, Signal)> {
        self.signals.subscribe()
    }
}

// ---- Utilidades -----------------------------------------------------------------------------------------

fn new_id() -> String {
    format!("{ID_PREFIX}{}", uuid::Uuid::new_v4().simple())
}

/// `custom-` + 32 dígitos hexadecimales: lo único que se usa como nombre de carpeta en el almacén.
fn is_valid_id(id: &str) -> bool {
    id.strip_prefix(ID_PREFIX).is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn unknown(id: &str) -> AppError {
    AppError::Invalid(format!("overlay personalizado desconocido: «{id}»"))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::Invalid(format!("tarea interrumpida: {e}")))?
}

/// Carpeta existente, con su ruta real.
async fn canonical_dir(dir: PathBuf) -> Result<PathBuf> {
    let real = tokio::fs::canonicalize(&dir).await.map_err(|_| AppError::coded("customOverlay.noFolder", "no se encuentra la carpeta"))?;
    if !tokio::fs::metadata(&real).await.is_ok_and(|m| m.is_dir()) {
        return Err(AppError::coded("customOverlay.noFolder", "no se encuentra la carpeta"));
    }
    Ok(strip_verbatim(real))
}

/// En Windows, `canonicalize` devuelve rutas `\\?\C:\…`: se guardan y muestran en su forma normal.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

/// `parent/name`, o `parent/name-2`, `-3`… si ya existe.
fn free_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    (1..100)
        .map(|n| if n == 1 { parent.join(name) } else { parent.join(format!("{name}-{n}")) })
        .find(|p| !p.exists())
        .ok_or_else(|| AppError::Invalid("no hay un nombre de carpeta libre".into()))
}

fn list_templates(dir: &Path) -> Vec<TemplateInfo> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<TemplateInfo> = rd
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            let valid = !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !valid {
                return None;
            }
            match package::load_dir(&e.path()) {
                Ok(m) => Some(TemplateInfo { id, name: m.name, description: m.description }),
                Err(err) => {
                    tracing::warn!(template = %id, error = %err, "plantilla de overlay no válida");
                    None
                }
            }
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[cfg(test)]
mod tests;
