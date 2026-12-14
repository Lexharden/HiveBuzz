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

  it("en inglés traducen los textos de fábrica pero respetan los que cambió el usuario", () => {
    const basic = loadTemplate("basico", { query: "?lang=en" });
    basic.send(defaults("basico"));
    basic.send(eventMsg(simple("follow", { nickname: "Eva" })));
    expect(basic.doc.querySelector(".item")?.textContent).toContain("followed you");

    const list = loadTemplate("lista-donadores", { query: "?lang=en" });
    list.send(defaults("lista-donadores"));
    expect(list.doc.getElementById("title")?.textContent).toBe("Top donors");
    list.send(defaults("lista-donadores", { title: "Mis reyes" }));
    expect(list.doc.getElementById("title")?.textContent).toBe("Mis reyes");

    const tree = loadTemplate("arbol-donadores", { query: "?lang=en" });
    tree.send(defaults("arbol-donadores", { lightAt: 1 }));
    tree.send(stateMsg(null));
    tree.send(eventMsg(gift("Rose", 1, 1, "", { uniqueId: "ana", nickname: "Ana" })));
    expect(tree.doc.getElementById("title")?.textContent).toBe("Decorate the tree!");
    expect(tree.doc.getElementById("toast")?.textContent).toBe("Ana decorated the tree");
    expect(tree.doc.getElementById("meter-label")?.textContent).toBe("Tree lit! Thank you all");
  });

  describe("árbol de donadores", () => {
    const lit = (p: Page) => p.doc.getElementById("stage")?.classList.contains("lit");

    it("cada donador nuevo es una esfera, se guarda en el estado y el árbol se enciende", () => {
      vi.useFakeTimers();
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { lightAt: 2 }));
      p.send(stateMsg(null));
      // `coins` ya es el total del regalo (precio × cantidad).
      p.send(eventMsg(gift("Rosa", 1, 1, "", { uniqueId: "ana", nickname: "Ana" })));
      p.send(eventMsg(gift("Rosa", 5, 5, "", { uniqueId: "ana", nickname: "Ana" })));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(1);
      expect(lit(p)).toBe(false);
      expect(p.doc.getElementById("meter-label")?.textContent).toBe("1 / 2");
      p.send(eventMsg(gift("León", 29999, 1, "", { uniqueId: "luis", nickname: "Luis" })));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(2);
      expect(lit(p)).toBe(true);
      expect(p.doc.querySelectorAll(".spark").length).toBeGreaterThan(0);
      expect(p.doc.getElementById("meter-label")?.textContent).toBe("¡Árbol encendido! Gracias a todos");
      expect(p.doc.getElementById("toast")?.textContent).toBe("Luis decoró el árbol");

      vi.advanceTimersByTime(1000);
      const saved = sent(p).filter((m) => m.type === "state").at(-1)?.data as { balls: { id: string; coins: number }[] };
      expect(saved.balls.map((b) => [b.id, b.coins])).toEqual([["ana", 6], ["luis", 29999]]);
    });

    it("los que más donan dejan una caja con su nombre (la más grande, en el centro)", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { boxes: 2 }));
      p.send(stateMsg({ balls: [
        { id: "a", name: "Ana", avatar: "", coins: 50 },
        { id: "b", name: "<img src=x onerror=alert(1)>", avatar: "", coins: 900 },
        { id: "c", name: "Eva", avatar: "", coins: 10 },
      ] }));
      const boxes = p.doc.querySelectorAll(".gift-box");
      expect(boxes).toHaveLength(2);
      const first = p.doc.querySelector('.gift-box[data-rank="1"]');
      expect(first?.querySelector(".box-name")?.textContent).toBe("<img src=x onerror=alert(1)>");
      expect(first?.querySelector(".box-coins")?.textContent).toBe(new Intl.NumberFormat("es").format(900));
      expect(p.doc.querySelector(".gift-box img")).toBeNull();
      expect(p.doc.querySelector('.gift-box[data-rank="2"] .box-name')?.textContent).toBe("Ana");
      p.send(defaults("arbol-donadores", { boxes: 0 }));
      expect(p.doc.querySelectorAll(".gift-box")).toHaveLength(0);
    });

    it("al recargar recupera las esferas guardadas y no repite las del historial", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { showNames: true }));
      p.send(stateMsg({ balls: [{ id: "ana", name: "Ana", avatar: "", coins: 5 }] }));
      p.send(historyMsg([gift("Rosa", 1, 1, "", { uniqueId: "eva", nickname: "Eva" })]));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(1);
      expect(p.doc.querySelector(".ornament .name")?.textContent).toBe("Ana");
      expect(p.doc.querySelector(".gift-box .box-name")?.textContent).toBe("Ana");
    });

    it("la estrella, las esferas y el árbol cambian de estilo con los ajustes", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { starStyle: "snowflake", ballStyle: "glossy", treeStyle: "snowy" }));
      p.send(stateMsg({ balls: [{ id: "ana", name: "ana", avatar: "https://p16-sign.tiktokcdn.com/a.jpg", coins: 5 }] }));
      expect(p.doc.getElementById("star")?.getAttribute("data-style")).toBe("snowflake");
      expect(p.doc.querySelector(".ball.glossy .initial")?.textContent).toBe("A");
      expect(p.doc.querySelector(".ball img")).toBeNull();
      p.send(defaults("arbol-donadores", { starStyle: "none", ballStyle: "avatar", snow: 10, scale: 150 }));
      expect(p.doc.getElementById("star")).toBeNull();
      expect(p.doc.querySelector(".ball.avatar img")?.getAttribute("src")).toBe("https://p16-sign.tiktokcdn.com/a.jpg");
      expect(p.doc.querySelectorAll(".flake")).toHaveLength(10);
      expect(p.doc.documentElement.style.getPropertyValue("--k")).toBe("1.5");
    });

    it("se enciende al completar la meta elegida y se vacía al reiniciar el estado", () => {
      const p = loadTemplate("arbol-donadores");
      p.send(defaults("arbol-donadores", { lightAt: 0, goalId: "navidad" }));
      p.send(stateMsg({ balls: [{ id: "ana", name: "Ana", avatar: "", coins: 5 }] }));
      const goal = (current: number) => ({ goals: [{ id: "navidad", name: "Navidad", kind: "coins", current, target: 100, percent: current, reachedCount: 0 }] });
      p.send(overlayMsg("goals", goal(40)));
      expect(lit(p)).toBe(false);
      expect(p.doc.getElementById("meter-label")?.textContent).toBe("Navidad · 40 / 100");
      p.send(overlayMsg("goals", goal(100)));
      expect(lit(p)).toBe(true);
      p.send({ type: "reset" });
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(0);
      expect(p.doc.querySelectorAll(".gift-box")).toHaveLength(0);
    });

    it("en la vista previa muestra donadores de ejemplo mientras está vacío", () => {
      const p = loadTemplate("arbol-donadores", { query: "?preview=1" });
      p.send(defaults("arbol-donadores"));
      p.send(stateMsg(null));
      expect(p.doc.querySelectorAll(".ball").length).toBeGreaterThan(5);
      expect(sent(p).some((m) => m.type === "state")).toBe(false);
      p.send(eventMsg(gift("Rosa", 1, 1, "", { uniqueId: "ana", nickname: "Ana" })));
      expect(p.doc.querySelectorAll(".ball")).toHaveLength(1);
    });
  });

  describe("lluvia de regalos 3D (lógica; la escena WebGL no corre en jsdom)", () => {
    type Drop = { count: number; color: string };
    const bridge = (p: Page) => (p.win as unknown as { Hive3D: { pending: Drop[]; drop: ((d: Drop) => void) | null } }).Hive3D;

    it("cada regalo pide piezas según sus monedas, con tope por regalo, y nombra a quien lo envió", () => {
      const p = loadTemplate("regalos-3d");
      p.send(defaults("regalos-3d", { coinsPerPiece: 10, maxPerEvent: 5 }));
      p.send(eventMsg(gift("Rosa", 1, 1, "", { nickname: "<b>Ana</b>" })));
      p.send(eventMsg(gift("León", 29999, 1)));
      p.send(eventMsg(gift("Dona", 30, 3)));
      expect(bridge(p).pending).toEqual([
        { count: 1, color: "#ffc113" },
        { count: 5, color: "#ffc113" },
        { count: 3, color: "#ffc113" },
      ]);
      expect(p.doc.querySelectorAll("#names .name")).toHaveLength(3);
      expect(p.doc.querySelector("#names .who")?.textContent).toBe("<b>Ana</b>");
      expect(p.doc.querySelector("#names b")).toBeNull();
    });

    it("follows con su color o nada si se desactivan; el historial no hace llover", () => {
      const p = loadTemplate("regalos-3d");
      p.send(defaults("regalos-3d", { showNames: false }));
      p.send(historyMsg([gift("Rosa", 1)]));
      p.send(eventMsg(simple("follow")));
      p.send(defaults("regalos-3d", { onFollow: false }));
      p.send(eventMsg(simple("subscribe")));
      expect(bridge(p).pending).toEqual([{ count: 1, color: "#7dd3fc" }]);
      expect(p.doc.querySelectorAll("#names .name")).toHaveLength(0);
    });

    it("mientras la escena no carga no guarda más piezas de las que caben; cuando carga se las entrega", () => {
      const p = loadTemplate("regalos-3d");
      p.send(defaults("regalos-3d", { coinsPerPiece: 1, maxPerEvent: 200, maxPieces: 50 }));
      for (let i = 0; i < 5; i++) p.send(eventMsg(gift("Rosa", 20)));
      const total = bridge(p).pending.reduce((n, d) => n + d.count, 0);
      expect(total).toBeGreaterThan(0);
      expect(total).toBeLessThanOrEqual(50);
      const got: Drop[] = [];
      bridge(p).drop = (d) => got.push(d);
      p.send(eventMsg(gift("Rosa", 3)));
      expect(got).toEqual([{ count: 3, color: "#ffc113" }]);
    });
  });
});

