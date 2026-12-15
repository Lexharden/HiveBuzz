// Instrucciones para pedirle un overlay personalizado a una IA (ChatGPT, Claude, Gemini…). Resumen fiel del SDK 2:
// si cambia el SDK (overlays/common.js, server/custom.rs, custom_overlays/manifest.rs), hay que actualizarlo aquí y en
// docs/overlays-sdk.md.
//
// Hay dos versiones: la normal (CSS, SVG o canvas) y la de 3D, que usa el three.js que sirve HiveBuzz
// (THREE_PATH y GLTF_LOADER_PATH en server/custom.rs). Comparten todo lo del SDK; solo cambian las partes de `Parts`.

export type AiPromptKind = "normal" | "3d";

/** Lo que cambia entre el prompt normal y el de 3D. */
interface Parts {
  role: string;
  idea: string;
  libraries: string;
  /** Sección extra, con su salto de línea final. */
  extra: string;
  look: string;
}

/** Punto de partida que se da a la IA en el prompt de 3D: carga, centra y libera el modelo, y solo dibuja si hace falta. */
export const SKELETON_3D = `<script type="importmap">
{ "imports": { "three": "/sdk/v1/three/three.module.min.js", "three/addons/": "/sdk/v1/three/addons/" } }
</script>
<script src="/sdk/v1/hivebuzz.js"></script>
<canvas id="scene" style="position:fixed;inset:0;width:100%;height:100%"></canvas>
<script type="module">
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";

const canvas = document.getElementById("scene");
const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true });
renderer.setPixelRatio(1);
const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
camera.position.z = 5;
const sun = new THREE.DirectionalLight(0xffffff, 2);
sun.position.set(-2, 3, 4);
scene.add(sun);

const room = new THREE.Scene();
room.background = new THREE.Color(0x40444c);
for (const [x, y, z, power] of [[0, 6, 1, 7], [-6, 1, 3, 5], [6, 1, 3, 4]]) {
  const light = new THREE.Mesh(new THREE.PlaneGeometry(5, 5), new THREE.MeshBasicMaterial({ side: THREE.DoubleSide }));
  light.material.color.setScalar(power);
  light.position.set(x, y, z);
  light.lookAt(0, 0, 0);
  room.add(light);
}
scene.environment = new THREE.PMREMGenerator(renderer).fromScene(room, 0.04).texture;

const pivot = new THREE.Group();
scene.add(pivot);

function show(object) {
  const ball = new THREE.Box3().setFromObject(object).getBoundingSphere(new THREE.Sphere());
  const unit = new THREE.Group();
  object.position.sub(ball.center);
  unit.add(object);
  unit.scale.setScalar(1 / (ball.radius || 1));
  for (const old of [...pivot.children]) {
    pivot.remove(old);
    old.traverse((o) => {
      if (!o.isMesh) return;
      o.geometry.dispose();
      for (const m of [].concat(o.material)) {
        for (const v of Object.values(m)) if (v && v.isTexture) v.dispose();
        m.dispose();
      }
    });
  }
  pivot.add(unit);
  wake();
}

let current;
async function loadModel(key) {
  if (key === current) return;
  current = key;
  const url = HB.asset(key);
  let object = null;
  if (url) {
    try { object = (await new GLTFLoader().loadAsync(url)).scene; } catch (e) { console.error(e); }
    if (key !== current) return;
  }
  show(object || new THREE.Mesh(new THREE.IcosahedronGeometry(1, 0), new THREE.MeshStandardMaterial({ color: 0xffc113, metalness: 0.4, roughness: 0.3 })));
}

let config = {}, angle = 0, target = 0, last = 0, running = false;
function frame(t) {
  const dt = last ? Math.min((t - last) / 1000, 0.05) : 0;
  last = t;
  angle += (target - angle) * (1 - Math.exp(-5 * dt));
  pivot.rotation.y = angle;
  renderer.render(scene, camera);
  if (Math.abs(target - angle) < 0.001) { running = false; renderer.setAnimationLoop(null); }
}
function wake() {
  if (running) return;
  running = true;
  last = 0;
  renderer.setAnimationLoop(frame);
}

new ResizeObserver(() => {
  const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1;
  renderer.setSize(w, h, false);
  camera.aspect = w / h;
  camera.updateProjectionMatrix();
  wake();
}).observe(canvas);

HB.start({
  onConfig(c, first) {
    config = c;
    loadModel(c.model || "");
    if (first && HB.preview) { target += Math.PI * 2; wake(); }
  },
  onEvent(ev, replay) {
    if (replay || ev.type !== "like") return;
    target += (Math.min(ev.like.count, 50) * (config.degrees || 12) * Math.PI) / 180;
    wake();
  }
});
</script>`;

const es = (v: Parts) => `Eres experto en ${v.role}. Crea un overlay para HiveBuzz (app de alertas para directos de TikTok y Twitch) cumpliendo TODAS estas reglas.

MI IDEA
${v.idea}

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
${v.libraries}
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

${v.extra}CALIDAD
${v.look}
- Si guarda algo (puntos, donadores…), usa HB.state y recupéralo en onState.
- Si HB.preview es true y no hay datos, muestra un ejemplo para que se vea el diseño.

Primero explica en 3 líneas qué hace y qué ajustes tiene; después, el archivo index.html completo.`;

const en = (v: Parts) => `You are an expert in ${v.role}. Create an overlay for HiveBuzz (an alerts app for TikTok and Twitch live streams) following ALL of these rules.

MY IDEA
${v.idea}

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
${v.libraries}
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

${v.extra}QUALITY
${v.look}
- If it keeps something (points, donors…), use HB.state and restore it in onState.
- If HB.preview is true and there is no data, show a sample so the design can be seen.

First explain in 3 lines what it does and which settings it has; then the complete index.html file.`;

const ES_PARTS: Record<AiPromptKind, Parts> = {
  normal: {
    role: "HTML, CSS y JavaScript",
    idea: "[Describe aquí tu overlay: qué se ve, qué pasa con cada regalo/follow/like/chat, estilo y colores, tamaño en píxeles y qué quieres poder cambiar desde los ajustes.]",
    libraries: "- Nada externo: ni CDN, ni Google Fonts, ni librerías (GSAP, jQuery, three.js…), ni fetch/XMLHttpRequest a internet. Usa fuentes del sistema (Segoe UI, Georgia, Arial, Impact…) y dibuja con CSS, SVG o canvas.",
    extra: "",
    look: "- Que se vea profesional: degradados, sombras suaves, animaciones fluidas con CSS (transform/opacity).",
  },
  "3d": {
    role: "HTML, CSS, JavaScript y three.js",
    idea: "[Describe aquí tu overlay 3D: qué objeto se ve (un modelo .glb tuyo o figuras hechas con código), cómo se mueve (gira, cae, flota, rebota…), qué pasa con cada regalo/follow/like/chat, luces y colores, tamaño en píxeles y qué quieres poder cambiar desde los ajustes.]",
    libraries:
      "- Nada externo: ni CDN, ni Google Fonts, ni fetch/XMLHttpRequest a internet. La ÚNICA librería disponible es three.js, que sirve HiveBuzz (ver 3D). Usa fuentes del sistema (Segoe UI, Georgia, Arial, Impact…).",
    extra: `3D (three.js r187)
- Importa SOLO "three" y "three/addons/loaders/GLTFLoader.js", con el import map del ejemplo. No existe ningún otro complemento (ni OrbitControls, ni RoomEnvironment, ni DRACOLoader, ni EffectComposer): si necesitas algo así, prográmalo.
- No escribas tu propio lector de .glb ni shaders de WebGL a mano para mostrar el modelo: GLTFLoader ya carga texturas, materiales y animaciones.
- El modelo lo elige el usuario con un ajuste: { "key": "model", "label": "Modelo 3D (.glb)", "kind": "file", "accept": "model" }. La URL es HB.asset(config.model) (el VALOR del ajuste, no HB.asset("model")). Si es null, muestra una figura hecha con código. Nunca pongas rutas inventadas como "modelo.glb".
- Centra el modelo y escálalo por su tamaño (Box3), como en el ejemplo: cada .glb viene con medidas distintas.
- Si el .glb trae animaciones (gltf.animations), reprodúcelas con AnimationMixer. Mientras haya una en marcha, sigue dibujando.
- Los materiales metálicos necesitan un entorno que reflejar (scene.environment); sin él se ven negros.
- Rendimiento (OBS codifica el directo a la vez): setPixelRatio(1), fondo transparente (alpha: true), mueve por tiempo (dt) y no por fotograma, y PARA el bucle cuando nada se mueva. Limita los objetos a la vez, reutiliza geometrías y materiales, y libera con dispose() lo que quites. Sin sombras ni efectos pesados salvo que los pida.
- Los textos (nombres, contadores) van en HTML encima del canvas, no en 3D.
- Si WebGL no está disponible, captura el error y muestra un aviso corto.

EJEMPLO QUE FUNCIONA (gira un modelo con cada like; parte de él y adáptalo a MI IDEA. Faltan el manifiesto, con los ajustes "model" y "degrees", y los textos)
${SKELETON_3D}

`,
    look: "- Que se vea profesional: buena luz, materiales cuidados y movimientos suaves con inercia, sin saltos. El objeto no debe cortarse en los bordes al moverse.",
  },
};

const EN_PARTS: Record<AiPromptKind, Parts> = {
  normal: {
    role: "HTML, CSS and JavaScript",
    idea: "[Describe your overlay here: what is shown, what happens on each gift/follow/like/chat, style and colors, size in pixels and what you want to be able to change in the settings.]",
    libraries: "- Nothing external: no CDN, no Google Fonts, no libraries (GSAP, jQuery, three.js…), no fetch/XMLHttpRequest to the internet. Use system fonts (Segoe UI, Georgia, Arial, Impact…) and draw with CSS, SVG or canvas.",
    extra: "",
    look: "- Make it look professional: gradients, soft shadows, smooth CSS animations (transform/opacity).",
  },
  "3d": {
    role: "HTML, CSS, JavaScript and three.js",
    idea: "[Describe your 3D overlay here: which object is shown (your own .glb model or shapes made with code), how it moves (spins, falls, floats, bounces…), what happens on each gift/follow/like/chat, lights and colors, size in pixels and what you want to be able to change in the settings.]",
    libraries:
      "- Nothing external: no CDN, no Google Fonts, no fetch/XMLHttpRequest to the internet. The ONLY library available is three.js, served by HiveBuzz (see 3D). Use system fonts (Segoe UI, Georgia, Arial, Impact…).",
    extra: `3D (three.js r187)
- Import ONLY "three" and "three/addons/loaders/GLTFLoader.js", with the import map from the example. No other addon exists (no OrbitControls, RoomEnvironment, DRACOLoader or EffectComposer): if you need something like that, write it yourself.
- Do not write your own .glb parser or raw WebGL shaders to show the model: GLTFLoader already loads textures, materials and animations.
- The user picks the model in a setting: { "key": "model", "label": "3D model (.glb)", "kind": "file", "accept": "model" }. Its URL is HB.asset(config.model) (the setting's VALUE, not HB.asset("model")). If it is null, show a shape made with code. Never use made-up paths such as "model.glb".
- Center the model and scale it by its size (Box3), as in the example: every .glb comes with different measurements.
- If the .glb has animations (gltf.animations), play them with AnimationMixer. Keep drawing while one is running.
- Metallic materials need an environment to reflect (scene.environment); without it they look black.
- Performance (OBS is encoding the stream at the same time): setPixelRatio(1), transparent background (alpha: true), move by time (dt) and not per frame, and STOP the loop when nothing moves. Limit how many objects are alive, reuse geometries and materials, and dispose() what you remove. No shadows or heavy effects unless I ask for them.
- Texts (names, counters) go in HTML on top of the canvas, not in 3D.
- If WebGL is not available, catch the error and show a short notice.

WORKING EXAMPLE (spins a model on every like; start from it and adapt it to MY IDEA. The manifest, with the "model" and "degrees" settings, and the texts are missing)
${SKELETON_3D}

`,
    look: "- Make it look professional: good lighting, careful materials and smooth movements with inertia, no jumps. The object must not be cut off at the edges when it moves.",
  },
};

/** Instrucciones listas para pegar en una IA, en el idioma de la interfaz. */
export function aiPrompt(lang: string, kind: AiPromptKind = "normal"): string {
  return lang.startsWith("es") ? es(ES_PARTS[kind]) : en(EN_PARTS[kind]);
}
