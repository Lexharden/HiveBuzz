import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { save } from "@tauri-apps/plugin-dialog";
import { api, errorMessage, onCustomOverlayProgress, pickFile, pickFolder } from "../../lib/api";
import { aiPrompt, type AiPromptKind } from "../../lib/aiPrompt";
import type { ConfigValue, CustomOverlay, CustomOverlayInspect, CustomOverlayProgress, OverlayConfig, OverlayDef, OverlayTemplate } from "../../lib/types";
import { Btn, Card, ErrorText, ProgressBar, toast } from "../ui";
import { Preview } from "./Preview";
import { SchemaForm } from "./SchemaForm";

/** Progreso de las copias largas (importar, exportar, plantillas) con un botón para cancelarlas. */
function JobProgress() {
  const { t } = useTranslation();
  const [p, setP] = useState<CustomOverlayProgress | null>(null);
  useEffect(() => {
    let alive = true;
    const off = onCustomOverlayProgress((x) => alive && setP(x.active ? x : null));
    return () => {
      alive = false;
      void off.then((f) => f());
    };
  }, []);
  if (!p) return null;
  const percent = p.total > 0 ? (p.done / p.total) * 100 : null;
  return (
    <div className="flex items-center gap-3 rounded-md bg-zinc-900 p-3">
      <div className="min-w-0 flex-1">
        <ProgressBar percent={percent} label={t("customOverlays.copying", { done: mb(p.done), total: mb(p.total) })} />
      </div>
      <Btn onClick={() => api.cancelCustomOverlayJobs()}>{t("customOverlays.cancel")}</Btn>
    </div>
  );
}

/** Base de las URL de los archivos de los ajustes (`…/o/<token>/__assets/`). */
const assetBase = (o: CustomOverlay) => {
  if (!o.url) return null;
  const at = o.url.indexOf(o.token);
  return at < 0 ? null : `${o.url.slice(0, at + o.token.length)}/__assets/`;
};

/** Extensiones que se pueden importar (espejo de `HTML_EXT` + `PACKAGE_EXT` del backend). */
const IMPORT_EXT = ["html", "htm", "hbo", "zip"];

const statusCls: Record<CustomOverlay["status"], string> = {
  ok: "bg-emerald-400",
  error: "bg-amber-400",
  missing: "bg-rose-500",
};

/** Punto de color con el estado del overlay (para la lista lateral). */
export function StatusDot({ status }: { status: CustomOverlay["status"] }) {
  const { t } = useTranslation();
  return <span title={t(`customOverlays.status.${status}`)} className={`inline-block h-2 w-2 shrink-0 rounded-full ${statusCls[status]}`} />;
}

const mb = (bytes: number) => (bytes / (1024 * 1024)).toFixed(bytes < 1024 * 1024 ? 2 : 1);

/** Qué recibe el overlay, en una línea («Eventos: regalo, follow · Canales: goals»). */
function useReceives() {
  const { t } = useTranslation();
  return (events: string[] | null, channels: string[]) => {
    const ev = events === null ? t("customOverlays.allEvents") : events.length === 0 ? t("customOverlays.noEvents") : events.map((e) => t(`customOverlays.event.${e}`, { defaultValue: e })).join(", ");
    const ch = channels.length > 0 ? ` · ${t("customOverlays.channels")}: ${channels.join(", ")}` : "";
    return `${t("customOverlays.events")}: ${ev}${ch}`;
  };
}

// ---- Nuevo overlay ----------------------------------------------------------------------------------------

/** Las tres formas de añadir un overlay: importar un archivo, partir de una plantilla o vincular una carpeta. */
export function NewCustomOverlay({ onCreated }: { onCreated: (o: CustomOverlay) => void }) {
  const { t } = useTranslation();
  const receives = useReceives();
  const [templates, setTemplates] = useState<OverlayTemplate[]>([]);
  const [pending, setPending] = useState<{ path: string; info: CustomOverlayInspect } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    api.listOverlayTemplates().then((l) => alive && setTemplates(l)).catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  async function attempt(fn: () => Promise<void>) {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const done = (o: CustomOverlay) => {
    setPending(null);
    toast(t("customOverlays.created", { name: o.name }));
    onCreated(o);
  };

  return (
    <div className="space-y-4">
      <Card title={t("customOverlays.newTitle")} hint={t("customOverlays.newHint")}>
        <p className="text-sm text-zinc-400">{t("customOverlays.safety")}</p>
      </Card>
      <JobProgress />

      <Card title={t("customOverlays.importTitle")} hint={t("customOverlays.importHint")}>
        {pending ? (
          <div className="space-y-2 text-sm">
            <p>
              <span className="font-semibold">{pending.info.name}</span>
              {pending.info.version && <span className="text-zinc-400"> v{pending.info.version}</span>}
              {pending.info.author && <span className="text-zinc-400"> · {pending.info.author}</span>}
            </p>
            {pending.info.description && <p className="text-zinc-400">{pending.info.description}</p>}
            <p className="text-xs text-zinc-500">
              {t("customOverlays.files", { count: pending.info.files, mb: mb(pending.info.bytes) })} · {t("customOverlays.settingsCount", { count: pending.info.settings })}
            </p>
            <p className="text-xs text-zinc-500">{receives(pending.info.events, pending.info.channels)}</p>
            <div className="flex gap-2 pt-1">
              <Btn variant="primary" onClick={() => attempt(async () => done(await api.importCustomOverlay(pending.path)))}>
                {t("customOverlays.import")}
              </Btn>
              <Btn onClick={() => setPending(null)}>{t("customOverlays.cancel")}</Btn>
            </div>
          </div>
        ) : (
          <Btn
            variant="primary"
            onClick={() =>
              attempt(async () => {
                const path = await pickFile(t("customOverlays.fileFilter"), IMPORT_EXT);
                if (path) setPending({ path, info: await api.inspectCustomOverlay(path) });
              })
            }
          >
            {t("customOverlays.chooseFile")}
          </Btn>
        )}
      </Card>

      <Card title={t("customOverlays.templatesTitle")} hint={t("customOverlays.templatesHint")}>
        {templates.length === 0 ? (
          <p className="text-sm text-zinc-500">{t("customOverlays.noTemplates")}</p>
        ) : (
          <ul className="space-y-2">
            {templates.map((tpl) => (
              <li key={tpl.id} className="flex items-start justify-between gap-3 rounded-md bg-zinc-900 p-3">
                <div className="min-w-0">
                  <p className="text-sm font-semibold">{tpl.name}</p>
                  {tpl.description && <p className="text-xs text-zinc-400">{tpl.description}</p>}
                </div>
                <div className="flex shrink-0 gap-2">
                  <Btn title={t("customOverlays.useAsIsHint")} onClick={() => attempt(async () => done(await api.createCustomOverlayFromTemplate(tpl.id, null)))}>
                    {t("customOverlays.useAsIs")}
                  </Btn>
                  <Btn
                    title={t("customOverlays.editInFolderHint")}
                    onClick={() =>
                      attempt(async () => {
                        const folder = await pickFolder(t("customOverlays.pickParent"));
                        if (folder) done(await api.createCustomOverlayFromTemplate(tpl.id, folder));
                      })
                    }
                  >
                    {t("customOverlays.editInFolder")}
                  </Btn>
                </div>
              </li>
            ))}
          </ul>
        )}
      </Card>

      <AiGuide />

      <Card title={t("customOverlays.linkTitle")} hint={t("customOverlays.linkHint")}>
        <Btn
          onClick={() =>
            attempt(async () => {
              const folder = await pickFolder(t("customOverlays.pickFolder"));
              if (folder) done(await api.linkCustomOverlay(folder));
            })
          }
        >
          {t("customOverlays.linkFolder")}
        </Btn>
      </Card>
      <ErrorText error={error} />
    </div>
  );
}

/** Guía corta para crear un overlay propio pidiéndoselo a una IA, con las instrucciones listas para copiar. */
function AiGuide() {
  const { t, i18n } = useTranslation();
  const [copied, setCopied] = useState<AiPromptKind | null>(null);
  const [error, setError] = useState<string | null>(null);
  const steps = ["step1", "step2", "step3", "step4"] as const;
  const tips = ["tip1", "tip2", "tip3", "tip4", "tip5"] as const;

  async function copy(kind: AiPromptKind) {
    setError(null);
    try {
      await navigator.clipboard.writeText(aiPrompt(i18n.language, kind));
      setCopied(kind);
      setTimeout(() => setCopied(null), 2000);
    } catch {
      setError(t("overlays.copyFailed"));
    }
  }

  return (
    <Card
      title={t("customOverlays.ai.title")}
      hint={t("customOverlays.ai.hint")}
    >
      <div className="mb-3 flex flex-wrap gap-2">
        <Btn variant="primary" title={t("customOverlays.ai.copyHint")} onClick={() => void copy("normal")}>
          {copied === "normal" ? t("customOverlays.ai.copied") : t("customOverlays.ai.copy")}
        </Btn>
        <Btn variant="primary" title={t("customOverlays.ai.copy3dHint")} onClick={() => void copy("3d")}>
          {copied === "3d" ? t("customOverlays.ai.copied") : t("customOverlays.ai.copy3d")}
        </Btn>
      </div>
      <ol className="ml-5 list-decimal space-y-1 text-sm text-zinc-300">
        {steps.map((k) => (
          <li key={k}>{t(`customOverlays.ai.${k}`)}</li>
        ))}
      </ol>
      <details className="mt-3 text-sm">
        <summary className="cursor-pointer text-amber-300">{t("customOverlays.ai.tipsTitle")}</summary>
        <ul className="mt-2 ml-5 list-disc space-y-1 text-zinc-400">
          {tips.map((k) => (
            <li key={k}>{t(`customOverlays.ai.${k}`)}</li>
          ))}
        </ul>
        <p className="mt-2 text-zinc-400">{t("customOverlays.ai.ideasTitle")}</p>
        <ul className="ml-5 list-disc space-y-1 text-zinc-500 italic">
          {(["idea1", "idea2", "idea3", "idea4"] as const).map((k) => (
            <li key={k}>{t(`customOverlays.ai.${k}`)}</li>
          ))}
        </ul>
      </details>
      <ErrorText error={error} />
    </Card>
  );
}

// ---- Un overlay ---------------------------------------------------------------------------------------------

interface PanelProps {
  overlay: CustomOverlay;
  /** Error del servidor de personalizados (si no arrancó). */
  serverError: string | null;
  config: OverlayConfig;
  onChange: (key: string, value: ConfigValue) => void;
  onConfig: (c: OverlayConfig) => void;
  onDeleted: () => void;
}

export function CustomOverlayPanel({ overlay: o, serverError, config, onChange, onConfig, onDeleted }: PanelProps) {
  const { t, i18n } = useTranslation();
  const receives = useReceives();
  const [schema, setSchema] = useState<OverlayDef | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const lang = i18n.language;
  // El esquema cambia si cambia el manifiesto (carpeta vinculada) o el idioma.
  const schemaKey = `${o.id}|${o.name}|${o.version ?? ""}|${o.settings}|${o.status}|${lang}`;

  useEffect(() => {
    let alive = true;
    api
      .customOverlaySchema(o.id, lang)
      .then((s) => alive && setSchema(s))
      .catch((e: unknown) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [schemaKey]);

  async function attempt(fn: () => Promise<void>) {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function copy(text: string | null, which: string) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopied(which);
      setTimeout(() => setCopied(null), 1500);
    } catch {
      setError(t("overlays.copyFailed"));
    }
  }

  const meta = [o.version && `v${o.version}`, o.author, t(`customOverlays.source.${o.source}`)].filter(Boolean).join(" · ");

  return (
    <>
      <Card
        title={o.name}
        hint={t("customOverlays.urlHint")}
        actions={
          <div className="flex flex-wrap gap-2">
            <Btn onClick={() => copy(o.url, "http")} disabled={!o.url}>{copied === "http" ? t("settings.copied") : t("settings.copy")}</Btn>
            <Btn onClick={() => copy(o.httpsUrl, "https")} disabled={!o.httpsUrl} title={t("overlays.copyHttpsHint")}>
              {copied === "https" ? t("settings.copied") : t("overlays.copyHttps")}
            </Btn>
            <Btn title={t("customOverlays.reloadHint")} onClick={() => attempt(async () => void (await api.reloadCustomOverlay(o.id)))}>
              ⟳ {t("customOverlays.reload")}
            </Btn>
            <Btn
              onClick={() => {
                if (window.confirm(t("overlays.confirmReset"))) return attempt(async () => onConfig(await api.resetOverlayConfig(o.id)));
              }}
            >
              {t("overlays.reset")}
            </Btn>
          </div>
        }
      >
        <div className="mb-3 space-y-1 text-sm">
          <p className="flex items-center gap-2">
            <StatusDot status={o.status} />
            <span className="text-zinc-300">{t(`customOverlays.status.${o.status}`)}</span>
            <span className="text-xs text-zinc-500">{meta}</span>
          </p>
          {o.description && <p className="text-zinc-400">{o.description}</p>}
          {o.path && <p className="truncate font-mono text-xs text-zinc-500" title={o.path}>{o.path}</p>}
          <p className="text-xs text-zinc-500">{receives(o.events, o.channels)}</p>
          {o.status === "error" && o.error && <p className="text-xs text-amber-300">{t("customOverlays.errorKeepsLast", { error: o.error })}</p>}
          {o.status === "missing" && <p className="text-xs text-rose-400">{t("customOverlays.missingHint")}</p>}
        </div>
        {o.url && o.status !== "missing" ? (
          <Preview key={`${o.token}|${o.url}`} url={o.url} />
        ) : (
          <p className="text-sm text-zinc-500">{o.url ? t("customOverlays.missingPreview") : t("customOverlays.noServer", { error: serverError ?? "" })}</p>
        )}
      </Card>

      {schema && schema.fields.length > 0 && (
        <Card>
          <SchemaForm fields={schema.fields} config={config} onChange={onChange} literal assets={{ overlayId: o.id, baseUrl: assetBase(o) }} />
        </Card>
      )}

      <Card title={t("customOverlays.manageTitle")}>
        <div className="flex flex-wrap gap-2">
          <Btn onClick={() => attempt(() => api.openCustomOverlayFolder(o.id))}>{t("customOverlays.openFolder")}</Btn>
          {o.source === "linked" && (
            <Btn
              title={t("customOverlays.relinkHint")}
              onClick={() =>
                attempt(async () => {
                  const folder = await pickFolder(t("customOverlays.pickFolder"));
                  if (folder) await api.relinkCustomOverlay(o.id, folder);
                })
              }
            >
              {t("customOverlays.relink")}
            </Btn>
          )}
          <Btn
            title={t("customOverlays.exportHint")}
            disabled={o.status === "missing"}
            onClick={() =>
              attempt(async () => {
                const safe = o.name.replace(/[\\/:*?"<>|]+/g, "").trim() || "overlay";
                const path = await save({ defaultPath: `${safe}.hbo`, filters: [{ name: t("customOverlays.packageFilter"), extensions: ["hbo"] }] });
                if (path) {
                  const res = await api.exportCustomOverlay(o.id, path);
                  toast(t("customOverlays.exported", { count: res.files }));
                }
              })
            }
          >
            {t("customOverlays.export")}
          </Btn>
          <Btn
            title={t("customOverlays.resetStateHint")}
            disabled={!o.hasState}
            onClick={() => {
              if (window.confirm(t("customOverlays.confirmResetState"))) return attempt(() => api.resetCustomOverlayState(o.id));
            }}
          >
            {t("customOverlays.resetState")}
          </Btn>
          <Btn
            title={t("customOverlays.regenerateHint")}
            onClick={() => {
              if (window.confirm(t("customOverlays.confirmRegenerate"))) return attempt(async () => void (await api.regenerateCustomOverlayUrl(o.id)));
            }}
          >
            {t("customOverlays.regenerate")}
          </Btn>
          <Btn
            variant="danger"
            onClick={() => {
              const key = o.source === "linked" ? "customOverlays.confirmDeleteLinked" : "customOverlays.confirmDelete";
              if (window.confirm(t(key, { name: o.name }))) {
                return attempt(async () => {
                  await api.deleteCustomOverlay(o.id);
                  toast(t("customOverlays.deleted"));
                  onDeleted();
                });
              }
            }}
          >
            {t("customOverlays.delete")}
          </Btn>
        </div>
        <div className="mt-3">
          <JobProgress />
        </div>
      </Card>
      <ErrorText error={error} />
    </>
  );
}
