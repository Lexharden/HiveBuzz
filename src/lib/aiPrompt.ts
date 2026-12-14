// Instrucciones para pedirle un overlay personalizado a una IA (ChatGPT, Claude, Gemini…). Resumen fiel del SDK 2:
// si cambia el SDK (overlays/common.js, server/custom.rs, custom_overlays/manifest.rs), hay que actualizarlo aquí y en
// docs/overlays-sdk.md.

const ES = `Eres experto en HTML, CSS y JavaScript. Crea un overlay para HiveBuzz (app de alertas para directos de TikTok y Twitch) cumpliendo TODAS estas reglas.

MI IDEA
[Describe aquí tu overlay: qué se ve, qué pasa con cada regalo/follow/like/chat, estilo y colores, tamaño en píxeles y qué quieres poder cambiar desde los ajustes.]

FORMATO DE ENTREGA
- Un solo archivo index.html completo (HTML + CSS + JS dentro). Fondo transparente (html, body { background: transparent }).
- En el <head>, el manifiesto:
<script type="application/json" id="hb-manifest">
{ "sdk": 2, "name": "…", "description": "…", "size": { "width": 800, "height": 600 },
  "subscribe": { "events": ["gift"], "channels": [] },
  "settings": [] }
</script>
- Carga el SDK con <script src="/sdk/v1/hivebuzz.js"></script> ANTES de tu script.

PROHIBIDO (si no, no funciona: el overlay no tiene internet)
- Nada externo: ni CDN, ni Google Fonts, ni librerías (GSAP, jQuery, three.js…), ni fetch/XMLHttpRequest a internet. Usa fuentes del sistema (Segoe UI, Georgia, Arial, Impact…) y dibuja con CSS, SVG o canvas.
- Nunca innerHTML con datos de usuarios: usa textContent o HB.el(tag, clase, texto). Avatares e imágenes de regalos solo con HB.img(url).

SDK (window.HB)
HB.start({
  onConfig(config, first) {},  // valores de "settings" (llega al conectar y cada vez que el usuario los cambia: aplícalos sin recargar)
  onState(state, first) {},    // lo guardado con HB.state.set, o null; llega antes que los eventos
  onEvent(ev, replay) {},      // replay = true: evento antiguo reenviado al conectar → no repitas animaciones ni sonidos
  onOverlay(channel, data) {}, // canales declarados en "subscribe.channels"
  onReset() {}                 // el usuario pulsó «Reiniciar estado»: vuelve a empezar
});
- HB.state.set(objeto) guarda un objeto JSON (sin límite práctico) que sobrevive a recargas de OBS y reinicios; HB.state.get() lo lee.
- HB.files guarda archivos propios en HiveBuzz (para datos grandes o binarios): await HB.files.put("datos.json", valor), await HB.files.json("datos.json") (null si no existe), HB.files.url("foto.png"), await HB.files.list(), await HB.files.remove(nombre). Nombre sin carpetas y con extensión (json, txt, png, mp3…).
- HB.asset(config.clave) da la URL del archivo que el usuario eligió en un ajuste "file" (null si no eligió ninguno: usa entonces un diseño por defecto).
- Utilidades: HB.el(tag, clase, texto), HB.img(url, clase) (null si la URL no vale), HB.fmt(n), HB.clamp(n, min, max), HB.userColor(id), HB.trim(contenedor, max), HB.expireAfter(nodo, segundos), HB.preview (true en la vista previa de HiveBuzz).

EVENTOS (ev)
{ id, platform: "tiktok" | "twitch", type, ts,
  user: { uniqueId, nickname, avatar },
  gift?: { name, coins, count, image },   // coins = TOTAL del regalo (precio × count)
  chat?: { text },
  like?: { count, total } }
Tipos: gift, chat, like, follow, share, subscribe, join, emote, liveEnd. Declara en "subscribe.events" solo los que uses.

CANALES (opcional, en "subscribe.channels")
goals → { goals: [{ id, name, current, target, percent }] }
leaderboard → { session, day, all }: listas de { nickname, avatar, coins }
likeboard → { session, day }: listas de { nickname, avatar, likes }
counters → { likes, viewers, peakViewers }
jar → { coins, laps }

AJUSTES ("settings", sin límite)
{ "key": "color", "label": "Color", "kind": "color", "default": "#ffc113", "group": "style" }
kind: color (#rrggbb) · number (min, max, step; el default debe ser min + n·step) · select ("options": [["valor", "Etiqueta"]]) · bool · text ("maxLen" opcional; "multiline": true para varias líneas) · list (lista de textos, "default": ["a", "b"]; llega como array) · file ("accept": "image" | "audio" | "video" | "font" | "model" (.glb); el usuario elige un archivo y lo usas con HB.asset).
"group": "style" para lo visual, "behavior" para el comportamiento. "key": letras, números y _.
Haz personalizable lo importante: colores, tamaños, textos, cantidades, velocidad.

CALIDAD
- Que se vea profesional: degradados, sombras suaves, animaciones fluidas con CSS (transform/opacity).
- Si guarda algo (puntos, donadores…), usa HB.state y recupéralo en onState.
- Si HB.preview es true y no hay datos, muestra un ejemplo para que se vea el diseño.

Primero explica en 3 líneas qué hace y qué ajustes tiene; después, el archivo index.html completo.`;

const EN = `You are an expert in HTML, CSS and JavaScript. Create an overlay for HiveBuzz (an alerts app for TikTok and Twitch live streams) following ALL of these rules.

MY IDEA
[Describe your overlay here: what is shown, what happens on each gift/follow/like/chat, style and colors, size in pixels and what you want to be able to change in the settings.]

DELIVERY FORMAT
- A single complete index.html file (HTML + CSS + JS inside). Transparent background (html, body { background: transparent }).
- In the <head>, the manifest:
<script type="application/json" id="hb-manifest">
{ "sdk": 2, "name": "…", "description": "…", "size": { "width": 800, "height": 600 },
  "subscribe": { "events": ["gift"], "channels": [] },
  "settings": [] }
</script>
- Load the SDK with <script src="/sdk/v1/hivebuzz.js"></script> BEFORE your script.

FORBIDDEN (otherwise it does not work: the overlay has no internet access)
- Nothing external: no CDN, no Google Fonts, no libraries (GSAP, jQuery, three.js…), no fetch/XMLHttpRequest to the internet. Use system fonts (Segoe UI, Georgia, Arial, Impact…) and draw with CSS, SVG or canvas.
- Never innerHTML with user data: use textContent or HB.el(tag, class, text). Avatars and gift images only through HB.img(url).

SDK (window.HB)
HB.start({
  onConfig(config, first) {},  // "settings" values (arrives on connect and whenever the user changes them: apply without reloading)
  onState(state, first) {},    // what was saved with HB.state.set, or null; arrives before events
  onEvent(ev, replay) {},      // replay = true: old event resent on connect → do not repeat animations or sounds
  onOverlay(channel, data) {}, // channels declared in "subscribe.channels"
  onReset() {}                 // the user pressed “Reset state”: start over
});
- HB.state.set(object) saves a JSON object (no practical limit) that survives OBS reloads and restarts; HB.state.get() reads it.
- HB.files stores the overlay's own files in HiveBuzz (for large or binary data): await HB.files.put("data.json", value), await HB.files.json("data.json") (null if missing), HB.files.url("photo.png"), await HB.files.list(), await HB.files.remove(name). Name without folders and with an extension (json, txt, png, mp3…).
- HB.asset(config.key) gives the URL of the file the user picked in a "file" setting (null if none: use a default design then).
- Helpers: HB.el(tag, class, text), HB.img(url, class) (null if the URL is not valid), HB.fmt(n), HB.clamp(n, min, max), HB.userColor(id), HB.trim(container, max), HB.expireAfter(node, seconds), HB.preview (true in HiveBuzz's preview).

EVENTS (ev)
{ id, platform: "tiktok" | "twitch", type, ts,
  user: { uniqueId, nickname, avatar },
  gift?: { name, coins, count, image },   // coins = TOTAL value of the gift (price × count)
  chat?: { text },
  like?: { count, total } }
Types: gift, chat, like, follow, share, subscribe, join, emote, liveEnd. Declare in "subscribe.events" only the ones you use.

CHANNELS (optional, in "subscribe.channels")
goals → { goals: [{ id, name, current, target, percent }] }
leaderboard → { session, day, all }: lists of { nickname, avatar, coins }
likeboard → { session, day }: lists of { nickname, avatar, likes }
counters → { likes, viewers, peakViewers }
jar → { coins, laps }

SETTINGS ("settings", no limit)
{ "key": "color", "label": "Color", "kind": "color", "default": "#ffc113", "group": "style" }
kind: color (#rrggbb) · number (min, max, step; the default must be min + n·step) · select ("options": [["value", "Label"]]) · bool · text (optional "maxLen"; "multiline": true for several lines) · list (list of texts, "default": ["a", "b"]; arrives as an array) · file ("accept": "image" | "audio" | "video" | "font" | "model" (.glb); the user picks a file and you use it with HB.asset).
"group": "style" for visuals, "behavior" for behavior. "key": letters, digits and _.
Make the important things customizable: colors, sizes, texts, amounts, speed.

QUALITY
- Make it look professional: gradients, soft shadows, smooth CSS animations (transform/opacity).
- If it keeps something (points, donors…), use HB.state and restore it in onState.
- If HB.preview is true and there is no data, show a sample so the design can be seen.

First explain in 3 lines what it does and which settings it has; then the complete index.html file.`;

/** Instrucciones listas para pegar en una IA, en el idioma de la interfaz. */
export function aiPrompt(lang: string): string {
  return lang.startsWith("es") ? ES : EN;
}
