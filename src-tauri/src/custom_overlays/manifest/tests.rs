use serde_json::json;

use super::*;
use crate::error::AppError;

fn code(r: Result<Manifest>) -> (&'static str, String) {
    match r {
        Err(AppError::Coded { code, message, .. }) => (code, message),
        other => panic!("se esperaba un error con código: {other:?}"),
    }
}

fn manifest(v: Value) -> Result<Manifest> {
    parse(&v.to_string())
}

const TREE: &str = r##"{
  "sdk": 1,
  "name": "Árbol de donadores",
  "version": "1.0.0",
  "author": "ana",
  "size": { "width": 600, "height": 900 },
  "subscribe": { "events": ["gift", "gift", "follow"], "channels": ["goals", "leaderboard"] },
  "settings": [
    { "key": "lightColor", "label": "Color de luces", "kind": "color", "default": "#FFD700", "group": "style" },
    { "key": "minCoins", "label": { "es": "Monedas mínimas", "en": "Min coins" }, "kind": "number", "default": 10, "min": 1, "max": 100000 },
    { "key": "style", "label": "Estilo", "kind": "select", "default": "neon", "options": [["clasico", "Clásico"], ["neon", { "es": "Neón", "en": "Neon" }], "otro"] },
    { "key": "showNames", "label": "Mostrar nombres", "kind": "bool", "default": true },
    { "key": "title", "label": "Título", "kind": "text", "maxLen": 40 }
  ]
}"##;

#[test]
fn a_full_manifest_is_parsed_and_normalized() {
    let m = parse(TREE).expect("válido");
    assert_eq!(m.name, "Árbol de donadores");
    assert_eq!(m.entry, DEFAULT_ENTRY);
    assert_eq!(m.size, Some(Size { width: 600, height: 900 }));
    assert_eq!(m.subscribe.events, Some(vec![EventType::Gift, EventType::Follow]), "sin repetidos");
    assert!(m.wants_event(EventType::Gift) && !m.wants_event(EventType::Chat));
    assert!(m.wants_channel("goals") && !m.wants_channel("jar"));
    assert_eq!(m.settings.len(), 5);
    assert_eq!(m.settings[0].kind, SettingKind::Color { default: "#ffd700".into() }, "color en minúsculas");
    assert_eq!(m.settings[0].group, Group::Style);
    assert_eq!(m.settings[1].group, Group::Behavior, "comportamiento por defecto");
    assert_eq!(m.settings[1].kind, SettingKind::Number { default: 10.0, min: 1.0, max: 100_000.0, step: 1.0 });
    assert_eq!(m.settings[4].kind, SettingKind::Text { default: String::new(), max_len: 40 });
    // Lo guardado en la base de datos se vuelve a leer igual.
    let again: Manifest = serde_json::from_str(&serde_json::to_string(&m).expect("json")).expect("leer");
    assert_eq!(again, m);
}

#[test]
fn the_settings_become_an_overlay_definition_in_the_requested_language() {
    let m = parse(TREE).expect("válido");
    let es = m.to_def("custom-1", "es");
    let en = m.to_def("custom-1", "en");
    assert_eq!(es.id, "custom-1");
    assert_eq!(es.field("minCoins").expect("campo").label, "Monedas mínimas");
    assert_eq!(en.field("minCoins").expect("campo").label, "Min coins");
    assert_eq!(en.field("lightColor").expect("campo").label, "Color de luces", "un texto sin idiomas vale para todos");
    let fr = m.to_def("custom-1", "fr");
    assert_eq!(fr.field("minCoins").expect("campo").label, "Monedas mínimas", "sin el idioma pedido, español");
    let style = serde_json::to_value(en.field("style").expect("campo")).expect("json");
    assert_eq!(style["options"], json!([["clasico", "Clásico"], ["neon", "Neon"], ["otro", "otro"]]));
    // Los valores por defecto y la validación son los del esquema común.
    let d = es.defaults();
    assert_eq!((d["minCoins"].clone(), d["style"].clone(), d["showNames"].clone()), (json!(10), json!("neon"), json!(true)));
    assert!(es.validate_patch(json!({"style": "inventado"}).as_object().expect("obj")).is_err());
    assert_eq!(es.validate_patch(json!({"minCoins": 0}).as_object().expect("obj")).expect("ok")["minCoins"], json!(1));
}

#[test]
fn minimal_manifest_gets_sensible_defaults() {
    let m = manifest(json!({"sdk": 1, "name": "  Hola  "})).expect("válido");
    assert_eq!(m.name, "Hola");
    assert_eq!(m.entry, "index.html");
    assert_eq!(m.subscribe, Subscribe::default());
    assert!(m.wants_event(EventType::Chat), "sin lista, todos los eventos");
    assert!(!m.wants_channel("goals"), "sin lista, ningún canal");
    assert!(m.settings.is_empty());
}

#[test]
fn unknown_top_level_fields_are_ignored_for_forward_compatibility() {
    assert!(manifest(json!({"sdk": 1, "name": "x", "homepage": "https://x"})).is_ok());
}

#[test]
fn a_newer_sdk_asks_to_update_hivebuzz() {
    let (c, msg) = code(manifest(json!({"sdk": 2, "name": "x"})));
    assert_eq!(c, "customOverlay.newerSdk");
    assert!(msg.contains("SDK 2"));
}

#[test]
fn required_fields_and_basic_limits() {
    for bad in [
        json!({"name": "x"}),
        json!({"sdk": 0, "name": "x"}),
        json!({"sdk": 1}),
        json!({"sdk": 1, "name": "   "}),
        json!({"sdk": 1, "name": "x".repeat(61)}),
        json!({"sdk": 1, "name": "x", "author": "a".repeat(41)}),
        json!({"sdk": 1, "name": "x", "size": {"width": 0, "height": 10}}),
        json!({"sdk": 1, "name": "x", "size": {"width": 9000, "height": 10}}),
        json!({"sdk": "1", "name": "x"}),
    ] {
        assert_eq!(code(manifest(bad.clone())).0, "customOverlay.badManifest", "{bad}");
    }
    assert_eq!(code(parse("no es json")).0, "customOverlay.badManifest");
    assert_eq!(code(parse(&" ".repeat(MAX_MANIFEST_BYTES + 1))).0, "customOverlay.badManifest");
}

#[test]
fn the_entry_page_must_be_a_safe_html_path_inside_the_overlay() {
    assert_eq!(manifest(json!({"sdk": 1, "name": "x", "entry": "pages/main.HTML"})).expect("ok").entry, "pages/main.HTML");
    assert_eq!(manifest(json!({"sdk": 1, "name": "x", "entry": "pages\\main.html"})).expect("ok").entry, "pages/main.html");
    for bad in ["../fuera.html", "/abs.html", "C:/x.html", "script.js", "", "a/../../b.html"] {
        assert_eq!(code(manifest(json!({"sdk": 1, "name": "x", "entry": bad}))).0, "customOverlay.badManifest", "{bad}");
    }
}

#[test]
fn only_public_channels_and_known_events() {
    assert!(manifest(json!({"sdk": 1, "name": "x", "subscribe": {"channels": PUBLIC_CHANNELS}})).is_ok());
    for ch in ["alerts", "config:chat", "fonts", "nada"] {
        let (c, msg) = code(manifest(json!({"sdk": 1, "name": "x", "subscribe": {"channels": [ch]}})));
        assert_eq!(c, "customOverlay.badManifest");
        assert!(msg.contains(ch), "{msg}");
    }
    assert!(manifest(json!({"sdk": 1, "name": "x", "subscribe": {"events": ["explosion"]}})).is_err());
    assert!(manifest(json!({"sdk": 1, "name": "x", "subscribe": {"actions": ["press"]}})).is_err(), "nada fuera de events/channels");
    assert!(manifest(json!({"sdk": 1, "name": "x", "subscribe": {"events": ["liveEnd", "like"]}})).is_ok());
}

#[test]
fn settings_are_strictly_validated() {
    let one = |s: Value| manifest(json!({"sdk": 1, "name": "x", "settings": [s]}));
    // Claves.
    for key in ["", "1abc", "con espacio", "a-b", "ñ", &"k".repeat(41)] {
        assert!(one(json!({"key": key, "kind": "bool"})).is_err(), "{key}");
    }
    // Tipo desconocido o campos que no le corresponden.
    assert!(one(json!({"key": "a", "kind": "script"})).is_err());
    assert!(one(json!({"key": "a", "kind": "bool", "min": 1})).is_err());
    assert!(one(json!({"key": "a", "kind": "color", "options": ["x"]})).is_err());
    assert!(one(json!({"key": "a", "kind": "bool", "onChange": "alert(1)"})).is_err(), "campos desconocidos en un ajuste");
    // Color.
    for bad in [json!("red"), json!("#fff"), json!("#ffaa00;}"), json!(1)] {
        assert!(one(json!({"key": "a", "kind": "color", "default": bad})).is_err(), "{bad}");
    }
    // Número.
    assert!(one(json!({"key": "a", "kind": "number", "min": 5, "max": 5})).is_err());
    assert!(one(json!({"key": "a", "kind": "number", "min": 0, "max": 10, "step": 0})).is_err());
    assert!(one(json!({"key": "a", "kind": "number", "min": 0, "max": 10, "step": 20})).is_err());
    assert!(one(json!({"key": "a", "kind": "number", "min": 0, "max": 10, "default": 11})).is_err());
    assert!(one(json!({"key": "a", "kind": "number", "min": 0, "max": 10, "step": 0.5, "default": 0.3})).is_err(), "fuera de la rejilla");
    assert!(one(json!({"key": "a", "kind": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.5})).is_ok());
    // Lista.
    assert!(one(json!({"key": "a", "kind": "select"})).is_err());
    assert!(one(json!({"key": "a", "kind": "select", "options": []})).is_err());
    assert!(one(json!({"key": "a", "kind": "select", "options": ["x", "x"]})).is_err());
    assert!(one(json!({"key": "a", "kind": "select", "options": ["x"], "default": "y"})).is_err());
    let many: Vec<String> = (0..51).map(|i| format!("o{i}")).collect();
    assert!(one(json!({"key": "a", "kind": "select", "options": many})).is_err());
    // Texto.
    assert!(one(json!({"key": "a", "kind": "text", "maxLen": 0})).is_err());
    assert!(one(json!({"key": "a", "kind": "text", "maxLen": 501})).is_err());
    assert!(one(json!({"key": "a", "kind": "text", "maxLen": 3, "default": "largo"})).is_err());
    assert!(one(json!({"key": "a", "kind": "text", "default": "dos\nlíneas"})).is_err());
    // Etiquetas.
    assert!(one(json!({"key": "a", "kind": "bool", "label": ""})).is_err());
    assert!(one(json!({"key": "a", "kind": "bool", "label": {}})).is_err());
    assert!(one(json!({"key": "a", "kind": "bool", "label": {"español": "x"}})).is_err());
    assert!(one(json!({"key": "a", "kind": "bool", "label": {"pt-BR": "Mostrar"}})).is_ok());
    // Sin etiqueta, la clave.
    assert_eq!(one(json!({"key": "a", "kind": "bool"})).expect("ok").settings[0].label, Localized::Text("a".into()));
}

#[test]
fn settings_limits_and_duplicates() {
    let dup = json!({"sdk": 1, "name": "x", "settings": [{"key": "a", "kind": "bool"}, {"key": "a", "kind": "text"}]});
    assert!(code(manifest(dup)).1.contains("repetido"));
    let many: Vec<Value> = (0..=MAX_SETTINGS).map(|i| json!({"key": format!("k{i}"), "kind": "bool"})).collect();
    assert!(manifest(json!({"sdk": 1, "name": "x", "settings": many})).is_err());
}

#[test]
fn the_manifest_embedded_in_html_is_found() {
    let html = r#"<!doctype html><html><head><title>Otro título</title>
        <script>var x = "<script id=hb-manifest>";</script>
        <SCRIPT type="application/json" ID="hb-manifest">
          { "sdk": 1, "name": "Incrustado", "entry": "otra.html" }
        </SCRIPT>
        <script src="/sdk/v1/hivebuzz.js"></script></head></html>"#;
    let m = from_html(html).expect("válido");
    assert_eq!(m.name, "Incrustado");
    assert_eq!(m.entry, "index.html", "un overlay de un solo archivo entra siempre por sí mismo");
}

#[test]
fn similar_ids_are_not_the_manifest() {
    let html = r#"<script id="hb-manifest-old">{"sdk":1,"name":"Viejo"}</script><title>Bueno</title>"#;
    assert_eq!(from_html(html).expect("ok").name, "Bueno");
    let single = r"<script type='application/json' id='hb-manifest'>{&quot;}</script>";
    assert!(from_html(single).is_err(), "un manifiesto roto es un error, no se ignora");
}

#[test]
fn html_without_manifest_uses_its_title_or_a_default_name() {
    let m = from_html("<html><head><title> Mi árbol &amp; luces </title></head></html>").expect("ok");
    assert_eq!(m.name, "Mi árbol & luces");
    assert_eq!(m.subscribe, Subscribe::default());
    assert_eq!(from_html("<html><body>hola</body></html>").expect("ok").name, "Overlay");
    assert_eq!(from_html(&format!("<title>{}</title>", "x".repeat(100))).expect("ok").name, "Overlay", "un título demasiado largo no se usa");
}

#[test]
fn localized_text_falls_back_sensibly() {
    let only_en = Localized::ByLang([("en".to_string(), "Hi".to_string())].into());
    assert_eq!(only_en.resolve("es"), "Hi");
    let both = Localized::ByLang([("en".to_string(), "Hi".to_string()), ("es".to_string(), "Hola".to_string())].into());
    assert_eq!(both.resolve("fr"), "Hola");
    assert_eq!(both.resolve("en"), "Hi");
}
