import { useState } from "react";
import { Box, Download, Upload } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  LutColorSpace,
  LutFileFormat,
  LutPlacement,
  StudioRecipe,
  UiSnapshot,
  WorkflowMode,
  WorkingColorSpace,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow } from "../Controls";

const RGB = "238, 94, 162";

const LUT_SPACES: { value: LutColorSpace; label: string }[] = [
  { value: "v_log", label: "Panasonic V-Log" },
  { value: "s_log3", label: "Sony S-Log3" },
  { value: "c_log3", label: "Canon C-Log3" },
  { value: "n_log", label: "Nikon N-Log" },
  { value: "f_log2", label: "Fujifilm F-Log2" },
  { value: "apple_log", label: "Apple Log" },
  { value: "display_p3", label: "Display P3" },
  { value: "srgb", label: "sRGB / Rec.709" },
  { value: "adobe_rgb", label: "Adobe RGB (1998)" },
];

const LUT_FORMATS: { value: LutFileFormat; label: string }[] = [
  { value: "cube", label: ".cube" },
  { value: "vlt", label: ".vlt" },
  { value: "dl3", label: ".3dl" },
  { value: "csp", label: ".csp" },
  { value: "look", label: ".look" },
  { value: "clf", label: ".clf" },
];

interface LutModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onImportLut: () => void;
  onExportLut: (space: LutColorSpace, outputSpace: WorkingColorSpace, size: number, format: LutFileFormat) => void;
  onReset: () => void;
  t: Translator;
}

export function LutModule({
  expanded,
  onToggleExpand,
  snapshot,
  onRecipeChange,
  onImportLut,
  onExportLut,
  onReset,
  t,
}: LutModuleProps) {
  const recipe = snapshot.recipe;
  const [space, setSpace] = useState<LutColorSpace>(snapshot.s9ExportSpace || "v_log");
  const [outputSpace, setOutputSpace] = useState<WorkingColorSpace>("srgb");
  const [size, setSize] = useState<number>(snapshot.s9ExportSize || 33);
  const [format, setFormat] = useState<LutFileFormat>("cube");

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Box size={15} strokeWidth={1.9} />}
      label={t("mod.lut_title", "LUT")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={recipe.mode !== "spektrafilm" || Boolean(recipe.lut.lut_id)}
      onReset={onReset}
    >
      <SegmentedBar<WorkflowMode>
        rgb={RGB}
        value={recipe.mode}
        options={[
          { value: "spektrafilm", label: "Film" },
          { value: "spektrafilm_plus_lut", label: "+ LUT" },
          { value: "lut_plus_analog_optics", label: t("lut.mode_only", "Nur LUT") },
        ]}
        onChange={(m) => updateRecipe((r) => { r.mode = m; }, true)}
      />

      <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
        <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
          {t("lut.input_override", "Eingangsfarbraum (Override)")}{snapshot.detectedIcc ? ` · ICC: ${snapshot.detectedIcc}` : ""}
        </span>
        <select
          className="glass-select"
          value={recipe.input_color_space_override ?? ""}
          onChange={(e) =>
            updateRecipe((r) => {
              r.input_color_space_override =
                e.target.value === "" ? null : (e.target.value as WorkingColorSpace);
            }, true)
          }
        >
          <option value="">Auto (ICC / Standard)</option>
          <option value="adobe_rgb">Adobe RGB (1998)</option>
          <option value="display_p3">Display P3</option>
          <option value="srgb">sRGB</option>
        </select>
      </div>

      <div style={{ display: "flex", gap: 6 }}>
        <select
          className="glass-select"
          value={recipe.lut.lut_id ?? ""}
          onChange={(e) => {
            const entry = snapshot.luts.find((l) => l.id === e.target.value);
            updateRecipe((r) => {
              r.lut.lut_id = entry?.id ?? null;
              r.lut.lut_name = entry?.display_name ?? null;
              if (entry) {
                r.lut.input_space = entry.detected_space;
                if (r.mode === "spektrafilm") {
                  r.mode = "spektrafilm_plus_lut";
                }
              }
            }, true);
          }}
        >
          <option value="">{t("lut.none", "— Keine LUT —")}</option>
          {snapshot.luts.map((l) => (
            <option key={l.id} value={l.id}>
              {l.display_name}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="mini-chip"
          style={{ display: "flex", alignItems: "center", gap: 4, flexShrink: 0 }}
          onClick={onImportLut}
        >
          <Upload size={11.5} />
          <span>{t("lut.import", "Import")}</span>
        </button>
      </div>

      {recipe.lut.lut_id && (
        <>
          <select
            className="glass-select"
            value={recipe.lut.input_space}
            onChange={(e) => updateRecipe((r) => { r.lut.input_space = e.target.value as LutColorSpace; }, true)}
          >
            {LUT_SPACES.map((s) => (
              <option key={s.value} value={s.value}>{s.label}</option>
            ))}
          </select>
          <SliderRow
            label={t("lut.strength", "Stärke")}
            value={recipe.lut.strength * 100}
            min={0}
            max={100}
            step={1}
            defaultValue={100}
            format={(v) => `${Math.round(v)}%`}
            onChange={(v) => updateRecipe((r) => { r.lut.strength = v / 100; })}
            onCommit={(v) => updateRecipe((r) => { r.lut.strength = v / 100; }, true)}
          />
          <SegmentedBar<LutPlacement>
            rgb={RGB}
            value={recipe.lut.placement}
            options={[
              { value: "pre_film", label: t("lut.pre_film", "Vor Film") },
              { value: "post_film", label: t("lut.post_film", "Nach Film") },
            ]}
            onChange={(p) => updateRecipe((r) => { r.lut.placement = p; }, true)}
          />
        </>
      )}

      <div style={{ borderTop: "1px solid rgba(255,255,255,0.08)", paddingTop: 8, display: "flex", flexDirection: "column", gap: 6 }}>
        <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("export.s9_title", "LUT Export")}</span>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 5 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            <span style={{ fontSize: 9.5, color: "var(--text-muted)" }}>{t("lut.input_space", "Eingang")}</span>
            <select className="glass-select" value={space} onChange={(e) => setSpace(e.target.value as LutColorSpace)}>
              {LUT_SPACES.map((s) => (
                <option key={s.value} value={s.value}>{s.label}</option>
              ))}
            </select>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            <span style={{ fontSize: 9.5, color: "var(--text-muted)" }}>{t("lut.output_space", "Ausgang")}</span>
            <select className="glass-select" value={outputSpace} onChange={(e) => setOutputSpace(e.target.value as WorkingColorSpace)}>
              <option value="srgb">sRGB / Rec.709</option>
              <option value="display_p3">Display P3</option>
              <option value="adobe_rgb">Adobe RGB</option>
            </select>
          </div>
        </div>
        <div style={{ display: "flex", gap: 5 }}>
          <select className="glass-select" value={format} onChange={(e) => setFormat(e.target.value as LutFileFormat)}>
            {LUT_FORMATS.map((f) => (
              <option key={f.value} value={f.value}>{f.label}</option>
            ))}
          </select>
          <select className="glass-select" style={{ width: 82, flexShrink: 0 }} value={size} onChange={(e) => setSize(parseInt(e.target.value, 10))}>
            <option value={17}>17³</option>
            <option value={33}>33³</option>
            <option value={65}>65³</option>
          </select>
        </div>
        <button
          type="button"
          className="glass-export-btn"
          style={{ width: "100%", justifyContent: "center" }}
          onClick={() => onExportLut(space, outputSpace, size, format)}
        >
          <Download size={12.5} />
          <span>{t("lut.export_universal", "LUT exportieren")}</span>
        </button>
      </div>
    </ModuleAccordion>
  );
}
