import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { aiPrompt } from "../../src/lib/aiPrompt";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
/** Canales públicos tal como los define el backend (manifest.rs). */
function publicChannels(): string[] {
  const src = readFileSync(join(root, "src-tauri", "src", "custom_overlays", "manifest.rs"), "utf8");
  const m = /PUBLIC_CHANNELS[^=]*=\s*&?\[([^\]]*)\]/.exec(src);
  if (!m?.[1]) throw new Error("no se encontró PUBLIC_CHANNELS");
  return [...m[1].matchAll(/"([a-z]+)"/g)].map((x) => x[1] as string);
}

describe("instrucciones para la IA", () => {
  for (const lang of ["es", "en"]) {
    it(`(${lang}) coinciden con el SDK real`, () => {
      const p = aiPrompt(lang);
      expect(p).toContain('<script src="/sdk/v1/hivebuzz.js"></script>');
      expect(p).toContain('id="hb-manifest"');
      expect(p).toContain('"sdk": 2');
      for (const fn of ["onConfig", "onState", "onEvent", "onOverlay", "onReset", "HB.state.set", "HB.files.put", "HB.asset", "HB.img", "HB.el", "textContent"]) {
        expect(p).toContain(fn);
      }
      for (const kind of ["color", "number", "select", "bool", "text", "list", "file", "multiline"]) expect(p).toContain(kind);
      expect(p).not.toMatch(/64 KB|hasta 40|up to 40|hasta 500|up to 500/);
      // Los canales que menciona existen de verdad.
      const channels = publicChannels();
      for (const ch of ["goals", "leaderboard", "likeboard", "counters", "jar"]) {
        expect(channels).toContain(ch);
        expect(p).toContain(`${ch} →`);
      }
      expect(p).toMatch(/coins = (TOTAL|total)/i);
    });
  }

  it("usa el idioma de la interfaz", () => {
    expect(aiPrompt("es-MX")).toContain("MI IDEA");
    expect(aiPrompt("en")).toContain("MY IDEA");
  });
});
