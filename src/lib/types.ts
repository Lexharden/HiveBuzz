// El esquema de eventos tiene una única fuente de verdad: el sidecar (espejo de events.rs).
export type { EventType, LiveEvent, LiveGift, LiveUser, Platform } from "../../sidecar/src/types";
import type { Platform } from "../../sidecar/src/types";

export type ConnectionState =
  | "disconnected"
  | "waiting_live"
  | "connected"
  | "signature_error"
  | "reconnecting";

export interface StatusUpdate {
  state: ConnectionState;
  detail: string | null;
  attempt: number | null;
  retryInMs: number | null;
}

/** Estado de una plataforma tal como llega de Rust. */
export interface PlatformStatus extends StatusUpdate {
  platform: Platform;
}

export const PLATFORMS: Platform[] = ["tiktok", "twitch"];

/** Familia de la biblioteca de fuentes de los overlays. */
export interface FontFamily {
  family: string;
  weights: number[];
}

export interface OverlayInfo {
  id: string;
  name: string;
  url: string;
  /** La misma dirección por HTTPS (con `localhost`), o `null` si el HTTPS no arrancó. */
  httpsUrl: string | null;
}

/** Estado del certificado del HTTPS local. `installed: null` = este sistema no permite comprobarlo. */
export interface HttpsStatus {
  installed: boolean | null;
  caPath: string | null;
  /** Dominio de los overlays por HTTPS (el que acepta TikTok LIVE Studio). */
  host: string;
  /** ¿Resuelve ese dominio a esta máquina? */
  dnsOk: boolean;
}

export interface AppInfo {
  serverPort: number;
  serverError: string | null;
  httpsPort: number | null;
  httpsError: string | null;
  /** Servidor de los overlays personalizados (puerto del HTTP + 2) y su HTTPS (+ 3). */
  customPort: number | null;
  customError: string | null;
  customHttpsPort: number | null;
  customHttpsError: string | null;
  overlays: OverlayInfo[];
  mediaBase: string;
  /** Base de las imágenes de la lista oficial de regalos (`null` si faltan los recursos). */
  giftsBase: string | null;
  overlayToken: string;
  lastUsername: string | null;
  lastTwitchChannel: string | null;
}

export type SimKind =
  | "gift"
  | "bigGift"
  | "chat"
  | "like"
  | "follow"
  | "share"
  | "subscribe"
  | "join";

// ---- Reglas (espejo de src-tauri/src/rules/model.rs) ----

export type Trigger =
  | { type: "gift"; giftId?: number; giftName?: string; minCoins?: number }
  | { type: "follow" }
  | { type: "share" }
  | { type: "subscribe" }
  | { type: "join" }
  | { type: "subEmote" }
  | { type: "emote"; emoteId?: string }
  | { type: "like"; every: number }
  | { type: "command"; command: string }
  | { type: "keyword"; keywords: string[]; wholeWord: boolean }
  | { type: "goalReached"; goalId: string }
  | { type: "timerEnded"; timerId: string }
  | { type: "api"; name: string };

export type TriggerType = Trigger["type"];

export type Role = "moderator" | "subscriber" | "follower";

export interface Schedule {
  days: number[];
  from: string;
  to: string;
}

export interface Conditions {
  globalCooldownMs: number;
  userCooldownMs: number;
  rolesAny: Role[];
  minTeamLevel?: number;
  minGifterLevel?: number;
  /** Debe estar en alguno de estos grupos de espectadores (ids). Vacío o ausente = cualquiera. */
  groupsAny?: string[];
  /** No debe estar en ninguno de estos grupos (ids). */
  groupsNone?: string[];
  probability: number;
  schedule?: Schedule;
}

/** Acción abierta: `type` + parámetros propios de cada ejecutor. */
/** Capa libre de una alerta: texto o imagen colocados por porcentajes (x, y = centro). */
export type AlertLayer =
  | { type: "text"; text: string; x: number; y: number; size?: number; color?: string; fontFamily?: string; bold?: boolean }
  | { type: "image"; mediaId?: string; imageUrl?: string; x: number; y: number; width?: number };

export interface ActionSpec {
  type: string;
  [param: string]: unknown;
}

export interface Step {
  delayMs: number;
  action: ActionSpec;
}

export interface Rule {
  id: string;
  name: string;
  enabled: boolean;
  trigger: Trigger;
  conditions: Conditions;
  plan: { mode: "sequence" | "parallel"; steps: Step[] };
  priority?: number;
  ttlMs: number;
  /** Puntos que paga el espectador que la dispara (la regla se vuelve una recompensa canjeable). */
  costPoints?: number;
  /** Exclusiva: si se dispara, las reglas que no lo son no se disparan para ese mismo evento. */
  replacesGeneral?: boolean;
}

/** Un usuario de un grupo; sin `platform` vale en cualquier plataforma. */
export interface Member {
  handle: string;
  platform?: "tiktok" | "twitch";
}

/** Grupo de espectadores (VIPs, Amigos…) que reglas y comandos pueden exigir o excluir. */
export interface ViewerGroup {
  id: string;
  name: string;
  members: Member[];
}

export interface FiredReport {
  ruleId: string;
  ruleName: string;
  ts: number;
  queued: boolean;
}

export interface QueueInfo {
  pending: number;
  running: number;
  jobs: number;
}

// ---- Bibliotecas ----

/** Un sonido de MyInstants (aún no está en la biblioteca). */
export interface Instant {
  slug: string;
  name: string;
  /** Ruta del audio dentro de MyInstants. */
  file: string;
}

export interface Sound {
  id: string;
  name: string;
  file: string;
  volume: number;
  createdMs: number;
}

export interface Media {
  id: string;
  name: string;
  file: string;
  kind: "image" | "video";
  createdMs: number;
}

// ---- TTS (espejo de src-tauri/src/tts/policy.rs) ----

export type VoiceMode = "single" | "byRole" | "randomPerUser" | "randomPerMessage";

export interface FilterConfig {
  profanityEnabled: boolean;
  profanityMode: "skip" | "censor";
  profanityWords: string[];
  skipLinks: boolean;
  stripEmojis: boolean;
  maxRepeat: number;
  maxChars: number;
}

/** Lectura del chat y voces de una plataforma (cada una tiene la suya). */
export interface ChatTts {
  enabled: boolean;
  command: string | null;
  rolesAny: Role[];
  minTeamLevel: number | null;
  minGifterLevel: number | null;
  recentDonorsMinutes: number | null;
  /** Los moderadores se leen aunque no cumplan rol, niveles ni lo de donador reciente. */
  alwaysReadModerators: boolean;
  userCooldownMs: number;
  ignoreUsers: string[];
  ignoreBangCommands: boolean;
  template: string;
  maxWaitMs: number;
  filters: FilterConfig;
  voiceMode: VoiceMode;
  defaultVoice: string | null;
  roleVoices: { moderator: string | null; subscriber: string | null; follower: string | null };
  randomVoices: string[];
  /** Voz fija para espectadores concretos (gana a la del modo). */
  userVoices: UserVoice[];
  rate: number;
  volume: number;
}

export interface UserVoice {
  /** @usuario, sin la @. */
  user: string;
  /** `motor:voz`. */
  voice: string;
}

export interface TtsConfig {
  tiktok: ChatTts;
  twitch: ChatTts;
  piperPath: string | null;
  piperVoicesDir: string | null;
  micGuard: MicGuard;
}

/** Qué hace el TTS cuando el streamer habla: repetir la palabra cortada, repetir el mensaje o saltarlo. */
export type MicGuardMode = "repeatWord" | "repeatMessage" | "skip";

export interface MicGuard {
  enabled: boolean;
  mode: MicGuardMode;
  /** null = micrófono predeterminado. */
  device: string | null;
  thresholdDb: number;
  holdMs: number;
}

export interface MicDevice {
  name: string;
  isDefault: boolean;
}

export interface MicStatus {
  active: boolean;
  speaking: boolean;
  levelDb: number;
  error: string | null;
}

export interface VoiceInfo {
  id: string;
  engine: string;
  name: string;
  lang: string | null;
}

export interface CatalogEntry {
  id: string;
  label: string;
  approxMb: number;
  installed: boolean;
}

export interface TtsStatus {
  piperInstalled: boolean;
  canInstallPiper: boolean;
  catalog: CatalogEntry[];
  /** Voces de Piper importadas por el usuario (no son del catálogo). */
  custom: VoiceInfo[];
}

export interface InstallProgress {
  stage: string;
  done: number;
  total: number | null;
}

// ---- Overlays (espejo de src-tauri/src/overlay_config/schema.rs) ----

export type FieldGroup = "style" | "behavior";

interface FieldBase {
  key: string;
  /** Clave de i18n (en los overlays personalizados, el texto ya traducido). */
  label: string;
  group: FieldGroup;
}

export type FieldDef =
  | (FieldBase & { kind: "color"; default: string })
  | (FieldBase & { kind: "number"; default: number; min: number; max: number; step: number })
  | (FieldBase & { kind: "select"; default: string; options: [string, string][] })
  | (FieldBase & { kind: "bool"; default: boolean })
  /** Sin `maxLen`: sin límite. `multiline`: admite saltos de línea. */
  | (FieldBase & { kind: "text"; default: string; maxLen?: number; multiline?: boolean })
  | (FieldBase & { kind: "font"; default: string })
  /** Lista de textos (un elemento por línea en el formulario). Sin `maxItems`/`maxLen`: sin límite. */
  | (FieldBase & { kind: "list"; default: string[]; maxItems?: number; maxLen?: number })
  /** Archivo elegido por el usuario: el valor es el nombre interno del archivo copiado, o `""`. */
  | (FieldBase & { kind: "file"; accept: string; extensions: string[] });

export interface OverlayDef {
  id: string;
  /** Clave de i18n. */
  name: string;
  /** Número de pantalla si es una pantalla de alertas. */
  screen?: number;
  fields: FieldDef[];
}

export type ConfigValue = string | number | boolean | string[];

export type OverlayConfig = Record<string, ConfigValue>;

/** Progreso de una copia larga de overlays personalizados (evento `custom-overlay-progress`). */
export interface CustomOverlayProgress {
  done: number;
  total: number;
  /** `false` en el último aviso: la copia terminó. */
  active: boolean;
}

// ---- Overlays personalizados (espejo de src-tauri/src/custom_overlays/service.rs y commands_custom.rs) ----

export type CustomOverlayStatus = "ok" | "error" | "missing";

export interface CustomOverlay {
  id: string;
  name: string;
  version: string | null;
  author: string | null;
  description: string | null;
  source: "imported" | "linked";
  /** Carpeta vinculada (solo en los vinculados). */
  path: string | null;
  status: CustomOverlayStatus;
  error: string | null;
  size: { width: number; height: number } | null;
  token: string;
  /** Tipos de evento que recibe (`null` = todos). */
  events: string[] | null;
  channels: string[];
  settings: number;
  hasState: boolean;
  createdMs: number;
  /** `null` si su servidor no arrancó. */
  url: string | null;
  httpsUrl: string | null;
}

export interface CustomOverlayInspect {
  name: string;
  version: string | null;
  author: string | null;
  description: string | null;
  kind: "html" | "package";
  files: number;
  bytes: number;
  events: string[] | null;
  channels: string[];
  settings: number;
}

export interface OverlayTemplate {
  id: string;
  name: string;
  description: string | null;
}

// ---- Metas ----

export type GoalKind =
  | { type: "likes" }
  | { type: "follows" }
  | { type: "shares" }
  | { type: "subscribers" }
  | { type: "coins" }
  | { type: "gift"; giftId?: number; giftName?: string };

export type OnReach = { type: "stop" } | { type: "reset" } | { type: "extend"; add: number };

export interface Goal {
  id: string;
  name: string;
  kind: GoalKind;
  target: number;
  current: number;
  onReach: OnReach;
  resetOnSession: boolean;
  reachedCount: number;
}

// ---- Timers ----

export type ExtensionSource =
  | { type: "coins"; perCoins: number }
  | { type: "likes"; perLikes: number }
  | { type: "follow" }
  | { type: "share" }
  | { type: "subscribe" }
  | { type: "gift"; giftId?: number; giftName?: string };

export interface Extension {
  source: ExtensionSource;
  /** Segundos que suma cada vez; negativo = resta. */
  seconds: number;
}

export type TimerMode = "countdown" | "stopwatch";

export interface TimerConfig {
  id: string;
  name: string;
  mode: TimerMode;
  startSeconds: number;
  maxSeconds?: number;
  extensions: Extension[];
}

export type TimerStatus = "idle" | "running" | "paused" | "ended";

export interface TimerView {
  config: TimerConfig;
  status: TimerStatus;
  remainingMs: number;
}

export type LeaderboardScope = "session" | "day" | "all";

export interface DonorEntry {
  userId: string;
  uniqueId: string;
  nickname: string;
  avatar: string;
  coins: number;
  gifts: number;
}

export interface Counters {
  likes: number;
  viewers: number;
  peakViewers: number;
}

/** Un regalo del catálogo: lista oficial + lo aprendido en directo + lo puesto a mano. */
export interface GiftView {
  /** Identifica la fila: el id en texto o `name:<clave>`. */
  key: string;
  id: number | null;
  /** Otros ids del mismo regalo (variantes con el mismo nombre y precio). */
  otherIds: number[];
  nameEn: string | null;
  nameEs: string | null;
  also: string[];
  displayName: string;
  diamonds: number | null;
  seen: number;
  lastSeen: number | null;
  /** Archivo de la imagen local (servida en `giftsBase`), o vacío. */
  image: string;
  /** Icono oficial en el CDN de TikTok. */
  iconUrl: string;
  /** Solo de la lista oficial: aún no visto en un directo. */
  referenceOnly: boolean;
  manual: boolean;
}

/** Alta o edición manual de un regalo. */
export interface ManualGift {
  previousKey?: string;
  id?: number;
  nameEn?: string;
  nameEs?: string;
  diamonds?: number;
}

export interface GiftsInfo {
  total: number;
  official: number;
  seen: number;
  manual: number;
}
