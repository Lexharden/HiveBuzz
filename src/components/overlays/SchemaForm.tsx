import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api } from "../../lib/api";
import type { FieldDef, OverlayConfig } from "../../lib/types";
import { Checkbox, Field, NumberInput, Select, TextInput } from "../ui";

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

interface Props {
  fields: FieldDef[];
  config: OverlayConfig;
  onChange: (key: string, value: string | number | boolean) => void;
  /** Las etiquetas ya vienen traducidas (overlays personalizados): se muestran tal cual. */
  literal?: boolean;
}

/** Formulario generado a partir del esquema que define el backend (única fuente de verdad). */
export function SchemaForm({ fields, config, onChange, literal = false }: Props) {
  const { t } = useTranslation();
  const groups: { id: "style" | "behavior"; title: string }[] = [
    { id: "style", title: t("overlays.groupStyle") },
    { id: "behavior", title: t("overlays.groupBehavior") },
  ];

  return (
    <div className="space-y-5">
      {groups.map((g) => {
        const list = fields.filter((f) => f.group === g.id);
        if (list.length === 0) return null;
        return (
          <section key={g.id}>
            <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-zinc-500">{g.title}</h3>
            <div className="grid grid-cols-2 gap-3 md:grid-cols-3">
              {list.map((f) => (
                <FieldInput key={f.key} field={f} value={config[f.key]} literal={literal} onChange={(v) => onChange(f.key, v)} />
              ))}
            </div>
          </section>
        );
      })}
    </div>
  );
}

function FieldInput({
  field,
  value,
  literal,
  onChange,
}: {
  field: FieldDef;
  value: string | number | boolean | undefined;
  literal: boolean;
  onChange: (v: string | number | boolean) => void;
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
    case "text":
      return (
        <Field label={label}>
          <TextInput value={typeof value === "string" ? value : field.default} maxLength={field.maxLen} onChange={onChange} />
        </Field>
      );
  }
}
