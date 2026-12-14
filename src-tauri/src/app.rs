//! Estado global de la app y su inicialización (cableado de todos los módulos).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

use crate::actions::clock::{AppClock, Clock};
use crate::actions::queue::{ActionQueue, QueueConfig};
use crate::actions::ExecutorRegistry;
use crate::audio::{AudioBackend, NullAudio, RodioBackend};
use crate::bus::EventBus;
use crate::connection::ConnectionService;
use crate::counters::CounterService;
use crate::custom_overlays::service::CustomOverlayService;
use crate::db::{self, Db};
use crate::error::Result;
use crate::executors::alert::OverlayAlertExecutor;
use crate::executors::points::PointsAdjustExecutor;
use crate::executors::interact::{SpinWheelExecutor, StartPollExecutor};
use crate::executors::keys::{system_backend, PressKeysExecutor};
use crate::executors::netcmd::{TcpSendExecutor, WsSendExecutor};
use crate::executors::obs::{ObsExecutor, ObsService};
use crate::executors::webhook::WebhookExecutor;
use crate::interact::poll::PollService;
use crate::interact::wheel::WheelService;
use crate::executors::internal::{GoalAdjustExecutor, TimerControlExecutor};
use crate::executors::sound::PlaySoundExecutor;
use crate::executors::spotify::SpotifyExecutor;
use crate::executors::tts::TtsExecutor;
use crate::goals::service::{GoalService, GoalTiming};
use crate::jar::JarService;
use crate::viewer_groups::ViewerGroups;
use crate::leaderboard::{LeaderboardService, LeaderboardTiming};
use crate::likeboard::{LikeBoardService, LikeBoardTiming};
use crate::fonts::FontLibrary;
use crate::gifts::service::{GiftService, FLUSH_EVERY as GIFTS_FLUSH_EVERY};
use crate::media::MediaLibrary;
use crate::overlay::{OverlayHub, RecentEvents};
use crate::overlay_config::{CustomDefs, OverlayConfigService};
use crate::points::service::{PointsService, PointsTiming};
use crate::rules::engine::{RuleEngine, SystemSink};
use crate::connections::{ConnectionManager, PlatformStatus};
use crate::events::Platform;
use crate::prefs::PrefsService;
use crate::twitch::auth::TwitchAuth;
use crate::twitch::helix::Helix as TwitchHelix;
use crate::twitch::service::TwitchService;
use crate::twitch::source::TwitchSource;
use crate::profiles::ProfileService;
use crate::spotify::api::HttpSpotify;
use crate::spotify::auth::SpotifyAuth;
use crate::spotify::service::SongService;
use crate::stats::StatsService;
use crate::secrets::{self, KeyringStore, SecretStore};
use crate::server::tls::LocalTls;
use crate::server::{self, ServerHandle};
use crate::session::SessionService;
use crate::simulator::Simulator;
use crate::sounds::SoundLibrary;
use crate::source::sidecar::{RestartConfig, SidecarSource};
use crate::source::tauri_spawner::TauriSpawner;
use crate::source::LiveSource;
use crate::timers::service::{TimerService, TimerTiming};
use crate::mic::MicMonitor;
use crate::ui_sync::{self, fingerprint, Probe, Topic, UiChanged, UiSink, EVT_UI_CHANGED};
use crate::conn_notify;
use tauri_plugin_notification::NotificationExt;
use crate::tts::edge::EdgeEngine;
use crate::tts::engine::TtsEngine;
use crate::tts::piper::{PiperEngine, PiperPaths};
use crate::tts::provision::piper_exe_path;
use crate::tts::sapi::SapiEngine;
use crate::tts::service::{TtsDeps, TtsService};

/// Evento de Tauri con el estado de conexión (`StatusUpdate`).
pub const EVT_STATUS: &str = "connection-status";
/// Evento de Tauri con lotes de `LiveEvent` (array).
pub const EVT_EVENTS: &str = "live-events";
/// Evento de Tauri cuando una regla se dispara (`FiredReport`).
pub const EVT_RULE_FIRED: &str = "rule-fired";
/// Evento de Tauri con el progreso de las instalaciones del TTS (`Progress`).
pub const EVT_TTS_INSTALL: &str = "tts-install-progress";
/// Cada cuánto se envían a la UI los eventos acumulados.
const UI_BATCH_INTERVAL: Duration = Duration::from_millis(50);
/// Eventos que se guardan para la UI mientras la ventana está oculta (lo mismo que conserva el feed).
const UI_HIDDEN_BACKLOG: usize = 300;
/// Etiqueta de la ventana principal: los eventos de la UI van solo a ella.
const MAIN_WINDOW: &str = "main";
/// Eventos recientes que se reenvían a un overlay recién conectado.
const OVERLAY_HISTORY: usize = 80;
/// Tiempo máximo para guardar el estado pendiente al cerrar la app.
const SHUTDOWN_FLUSH_TIMEOUT: Duration = Duration::from_secs(3);
/// Tope para detener el sidecar: su cierre propio, matarlo si no cierra y la confirmación del sistema, con margen.
const SIDECAR_STOP_TIMEOUT: Duration = Duration::from_secs(4);

pub struct AppState {
    /// Conexión de TikTok. Todas están en `connections`.
    pub conn: Arc<ConnectionService>,
    pub connections: ConnectionManager,
    pub twitch: Arc<TwitchService>,
    pub db: Db,
    pub secrets: Arc<dyn SecretStore>,
    pub bus: EventBus,
    pub sim: Simulator,
    pub sidecar: Arc<SidecarSource>,
    pub clock: Arc<dyn Clock>,
    pub hub: OverlayHub,
    pub audio: Arc<dyn AudioBackend>,
    pub sounds: Arc<SoundLibrary>,
    pub media: Arc<MediaLibrary>,
    pub fonts: Arc<FontLibrary>,
    /// Catálogo de regalos (lista oficial + lo aprendido en los directos).
    pub gifts: Arc<GiftService>,
    pub tts: Arc<TtsService>,
    /// Micrófono que pausa el TTS mientras el streamer habla.
    pub mic: Arc<MicMonitor>,
    pub tts_dir: PathBuf,
    pub queue: Arc<ActionQueue>,
    pub registry: ExecutorRegistry,
    pub rules: Arc<RuleEngine>,
    pub session: SessionService,
    pub overlay_cfg: OverlayConfigService,
    pub goals: Arc<GoalService>,
    pub jar: Arc<JarService>,
    pub viewer_groups: Arc<ViewerGroups>,
    pub timers: Arc<TimerService>,
    pub leaderboard: Arc<LeaderboardService>,
    pub likeboard: Arc<LikeBoardService>,
    pub counters: Arc<CounterService>,
    pub points: Arc<PointsService>,
    pub wheel: Arc<WheelService>,
    pub polls: Arc<PollService>,
    pub obs: Arc<ObsService>,
    pub prefs: Arc<PrefsService>,
    pub stats: Arc<StatsService>,
    pub spotify: Arc<SongService>,
    pub spotify_auth: Arc<SpotifyAuth>,
    pub profiles: Arc<ProfileService>,
    pub data_dir: PathBuf,
    pub pending_update: crate::updater::PendingUpdate,
    /// Resultado de la importación pendiente del arranque (se muestra una vez en la UI).
    pub import_notice: Mutex<Option<String>>,
    pub overlay_token: String,
    /// Puerto en el que quedó (o quiso quedar) el servidor local.
    pub server_port: u16,
    /// Si el servidor no pudo arrancar (p. ej. puerto ocupado), el motivo.
    pub server_error: Option<String>,
    /// Puerto del servidor HTTPS (el del HTTP + 1), si pudo arrancar.
    pub https_port: Option<u16>,
    /// Si el HTTPS no pudo arrancar, el motivo (la app funciona igual por HTTP).
    pub https_error: Option<String>,
    /// Certificados del HTTPS local (la CA que el usuario puede instalar).
    pub local_tls: Option<LocalTls>,
    /// Overlays personalizados (importados o vinculados), servidos aparte.
    pub custom: Arc<CustomOverlayService>,
    /// Puerto del servidor de overlays personalizados (el del HTTP + 2), si pudo arrancar.
    pub custom_port: Option<u16>,
    pub custom_error: Option<String>,
    /// Su versión HTTPS (el del HTTP + 3), si pudo arrancar.
    pub custom_https_port: Option<u16>,
    pub custom_https_error: Option<String>,
    _custom_server: Mutex<Option<ServerHandle>>,
    _custom_https_server: Mutex<Option<ServerHandle>>,
    _server: Mutex<Option<ServerHandle>>,
    _https_server: Mutex<Option<ServerHandle>>,
}

impl AppState {
    /// Debe llamarse dentro de un runtime de Tokio.
    pub async fn init(app: AppHandle, data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db = Db::open(&data_dir.join("hivebuzz.db")).await?;
        // Una importación pendiente se aplica ahora, antes de que ningún servicio cargue nada.
        let import_notice = match crate::backup::apply_pending(&db, data_dir, chrono::Utc::now().timestamp_millis()).await {
            Ok(None) => None,
            Ok(Some(s)) => {
                tracing::info!(rules = s.rules, sounds = s.sounds, media = s.media, "configuración importada");
                Some(format!("ok:{}", s.rules))
            }
            Err(e) => {
                tracing::error!(error = %e, "no se pudo aplicar la importación pendiente");
                Some(format!("error:{e}"))
            }
        };
        let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore);
        // El bot de chat de TikTok ya no existe: se borra lo que dejó (las cookies de la sesión de TikTok y su configuración).
        if let Err(e) = secrets::clear_legacy_secrets(secrets.as_ref()) {
            tracing::warn!(error = %e, "no se pudo borrar la sesión de TikTok guardada por versiones anteriores");
        }
        if let Err(e) = db.delete_setting("bot_config").await {
            tracing::warn!(error = %e, "no se pudo borrar la configuración del bot de versiones anteriores");
        }
        let overlay_token = secrets::overlay_token_with_fallback(secrets.as_ref(), &data_dir.join("overlay-token"))?;

        let clock: Arc<dyn Clock> = Arc::new(AppClock::new());
        let bus = EventBus::new(2048);
        let hub = OverlayHub::new(256);

        // Fuente de eventos: el sidecar, supervisado y reiniciado automáticamente.
        let (tx, rx) = mpsc::channel(1024);
        let sidecar = Arc::new(SidecarSource::start(
            TauriSpawner::new(app.clone()),
            tx,
            RestartConfig::default(),
        ));
        let conn = ConnectionService::new(Arc::clone(&sidecar) as Arc<dyn LiveSource>);
        conn.spawn_pump(rx, bus.clone());

        // Twitch: chat sin cuenta; con sesión del dueño, también seguidores y estado del directo.
        let twitch_auth = TwitchAuth::new(Arc::clone(&secrets), Arc::clone(&clock))?;
        let twitch = TwitchService::new(db.clone(), Arc::clone(&twitch_auth));
        if let Err(e) = twitch.load_config().await {
            tracing::error!(error = %e, "no se pudo cargar la configuración de Twitch");
        }
        let (twitch_tx, twitch_rx) = mpsc::channel(1024);
        let twitch_source = TwitchSource::new(twitch_tx, Arc::clone(&twitch_auth), Arc::new(TwitchHelix::new(Arc::clone(&twitch_auth))?), Arc::clone(&clock));
        let twitch_conn = ConnectionService::with_platform(Arc::new(twitch_source) as Arc<dyn LiveSource>, Platform::Twitch);
        twitch_conn.spawn_pump(twitch_rx, bus.clone());
        let connections = ConnectionManager::new(Arc::clone(&conn), twitch_conn);
        let total_viewers = connections.spawn_total_viewers();

        // Sesión de transmisión: qué es «este LIVE» (rankings de sesión, metas con reinicio).
        let session = SessionService::new();
        session.spawn(&bus, conn.subscribe_status());

        // Audio, bibliotecas locales y TTS.
        let audio: Arc<dyn AudioBackend> = match RodioBackend::start() {
            Ok(a) => Arc::new(a),
            Err(e) => {
                tracing::error!(error = %e, "el audio no se pudo iniciar; las acciones de sonido fallarán");
                Arc::new(NullAudio)
            }
        };
        let sounds = Arc::new(SoundLibrary::new(db.clone(), data_dir.join("sounds"), Arc::clone(&clock))?);
        let media = Arc::new(MediaLibrary::new(db.clone(), data_dir.join("media"), Arc::clone(&clock))?);
        let fonts = Arc::new(FontLibrary::new(data_dir.join("fonts"), hub.clone())?);

        // Catálogo de regalos: la lista oficial va con la app (`resources/gifts`); sin ella se sigue sin catálogo.
        let gifts = GiftService::new(db.clone(), Arc::clone(&clock));
        let gifts_dir = match app.path().resolve("gifts", BaseDirectory::Resource) {
            Ok(dir) => Some(dir),
            Err(e) => {
                tracing::warn!(error = %e, "no se encontró la carpeta de la lista de regalos");
                None
            }
        };
        if let Err(e) = gifts.load(gifts_dir).await {
            tracing::error!(error = %e, "no se pudo cargar el catálogo de regalos");
        }

        let tts_dir = data_dir.join("tts");
        let default_piper = PiperPaths { exe: piper_exe_path(&tts_dir), voices_dir: tts_dir.join("voices") };
        let piper_paths = Arc::new(RwLock::new(default_piper.clone()));
        let engines: Vec<Arc<dyn TtsEngine>> = vec![
            Arc::new(PiperEngine::new(Arc::clone(&piper_paths))),
            Arc::new(SapiEngine),
            Arc::new(EdgeEngine),
        ];
        let mic = Arc::new(MicMonitor::new());
        let tts = TtsService::new(TtsDeps {
            engines,
            audio: Arc::clone(&audio),
            clock: Arc::clone(&clock),
            db: db.clone(),
            cache_dir: tts_dir.join("cache"),
            piper_paths,
            default_piper,
            mic: Some(Arc::clone(&mic) as Arc<dyn crate::mic::SpeechDetector>),
        })?;
        tts.load_config().await?;

        // Configuración de los overlays (se publica retenida para que cualquiera que se conecte la reciba).
        let overlay_cfg = OverlayConfigService::new(db.clone(), hub.clone());
        // Overlays personalizados: su configuración la lleva el mismo servicio, con el esquema de su manifiesto.
        let templates_dir = match app.path().resolve("overlay-templates", BaseDirectory::Resource) {
            Ok(dir) if dir.is_dir() => Some(dir),
            Ok(_) | Err(_) => {
                tracing::warn!("no se encontraron las plantillas de overlays");
                None
            }
        };
        let custom = CustomOverlayService::new(db.clone(), hub.clone(), data_dir.join("custom-overlays"), templates_dir, Arc::clone(&clock));
        overlay_cfg.attach_custom(Arc::clone(&custom) as Arc<dyn CustomDefs>);
        custom.attach_config(overlay_cfg.clone());
        match custom.load().await {
            Ok(0) => {}
            Ok(n) => tracing::info!(overlays = n, "overlays personalizados cargados"),
            Err(e) => tracing::error!(error = %e, "no se pudieron cargar los overlays personalizados"),
        }
        if let Err(e) = overlay_cfg.publish_all().await {
            tracing::warn!(error = %e, "no se pudo publicar la configuración de los overlays");
        }

        // Metas, timers, ranking y contadores.
        let goals = GoalService::new(db.clone(), hub.clone());
        if let Err(e) = goals.load().await {
            tracing::error!(error = %e, "no se pudieron cargar las metas");
        }
        let jar = JarService::new(db.clone(), hub.clone(), overlay_cfg.clone());
        if let Err(e) = jar.load().await {
            tracing::error!(error = %e, "no se pudo cargar el jarrón");
        }
        let timers = TimerService::new(db.clone(), hub.clone(), Arc::clone(&clock));
        if let Err(e) = timers.load().await {
            tracing::error!(error = %e, "no se pudieron cargar los timers");
        }

        // Puntos y grupos de espectadores.
        let points = PointsService::new(db.clone(), Arc::clone(&clock));
        if let Err(e) = points.load_config().await {
            tracing::error!(error = %e, "no se pudo cargar la configuración de puntos");
        }
        let viewer_groups = Arc::new(ViewerGroups::new(db.clone()));
        if let Err(e) = viewer_groups.load().await {
            tracing::error!(error = %e, "no se pudieron cargar los grupos de espectadores");
        }

        let wheel = WheelService::new(db.clone(), hub.clone());
        if let Err(e) = wheel.load().await {
            tracing::error!(error = %e, "no se pudo cargar la ruleta");
        }
        let polls = PollService::new(hub.clone(), Arc::clone(&clock));
        let prefs = Arc::new(PrefsService::new(db.clone()));
        if let Err(e) = prefs.load().await {
            tracing::error!(error = %e, "no se pudieron cargar las preferencias");
        }
        audio.set_output(prefs.get().audio_output);
        // Spotify: PKCE sin servidor propio; peticiones desde el chat y «Sonando ahora».
        let spotify_auth = SpotifyAuth::new(Arc::clone(&secrets), Arc::clone(&clock))?;
        let spotify_api = HttpSpotify::new(Arc::clone(&spotify_auth))?;
        let spotify = SongService::new(
            db.clone(),
            Arc::clone(&spotify_auth),
            Arc::new(spotify_api),
            Arc::clone(&points) as Arc<dyn crate::rules::engine::PointsGate>,
            hub.clone(),
            Arc::clone(&clock),
        );
        if let Err(e) = spotify.load_config().await {
            tracing::error!(error = %e, "no se pudo cargar la configuración de Spotify");
        }
        let obs = ObsService::new(db.clone(), Arc::clone(&secrets));
        if let Err(e) = obs.load_config().await {
            tracing::error!(error = %e, "no se pudo cargar la configuración de OBS");
        }

        // Ejecutores: aquí se enchufan; agregar uno nuevo no toca el núcleo.
        let mut registry = ExecutorRegistry::new();
        registry.register(Arc::new(PlaySoundExecutor::new(Arc::clone(&sounds), Arc::clone(&audio))));
        registry.register(Arc::new(OverlayAlertExecutor::new(Arc::clone(&media), hub.clone(), Arc::clone(&sounds), Arc::clone(&audio), overlay_cfg.clone())));
        registry.register(Arc::new(TtsExecutor::new(Arc::clone(&tts))));
        registry.register(Arc::new(SpotifyExecutor::new(Arc::clone(&spotify))));
        registry.register(Arc::new(GoalAdjustExecutor::new(Arc::clone(&goals))));
        registry.register(Arc::new(TimerControlExecutor::new(Arc::clone(&timers))));
        registry.register(Arc::new(PointsAdjustExecutor::new(Arc::clone(&points))));
        registry.register(Arc::new(SpinWheelExecutor::new(Arc::clone(&wheel))));
        registry.register(Arc::new(StartPollExecutor::new(Arc::clone(&polls))));
        // Fase 5: integraciones.
        registry.register(Arc::new(WebhookExecutor::new()?));
        registry.register(Arc::new(TcpSendExecutor));
        registry.register(Arc::new(WsSendExecutor));
        registry.register(Arc::new(PressKeysExecutor::new(system_backend())));
        registry.register(Arc::new(ObsExecutor::new(Arc::clone(&obs))));

        // Cola de acciones (persistente) y motor de reglas.
        let queue = Arc::new(ActionQueue::start(
            registry.clone(),
            Arc::new(db.clone()),
            Arc::clone(&clock),
            QueueConfig::default(),
        ));
        match queue.restore().await {
            Ok(0) => {}
            Ok(n) => tracing::info!(restored = n, "acciones pendientes recuperadas"),
            Err(e) => tracing::warn!(error = %e, "no se pudieron recuperar las acciones pendientes"),
        }
        // Canjes descartados por la cola sin llegar a ejecutarse: se devuelven los puntos.
        {
            let points = Arc::clone(&points);
            queue.on_discard(Arc::new(move |r| {
                let points = Arc::clone(&points);
                tokio::spawn(async move {
                    if let Err(e) = points.refund(&r.user_id, r.cost, &r.reward).await {
                        tracing::error!(reward = %r.reward, error = %e, "no se pudieron devolver los puntos de un canje descartado");
                    }
                });
            }));
        }
        tts.attach_queue(Arc::clone(&queue));
        wheel.attach_queue(Arc::clone(&queue));
        let rules = RuleEngine::new(db.clone(), Arc::clone(&queue), registry.clone(), Arc::clone(&clock));
        match rules.load().await {
            Ok(n) => tracing::info!(rules = n, "reglas cargadas"),
            Err(e) => tracing::error!(error = %e, "no se pudieron cargar las reglas"),
        }

        rules.attach_groups(Arc::clone(&viewer_groups));
        rules.attach_points(Arc::clone(&points) as Arc<dyn crate::rules::engine::PointsGate>);
        rules.attach_gifts(Arc::clone(&gifts));
        goals.attach_gifts(Arc::clone(&gifts));
        timers.attach_gifts(Arc::clone(&gifts));
        // Solo TikTok: los regalos de Twitch no están en el catálogo.
        conn.attach_gifts(Arc::clone(&gifts));

        // Metas y timers avisan al motor de reglas («meta alcanzada», «timer terminado»).
        let sink: Arc<dyn SystemSink> = rules.clone();
        goals.attach_sink(Arc::clone(&sink));
        timers.attach_sink(sink);

        let profiles = ProfileService::new(db.clone(), Arc::clone(&rules), overlay_cfg.clone(), Arc::clone(&clock));
        if let Err(e) = profiles.load().await {
            tracing::error!(error = %e, "no se pudo cargar el perfil activo");
        }
        let leaderboard = LeaderboardService::new(db.clone(), hub.clone(), Arc::new(LeaderboardService::local_today));
        leaderboard.publish().await;
        let likeboard = LikeBoardService::new(db.clone(), hub.clone(), Arc::new(LeaderboardService::local_today));
        likeboard.publish().await;
        let counters = CounterService::new(hub.clone());
        let recent = RecentEvents::new(OVERLAY_HISTORY);
        let stats = StatsService::new(db.clone(), Arc::clone(&clock));

        // Todo lo que escucha el bus.
        rules.spawn(&bus);
        tts.spawn(&bus);
        goals.spawn(&bus, session.subscribe(), GoalTiming::default());
        jar.spawn(&bus, Duration::from_secs(3));
        timers.spawn(&bus, TimerTiming::default());
        leaderboard.spawn(&bus, session.subscribe(), LeaderboardTiming::default());
        likeboard.spawn(&bus, session.subscribe(), LikeBoardTiming::default());
        counters.spawn(&bus, total_viewers.clone(), session.subscribe(), Duration::from_millis(250));
        recent.spawn(&bus);
        stats.spawn(&bus, total_viewers, session.subscribe(), Duration::from_secs(20));
        points.spawn(&bus, session.subscribe(), PointsTiming::default());
        polls.spawn(&bus);
        gifts.spawn(&bus, GIFTS_FLUSH_EVERY);
        spotify.spawn(&bus);
        custom.spawn();

        // Persistencia del log de eventos y su rotación (7 días).
        db::spawn_log_writer(db.clone(), &bus);
        db::spawn_rotation(db.clone());

        // Servidor local para overlays y API. Un fallo aquí no debe impedir usar la app.
        let server_port = db.server_port().await?;
        gifts.set_local_images(format!("http://127.0.0.1:{server_port}/gifts"), overlay_token.clone());
        let server_deps = server::ServerDeps {
            bus: bus.clone(),
            hub: hub.clone(),
            recent,
            media_dir: media.dir().to_path_buf(),
            fonts_dir: fonts.dir().to_path_buf(),
            gifts_dir: gifts.images_dir(),
            token: overlay_token.clone(),
            api: Some(Arc::clone(&rules) as server::api::SharedApi),
            oauth: Some(Arc::clone(&spotify_auth) as server::oauth::SharedOAuth),
        };
        let (server, server_error) = match server::start(&server_deps, server_port).await {
            Ok(h) => (Some(h), None),
            Err(e) => {
                tracing::error!(error = %e, "el servidor local no arrancó");
                (None, Some(e.to_string()))
            }
        };

        // HTTPS local (TikTok LIVE Studio no acepta URLs http). Un fallo aquí tampoco impide usar la app.
        let https_port = server_port.checked_add(1);
        let local_tls = match LocalTls::load_or_create(data_dir) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!(error = %e, "no se pudo preparar el certificado HTTPS");
                None
            }
        };
        let (https_server, https_error) = match (&local_tls, https_port) {
            (Some(tls), Some(port)) => match server::start_https(&server_deps, port, tls).await {
                Ok(h) => (Some(h), None),
                Err(e) => {
                    tracing::warn!(error = %e, "el servidor HTTPS no arrancó");
                    (None, Some(e.to_string()))
                }
            },
            (None, _) => (None, Some("no se pudo crear el certificado HTTPS".to_string())),
            (_, None) => (None, Some("el puerto HTTP es el último posible; no queda puerto para HTTPS".to_string())),
        };

        // Overlays personalizados: otro servidor (otro origen) en los dos puertos siguientes. Tampoco es imprescindible.
        let custom_deps = server::custom::CustomDeps {
            bus: bus.clone(),
            hub: hub.clone(),
            recent: server_deps.recent.clone(),
            backend: Arc::clone(&custom) as server::custom::SharedCustom,
        };
        let (custom_server, custom_port, custom_error) = match server_port.checked_add(2) {
            Some(port) => match server::start_custom(&custom_deps, port).await {
                Ok(h) => (Some(h), Some(port), None),
                Err(e) => {
                    tracing::warn!(error = %e, "el servidor de overlays personalizados no arrancó");
                    (None, None, Some(e.to_string()))
                }
            },
            None => (None, None, Some("no queda puerto para los overlays personalizados".to_string())),
        };
        let (custom_https_server, custom_https_port, custom_https_error) = match (&local_tls, server_port.checked_add(3)) {
            (Some(tls), Some(port)) => match server::start_custom_https(&custom_deps, port, tls).await {
                Ok(h) => (Some(h), Some(port), None),
                Err(e) => {
                    tracing::warn!(error = %e, "el servidor HTTPS de overlays personalizados no arrancó");
                    (None, None, Some(e.to_string()))
                }
            },
            (None, _) => (None, None, Some("no se pudo crear el certificado HTTPS".to_string())),
            (_, None) => (None, None, Some("no queda puerto para los overlays personalizados por HTTPS".to_string())),
        };

        spawn_ui_sync(app.clone(), &hub, &queue, &spotify);
        spawn_ui_forwarders(app, &connections, &bus, &rules, &prefs);

        Ok(Self {
            conn,
            connections,
            twitch,
            db,
            secrets,
            sim: Simulator::new(bus.clone()).with_gifts(Arc::clone(&gifts)),
            bus,
            sidecar,
            clock,
            hub,
            audio,
            sounds,
            media,
            fonts,
            gifts,
            tts,
            mic,
            tts_dir,
            queue,
            registry,
            rules,
            session,
            overlay_cfg,
            goals,
            jar,
            viewer_groups,
            timers,
            leaderboard,
            likeboard,
            counters,
            points,
            wheel,
            polls,
            obs,
            prefs,
            stats,
            spotify,
            spotify_auth,
            profiles,
            data_dir: data_dir.to_path_buf(),
            pending_update: crate::updater::PendingUpdate::default(),
            import_notice: Mutex::new(import_notice),
            overlay_token,
            server_port,
            server_error,
            https_port: https_server.as_ref().and(https_port),
            https_error,
            local_tls,
            custom,
            custom_port,
            custom_error,
            custom_https_port,
            custom_https_error,
            _custom_server: Mutex::new(custom_server),
            _custom_https_server: Mutex::new(custom_https_server),
            _server: Mutex::new(server),
            _https_server: Mutex::new(https_server),
        })
    }

    /// Cierre ordenado: guarda el estado pendiente y detiene audio, cola y sidecar. Espera (con tope) a que el
    /// proceso del sidecar haya terminado, para no dejarlo vivo tras salir.
    pub fn shutdown(&self) {
        self.audio.stop_all();
        self.queue.shutdown();
        tauri::async_runtime::block_on(async {
            let (stopped, ()) = tokio::join!(self.sidecar.shutdown_and_wait(SIDECAR_STOP_TIMEOUT), self.persist());
            if !stopped {
                tracing::warn!("el sidecar no terminó a tiempo al cerrar");
            }
        });
    }

    /// Antes de instalar una actualización: guarda el estado y detiene el sidecar, esperando a que su proceso termine
    /// (el instalador tiene que poder sobrescribir su ejecutable). Si la instalación falla, [`Self::update_failed`].
    pub async fn prepare_update(&self) {
        let (stopped, ()) = tokio::join!(self.sidecar.suspend(SIDECAR_STOP_TIMEOUT), self.persist());
        if !stopped {
            tracing::warn!("el sidecar no terminó a tiempo antes de instalar la actualización");
        }
    }

    /// La instalación no siguió adelante: la app sigue abierta, así que el sidecar vuelve (y con él la conexión).
    pub fn update_failed(&self) {
        self.sidecar.resume();
    }

    /// Vuelca a SQLite lo que vive en memoria (metas, timers, puntos, estadísticas, donaciones).
    /// Mejor esfuerzo y con tope de tiempo: cerrar o actualizar no debe quedarse esperando a la base de datos.
    pub async fn persist(&self) {
        let flush = async {
            self.goals.flush().await;
            self.jar.flush().await;
            self.timers.flush().await;
            if let Err(e) = self.points.flush().await {
                tracing::warn!(error = %e, "no se pudieron guardar los puntos pendientes");
            }
            if let Err(e) = self.stats.flush().await {
                tracing::warn!(error = %e, "no se pudieron guardar las estadísticas pendientes");
            }
            if let Err(e) = self.leaderboard.flush().await {
                tracing::warn!(error = %e, "no se pudieron guardar las donaciones pendientes");
            }
            if let Err(e) = self.likeboard.flush().await {
                tracing::warn!(error = %e, "no se pudieron guardar los likes pendientes");
            }
            self.custom.flush().await;
            if let Err(e) = self.gifts.flush().await {
                tracing::warn!(error = %e, "no se pudo guardar el catálogo de regalos");
            }
        };
        if tokio::time::timeout(SHUTDOWN_FLUSH_TIMEOUT, flush).await.is_err() {
            tracing::warn!("se agotó el tiempo guardando el estado al cerrar");
        }
    }
}

/// Avisos de «esto cambió» a la ventana (sustituyen a las consultas periódicas de cada pantalla).
fn spawn_ui_sync(app: AppHandle, hub: &OverlayHub, queue: &Arc<ActionQueue>, spotify: &Arc<SongService>) {
    struct MainWindow(AppHandle);
    impl UiSink for MainWindow {
        fn changed(&self, change: UiChanged) {
            if let Err(e) = self.0.emit_to(MAIN_WINDOW, EVT_UI_CHANGED, change) {
                tracing::warn!(error = %e, "no se pudo avisar de cambios a la UI");
            }
        }
    }
    let queue = Arc::clone(queue);
    let spotify = Arc::clone(spotify);
    let probes = vec![
        Probe {
            topic: Topic::Queue,
            read: Box::new(move || {
                let s = queue.stats();
                fingerprint(&(s.pending, s.running, s.jobs))
            }),
        },
        Probe {
            topic: Topic::Spotify,
            read: Box::new(move || {
                let s = spotify.status(String::new());
                fingerprint(&(s.connected, s.client_id_set, s.pending_requests))
            }),
        },
    ];
    ui_sync::spawn(Arc::new(MainWindow(app)), hub, probes, Arc::new(ui_sync::ui_visible));
}

/// Reenvía a la ventana principal el estado de conexión, los eventos (en lotes) y los disparos de reglas.
/// Con la ventana oculta en la bandeja no se envían eventos ni disparos: se guardan los últimos
/// [`UI_HIDDEN_BACKLOG`] eventos y llegan juntos al volver a mostrarla. Si en ese tiempo se cae una conexión,
/// se avisa con una notificación del sistema (ver [`conn_notify`]).
fn spawn_ui_forwarders(app: AppHandle, connections: &ConnectionManager, bus: &EventBus, rules: &Arc<RuleEngine>, prefs: &Arc<PrefsService>) {
    for (platform, mut status) in connections.subscribe_statuses() {
        let status_app = app.clone();
        let prefs = Arc::clone(prefs);
        tokio::spawn(async move {
            let mut tracker = conn_notify::Tracker::default();
            while status.changed().await.is_ok() {
                let current = PlatformStatus { platform, status: status.borrow_and_update().clone() };
                let notice = tracker.update(current.status.state);
                if let Err(e) = status_app.emit_to(MAIN_WINDOW, EVT_STATUS, current) {
                    tracing::warn!(error = %e, "no se pudo emitir el estado a la UI");
                }
                let p = prefs.get();
                if let Some(notice) = notice.filter(|_| p.notify_connection && !ui_sync::ui_visible()) {
                    let (title, body) = conn_notify::text(notice, platform, &p.language);
                    if let Err(e) = status_app.notification().builder().title(title).body(body).show() {
                        tracing::warn!(error = %e, "no se pudo mostrar la notificación de conexión");
                    }
                }
            }
        });
    }

    let mut fired = rules.subscribe_fired();
    let fired_app = app.clone();
    tokio::spawn(async move {
        loop {
            match fired.recv().await {
                // El destello de «regla disparada» solo tiene sentido si alguien mira.
                Ok(report) if ui_sync::ui_visible() => {
                    let _ = fired_app.emit_to(MAIN_WINDOW, EVT_RULE_FIRED, report);
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let mut events = bus.subscribe();
    tokio::spawn(async move {
        let mut pending = std::collections::VecDeque::new();
        let mut tick = tokio::time::interval(UI_BATCH_INTERVAL);
        loop {
            tokio::select! {
                ev = events.recv() => match ev {
                    Ok(ev) => {
                        pending.push_back(ev);
                        if pending.len() > UI_HIDDEN_BACKLOG {
                            pending.pop_front();
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        tracing::warn!(missed = n, "la UI se quedó atrás en el bus");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                _ = tick.tick() => {
                    if !pending.is_empty() && ui_sync::ui_visible() {
                        if let Err(e) = app.emit_to(MAIN_WINDOW, EVT_EVENTS, &*pending.make_contiguous()) {
                            tracing::warn!(error = %e, "no se pudo emitir eventos a la UI");
                        }
                        pending.clear();
                    }
                }
            }
        }
    });
}
