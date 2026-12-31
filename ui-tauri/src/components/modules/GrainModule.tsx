import { Sparkles } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type { HalationPreset, StudioRecipe } from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "238, 196, 68";

interface GrainModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  recipe: StudioRecipe;
  halationPresets: HalationPreset[];
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  t: Translator;
}

export function GrainModule({
  expanded,
  onToggleExpand,
  recipe,
  halationPresets,
  onRecipeChange,
  onReset,
  t,
}: GrainModuleProps) {
  const hal = recipe.runtime.film_render.halation;
  const gr = recipe.runtime.film_render.grain;
  const diff = recipe.runtime.camera.diffusion_filter;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const grainGaugeLabel =
    gr.agx_particle_area_um2 >= 0.45 ? "8mm" : gr.agx_particle_area_um2 >= 0.25 ? "16mm / 35mm" : "35mm / Mittel";

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Sparkles size={15} strokeWidth={1.9} />}
      label={t("mod.grain_title", "Korn & Halation")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={hal.active || gr.active}
      onToggleActive={() =>
        updateRecipe((r) => {
          const on = !(r.runtime.film_render.halation.active || r.runtime.film_render.grain.active);
          r.runtime.film_render.halation.active = on;
          r.runtime.film_render.grain.active = on;
        }, true)
      }
      onReset={onReset}
    >
      {/* Core 1-row sliders matching sheet2 */}
      <SliderRow
        label={t("grain.halation_glow", "Halation Glow")}
        value={hal.halation_amount * 40}
        min={0}
        max={100}
        step={1}
        defaultValue={40}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_amount = v / 40; r.runtime.film_render.halation.active = v > 0; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_amount = v / 40; r.runtime.film_render.halation.active = v > 0; }, true)}
      />
      <SliderRow
        label={t("grain.threshold", "Schwellwert")}
        value={hal.protect_ev}
        min={0.5}
        max={3.5}
        step={0.1}
        defaultValue={2.2}
        format={(v) => `${v.toFixed(1)} EV`}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.protect_ev = v; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.protect_ev = v; }, true)}
      />
      <SliderRow
        label={t("grain.size", "Korngröße")}
        value={gr.agx_particle_area_um2}
        min={0.05}
        max={0.85}
        step={0.01}
        defaultValue={0.2}
        format={() => grainGaugeLabel}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_area_um2 = v; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_area_um2 = v; }, true)}
      />
      <SliderRow
        label={t("grain.roughness", "Rauigkeit")}
        value={gr.blur_dye_clouds_um * 20}
        min={0}
        max={100}
        step={1}
        defaultValue={32}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur_dye_clouds_um = v / 20; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur_dye_clouds_um = v / 20; }, true)}
      />

      <ToggleRow
        label={t("grain.halation_toggle", "Lichthof")}
        checked={hal.active}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.active = v; }, true)}
      />
      <ToggleRow
        label={t("grain.grain_toggle", "Korn")}
        checked={gr.active}
        small
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.active = v; }, true)}
      />

      <SubSection title={t("grain.advanced", "Diffusion & Farbkorn")}>
        <div className="chip-row">
          {halationPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className="mini-chip"
              onClick={() =>
                updateRecipe((r) => {
                  r.runtime.film_render.halation.active = p.active;
                  r.runtime.film_render.halation.halation_amount = p.halation_amount;
                  r.runtime.film_render.halation.scatter_amount = p.scatter_amount;
                  r.runtime.film_render.halation.protect_ev = p.protect_ev;
                  r.runtime.film_render.halation.boost_ev = p.boost_ev;
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        <SliderRow
          label={t("grain.color_sat", "Farbkorn-Anteil")}
          value={recipe.grain_style.color_saturation * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.grain_style.color_saturation = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.grain_style.color_saturation = v / 100; }, true)}
        />
        <ToggleRow
          label={t("grain.diffusion", "Black Pro-Mist")}
          checked={diff.active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.active = v; }, true)}
        />
        {diff.active && (
          <SliderRow
            label={t("grain.diff_strength", "Diffusion")}
            value={diff.strength * 100}
            min={0}
            max={100}
            step={1}
            defaultValue={50}
            format={(v) => `${Math.round(v)}%`}
            onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.strength = v / 100; })}
            onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.strength = v / 100; }, true)}
          />
        )}
      </SubSection>
    </ModuleAccordion>
  );
}
