//! Duplicar un overlay integrado como overlay personalizado: su página, el estilo común y un manifiesto generado a
//! partir de sus ajustes, con los valores actuales como predeterminados. A partir de ahí el usuario lo edita a su
//! gusto (HTML, CSS y JS) y corre aislado como cualquier overlay personalizado.
//!
//! Es una copia del momento: las mejoras futuras del integrado no le llegan. Las alertas no se pueden duplicar:
//! reciben las reglas por canales que no son públicos y usan archivos de la biblioteca servidos con el token
//! principal, que un overlay personalizado no tiene.

use std::sync::LazyLock;

use serde_json::{json, Map, Value};

use super::manifest::{self, PUBLIC_CHANNELS};
use crate::error::{AppError, Result};
use crate::overlay_config::schema::{self, FieldDef, FieldKind, Group, OverlayDef};
use crate::server::pages;

/// Archivo con el estilo común (variables `--hb-*`, tarjetas, anclaje) junto a la página.
pub const COMMON_CSS_FILE: &str = "common.css";
/// Largo máximo del nombre de una fuente en la copia (en los integrados se elige de una lista).
const FONT_NAME_LEN: usize = 80;

/// Lo que se escribe en la carpeta del overlay nuevo.
#[derive(Debug)]
pub struct Ejected {
    /// Nombre de carpeta sugerido (solo ASCII).
    pub folder: String,
    pub files: Vec<(&'static str, Vec<u8>)>,
}

static ES: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../src/i18n/es.json")).unwrap_or(Value::Null));
static EN: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../src/i18n/en.json")).unwrap_or(Value::Null));

/// Texto de una clave de i18n (`field.fontFamily`) en un idioma; la propia clave si no existe.
fn text(dict: &Value, key: &str) -> String {
    key.split('.').try_fold(dict, |v, part| v.get(part)).and_then(Value::as_str).unwrap_or(key).to_string()
}

/// Etiqueta en los dos idiomas, como la lee el manifiesto.
fn both(key: &str) -> Value {
    json!({ "es": text(&ES, key), "en": text(&EN, key) })
}

/// ¿Se puede duplicar este overlay integrado?
pub fn can_eject(id: &str) -> bool {
    !id.starts_with("alerts") && pages::source(id).is_some()
}

/// Canales públicos que necesita la copia: el suyo propio y los que lee además (el bote mira las metas).
fn channels(id: &str) -> Vec<&'static str> {
    let extra: &[&str] = if id == "jar" { &["goals"] } else { &[] };
    PUBLIC_CHANNELS.iter().copied().filter(|c| *c == id || extra.contains(c)).collect()
}

/// Un ajuste del integrado como ajuste del manifiesto, con `value` (el actual) como predeterminado.
fn setting(f: &FieldDef, value: &Value) -> Value {
    let mut s = Map::new();
    s.insert("key".into(), json!(f.key));
    s.insert("label".into(), both(&f.label));
    if f.group == Group::Style {
        s.insert("group".into(), json!("style"));
    }
    match &f.kind {
        FieldKind::Color { .. } => {
            s.insert("kind".into(), json!("color"));
        }
        FieldKind::Number { min, max, step, .. } => {
            s.insert("kind".into(), json!("number"));
            s.insert("min".into(), json!(min));
            s.insert("max".into(), json!(max));
            s.insert("step".into(), json!(step));
        }
        FieldKind::Select { options, .. } => {
            s.insert("kind".into(), json!("select"));
            s.insert("options".into(), options.iter().map(|(v, label)| json!([v, both(label)])).collect());
        }
        FieldKind::Bool { .. } => {
            s.insert("kind".into(), json!("bool"));
        }
        FieldKind::Text { max_len, multiline, .. } => {
            s.insert("kind".into(), json!("text"));
            if let Some(m) = max_len {
                s.insert("maxLen".into(), json!(m));
            }
            if *multiline {
                s.insert("multiline".into(), json!(true));
            }
        }
        // Las fuentes de la biblioteca no llegan a los overlays personalizados: queda el nombre de una del sistema.
        FieldKind::Font { .. } => {
            s.insert("kind".into(), json!("text"));
            s.insert("maxLen".into(), json!(FONT_NAME_LEN));
            s.insert("label".into(), json!({ "es": format!("{} (del sistema)", text(&ES, &f.label)), "en": format!("{} (system)", text(&EN, &f.label)) }));
        }
        FieldKind::List { max_items, max_len, .. } => {
            s.insert("kind".into(), json!("list"));
            if let Some(m) = max_items {
                s.insert("maxItems".into(), json!(m));
            }
            if let Some(m) = max_len {
                s.insert("maxLen".into(), json!(m));
            }
        }
        FieldKind::File { accept, .. } => {
            s.insert("kind".into(), json!("file"));
            s.insert("accept".into(), json!(accept));
        }
    }
    // Un ajuste `file` no puede traer un archivo elegido: arranca vacío.
    if !matches!(f.kind, FieldKind::File { .. }) {
        s.insert("default".into(), value.clone());
    }
    Value::Object(s)
}

/// Manifiesto de la copia. `config` es la configuración actual del integrado (ya validada).
fn manifest_for(def: &OverlayDef, config: &Map<String, Value>, lang: &str) -> Value {
    let dict: &Value = if lang == "en" { &EN } else { &ES };
    let name = text(dict, &def.name);
    let (copy, description) = if lang == "en" {
        (format!("{name} (copy)"), format!("Copy of the built-in “{name}” overlay: edit it as you like. It does not receive future improvements of the original."))
    } else {
        (format!("{name} (copia)"), format!("Copia del overlay integrado «{name}»: edítala a tu gusto. No recibe las mejoras futuras del original."))
    };
    let settings: Vec<Value> = def.fields.iter().map(|f| setting(f, config.get(f.key.as_ref()).unwrap_or(&f.default_value()))).collect();
    json!({
        "sdk": manifest::SDK_VERSION,
        "name": copy,
        "version": "1.0.0",
        "author": "HiveBuzz",
        "description": description,
        "subscribe": { "channels": channels(&def.id) },
        "settings": settings,
    })
}

/// Página de la copia: el núcleo común pasa a ser el SDK de los overlays personalizados y una hoja de estilo
/// junto a la página (los integrados lo llevan incrustado).
fn page(id: &str) -> Option<String> {
    let html = pages::source(id)?;
    let common = format!("<link rel=\"stylesheet\" href=\"{COMMON_CSS_FILE}\" />\n<script src=\"/sdk/v1/hivebuzz.js\"></script>");
    Some(html.replacen(pages::MARKER, &common, 1))
}

/// Archivos de la copia del overlay integrado `id`, en el idioma `lang` (nombre y descripción).
pub fn build(id: &str, config: &Map<String, Value>, lang: &str) -> Result<Ejected> {
    if id.starts_with("alerts") {
        return Err(AppError::coded("customOverlay.ejectAlerts", "las alertas no se pueden duplicar como overlay personalizado"));
    }
    let def = schema::find(id).filter(|_| can_eject(id)).ok_or_else(|| AppError::Invalid(format!("overlay desconocido: «{id}»")))?;
    let html = page(id).ok_or_else(|| AppError::Invalid(format!("overlay sin página: «{id}»")))?;
    let manifest = serde_json::to_vec_pretty(&manifest_for(&def, config, lang)).map_err(|e| AppError::Invalid(e.to_string()))?;
    Ok(Ejected {
        folder: format!("{id}-copia"),
        files: vec![(manifest::MANIFEST_FILE, manifest), (manifest::DEFAULT_ENTRY, html.into_bytes()), (COMMON_CSS_FILE, pages::COMMON_CSS.as_bytes().to_vec())],
    })
}

#[cfg(test)]
mod tests;
