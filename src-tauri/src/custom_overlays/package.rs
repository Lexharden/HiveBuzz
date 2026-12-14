//! Importación de overlays personalizados: un `.html` suelto o un paquete `.hbo` (un zip).
//!
//! Lo que llega de fuera no es de fiar: antes de escribir nada se comprueba todo el paquete (rutas, extensiones y
//! manifiesto) y, al extraer, se mide lo que de verdad se descomprime (un zip puede mentir sobre sus tamaños). Se
//! extrae a una carpeta temporal y solo al terminar bien se mueve a su sitio: un fallo a medias no deja un overlay roto.
//!
//! **Sin topes de número de archivos, tamaño ni profundidad.** La guarda es el disco: nunca se escribe por debajo de
//! [`disk::RESERVE_BYTES`] libres (eso también para una «bomba zip»). Las copias largas informan de su progreso y se
//! pueden cancelar ([`Progress`]). Lo único acotado es el largo de cada parte de una ruta ([`MAX_COMPONENT`]), por
//! compatibilidad con Windows, el Explorador y OBS.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde::Serialize;

use super::manifest::{self, Manifest, DEFAULT_ENTRY, MANIFEST_FILE, MAX_MANIFEST_BYTES};
use crate::disk;
use crate::error::{AppError, Result};

/// Guarda técnica: un `.html` se lee entero en memoria para buscar su manifiesto (no es un límite de contenido:
/// los recursos pesados van en un paquete).
pub const MAX_HTML_READ: u64 = 256 * 1024 * 1024;
/// Longitud máxima de cada parte de una ruta (compatibilidad con el sistema de archivos y las herramientas).
pub const MAX_COMPONENT: usize = 100;
/// Extensiones de un paquete `.hbo`.
pub const PACKAGE_EXT: &[&str] = &["hbo", "zip"];
/// Extensiones de un overlay de un solo archivo.
pub const HTML_EXT: &[&str] = &["html", "htm"];
/// Lo único que puede haber dentro de un overlay: páginas, código, estilos, datos, imágenes, audio, vídeo,
/// fuentes y modelos 3D. Nada ejecutable fuera del navegador.
pub const ALLOWED_EXT: &[&str] = &[
    "html", "htm", "js", "mjs", "ts", "css", "json", "txt", "md", // páginas, código (y sus tipos) y datos
    "png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "ico", // imágenes
    "mp3", "ogg", "wav", "m4a", "mp4", "webm", // audio y vídeo
    "woff", "woff2", "ttf", "otf", // fuentes
    "glb", "gltf", "bin", "ktx2", "hdr", // modelos 3D, texturas comprimidas y mapas de entorno
    "wasm", // decodificadores (Draco, meshopt, Basis…); la CSP deja ejecutarlos pero no `eval`
];
/// Formatos que ya vienen comprimidos: en un zip se guardan tal cual (comprimirlos otra vez solo gasta tiempo).
const PRECOMPRESSED_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "avif", "mp3", "ogg", "m4a", "mp4", "webm", "woff", "woff2", "glb", "ktx2"];
/// Archivo de una carpeta de overlay con lo que no se exporta ni se vigila (como `.gitignore`).
pub const IGNORE_FILE: &str = ".hbignore";
/// Carpetas que nunca son parte de un overlay aunque no estén en `.hbignore`.
const ALWAYS_IGNORED: &[&str] = &["node_modules"];
/// Trozo de cada lectura al copiar (y cada cuánto se mira si se canceló).
const CHUNK: usize = 256 * 1024;

/// De dónde sale un overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Html,
    Package,
}

/// Resumen de un overlay antes (o después) de importarlo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspected {
    pub manifest: Manifest,
    pub kind: SourceKind,
    pub files: usize,
    pub bytes: u64,
}

/// Progreso de una copia larga (importar, exportar, copiar una plantilla) y su botón de cancelar. Se comparte entre
/// el hilo que copia y quien lo muestra; todo es atómico.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancel: AtomicBool,
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    /// `(hecho, total)` en bytes.
    pub fn get(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn start(&self, total: u64) {
        self.done.store(0, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }

    fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(cancelled())
        } else {
            Ok(())
        }
    }
}

/// Lee y valida un `.html` o `.hbo` sin escribir nada.
pub fn inspect(path: &Path) -> Result<Inspected> {
    read(path, None, &Progress::new())
}

/// Importa un `.html` o `.hbo` en `dest`, que no debe existir. Si algo falla (o se cancela), `dest` no se crea.
pub fn install(path: &Path, dest: &Path, progress: &Progress) -> Result<Inspected> {
    if dest.exists() {
        return Err(AppError::Invalid(format!("la carpeta de destino ya existe: {}", dest.display())));
    }
    let parent = dest.parent().ok_or_else(|| AppError::Invalid("carpeta de destino no válida".into()))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    let result = read(path, Some(&tmp), progress).and_then(|i| {
        std::fs::rename(&tmp, dest)?;
        Ok(i)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// Manifiesto de un overlay ya en disco (importado o carpeta vinculada): `manifest.json` o, si no hay, el incrustado
/// en `index.html`. Comprueba que la página de entrada existe. No recorre la carpeta: vale para carpetas enormes.
pub fn load_dir(dir: &Path) -> Result<Manifest> {
    let manifest_path = dir.join(MANIFEST_FILE);
    let m = if manifest_path.is_file() {
        let text = read_text(&manifest_path, MAX_MANIFEST_BYTES as u64)?;
        manifest::parse(&text)?
    } else {
        let index = dir.join(DEFAULT_ENTRY);
        if !index.is_file() {
            return Err(no_entry(DEFAULT_ENTRY));
        }
        manifest::from_html(&read_text(&index, MAX_HTML_READ)?)?
    };
    let entry = safe_rel_path(&m.entry).ok_or_else(|| no_entry(&m.entry))?;
    if !dir.join(entry).is_file() {
        return Err(no_entry(&m.entry));
    }
    Ok(m)
}

fn read(path: &Path, out: Option<&Path>, progress: &Progress) -> Result<Inspected> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if HTML_EXT.contains(&ext.as_str()) {
        read_html(path, out, progress)
    } else if PACKAGE_EXT.contains(&ext.as_str()) {
        read_package(path, out, progress)
    } else {
        Err(not_a_package())
    }
}

fn read_html(path: &Path, out: Option<&Path>, progress: &Progress) -> Result<Inspected> {
    let html = read_text(path, MAX_HTML_READ)?;
    let manifest = manifest::from_html(&html)?;
    let bytes = html.len() as u64;
    if let Some(dir) = out {
        progress.start(bytes);
        std::fs::create_dir_all(dir)?;
        disk::ensure_room(dir, bytes)?;
        std::fs::write(dir.join(DEFAULT_ENTRY), html.as_bytes())?;
        progress.add(bytes);
    }
    Ok(Inspected { manifest, kind: SourceKind::Html, files: 1, bytes })
}

/// Un archivo del paquete que se va a extraer.
struct Entry {
    index: usize,
    rel: String,
}

fn read_package(path: &Path, out: Option<&Path>, progress: &Progress) -> Result<Inspected> {
    let file = File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| not_a_package())?;

    // 1) Nombres y tamaños declarados, sin descomprimir nada.
    let mut names: Vec<(usize, String, u64)> = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index).map_err(|_| not_a_package())?;
        // Un nombre que no se puede decodificar no se adivina: el paquete no es válido.
        let name = entry.name().map_err(|_| not_a_package())?.replace('\\', "/");
        if entry.is_dir() || is_junk(&name) {
            continue;
        }
        if entry.is_symlink() {
            return Err(bad_file(&name));
        }
        names.push((index, name, entry.size()));
    }
    // Paquetes hechos comprimiendo la carpeta: todo cuelga de una carpeta común sin nada en la raíz.
    let prefix = common_root(names.iter().map(|(_, n, _)| n.as_str()));
    let mut entries = Vec::with_capacity(names.len());
    let mut seen = HashSet::with_capacity(names.len());
    let mut declared: u64 = 0;
    for (index, name, size) in names {
        let rel = prefix.as_ref().map_or(name.as_str(), |p| &name[p.len()..]).to_string();
        if !allowed_path(&rel) {
            return Err(bad_file(&rel));
        }
        // Dos entradas que acabarían en el mismo archivo (Windows no distingue mayúsculas).
        if !seen.insert(rel.to_lowercase()) {
            return Err(bad_file(&rel));
        }
        declared = declared.saturating_add(size);
        entries.push(Entry { index, rel });
    }
    if entries.is_empty() {
        return Err(not_a_package());
    }

    // 2) Manifiesto: `manifest.json` o el incrustado en `index.html`.
    let find = |rel: &str| entries.iter().find(|e| e.rel == rel).map(|e| e.index);
    let manifest = if let Some(i) = find(MANIFEST_FILE) {
        manifest::parse(&entry_text(&mut zip, i, MAX_MANIFEST_BYTES as u64)?)?
    } else if let Some(i) = find(DEFAULT_ENTRY) {
        manifest::from_html(&entry_text(&mut zip, i, MAX_HTML_READ)?)?
    } else {
        return Err(no_entry(DEFAULT_ENTRY));
    };
    if find(&manifest.entry).is_none() {
        return Err(no_entry(&manifest.entry));
    }

    // 3) Extracción, midiendo lo que de verdad sale: nunca por debajo del margen libre del disco.
    let mut total: u64 = 0;
    if let Some(dir) = out {
        std::fs::create_dir_all(dir)?;
        disk::ensure_room(dir, declared)?;
        let budget = disk::budget(dir).unwrap_or(u64::MAX);
        progress.start(declared);
        for e in &entries {
            progress.check()?;
            let rel = safe_rel_path(&e.rel).ok_or_else(|| bad_file(&e.rel))?;
            let dest = dir.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut src = zip.by_index(e.index).map_err(|_| not_a_package())?;
            let mut file = File::create(&dest)?;
            total += copy_tracked(&mut src, &mut file, budget.saturating_sub(total), progress)?;
        }
    } else {
        total = declared;
    }
    Ok(Inspected { manifest, kind: SourceKind::Package, files: entries.len(), bytes: total })
}

/// Copia por trozos: suma al progreso, se para si se cancela y no escribe más de `budget` bytes (lo que queda en el
/// disco sin tocar el margen; así un zip que miente sobre su tamaño no llena el disco).
pub fn copy_tracked(src: &mut impl Read, dst: &mut impl Write, budget: u64, progress: &Progress) -> Result<u64> {
    let mut buf = vec![0u8; CHUNK];
    let mut written: u64 = 0;
    loop {
        progress.check()?;
        let n = match src.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        written += n as u64;
        if written > budget {
            return Err(disk::full(budget));
        }
        dst.write_all(&buf[..n])?;
        progress.add(n as u64);
    }
    Ok(written)
}

fn entry_text(zip: &mut zip::ZipArchive<File>, index: usize, max: u64) -> Result<String> {
    let entry = zip.by_index(index).map_err(|_| not_a_package())?;
    let mut raw = Vec::new();
    entry.take(max + 1).read_to_end(&mut raw)?;
    if raw.len() as u64 > max {
        return Err(too_big(max));
    }
    String::from_utf8(raw).map_err(|_| not_a_package())
}

fn read_text(path: &Path, max: u64) -> Result<String> {
    let mut raw = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut raw)?;
    if raw.len() as u64 > max {
        return Err(too_big(max));
    }
    String::from_utf8(raw).map_err(|_| not_a_package())
}

/// Carpeta común de la que cuelga todo, si no hay nada suelto en la raíz (`mi-overlay/index.html`…). Con su `/`.
fn common_root<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut root: Option<&str> = None;
    for n in names {
        let (first, rest) = n.split_once('/')?;
        if rest.is_empty() || root.is_some_and(|r| r != first) {
            return None;
        }
        root = Some(first);
    }
    root.map(|r| format!("{r}/"))
}

/// Archivos que añaden los sistemas al comprimir y que se descartan sin más: ocultos (`.git/`, `.DS_Store`,
/// `.hbignore`), `__MACOSX/`, `Thumbs.db` y `desktop.ini`.
fn is_junk(name: &str) -> bool {
    // `.` y `..` no son ocultos: son rutas peligrosas y las rechaza `safe_rel_path`.
    name.split('/').any(|part| (part.starts_with('.') && part != "." && part != "..") || part == "__MACOSX")
        || name.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case("thumbs.db") || f.eq_ignore_ascii_case("desktop.ini"))
}

/// Ruta relativa segura dentro del overlay (separada por `/`): sin `..`, sin raíz ni unidad, sin nombres reservados
/// de Windows ni caracteres problemáticos. `None` si no lo es. Sin límite de profundidad.
pub fn safe_rel_path(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in rel.split('/') {
        let bad_char = part.chars().any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        if part.is_empty() || part == "." || part == ".." || part.len() > MAX_COMPONENT || bad_char || part.ends_with(['.', ' ']) || is_reserved(part) {
            return None;
        }
        out.push(part);
    }
    // Defensa extra: lo construido solo puede tener partes normales.
    out.components().all(|c| matches!(c, Component::Normal(_))).then_some(out)
}

/// Ruta segura con una extensión permitida (sin mirar si es basura del sistema).
fn allowed_path(rel: &str) -> bool {
    let ext = Path::new(rel).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    safe_rel_path(rel).is_some() && ALLOWED_EXT.contains(&ext.as_str())
}

/// Archivo que puede formar parte de un overlay: ruta segura, extensión permitida y no es basura de sistema.
pub fn allowed_file(rel: &str) -> bool {
    allowed_path(rel) && !is_junk(rel)
}

/// Nombres de dispositivo de Windows (`CON`, `NUL`, `COM1`…), con o sin extensión.
fn is_reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit())
}

// ---- .hbignore -------------------------------------------------------------------------------------------

/// Reglas de `.hbignore` (más [`ALWAYS_IGNORED`]). Cada línea es un patrón; `#` comenta. Un patrón sin `/` se
/// compara con el nombre de cada archivo o carpeta (`*.psd`, `borradores`); con `/`, con la ruta desde la raíz
/// (`src/*.tsx`, `docs/**`). Acabado en `/`, solo carpetas. `*` no cruza carpetas; `**` sí; `?` es un carácter.
#[derive(Debug, Clone, Default)]
pub struct Ignore {
    rules: Vec<Rule>,
}

#[derive(Debug, Clone)]
struct Rule {
    pattern: String,
    anchored: bool,
    dir_only: bool,
}

impl Ignore {
    /// Las reglas de la carpeta (si tiene `.hbignore`) más las de siempre.
    pub fn load(root: &Path) -> Self {
        // Un `.hbignore` es un archivo de texto pequeño: si es enorme o ilegible, se ignora entero.
        let text = std::fs::metadata(root.join(IGNORE_FILE))
            .ok()
            .filter(|m| m.is_file() && m.len() <= 1024 * 1024)
            .and_then(|_| std::fs::read_to_string(root.join(IGNORE_FILE)).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Self {
        let mut rules: Vec<Rule> = ALWAYS_IGNORED.iter().map(|p| Rule { pattern: (*p).to_string(), anchored: false, dir_only: true }).collect();
        for line in text.lines() {
            let line = line.trim();
            // `!` (volver a incluir) no se admite: la línea se salta en vez de hacer algo inesperado.
            if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            let line = line.replace('\\', "/");
            let dir_only = line.ends_with('/');
            let body = line.trim_matches('/');
            if body.is_empty() {
                continue;
            }
            rules.push(Rule { pattern: body.to_string(), anchored: body.contains('/'), dir_only });
        }
        Self { rules }
    }

    /// ¿Se ignora `rel` (ruta desde la raíz, con `/`)?
    pub fn is_ignored(&self, rel: &str, is_dir: bool) -> bool {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        self.rules.iter().any(|r| (is_dir || !r.dir_only) && if r.anchored { glob(&r.pattern, rel) } else { glob(&r.pattern, name) })
    }
}

/// Comparación con comodines: `*` (sin cruzar `/`), `**` (cruzando) y `?`. Sin distinguir mayúsculas (Windows).
fn glob(pattern: &str, text: &str) -> bool {
    fn go(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') if p.get(1) == Some(&'*') => {
                if p.get(2) == Some(&'/') {
                    // `**/x`: `x` al principio o justo después de cualquier `/` (cero o más carpetas).
                    (0..=t.len()).filter(|&i| i == 0 || t[i - 1] == '/').any(|i| go(&p[3..], &t[i..]))
                } else {
                    (0..=t.len()).any(|i| go(&p[2..], &t[i..]))
                }
            }
            Some('*') => (0..=t.len()).take_while(|&i| i == 0 || t[i - 1] != '/').any(|i| go(&p[1..], &t[i..])),
            Some('?') => t.first().is_some_and(|c| *c != '/') && go(&p[1..], &t[1..]),
            Some(c) => t.first().is_some_and(|d| c.to_lowercase().eq(d.to_lowercase())) && go(&p[1..], &t[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    go(&p, &t)
}

// ---- Carpetas (overlays vinculados, plantillas y exportación) ------------------------------------------

/// Un archivo de una carpeta de overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirFile {
    /// Ruta relativa separada por `/`.
    pub rel: String,
    pub path: PathBuf,
    pub size: u64,
}

/// Archivos de una carpeta de overlay, con las mismas reglas que un paquete: se descarta la basura del sistema y lo
/// que diga `.hbignore`; un enlace simbólico, una ruta peligrosa o una extensión no permitida es un error. Recorrido
/// iterativo (sin recursión): no hay límite de profundidad que pueda agotar la pila.
pub fn collect_dir(dir: &Path) -> Result<Vec<DirFile>> {
    let ignore = Ignore::load(dir);
    let mut out = Vec::new();
    let mut pending: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    while let Some((path, prefix)) = pending.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&path)?.collect::<std::io::Result<_>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        // Las subcarpetas se recorren después, en orden (se apilan al revés).
        let mut subdirs = Vec::new();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            if is_junk(&rel) {
                continue;
            }
            let meta = std::fs::symlink_metadata(entry.path())?;
            if ignore.is_ignored(&rel, meta.is_dir()) {
                continue;
            }
            if meta.file_type().is_symlink() {
                return Err(bad_folder_file(&rel));
            }
            if meta.is_dir() {
                if safe_rel_path(&rel).is_none() {
                    return Err(bad_folder_file(&rel));
                }
                subdirs.push((entry.path(), rel));
                continue;
            }
            if !allowed_path(&rel) {
                return Err(bad_folder_file(&rel));
            }
            out.push(DirFile { rel, path: entry.path(), size: meta.len() });
        }
        pending.extend(subdirs.into_iter().rev());
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// Copia una carpeta de overlay (validada) a `dest`, que no debe existir. Si algo falla, `dest` no se crea.
pub fn copy_dir(src: &Path, dest: &Path, progress: &Progress) -> Result<Inspected> {
    let manifest = load_dir(src)?;
    let files = collect_dir(src)?;
    if dest.exists() {
        return Err(AppError::Invalid(format!("la carpeta de destino ya existe: {}", dest.display())));
    }
    let parent = dest.parent().ok_or_else(|| AppError::Invalid("carpeta de destino no válida".into()))?;
    std::fs::create_dir_all(parent)?;
    let total: u64 = files.iter().map(|f| f.size).sum();
    disk::ensure_room(parent, total)?;
    progress.start(total);
    let tmp = parent.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    let copy = || -> Result<u64> {
        let budget = disk::budget(parent).unwrap_or(u64::MAX);
        let mut bytes = 0;
        std::fs::create_dir_all(&tmp)?;
        for f in &files {
            let rel = safe_rel_path(&f.rel).ok_or_else(|| bad_folder_file(&f.rel))?;
            let to = tmp.join(rel);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p)?;
            }
            bytes += copy_tracked(&mut File::open(&f.path)?, &mut File::create(&to)?, budget.saturating_sub(bytes), progress)?;
        }
        std::fs::rename(&tmp, dest)?;
        Ok(bytes)
    };
    match copy() {
        Ok(bytes) => Ok(Inspected { manifest, kind: SourceKind::Package, files: files.len(), bytes }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            Err(e)
        }
    }
}

/// Opciones de zip para un archivo: sin comprimir si ya viene comprimido, y ZIP64 si pasa de 4 GB.
pub fn zip_options(rel: &str, size: u64) -> zip::write::SimpleFileOptions {
    let ext = Path::new(rel).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    let method = if PRECOMPRESSED_EXT.contains(&ext.as_str()) { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
    zip::write::SimpleFileOptions::default().compression_method(method).large_file(size >= u64::from(u32::MAX))
}

/// Empaqueta una carpeta de overlay (validada) como `.hbo`. Se escribe aparte y se mueve al terminar.
pub fn export_dir(src: &Path, dest: &Path, progress: &Progress) -> Result<Inspected> {
    let manifest = load_dir(src)?;
    let files = collect_dir(src)?;
    let total: u64 = files.iter().map(|f| f.size).sum();
    let out_dir = dest.parent().unwrap_or(Path::new("."));
    disk::ensure_room(out_dir, total)?;
    progress.start(total);
    let tmp = dest.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    let write = || -> Result<u64> {
        let budget = disk::budget(out_dir).unwrap_or(u64::MAX);
        let mut zip = zip::ZipWriter::new(File::create(&tmp)?);
        let mut bytes = 0;
        for f in &files {
            zip.start_file(f.rel.as_str(), zip_options(&f.rel, f.size)).map_err(|e| AppError::Invalid(format!("no se pudo crear el paquete: {e}")))?;
            bytes += copy_tracked(&mut File::open(&f.path)?, &mut zip, budget.saturating_sub(bytes), progress)?;
        }
        zip.finish().map_err(|e| AppError::Invalid(format!("no se pudo crear el paquete: {e}")))?;
        std::fs::rename(&tmp, dest)?;
        Ok(bytes)
    };
    match write() {
        Ok(bytes) => Ok(Inspected { manifest, kind: SourceKind::Package, files: files.len(), bytes }),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Huella barata de una carpeta (rutas, tamaños y fechas de modificación) para saber si cambió algo. `None` si la
/// carpeta no existe. No valida nada: solo mira, saltándose la basura del sistema y lo de `.hbignore` (así una
/// carpeta `node_modules` no cuesta nada). Iterativa: sin límite de profundidad ni de archivos.
pub fn fingerprint(dir: &Path) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    if !dir.is_dir() {
        return None;
    }
    let ignore = Ignore::load(dir);
    // El propio `.hbignore` cuenta: si cambia, cambia lo que se vigila.
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Ok(m) = std::fs::metadata(dir.join(IGNORE_FILE)) {
        m.len().hash(&mut h);
        m.modified().ok().hash(&mut h);
    }
    let mut pending: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    while let Some((path, prefix)) = pending.pop() {
        let Ok(rd) = std::fs::read_dir(&path) else { continue };
        let mut entries: Vec<_> = rd.filter_map(std::result::Result::ok).collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries.into_iter().rev() {
            let name = e.file_name().to_string_lossy().into_owned();
            let rel = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            let Ok(meta) = e.metadata() else { continue };
            if is_junk(&rel) || ignore.is_ignored(&rel, meta.is_dir()) {
                continue;
            }
            rel.hash(&mut h);
            meta.len().hash(&mut h);
            if let Ok(modified) = meta.modified() {
                modified.hash(&mut h);
            }
            if meta.is_dir() {
                pending.push((e.path(), rel));
            }
        }
    }
    Some(h.finish())
}

// ---- Errores -------------------------------------------------------------------------------------------

fn not_a_package() -> AppError {
    AppError::coded("customOverlay.notAPackage", "no es un overlay válido (un .html o un paquete .hbo)")
}

fn too_big(max: u64) -> AppError {
    let mb = (max / (1024 * 1024)).max(1);
    AppError::coded("file.tooBig", format!("el archivo es demasiado grande (máximo {mb} MB)")).with("mb", mb.to_string())
}

fn cancelled() -> AppError {
    AppError::coded("customOverlay.cancelled", "operación cancelada")
}

fn shown(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(80).collect()
}

fn bad_file(name: &str) -> AppError {
    let shown = shown(name);
    AppError::coded("customOverlay.badFile", format!("archivo no permitido en el paquete: «{shown}»")).with("file", shown)
}

/// Como [`bad_file`], en una carpeta: ahí se puede excluir con `.hbignore`.
fn bad_folder_file(name: &str) -> AppError {
    let shown = shown(name);
    AppError::coded("customOverlay.badFolderFile", format!("archivo no permitido en la carpeta: «{shown}» (si no es del overlay, añádelo a {IGNORE_FILE})"))
        .with("file", shown)
}

fn no_entry(entry: &str) -> AppError {
    let shown = shown(entry);
    AppError::coded("customOverlay.noEntry", format!("falta la página del overlay: «{shown}»")).with("file", shown)
}

#[cfg(test)]
mod tests;
