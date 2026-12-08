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
HB.state.set({ ... });    // se guarda en HiveBuzz (máx. 64 KB)
```

## Manifiesto

```json
{
  "sdk": 1,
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
    { "key": "title", "label": "Título", "kind": "text", "default": "", "maxLen": 60 }
  ]
}
```

- **Eventos:** `gift`, `chat`, `like`, `follow`, `share`, `subscribe`, `join`, `emote`, `liveEnd`. Sin `events` recibe todos.
- **Canales:** `goals`, `leaderboard`, `likeboard`, `counters`, `jar`, `timer`, `poll`, `wheel`, `nowplaying`, `songqueue`.
- **Ajustes:** `color`, `number`, `select`, `bool` y `text`. Con `"group": "style"` salen en la sección de estilo.

## Límites

- Todo es **local**: no se puede cargar nada de internet (scripts, fuentes o librerías van dentro de la carpeta).
  Solo se permiten las imágenes de avatares de TikTok y Twitch.
- El overlay **solo lee** datos del directo y guarda su propio estado: no puede disparar reglas ni acciones.
- Pon siempre el texto de los usuarios con `textContent` (o `HB.el`), nunca con `innerHTML`.

## ¿Sin saber programar? Pídeselo a una IA

En HiveBuzz, *Mis overlays → + Nuevo overlay → Créalo con IA → Copiar instrucciones para la IA*: pégalas en ChatGPT,
Claude o Gemini, describe tu idea y guarda la respuesta como `index.html` **en esta carpeta**. Como está vinculada, el
overlay se actualiza solo. Pide los cambios de uno en uno y, si algo falla, pásale a la IA el error que muestra HiveBuzz.

## Compartir

En HiveBuzz, *Overlays → Mis overlays → Exportar* crea un `.hbo` que cualquiera puede importar.
