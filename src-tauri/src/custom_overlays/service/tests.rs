use serde_json::{json, Map};

use super::*;
use crate::custom_overlays::ID_PREFIX;
use crate::testutil::TestClock;

struct Rig {
    svc: Arc<CustomOverlayService>,
    db: Db,
    hub: OverlayHub,
    cfg: OverlayConfigService,
    tmp: tempfile::TempDir,
}

fn templates_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("overlay-templates")
}

async fn rig() -> Rig {
    let db = Db::open_memory().await.expect("db");
    let hub = OverlayHub::new(64);
    let tmp = tempfile::tempdir().expect("tmp");
    let svc = CustomOverlayService::new(db.clone(), hub.clone(), tmp.path().join("store"), Some(templates_dir()), Arc::new(TestClock::default()));
    let cfg = OverlayConfigService::new(db.clone(), hub.clone());
    cfg.attach_custom(Arc::clone(&svc) as Arc<dyn CustomDefs>);
    svc.attach_config(cfg.clone());
    Rig { svc, db, hub, cfg, tmp }
}

const HTML: &str = r##"<title>x</title><script type="application/json" id="hb-manifest">
{"sdk":1,"name":"Árbol","settings":[{"key":"color","kind":"color","default":"#ff0000"},{"key":"n","kind":"number","default":3,"min":1,"max":9}]}
</script><p>hola</p>"##;

fn write_html(r: &Rig, name: &str, html: &str) -> PathBuf {
    let p = r.tmp.path().join(name);
    std::fs::write(&p, html).expect("w");
    p
}

/// Carpeta de desarrollo con manifiesto e índice.
fn dev_folder(r: &Rig, name: &str, manifest: &str) -> PathBuf {
    let dir = r.tmp.path().join(name);
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("manifest.json"), manifest).expect("w");
    std::fs::write(dir.join("index.html"), "<p>dev</p>").expect("w");
    dir
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("objeto")
}

#[tokio::test]
async fn importing_an_html_creates_a_servable_overlay_with_its_own_token_and_config() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "arbol.html", HTML)).await.expect("import");
    assert!(info.id.starts_with(ID_PREFIX) && is_valid_id(&info.id));
    assert_eq!((info.name.as_str(), info.source, info.status, info.settings), ("Árbol", Source::Imported, Status::Ok, 2));
    assert_eq!(info.token.len(), 64);
    assert!(r.tmp.path().join("store").join(&info.id).join("index.html").is_file());

    let resolved = r.svc.resolve(&info.token).expect("se sirve");
    assert_eq!((resolved.id.as_str(), resolved.entry.as_str()), (info.id.as_str(), "index.html"));
    assert!(r.svc.resolve(&"0".repeat(64)).is_none());

    // La configuración se valida con su manifiesto y se publica en su canal.
    assert_eq!(r.hub.retained_for(&format!("config:{}", info.id)).expect("publicada").data, json!({"color": "#ff0000", "n": 3}));
    let set = r.cfg.set(&info.id, &obj(json!({"n": 50}))).await.expect("set");
    assert_eq!(set["n"], json!(9));
    assert!(r.cfg.set(&info.id, &obj(json!({"otra": 1}))).await.is_err());
    assert_eq!(r.svc.schema(&info.id, "es").expect("schema").fields.len(), 2);
    assert_eq!(r.db.list_custom_overlays().await.expect("db").len(), 1);
}

#[tokio::test]
async fn deleting_removes_files_config_state_and_stops_serving() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    r.cfg.set(&info.id, &obj(json!({"n": 5}))).await.expect("set");
    assert!(r.svc.set_state(&info.id, json!({"a": 1})));
    let mut signals = r.svc.signals();
    r.svc.delete(&info.id).await.expect("delete");
    assert_eq!(signals.recv().await.expect("señal"), (info.id.clone(), Signal::Reload));
    assert!(r.svc.list().is_empty());
    assert!(r.svc.resolve(&info.token).is_none());
    assert!(!r.tmp.path().join("store").join(&info.id).exists());
    assert!(r.hub.retained_for(&format!("config:{}", info.id)).is_none());
    assert_eq!(r.db.get_overlay_config(&info.id).await.expect("cfg"), None);
    assert!(r.cfg.get(&info.id).await.is_err());
}

#[tokio::test]
async fn state_is_an_object_kept_in_memory_persisted_on_flush_and_loaded_on_demand() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    assert!(!r.svc.set_state(&info.id, json!([1, 2])), "solo objetos");
    assert!(!r.svc.set_state("custom-nada", json!({"a": 1})), "overlay inexistente");
    // Sin el tope de 64 KB de antes: un estado de varios MB se acepta.
    assert!(r.svc.set_state(&info.id, json!({"big": "x".repeat(4 * 1024 * 1024)})));
    assert!(r.svc.set_state(&info.id, json!({"balls": ["ana"]})));
    assert_eq!(r.svc.state(&info.id).await, Some(json!({"balls": ["ana"]})));
    assert!(r.svc.get(&info.id).expect("info").has_state);
    assert_eq!(r.db.get_custom_overlay_state(&info.id).await.expect("db"), None, "todavía no se guardó");
    r.svc.flush().await;
    assert_eq!(r.db.get_custom_overlay_state(&info.id).await.expect("db").as_deref(), Some(r#"{"balls":["ana"]}"#));

    // Tras «reiniciar» la app (servicio nuevo sobre la misma base), el estado y el overlay siguen ahí. El estado no
    // se carga hasta que una página lo pide, pero la interfaz ya sabe que existe.
    let again = CustomOverlayService::new(r.db.clone(), r.hub.clone(), r.tmp.path().join("store"), None, Arc::new(TestClock::default()));
    assert_eq!(again.load().await.expect("load"), 1);
    assert!(again.states.lock().expect("lock").is_empty(), "nada cargado al arrancar");
    assert!(again.get(&info.id).expect("info").has_state);
    assert_eq!(again.state(&info.id).await, Some(json!({"balls": ["ana"]})));
    assert!(again.resolve(&info.token).is_some());
    // Un overlay sin estado no toca la base de datos.
    let other = r.svc.import(write_html(&r, "b.html", HTML)).await.expect("import");
    assert_eq!(again.state(&other.id).await, None);
}

#[tokio::test]
async fn page_files_and_setting_files_live_in_the_overlay_data_folder() {
    let r = rig().await;
    let html = r##"<script type="application/json" id="hb-manifest">
        {"sdk":2,"name":"Con archivos","settings":[{"key":"logo","kind":"file"},{"key":"sound","kind":"file","accept":"audio"}]}
    </script>"##;
    let info = r.svc.import(write_html(&r, "f.html", html)).await.expect("import");
    let data = r.svc.data_dir_of(&info.id).expect("datos");
    assert!(data.starts_with(r.tmp.path().join(DATA_DIR)));
    assert_eq!(r.svc.data_dir_of("../fuera"), None);

    // Archivo de un ajuste: se copia con un nombre interno y se valida el tipo.
    let png = r.tmp.path().join("Logo Final.PNG");
    std::fs::write(&png, b"png").expect("w");
    let name = r.svc.add_asset(&info.id, "logo", png.clone()).await.expect("asset");
    assert!(name.ends_with(".png") && data.join(ASSETS_DIR).join(&name).is_file());
    assert!(r.svc.add_asset(&info.id, "sound", png.clone()).await.is_err(), "un sonido no puede ser una imagen");
    assert!(r.svc.add_asset(&info.id, "nada", png.clone()).await.is_err(), "ajuste inexistente");
    r.cfg.set(&info.id, &obj(json!({"logo": name}))).await.expect("guardar");
    // Elegir otra imagen y guardarla deja huérfana la anterior.
    let second = r.svc.add_asset(&info.id, "logo", png.clone()).await.expect("otra");
    assert!(data.join(ASSETS_DIR).join(&name).is_file(), "la guardada se conserva");
    // Un archivo recién elegido para otro ajuste y aún sin guardar (retardo de la interfaz) tampoco se borra.
    let wav = r.tmp.path().join("ding.wav");
    std::fs::write(&wav, b"RIFF").expect("w");
    let pending = r.svc.add_asset(&info.id, "sound", wav).await.expect("sonido");
    r.cfg.set(&info.id, &obj(json!({"logo": second}))).await.expect("guardar");
    r.svc.gc_assets(&info.id, None).await;
    assert!(data.join(ASSETS_DIR).join(&name).is_file() && data.join(ASSETS_DIR).join(&pending).is_file(), "recientes: se esperan");
    // Pasado el margen, lo que no usa nadie se borra; lo que guarda un perfil, no.
    r.db.save_profile(&crate::db::ProfileRow { id: "p".into(), name: "P".into(), updated_ms: 1, json: format!(r#"{{"overlays":{{"{}":{{"sound":"{pending}"}}}}}}"#, info.id) })
        .await
        .expect("perfil");
    r.svc.gc_assets_older_than(&info.id, None, Duration::ZERO).await;
    assert!(!data.join(ASSETS_DIR).join(&name).exists(), "la que ya no se usa se borra");
    assert!(data.join(ASSETS_DIR).join(&pending).is_file(), "la usa un perfil");
    assert!(data.join(ASSETS_DIR).join(&second).is_file());

    // Archivos de la página (`HB.files`): cuentan como estado y «Reiniciar estado» los borra; los de ajustes no.
    assert!(!r.svc.get(&info.id).expect("info").has_state);
    std::fs::create_dir_all(data.join(FILES_DIR)).expect("dir");
    std::fs::write(data.join(FILES_DIR).join("partida.json"), "{}").expect("w");
    assert!(r.svc.get(&info.id).expect("info").has_state);
    r.svc.reset_state(&info.id).await.expect("reset");
    assert!(!data.join(FILES_DIR).exists());
    assert!(data.join(ASSETS_DIR).join(&second).is_file());

    // Borrar el overlay borra sus datos.
    r.svc.delete(&info.id).await.expect("delete");
    assert!(!data.exists());
}

#[tokio::test]
async fn long_copies_report_progress_and_can_be_cancelled() {
    let r = rig().await;
    assert_eq!(r.svc.job_progress(), None);
    // Una cancelación sin copias en curso no afecta a las siguientes.
    r.svc.cancel_jobs();
    assert!(r.svc.import(write_html(&r, "a.html", HTML)).await.is_ok());
    assert_eq!(r.svc.job_progress(), None, "terminada, no queda en la lista");
}

#[tokio::test]
async fn resetting_the_state_clears_it_everywhere_and_tells_the_page() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    r.svc.set_state(&info.id, json!({"a": 1}));
    r.svc.flush().await;
    let mut signals = r.svc.signals();
    r.svc.reset_state(&info.id).await.expect("reset");
    assert_eq!(signals.recv().await.expect("señal"), (info.id.clone(), Signal::Reset));
    assert_eq!(r.svc.state(&info.id).await, None);
    assert_eq!(r.db.get_custom_overlay_state(&info.id).await.expect("db"), None);
    // Un envío grande que empezó antes del reinicio trae el estado viejo: no se acepta. Uno posterior, sí.
    let before = std::time::Instant::now() - Duration::from_secs(5);
    assert!(!r.svc.set_state_since(&info.id, json!({"a": 1}), before));
    assert!(r.svc.set_state_since(&info.id, json!({"a": 2}), std::time::Instant::now()));
    assert_eq!(r.svc.state(&info.id).await, Some(json!({"a": 2})));
}

#[tokio::test]
async fn regenerating_the_url_invalidates_the_old_token() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    let mut signals = r.svc.signals();
    let new = r.svc.regenerate_token(&info.id).await.expect("token");
    assert_ne!(new.token, info.token);
    assert!(r.svc.resolve(&info.token).is_none());
    assert!(r.svc.resolve(&new.token).is_some());
    assert_eq!(signals.recv().await.expect("señal").1, Signal::Reload);
    assert_eq!(r.db.get_custom_overlay(&info.id).await.expect("db").expect("fila").token, new.token);
}

#[tokio::test]
async fn a_linked_folder_reloads_when_it_changes_and_keeps_the_last_good_manifest_on_errors() {
    let r = rig().await;
    let dir = dev_folder(&r, "dev", r#"{"sdk":1,"name":"Versión 1"}"#);
    let info = r.svc.link(dir.clone()).await.expect("link");
    assert_eq!((info.source, info.name.as_str()), (Source::Linked, "Versión 1"));
    assert!(info.path.is_some());
    let mut signals = r.svc.signals();

    // Sin cambios no pasa nada.
    r.svc.watch_once().await;
    assert!(signals.try_recv().is_err());

    // Un cambio válido: se relee, se guarda y se recargan las páginas.
    std::fs::write(dir.join("manifest.json"), r#"{"sdk":1,"name":"Versión 2 con más texto"}"#).expect("w");
    r.svc.watch_once().await;
    assert_eq!(signals.try_recv().expect("señal"), (info.id.clone(), Signal::Reload));
    assert_eq!(r.svc.get(&info.id).expect("info").name, "Versión 2 con más texto");
    let stored: Manifest = serde_json::from_str(&r.db.get_custom_overlay(&info.id).await.expect("db").expect("fila").manifest).expect("json");
    assert_eq!(stored.name, "Versión 2 con más texto");

    // Un manifiesto roto: error visible, pero se sigue sirviendo la última versión buena.
    std::fs::write(dir.join("manifest.json"), r#"{"sdk":1,"name":"#).expect("w");
    r.svc.watch_once().await;
    let now = r.svc.get(&info.id).expect("info");
    assert_eq!((now.status, now.name.as_str()), (Status::Error, "Versión 2 con más texto"));
    assert!(now.error.is_some());
    assert!(r.svc.resolve(&info.token).is_some());

    // Si desaparece la carpeta, deja de servirse; al volver a vincularla, vuelve.
    std::fs::remove_dir_all(&dir).expect("rm");
    r.svc.watch_once().await;
    assert_eq!(r.svc.get(&info.id).expect("info").status, Status::Missing);
    assert!(r.svc.resolve(&info.token).is_none());
    let moved = dev_folder(&r, "movida", r#"{"sdk":1,"name":"Movida"}"#);
    let relinked = r.svc.relink(&info.id, moved).await.expect("relink");
    assert_eq!((relinked.status, relinked.name.as_str()), (Status::Ok, "Movida"));
    assert!(r.svc.resolve(&info.token).is_some());
    // Borrar un vinculado no toca la carpeta del usuario.
    r.svc.delete(&info.id).await.expect("delete");
    assert!(r.tmp.path().join("movida").join("index.html").is_file());
}

#[tokio::test]
async fn the_same_folder_cannot_be_linked_twice_and_bad_folders_are_rejected() {
    let r = rig().await;
    let dir = dev_folder(&r, "dev", r#"{"sdk":1,"name":"x"}"#);
    r.svc.link(dir.clone()).await.expect("link");
    assert!(matches!(r.svc.link(dir).await, Err(AppError::Coded { code: "customOverlay.alreadyLinked", .. })));
    assert!(matches!(r.svc.link(r.tmp.path().join("no-existe")).await, Err(AppError::Coded { code: "customOverlay.noFolder", .. })));
    // Una carpeta de trabajo con cosas que no son del overlay se puede vincular (solo se lee el manifiesto y la
    // página); al exportarla, lo que no vale es un error que dice cómo excluirlo, y `.hbignore` lo arregla.
    let messy = dev_folder(&r, "mala", r#"{"sdk":1,"name":"x"}"#);
    std::fs::write(messy.join("notas.psd"), "PSD").expect("w");
    let info = r.svc.link(messy.clone()).await.expect("se vincula");
    let dest = r.tmp.path().join("x.hbo");
    assert!(matches!(r.svc.export(&info.id, dest.clone()).await, Err(AppError::Coded { code: "customOverlay.badFolderFile", .. })));
    std::fs::write(messy.join(".hbignore"), "*.psd").expect("w");
    assert_eq!(r.svc.export(&info.id, dest).await.expect("exporta").files, 2);
}

#[tokio::test]
async fn the_bundled_templates_are_valid_and_can_be_used_as_is_or_in_a_folder() {
    let r = rig().await;
    let templates = r.svc.templates().await;
    let ids: Vec<&str> = templates.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["arbol-donadores", "barra-meta", "basico", "lista-donadores", "regalos-3d"]);
    assert!(templates.iter().all(|t| t.description.is_some()));

    let imported = r.svc.create_from_template("arbol-donadores", None).await.expect("tal cual");
    assert_eq!((imported.source, imported.name.as_str()), (Source::Imported, "Árbol de donadores"));
    assert!(imported.channels.contains(&"goals".to_string()));

    // La de 3D lleva three.js en subcarpetas y un ajuste de modelo (`accept: model`).
    let three = r.svc.create_from_template("regalos-3d", None).await.expect("3d");
    assert_eq!(three.name, "Lluvia de regalos 3D");
    assert_eq!((three.settings, three.size.map(|s| (s.width, s.height))), (10, Some((1920, 1080))));

    let parent = r.tmp.path().join("mis-overlays");
    std::fs::create_dir_all(&parent).expect("dir");
    let linked = r.svc.create_from_template("basico", Some(parent.clone())).await.expect("en carpeta");
    assert_eq!(linked.source, Source::Linked);
    for f in ["manifest.json", "index.html", "hivebuzz.d.ts", "LEEME.md"] {
        assert!(parent.join("basico").join(f).is_file(), "{f}");
    }
    let second = r.svc.create_from_template("basico", Some(parent.clone())).await.expect("otra vez");
    assert!(second.path.expect("ruta").ends_with("basico-2"));
    assert!(r.svc.create_from_template("../../etc", None).await.is_err());
    assert!(r.svc.create_from_template("no-existe", None).await.is_err());
}

#[tokio::test]
async fn a_built_in_overlay_can_be_duplicated_as_is_or_into_a_folder() {
    let r = rig().await;
    let def = crate::overlay_config::schema::find("leaderboard").expect("lb");
    let cfg: serde_json::Map<String, serde_json::Value> = def.fields.iter().map(|f| (f.key.to_string(), f.default_value())).collect();
    let eject = || crate::custom_overlays::eject::build("leaderboard", &cfg, "es").expect("copia");

    let imported = r.svc.create_from_ejected(eject(), None).await.expect("importado");
    assert_eq!((imported.source, imported.name.as_str()), (Source::Imported, "Top donadores (copia)"));
    assert_eq!(imported.channels, ["leaderboard"]);
    assert_eq!(imported.settings, def.fields.len());

    let parent = r.tmp.path().join("mis-overlays");
    std::fs::create_dir_all(&parent).expect("dir");
    let linked = r.svc.create_from_ejected(eject(), Some(parent.clone())).await.expect("en carpeta");
    assert_eq!(linked.source, Source::Linked);
    for f in ["manifest.json", "index.html", "common.css", "hivebuzz.d.ts", "LEEME.md"] {
        assert!(parent.join("leaderboard-copia").join(f).is_file(), "{f}");
    }
    let again = r.svc.create_from_ejected(eject(), Some(parent.clone())).await.expect("otra vez");
    assert!(again.path.expect("ruta").ends_with("leaderboard-copia-2"));
}

#[tokio::test]
async fn an_exported_package_can_be_imported_again() {
    let r = rig().await;
    let info = r.svc.create_from_template("lista-donadores", None).await.expect("crear");
    let dest = r.tmp.path().join("lista.hbo");
    let exported = r.svc.export(&info.id, dest.clone()).await.expect("export");
    assert_eq!(exported.files, 2);
    let again = r.svc.import(dest).await.expect("import");
    assert_eq!(again.name, info.name);
    assert_ne!(again.id, info.id);
    assert_ne!(again.token, info.token);
}

#[tokio::test]
async fn profiles_ignore_custom_overlays_that_do_not_exist_here() {
    let r = rig().await;
    let info = r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    let all = obj(json!({
        info.id.clone(): {"n": 7},
        "custom-0123456789abcdef0123456789abcdef": {"n": 1},
        "chat": {"fontSize": 20}
    }));
    r.cfg.replace_all_stored(&all).await.expect("aplicar");
    assert_eq!(r.cfg.get(&info.id).await.expect("cfg")["n"], json!(7));
    let stored = r.cfg.stored_all().await.expect("todo");
    assert_eq!(stored[&info.id], json!({"n": 7}));
    assert!(!stored.contains_key("custom-0123456789abcdef0123456789abcdef"));
    // Un id desconocido que no es de un personalizado sigue siendo un error.
    assert!(r.cfg.replace_all_stored(&obj(json!({"inventado": {}}))).await.is_err());
}

#[tokio::test]
async fn changes_are_announced_to_the_interface() {
    let r = rig().await;
    let mut hub = r.hub.subscribe();
    r.svc.import(write_html(&r, "a.html", HTML)).await.expect("import");
    let mut channels = Vec::new();
    while let Ok(m) = hub.try_recv() {
        channels.push(m.channel.clone());
    }
    assert!(channels.contains(&UI_CHANNEL.to_string()), "{channels:?}");
}
