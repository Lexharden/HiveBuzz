// Núcleo común de los overlays de HiveBuzz. Se inyecta en cada página (no es un archivo aparte)
// para que cada overlay siga siendo una página independiente con su propia URL.
//
// También es el SDK de los overlays personalizados (`/sdk/v1/hivebuzz.js` en su servidor): allí la página vive en
// `/o/<token>/`, su configuración llega por el canal `config`, no se le aplica el estilo común y tiene estado propio
// (`HB.state`). Lo público de este archivo para los creadores es un contrato: ver `overlays/sdk/hivebuzz.d.ts`.
//
// Reglas de seguridad: todo texto que viene de TikTok se inserta con `textContent`, nunca como HTML;
// las imágenes remotas solo se aceptan por HTTPS.
window.HB = (function () {
  "use strict";

  var params = new URLSearchParams(location.search);
  // Overlay personalizado: el token va en la ruta (`/o/<token>/…`), no en la query.
  var customMatch = /^\/o\/([0-9a-f]{64})\//i.exec(location.pathname);
  var custom = !!customMatch;
  var token = custom ? customMatch[1] : (params.get("token") || "");
  var preview = params.get("preview") === "1";

  // Textos de los overlays. El idioma se elige con `?lang=` (por defecto español); añadir otro idioma
  // es añadir otro diccionario aquí.
  var dictionaries = {
    es: {
      "ev.gift": "envió {count}× {name}",
      "ev.follow": "empezó a seguirte",
      "ev.share": "compartió el LIVE",
      "ev.subscribe": "se suscribió",
      "ev.emote": "envió un emote",
      "ev.join": "entró al LIVE",
      "ev.like": "dio {count} likes",
      "ev.liveEnd": "El LIVE terminó",
      "coins": "monedas",
      "bits": "bits",
      "mod": "Moderador",
      "sub": "Suscriptor",
      "np.playing": "Sonando ahora",
      "np.paused": "En pausa",
      "np.requestedBy": "Pedida por {user}",
      "poll.votes": "{n} votos",
      "poll.ended": "Finalizada",
      "jar.estimate": "estimado",
      "jar.needGoal": "Crea una meta de monedas para llenar el jarrón."
    },
    en: {
      "ev.gift": "sent {count}× {name}",
      "ev.follow": "started following you",
      "ev.share": "shared the LIVE",
      "ev.subscribe": "subscribed",
      "ev.emote": "sent an emote",
      "ev.join": "joined the LIVE",
      "ev.like": "sent {count} likes",
      "ev.liveEnd": "The LIVE has ended",
      "coins": "coins",
      "bits": "bits",
      "mod": "Moderator",
      "sub": "Subscriber",
      "np.playing": "Now playing",
      "np.paused": "Paused",
      "np.requestedBy": "Requested by {user}",
      "poll.votes": "{n} votes",
      "poll.ended": "Finished",
      "jar.estimate": "estimated",
      "jar.needGoal": "Create a coins goal to fill the jar."
    }
  };
  var lang = dictionaries[params.get("lang")] ? params.get("lang") : "es";

  function t(key, vars) {
    var s = (dictionaries[lang] && dictionaries[lang][key]) || dictionaries.es[key] || key;
    if (vars) Object.keys(vars).forEach(function (k) { s = s.split("{" + k + "}").join(String(vars[k])); });
    return s;
  }

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined && text !== null) e.textContent = String(text);
    return e;
  }

  /** Nombre de la moneda del evento: bits en Twitch, monedas en TikTok. */
  function coinsLabel(ev) { return t(ev && ev.platform === "twitch" ? "bits" : "coins"); }

  /** Insignia con la plataforma de origen (texto fijo con textContent; la clase sale de una lista cerrada). */
  function platformBadge(ev) {
    var p = ev && ev.platform === "twitch" ? "twitch" : "tiktok";
    return el("span", "hb-platform " + p, p === "twitch" ? "Twitch" : "TikTok");
  }

  function isHttps(u) { return typeof u === "string" && /^https:\/\//.test(u); }
  function isLocalMedia(u) { return typeof u === "string" && /^\/media\/[A-Za-z0-9._-]+$/.test(u); }
  function fmt(n) { return new Intl.NumberFormat(lang).format(Number(n) || 0); }
  function clamp(n, lo, hi) { return Math.min(Math.max(n, lo), hi); }

  /** Imagen remota segura (HTTPS, sin referrer). Devuelve null si la URL no es válida. */
  function img(url, cls) {
    if (!isHttps(url)) return null;
    var i = el("img", cls);
    i.referrerPolicy = "no-referrer";
    i.alt = "";
    i.src = url;
    i.onerror = function () { i.remove(); };
    return i;
  }

  /** Color estable por usuario (el mismo usuario siempre tiene el mismo tono). */
  function userColor(id) {
    var h = 0, s = String(id || "");
    for (var k = 0; k < s.length; k++) h = (h * 31 + s.charCodeAt(k)) >>> 0;
    return "hsl(" + (h % 360) + ", 70%, 65%)";
  }

  function hexToRgba(hex, alphaPct) {
    var m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || "");
    if (!m) return "rgba(20,20,24,0.82)";
    return "rgba(" + parseInt(m[1], 16) + "," + parseInt(m[2], 16) + "," + parseInt(m[3], 16) + "," + clamp(alphaPct, 0, 100) / 100 + ")";
  }

  /** Traduce la configuración validada a variables CSS (estilo común de todos los overlays). */
  function applyStyle(cfg) {
    var r = document.documentElement.style;
    if (cfg.fontFamily) r.setProperty("--hb-font", '"' + cfg.fontFamily + '", system-ui, sans-serif');
    if (cfg.fontSize) r.setProperty("--hb-size", cfg.fontSize + "px");
    if (cfg.textColor) r.setProperty("--hb-fg", cfg.textColor);
    if (cfg.accentColor) r.setProperty("--hb-accent", cfg.accentColor);
    if (cfg.backgroundColor) r.setProperty("--hb-bg", hexToRgba(cfg.backgroundColor, cfg.backgroundOpacity));
    if (cfg.borderRadius !== undefined) r.setProperty("--hb-radius", cfg.borderRadius + "px");
    if (cfg.margin !== undefined) r.setProperty("--hb-margin", cfg.margin + "px");
    if (cfg.scale) r.setProperty("--hb-scale", String(cfg.scale / 100));
    if (cfg.anchor) document.body.setAttribute("data-anchor", cfg.anchor);
    if (typeof cfg.customCss === "string") applyCustomCss(cfg.customCss);
  }

  /**
   * CSS propio del usuario (ajuste «CSS personalizado»). Va como texto de un `<style>` (nunca como HTML) y al final
   * de `<head>`, para ganar al estilo de fábrica con la misma especificidad.
   */
  function applyCustomCss(css) {
    var style = document.getElementById("hb-custom-css");
    if (!style) {
      style = document.createElement("style");
      style.id = "hb-custom-css";
    }
    style.textContent = css;
    document.head.appendChild(style);
  }

  /** Declara las fuentes de la biblioteca (canal «fonts»). Se valida cada nombre: nunca debe colarse CSS. */
  function loadFonts(data) {
    var style = document.getElementById("hb-fonts");
    if (!style) {
      style = document.createElement("style");
      style.id = "hb-fonts";
      document.head.appendChild(style);
    }
    var css = "";
    (data && Array.isArray(data.faces) ? data.faces : []).forEach(function (f) {
      if (!f || typeof f.family !== "string" || typeof f.file !== "string") return;
      if (!/^[^"'\\;:{}()<>\/\r\n]{1,40}$/.test(f.family) || !/^[A-Za-z0-9._-]{1,100}$/.test(f.file)) return;
      css += '@font-face{font-family:"' + f.family + '";font-weight:' + ((f.weight | 0) || 400) +
        ';font-display:swap;src:url("/fonts/' + f.file + "?token=" + encodeURIComponent(token) + '");}\n';
    });
    style.textContent = css;
  }

  /**
   * Marca un elemento con datos del evento para el CSS personalizado: `data-type`, `data-platform`, `data-user`
   * (@usuario en minúsculas), `data-mod`/`data-sub` si lo es y `data-gift` (nombre del regalo). Van como atributos,
   * nunca como HTML, así que el texto de los usuarios no puede inyectar nada.
   */
  function mark(node, ev) {
    if (!node || !ev) return node;
    node.setAttribute("data-type", String(ev.type || ""));
    node.setAttribute("data-platform", String(ev.platform || ""));
    var u = ev.user || {};
    if (u.uniqueId) node.setAttribute("data-user", String(u.uniqueId).toLowerCase());
    if (u.isModerator) node.setAttribute("data-mod", "");
    if (u.isSubscriber) node.setAttribute("data-sub", "");
    if (ev.gift && ev.gift.name) node.setAttribute("data-gift", String(ev.gift.name));
    return node;
  }

  /** Quita los elementos más viejos para no pasar de `max`. */
  function trim(container, max) {
    while (container.children.length > max) {
      var oldest = container.firstChild;
      if (!oldest) break;
      container.removeChild(oldest);
    }
  }

  /** Programa el desvanecimiento y la retirada de un elemento (0 = no desaparece). */
  function expireAfter(node, seconds) {
    if (!seconds || seconds <= 0) return;
    setTimeout(function () {
      node.classList.add("hb-out");
      setTimeout(function () { node.remove(); }, 700);
    }, seconds * 1000);
  }

  /**
   * Conecta con HiveBuzz y entrega: configuración (`onConfig`), eventos (`onEvent(ev, replay)`) y
   * mensajes de otros canales (`onOverlay(channel, data)`). Reconecta solo con espera creciente.
   */
  var socket = null;

  // ---- Estado propio de un overlay personalizado (lo guarda HiveBuzz; sobrevive a recargas y reinicios) ----
  var stateValue = null;
  /** Hay un cambio del estado sin enviar: mientras tanto no se acepta el que llegue del servidor (sería viejo). */
  var stateDirty = false;
  var stateTimer = null;
  /** Un envío por HTTP en curso: el siguiente espera a que acabe (así nunca llega uno viejo después de uno nuevo). */
  var stateSending = false;
  /** Sube con cada «Reiniciar estado»: un envío que empezó antes ya no cuenta (ni se reintenta). */
  var stateGen = 0;
  /** Un mensaje del WebSocket admite hasta 16 MB: un estado más grande se envía por HTTP. */
  var STATE_WS_MAX = 15 * 1024 * 1024;
  var customBase = custom ? "/o/" + token + "/" : null;
  function byteLength(text) {
    // Cota superior barata (UTF-16 → UTF-8 nunca pasa de 3 bytes por unidad); solo se mide de verdad si hace falta.
    if (text.length * 3 <= STATE_WS_MAX) return text.length;
    return new Blob([text]).size;
  }
  function scheduleState(ms) {
    if (!stateTimer) stateTimer = setTimeout(flushState, ms);
  }
  function flushState() {
    stateTimer = null;
    if (!stateDirty || stateSending) return;
    var text = JSON.stringify(stateValue);
    if (byteLength(text) > STATE_WS_MAX) {
      stateSending = true;
      stateDirty = false;
      var gen = stateGen;
      var failed = false;
      fetch(customBase + "__state", { method: "PUT", headers: { "Content-Type": "application/json" }, body: text })
        .then(function (r) { if (!r.ok) throw new Error(String(r.status)); })
        .catch(function () { failed = true; })
        .then(function () {
          stateSending = false;
          // Se reinició mientras tanto: lo enviado era el estado viejo (el servidor ya lo rechaza); no se reintenta.
          if (failed && gen === stateGen) stateDirty = true;
          // Fallo: se reintenta con calma. Cambios hechos mientras tanto: se envían enseguida.
          if (stateDirty) scheduleState(failed ? 5000 : 500);
        });
      return;
    }
    if (!socket || socket.readyState !== 1) return;
    try {
      socket.send(JSON.stringify({ type: "state", data: stateValue }));
      stateDirty = false;
    } catch (e) { /* se reintenta al reconectar */ }
  }
  var state = {
    /** Último estado conocido (o `null`). Llega al conectar, antes de cualquier evento: ver `onState`. */
    get: function () { return stateValue; },
    /**
     * Guarda el estado (un objeto JSON, sin límite práctico). Se agrupa: varias llamadas seguidas son un solo envío.
     * Para archivos o datos muy grandes es mejor `HB.files`.
     */
    set: function (obj) {
      if (!custom || !obj || typeof obj !== "object" || Array.isArray(obj)) return false;
      stateValue = obj;
      stateDirty = true;
      scheduleState(500);
      return true;
    }
  };

  // ---- Archivos propios de un overlay personalizado (`HB.files`) ----
  function fileUrl(name) {
    if (!custom) throw new Error("HB.files solo existe en los overlays personalizados");
    return customBase + "__files/" + encodeURIComponent(String(name));
  }
  function httpFail(r) {
    return r.text().then(function (t) { throw new Error("HB.files: " + r.status + (t ? " " + t : "")); });
  }
  var files = {
    /** Lista los archivos guardados: `[{ name, size, modifiedMs }]`. */
    list: function () {
      if (!custom) return Promise.reject(new Error("HB.files solo existe en los overlays personalizados"));
      return fetch(customBase + "__files/").then(function (r) { return r.ok ? r.json() : httpFail(r); });
    },
    /**
     * Guarda (o sustituye) un archivo. `data`: Blob/File, ArrayBuffer, texto, o cualquier otro valor (se guarda como JSON).
     * El nombre es una sola parte con una extensión de las permitidas (p. ej. `partida.json`, `foto.png`).
     */
    put: function (name, data) {
      var body = data instanceof Blob || data instanceof ArrayBuffer || ArrayBuffer.isView(data) || typeof data === "string" ? data : JSON.stringify(data);
      return fetch(fileUrl(name), { method: "PUT", body: body }).then(function (r) { return r.ok ? undefined : httpFail(r); });
    },
    /** El archivo como Blob, o `null` si no existe. */
    get: function (name) {
      return fetch(fileUrl(name)).then(function (r) { return r.status === 404 ? null : r.ok ? r.blob() : httpFail(r); });
    },
    /** El archivo como texto, o `null`. */
    text: function (name) {
      return fetch(fileUrl(name)).then(function (r) { return r.status === 404 ? null : r.ok ? r.text() : httpFail(r); });
    },
    /** El archivo leído como JSON, o `null`. */
    json: function (name) {
      return fetch(fileUrl(name)).then(function (r) { return r.status === 404 ? null : r.ok ? r.json() : httpFail(r); });
    },
    /** URL para usar el archivo directamente (`<img src>`, `new Audio(...)`, `fetch`...). */
    url: fileUrl,
    /** Borra el archivo. `false` si no existía. */
    remove: function (name) {
      return fetch(fileUrl(name), { method: "DELETE" }).then(function (r) { return r.status === 404 ? false : r.ok ? true : httpFail(r); });
    }
  };
  files["delete"] = files.remove;

  /** URL del archivo elegido en un ajuste de tipo `file` (su valor en la configuración); `null` si no hay ninguno. */
  function asset(value) {
    if (!custom || typeof value !== "string" || !value) return null;
    return customBase + "__assets/" + encodeURIComponent(value);
  }

  /** Avisa a HiveBuzz de que el overlay ya está mostrando la alerta `id` (para sincronizar su sonido). */
  function shown(id) {
    if (!id || !socket || socket.readyState !== 1) return;
    try { socket.send(JSON.stringify({ type: "shown", id: id })); } catch (e) { /* sin conexión: el sonido sale por tiempo */ }
  }

  function start(opts) {
    var root = document.getElementById("hb-root");
    if (preview) document.body.classList.add("hb-preview");
    var dot = document.getElementById("hb-dot");
    var delay = 1000;
    var configChannel = custom ? "config" : "config:" + opts.id;
    var firstConfig = true;
    var firstState = true;
    // El servidor reenvía el historial en cada conexión: lo ya mostrado no se repite al reconectar.
    var seen = {};
    var seenOrder = [];
    function deliver(ev, replay) {
      if (!opts.onEvent || !ev) return;
      if (typeof ev.id === "string" && ev.id) {
        if (seen[ev.id]) return;
        seen[ev.id] = true;
        seenOrder.push(ev.id);
        if (seenOrder.length > 1000) delete seen[seenOrder.shift()];
      }
      opts.onEvent(ev, replay);
    }

    function connect() {
      var proto = location.protocol === "https:" ? "wss:" : "ws:";
      var path = custom ? "/o/" + token + "/ws" : "/ws?token=" + encodeURIComponent(token);
      var ws = new WebSocket(proto + "//" + location.host + path);
      socket = ws;
      ws.onopen = function () { delay = 1000; if (dot) dot.classList.remove("show"); flushState(); };
      ws.onmessage = function (m) {
        var msg;
        try { msg = JSON.parse(m.data); } catch (e) { return; }
        try {
          if (msg.type === "overlay") {
            if (msg.channel === configChannel && msg.data) {
              // Los integrados, y sus copias como overlay personalizado (que conservan `id`), usan el estilo común.
              if (!custom || opts.id) applyStyle(msg.data);
              if (opts.onConfig) opts.onConfig(msg.data, firstConfig);
              firstConfig = false;
            } else if (msg.channel === "fonts") {
              loadFonts(msg.data);
            } else if (opts.onOverlay) {
              opts.onOverlay(msg.channel, msg.data);
            }
          } else if (msg.type === "state" && custom) {
            if (!stateDirty && !stateSending) stateValue = msg.data && typeof msg.data === "object" ? msg.data : null;
            if (opts.onState) opts.onState(stateValue, firstState);
            firstState = false;
          } else if (msg.type === "reload" && custom) {
            location.reload();
          } else if (msg.type === "reset" && custom) {
            stateValue = null;
            stateDirty = false;
            stateGen++;
            if (stateTimer) { clearTimeout(stateTimer); stateTimer = null; }
            if (opts.onReset) opts.onReset(); else location.reload();
          } else if (msg.type === "history") {
            if (Array.isArray(msg.events)) msg.events.forEach(function (e) { deliver(e, true); });
          } else if (msg.type === "event") {
            deliver(msg.event, false);
          }
        } catch (e) { /* un mensaje raro no debe tumbar el overlay */ }
      };
      ws.onclose = function () {
        if (dot) dot.classList.add("show");
        setTimeout(connect, delay);
        delay = Math.min(delay * 2, 15000);
      };
      ws.onerror = function () { ws.close(); };
    }
    connect();
    return { root: root };
  }

  return {
    params: params, token: token, preview: preview, custom: custom, state: state, files: files, asset: asset,
    t: t, el: el, img: img, coinsLabel: coinsLabel, platformBadge: platformBadge, isHttps: isHttps, isLocalMedia: isLocalMedia,
    fmt: fmt, clamp: clamp, userColor: userColor, trim: trim, expireAfter: expireAfter, mark: mark,
    applyStyle: applyStyle, start: start, shown: shown
  };
})();
