// Tipos del SDK de overlays de HiveBuzz (v1). Sirven para el autocompletado en VS Code: deja este archivo junto a tu
// `index.html` y añade `// @ts-check` al principio de tu script (o `/// <reference path="hivebuzz.d.ts" />`).
//
// La página carga el SDK con:  <script src="/sdk/v1/hivebuzz.js"></script>
// y queda disponible como `window.HB`.

declare namespace HiveBuzz {
  type Platform = "tiktok" | "twitch";
  type EventType = "gift" | "chat" | "like" | "follow" | "share" | "subscribe" | "join" | "emote" | "liveEnd";

  interface User {
    /** Id interno de la plataforma. */
    id: string;
    /** @usuario (sin la @). */
    uniqueId: string;
    /** Nombre visible. */
    nickname: string;
    /** URL HTTPS del avatar (puede estar vacía). */
    avatar: string;
    isModerator: boolean;
    isSubscriber: boolean;
    isFollower: boolean;
    teamLevel?: number;
    gifterLevel?: number;
  }

  interface Gift {
    id: number;
    name: string;
    /** Monedas (TikTok) o bits (Twitch) en total: precio por unidad × `count`. */
    coins: number;
    /** Unidades en este evento. */
    count: number;
    /** Si el regalo llega en racha (combo). */
    streakable: boolean;
    /** URL de la imagen del regalo (puede estar vacía). */
    image: string;
  }

  interface Chat {
    text: string;
    emotes?: { id: string; image: string }[];
  }

  interface Like {
    /** Likes de este evento. */
    count: number;
    /** Likes totales de la sala. */
    total: number;
  }

  interface LiveEvent {
    /** Id único del evento (sirve para no repetirlo). */
    id: string;
    platform: Platform;
    type: EventType;
    user: User;
    gift?: Gift;
    chat?: Chat;
    like?: Like;
    /** Milisegundos desde epoch. */
    ts: number;
  }

  // ---- Canales públicos (decláralos en `subscribe.channels` del manifiesto) ----

  interface GoalView {
    id: string;
    name: string;
    kind: string;
    current: number;
    target: number;
    percent: number;
    reachedCount: number;
  }

  interface DonorEntry {
    userId: string;
    uniqueId: string;
    nickname: string;
    avatar: string;
    coins: number;
    gifts: number;
  }

  interface LikeEntry {
    userId: string;
    uniqueId: string;
    nickname: string;
    avatar: string;
    likes: number;
  }

  interface Channels {
    /** Metas creadas en HiveBuzz. */
    goals: { goals: GoalView[] };
    /** Top donadores: de la sesión, del día y de siempre. */
    leaderboard: { session: DonorEntry[]; day: DonorEntry[]; all: DonorEntry[] };
    /** Top likes: de la sesión y del día. */
    likeboard: { session: LikeEntry[]; day: LikeEntry[] };
    /** Likes de la sala y espectadores. */
    counters: { likes: number; viewers: number; peakViewers: number };
    /** Monedas del jarrón. */
    jar: { coins: number; laps: number };
    /** Timers, encuesta, ruleta y Spotify: mismo formato que usan los overlays integrados. */
    timer: unknown;
    poll: unknown;
    wheel: unknown;
    nowplaying: unknown;
    songqueue: unknown;
  }

  type ChannelName = keyof Channels;

  /**
   * Valores de los ajustes declarados en `settings` del manifiesto (ya validados por HiveBuzz). Un ajuste `list` es un
   * `string[]`; uno `file` es el nombre interno del archivo elegido (o `""`): pásalo a `HB.asset` para usarlo.
   */
  type Config = Record<string, string | number | boolean | string[]>;

  /** Un archivo guardado con `HB.files`. */
  interface StoredFile {
    name: string;
    size: number;
    modifiedMs: number;
  }

  interface StartOptions {
    /**
     * Solo en las copias de un overlay integrado («Duplicar como overlay personalizado»): con él, la configuración
     * se aplica también como estilo común (variables `--hb-*`, anclaje, CSS personalizado), igual que en el original.
     */
    id?: string;
    /** Configuración del usuario. Llega al conectar y cada vez que la cambia (`first` = la primera vez). */
    onConfig?(config: Config, first: boolean): void;
    /** Estado guardado con `HB.state.set` (o `null`). Llega al conectar, antes que cualquier evento. */
    onState?(state: Record<string, unknown> | null, first: boolean): void;
    /**
     * Un evento del directo. `replay` es `true` para los del historial que se reenvía al conectar (los últimos
     * eventos): úsalo para no repetir animaciones o sonidos de algo que ya pasó.
     */
    onEvent?(event: LiveEvent, replay: boolean): void;
    /** Un mensaje de un canal público. */
    onOverlay?<C extends ChannelName>(channel: C, data: Channels[C]): void;
    /** El usuario reinició el estado desde HiveBuzz. Si no lo defines, la página se recarga. */
    onReset?(): void;
  }

  interface Sdk {
    /** Conecta con HiveBuzz (reconecta solo si se corta). */
    start(options: StartOptions): { root: HTMLElement | null };
    /** Estado propio del overlay: lo guarda HiveBuzz y sobrevive a recargas de OBS y a reinicios. */
    state: {
      get(): Record<string, unknown> | null;
      /**
       * Guarda un objeto JSON (sin límite práctico; para archivos o datos enormes usa `files`). Varias llamadas
       * seguidas se envían juntas. `false` si no es un objeto.
       */
      set(value: Record<string, unknown>): boolean;
    };
    /**
     * Archivos propios del overlay (SDK 2): se guardan en HiveBuzz, sobreviven a reinicios, viajan en las copias de
     * seguridad y se borran con «Reiniciar estado». Nombres de una sola parte con una extensión permitida
     * (`partida.json`, `foto.png`…). Sin límite de tamaño ni de cantidad más allá del espacio en disco.
     */
    files: {
      list(): Promise<StoredFile[]>;
      /** Guarda o sustituye. Un valor que no sea Blob, ArrayBuffer o texto se guarda como JSON. */
      put(name: string, data: Blob | ArrayBuffer | ArrayBufferView | string | unknown): Promise<void>;
      /** `null` si no existe. */
      get(name: string): Promise<Blob | null>;
      text(name: string): Promise<string | null>;
      json<T = unknown>(name: string): Promise<T | null>;
      /** URL para `<img src>`, `new Audio(...)`, `fetch`… */
      url(name: string): string;
      /** `false` si no existía. */
      remove(name: string): Promise<boolean>;
      delete(name: string): Promise<boolean>;
    };
    /** URL del archivo elegido en un ajuste `file` (su valor en `config`), o `null` si no hay ninguno (SDK 2). */
    asset(value: unknown): string | null;
    /** `true` en un overlay personalizado. */
    custom: boolean;
    /** `true` dentro de la vista previa de HiveBuzz. */
    preview: boolean;
    /** Parámetros de la URL (`lang`, `preview`…). */
    params: URLSearchParams;
    /** Crea un elemento; el texto se pone siempre como texto, nunca como HTML. */
    el(tag: string, className?: string, text?: unknown): HTMLElement;
    /** Imagen remota segura (solo HTTPS, sin referrer). `null` si la URL no vale. */
    img(url: string, className?: string): HTMLImageElement | null;
    /** Número con separadores del idioma. */
    fmt(n: number): string;
    clamp(n: number, min: number, max: number): number;
    /** Color estable por usuario. */
    userColor(id: string): string;
    /** «monedas» o «bits» según la plataforma del evento. */
    coinsLabel(event: LiveEvent): string;
    /** Quita los hijos más viejos de `container` hasta dejar `max`. */
    trim(container: Element, max: number): void;
    /** Desvanece y quita `node` tras `seconds` (0 = nunca). */
    expireAfter(node: Element, seconds: number): void;
    /**
     * Pone en `node` datos del evento para dar estilo con CSS: `data-type`, `data-platform`, `data-user`
     * (@usuario en minúsculas), `data-mod`, `data-sub` y `data-gift`. Devuelve el mismo `node`.
     */
    mark<T extends Element>(node: T, event: LiveEvent): T;
  }
}

interface Window {
  HB: HiveBuzz.Sdk;
}
declare const HB: HiveBuzz.Sdk;
