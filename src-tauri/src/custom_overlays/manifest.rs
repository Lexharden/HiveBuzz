//! Manifiesto de un overlay personalizado: qué es, qué eventos y canales escucha y qué ajustes ofrece.
//!
//! Puede ir en `manifest.json` (carpeta o paquete `.hbo`) o incrustado en el propio HTML:
//!
//! ```html
//! <script type="application/json" id="hb-manifest">{ "sdk": 1, "name": "Mi overlay" }</script>
//! ```
//!
//! Un HTML sin manifiesto también vale: se usa su `<title>` como nombre, recibe todos los eventos y no tiene ajustes.
//! Lo que llega del creador se valida entero ([`parse`]); lo guardado en la base de datos ya es un [`Manifest`] válido.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, Result};
use crate::events::EventType;
use crate::overlay_config::schema::{FieldDef, FieldKind, Group, OverlayDef};

/// Versión del SDK que entiende esta versión de HiveBuzz.
pub const SDK_VERSION: u64 = 1;
/// Página de entrada por defecto (y la única en un overlay de un solo archivo).
pub const DEFAULT_ENTRY: &str = "index.html";
/// Nombre del manifiesto dentro de una carpeta o paquete.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Tamaño máximo del manifiesto.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// Ajustes que puede declarar un overlay.
pub const MAX_SETTINGS: usize = 40;
const MAX_OPTIONS: usize = 50;
const MAX_LANGS: usize = 10;
const MAX_NAME: usize = 60;
const MAX_LABEL: usize = 80;
const MAX_SHORT: usize = 40;
const MAX_DESCRIPTION: usize = 300;
const MAX_TEXT_LEN: usize = 500;
const DEFAULT_TEXT_LEN: usize = 100;
const MAX_SIZE: (u32, u32) = (7680, 4320);

/// Canales de HiveBuzz que un overlay personalizado puede escuchar: estado público del directo. No están, a
/// propósito, la configuración de otros overlays (`config:*`), las alertas (llevan rutas del servidor principal) ni
/// las fuentes de la biblioteca (un overlay personalizado trae las suyas).
pub const PUBLIC_CHANNELS: &[&str] = &["leaderboard", "likeboard", "goals", "timer", "counters", "jar", "poll", "wheel", "nowplaying", "songqueue"];

/// Texto escrito por el creador: uno solo o uno por idioma (`{"es": "…", "en": "…"}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Localized {
    Text(String),
    ByLang(BTreeMap<String, String>),
}

impl Localized {
    /// El texto en `lang`; si no está, en español, en inglés o el primero que haya.
    pub fn resolve(&self, lang: &str) -> &str {
        match self {
            Self::Text(s) => s,
            Self::ByLang(m) => m.get(lang).or_else(|| m.get("es")).or_else(|| m.get("en")).or_else(|| m.values().next()).map_or("", String::as_str),
        }
    }

    fn validated(self, what: &str, max: usize) -> Result<Self> {
        match self {
            Self::Text(s) => Ok(Self::Text(clean_text(&s, what, max)?)),
            Self::ByLang(m) => {
                if m.is_empty() || m.len() > MAX_LANGS {
                    return Err(bad(format!("«{what}» debe tener entre 1 y {MAX_LANGS} idiomas")));
                }
                let mut out = BTreeMap::new();
                for (lang, text) in m {
                    if !is_lang_code(&lang) {
                        return Err(bad(format!("«{what}»: código de idioma no válido «{}»", shorten(&lang))));
                    }
                    out.insert(lang, clean_text(&text, what, max)?);
                }
                Ok(Self::ByLang(out))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Subscribe {
    /// Tipos de evento que recibe. `None` = todos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<EventType>>,
    /// Canales de [`PUBLIC_CHANNELS`] que recibe.
    #[serde(default)]
    pub channels: Vec<String>,
}

/// Tipo y límites de un ajuste (ya validados).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SettingKind {
    Color { default: String },
    Number { default: f64, min: f64, max: f64, step: f64 },
    Select { default: String, options: Vec<(String, Localized)> },
    Bool { default: bool },
    #[serde(rename_all = "camelCase")]
    Text { default: String, max_len: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub key: String,
    pub label: Localized,
    pub group: Group,
    #[serde(flatten)]
    pub kind: SettingKind,
}

/// Manifiesto validado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub sdk: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub entry: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    #[serde(default)]
    pub subscribe: Subscribe,
    #[serde(default)]
    pub settings: Vec<Setting>,
}

impl Manifest {
    /// Manifiesto de un HTML que no trae uno: su título, todos los eventos, ningún canal ni ajuste.
    pub fn fallback(title: Option<String>) -> Self {
        let name = title.and_then(|t| clean_text(&t, "name", MAX_NAME).ok()).unwrap_or_else(|| "Overlay".to_string());
        Self {
            sdk: SDK_VERSION,
            name,
            version: None,
            author: None,
            description: None,
            entry: DEFAULT_ENTRY.to_string(),
            size: None,
            subscribe: Subscribe::default(),
            settings: Vec::new(),
        }
    }

    /// ¿Recibe este tipo de evento?
    pub fn wants_event(&self, ty: EventType) -> bool {
        self.subscribe.events.as_ref().is_none_or(|list| list.contains(&ty))
    }

    /// ¿Recibe este canal?
    pub fn wants_channel(&self, channel: &str) -> bool {
        self.subscribe.channels.iter().any(|c| c == channel)
    }

    /// El esquema de ajustes como un overlay más (lo usan la validación de la configuración y el formulario de la UI).
    /// Las etiquetas salen ya en `lang`: son texto del creador, no claves de i18n.
    pub fn to_def(&self, id: &str, lang: &str) -> OverlayDef {
        OverlayDef {
            id: Cow::Owned(id.to_string()),
            name: Cow::Owned(self.name.clone()),
            screen: None,
            fields: self.settings.iter().map(|s| s.to_field(lang)).collect(),
        }
    }
}

impl Setting {
    fn to_field(&self, lang: &str) -> FieldDef {
        let owned = |s: &str| Cow::Owned(s.to_string());
        let kind = match &self.kind {
            SettingKind::Color { default } => FieldKind::Color { default: owned(default) },
            SettingKind::Number { default, min, max, step } => FieldKind::Number { default: *default, min: *min, max: *max, step: *step },
            SettingKind::Select { default, options } => FieldKind::Select {
                default: owned(default),
                options: options.iter().map(|(v, l)| (owned(v), owned(l.resolve(lang)))).collect(),
            },
            SettingKind::Bool { default } => FieldKind::Bool { default: *default },
            SettingKind::Text { default, max_len } => FieldKind::Text { default: owned(default), max_len: *max_len },
        };
        FieldDef { key: owned(&self.key), label: owned(self.label.resolve(lang)), group: self.group, kind }
    }
}

// ---- Lo que escribe el creador ----------------------------------------------------------------------

/// Manifiesto tal como llega. Los campos desconocidos del nivel superior se ignoran (un manifiesto de una versión
/// futura del SDK debe poder leerse para decir que hace falta actualizar); en los ajustes, no.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawManifest {
    sdk: Option<u64>,
    name: Option<String>,
    version: Option<String>,
    author: Option<String>,
    description: Option<String>,
    entry: Option<String>,
    size: Option<Size>,
    #[serde(default)]
    subscribe: RawSubscribe,
    #[serde(default)]
    settings: Vec<RawSetting>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawSubscribe {
    events: Option<Vec<EventType>>,
    #[serde(default)]
    channels: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawSetting {
    key: String,
    label: Option<Localized>,
    kind: String,
    group: Option<Group>,
    default: Option<Value>,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    options: Option<Vec<RawOption>>,
    max_len: Option<usize>,
}

/// Opción de una lista: `["valor", "Etiqueta"]`, `["valor", {"es": …}]` o solo `"valor"`.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawOption {
    Pair(String, Localized),
    Plain(String),
}

/// Lee y valida un manifiesto en JSON.
pub fn parse(json: &str) -> Result<Manifest> {
    if json.len() > MAX_MANIFEST_BYTES {
        return Err(bad(format!("el manifiesto supera los {} KB", MAX_MANIFEST_BYTES / 1024)));
    }
    let raw: RawManifest = serde_json::from_str(json).map_err(|e| bad(e.to_string()))?;
    validate(raw)
}

/// Manifiesto de un overlay de un solo archivo: el incrustado o, si no hay, uno a partir del `<title>`.
/// La entrada es siempre el propio archivo.
pub fn from_html(html: &str) -> Result<Manifest> {
    let mut m = match embedded(html) {
        Some(json) => parse(json)?,
        None => Manifest::fallback(title(html)),
    };
    m.entry = DEFAULT_ENTRY.to_string();
    Ok(m)
}

fn validate(raw: RawManifest) -> Result<Manifest> {
    let sdk = raw.sdk.ok_or_else(|| bad("falta «sdk»"))?;
    if sdk > SDK_VERSION {
        return Err(AppError::coded("customOverlay.newerSdk", format!("este overlay necesita una versión más nueva de HiveBuzz (SDK {sdk})")).with("sdk", sdk.to_string()));
    }
    if sdk == 0 {
        return Err(bad("«sdk» debe ser 1"));
    }
    let name = clean_text(raw.name.as_deref().ok_or_else(|| bad("falta «name»"))?, "name", MAX_NAME)?;
    let optional = |v: Option<String>, what: &str, max: usize| v.map(|s| clean_text(&s, what, max)).transpose();
    let entry = match raw.entry {
        Some(e) => {
            let e = e.trim().replace('\\', "/");
            let html = std::path::Path::new(&e).extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("html") || x.eq_ignore_ascii_case("htm"));
            if super::package::safe_rel_path(&e).is_none() || !html {
                return Err(bad(format!("«entry» debe ser una página .html dentro del overlay («{}»)", shorten(&e))));
            }
            e
        }
        None => DEFAULT_ENTRY.to_string(),
    };
    if let Some(s) = raw.size {
        if s.width == 0 || s.height == 0 || s.width > MAX_SIZE.0 || s.height > MAX_SIZE.1 {
            return Err(bad(format!("«size» debe estar entre 1×1 y {}×{}", MAX_SIZE.0, MAX_SIZE.1)));
        }
    }
    let mut channels = Vec::new();
    for c in raw.subscribe.channels {
        if !PUBLIC_CHANNELS.contains(&c.as_str()) {
            return Err(bad(format!("canal desconocido «{}» (disponibles: {})", shorten(&c), PUBLIC_CHANNELS.join(", "))));
        }
        if !channels.contains(&c) {
            channels.push(c);
        }
    }
    let events = raw.subscribe.events.map(|list| {
        let mut out: Vec<EventType> = Vec::new();
        for e in list {
            if !out.contains(&e) {
                out.push(e);
            }
        }
        out
    });
    if raw.settings.len() > MAX_SETTINGS {
        return Err(bad(format!("demasiados ajustes (máximo {MAX_SETTINGS})")));
    }
    let mut keys = HashSet::new();
    let mut settings = Vec::with_capacity(raw.settings.len());
    for s in raw.settings {
        let setting = validate_setting(s)?;
        if !keys.insert(setting.key.clone()) {
            return Err(bad(format!("el ajuste «{}» está repetido", setting.key)));
        }
        settings.push(setting);
    }
    Ok(Manifest {
        sdk,
        name,
        version: optional(raw.version, "version", MAX_SHORT)?,
        author: optional(raw.author, "author", MAX_SHORT)?,
        description: optional(raw.description, "description", MAX_DESCRIPTION)?,
        entry,
        size: raw.size,
        subscribe: Subscribe { events, channels },
        settings,
    })
}

fn validate_setting(s: RawSetting) -> Result<Setting> {
    if !is_setting_key(&s.key) {
        return Err(bad(format!("clave de ajuste no válida «{}» (letra inicial, luego letras, números o «_», máximo 40)", shorten(&s.key))));
    }
    let key = s.key;
    let at = |why: &str| bad(format!("ajuste «{key}»: {why}"));
    let label = match s.label {
        Some(l) => l.validated(&format!("{key}.label"), MAX_LABEL)?,
        None => Localized::Text(key.clone()),
    };
    let not_for_kind = |present: bool, what: &str| if present { Err(at(&format!("«{what}» no corresponde a este tipo"))) } else { Ok(()) };
    let kind = match s.kind.as_str() {
        "color" => {
            not_for_kind(s.min.is_some() || s.max.is_some() || s.step.is_some(), "min/max/step")?;
            not_for_kind(s.options.is_some(), "options")?;
            not_for_kind(s.max_len.is_some(), "maxLen")?;
            let default = match &s.default {
                None => "#ffffff".to_string(),
                Some(Value::String(c)) if is_hex_color(c) => c.to_ascii_lowercase(),
                Some(_) => return Err(at("«default» debe ser un color #RRGGBB")),
            };
            SettingKind::Color { default }
        }
        "number" => {
            not_for_kind(s.options.is_some(), "options")?;
            not_for_kind(s.max_len.is_some(), "maxLen")?;
            let (min, max) = (s.min.unwrap_or(0.0), s.max.unwrap_or(100.0));
            let step = s.step.unwrap_or(1.0);
            if !(min.is_finite() && max.is_finite() && step.is_finite()) || min >= max || step <= 0.0 || step > max - min {
                return Err(at("«min» debe ser menor que «max» y «step» positivo y no mayor que el rango"));
            }
            let default = match &s.default {
                None => min,
                Some(v) => v.as_f64().filter(|n| n.is_finite() && (min..=max).contains(n)).ok_or_else(|| at("«default» debe ser un número dentro de [min, max]"))?,
            };
            let k = (default - min) / step;
            if (k - k.round()).abs() > 1e-9 {
                return Err(at("«default» no encaja con «step» (debe ser min + n·step)"));
            }
            SettingKind::Number { default, min, max, step }
        }
        "select" => {
            not_for_kind(s.min.is_some() || s.max.is_some() || s.step.is_some(), "min/max/step")?;
            not_for_kind(s.max_len.is_some(), "maxLen")?;
            let raw = s.options.ok_or_else(|| at("falta «options»"))?;
            if raw.is_empty() || raw.len() > MAX_OPTIONS {
                return Err(at(&format!("«options» debe tener entre 1 y {MAX_OPTIONS} valores")));
            }
            let mut options: Vec<(String, Localized)> = Vec::with_capacity(raw.len());
            for o in raw {
                let (value, label) = match o {
                    RawOption::Pair(v, l) => (v, Some(l)),
                    RawOption::Plain(v) => (v, None),
                };
                let value = clean_text(&value, &format!("{key}.options"), MAX_SHORT * 2)?;
                if options.iter().any(|(v, _)| *v == value) {
                    return Err(at(&format!("la opción «{value}» está repetida")));
                }
                let label = match label {
                    Some(l) => l.validated(&format!("{key}.options"), MAX_LABEL)?,
                    None => Localized::Text(value.clone()),
                };
                options.push((value, label));
            }
            let default = match &s.default {
                None => options[0].0.clone(),
                Some(Value::String(d)) if options.iter().any(|(v, _)| v == d) => d.clone(),
                Some(_) => return Err(at("«default» debe ser uno de los valores de «options»")),
            };
            SettingKind::Select { default, options }
        }
        "bool" => {
            not_for_kind(s.min.is_some() || s.max.is_some() || s.step.is_some(), "min/max/step")?;
            not_for_kind(s.options.is_some(), "options")?;
            not_for_kind(s.max_len.is_some(), "maxLen")?;
            let default = match &s.default {
                None => false,
                Some(v) => v.as_bool().ok_or_else(|| at("«default» debe ser true o false"))?,
            };
            SettingKind::Bool { default }
        }
        "text" => {
            not_for_kind(s.min.is_some() || s.max.is_some() || s.step.is_some(), "min/max/step")?;
            not_for_kind(s.options.is_some(), "options")?;
            let max_len = s.max_len.unwrap_or(DEFAULT_TEXT_LEN);
            if max_len == 0 || max_len > MAX_TEXT_LEN {
                return Err(at(&format!("«maxLen» debe estar entre 1 y {MAX_TEXT_LEN}")));
            }
            let default = match &s.default {
                None => String::new(),
                Some(Value::String(t)) if t.chars().count() <= max_len && !t.chars().any(char::is_control) => t.clone(),
                Some(_) => return Err(at("«default» debe ser texto de una línea que no pase de «maxLen»")),
            };
            SettingKind::Text { default, max_len }
        }
        other => return Err(at(&format!("tipo desconocido «{}» (color, number, select, bool o text)", shorten(other)))),
    };
    let setting = Setting { key: key.clone(), label, group: s.group.unwrap_or(Group::Behavior), kind };
    // El valor por defecto debe pasar la misma validación que los valores que guarde el usuario, sin cambiar.
    let field = setting.to_field("es");
    let dv = field.default_value();
    if field.normalize(&dv).ok().as_ref() != Some(&dv) {
        return Err(at("«default» no encaja con «step»"));
    }
    Ok(setting)
}

// ---- Lectura del HTML -------------------------------------------------------------------------------

/// JSON del `<script type="application/json" id="hb-manifest">` del HTML, si lo hay.
pub fn embedded(html: &str) -> Option<&str> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(rel) = lower[from..].find("<script") {
        let start = from + rel;
        let tag_end = start + lower[start..].find('>')?;
        let tag = &lower[start..tag_end];
        let body_start = tag_end + 1;
        let body_end = body_start + lower[body_start..].find("</script")?;
        if has_attr(tag, "id", "hb-manifest") {
            return Some(html[body_start..body_end].trim());
        }
        from = body_end;
    }
    None
}

/// Texto del `<title>`, si lo hay.
pub fn title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open = lower.find("<title")?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find("</title")?;
    let t = decode_basic_entities(html[start..end].trim());
    (!t.is_empty()).then_some(t)
}

/// `true` si la etiqueta (en minúsculas) tiene `name="value"` (con comillas dobles, simples o sin ellas).
fn has_attr(tag: &str, name: &str, value: &str) -> bool {
    [format!("{name}=\"{value}\""), format!("{name}='{value}'"), format!("{name}={value}")].iter().any(|needle| {
        tag.match_indices(needle.as_str()).any(|(i, _)| {
            let before_ok = tag[..i].ends_with(|c: char| c.is_ascii_whitespace());
            let after = &tag[i + needle.len()..];
            let after_ok = after.is_empty() || after.starts_with(|c: char| c.is_ascii_whitespace() || c == '/');
            before_ok && after_ok
        })
    })
}

fn decode_basic_entities(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

// ---- Utilidades ---------------------------------------------------------------------------------------

fn bad(detail: impl Into<String>) -> AppError {
    let detail = detail.into();
    AppError::coded("customOverlay.badManifest", format!("manifiesto no válido: {detail}")).with("detail", detail)
}

/// Texto de una línea, sin caracteres de control, recortado y no vacío.
fn clean_text(s: &str, what: &str, max: usize) -> Result<String> {
    let t: String = s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if t.is_empty() {
        return Err(bad(format!("«{what}» no puede estar vacío")));
    }
    if t.chars().count() > max {
        return Err(bad(format!("«{what}» no puede pasar de {max} caracteres")));
    }
    Ok(t)
}

fn shorten(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(40).collect()
}

fn is_setting_key(k: &str) -> bool {
    let mut chars = k.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && k.len() <= 40 && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_lang_code(l: &str) -> bool {
    let (base, region) = l.split_once('-').map_or((l, None), |(b, r)| (b, Some(r)));
    base.len() == 2 && base.chars().all(|c| c.is_ascii_lowercase()) && region.is_none_or(|r| r.len() == 2 && r.chars().all(|c| c.is_ascii_alphabetic()))
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests;
