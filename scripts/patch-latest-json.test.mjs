import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { patchLatest, readSigs } from "./patch-latest-json.mjs";

const base = "https://github.com/Lexharden/HiveBuzz/releases/download/v1.0.0";
const latest = () => ({
  version: "1.0.0",
  platforms: {
    "windows-x86_64": { signature: "vieja-nsis", url: `${base}/HiveBuzz_1.0.0_x64-setup.exe` },
    "windows-x86_64-nsis": { signature: "vieja-nsis", url: `${base}/HiveBuzz_1.0.0_x64-setup.exe` },
    "windows-x86_64-msi": { signature: "vieja-msi", url: `${base}/HiveBuzz_1.0.0_x64_en-US.msi` },
    "darwin-aarch64": { signature: "mac", url: `${base}/HiveBuzz_aarch64.app.tar.gz` },
  },
});

describe("patch-latest-json", () => {
  it("cambia solo las entradas de Windows que tienen firma nueva", () => {
    const { latest: out, changed } = patchLatest(latest(), { "HiveBuzz_1.0.0_x64-setup.exe": "nueva-nsis" });
    expect(changed).toEqual(["windows-x86_64", "windows-x86_64-nsis"]);
    expect(out.platforms["windows-x86_64-nsis"].signature).toBe("nueva-nsis");
    expect(out.platforms["windows-x86_64-msi"].signature).toBe("vieja-msi");
    expect(out.platforms["darwin-aarch64"].signature).toBe("mac");
  });

  it("no modifica el objeto original", () => {
    const original = latest();
    patchLatest(original, { "HiveBuzz_1.0.0_x64-setup.exe": "x" });
    expect(original.platforms["windows-x86_64"].signature).toBe("vieja-nsis");
  });

  it("entiende nombres con %20 en la URL", () => {
    const l = { platforms: { "windows-x86_64": { signature: "a", url: `${base}/Hive%20Buzz_setup.exe` } } };
    expect(patchLatest(l, { "Hive Buzz_setup.exe": "b" }).latest.platforms["windows-x86_64"].signature).toBe("b");
  });

  it("lee los .sig de una carpeta y recorta saltos de línea", () => {
    const dir = mkdtempSync(join(tmpdir(), "hb-sig-"));
    writeFileSync(join(dir, "HiveBuzz_1.0.0_x64-setup.exe.sig"), "firma-nsis\n");
    expect(readSigs(latest(), dir)).toEqual({ "HiveBuzz_1.0.0_x64-setup.exe": "firma-nsis" });
  });
});
