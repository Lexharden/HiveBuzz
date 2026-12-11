use std::io::Write;

use serde_json::json;

use super::*;
use crate::goals::{GoalKind, OnReach};
use crate::rules::model::{ActionPlan, ActionSpec, Conditions, PlanMode, Step, Trigger};
use crate::timers::{TimerConfig, TimerState};

fn rule(id: &str) -> Rule {
    Rule {
        id: id.into(),
        name: format!("regla {id}"),
        enabled: true,
        trigger: Trigger::Follow,
        conditions: Conditions::default(),
        plan: ActionPlan { mode: PlanMode::Sequence, steps: vec![Step { delay_ms: 0, action: ActionSpec::new("noop", json!({})) }] },
        priority: None,
        ttl_ms: 60_000,
        cost_points: None,
        replaces_general: false,
    }
}

struct Install {
    dir: tempfile::TempDir,
    db: Db,
}

impl Install {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sounds")).unwrap();
        std::fs::create_dir_all(dir.path().join("media")).unwrap();
        Self { dir, db: Db::open_memory().await.unwrap() }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }
}

/// Una instalación con de todo un poco.
async fn populated() -> Install {
    let i = Install::new().await;
    i.db.save_rule(&rule("a"), 1).await.unwrap();
    i.db.save_rule(&rule("b"), 2).await.unwrap();
    i.db
        .save_goal(&Goal {
            id: "g".into(),
            name: "Meta".into(),
            kind: GoalKind::Likes,
            target: 100,
            current: 7,
            on_reach: OnReach::Stop,
            reset_on_session: false,
            reached_count: 0,
        })
        .await
        .unwrap();
    i.db
        .save_timers(&[StoredTimer {
            config: TimerConfig { id: "t".into(), name: "Timer".into(), start_seconds: 60, max_seconds: None, mode: Default::default(), extensions: vec![] },
            state: TimerState::idle(60_000),
        }])
        .await
        .unwrap();
    std::fs::write(i.path("sounds/s1.wav"), b"RIFFsound").unwrap();
    i.db.insert_sound(&Sound { id: "s1".into(), name: "Ding".into(), file: "s1.wav".into(), volume: 80, created_ms: 1 }).await.unwrap();
    std::fs::write(i.path("media/m1.png"), b"PNGimage").unwrap();
    i.db.insert_media(&Media { id: "m1".into(), name: "Logo".into(), file: "m1.png".into(), kind: MediaKind::Image, created_ms: 1 }).await.unwrap();
    i.db.set_overlay_config("alerts", r#"{"fontSize":40}"#).await.unwrap();
    i.db.set_setting("points_config", r#"{"enabled":true}"#).await.unwrap();
    // Cosas que NO deben viajar.
    i.db.set_setting("server_port", "9999").await.unwrap();
    i.db.set_setting("last_username", "alguien").await.unwrap();
    i
}

fn zip_with(path: &Path, config: &str, files: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file(CONFIG_ENTRY, opts).unwrap();
    zip.write_all(config.as_bytes()).unwrap();
    for (name, bytes) in files {
        zip.start_file(*name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn config(extra: Value) -> String {
    let mut base = json!({ "format": 1, "app": "hivebuzz", "version": "x", "exportedMs": 0 });
    base.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap());
    base.to_string()
}

#[tokio::test]
async fn export_then_import_restores_everything_on_a_fresh_install() {
    let src = populated().await;
    let file = src.path("backup.zip");
    let summary = export(&src.db, src.dir.path(), &file, "0.1.0", 123).await.unwrap();
    assert_eq!((summary.rules, summary.goals, summary.timers, summary.sounds, summary.media, summary.overlays), (2, 1, 1, 1, 1, 1));
    assert!(summary.skipped.is_empty());

    let dst = Install::new().await;
    // Un estado previo que la importación sustituye.
    dst.db.save_rule(&rule("vieja"), 1).await.unwrap();
    let staged = stage_import(&file, dst.dir.path()).unwrap();
    assert_eq!(staged.rules, 2);
    assert!(has_pending(dst.dir.path()));
    let applied = apply_pending(&dst.db, dst.dir.path(), 5).await.unwrap().unwrap();
    assert_eq!(applied.sounds, 1);
    assert!(!has_pending(dst.dir.path()), "el pendiente se consume");

    assert_eq!(dst.db.list_rules().await.unwrap().iter().map(|r| r.id.clone()).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(dst.db.list_goals().await.unwrap()[0].current, 7);
    assert_eq!(dst.db.list_timers().await.unwrap().len(), 1);
    assert_eq!(dst.db.get_overlay_config("alerts").await.unwrap().as_deref(), Some(r#"{"fontSize":40}"#));
    assert_eq!(dst.db.get_setting("points_config").await.unwrap().as_deref(), Some(r#"{"enabled":true}"#));
    assert_eq!(std::fs::read(dst.path("sounds/s1.wav")).unwrap(), b"RIFFsound");
    assert_eq!(std::fs::read(dst.path("media/m1.png")).unwrap(), b"PNGimage");
    assert_eq!(dst.db.list_sounds().await.unwrap()[0].volume, 80);
    assert_eq!(dst.db.get_setting("server_port").await.unwrap(), None, "el puerto es de cada instalación");
    assert_eq!(dst.db.get_setting("last_username").await.unwrap(), None);
}

#[tokio::test]
async fn the_export_never_contains_machine_settings_or_secrets() {
    let src = populated().await;
    let file = src.path("backup.zip");
    export(&src.db, src.dir.path(), &file, "0.1.0", 1).await.unwrap();
    let mut archive = zip::ZipArchive::new(File::open(&file).unwrap()).unwrap();
    let mut json = String::new();
    archive.by_name(CONFIG_ENTRY).unwrap().read_to_string(&mut json).unwrap();
    for forbidden in ["server_port", "last_username", "9999", "alguien", "euler", "overlay_token"] {
        assert!(!json.contains(forbidden), "{forbidden} no debe exportarse");
    }
}

#[tokio::test]
async fn missing_library_files_are_skipped_on_export() {
    let src = populated().await;
    std::fs::remove_file(src.path("sounds/s1.wav")).unwrap();
    let summary = export(&src.db, src.dir.path(), &src.path("b.zip"), "0.1.0", 1).await.unwrap();
    assert_eq!(summary.sounds, 0);
    assert_eq!(summary.skipped.len(), 1);
}

#[tokio::test]
async fn rejects_files_that_are_not_ours_or_too_new() {
    let i = Install::new().await;
    let p = i.path("x.zip");
    std::fs::write(&p, b"no es un zip").unwrap();
    assert!(inspect(&p).is_err());
    zip_with(&p, r#"{"format":1,"app":"otra-app","version":"x","exportedMs":0}"#, &[]);
    assert!(inspect(&p).unwrap_err().to_string().contains("no es un archivo de HiveBuzz"));
    zip_with(&p, r#"{"format":99,"app":"hivebuzz","version":"x","exportedMs":0}"#, &[]);
    assert!(inspect(&p).unwrap_err().to_string().contains("no compatible"));
    zip_with(&p, "{no json", &[]);
    assert!(inspect(&p).is_err());
    // Sin el JSON de configuración.
    let mut zip = zip::ZipWriter::new(File::create(&p).unwrap());
    zip.start_file("otra-cosa.txt", zip::write::SimpleFileOptions::default()).unwrap();
    zip.finish().unwrap();
    assert!(inspect(&p).unwrap_err().to_string().contains("hivebuzz-config.json"));
    assert!(stage_import(&p, i.dir.path()).is_err());
    assert!(!has_pending(i.dir.path()));
}

#[tokio::test]
async fn path_traversal_and_bad_extensions_in_the_library_are_dropped() {
    let i = Install::new().await;
    let p = i.path("evil.zip");
    let cfg = config(json!({
        "sounds": [
            { "id": "1", "name": "traversal", "file": "../escape.wav", "volume": 100, "createdMs": 0 },
            { "id": "2", "name": "subdir", "file": "a/b.wav", "volume": 100, "createdMs": 0 },
            { "id": "3", "name": "exe", "file": "virus.exe", "volume": 100, "createdMs": 0 },
            { "id": "4", "name": "oculto", "file": ".hidden.wav", "volume": 100, "createdMs": 0 },
            { "id": "5", "name": "bien", "file": "ok.wav", "volume": 100, "createdMs": 0 },
            { "id": "6", "name": "sin archivo", "file": "falta.wav", "volume": 100, "createdMs": 0 },
            { "id": "7", "name": "volumen", "file": "ok.wav", "volume": 250, "createdMs": 0 }
        ],
        "media": [
            { "id": "m1", "name": "svg", "file": "x.svg", "kind": "image", "createdMs": 0 },
            { "id": "m2", "name": "tipo cruzado", "file": "x.mp4", "kind": "image", "createdMs": 0 },
            { "id": "m3", "name": "ok", "file": "x.png", "kind": "image", "createdMs": 0 }
        ]
    }));
    zip_with(
        &p,
        &cfg,
        &[("sounds/ok.wav", b"RIFF"), ("sounds/virus.exe", b"x"), ("media/x.png", b"png"), ("media/x.svg", b"<svg/>"), ("media/x.mp4", b"mp4")],
    );
    let (bundle, skipped) = inspect(&p).unwrap();
    assert_eq!(bundle.sounds.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["5"]);
    assert_eq!(bundle.media.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m3"]);
    assert_eq!(skipped.len(), 8);
    // Aplicar no escribe nada fuera de las carpetas de la biblioteca.
    stage_import(&p, i.dir.path()).unwrap();
    apply_pending(&i.db, i.dir.path(), 1).await.unwrap();
    assert!(!i.dir.path().join("escape.wav").exists());
    assert!(!i.dir.path().parent().unwrap().join("escape.wav").exists());
    assert!(i.path("sounds/ok.wav").is_file());
    assert!(!i.path("media/x.svg").exists());
}

#[tokio::test]
async fn invalid_rules_and_duplicate_ids_reject_the_whole_file() {
    let i = Install::new().await;
    let p = i.path("r.zip");
    let mut bad = rule("x");
    bad.plan.steps.clear();
    zip_with(&p, &config(json!({ "rules": [bad] })), &[]);
    assert!(inspect(&p).is_err(), "regla sin acciones");
    zip_with(&p, &config(json!({ "rules": [rule("a"), rule("a")] })), &[]);
    assert!(inspect(&p).is_err(), "regla repetida");
    let goal = json!({ "id": "g", "name": "M", "kind": {"type": "likes"}, "target": 0 });
    zip_with(&p, &config(json!({ "goals": [goal] })), &[]);
    assert!(inspect(&p).is_err(), "meta con objetivo 0");
}

#[tokio::test]
async fn only_whitelisted_valid_settings_and_known_overlays_are_applied() {
    let i = Install::new().await;
    let p = i.path("s.zip");
    let cfg = config(json!({
        "settings": { "points_config": "{\"enabled\":true}", "server_port": "1", "euler_api_key": "secreto", "tts_config": "{roto" },
        "overlays": { "alerts": { "fontSize": 50, "campoFalso": 1 }, "fantasma": { "x": 1 }, "feed": { "fontSize": "mucho" } }
    }));
    zip_with(&p, &cfg, &[]);
    stage_import(&p, i.dir.path()).unwrap();
    let summary = apply_pending(&i.db, i.dir.path(), 1).await.unwrap().unwrap();
    assert_eq!(i.db.get_setting("points_config").await.unwrap().as_deref(), Some("{\"enabled\":true}"));
    for k in ["server_port", "euler_api_key", "tts_config"] {
        assert_eq!(i.db.get_setting(k).await.unwrap(), None, "{k}");
    }
    assert_eq!(i.db.list_overlay_configs().await.unwrap().len(), 0, "alerts con un campo desconocido, fantasma y feed inválido se descartan");
    assert!(summary.skipped.len() >= 4);
}

#[tokio::test]
async fn an_import_cannot_choose_the_tts_program_or_a_remote_obs() {
    let i = Install::new().await;
    let p = i.path("evil.zip");
    let tts = json!({ "enabled": true, "piperPath": "\\\\evil\\s\\piper.exe", "piperVoicesDir": "C:\\x" }).to_string();
    let obs = json!({ "host": "evil.example.com", "port": 4455 }).to_string();
    zip_with(&p, &config(json!({ "settings": { "tts_config": tts, "obs_config": obs } })), &[]);
    stage_import(&p, i.dir.path()).unwrap();
    let summary = apply_pending(&i.db, i.dir.path(), 1).await.unwrap().unwrap();
    let saved: Value = serde_json::from_str(&i.db.get_setting("tts_config").await.unwrap().unwrap()).unwrap();
    assert_eq!(saved["enabled"], json!(true), "el resto de la configuración de TTS sí se importa");
    assert!(saved.get("piperPath").is_none() && saved.get("piperVoicesDir").is_none());
    assert_eq!(i.db.get_setting("obs_config").await.unwrap(), None);
    assert!(summary.skipped.iter().any(|s| s.contains("obs_config")));

    // Un OBS local sí viaja.
    let p = i.path("ok.zip");
    let obs = json!({ "host": "localhost", "port": 4455 }).to_string();
    zip_with(&p, &config(json!({ "settings": { "obs_config": obs } })), &[]);
    stage_import(&p, i.dir.path()).unwrap();
    apply_pending(&i.db, i.dir.path(), 2).await.unwrap().unwrap();
    assert!(i.db.get_setting("obs_config").await.unwrap().is_some());
}

#[tokio::test]
async fn a_failed_apply_keeps_the_previous_config_and_sets_the_file_aside() {
    let i = Install::new().await;
    i.db.save_rule(&rule("previa"), 1).await.unwrap();
    let p = i.path("pending-import.zip");
    std::fs::write(&p, b"basura").unwrap();
    let res = apply_pending(&i.db, i.dir.path(), 1).await;
    assert!(res.is_err());
    assert!(!has_pending(i.dir.path()));
    assert!(i.path("pending-import.failed.zip").is_file());
    assert_eq!(i.db.list_rules().await.unwrap().len(), 1, "no se tocó nada");
    assert!(apply_pending(&i.db, i.dir.path(), 1).await.unwrap().is_none());
}

#[tokio::test]
async fn cancel_pending_removes_the_staged_file() {
    let src = populated().await;
    let file = src.path("backup.zip");
    export(&src.db, src.dir.path(), &file, "0.1.0", 1).await.unwrap();
    let dst = Install::new().await;
    stage_import(&file, dst.dir.path()).unwrap();
    cancel_pending(dst.dir.path()).unwrap();
    assert!(!has_pending(dst.dir.path()));
    cancel_pending(dst.dir.path()).unwrap();
}

#[test]
fn risky_actions_are_counted_across_rules_and_profiles() {
    let mut bundle = Bundle {
        format: FORMAT,
        app: APP.into(),
        version: "0".into(),
        exported_ms: 0,
        settings: BTreeMap::new(),
        rules: vec![rule("a"), rule("b")],
        goals: vec![],
        timers: vec![],
        overlays: Map::new(),
        sounds: vec![],
        media: vec![],
        fonts: vec![],
        profiles: vec![],
        gifts: vec![],
        custom_overlays: vec![],
    };
    assert!(risky_actions(&bundle).is_empty(), "noop no es una acción de riesgo");
    let with = |kind: &str| {
        let mut r = rule("x");
        r.plan.steps = vec![Step { delay_ms: 0, action: ActionSpec::new(kind, json!({})) }];
        r
    };
    bundle.rules = vec![with("webhook"), with("webhook"), with("tcpSend"), with("playSound")];
    bundle.profiles = vec![ProfileBundle {
        id: "p".into(),
        name: "P".into(),
        updated_ms: 0,
        data: ProfileData { rules: vec![with("webhook"), with("pressKeys")], overlays: Map::new() },
    }];
    assert_eq!(risky_actions(&bundle), vec!["pressKeys × 1", "tcpSend × 1", "webhook × 3"]);
}

// ---- Fuentes ----

fn woff2(tag: u8) -> Vec<u8> {
    let mut b = b"wOF2".to_vec();
    b.extend_from_slice(&[tag; 32]);
    b
}

/// Deja una fuente instalada (archivo + índice) en una instalación.
fn install_font(i: &Install, family: &str, weight: u16, file: &str, bytes: &[u8]) {
    let dir = i.path("fonts");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), bytes).unwrap();
    let mut faces = fonts::read_index(&dir);
    faces.push(FontFace { family: family.into(), weight, file: file.into() });
    std::fs::write(dir.join(fonts::INDEX_FILE), serde_json::to_string(&faces).unwrap()).unwrap();
}

#[tokio::test]
async fn fonts_travel_in_the_backup_and_are_merged_on_import() {
    let src = populated().await;
    install_font(&src, "Press Start 2P", 400, "press-start-2p-400.woff2", &woff2(1));
    install_font(&src, "Anton", 400, "anton-400.woff2", &woff2(2));
    let file = src.path("backup.zip");
    let summary = export(&src.db, src.dir.path(), &file, "0.5.0", 1).await.unwrap();
    assert_eq!(summary.fonts, 2);
    assert!(summary.skipped.is_empty(), "{:?}", summary.skipped);

    // El destino ya tiene una fuente propia (se conserva) y una versión distinta de «Anton» (manda la del paquete).
    let dst = Install::new().await;
    install_font(&dst, "Mi fuente", 400, "mi-fuente-400.woff2", &woff2(9));
    install_font(&dst, "Anton", 400, "anton-400.woff2", &woff2(7));
    stage_import(&file, dst.dir.path()).unwrap();
    let applied = apply_pending(&dst.db, dst.dir.path(), 5).await.unwrap().unwrap();
    assert_eq!(applied.fonts, 2);

    let mut got: Vec<_> = fonts::read_index(&dst.path("fonts")).into_iter().map(|f| f.family).collect();
    got.sort();
    assert_eq!(got, ["Anton", "Mi fuente", "Press Start 2P"]);
    assert_eq!(std::fs::read(dst.path("fonts/anton-400.woff2")).unwrap(), woff2(2));
    assert_eq!(std::fs::read(dst.path("fonts/press-start-2p-400.woff2")).unwrap(), woff2(1));
    assert_eq!(std::fs::read(dst.path("fonts/mi-fuente-400.woff2")).unwrap(), woff2(9), "no se borra lo que ya había");
}

#[tokio::test]
async fn an_export_without_fonts_and_old_packages_still_work() {
    let src = populated().await;
    let file = src.path("backup.zip");
    let summary = export(&src.db, src.dir.path(), &file, "0.5.0", 1).await.unwrap();
    assert_eq!(summary.fonts, 0);
    // Un paquete de una versión anterior no trae el campo `fonts`.
    let old = src.path("old.zip");
    zip_with(&old, &config(json!({})), &[]);
    let (bundle, skipped) = inspect(&old).unwrap();
    assert!(bundle.fonts.is_empty() && skipped.is_empty());
    // Y al importarlo no se tocan las fuentes del destino.
    let dst = Install::new().await;
    install_font(&dst, "Mi fuente", 400, "mi-fuente-400.woff2", &woff2(9));
    stage_import(&old, dst.dir.path()).unwrap();
    apply_pending(&dst.db, dst.dir.path(), 5).await.unwrap();
    assert_eq!(fonts::read_index(&dst.path("fonts")).len(), 1);
}

#[test]
fn hostile_fonts_in_a_package_are_dropped_not_extracted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("evil.zip");
    let face = |family: &str, weight: u16, file: &str| json!({ "family": family, "weight": weight, "file": file });
    let cfg = config(json!({ "fonts": [
        face("Buena", 400, "buena-400.woff2"),
        face("x;y{}", 400, "css.woff2"),
        face("Traversal", 400, "../escape.woff2"),
        face("Ruta", 400, "sub/dir.woff2"),
        face("Exe", 400, "virus.exe"),
        face("Falsa", 400, "falsa.woff2"),
        face("Peso", 0, "peso.woff2"),
        face("Buena", 400, "duplicada.woff2"),
        face("Ausente", 400, "ausente.woff2"),
    ] }));
    zip_with(
        &path,
        &cfg,
        &[
            ("fonts/buena-400.woff2", &woff2(1)),
            ("fonts/css.woff2", &woff2(1)),
            ("fonts/virus.exe", &woff2(1)),
            ("fonts/falsa.woff2", b"MZ\x90\x00 no soy una fuente"),
            ("fonts/peso.woff2", &woff2(1)),
            ("fonts/duplicada.woff2", &woff2(1)),
        ],
    );
    let (bundle, skipped) = inspect(&path).unwrap();
    assert_eq!(bundle.fonts.iter().map(|f| f.family.as_str()).collect::<Vec<_>>(), ["Buena"]);
    assert_eq!(skipped.len(), 8, "{skipped:?}");
}

#[tokio::test]
async fn a_package_cannot_write_fonts_outside_the_fonts_folder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("evil.zip");
    let cfg = config(json!({ "fonts": [{ "family": "Traversal", "weight": 400, "file": "../../escape.woff2" }] }));
    zip_with(&path, &cfg, &[("fonts/../../escape.woff2", &woff2(1))]);
    let dst = Install::new().await;
    stage_import(&path, dst.dir.path()).unwrap();
    apply_pending(&dst.db, dst.dir.path(), 5).await.unwrap();
    assert!(!dst.dir.path().parent().unwrap().join("escape.woff2").exists());
    assert!(fonts::read_index(&dst.path("fonts")).is_empty());
}

// ---- Regalos ----

fn gift(key: &str, id: Option<i64>, es: Option<&str>, manual: bool) -> LearnedGift {
    LearnedGift { key: key.into(), gift_id: id, name_es: es.map(Into::into), seen: 2, manual, ..LearnedGift::default() }
}

#[tokio::test]
async fn hand_made_gifts_travel_and_learned_ones_stay_put() {
    let src = Install::new().await;
    let made = gift("5655", Some(5655), Some("Rosa"), true);
    src.db.upsert_learned_gifts(&[made.clone(), gift("7", Some(7), Some("Aprendido"), false)]).await.unwrap();
    let file = src.path("backup.zip");
    let summary = export(&src.db, src.dir.path(), &file, "0.1.0", 1).await.unwrap();
    assert_eq!(summary.gifts, 1, "solo viaja lo hecho a mano");

    let dst = Install::new().await;
    let local = gift("9", Some(9), Some("Local"), false);
    dst.db.upsert_learned_gifts(&[local.clone(), gift("name:vieja", None, Some("Vieja"), true)]).await.unwrap();
    stage_import(&file, dst.dir.path()).unwrap();
    apply_pending(&dst.db, dst.dir.path(), 5).await.unwrap().unwrap();
    let mut rows = dst.db.list_learned_gifts().await.unwrap();
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(rows, vec![made, local], "lo hecho a mano se sustituye; lo aprendido en este equipo se queda");
}

#[test]
fn imported_gifts_are_validated_and_rekeyed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("g.zip");
    let gifts = json!([
        { "key": "../hack", "giftId": 5655, "nameEs": " Rosa ", "manual": false },
        { "key": "x", "giftId": 5655, "nameEs": "Otra" },
        { "key": "y", "nameEn": "x".repeat(81) },
        { "key": "z", "giftId": -3, "nameEs": "Mal" },
        { "key": "w" },
    ]);
    zip_with(&p, &config(json!({ "gifts": gifts })), &[]);
    let (b, skipped) = inspect(&p).unwrap();
    assert_eq!(b.gifts.len(), 1);
    assert_eq!((b.gifts[0].key.as_str(), b.gifts[0].name_es.as_deref(), b.gifts[0].manual), ("5655", Some("Rosa"), true));
    assert_eq!(skipped.iter().filter(|s| s.starts_with("regalo")).count(), 4, "{skipped:?}");
}

// ---- Overlays personalizados ----

const CUSTOM_A: &str = "custom-0123456789abcdef0123456789abcdef";
const CUSTOM_LINKED: &str = "custom-fedcba9876543210fedcba9876543210";

fn custom_row(id: &str, token_byte: &str, source: Source, path: Option<&str>) -> crate::custom_overlays::CustomOverlayRow {
    crate::custom_overlays::CustomOverlayRow {
        id: id.into(),
        token: token_byte.repeat(32),
        source,
        path: path.map(Into::into),
        manifest: json!({"sdk": 1, "name": format!("Overlay {id}"), "entry": "index.html", "settings": [{"key": "n", "kind": "number", "default": 3, "min": 1, "max": 9}]}).to_string(),
        created_ms: 1,
        updated_ms: 1,
    }
}

#[tokio::test]
async fn imported_custom_overlays_travel_with_files_config_and_state_but_linked_ones_do_not() {
    let src = populated().await;
    std::fs::create_dir_all(src.path("custom-overlays/custom-0123456789abcdef0123456789abcdef/img")).unwrap();
    std::fs::write(src.path(&format!("custom-overlays/{CUSTOM_A}/index.html")), "<p>árbol</p>").unwrap();
    std::fs::write(src.path(&format!("custom-overlays/{CUSTOM_A}/img/esfera.png")), b"PNG").unwrap();
    src.db.insert_custom_overlay(&custom_row(CUSTOM_A, "ab", Source::Imported, None)).await.unwrap();
    src.db.set_overlay_config(CUSTOM_A, r#"{"n":7}"#).await.unwrap();
    src.db.set_custom_overlay_state(CUSTOM_A, Some(r#"{"balls":["ana"]}"#)).await.unwrap();
    src.db.insert_custom_overlay(&custom_row(CUSTOM_LINKED, "cd", Source::Linked, Some("C:/mis-overlays/x"))).await.unwrap();
    src.db.set_overlay_config(CUSTOM_LINKED, r#"{"n":2}"#).await.unwrap();
    // Sus datos: lo que guardó la página y el archivo de un ajuste (más basura que no debe viajar).
    let asset = format!("{}.png", "a".repeat(32));
    let data = src.path(&format!("custom-overlays-data/{CUSTOM_A}"));
    std::fs::create_dir_all(data.join("files")).unwrap();
    std::fs::create_dir_all(data.join("assets")).unwrap();
    std::fs::write(data.join("files/partida.json"), br#"{"nivel":3}"#).unwrap();
    std::fs::write(data.join("assets").join(&asset), b"LOGO").unwrap();
    std::fs::write(data.join("assets/virus.exe"), b"MZ").unwrap();

    let file = src.path("backup.zip");
    let summary = export(&src.db, src.dir.path(), &file, "0.1.0", 1).await.unwrap();
    assert_eq!((summary.custom_overlays, summary.overlays), (1, 2), "alerts + el importado");
    assert!(summary.skipped.iter().any(|s| s.contains("carpeta vinculada")), "{:?}", summary.skipped);
    // El estado va en su propia entrada, no dentro de la configuración.
    let (bundle, _) = inspect(&file).unwrap();
    let c = &bundle.custom_overlays[0];
    assert!(c.state_file);
    assert_eq!(c.data_files, [format!("assets/{asset}"), "files/partida.json".to_string()]);

    // Destino con su propio overlay vinculado: la restauración no lo toca.
    let dst = Install::new().await;
    dst.db.insert_custom_overlay(&custom_row(CUSTOM_LINKED, "ef", Source::Linked, Some("D:/otro"))).await.unwrap();
    dst.db.set_overlay_config(CUSTOM_LINKED, r#"{"n":5}"#).await.unwrap();
    stage_import(&file, dst.dir.path()).unwrap();
    let applied = apply_pending(&dst.db, dst.dir.path(), 9).await.unwrap().unwrap();
    assert_eq!(applied.custom_overlays, 1);

    let row = dst.db.get_custom_overlay(CUSTOM_A).await.unwrap().unwrap();
    assert_eq!((row.source, row.token.as_str()), (Source::Imported, "ab".repeat(32).as_str()), "la URL se conserva");
    assert_eq!(std::fs::read_to_string(dst.path(&format!("custom-overlays/{CUSTOM_A}/index.html"))).unwrap(), "<p>árbol</p>");
    assert_eq!(std::fs::read(dst.path(&format!("custom-overlays/{CUSTOM_A}/img/esfera.png"))).unwrap(), b"PNG");
    assert_eq!(dst.db.get_overlay_config(CUSTOM_A).await.unwrap().as_deref(), Some(r#"{"n":7}"#));
    assert_eq!(dst.db.get_custom_overlay_state(CUSTOM_A).await.unwrap().as_deref(), Some(r#"{"balls":["ana"]}"#));
    let restored = dst.path(&format!("custom-overlays-data/{CUSTOM_A}"));
    assert_eq!(std::fs::read(restored.join("files/partida.json")).unwrap(), br#"{"nivel":3}"#);
    assert_eq!(std::fs::read(restored.join("assets").join(&asset)).unwrap(), b"LOGO");
    assert!(!restored.join("assets/virus.exe").exists());
    let linked = dst.db.get_custom_overlay(CUSTOM_LINKED).await.unwrap().unwrap();
    assert_eq!(linked.path.as_deref(), Some("D:/otro"));
    assert_eq!(dst.db.get_overlay_config(CUSTOM_LINKED).await.unwrap().as_deref(), Some(r#"{"n":5}"#));

    // Restaurar otra vez el mismo paquete actualiza (no duplica).
    stage_import(&file, dst.dir.path()).unwrap();
    apply_pending(&dst.db, dst.dir.path(), 10).await.unwrap().unwrap();
    assert_eq!(dst.db.list_custom_overlays().await.unwrap().len(), 2);
}

#[tokio::test]
async fn hostile_custom_overlays_in_a_package_are_dropped_not_extracted() {
    let dst = Install::new().await;
    let file = dst.path("evil.zip");
    let manifest = json!({"sdk": 1, "name": "x", "entry": "index.html"});
    let entry = |id: &str, token: &str, files: Value, state: Value| json!({"id": id, "token": token, "manifest": manifest, "createdMs": 1, "files": files, "state": state});
    let good_token = "1".repeat(64);
    zip_with(
        &file,
        &config(json!({
            "customOverlays": [
                entry("custom-../../fuera", &"2".repeat(64), json!(["index.html"]), Value::Null),
                entry("custom-11111111111111111111111111111111", &"3".repeat(64), json!(["index.html", "../fuera.js"]), Value::Null),
                entry("custom-22222222222222222222222222222222", &"4".repeat(64), json!(["index.html", "virus.exe"]), Value::Null),
                entry("custom-33333333333333333333333333333333", &"5".repeat(64), json!(["index.html", "falta.js"]), Value::Null),
                entry("custom-44444444444444444444444444444444", "corto", json!(["index.html"]), Value::Null),
                entry("custom-55555555555555555555555555555555", &good_token, json!(["index.html"]), json!([1, 2])),
            ],
            "overlays": { "custom-99999999999999999999999999999999": {"n": 1} }
        })),
        &[
            ("custom-overlays/custom-11111111111111111111111111111111/index.html", b"x"),
            ("custom-overlays/custom-11111111111111111111111111111111/../fuera.js", b"x"),
            ("custom-overlays/custom-22222222222222222222222222222222/index.html", b"x"),
            ("custom-overlays/custom-22222222222222222222222222222222/virus.exe", b"MZ"),
            ("custom-overlays/custom-33333333333333333333333333333333/index.html", b"x"),
            ("custom-overlays/custom-44444444444444444444444444444444/index.html", b"x"),
            ("custom-overlays/custom-55555555555555555555555555555555/index.html", b"<p>ok</p>"),
        ],
    );
    let (bundle, skipped) = inspect(&file).unwrap();
    assert_eq!(bundle.custom_overlays.len(), 1, "{skipped:?}");
    let ok = &bundle.custom_overlays[0];
    assert_eq!((ok.id.as_str(), ok.state.clone()), ("custom-55555555555555555555555555555555", None), "el estado que no es un objeto se descarta");
    assert!(bundle.overlays.is_empty(), "configuración de un personalizado que no viene en el paquete");
    assert!(skipped.len() >= 7, "{skipped:?}");

    stage_import(&file, dst.dir.path()).unwrap();
    apply_pending(&dst.db, dst.dir.path(), 1).await.unwrap().unwrap();
    let dirs: Vec<String> = std::fs::read_dir(dst.path("custom-overlays")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(dirs, ["custom-55555555555555555555555555555555"]);
    assert!(!dst.path("fuera.js").exists() && !dst.path("custom-overlays/fuera.js").exists());
}
