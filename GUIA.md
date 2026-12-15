# Guía de HiveBuzz – paso a paso

HiveBuzz es una app de escritorio **gratis** para streamers de TikTok LIVE. Todo corre en tu PC: no hay servidor
de por medio. Se conecta a tu LIVE, convierte lo que pasa (regalos, chat, follows…) en **eventos** y tú decides
qué hacer con ellos: sonidos, alertas en pantalla, voz, puntos, OBS, etc.

> Estado honesto: está todo programado y probado con simulaciones, pero **no se ha probado con un LIVE real, Spotify
> real ni OBS real**. Si algo falla en vivo, mira la pestaña *Ajustes → Registro*.

---

## 1. Cómo funciona (en 30 segundos)

```
TikTok LIVE → HiveBuzz lee los eventos → REGLAS ("si pasa X, haz Y") → ACCIONES
                                      ↘ overlays (OBS), puntos, metas, estadísticas
```

- **Regla** = *cuándo* (regalo, follow, comando de chat…) + *condiciones* (cooldown, rol, probabilidad…) + *acciones*.
- **Acción** = algo que se ejecuta: sonido, alerta, voz, tecla, OBS, webhook…
- **Overlay** = una página web que pegas en OBS como *Browser Source*; muestra alertas, chat, metas, etc.
- **Simulador** (pestaña Panel) genera eventos falsos: úsalo para probar todo sin estar en vivo.

Variables que puedes usar en los textos: `{user}` `{nickname}` `{gift}` `{count}` `{coins}` `{text}` `{args}` `{likes}`.

---

## 2. Arrancar

1. Instala requisitos (Rust, Bun, Node) y en la carpeta del proyecto: `bun install`.
2. Una vez: `bun run sidecar:build` (empaqueta el conector de TikTok).
3. Copia `.env.example` a `.env` y rellénalo si lo necesitas (todo es opcional). Comprueba con `bun run app:check`.
4. Desarrollo: `bun run app:dev`. Instalador final: `bun run app:build` (carga el `.env` solo).

---

## 2b. Cómo está organizada la app

Menú a la izquierda, agrupado por lo que quieres hacer: **Inicio** · **Automatización** (Reglas, Metas y timers) · **Comunidad** (Puntos y grupos, Estadísticas) ·
**Pantalla y sonido** (Overlays, Biblioteca, Voz) · **Conectar con otros** (OBS, Spotify, API) · **La aplicación** (Ajustes). Abajo del menú siempre ves si TikTok y Twitch están conectados.
Cada pantalla trae una frase que explica para qué sirve.

**¿Perdido?** Entra en **Ayuda** (en el menú): ahí está el **recorrido interactivo** (te enseña la app probándola contigo), la explicación de cada parte del menú, un glosario y respuestas rápidas. La primera vez que abras la app te lo ofrece solo.

## 3. Primer uso: conectar a tu LIVE

1. Pestaña **Panel** → escribe tu `@usuario` de TikTok → **Conectar**.
2. Estados: *Desconectado → Esperando LIVE* (aún no abriste tu LIVE) *→ Conectado*. Si se cae, reconecta solo.
3. Verás los eventos pasar en el feed. Sin LIVE, usa el **Simulador** (botones de regalo, chat, follow…).
4. **Twitch:** en la tarjeta de Twitch escribe el nombre de tu canal y pulsa **Conectar**: ya se lee el chat, los bits y las suscripciones, sin iniciar sesión.
   Para ver también **seguidores nuevos**, saber si estás en directo y cuántos te ven, pulsa **Entrar con Twitch**: se abre twitch.tv/activate, escribes el código que ves en
   pantalla, aceptas y HiveBuzz lo detecta solo. (HiveBuzz no escribe en el chat de Twitch.)
5. **Primeros pasos:** en Inicio hay una lista que se va marcando sola (conectar, poner un overlay en OBS, probar una alerta, crear una regla).

---

## 4. Overlays (lo que se ve en pantalla)

1. Pestaña **Overlays**: elige uno (Alertas, Feed, Chat, Regalos recientes, Top donadores, Top likes, Metas, Timer,
   Contadores, Ruleta, Encuesta, Sonando ahora, Jarrón de regalos).
2. Cambia colores, fuente, posición, tamaño… la **vista previa** se actualiza al instante. Botón ▶ *Probar* manda ejemplos.
   **Alertas** funciona sin reglas: regalos, follows y suscripciones salen solos (ajústalo en *Comportamiento*).
3. En **Ajustes → Overlays** copia la URL del overlay.
4. En OBS: *Fuente → Navegador (Browser Source)* → pega la URL → ancho 1920, alto 1080. TikTok LIVE Studio no acepta
   direcciones `http://` («enlace no válido»): en *Ajustes → HTTPS* pulsa **Instalar certificado** (una sola vez; Windows
   pedirá confirmación) y usa el botón *Copiar (HTTPS)* o las URL de esa sección. Las URL HTTPS usan el nombre `hivebuzz.yafel.dev` (LIVE Studio no admite IPs ni `localhost`), que apunta a tu propio
   equipo y necesita internet para resolverse; si no lo hace, *Ajustes → HTTPS* te dice qué línea añadir al archivo hosts.
   El certificado es propio de tu equipo y solo vale para `localhost`, `127.0.0.1` y ese nombre.
5. ⚠️ La URL lleva tu token: **no la compartas**.
6. **Pantallas de alertas**: hay 5 de fábrica (*Alertas · Pantalla 1…5*) y puedes crear hasta 20 con *+ Añadir pantalla* (o quitar la última). Cada una es un overlay distinto con su propia URL, su estilo (posición, tamaño, fuente, animación…) y su propia cola: añade varias como *Navegador* en OBS, colócalas en sitios distintos y las alertas de pantallas diferentes se ven a la vez. En la acción *Alerta en overlay* eliges la **Pantalla** donde sale y, si quieres, cambias la animación o el tamaño de esa alerta. Solo la pantalla 1 muestra sola regalos, follows y suscripciones. Si quitas una pantalla, las reglas que la usaban pasan a la 1. Los vídeos con audio suenan en el overlay (*Volumen del vídeo* en la acción; en OBS, activa «Controlar audio mediante OBS» en la fuente Navegador para llevarlo a su propio canal). Para vídeos sin transparencia, la acción tiene *Fondo del vídeo*: quita el fondo negro o el verde sin filtros de OBS.
7. **Jarrón de regalos**: lleva su propia cuenta de monedas (no necesita meta). En Overlays → Jarrón de regalos fija el *objetivo*, suma, llena o vacía a mano, y personaliza forma, colores, olas, burbujas, textos y efecto al llenarse. Con «Una meta de monedas» como origen sigue una meta de «Metas y timers».
   Los dólares son una **estimación**: monedas × la tasa que pongas (0,005 por defecto, aprox. lo que recibe el creador
   tras la comisión de TikTok). No incluyen impuestos ni cambios del programa de pagos; no los uses como ingresos reales.

### 4b. Mis overlays (overlays personalizados)

¿Quieres algo que no trae HiveBuzz, como un árbol de Navidad donde cada donador aparece como una esfera y se enciende al
llegar a la meta? En **Overlays → Mis overlays → + Nuevo overlay** tienes tres caminos:

1. **Importar archivo**: un `.html` o un paquete `.hbo` que te pasaron. Antes de importarlo ves su nombre, autor, qué
   eventos recibe y cuántos ajustes tiene.
2. **Desde una plantilla**: *Últimos eventos*, *Lista de donadores*, *Barra de meta* y *Árbol de donadores*. *Usar tal
   cual* lo añade listo; *Editar en carpeta…* copia la plantilla a una carpeta tuya para modificarla.
3. **Vincular carpeta** (para crear el tuyo): HiveBuzz vigila la carpeta y recarga el overlay cada vez que guardas.

Cada overlay tiene su **URL propia** (*Copiar* / *Copiar (HTTPS)*), vista previa, sus **ajustes** (los define el propio
overlay), *Recargar*, *Exportar .hbo* para compartirlo, *Reiniciar estado* (p. ej. vaciar el árbol), *Nueva URL* y
*Eliminar*. El punto de color indica si funciona (verde), tiene errores (amarillo: sigue la última versión buena) o
no se encuentra su carpeta (rojo).

**¿Quieres el tuyo y no sabes programar?** En *+ Nuevo overlay → Créalo con IA* pulsa **Copiar para overlay
normal** o **Copiar para overlay 3D** (modelos `.glb` y figuras con three.js), pega las instrucciones en ChatGPT, Claude o Gemini, cambia el bloque *MI IDEA* por lo que quieres (qué se ve, qué pasa con cada
regalo, colores, tamaño y qué quieres poder ajustar) y guarda la respuesta como `index.html` para importarla. Para ir
afinándolo, guárdalo en una carpeta y vincúlala: cada versión nueva se ve al instante.

Son seguros por diseño: solo funcionan en tu equipo, no cargan nada de internet y solo **leen** los eventos del LIVE
(no pueden disparar reglas ni acciones). Aun así, importa solo overlays de gente en la que confías. Para crearlos, la
referencia del SDK está en [`docs/overlays-sdk.md`](docs/overlays-sdk.md).

---

## 5. Reglas: hacer que pasen cosas

Pestaña **Reglas → Nueva regla**:

1. **Nombre** (ej. "Gracias por la rosa").
2. **Cuándo (disparador)**: regalo (búscalo en el selector por nombre en español o inglés, alias o id; opcionalmente
   con monedas mínimas), follow, share, suscripción, entrada al LIVE,
   likes (cada N), comando de chat (`!sonido`), palabra clave, meta alcanzada, timer terminado, o *llamada a la API local*.
3. **Condiciones**: cooldown global y por usuario, roles (mod/suscriptor/seguidor), nivel mínimo, probabilidad, horario.
4. **Acciones** (en secuencia o paralelo, con retardo): elige el tipo y rellena el formulario.
5. **Guardar** y pulsa **Probar** (ignora condiciones) o usa el Simulador.

Un regalo se reconoce por cualquiera de sus nombres (español o inglés, alias), sin importar mayúsculas ni acentos,
y por cualquiera de sus ids (TikTok tiene variantes del mismo regalo con otro id). Vacío = cualquier regalo.

Los regalos grandes se adelantan en la cola. La cola tiene límite y caducidad; sobrevive a un cierre de la app.

### Reglas exclusivas para ciertos espectadores (grupos)
En **Puntos y grupos → Grupos** creas listas de usuarios (VIPs, amigos…). Luego, en cualquier regla, en *Condiciones* eliges **Solo para estos grupos** (o **Excluir estos grupos**). Ejemplos:
- **Comando solo para VIPs**: regla con disparador *Comando* (`!vip`) + «Solo para: VIPs».
- **Animación propia cuando un VIP regala una ballena**: regla con disparador *Regalo* (Whale) + «Solo para: VIPs» + acción *Alerta en overlay* con su vídeo y sonido. Activa **Reemplaza a las reglas generales** para que, cuando el VIP regale, no se dispare además la animación normal de la ballena.
- **Regla general «todos menos VIPs»**: la misma ballena de siempre con «Excluir: VIPs».
Los usuarios se reconocen por su @ (sin importar mayúsculas ni el `@`), y puedes limitarlos a TikTok o a Twitch. Si alguien cambia de @, actualízalo en el grupo. Si borras un grupo, las reglas que lo exigían dejan de dispararse para todos.

### Tipos de acción
| Acción | Para qué |
|---|---|
| Reproducir sonido | Sonidos de tu biblioteca (volumen por sonido; varios = al azar) |
| Alerta en overlay | Imagen/GIF/video + texto con variables, en la pantalla de alertas que elijas |
| Texto a voz | Lee un texto con la voz elegida |
| Modificar meta / Controlar timer | Sumar progreso, extender el subathon… |
| Sumar/restar puntos | Premiar o cobrar puntos |
| Girar la ruleta / Lanzar encuesta | Interacción con el chat |
| Webhook HTTP | Avisar a IFTTT, Home Assistant, Streamer.bot… |
| Comando TCP / WebSocket | Hablar con juegos o mods |
| Simular teclas | Pulsar teclas en un juego (solo Windows) |
| OBS Studio | Cambiar escena, mostrar/ocultar fuente, filtros, grabar |

---

## 6. Sonidos, imágenes y voz

- **Biblioteca**: importa sonidos (mp3, wav, ogg, flac) e imágenes/GIF/video (png, jpg, gif, webp, mp4, webm). Ponles
  nombre y volumen; el botón *Escuchar* los previsualiza.
- **Catálogo de regalos** (en *Biblioteca*): la lista oficial de TikTok con imagen, precio e id, más lo que HiveBuzz
  aprende en tus directos. Si un regalo sale con otro nombre en tu idioma, edítalo y pon su nombre en español:
  las reglas, metas y timers lo reconocerán por los dos. *Quitar mis cambios* lo devuelve a la lista oficial.
- **Voz (TTS)**: instala **Piper** (offline, un clic) y una voz, o usa las voces de Windows / Edge-TTS. También puedes
  importar tu propio modelo de Piper (`.onnx` + `.onnx.json`) en *Voces personalizadas*.
  En *No hablar encima de ti* activa el micrófono: la voz se calla mientras hablas y luego repite la palabra cortada
  (o el mensaje, o lo salta). Ajusta la sensibilidad mirando el medidor y usa audífonos.
- **Plantillas de reglas**: en *Reglas → 📋 Plantillas* añade con un clic agradecimientos, bienvenida, !discord, !redes…
  - *Lectura del chat*: lee comentarios con filtros (solo `!tts`, roles, donadores recientes, usuarios ignorados).
    Con *Leer siempre a los moderadores* (activo de fábrica) los mods se leen aunque no cumplan el rol, el nivel ni hayan donado.
  - Filtros de groserías, enlaces, emojis, letras repetidas y límite de caracteres. Voz única, por rol, aleatoria por usuario o aleatoria en cada mensaje.
  - *Voces por usuario*: asigna una voz fija a un `@usuario`; gana al modo de voz (solo la voz propia de una regla manda más).
  - **TikTok y Twitch van por separado**: elige la plataforma arriba y cada una tiene su lectura, voces, velocidad, volumen
    y filtros (con *Copiar a…* pasas una configuración a la otra). Las reglas usan la de la plataforma de quien las dispara.
  - Botón **Saltar** para cortar lo que está sonando.

---

## 7. Metas y timers (pestaña "Metas y timers")

- **Meta**: barra de progreso de likes, follows, shares, suscripciones, monedas o un regalo concreto. Al llegar:
  se queda completa, se reinicia o sube el objetivo. Dispara el disparador *Meta alcanzada*.
- **Timer / subathon**: cuenta atrás que los regalos/likes/follows extienden (con tope). Dispara *Timer terminado*.
- Una **sesión** nueva empieza sola al reconectar tras terminar un LIVE (se puede forzar a mano).

---

## 8. Puntos, grupos, ruleta y encuestas (pestaña "Puntos y grupos")

> **HiveBuzz no escribe en el chat de TikTok.** TikTok solo permite enviar mensajes a través de un servicio de pago
> de terceros (Euler Stream) y no hay forma gratuita, así que no hay bot de chat. Tu chat se *lee* (comandos,
> palabras clave, votos) y se responde con alertas en pantalla, voz y sonidos.

1. **Puntos**: se ganan por ver, comentar, likes, shares, follows, suscripciones y monedas. Tabla de espectadores
   con edición e importación/exportación CSV.
2. **Recompensas**: crea una regla con disparador *comando de chat* y ponle **coste en puntos**; el espectador la
   "canjea" escribiendo el comando (si falla, se le devuelven los puntos).
3. **Ruleta**: define premios con pesos; se lanza con la acción *Girar la ruleta* o el botón de prueba.
4. **Encuesta**: pregunta + 2 a 8 opciones; el chat vota escribiendo el número. Overlay de resultados.

---

## 9. Integraciones (pestaña "Integraciones")

### OBS
1. En OBS: *Herramientas → Ajustes del servidor WebSocket → Activar* (OBS 28+).
2. En HiveBuzz: host `127.0.0.1`, puerto `4455`, contraseña → **Guardar** → **Probar conexión**.
3. En una regla añade la acción *OBS Studio*. Con "Revertir tras (ms)" una fuente se muestra unos segundos y se oculta sola.

### Simular teclas
- Escribe la combinación (`ctrl+shift+f5`) y en **Ventanas permitidas** el título o `.exe` del juego (`Minecraft`).
  Si la ventana activa no coincide, **no envía nada**. No dejes "cualquier ventana" salvo que sepas lo que haces.

### Webhook y comandos de red
- Webhook: URL, método, cuerpo JSON (los textos con variables se escapan solos). El botón **Probar** lanza la petición con datos de ejemplo y enseña el estado, el tiempo y la respuesta. «Reintentos» (0 a 3) repite ante fallos de red, 429 y 5xx; déjalo en 0 si repetir la petición duplicaría su efecto.
- TCP/WebSocket: host+puerto o URL y un mensaje con variables.

### API local (para scripts, Streamer.bot, mods)
1. Crea una regla con disparador **Llamada a la API local** y ponle un nombre (`mi-accion`).
2. Desde otro programa:
   `curl -X POST "http://127.0.0.1:PUERTO/api/trigger" -H "Authorization: Bearer TU_TOKEN" -H "Content-Type: application/json" -d "{\"name\":\"mi-accion\",\"vars\":{\"user\":\"ana\"}}"`
   (la pestaña muestra el comando ya con tu puerto y token). Responde 202 si se encoló.
3. También hay un WebSocket con todos los eventos en vivo. Todo solo escucha en `127.0.0.1` y exige el token.

### Spotify (peticiones de canciones)
1. La primera vez, abre *Integraciones → Spotify → Configurar mi app de Spotify* y sigue los 5 pasos (crear una
   app gratis en developer.spotify.com, pegar la Redirect URI, añadir tu cuenta en *User Management* y copiar el
   Client ID). Después pulsa *🎵 Conectar con Spotify*, inicia sesión en el navegador y acepta: verás "✅ Conectado".
2. Tus espectadores escriben `!sr nombre o enlace de la canción` y se agrega a tu cola; `!song` dice qué suena.
   (Quién puede pedir, coste en puntos, máximo por persona, etc. están en "Opciones de las peticiones", con
   valores razonables ya puestos.)
3. Añade el overlay **Sonando ahora** a OBS. Con **Próximas canciones** también se ve la cola (siempre, o solo unos segundos cuando alguien escribe `!cola`).
- **Reproductor** (Integraciones → Spotify): botones para saltar, volver, pausar, reanudar y subir o bajar el volumen, y la lista de lo que viene.
- **Control por chat** (opcional, desactivado de fábrica): `!skip`, `!pausa`, `!play`, `!volumen 30` / `!volumen +` / `!volumen -` para moderadores (o el rol que elijas) y `!cola` para todos. Con *Votos para saltar* mayor que 0, cualquiera puede votar `!skip`. Las respuestas quedan en el registro: HiveBuzz no escribe en el chat.
- **Reglas**: la acción *Controlar Spotify* salta, pausa, reanuda o cambia el volumen (p. ej. «si llega una rosa, saltar la canción»).
- *No repetir*: rechaza una canción que ya está en la cola o sonó hace poco.
4. Requisitos de Spotify: tener Spotify abierto y reproduciendo, y cuenta **Premium** (sin Premium no se puede encolar).
- Si aparece **"403 Forbidden"**, tu cuenta no está en *User Management* de la app de Spotify (o la cuenta dueña
  de la app no tiene Premium). Añádela y vuelve a conectar.

---

## 10. Estadísticas, perfiles, copias de seguridad

- **Estadísticas**: una fila por LIVE: monedas, pico de espectadores, regalos por tipo, top donadores…
- **Perfiles** (*Ajustes*): guarda tus reglas+overlays con un nombre ("Minecraft", "Charla") y cámbialos de un golpe.
- **Exportar/Importar**: un `.zip` con reglas, metas, timers, overlays, perfiles, ajustes, sonidos, imágenes, los
  regalos que corregiste a mano en el catálogo y tus overlays personalizados importados (los vinculados a una carpeta no
  se incluyen; al importar, los personalizados se suman a los que ya tienes).
  Importar se aplica **al reiniciar** y **sustituye** lo actual. No incluye contraseñas ni tokens, pero sí lo que
  pongas en reglas (p. ej. cabeceras de un webhook).

---

## 11. Ajustes de la app

- Idioma **Español / English** (UI y overlays), cerrar a la **bandeja**, iniciar con Windows (minimizado opcional).
- **Registro (logs)**: ver, filtrar por nivel y guardar en archivo; útil para reportar problemas.
- **Actualizaciones**: lista las versiones publicadas del repositorio oficial y permite instalar la que elijas (también una anterior). Para publicar versiones necesitas generar una clave
  (`bunx tauri signer generate`), poner la pública en `src-tauri/tauri.conf.json → plugins.updater.pubkey` y los
  secretos de GitHub (detalle en el README). Sin clave pública no se actualiza nada.

---

## 12. Seguridad en una línea

El servidor solo escucha en tu PC (`127.0.0.1`), los overlays/API piden token, y los secretos (Twitch,
contraseña de OBS, Spotify) van al **llavero del sistema**, nunca a la base de datos.

## 13. Si algo no funciona

| Síntoma | Qué mirar |
|---|---|
| No conecta | Estado en el Panel; *Ajustes → Registro* |
| Overlay vacío en OBS | URL completa con token; servidor local sin error en Ajustes; puerto libre |
| Spotify no encola | Premium, dispositivo activo, Redirect URI exacta, "Conectado" en verde |
| Spotify: 403 Forbidden | Añade tu cuenta en *Settings → User Management* de tu app de Spotify y reconecta |
| Las teclas no se envían | La ventana activa debe estar en la lista blanca; si el juego es "administrador", abre HiveBuzz igual |
| Voz no suena | Instala Piper y una voz en la pestaña Voz, o elige una voz de Windows |

Lo que **no** existe: Minecraft/RCON (descartado). Para mods con socket propio usa *Comando TCP/WebSocket*.
