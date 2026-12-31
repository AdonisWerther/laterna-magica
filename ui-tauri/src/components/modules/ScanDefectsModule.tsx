import { ScanLine } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  DefectPolarity,
  LightLeakMotionMode,
  LightLeakPreset,
  ScannerPreset,
  ScratchPreset,
  StudioRecipe,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "154, 168, 188";

interface ScanDefectsModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  recipe: StudioRecipe;
  scannerPresets: ScannerPreset[];
  lightLeakPresets: LightLeakPreset[];
  scratchPresets: ScratchPreset[];
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  t: Translator;
}

export function ScanDefectsModule({
  expanded,
  onToggleExpand,
  recipe,
  scannerPresets,
  lightLeakPresets,
  scratchPresets,
  onRecipeChange,
  onReset,
  t,
}: ScanDefectsModuleProps) {
  const ll = recipe.analog_defects.light_leaks;
  const sc = recipe.analog_defects.scratches;
  const sfx = recipe.scanner_fx;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<ScanLine size={15} strokeWidth={1.9} />}
      label={t("mod.scan_title", "Scan & Defekte")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={ll.active || sc.active || sfx.light_noise_amount > 0.001 || sfx.shadow_noise_amount > 0.001}
      onReset={onReset}
    >
      {/* Scanner Presets */}
      <div className="chip-row">
        {scannerPresets.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`mini-chip ${sfx.preset_id === p.id ? "is-active" : ""}`}
            onClick={() =>
              updateRecipe((r) => {
                r.scanner_fx.preset_id = p.id;
                r.scanner_fx.light_noise_amount = p.light_noise_amount;
                r.scanner_fx.shadow_noise_amount = p.shadow_noise_amount;
                r.scanner_fx.chroma_noise_ratio = p.chroma_noise_ratio;
                r.runtime.scanner.unsharp_mask = [...p.unsharp_mask] as [number, number];
                r.runtime.scanner.lens_blur = p.lens_blur;
              }, true)
            }
          >
            {p.label}
          </button>
        ))}
      </div>

      <SubSection title={t("defects.light_leaks", "Lichtlecks")} defaultOpen>
        <ToggleRow
          label={t("defects.leaks_on", "Lichtleck aktiv")}
          checked={ll.active}
          small
          onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.active = v; }, true)}
        />
        <div className="chip-row">
          {lightLeakPresets.slice(0, 6).map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${ll.active && ll.preset_id === p.id ? "is-active" : ""}`}
              onClick={() =>
                updateRecipe((r) => {
                  r.analog_defects.light_leaks.active = p.id !== "off";
                  r.analog_defects.light_leaks.preset_id = p.id;
                  r.analog_defects.light_leaks.edge = p.edge;
                  r.analog_defects.light_leaks.intensity = p.intensity;
                  r.analog_defects.light_leaks.position = p.position;
                  r.analog_defects.light_leaks.width = p.width;
                  r.analog_defects.light_leaks.warmth = p.warmth;
                  r.analog_defects.light_leaks.flare_spread = p.flare_spread;
                  r.analog_defects.light_leaks.organic_roughness = p.organic_roughness;
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        {ll.active && (
          <>
            <SliderRow
              label={t("defects.intensity", "Intensität")}
              value={ll.intensity * 100}
              min={0}
              max={150}
              step={1}
              defaultValue={55}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.intensity = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.intensity = v / 100; }, true)}
            />
            <select
              className="glass-select"
              value={ll.motion_mode}
              onChange={(e) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_mode = e.target.value as LightLeakMotionMode; }, true)}
            >
              <option value="static">Statisch</option>
              <option value="door_seal_drift">Dichtungs-Drift</option>
              <option value="reel_pulse">Rollen-Puls</option>
              <option value="film_burn_flash">Film-Burn Flash</option>
              <option value="light_piping">Light Piping</option>
            </select>
          </>
        )}
      </SubSection>

      <SubSection title={t("defects.scratches_dust", "Kratzer & Staub")}>
        <ToggleRow
          label={t("defects.scratches_on", "Staub & Kratzer aktiv")}
          checked={sc.active}
          small
          onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.active = v; }, true)}
        />
        <div className="chip-row">
          {scratchPresets.slice(0, 5).map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${sc.active && sc.preset_id === p.id ? "is-active" : ""}`}
              onClick={() =>
                updateRecipe((r) => {
                  r.analog_defects.scratches.active = p.id !== "off";
                  r.analog_defects.scratches.preset_id = p.id;
                  r.analog_defects.scratches.scratch_density = p.scratch_density;
                  r.analog_defects.scratches.scratch_intensity = p.scratch_intensity;
                  r.analog_defects.scratches.scratch_width = p.scratch_width;
                  r.analog_defects.scratches.dust_density = p.dust_density;
                  r.analog_defects.scratches.hair_fibers = p.hair_fibers;
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        {sc.active && (
          <>
            <SegmentedBar<DefectPolarity>
              rgb={RGB}
              value={sc.polarity}
              options={[
                { value: "auto", label: "Auto" },
                { value: "bright", label: "Hell" },
                { value: "dark", label: "Dunkel" },
                { value: "mixed", label: "Gem." },
              ]}
              onChange={(pol) => updateRecipe((r) => { r.analog_defects.scratches.polarity = pol; }, true)}
            />
            <SliderRow
              label={t("defects.dust", "Staub")}
              value={sc.dust_density * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={35}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.dust_density = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.dust_density = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.scratches", "Kratzer")}
              value={sc.scratch_density * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={30}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_density = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_density = v / 100; }, true)}
            />
          </>
        )}
      </SubSection>
    </ModuleAccordion>
  );
}
