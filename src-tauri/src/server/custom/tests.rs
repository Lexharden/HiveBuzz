//! Pruebas del servidor de overlays personalizados contra un puerto real en loopback.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use super::*;
use crate::custom_overlays::manifest;
use crate::events::testing::sample_event;
use crate::events::EventType;
use crate::server::ServerHandle;

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const MAIN_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

struct FakeBackend {
    overlays: HashMap<&'static str, Resolved>,
    states: Mutex<HashMap<String, Value>>,
    signals: broadcast::Sender<(String, Signal)>,
    data_root: PathBuf,
    files_changed: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl CustomBackend for FakeBackend {
    fn resolve(&self, token: &str) -> Option<Resolved> {
        self.overlays.iter().find(|(t, _)| token_matches(token, t)).map(|(_, r)| r.clone())
    }
    async fn state(&self, id: &str) -> Option<Value> {
        self.states.lock().expect("lock").get(id).cloned()
    }
    fn set_state(&self, id: &str, state: Value) -> bool {
        if !state.is_object() {
            return false;
        }
        self.states.lock().expect("lock").insert(id.to_string(), state);
        true
    }
    fn signals(&self) -> broadcast::Receiver<(String, Signal)> {
        self.signals.subscribe()
    }
    fn data_dir(&self, id: &str) -> PathBuf {
        self.data_root.join(id)
    }
    fn files_changed(&self, _id: &str) {
        self.files_changed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

struct Rig {
    handle: ServerHandle,
    bus: EventBus,
    hub: OverlayHub,
    recent: RecentEvents,
    backend: Arc<FakeBackend>,
    _dirs: tempfile::TempDir,
}

/// Dos overlays: `custom-a` (regalos, canal `goals`) y `custom-b` (todo por defecto).
async fn started() -> Rig {
    let dirs = tempfile::tempdir().expect("tmp");
    let a = dirs.path().join("a");
    std::fs::create_dir_all(a.join("img")).expect("dir");
    std::fs::write(a.join("index.html"), "<p>overlay A</p>").expect("w");
    std::fs::write(a.join("img/esfera roja.png"), "PNG").expect("w");
    std::fs::write(a.join("draco.wasm"), "\0asm").expect("w");
    std::fs::write(a.join("notas.exe"), "MZ").expect("w");
    let b = dirs.path().join("b");
    std::fs::create_dir_all(&b).expect("dir");
    std::fs::write(b.join("index.html"), "<p>overlay B</p>").expect("w");
    std::fs::write(dirs.path().join("secreto.txt"), "fuera").expect("w");

    let ma = manifest::parse(r#"{"sdk":1,"name":"A","subscribe":{"events":["gift"],"channels":["goals"]}}"#).expect("m");
    let mb = manifest::parse(r#"{"sdk":1,"name":"B"}"#).expect("m");
    let (signals, _) = broadcast::channel(16);
    let backend = Arc::new(FakeBackend {
        overlays: HashMap::from([
            (TOKEN, Resolved { id: "custom-a".into(), root: a, entry: "index.html".into(), manifest: Arc::new(ma) }),
            (OTHER, Resolved { id: "custom-b".into(), root: b, entry: "index.html".into(), manifest: Arc::new(mb) }),
        ]),
        states: Mutex::default(),
        signals,
        data_root: dirs.path().join("data"),
        files_changed: std::sync::atomic::AtomicUsize::new(0),
    });
    let bus = EventBus::new(16);
    let hub = OverlayHub::new(16);
    let recent = RecentEvents::new(10);
    let deps = CustomDeps { bus: bus.clone(), hub: hub.clone(), recent: recent.clone(), backend: Arc::clone(&backend) as SharedCustom };
    let handle = crate::server::start_custom(&deps, 0).await.expect("start");
    Rig { handle, bus, hub, recent, backend, _dirs: dirs }
}

async fn http_get(addr: SocketAddr, path: &str, host: &str, extra: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.expect("connect");
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{extra}Connection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).await.expect("read");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let status = raw.split_whitespace().nth(1).and_then(|c| c.parse().ok()).expect("status");
    (status, raw)
}

async fn get(r: &Rig, path: &str) -> (u16, String) {
    http_get(r.handle.addr, path, &r.handle.addr.to_string(), "").await
}

/// Petición con método y cuerpo, como la haría la propia página (mismo origen).
async fn send(r: &Rig, method: &str, path: &str, body: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(r.handle.addr).await.expect("connect");
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len(),
        addr = r.handle.addr
    );
    s.write_all(head.as_bytes()).await.expect("write");
    s.write_all(body).await.expect("write");
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).await.expect("read");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    (raw.split_whitespace().nth(1).and_then(|c| c.parse().ok()).expect("status"), raw)
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

async fn ws(r: &Rig, token: &str) -> Ws {
    let url = format!("ws://{}/o/{token}/ws", r.handle.addr);
    tokio_tungstenite::connect_async(url).await.expect("ws").0
}

async fn next_json(ws: &mut Ws) -> Value {
    loop {
        let msg = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next()).await.expect("a tiempo").expect("abierto").expect("ok");
        if let WsMessage::Text(t) = msg {
            return serde_json::from_str(&t).expect("json");
        }
    }
}

#[tokio::test]
async fn only_binds_to_loopback() {
    let r = started().await;
    assert!(r.handle.addr.ip().is_loopback());
}

#[tokio::test]
async fn serves_the_entry_page_and_relative_files_with_the_security_headers() {
    let r = started().await;
    let (status, raw) = get(&r, &format!("/o/{TOKEN}/")).await;
    assert_eq!(status, 200);
    assert!(raw.contains("overlay A"));
    let lower = raw.to_ascii_lowercase();
    assert!(lower.contains("content-security-policy: default-src 'none'"));
    // Solo a su propio servidor y a datos en memoria (`blob:`: las texturas incrustadas en un `.glb`).
    assert!(lower.contains("connect-src 'self' blob:;"));
    // WebAssembly propio sí (decodificadores 3D), `eval` de JavaScript no.
    assert!(lower.contains("'wasm-unsafe-eval'"));
    // Carátulas de Spotify (canales `nowplaying` y `songqueue`).
    assert!(lower.contains("https://i.scdn.co"));
    assert!(!lower.replace("'wasm-unsafe-eval'", "").contains("unsafe-eval"));
    assert!(lower.contains("x-content-type-options: nosniff"));
    assert!(lower.contains("referrer-policy: no-referrer"));
    assert!(lower.contains("cross-origin-resource-policy: same-origin"));

    let (status, raw) = get(&r, &format!("/o/{TOKEN}/img/esfera%20roja.png")).await;
    assert_eq!(status, 200);
    assert!(raw.to_ascii_lowercase().contains("content-type: image/png"));
    assert!(raw.ends_with("PNG"));
    // `WebAssembly.instantiateStreaming` exige este tipo de contenido.
    let (status, raw) = get(&r, &format!("/o/{TOKEN}/draco.wasm")).await;
    assert_eq!(status, 200);
    assert!(raw.to_ascii_lowercase().contains("content-type: application/wasm"), "{raw}");
    // Cada token sirve su propio overlay.
    assert!(get(&r, &format!("/o/{OTHER}/")).await.1.contains("overlay B"));
}

#[tokio::test]
async fn without_the_trailing_slash_it_redirects_keeping_the_query() {
    let r = started().await;
    let (status, raw) = get(&r, &format!("/o/{TOKEN}?preview=1")).await;
    assert_eq!(status, 307);
    assert!(raw.contains(&format!("location: /o/{TOKEN}/?preview=1")) || raw.contains(&format!("Location: /o/{TOKEN}/?preview=1")), "{raw}");
}

#[tokio::test]
async fn unknown_or_malformed_tokens_are_404() {
    let r = started().await;
    let unknown = "c".repeat(64);
    for path in [format!("/o/{unknown}/"), format!("/o/{unknown}/ws"), "/o/corto/".to_string(), format!("/o/{TOKEN}x/"), format!("/o/{MAIN_TOKEN}/"), "/overlay/feed".into(), "/api/status".into(), "/".into()] {
        assert_eq!(get(&r, &path).await.0, 404, "{path}");
    }
    // El token del servidor principal en la query no sirve para nada aquí.
    assert_eq!(get(&r, &format!("/api/status?token={MAIN_TOKEN}")).await.0, 404);
}

#[tokio::test]
async fn files_cannot_escape_the_overlay_folder_or_have_other_extensions() {
    let r = started().await;
    for path in ["../secreto.txt", "%2e%2e/secreto.txt", "..%2fsecreto.txt", "img/../../secreto.txt", "notas.exe", "img", "no-existe.js", "C:%5Cwindows%5Cwin.ini"] {
        assert_eq!(get(&r, &format!("/o/{TOKEN}/{path}")).await.0, 404, "{path}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_pointing_outside_the_folder_is_not_followed() {
    let r = started().await;
    let a = r._dirs.path().join("a");
    std::os::unix::fs::symlink(r._dirs.path().join("secreto.txt"), a.join("fuga.txt")).expect("symlink");
    assert_eq!(get(&r, &format!("/o/{TOKEN}/fuga.txt")).await.0, 404);
}

#[tokio::test]
async fn foreign_hosts_and_origins_are_rejected() {
    let r = started().await;
    assert_eq!(http_get(r.handle.addr, &format!("/o/{TOKEN}/"), "evil.example", "").await.0, 403);
    let origin = "Origin: https://evil.example\r\n";
    assert_eq!(http_get(r.handle.addr, &format!("/o/{TOKEN}/"), &r.handle.addr.to_string(), origin).await.0, 403);
    // La propia página (mismo origen) sí puede pedir sus archivos.
    let own = format!("Origin: http://{}\r\n", r.handle.addr);
    assert_eq!(http_get(r.handle.addr, &format!("/o/{TOKEN}/"), &r.handle.addr.to_string(), &own).await.0, 200);
}

#[tokio::test]
async fn the_sdk_is_public_and_is_the_common_core() {
    let r = started().await;
    let (status, raw) = get(&r, SDK_PATH).await;
    assert_eq!(status, 200);
    assert!(raw.to_ascii_lowercase().contains("content-type: text/javascript"));
    assert!(raw.contains("window.HB = (function"));
}

#[tokio::test]
async fn three_js_and_its_glb_loader_are_served_for_single_file_overlays() {
    let r = started().await;
    for (path, content) in [(THREE_PATH, "WebGLRenderer"), (GLTF_LOADER_PATH, "GLTFLoader")] {
        let (status, raw) = get(&r, path).await;
        assert_eq!(status, 200, "{path}");
        assert!(raw.to_ascii_lowercase().contains("content-type: text/javascript"), "{path}");
        assert!(raw.contains(content), "{path}");
    }
}

#[tokio::test]
async fn websocket_sends_config_channels_state_and_filtered_history_in_order() {
    let r = started().await;
    r.hub.publish_retained("config:custom-a", json!({"lightColor": "#ff0000"}));
    r.hub.publish_retained("config:custom-b", json!({"otro": true}));
    r.hub.publish_retained("goals", json!([{"id": "g"}]));
    r.hub.publish_retained("leaderboard", json!({"session": []}));
    r.hub.publish_retained("alerts", json!({"secreto": 1}));
    r.backend.set_state("custom-a", json!({"balls": ["ana"]}));
    let mut gift = sample_event("hist-gift");
    gift.kind = EventType::Gift;
    let mut chat = sample_event("hist-chat");
    chat.kind = EventType::Chat;
    r.recent.push(Arc::new(chat));
    r.recent.push(Arc::new(gift));

    let mut w = ws(&r, TOKEN).await;
    assert_eq!(next_json(&mut w).await, json!({"type": "hello", "version": 1, "sdk": 2}));
    assert_eq!(next_json(&mut w).await, json!({"type": "overlay", "channel": "config", "data": {"lightColor": "#ff0000"}}));
    assert_eq!(next_json(&mut w).await, json!({"type": "overlay", "channel": "goals", "data": [{"id": "g"}]}));
    assert_eq!(next_json(&mut w).await, json!({"type": "state", "data": {"balls": ["ana"]}}));
    let history = next_json(&mut w).await;
    assert_eq!(history["type"], "history");
    let ids: Vec<&str> = history["events"].as_array().expect("arr").iter().map(|e| e["id"].as_str().expect("id")).collect();
    assert_eq!(ids, ["hist-gift"], "solo los tipos que pide el manifiesto");
}

#[tokio::test]
async fn websocket_live_traffic_is_filtered_by_the_manifest() {
    let r = started().await;
    let mut w = ws(&r, TOKEN).await;
    assert_eq!(next_json(&mut w).await["type"], "hello");
    assert_eq!(next_json(&mut w).await, json!({"type": "state", "data": null}));

    let mut chat = sample_event("chat-1");
    chat.kind = EventType::Chat;
    r.bus.publish(chat);
    r.hub.publish("alerts", json!({"x": 1}));
    r.hub.publish("config:custom-b", json!({"y": 1}));
    r.hub.publish("leaderboard", json!({"z": 1}));
    r.hub.publish("goals", json!({"g": 1}));
    let mut gift = sample_event("gift-1");
    gift.kind = EventType::Gift;
    r.bus.publish(gift);
    // Lo primero que llega es lo permitido: el canal `goals` y el regalo (el chat y el resto se filtraron).
    let mut got = [next_json(&mut w).await, next_json(&mut w).await];
    got.sort_by_key(|v| v["type"].as_str().unwrap_or("").to_string());
    assert_eq!(got[0]["type"], "event");
    assert_eq!(got[0]["event"]["id"], "gift-1");
    assert_eq!(got[1], json!({"type": "overlay", "channel": "goals", "data": {"g": 1}}));
}

#[tokio::test]
async fn an_overlay_without_subscriptions_gets_every_event_but_no_channels() {
    let r = started().await;
    r.hub.publish_retained("goals", json!([1]));
    let mut w = ws(&r, OTHER).await;
    assert_eq!(next_json(&mut w).await["type"], "hello");
    assert_eq!(next_json(&mut w).await["type"], "state", "sin config ni canales retenidos");
    let mut chat = sample_event("chat-2");
    chat.kind = EventType::Chat;
    r.bus.publish(chat);
    assert_eq!(next_json(&mut w).await["event"]["id"], "chat-2");
}

#[tokio::test]
async fn the_overlay_can_only_save_its_own_state_as_an_object() {
    let r = started().await;
    let mut w = ws(&r, TOKEN).await;
    next_json(&mut w).await;
    next_json(&mut w).await;
    for bad in [
        json!({"type": "state", "data": [1, 2]}).to_string(),
        json!({"type": "state", "data": "texto"}).to_string(),
        json!({"type": "trigger", "name": "x"}).to_string(),
        "no json".to_string(),
    ] {
        w.send(WsMessage::text(bad)).await.expect("send");
    }
    // Muy por encima de los 64 KB de antes: entra por el WebSocket.
    let big = "x".repeat(2 * 1024 * 1024);
    w.send(WsMessage::text(json!({"type": "state", "data": {"n": 3, "big": big}}).to_string())).await.expect("send");
    for _ in 0..100 {
        if r.backend.state("custom-a").await.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(r.backend.state("custom-a").await, Some(json!({"n": 3, "big": big})));
    assert_eq!(r.backend.state("custom-b").await, None);
}

#[tokio::test]
async fn a_state_too_big_for_the_websocket_is_saved_over_http() {
    let r = started().await;
    let big = json!({"datos": "y".repeat(MAX_WS_MESSAGE + 1024)}).to_string();
    assert_eq!(send(&r, "PUT", &format!("/o/{TOKEN}/__state"), big.as_bytes()).await.0, 204);
    assert_eq!(r.backend.state("custom-a").await.expect("guardado")["datos"].as_str().map(str::len), Some(MAX_WS_MESSAGE + 1024));
    assert_eq!(send(&r, "PUT", &format!("/o/{TOKEN}/__state"), b"[1,2]").await.0, 422, "solo objetos");
    assert_eq!(send(&r, "PUT", &format!("/o/{TOKEN}/__state"), b"no json").await.0, 400);
    assert_eq!(send(&r, "PUT", &format!("/o/{}/__state", "c".repeat(64)), b"{}").await.0, 404);
}

#[tokio::test]
async fn the_page_can_save_list_read_and_delete_its_own_files() {
    let r = started().await;
    let base = format!("/o/{TOKEN}/__files");
    assert_eq!(get(&r, &format!("{base}/")).await.1.rsplit("\r\n\r\n").next(), Some("[]"));
    let blob = vec![42u8; 3 * 1024 * 1024];
    assert_eq!(send(&r, "PUT", &format!("{base}/partida.json"), &blob).await.0, 204);
    assert_eq!(send(&r, "PUT", &format!("{base}/foto.png"), b"PNG").await.0, 204);
    assert_eq!(r.backend.files_changed.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(std::fs::read(r.backend.data_dir("custom-a").join(FILES_DIR).join("partida.json")).expect("leer"), blob);

    let (status, raw) = get(&r, &format!("{base}/")).await;
    assert_eq!(status, 200);
    let list: Value = serde_json::from_str(raw.rsplit("\r\n\r\n").next().expect("cuerpo")).expect("json");
    let names: Vec<&str> = list.as_array().expect("lista").iter().map(|f| f["name"].as_str().expect("nombre")).collect();
    assert_eq!(names, ["foto.png", "partida.json"]);
    assert_eq!(list[1]["size"], json!(blob.len()));

    let (status, raw) = get(&r, &format!("{base}/foto.png")).await;
    assert_eq!(status, 200);
    assert!(raw.to_ascii_lowercase().contains("content-type: image/png") && raw.ends_with("PNG"));
    // Sobrescribir sustituye.
    assert_eq!(send(&r, "PUT", &format!("{base}/foto.png"), b"PNG2").await.0, 204);
    assert!(get(&r, &format!("{base}/foto.png")).await.1.ends_with("PNG2"));

    // Otro overlay no ve estos archivos.
    assert_eq!(get(&r, &format!("/o/{OTHER}/__files/foto.png")).await.0, 404);
    assert_eq!(send(&r, "DELETE", &format!("{base}/foto.png"), b"").await.0, 204);
    assert_eq!(get(&r, &format!("{base}/foto.png")).await.0, 404);
    assert_eq!(send(&r, "DELETE", &format!("{base}/foto.png"), b"").await.0, 404);
}

#[tokio::test]
async fn page_file_names_cannot_be_paths_or_unsafe_types() {
    let r = started().await;
    for bad in ["..%2Fsecreto.txt", "a%2Fb.json", "virus.exe", ".oculto.json", "sin-extension", "CON.json", "%2E%2E"] {
        let (status, _) = send(&r, "PUT", &format!("/o/{TOKEN}/__files/{bad}"), b"x").await;
        assert!(status == 400 || status == 404, "{bad}: {status}");
    }
    assert!(!r._dirs.path().join("data/secreto.txt").exists());
    assert!(!r._dirs.path().join("data/custom-a/secreto.txt").exists());
}

#[tokio::test]
async fn setting_files_are_served_from_the_assets_folder() {
    let r = started().await;
    let dir = r.backend.data_dir("custom-a").join(ASSETS_DIR);
    std::fs::create_dir_all(&dir).expect("dir");
    let name = format!("{}.png", "0".repeat(32));
    std::fs::write(dir.join(&name), "LOGO").expect("w");
    let (status, raw) = get(&r, &format!("/o/{TOKEN}/__assets/{name}")).await;
    assert_eq!(status, 200);
    assert!(raw.ends_with("LOGO"));
    // La app (otro origen) muestra la miniatura; el resto del overlay sigue siendo solo de su origen.
    assert!(raw.to_ascii_lowercase().contains("cross-origin-resource-policy: cross-origin"), "{raw}");
    assert!(get(&r, &format!("/o/{TOKEN}/")).await.1.to_ascii_lowercase().contains("cross-origin-resource-policy: same-origin"));
    assert!(is_asset_path(&format!("/o/{TOKEN}/__assets/{name}")));
    for other in [format!("/o/{TOKEN}/__assets/"), format!("/o/{TOKEN}/__files/{name}"), format!("/o/{TOKEN}/x/__assets/{name}"), format!("/o/{TOKEN}/__assets/a/b")] {
        assert!(!is_asset_path(&other), "{other}");
    }
    assert_eq!(get(&r, &format!("/o/{OTHER}/__assets/{name}")).await.0, 404);
    assert_eq!(send(&r, "PUT", &format!("/o/{TOKEN}/__assets/{name}"), b"x").await.0, 405, "solo lectura");
}

#[tokio::test]
async fn signals_reach_only_their_overlay_and_reload_closes_the_connection() {
    let r = started().await;
    let mut a = ws(&r, TOKEN).await;
    let mut b = ws(&r, OTHER).await;
    for w in [&mut a, &mut b] {
        next_json(w).await;
        next_json(w).await;
    }
    r.backend.signals.send(("custom-a".into(), Signal::Reset)).expect("señal");
    assert_eq!(next_json(&mut a).await, json!({"type": "reset"}));
    r.backend.signals.send(("custom-a".into(), Signal::Reload)).expect("señal");
    assert_eq!(next_json(&mut a).await, json!({"type": "reload"}));
    let end = tokio::time::timeout(std::time::Duration::from_secs(5), a.next()).await.expect("a tiempo");
    assert!(matches!(end, None | Some(Ok(WsMessage::Close(_)) | Err(_))), "tras recargar se cierra: {end:?}");
    // B no recibió nada de eso: lo siguiente que le llega es un evento.
    r.bus.publish(sample_event("para-b"));
    assert_eq!(next_json(&mut b).await["event"]["id"], "para-b");
}

#[tokio::test]
async fn websocket_rejects_unknown_tokens_and_foreign_origins() {
    let r = started().await;
    let bad = format!("ws://{}/o/{}/ws", r.handle.addr, "c".repeat(64));
    assert!(tokio_tungstenite::connect_async(bad).await.is_err());
    let mut req = format!("ws://{}/o/{TOKEN}/ws", r.handle.addr).into_client_request().expect("req");
    req.headers_mut().insert("Origin", "https://evil.example".parse().expect("hdr"));
    assert!(tokio_tungstenite::connect_async(req).await.is_err());
}

#[test]
fn only_object_state_messages_are_accepted() {
    assert_eq!(state_message(r#"{"type":"state","data":{"a":1}}"#), Some(json!({"a": 1})));
    assert_eq!(state_message(r#"{"type":"state","data":null}"#), None);
    assert_eq!(state_message(r#"{"type":"shown","id":"x"}"#), None);
    assert_eq!(state_message(&format!(r#"{{"type":"state","data":{{"a":"{}"}}}}"#, "x".repeat(MAX_WS_MESSAGE))), None);
    assert!(state_message(&format!(r#"{{"type":"state","data":{{"a":"{}"}}}}"#, "x".repeat(1024 * 1024))).is_some(), "1 MB sí");
}
