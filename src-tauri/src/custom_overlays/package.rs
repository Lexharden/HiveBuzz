//! Importación de overlays personalizados: un `.html` suelto o un paquete `.hbo` (un zip).
//!
//! Lo que llega de fuera no es de fiar: antes de escribir nada se comprueba todo el paquete (rutas, extensiones,
//! número de archivos, tamaño declarado y manifiesto) y, al extraer, se vuelve a medir lo que de verdad se
//! descomprime (un zip puede mentir sobre sus tamaños). Se extrae a una carpeta temporal y solo al terminar bien se
//! mueve a su sitio: un fallo a medias no deja un overlay roto.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use super::manifest::{self, Manifest, DEFAULT_ENTRY, MANIFEST_FILE, MAX_MANIFEST_BYTES};
use crate::error::{AppError, Result};

/// Tamaño máximo de un overlay de un solo archivo.
pub const MAX_HTML_BYTES: u64 = 5 * 1024 * 1024;
/// Tamaño máximo de un paquete ya descomprimido.
pub const MAX_PACKAGE_BYTES: u64 = 50 * 1024 * 1024;
/// Archivos que puede tener un paquete.
pub const MAX_FILES: usize = 500;
/// Profundidad máxima de carpetas dentro de un paquete.
const MAX_DEPTH: usize = 8;
/// Longitud máxima de cada parte de una ruta.
const MAX_COMPONENT: usize = 100;
/// Extensiones de un paquete `.hbo`.
pub const PACKAGE_EXT: &[&str] = &["hbo", "zip"];
/// Extensiones de un overlay de un solo archivo.
pub const HTML_EXT: &[&str] = &["html", "htm"];
/// Lo único que puede haber dentro de un overlay: páginas, código, estilos, datos, imágenes, audio, vídeo,
/// fuentes y modelos 3D. Nada ejecutable fuera del navegador.
pub const ALLOWED_EXT: &[&str] = &[
    "html", "htm", "js", "mjs", "css", "json", "txt", "md", // páginas, código y datos
    "png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "ico", // imágenes
    "mp3", "ogg", "wav", "m4a", "mp4", "webm", // audio y vídeo
    "woff", "woff2", "ttf", "otf", // fuentes
    "glb", "gltf", "bin", // modelos 3D
];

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

/// Lee y valida un `.html` o `.hbo` sin escribir nada.
pub fn inspect(path: &Path) -> Result<Inspected> {
    read(path, None)
}

/// Importa un `.html` o `.hbo` en `dest`, que no debe existir. Si algo falla, `dest` no se crea.
pub fn install(path: &Path, dest: &Path) -> Result<Inspected> {
    if dest.exists() {
        return Err(AppError::Invalid(format!("la carpeta de destino ya existe: {}", dest.display())));
    }
    let parent = dest.parent().ok_or_else(|| AppError::Invalid("carpeta de destino no válida".into()))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    let result = read(path, Some(&tmp)).and_then(|i| {
        std::fs::rename(&tmp, dest)?;
        Ok(i)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// Manifiesto de un overlay ya en disco (importado o carpeta vinculada): `manifest.json` o, si no hay, el incrustado
/// en `index.html`. Comprueba que la página de entrada existe.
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
        manifest::from_html(&read_text(&index, MAX_HTML_BYTES)?)?
    };
    let entry = safe_rel_path(&m.entry).ok_or_else(|| no_entry(&m.entry))?;
    if !dir.join(entry).is_file() {
        return Err(no_entry(&m.entry));
    }
    Ok(m)
}

fn read(path: &Path, out: Option<&Path>) -> Result<Inspected> {
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if HTML_EXT.contains(&ext.as_str()) {
        read_html(path, out)
    } else if PACKAGE_EXT.contains(&ext.as_str()) {
        read_package(path, out)
    } else {
        Err(not_a_package())
    }
}

fn read_html(path: &Path, out: Option<&Path>) -> Result<Inspected> {
    let html = read_text(path, MAX_HTML_BYTES)?;
    let manifest = manifest::from_html(&html)?;
    if let Some(dir) = out {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join(DEFAULT_ENTRY), html.as_bytes())?;
    }
    Ok(Inspected { manifest, kind: SourceKind::Html, files: 1, bytes: html.len() as u64 })
}

/// Un archivo del paquete que se va a extraer.
struct Entry {
    index: usize,
    rel: String,
}

fn read_package(path: &Path, out: Option<&Path>) -> Result<Inspected> {
    let file = File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| not_a_package())?;
    // Un zip con muchísimas entradas (aunque sean carpetas) se rechaza antes de recorrerlo.
    if zip.len() > MAX_FILES * 4 {
        return Err(too_many_files());
    }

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
    let mut seen = HashSet::new();
    let mut declared: u64 = 0;
    for (index, name, size) in names {
        let rel = prefix.as_ref().map_or(name.as_str(), |p| &name[p.len()..]).to_string();
        let ok_path = safe_rel_path(&rel).is_some();
        let ext = Path::new(&rel).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        if !ok_path || !ALLOWED_EXT.contains(&ext.as_str()) {
            return Err(bad_file(&rel));
        }
        // Dos entradas que acabarían en el mismo archivo (Windows no distingue mayúsculas).
        if !seen.insert(rel.to_lowercase()) {
            return Err(bad_file(&rel));
        }
        declared = declared.saturating_add(size);
        entries.push(Entry { index, rel });
    }
    if entries.len() > MAX_FILES {
        return Err(too_many_files());
    }
    if declared > MAX_PACKAGE_BYTES {
        return Err(too_big(MAX_PACKAGE_BYTES));
    }
    if entries.is_empty() {
        return Err(not_a_package());
    }

    // 2) Manifiesto: `manifest.json` o el incrustado en `index.html`.
    let find = |rel: &str| entries.iter().find(|e| e.rel == rel).map(|e| e.index);
    let manifest = if let Some(i) = find(MANIFEST_FILE) {
        manifest::parse(&entry_text(&mut zip, i, MAX_MANIFEST_BYTES as u64)?)?
    } else if let Some(i) = find(DEFAULT_ENTRY) {
        manifest::from_html(&entry_text(&mut zip, i, MAX_HTML_BYTES)?)?
    } else {
        return Err(no_entry(DEFAULT_ENTRY));
    };
    if find(&manifest.entry).is_none() {
        return Err(no_entry(&manifest.entry));
    }

    // 3) Extracción, midiendo lo que de verdad sale.
    let mut total: u64 = 0;
    if let Some(dir) = out {
        std::fs::create_dir_all(dir)?;
        for e in &entries {
            let rel = safe_rel_path(&e.rel).ok_or_else(|| bad_file(&e.rel))?;
            let dest = dir.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut src = zip.by_index(e.index).map_err(|_| not_a_package())?;
            let mut file = File::create(&dest)?;
            let budget = MAX_PACKAGE_BYTES - total;
            let written = copy_limited(&mut src, &mut file, budget)?;
            total += written;
        }
    } else {
        total = declared;
    }
    Ok(Inspected { manifest, kind: SourceKind::Package, files: entries.len(), bytes: total })
}

/// Copia como mucho `budget` bytes; si hay más, es un error (zip que miente sobre su tamaño).
fn copy_limited(src: &mut impl Read, dst: &mut impl Write, budget: u64) -> Result<u64> {
    let mut limited = src.take(budget + 1);
    let n = std::io::copy(&mut limited, dst)?;
    if n > budget {
        return Err(too_big(MAX_PACKAGE_BYTES));
    }
    Ok(n)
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

/// Archivos que añaden los sistemas al comprimir y que se descartan sin más: ocultos (`.git/`, `.DS_Store`),
/// `__MACOSX/`, `Thumbs.db` y `desktop.ini`.
fn is_junk(name: &str) -> bool {
    // `.` y `..` no son ocultos: son rutas peligrosas y las rechaza `safe_rel_path`.
    name.split('/').any(|part| (part.starts_with('.') && part != "." && part != "..") || part == "__MACOSX")
        || name.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case("thumbs.db") || f.eq_ignore_ascii_case("desktop.ini"))
}

/// Ruta relativa segura dentro del overlay (separada por `/`): sin `..`, sin raíz ni unidad, sin nombres reservados
/// de Windows ni caracteres problemáticos. `None` si no lo es.
pub fn safe_rel_path(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.len() > MAX_DEPTH + 1 {
        return None;
    }
    let mut out = PathBuf::new();
    for part in parts {
        let bad_char = part.chars().any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        if part.is_empty() || part == "." || part == ".." || part.len() > MAX_COMPONENT || bad_char || part.ends_with(['.', ' ']) || is_reserved(part) {
            return None;
        }
        out.push(part);
    }
    // Defensa extra: lo construido solo puede tener partes normales.
    out.components().all(|c| matches!(c, Component::Normal(_))).then_some(out)
}

/// Nombres de dispositivo de Windows (`CON`, `NUL`, `COM1`…), con o sin extensión.
fn is_reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.as_bytes()[3].is_ascii_digit())
}

// ---- Errores -------------------------------------------------------------------------------------------

fn not_a_package() -> AppError {
    AppError::coded("customOverlay.notAPackage", "no es un overlay válido (un .html o un paquete .hbo)")
}

fn too_big(max: u64) -> AppError {
    let mb = (max / (1024 * 1024)).max(1);
    AppError::coded("file.tooBig", format!("el archivo es demasiado grande (máximo {mb} MB)")).with("mb", mb.to_string())
}

fn too_many_files() -> AppError {
    AppError::coded("customOverlay.tooManyFiles", format!("el paquete tiene demasiados archivos (máximo {MAX_FILES})")).with("max", MAX_FILES.to_string())
}

fn bad_file(name: &str) -> AppError {
    let shown: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
    AppError::coded("customOverlay.badFile", format!("archivo no permitido en el paquete: «{shown}»")).with("file", shown)
}

fn no_entry(entry: &str) -> AppError {
    let shown: String = entry.chars().filter(|c| !c.is_control()).take(80).collect();
    AppError::coded("customOverlay.noEntry", format!("falta la página del overlay: «{shown}»")).with("file", shown)
}

#[cfg(test)]
mod tests;
