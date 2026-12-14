import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";

export interface AppPrefs {
  closeToTray: boolean;
  startMinimized: boolean;
  language: "es" | "en";
  autoUpdateCheck: boolean;
  /** Salida de audio de sonidos y voz; `null` = la predeterminada del sistema. */
  audioOutput: string | null;
  /** Notificación del sistema si se cae la conexión con la ventana en la bandeja. */
  notifyConnection: boolean;
}

export interface AudioOutput {
  name: string;
  isDefault: boolean;
}

export interface LogEntry {
  tsMs: number;
  level: "ERROR" | "WARN" | "INFO" | "DEBUG" | "TRACE";
  target: string;
  message: string;
}

export interface StreamSummary {
  id: number;
  endedMs: number;
  coins: number;
  peakViewers: number;
  giftsTotal: number;
  chats: number;
  likes: number;
  follows: number;
  shares: number;
  subscribers: number;
}

export interface StreamStats extends StreamSummary {
  gifts: { name: string; count: number; coins: number }[];
  donors: { userId: string; uniqueId: string; nickname: string; coins: number; gifts: number }[];
}

export interface ProfileInfo {
  id: string;
  name: string;
  updatedMs: number;
  ruleCount: number;
  overlayCount: number;
}

export interface BackupSummary {
  rules: number;
  goals: number;
  timers: number;
  overlays: number;
  sounds: number;
  media: number;
  fonts: number;
  /** Regalos hechos a mano en el catálogo. */
  gifts: number;
  profiles: number;
  /** Overlays personalizados importados (los vinculados a una carpeta no viajan). */
  customOverlays: number;
  skipped: string[];
  /** Acciones que tocan red, teclado u OBS, p. ej. "webhook × 3". */
  risky: string[];
}

export interface UpdateInfo {
  available: boolean;
  version: string | null;
  current: string;
  notes: string | null;
}

export interface ReleaseInfo {
  tag: string;
  version: string;
  name: string;
  notes: string;
  publishedAt: string | null;
  prerelease: boolean;
  /** Trae `latest.json` firmado: se instala desde la app. */
  installable: boolean;
  url: string;
  relation: "newer" | "current" | "older" | "unknown";
  /** Puede abrir la base de datos actual. Si no (una versión anterior a la última migración), no se ofrece instalarla. */
  compatible: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export interface SongConfig {
  enabled: boolean;
  commands: string[];
  minRole: "everyone" | "follower" | "subscriber" | "moderator";
  costPoints: number;
  perUserLimit: number;
  userCooldownS: number;
  maxDurationS: number;
  blockedTerms: string[];
  blockedUsers: string[];
  noRepeat: boolean;
}

export interface ControlConfig {
  enabled: boolean;
  minRole: SongConfig["minRole"];
  skipCommands: string[];
  pauseCommands: string[];
  resumeCommands: string[];
  volumeCommands: string[];
  queueCommands: string[];
  skipVotes: number;
  volumeStep: number;
  queueShowS: number;
}

export interface SpotifyConfig {
  clientId: string;
  song: SongConfig;
  control: ControlConfig;
}

/** Orden al reproductor: los dos de volumen llevan valor (0–100 para fijar, ±100 para subir o bajar). */
export type SpotifyOp = "next" | "previous" | "pause" | "resume" | "volumeSet" | "volumeChange";

export interface SpotifyOverview {
  playing: { track: SpotifyTrack; progressMs: number; isPlaying: boolean } | null;
  queue: { track: SpotifyTrack; requestedBy: string | null }[];
}

export interface SpotifyStatus {
  connected: boolean;
  clientIdSet: boolean;
  usesBuiltinApp: boolean;
  redirectUri: string;
  pendingRequests: number;
}

export interface SpotifyTrack {
  id: string;
  uri: string;
  name: string;
  artists: string[];
  durationMs: number;
  image: string | null;
}

export const systemApi = {
  getPrefs: () => invoke<AppPrefs>("get_app_prefs"),
  setPrefs: (prefs: AppPrefs) => invoke<AppPrefs>("set_app_prefs", { prefs }),
  listAudioOutputs: () => invoke<AudioOutput[]>("list_audio_outputs"),
  testAudioOutput: () => invoke<void>("test_audio_output"),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),

  getLogs: (minLevel: string, limit: number) => invoke<LogEntry[]>("get_logs", { minLevel, limit }),
  clearLogs: () => invoke<void>("clear_logs"),
  /** Deja en `hivebuzz.log` un error de la interfaz (lo atrapa el ErrorBoundary). */
  reportUiError: (message: string, stack: string) => invoke<void>("report_ui_error", { message, stack }),
  exportLogs: async (): Promise<boolean> => {
    const path = await save({ defaultPath: "hivebuzz-logs.txt", filters: [{ name: "Texto", extensions: ["txt"] }] });
    if (!path) return false;
    await invoke<void>("export_logs", { path });
    return true;
  },

  listStreams: () => invoke<StreamSummary[]>("list_streams", { limit: 100 }),
  getStream: (id: number) => invoke<StreamStats>("get_stream", { id }),
  deleteStream: (id: number) => invoke<boolean>("delete_stream", { id }),

  listProfiles: () => invoke<ProfileInfo[]>("list_profiles"),
  activeProfile: () => invoke<string | null>("active_profile"),
  saveProfile: (id: string | null, name: string) => invoke<ProfileInfo>("save_profile", { id, name }),
  applyProfile: (id: string) => invoke<void>("apply_profile", { id }),
  renameProfile: (id: string, name: string) => invoke<void>("rename_profile", { id, name }),
  deleteProfile: (id: string) => invoke<boolean>("delete_profile", { id }),

  exportConfig: async (): Promise<BackupSummary | null> => {
    const path = await save({ defaultPath: "hivebuzz-config.zip", filters: [{ name: "HiveBuzz", extensions: ["zip"] }] });
    if (!path) return null;
    return invoke<BackupSummary>("export_config", { path });
  },
  importConfig: async (): Promise<BackupSummary | null> => {
    const path = await open({ multiple: false, filters: [{ name: "HiveBuzz", extensions: ["zip"] }] });
    if (typeof path !== "string") return null;
    return invoke<BackupSummary>("import_config", { path });
  },
  hasPendingImport: () => invoke<boolean>("has_pending_import"),
  cancelPendingImport: () => invoke<void>("cancel_pending_import"),
  takeImportNotice: () => invoke<string | null>("take_import_notice"),
  restartApp: () => invoke<void>("restart_app"),

  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  listReleases: () => invoke<ReleaseInfo[]>("list_releases"),
  prepareRelease: (tag: string) => invoke<UpdateInfo>("prepare_release", { tag }),

  spotifyGetConfig: () => invoke<SpotifyConfig>("spotify_get_config"),
  spotifySetConfig: (config: SpotifyConfig) => invoke<SpotifyConfig>("spotify_set_config", { config }),
  spotifyStatus: () => invoke<SpotifyStatus>("spotify_status"),
  spotifyConnect: () => invoke<void>("spotify_connect"),
  spotifyDisconnect: () => invoke<void>("spotify_disconnect"),
  spotifyQueueTest: (query: string) => invoke<SpotifyTrack>("spotify_queue_test", { query }),
  spotifyControl: (op: SpotifyOp, value?: number) => invoke<void>("spotify_control", { op, value }),
  spotifyOverview: () => invoke<SpotifyOverview>("spotify_overview"),
};

export const onUpdateProgress = (cb: (p: UpdateProgress) => void): Promise<UnlistenFn> =>
  listen<UpdateProgress>("update-progress", (e) => cb(e.payload));
