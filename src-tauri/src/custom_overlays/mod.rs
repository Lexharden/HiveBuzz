//! Overlays personalizados: páginas HTML/JS que el usuario importa (`.html` o paquete `.hbo`) o vincula desde una
//! carpeta suya, y que HiveBuzz sirve en un puerto aparte con un token propio por overlay. Solo reciben datos
//! públicos del directo (eventos y canales de [`manifest::PUBLIC_CHANNELS`]) y guardan su propio estado; no pueden
//! disparar reglas ni usar la API local.

pub mod manifest;
pub mod package;
pub mod service;

use serde::{Deserialize, Serialize};

/// Prefijo de los ids internos (`custom-<uuid>`); nunca coincide con el de un overlay integrado.
pub const ID_PREFIX: &str = "custom-";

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
