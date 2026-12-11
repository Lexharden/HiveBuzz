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
//!
//! **Sin topes de contenido**: ni de longitud de los textos, ni de número de ajustes, opciones o idiomas. Se valida la
//! forma (claves, tipos, colores, rangos), no la cantidad. Lo único acotado es el tamaño del JSON en memoria
//! ([`MAX_MANIFEST_BYTES`]), una guarda técnica que ningún manifiesto real roza.
//!
//! SDK 2 añade los ajustes `list` y `file`, el texto `multiline` y el texto sin `maxLen` (sin tope; en SDK 1, sin
//! `maxLen` eran 100). Un manifiesto que los use debe declarar `"sdk": 2`: así una versión anterior de HiveBuzz dice
//! «actualiza» en vez de un error confuso.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, Result};
use crate::events::EventType;
use crate::overlay_config::schema::{file_extensions, FieldDef, FieldKind, Group, OverlayDef, FILE_ACCEPT};

/// Versión del SDK que entiende esta versión de HiveBuzz.
pub const SDK_VERSION: u64 = 2;
/// Página de entrada por defecto (y la única en un overlay de un solo archivo).
pub const DEFAULT_ENTRY: &str = "index.html";
/// Nombre del manifiesto dentro de una carpeta o paquete.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Guarda técnica: tamaño del JSON del manifiesto que se lee en memoria (no es un límite de contenido).
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024 * 1024;
/// En SDK 1, un texto sin `maxLen` tenía como mucho 100 caracteres (se conserva para no cambiar overlays ya hechos).
const SDK1_TEXT_LEN: usize = 100;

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

    fn validated(self, what: &str) -> Result<Self> {
        match self {
            Self::Text(s) => Ok(Self::Text(clean_text(&s, what)?)),
            Self::ByLang(m) => {
                if m.is_empty() {
                    return Err(bad(format!("«{what}» debe tener al menos un idioma")));
                }
                let mut out = BTreeMap::new();
                for (lang, text) in m {
                    if !is_lang_code(&lang) {
                        return Err(bad(format!("«{what}»: código de idioma no válido «{}»", shorten(&lang))));
                    }
                    out.insert(lang, clean_text(&text, what)?);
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
    /// Sin `max_len`, sin tope.
    #[serde(rename_all = "camelCase")]
    Text {
        default: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_len: Option<usize>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        multiline: bool,
    },
    #[serde(rename_all = "camelCase")]
    List {
        default: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_items: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_len: Option<usize>,
    },
    /// Archivo elegido por el usuario; `accept` es una clave de [`FILE_ACCEPT`].
    File { accept: String },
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
        let name = title.and_then(|t| clean_text(&t, "name").ok()).unwrap_or_else(|| "Overlay".to_string());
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

    /// Claves de los ajustes de tipo `file` (sus valores son archivos de los datos del overlay).
    pub fn file_keys(&self) -> impl Iterator<Item = &str> {
        self.settings.iter().filter(|s| matches!(s.kind, SettingKind::File { .. })).map(|s| s.key.as_str())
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
            SettingKind::Text { default, max_len, multiline } => FieldKind::Text { default: owned(default), max_len: *max_len, multiline: *multiline },
            SettingKind::List { default, max_items, max_len } => {
                FieldKind::List { default: default.iter().map(|s| owned(s)).collect(), max_items: *max_items, max_len: *max_len }
            }
            // `accept` ya se validó: siempre es una clave conocida.
            SettingKind::File { accept } => FieldKind::File { accept: owned(accept), extensions: file_extensions(accept).unwrap_or(&[]) },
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
    multiline: Option<bool>,
    max_items: Option<usize>,
    accept: Option<String>,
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
        return Err(bad(format!("el manifiesto supera los {} MB", MAX_MANIFEST_BYTES / (1024 * 1024))));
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
    let name = clean_text(raw.name.as_deref().ok_or_else(|| bad("falta «name»"))?, "name")?;
    let optional = |v: Option<String>, what: &str| v.map(|s| clean_text(&s, what)).transpose();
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
        if s.width == 0 || s.height == 0 {
            return Err(bad("«size» debe tener ancho y alto mayores que 0"));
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
    let mut keys = HashSet::new();
    let mut settings = Vec::with_capacity(raw.settings.len());
    for s in raw.settings {
        let setting = validate_setting(s, sdk)?;
        if !keys.insert(setting.key.clone()) {
            return Err(bad(format!("el ajuste «{}» está repetido", shorten(&setting.key))));
        }
        settings.push(setting);
    }
    Ok(Manifest {
        sdk,
        name,
        version: optional(raw.version, "version")?,
        author: optional(raw.author, "author")?,
        description: optional(raw.description, "description")?,
        entry,
        size: raw.size,
        subscribe: Subscribe { events, channels },
        settings,
    })
}

impl RawSetting {
    /// Campos opcionales presentes (para rechazar los que no corresponden al tipo).
    fn present(&self) -> Vec<&'static str> {
        [
            ("min", self.min.is_some()),
            ("max", self.max.is_some()),
            ("step", self.step.is_some()),
            ("options", self.options.is_some()),
            ("maxLen", self.max_len.is_some()),
            ("multiline", self.multiline.is_some()),
            ("maxItems", self.max_items.is_some()),
            ("accept", self.accept.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, on)| on.then_some(name))
        .collect()
    }
}

fn validate_setting(s: RawSetting, sdk: u64) -> Result<Setting> {
    if !is_setting_key(&s.key) {
        return Err(bad(format!("clave de ajuste no válida «{}» (letra inicial, luego letras, números o «_»)", shorten(&s.key))));
    }
    let present = s.present();
    let key = s.key;
    let at = |why: &str| bad(format!("ajuste «{}»: {why}", shorten(&key)));
    let label = match s.label {
        Some(l) => l.validated(&format!("{key}.label"))?,
        None => Localized::Text(key.clone()),
    };
    // Cada tipo admite solo sus campos; lo demás es un error (probablemente una errata del creador).
    let only = |allowed: &[&str]| match present.iter().find(|p| !allowed.contains(p)) {
        Some(p) => Err(at(&format!("«{p}» no corresponde a este tipo"))),
        None => Ok(()),
    };
    // Lo que añade el SDK 2 exige declararlo: una versión anterior de HiveBuzz lo rechazaría sin explicar por qué.
    let needs_sdk2 = |what: &str| if sdk < 2 { Err(at(&format!("«{what}» necesita \"sdk\": 2"))) } else { Ok(()) };
    let max_opt = |v: Option<usize>, what: &str| match v {
        Some(0) => Err(at(&format!("«{what}» debe ser mayor que 0"))),
        other => Ok(other),
    };
    let kind = match s.kind.as_str() {
        "color" => {
            only(&[])?;
            let default = match &s.default {
                None => "#ffffff".to_string(),
                Some(Value::String(c)) if is_hex_color(c) => c.to_ascii_lowercase(),
                Some(_) => return Err(at("«default» debe ser un color #RRGGBB")),
            };
            SettingKind::Color { default }
        }
        "number" => {
            only(&["min", "max", "step"])?;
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
            only(&["options"])?;
            let raw = s.options.ok_or_else(|| at("falta «options»"))?;
            if raw.is_empty() {
                return Err(at("«options» debe tener al menos un valor"));
            }
            let mut options: Vec<(String, Localized)> = Vec::with_capacity(raw.len());
            // Con un conjunto, miles de opciones se comprueban en tiempo lineal.
            let mut seen = HashSet::with_capacity(raw.len());
            for o in raw {
                let (value, label) = match o {
                    RawOption::Pair(v, l) => (v, Some(l)),
                    RawOption::Plain(v) => (v, None),
                };
                let value = clean_text(&value, &format!("{key}.options"))?;
                if !seen.insert(value.clone()) {
                    return Err(at(&format!("la opción «{}» está repetida", shorten(&value))));
                }
                let label = match label {
                    Some(l) => l.validated(&format!("{key}.options"))?,
                    None => Localized::Text(value.clone()),
                };
                options.push((value, label));
            }
            let default = match &s.default {
                None => options[0].0.clone(),
                Some(Value::String(d)) if seen.contains(d) => d.clone(),
                Some(_) => return Err(at("«default» debe ser uno de los valores de «options»")),
            };
            SettingKind::Select { default, options }
        }
        "bool" => {
            only(&[])?;
            let default = match &s.default {
                None => false,
                Some(v) => v.as_bool().ok_or_else(|| at("«default» debe ser true o false"))?,
            };
            SettingKind::Bool { default }
        }
        "text" => {
            only(&["maxLen", "multiline"])?;
            let multiline = s.multiline.unwrap_or(false);
            if s.multiline.is_some() {
                needs_sdk2("multiline")?;
            }
            // SDK 1 sin `maxLen` = 100 (como siempre); SDK 2 sin `maxLen` = sin tope.
            let max_len = max_opt(s.max_len, "maxLen")?.or((sdk < 2).then_some(SDK1_TEXT_LEN));
            let fits = |t: &str| max_len.is_none_or(|m| t.chars().count() <= m);
            let clean = |t: &str| !t.chars().any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\t')));
            let default = match &s.default {
                None => String::new(),
                Some(Value::String(t)) => {
                    let t = t.replace("\r\n", "\n");
                    if !fits(&t) || !clean(&t) {
                        return Err(at("«default» debe ser texto (de una línea si no es «multiline») que no pase de «maxLen»"));
                    }
                    t
                }
                Some(_) => return Err(at("«default» debe ser texto")),
            };
            SettingKind::Text { default, max_len, multiline }
        }
        "list" => {
            needs_sdk2("list")?;
            only(&["maxItems", "maxLen"])?;
            let max_items = max_opt(s.max_items, "maxItems")?;
            let max_len = max_opt(s.max_len, "maxLen")?;
            let default = match &s.default {
                None => Vec::new(),
                Some(Value::Array(items)) => {
                    let mut out = Vec::with_capacity(items.len());
                    for item in items {
                        match item.as_str() {
                            Some(t) if !t.trim().is_empty() && !t.chars().any(char::is_control) && max_len.is_none_or(|m| t.chars().count() <= m) => {
                                out.push(t.to_string());
                            }
                            _ => return Err(at("cada elemento de «default» debe ser texto de una línea, no vacío, que no pase de «maxLen»")),
                        }
                    }
                    if max_items.is_some_and(|m| out.len() > m) {
                        return Err(at("«default» tiene más elementos que «maxItems»"));
                    }
                    out
                }
                Some(_) => return Err(at("«default» debe ser una lista de textos")),
            };
            SettingKind::List { default, max_items, max_len }
        }
        "file" => {
            needs_sdk2("file")?;
            only(&["accept"])?;
            if s.default.is_some() {
                return Err(at("un ajuste «file» no tiene «default»: el archivo lo elige el usuario"));
            }
            let accept = s.accept.unwrap_or_else(|| "image".to_string());
            if file_extensions(&accept).is_none() {
                let known: Vec<&str> = FILE_ACCEPT.iter().map(|(a, _)| *a).collect();
                return Err(at(&format!("«accept» desconocido «{}» ({})", shorten(&accept), known.join(", "))));
            }
            SettingKind::File { accept }
        }
        other => return Err(at(&format!("tipo desconocido «{}» (color, number, select, bool, text, list o file)", shorten(other)))),
    };
    let setting = Setting { key: key.clone(), label, group: s.group.unwrap_or(Group::Behavior), kind };
    // El valor por defecto debe pasar la misma validación que los valores que guarde el usuario, sin cambiar.
    let field = setting.to_field("es");
    let dv = field.default_value();
    if field.check(&dv).ok().as_ref() != Some(&dv) {
        return Err(at("«default» no encaja con las reglas del ajuste (p. ej. «step»)"));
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

/// Texto de una línea, sin caracteres de control, recortado y no vacío. Sin tope de longitud: la interfaz lo recorta
/// al mostrarlo si no cabe.
fn clean_text(s: &str, what: &str) -> Result<String> {
    let t: String = s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if t.is_empty() {
        return Err(bad(format!("«{}» no puede estar vacío", shorten(what))));
    }
    Ok(t)
}

/// Para los mensajes de error: lo que escribió el creador puede ser larguísimo.
fn shorten(s: &str) -> String {
    let mut out: String = s.chars().filter(|c| !c.is_control()).take(40).collect();
    if s.chars().count() > 40 {
        out.push('…');
    }
    out
}

/// Letra inicial y luego letras, números o `_` (es un identificador: el overlay lo usa como propiedad de su config).
fn is_setting_key(k: &str) -> bool {
    let mut chars = k.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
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
