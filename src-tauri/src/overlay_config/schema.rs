//! Esquema de configuración de cada overlay: campos, valores por defecto, rangos y validación.
//!
//! Es la única fuente de verdad: la UI genera el formulario a partir de esto y los overlays reciben
//! la configuración ya completa y validada. Las etiquetas son claves de i18n, no texto.
//!
//! Los textos son [`Str`] (`Cow<'static, str>`): los overlays integrados usan literales y los
//! personalizados (definidos por su manifiesto) pueden construir sus campos en tiempo de ejecución.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::error::{AppError, Result};

/// Texto del esquema: literal en los overlays integrados, propio en los definidos en tiempo de ejecución.
pub type Str = Cow<'static, str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Style,
    Behavior,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FieldKind {
    /// `#RRGGBB`
    Color { default: Str },
    Number { default: f64, min: f64, max: f64, step: f64 },
    /// Lista cerrada: `(valor, clave de i18n)`.
    Select { default: Str, options: Vec<(Str, Str)> },
    Bool { default: bool },
    /// Texto. Sin `max_len`, sin tope; `multiline` admite saltos de línea (y tabuladores).
    #[serde(rename_all = "camelCase")]
    Text {
        default: Str,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_len: Option<usize>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        multiline: bool,
    },
    /// Familia tipográfica: una del sistema o una de la biblioteca de fuentes. El nombre solo admite letras, números,
    /// espacios y guiones (nunca CSS); si la fuente no existe en el equipo, el overlay usa la del sistema.
    Font { default: Str },
    /// Lista de textos de una línea (palabras, mensajes, nombres…). Sin topes salvo los que declare el overlay.
    #[serde(rename_all = "camelCase")]
    List {
        default: Vec<Str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        max_len: Option<usize>,
    },
    /// Archivo elegido por el usuario (imagen, sonido…): HiveBuzz lo copia a los datos del overlay y el valor es su
    /// nombre interno ([`is_asset_name`]), o `""` si no hay ninguno.
    File { accept: Str, extensions: &'static [&'static str] },
}

/// Tipos de archivo de un ajuste `file`: `(accept, extensiones)`. Todas están entre las que sirve el servidor de
/// overlays personalizados.
pub const FILE_ACCEPT: &[(&str, &[&str])] = &[
    ("image", &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif"]),
    ("audio", &["mp3", "ogg", "wav", "m4a"]),
    ("video", &["mp4", "webm"]),
    ("font", &["woff", "woff2", "ttf", "otf"]),
    ("model", &["glb"]),
    (
        "any",
        &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "mp3", "ogg", "wav", "m4a", "mp4", "webm", "woff", "woff2", "ttf", "otf", "json", "txt", "glb", "ktx2", "hdr"],
    ),
];

/// Extensiones de un `accept` de [`FILE_ACCEPT`].
pub fn file_extensions(accept: &str) -> Option<&'static [&'static str]> {
    FILE_ACCEPT.iter().find(|(a, _)| *a == accept).map(|(_, e)| *e)
}

/// Nombre interno de un archivo de ajustes: 32 dígitos hexadecimales, punto y una extensión de `extensions`.
/// Lo genera HiveBuzz al copiar el archivo: nunca es una ruta.
pub fn is_asset_name(name: &str, extensions: &[&str]) -> bool {
    name.split_once('.').is_some_and(|(stem, ext)| {
        stem.len() == 32 && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) && extensions.contains(&ext)
    })
}

/// Texto limpio: sin caracteres de control (salvo salto de línea y tabulador si es multilínea, con `\r\n` → `\n`).
fn clean_text(s: &str, multiline: bool) -> String {
    let s = if multiline { s.replace("\r\n", "\n") } else { s.to_string() };
    s.chars().filter(|c| !c.is_control() || (multiline && matches!(c, '\n' | '\t'))).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub key: Str,
    /// Clave de i18n.
    pub label: Str,
    pub group: Group,
    #[serde(flatten)]
    pub kind: FieldKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayDef {
    pub id: Str,
    /// Clave de i18n.
    pub name: Str,
    /// Número de pantalla si es una pantalla de alertas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screen: Option<usize>,
    pub fields: Vec<FieldDef>,
}

impl FieldDef {
    pub fn default_value(&self) -> Value {
        match &self.kind {
            FieldKind::Color { default } | FieldKind::Select { default, .. } | FieldKind::Text { default, .. } | FieldKind::Font { default } => json!(default),
            FieldKind::Number { default, min, max, step } => number_value(*default, *min, *max, *step),
            FieldKind::Bool { default } => json!(default),
            FieldKind::List { default, .. } => json!(default),
            FieldKind::File { .. } => json!(""),
        }
    }

    /// Como [`Self::normalize`], pero un texto o una lista que no caben son un error en vez de recortarse: es lo que
    /// escribe el usuario ahora y debe saber que no se guardó entero.
    pub fn check(&self, v: &Value) -> Result<Value> {
        let too_long = |max: usize| {
            Err(AppError::coded("overlayConfig.tooLong", format!("«{}»: no puede pasar de {max} caracteres", self.key)).with("max", max.to_string()))
        };
        match &self.kind {
            FieldKind::Text { max_len: Some(max), multiline, .. } => {
                if let Some(s) = v.as_str() {
                    if clean_text(s, *multiline).chars().count() > *max {
                        return too_long(*max);
                    }
                }
            }
            FieldKind::List { max_items, max_len, .. } => {
                if let Some(items) = v.as_array() {
                    let kept: Vec<String> = items.iter().filter_map(Value::as_str).map(|s| clean_text(s, false)).filter(|s| !s.trim().is_empty()).collect();
                    if let Some(max) = max_items.filter(|m| kept.len() > *m) {
                        return Err(AppError::coded("overlayConfig.tooManyItems", format!("«{}»: no puede tener más de {max} elementos", self.key))
                            .with("max", max.to_string()));
                    }
                    if let Some(max) = max_len.filter(|m| kept.iter().any(|s| s.chars().count() > *m)) {
                        return too_long(max);
                    }
                }
            }
            _ => {}
        }
        self.normalize(v)
    }

    /// Comprueba (y normaliza) un valor propuesto. Los números se acotan al rango del campo; los textos y listas
    /// guardados que ya no caben (el overlay bajó su límite) se recortan.
    pub fn normalize(&self, v: &Value) -> Result<Value> {
        let bad = |why: &str| Err(AppError::Invalid(format!("«{}»: {why}", self.key)));
        match &self.kind {
            FieldKind::Color { .. } => match v.as_str() {
                Some(s) if is_hex_color(s) => Ok(json!(s.to_ascii_lowercase())),
                _ => bad("debe ser un color #RRGGBB"),
            },
            FieldKind::Number { min, max, step, .. } => match v.as_f64().filter(|n| n.is_finite()) {
                Some(n) => Ok(number_value(n, *min, *max, *step)),
                None => bad("debe ser un número"),
            },
            FieldKind::Select { options, .. } => match v.as_str() {
                Some(s) if options.iter().any(|(val, _)| val == s) => Ok(json!(s)),
                _ => bad("valor no permitido"),
            },
            FieldKind::Font { .. } => match v.as_str() {
                Some(s) if crate::fonts::is_font_name(s) => Ok(json!(s.trim())),
                _ => bad("nombre de fuente no válido"),
            },
            FieldKind::Bool { .. } => v.as_bool().map(|b| json!(b)).map_or_else(|| bad("debe ser verdadero o falso"), Ok),
            FieldKind::Text { max_len, multiline, .. } => match v.as_str() {
                Some(s) => Ok(json!(clean_text(s, *multiline).chars().take(max_len.unwrap_or(usize::MAX)).collect::<String>())),
                None => bad("debe ser texto"),
            },
            FieldKind::List { max_items, max_len, .. } => match v.as_array() {
                Some(items) => {
                    let mut out = Vec::new();
                    for item in items {
                        let Some(s) = item.as_str() else { return bad("debe ser una lista de textos") };
                        let s: String = clean_text(s, false).chars().take(max_len.unwrap_or(usize::MAX)).collect();
                        if !s.trim().is_empty() {
                            out.push(Value::String(s));
                        }
                    }
                    out.truncate(max_items.unwrap_or(usize::MAX));
                    Ok(Value::Array(out))
                }
                None => bad("debe ser una lista de textos"),
            },
            FieldKind::File { extensions, .. } => match v.as_str() {
                Some(s) if s.is_empty() || is_asset_name(s, extensions) => Ok(json!(s)),
                _ => bad("archivo no válido"),
            },
        }
    }
}

/// Ajusta `n` a la rejilla `min + k·step`, lo acota a `[min, max]` y lo guarda como entero si el
/// campo es entero (así la UI no ve «14.000000001» ni «16.0»).
fn number_value(n: f64, min: f64, max: f64, step: f64) -> Value {
    let snapped = if step > 0.0 { min + ((n - min) / step).round() * step } else { n };
    let clamped = snapped.clamp(min, max);
    if step.fract() == 0.0 && min.fract() == 0.0 {
        #[allow(clippy::cast_possible_truncation)]
        let i = clamped.round() as i64;
        json!(i)
    } else {
        json!((clamped * 1e6).round() / 1e6)
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

impl OverlayDef {
    pub fn field(&self, key: &str) -> Option<&FieldDef> {
        self.fields.iter().find(|f| f.key == key)
    }

    pub fn defaults(&self) -> Map<String, Value> {
        self.fields.iter().map(|f| (f.key.to_string(), f.default_value())).collect()
    }

    /// Valida un parche: claves desconocidas o valores inválidos son un error (nada se aplica).
    pub fn validate_patch(&self, patch: &Map<String, Value>) -> Result<Map<String, Value>> {
        self.patch_with(patch, FieldDef::check)
    }

    /// Como [`validate_patch`](Self::validate_patch) pero para valores ya guardados (perfiles, copias de seguridad):
    /// un texto o una lista que se pasa de su límite (porque el overlay lo bajó después) se recorta en vez de
    /// rechazar todo. Claves desconocidas y tipos incorrectos siguen siendo un error.
    pub fn sanitize_stored(&self, patch: &Map<String, Value>) -> Result<Map<String, Value>> {
        self.patch_with(patch, FieldDef::normalize)
    }

    fn patch_with(&self, patch: &Map<String, Value>, each: impl Fn(&FieldDef, &Value) -> Result<Value>) -> Result<Map<String, Value>> {
        let mut out = Map::new();
        for (k, v) in patch {
            let field = self
                .field(k)
                .ok_or_else(|| AppError::Invalid(format!("opción desconocida para este overlay: «{k}»")))?;
            out.insert(k.clone(), each(field, v)?);
        }
        Ok(out)
    }

    /// Valores por defecto + lo guardado. Lo guardado que ya no sea válido (campo eliminado o
    /// fuera de rango tras una actualización) se ignora en vez de romper el overlay.
    pub fn merged(&self, stored: &Map<String, Value>) -> Map<String, Value> {
        let mut cfg = self.defaults();
        for (k, v) in stored {
            if let Some(Ok(ok)) = self.field(k).map(|f| f.normalize(v)) {
                cfg.insert(k.clone(), ok);
            }
        }
        cfg
    }
}

// ---- Constructores de campos ----------------------------------------------------------------------

const fn field(key: &'static str, label: &'static str, group: Group, kind: FieldKind) -> FieldDef {
    FieldDef { key: Cow::Borrowed(key), label: Cow::Borrowed(label), group, kind }
}

const fn color(key: &'static str, label: &'static str, group: Group, default: &'static str) -> FieldDef {
    field(key, label, group, FieldKind::Color { default: Cow::Borrowed(default) })
}

const fn num(key: &'static str, label: &'static str, group: Group, default: f64, min: f64, max: f64, step: f64) -> FieldDef {
    field(key, label, group, FieldKind::Number { default, min, max, step })
}

const fn boolean(key: &'static str, label: &'static str, group: Group, default: bool) -> FieldDef {
    field(key, label, group, FieldKind::Bool { default })
}

fn select(key: &'static str, label: &'static str, group: Group, default: &'static str, options: &[(&'static str, &'static str)]) -> FieldDef {
    let options = options.iter().map(|(v, l)| (Cow::Borrowed(*v), Cow::Borrowed(*l))).collect();
    field(key, label, group, FieldKind::Select { default: Cow::Borrowed(default), options })
}

const fn text(key: &'static str, label: &'static str, group: Group, default: &'static str, max_len: usize) -> FieldDef {
    field(key, label, group, FieldKind::Text { default: Cow::Borrowed(default), max_len: Some(max_len), multiline: false })
}

const fn font(key: &'static str, label: &'static str, group: Group, default: &'static str) -> FieldDef {
    field(key, label, group, FieldKind::Font { default: Cow::Borrowed(default) })
}

const ANCHORS: &[(&str, &str)] = &[
    ("top-left", "anchor.topLeft"),
    ("top-right", "anchor.topRight"),
    ("bottom-left", "anchor.bottomLeft"),
    ("bottom-right", "anchor.bottomRight"),
    ("center", "anchor.center"),
];

/// Campos de estilo comunes a todos los overlays.
fn common_style(anchor: &'static str, with_background: bool) -> Vec<FieldDef> {
    use Group::Style;
    let mut f = vec![
        font("fontFamily", "field.fontFamily", Style, "Segoe UI"),
        num("fontSize", "field.fontSize", Style, 16.0, 8.0, 120.0, 1.0),
        color("textColor", "field.textColor", Style, "#ffffff"),
        color("accentColor", "field.accentColor", Style, "#ffc113"),
    ];
    if with_background {
        f.push(color("backgroundColor", "field.backgroundColor", Style, "#141418"));
        f.push(num("backgroundOpacity", "field.backgroundOpacity", Style, 82.0, 0.0, 100.0, 1.0));
        f.push(num("borderRadius", "field.borderRadius", Style, 10.0, 0.0, 40.0, 1.0));
    }
    f.push(select("anchor", "field.anchor", Style, anchor, ANCHORS));
    f.push(num("margin", "field.margin", Style, 16.0, 0.0, 200.0, 1.0));
    f.push(num("scale", "field.scale", Style, 100.0, 40.0, 250.0, 5.0));
    f
}

/// Pantallas de alertas que se pueden crear como máximo.
pub const MAX_ALERT_SCREENS: usize = 20;
/// Pantallas de alertas que existen de fábrica.
pub const DEFAULT_ALERT_SCREENS: usize = 5;
/// Id (y canal) de cada pantalla de alertas: la 1 conserva el id histórico `alerts`.
const ALERT_IDS: [&str; MAX_ALERT_SCREENS] = [
    "alerts", "alerts2", "alerts3", "alerts4", "alerts5", "alerts6", "alerts7", "alerts8", "alerts9", "alerts10", "alerts11", "alerts12", "alerts13", "alerts14",
    "alerts15", "alerts16", "alerts17", "alerts18", "alerts19", "alerts20",
];

/// Id de la pantalla de alertas `n` (1 a `MAX_ALERT_SCREENS`).
pub fn alert_screen_id(n: usize) -> Option<&'static str> {
    n.checked_sub(1).and_then(|i| ALERT_IDS.get(i)).copied()
}

/// Número de pantalla de un id de overlay, si es una pantalla de alertas.
pub fn alert_screen_number(id: &str) -> Option<usize> {
    ALERT_IDS.iter().position(|a| *a == id).map(|i| i + 1)
}

/// Una pantalla de alertas. Cada una tiene su URL, su cola y su estilo propios, de modo que varias
/// alertas pueden verse a la vez en sitios distintos. Solo la 1 reacciona sola a los eventos.
fn alerts_def(n: usize) -> OverlayDef {
    use Group::Behavior as B;
    let first = n == 1;
    let mut f = common_style("center", false);
    f.push(num("titleSize", "field.titleSize", Group::Style, 40.0, 12.0, 160.0, 1.0));
    f.push(num("textSize", "field.textSize", Group::Style, 30.0, 10.0, 120.0, 1.0));
    f.push(num("mediaMaxWidth", "field.mediaMaxWidth", Group::Style, 60.0, 10.0, 100.0, 1.0));
    f.push(select("animation", "field.animation", B, "pop", &[("pop", "animation.pop"), ("slide", "animation.slide"), ("fade", "animation.fade")]));
    // Alertas sin reglas: el overlay reacciona solo a estos eventos. Las reglas con la acción
    // «Mostrar alerta» siguen funcionando aparte.
    f.push(boolean("autoGift", "field.autoGift", B, first));
    f.push(num("minCoins", "field.autoMinCoins", B, 1.0, 0.0, 100_000.0, 1.0));
    f.push(boolean("autoFollow", "field.autoFollow", B, first));
    f.push(boolean("autoSubscribe", "field.autoSubscribe", B, first));
    f.push(boolean("autoShare", "field.autoShare", B, false));
    f.push(num("autoDurationSec", "field.autoDurationSec", B, 5.0, 1.0, 60.0, 1.0));
    OverlayDef {
        id: Cow::Borrowed(ALERT_IDS[n - 1]),
        name: Cow::Borrowed(if first { "overlay.alerts" } else { "overlay.alertScreen" }),
        screen: Some(n),
        fields: f,
    }
}

/// Todos los overlays y sus campos (incluidas las pantallas de alertas aún sin crear: el número
/// de las que se muestran lo decide `OverlayConfigService::screens`).
pub fn registry() -> Vec<OverlayDef> {
    let mut all: Vec<OverlayDef> = (1..=MAX_ALERT_SCREENS).map(alerts_def).collect();
    all.extend(other_overlays());
    for def in &mut all {
        def.fields.push(custom_css());
    }
    all
}

/// Clave del CSS propio del usuario: la tienen todos los overlays integrados, al final de «Estilo».
pub const CUSTOM_CSS: &str = "customCss";
/// Largo máximo del CSS propio (caracteres): de sobra para rehacer el aspecto de un overlay entero.
pub const MAX_CUSTOM_CSS: usize = 20_000;

/// CSS propio: la página lo pone como texto de un `<style>` tras su estilo de fábrica (nunca como HTML), y la
/// CSP de los overlays no deja cargar desde él scripts, hojas de estilo ni fuentes de fuera.
const fn custom_css() -> FieldDef {
    field(CUSTOM_CSS, "field.customCss", Group::Style, FieldKind::Text { default: Cow::Borrowed(""), max_len: Some(MAX_CUSTOM_CSS), multiline: true })
}

#[allow(clippy::too_many_lines)]
fn other_overlays() -> Vec<OverlayDef> {
    use Group::Behavior as B;
    vec![
        OverlayDef {
            id: Cow::Borrowed("feed"),
            name: Cow::Borrowed("overlay.feed"),
            screen: None,
            fields: {
                let mut f = common_style("bottom-left", true);
                f.push(num("maxItems", "field.maxItems", B, 12.0, 1.0, 40.0, 1.0));
                f.push(num("lifetimeSec", "field.lifetimeSec", B, 20.0, 0.0, 600.0, 1.0));
                f.push(boolean("showAvatar", "field.showAvatar", B, true));
                f.push(boolean("showChat", "field.showChat", B, true));
                f.push(boolean("showGift", "field.showGift", B, true));
                f.push(boolean("showFollow", "field.showFollow", B, true));
                f.push(boolean("showShare", "field.showShare", B, true));
                f.push(boolean("showSubscribe", "field.showSubscribe", B, true));
                f.push(boolean("showEmote", "field.showEmote", B, false));
                f.push(boolean("showPlatform", "field.showPlatform", B, false));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("chat"),
            name: Cow::Borrowed("overlay.chat"),
            screen: None,
            fields: {
                let mut f = common_style("bottom-left", true);
                f.push(num("width", "field.width", Group::Style, 420.0, 200.0, 1200.0, 10.0));
                f.push(select("nameColor", "field.nameColor", Group::Style, "accent", &[("accent", "nameColor.accent"), ("perUser", "nameColor.perUser")]));
                f.push(num("maxMessages", "field.maxMessages", B, 10.0, 1.0, 40.0, 1.0));
                f.push(num("lifetimeSec", "field.lifetimeSec", B, 0.0, 0.0, 600.0, 1.0));
                f.push(boolean("showAvatar", "field.showAvatar", B, true));
                f.push(boolean("showBadges", "field.showBadges", B, true));
                f.push(boolean("hideCommands", "field.hideCommands", B, true));
                f.push(boolean("showEmotes", "field.showEmotes", B, true));
                f.push(text("hideUsers", "field.hideUsers", B, "", 300));
                f.push(boolean("showPlatform", "field.showPlatform", B, false));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("gifts"),
            name: Cow::Borrowed("overlay.gifts"),
            screen: None,
            fields: {
                let mut f = common_style("top-right", true);
                f.push(num("width", "field.width", Group::Style, 340.0, 200.0, 900.0, 10.0));
                f.push(num("maxItems", "field.maxItems", B, 6.0, 1.0, 30.0, 1.0));
                f.push(num("lifetimeSec", "field.lifetimeSec", B, 30.0, 0.0, 600.0, 1.0));
                f.push(num("minCoins", "field.minCoins", B, 0.0, 0.0, 1_000_000.0, 1.0));
                f.push(boolean("showImage", "field.showGiftImage", B, true));
                f.push(boolean("showAvatar", "field.showAvatar", B, false));
                f.push(boolean("showCoins", "field.showCoins", B, true));
                f.push(boolean("showPlatform", "field.showPlatform", B, false));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("leaderboard"),
            name: Cow::Borrowed("overlay.leaderboard"),
            screen: None,
            fields: {
                let mut f = common_style("top-left", true);
                f.push(num("width", "field.width", Group::Style, 320.0, 200.0, 900.0, 10.0));
                f.push(select("scope", "field.scope", B, "session", &[("session", "scope.session"), ("day", "scope.day"), ("all", "scope.all")]));
                f.push(num("size", "field.boardSize", B, 5.0, 1.0, 15.0, 1.0));
                f.push(text("title", "field.title", B, "Top donadores", 60));
                f.push(boolean("showAvatar", "field.showAvatar", B, true));
                f.push(boolean("showCoins", "field.showCoins", B, true));
                f.push(boolean("medals", "field.medals", B, true));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("likeboard"),
            name: Cow::Borrowed("overlay.likeboard"),
            screen: None,
            fields: {
                let mut f = common_style("top-left", true);
                f.push(num("width", "field.width", Group::Style, 320.0, 200.0, 900.0, 10.0));
                f.push(select("scope", "field.scope", B, "session", &[("session", "scope.session"), ("day", "scope.day")]));
                f.push(num("size", "field.boardSize", B, 5.0, 1.0, 15.0, 1.0));
                f.push(text("title", "field.title", B, "Top likes", 60));
                f.push(boolean("showAvatar", "field.showAvatar", B, true));
                f.push(boolean("showLikes", "field.showLikes", B, true));
                f.push(boolean("medals", "field.medals", B, true));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("goals"),
            name: Cow::Borrowed("overlay.goals"),
            screen: None,
            fields: {
                let mut f = common_style("bottom-right", true);
                f.push(num("width", "field.width", Group::Style, 420.0, 200.0, 1400.0, 10.0));
                f.push(color("trackColor", "field.trackColor", Group::Style, "#3f3f46"));
                f.push(num("barHeight", "field.barHeight", Group::Style, 22.0, 6.0, 80.0, 1.0));
                f.push(text("goalId", "field.goalId", B, "", 80));
                f.push(boolean("showLabel", "field.showLabel", B, true));
                f.push(boolean("showNumbers", "field.showNumbers", B, true));
                f.push(boolean("showPercent", "field.showPercent", B, true));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("timer"),
            name: Cow::Borrowed("overlay.timer"),
            screen: None,
            fields: {
                let mut f = common_style("top-right", true);
                f.push(num("digitSize", "field.digitSize", Group::Style, 64.0, 16.0, 300.0, 1.0));
                f.push(color("lowColor", "field.lowColor", Group::Style, "#ef4444"));
                f.push(text("timerId", "field.timerId", B, "", 80));
                f.push(boolean("showLabel", "field.showLabel", B, true));
                f.push(select("format", "field.timeFormat", B, "auto", &[("auto", "format.auto"), ("hms", "format.hms"), ("ms", "format.ms")]));
                f.push(num("lowSeconds", "field.lowSeconds", B, 60.0, 0.0, 3600.0, 1.0));
                f.push(text("endText", "field.endText", B, "¡Tiempo!", 60));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("counters"),
            name: Cow::Borrowed("overlay.counters"),
            screen: None,
            fields: {
                let mut f = common_style("top-left", true);
                f.push(boolean("showLikes", "field.showLikes", B, true));
                f.push(boolean("showViewers", "field.showViewers", B, true));
                f.push(text("likesLabel", "field.likesLabel", B, "Likes", 30));
                f.push(text("viewersLabel", "field.viewersLabel", B, "Espectadores", 30));
                f.push(select("layout", "field.layout", B, "row", &[("row", "layout.row"), ("column", "layout.column")]));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("wheel"),
            name: Cow::Borrowed("overlay.wheel"),
            screen: None,
            fields: {
                let mut f = common_style("center", false);
                f.push(num("size", "field.wheelSize", Group::Style, 420.0, 200.0, 1000.0, 10.0));
                f.push(color("pointerColor", "field.pointerColor", Group::Style, "#ffffff"));
                f.push(boolean("showWhenIdle", "field.showWhenIdle", B, false));
                f.push(num("resultSec", "field.resultSec", B, 6.0, 1.0, 60.0, 1.0));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("poll"),
            name: Cow::Borrowed("overlay.poll"),
            screen: None,
            fields: {
                let mut f = common_style("top-left", true);
                f.push(num("width", "field.width", Group::Style, 380.0, 220.0, 1000.0, 10.0));
                f.push(color("trackColor", "field.trackColor", Group::Style, "#3f3f46"));
                f.push(num("barHeight", "field.barHeight", Group::Style, 26.0, 10.0, 80.0, 1.0));
                f.push(boolean("showVotes", "field.showVotes", B, true));
                f.push(boolean("showPercent", "field.showPercent", B, true));
                f.push(boolean("showTimer", "field.showTimer", B, true));
                f.push(num("hideAfterSec", "field.hideAfterSec", B, 15.0, 0.0, 600.0, 1.0));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("nowplaying"),
            name: Cow::Borrowed("overlay.nowplaying"),
            screen: None,
            fields: {
                let mut f = common_style("bottom-left", true);
                f.push(num("width", "field.width", Group::Style, 420.0, 220.0, 1000.0, 10.0));
                f.push(num("coverSize", "field.coverSize", Group::Style, 72.0, 32.0, 200.0, 2.0));
                f.push(boolean("showCover", "field.showCover", B, true));
                f.push(boolean("showProgress", "field.showProgress", B, true));
                f.push(boolean("showRequester", "field.showRequester", B, true));
                f.push(boolean("hideWhenPaused", "field.hideWhenPaused", B, false));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("songqueue"),
            name: Cow::Borrowed("overlay.songqueue"),
            screen: None,
            fields: {
                let mut f = common_style("top-left", true);
                f.push(num("width", "field.width", Group::Style, 380.0, 220.0, 1000.0, 10.0));
                f.push(num("coverSize", "field.coverSize", Group::Style, 44.0, 24.0, 120.0, 2.0));
                f.push(text("title", "field.title", B, "Próximas canciones", 60));
                f.push(select("mode", "field.queueMode", B, "always", &[("always", "queueMode.always"), ("onCommand", "queueMode.onCommand")]));
                f.push(num("showSec", "field.queueShowSec", B, 15.0, 3.0, 300.0, 1.0));
                f.push(num("maxItems", "field.maxItems", B, 5.0, 1.0, 10.0, 1.0));
                f.push(boolean("showCover", "field.showCover", B, true));
                f.push(boolean("showRequester", "field.showRequester", B, true));
                f
            },
        },
        OverlayDef {
            id: Cow::Borrowed("jar"),
            name: Cow::Borrowed("overlay.jar"),
            screen: None,
            fields: {
                use Group::Style;
                let mut f = common_style("bottom-left", false);
                f.push(select(
                    "shape",
                    "field.jarShape",
                    Style,
                    "jar",
                    &[("jar", "jarOpt.jar"), ("bottle", "jarOpt.bottle"), ("mug", "jarOpt.mug"), ("heart", "jarOpt.heart"), ("cylinder", "jarOpt.cylinder")],
                ));
                f.push(num("jarSize", "field.jarSize", Style, 320.0, 120.0, 900.0, 10.0));
                f.push(color("liquidColor", "field.liquidColor", Style, "#ffc113"));
                f.push(color("liquidColor2", "field.liquidColor2", Style, "#ff8a00"));
                f.push(color("glassColor", "field.glassColor", Style, "#ffffff"));
                f.push(num("glassOpacity", "field.glassOpacity", Style, 100.0, 0.0, 100.0, 5.0));
                f.push(boolean("showLid", "field.showLid", Style, true));
                f.push(color("lidColor", "field.lidColor", Style, "#ffffff"));
                f.push(boolean("waves", "field.waves", Style, true));
                f.push(boolean("bubbles", "field.bubbles", Style, true));
                f.push(num("fillSpeed", "field.fillSpeed", Style, 0.9, 0.1, 5.0, 0.1));
                f.push(text("title", "field.jarTitle", Style, "", 40));
                f.push(select("labelPosition", "field.labelPosition", Style, "below", &[("below", "jarOpt.below"), ("above", "jarOpt.above")]));
                f.push(boolean("showPercent", "field.showPercent", Style, false));
                f.push(select("source", "field.jarSource", B, "own", &[("own", "jarOpt.own"), ("goal", "jarOpt.goal")]));
                f.push(num("target", "field.jarTarget", B, 10_000.0, 1.0, 1_000_000_000.0, 1.0));
                f.push(select("onFull", "field.onFull", B, "keep", &[("keep", "jarOpt.keep"), ("reset", "jarOpt.reset")]));
                f.push(select("fullEffect", "field.fullEffect", B, "pulse", &[("pulse", "jarOpt.pulse"), ("confetti", "jarOpt.confetti"), ("none", "jarOpt.none")]));
                f.push(text("goalId", "field.jarGoalId", B, "", 80));
                f.push(boolean("showGoal", "field.showGoalNumbers", B, true));
                f.push(boolean("showUsd", "field.showUsd", B, true));
                f.push(num("usdPerCoin", "field.usdPerCoin", B, 0.005, 0.0, 1.0, 0.0005));
                f.push(text("currencySymbol", "field.currencySymbol", B, "$", 4));
                f.push(boolean("dropGifts", "field.dropGifts", B, true));
                f.push(select("dropMode", "field.dropMode", B, "gift", &[("gift", "jarOpt.dropGift"), ("coin", "jarOpt.dropCoin")]));
                f.push(num("dropSize", "field.dropSize", B, 15.0, 5.0, 40.0, 1.0));
                f.push(num("minCoins", "field.minCoins", B, 1.0, 0.0, 1_000_000.0, 1.0));
                f
            },
        },
    ]
}

pub fn find(id: &str) -> Option<OverlayDef> {
    registry().into_iter().find(|d| d.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn registry_ids_are_unique_and_known() {
        let defs = registry();
        let ids: Vec<&str> = defs.iter().map(|d| d.id.as_ref()).collect();
        let (alerts, rest): (Vec<&str>, Vec<&str>) = ids.iter().copied().partition(|i| i.starts_with("alerts"));
        assert_eq!(alerts.len(), MAX_ALERT_SCREENS);
        assert_eq!(rest, ["feed", "chat", "gifts", "leaderboard", "likeboard", "goals", "timer", "counters", "wheel", "poll", "nowplaying", "songqueue", "jar"]);
        assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
    }

    #[test]
    fn every_built_in_overlay_has_custom_css_last_in_style() {
        for d in registry() {
            let last = d.fields.last().expect("campos");
            assert_eq!((last.key.as_ref(), last.group), (CUSTOM_CSS, Group::Style), "{}", d.id);
            assert_eq!(last.default_value(), json!(""));
            let css = ".hb-card {\n\tborder: 0;\r\n}";
            assert_eq!(last.normalize(&json!(css)).expect("css"), json!(".hb-card {\n\tborder: 0;\n}"));
            let typed = json!({ CUSTOM_CSS: "a".repeat(MAX_CUSTOM_CSS + 1) });
            assert!(d.validate_patch(typed.as_object().expect("obj")).is_err(), "{}", d.id);
        }
    }

    #[test]
    fn field_keys_are_unique_within_each_overlay() {
        for d in registry() {
            let keys: Vec<&str> = d.fields.iter().map(|f| f.key.as_ref()).collect();
            assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len(), "{}", d.id);
        }
    }

    #[test]
    fn every_default_passes_its_own_validation_unchanged() {
        for d in registry() {
            for f in &d.fields {
                let dv = f.default_value();
                assert_eq!(f.normalize(&dv).expect(&f.key), dv, "{}.{}", d.id, f.key);
            }
        }
    }

    #[test]
    fn defaults_cover_every_field() {
        for d in registry() {
            assert_eq!(d.defaults().len(), d.fields.len(), "{}", d.id);
        }
    }

    #[test]
    fn numbers_are_clamped_and_integers_stay_integers() {
        let d = find("chat").expect("chat");
        let patch = d.validate_patch(json!({"fontSize": 9999, "maxMessages": -5, "scale": 101}).as_object().expect("obj")).expect("ok");
        assert_eq!(patch["fontSize"], json!(120));
        assert_eq!(patch["maxMessages"], json!(1));
        assert_eq!(patch["scale"], json!(100), "se redondea al entero más cercano para campos enteros");
    }

    #[test]
    fn colors_must_be_hex_and_are_lowercased() {
        let d = find("chat").expect("chat");
        let ok = d.validate_patch(json!({"textColor": "#FFAA00"}).as_object().expect("obj")).expect("ok");
        assert_eq!(ok["textColor"], json!("#ffaa00"));
        for bad in [json!("red"), json!("#fff"), json!("#gggggg"), json!("url(javascript:x)"), json!(5), json!("#ffaa00;}body{display:none")] {
            assert!(d.validate_patch(json!({"textColor": bad}).as_object().expect("obj")).is_err(), "{bad}");
        }
    }

    #[test]
    fn selects_only_accept_listed_values() {
        let d = find("chat").expect("chat");
        assert!(d.validate_patch(json!({"anchor": "center"}).as_object().expect("obj")).is_ok());
        assert!(d.validate_patch(json!({"anchor": "diagonal"}).as_object().expect("obj")).is_err());
        assert!(d.validate_patch(json!({"fontFamily": "Papyrus; background:url(x)"}).as_object().expect("obj")).is_err());
    }

    #[test]
    fn font_family_accepts_library_fonts_but_never_css() {
        let d = find("chat").expect("chat");
        for ok in ["Segoe UI", "Press Start 2P", "Open Sans", "Anton-Regular"] {
            assert!(d.validate_patch(json!({"fontFamily": ok}).as_object().expect("obj")).is_ok(), "{ok}");
        }
        for bad in ["", "a\"b", "a'b", "x}body{display:none", "url(http://x)", "a;b"] {
            assert!(d.validate_patch(json!({"fontFamily": bad}).as_object().expect("obj")).is_err(), "{bad}");
        }
        assert!(d.validate_patch(json!({"fontFamily": 5}).as_object().expect("obj")).is_err(), "un número no es una fuente");
    }

    #[test]
    fn unknown_keys_and_wrong_types_are_rejected_without_partial_application() {
        let d = find("chat").expect("chat");
        assert!(d.validate_patch(json!({"nope": 1}).as_object().expect("obj")).is_err());
        assert!(d.validate_patch(json!({"showAvatar": "si"}).as_object().expect("obj")).is_err());
        assert!(d.validate_patch(json!({"fontSize": "grande"}).as_object().expect("obj")).is_err());
        assert!(d.validate_patch(json!({"fontSize": 20, "textColor": "malo"}).as_object().expect("obj")).is_err());
    }

    #[test]
    fn text_over_its_length_is_an_error_when_typed_and_a_cut_when_stored() {
        let d = find("leaderboard").expect("lb");
        let long = "x".repeat(200);
        // Lo que escribe el usuario: error (sabe que no se guardaría entero), no un recorte silencioso.
        match d.validate_patch(json!({"title": format!("Top\n{long}")}).as_object().expect("obj")) {
            Err(AppError::Coded { code, .. }) => assert_eq!(code, "overlayConfig.tooLong"),
            other => panic!("se esperaba un error: {other:?}"),
        }
        let p = d.validate_patch(json!({"title": "Top\nhoy"}).as_object().expect("obj")).expect("ok");
        assert_eq!(p["title"], json!("Tophoy"), "sin caracteres de control");
        // Lo ya guardado que no cabe (p. ej. el límite bajó en una versión nueva) se recorta.
        let m = d.merged(json!({"title": long}).as_object().expect("obj"));
        assert_eq!(m["title"].as_str().expect("str").chars().count(), 60);
        // Al aplicar un perfil o restaurar una copia, igual: se recorta en vez de rechazarlo todo.
        let s = d.sanitize_stored(json!({"title": long}).as_object().expect("obj")).expect("se recorta");
        assert_eq!(s["title"].as_str().expect("str").chars().count(), 60);
        assert!(d.sanitize_stored(json!({"nope": 1}).as_object().expect("obj")).is_err(), "claves desconocidas, no");
        assert!(d.sanitize_stored(json!({"title": 5}).as_object().expect("obj")).is_err(), "tipos incorrectos, no");
    }

    #[test]
    fn merged_ignores_stale_or_invalid_stored_values() {
        let d = find("chat").expect("chat");
        let stored = json!({"fontSize": 30, "removedField": 1, "textColor": "no-es-color", "anchor": "mars"});
        let m = d.merged(stored.as_object().expect("obj"));
        assert_eq!(m["fontSize"], json!(30));
        assert_eq!(m["textColor"], json!("#ffffff"), "color inválido → por defecto");
        assert_eq!(m["anchor"], json!("bottom-left"));
        assert!(!m.contains_key("removedField"));
        assert_eq!(m.len(), d.fields.len());
    }

    #[test]
    fn schema_serializes_with_flat_kind_for_the_ui() {
        let d = find("chat").expect("chat");
        let v = serde_json::to_value(d.field("fontSize").expect("f")).expect("json");
        assert_eq!(v["kind"], "number");
        assert_eq!(v["min"], 8.0);
        assert_eq!(v["group"], "style");
        assert_eq!(v["label"], "field.fontSize");
        let sel = serde_json::to_value(d.field("anchor").expect("f")).expect("json");
        assert_eq!(sel["kind"], "select");
        assert!(sel["options"].as_array().expect("arr").len() >= 5);
    }

    #[test]
    fn a_definition_built_at_runtime_validates_and_serializes_like_a_builtin_one() {
        let owned = |s: &str| -> Str { Cow::Owned(s.to_string()) };
        let d = OverlayDef {
            id: owned("custom-1"),
            name: owned("Árbol de donadores"),
            screen: None,
            fields: vec![
                FieldDef { key: owned("lightColor"), label: owned("Color de luces"), group: Group::Style, kind: FieldKind::Color { default: owned("#FFD700") } },
                FieldDef {
                    key: owned("style"),
                    label: owned("Estilo"),
                    group: Group::Behavior,
                    kind: FieldKind::Select { default: owned("clasico"), options: vec![(owned("clasico"), owned("Clásico")), (owned("neon"), owned("Neón"))] },
                },
            ],
        };
        assert_eq!(d.defaults()["style"], json!("clasico"));
        let ok = d.validate_patch(json!({"lightColor": "#AABBCC", "style": "neon"}).as_object().expect("obj")).expect("ok");
        assert_eq!((ok["lightColor"].clone(), ok["style"].clone()), (json!("#aabbcc"), json!("neon")));
        assert!(d.validate_patch(json!({"style": "otro"}).as_object().expect("obj")).is_err());
        let v = serde_json::to_value(&d).expect("json");
        assert_eq!(v["id"], "custom-1");
        assert_eq!(v["fields"][1]["options"], json!([["clasico", "Clásico"], ["neon", "Neón"]]));
    }

    #[test]
    fn alert_screens_are_numbered_and_only_the_first_reacts_to_events() {
        assert_eq!(alert_screen_id(1), Some("alerts"));
        assert_eq!(alert_screen_id(6), Some("alerts6"));
        assert_eq!(alert_screen_id(0), None);
        assert_eq!(alert_screen_id(MAX_ALERT_SCREENS + 1), None);
        assert_eq!(alert_screen_number("alerts12"), Some(12));
        assert_eq!(alert_screen_number("chat"), None);
        let one = find("alerts").expect("1").defaults();
        let two = find("alerts2").expect("2").defaults();
        assert_eq!((one["autoGift"].clone(), two["autoGift"].clone()), (json!(true), json!(false)));
        assert_eq!(find("alerts3").expect("3").screen, Some(3));
        assert_eq!(find("chat").expect("chat").screen, None);
    }
}
