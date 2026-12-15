use super::*;
use crate::overlay_config::schema::registry;

/// Configuración de fábrica de un overlay integrado (como la devuelve el servicio de configuración).
fn defaults(def: &OverlayDef) -> Map<String, Value> {
    def.fields.iter().map(|f| (f.key.to_string(), f.default_value())).collect()
}

fn file<'a>(e: &'a Ejected, name: &str) -> &'a [u8] {
    &e.files.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("falta {name}")).1
}

fn parsed(e: &Ejected) -> manifest::Manifest {
    manifest::parse(std::str::from_utf8(file(e, manifest::MANIFEST_FILE)).expect("utf8")).expect("manifiesto válido")
}

#[test]
fn every_built_in_overlay_but_the_alerts_can_be_duplicated_with_a_valid_manifest() {
    let mut ejectable = Vec::new();
    for def in registry() {
        let id = def.id.to_string();
        if id.starts_with("alerts") {
            assert!(!can_eject(&id), "{id}");
            continue;
        }
        let e = build(&id, &defaults(&def), "es").unwrap_or_else(|err| panic!("{id}: {err}"));
        let m = parsed(&e);
        // Cada ajuste del integrado está, con su valor de fábrica como predeterminado.
        let copy = m.to_def("custom-x", "es");
        assert_eq!(copy.fields.len(), def.fields.len(), "{id}");
        for (orig, f) in def.fields.iter().zip(&copy.fields) {
            assert_eq!(orig.key, f.key, "{id}");
            assert_eq!(orig.group, f.group, "{id}.{}", f.key);
            assert_eq!(f.default_value(), orig.default_value(), "{id}.{}", f.key);
        }
        // La página usa el SDK y el estilo común de al lado, y sigue arrancando con su id.
        let html = std::str::from_utf8(file(&e, manifest::DEFAULT_ENTRY)).expect("utf8");
        assert!(!html.contains(pages::MARKER), "{id}");
        assert!(html.contains("<script src=\"/sdk/v1/hivebuzz.js\"></script>"), "{id}");
        assert!(html.contains("href=\"common.css\""), "{id}");
        assert!(html.contains(&format!("id: \"{id}\"")), "{id}");
        assert!(file(&e, COMMON_CSS_FILE).starts_with(b":root"), "{id}");
        assert!(e.folder.is_ascii(), "{id}");
        ejectable.push(id);
    }
    assert_eq!(ejectable, ["feed", "chat", "gifts", "leaderboard", "likeboard", "goals", "timer", "counters", "wheel", "poll", "nowplaying", "songqueue", "jar"]);
}

#[test]
fn the_alerts_are_refused_with_a_clear_error() {
    for id in ["alerts", "alerts3"] {
        match build(id, &Map::new(), "es") {
            Err(AppError::Coded { code, .. }) => assert_eq!(code, "customOverlay.ejectAlerts"),
            other => panic!("{id}: {other:?}"),
        }
    }
    assert!(build("no-existe", &Map::new(), "es").is_err());
    assert!(build("../chat", &Map::new(), "es").is_err());
}

#[test]
fn the_copy_starts_with_the_current_settings_and_translated_labels() {
    let def = schema::find("chat").expect("chat");
    let mut cfg = defaults(&def);
    cfg.insert("accentColor".into(), json!("#123456"));
    cfg.insert("maxMessages".into(), json!(7.0));
    cfg.insert("fontFamily".into(), json!("Comic Sans MS"));
    cfg.insert("customCss".into(), json!(".hb-card {\n  border: 0;\n}"));
    let m = parsed(&build("chat", &cfg, "en").expect("chat"));
    assert_eq!(m.name, "On-screen chat (copy)");
    let en = m.to_def("custom-x", "en");
    let es = m.to_def("custom-x", "es");
    let field = |d: &OverlayDef, k: &str| d.fields.iter().find(|f| f.key == k).cloned().expect(k);
    assert_eq!(field(&en, "accentColor").default_value(), json!("#123456"));
    assert_eq!(field(&en, "maxMessages").default_value(), json!(7));
    assert_eq!(field(&en, "customCss").default_value(), json!(".hb-card {\n  border: 0;\n}"));
    // La fuente queda como texto libre (las de la biblioteca no llegan a los overlays personalizados).
    assert_eq!(field(&en, "fontFamily").default_value(), json!("Comic Sans MS"));
    assert_eq!(field(&es, "fontFamily").label, "Fuente (del sistema)");
    assert_eq!(field(&en, "fontFamily").label, "Font (system)");
    assert_eq!(field(&es, "accentColor").label, "Color de acento");
    assert!(!field(&es, "accentColor").label.contains('.'), "no se quedó la clave de i18n");
}

#[test]
fn each_copy_listens_to_the_channels_it_reads() {
    let channels_of = |id: &str| {
        let def = schema::find(id).expect(id);
        parsed(&build(id, &defaults(&def), "es").expect(id)).subscribe.channels
    };
    assert!(channels_of("chat").is_empty());
    assert_eq!(channels_of("leaderboard"), ["leaderboard"]);
    assert_eq!(channels_of("jar"), ["goals", "jar"]);
    assert_eq!(channels_of("nowplaying"), ["nowplaying"]);
}

#[test]
fn every_label_of_every_copy_is_translated() {
    for def in registry().into_iter().filter(|d| can_eject(&d.id)) {
        let m = parsed(&build(&def.id, &defaults(&def), "es").expect("copia"));
        for lang in ["es", "en"] {
            for f in m.to_def("custom-x", lang).fields {
                assert!(!f.label.starts_with("field."), "{}.{} ({lang}): {}", def.id, f.key, f.label);
                if let FieldKind::Select { options, .. } = &f.kind {
                    for (v, label) in options {
                        assert!(!label.contains('.') || label.contains(' '), "{}.{}.{v} ({lang}): {label}", def.id, f.key);
                    }
                }
            }
        }
    }
}
