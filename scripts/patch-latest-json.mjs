// Actualiza en `latest.json` las firmas del auto-update de los instaladores de Windows tras firmarlos con Authenticode.
//
//   bun scripts/patch-latest-json.mjs latest.json <carpeta con los .sig nuevos>
//
// Firmar un instalador (SignPath) cambia sus bytes, así que la firma minisign que generó `tauri build` deja de valer y la
// app rechazaría la actualización. El flujo `release` vuelve a firmar cada instalador con `tauri signer sign` (deja
// `<instalador>.sig`) y este script copia esas firmas a las entradas `windows-*` de `latest.json`.

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";

/**
 * Devuelve el `latest.json` con las firmas de las entradas `windows-*` sustituidas por las de `sigs`
 * (nombre de instalador → firma). Las demás plataformas no se tocan. `changed` lista las entradas cambiadas.
 */
export function patchLatest(latest, sigs) {
  const out = structuredClone(latest);
  const changed = [];
  for (const [platform, entry] of Object.entries(out.platforms ?? {})) {
    if (!platform.startsWith("windows") || typeof entry?.url !== "string") continue;
    const file = decodeURIComponent(basename(new URL(entry.url).pathname));
    const sig = sigs[file];
    if (sig === undefined) continue;
    entry.signature = sig;
    changed.push(platform);
  }
  return { latest: out, changed };
}

/** Lee `<carpeta>/<instalador>.sig` de cada instalador de Windows que menciona `latest.json`. */
export function readSigs(latest, dir) {
  const sigs = {};
  for (const [platform, entry] of Object.entries(latest.platforms ?? {})) {
    if (!platform.startsWith("windows") || typeof entry?.url !== "string") continue;
    const file = decodeURIComponent(basename(new URL(entry.url).pathname));
    const path = join(dir, `${file}.sig`);
    if (existsSync(path)) sigs[file] = readFileSync(path, "utf8").trim();
  }
  return sigs;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [file, dir] = process.argv.slice(2);
  if (!file || !dir) {
    console.error("Uso: bun scripts/patch-latest-json.mjs <latest.json> <carpeta con los .sig>");
    process.exit(2);
  }
  const latest = JSON.parse(readFileSync(file, "utf8"));
  const { latest: patched, changed } = patchLatest(latest, readSigs(latest, dir));
  if (changed.length === 0) {
    console.error("::error::Ninguna entrada windows-* de latest.json coincide con los instaladores firmados.");
    process.exit(1);
  }
  writeFileSync(file, JSON.stringify(patched, null, 2) + "\n");
  console.log(`Firmas actualizadas: ${changed.join(", ")}`);
}
