//! Servicio de overlays personalizados: catálogo (base de datos + memoria), importar, vincular, plantillas,
//! exportar, estado propio de cada overlay y vigilancia de las carpetas vinculadas (modo desarrollo).
//!
//! Las carpetas vinculadas se vigilan por sondeo ([`WATCH_EVERY`]): una huella de rutas, tamaños y fechas que se
//! salta lo de `.hbignore` (y `node_modules`). Es robusto con OneDrive, unidades de red y editores que guardan
//! reescribiendo el archivo, y no depende del sistema operativo.
//!
//! El estado propio de cada overlay se carga al pedirlo por primera vez (no todo al arrancar) y se guarda cuando
//! cambia ([`STATE_FLUSH_EVERY`]). Los archivos grandes de un overlay van a su carpeta de datos, no a la memoria.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use super::manifest::{Manifest, SettingKind, Size};
use super::package::{self, Inspected, Progress};
use super::{is_valid_id, new_id, CustomOverlayRow, Source, DATA_DIR};
use crate::actions::clock::Clock;
use crate::db::Db;
use crate::error::{AppError, Result};
use crate::events::EventType;
use crate::overlay::OverlayHub;
use crate::overlay_config::schema::{file_extensions, is_asset_name, OverlayDef};
use crate::overlay_config::{CustomDefs, OverlayConfigService};
use crate::server::custom::{token_matches, CustomBackend, Resolved, Signal, ASSETS_DIR, FILES_DIR, MAX_STATE_BYTES};

/// Canal del hub con el aviso «cambió la lista de overlays personalizados» (para la interfaz; ningún overlay lo
/// recibe: no está entre los canales públicos).
pub const UI_CHANNEL: &str = "custom-overlays";
/// Cada cuánto se guarda en disco el estado que cambió.
pub const STATE_FLUSH_EVERY: Duration = Duration::from_secs(2);
/// Cada cuánto se miran las carpetas vinculadas.
pub const WATCH_EVERY: Duration = Duration::from_secs(1);
/// Una carpeta vinculada se vuelve a mirar tras esperar este múltiplo de lo que tardó la última vez.
const WATCH_COST_FACTOR: u32 = 10;
/// Un archivo de ajustes sin usar no se borra hasta pasado este tiempo (puede estar elegido y aún sin guardar).
pub const ASSET_GRACE: Duration = Duration::from_secs(24 * 60 * 60);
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
    /// Datos de cada overlay (`custom-overlays-data/<id>/`), al lado de `store_dir`.
    data_root: PathBuf,
    /// Plantillas incluidas con la app (si se encontraron los recursos).
    templates_dir: Option<PathBuf>,
    clock: Arc<dyn Clock>,
    entries: RwLock<Vec<Entry>>,
    /// Estados ya cargados (o cambiados) en memoria.
    states: Mutex<HashMap<String, StateSlot>>,
    /// Overlays con un estado guardado en la base de datos (cargado o no).
    stored: Mutex<HashSet<String>>,
    /// Sube con cada «Reiniciar estado» o borrado: una carga bajo demanda que empezó antes no debe resucitar el
    /// estado viejo.
    state_epoch: std::sync::atomic::AtomicU64,
    /// Cuándo toca volver a mirar cada carpeta vinculada (las enormes se miran menos a menudo).
    watch_next: Mutex<HashMap<String, std::time::Instant>>,
    /// Cuándo se reinició (o borró) por última vez el estado de cada overlay.
    last_reset: Mutex<HashMap<String, std::time::Instant>>,
    /// Copias largas en curso (importar, exportar, plantillas, archivos de ajustes): progreso y cancelar.
    jobs: Mutex<Vec<Arc<Progress>>>,
    signals: broadcast::Sender<(String, Signal)>,
    config: OnceLock<OverlayConfigService>,
}

impl CustomOverlayService {
    pub fn new(db: Db, hub: OverlayHub, store_dir: PathBuf, templates_dir: Option<PathBuf>, clock: Arc<dyn Clock>) -> Arc<Self> {
        let (signals, _) = broadcast::channel(64);
        let data_root = store_dir.parent().map_or_else(|| PathBuf::from(DATA_DIR), |p| p.join(DATA_DIR));
        Arc::new(Self {
            db,
            hub,
            store_dir,
            data_root,
            templates_dir,
            clock,
            entries: RwLock::default(),
            states: Mutex::default(),
            stored: Mutex::default(),
            state_epoch: std::sync::atomic::AtomicU64::new(0),
            watch_next: Mutex::default(),
            last_reset: Mutex::default(),
            jobs: Mutex::default(),
            signals,
            config: OnceLock::new(),
        })
    }

    /// Carpeta de datos de un overlay (solo para ids bien formados: nunca una ruta).
    pub fn data_dir_of(&self, id: &str) -> Option<PathBuf> {
        is_valid_id(id).then(|| self.data_root.join(id))
    }

    /// ¿Guardó la página algún archivo con `HB.files`?
    fn has_files(&self, id: &str) -> bool {
        self.data_dir_of(id).and_then(|d| std::fs::read_dir(d.join(FILES_DIR)).ok()).is_some_and(|mut rd| rd.next().is_some())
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
        // Solo qué overlays tienen estado: cada estado se lee cuando una página lo pide.
        let stored: HashSet<String> = self.db.list_custom_overlay_state_ids().await?.into_iter().collect();
        for row in rows {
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
        self.states.lock().unwrap_or_else(PoisonError::into_inner).clear();
        *self.stored.lock().unwrap_or_else(PoisonError::into_inner) = stored;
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
            has_state: self.states.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&e.row.id)
                || self.stored.lock().unwrap_or_else(PoisonError::into_inner).contains(&e.row.id)
                || self.has_files(&e.row.id),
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

    // ---- Copias largas: progreso y cancelar ------------------------------------------------------------

    /// Ejecuta `f` en un hilo aparte como un trabajo con progreso que se puede cancelar ([`Self::cancel_jobs`]).
    async fn tracked<T: Send + 'static>(&self, f: impl FnOnce(&Progress) -> Result<T> + Send + 'static) -> Result<T> {
        let progress = Arc::new(Progress::new());
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner).push(Arc::clone(&progress));
        let p = Arc::clone(&progress);
        let result = blocking(move || f(&p)).await;
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner).retain(|j| !Arc::ptr_eq(j, &progress));
        result
    }

    /// Progreso de las copias en curso, `(hecho, total)` en bytes; `None` si no hay ninguna.
    pub fn job_progress(&self) -> Option<(u64, u64)> {
        let jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        (!jobs.is_empty()).then(|| jobs.iter().map(|j| j.get()).fold((0, 0), |(d, t), (jd, jt)| (d + jd, t + jt)))
    }

    /// Cancela las copias en curso: se detienen en el siguiente trozo y no dejan nada a medias.
    pub fn cancel_jobs(&self) {
        for j in self.jobs.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            j.cancel();
        }
    }

    /// Importa un `.html` o `.hbo`: se copia a la carpeta de datos de HiveBuzz.
    pub async fn import(&self, path: PathBuf) -> Result<CustomOverlayInfo> {
        let id = new_id();
        let dest = self.store_dir.join(&id);
        let inspected = self
            .tracked({
                let dest = dest.clone();
                move |p| package::install(&path, &dest, p)
            })
            .await?;
        self.add(id, Source::Imported, None, inspected.manifest, dest).await
    }

    /// Vincula una carpeta del usuario (modo desarrollo: se recarga al guardar). Solo se lee su manifiesto y su
    /// página: la carpeta puede tener de todo (borradores, `node_modules`…); lo que no sea del overlay solo importa
    /// al exportarlo, y entonces se excluye con `.hbignore`.
    pub async fn link(&self, dir: PathBuf) -> Result<CustomOverlayInfo> {
        let dir = canonical_dir(dir).await?;
        let shown = dir.to_string_lossy().into_owned();
        let already = self.entries.read().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.row.path.as_deref() == Some(shown.as_str()));
        if already {
            return Err(AppError::coded("customOverlay.alreadyLinked", "esa carpeta ya está vinculada"));
        }
        let manifest = blocking({
            let dir = dir.clone();
            move || package::load_dir(&dir)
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
        self.forget_state(id);
        if source == Source::Imported && is_valid_id(id) {
            if let Err(e) = tokio::fs::remove_dir_all(self.store_dir.join(id)).await {
                tracing::warn!(overlay = id, error = %e, "no se pudieron borrar los archivos del overlay");
            }
        }
        // Sus datos (archivos de la página y de sus ajustes) son de HiveBuzz, también en uno vinculado.
        if let Some(data) = self.data_dir_of(id) {
            if let Err(e) = tokio::fs::remove_dir_all(&data).await {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(overlay = id, error = %e, "no se pudieron borrar los datos del overlay");
                }
            }
        }
        if let Some(cfg) = self.config.get() {
            cfg.forget(id);
        }
        self.signal(id, Signal::Reload);
        self.notify_ui();
        Ok(())
    }

    /// Borra el estado propio del overlay (y los archivos que guardó con `HB.files`) y se lo dice a las páginas
    /// abiertas. Los archivos de sus ajustes no: son configuración.
    pub async fn reset_state(&self, id: &str) -> Result<()> {
        self.get(id)?;
        self.forget_state(id);
        let db = self.db.set_custom_overlay_state(id, None).await;
        let files = match self.data_dir_of(id).map(|d| d.join(FILES_DIR)) {
            Some(files) => match tokio::fs::remove_dir_all(&files).await {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(AppError::from(e)),
                _ => Ok(()),
            },
            None => Ok(()),
        };
        // Lo que se haya podido borrar ya no está: las páginas lo tienen que saber aunque algo fallara (si no, la
        // próxima vez que guarden devolverían el estado viejo).
        self.signal(id, Signal::Reset);
        self.notify_ui();
        db?;
        files
    }

    /// Quita el estado de la memoria y anula las cargas bajo demanda en curso.
    fn forget_state(&self, id: &str) {
        self.state_epoch.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.last_reset.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), std::time::Instant::now());
        self.states.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        self.stored.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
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
        self.tracked(move |p| package::export_dir(&root, &dest, p)).await
    }

    // ---- Archivos de los ajustes (`file`) --------------------------------------------------------------

    /// Copia el archivo que eligió el usuario para el ajuste `key` a los datos del overlay y devuelve su nombre
    /// interno (el valor que se guarda en la configuración). Los archivos de ajustes que ya no usa nadie se borran.
    pub async fn add_asset(&self, id: &str, key: &str, src: PathBuf) -> Result<String> {
        let manifest = {
            let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(&entries.iter().find(|e| e.row.id == id).ok_or_else(|| unknown(id))?.manifest)
        };
        let accept = manifest
            .settings
            .iter()
            .find_map(|s| match &s.kind {
                SettingKind::File { accept } if s.key == key => Some(accept.clone()),
                _ => None,
            })
            .ok_or_else(|| AppError::Invalid(format!("el overlay no tiene un ajuste de archivo «{key}»")))?;
        let exts = file_extensions(&accept).unwrap_or(&[]);
        let ext = src.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        if !exts.contains(&ext.as_str()) {
            return Err(AppError::coded("file.badFormat", format!("formato no admitido (usa {})", exts.join(", "))).with("formats", exts.join(", ")));
        }
        let dir = self.data_dir_of(id).ok_or_else(|| unknown(id))?.join(ASSETS_DIR);
        let name = format!("{}.{ext}", uuid::Uuid::new_v4().simple());
        let dest = dir.join(&name);
        self.tracked(move |p| {
            std::fs::create_dir_all(&dir)?;
            let size = std::fs::metadata(&src)?.len();
            crate::disk::ensure_room(&dir, size)?;
            let tmp = dir.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
            let copied = (|| -> Result<()> {
                let budget = crate::disk::budget(&dir).unwrap_or(u64::MAX);
                package::copy_tracked(&mut std::fs::File::open(&src)?, &mut std::fs::File::create(&tmp)?, budget, p)?;
                std::fs::rename(&tmp, &dest)?;
                Ok(())
            })();
            if copied.is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
            copied
        })
        .await?;
        self.gc_assets(id, Some(&name)).await;
        self.notify_ui();
        Ok(name)
    }

    /// Borra los archivos de ajustes que ya nadie usa: ni la configuración guardada del overlay ni ningún perfil, y
    /// que no sean recientes ([`ASSET_GRACE`]: uno recién elegido puede estar aún sin guardar, esperando al retardo de
    /// la interfaz o a otro cambio). `keep` se conserva siempre.
    pub async fn gc_assets(&self, id: &str, keep: Option<&str>) {
        self.gc_assets_older_than(id, keep, ASSET_GRACE).await;
    }

    pub(crate) async fn gc_assets_older_than(&self, id: &str, keep: Option<&str>, grace: Duration) {
        let Some(dir) = self.data_dir_of(id).map(|d| d.join(ASSETS_DIR)) else { return };
        let Some(cfg) = self.config.get() else { return };
        let manifest = {
            let entries = self.entries.read().unwrap_or_else(PoisonError::into_inner);
            match entries.iter().find(|e| e.row.id == id) {
                Some(e) => Arc::clone(&e.manifest),
                None => return,
            }
        };
        // Si no se puede leer la configuración o los perfiles, no se borra nada (mejor un archivo de más que uno de
        // menos).
        let Ok(values) = cfg.get(id).await else { return };
        let Ok(profiles) = self.db.list_profiles().await else { return };
        let used: HashSet<String> = manifest.file_keys().filter_map(|k| values.get(k).and_then(Value::as_str)).map(str::to_string).chain(keep.map(str::to_string)).collect();
        let Ok(mut rd) = tokio::fs::read_dir(&dir).await else { return };
        while let Ok(Some(e)) = rd.next_entry().await {
            let name = e.file_name().to_string_lossy().into_owned();
            // Solo nombres generados por HiveBuzz (los temporales de una copia en curso empiezan por punto).
            if used.contains(&name) || !is_asset_name(&name, file_extensions("any").unwrap_or(&[])) {
                continue;
            }
            // El nombre lleva 32 cifras aleatorias: si aparece en un perfil, es este archivo.
            if profiles.iter().any(|p| p.json.contains(&name)) {
                continue;
            }
            let age = e.metadata().await.ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a >= grace) {
                let _ = tokio::fs::remove_file(e.path()).await;
            }
        }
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
                let inspected = self
                    .tracked({
                        let dest = dest.clone();
                        move |p| package::copy_dir(&src, &dest, p)
                    })
                    .await?;
                self.add(id, Source::Imported, None, inspected.manifest, dest).await
            }
            Some(parent) => {
                let parent = canonical_dir(parent).await?;
                let name = template.to_string();
                let dest = self.tracked(move |p| {
                    let dest = free_folder(&parent, &name)?;
                    package::copy_dir(&src, &dest, p)?;
                    std::fs::write(dest.join("hivebuzz.d.ts"), SDK_TYPES)?;
                    std::fs::write(dest.join("LEEME.md"), SDK_README)?;
                    Ok(dest)
                })
                .await?;
                self.link(dest).await
            }
        }
    }

    /// Crea un overlay a partir de una copia de un overlay integrado ([`super::eject`]). Sin carpeta, se importa;
    /// con carpeta, se escribe allí (con los tipos del SDK y la guía) y se vincula para editarla.
    pub async fn create_from_ejected(&self, ejected: super::eject::Ejected, parent: Option<PathBuf>) -> Result<CustomOverlayInfo> {
        let write = |dest: &Path, files: &[(&str, Vec<u8>)]| -> Result<()> {
            std::fs::create_dir_all(dest)?;
            for (name, bytes) in files {
                std::fs::write(dest.join(name), bytes)?;
            }
            Ok(())
        };
        match parent {
            None => {
                let id = new_id();
                let dest = self.store_dir.join(&id);
                let manifest = blocking({
                    let dest = dest.clone();
                    move || {
                        write(&dest, &ejected.files)?;
                        package::load_dir(&dest)
                    }
                })
                .await;
                let manifest = match manifest {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = tokio::fs::remove_dir_all(&dest).await;
                        return Err(e);
                    }
                };
                self.add(id, Source::Imported, None, manifest, dest).await
            }
            Some(parent) => {
                let parent = canonical_dir(parent).await?;
                let dest = blocking(move || {
                    let dest = free_folder(&parent, &ejected.folder)?;
                    write(&dest, &ejected.files)?;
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
            match self.db.set_custom_overlay_state(&id, Some(&json)).await {
                Ok(_) => {
                    self.stored.lock().unwrap_or_else(PoisonError::into_inner).insert(id);
                }
                Err(e) => {
                    tracing::warn!(overlay = %id, error = %e, "no se pudo guardar el estado del overlay");
                    // Se reintenta en la siguiente vuelta (si nadie lo cambió entretanto, sigue siendo lo último).
                    if let Some(s) = self.states.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&id) {
                        s.dirty = true;
                    }
                }
            }
        }
    }

    /// Guarda el estado periódicamente, vigila las carpetas vinculadas y limpia los archivos de ajustes huérfanos.
    pub fn spawn(self: &Arc<Self>) {
        let me = Arc::clone(self);
        tokio::spawn(async move {
            let ids: Vec<String> = me.entries.read().unwrap_or_else(PoisonError::into_inner).iter().map(|e| e.row.id.clone()).collect();
            for id in ids {
                me.gc_assets(&id, None).await;
            }
        });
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
            let due = self.watch_next.lock().unwrap_or_else(PoisonError::into_inner).get(&id).is_none_or(|t| std::time::Instant::now() >= *t);
            if !due {
                continue;
            }
            let started = std::time::Instant::now();
            let now = tokio::task::spawn_blocking(move || package::fingerprint(&root)).await.unwrap_or(None);
            // Sin tope de archivos: en una carpeta enorme cada vuelta cuesta más, así que se espacian para no pasar
            // de ~10 % del tiempo mirando (una normal se sigue mirando cada segundo).
            let pause = started.elapsed().saturating_mul(WATCH_COST_FACTOR);
            if pause > WATCH_EVERY {
                self.watch_next.lock().unwrap_or_else(PoisonError::into_inner).insert(id.clone(), std::time::Instant::now() + pause);
            } else {
                self.watch_next.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
            }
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

#[async_trait]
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

    async fn state(&self, id: &str) -> Option<Value> {
        if let Some(s) = self.states.lock().unwrap_or_else(PoisonError::into_inner).get(id) {
            return Some(s.value.clone());
        }
        let epoch = self.state_epoch.load(std::sync::atomic::Ordering::SeqCst);
        if !self.stored.lock().unwrap_or_else(PoisonError::into_inner).contains(id) {
            return None;
        }
        // Primera vez que se pide: se lee de la base de datos y se queda en memoria.
        let json = match self.db.get_custom_overlay_state(id).await {
            Ok(Some(json)) => json,
            Ok(None) => return None,
            Err(e) => {
                tracing::warn!(overlay = id, error = %e, "no se pudo leer el estado del overlay");
                return None;
            }
        };
        let value = tokio::task::spawn_blocking(move || serde_json::from_str::<Value>(&json)).await.ok()?;
        match value {
            Ok(v @ Value::Object(_)) => {
                let mut states = self.states.lock().unwrap_or_else(PoisonError::into_inner);
                // Se reinició o se borró mientras se leía: lo leído ya no vale.
                if self.state_epoch.load(std::sync::atomic::Ordering::SeqCst) != epoch {
                    return states.get(id).map(|s| s.value.clone());
                }
                // Si la página guardó algo mientras se leía, manda lo nuevo.
                Some(states.entry(id.to_string()).or_insert(StateSlot { value: v, dirty: false }).value.clone())
            }
            _ => {
                tracing::warn!(overlay = id, "estado de overlay ilegible; se ignora");
                None
            }
        }
    }

    fn set_state(&self, id: &str, state: Value) -> bool {
        let Some(size) = state.is_object().then(|| serde_json::to_string(&state).map_or(usize::MAX, |s| s.len())) else { return false };
        let exists = self.entries.read().unwrap_or_else(PoisonError::into_inner).iter().any(|e| e.row.id == id);
        // Guarda técnica de memoria y, sobre todo, el disco: el estado se acaba escribiendo en la base de datos.
        if !exists || size > MAX_STATE_BYTES || crate::disk::ensure_room(&self.store_dir, size as u64).is_err() {
            return false;
        }
        let first = self.states.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), StateSlot { value: state, dirty: true }).is_none();
        if first && !self.stored.lock().unwrap_or_else(PoisonError::into_inner).contains(id) {
            self.notify_ui();
        }
        true
    }

    fn set_state_since(&self, id: &str, state: Value, since: std::time::Instant) -> bool {
        let reset_after = self.last_reset.lock().unwrap_or_else(PoisonError::into_inner).get(id).is_some_and(|t| *t >= since);
        !reset_after && self.set_state(id, state)
    }

    fn signals(&self) -> broadcast::Receiver<(String, Signal)> {
        self.signals.subscribe()
    }

    fn data_dir(&self, id: &str) -> PathBuf {
        // Los ids que llegan aquí salen de `resolve`: siempre bien formados.
        self.data_dir_of(id).unwrap_or_else(|| self.data_root.join("_"))
    }

    fn files_changed(&self, _id: &str) {
        self.notify_ui();
    }
}

// ---- Utilidades -----------------------------------------------------------------------------------------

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
