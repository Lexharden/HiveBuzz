//! Comandos que invoca la UI.

use std::path::PathBuf;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, State};

use crate::actions::queue::{Outcome, QueueStats};
use crate::app::{AppState, EVT_TTS_INSTALL};
use crate::audio::TAG_SOUND;
use crate::counters::Counters;
use crate::db::KEY_LAST_USERNAME;

/// Último canal de Twitch al que se conectó (para rellenar el campo la próxima vez).
const KEY_LAST_TWITCH_CHANNEL: &str = "twitch_last_channel";
use crate::error::{AppError, Result};
use crate::paths::user_file;
use crate::events::{LiveEvent, Platform};
use crate::goals::Goal;
use crate::leaderboard::{DonorEntry, Scope};
use crate::media::Media;
use crate::overlay_config::schema::{alert_screen_number, registry, OverlayDef};
use crate::rules::model::Rule;
use crate::simulator::SimKind;
use crate::sounds::Sound;
use crate::viewer_groups::ViewerGroup;
use crate::connections::PlatformStatus;
use crate::timers::service::{Control, TimerView};
use crate::timers::TimerConfig;
use crate::tts::policy::{TtsConfig, VoiceInfo};
use crate::tts::provision::{self, Progress, VOICE_CATALOG};
use crate::tts::service::SpeakOptions;

// ---- Conexión y ajustes generales ---------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayInfo {
    pub id: crate::overlay_config::schema::Str,
    /// Clave de i18n del nombre.
    pub name: crate::overlay_config::schema::Str,
    pub url: String,
    /// La misma dirección por HTTPS (para programas que no aceptan `http://`).
    pub https_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub server_port: u16,
    pub server_error: Option<String>,
    pub https_port: Option<u16>,
    pub https_error: Option<String>,
    /// Servidor de los overlays personalizados (otro origen, el puerto del HTTP + 2) y su HTTPS (+ 3).
    pub custom_port: Option<u16>,
    pub custom_error: Option<String>,
    pub custom_https_port: Option<u16>,
    pub custom_https_error: Option<String>,
    pub overlays: Vec<OverlayInfo>,
    /// `http://127.0.0.1:<puerto>/media`: base para mostrar miniaturas de la biblioteca de medios.
    pub media_base: String,
    /// `http://127.0.0.1:<puerto>/gifts`: imágenes de la lista oficial de regalos. `None` si faltan los recursos.
    pub gifts_base: Option<String>,
    pub overlay_token: String,
    pub last_username: Option<String>,
    pub last_twitch_channel: Option<String>,
}

/// Conecta una plataforma. `name` es el @usuario de TikTok o el canal de Twitch.
#[tauri::command]
pub async fn connect(state: State<'_, AppState>, platform: Platform, username: String) -> Result<()> {
    match platform {
        Platform::Tiktok => {
            state.conn.connect(&username).await?;
            // Solo se guarda si la validación del nombre pasó (connect devuelve error si no).
            let clean = crate::connection::normalize_username(&username)?;
            state.db.set_setting(KEY_LAST_USERNAME, &clean).await
        }
        Platform::Twitch => {
            state.connections.service(Platform::Twitch).connect(&username).await?;
            let clean = crate::twitch::normalize_channel(&username)?;
            state.db.set_setting(KEY_LAST_TWITCH_CHANNEL, &clean).await
        }
    }
}

#[tauri::command]
pub async fn disconnect(state: State<'_, AppState>, platform: Platform) -> Result<()> {
    state.connections.service(platform).disconnect().await
}

#[tauri::command(async)]
pub fn get_statuses(state: State<'_, AppState>) -> Vec<PlatformStatus> {
    state.connections.statuses()
}

#[tauri::command]
pub async fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo> {
    let base = format!("http://127.0.0.1:{}", state.server_port);
    let token = &state.overlay_token;
    // Los overlays hablan el idioma de la app (el español es el de fábrica).
    let lang = match state.prefs.get().language.as_str() {
        "es" => String::new(),
        other => format!("&lang={other}"),
    };
    Ok(AppInfo {
        server_port: state.server_port,
        server_error: state.server_error.clone(),
        https_port: state.https_port,
        https_error: state.https_error.clone(),
        custom_port: state.custom_port,
        custom_error: state.custom_error.clone(),
        custom_https_port: state.custom_https_port,
        custom_https_error: state.custom_https_error.clone(),
        overlays: registry()
            .into_iter()
            .map(|d| OverlayInfo {
                url: format!("{base}/overlay/{}?token={token}{lang}", d.id),
                // Con nombre de dominio y no la IP ni `localhost`: TikTok LIVE Studio solo acepta algo con forma de dominio.
                https_url: state.https_port.map(|p| {
                    format!("https://{}:{p}/overlay/{}?token={token}{lang}", crate::server::tls::OVERLAY_HOST, d.id)
                }),
                id: d.id,
                name: d.name,
            })
            .collect(),
        media_base: format!("{base}/media"),
        gifts_base: state.gifts.images_dir().map(|_| format!("{base}/gifts")),
        overlay_token: token.clone(),
        last_username: state.db.get_setting(KEY_LAST_USERNAME).await?,
        last_twitch_channel: state.db.get_setting(KEY_LAST_TWITCH_CHANNEL).await?,
    })
}

/// El nuevo puerto se aplica al reiniciar la app.
#[tauri::command]
pub async fn set_server_port(state: State<'_, AppState>, port: u16) -> Result<()> {
    state.db.set_server_port(port).await
}

#[tauri::command(async)]
pub fn simulate_event(state: State<'_, AppState>, kind: SimKind, platform: Option<Platform>) -> LiveEvent {
    state.sim.emit_for(kind, platform.unwrap_or_default())
}

#[tauri::command]
pub async fn simulate_burst(state: State<'_, AppState>, count: u32, platform: Option<Platform>) -> Result<()> {
    if !(1..=200).contains(&count) {
        return Err(AppError::Invalid("count debe estar entre 1 y 200".into()));
    }
    // La tarea se ejecuta sola; no hace falta esperarla.
    drop(state.sim.burst_for(count, Duration::from_millis(250), platform.unwrap_or_default()));
    Ok(())
}

#[tauri::command]
pub async fn recent_events(state: State<'_, AppState>, limit: u32) -> Result<Vec<LiveEvent>> {
    state.db.recent_events(limit.min(500)).await
}

// ---- Reglas y cola -------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn list_rules(state: State<'_, AppState>) -> Vec<Rule> {
    state.rules.list()
}

#[tauri::command]
pub async fn save_rule(state: State<'_, AppState>, rule: Rule) -> Result<()> {
    state.rules.upsert(rule).await
}

#[tauri::command]
pub async fn delete_rule(state: State<'_, AppState>, id: String) -> Result<bool> {
    state.rules.delete(&id).await
}

#[tauri::command]
pub async fn set_rule_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> Result<()> {
    state.rules.set_enabled(&id, enabled).await
}

/// Botón «probar»: ejecuta la regla con un evento de ejemplo. Devuelve `queued`, `dropped` o `empty`.
#[tauri::command]
pub async fn test_rule(state: State<'_, AppState>, id: String) -> Result<&'static str> {
    Ok(match state.rules.test_rule(&id).await? {
        Outcome::Queued => "queued",
        Outcome::Dropped => "dropped",
        Outcome::Empty => "empty",
    })
}

/// Tipos de acción disponibles (los ejecutores registrados).
#[tauri::command(async)]
pub fn list_action_types(state: State<'_, AppState>) -> Vec<String> {
    state.registry.kinds().into_iter().map(str::to_string).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueInfo {
    pub pending: usize,
    pub running: usize,
    pub jobs: usize,
}

impl From<QueueStats> for QueueInfo {
    fn from(s: QueueStats) -> Self {
        Self { pending: s.pending, running: s.running, jobs: s.jobs }
    }
}

#[tauri::command(async)]
pub fn queue_stats(state: State<'_, AppState>) -> QueueInfo {
    state.queue.stats().into()
}

#[tauri::command]
pub async fn clear_queue(state: State<'_, AppState>) -> Result<()> {
    state.queue.clear().await;
    state.audio.stop_all();
    Ok(())
}

// ---- Sonidos y medios --------------------------------------------------------------------------------

#[tauri::command]
pub async fn list_sounds(state: State<'_, AppState>) -> Result<Vec<Sound>> {
    state.sounds.list().await
}

#[tauri::command]
pub async fn import_sound(state: State<'_, AppState>, path: String, name: Option<String>) -> Result<Sound> {
    state.sounds.import(&user_file(&path, crate::sounds::EXTENSIONS)?, name).await
}

#[tauri::command]
pub async fn update_sound(state: State<'_, AppState>, id: String, name: Option<String>, volume: Option<u8>) -> Result<Sound> {
    state.sounds.update(&id, name, volume).await
}

#[tauri::command]
pub async fn delete_sound(state: State<'_, AppState>, id: String) -> Result<()> {
    state.sounds.delete(&id).await
}

/// Vista previa de un sonido de la biblioteca (con su volumen propio).
#[tauri::command]
pub async fn preview_sound(state: State<'_, AppState>, id: String) -> Result<()> {
    let sound = state
        .sounds
        .get(&id)
        .await?
        .ok_or_else(|| AppError::Invalid("el sonido no existe".into()))?;
    state.audio.play(state.sounds.path_of(&sound), f32::from(sound.volume) / 100.0, TAG_SOUND).await
}

// ---- Grupos de espectadores -------------------------------------------------------------------------

#[tauri::command]
pub async fn list_viewer_groups(state: State<'_, AppState>) -> Result<Vec<ViewerGroup>> {
    Ok(state.viewer_groups.list().await)
}

#[tauri::command]
pub async fn save_viewer_group(state: State<'_, AppState>, group: ViewerGroup) -> Result<ViewerGroup> {
    state.viewer_groups.save(group).await
}

#[tauri::command]
pub async fn delete_viewer_group(state: State<'_, AppState>, id: String) -> Result<()> {
    state.viewer_groups.delete(&id).await
}

/// Cuántas reglas usan el grupo (para avisar antes de borrarlo).
#[tauri::command]
pub async fn viewer_group_usage(state: State<'_, AppState>, id: String) -> Result<usize> {
    let uses = |c: &crate::rules::model::Conditions| c.groups_any.contains(&id) || c.groups_none.contains(&id);
    Ok(state.rules.list().iter().filter(|r| uses(&r.conditions)).count())
}

// ---- MyInstants: buscar, escuchar sin guardar y descargar a la biblioteca ---------------------------------

fn myinstants_dir() -> PathBuf {
    std::env::temp_dir().join("hivebuzz-myinstants")
}

#[tauri::command]
pub async fn myinstants_search(query: String, page: u32) -> Result<Vec<crate::myinstants::Instant>> {
    crate::myinstants::search(&query, page).await
}

/// Escucha un sonido de MyInstants sin añadirlo a la biblioteca (queda en una carpeta temporal).
#[tauri::command]
pub async fn myinstants_preview(state: State<'_, AppState>, file: String) -> Result<()> {
    let path = crate::myinstants::fetch(&file, &myinstants_dir()).await?;
    state.audio.stop_tag(TAG_SOUND);
    state.audio.play(path, 1.0, TAG_SOUND).await
}

/// Descarga un sonido de MyInstants a la biblioteca para usarlo siempre.
#[tauri::command]
pub async fn myinstants_download(state: State<'_, AppState>, file: String, name: String) -> Result<Sound> {
    let path = crate::myinstants::fetch(&file, &myinstants_dir()).await?;
    state.sounds.import(&path, Some(name)).await
}

#[tauri::command(async)]
pub fn stop_audio(state: State<'_, AppState>) {
    state.audio.stop_all();
}

#[tauri::command]
pub async fn list_media(state: State<'_, AppState>) -> Result<Vec<Media>> {
    state.media.list().await
}

#[tauri::command]
pub async fn import_media(state: State<'_, AppState>, path: String, name: Option<String>) -> Result<Media> {
    let allowed: Vec<&str> = crate::media::IMAGE_EXT.iter().chain(crate::media::VIDEO_EXT).copied().collect();
    state.media.import(&user_file(&path, &allowed)?, name).await
}

#[tauri::command]
pub async fn rename_media(state: State<'_, AppState>, id: String, name: String) -> Result<()> {
    state.media.rename(&id, &name).await
}

#[tauri::command]
pub async fn delete_media(state: State<'_, AppState>, id: String) -> Result<()> {
    state.media.delete(&id).await
}

// ---- TTS ------------------------------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub approx_mb: u32,
    pub installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatus {
    pub piper_installed: bool,
    /// La instalación automática de Piper solo existe en Windows.
    pub can_install_piper: bool,
    pub catalog: Vec<CatalogEntry>,
    /// Voces de Piper instaladas que no son del catálogo (modelos importados por el usuario).
    pub custom: Vec<VoiceInfo>,
}

#[tauri::command(async)]
pub fn get_tts_config(state: State<'_, AppState>) -> TtsConfig {
    state.tts.config()
}

#[tauri::command]
pub async fn set_tts_config(state: State<'_, AppState>, config: TtsConfig) -> Result<TtsConfig> {
    state.tts.set_config(config).await
}

#[tauri::command]
pub async fn list_tts_voices(state: State<'_, AppState>) -> Result<Vec<VoiceInfo>> {
    Ok(state.tts.voices().await)
}

#[tauri::command(async)]
pub fn get_tts_status(state: State<'_, AppState>) -> TtsStatus {
    let paths = state.tts.piper_paths();
    TtsStatus {
        piper_installed: paths.exe.is_file(),
        can_install_piper: cfg!(windows),
        catalog: VOICE_CATALOG
            .iter()
            .map(|v| CatalogEntry {
                id: v.id,
                label: v.label,
                approx_mb: v.approx_mb,
                installed: paths.voices_dir.join(format!("{}.onnx", v.id)).is_file(),
            })
            .collect(),
        custom: crate::tts::piper::scan_voices(&paths.voices_dir)
            .into_iter()
            .filter(|v| !VOICE_CATALOG.iter().any(|c| c.id == v.name))
            .collect(),
    }
}

/// Micrófonos disponibles para «no hablar encima».
#[tauri::command]
pub async fn list_mic_devices() -> Vec<crate::mic::MicDevice> {
    tokio::task::spawn_blocking(crate::mic::input_devices).await.unwrap_or_default()
}

/// Salidas de audio detectadas (para elegir dónde suenan los sonidos y la voz).
#[tauri::command]
pub async fn list_audio_outputs() -> Vec<crate::audio::OutputDevice> {
    tokio::task::spawn_blocking(crate::audio::output_devices).await.unwrap_or_default()
}

/// Suena un tono corto por la salida guardada, para comprobar que es la correcta.
#[tauri::command]
pub async fn test_audio_output(state: State<'_, AppState>) -> Result<()> {
    let path = std::env::temp_dir().join("hivebuzz-test-tone.wav");
    std::fs::write(&path, crate::audio::tone_wav_bytes(1, 660.0, 9_000.0))?;
    crate::audio::AudioBackend::play(&*state.audio, path, 1.0, crate::audio::TAG_SOUND).await
}

/// Nivel actual del micrófono y si detecta voz (para calibrar la sensibilidad).
#[tauri::command(async)]
pub fn get_mic_status(state: State<'_, AppState>) -> crate::mic::MicStatus {
    state.mic.status()
}

/// Escucha el micrófono con los ajustes que se están calibrando, sin guardarlos (`None` = volver a lo guardado).
#[tauri::command(async)]
pub fn mic_preview(state: State<'_, AppState>, guard: Option<crate::tts::policy::MicGuard>) {
    state.mic.preview(guard.map(|g| {
        let g = g.sanitized();
        crate::mic::MicSettings { device: g.device, threshold_db: g.threshold_db, hold_ms: g.hold_ms }
    }));
}

/// Lee un texto con la configuración actual (sin pasar por la cola).
#[tauri::command]
pub async fn tts_preview(state: State<'_, AppState>, text: String, voice: Option<String>, platform: Option<crate::events::Platform>) -> Result<()> {
    let platform = platform.unwrap_or_default();
    let vars = [("nickname".to_string(), "Prueba".to_string()), ("platform".to_string(), platform.as_str().to_string())].into();
    state.tts.speak(&text, &vars, voice.as_deref().filter(|v| !v.is_empty()), SpeakOptions::default()).await
}

/// Botón «saltar»: corta la voz actual; la cola sigue con la siguiente.
#[tauri::command(async)]
pub fn tts_skip(state: State<'_, AppState>) {
    state.tts.skip();
}

#[tauri::command]
pub async fn install_piper(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let on = |p: Progress| {
        let _ = app.emit(EVT_TTS_INSTALL, p);
    };
    provision::install_piper(&state.tts_dir, &on).await?;
    state.tts.invalidate_voices();
    Ok(())
}

#[tauri::command]
pub async fn install_piper_voice(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<()> {
    let on = |p: Progress| {
        let _ = app.emit(EVT_TTS_INSTALL, p);
    };
    provision::install_voice(&state.tts.piper_paths().voices_dir, &id, &on).await?;
    state.tts.invalidate_voices();
    Ok(())
}

/// Importa un modelo de Piper propio (`.onnx` con su `.onnx.json` al lado). Devuelve el id de la voz.
#[tauri::command]
pub async fn import_piper_voice(state: State<'_, AppState>, path: String, name: Option<String>) -> Result<String> {
    let voice = provision::import_custom_voice(&state.tts.piper_paths().voices_dir, &user_file(&path, &["onnx"])?, name.as_deref()).await?;
    state.tts.invalidate_voices();
    Ok(format!("piper:{voice}"))
}

#[tauri::command]
pub async fn delete_piper_voice(state: State<'_, AppState>, name: String) -> Result<()> {
    provision::remove_voice(&state.tts.piper_paths().voices_dir, &name).await?;
    state.tts.invalidate_voices();
    Ok(())
}

// ---- Configuración y pruebas de overlays -----------------------------------------------------------------

/// Esquema de todos los overlays (campos, rangos, valores por defecto) para generar el editor.
#[tauri::command(async)]
pub fn list_overlays() -> Vec<OverlayDef> {
    registry()
}

/// Cuántas pantallas de alertas hay creadas.
#[tauri::command]
pub async fn get_alert_screens(state: State<'_, AppState>) -> Result<usize> {
    state.overlay_cfg.screens().await
}

/// Crea o quita pantallas de alertas (de 1 a 20); las quitadas pierden su estilo.
#[tauri::command]
pub async fn set_alert_screens(state: State<'_, AppState>, count: usize) -> Result<usize> {
    state.overlay_cfg.set_screens(count).await
}

#[tauri::command]
pub async fn get_overlay_config(state: State<'_, AppState>, id: String) -> Result<Map<String, Value>> {
    state.overlay_cfg.get(&id).await
}

/// Aplica un parche (solo las opciones que cambian). Si algo es inválido no se aplica nada.
#[tauri::command]
pub async fn set_overlay_config(state: State<'_, AppState>, id: String, patch: Map<String, Value>) -> Result<Map<String, Value>> {
    state.overlay_cfg.set(&id, &patch).await
}

#[tauri::command]
pub async fn reset_overlay_config(state: State<'_, AppState>, id: String) -> Result<Map<String, Value>> {
    state.overlay_cfg.reset(&id).await
}

/// Manda contenido de ejemplo a un overlay para ver cómo queda. Los overlays de estado (metas, timer,
/// ranking, contadores) muestran datos reales y no tienen prueba.
#[tauri::command(async)]
pub fn test_overlay(state: State<'_, AppState>, id: String) -> Result<()> {
    match id.as_str() {
        alert if alert_screen_number(alert).is_some() => state.hub.publish(
            alert,
            json!({
                "id": uuid::Uuid::new_v4().to_string(),
                "title": "Luna",
                "text": "envió 5× Rose",
                "durationMs": 4000,
            }),
        ),
        "chat" => {
            for _ in 0..3 {
                state.sim.emit(SimKind::Chat);
            }
        }
        "feed" => {
            for kind in [SimKind::Follow, SimKind::Chat, SimKind::Gift, SimKind::Share] {
                state.sim.emit(kind);
            }
        }
        "gifts" | "jar" => {
            state.sim.emit(SimKind::Gift);
            state.sim.emit(SimKind::BigGift);
        }
        "songqueue" => {
            // Un ejemplo que no se retiene; a los pocos segundos se vuelve a publicar la cola real.
            let item = |t: &str, a: &str, by: Option<&str>| json!({ "title": t, "artist": a, "image": null, "requestedBy": by });
            state.hub.publish(
                "songqueue",
                json!({ "kind": "queue", "items": [item("Canción de ejemplo", "Artista", Some("luna")), item("Otra canción", "Banda", None), item("Una más", "Alguien", Some("sol"))] }),
            );
            state.hub.publish("songqueue", json!({ "kind": "show", "seconds": 8 }));
            let spotify = std::sync::Arc::clone(&state.spotify);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(9)).await;
                spotify.republish_queue();
            });
        }
        "nowplaying" => {
            // Un ejemplo que no se retiene; a los pocos segundos se vuelve a publicar el estado real.
            state.hub.publish(
                "nowplaying",
                json!({ "kind": "nowplaying", "playing": true, "title": "Canción de ejemplo", "artist": "Artista", "image": null, "progressMs": 60000, "durationMs": 180_000, "requestedBy": "luna" }),
            );
            let spotify = std::sync::Arc::clone(&state.spotify);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(8)).await;
                spotify.republish();
            });
        }
        _ => return Err(AppError::coded("overlay.noTest", "este overlay muestra datos reales y no tiene prueba")),
    }
    Ok(())
}

// ---- Metas ----------------------------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn list_goals(state: State<'_, AppState>) -> Vec<Goal> {
    state.goals.list()
}

#[tauri::command]
pub async fn save_goal(state: State<'_, AppState>, goal: Goal) -> Result<()> {
    state.goals.upsert(goal).await
}

#[tauri::command]
pub async fn delete_goal(state: State<'_, AppState>, id: String) -> Result<bool> {
    state.goals.delete(&id).await
}

#[tauri::command]
pub async fn adjust_goal(state: State<'_, AppState>, id: String, delta: i64) -> Result<()> {
    state.goals.adjust(&id, delta).await
}

#[tauri::command]
pub async fn reset_goal(state: State<'_, AppState>, id: String) -> Result<()> {
    state.goals.reset(&id).await
}

// ---- Jarrón ----------------------------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn jar_state(state: State<'_, AppState>) -> crate::jar::JarState {
    state.jar.state()
}

#[tauri::command]
pub async fn jar_add(state: State<'_, AppState>, delta: i64) -> Result<()> {
    state.jar.add(delta).await;
    Ok(())
}

#[tauri::command(async)]
pub fn jar_set(state: State<'_, AppState>, coins: u64) {
    state.jar.set(coins);
}

#[tauri::command(async)]
pub fn jar_reset(state: State<'_, AppState>) {
    state.jar.reset();
}

// ---- Timers ----------------------------------------------------------------------------------------------------

#[tauri::command(async)]
pub fn list_timers(state: State<'_, AppState>) -> Vec<TimerView> {
    state.timers.list()
}

#[tauri::command]
pub async fn save_timer(state: State<'_, AppState>, config: TimerConfig) -> Result<()> {
    state.timers.upsert(config).await
}

#[tauri::command]
pub async fn delete_timer(state: State<'_, AppState>, id: String) -> Result<bool> {
    state.timers.delete(&id).await
}

/// `op`: `start`, `pause`, `resume`, `reset` o `add` (con `seconds`, puede ser negativo).
#[tauri::command]
pub async fn control_timer(state: State<'_, AppState>, id: String, op: String, seconds: Option<i64>) -> Result<()> {
    let control = match op.as_str() {
        "start" => Control::Start,
        "pause" => Control::Pause,
        "resume" => Control::Resume,
        "reset" => Control::Reset,
        "add" => Control::AddSeconds(seconds.ok_or_else(|| AppError::Invalid("falta «seconds»".into()))?),
        other => return Err(AppError::Invalid(format!("operación de timer desconocida: «{other}»"))),
    };
    state.timers.control(&id, control).await
}

// ---- Ranking, contadores y sesión ----------------------------------------------------------------------

/// `scope`: `session`, `day` o `all`.
#[tauri::command]
pub async fn get_leaderboard(state: State<'_, AppState>, scope: String, limit: u32) -> Result<Vec<DonorEntry>> {
    let scope = match scope.as_str() {
        "session" => Scope::Session,
        "day" => Scope::Day,
        "all" => Scope::All,
        other => return Err(AppError::Invalid(format!("ámbito desconocido: «{other}»"))),
    };
    state.leaderboard.top(scope, limit.min(100)).await
}

#[tauri::command]
pub async fn clear_donor_history(state: State<'_, AppState>) -> Result<()> {
    state.leaderboard.clear_history().await?;
    state.leaderboard.publish().await;
    Ok(())
}

#[tauri::command(async)]
pub fn get_counters(state: State<'_, AppState>) -> Counters {
    state.counters.get()
}

/// Empieza una sesión nueva (vacía el ranking de la sesión y reinicia las metas que así lo piden).
#[tauri::command(async)]
pub fn new_session(state: State<'_, AppState>) -> u64 {
    state.session.start_new()
}

// ---- HTTPS local ----

/// Estado del certificado del HTTPS local en este equipo.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpsStatus {
    /// `None` si este sistema no permite comprobarlo desde la app.
    pub installed: Option<bool>,
    pub ca_path: Option<String>,
    /// Dominio de los overlays por HTTPS.
    pub host: String,
    /// ¿Resuelve el dominio a esta máquina? `false` si no hay internet o el router bloquea las respuestas que
    /// apuntan a `127.0.0.1` (protección «DNS rebinding»); entonces hay que añadirlo al archivo hosts.
    pub dns_ok: bool,
}

/// Comprueba (con límite de tiempo) que el dominio de los overlays apunta a la propia máquina.
async fn overlay_host_resolves_locally() -> bool {
    let lookup = tokio::net::lookup_host((crate::server::tls::OVERLAY_HOST, 0));
    match tokio::time::timeout(std::time::Duration::from_secs(4), lookup).await {
        Ok(Ok(addrs)) => {
            let addrs: Vec<_> = addrs.collect();
            !addrs.is_empty() && addrs.iter().all(|a| a.ip().is_loopback())
        }
        _ => false,
    }
}

#[tauri::command]
pub async fn https_status(state: State<'_, AppState>) -> Result<HttpsStatus> {
    let host = crate::server::tls::OVERLAY_HOST.to_string();
    let dns_ok = overlay_host_resolves_locally().await;
    let Some(tls) = &state.local_tls else { return Ok(HttpsStatus { installed: None, ca_path: None, host, dns_ok }) };
    let installed = match crate::server::tls::ca_status(&tls.ca_name).await {
        crate::server::tls::CaStatus::Installed => Some(true),
        crate::server::tls::CaStatus::NotInstalled => Some(false),
        crate::server::tls::CaStatus::Unsupported => None,
    };
    Ok(HttpsStatus { installed, ca_path: Some(tls.ca_path.to_string_lossy().into_owned()), host, dns_ok })
}

/// Instala la CA local como autoridad de confianza del usuario (el sistema pide confirmación).
#[tauri::command]
pub async fn install_local_ca(state: State<'_, AppState>) -> Result<()> {
    let tls = state.local_tls.as_ref().ok_or_else(|| crate::error::AppError::Server("no hay certificado HTTPS".into()))?;
    crate::server::tls::install_ca(tls).await
}

/// Quita la CA local de las autoridades de confianza del usuario. Los overlays por HTTPS dejarán de funcionar en
/// TikTok LIVE Studio hasta volver a instalarla; por HTTP siguen igual.
#[tauri::command]
pub async fn uninstall_local_ca(state: State<'_, AppState>) -> Result<()> {
    let tls = state.local_tls.as_ref().ok_or_else(|| crate::error::AppError::Server("no hay certificado HTTPS".into()))?;
    crate::server::tls::uninstall_ca(tls).await
}

// ---- Fuentes ----

use crate::fonts::FontFamily;

#[tauri::command(async)]
pub fn list_fonts(state: State<'_, AppState>) -> Vec<FontFamily> {
    state.fonts.list()
}

#[tauri::command]
pub async fn import_font(state: State<'_, AppState>, path: String, name: Option<String>) -> Result<FontFamily> {
    state.fonts.import(&user_file(&path, crate::fonts::FONT_EXT)?, name).await
}

/// Descarga una familia de Google Fonts a la biblioteca local (los overlays la usan sin conectarse a Google).
#[tauri::command]
pub async fn download_google_font(state: State<'_, AppState>, family: String) -> Result<FontFamily> {
    state.fonts.download_google(&family).await
}

#[tauri::command]
pub async fn delete_font(state: State<'_, AppState>, family: String) -> Result<()> {
    state.fonts.delete(&family).await
}

// ---- Catálogo de regalos ----

use crate::gifts::service::ManualGift;
use crate::gifts::GiftView;

/// Tope de resultados de una búsqueda (el catálogo entero son unos cientos).
const MAX_GIFT_RESULTS: usize = 2_000;

/// Regalos del catálogo (lista oficial + aprendidos + hechos a mano), filtrados por nombre, alias o id.
#[tauri::command(async)]
pub fn list_gifts(state: State<'_, AppState>, query: Option<String>, limit: Option<usize>) -> Vec<GiftView> {
    let limit = limit.unwrap_or(MAX_GIFT_RESULTS).clamp(1, MAX_GIFT_RESULTS);
    state.gifts.search(query.as_deref().unwrap_or_default(), limit)
}

#[tauri::command(async)]
pub fn get_gift(state: State<'_, AppState>, key: String) -> Option<GiftView> {
    state.gifts.get(&key)
}

/// Da de alta o corrige un regalo a mano (nombre en español, alias, precio…).
#[tauri::command]
pub async fn save_gift(state: State<'_, AppState>, gift: ManualGift) -> Result<GiftView> {
    state.gifts.save_manual(gift).await
}

/// Borra lo aprendido o hecho a mano de un regalo (si está en la lista oficial, vuelve a sus datos de fábrica).
#[tauri::command]
pub async fn delete_gift(state: State<'_, AppState>, key: String) -> Result<bool> {
    state.gifts.delete(&key).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftsInfo {
    /// Filas del catálogo (variantes juntas).
    pub total: usize,
    /// Regalos de la lista oficial incluida en la app.
    pub official: usize,
    /// Vistos en algún directo.
    pub seen: usize,
    /// Con datos puestos a mano.
    pub manual: usize,
}

#[tauri::command(async)]
pub fn gifts_info(state: State<'_, AppState>) -> GiftsInfo {
    let cat = state.gifts.catalog();
    GiftsInfo {
        total: cat.len(),
        official: state.gifts.reference_len(),
        seen: cat.gifts.iter().filter(|g| g.seen > 0).count(),
        manual: cat.gifts.iter().filter(|g| g.manual).count(),
    }
}
