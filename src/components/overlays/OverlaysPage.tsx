import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import { api, errorMessage, pickFile, pickFolder } from "../../lib/api";
import { useUiChanged } from "../../lib/useUiChanged";
import type { AppInfo, ConfigValue, CustomOverlay, OverlayConfig, OverlayDef } from "../../lib/types";
import { Btn, Card, ErrorText, toast } from "../ui";
import { CustomOverlayPanel, NewCustomOverlay, StatusDot } from "./CustomOverlays";
import { Preview } from "./Preview";
import { SchemaForm } from "./SchemaForm";

/** Overlays que tienen botón «probar» (los demás muestran datos reales). */
const TESTABLE = new Set(["chat", "feed", "gifts", "nowplaying", "songqueue", "jar"]);
/** Las pantallas de alertas (`alerts`, `alerts2`…) también se pueden probar. */
const isTestable = (d: OverlayDef) => TESTABLE.has(d.id) || d.screen !== undefined;
/** Cuánto se espera antes de enviar un cambio (mientras se arrastra un color o se teclea). */
const SEND_DELAY_MS = 120;
/** Entrada de la lista para crear un overlay personalizado. */
const NEW_CUSTOM = "__new";
const isCustomId = (id: string) => id.startsWith("custom-");

export function OverlaysPage({ info }: { info: AppInfo | null }) {
  const { t } = useTranslation();
  const [defs, setDefs] = useState<OverlayDef[]>([]);
  const [selected, setSelected] = useState<string>("alerts");
  /** Pantallas de alertas creadas (las demás pantallas del esquema no se muestran). */
  const [screens, setScreens] = useState(5);
  const [config, setConfig] = useState<OverlayConfig>({});
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [customs, setCustoms] = useState<CustomOverlay[]>([]);
  const timers = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  const alive = useRef(true);
  const selectedRef = useRef(selected);
  selectedRef.current = selected;

  // La lista de personalizados se relee cuando el backend avisa (importar, borrar, guardar en la carpeta…).
  const loadCustoms = useCallback(() => {
    void api
      .listCustomOverlays()
      .then((list) => {
        if (!alive.current) return;
        setCustoms(list);
        const sel = selectedRef.current;
        if (!isCustomId(sel)) return;
        if (!list.some((o) => o.id === sel)) setSelected("alerts");
        // Un manifiesto que cambió puede traer ajustes nuevos.
        else void api.getOverlayConfig(sel).then((c) => alive.current && selectedRef.current === sel && setConfig(c)).catch(() => undefined);
      })
      .catch(() => undefined);
  }, []);
  useUiChanged(["customOverlays"], loadCustoms);

  useEffect(() => {
    alive.current = true;
    const pending = timers.current;
    void api.listOverlays().then((d) => alive.current && setDefs(d)).catch((e: unknown) => setError(errorMessage(e)));
    void api.getAlertScreens().then((n) => alive.current && setScreens(n)).catch(() => undefined);
    return () => {
      alive.current = false;
      pending.forEach(clearTimeout);
    };
  }, []);

  useEffect(() => {
    setError(null);
    if (selected === NEW_CUSTOM) return;
    void api.getOverlayConfig(selected).then((c) => alive.current && setConfig(c)).catch((e: unknown) => setError(errorMessage(e)));
  }, [selected]);

  const visible = defs.filter((d) => d.screen === undefined || d.screen <= screens);
  const def = visible.find((d) => d.id === selected);
  const custom = customs.find((o) => o.id === selected);
  const nameOf = (d: OverlayDef) => t(d.name, { n: d.screen });

  /** Crea (o quita) pantallas de alertas; si se quita la que se está viendo, vuelve a la primera. */
  async function resizeScreens(count: number) {
    try {
      const n = await api.setAlertScreens(count);
      setScreens(n);
      const last = defs.find((d) => d.screen === n);
      if (count > screens && last) setSelected(last.id);
      else if (!defs.some((d) => d.id === selected && (d.screen === undefined || d.screen <= n))) setSelected("alerts");
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  /**
   * Duplica el overlay integrado como overlay personalizado (en una carpeta para editarlo, o importado) y lo
   * selecciona. Antes se envían los cambios que aún esperan su turno: la copia lleva la configuración actual.
   */
  async function eject(id: string, inFolder: boolean) {
    setError(null);
    try {
      const folder = inFolder ? await pickFolder(t("customOverlays.pickParent")) : null;
      if (inFolder && !folder) return;
      const pending = timers.current;
      if (pending.size > 0) {
        const patch: Partial<OverlayConfig> = {};
        for (const [key, timer] of pending) {
          clearTimeout(timer);
          patch[key] = config[key];
        }
        pending.clear();
        await api.setOverlayConfig(id, patch);
      }
      const o = await api.ejectOverlay(id, folder);
      if (!alive.current) return;
      setCustoms((l) => (l.some((x) => x.id === o.id) ? l : [...l, o]));
      setSelected(o.id);
      toast(t("overlays.ejected"));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const url = info?.overlays.find((o) => o.id === selected)?.url;
  const httpsUrl = info?.overlays.find((o) => o.id === selected)?.httpsUrl ?? undefined;

  /** Aplica el cambio en pantalla al instante y lo manda al backend con un pequeño retardo. */
  const change = useCallback(
    (key: string, value: ConfigValue) => {
      setConfig((c) => ({ ...c, [key]: value }));
      const pending = timers.current;
      const prev = pending.get(key);
      if (prev) clearTimeout(prev);
      pending.set(
        key,
        setTimeout(() => {
          pending.delete(key);
          setError(null);
          api
            .setOverlayConfig(selected, { [key]: value })
            // El backend devuelve el valor ya validado (acotado al rango, ajustado al paso). Lo que se sigue
            // escribiendo mientras tanto (campos con envío pendiente) no se pisa con la respuesta vieja.
            .then((merged) => {
              if (!alive.current) return;
              setConfig((c) => {
                const next = { ...merged };
                for (const k of pending.keys()) if (k in c) next[k] = c[k];
                return next;
              });
            })
            .catch((e: unknown) => {
              setError(errorMessage(e));
              void api.getOverlayConfig(selected).then((c) => alive.current && setConfig(c)).catch(() => undefined);
            });
        }, SEND_DELAY_MS),
      );
    },
    [selected],
  );

  async function copyUrl(text: string | undefined = url) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setError(t("overlays.copyFailed"));
    }
  }

  return (
    <div className="flex min-h-0 flex-1 gap-4">
      <nav className="w-44 shrink-0 space-y-1 overflow-y-auto">
        {visible.map((d) => (
          <button
            key={d.id}
            onClick={() => setSelected(d.id)}
            className={`w-full rounded-md px-3 py-2 text-left text-sm ${selected === d.id ? "bg-zinc-700 font-semibold" : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200"}`}
          >
            {nameOf(d)}
          </button>
        ))}
        <div className="space-y-1 border-t border-zinc-800 pt-2">
          <Btn onClick={() => void resizeScreens(screens + 1)} disabled={defs.every((d) => d.screen === undefined || d.screen <= screens)}>
            {t("overlays.addScreen")}
          </Btn>
          <Btn
            onClick={() => {
              if (window.confirm(t("overlays.removeScreenConfirm", { n: screens }))) void resizeScreens(screens - 1);
            }}
            disabled={screens <= 1}
          >
            {t("overlays.removeScreen")}
          </Btn>
        </div>
        <div className="space-y-1 border-t border-zinc-800 pt-2">
          <p className="px-3 pb-1 text-xs font-semibold uppercase tracking-wide text-zinc-500">{t("customOverlays.myOverlays")}</p>
          {customs.map((o) => (
            <button
              key={o.id}
              onClick={() => setSelected(o.id)}
              className={`flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-sm ${selected === o.id ? "bg-zinc-700 font-semibold" : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200"}`}
            >
              <StatusDot status={o.status} />
              <span className="truncate">{o.name}</span>
            </button>
          ))}
          <Btn variant={selected === NEW_CUSTOM ? "primary" : "ghost"} onClick={() => setSelected(NEW_CUSTOM)}>
            + {t("customOverlays.new")}
          </Btn>
        </div>
      </nav>

      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
        {selected === NEW_CUSTOM && (
          <NewCustomOverlay
            onCreated={(o) => {
              setCustoms((l) => (l.some((x) => x.id === o.id) ? l : [...l, o]));
              setSelected(o.id);
            }}
          />
        )}
        {custom && (
          <CustomOverlayPanel
            key={custom.id}
            overlay={custom}
            serverError={info?.customError ?? null}
            config={config}
            onChange={change}
            onConfig={setConfig}
            onDeleted={() => {
              setCustoms((l) => l.filter((x) => x.id !== custom.id));
              setSelected("alerts");
            }}
          />
        )}
        {custom && <ErrorText error={error} />}
        {def && (
          <>
            <Card
              title={nameOf(def)}
              hint={`${t("overlays.urlHint")} ${isTestable(def) ? t("overlays.previewHintTest") : t("overlays.previewHintLive")}`}
              actions={
                <div className="flex gap-2">
                  <Btn onClick={() => void copyUrl()} disabled={!url}>{copied ? t("settings.copied") : t("settings.copy")}</Btn>
                  <Btn onClick={() => void copyUrl(url?.replace("//127.0.0.1:", "//localhost:"))} disabled={!url} title={t("overlays.copyLocalhostHint")}>
                    {t("overlays.copyLocalhost")}
                  </Btn>
                  <Btn onClick={() => void copyUrl(httpsUrl)} disabled={!httpsUrl} title={t("overlays.copyHttpsHint")}>
                    {t("overlays.copyHttps")}
                  </Btn>
                  {isTestable(def) && <Btn onClick={() => api.testOverlay(def.id).then(() => toast(t("overlays.testSent"))).catch((e: unknown) => setError(errorMessage(e)))}>▶ {t("overlays.test")}</Btn>}
                  <Btn
                    onClick={() => {
                      if (window.confirm(t("overlays.confirmReset"))) void api.resetOverlayConfig(def.id).then(setConfig).catch((e: unknown) => setError(errorMessage(e)));
                    }}
                  >
                    {t("overlays.reset")}
                  </Btn>
                  <Btn
                    title={t("overlays.themeExportHint")}
                    onClick={() =>
                      void (async () => {
                        setError(null);
                        try {
                          const path = await save({ defaultPath: `tema-${def.id}.json`, filters: [{ name: t("overlays.themeFiles"), extensions: ["json"] }] });
                          if (path) {
                            await api.exportOverlayTheme(def.id, path, nameOf(def));
                            toast(t("overlays.themeExported"));
                          }
                        } catch (e) {
                          setError(errorMessage(e));
                        }
                      })()
                    }
                  >
                    {t("overlays.themeExport")}
                  </Btn>
                  <Btn
                    title={t("overlays.themeImportHint")}
                    onClick={() =>
                      void (async () => {
                        setError(null);
                        try {
                          const path = await pickFile(t("overlays.themeFiles"), ["json"]);
                          if (!path) return;
                          const res = await api.importOverlayTheme(def.id, path);
                          if (alive.current) setConfig(res.config);
                          toast(res.skipped > 0 ? t("overlays.themeImportedSkipped", { n: res.skipped }) : t("overlays.themeImported"));
                        } catch (e) {
                          setError(errorMessage(e));
                        }
                      })()
                    }
                  >
                    {t("overlays.themeImport")}
                  </Btn>
                </div>
              }
            >
              {url ? <Preview url={url} /> : <p className="text-sm text-zinc-500">{t("overlays.noServer")}</p>}
            </Card>

            {def.id === "jar" && (
              <JarControls target={Number(config.target) || 0} onError={(e) => setError(errorMessage(e))} />
            )}

            <Card>
              <SchemaForm fields={def.fields} config={config} onChange={change} />
            </Card>
            {/* Las alertas no se pueden duplicar: sus reglas y sus archivos no llegan a un overlay personalizado. */}
            {def.screen === undefined && (
              <Card title={t("overlays.ejectTitle")} hint={t("overlays.ejectHint")}>
                <div className="flex flex-wrap gap-2">
                  <Btn title={t("overlays.ejectInFolderHint")} onClick={() => void eject(def.id, true)}>
                    {t("overlays.ejectInFolder")}
                  </Btn>
                  <Btn title={t("overlays.ejectAsIsHint")} onClick={() => void eject(def.id, false)}>
                    {t("overlays.ejectAsIs")}
                  </Btn>
                </div>
              </Card>
            )}
            <ErrorText error={error} />
          </>
        )}
      </div>
    </div>
  );
}

/** Acciones del jarrón: ver cuánto lleva, sumar a mano, llenarlo o vaciarlo. */
function JarControls({ target, onError }: { target: number; onError: (e: unknown) => void }) {
  const { t } = useTranslation();
  const [state, setState] = useState({ coins: 0, laps: 0 });

  // Se relee cuando el backend avisa de que el jarrón cambió (antes, cada segundo).
  useUiChanged(["jar"], () => void api.jarState().then(setState).catch(() => undefined));

  const run = (op: Promise<void>) => void op.catch(onError);

  return (
    <Card title={t("overlays.jarCoins")} hint={`${state.coins.toLocaleString()} / ${target.toLocaleString()} · ${t("overlays.jarLaps")}: ${state.laps}`}>
      <div className="flex flex-wrap gap-2">
        {[100, 1000, 10000].map((n) => (
          <Btn key={n} onClick={() => run(api.jarAdd(n))}>+{n.toLocaleString()}</Btn>
        ))}
        <Btn onClick={() => run(api.jarSet(target))} disabled={target <= 0}>{t("overlays.jarFill")}</Btn>
        <Btn
          onClick={() => {
            if (window.confirm(t("overlays.jarConfirmEmpty"))) run(api.jarReset());
          }}
        >
          {t("overlays.jarEmpty")}
        </Btn>
      </div>
    </Card>
  );
}
