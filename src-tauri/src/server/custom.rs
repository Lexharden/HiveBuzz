//! Servidor de overlays personalizados: código de terceros, así que va aparte del servidor principal.
//!
//! - **Otro puerto = otro origen.** Un overlay personalizado no comparte `localStorage` ni nada con los integrados
//!   y no puede hablar con la API local (`/api/*`): el servidor principal no acepta sus tokens ni este el principal.
//! - **Un token por overlay, en la ruta** (`/o/<token>/…`): así las rutas relativas del creador (`<img src="a.png">`)
//!   funcionan sin pensar en autenticación, y cada petición dice de qué overlay es.
//! - **Solo local:** la CSP no deja conectar ni cargar nada de fuera, salvo los avatares de TikTok y Twitch y las
//!   carátulas de Spotify (canales `nowplaying` y `songqueue`).
//! - **Solo lectura del directo:** recibe eventos y canales públicos (los que declara su manifiesto). Lo único que
//!   puede escribir son sus propios datos: su estado (`{"type":"state","data":{…}}` por el WebSocket o
//!   `PUT __state` si es grande) y sus archivos (`HB.files`: `__files/<nombre>`), siempre en su carpeta de datos.
//!
//! Sin topes de contenido: el estado y los archivos solo están acotados por el disco ([`crate::disk`]) y por guardas
//! técnicas de memoria ([`MAX_STATE_BYTES`], [`MAX_WS_MESSAGE`]) muy por encima de cualquier uso real.
//!
//! La CSP no es un aislamiento perfecto (una página puede navegar a otra URL llevándose datos), pero lo que un
//! overlay ve son datos públicos del directo; lo que de verdad protege es que su token no sirve para nada más.

use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, Request, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use tower_http::services::ServeFile;

use super::auth::{constant_time_eq, origin_allowed, request_host_allowed};
use crate::bus::EventBus;
use crate::custom_overlays::manifest::Manifest;
use crate::custom_overlays::package::{safe_rel_path, ALLOWED_EXT};
use crate::events::LiveEvent;
use crate::overlay::{OverlayHub, OverlayMessage, RecentEvents};

/// Ruta del SDK (público: no lleva nada secreto). El SDK 2 se sirve en la misma ruta: es compatible con el 1.
pub const SDK_PATH: &str = "/sdk/v1/hivebuzz.js";
/// three.js y su cargador de `.glb`, los mismos de la plantilla 3D: así un overlay de un solo `.html` puede usar 3D sin
/// internet ni llevar la librería dentro. `three/addons/` conserva la ruta de three.js para el *import map*.
pub const THREE_PATH: &str = "/sdk/v1/three/three.module.min.js";
pub const GLTF_LOADER_PATH: &str = "/sdk/v1/three/addons/loaders/GLTFLoader.js";
const THREE_JS: &str = include_str!("../../resources/overlay-templates/regalos-3d/lib/three.module.min.js");
const GLTF_LOADER_JS: &str = include_str!("../../resources/overlay-templates/regalos-3d/lib/addons/loaders/GLTFLoader.js");
/// Guarda técnica de memoria: el estado de un overlay es un objeto JSON que se tiene en memoria. Para datos más
/// grandes está `HB.files` (van a disco, sin pasar por memoria).
pub const MAX_STATE_BYTES: usize = 256 * 1024 * 1024;
/// Guarda técnica del WebSocket: un mensaje mayor no se acepta por ahí (el SDK manda el estado grande por HTTP).
pub const MAX_WS_MESSAGE: usize = 16 * 1024 * 1024;
/// Carpetas dentro de los datos de un overlay: lo que guarda la página (`HB.files`) y los archivos de sus ajustes.
pub const FILES_DIR: &str = "files";
pub const ASSETS_DIR: &str = "assets";
/// Versión del protocolo del WebSocket (la misma que el servidor principal) y del SDK.
const PROTOCOL_VERSION: u8 = 1;
const SDK_VERSION: u8 = 2;

/// Política de contenido de todo lo que sirve este servidor: nada de fuera salvo los avatares y las carátulas. `'wasm-unsafe-eval'`
/// deja compilar WebAssembly del propio overlay (decodificadores de modelos 3D) sin abrir `eval` de JavaScript.
/// `blob:` en `connect-src` son datos que la propia página ya tiene en memoria, no red: three.js lee así (con `fetch`) las
/// texturas incrustadas en un `.glb`.
pub const CSP: &str = "default-src 'none'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob: https://*.tiktokcdn.com https://*.tiktokcdn-us.com https://*.tiktokcdn-eu.com \
    https://*.ibyteimg.com https://*.byteimg.com https://static-cdn.jtvnw.net https://i.scdn.co https://*.spotifycdn.com; \
    media-src 'self' blob:; font-src 'self' data:; worker-src 'self' blob:; connect-src 'self' blob:; \
    frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'";

/// Un overlay listo para servirse.
#[derive(Clone)]
pub struct Resolved {
    pub id: String,
    /// Carpeta con sus archivos.
    pub root: PathBuf,
    /// Página de entrada (relativa a `root`).
    pub entry: String,
    pub manifest: Arc<Manifest>,
}

/// Avisos de la app a los overlays abiertos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// Volver a cargar la página (cambió en disco, se regeneró su URL o se borró).
    Reload,
    /// Se borró su estado.
    Reset,
}

/// Lo que el servidor necesita de los overlays personalizados (así no conoce el servicio ni la base de datos).
#[async_trait]
pub trait CustomBackend: Send + Sync {
    /// El overlay de un token, si existe y se puede servir.
    fn resolve(&self, token: &str) -> Option<Resolved>;
    /// Estado guardado del overlay (`None` si no tiene). Se carga al pedirlo por primera vez.
    async fn state(&self, id: &str) -> Option<Value>;
    /// Guarda el estado (un objeto JSON). `false` si no se aceptó (no es un objeto, demasiado grande, no existe).
    fn set_state(&self, id: &str, state: Value) -> bool;
    /// Como `set_state`, para un envío que empezó en `since` (uno grande por HTTP tarda): si el estado se reinició
    /// después, lo enviado es el viejo y no se acepta.
    fn set_state_since(&self, id: &str, state: Value, since: std::time::Instant) -> bool {
        let _ = since;
        self.set_state(id, state)
    }
    /// Avisos `(id, señal)`.
    fn signals(&self) -> broadcast::Receiver<(String, Signal)>;
    /// Carpeta de datos del overlay (con [`FILES_DIR`] y [`ASSETS_DIR`] dentro). Puede no existir todavía.
    fn data_dir(&self, id: &str) -> PathBuf;
    /// La página cambió sus archivos (`HB.files`): para que la interfaz lo refleje.
    fn files_changed(&self, id: &str);
}

pub type SharedCustom = Arc<dyn CustomBackend>;

#[derive(Clone)]
pub struct CustomDeps {
    pub bus: EventBus,
    pub hub: OverlayHub,
    pub recent: RecentEvents,
    pub backend: SharedCustom,
}

pub fn router(deps: &CustomDeps) -> Router {
    Router::new()
        .route(SDK_PATH, get(|| async { javascript(super::pages::COMMON_JS) }))
        .route(THREE_PATH, get(|| async { javascript(THREE_JS) }))
        .route(GLTF_LOADER_PATH, get(|| async { javascript(GLTF_LOADER_JS) }))
        .route("/o/{token}", get(add_slash))
        .route("/o/{token}/", get(entry_page))
        .route("/o/{token}/ws", get(ws_upgrade))
        .route("/o/{token}/__state", put(put_state))
        .route("/o/{token}/__files/", get(list_files))
        .route("/o/{token}/__files/{name}", get(get_data_file).put(put_data_file).delete(delete_data_file))
        .route("/o/{token}/__assets/{name}", get(get_asset))
        .route("/o/{token}/{*path}", get(file))
        .layer(middleware::from_fn(security_headers))
        .layer(middleware::from_fn(guard))
        .with_state(deps.clone())
}

/// Mismas defensas que el servidor principal: destino local (DNS rebinding) y sin `Origin` ajeno.
async fn guard(req: Request<Body>, next: Next) -> Response {
    if !request_host_allowed(req.headers(), req.uri()) {
        return (StatusCode::FORBIDDEN, "host no permitido").into_response();
    }
    if !origin_allowed(req.headers()) {
        return (StatusCode::FORBIDDEN, "origen no permitido").into_response();
    }
    next.run(req).await
}

async fn security_headers(req: Request<Body>, next: Next) -> Response {
    // Los archivos de los ajustes (`__assets`) los muestra también la propia app (miniatura en el formulario), que
    // tiene otro origen: sin esto el navegador bloquearía la imagen. Siguen necesitando el token del overlay, y solo
    // son lo que el usuario eligió en sus ajustes.
    let corp = if is_asset_path(req.uri().path()) { "cross-origin" } else { "same-origin" };
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static(corp));
    res
}

/// `/o/<token>/__assets/<nombre>`.
fn is_asset_path(path: &str) -> bool {
    let mut parts = path.split('/');
    matches!((parts.next(), parts.next(), parts.next(), parts.next(), parts.next(), parts.next()), (Some(""), Some("o"), Some(_), Some("__assets"), Some(name), None) if !name.is_empty())
}

fn javascript(code: &'static str) -> Response {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], code).into_response()
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "no encontrado").into_response()
}

fn lookup(deps: &CustomDeps, token: &str) -> Option<Resolved> {
    // Un token tiene siempre la misma forma: lo demás ni se busca.
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    deps.backend.resolve(token)
}

/// `/o/<token>` → `/o/<token>/`, para que las rutas relativas de la página apunten dentro del overlay.
async fn add_slash(Path(token): Path<String>, uri: Uri) -> Response {
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    // El token solo puede tener dígitos hexadecimales (si no, no existe): no hay forma de inyectar otra URL.
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return not_found();
    }
    Redirect::temporary(&format!("/o/{token}/{query}")).into_response()
}

async fn entry_page(State(deps): State<CustomDeps>, Path(token): Path<String>, req: Request<Body>) -> Response {
    match lookup(&deps, &token) {
        Some(r) => serve(&r.root, &r.entry, req).await,
        None => not_found(),
    }
}

async fn file(State(deps): State<CustomDeps>, Path((token, path)): Path<(String, String)>, req: Request<Body>) -> Response {
    match lookup(&deps, &token) {
        Some(r) => serve(&r.root, &path, req).await,
        None => not_found(),
    }
}

/// Sirve `rel` desde `root`: ruta segura, extensión permitida y, tras resolver enlaces, todavía dentro de `root`.
async fn serve(root: &FsPath, rel: &str, req: Request<Body>) -> Response {
    let Some(rel_path) = safe_rel_path(rel) else {
        return not_found();
    };
    let ext = rel_path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if !ALLOWED_EXT.contains(&ext.as_str()) {
        return not_found();
    }
    let (Ok(root), Ok(full)) = (tokio::fs::canonicalize(root).await, tokio::fs::canonicalize(root.join(&rel_path)).await) else {
        return not_found();
    };
    if !full.starts_with(&root) || !tokio::fs::metadata(&full).await.is_ok_and(|m| m.is_file()) {
        return not_found();
    }
    match ServeFile::new(full).try_call(req).await {
        Ok(res) => res.map(Body::new),
        Err(e) => {
            tracing::warn!(error = %e, "no se pudo servir un archivo de un overlay personalizado");
            (StatusCode::INTERNAL_SERVER_ERROR, "error al leer el archivo").into_response()
        }
    }
}

// ---- Datos propios: estado grande y archivos (`HB.files`) ------------------------------------------------

/// Nombre de un archivo de datos: una sola parte de ruta segura, no oculta, con una extensión permitida.
pub fn is_data_name(name: &str) -> bool {
    let ext = FsPath::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    !name.contains('/') && !name.starts_with('.') && safe_rel_path(name).is_some() && ALLOWED_EXT.contains(&ext.as_str())
}

fn fail(status: StatusCode, msg: &'static str) -> Response {
    (status, msg).into_response()
}

/// Estado grande (el SDK lo usa cuando no cabe en un mensaje del WebSocket): el cuerpo es el objeto JSON.
async fn put_state(State(deps): State<CustomDeps>, Path(token): Path<String>, req: Request<Body>) -> Response {
    let started = std::time::Instant::now();
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    let Ok(body) = axum::body::to_bytes(req.into_body(), MAX_STATE_BYTES).await else {
        return fail(StatusCode::PAYLOAD_TOO_LARGE, "estado demasiado grande: usa HB.files para datos grandes");
    };
    let Ok(state) = serde_json::from_slice::<Value>(&body) else { return fail(StatusCode::BAD_REQUEST, "JSON no válido") };
    if deps.backend.set_state_since(&overlay.id, state, started) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        fail(StatusCode::UNPROCESSABLE_ENTITY, "estado no aceptado (debe ser un objeto y caber en el disco)")
    }
}

/// Un archivo de `HB.files` en la lista.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DataFile {
    name: String,
    size: u64,
    modified_ms: Option<u64>,
}

async fn list_files(State(deps): State<CustomDeps>, Path(token): Path<String>) -> Response {
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    let dir = deps.backend.data_dir(&overlay.id).join(FILES_DIR);
    let mut out = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata().await else { continue };
            if !meta.is_file() || !is_data_name(&name) {
                continue;
            }
            let modified_ms = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).and_then(|d| u64::try_from(d.as_millis()).ok());
            out.push(DataFile { name, size: meta.len(), modified_ms });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Json(out).into_response()
}

async fn get_data_file(State(deps): State<CustomDeps>, Path((token, name)): Path<(String, String)>, req: Request<Body>) -> Response {
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    if !is_data_name(&name) {
        return not_found();
    }
    serve(&deps.backend.data_dir(&overlay.id).join(FILES_DIR), &name, req).await
}

/// Guarda un archivo de `HB.files` en streaming (nunca entero en memoria): primero a un temporal y, al terminar,
/// sustituye al anterior. Se corta si el disco bajaría del margen libre.
async fn put_data_file(State(deps): State<CustomDeps>, Path((token, name)): Path<(String, String)>, req: Request<Body>) -> Response {
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    if !is_data_name(&name) {
        return fail(StatusCode::BAD_REQUEST, "nombre de archivo no válido (una sola parte, sin ruta, con una extensión permitida)");
    }
    let dir = deps.backend.data_dir(&overlay.id).join(FILES_DIR);
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo crear la carpeta de datos");
    }
    let budget = crate::disk::budget(&dir).unwrap_or(u64::MAX);
    let tmp = dir.join(format!(".tmp-{}", uuid::Uuid::new_v4().simple()));
    let result: std::result::Result<(), Response> = async {
        let mut file = tokio::fs::File::create(&tmp).await.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo escribir"))?;
        let mut stream = req.into_body().into_data_stream();
        let mut written: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| fail(StatusCode::BAD_REQUEST, "envío interrumpido"))?;
            written += chunk.len() as u64;
            if written > budget {
                return Err(fail(StatusCode::INSUFFICIENT_STORAGE, "no queda espacio en el disco"));
            }
            file.write_all(&chunk).await.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo escribir"))?;
        }
        file.flush().await.map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo escribir"))?;
        drop(file);
        tokio::fs::rename(&tmp, dir.join(&name)).await.map_err(|_| fail(StatusCode::CONFLICT, "el archivo está en uso; reinténtalo"))
    }
    .await;
    match result {
        Ok(()) => {
            deps.backend.files_changed(&overlay.id);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(res) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            res
        }
    }
}

async fn delete_data_file(State(deps): State<CustomDeps>, Path((token, name)): Path<(String, String)>) -> Response {
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    if !is_data_name(&name) {
        return not_found();
    }
    match tokio::fs::remove_file(deps.backend.data_dir(&overlay.id).join(FILES_DIR).join(&name)).await {
        Ok(()) => {
            deps.backend.files_changed(&overlay.id);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(_) => not_found(),
    }
}

/// Archivo elegido por el usuario en un ajuste `file` (el valor del ajuste es su nombre).
async fn get_asset(State(deps): State<CustomDeps>, Path((token, name)): Path<(String, String)>, req: Request<Body>) -> Response {
    let Some(overlay) = lookup(&deps, &token) else { return not_found() };
    if !is_data_name(&name) {
        return not_found();
    }
    serve(&deps.backend.data_dir(&overlay.id).join(ASSETS_DIR), &name, req).await
}

// ---- WebSocket ------------------------------------------------------------------------------------------

/// Mensajes que el servidor envía a un overlay personalizado.
#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Outgoing<'a> {
    Hello { version: u8, sdk: u8 },
    /// Su configuración llega por el canal `config`; los canales públicos, con su nombre.
    Overlay { channel: &'a str, data: &'a Value },
    State { data: Option<&'a Value> },
    History { events: Vec<&'a LiveEvent> },
    Event { event: &'a LiveEvent },
    Lagged { missed: u64 },
    Reload,
    Reset,
}

async fn ws_upgrade(State(deps): State<CustomDeps>, Path(token): Path<String>, ws: std::result::Result<WebSocketUpgrade, WebSocketUpgradeRejection>) -> Response {
    // Primero el token: uno desconocido es 404 tanto si la petición es un WebSocket como si no.
    let Some(overlay) = lookup(&deps, &token) else {
        return not_found();
    };
    let ws = match ws {
        Ok(ws) => ws,
        Err(rejection) => return rejection.into_response(),
    };
    // Primero las suscripciones y después las fotos del estado (como en el servidor principal: sin huecos).
    let events = deps.bus.subscribe();
    let channels = deps.hub.subscribe();
    let signals = deps.backend.signals();
    let retained = deps.hub.retained();
    let history = deps.recent.snapshot();
    let backend = Arc::clone(&deps.backend);
    ws.max_message_size(MAX_WS_MESSAGE)
        .on_upgrade(move |socket| client_loop(socket, overlay, backend, Live { events, channels, signals }, retained, history))
}

struct Live {
    events: broadcast::Receiver<Arc<LiveEvent>>,
    channels: broadcast::Receiver<Arc<OverlayMessage>>,
    signals: broadcast::Receiver<(String, Signal)>,
}

/// Nombre con el que un canal del hub llega a este overlay, o `None` si no le corresponde.
fn channel_for<'a>(overlay: &Resolved, config_channel: &str, channel: &'a str) -> Option<&'a str> {
    if channel == config_channel {
        Some("config")
    } else if overlay.manifest.wants_channel(channel) {
        Some(channel)
    } else {
        None
    }
}

async fn client_loop(
    mut socket: WebSocket,
    overlay: Resolved,
    backend: SharedCustom,
    mut live: Live,
    retained: Vec<Arc<OverlayMessage>>,
    history: Vec<Arc<LiveEvent>>,
) {
    let config_channel = crate::overlay_config::channel(&overlay.id);
    if send(&mut socket, &Outgoing::Hello { version: PROTOCOL_VERSION, sdk: SDK_VERSION }).await.is_err() {
        return;
    }
    // Configuración y canales, después el estado propio y por último el historial.
    for m in &retained {
        if let Some(channel) = channel_for(&overlay, &config_channel, &m.channel) {
            if send(&mut socket, &Outgoing::Overlay { channel, data: &m.data }).await.is_err() {
                return;
            }
        }
    }
    let state = backend.state(&overlay.id).await;
    if send(&mut socket, &Outgoing::State { data: state.as_ref() }).await.is_err() {
        return;
    }
    let history: Vec<&LiveEvent> = history.iter().map(AsRef::as_ref).filter(|e| overlay.manifest.wants_event(e.kind)).collect();
    if !history.is_empty() && send(&mut socket, &Outgoing::History { events: history }).await.is_err() {
        return;
    }
    loop {
        let sent = tokio::select! {
            ev = live.events.recv() => match ev {
                Ok(ev) if overlay.manifest.wants_event(ev.kind) => send(&mut socket, &Outgoing::Event { event: &ev }).await,
                Ok(_) => Ok(()),
                Err(broadcast::error::RecvError::Lagged(n)) => send(&mut socket, &Outgoing::Lagged { missed: n }).await,
                Err(broadcast::error::RecvError::Closed) => break,
            },
            msg = live.channels.recv() => match msg {
                Ok(m) => match channel_for(&overlay, &config_channel, &m.channel) {
                    Some(channel) => send(&mut socket, &Outgoing::Overlay { channel, data: &m.data }).await,
                    None => Ok(()),
                },
                Err(broadcast::error::RecvError::Lagged(n)) => send(&mut socket, &Outgoing::Lagged { missed: n }).await,
                Err(broadcast::error::RecvError::Closed) => break,
            },
            sig = live.signals.recv() => match sig {
                Ok((id, signal)) if id == overlay.id => match signal {
                    // Tras recargar, la página abre otra conexión (o descubre que ya no existe): esta se cierra.
                    Signal::Reload => {
                        let _ = send(&mut socket, &Outgoing::Reload).await;
                        break;
                    }
                    Signal::Reset => send(&mut socket, &Outgoing::Reset).await,
                },
                Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => Ok(()),
                Err(broadcast::error::RecvError::Closed) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(Message::Text(text))) => {
                    if let Some(state) = state_message(&text) {
                        if !backend.set_state(&overlay.id, state) {
                            tracing::debug!(overlay = %overlay.id, "estado de overlay rechazado");
                        }
                    }
                    Ok(())
                }
                // Los pings se contestan solos; lo demás se ignora.
                Some(Ok(_)) => Ok(()),
            },
        };
        if sent.is_err() {
            break;
        }
    }
}

/// El único mensaje que se acepta de un overlay personalizado: `{"type":"state","data":{…}}`.
fn state_message(text: &str) -> Option<Value> {
    // El propio WebSocket ya corta en `MAX_WS_MESSAGE`; esto es por si se llama de otra forma.
    if text.len() > MAX_WS_MESSAGE {
        return None;
    }
    let mut v: Value = serde_json::from_str(text).ok()?;
    if v.get("type")?.as_str()? != "state" {
        return None;
    }
    let data = v.get_mut("data")?.take();
    data.is_object().then_some(data)
}

async fn send(socket: &mut WebSocket, msg: &Outgoing<'_>) -> std::result::Result<(), ()> {
    let json = serde_json::to_string(msg).map_err(|e| {
        tracing::error!(error = %e, "no se pudo serializar el mensaje WS");
    })?;
    socket.send(Message::text(json)).await.map_err(|_| ())
}

/// Compara dos tokens sin cortar en el primer byte distinto.
pub fn token_matches(supplied: &str, stored: &str) -> bool {
    constant_time_eq(supplied.as_bytes(), stored.as_bytes())
}

#[cfg(test)]
mod tests;
