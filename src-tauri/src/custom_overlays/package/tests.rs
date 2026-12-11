use std::io::Write;

use zip::write::SimpleFileOptions;

use super::*;

fn code<T: std::fmt::Debug>(r: Result<T>) -> &'static str {
    match r {
        Err(AppError::Coded { code, .. }) => code,
        other => panic!("se esperaba un error con código: {other:?}"),
    }
}

/// Crea un zip con `(nombre, contenido)`.
fn zip_with(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join(name);
    let mut w = zip::ZipWriter::new(File::create(&path).expect("crear"));
    for (n, data) in files {
        w.start_file(*n, SimpleFileOptions::default()).expect("entrada");
        w.write_all(data).expect("escribir");
    }
    w.finish().expect("cerrar");
    path
}

const MANIFEST: &[u8] = br#"{"sdk":1,"name":"Paquete","subscribe":{"channels":["goals"]}}"#;
const INDEX: &[u8] = b"<html><script src=\"/sdk/v1/hivebuzz.js\"></script></html>";

#[test]
fn a_single_html_file_is_inspected_and_installed_as_index_html() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = tmp.path().join("Arbol.HTML");
    std::fs::write(&src, r#"<title>Árbol</title><script type="application/json" id="hb-manifest">{"sdk":1,"name":"Árbol navideño"}</script>"#).expect("w");
    let info = inspect(&src).expect("inspect");
    assert_eq!((info.kind, info.files, info.manifest.name.as_str()), (SourceKind::Html, 1, "Árbol navideño"));
    assert!(!tmp.path().join("out").exists(), "inspeccionar no escribe nada");

    let dest = tmp.path().join("store").join("custom-1");
    let installed = install(&src, &dest, &Progress::new()).expect("install");
    assert_eq!(installed, info);
    assert!(dest.join("index.html").is_file());
    assert_eq!(load_dir(&dest).expect("load").name, "Árbol navideño");
}

#[test]
fn a_package_with_manifest_and_assets_is_extracted() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = zip_with(tmp.path(), "arbol.hbo", &[("manifest.json", MANIFEST), ("index.html", INDEX), ("assets/img/esfera.png", b"png"), (".DS_Store", b"x"), ("__MACOSX/._index.html", b"x")]);
    let info = inspect(&src).expect("inspect");
    assert_eq!((info.kind, info.files), (SourceKind::Package, 3), "la basura del sistema no cuenta");
    assert!(info.manifest.wants_channel("goals"));

    let dest = tmp.path().join("custom-2");
    let installed = install(&src, &dest, &Progress::new()).expect("install");
    assert_eq!(installed.bytes, (MANIFEST.len() + INDEX.len() + 3) as u64);
    assert_eq!(std::fs::read(dest.join("assets/img/esfera.png")).expect("leer"), b"png");
    assert!(!dest.join(".DS_Store").exists() && !dest.join("__MACOSX").exists());
    assert_eq!(load_dir(&dest).expect("load").name, "Paquete");
}

#[test]
fn a_package_made_by_zipping_the_folder_is_flattened() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = zip_with(tmp.path(), "arbol.zip", &[("mi-arbol/manifest.json", MANIFEST), ("mi-arbol/index.html", INDEX), ("mi-arbol/a/b.css", b"x")]);
    let dest = tmp.path().join("custom-3");
    install(&src, &dest, &Progress::new()).expect("install");
    assert!(dest.join("index.html").is_file() && dest.join("a/b.css").is_file());
}

#[test]
fn without_manifest_json_the_one_in_index_html_is_used() {
    let tmp = tempfile::tempdir().expect("tmp");
    let html = br#"<script type="application/json" id="hb-manifest">{"sdk":1,"name":"Dentro"}</script>"#;
    let src = zip_with(tmp.path(), "x.hbo", &[("index.html", html), ("logo.svg", b"<svg/>")]);
    assert_eq!(inspect(&src).expect("ok").manifest.name, "Dentro");
}

#[test]
fn the_entry_page_must_exist() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = zip_with(tmp.path(), "a.hbo", &[("manifest.json", MANIFEST)]);
    assert_eq!(code(inspect(&src)), "customOverlay.noEntry");
    let other = br#"{"sdk":1,"name":"x","entry":"pages/main.html"}"#;
    let src = zip_with(tmp.path(), "b.hbo", &[("manifest.json", other), ("index.html", INDEX)]);
    assert_eq!(code(inspect(&src)), "customOverlay.noEntry");
    let src = zip_with(tmp.path(), "c.hbo", &[("readme.md", b"x")]);
    assert_eq!(code(inspect(&src)), "customOverlay.noEntry");
}

#[test]
fn dangerous_paths_and_files_are_rejected_before_writing_anything() {
    let tmp = tempfile::tempdir().expect("tmp");
    for (i, bad) in ["../fuera.js", "a/../../fuera.js", "virus.exe", "script.bat", "CON.js", "nul", "a:b.js", "lib/x.dll", "sin-extension"].iter().enumerate() {
        let src = zip_with(tmp.path(), &format!("p{i}.hbo"), &[("index.html", INDEX), (bad, b"x")]);
        let dest = tmp.path().join(format!("d{i}"));
        assert_eq!(code(install(&src, &dest, &Progress::new())), "customOverlay.badFile", "{bad}");
        assert!(!dest.exists(), "{bad}: no debe quedar nada");
    }
    // Ni restos de la carpeta temporal.
    let leftovers: Vec<_> = std::fs::read_dir(tmp.path()).expect("dir").filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-")).collect();
    assert!(leftovers.is_empty());
}

#[test]
fn symlinks_are_rejected() {
    let tmp = tempfile::tempdir().expect("tmp");
    let path = tmp.path().join("link.hbo");
    let mut w = zip::ZipWriter::new(File::create(&path).expect("crear"));
    w.start_file("index.html", SimpleFileOptions::default()).expect("e");
    w.write_all(INDEX).expect("w");
    w.add_symlink("secreto.txt", "/etc/passwd", SimpleFileOptions::default()).expect("link");
    w.finish().expect("fin");
    assert_eq!(code(inspect(&path)), "customOverlay.badFile");
}

#[test]
fn names_that_collide_on_windows_are_rejected() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = zip_with(tmp.path(), "a.hbo", &[("index.html", INDEX), ("Logo.png", b"1"), ("logo.PNG", b"2")]);
    assert_eq!(code(inspect(&src)), "customOverlay.badFile");
}

#[test]
fn there_is_no_limit_on_files_size_or_depth() {
    let tmp = tempfile::tempdir().expect("tmp");
    let deep = ["carpeta"; 30].join("/");
    let names: Vec<String> = (0..3_000).map(|i| format!("{deep}/f{i}.txt")).collect();
    let big = vec![7u8; 60 * 1024 * 1024];
    let mut files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
    files.push(("index.html", INDEX));
    files.push(("video.mp4", &big));
    let src = zip_with(tmp.path(), "grande.hbo", &files);
    let progress = Progress::new();
    let dest = tmp.path().join("grande");
    let info = install(&src, &dest, &progress).expect("sin topes");
    assert_eq!(info.files, 3_002);
    assert_eq!(progress.get(), (info.bytes, info.bytes), "el progreso llega al total");
    assert!(dest.join(&deep).join("f2999.txt").is_file());
    assert_eq!(std::fs::metadata(dest.join("video.mp4")).expect("meta").len(), big.len() as u64);
    // Exportar la carpeta y volver a importarla da lo mismo.
    let out = tmp.path().join("otra.hbo");
    assert_eq!(export_dir(&dest, &out, &Progress::new()).expect("export").files, 3_002);
    assert_eq!(inspect(&out).expect("inspect").files, 3_002);
}

#[test]
fn copying_stops_at_the_disk_budget_even_if_the_zip_lies() {
    let p = Progress::new();
    let mut src: &[u8] = &[1u8; 100];
    let mut out = Vec::new();
    assert_eq!(code(copy_tracked(&mut src, &mut out, 99, &p)), "disk.full");
    let mut src: &[u8] = &[1u8; 100];
    assert_eq!(copy_tracked(&mut src, &mut Vec::new(), 100, &p).expect("cabe"), 100);
    // Un paquete que no cabe en el disco ni se empieza a extraer.
    let tmp = tempfile::tempdir().expect("tmp");
    assert_eq!(code(crate::disk::ensure_room(tmp.path(), u64::MAX)), "disk.full");
}

#[test]
fn a_copy_can_be_cancelled_and_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().expect("tmp");
    let big = vec![1u8; 4 * 1024 * 1024];
    let src = zip_with(tmp.path(), "a.hbo", &[("index.html", INDEX), ("big.bin", &big)]);
    let progress = Progress::new();
    progress.cancel();
    let dest = tmp.path().join("cancelado");
    assert_eq!(code(install(&src, &dest, &progress)), "customOverlay.cancelled");
    assert!(!dest.exists());
    let leftovers = std::fs::read_dir(tmp.path()).expect("dir").filter_map(std::result::Result::ok).filter(|e| e.file_name().to_string_lossy().starts_with(".tmp-")).count();
    assert_eq!(leftovers, 0);
}

#[test]
fn hbignore_excludes_files_from_exports_and_from_watching() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("dev");
    for f in ["index.html", "img/a.png", "node_modules/x/index.js", "src/app.tsx", "src/notas.psd", "docs/a/b.md", "build/out.js"] {
        let p = dir.join(f);
        std::fs::create_dir_all(p.parent().expect("padre")).expect("dir");
        std::fs::write(&p, "x").expect("w");
    }
    // Sin `.hbignore`, lo que no es de un overlay es un error que dice cómo arreglarlo (node_modules nunca cuenta).
    assert_eq!(code(collect_dir(&dir)), "customOverlay.badFolderFile");
    std::fs::write(dir.join(IGNORE_FILE), "# borradores\nsrc/\ndocs/**\n*.JS\n!build/out.js\n").expect("w");
    let files: Vec<String> = collect_dir(&dir).expect("ok").into_iter().map(|f| f.rel).collect();
    assert_eq!(files, ["img/a.png", "index.html"]);

    // Lo ignorado no cambia la huella; lo demás sí.
    let before = fingerprint(&dir);
    std::fs::write(dir.join("src/otro.tsx"), "y").expect("w");
    std::fs::write(dir.join("node_modules/x/nuevo.js"), "y").expect("w");
    assert_eq!(fingerprint(&dir), before);
    std::fs::write(dir.join("img/b.png"), "y").expect("w");
    assert_ne!(fingerprint(&dir), before);
}

#[test]
fn ignore_patterns() {
    let ig = Ignore::parse("*.psd\nsrc/*.tsx\n**/tmp\nlogs/\ndocs/**");
    assert!(ig.is_ignored("a/b/foto.PSD", false));
    assert!(ig.is_ignored("src/app.tsx", false) && !ig.is_ignored("src/sub/app.tsx", false), "* no cruza carpetas");
    assert!(ig.is_ignored("tmp", true) && ig.is_ignored("a/b/tmp", true) && !ig.is_ignored("a/btmp", true));
    assert!(ig.is_ignored("logs", true) && !ig.is_ignored("logs", false), "acabado en / solo carpetas");
    assert!(ig.is_ignored("docs/a/b/c.md", false));
    assert!(ig.is_ignored("node_modules", true), "siempre");
    assert!(!ig.is_ignored("index.html", false));
}

#[test]
fn unknown_formats_are_rejected() {
    let tmp = tempfile::tempdir().expect("tmp");
    let other = tmp.path().join("x.txt");
    std::fs::write(&other, "hola").expect("w");
    assert_eq!(code(inspect(&other)), "customOverlay.notAPackage");
    let fake = tmp.path().join("fake.hbo");
    std::fs::write(&fake, "no soy un zip").expect("w");
    assert_eq!(code(inspect(&fake)), "customOverlay.notAPackage");
    let latin1 = tmp.path().join("latin1.html");
    std::fs::write(&latin1, [0x3c, 0xe1, 0xff, 0x3e]).expect("w");
    assert_eq!(code(inspect(&latin1)), "customOverlay.notAPackage");
}

#[test]
fn installing_never_overwrites_an_existing_folder() {
    let tmp = tempfile::tempdir().expect("tmp");
    let src = tmp.path().join("a.html");
    std::fs::write(&src, "<title>a</title>").expect("w");
    let dest = tmp.path().join("ya");
    std::fs::create_dir_all(&dest).expect("dir");
    assert!(install(&src, &dest, &Progress::new()).is_err());
}

#[test]
fn load_dir_checks_the_entry_page() {
    let tmp = tempfile::tempdir().expect("tmp");
    let dir = tmp.path().join("o");
    std::fs::create_dir_all(&dir).expect("dir");
    assert_eq!(code(load_dir(&dir)), "customOverlay.noEntry");
    std::fs::write(dir.join("manifest.json"), r#"{"sdk":1,"name":"x","entry":"main.html"}"#).expect("w");
    assert_eq!(code(load_dir(&dir)), "customOverlay.noEntry");
    std::fs::write(dir.join("main.html"), "<p>").expect("w");
    assert_eq!(load_dir(&dir).expect("ok").entry, "main.html");
}

#[test]
fn safe_relative_paths() {
    for ok in ["index.html", "a/b/c.js", "img/esfera roja.png", "ñandú.svg"] {
        assert!(safe_rel_path(ok).is_some(), "{ok}");
    }
    assert!(safe_rel_path(&["d"; 200].join("/")).is_some(), "sin límite de profundidad");
    let long = "x".repeat(MAX_COMPONENT + 1);
    for bad in ["", "/a.js", "a//b.js", "./a.js", "a/./b.js", "../a.js", "a\\b.js", "C:x.js", "a/b./c.js", "a /c.js", "com1.txt", "LPT9", "a?.js", "a\u{0}.js", long.as_str()] {
        assert!(safe_rel_path(bad).is_none(), "{bad:?}");
    }
    assert!(safe_rel_path("com10.txt").is_some() && safe_rel_path("console.js").is_some(), "solo los nombres reservados exactos");
}
