// El código de producción no debe poder entrar en pánico: con `panic = "abort"` un pánico cierra la app en pleno directo.
// Los errores se propagan con `Result`; los tests pueden usar `unwrap`/`expect`.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod actions;
pub mod app;
pub mod audio;
pub mod backup;
pub mod boot;
pub mod bus;
pub mod commands;
pub mod commands_app;
pub mod commands_community;
pub mod commands_custom;
pub mod commands_integrations;
pub mod commands_spotify;
pub mod commands_twitch;
pub mod conn_notify;
pub mod connection;
pub mod connections;
pub mod counters;
pub mod custom_overlays;
pub mod db;
pub mod disk;
pub mod error;
pub mod events;
pub mod executors;
pub mod fonts;
pub mod gifts;
pub mod goals;
pub mod jar;
pub mod interact;
pub mod leaderboard;
pub mod likeboard;
pub mod logs;
pub mod media;
pub mod mic;
pub mod myinstants;
pub mod overlay;
pub mod overlay_config;
pub mod paths;
pub mod points;
pub mod profiles;
pub mod prefs;
pub mod rules;
pub mod secrets;
pub mod session;
pub mod server;
pub mod simulator;
pub mod spotify;
pub mod stats;
pub mod source;
pub mod sounds;
pub mod timers;
#[cfg(test)]
pub mod testutil;
pub mod twitch;
pub mod tray;
pub mod tts;
pub mod ui_sync;
pub mod updater;
pub mod viewer_groups;

use tauri::{Manager, RunEvent};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::EnvFilter;

use crate::app::AppState;

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,hive_buzz_lib=debug,sidecar=debug"));
    // Si ya hay un subscriber instalado (tests, recarga) no es un error.
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(logs::BufferLayer(logs::global().clone()))
        .try_init();
}

/// Con `panic = "abort"` la app muere sin más: antes se deja constancia del motivo en el registro (y en `hivebuzz.log`).
fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "HiveBuzz ha fallado de forma inesperada");
        previous(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();
    install_panic_hook();

    let builder = tauri::Builder::default();
    // Debe ir primero: una segunda instancia abriría la misma base de datos, otro sidecar y otra
    // conexión, y repetiría las acciones pendientes de la cola. En su lugar se muestra la ventana.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)));
    let result = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // Recuerda tamaño, posición y maximizado de la ventana; la visibilidad no (arrancar minimizado decide eso).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(tauri_plugin_window_state::StateFlags::all() & !tauri_plugin_window_state::StateFlags::VISIBLE)
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .on_window_event(|window, event| {
            // Con «cerrar a la bandeja» la ventana solo se oculta; se sale desde el menú de la bandeja.
            // Solo la ventana principal: la de inicio de sesión de TikTok debe cerrarse de verdad.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let to_tray = window.try_state::<AppState>().is_some_and(|s| s.prefs.get().close_to_tray);
                if to_tray {
                    api.prevent_close();
                    if window.hide().is_ok() {
                        ui_sync::set_ui_visible(false);
                    }
                }
            }
        })
        .setup(|app| {
            // `HIVEBUZZ_DATA_DIR` permite usar otra carpeta de datos (pruebas, instalación portátil) sin tocar la real.
            let data_dir = match std::env::var_os("HIVEBUZZ_DATA_DIR").filter(|v| !v.is_empty()) {
                Some(dir) => std::path::PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let _ = std::fs::create_dir_all(&data_dir);
            logs::global().enable_file(data_dir.join("hivebuzz.log"));
            app.manage(boot::Boot::default());
            // La bandeja existe desde el primer momento (en español; se traduce al leer las preferencias).
            if let Err(e) = tray::install(app.handle(), "es") {
                tracing::warn!(error = %e, "no se pudo crear el icono de la bandeja");
            }
            // Icono de la ventana (barra de tareas, Alt+Tab): el de HiveBuzz, nunca el de Tauri por defecto.
            if let (Some(w), Some(icon)) = (app.get_webview_window("main"), app.default_window_icon()) {
                if let Err(e) = w.set_icon(icon.clone()) {
                    tracing::warn!(error = %e, "no se pudo poner el icono de la ventana");
                }
            }
            // Arranque con el sistema (`--minimized`): se oculta ya, sin esperar a las preferencias; si resulta que
            // no hay que empezar minimizado, se muestra al terminar de arrancar.
            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if launched_minimized {
                if let Some(w) = app.get_webview_window("main") {
                    if w.hide().is_ok() {
                        ui_sync::set_ui_visible(false);
                    }
                }
            }
            // El resto, en segundo plano: la ventana muestra el splash mientras tanto (ver `boot`).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let started = std::time::Instant::now();
                let status = match AppState::init(handle.clone(), &data_dir).await {
                    Ok(state) => {
                        let prefs = state.prefs.get();
                        handle.manage(state);
                        tray::set_language(&handle, &prefs.language);
                        if launched_minimized && !prefs.start_minimized {
                            tray::show_main(&handle);
                        }
                        tracing::info!(ms = started.elapsed().as_millis() as u64, "HiveBuzz listo");
                        boot::BootStatus::Ready
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "no se pudo iniciar HiveBuzz");
                        // Aunque se arrancara minimizado: un fallo tiene que verse.
                        tray::show_main(&handle);
                        boot::BootStatus::Failed { error: e.to_string() }
                    }
                };
                if let Some(b) = handle.try_state::<boot::Boot>() {
                    b.set(&handle, status);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot::app_status,
            commands::connect,
            commands::disconnect,
            commands::get_statuses,
            commands::get_app_info,
            commands_custom::list_custom_overlays,
            commands_custom::custom_overlay_schema,
            commands_custom::inspect_custom_overlay,
            commands_custom::import_custom_overlay,
            commands_custom::link_custom_overlay,
            commands_custom::relink_custom_overlay,
            commands_custom::delete_custom_overlay,
            commands_custom::reload_custom_overlay,
            commands_custom::reset_custom_overlay_state,
            commands_custom::regenerate_custom_overlay_url,
            commands_custom::export_custom_overlay,
            commands_custom::open_custom_overlay_folder,
            commands_custom::list_overlay_templates,
            commands_custom::create_custom_overlay_from_template,
            commands_custom::eject_overlay,
            commands_custom::cancel_custom_overlay_jobs,
            commands_custom::add_custom_overlay_asset,
            commands::set_server_port,
            commands::https_status,
            commands::list_fonts,
            commands::import_font,
            commands::download_google_font,
            commands::delete_font,
            commands::list_gifts,
            commands::get_gift,
            commands::save_gift,
            commands::delete_gift,
            commands::gifts_info,
            commands::install_local_ca,
            commands::uninstall_local_ca,
            commands::simulate_event,
            commands::simulate_burst,
            commands::recent_events,
            commands::list_rules,
            commands::save_rule,
            commands::delete_rule,
            commands::set_rule_enabled,
            commands::test_rule,
            commands::list_action_types,
            commands::queue_stats,
            commands::clear_queue,
            commands::list_sounds,
            commands::import_sound,
            commands::update_sound,
            commands::delete_sound,
            commands::preview_sound,
            commands::list_viewer_groups,
            commands::save_viewer_group,
            commands::delete_viewer_group,
            commands::viewer_group_usage,
            commands::myinstants_search,
            commands::myinstants_preview,
            commands::myinstants_download,
            commands::stop_audio,
            commands::list_media,
            commands::import_media,
            commands::rename_media,
            commands::delete_media,
            commands::get_tts_config,
            commands::set_tts_config,
            commands::list_tts_voices,
            commands::get_tts_status,
            commands::tts_preview,
            commands::tts_skip,
            commands::install_piper,
            commands::install_piper_voice,
            commands::import_piper_voice,
            commands::delete_piper_voice,
            commands::list_mic_devices,
            commands::list_audio_outputs,
            commands::test_audio_output,
            commands::get_mic_status,
            commands::mic_preview,
            commands::list_overlays,
            commands::get_alert_screens,
            commands::set_alert_screens,
            commands::get_overlay_config,
            commands::set_overlay_config,
            commands::reset_overlay_config,
            commands_app::export_overlay_theme,
            commands_app::import_overlay_theme,
            commands::test_overlay,
            commands::list_goals,
            commands::save_goal,
            commands::delete_goal,
            commands::adjust_goal,
            commands::reset_goal,
            commands::jar_state,
            commands::jar_add,
            commands::jar_set,
            commands::jar_reset,
            commands::list_timers,
            commands::save_timer,
            commands::delete_timer,
            commands::control_timer,
            commands::get_leaderboard,
            commands::clear_donor_history,
            commands::get_counters,
            commands::new_session,
            commands_community::get_points_config,
            commands_community::set_points_config,
            commands_community::list_viewers,
            commands_community::viewer_history,
            commands_community::adjust_viewer_points,
            commands_community::set_viewer_points,
            commands_community::delete_viewer,
            commands_community::clear_viewers,
            commands_community::export_viewers_csv,
            commands_community::import_viewers_csv,
            commands_community::get_wheel_config,
            commands_community::set_wheel_config,
            commands_community::spin_wheel_test,
            commands_community::get_poll,
            commands_community::start_poll,
            commands_community::stop_poll,
            commands_community::clear_poll,
            commands_integrations::get_obs_config,
            commands_integrations::set_obs_config,
            commands_integrations::has_obs_password,
            commands_integrations::set_obs_password,
            commands_integrations::test_obs,
            commands_integrations::test_webhook,
            commands_app::get_app_prefs,
            commands_app::set_app_prefs,
            commands_app::get_autostart,
            commands_app::set_autostart,
            commands_app::get_logs,
            commands_app::clear_logs,
            commands_app::report_ui_error,
            commands_app::export_logs,
            commands_app::list_streams,
            commands_app::get_stream,
            commands_app::delete_stream,
            commands_app::list_profiles,
            commands_app::active_profile,
            commands_app::save_profile,
            commands_app::apply_profile,
            commands_app::rename_profile,
            commands_app::delete_profile,
            commands_app::export_config,
            commands_app::import_config,
            commands_app::has_pending_import,
            commands_app::cancel_pending_import,
            commands_app::take_import_notice,
            commands_app::restart_app,
            commands_app::check_update,
            commands_app::list_releases,
            commands_app::prepare_release,
            commands_app::install_update,
            commands_twitch::twitch_status,
            commands_twitch::twitch_get_config,
            commands_twitch::twitch_set_config,
            commands_twitch::twitch_login_start,
            commands_twitch::twitch_login_state,
            commands_twitch::twitch_login_cancel,
            commands_twitch::twitch_logout,
            commands_twitch::twitch_open_activation,
            commands_spotify::spotify_get_config,
            commands_spotify::spotify_set_config,
            commands_spotify::spotify_status,
            commands_spotify::spotify_connect,
            commands_spotify::spotify_disconnect,
            commands_spotify::spotify_queue_test,
            commands_spotify::spotify_control,
            commands_spotify::spotify_overview,
        ])
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(|handle, event| {
            // Al salir se detiene el audio, la cola y el sidecar (si no, este último cierra al cerrarse su stdin).
            if let RunEvent::Exit = event {
                if let Some(state) = handle.try_state::<AppState>() {
                    state.shutdown();
                }
            }
        }),
        Err(e) => {
            tracing::error!(error = %e, "no se pudo iniciar HiveBuzz");
            eprintln!("No se pudo iniciar HiveBuzz: {e}");
            std::process::exit(1);
        }
    }
}
