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

const RGB = "166, 98, 246";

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
                r.scanner_fx = { ...p.scanner_fx };
                r.runtime.scanner.unsharp_mask = [...p.unsharp_mask] as [number, number];
                r.runtime.scanner.lens_blur = p.lens_blur;
                r.runtime.scanner.white_correction = p.white_correction;
                r.runtime.scanner.black_correction = p.black_correction;
                r.runtime.scanner.white_level = p.white_level;
                r.runtime.scanner.black_level = p.black_level;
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
                  r.analog_defects.light_leaks = { ...p.params };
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
                  r.analog_defects.scratches = { ...p.params };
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
