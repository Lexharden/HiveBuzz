//! Overlays personalizados: páginas HTML/JS que el usuario importa (`.html` o paquete `.hbo`) o vincula desde una
//! carpeta suya, y que HiveBuzz sirve en un puerto aparte con un token propio por overlay. Solo reciben datos
//! públicos del directo (eventos y canales de [`manifest::PUBLIC_CHANNELS`]) y guardan su propio estado; no pueden
//! disparar reglas ni usar la API local.

pub mod eject;
pub mod manifest;
pub mod package;
pub mod service;

use serde::{Deserialize, Serialize};

/// Prefijo de los ids internos (`custom-<uuid>`); nunca coincide con el de un overlay integrado.
pub const ID_PREFIX: &str = "custom-";
/// Carpeta (junto a la de los importados) con los datos de cada overlay, importado o vinculado:
/// `custom-overlays-data/<id>/files/` (lo que guarda la página con `HB.files`) y `…/assets/` (archivos de sus ajustes).
pub const DATA_DIR: &str = "custom-overlays-data";

/// Id nuevo: `custom-` + 32 dígitos hexadecimales.
pub fn new_id() -> String {
    format!("{ID_PREFIX}{}", uuid::Uuid::new_v4().simple())
}

/// `custom-` + 32 dígitos hexadecimales: lo único que se usa como nombre de carpeta en el almacén.
pub fn is_valid_id(id: &str) -> bool {
    id.strip_prefix(ID_PREFIX).is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Token de URL bien formado (64 dígitos hexadecimales en minúscula, como los de `secrets::generate_token`).
pub fn is_valid_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Cómo llegó el overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Copiado a la carpeta de datos de HiveBuzz (`custom-overlays/<id>/`).
    Imported,
    /// Servido desde una carpeta del usuario (modo desarrollo: se recarga al guardar).
    Linked,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Imported => "imported",
            Self::Linked => "linked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "imported" => Some(Self::Imported),
            "linked" => Some(Self::Linked),
            _ => None,
        }
    }
}

/// Fila guardada de un overlay personalizado. `manifest` es el JSON de un [`manifest::Manifest`] ya validado (la
/// última versión buena: en una carpeta vinculada puede haber cambios posteriores con errores).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomOverlayRow {
    pub id: String,
    pub token: String,
    pub source: Source,
    /// Carpeta vinculada (solo `Source::Linked`).
    pub path: Option<String>,
    pub manifest: String,
    pub created_ms: i64,
    pub updated_ms: i64,
}
