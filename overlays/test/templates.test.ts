import { afterEach, describe, expect, it, vi } from "vitest";
import { eventMsg, gift, historyMsg, loadTemplate, overlayMsg, simple, templateManifest, type Page } from "./harness";

/** Configuración por defecto de una plantilla, como la publicaría HiveBuzz. */
function defaults(name: string, over: Record<string, unknown> = {}) {
  const out: Record<string, unknown> = {};
  for (const s of templateManifest(name).settings) out[s.key] = s.default;
  return { type: "overlay", channel: "config", data: { ...out, ...over } };
}

const stateMsg = (data: unknown) => ({ type: "state", data });
const sent = (p: Page) => p.socket.sent.map((s) => JSON.parse(s) as { type: string; data?: unknown });

afterEach(() => {
  vi.useRealTimers();
});

describe("plantillas de overlays personalizados", () => {
  it("básico: pinta los eventos con el texto del usuario como texto y respeta el máximo", () => {
    const p = loadTemplate("basico");
    p.send(defaults("basico", { maxItems: 2 }));
    p.send(eventMsg(simple("follow", { nickname: "<b>Eva</b>" })));
    p.send(eventMsg(gift("Rosa", 1, 3)));
    p.send(eventMsg(simple("share")));
    const items = p.doc.querySelectorAll(".item");
    expect(items).toHaveLength(2);
    expect(items[0]?.textContent).toContain("3× Rosa");
    expect(p.doc.querySelector("b")).toBeNull();
  });

  it("lista de donadores: muestra el periodo elegido", () => {
    const p = loadTemplate("lista-donadores");
    p.send(defaults("lista-donadores", { scope: "day", size: 1, title: "Hoy" }));
    const donor = (nickname: string, coins: number) => ({ userId: nickname, uniqueId: nickname, nickname, avatar: "", coins, gifts: 1 });
    p.send(overlayMsg("leaderboard", { session: [donor("Ana", 5)], day: [donor("Luis", 900), donor("Eva", 10)], all: [] }));
    expect(p.doc.getElementById("title")?.textContent).toBe("Hoy");
    const rows = p.doc.querySelectorAll("#rows .row");
    expect(rows).toHaveLength(1);
    expect(rows[0]?.textContent).toContain("Luis");
  });

  it("barra de meta: usa la primera meta o la elegida", () => {
    const p = loadTemplate("barra-meta");
    p.send(defaults("barra-meta"));
    const goal = (id: string, current: number) => ({ id, name: id, kind: "coins", current, target: 100, percent: current, reachedCount: 0 });
    p.send(overlayMsg("goals", { goals: [goal("a", 40), goal("b", 100)] }));
    expect((p.doc.getElementById("fill") as HTMLElement).style.width).toBe("40%");
    p.send(defaults("barra-meta", { goalId: "b" }));
    expect((p.doc.getElementById("fill") as HTMLElement).style.width).toBe("100%");
    expect(p.doc.getElementById("wrap")?.classList.contains("done")).toBe(true);
  });

  describe("árbol de donadores", () => {
    it("cada donador nuevo es una esfera, se guarda en el estado y el árbol se enciende", () => {
      vi.useFakeTimers();
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { lightAt: 2 }));
      p.send(stateMsg(null));
      p.send(eventMsg(gift("Rosa", 1, 1, "", { uniqueId: "ana", nickname: "Ana" })));
      p.send(eventMsg(gift("Rosa", 1, 5, "", { uniqueId: "ana", nickname: "Ana" })));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(1);
      expect(p.doc.getElementById("stage")?.classList.contains("lit")).toBe(false);
      p.send(eventMsg(gift("León", 29999, 1, "", { uniqueId: "luis", nickname: "Luis" })));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(2);
      expect(p.doc.getElementById("stage")?.classList.contains("lit")).toBe(true);

      vi.advanceTimersByTime(1000);
      const saved = sent(p).filter((m) => m.type === "state").at(-1)?.data as { balls: { id: string; coins: number }[] };
      expect(saved.balls.map((b) => [b.id, b.coins])).toEqual([["ana", 6], ["luis", 29999]]);
    });

    it("al recargar recupera las esferas guardadas y no repite las del historial", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores"));
      p.send(stateMsg({ balls: [{ id: "ana", name: "Ana", avatar: "", coins: 5 }] }));
      p.send(historyMsg([gift("Rosa", 1, 1, "", { uniqueId: "eva", nickname: "Eva" })]));
      const balls = p.doc.querySelectorAll(".ball");
      expect(balls).toHaveLength(1);
      expect(p.doc.querySelector(".name")?.textContent).toBe("Ana");
    });

    it("se enciende al completar la meta elegida y se vacía al reiniciar el estado", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { lightAt: 0, goalId: "navidad" }));
      p.send(stateMsg({ balls: [{ id: "ana", name: "Ana", avatar: "", coins: 5 }] }));
      const stage = p.doc.getElementById("stage");
      p.send(overlayMsg("goals", { goals: [{ id: "navidad", name: "Navidad", kind: "coins", current: 100, target: 100, percent: 100, reachedCount: 1 }] }));
      expect(stage?.classList.contains("lit")).toBe(true);
      p.send({ type: "reset" });
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(0);
    });
  });
});
