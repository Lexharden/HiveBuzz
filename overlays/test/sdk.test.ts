import { afterEach, describe, expect, it, vi } from "vitest";
import { CUSTOM_TOKEN, eventMsg, gift, historyMsg, load, loadCustom, overlayMsg } from "./harness";

type Hb = {
  custom: boolean;
  token: string;
  state: { get(): unknown; set(v: unknown): boolean };
  files: {
    list(): Promise<unknown>;
    put(name: string, data: unknown): Promise<void>;
    json(name: string): Promise<unknown>;
    url(name: string): string;
    remove(name: string): Promise<boolean>;
  };
  asset(v: unknown): string | null;
};

interface Call {
  url: string;
  method: string;
  body: unknown;
}
/** `fetch` falso: anota las llamadas y responde con `reply(url, method)`. */
function fakeFetch(p: { win: unknown }, reply: (url: string, method: string) => { status: number; body?: string }) {
  const calls: Call[] = [];
  (p.win as { fetch: unknown }).fetch = (url: string, init: { method?: string; body?: unknown } = {}) => {
    const method = init.method ?? "GET";
    calls.push({ url, method, body: init.body });
    const r = reply(url, method);
    const body = r.body ?? "";
    return Promise.resolve({
      ok: r.status >= 200 && r.status < 300,
      status: r.status,
      text: () => Promise.resolve(body),
      json: () => Promise.resolve(JSON.parse(body)),
      blob: () => Promise.resolve(body),
    });
  };
  return calls;
}
const hb = (p: { win: unknown }) => (p.win as { HB: Hb }).HB;

/** Overlay mínimo que anota lo que le llega en `window.log`. */
const RECORDER = `<script>
  window.log = [];
  HB.start({
    onConfig: function (c, first) { log.push(["config", c, first]); },
    onState: function (s, first) { log.push(["state", s, first]); },
    onEvent: function (e, replay) { log.push(["event", e.id, replay]); },
    onOverlay: function (ch, d) { log.push(["overlay", ch, d]); },
    onReset: function () { log.push(["reset"]); }
  });
</script>`;
const logOf = (p: { win: unknown }) => (p.win as { log: unknown[] }).log;

afterEach(() => {
  vi.useRealTimers();
});

describe("SDK de overlays personalizados", () => {
  it("detecta el modo personalizado por la ruta y abre su propio WebSocket", () => {
    const p = loadCustom(RECORDER);
    expect(hb(p).custom).toBe(true);
    expect(hb(p).token).toBe(CUSTOM_TOKEN);
    expect(p.socket.url).toBe(`ws://127.0.0.1:17892/o/${CUSTOM_TOKEN}/ws`);
  });

  it("los overlays integrados siguen igual", () => {
    const p = load("leaderboard");
    expect(hb(p).custom).toBe(false);
    expect(p.socket.url).toContain("/ws?token=tok");
    expect(hb(p).state.set({ a: 1 })).toBe(false);
  });

  it("recibe su configuración por el canal «config» sin aplicarle el estilo común", () => {
    const p = loadCustom(RECORDER);
    p.send(overlayMsg("config", { accentColor: "#ff0000", lightColor: "#00ff00" }));
    p.send(overlayMsg("config:leaderboard", { x: 1 }));
    p.send(overlayMsg("goals", [{ id: "g1" }]));
    expect(logOf(p)).toEqual([
      ["config", { accentColor: "#ff0000", lightColor: "#00ff00" }, true],
      ["overlay", "config:leaderboard", { x: 1 }],
      ["overlay", "goals", [{ id: "g1" }]],
    ]);
    expect(p.doc.documentElement.style.getPropertyValue("--hb-accent")).toBe("");
  });

  it("entrega el estado guardado antes que el historial", () => {
    const p = loadCustom(RECORDER);
    const g = gift("Rosa", 1);
    p.send({ type: "state", data: { balls: ["ana"] } });
    p.send(historyMsg([g]));
    p.send(eventMsg(gift("León", 100)));
    expect(logOf(p).slice(0, 2)).toEqual([
      ["state", { balls: ["ana"] }, true],
      ["event", g.id, true],
    ]);
    expect(hb(p).state.get()).toEqual({ balls: ["ana"] });
  });

  it("guarda el estado agrupando los cambios y solo objetos", () => {
    vi.useFakeTimers();
    const p = loadCustom(RECORDER, { beforeLoad: () => vi.useFakeTimers() });
    expect(hb(p).state.set([1, 2])).toBe(false);
    expect(hb(p).state.set("texto")).toBe(false);
    expect(hb(p).state.set({ n: 1 })).toBe(true);
    expect(hb(p).state.set({ n: 2 })).toBe(true);
    expect(p.socket.sent).toEqual([]);
    vi.advanceTimersByTime(600);
    expect(p.socket.sent.map((s) => JSON.parse(s))).toEqual([{ type: "state", data: { n: 2 } }]);
  });

  it("un cambio sin enviar no se pisa con el estado viejo del servidor al reconectar", () => {
    vi.useFakeTimers();
    const p = loadCustom(RECORDER, { beforeLoad: () => vi.useFakeTimers() });
    p.socket.readyState = 0;
    hb(p).state.set({ n: 5 });
    vi.advanceTimersByTime(600);
    expect(p.socket.sent).toEqual([]);
    p.send({ type: "state", data: { n: 1 } });
    expect(hb(p).state.get()).toEqual({ n: 5 });
    p.socket.readyState = 1;
    p.socket.onopen?.();
    expect(p.socket.sent.map((s) => JSON.parse(s))).toEqual([{ type: "state", data: { n: 5 } }]);
  });

  it("al reiniciar el estado llama a onReset y lo deja vacío", () => {
    const p = loadCustom(RECORDER);
    p.send({ type: "state", data: { n: 1 } });
    p.send({ type: "reset" });
    expect(logOf(p).at(-1)).toEqual(["reset"]);
    expect(hb(p).state.get()).toBeNull();
  });

  it("un overlay integrado ignora los mensajes de los personalizados", () => {
    const p = load("leaderboard");
    expect(() => {
      p.send({ type: "reload" });
      p.send({ type: "reset" });
      p.send({ type: "state", data: { a: 1 } });
    }).not.toThrow();
    expect(hb(p).state.get()).toBeNull();
  });

  it("un estado que no cabe en un mensaje del WebSocket se envía por HTTP, sin adelantarse a otro envío", async () => {
    const p = loadCustom(RECORDER, { beforeLoad: () => vi.useFakeTimers() });
    let status = 500;
    const calls = fakeFetch(p, () => ({ status }));
    const big = { datos: "x".repeat(16 * 1024 * 1024) };
    hb(p).state.set(big);
    vi.advanceTimersByTime(600);
    expect(p.socket.sent).toEqual([]);
    expect(calls.map((c) => [c.url, c.method])).toEqual([[`/o/${CUSTOM_TOKEN}/__state`, "PUT"]]);
    expect(JSON.parse(calls[0]?.body as string)).toEqual(big);
    // Mientras va el envío, uno pequeño espera; el viejo del servidor no pisa nada.
    hb(p).state.set({ n: 1 });
    vi.advanceTimersByTime(600);
    p.send({ type: "state", data: { viejo: true } });
    expect(hb(p).state.get()).toEqual({ n: 1 });
    expect(p.socket.sent).toEqual([]);
    await vi.advanceTimersByTimeAsync(0);
    // Falló: se reintenta con calma, ya con el último valor (pequeño → por el WebSocket).
    status = 204;
    await vi.advanceTimersByTimeAsync(5000);
    expect(p.socket.sent.map((x) => JSON.parse(x))).toEqual([{ type: "state", data: { n: 1 } }]);
  });

  it("un reinicio durante un envío grande por HTTP no lo reintenta ni lo resucita", async () => {
    const p = loadCustom(RECORDER, { beforeLoad: () => vi.useFakeTimers() });
    let resolve: (() => void) | null = null;
    const calls: string[] = [];
    (p.win as { fetch: unknown }).fetch = (url: string) => {
      calls.push(url);
      return new Promise((ok) => {
        resolve = () => ok({ ok: false, status: 422, text: () => Promise.resolve("") });
      });
    };
    hb(p).state.set({ datos: "x".repeat(16 * 1024 * 1024) });
    vi.advanceTimersByTime(600);
    expect(calls).toHaveLength(1);
    p.send({ type: "reset" });
    (resolve as unknown as () => void)();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(calls).toHaveLength(1);
    expect(p.socket.sent).toEqual([]);
    expect(hb(p).state.get()).toBeNull();
  });

  it("HB.files guarda, lee, lista y borra archivos en la carpeta del overlay", async () => {
    const p = loadCustom(RECORDER);
    const calls = fakeFetch(p, (url, method) => {
      if (url.endsWith("/__files/")) return { status: 200, body: '[{"name":"partida.json","size":12,"modifiedMs":1}]' };
      if (url.endsWith("nada.json")) return { status: 404 };
      if (method === "GET") return { status: 200, body: '{"nivel":3}' };
      return { status: 204 };
    });
    const base = `/o/${CUSTOM_TOKEN}/__files/`;
    await hb(p).files.put("partida.json", { nivel: 3 });
    expect(calls[0]).toEqual({ url: `${base}partida.json`, method: "PUT", body: '{"nivel":3}' });
    await hb(p).files.put("notas.txt", "hola");
    expect(calls[1]?.body).toBe("hola");
    expect(await hb(p).files.json("partida.json")).toEqual({ nivel: 3 });
    expect(await hb(p).files.json("nada.json")).toBeNull();
    expect(await hb(p).files.list()).toEqual([{ name: "partida.json", size: 12, modifiedMs: 1 }]);
    expect(await hb(p).files.remove("partida.json")).toBe(true);
    expect(await hb(p).files.remove("nada.json")).toBe(false);
    expect(hb(p).files.url("foto rara/../x.png")).toBe(`${base}foto%20rara%2F..%2Fx.png`);
  });

  it("HB.files informa de los errores del servidor", async () => {
    const p = loadCustom(RECORDER);
    fakeFetch(p, () => ({ status: 507, body: "no queda espacio en el disco" }));
    await expect(hb(p).files.put("a.json", {})).rejects.toThrow(/507 no queda espacio/);
  });

  it("HB.asset da la URL del archivo de un ajuste, o null si no hay", () => {
    const p = loadCustom(RECORDER);
    const name = `${"0".repeat(32)}.png`;
    expect(hb(p).asset(name)).toBe(`/o/${CUSTOM_TOKEN}/__assets/${name}`);
    expect(hb(p).asset("")).toBeNull();
    expect(hb(p).asset(undefined)).toBeNull();
    expect(hb(load("leaderboard")).asset(name)).toBeNull();
  });
});
