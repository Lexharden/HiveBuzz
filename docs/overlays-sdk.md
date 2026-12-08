# SDK de overlays personalizados (v1)

Un overlay personalizado es una página HTML con JavaScript que HiveBuzz sirve en tu equipo y que recibe los eventos de
tu LIVE. Se puede **importar** (un `.html` suelto o un paquete `.hbo`), crear desde una **plantilla** o **vincular** una
carpeta para desarrollarlo (se recarga solo al guardar). Todo se gestiona en *Overlays → Mis overlays*.

> Las plantillas incluidas (`src-tauri/resources/overlay-templates/`) son el mejor punto de partida. *Árbol de donadores*
> es un ejemplo completo: estado guardado, canal `goals`, ajustes de todos los tipos y animaciones.

## Crear tu overlay en 5 pasos

1. **Parte de algo**: *Mis overlays → + Nuevo overlay → Desde una plantilla → Editar en carpeta…* copia una plantilla a
   una carpeta tuya (con `hivebuzz.d.ts` para el autocompletado y una guía). O crea una carpeta con un `index.html`.
2. **Vincúlala** (si no lo hizo ya la plantilla): *Vincular carpeta…*. Desde ese momento HiveBuzz la vigila.
3. **Edita** `index.html` y `manifest.json` con cualquier editor (VS Code, el Bloc de notas…). Al guardar, el overlay se
   recarga solo en la vista previa y en OBS.
4. **Prueba** con el *Simulador* (regalos, follows, likes) sin estar en directo. Si el punto se pone amarillo, debajo de la
   vista previa sale el error del manifiesto.
5. **Comparte**: *Exportar .hbo…* crea un paquete que cualquiera importa con *Importar archivo*.

## Pedírselo a una IA (sin saber programar)

En *Mis overlays → + Nuevo overlay → Créalo con IA* está el botón **Copiar instrucciones para la IA**: copia un texto con
todas las reglas del SDK (formato, eventos, ajustes y lo que no se puede usar) listo para pegar en ChatGPT, Claude o
Gemini. Solo tienes que rellenar el bloque **MI IDEA**.

1. Pega las instrucciones en un chat nuevo y cambia *MI IDEA* por tu idea.
2. Guarda la respuesta como `index.html` (Bloc de notas → *Guardar como* → tipo *Todos los archivos*, codificación UTF-8).
3. Impórtalo (*Importar archivo*) o, mejor para ir afinándolo, déjalo en una carpeta y vincúlala: cada versión nueva que
   guardes se ve al instante.
4. Pide los cambios de uno en uno y, si algo falla, pega a la IA el error que muestra HiveBuzz.

**Cómo describir la idea.** Cuanto más concreto, mejor. Di qué se ve, qué pasa con cada evento, el estilo, el tamaño y
qué quieres poder ajustar:

> Un acuario de 800×600 con fondo transparente. Cada regalo suelta un pez del color del donador con su nombre debajo;
> si el regalo vale 100 monedas o más, es una ballena. Los peces nadan de lado a lado y desaparecen a los 60 s.
> Ajustes: cantidad máxima de peces, velocidad, tamaño del nombre y color del agua. Guarda los peces con HB.state.

Más ideas: una barra de energía que se llena con likes y explota en confeti en la meta; un marcador deportivo con follows
y shares; una pizarra con los últimos 5 mensajes del chat que contengan «!saludo».

**Problemas típicos y qué decirle a la IA**

| Síntoma | Causa probable | Qué pedirle |
|---|---|---|
| La página sale en blanco | Usa una librería o fuente de internet (CDN, Google Fonts, GSAP) | «El overlay no tiene internet: quita las librerías externas y hazlo con CSS/JS dentro del archivo». |
| Punto amarillo, «manifiesto no válido» | Un ajuste mal formado (p. ej. `default` fuera de `min`/`max`) | Pégale el error tal cual. |
| Repite las animaciones al recargar OBS | No mira `replay` | «Ignora los eventos con `replay = true`». |
| Pierde lo acumulado al recargar | No usa el estado | «Guarda los datos con `HB.state.set` y recupéralos en `onState`». |
| Cuenta de más las monedas | Multiplica `coins × count` | «`gift.coins` ya es el total del regalo». |

## Estructura

```
mi-overlay/
├── manifest.json    ← opcional en un .html suelto (ver «Manifiesto incrustado»)
├── index.html       ← la página (o la que diga «entry»)
├── img/…, sonidos/…, fuentes/…, js/…, css/…
└── hivebuzz.d.ts    ← tipos del SDK para el autocompletado (opcional)
```

Un **`.hbo`** es esa carpeta comprimida en zip (con o sin una carpeta raíz). *Exportar .hbo* lo genera.

Archivos permitidos: `html htm js mjs ts css json txt md`, imágenes `png jpg jpeg gif webp svg avif ico`, audio y
vídeo `mp3 ogg wav m4a mp4 webm`, fuentes `woff woff2 ttf otf` y modelos 3D `glb gltf bin`. Límites: 500 archivos, 50 MB en
total, 5 MB para un `.html` suelto, 8 niveles de carpetas. Los archivos ocultos, `__MACOSX`, `Thumbs.db` y
`desktop.ini` se ignoran.

## La página

```html
<!doctype html>
<html>
<head><meta charset="utf-8" /></head>
<body>
  <div id="app"></div>
  <script src="/sdk/v1/hivebuzz.js"></script>
  <script>
    HB.start({
      onConfig(config, first) {},      // ajustes del usuario (llega al conectar y cada vez que cambian)
      onState(state, first) {},        // lo guardado con HB.state.set (o null); llega antes que los eventos
      onEvent(event, replay) {},       // un evento; replay = true para el historial que llega al conectar
      onOverlay(channel, data) {},     // un canal público (goals, leaderboard…)
      onReset() {},                    // el usuario pulsó «Reiniciar estado» (si no lo defines, se recarga)
    });
  </script>
</body>
</html>
```

El SDK reconecta solo. Al conectar llegan, por este orden: la configuración, el último valor de cada canal declarado,
el estado guardado y los últimos eventos (con `replay = true`: úsalo para no repetir sonidos o animaciones).

### API

| | |
|---|---|
| `HB.start(opciones)` | Conecta con HiveBuzz. |
| `HB.state.get()` / `HB.state.set(obj)` | Estado propio del overlay: un objeto JSON de hasta 64 KB que HiveBuzz guarda (sobrevive a recargas de OBS y a reinicios). Varias llamadas seguidas se envían juntas (cada ~0,5 s). |
| `HB.el(tag, clase, texto)` | Crea un elemento; el texto va siempre como texto, nunca como HTML. |
| `HB.img(url, clase)` | Imagen remota segura (solo HTTPS, sin referrer); `null` si la URL no vale. |
| `HB.fmt(n)` | Número con separadores del idioma. |
| `HB.clamp(n, min, max)`, `HB.userColor(id)`, `HB.coinsLabel(evento)` | Utilidades. |
| `HB.trim(contenedor, max)`, `HB.expireAfter(nodo, segundos)` | Limitar y caducar elementos de una lista. |
| `HB.custom`, `HB.preview`, `HB.params` | Si es un personalizado, si está en la vista previa de HiveBuzz y los parámetros de la URL (`lang`…). |

Los tipos completos están en [`overlays/sdk/hivebuzz.d.ts`](../overlays/sdk/hivebuzz.d.ts).

### Eventos

`gift`, `chat`, `like`, `follow`, `share`, `subscribe`, `join`, `emote` y `liveEnd`. Cada evento trae `id`, `platform`
(`tiktok`/`twitch`), `type`, `user` (`uniqueId`, `nickname`, `avatar`…), `ts` y, según el tipo, `gift`
(`name`, `coins` = total del regalo (precio × `count`), `count`, `image`…), `chat` (`text`, `emotes`) o `like` (`count`, `total`).

### Canales públicos

| Canal | Contenido |
|---|---|
| `goals` | `{ goals: [{ id, name, kind, current, target, percent, reachedCount }] }` |
| `leaderboard` | `{ session, day, all }`: listas de `{ userId, uniqueId, nickname, avatar, coins, gifts }` |
| `likeboard` | `{ session, day }`: listas de `{ userId, uniqueId, nickname, avatar, likes }` |
| `counters` | `{ likes, viewers, peakViewers }` |
| `jar` | `{ coins, laps }` |
| `timer`, `poll`, `wheel`, `nowplaying`, `songqueue` | El mismo formato que usan los overlays integrados. |

## Manifiesto

```json
{
  "sdk": 1,
  "name": "Mi overlay",
  "version": "1.0.0",
  "author": "tu-nombre",
  "description": "Qué hace (se muestra al importarlo).",
  "entry": "index.html",
  "size": { "width": 800, "height": 600 },
  "subscribe": { "events": ["gift", "follow"], "channels": ["goals"] },
  "settings": [
    { "key": "color", "label": "Color", "kind": "color", "default": "#ffc113", "group": "style" },
    { "key": "max", "label": { "es": "Máximo", "en": "Maximum" }, "kind": "number", "default": 10, "min": 1, "max": 50, "step": 1 },
    { "key": "mode", "label": "Modo", "kind": "select", "default": "a", "options": [["a", "Opción A"], ["b", { "es": "Opción B", "en": "Option B" }]] },
    { "key": "names", "label": "Mostrar nombres", "kind": "bool", "default": true },
    { "key": "title", "label": "Título", "kind": "text", "default": "", "maxLen": 60 }
  ]
}
```

| Campo | Reglas |
|---|---|
| `sdk` | Obligatorio; `1`. Un overlay que pide un SDK más nuevo no se importa. |
| `name` | Obligatorio; hasta 60 caracteres. `version` y `author`, hasta 40; `description`, hasta 300. |
| `entry` | Página de entrada (`.html` dentro del overlay); por defecto `index.html`. |
| `size` | Tamaño sugerido para la fuente de navegador (hasta 7680×4320). |
| `subscribe.events` | Tipos de evento que recibe. Sin el campo, **todos**; `[]` = ninguno. |
| `subscribe.channels` | Canales públicos que recibe (tabla de arriba). |
| `settings` | Hasta 40. `key`: letra inicial y luego letras, números o `_` (máx. 40). `label`: texto o `{ "es": …, "en": … }` (por defecto, la clave). `group`: `style` o `behavior` (por defecto). |

Tipos de ajuste: `color` (`#RRGGBB`), `number` (`min`, `max`, `step`; el `default` debe ser `min + n·step`), `select`
(`options`: hasta 50 pares `[valor, etiqueta]`), `bool` y `text` (`maxLen` hasta 500, 100 por defecto). HiveBuzz dibuja
el formulario, valida lo que guarda el usuario (acota números, descarta valores desconocidos) y lo envía a `onConfig`.

### Manifiesto incrustado

Un `.html` suelto puede llevar el manifiesto dentro:

```html
<script type="application/json" id="hb-manifest">
{ "sdk": 1, "name": "Mi overlay", "subscribe": { "events": ["gift"] } }
</script>
```

Sin manifiesto, el nombre es el `<title>` de la página y recibe todos los eventos (sin canales ni ajustes).

## Modo carpeta (desarrollo)

*Vincular carpeta* (o *Editar en carpeta* desde una plantilla) deja tus archivos donde están. HiveBuzz mira la carpeta
cada segundo: al guardar, relee el manifiesto, actualiza el formulario de ajustes y **recarga el overlay** en OBS y en la
vista previa. Si el manifiesto tiene un error, lo muestra y sigue usando la última versión buena. Si mueves la carpeta,
usa *Cambiar carpeta*: la URL y los ajustes se conservan.

## Seguridad

- Los personalizados se sirven en **otro puerto** (el del servidor HTTP + 2, y su HTTPS en + 3) con una URL propia por
  overlay (`/o/<token>/`). Esa URL no sirve de nada en el servidor principal ni para otro overlay; *Nueva URL* la cambia.
- La página tiene una CSP estricta: solo carga archivos de su propia carpeta (más los avatares e imágenes de regalos de
  TikTok y Twitch). No hay acceso a internet, a la API local de HiveBuzz ni a otros overlays.
- Solo **leen**: los eventos y canales declarados en su manifiesto. Lo único que pueden enviar es su propio estado.
- Inserta siempre el texto de los usuarios con `textContent` o `HB.el`, nunca con `innerHTML`.
- La copia de seguridad incluye los overlays importados (archivos, ajustes y estado); los vinculados a una carpeta son
  de tu equipo y no se incluyen.
