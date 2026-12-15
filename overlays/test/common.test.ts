import { describe, expect, it } from "vitest";
import { chat, config, eventMsg, FakeSocket, historyMsg, load, overlayMsg } from "./harness";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

describe("núcleo común", () => {
  it("abre el WebSocket con el token de la URL", () => {
    const p = load("feed");
    expect(p.socket.url).toBe("ws://127.0.0.1:17890/ws?token=tok");
  });

  it("aplica la configuración como variables CSS y posición", () => {
    const p = load("feed");
    p.send(
      config("feed", {
        fontFamily: "Verdana",
        fontSize: 22,
        textColor: "#112233",
        accentColor: "#ff0000",
        backgroundColor: "#000000",
        backgroundOpacity: 50,
        borderRadius: 4,
        margin: 30,
        scale: 150,
        anchor: "top-right",
        maxItems: 5,
      }),
    );
    const style = p.doc.documentElement.style;
    expect(style.getPropertyValue("--hb-font")).toContain("Verdana");
    expect(style.getPropertyValue("--hb-size")).toBe("22px");
    expect(style.getPropertyValue("--hb-fg")).toBe("#112233");
    expect(style.getPropertyValue("--hb-accent")).toBe("#ff0000");
    expect(style.getPropertyValue("--hb-bg")).toBe("rgba(0,0,0,0.5)");
    expect(style.getPropertyValue("--hb-radius")).toBe("4px");
    expect(style.getPropertyValue("--hb-margin")).toBe("30px");
    expect(style.getPropertyValue("--hb-scale")).toBe("1.5");
    expect(p.doc.body.getAttribute("data-anchor")).toBe("top-right");
  });

  it("aplica el CSS personalizado como texto, después del estilo de fábrica, y lo cambia o lo quita", () => {
    const p = load("chat");
    expect(p.doc.getElementById("hb-custom-css")).toBeNull();
    const css = ".hb-card { border-left: 0 } </style><script>window.pwned = 1</script>";
    p.send(config("chat", { customCss: css }));
    const style = p.doc.getElementById("hb-custom-css");
    expect(style?.textContent).toBe(css);
    expect(p.doc.head.lastElementChild).toBe(style);
    expect((p.win as unknown as { pwned?: number }).pwned).toBeUndefined();

    p.send(config("chat", { customCss: ".hb-who { color: red }" }));
    expect(p.doc.querySelectorAll("#hb-custom-css")).toHaveLength(1);
    expect(p.doc.getElementById("hb-custom-css")?.textContent).toBe(".hb-who { color: red }");
    p.send(config("chat", { customCss: "" }));
    expect(p.doc.getElementById("hb-custom-css")?.textContent).toBe("");
  });

  it("las tarjetas llevan datos del evento para el CSS (como atributos, no como HTML)", () => {
    const p = load("chat");
    p.send(config("chat", {}));
    p.send(eventMsg(chat("hola", { uniqueId: "Ana_Mod", isModerator: true })));
    const card = p.doc.querySelector(".hb-card") as HTMLElement;
    expect(card.getAttribute("data-type")).toBe("chat");
    expect(card.getAttribute("data-user")).toBe("ana_mod");
    expect(card.hasAttribute("data-mod")).toBe(true);
    expect(card.hasAttribute("data-sub")).toBe(false);
    expect(p.doc.querySelector('.hb-card[data-user="ana_mod"][data-mod]')).toBe(card);
  });

  it("el CSS personalizado gana al de fábrica", () => {
    const p = load("chat");
    p.send(config("chat", { customCss: ".hb-card { padding: 21px; }" }));
    p.send(eventMsg(chat("hola")));
    const card = p.doc.querySelector(".hb-card") as HTMLElement;
    expect(p.win.getComputedStyle(card).padding).toBe("21px");
  });

  it("solo hace caso a la configuración de su propio overlay", () => {
    const p = load("feed");
    p.send(config("chat", { fontSize: 99, anchor: "center" }));
    expect(p.doc.documentElement.style.getPropertyValue("--hb-size")).toBe("");
    expect(p.doc.body.getAttribute("data-anchor")).toBe("bottom-left");
  });

  it("un mensaje ilegible o raro no tumba el overlay", () => {
    const p = load("chat");
    p.sendRaw("esto no es json");
    p.sendRaw("null");
    p.sendRaw('{"type":"event"}');
    p.sendRaw('{"type":"event","event":{"type":"chat"}}');
    p.sendRaw('{"type":"history","events":"no-es-array"}');
    p.send(eventMsg(chat("sigo vivo")));
    expect(p.root.textContent).toContain("sigo vivo");
  });

  it("muestra el punto rojo sin conexión y reconecta con espera creciente", async () => {
    const p = load("feed");
    const dot = p.doc.getElementById("hb-dot");
    expect(dot?.classList.contains("show")).toBe(false);
    p.socket.close();
    expect(dot?.classList.contains("show")).toBe(true);
    expect(FakeSocket.instances).toHaveLength(1);
    await sleep(1_100); // primera espera: 1 s
    expect(FakeSocket.instances).toHaveLength(2);
    FakeSocket.instances[1]?.onopen?.();
    expect(dot?.classList.contains("show")).toBe(false);
    p.win.close();
  });

  it("el historial se entrega como repetición (sin animación de entrada)", () => {
    const p = load("chat");
    p.send(config("chat", { maxMessages: 10, hideCommands: true, showAvatar: false }));
    p.send(historyMsg([chat("viejo"), chat("viejo 2")]));
    p.send(eventMsg(chat("nuevo")));
    const cards = [...p.root.querySelectorAll<HTMLElement>(".hb-card")];
    expect(cards).toHaveLength(3);
    expect(cards[0]?.style.animation).toBe("none");
    expect(cards[2]?.style.animation).toBe("");
  });

  it("al reconectar, el historial repetido no duplica lo ya mostrado", () => {
    const p = load("chat");
    p.send(config("chat", { maxMessages: 10, hideCommands: true, showAvatar: false }));
    const a = chat("uno");
    const b = chat("dos");
    p.send(historyMsg([a]));
    p.send(eventMsg(b));
    // Nueva conexión: el servidor vuelve a mandar el historial (que ya incluye «dos»).
    p.send(historyMsg([a, b]));
    expect(p.root.querySelectorAll(".hb-card")).toHaveLength(2);
  });

  it("modo vista previa: añade la cuadrícula de fondo", () => {
    const p = load("feed", { query: "&preview=1" });
    expect(p.doc.body.classList.contains("hb-preview")).toBe(true);
  });

  it("el idioma por defecto es español y un idioma desconocido cae en español", () => {
    const p = load("feed");
    const HB = (p.win as unknown as { HB: { t: (k: string, v?: Record<string, unknown>) => string } }).HB;
    expect(HB.t("ev.gift", { count: 3, name: "Rose" })).toBe("envió 3× Rose");
    expect(HB.t("clave.inexistente")).toBe("clave.inexistente");
    const q = load("feed", { query: "&lang=xx" });
    const HB2 = (q.win as unknown as { HB: { t: (k: string) => string } }).HB;
    expect(HB2.t("ev.follow")).toBe("empezó a seguirte");
  });
});

describe("seguridad de las utilidades", () => {
  it("solo acepta imágenes HTTPS y medios locales con nombre seguro", () => {
    const p = load("feed");
    const HB = (p.win as unknown as { HB: Record<string, (u: unknown) => unknown> }).HB;
    expect(HB.isHttps?.("https://x.com/a.png")).toBe(true);
    for (const bad of ["http://x.com/a.png", "javascript:alert(1)", "data:text/html,x", "//x.com/a.png", "", null, 5]) {
      expect(HB.isHttps?.(bad), String(bad)).toBe(false);
    }
    expect(HB.isLocalMedia?.("/media/abc-123.png")).toBe(true);
    for (const bad of ["/media/../secret", "/media/a/b.png", "http://evil/media/a.png", "/other/a.png", "/media/"]) {
      expect(HB.isLocalMedia?.(bad), bad).toBe(false);
    }
  });

  it("HB.img descarta URLs no HTTPS y se quita sola si la imagen falla", () => {
    const p = load("feed");
    const HB = (p.win as unknown as { HB: { img: (u: string, c: string) => HTMLImageElement | null } }).HB;
    expect(HB.img("javascript:alert(1)", "x")).toBeNull();
    expect(HB.img("http://x.com/a.png", "x")).toBeNull();
    const img = HB.img("https://x.com/a.png", "hb-avatar");
    expect(img?.referrerPolicy).toBe("no-referrer");
    p.root.appendChild(img as HTMLImageElement);
    (img as HTMLImageElement).onerror?.(new p.win.Event("error"));
    expect(p.root.querySelector("img")).toBeNull();
  });
});

describe("fuentes de la biblioteca", () => {
  const face = (family: string, file: string, weight = 400) => ({ family, weight, file });
  const css = (p: ReturnType<typeof load>) => p.doc.getElementById("hb-fonts")?.textContent ?? "";

  it("declara un @font-face por cada fuente publicada, con el token en la URL", () => {
    const p = load("feed");
    p.send(overlayMsg("fonts", { faces: [face("Press Start 2P", "press-start-2p-400.woff2"), face("Press Start 2P", "press-start-2p-700.woff2", 700)] }));
    expect(css(p)).toContain('font-family:"Press Start 2P";font-weight:400');
    expect(css(p)).toContain('font-weight:700');
    expect(css(p)).toContain('url("/fonts/press-start-2p-400.woff2?token=tok")');
    p.win.close();
  });

  it("ignora nombres o archivos que puedan colar CSS", () => {
    const p = load("feed");
    p.send(
      overlayMsg("fonts", {
        faces: [
          face('X"}body{display:none}', "a.woff2"),
          face("Mala;background:url(x)", "a.woff2"),
          face("Buena", "../secreto.woff2"),
          face("Buena", 'a.woff2");}body{x:y'),
          face("Valida", "valida-400.woff2"),
        ],
      }),
    );
    expect(css(p)).not.toContain("display:none");
    expect(css(p)).not.toContain("background:url");
    expect(css(p)).not.toContain("secreto");
    expect(css(p)).toContain("Valida");
    expect(css(p).match(/@font-face/g)?.length).toBe(1);
    p.win.close();
  });

  it("una nueva lista sustituye a la anterior (al borrar una fuente deja de declararse)", () => {
    const p = load("feed");
    p.send(overlayMsg("fonts", { faces: [face("Alpha", "alpha-400.woff2")] }));
    p.send(overlayMsg("fonts", { faces: [] }));
    expect(css(p)).toBe("");
    p.win.close();
  });
});
