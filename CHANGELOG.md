# Changelog

Formato basado en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/).

## [Sin publicar]

## [0.11.0] - 2026-12-15

### Añadido
- **Instrucciones para la IA de overlays 3D.** En *Créalo con IA* hay ahora dos botones: *Copiar para overlay normal* y *Copiar para overlay 3D*, este con las reglas de three.js y un ejemplo que carga tu modelo `.glb`.
- Los overlays personalizados de un solo archivo pueden usar three.js sin incluirlo: HiveBuzz lo sirve en `/sdk/v1/three/`.

### Corregido
- Los overlays personalizados ya muestran las texturas incluidas dentro de un modelo `.glb` (por ejemplo, en *Lluvia de regalos 3D*); antes la política de seguridad las bloqueaba.

## [0.10.1] - 2026-12-15

### Añadido
- **Autodesplazamiento en *Eventos en vivo*.** Un interruptor «Auto-desplazar» (activado por defecto, se recuerda) baja la lista con cada evento. Si subes a leer, se pausa y aparece «↓ N eventos nuevos» para volver al final.

### Corregido
- *Eventos en vivo* dejaba de bajar solo al llegar a 300 eventos, y al bajar arrastraba también la página de Inicio.

## [0.10.0] - 2026-12-14

### Añadido
- **CSS personalizado en los overlays integrados** (chat, regalos, tops, metas, alertas…): en *Estilo* puedes escribir tu propio CSS para cambiar su aspecto por completo. Se aplica al momento, viaja en los temas y no puede cargar nada de internet salvo imágenes. Las tarjetas de chat, feed y regalos llevan atributos para dar estilo a casos concretos (`data-platform`, `data-user`, `data-mod`, `data-sub`, `data-gift`). Guía con clases, variables y ejemplos en `docs/overlays-css.md`.
- **Duplicar un overlay integrado como overlay personalizado**: cada overlay (menos las alertas) tiene *Duplicar como overlay personalizado*, que crea una copia editable por completo (HTML, CSS y JavaScript) con tu configuración actual, en una carpeta tuya vinculada o dentro de HiveBuzz.

### Corregido
- Los overlays personalizados ya muestran las carátulas de Spotify (canales `nowplaying` y `songqueue`); antes la política de seguridad las bloqueaba.

## [0.9.0] - 2026-12-14

### Añadido
- **Overlays en 3D**: nueva plantilla **Lluvia de regalos 3D**, hecha con three.js (incluido en la plantilla): cada regalo hace caer piezas 3D que rebotan, con tu propio modelo `.glb` o un hexágono de miel. Los ajustes de tipo archivo aceptan modelos (`"accept": "model"`).
- Los overlays personalizados admiten archivos `.wasm`, `.ktx2` y `.hdr`, y pueden ejecutar su propio WebAssembly: funcionan los modelos comprimidos con Draco o meshopt, las texturas KTX2 y los mapas de entorno HDR.

### Corregido
- **Volver a una versión anterior ya no puede dejar la app sin arrancar**: en *Ajustes → Actualizaciones*, las versiones que no pueden abrir tus datos (anteriores a la última actualización de la base de datos, p. ej. la 0.6.x si ya usas la 0.7 o posterior) aparecen como *no compatible* y no se ofrece instalarlas. Antes se instalaban y HiveBuzz fallaba al abrirse.
- **Actualizar ya no choca con el conector de TikTok**: antes de instalar, HiveBuzz detiene el conector y espera a que termine, para que el instalador pueda sustituirlo sin el error de «archivo en uso». Si la instalación no sigue adelante, el conector vuelve solo y recupera la conexión. Al cerrar la app también se espera a que termine (como mucho unos segundos) en lugar de dejarlo cerrándose por su cuenta.

## [0.8.0] - 2026-12-11

### Añadido
- **Overlays personalizados sin límites**: ya no hay tope de archivos, tamaño, carpetas, ajustes, opciones ni longitud de los textos del manifiesto. La única guarda es el espacio en disco: HiveBuzz deja siempre 512 MB libres y avisa antes de empezar si algo no cabe.
- **Progreso y cancelar** al importar, exportar o crear un overlay desde una plantilla: las copias grandes muestran cuánto llevan y se pueden cancelar sin dejar nada a medias.
- **SDK 2 para creadores** (`"sdk": 2`): ajustes de tipo **lista** (uno por línea), **archivo** (el usuario elige una imagen, sonido, vídeo o fuente y el overlay lo usa con `HB.asset`) y **texto de varias líneas**; `HB.files` para guardar archivos propios (partidas, imágenes…) y estado sin el tope de 64 KB. Los overlays con `"sdk": 1` siguen funcionando igual.
- **`.hbignore`** en las carpetas vinculadas: excluye archivos de trabajo (`*.psd`, `src/`…) al exportar; `node_modules` nunca se incluye. Vincular una carpeta con archivos de trabajo ya no falla.
- Con muchos ajustes, el formulario de un overlay añade un **buscador** y **grupos plegables**.

### Mejorado
- Un texto de un ajuste que se pasa de su límite ahora **avisa** en vez de recortarse sin decir nada.
- La copia de seguridad incluye también los archivos de los overlays personalizados (los de `HB.files` y los elegidos en sus ajustes), y el estado va en su propio archivo: ya no hay tope de overlays ni de tamaño.
- El estado de los overlays personalizados se carga al abrirlos y no al arrancar la app.

## [0.7.1] - 2026-12-10

### Mejorado
- **Aviso claro si la base de datos es de una versión más nueva**: si abres una copia antigua de HiveBuzz (por ejemplo, quedó una instalación vieja junto a la nueva), en vez del error técnico de migraciones ahora dice qué versión es, hasta qué esquema llega y que revises si hay dos instalaciones. La pantalla de fallo de arranque muestra además la versión de la app.
- **Copia de seguridad antes de migrar**: al actualizar, si la base cambia de esquema se guarda antes una copia (`hivebuzz.db.pre-migracion-N.bak`) en la carpeta de datos, por si hay que volver a una versión anterior.

## [0.7.0] - 2026-12-08

### Añadido
- **Overlays personalizados** (*Overlays → Mis overlays*): importa un overlay hecho por otros (`.html` o paquete `.hbo`), créalo desde una plantilla (*Últimos eventos*, *Lista de donadores*, *Barra de meta* y el ejemplo *Árbol de donadores*: cada donador es una esfera y el árbol se enciende al llegar a la meta) o vincula una carpeta para crear el tuyo con HTML y JavaScript: se recarga solo al guardar. Cada uno tiene su URL, vista previa, ajustes propios (los declara su manifiesto y HiveBuzz dibuja el formulario), estado guardado que sobrevive a reinicios y *Exportar .hbo* para compartirlo. Funcionan solo en tu equipo, en un puerto aparte, sin acceso a internet ni a reglas o acciones: solo leen los eventos del LIVE. Guía para creadores en `docs/overlays-sdk.md`.
- **Crea overlays con IA sin saber programar**: en *+ Nuevo overlay → Créalo con IA*, un botón copia las instrucciones completas del SDK para pegarlas en ChatGPT, Claude o Gemini; solo describes tu idea y guardas el `index.html` que te devuelve. Incluye pasos, consejos e ideas.
- **Árbol de donadores** (plantilla de ejemplo): estrella (clásica, destello, copo de nieve o corazón), esferas con la foto del donador, brillantes o de cristal en 5 paletas (más grandes para quien más dona), **cajas de regalo bajo el árbol con el nombre y las monedas de los mejores donadores**, guirnalda, luces cálidas o multicolor, estilo nevado o minimalista, nieve, barra de progreso, aviso de cada donador nuevo, destellos al encenderse y escala. En la vista previa muestra donadores de ejemplo.
- Licencia **MIT** (`LICENSE`).
- El flujo de release puede **firmar los instaladores de Windows con SignPath** (opcional, gratis para open source; ver README). Los archivos del auto-update se regeneran tras la firma.

### Mejorado
- **Las plantillas de overlays salen en inglés** si la app está en inglés (los textos que no hayas cambiado).
- **Puerto del servidor**: HiveBuzz usa el puerto elegido y los tres siguientes (HTTPS, overlays personalizados y su HTTPS); la ayuda lo explica y el máximo pasa a 65532 para que siempre quepan los cuatro.
- **La copia de seguridad incluye los overlays personalizados importados** (archivos, ajustes y estado). Los vinculados a una carpeta son de cada equipo y no viajan; al importar una copia, los personalizados se suman a los que ya tienes en lugar de borrarlos.

### Seguridad
- Actualizado `serde_json` a 1.0.157 por RUSTSEC-2026-0649 y RUSTSEC-2026-0650 (leer JSON no confiable podía desbordar la pila; importa más ahora que los overlays y las copias traen JSON de terceros), y `ws` del sidecar a 8.23.0 por GHSA-37g9-w4hg-h9qr (agotamiento de memoria con respuestas pong).

## [0.6.1] - 2026-11-25

### Añadido
- **Catálogo de regalos** (*Biblioteca → Catálogo de regalos*): HiveBuzz trae la lista oficial de regalos de TikTok (más de 680, con su imagen, precio e id) y aprende sola los que llegan en tus directos. Puedes buscar por nombre en español o en inglés, por alias o por id, y corregir a mano el nombre en español, el precio o el id.
- **Selector de regalos** en reglas, metas y timers: en lugar de escribir el nombre exacto, busca el regalo y elígelo con su imagen. Si escribes un nombre que no está en el catálogo también vale, y `#5655` elige por id.

### Mejorado
- **Los regalos se reconocen aunque cambien de nombre o de id**: una regla, meta o timer con «Rosa» salta con «Rose», sin importar mayúsculas ni acentos («corazon» = «Corazón»), y las variantes de un mismo regalo (mismo nombre y precio, otro id) cuentan como el mismo. Dos regalos con el mismo nombre y distinto precio siguen siendo distintos. Las reglas guardadas no cambian.
- **El simulador manda regalos reales** del catálogo (id, nombre, precio e imagen), así las reglas con regalos concretos se pueden probar sin estar en vivo.
- **La copia de seguridad incluye tus regalos hechos a mano**. Lo aprendido en directo se queda en cada equipo.
- **`{giftimage}` ya no queda vacío**: si TikTok manda un regalo sin imagen, se usa el icono oficial del catálogo o, si no lo hay, la imagen incluida en HiveBuzz.

### Seguridad
- Actualizado el SQLite integrado (`libsqlite3-sys` 0.40, vía sqlx 0.9.1) por la vulnerabilidad CVE-2026-119375 (RUSTSEC-2026-0459), y `zip` a 9.8 por RUSTSEC-2026-0548.

## [0.6.0] - 2026-11-13

### Añadido
- **Aviso si se cae la conexión con HiveBuzz en la bandeja**: si se pierde la conexión con TikTok o Twitch mientras la ventana está oculta, sale una notificación del sistema (y otra cuando se recupera). Desconectar a mano o que termine el LIVE no avisan. Se desactiva en *Ajustes → Aplicación*.
- **HiveBuzz recuerda el tamaño y la posición de la ventana** (y si estaba maximizada) entre una sesión y otra.

### Corregido
- **Reiniciar HiveBuzz desde la app ya no pierde datos**: el botón de reinicio (tras importar una configuración o cambiar el puerto) cerraba al instante, sin guardar las metas, los puntos, los timers ni las estadísticas pendientes de los últimos segundos. Ahora reinicia igual que al cerrar normalmente.

### Mejorado
- **Arranque sin ventana en blanco**: la ventana aparece al instante con una pantalla de carga mientras HiveBuzz prepara la base de datos, los servidores y la conexión. Si algo impide arrancar (por ejemplo, el puerto ocupado), ahora se ve el motivo con un botón *Reintentar*; antes la app se cerraba sin decir nada.
- **Errores en tu idioma**: los mensajes de error más comunes (formatos y tamaños de archivo, usuario de TikTok o canal de Twitch no válidos, puerto, voces de TTS, Spotify, navegador, inicio con el sistema, ruleta) salen en inglés si la app está en inglés, y los fallos de base de datos, archivos o llavero llevan el prefijo traducido. Los demás se irán traduciendo.
- **Importar y exportar archivos es más estricto**: todas las rutas que llegan del selector de archivos (sonidos, medios, fuentes, voces de Piper, CSV de espectadores, copias, temas y registros) se validan igual: ruta completa, sin `..` y con la extensión esperada.
- **Menos trabajo durante el directo**: las pantallas de Reglas (cola), Metas y timers, Encuesta, Jarrón y Spotify ya no preguntan cada segundo si algo cambió; HiveBuzz les avisa solo cuando cambia, y los timers cuentan en pantalla por su cuenta. Con la ventana en la bandeja la interfaz no recibe nada y se pone al día al volver a abrirla (los últimos 300 eventos del feed se conservan).
- **El menú del icono de la bandeja cambia de idioma** al cambiarlo en Ajustes (antes había que reiniciar).
- **La ventana ya no se congela por una operación lenta**: ninguna acción de la interfaz se ejecuta en el hilo de la ventana (activar el inicio con Windows, guardar la contraseña de OBS, cerrar sesión en Spotify o Twitch, probar overlays…).
- **Un error en una pantalla ya no deja la ventana en blanco**: esa pantalla muestra el aviso con un botón *Reintentar*, el resto de la app (alertas, voz, overlays) sigue funcionando y el detalle queda en el registro.

## [0.5.4] - 2026-11-13

### Añadido
- **Voces por usuario** (*Voz → Voces*): asigna una voz fija a espectadores concretos (`@usuario`). Suena siempre con esa voz, sea cual sea el modo (única, por rol o aleatoria); una regla con su propia voz sigue mandando. Cada plataforma tiene su lista.

### Corregido
- **Los moderadores no se leían** si tenías puesto un nivel de fan, de donador o «donadores recientes»: esos filtros se exigían además del rol. Nueva opción *Leer siempre a los moderadores* (activa de fábrica): los mods se leen aunque no tengan nivel ni hayan donado; siguen respetando los usuarios ignorados, el cooldown, el comando `!tts` y los filtros de texto.

## [0.5.3] - 2026-11-06

### Añadido
- **Overlay «Top likes»**: ranking de quienes más likes («tap taps») dan en el directo, de la sesión o del día. Es un overlay aparte del de donadores (puedes tener los dos a la vez), con las mismas opciones: puestos, título, avatar, medallas y mostrar u ocultar los likes. Los likes del día se guardan en disco; lo simulado solo se ve en la sesión.

## [0.5.2] - 2026-11-05

### Corregido
- **HTTPS en TikTok LIVE Studio y Chrome**: el servidor rechazaba con «host no permitido» toda petición HTTP/2 (el protocolo que negocian por HTTPS), porque ahí el destino no viaja en la cabecera `Host`. Ahora se acepta el destino de HTTP/2 con las mismas reglas de siempre; los destinos ajenos siguen dando 403.
- Las peticiones rechazadas por destino quedan anotadas en `hivebuzz.log` (solo el `Host`, sin la URL ni el token), para diagnosticar clientes raros.

## [0.5.1] - 2026-11-05

### Mejorado
- **HTTPS con nombre de dominio**: TikTok LIVE Studio rechaza IPs y `localhost`, así que *Copiar (HTTPS)* usa ahora `https://hivebuzz.yafel.dev:…`, que apunta a tu propio equipo. El certificado se regenera con ese nombre: tras actualizar, vuelve a pulsar *Instalar certificado* en *Ajustes → HTTPS*. Si el nombre no se resuelve (sin internet o router que lo bloquea), Ajustes avisa y muestra la línea para el archivo hosts.
- Dependencias de JavaScript actualizadas (`undici`, `follow-redirects`) por avisos de `bun audit`.

## [0.5.0] - 2026-11-04

### Añadido
- **Overlays por HTTPS** para TikTok LIVE Studio (que no acepta `http://`). Certificado propio, restringido a `localhost`/`127.0.0.1`, con botón *Instalar certificado* en *Ajustes → HTTPS* y *Copiar (HTTPS)* en cada overlay. Escucha en el puerto HTTP + 1.
- **Cronómetro y restas en los timers**: además de la cuenta atrás, un timer puede ser un **cronómetro** que sube desde cero (con un tope opcional en el que se detiene y avisa). Las extensiones aceptan segundos **negativos** para restar tiempo («cada 100 monedas, −1 min»). Los timers guardados siguen funcionando igual.
- **Fuentes para los overlays** (*Biblioteca → Fuentes*): descarga cualquier fuente de Google Fonts por su nombre o sube tus archivos `.woff2`/`.ttf`/`.otf`. Se guardan en tu equipo y los overlays las usan sin conectarse a Google mientras estás en directo. Se eligen en la opción *Fuente* de cada overlay y de las capas de las alertas.
- **Capas libres en las alertas**: la acción *Mostrar alerta* admite hasta 8 capas de texto o imagen colocadas donde quieras (X e Y en %), con tamaño, color, negrita y fuente. Los textos admiten variables como `{nickname}`.
- **Temas de overlay**: *Exportar tema* e *Importar tema* guardan y aplican el estilo (colores, fuente, tamaños) de un overlay en un archivo `.json` que se puede compartir. Solo se aplican opciones de estilo válidas.
- **Quitar el certificado HTTPS** desde *Ajustes → HTTPS* (botón *Quitar certificado*), con confirmación; la instalación ahora comprueba que el certificado quedó de verdad en el almacén de confianza.
- **Las fuentes viajan en la copia de seguridad**: *Exportar/Importar configuración* incluye las fuentes de la biblioteca (se suman a las del equipo de destino, sin borrar las que ya tenías).
- **Ventana de novedades**: al abrir HiveBuzz tras actualizar se muestra qué hay de nuevo (las notas de este changelog; si te saltaste varias versiones, las últimas tres). Se puede volver a ver desde *Ayuda → Ver novedades*.
- **Plantillas nuevas y sugerencias inteligentes**: tres plantillas (*Alerta de regalo con capas*, *Aviso cuando termina un timer* y *Cada follow suma tiempo al timer*) y un bloque «Sugerencias para ti» que, según lo que ya tienes (timers, imágenes, fuentes, reglas), propone las que te sirven y aún no usas.

### Mejorado
- **Ayudas en un icono ⓘ**: los textos de ayuda largos ya no ocupan sitio ni se desbordan; salen en una burbuja al pulsar o pasar el ratón por el icono ⓘ (en tarjetas, campos de formulario, Ajustes, Overlays, timers y reglas). El texto de la URL de los overlays ahora explica el HTTPS para TikTok LIVE Studio.
- **MyInstants más compacto**: la búsqueda muestra solo los 3 primeros resultados, con un botón para ver el resto (y otro para volver a contraerlos).
- **Registros sin secretos**: los mensajes del registro (pantalla, `hivebuzz.log` y el archivo exportado para soporte) enmascaran automáticamente tokens, contraseñas y cabeceras `Bearer`, por si algún día se coló uno.
- **Pruebas de contrato con TikTok**: el sidecar ahora se prueba con mensajes que pasan por el codec protobuf real de la librería (con sus valores por defecto y campos nuevos desconocidos), para detectar cuanto antes un cambio de TikTok o de la librería.
- **Robustez**: el código de producción ya no admite `unwrap`/`expect`/`panic!` (lo exige el CI) y un fallo inesperado queda registrado en `hivebuzz.log`. El CI avisa de dependencias con vulnerabilidades conocidas.

### Eliminado
- **API key de Euler Stream**: ya no se usa. Se quita el apartado de Ajustes y, al arrancar, se borra la clave que hubiera en el llavero del sistema. La conexión a TikTok sigue igual (nivel gratuito).

## [0.4.3] - 2026-10-26

### Añadido
- **Los vídeos de la biblioteca suenan**: si el vídeo trae audio, ahora se oye en el overlay de alertas (antes salía siempre mudo). Cada alerta tiene *Volumen del vídeo* (0 = mudo). En OBS, activa «Controlar audio mediante OBS» en la fuente Navegador si quieres su propio canal en el mezclador.
- **Spotify: reproductor y control**. Botones en *Integraciones → Spotify* para saltar, volver, pausar, reanudar y cambiar el volumen, con la lista de próximas canciones (y quién pidió cada una).
- **Control por chat** (opcional): `!skip`, `!pausa`, `!play`, `!volumen N` / `+` / `-` para moderadores (o el rol que elijas) y `!cola` para todos. Con *Votos para saltar* el público puede votar `!skip`. Todos los comandos son configurables.
- **Nueva acción de regla «Controlar Spotify»**: saltar, volver, pausar, reanudar, fijar el volumen o subirlo/bajarlo.
- **Nuevo overlay «Próximas canciones»**: muestra la cola de Spotify, siempre o solo unos segundos cuando alguien escribe `!cola`.
- **No repetir canciones**: las peticiones rechazan una canción que ya está en la cola o sonó hace poco (activado de fábrica).

## [0.4.2] - 2026-10-25

### Añadido
- **Pantallas de alertas**: hay 5 de fábrica y puedes crear hasta 20 (*Overlays → + Añadir pantalla*). Cada pantalla es un overlay aparte con su propia URL, estilo y cola, así que alertas de pantallas distintas se ven a la vez, cada una en su sitio de OBS. La acción *Alerta en overlay* tiene un selector de **Pantalla** y permite cambiar la animación y el tamaño de esa alerta concreta. Además, la alerta puede **quitar el fondo negro o verde de un vídeo** sin transparencia (*Fondo del vídeo*), dentro del propio overlay, así que funciona también en TikTok LIVE Studio. La pantalla 1 es la de siempre (conserva tu estilo y es la única que muestra sola regalos, follows y suscripciones); si quitas una pantalla, las reglas que la usaban pasan a la 1. El número de pantallas viaja en las copias de seguridad.

## [0.4.1] - 2026-10-25

### Mejorado
- **Voz (TTS) separada por plataforma**: TikTok y Twitch tienen cada una su propia lectura del chat, voz predeterminada, voces por rol o aleatorias, velocidad, volumen y filtros. En *Voz* eliges la plataforma que editas (con *Copiar a…* pasas una configuración a la otra) y la prueba de voz suena con la elegida. Las reglas con «Texto a voz» usan la configuración de la plataforma del espectador que las dispara. Tu configuración actual se copia a las dos, así que nada cambia hasta que las separes.
- **Nuevo modo de voz «Aleatoria en cada mensaje»**: elige una voz distinta de tu lista en cada lectura (además de «Aleatoria por usuario», que mantiene la misma voz por persona).
- **Las voces de Edge-TTS vuelven a funcionar**: Microsoft empezó a rechazar la conexión (error 403 / «200 OK» vacío) porque el servidor nuevo exige las cabeceras `Accept` y `Accept-Encoding`, que faltaban. Comprobado contra el servicio real. Si algún servidor falla, el error ahora dice qué respondió cada uno.
- **Respaldo de Edge-TTS más fiel a los roles**: si Edge-TTS falla y se lee con una voz local, ya no todas las voces caen en la misma: cada voz de Edge se sustituye siempre por la misma voz local, así los roles o las voces aleatorias siguen sonando distintos.

## [0.4.0] - 2026-10-21

### Novedades
- **Buscador de MyInstants en la Biblioteca**: busca (o mira lo que está en tendencia) en myinstants.com, escucha cualquier sonido con ▶ sin descargarlo y pulsa *Descargar* para guardarlo en tu biblioteca y usarlo en reglas y alertas.
- **Exclusividad por espectador (grupos)**: nueva sección *Puntos y grupos → Grupos* para crear listas de usuarios (VIPs, amigos…). Las reglas pueden exigir uno o varios grupos («Solo para») o excluirlos, así un comando o una animación (p. ej. su propio overlay al regalar una ballena) es solo para ellos. Las reglas tienen además el interruptor **Reemplaza a las reglas generales**: si se dispara, no se dispara la regla normal para ese mismo evento.

### Mejorado
- **Alertas con el sonido sincronizado**: la acción «Alerta en overlay» tiene ahora un campo *Sonido* (y su volumen). El sonido empieza justo cuando el overlay muestra la alerta —con vídeo, cuando éste arranca—, también si hay otras alertas en cola. Antes, un «Reproducir sonido» aparte sonaba al instante y el vídeo aparecía después.
- **Se nota cuándo la app está trabajando**: los botones muestran una rueda y se bloquean mientras ejecutan algo (pruebas, escuchar sonidos, guardar, conectar…); las pruebas de overlay avisan con un mensaje flotante; y al actualizar se ven las etapas *Preparando → Descargando (barra con MB y %) → Instalando*, tanto en Sistema como en el aviso de arriba, con la nota de que la app se reinicia sola.
- **Plantillas y ayuda al día**: dos plantillas nuevas en «Novedades» (animación exclusiva de un VIP al regalar una ballena y `!vip` solo para un grupo) y la Ayuda explica grupos, el sonido sincronizado de las alertas, el buscador de MyInstants, los avisos de progreso y por qué no hay bot de chat.

### Eliminado
- **El bot de chat de TikTok** y todo lo que dependía de él. Escribir en el chat de TikTok solo es posible a través del servicio de pago de Euler Stream (la propia librería lo dice: «Sending chats requires an API key & a paid plan») y no existe una forma gratuita, así que en vez de dejar un módulo que no funciona se retira. Desaparecen: la acción *Mensaje del bot*, los comandos y respuestas automáticas del bot, `!puntos` y `!top`, el anuncio de la ruleta y de las encuestas por chat, las respuestas de las peticiones de Spotify por chat (las canciones se siguen encolando; también los comandos «qué suena»), el inicio de sesión de TikTok (ventana y cookies) y la plantilla/categoría «Bot de chat».
- La pestaña «Bot y puntos» pasa a llamarse **Puntos y grupos** (puntos, grupos de espectadores, ruleta y encuestas).
- **Limpieza al actualizar**: las reglas que tenían la acción *Mensaje del bot* la pierden; las que solo hacían eso se eliminan. Se borran también del equipo la configuración del bot y las cookies de TikTok guardadas en el llavero. La API key de Euler Stream **se conserva**: sigue sirviendo para conectar al LIVE con más margen de firmas.
- Las plantillas que respondían en el chat (`!fan`, `!vip`, regalo grande) ahora muestran una **alerta en pantalla**, y los agradecimientos de suscripción y del jarrón se quedan en voz. Se quitan las de saludo y comandos (`!discord`, `!redes`, `!comandos`).

## [0.3.4] - 2026-10-17

### Corregido
- **Sesión de TikTok y API key de Euler**: se leían solo al conectar, así que si las configurabas con la conexión ya abierta el bot seguía sin poder escribir. Ahora, si TikTok está conectado, al iniciar o cerrar sesión, pegar cookies o cambiar la API key se reconecta sola con lo nuevo.
- **Mensaje del bot sin sesión**: ya no dice solo «falta iniciar sesión»; explica que esa conexión no tiene sesión y que, si ya la iniciaste, caducó o TikTok la rechazó.

## [0.3.3] - 2026-10-17

### Corregido
- **Conectar con la sesión de TikTok iniciada**: si TikTok no aceptaba la conexión estando la sesión puesta (cookies caducadas o rechazadas), no conectaba hasta cerrar la sesión. Ahora se reintenta al instante sin ella: sigues recibiendo todos los eventos, y solo el bot no podrá escribir en el chat hasta que vuelvas a iniciar sesión.

## [0.3.2] - 2026-10-17

### Novedades
- **Jarrón con su propia cuenta**: ya no necesita una meta. Se llena con cada regalo, se guarda al cerrar la app y se controla desde Overlays → Jarrón de regalos: sumar 100/1.000/10.000, llenarlo o vaciarlo. Además puede vaciarse solo al llegar al objetivo y contar vueltas.
- **Jarrón personalizable**: cinco formas (jarrón, botella, taza, corazón, cilindro), degradado de color, opacidad del cristal, tapa opcional, olas y burbujas, velocidad de subida, título, porcentaje, posición de los textos, qué cae al llegar un regalo (su imagen o una moneda) y su tamaño, y un efecto al llenarse (pulso o confeti).

### Corregido
- El jarrón quedaba vacío en las pruebas si no existía una meta de monedas.

## [0.3.1] - 2026-10-16

### Corregido
- **Avisos de «mensaje no manejado»**: los tipos de mensaje de TikTok que HiveBuzz no usa (intros, paneles de regalos…) ya no salen como advertencias; quedan solo en depuración.
- **Voz de Edge-TTS**: si un servidor no responde, se pasa al siguiente a los 12 s en lugar de agotar todo el tiempo; y si Edge falla del todo (sin internet, servicio caído) el mensaje se lee con una voz local (Piper o Windows) en vez de perderse.

## [0.3.0] - 2026-10-16

### Novedades
- **Jarrón de regalos**: un overlay nuevo que se llena con tu meta de monedas, deja caer la imagen de cada regalo y muestra los dólares estimados (tasa que tú eliges; es una estimación, no tus ingresos reales). Las estadísticas de cada LIVE muestran lo mismo.
- **Peticiones HTTP más cómodas**: el webhook ahora tiene botón «Probar» (te enseña el estado, el tiempo y la respuesta) y reintentos opcionales si el servidor falla.
- **Niveles de fan**: HiveBuzz recuerda el nivel de club de fans y de donador de cada espectador y lo muestra en la lista de puntos. Los comandos del bot pueden exigir nivel, rol o enfriamiento («Permisos, niveles de fan y enfriamiento»).
- **Plantillas «Novedades»** (Reglas → Plantillas): avisar a un servicio de los regalos grandes o de los follows, `!fan` solo para el club de fans, `!vozvip` para donadores nivel 5+ y una celebración cuando se llena la meta del jarrón.

### Mejorado
- **Importar configuración** te avisa de las acciones que salen de tu equipo o lo controlan (webhook, red, teclas, OBS) antes de aplicar un archivo ajeno.
- **Registro en archivo**: `hivebuzz.log` en la carpeta de datos, con copia rotada, para poder revisar qué pasó tras un cierre inesperado.
- Las etiquetas de nivel ahora dicen «club de fans» y «donador», con una pista de qué significa cada una.
- Exportar, importar y guardar logs comprueban la ruta del archivo.

### Interno
- El CI ejecuta `clippy` con `-D warnings`.
- Las notas del release salen de este archivo (`scripts/changelog-notes.mjs`) en vez de un texto fijo.

## [0.2.4] - 2026-10-14

### Añadido
- **Salida de audio**: Ajustes → «Salida de audio» lista las salidas que detecta el sistema para elegir dónde suenan los sonidos y la voz, con botón de prueba. Si la elegida se desconecta, se usa la predeterminada.

## [0.2.3] - 2026-10-14

### Corregido
- **Base de datos**: los puntos de los espectadores ya no fallan con «database is locked» cuando varias escrituras coinciden;
  las transacciones de escritura esperan su turno (`BEGIN IMMEDIATE`).

## [0.2.2] - 2026-10-13

### Añadido
- **Sonido por emote**: nuevo disparador de reglas «Emote» (por id o cualquiera) que se activa con los emotes de tu
  comunidad, sueltos o dentro de un chat; el editor muestra las miniaturas de los emotes ya vistos para elegirlos y
  la acción «Reproducir sonido» pone el audio. Hay una plantilla «Sonido por emote» lista para elegir solo el sonido. Los emotes se crean en TikTok; HiveBuzz los reconoce por su id.

### Corregido
- **Bot de chat**: el aviso ahora muestra la respuesta real de Euler Stream cuando rechaza el mensaje (puede requerir plan de pago).
- **Sesión de TikTok**: la ventana de login se presenta como un navegador de escritorio, el error real se registra y hay
  una alternativa para pegar las cookies a mano.
- **Login de TikTok**: «Entrar con Google/Facebook/Apple» ya puede abrir su ventana emergente.
- **Acerca de**: se quitó el botón y los textos que enviaban a GitHub.
- **Overlays**: botón «Copiar (localhost)» para TikTok LIVE Studio y textos que ya no prometen que acepte las URLs.

## [0.2.1] - 2026-10-12

### Corregido
- **Edge-TTS** dejó de responder (403) porque Microsoft retiró el servidor histórico: ahora se prueba primero
  `api.msedgeservices.com` y se conserva el antiguo como alternativa.

## [0.2.0] - 2026-10-10

### Añadido
- **Alertas automáticas**: el overlay de Alertas muestra solo los regalos (desde un mínimo de monedas), follows y
  suscripciones (y, si se activa, shares), sin crear reglas. Se configuran en *Overlays → Alertas*; las reglas con
  «Mostrar alerta» siguen funcionando aparte (si ya las usas para lo mismo, apaga la automática para no verla doble).
- **Más voces**: Edge-TTS pasa de 14 a 92 voces (todas las variantes del español y voces en inglés, portugués,
  francés, italiano, alemán, japonés y coreano); el catálogo de Piper pasa de 6 a 39 voces, con filtro por idioma;
  en Windows aparecen también las voces «OneCore» de los paquetes de idioma (p. ej. Microsoft Raúl).
- **Voces personalizadas**: importar un modelo de Piper propio (`.onnx` + `.onnx.json`) y borrar voces instaladas.
- **No hablar encima del streamer**: con el micrófono activado en *Voz (TTS)*, la lectura espera a que el streamer
  calle y, si empieza a hablar a mitad, se pausa y al terminar repite la palabra cortada (o el mensaje entero, o lo
  salta, según se elija). Sensibilidad ajustable con medidor en vivo; solo se mide el nivel, no se graba nada.
- **Plantillas de reglas**: 13 reglas habituales (agradecimientos por voz, bienvenida, saludos, !discord, !redes,
  !comandos, meta de likes, !di por puntos, !anuncio de moderador) que se añaden con un clic desde *Reglas → Plantillas*.
- **Reglas**: el editor muestra el coste en puntos (la regla se vuelve una recompensa canjeable).
- **Actualizaciones**: ya no hay que escribir ningún repositorio: las versiones salen siempre del oficial
  (`Lexharden/HiveBuzz`). *Ajustes → Actualizaciones* lista los releases publicados (nueva / instalada / anterior / beta,
  con sus notas) y permite instalar cualquiera, también volver a una anterior.
- **Acerca de**: nueva pantalla con la versión, la comunidad (Discord, YouTube), el desarrollador (web, Instagram,
  GitHub), el equipo y Ko-fi para apoyar el proyecto.

### Corregido
- **Micrófono («no hablar encima»)**: los micrófonos se muestran con su nombre completo de Windows
  («Micrófono (Yeti Nano)», no solo «Micrófono», que era igual para todos y podía abrir otro); el medidor funciona en
  cuanto se elige el micrófono, sin guardar; la sensibilidad cambia sin reabrirlo; botón para volver a buscar
  micrófonos y aviso si llega casi en silencio (silenciado o sin volumen de entrada).
- **TikTok**: el nivel de fan (Fans Club) y el de regalos se leen también de las insignias; en los mensajes de chat
  TikTok no manda `fansClub`/`payGrade`, así que el filtro «Nivel de equipo mínimo» del TTS y de las reglas descartaba a todos.
- **TikTok**: moderador, suscriptor y seguidor se deducen también de insignias y `followInfo` (likes, follows y entradas
  no traen `userIdentity`); un follow marca al usuario como seguidor; los valores por defecto del protocolo («0», «»)
  ya no mezclan a usuarios distintos bajo el id «0».
- **Sidecar**: dos conexiones seguidas ya no dejan dos supervisores; los errores de la librería se registran legibles.
- **Spotify**: el «403 Forbidden» se explica (cuenta no añadida en *User Management*); un refresh token inválido o un
  cambio de Client ID cierran la sesión; conectar ya no desactiva luego las peticiones al guardar.
- **Cola de acciones**: los canjes descartados sin ejecutarse (caducados o desplazados) devuelven los puntos; un job
  se guarda antes de poder ejecutarse, así que no se repite al reiniciar.
- **Twitch**: EventSub no pierde notificaciones al reconectarse; cancelar el inicio de sesión ya no se deshace.
- **Overlays**: el historial que se reenvía al reconectar ya no duplica mensajes en OBS.
- **App**: una segunda instancia muestra la ventana existente en vez de duplicar conexiones y acciones; actualizar en
  Windows guarda antes el estado; sin llavero del sistema la app arranca igualmente; «cerrar a la bandeja» solo
  afecta a la ventana principal.
- **Seguridad**: CSP estricta en la ventana principal; importar una configuración ya no puede elegir el programa de
  Piper ni un OBS remoto; las secuencias de teclas no pueden durar más de 60 s.
- **Releases**: la etiqueta debe coincidir con la versión; la clave pública del auto-update se inyecta desde la variable
  `TAURI_UPDATER_PUBKEY` (y el release falla si hay clave privada sin pública); un único borrador para todas las
  plataformas; `collect-artifacts` incluye la actualización de macOS y descarta instaladores de versiones anteriores;
  `set-version` también cambia `sidecar/package.json`.

### Cambiado
- **Spotify**: la interfaz guía para que cada streamer cree su propia app (las apps en modo desarrollo solo admiten
  cuentas añadidas a mano). El Client ID integrado queda como opción.
- **TTS**: el registro dice por qué no se leyó un mensaje del chat.

## [0.1.0] - 2026-10-09

Primera versión pública. Incluye todo lo descrito en las fases 1 a 7 de más abajo.

### Fase 7 – Twitch y rediseño de la interfaz

#### Añadido
- **Scripts de compilación** `scripts/build.cmd|ps1` (Windows) y `scripts/build.sh` (Linux/macOS): comprueban el entorno, instalan, compilan y reúnen los instaladores con SHA-256 en `release/<versión>/`.
- **Logo e iconos propios** (a partir de `public/hivebuzz.png`, con fondo transparente) para la ventana, la bandeja, los instaladores y el menú; **tercer color de marca** naranja #f94a20.
- **Recorrido interactivo** (17 pasos; 2 de ellos esperan a que la persona pruebe el simulador o abra Reglas) con invitación la primera vez, y pantalla **Ayuda** con la explicación
  de cada parte del menú, glosario y preguntas frecuentes (español e inglés, con tests de que no falta ninguna).
- **Twitch (solo lectura)**: chat, bits (como regalos «Bits») y suscripciones por IRC anónimo —sin cuenta—; con **inicio de sesión opcional por código de dispositivo**
  (sin redirecciones ni contraseñas) también seguidores, estado del directo y espectadores (EventSub + Helix). Reconexión con backoff, deduplicación por id, vigilancia de inactividad.
- **Varias conexiones a la vez**: `Platform` en los eventos, una `ConnectionService` por plataforma, `ConnectionManager` (estados por plataforma y espectadores sumados).
  Los ids de Twitch llevan el prefijo `tw:`: sin migración de base de datos.
- El bot, los agradecimientos, las confirmaciones de canje y las respuestas de `!sr` solo salen por TikTok; los eventos de Twitch sí alimentan reglas, TTS, alertas, puntos, metas y votos.
- Simulador con selector de plataforma; overlays con la opción *Mostrar de qué plataforma viene* y bits en Twitch.
- **Interfaz rediseñada**: menú lateral agrupado con resumen de conexiones, descripción en cada pantalla, Inicio con tarjetas de conexión en lenguaje llano,
  diálogo de inicio de sesión de Twitch, lista de primeros pasos que se marca sola, filtro del feed por plataforma y simulador plegado.
- Tests: 640+ en Rust (IRC, EventSub, Device Code, fuente con servidores simulados, manager, gating del bot), 95 de overlays/UI/i18n.

#### Pendiente / no verificado
- Probado solo con servidores de mentira, no con un canal de Twitch real. Hace falta registrar una app de Twitch (tipo «Público») y compilar con `HIVEBUZZ_TWITCH_CLIENT_ID` para el botón de inicio de sesión.
- No se leen raids, puntos de canal ni hype train; no se puede escribir en el chat de Twitch.

### Fase 6 – Extras

#### Añadido
- **Versión visible** en la cabecera, **colores de marca** (azul #00346e y amarillo #ffc113) en la interfaz, los overlays
  (acento por defecto) y la página de retorno de Spotify.
- **Distribución multiplataforma**: release en Windows, macOS (ARM e Intel) y Linux desde GitHub Actions, CI en las tres,
  metadatos de instalador y `scripts/set-version.mjs` para cambiar la versión en los tres archivos a la vez.
- **Spotify** (OAuth PKCE sin servidor propio): `!sr` con permisos por rol, coste en puntos con reembolso,
  límite por persona, cooldown, duración máxima y listas de bloqueo; `!song`; enlaces/URI de Spotify;
  overlay **«Sonando ahora»** (`/overlay/nowplaying`). Refresh token en el llavero.
- **Estadísticas por transmisión**: monedas, pico de espectadores, comentarios/likes/follows/shares/
  suscripciones, top de donadores y regalos por tipo; se guardan en SQLite (se conservan las últimas 400).
- **Perfiles**: instantáneas de reglas + configuración de overlays que se aplican de un golpe.
- **Exportar / importar** la configuración completa en un `.zip` (con sonidos e imágenes), validada contra
  rutas maliciosas, extensiones, tamaños y reglas inválidas; la importación se aplica al reiniciar.
- **Auto-actualización** con el updater de Tauri desde GitHub Releases (repositorio configurable, firma
  obligatoria) y flujo de CI `release.yml` para publicar releases firmados.
- **Bandeja del sistema** (mostrar / salir, cerrar a la bandeja), **inicio con el sistema** y **logs** de la
  app visibles en la UI (filtro por nivel, exportar a archivo).
- **Inglés**: toda la interfaz y los textos de los overlays (`?lang=en`); el idioma se elige en Ajustes.
- API local: la vuelta de OAuth `/spotify/callback` (única ruta sin token, protegida por `state`).
- Tests: 584 en Rust, 73 de overlays/i18n (incluye la paridad de claves es/en).

#### Cambiado
- Compilación con `.env`: plantilla `.env.example`, lanzador `scripts/with-env.mjs` (`bun run app:dev|app:build|app:check`)
  que carga el archivo y valida las variables; `.env` y `*.key` quedan fuera de Git.
- Spotify: ahora es un solo botón **Conectar con Spotify** (Client ID integrado al compilar con
  `HIVEBUZZ_SPOTIFY_CLIENT_ID`); el Client ID propio y el Redirect URI pasan a «Opciones avanzadas».

#### Corregido
- La exportación a CSV de espectadores (Fase 4) usaba el diálogo de guardar sin tener concedido el permiso
  `dialog:allow-save`; ahora está en las capacidades de la ventana.

#### Pendiente / no verificado
- Probado solo contra servidores simulados: no contra Spotify real (login, `!sr`, cola), ni contra OBS real.
- No se ha ejecutado el flujo de release de GitHub ni una actualización real; hace falta generar el par de
  claves y poner la pública en `tauri.conf.json` (ver README).
- La bandeja, el inicio con el sistema y la importación al reiniciar no se han probado de forma interactiva.
- Los mensajes de error del backend y las respuestas por defecto del bot siguen en español.

### Fase 5 – Integraciones

#### Añadido
- **Webhook HTTP** (`webhook`): GET/POST/PUT/PATCH/DELETE, cabeceras y cuerpo con variables; solo
  http(s), tiempo máximo de 10 s, variables de la URL codificadas y cuerpos JSON escapados.
- **Comando genérico por red**: `tcpSend` y `wsSend` (host, puerto o URL y plantilla de mensaje).
- **Simulación de teclas** (`pressKeys`, Windows): combinaciones y secuencias, con **lista blanca de
  ventana destino** comprobada antes de cada combinación; scancodes de hardware; siempre se sueltan las
  teclas, aunque algo falle.
- **OBS Studio** (`obs`, obs-websocket v5 con autenticación): cambiar escena, mostrar/ocultar fuente,
  activar/desactivar filtro (con reversión automática opcional), iniciar/detener grabación.
  Contraseña en el llavero.
- **API local**: `POST /api/trigger`, `GET /api/triggers`, `GET /api/status` (además del WebSocket
  de eventos). Nuevo disparador de reglas **«Llamada a la API local»**. Acepta `?token=` o
  `Authorization: Bearer`; cuerpo limitado a 16 KB y variables validadas.
- UI: pestaña **Integraciones**, formularios para todas las acciones nuevas y para las de la Fase 4
  (`botMessage`, `pointsAdjust`, `startPoll`), y el disparador de API en el editor de reglas.
- Tests: 520 en Rust (con servidores TCP/HTTP/WS/OBS de mentira en loopback).

#### Pendiente / no verificado
- Probado solo contra servidores simulados: no contra un OBS real, ni con teclas enviadas a un juego real.
- Minecraft/RCON no se implementa (decisión del proyecto). `pressKeys` no existe en macOS/Linux.
- Las cabeceras de un webhook se guardan con la regla en SQLite (no en el llavero): no pongas ahí
  secretos que no quieras en disco.

### Fase 4 – Interacción

#### Añadido
- **Chatbot** (`bot`): comandos personalizados con alias y varias respuestas, respuestas por palabra
  clave, mensajes temporizados (con mínimo de actividad en el chat), agradecimientos automáticos a
  regalos/follows/shares/suscripciones, `!puntos` y `!top`, y confirmación de canjes. Variables
  `{user}`, `{nickname}`, `{coins}`, `{gift}`, `{points}`, `{count}`…; cooldowns y roles reutilizan las
  condiciones de las reglas. Nace **apagado**. No responde a eventos del simulador.
- **Salida al chat** con cola propia: ritmo mínimo, descarte de repetidos y de mensajes caducados,
  detección del eco del propio bot y registro visible en la UI.
- **Sesión de TikTok opcional**: ventana de login propia; solo se guardan las cookies de sesión, en el
  llavero del sistema. Sin sesión todo sigue en modo solo lectura.
- **Sistema de puntos**: por ver, comentar, likes, shares, follows, suscripciones y monedas; base de
  espectadores con historial, edición de saldo e importación/exportación CSV (protegida contra
  inyección de fórmulas). **Recompensas** = reglas con coste en puntos (cobro atómico y reembolso).
- **Ruleta de premios** (sorteo con pesos en Rust, overlay `/overlay/wheel`) y **encuestas por chat**
  (un voto por persona, cierre automático, overlay `/overlay/poll`).
- Acciones nuevas: `botMessage`, `pointsAdjust`, `spinWheel`, `startPoll`.
- Pestaña **Bot y puntos** en la UI.

#### Pendiente / no verificado
- No probado en vivo: login de TikTok, envío real al chat y la interfaz gráfica.
- Los premios de la ruleta con acciones propias solo se editan por la API (la UI edita nombre,
  peso y color); las acciones nuevas aún no tienen formulario en el editor de reglas.

### Fase 3 – Overlays

#### Añadido
- **8 overlays**, cada uno con su URL: alertas, feed de eventos, **chat en pantalla**, **regalos
  recientes**, **top donadores** (sesión / día / histórico), **metas** con barra de progreso,
  **timer / subathon** y **contadores** de likes y espectadores.
- **Editor visual** con **vista previa en vivo** (el propio overlay en un iframe a 1920×1080): fuente,
  tamaños, colores, opacidad, posición, escala y comportamiento de cada overlay. Los cambios llegan
  al overlay por el mismo WebSocket, sin recargar. El formulario se genera a partir de un **esquema
  definido en Rust** (valores por defecto, rangos, validación y claves de i18n): una sola fuente de
  verdad para el editor, el backend y los overlays.
- **Estado retenido** en el `OverlayHub` y **historial reciente**: un overlay recién abierto (o
  refrescado en OBS) recibe al instante su configuración, el estado de metas/timer/ranking y los
  últimos eventos de chat y regalos.
- **Metas** (`goals`): likes, follows, shares, suscripciones, monedas o un regalo concreto; al
  alcanzarse pueden quedarse completas, reiniciarse conservando el sobrante o subir el objetivo, y
  disparan el trigger «Meta alcanzada». Persistentes.
- **Timers / subathon** (`timers`): cuentan hacia atrás y se extienden por monedas (cada N), likes
  (cada N), follows, shares, suscripciones o un regalo concreto, con **tope máximo**; iniciar,
  pausar, reanudar, reiniciar, sumar y restar. Sobreviven a un reinicio de la app y disparan «Timer
  terminado».
- **Ranking de donadores** (`leaderboard`) por sesión (memoria), día e histórico (SQLite).
- **Sesión de transmisión** (`session`): una sesión nueva empieza al reconectar tras un fin de LIVE
  (o a mano) y reinicia el ranking de la sesión, los contadores y las metas que lo piden.
- **Contadores en vivo**: el sidecar emite ahora `viewers` (espectadores), con pico de la sesión.
- Acciones internas **`goalAdjust`** y **`timerControl`** (admiten variables numéricas como `{coins}`).
- Núcleo común de overlays (`overlays/common.js` y `.css`) con textos traducibles (`HB.t`, `?lang=`).
- Pestañas **Overlays** y **Metas y timers**; los disparadores «meta/timer» ahora se eligen de una lista.
- Tests: 349 en Rust, 54 en el sidecar y **46 de los propios overlays** ejecutados en jsdom (incluidos
  los de seguridad: apodos y textos con HTML, URLs `javascript:`/`http:`, rutas de medios).

#### Corregido
- `bun run sidecar:build` (y `tauri build`, que lo usa) no funcionaba desde la raíz por una sintaxis de
  Bun inválida (`--cwd`) heredada de la Fase 1.

#### Conocido
- El inglés de los textos de los overlays (`HB.t`) se completa en la Fase 6.
- El historial de chat/regalos de un overlay recién abierto viene de memoria (últimos 80 eventos).
- Las pruebas de la vista previa (iframe) y del editor no se han hecho a mano en un navegador real.

### Fase 2 – Núcleo de acciones

#### Añadido
- **Motor de reglas** declarativo (JSON): trigger → condiciones → acciones. Triggers: regalo
  (por id, nombre y/o monedas mínimas), follow, share, suscripción, entrada, emote de suscriptor,
  likes (cada N), comando de chat, palabra clave, meta alcanzada y timer terminado (estos dos los
  disparan las fases siguientes). Condiciones: cooldown global y por usuario, roles, niveles de
  equipo/donador, probabilidad y horario (puede cruzar la medianoche).
- **Cola de acciones** con prioridad (los regalos grandes se adelantan), concurrencia por tipo
  (un TTS a la vez, sonidos en paralelo, alertas de una en una), límite de tamaño con desplazamiento
  de lo menos prioritario, caducidad, tiempo máximo por acción y **persistencia en SQLite**: los
  jobs pendientes se recuperan al reabrir la app.
- Planes de acciones **en secuencia o en paralelo**, con retardos por acción.
- Trait `ActionExecutor` + `ExecutorRegistry`: agregar un ejecutor no toca el núcleo.
- Ejecutores: **`playSound`** (biblioteca local, volumen por sonido, varios al azar),
  **`overlayAlert`** (imagen/GIF/video + texto con variables) y **`tts`**.
- **Biblioteca de sonidos y de medios** (importar, previsualizar, volumen, renombrar, borrar).
  Los medios se sirven por `/media/<archivo>?token=…`; sin SVG a propósito.
- **Overlay de alertas** `/overlay/alerts` (cola en el cliente, posición `?pos=top|center|bottom`,
  reconexión automática) y canal genérico `OverlayHub` por el WebSocket local.
- **TTS**: motores Piper (offline), SAPI de Windows y Edge-TTS (opcional); filtros de groserías
  (editables, con modo omitir/censurar), enlaces, emojis, letras repetidas y límite de caracteres;
  lectura del chat con filtros (solo comando `!tts`, roles, niveles, donadores recientes,
  cooldown, usuarios ignorados); voz única, por rol o aleatoria estable por usuario; botón de saltar.
- **Instalador de Piper y sus voces** desde las fuentes oficiales (catálogo cerrado, solo HTTPS,
  SHA-256 fijado para Piper, extracción protegida contra zip-slip).
- Botón **Probar** en cada regla (evento de ejemplo que cumple el trigger, ignora condiciones).
- UI: pestañas Reglas (editor completo), Biblioteca y Voz (TTS).
- Tests: 227 en Rust (+2 de red marcados `#[ignore]`) y 51 en el sidecar.

#### Verificado a mano
- SAPI sintetiza un WAV real con el texto de un mensaje con comillas y `$()` (sin inyección).
- Edge-TTS: respuesta real con audio MP3 decodificable (la versión de Chromium del cliente es una
  constante que Microsoft puede dejar obsoleta: `tts/edge.rs`).
- Piper: instalación completa (zip verificado, voz `es_MX-claude-high`) y síntesis real.

#### Conocido
- La interfaz gráfica no se ha probado de forma interactiva en esta fase (compila, tipa y empaqueta).
- Los jobs persistidos se reanudan con semántica «al menos una vez»: si la app se cierra a media
  acción, esa acción puede repetirse al reabrir.
- La instalación automática de Piper solo existe en Windows; en macOS/Linux se configura la ruta.

### Fase 1 – Base

#### Añadido
- Proyecto Tauri 2 + React + Vite + TypeScript (strict) + Tailwind, con i18n en español.
- **Sidecar** Node/TypeScript con `tiktok-live-connector`, empaquetado con Bun como `externalBin`
  y conectado a Rust por NDJSON.
- **Normalizador** con deduplicación por `msgId` (LRU de 10 000), rachas de regalos combinables
  (solo con `repeatEnd`, conteo final), regalos grandes no combinables al primer mensaje, likes
  agregados en ventanas de 1 s y registro de mensajes desconocidos o malformados.
- Red de seguridad para rachas: si no llega `repeatEnd` en 10 s, se emite el último conteo visto
  (así un cierre perdido no pierde el regalo).
- **Resiliencia**: espera al LIVE, backoff exponencial con jitter (1 s → 60 s), heartbeat (45 s),
  reintento respetando el `retry-after` de la firma, y reinicio automático del sidecar con
  restauración de la conexión pedida.
- Estados visibles en la UI: desconectado / esperando LIVE / conectado / error de firma / reconectando.
- Trait `LiveSource` y bus de eventos (`tokio::broadcast`).
- **SQLite** (`sqlx`, migraciones) con ajustes y log de eventos con rotación a 7 días.
- **Llavero del sistema** para la API key de Euler y el token de overlays.
- **Servidor local** `axum` en `127.0.0.1` (puerto configurable) con token, comprobación de
  `Host`/`Origin`, WebSocket de eventos y overlay de prueba `/overlay/feed`.
- Dashboard: conectar/desconectar por `@usuario`, feed de eventos en vivo, ajustes (URLs de
  overlays, API key de Euler, puerto) y **simulador** de eventos.
- Tests: 51 del sidecar (normalizador, supervisor, protocolo) y 47 de Rust (protocolo, supervisor
  del sidecar, bus, SQLite, servidor, simulador, conexión).

#### Conocido
- El puerto del servidor local se aplica al reiniciar la app.
- No verificado contra un LIVE real en esta fase (sin cuenta en directo disponible durante el
  desarrollo); el flujo se probó con clientes simulados y con el binario real hasta `waiting_live`.
