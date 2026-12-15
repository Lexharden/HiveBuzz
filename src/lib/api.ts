import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import i18n from "../i18n";
import { describeError, isAppError } from "./errors";
import type {
  AppInfo,
  Counters,
  CustomOverlay,
  CustomOverlayInspect,
  CustomOverlayProgress,
  OverlayTemplate,
  DonorEntry,
  FiredReport,
  FontFamily,
  GiftsInfo,
  GiftView,
  ManualGift,
  HttpsStatus,
  Goal,
  InstallProgress,
  LeaderboardScope,
  LiveEvent,
  Media,
  OverlayConfig,
  OverlayDef,
  Platform,
  PlatformStatus,
  QueueInfo,
  Rule,
  SimKind,
  Instant,
  ViewerGroup,
  Sound,
  TimerConfig,
  TimerView,
  TtsConfig,
  TtsStatus,
  MicDevice,
  MicGuard,
  MicStatus,
  VoiceInfo,
} from "./types";

export const api = {
  // Conexión y ajustes
  connect: (platform: Platform, username: string) => invoke<void>("connect", { platform, username }),
  disconnect: (platform: Platform) => invoke<void>("disconnect", { platform }),
  getStatuses: () => invoke<PlatformStatus[]>("get_statuses"),
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  setServerPort: (port: number) => invoke<void>("set_server_port", { port }),
  listFonts: () => invoke<FontFamily[]>("list_fonts"),
  importFont: (path: string, name?: string) => invoke<FontFamily>("import_font", { path, name }),
  downloadGoogleFont: (family: string) => invoke<FontFamily>("download_google_font", { family }),
  deleteFont: (family: string) => invoke<void>("delete_font", { family }),
  // Catálogo de regalos
  listGifts: (query?: string, limit?: number) => invoke<GiftView[]>("list_gifts", { query, limit }),
  getGift: (key: string) => invoke<GiftView | null>("get_gift", { key }),
  saveGift: (gift: ManualGift) => invoke<GiftView>("save_gift", { gift }),
  deleteGift: (key: string) => invoke<boolean>("delete_gift", { key }),
  giftsInfo: () => invoke<GiftsInfo>("gifts_info"),
  httpsStatus: () => invoke<HttpsStatus>("https_status"),
  installLocalCa: () => invoke<void>("install_local_ca"),
  uninstallLocalCa: () => invoke<void>("uninstall_local_ca"),
  simulateEvent: (kind: SimKind, platform: Platform = "tiktok") => invoke<LiveEvent>("simulate_event", { kind, platform }),
  simulateBurst: (count: number, platform: Platform = "tiktok") => invoke<void>("simulate_burst", { count, platform }),
  recentEvents: (limit: number) => invoke<LiveEvent[]>("recent_events", { limit }),

  // Reglas y cola
  listRules: () => invoke<Rule[]>("list_rules"),
  saveRule: (rule: Rule) => invoke<void>("save_rule", { rule }),
  deleteRule: (id: string) => invoke<boolean>("delete_rule", { id }),
  setRuleEnabled: (id: string, enabled: boolean) => invoke<void>("set_rule_enabled", { id, enabled }),
  testRule: (id: string) => invoke<"queued" | "dropped" | "empty">("test_rule", { id }),
  listActionTypes: () => invoke<string[]>("list_action_types"),
  queueStats: () => invoke<QueueInfo>("queue_stats"),
  clearQueue: () => invoke<void>("clear_queue"),

  // Sonidos y medios
  listSounds: () => invoke<Sound[]>("list_sounds"),
  importSound: (path: string, name?: string) => invoke<Sound>("import_sound", { path, name }),
  updateSound: (id: string, patch: { name?: string; volume?: number }) =>
    invoke<Sound>("update_sound", { id, name: patch.name, volume: patch.volume }),
  deleteSound: (id: string) => invoke<void>("delete_sound", { id }),
  previewSound: (id: string) => invoke<void>("preview_sound", { id }),
  listViewerGroups: () => invoke<ViewerGroup[]>("list_viewer_groups"),
  saveViewerGroup: (group: ViewerGroup) => invoke<ViewerGroup>("save_viewer_group", { group }),
  deleteViewerGroup: (id: string) => invoke<void>("delete_viewer_group", { id }),
  viewerGroupUsage: (id: string) => invoke<number>("viewer_group_usage", { id }),
  myinstantsSearch: (query: string, page: number) => invoke<Instant[]>("myinstants_search", { query, page }),
  myinstantsPreview: (file: string) => invoke<void>("myinstants_preview", { file }),
  myinstantsDownload: (file: string, name: string) => invoke<Sound>("myinstants_download", { file, name }),
  stopAudio: () => invoke<void>("stop_audio"),
  listMedia: () => invoke<Media[]>("list_media"),
  importMedia: (path: string, name?: string) => invoke<Media>("import_media", { path, name }),
  renameMedia: (id: string, name: string) => invoke<void>("rename_media", { id, name }),
  deleteMedia: (id: string) => invoke<void>("delete_media", { id }),

  // TTS
  getTtsConfig: () => invoke<TtsConfig>("get_tts_config"),
  setTtsConfig: (config: TtsConfig) => invoke<TtsConfig>("set_tts_config", { config }),
  listTtsVoices: () => invoke<VoiceInfo[]>("list_tts_voices"),
  getTtsStatus: () => invoke<TtsStatus>("get_tts_status"),
  ttsPreview: (text: string, voice?: string, platform?: Platform) => invoke<void>("tts_preview", { text, voice, platform }),
  ttsSkip: () => invoke<void>("tts_skip"),
  installPiper: () => invoke<void>("install_piper"),
  installPiperVoice: (id: string) => invoke<void>("install_piper_voice", { id }),
  importPiperVoice: (path: string, name?: string) => invoke<string>("import_piper_voice", { path, name }),
  deletePiperVoice: (name: string) => invoke<void>("delete_piper_voice", { name }),
  listMicDevices: () => invoke<MicDevice[]>("list_mic_devices"),
  micPreview: (guard: MicGuard | null) => invoke<void>("mic_preview", { guard }),
  getMicStatus: () => invoke<MicStatus>("get_mic_status"),

  // Overlays
  listOverlays: () => invoke<OverlayDef[]>("list_overlays"),
  // Overlays personalizados
  listCustomOverlays: () => invoke<CustomOverlay[]>("list_custom_overlays"),
  customOverlaySchema: (id: string, lang: string) => invoke<OverlayDef>("custom_overlay_schema", { id, lang }),
  inspectCustomOverlay: (path: string) => invoke<CustomOverlayInspect>("inspect_custom_overlay", { path }),
  importCustomOverlay: (path: string) => invoke<CustomOverlay>("import_custom_overlay", { path }),
  linkCustomOverlay: (path: string) => invoke<CustomOverlay>("link_custom_overlay", { path }),
  relinkCustomOverlay: (id: string, path: string) => invoke<CustomOverlay>("relink_custom_overlay", { id, path }),
  deleteCustomOverlay: (id: string) => invoke<void>("delete_custom_overlay", { id }),
  reloadCustomOverlay: (id: string) => invoke<CustomOverlay>("reload_custom_overlay", { id }),
  resetCustomOverlayState: (id: string) => invoke<void>("reset_custom_overlay_state", { id }),
  regenerateCustomOverlayUrl: (id: string) => invoke<CustomOverlay>("regenerate_custom_overlay_url", { id }),
  exportCustomOverlay: (id: string, path: string) => invoke<CustomOverlayInspect>("export_custom_overlay", { id, path }),
  openCustomOverlayFolder: (id: string) => invoke<void>("open_custom_overlay_folder", { id }),
  /** Copia el archivo elegido para un ajuste `file`; devuelve el valor que hay que guardar en ese ajuste. */
  addCustomOverlayAsset: (id: string, key: string, path: string) => invoke<string>("add_custom_overlay_asset", { id, key, path }),
  cancelCustomOverlayJobs: () => invoke<void>("cancel_custom_overlay_jobs"),
  listOverlayTemplates: () => invoke<OverlayTemplate[]>("list_overlay_templates"),
  /** Duplica un overlay integrado (no las alertas) como overlay personalizado, con su configuración actual. */
  ejectOverlay: (id: string, folder: string | null) => invoke<CustomOverlay>("eject_overlay", { id, folder }),
  createCustomOverlayFromTemplate: (template: string, folder: string | null) =>
    invoke<CustomOverlay>("create_custom_overlay_from_template", { template, folder }),
  getOverlayConfig: (id: string) => invoke<OverlayConfig>("get_overlay_config", { id }),
  setOverlayConfig: (id: string, patch: Partial<OverlayConfig>) => invoke<OverlayConfig>("set_overlay_config", { id, patch }),
  exportOverlayTheme: (id: string, path: string, name: string) => invoke<void>("export_overlay_theme", { id, path, name }),
  importOverlayTheme: (id: string, path: string) => invoke<{ config: OverlayConfig; skipped: number }>("import_overlay_theme", { id, path }),
  resetOverlayConfig: (id: string) => invoke<OverlayConfig>("reset_overlay_config", { id }),
  testOverlay: (id: string) => invoke<void>("test_overlay", { id }),
  getAlertScreens: () => invoke<number>("get_alert_screens"),
  setAlertScreens: (count: number) => invoke<number>("set_alert_screens", { count }),

  // Metas, timers, ranking y sesión
  listGoals: () => invoke<Goal[]>("list_goals"),
  saveGoal: (goal: Goal) => invoke<void>("save_goal", { goal }),
  deleteGoal: (id: string) => invoke<boolean>("delete_goal", { id }),
  adjustGoal: (id: string, delta: number) => invoke<void>("adjust_goal", { id, delta }),
  resetGoal: (id: string) => invoke<void>("reset_goal", { id }),
  jarState: () => invoke<{ coins: number; laps: number }>("jar_state"),
  jarAdd: (delta: number) => invoke<void>("jar_add", { delta }),
  jarSet: (coins: number) => invoke<void>("jar_set", { coins }),
  jarReset: () => invoke<void>("jar_reset"),
  listTimers: () => invoke<TimerView[]>("list_timers"),
  saveTimer: (config: TimerConfig) => invoke<void>("save_timer", { config }),
  deleteTimer: (id: string) => invoke<boolean>("delete_timer", { id }),
  controlTimer: (id: string, op: "start" | "pause" | "resume" | "reset" | "add", seconds?: number) =>
    invoke<void>("control_timer", { id, op, seconds }),
  getLeaderboard: (scope: LeaderboardScope, limit: number) => invoke<DonorEntry[]>("get_leaderboard", { scope, limit }),
  clearDonorHistory: () => invoke<void>("clear_donor_history"),
  getCounters: () => invoke<Counters>("get_counters"),
  newSession: () => invoke<number>("new_session"),
};

export const onStatus = (cb: (s: PlatformStatus) => void): Promise<UnlistenFn> =>
  listen<PlatformStatus>("connection-status", (e) => cb(e.payload));

export const onEvents = (cb: (events: LiveEvent[]) => void): Promise<UnlistenFn> =>
  listen<LiveEvent[]>("live-events", (e) => cb(e.payload));

export const onRuleFired = (cb: (r: FiredReport) => void): Promise<UnlistenFn> =>
  listen<FiredReport>("rule-fired", (e) => cb(e.payload));

/** Temas de `ui-changed` (espejo de `Topic` en src-tauri/src/ui_sync.rs). */
export type UiTopic = "goals" | "timers" | "poll" | "wheel" | "jar" | "spotify" | "queue" | "customOverlays";

/** Avisa cuando cambia alguno de `topics` (el backend agrupa los cambios cada 250 ms). */
export const onUiChanged = (topics: readonly UiTopic[], cb: () => void): Promise<UnlistenFn> =>
  listen<{ topics: UiTopic[] }>("ui-changed", (e) => {
    if (e.payload.topics.some((t) => topics.includes(t))) cb();
  });

export const onCustomOverlayProgress = (cb: (p: CustomOverlayProgress) => void): Promise<UnlistenFn> =>
  listen<CustomOverlayProgress>("custom-overlay-progress", (e) => cb(e.payload));

export const onInstallProgress =(cb: (p: InstallProgress) => void): Promise<UnlistenFn> =>
  listen<InstallProgress>("tts-install-progress", (e) => cb(e.payload));

/** Abre el selector de carpetas del sistema; devuelve la ruta elegida o `null` si se cancela. */
export async function pickFolder(title?: string): Promise<string | null> {
  const picked = await open({ multiple: false, directory: true, title });
  return typeof picked === "string" ? picked : null;
}

/** Abre el selector de archivos del sistema; devuelve la ruta elegida o `null` si se cancela. */
export async function pickFile(name: string, extensions: string[]): Promise<string | null> {
  const picked = await open({ multiple: false, directory: false, filters: [{ name, extensions }] });
  return typeof picked === "string" ? picked : null;
}

/**
 * Texto de un error para la UI. Los de los comandos llegan como objeto (`AppError` serializado) y se traducen;
 * los de los plugins y del propio JS, como texto o `Error`.
 */
export function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  if (isAppError(err)) return describeError(err, { t: (k, p) => i18n.t(k, p), exists: (k) => i18n.exists(k) });
  return String(err);
}
