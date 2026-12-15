import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, errorMessage, pickFile } from "../../lib/api";
import type { ConfigValue, FieldDef, OverlayConfig } from "../../lib/types";
import { Btn, Checkbox, ErrorText, Field, inputCls, NumberInput, Select, TextInput } from "../ui";

/** Fuentes que casi todo Windows trae de serie (el segundo valor es la clave de i18n). */
const SYSTEM_FONTS: [string, string][] = [
  ["Segoe UI", "font.segoe"],
  ["Arial", "font.arial"],
  ["Verdana", "font.verdana"],
  ["Georgia", "font.georgia"],
  ["Impact", "font.impact"],
  ["Trebuchet MS", "font.trebuchet"],
  ["Comic Sans MS", "font.comic"],
  ["Courier New", "font.courier"],
];

function FontSelect({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  const { t } = useTranslation();
  const [custom, setCustom] = useState<string[]>([]);
  useEffect(() => {
    let alive = true;
    api.listFonts().then((f) => alive && setCustom(f.map((x) => x.family))).catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);
  const known = new Set([...SYSTEM_FONTS.map(([v]) => v), ...custom]);
  const options = [
    ...SYSTEM_FONTS.map(([v, key]) => ({ value: v, label: t(key) })),
    ...custom.map((v) => ({ value: v, label: `★ ${v}` })),
    // Una fuente ya elegida que se borró de la biblioteca: se muestra para poder cambiarla.
    ...(known.has(value) ? [] : [{ value, label: `${value} (${t("fonts.missing")})` }]),
  ];
  return (
    <Field label={label}>
      <Select value={value} onChange={onChange} options={options} />
    </Field>
  );
}

/** A partir de cuántos ajustes se muestra el buscador. */
const SEARCH_FROM = 12;

/** Dónde se guardan los archivos de los ajustes `file` de un overlay personalizado. */
export interface AssetTarget {
  overlayId: string;
  /** Base de las URL de sus archivos (`…/o/<token>/__assets/`), para la vista previa; `null` sin servidor. */
  baseUrl: string | null;
}

interface Props {
  fields: FieldDef[];
  config: OverlayConfig;
  onChange: (key: string, value: ConfigValue) => void;
  /** Las etiquetas ya vienen traducidas (overlays personalizados): se muestran tal cual. */
  literal?: boolean;
  /** Necesario si hay ajustes de tipo `file`. */
  assets?: AssetTarget;
}

/** Los campos que ocupan la fila entera (textos largos, listas, archivos). */
const isWide = (f: FieldDef) => f.kind === "list" || f.kind === "file" || (f.kind === "text" && f.multiline === true);

/** Formulario generado a partir del esquema que define el backend (única fuente de verdad). */
export function SchemaForm({ fields, config, onChange, literal = false, assets }: Props) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const groups: { id: "style" | "behavior"; title: string }[] = [
    { id: "style", title: t("overlays.groupStyle") },
    { id: "behavior", title: t("overlays.groupBehavior") },
  ];
  const label = (f: FieldDef) => (literal ? f.label : t(f.label));
  const needle = query.trim().toLocaleLowerCase();
  const shown = needle ? fields.filter((f) => label(f).toLocaleLowerCase().includes(needle) || f.key.toLowerCase().includes(needle)) : fields;
  const many = fields.length >= SEARCH_FROM;

  return (
    <div className="space-y-5">
      {many && (
        <div className="flex items-center gap-2">
          <TextInput value={query} onChange={setQuery} placeholder={t("overlays.searchSettings", { count: fields.length })} />
        </div>
      )}
      {needle && shown.length === 0 && <p className="text-sm text-zinc-500">{t("overlays.noSettingsMatch")}</p>}
      {groups.map((g) => {
        const list = shown.filter((f) => f.group === g.id);
        if (list.length === 0) return null;
        const grid = (
          <div className="grid grid-cols-2 gap-3 md:grid-cols-3">
            {list.map((f) => (
              <div key={f.key} className={isWide(f) ? "col-span-full" : undefined}>
                <FieldInput field={f} value={config[f.key]} literal={literal} assets={assets} onChange={(v) => onChange(f.key, v)} />
              </div>
            ))}
          </div>
        );
        // Con muchos ajustes, cada grupo se puede plegar (se abre solo al buscar).
        return many ? (
          <details key={`${g.id}|${needle ? "q" : ""}`} open className="group">
            <summary className="mb-2 cursor-pointer text-xs font-semibold uppercase tracking-wide text-zinc-500 select-none">
              {g.title} <span className="font-normal normal-case text-zinc-600">({list.length})</span>
            </summary>
            {grid}
          </details>
        ) : (
          <section key={g.id}>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-zinc-500">{g.title}</h3>
            {grid}
          </section>
        );
      })}
    </div>
  );
}

const linesOf = (raw: string) =>
  raw
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l !== "");

const sameList = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** Lista de textos: uno por línea. Conserva lo que se escribe (líneas vacías incluidas) mientras no cambie la lista. */
function ListInput({ label, value, maxItems, maxLen, onChange }: { label: string; value: string[]; maxItems?: number; maxLen?: number; onChange: (v: string[]) => void }) {
  const { t } = useTranslation();
  const [raw, setRaw] = useState(() => value.join("\n"));
  useEffect(() => {
    setRaw((r) => (sameList(linesOf(r), value) ? r : value.join("\n")));
  }, [value]);
  const items = linesOf(raw);
  const over = (maxItems !== undefined && items.length > maxItems) || (maxLen !== undefined && items.some((i) => [...i].length > maxLen));
  const limits = [maxItems !== undefined && t("overlays.listMaxItems", { count: maxItems }), maxLen !== undefined && t("overlays.listMaxLen", { count: maxLen })].filter(Boolean).join(" · ");
  return (
    <Field label={label} hint={`${t("overlays.listHint", { count: items.length })}${limits ? ` · ${limits}` : ""}`}>
      <textarea
        value={raw}
        rows={Math.min(12, Math.max(3, items.length + 1))}
        onChange={(e) => {
          setRaw(e.target.value);
          onChange(linesOf(e.target.value));
        }}
        className={`${inputCls} resize-y font-mono ${over ? "border-rose-500" : ""}`}
      />
    </Field>
  );
}

/** Archivo de un ajuste: se copia a los datos del overlay y el valor es su nombre interno. */
function FileInput({ field, label, value, assets, onChange }: { field: Extract<FieldDef, { kind: "file" }>; label: string; value: string; assets?: AssetTarget; onChange: (v: string) => void }) {
  const { t } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const url = value && assets?.baseUrl ? `${assets.baseUrl}${value}` : null;
  // Un `div`, no `Field` (que es un `label`): pulsar el texto no debe abrir el selector.
  return (
    <div className="block text-xs">
      <span className="mb-1 block text-zinc-400">{label}</span>
      <div className="flex flex-wrap items-center gap-2">
        {url && field.accept === "image" && <img src={url} alt="" className="h-10 w-10 rounded border border-zinc-700 bg-zinc-950 object-contain" />}
        <span className="text-xs text-zinc-400">{value ? t("overlays.fileChosen", { ext: value.split(".").pop()?.toUpperCase() ?? "" }) : t("overlays.fileNone")}</span>
        <Btn
          disabled={!assets}
          onClick={async () => {
            if (!assets) return;
            setError(null);
            try {
              const path = await pickFile(label, field.extensions);
              if (path) onChange(await api.addCustomOverlayAsset(assets.overlayId, field.key, path));
            } catch (e) {
              setError(errorMessage(e));
            }
          }}
        >
          {value ? t("overlays.fileChange") : t("overlays.fileChoose")}
        </Btn>
        {value && <Btn onClick={() => onChange("")}>{t("overlays.fileRemove")}</Btn>}
      </div>
      <span className="mt-1 block break-words text-zinc-500">{field.extensions.map((e) => `.${e}`).join(" ")}</span>
      <ErrorText error={error} />
    </div>
  );
}

function FieldInput({
  field,
  value,
  literal,
  assets,
  onChange,
}: {
  field: FieldDef;
  value: ConfigValue | undefined;
  literal: boolean;
  assets?: AssetTarget;
  onChange: (v: ConfigValue) => void;
}) {
  const { t: translate } = useTranslation();
  const t = (key: string) => (literal ? key : translate(key));
  const label = t(field.label);

  switch (field.kind) {
    case "color": {
      const v = typeof value === "string" ? value : field.default;
      return (
        <Field label={label}>
          <div className="flex items-center gap-2">
            <input
              type="color"
              value={v}
              onChange={(e) => onChange(e.target.value)}
              className="h-8 w-10 cursor-pointer rounded border border-zinc-700 bg-zinc-950 p-0.5"
            />
            <span className="font-mono text-xs text-zinc-400">{v}</span>
          </div>
        </Field>
      );
    }
    case "number":
      return (
        <Field label={label}>
          <NumberInput
            value={typeof value === "number" ? value : field.default}
            min={field.min}
            max={field.max}
            step={field.step}
            // Un campo vacío no cambia nada: el backend siempre exige un número válido.
            onChange={(n) => n !== null && onChange(n)}
          />
        </Field>
      );
    case "select":
      return (
        <Field label={label}>
          <Select
            value={typeof value === "string" ? value : field.default}
            onChange={onChange}
            options={field.options.map(([val, key]) => ({ value: val, label: t(key) }))}
          />
        </Field>
      );
    case "font":
      return <FontSelect label={label} value={typeof value === "string" ? value : field.default} onChange={onChange} />;
    case "bool":
      return (
        <div className="flex items-end pb-1.5">
          <Checkbox checked={typeof value === "boolean" ? value : field.default} onChange={onChange} label={label} />
        </div>
      );
    case "text": {
      const v = typeof value === "string" ? value : field.default;
      // El CSS personalizado de los overlays integrados es código: monoespaciada, sin corrector y con su ayuda.
      const code = !literal && field.key === "customCss";
      return field.multiline ? (
        <Field label={label} hint={code ? translate("overlays.customCssHint") : undefined}>
          <textarea
            value={v}
            maxLength={field.maxLen}
            rows={Math.min(code ? 20 : 12, Math.max(3, v.split("\n").length + 1))}
            spellCheck={!code}
            placeholder={code ? ".hb-card { border-radius: 0; }" : undefined}
            onChange={(e) => onChange(e.target.value)}
            className={`${inputCls} resize-y ${code ? "font-mono text-xs" : ""}`}
          />
        </Field>
      ) : (
        <Field label={label}>
          <TextInput value={v} maxLength={field.maxLen} onChange={onChange} />
        </Field>
      );
    }
    case "list":
      return <ListInput label={label} value={Array.isArray(value) ? value : field.default} maxItems={field.maxItems} maxLen={field.maxLen} onChange={onChange} />;
    case "file":
      return <FileInput field={field} label={label} value={typeof value === "string" ? value : ""} assets={assets} onChange={onChange} />;
  }
}
