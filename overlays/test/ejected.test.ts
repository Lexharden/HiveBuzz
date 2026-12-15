import { describe, expect, it } from "vitest";
import { chat, eventMsg, loadEjected, overlayMsg } from "./harness";

/** En un overlay personalizado la configuración llega por el canal «config» (sin el id del overlay). */
const cfg = (data: Record<string, unknown>) => ({ type: "overlay", channel: "config", data });

describe("copias de overlays integrados como overlay personalizado", () => {
  it("usan la ruta y el token del overlay personalizado", () => {
    const p = loadEjected("chat");
    expect(p.socket.url).toContain("/o/");
    expect(p.socket.url).toContain("/ws");
  });

  it("aplican el estilo común y el CSS personalizado como el original", () => {
    const p = loadEjected("chat");
    p.send(cfg({ accentColor: "#ff0000", anchor: "top-right", fontFamily: "Verdana", customCss: ".hb-card { padding: 21px; }", maxMessages: 5, showAvatar: false }));
    expect(p.doc.documentElement.style.getPropertyValue("--hb-accent")).toBe("#ff0000");
    expect(p.doc.body.getAttribute("data-anchor")).toBe("top-right");
    expect(p.doc.getElementById("hb-custom-css")?.textContent).toBe(".hb-card { padding: 21px; }");
    p.send(eventMsg(chat("hola")));
    const card = p.doc.querySelector(".hb-card") as HTMLElement;
    expect(card.textContent).toContain("hola");
    expect(p.win.getComputedStyle(card).padding).toBe("21px");
  });

  it("reciben su canal público y lo pintan igual", () => {
    const p = loadEjected("leaderboard");
    p.send(cfg({ width: 320, scope: "session", size: 2, title: "Top", showAvatar: false, showCoins: true, medals: true }));
    const e = (nickname: string, coins: number) => ({ userId: nickname, uniqueId: nickname, nickname, avatar: "", coins, gifts: 1 });
    p.send(overlayMsg("leaderboard", { session: [e("Ana", 500), e("Beto", 20), e("Cata", 1)], day: [], all: [] }));
    const rows = p.doc.querySelectorAll(".entry");
    expect(rows).toHaveLength(2);
    expect(rows[0]?.textContent).toContain("Ana");
  });
});
