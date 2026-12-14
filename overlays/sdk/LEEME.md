# Tu overlay de HiveBuzz

Esta carpeta está **vinculada** a HiveBuzz: cada vez que guardas un archivo, el overlay se recarga solo en la vista
previa y en OBS / TikTok LIVE Studio. Ábrela con tu editor (por ejemplo VS Code) y empieza por `index.html`.

## Archivos

| Archivo | Para qué |
|---|---|
| `manifest.json` | Nombre, qué eventos y canales recibe y qué ajustes ofrece (HiveBuzz dibuja el formulario solo). |
| `index.html` | La página del overlay. Carga el SDK con `<script src="/sdk/v1/hivebuzz.js"></script>`. |
| `hivebuzz.d.ts` | Tipos del SDK para el autocompletado. No hace falta tocarlo. |

Puedes añadir imágenes, sonidos, fuentes, CSS y JS en la carpeta y usarlos con rutas relativas (`img/esfera.png`).

## Lo básico

```js
HB.start({
  onConfig(config, first) { /* ajustes del usuario */ },
  onState(state, first)   { /* lo que guardaste con HB.state.set (o null) */ },
  onEvent(event, replay)  { /* regalo, chat, like, follow… ; replay = del historial */ },
  onOverlay(channel, data){ /* canales: goals, leaderboard, counters… */ },
  onReset()               { /* el usuario reinició el estado */ },
});
HB.state.set({ ... });    // se guarda en HiveBuzz (sobrevive a recargas y reinicios)

// SDK 2: archivos propios (partidas, imágenes generadas…), sin límite más allá del disco.
await HB.files.put("partida.json", { nivel: 3 });
const partida = await HB.files.json("partida.json");
img.src = HB.files.url("foto.png");
// SDK 2: archivo elegido por el usuario en un ajuste "file".
logo.src = HB.asset(config.logo) ?? "img/logo-por-defecto.png";
```

## Manifiesto

```json
{
  "sdk": 2,
  "name": "Mi overlay",
  "version": "1.0.0",
  "author": "tu-nombre",
  "size": { "width": 800, "height": 600 },
  "subscribe": { "events": ["gift", "follow"], "channels": ["goals"] },
  "settings": [
    { "key": "color", "label": "Color", "kind": "color", "default": "#ffc113" },
    { "key": "max", "label": { "es": "Máximo", "en": "Maximum" }, "kind": "number", "default": 10, "min": 1, "max": 50 },
    { "key": "mode", "label": "Modo", "kind": "select", "default": "a", "options": [["a", "Opción A"], ["b", "Opción B"]] },
    { "key": "names", "label": "Mostrar nombres", "kind": "bool", "default": true },
    { "key": "title", "label": "Título", "kind": "text", "default": "", "maxLen": 60 },
    { "key": "message", "label": "Mensaje", "kind": "text", "multiline": true },
    { "key": "words", "label": "Palabras", "kind": "list", "default": ["hola", "gracias"] },
    { "key": "logo", "label": "Logo", "kind": "file", "accept": "image" }
  ]
}
```

- **Eventos:** `gift`, `chat`, `like`, `follow`, `share`, `subscribe`, `join`, `emote`, `liveEnd`. Sin `events` recibe todos.
- **Canales:** `goals`, `leaderboard`, `likeboard`, `counters`, `jar`, `timer`, `poll`, `wheel`, `nowplaying`, `songqueue`.
- **Ajustes:** `color`, `number`, `select`, `bool`, `text` y, con `"sdk": 2`, `list` (lista de textos), `file`
  (`accept`: `image`, `audio`, `video`, `font` o `any`) y `text` con `"multiline": true`. Con `"group": "style"` salen
  en la sección de estilo. No hay tope de ajustes, opciones ni longitud de los textos: `maxLen` y `maxItems` son
  opcionales y solo los pones si tu overlay los necesita.
- **Archivos de trabajo:** lo que no deba ir en el overlay (fuentes de diseño, `src/`…) se excluye con un archivo
  `.hbignore` (un patrón por línea, como `.gitignore`: `*.psd`, `src/`, `docs/**`). `node_modules` nunca se incluye.

## Límites

- Todo es **local**: no se puede cargar nada de internet (scripts, fuentes o librerías van dentro de la carpeta).
  Para 3D, copia three.js a la carpeta: la plantilla *Lluvia de regalos 3D* muestra cómo.
  Solo se permiten las imágenes de avatares de TikTok y Twitch.
- El overlay **solo lee** datos del directo y guarda su propio estado: no puede disparar reglas ni acciones.
- Pon siempre el texto de los usuarios con `textContent` (o `HB.el`), nunca con `innerHTML`.

## ¿Sin saber programar? Pídeselo a una IA

En HiveBuzz, *Mis overlays → + Nuevo overlay → Créalo con IA → Copiar instrucciones para la IA*: pégalas en ChatGPT,
Claude o Gemini, describe tu idea y guarda la respuesta como `index.html` **en esta carpeta**. Como está vinculada, el
overlay se actualiza solo. Pide los cambios de uno en uno y, si algo falla, pásale a la IA el error que muestra HiveBuzz.

## Compartir

En HiveBuzz, *Overlays → Mis overlays → Exportar* crea un `.hbo` que cualquiera puede importar.
