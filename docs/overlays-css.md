# CSS personalizado en los overlays integrados

Cada overlay integrado (chat, regalos, top de donadores, top de likes, metas, alertas…) tiene en **Estilo** un ajuste
**CSS personalizado**. Lo que escribas ahí se aplica encima del estilo de fábrica, se ve al momento en la vista previa
y en OBS, y viaja en los **temas** que exportes.

Para cambiar el comportamiento (HTML o JavaScript propios), duplícalo con *Duplicar como overlay personalizado* y
edita la copia ([overlays-sdk.md](overlays-sdk.md#duplicar-un-overlay-integrado)). Los integrados no ejecutan código del usuario: comparten origen con la API local
de HiveBuzz.

## Cómo se aplica

- Va en un `<style>` al final de la página: con la misma especificidad, tu regla gana a la de fábrica. Si alguna no
  gana, hazla más específica (`#hb-root .hb-card`) o usa `!important`.
- Se guarda como texto (hasta 20 000 caracteres) y nunca se interpreta como HTML.
- No se carga nada de internet: `@import`, fuentes y hojas de estilo externas no funcionan. Para otra fuente, añádela
  en *Biblioteca → Fuentes* y elígela en el ajuste *Fuente* (o úsala por su nombre en `font-family`). Las imágenes
  `https://` sí se cargan.

## Variables

Los ajustes de estilo se traducen a estas variables. Úsalas en tu CSS para que sigan los colores elegidos en el
formulario, o redefínelas en `:root`.

| Variable | Qué es |
|---|---|
| `--hb-font` | Fuente |
| `--hb-size` | Tamaño de texto |
| `--hb-fg` | Color del texto |
| `--hb-accent` | Color de acento (nombres, bordes) |
| `--hb-bg` | Fondo de las tarjetas (color con su opacidad) |
| `--hb-radius` | Redondeo de las tarjetas |
| `--hb-margin` | Distancia al borde de la pantalla |
| `--hb-scale` | Escala |

## Clases comunes

| Selector | Qué es |
|---|---|
| `#hb-root` | Contenedor del overlay (posición según *Anclaje*; `body[data-anchor="top-left"]`…). |
| `.hb-card` | Cada tarjeta. |
| `.hb-card.hb-out` | Tarjeta que se está desvaneciendo. |
| `.hb-row` | Fila de una tarjeta (avatar + texto). |
| `.hb-avatar` | Avatar. |
| `.hb-who` | Nombre del usuario. |
| `.hb-platform.tiktok`, `.hb-platform.twitch` | Insignia de plataforma (si está activada). |
| `body.hb-preview` | Solo dentro de la vista previa de HiveBuzz. |

## Datos de cada evento

Las tarjetas de **chat**, **feed** y **regalos** llevan atributos con datos del evento:

| Atributo | Valor |
|---|---|
| `data-type` | `chat`, `gift`, `follow`, `share`, `subscribe`… |
| `data-platform` | `tiktok` o `twitch` |
| `data-user` | @usuario en minúsculas |
| `data-mod` | presente si es moderador |
| `data-sub` | presente si es suscriptor |
| `data-gift` | nombre del regalo |

## Clases de cada overlay

| Overlay | Clases propias |
|---|---|
| Chat | `.msg` (texto), `.badge` (insignias), `.emotes` |
| Feed | `.hb-card.chat`, `.hb-card.gift`, `.hb-card.follow`, `.hb-card.share`, `.hb-card.subscribe` |
| Regalos | `.gift-line`, `.gift-img`, `.coins` |
| Top de donadores | `.board`, `.entry`, `.rank`, `.name`, `.coins`, `.empty` |
| Top de likes | `.board`, `.entry`, `.rank`, `.name`, `.likes`, `.empty` |
| Metas | `.goal`, `.goal-head`, `.nums`, `.track`, `.fill`, `.done` |
| Temporizador | `.timer`, `.label`, `.digits`, `.low`, `.paused` |
| Contadores | `.counters`, `.stat`, `.name`, `.value` |
| Ruleta | `.wheel`, `.winner`, `.by` |
| Encuesta | `.poll`, `.question`, `.row`, `.row-head`, `.label`, `.nums`, `.track`, `.fill`, `.foot`, `.total`, `.timer`, `.ended` |
| Canción actual | `.np`, `.cover`, `.info`, `.title`, `.artist`, `.by`, `.bar`, `.label`, `.paused` |
| Cola de canciones | `.sq`, `.head`, `.row`, `.n`, `.cover`, `.info`, `.title`, `.artist`, `.by` |
| Bote | `.jar-wrap`, `.title`, `.totals`, `.nums`, `.pct`, `.usd`, `.est`, `.hint`, `.full`, `.drop`, `.pop`, `.confetti` |
| Alertas | `.stage`, `.layer`, `.alert` (`.pop`, `.slide`, `.fade`, `.out`), `.media`, `.who`, `.title`, `.text` |

Las clases comunes, las variables y los atributos `data-*` se mantienen entre versiones. Las clases propias de cada
overlay también, salvo que un cambio de diseño las obligue a cambiar; si pasa, se avisa en el CHANGELOG.

## Ejemplos

Chat en burbujas, sin barra lateral:

```css
.hb-card { border-left: 0; border-radius: 18px 18px 18px 4px; padding: 10px 16px; }
.hb-avatar { width: 2.4em; height: 2.4em; }
```

Destacar a los moderadores y a un usuario concreto:

```css
.hb-card[data-mod] { border-left-color: #22c55e; }
.hb-card[data-user="mi_usuario"] { background: linear-gradient(90deg, #7c3aed, #db2777); }
```

Colores por plataforma y por regalo:

```css
.hb-card[data-platform="twitch"] { border-left-color: #9146ff; }
.hb-card[data-gift="Rosa"] { box-shadow: 0 0 18px #f43f5e; }
```

Efecto neón y entrada desde la derecha:

```css
.hb-card { background: rgba(0, 0, 0, .6); box-shadow: 0 0 12px var(--hb-accent); animation: entrada .4s ease-out; }
.hb-who { text-shadow: 0 0 8px var(--hb-accent); }
@keyframes entrada { from { transform: translateX(60px); opacity: 0; } }
```

Ocultar partes (el avatar, las monedas de los regalos):

```css
.hb-avatar, .coins { display: none; }
```
