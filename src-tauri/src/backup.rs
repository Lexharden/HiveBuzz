//! Exportar e importar la configuración completa en un único archivo `.zip` (con sus sonidos, fuentes e
//! imágenes, y los overlays personalizados importados). Nunca incluye secretos (llavero) ni datos de la comunidad
//! (espectadores, puntos, donaciones, log de eventos). Los overlays vinculados a una carpeta son de este equipo:
//! no viajan.
//!
//! Importar es un proceso en dos tiempos para no pelearse con el estado en memoria de metas, timers
//! y demás (que se vuelca a SQLite al cerrar): el archivo se **valida y se deja pendiente**; al
//! siguiente arranque, antes de que ningún servicio cargue nada, se aplica de una vez.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::custom_overlays::manifest::{self as custom_manifest, Manifest};
use crate::custom_overlays::{is_valid_id, is_valid_token, package as custom_package, Source, DATA_DIR as CUSTOM_DATA_DIR, ID_PREFIX};
use crate::overlay_config::schema::{file_extensions, is_asset_name};
use crate::server::custom::{is_data_name, ASSETS_DIR, FILES_DIR, MAX_STATE_BYTES};
use crate::db::Db;
use crate::error::{AppError, Result};
use crate::fonts::{self, FontFace, FONT_EXT, MAX_FONT_BYTES};
use crate::gifts::service::sanitize_imported;
use crate::gifts::LearnedGift;
use crate::goals::Goal;
use crate::media::{Media, MediaKind, IMAGE_EXT, VIDEO_EXT};
use crate::overlay_config::schema::{find as find_overlay, OverlayDef};
use crate::profiles::ProfileData;
use crate::rules::model::Rule;
use crate::rules::validate_rule;
use crate::sounds::{Sound, EXTENSIONS as SOUND_EXT};
use crate::timers::service::StoredTimer;

pub const FORMAT: u32 = 1;
const APP: &str = "hivebuzz";
const CONFIG_ENTRY: &str = "hivebuzz-config.json";
const SOUNDS_DIR: &str = "sounds";
const MEDIA_DIR: &str = "media";
const FONTS_DIR: &str = "fonts";
/// Overlays personalizados importados: en el paquete y en la carpeta de datos (`custom-overlays/<id>/…`).
pub const CUSTOM_DIR: &str = "custom-overlays";
/// Su estado y sus datos (`custom-overlays-data/<id>/state.json`, `…/files/…`, `…/assets/…`), en el paquete y en la
/// carpeta de datos. El estado va aparte de `hivebuzz-config.json`: puede ser grande.
const STATE_FILE: &str = "state.json";
/// Tope de archivos de fuente en un paquete (60 familias × negrita/normal con holgura).
const MAX_FONT_FACES: usize = 240;
/// Tope de regalos hechos a mano en un paquete.
const MAX_GIFTS: usize = 2_000;

pub const PENDING_FILE: &str = "pending-import.zip";
/// Guarda técnica de memoria: `hivebuzz-config.json` se lee entero (el estado y los archivos de los overlays
/// personalizados van en entradas propias, así que esto solo son ajustes, reglas y manifiestos).
const MAX_CONFIG_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SOUND_BYTES: u64 = 25 * 1024 * 1024;
const MAX_MEDIA_BYTES: u64 = 60 * 1024 * 1024;
const MAX_SETTING_BYTES: usize = 256 * 1024;

/// Ajustes que viajan en el archivo. Todo lo demás (puerto, último usuario…) es de esta instalación.
pub const SETTINGS_KEYS: [&str; 6] = ["points_config", "wheel_config", "tts_config", "obs_config", "app_prefs", "alert_screens"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileBundle {
    pub id: String,
    pub name: String,
    pub updated_ms: i64,
    pub data: ProfileData,
}

/// Un overlay personalizado importado (sus archivos van en `custom-overlays/<id>/`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomOverlayBundle {
    pub id: String,
    /// Se conserva para que las URLs pegadas en OBS sigan valiendo al restaurar en este equipo.
    pub token: String,
    pub manifest: Value,
    pub created_ms: i64,
    /// Su estado propio (p. ej. los donadores del árbol). Los paquetes anteriores lo traían aquí; los de ahora, en
    /// `custom-overlays-data/<id>/state.json` (ver `state_file`). Al importar, se lee aquí desde donde venga.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Value>,
    /// El estado va en su propia entrada del paquete.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub state_file: bool,
    /// Rutas relativas de sus archivos.
    pub files: Vec<String>,
    /// Sus datos: `files/<nombre>` (lo que guardó con `HB.files`) y `assets/<nombre>` (archivos de sus ajustes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_files: Vec<String>,
}

/// `files/<nombre>` o `assets/<nombre interno>`: lo único que puede haber en los datos de un overlay.
fn valid_data_file(rel: &str) -> bool {
    match rel.split_once('/') {
        Some((FILES_DIR, name)) => is_data_name(name),
        Some((ASSETS_DIR, name)) => is_asset_name(name, file_extensions("any").unwrap_or(&[])),
        _ => false,
    }
}

/// Contenido de `hivebuzz-config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub format: u32,
    pub app: String,
    pub version: String,
    pub exported_ms: i64,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub goals: Vec<Goal>,
    #[serde(default)]
    pub timers: Vec<StoredTimer>,
    #[serde(default)]
    pub overlays: Map<String, Value>,
    #[serde(default)]
    pub sounds: Vec<Sound>,
    #[serde(default)]
    pub media: Vec<Media>,
    /// Fuentes de la biblioteca de fuentes (los archivos van en `fonts/`). Los paquetes anteriores no las traen.
    #[serde(default)]
    pub fonts: Vec<FontFace>,
    #[serde(default)]
    pub profiles: Vec<ProfileBundle>,
    /// Regalos dados de alta o corregidos a mano en el catálogo (lo aprendido en directo no viaja).
    #[serde(default)]
    pub gifts: Vec<LearnedGift>,
    /// Overlays personalizados importados. Los paquetes anteriores no los traen.
    #[serde(default)]
    pub custom_overlays: Vec<CustomOverlayBundle>,
}

/// Lo que contiene (o contenía) un archivo, para mostrarlo al usuario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub rules: usize,
    pub goals: usize,
    pub timers: usize,
    pub overlays: usize,
    pub sounds: usize,
    pub media: usize,
    pub fonts: usize,
    pub profiles: usize,
    pub gifts: usize,
    pub custom_overlays: usize,
    /// Cosas del archivo que se descartaron y por qué.
    pub skipped: Vec<String>,
    /// Acciones que tocan la red, el teclado u OBS, con su número (`["webhook × 3"]`): quien importa
    /// debe verlas antes de aplicar un archivo ajeno.
    pub risky: Vec<String>,
}

/// Tipos de acción que salen del programa (red local o remota, teclado, OBS).
const RISKY_ACTIONS: [&str; 5] = ["webhook", "tcpSend", "wsSend", "pressKeys", "obs"];

/// Cuenta las acciones de riesgo de las reglas (también las de los perfiles guardados).
fn risky_actions(b: &Bundle) -> Vec<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let rules = b.rules.iter().chain(b.profiles.iter().flat_map(|p| p.data.rules.iter()));
    for step in rules.flat_map(|r| r.plan.steps.iter()) {
        if let Some(k) = RISKY_ACTIONS.iter().find(|k| **k == step.action.kind) {
            *counts.entry(k).or_default() += 1;
        }
    }
    counts.into_iter().map(|(k, n)| format!("{k} × {n}")).collect()
}

impl Summary {
    fn of(b: &Bundle, skipped: Vec<String>) -> Self {
        Self {
            rules: b.rules.len(),
            goals: b.goals.len(),
            timers: b.timers.len(),
            overlays: b.overlays.len(),
            sounds: b.sounds.len(),
            media: b.media.len(),
            fonts: b.fonts.len(),
            profiles: b.profiles.len(),
            gifts: b.gifts.len(),
            custom_overlays: b.custom_overlays.len(),
            skipped,
            risky: risky_actions(b),
        }
    }
}

fn bad(msg: impl std::fmt::Display) -> AppError {
    AppError::Invalid(format!("archivo de configuración: {msg}"))
}

/// Nombre de archivo simple: nada de rutas, `..` ni caracteres raros.
fn safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

fn ext_of(name: &str) -> String {
    Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn short_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

// ---------------------------------------------------------------- exportar

pub async fn export(db: &Db, data_dir: &Path, dest: &Path, version: &str, now_ms: i64) -> Result<Summary> {
    let (sounds_dir, media_dir, fonts_dir) = (data_dir.join(SOUNDS_DIR), data_dir.join(MEDIA_DIR), data_dir.join(FONTS_DIR));
    let mut settings = BTreeMap::new();
    for key in SETTINGS_KEYS {
        if let Some(v) = db.get_setting(key).await? {
            if let Some(v) = portable_setting(key, &v) {
                settings.insert(key.to_string(), v);
            }
        }
    }
    let mut skipped = Vec::new();
    let custom_dir = data_dir.join(CUSTOM_DIR);
    let custom_data_dir = data_dir.join(CUSTOM_DATA_DIR);
    let (custom_overlays, custom_states) = export_custom_overlays(db, &custom_dir, &custom_data_dir, &mut skipped).await?;
    let mut overlays = Map::new();
    for (id, json) in db.list_overlay_configs().await? {
        // Solo la configuración de los personalizados que viajan.
        if id.starts_with(ID_PREFIX) && !custom_overlays.iter().any(|c| c.id == id) {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&json) {
            overlays.insert(id, v);
        }
    }
    // Solo viajan las entradas cuyo archivo existe: un paquete no debe nacer con huecos.
    let sounds: Vec<Sound> = db
        .list_sounds()
        .await?
        .into_iter()
        .filter(|s| {
            let ok = sounds_dir.join(&s.file).is_file();
            if !ok {
                skipped.push(format!("sonido «{}»: falta el archivo", s.name));
            }
            ok
        })
        .collect();
    let media: Vec<Media> = db
        .list_media()
        .await?
        .into_iter()
        .filter(|m| {
            let ok = media_dir.join(&m.file).is_file();
            if !ok {
                skipped.push(format!("medio «{}»: falta el archivo", m.name));
            }
            ok
        })
        .collect();
    // Solo viajan las fuentes cuyo archivo existe y cabe en el límite; `read_index` ya descarta las que no.
    let fonts: Vec<FontFace> = fonts::read_index(&fonts_dir)
        .into_iter()
        .filter(|f| {
            let ok = std::fs::metadata(fonts_dir.join(&f.file)).is_ok_and(|m| m.len() <= MAX_FONT_BYTES);
            if !ok {
                skipped.push(format!("fuente «{}»: archivo no válido", f.family));
            }
            ok
        })
        .collect();
    let profiles = db
        .list_profiles()
        .await?
        .into_iter()
        .filter_map(|p| serde_json::from_str::<ProfileData>(&p.json).ok().map(|data| ProfileBundle { id: p.id, name: p.name, updated_ms: p.updated_ms, data }))
        .collect();
    let bundle = Bundle {
        format: FORMAT,
        app: APP.into(),
        version: version.into(),
        exported_ms: now_ms,
        settings,
        rules: db.list_rules().await?,
        goals: db.list_goals().await?,
        timers: db.list_timers().await?,
        overlays,
        sounds,
        media,
        fonts,
        profiles,
        gifts: db.list_learned_gifts().await?.into_iter().filter(|g| g.manual).collect(),
        custom_overlays,
    };
    let summary = Summary::of(&bundle, skipped);
    let dest = dest.to_path_buf();
    let dirs = LibraryDirs { sounds: sounds_dir, media: media_dir, fonts: fonts_dir, custom: custom_dir, custom_data: custom_data_dir };
    tokio::task::spawn_blocking(move || write_zip(bundle, &custom_states, &dirs, &dest))
        .await
        .map_err(|e| bad(format!("la exportación falló: {e}")))??;
    Ok(summary)
}

/// Carpetas de las bibliotecas que viajan en el paquete.
struct LibraryDirs {
    sounds: PathBuf,
    media: PathBuf,
    fonts: PathBuf,
    custom: PathBuf,
    custom_data: PathBuf,
}

/// Archivos de datos de un overlay (`files/…` y `assets/…`), los que son válidos.
fn list_data_files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for sub in [FILES_DIR, ASSETS_DIR] {
        let Ok(rd) = std::fs::read_dir(dir.join(sub)) else { continue };
        for e in rd.filter_map(std::result::Result::ok) {
            let rel = format!("{sub}/{}", e.file_name().to_string_lossy());
            if e.file_type().is_ok_and(|t| t.is_file()) && valid_data_file(&rel) {
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

/// Los overlays personalizados importados, con la lista de sus archivos y de sus datos, y sus estados (cada uno irá
/// en su propia entrada). Los vinculados se anotan como no incluidos.
async fn export_custom_overlays(db: &Db, custom_dir: &Path, data_dir: &Path, skipped: &mut Vec<String>) -> Result<(Vec<CustomOverlayBundle>, Vec<(String, String)>)> {
    let mut out = Vec::new();
    let mut states = Vec::new();
    for row in db.list_custom_overlays().await? {
        let manifest: Value = serde_json::from_str(&row.manifest).unwrap_or(Value::Null);
        let name = manifest.get("name").and_then(Value::as_str).unwrap_or(&row.id).to_string();
        if row.source == Source::Linked {
            skipped.push(format!("overlay personalizado «{name}»: es una carpeta vinculada de este equipo, no se incluye"));
            continue;
        }
        let dir = custom_dir.join(&row.id);
        let files = tokio::task::spawn_blocking(move || custom_package::collect_dir(&dir)).await.map_err(bad)?;
        let files = match files {
            Ok(f) if !f.is_empty() && is_valid_id(&row.id) && manifest.is_object() => f,
            _ => {
                skipped.push(format!("overlay personalizado «{name}»: faltan sus archivos o no son válidos"));
                continue;
            }
        };
        // El estado se lee sin interpretarlo: solo se comprueba que es un objeto (si no, no viaja).
        let state = db.get_custom_overlay_state(&row.id).await?.filter(|s| serde_json::from_str::<Value>(s).is_ok_and(|v| v.is_object()));
        let data_files = {
            let dir = data_dir.join(&row.id);
            tokio::task::spawn_blocking(move || list_data_files(&dir)).await.map_err(bad)?
        };
        let state_file = state.is_some();
        if let Some(s) = state {
            states.push((row.id.clone(), s));
        }
        out.push(CustomOverlayBundle {
            id: row.id,
            token: row.token,
            manifest,
            created_ms: row.created_ms,
            state: None,
            state_file,
            files: files.into_iter().map(|f| f.rel).collect(),
            data_files,
        });
    }
    Ok((out, states))
}

/// Copia un archivo al zip sin cargarlo entero en memoria (ZIP64 si hace falta).
fn zip_copy(zip: &mut zip::ZipWriter<File>, name: &str, src: &Path) -> Result<()> {
    let size = std::fs::metadata(src)?.len();
    zip.start_file(name, custom_package::zip_options(name, size)).map_err(bad)?;
    std::io::copy(&mut File::open(src)?, zip)?;
    Ok(())
}

/// Como [`zip_copy`], pero un archivo que ya no existe no es un error (`false`): los datos de un overlay los puede
/// borrar o sustituir su propia página mientras se exporta.
fn zip_copy_if_present(zip: &mut zip::ZipWriter<File>, name: &str, src: &Path) -> Result<bool> {
    let mut file = match File::open(src) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let size = file.metadata()?.len();
    zip.start_file(name, custom_package::zip_options(name, size)).map_err(bad)?;
    std::io::copy(&mut file, zip)?;
    Ok(true)
}

fn write_zip(mut bundle: Bundle, states: &[(String, String)], dirs: &LibraryDirs, dest: &Path) -> Result<()> {
    // Se escribe a un temporal y se renombra: un fallo a medias no deja un archivo roto con el nombre bueno.
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let result = (|| -> Result<()> {
        let file = File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        // Los datos de los overlays primero: los que desaparecen mientras tanto se quitan de la lista, y la
        // configuración (que la lleva) se escribe al final.
        for c in &mut bundle.custom_overlays {
            let id = c.id.clone();
            let mut kept = Vec::with_capacity(c.data_files.len());
            for rel in std::mem::take(&mut c.data_files) {
                if zip_copy_if_present(&mut zip, &format!("{CUSTOM_DATA_DIR}/{id}/{rel}"), &dirs.custom_data.join(&id).join(&rel))? {
                    kept.push(rel);
                }
            }
            c.data_files = kept;
        }
        for s in &bundle.sounds {
            zip_copy(&mut zip, &format!("{SOUNDS_DIR}/{}", s.file), &dirs.sounds.join(&s.file))?;
        }
        for m in &bundle.media {
            zip_copy(&mut zip, &format!("{MEDIA_DIR}/{}", m.file), &dirs.media.join(&m.file))?;
        }
        for f in &bundle.fonts {
            zip_copy(&mut zip, &format!("{FONTS_DIR}/{}", f.file), &dirs.fonts.join(&f.file))?;
        }
        for c in &bundle.custom_overlays {
            for rel in &c.files {
                zip_copy(&mut zip, &format!("{CUSTOM_DIR}/{}/{rel}", c.id), &dirs.custom.join(&c.id).join(rel))?;
            }
        }
        for (id, state) in states {
            zip.start_file(format!("{CUSTOM_DATA_DIR}/{id}/{STATE_FILE}"), opts).map_err(bad)?;
            zip.write_all(state.as_bytes())?;
        }
        zip.start_file(CONFIG_ENTRY, opts).map_err(bad)?;
        serde_json::to_writer_pretty(&mut zip, &bundle)?;
        zip.finish().map_err(bad)?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            std::fs::rename(&tmp, dest)?;
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- validar

/// Lee y valida un archivo sin tocar nada. Devuelve el paquete ya depurado y lo que se descartó.
pub fn inspect(path: &Path) -> Result<(Bundle, Vec<String>)> {
    let file = File::open(path)?;
    // Sin tope de entradas: los overlays personalizados pueden tener muchos archivos. Cada biblioteca se valida
    // entrada a entrada más abajo y lo que no está en la lista blanca simplemente no se extrae.
    let mut archive = zip::ZipArchive::new(file).map_err(|e| bad(format!("no es un .zip válido ({e})")))?;
    let mut raw = Vec::new();
    {
        let entry = archive.by_name(CONFIG_ENTRY).map_err(|_| bad("no contiene hivebuzz-config.json"))?;
        if entry.size() > MAX_CONFIG_BYTES {
            return Err(bad("la configuración es demasiado grande"));
        }
        entry.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut raw)?;
        if raw.len() as u64 > MAX_CONFIG_BYTES {
            return Err(bad("la configuración es demasiado grande"));
        }
    }
    let mut bundle: Bundle = serde_json::from_slice(&raw).map_err(|e| bad(format!("JSON no válido ({e})")))?;
    if bundle.app != APP {
        return Err(bad("no es un archivo de HiveBuzz"));
    }
    if bundle.format != FORMAT {
        return Err(bad(format!("formato {} no compatible con esta versión (usa {FORMAT})", bundle.format)));
    }
    let mut skipped = Vec::new();
    sanitize(&mut bundle, &mut archive, &mut skipped)?;
    Ok((bundle, skipped))
}

/// Campos de un ajuste que dependen de este equipo y no deben viajar en un archivo:
/// las rutas de Piper (son el programa que se ejecuta para el TTS) y un OBS que no sea local
/// (la contraseña del llavero se usaría contra ese equipo). `None` = descartar el ajuste entero.
fn portable_setting(key: &str, json: &str) -> Option<String> {
    let mut v: Value = serde_json::from_str(json).ok()?;
    match key {
        "tts_config" => {
            if let Some(o) = v.as_object_mut() {
                o.remove("piperPath");
                o.remove("piperVoicesDir");
            }
        }
        "obs_config" => {
            let host = v.get("host").and_then(Value::as_str).unwrap_or("127.0.0.1").trim().to_ascii_lowercase();
            if !matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]") {
                return None;
            }
        }
        _ => return Some(json.to_string()),
    }
    serde_json::to_string(&v).ok()
}

fn sanitize(b: &mut Bundle, archive: &mut zip::ZipArchive<File>, skipped: &mut Vec<String>) -> Result<()> {
    // Ajustes: lista blanca, JSON válido y tamaño razonable.
    b.settings.retain(|k, v| {
        let ok = SETTINGS_KEYS.contains(&k.as_str()) && v.len() <= MAX_SETTING_BYTES && serde_json::from_str::<Value>(v).is_ok();
        if !ok {
            skipped.push(format!("ajuste «{k}» descartado"));
        }
        ok
    });
    // Nada del archivo puede elegir qué programa se ejecuta ni a qué equipo se conecta OBS.
    let keys: Vec<String> = b.settings.keys().cloned().collect();
    for k in keys {
        let portable = b.settings.get(&k).and_then(|v| portable_setting(&k, v));
        match portable {
            Some(v) => {
                b.settings.insert(k, v);
            }
            None => {
                b.settings.remove(&k);
                skipped.push(format!("ajuste «{k}» descartado (apunta fuera de este equipo)"));
            }
        }
    }

    let mut seen = HashSet::new();
    for r in &b.rules {
        validate_rule(r)?;
        if !seen.insert(r.id.clone()) {
            return Err(bad(format!("la regla «{}» está repetida", r.name)));
        }
    }
    for g in &b.goals {
        g.validate()?;
    }
    for t in &b.timers {
        t.config.validate()?;
    }
    check_unique("meta", b.goals.iter().map(|g| g.id.as_str()))?;
    check_unique("timer", b.timers.iter().map(|t| t.config.id.as_str()))?;
    check_unique("perfil", b.profiles.iter().map(|p| p.id.as_str()))?;
    for p in &b.profiles {
        if !short_text(&p.name, 60) {
            return Err(bad("un perfil tiene un nombre no válido"));
        }
        for r in &p.data.rules {
            validate_rule(r)?;
        }
    }

    // Overlays personalizados: id, manifiesto, archivos y datos válidos y presentes, con las mismas reglas que al
    // importar. Sin tope de número ni de tamaño: al extraer manda el espacio libre del disco.
    let mut custom_defs: HashMap<String, OverlayDef> = HashMap::new();
    let mut tokens = HashSet::new();
    let mut customs = Vec::new();
    for mut c in std::mem::take(&mut b.custom_overlays) {
        let label = c.manifest.get("name").and_then(Value::as_str).map_or_else(|| c.id.clone(), str::to_string);
        let checked = if !is_valid_id(&c.id) || custom_defs.contains_key(&c.id) {
            Err("id no válido o repetido".to_string())
        } else if !is_valid_token(&c.token) || !tokens.insert(c.token.clone()) {
            Err("URL no válida o repetida".to_string())
        } else {
            check_custom_overlay(&c, archive)
        };
        match checked {
            Ok(manifest) => {
                // Un estado que no es un objeto se descarta (el overlay sí entra). El de su propia entrada se
                // comprueba al aplicar (se lee entonces, para no tenerlo en memoria dos veces).
                if c.state.as_ref().is_some_and(|s| !s.is_object()) {
                    skipped.push(format!("estado del overlay personalizado «{label}» descartado"));
                    c.state = None;
                }
                if c.state_file && !archive.by_name(&format!("{CUSTOM_DATA_DIR}/{}/{STATE_FILE}", c.id)).is_ok_and(|e| e.is_file()) {
                    skipped.push(format!("estado del overlay personalizado «{label}» descartado: falta en el paquete"));
                    c.state_file = false;
                }
                custom_defs.insert(c.id.clone(), manifest.to_def(&c.id, "es"));
                customs.push(c);
            }
            Err(why) => skipped.push(format!("overlay personalizado «{label}» descartado: {why}")),
        }
    }
    b.custom_overlays = customs;

    // Overlays: solo los que existen (integrados o personalizados del paquete), con valores válidos.
    let mut overlays = Map::new();
    for (id, cfg) in std::mem::take(&mut b.overlays) {
        match (find_overlay(&id).or_else(|| custom_defs.get(&id).cloned()), cfg) {
            (Some(def), Value::Object(m)) => match def.sanitize_stored(&m) {
                Ok(valid) if !valid.is_empty() => {
                    overlays.insert(id, Value::Object(valid));
                }
                Ok(_) => {}
                Err(e) => skipped.push(format!("overlay «{id}» descartado: {e}")),
            },
            _ => skipped.push(format!("overlay «{id}» descartado: desconocido o mal formado")),
        }
    }
    b.overlays = overlays;

    // Bibliotecas: nombres de archivo seguros, extensiones permitidas, tamaños acotados y el archivo dentro del zip.
    let mut ids = HashSet::new();
    b.sounds.retain(|s| {
        let why = if !short_text(&s.id, 64) || !ids.insert(s.id.clone()) {
            Some("id no válido o repetido")
        } else if !short_text(&s.name, 80) || s.volume > 100 {
            Some("datos no válidos")
        } else if !safe_file_name(&s.file) || !SOUND_EXT.contains(&ext_of(&s.file).as_str()) {
            Some("nombre de archivo no permitido")
        } else {
            check_entry(archive, &format!("{SOUNDS_DIR}/{}", s.file), MAX_SOUND_BYTES)
        };
        if let Some(why) = why {
            skipped.push(format!("sonido «{}» descartado: {why}", s.name));
        }
        why.is_none()
    });
    let mut ids = HashSet::new();
    b.media.retain(|m| {
        let ext = ext_of(&m.file);
        let kind_ok = match m.kind {
            MediaKind::Image => IMAGE_EXT.contains(&ext.as_str()),
            MediaKind::Video => VIDEO_EXT.contains(&ext.as_str()),
        };
        let why = if !short_text(&m.id, 64) || !ids.insert(m.id.clone()) {
            Some("id no válido o repetido")
        } else if !short_text(&m.name, 80) {
            Some("datos no válidos")
        } else if !safe_file_name(&m.file) || !kind_ok {
            Some("nombre de archivo no permitido")
        } else {
            check_entry(archive, &format!("{MEDIA_DIR}/{}", m.file), MAX_MEDIA_BYTES)
        };
        if let Some(why) = why {
            skipped.push(format!("medio «{}» descartado: {why}", m.name));
        }
        why.is_none()
    });

    // Fuentes: nombre de familia sin CSS, archivo simple con extensión de fuente, sin repetidos, con cabecera de
    // fuente de verdad (no se fía de la extensión) y dentro del paquete.
    let mut seen_faces = HashSet::new();
    let mut count = 0;
    b.fonts.retain(|f| {
        count += 1;
        let why = if count > MAX_FONT_FACES {
            Some("demasiadas fuentes")
        } else if !fonts::is_font_name(&f.family) || !(1..=1000).contains(&f.weight) || !seen_faces.insert((f.family.clone(), f.weight)) {
            Some("nombre, peso o repetición no válidos")
        } else if !safe_file_name(&f.file) || !FONT_EXT.contains(&ext_of(&f.file).as_str()) {
            Some("nombre de archivo no permitido")
        } else {
            check_font_entry(archive, &format!("{FONTS_DIR}/{}", f.file))
        };
        if let Some(why) = why {
            skipped.push(format!("fuente «{}» descartada: {why}", f.family));
        }
        why.is_none()
    });

    // Regalos hechos a mano: validados, con la clave recalculada y sin repetidos.
    let mut keys = HashSet::new();
    let mut gifts = Vec::new();
    for g in std::mem::take(&mut b.gifts) {
        let label = g.name_es.clone().or_else(|| g.name_en.clone()).unwrap_or_else(|| g.gift_id.unwrap_or_default().to_string());
        match sanitize_imported(g) {
            Ok(_) if gifts.len() >= MAX_GIFTS => skipped.push(format!("regalo «{label}» descartado: demasiados regalos")),
            Ok(g) if !keys.insert(g.key.clone()) => skipped.push(format!("regalo «{label}» descartado: repetido")),
            Ok(g) => gifts.push(g),
            Err(why) => skipped.push(format!("regalo «{label}» descartado: {why}")),
        }
    }
    b.gifts = gifts;
    Ok(())
}

/// Valida un overlay personalizado del paquete y devuelve su manifiesto.
fn check_custom_overlay(c: &CustomOverlayBundle, archive: &mut zip::ZipArchive<File>) -> std::result::Result<Manifest, String> {
    let manifest = custom_manifest::parse(&c.manifest.to_string()).map_err(|e| format!("manifiesto no válido ({e})"))?;
    if c.files.is_empty() {
        return Err("no tiene archivos".into());
    }
    let mut seen = HashSet::with_capacity(c.files.len());
    for rel in &c.files {
        if !custom_package::allowed_file(rel) || !seen.insert(rel.to_lowercase()) {
            return Err(format!("archivo no permitido: «{rel}»"));
        }
        if !archive.by_name(&format!("{CUSTOM_DIR}/{}/{rel}", c.id)).is_ok_and(|e| e.is_file()) {
            return Err(format!("falta el archivo «{rel}» en el paquete"));
        }
    }
    if !seen.contains(&manifest.entry.to_lowercase()) {
        return Err(format!("falta la página «{}»", manifest.entry));
    }
    let mut seen = HashSet::with_capacity(c.data_files.len());
    for rel in &c.data_files {
        if !valid_data_file(rel) || !seen.insert(rel.to_lowercase()) {
            return Err(format!("dato no permitido: «{rel}»"));
        }
        if !archive.by_name(&format!("{CUSTOM_DATA_DIR}/{}/{rel}", c.id)).is_ok_and(|e| e.is_file()) {
            return Err(format!("falta el dato «{rel}» en el paquete"));
        }
    }
    Ok(manifest)
}

/// `None` si la entrada existe, cabe en el límite y empieza como una fuente (`wOF2`, `wOFF`, TrueType u OpenType).
fn check_font_entry(archive: &mut zip::ZipArchive<File>, name: &str) -> Option<&'static str> {
    match archive.by_name(name) {
        Ok(e) if e.is_file() && e.size() <= MAX_FONT_BYTES => {
            let mut head = [0u8; 4];
            let ok = e.take(4).read_exact(&mut head).is_ok() && fonts::font_ext_from_magic(&head).is_some();
            if ok {
                None
            } else {
                Some("no es un archivo de fuente")
            }
        }
        Ok(_) => Some("archivo demasiado grande"),
        Err(_) => Some("falta el archivo en el paquete"),
    }
}

fn check_unique<'a>(what: &str, ids: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut seen = HashSet::new();
    for id in ids {
        if !short_text(id, 64) || !seen.insert(id) {
            return Err(bad(format!("{what} con id no válido o repetido")));
        }
    }
    Ok(())
}

/// `None` si la entrada existe y su tamaño declarado es aceptable.
fn check_entry(archive: &mut zip::ZipArchive<File>, name: &str, max: u64) -> Option<&'static str> {
    match archive.by_name(name) {
        Ok(e) if e.is_file() && e.size() <= max => None,
        Ok(_) => Some("archivo demasiado grande"),
        Err(_) => Some("falta el archivo en el paquete"),
    }
}

// ---------------------------------------------------------------- importar

/// Valida el archivo y lo deja pendiente para el próximo arranque.
pub fn stage_import(path: &Path, data_dir: &Path) -> Result<Summary> {
    let (bundle, skipped) = inspect(path)?;
    let pending = data_dir.join(PENDING_FILE);
    let mut tmp = pending.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    std::fs::copy(path, &tmp)?;
    std::fs::rename(&tmp, &pending)?;
    Ok(Summary::of(&bundle, skipped))
}

pub fn has_pending(data_dir: &Path) -> bool {
    data_dir.join(PENDING_FILE).is_file()
}

pub fn cancel_pending(data_dir: &Path) -> Result<()> {
    match std::fs::remove_file(data_dir.join(PENDING_FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Aplica la importación pendiente (si hay). Debe llamarse antes de que se cargue ningún servicio.
/// Si falla, el archivo se aparta como `.failed` y la app arranca con lo que tenía.
pub async fn apply_pending(db: &Db, data_dir: &Path, now_ms: i64) -> Result<Option<Summary>> {
    let pending = data_dir.join(PENDING_FILE);
    if !pending.is_file() {
        return Ok(None);
    }
    let result = apply_file(db, data_dir, &pending, now_ms).await;
    match &result {
        Ok(_) => {
            let _ = std::fs::remove_file(&pending);
        }
        Err(_) => {
            let failed = data_dir.join("pending-import.failed.zip");
            let _ = std::fs::rename(&pending, failed);
        }
    }
    result.map(Some)
}

async fn apply_file(db: &Db, data_dir: &Path, path: &Path, now_ms: i64) -> Result<Summary> {
    let path_owned = path.to_path_buf();
    let data_dir = data_dir.to_path_buf();
    let dirs = (data_dir.join(SOUNDS_DIR), data_dir.join(MEDIA_DIR), data_dir.join(FONTS_DIR), data_dir.join(CUSTOM_DIR), data_dir.join(CUSTOM_DATA_DIR));
    let (bundle, skipped) = tokio::task::spawn_blocking(move || -> Result<(Bundle, Vec<String>)> {
        let (mut bundle, mut skipped) = inspect(&path_owned)?;
        extract_files(&path_owned, &bundle, &dirs.0, &dirs.1, &dirs.2)?;
        extract_custom_overlays(&path_owned, &mut bundle, &dirs.3, &dirs.4, &mut skipped)?;
        Ok((bundle, skipped))
    })
    .await
    .map_err(|e| bad(format!("la importación falló: {e}")))??;
    db.replace_config(&bundle, now_ms).await?;
    Ok(Summary::of(&bundle, skipped))
}

fn extract_files(path: &Path, b: &Bundle, sounds_dir: &Path, media_dir: &Path, fonts_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(sounds_dir)?;
    std::fs::create_dir_all(media_dir)?;
    std::fs::create_dir_all(fonts_dir)?;
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(bad)?;
    let items = b
        .sounds
        .iter()
        .map(|s| (format!("{SOUNDS_DIR}/{}", s.file), sounds_dir.join(&s.file), MAX_SOUND_BYTES))
        .chain(b.media.iter().map(|m| (format!("{MEDIA_DIR}/{}", m.file), media_dir.join(&m.file), MAX_MEDIA_BYTES)))
        .chain(b.fonts.iter().map(|f| (format!("{FONTS_DIR}/{}", f.file), fonts_dir.join(&f.file), MAX_FONT_BYTES)));
    for (entry_name, target, max) in items {
        let entry = archive.by_name(&entry_name).map_err(|e| bad(format!("{entry_name}: {e}")))?;
        let mut tmp = target.as_os_str().to_owned();
        tmp.push(".part");
        let tmp = PathBuf::from(tmp);
        let written = {
            let mut out = File::create(&tmp)?;
            // El tamaño declarado en la cabecera puede mentir: se corta al límite al copiar.
            std::io::copy(&mut entry.take(max + 1), &mut out)?
        };
        if written > max {
            let _ = std::fs::remove_file(&tmp);
            return Err(bad(format!("{entry_name} supera el tamaño permitido")));
        }
        std::fs::rename(&tmp, &target)?;
    }
    // Las fuentes importadas se suman a las que ya hay (mandan las del paquete si coinciden familia y peso).
    fonts::merge_into_index(fonts_dir, &b.fonts)?;
    Ok(())
}

/// Extrae `entries` (`(nombre en el zip, ruta relativa)`) a una carpeta temporal junto a `dest` y la pone en su sitio
/// (sustituye la que hubiera). Copia en streaming y sin pasar de `left` bytes (lo que queda del margen del disco):
/// los tamaños declarados en el zip pueden mentir.
fn extract_dir(archive: &mut zip::ZipArchive<File>, entries: &[(String, &str)], dest: &Path, left: &mut u64) -> Result<()> {
    let parent = dest.parent().ok_or_else(|| bad("carpeta de destino no válida"))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    let result = (|| -> Result<()> {
        std::fs::create_dir_all(&tmp)?;
        let progress = custom_package::Progress::new();
        for (entry_name, rel) in entries {
            let target = custom_package::safe_rel_path(rel).map(|r| tmp.join(r)).ok_or_else(|| bad(format!("ruta no válida: {rel}")))?;
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut entry = archive.by_name(entry_name).map_err(|e| bad(format!("{entry_name}: {e}")))?;
            let written = custom_package::copy_tracked(&mut entry, &mut File::create(&target)?, *left, &progress)?;
            *left -= written;
        }
        if dest.exists() {
            std::fs::remove_dir_all(dest)?;
        }
        std::fs::rename(&tmp, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// Extrae cada overlay personalizado (sus archivos y sus datos) y lee su estado. Sustituye lo que hubiera con el mismo
/// id. Sin tope de tamaño: manda el espacio libre del disco.
fn extract_custom_overlays(path: &Path, b: &mut Bundle, custom_dir: &Path, custom_data_dir: &Path, skipped: &mut Vec<String>) -> Result<()> {
    if b.custom_overlays.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(custom_dir)?;
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(bad)?;
    let mut left = crate::disk::budget(custom_dir).unwrap_or(u64::MAX);
    for c in &mut b.custom_overlays {
        let files: Vec<(String, &str)> = c.files.iter().map(|rel| (format!("{CUSTOM_DIR}/{}/{rel}", c.id), rel.as_str())).collect();
        extract_dir(&mut archive, &files, &custom_dir.join(&c.id), &mut left)?;
        let data: Vec<(String, &str)> = c.data_files.iter().map(|rel| (format!("{CUSTOM_DATA_DIR}/{}/{rel}", c.id), rel.as_str())).collect();
        let data_dest = custom_data_dir.join(&c.id);
        if data.is_empty() {
            // Sin datos en el paquete: los que hubiera de antes se quitan (el overlay vuelve a como estaba).
            if data_dest.exists() {
                std::fs::remove_dir_all(&data_dest)?;
            }
        } else {
            extract_dir(&mut archive, &data, &data_dest, &mut left)?;
        }
        if c.state_file {
            let name = format!("{CUSTOM_DATA_DIR}/{}/{STATE_FILE}", c.id);
            // Se lee entero en memoria: con el mismo tope que admite el servidor (lo que diga el zip puede mentir).
            let mut raw = Vec::new();
            archive.by_name(&name).map_err(|e| bad(format!("{name}: {e}")))?.take(MAX_STATE_BYTES as u64 + 1).read_to_end(&mut raw)?;
            if raw.len() > MAX_STATE_BYTES {
                skipped.push(format!("estado del overlay personalizado «{}» descartado: demasiado grande", c.id));
                continue;
            }
            match serde_json::from_slice::<Value>(&raw) {
                Ok(v @ Value::Object(_)) => c.state = Some(v),
                _ => skipped.push(format!("estado del overlay personalizado «{}» descartado: no es válido", c.id)),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
