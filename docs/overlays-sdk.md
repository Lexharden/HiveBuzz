# SDK de overlays personalizados (v1)

Un overlay personalizado es una página HTML con JavaScript que HiveBuzz sirve en tu equipo y que recibe los eventos de
tu LIVE. Se puede **importar** (un `.html` suelto o un paquete `.hbo`), crear desde una **plantilla** o **vincular** una
carpeta para desarrollarlo (se recarga solo al guardar). Todo se gestiona en *Overlays → Mis overlays*.

> Las plantillas incluidas (`src-tauri/resources/overlay-templates/`) son el mejor punto de partida. *Árbol de donadores*
> es un ejemplo completo: estado guardado, canal `goals`, ajustes de todos los tipos y animaciones.

## Crear tu overlay en 5 pasos

1. **Parte de algo**: *Mis overlays → + Nuevo overlay → Desde una plantilla → Editar en carpeta…* copia una plantilla a
   una carpeta tuya (con `hivebuzz.d.ts` para el autocompletado y una guía). O duplica un overlay integrado (ver
   abajo), o crea una carpeta con un `index.html`.
2. **Vincúlala** (si no lo hizo ya la plantilla): *Vincular carpeta…*. Desde ese momento HiveBuzz la vigila.
3. **Edita** `index.html` y `manifest.json` con cualquier editor (VS Code, el Bloc de notas…). Al guardar, el overlay se
   recarga solo en la vista previa y en OBS.
4. **Prueba** con el *Simulador* (regalos, follows, likes) sin estar en directo. Si el punto se pone amarillo, debajo de la
   vista previa sale el error del manifiesto.
5. **Comparte**: *Exportar .hbo…* crea un paquete que cualquiera importa con *Importar archivo*.

## Duplicar un overlay integrado

Para cambiar algo más que el aspecto de un overlay integrado (para el aspecto basta su CSS personalizado, ver
[overlays-css.md](overlays-css.md)), abre el overlay y usa *Duplicar como overlay personalizado*. La copia aparece en
*Mis overlays* con tu configuración actual como predeterminada y se puede editar entera: HTML, CSS y JavaScript.
*Duplicar en una carpeta…* la escribe en una carpeta tuya y la vincula, así que cada cambio que guardes se ve al momento.

- La carpeta lleva `index.html` (la página del original, que carga el SDK), `common.css` (el estilo común: variables
  `--hb-*`, tarjetas, anclaje), `manifest.json` (los ajustes del original), los tipos del SDK y una guía.
- La página llama a `HB.start({ id: "…", … })`: con `id`, la configuración se aplica también como estilo común, igual
  que en el original. Si lo quitas, el estilo queda en tus manos.
- Es una copia del momento: las mejoras futuras del overlay integrado no le llegan.
- Las fuentes de tu biblioteca no llegan a los overlays personalizados: el ajuste *Fuente* de la copia admite el nombre
  de una fuente del sistema (o añade un ajuste `file` con `"accept": "font"`).
- Tiene otra URL (la de los overlays personalizados): cámbiala en OBS si sustituye al original.
- Las **alertas** no se pueden duplicar: reciben tus reglas y archivos de la biblioteca, que un overlay personalizado no
  puede usar.

## Pedírselo a una IA (sin saber programar)

En *Mis overlays → + Nuevo overlay → Créalo con IA* hay dos botones, **Copiar para overlay normal** y **Copiar para overlay 3D**: copian un texto con
todas las reglas del SDK (formato, eventos, ajustes y lo que no se puede usar) listo para pegar en ChatGPT, Claude o
Gemini. Solo tienes que rellenar el bloque **MI IDEA**.
El de 3D incluye un ejemplo con three.js que ya funciona; el modelo `.glb` lo eliges tú después en los ajustes del overlay.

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
| La página sale en blanco | Usa una librería o fuente de internet (CDN, Google Fonts, GSAP) | «El overlay no tiene internet: quita las librerías externas y hazlo con CSS/JS dentro del archivo». Para 3D, usa las instrucciones de **overlay 3D**. |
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
vídeo `mp3 ogg wav m4a mp4 webm`, fuentes `woff woff2 ttf otf`, 3D `glb gltf bin ktx2 hdr` y WebAssembly `wasm`. **No hay límite** de
archivos, de tamaño ni de carpetas: la única guarda es el espacio en disco (HiveBuzz deja siempre 512 MB libres y avisa
antes de empezar si un paquete no cabe). Las copias largas muestran el progreso y se pueden cancelar sin dejar nada a
medias. Los archivos ocultos, `__MACOSX`, `Thumbs.db` y `desktop.ini` se ignoran.

### 3D (three.js u otra librería)

**En un solo archivo:** HiveBuzz sirve three.js (r187) y su `GLTFLoader`, así que un `index.html` suelto puede usarlos sin
llevarlos dentro (desde la versión siguiente a la 0.10.1; en las anteriores esas rutas no existen):

```html
<script type="importmap">
  { "imports": { "three": "/sdk/v1/three/three.module.min.js", "three/addons/": "/sdk/v1/three/addons/" } }
</script>
```

**En una carpeta, con otra versión u otros complementos:**

Funciona igual que en una web, con la librería **dentro** de la carpeta (no hay internet). La plantilla *Lluvia de
regalos 3D* es un ejemplo completo: trae three.js en `lib/`, lo carga con un *import map* y deja elegir un modelo
`.glb` en sus ajustes (`"kind": "file", "accept": "model"`).

```html
<script type="importmap">{ "imports": { "three": "./lib/three.module.min.js", "three/addons/": "./lib/addons/" } }</script>
<script type="module">
  import * as THREE from "three";
  const renderer = new THREE.WebGLRenderer({ alpha: true }); // fondo transparente en OBS
</script>
```

- Otros complementos de three.js: copia el archivo de `node_modules/three/examples/jsm/` a `lib/addons/` con la misma
  ruta. También vale compilar todo con Vite o Bun en un único `.js`.
- Los decodificadores en WebAssembly (Draco, meshopt, Basis/KTX2) se cargan desde la carpeta: la política de seguridad
  deja ejecutar `.wasm` propio, pero no `eval`.
- Rendimiento: OBS también está codificando el directo. Usa `renderer.setPixelRatio(1)` y para el bucle de dibujo
  cuando no haya nada que animar. Si OBS tiene desactivada la aceleración por hardware de las fuentes de navegador, no
  hay WebGL.

### `.hbignore`

En una carpeta vinculada puedes tener archivos de trabajo que no deben ir en el overlay. Ponlos en un archivo
`.hbignore` en la raíz, un patrón por línea (como `.gitignore`): `*.psd`, `src/` (solo carpetas si acaba en `/`),
`docs/**`, `build/*.map`. Un patrón sin `/` vale para cualquier carpeta; con `/`, se cuenta desde la raíz. Las líneas
con `#` son comentarios. `node_modules` nunca se incluye. Lo ignorado no se exporta ni recarga el overlay al cambiar.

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
| `HB.state.get()` / `HB.state.set(obj)` | Estado propio del overlay: un objeto JSON que HiveBuzz guarda (sobrevive a recargas de OBS y a reinicios). Varias llamadas seguidas se envían juntas (cada ~0,5 s). Sin límite práctico: si es muy grande se envía por HTTP solo. |
| `HB.files.put(nombre, datos)`, `.get`, `.text`, `.json`, `.url`, `.list()`, `.remove` | **SDK 2.** Archivos propios del overlay (partidas, imágenes generadas, grabaciones…). Nombre de una sola parte con una extensión permitida. Sin límite más allá del disco; viajan en la copia de seguridad y se borran con *Reiniciar estado*. |
| `HB.asset(valor)` | **SDK 2.** URL del archivo elegido por el usuario en un ajuste `file` (su valor en `config`), o `null`. |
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
    { "key": "title", "label": "Título", "kind": "text", "default": "", "maxLen": 60 },
    { "key": "message", "label": "Mensaje", "kind": "text", "multiline": true },
    { "key": "words", "label": "Palabras", "kind": "list", "default": ["hola", "gracias"], "maxItems": 100 },
    { "key": "logo", "label": "Logo", "kind": "file", "accept": "image" }
  ]
}
```

| Campo | Reglas |
|---|---|
| `sdk` | Obligatorio; `1` o `2`. Los tipos `list` y `file` y `multiline` necesitan `2`. Un overlay que pide un SDK más nuevo no se importa. |
| `name` | Obligatorio. `version`, `author` y `description`, opcionales. Sin límite de longitud. |
| `entry` | Página de entrada (`.html` dentro del overlay); por defecto `index.html`. |
| `size` | Tamaño sugerido para la fuente de navegador. |
| `subscribe.events` | Tipos de evento que recibe. Sin el campo, **todos**; `[]` = ninguno. |
| `subscribe.channels` | Canales públicos que recibe (tabla de arriba). |
| `settings` | Sin límite (con muchos, el formulario añade un buscador y grupos plegables). `key`: letra inicial y luego letras, números o `_`. `label`: texto o `{ "es": …, "en": … }` (por defecto, la clave). `group`: `style` o `behavior` (por defecto). |

Tipos de ajuste:

| Tipo | Valor | Opciones |
|---|---|---|
| `color` | `"#RRGGBB"` | |
| `number` | número | `min`, `max`, `step`; el `default` debe ser `min + n·step`. |
| `select` | texto | `options`: pares `[valor, etiqueta]`, sin límite. |
| `bool` | `true`/`false` | |
| `text` | texto | `maxLen` opcional (con `"sdk": 1`, sin él son 100). `"multiline": true` (SDK 2) admite saltos de línea. |
| `list` | lista de textos | **SDK 2.** `default` (lista), `maxItems` y `maxLen` opcionales. El usuario escribe uno por línea. |
| `file` | nombre interno o `""` | **SDK 2.** `accept`: `image` (por defecto), `audio`, `video`, `font`, `model` (`.glb`) o `any`. El archivo se copia a HiveBuzz; úsalo con `HB.asset(config.clave)`. |

`maxLen` y `maxItems` son límites **tuyos**: solo existen si los pones. HiveBuzz dibuja el formulario, valida lo que
guarda el usuario (acota números, avisa si un texto se pasa, descarta valores desconocidos) y lo envía a `onConfig`.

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
- Lo que una página puede escribir se limita a su propio estado y a sus archivos (`HB.files`), en una carpeta solo
  suya y sin rutas: no puede tocar nada más del equipo.
- La copia de seguridad incluye los overlays importados (archivos, ajustes, estado, archivos guardados con `HB.files` y
  los elegidos en ajustes `file`); los vinculados a una carpeta son de tu equipo y no se incluyen.
