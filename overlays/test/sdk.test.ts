import { afterEach, describe, expect, it, vi } from "vitest";
import { CUSTOM_TOKEN, eventMsg, gift, historyMsg, load, loadCustom, overlayMsg } from "./harness";

type Hb = {
  custom: boolean;
  token: string;
  state: { get(): unknown; set(v: unknown): boolean };
};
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
});
