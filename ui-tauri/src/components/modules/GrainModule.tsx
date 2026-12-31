import { Dices, Sparkles } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type { HalationPreset, StudioRecipe } from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "238, 196, 68";

const DIFFUSION_FAMILIES = [
  { value: "black_pro_mist", label: "Black Pro-Mist" },
  { value: "pro_mist", label: "Pro-Mist" },
  { value: "glimmerglass", label: "Glimmerglass" },
  { value: "cinebloom", label: "CineBloom" },
];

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

  const halStrength = hal.halation_strength ?? [0.05, 0.015, 0.0];
  const halSigma = hal.halation_first_sigma_um ?? [65.0, 65.0, 65.0];
  const pScale = gr.agx_particle_scale ?? [1.6, 1.6, 3.2];
  const pScaleLayers = gr.agx_particle_scale_layers ?? [2.0, 1.0, 0.5];
  const unif = gr.uniformity ?? [0.97, 0.99, 0.97];
  const dMin = gr.density_min ?? [0.03, 0.03, 0.03];

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const grainFormatHint =
    gr.agx_particle_area_um2 >= 0.45
      ? "8mm / ISO 1600+"
      : gr.agx_particle_area_um2 >= 0.25
      ? "16mm / ISO 800"
      : gr.agx_particle_area_um2 >= 0.14
      ? "35mm / ISO 200–400"
      : "MF / ISO 50–100";

  const isPresetMatch = (p: HalationPreset) =>
    p.active === hal.active &&
    Math.abs(p.halation_amount - hal.halation_amount) < 0.05 &&
    Math.abs(p.protect_ev - hal.protect_ev) < 0.08 &&
    Math.abs(p.halation_spatial_scale - hal.halation_spatial_scale) < 0.05;

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Sparkles size={15} strokeWidth={1.9} />}
      label={t("mod.grain_title", "Korn & Halation")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={hal.active || gr.active || diff.active}
      onToggleActive={() =>
        updateRecipe((r) => {
          const on = !(r.runtime.film_render.halation.active || r.runtime.film_render.grain.active);
          r.runtime.film_render.halation.active = on;
          r.runtime.film_render.grain.active = on;
        }, true)
      }
      onReset={onReset}
    >
      {/* Core toggles & physical readouts */}
      <ToggleRow
        label={t("grain.halation_toggle", "Lichthof (Halation)")}
        checked={hal.active}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.active = v; }, true)}
      />
      <SliderRow
        label={t("grain.halation_glow", "Halation-Stärke")}
        value={hal.halation_amount}
        min={0}
        max={4.0}
        step={0.05}
        defaultValue={1.0}
        format={(v) => `${v.toFixed(2)}×`}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_amount = v; r.runtime.film_render.halation.active = v > 0.01; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_amount = v; r.runtime.film_render.halation.active = v > 0.01; }, true)}
      />
      <SliderRow
        label={t("grain.halation_radius", "Halation-Radius")}
        value={hal.halation_spatial_scale}
        min={0.2}
        max={6.0}
        step={0.05}
        defaultValue={1.0}
        format={(v) => `${v.toFixed(2)}×`}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_spatial_scale = v; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_spatial_scale = v; }, true)}
      />
      <SliderRow
        label={t("grain.threshold", "Lichter-Schwelle")}
        value={hal.protect_ev}
        min={0.5}
        max={5.0}
        step={0.05}
        defaultValue={2.2}
        format={(v) => `${v.toFixed(2)} EV`}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.protect_ev = v; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.protect_ev = v; }, true)}
      />

      <ToggleRow
        label={t("grain.grain_toggle", "Emulsions-Korn")}
        checked={gr.active}
        small
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.active = v; }, true)}
      />
      <SliderRow
        label={t("grain.size", "AgX-Korngröße")}
        value={gr.agx_particle_area_um2}
        min={0.04}
        max={1.5}
        step={0.01}
        defaultValue={0.2}
        format={(v) => `${v.toFixed(2)} µm²`}
        onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_area_um2 = v; r.runtime.film_render.grain.active = true; })}
        onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_area_um2 = v; r.runtime.film_render.grain.active = true; }, true)}
      />
      <div className="info-badge-row">
        <span className="info-badge">{grainFormatHint}</span>
        {gr.monochrome && <span className="info-badge">{t("grain.monochrome_badge", "Monochrom-Emulsion")}</span>}
      </div>

      {/* 1. Halation-Presets & Lichthof-Physik */}
      <SubSection title={t("grain.halation_physics", "Halation-Presets & Lichthof-Physik")}>
        <div className="chip-row">
          {halationPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${isPresetMatch(p) ? "is-active" : ""}`}
              title={t(`catalog.halation.${p.id}.desc`, p.description)}
              onClick={() =>
                updateRecipe((r) => {
                  const h = r.runtime.film_render.halation;
                  h.active = p.active;
                  h.halation_amount = p.halation_amount;
                  h.halation_spatial_scale = p.halation_spatial_scale;
                  h.scatter_amount = p.scatter_amount;
                  h.scatter_spatial_scale = p.scatter_spatial_scale;
                  h.halation_strength = [...p.halation_strength] as [number, number, number];
                  h.boost_ev = p.boost_ev;
                  h.protect_ev = p.protect_ev;
                }, true)
              }
            >
              {t(`catalog.halation.${p.id}.label`, p.label)}
            </button>
          ))}
        </div>

        <SliderRow
          label={t("grain.boost_ev", "Lichter-Boost")}
          value={hal.boost_ev}
          min={0}
          max={4.0}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.boost_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.boost_ev = v; }, true)}
        />
        <SliderRow
          label={t("grain.boost_range", "Boost-Übergang")}
          value={hal.boost_range}
          min={0.05}
          max={1.5}
          step={0.05}
          defaultValue={0.3}
          format={(v) => `${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.boost_range = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.boost_range = v; }, true)}
        />
        <SliderRow
          label={t("grain.scatter_amount", "Emulsions-Streuung")}
          value={hal.scatter_amount}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.scatter_amount = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.scatter_amount = v; }, true)}
        />
        <SliderRow
          label={t("grain.scatter_scale", "Streu-Radius")}
          value={hal.scatter_spatial_scale}
          min={0.2}
          max={3.0}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.scatter_spatial_scale = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.scatter_spatial_scale = v; }, true)}
        />

        <span className="rgb-group-label">{t("grain.hal_rgb", "Spektrale Rückreflexion (RGB)")}</span>
        <SliderRow
          label={t("grain.hal_r", "Halation Rot")}
          value={halStrength[0]}
          min={0}
          max={0.35}
          step={0.002}
          defaultValue={0.05}
          format={(v) => v.toFixed(3)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [v, halStrength[1], halStrength[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [v, halStrength[1], halStrength[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.hal_g", "Halation Grün")}
          value={halStrength[1]}
          min={0}
          max={0.18}
          step={0.002}
          defaultValue={0.015}
          format={(v) => v.toFixed(3)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [halStrength[0], v, halStrength[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [halStrength[0], v, halStrength[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.hal_b", "Halation Blau")}
          value={halStrength[2]}
          min={0}
          max={0.1}
          step={0.002}
          defaultValue={0.0}
          format={(v) => v.toFixed(3)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [halStrength[0], halStrength[1], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_strength = [halStrength[0], halStrength[1], v]; }, true)}
        />

        <span className="rgb-group-label">{t("grain.hal_sigma", "1. Bounce Sigma (µm) & Mehrfachreflexion")}</span>
        <SliderRow
          label={t("grain.sigma_r", "Sigma Rot")}
          value={halSigma[0]}
          min={10}
          max={200}
          step={1}
          defaultValue={65}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [v, halSigma[1], halSigma[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [v, halSigma[1], halSigma[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.sigma_g", "Sigma Grün")}
          value={halSigma[1]}
          min={10}
          max={200}
          step={1}
          defaultValue={65}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [halSigma[0], v, halSigma[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [halSigma[0], v, halSigma[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.sigma_b", "Sigma Blau")}
          value={halSigma[2]}
          min={10}
          max={200}
          step={1}
          defaultValue={65}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [halSigma[0], halSigma[1], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_first_sigma_um = [halSigma[0], halSigma[1], v]; }, true)}
        />
        <SliderRow
          label={t("grain.hal_bounces", "Reflexionen")}
          value={hal.halation_n_bounces}
          min={1}
          max={6}
          step={1}
          defaultValue={3}
          format={(v) => String(Math.round(v))}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_n_bounces = Math.round(v); })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_n_bounces = Math.round(v); }, true)}
        />
        <SliderRow
          label={t("grain.hal_decay", "Bounce-Abfall")}
          value={hal.halation_bounce_decay}
          min={0.1}
          max={0.95}
          step={0.01}
          defaultValue={0.5}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_bounce_decay = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_bounce_decay = v; }, true)}
        />
        <ToggleRow
          label={t("grain.hal_renorm", "Energie-Renormalisierung")}
          checked={hal.halation_renormalize}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.halation.halation_renormalize = v; }, true)}
        />
      </SubSection>

      {/* 2. Kamera-Diffusionsfilter (PSF) */}
      <SubSection title={t("grain.diffusion_section", "Kamera-Diffusionsfilter (PSF)")}>
        <ToggleRow
          label={t("grain.diffusion_active", "Diffusionsfilter aktiv")}
          checked={diff.active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.active = v; }, true)}
        />
        <select
          className="glass-select"
          value={diff.filter_family}
          onChange={(e) =>
            updateRecipe((r) => {
              r.runtime.camera.diffusion_filter.filter_family = e.target.value;
              r.runtime.camera.diffusion_filter.active = true;
            }, true)
          }
        >
          {DIFFUSION_FAMILIES.map((f) => (
            <option key={f.value} value={f.value}>{f.label}</option>
          ))}
        </select>
        <SliderRow
          label={t("grain.diff_strength", "Filter-Stärke")}
          value={diff.strength}
          min={0.05}
          max={2.0}
          step={0.05}
          defaultValue={0.5}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.strength = v; r.runtime.camera.diffusion_filter.active = true; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.strength = v; r.runtime.camera.diffusion_filter.active = true; }, true)}
        />
        <SliderRow
          label={t("grain.diff_scale", "Räuml. Skala")}
          value={diff.spatial_scale}
          min={0.3}
          max={2.5}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.spatial_scale = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.spatial_scale = v; }, true)}
        />
        <SliderRow
          label={t("grain.diff_warmth", "Halo-Wärme")}
          value={diff.halo_warmth}
          min={-1.0}
          max={1.5}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_warmth = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_warmth = v; }, true)}
        />
        <SubSection title={t("grain.psf_group", "3-Komponenten PSF (Core / Halo / Bloom)")}>
          <SliderRow label={t("grain.psf_core_int", "Core Intensität")} value={diff.core_intensity} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.core_intensity = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.core_intensity = v; }, true)} />
          <SliderRow label={t("grain.psf_core_size", "Core Größe")} value={diff.core_size} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.core_size = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.core_size = v; }, true)} />
          <SliderRow label={t("grain.psf_halo_int", "Halo Intensität")} value={diff.halo_intensity} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_intensity = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_intensity = v; }, true)} />
          <SliderRow label={t("grain.psf_halo_size", "Halo Größe")} value={diff.halo_size} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_size = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.halo_size = v; }, true)} />
          <SliderRow label={t("grain.psf_bloom_int", "Bloom Intensität")} value={diff.bloom_intensity} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.bloom_intensity = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.bloom_intensity = v; }, true)} />
          <SliderRow label={t("grain.psf_bloom_size", "Bloom Größe")} value={diff.bloom_size} min={0.1} max={3.0} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.bloom_size = v; })} onCommit={(v) => updateRecipe((r) => { r.runtime.camera.diffusion_filter.bloom_size = v; }, true)} />
        </SubSection>
      </SubSection>

      {/* 3. Emulsions-Korn, Schichten & Acutance */}
      <SubSection title={t("grain.advanced", "Korn-Verteilung, Schichten & Acutance")}>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <span style={{ fontSize: 10.5, color: "var(--text-muted)", flexShrink: 0 }}>Seed</span>
          <input
            type="number"
            className="search-input"
            style={{ paddingLeft: 8, width: 110 }}
            min={0}
            value={gr.seed}
            onChange={(e) => {
              const v = Math.max(0, parseInt(e.target.value || "0", 10) || 0);
              updateRecipe((r) => { r.runtime.film_render.grain.seed = v; }, true);
            }}
          />
          <button
            type="button"
            className="mini-chip"
            title={t("grain.random_seed", "Zufälliger Korn-Seed")}
            onClick={() => updateRecipe((r) => { r.runtime.film_render.grain.seed = Math.floor(Math.random() * 1_000_000) + 1; }, true)}
          >
            <Dices size={12} />
          </button>
        </div>

        <SliderRow
          label={t("grain.color_sat", "Farbkorn-Anteil")}
          value={recipe.grain_style.color_saturation * 100}
          min={0}
          max={150}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.grain_style.color_saturation = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.grain_style.color_saturation = v / 100; }, true)}
        />
        <ToggleRow
          label={t("grain.monochrome", "Monochrom-Kornfeld")}
          checked={gr.monochrome}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.monochrome = v; }, true)}
        />
        <SliderRow
          label={t("grain.blur", "Korn-Weichheit")}
          value={gr.blur}
          min={0}
          max={2.0}
          step={0.02}
          defaultValue={0.75}
          format={(v) => `${v.toFixed(2)} px`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur = v; }, true)}
        />
        <SliderRow
          label={t("grain.dye_clouds", "Farbstoffwolken")}
          value={gr.blur_dye_clouds_um}
          min={0}
          max={4.0}
          step={0.05}
          defaultValue={1.6}
          format={(v) => `${v.toFixed(2)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur_dye_clouds_um = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.blur_dye_clouds_um = v; }, true)}
        />
        <SliderRow
          label={t("grain.usm_strength", "Acutance-USM")}
          value={gr.mult_usm[1]}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={0.75}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.mult_usm = [r.runtime.film_render.grain.mult_usm[0], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.mult_usm = [r.runtime.film_render.grain.mult_usm[0], v]; }, true)}
        />
        <SliderRow
          label={t("grain.usm_radius", "USM-Radius")}
          value={gr.mult_usm[0]}
          min={0.2}
          max={2.0}
          step={0.02}
          defaultValue={0.65}
          format={(v) => `${v.toFixed(2)} px`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.mult_usm = [v, r.runtime.film_render.grain.mult_usm[1]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.mult_usm = [v, r.runtime.film_render.grain.mult_usm[1]]; }, true)}
        />

        <span className="rgb-group-label">{t("grain.sublayers_group", "Subschichten & Mikrostruktur")}</span>
        <ToggleRow
          label={t("grain.sublayers", "Subschichten aktiv")}
          checked={gr.sublayers_active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.sublayers_active = v; }, true)}
        />
        <SliderRow
          label={t("grain.n_sub_layers", "Anzahl Subschichten")}
          value={gr.n_sub_layers}
          min={1}
          max={3}
          step={1}
          defaultValue={1}
          format={(v) => String(Math.round(v))}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.n_sub_layers = Math.round(v); })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.n_sub_layers = Math.round(v); }, true)}
        />
        <SliderRow
          label={t("grain.micro_strength", "Mikrostruktur Stärke")}
          value={gr.micro_structure[0]}
          min={0}
          max={1.0}
          step={0.02}
          defaultValue={0.2}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.micro_structure = [v, r.runtime.film_render.grain.micro_structure[1]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.micro_structure = [v, r.runtime.film_render.grain.micro_structure[1]]; }, true)}
        />
        <SliderRow
          label={t("grain.micro_size", "Mikrostruktur Größe")}
          value={gr.micro_structure[1]}
          min={5}
          max={100}
          step={1}
          defaultValue={30}
          format={(v) => `${Math.round(v)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.micro_structure = [r.runtime.film_render.grain.micro_structure[0], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.micro_structure = [r.runtime.film_render.grain.micro_structure[0], v]; }, true)}
        />

        <span className="rgb-group-label">{t("grain.rgb_scale_group", "Partikel-Skalierung (R / G / B)")}</span>
        <SliderRow
          label={t("grain.scale_r", "Korn-Skala Rot")}
          value={pScale[0]}
          min={0.2}
          max={5.0}
          step={0.05}
          defaultValue={1.6}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [v, pScale[1], pScale[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [v, pScale[1], pScale[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.scale_g", "Korn-Skala Grün")}
          value={pScale[1]}
          min={0.2}
          max={5.0}
          step={0.05}
          defaultValue={1.6}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [pScale[0], v, pScale[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [pScale[0], v, pScale[2]]; }, true)}
        />
        <SliderRow
          label={t("grain.scale_b", "Korn-Skala Blau")}
          value={pScale[2]}
          min={0.2}
          max={6.0}
          step={0.05}
          defaultValue={3.2}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [pScale[0], pScale[1], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale = [pScale[0], pScale[1], v]; }, true)}
        />

        <span className="rgb-group-label">{t("grain.layers_group", "Schicht-Verteilung (Fast / Mid / Slow)")}</span>
        <SliderRow label={t("grain.layer_fast", "Fast-Schicht")} value={pScaleLayers[0]} min={0.5} max={4.0} step={0.05} defaultValue={2.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [v, pScaleLayers[1], pScaleLayers[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [v, pScaleLayers[1], pScaleLayers[2]]; }, true)} />
        <SliderRow label={t("grain.layer_mid", "Mid-Schicht")} value={pScaleLayers[1]} min={0.3} max={2.5} step={0.05} defaultValue={1.0} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [pScaleLayers[0], v, pScaleLayers[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [pScaleLayers[0], v, pScaleLayers[2]]; }, true)} />
        <SliderRow label={t("grain.layer_slow", "Slow-Schicht")} value={pScaleLayers[2]} min={0.1} max={1.5} step={0.05} defaultValue={0.5} format={(v) => `${v.toFixed(2)}×`} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [pScaleLayers[0], pScaleLayers[1], v]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.agx_particle_scale_layers = [pScaleLayers[0], pScaleLayers[1], v]; }, true)} />

        <span className="rgb-group-label">{t("grain.unif_dmin_group", "Gleichmäßigkeit & Grundschleier (Dmin)")}</span>
        <SliderRow label="Uniformity R" value={unif[0]} min={0.5} max={1.0} step={0.005} defaultValue={0.97} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [v, unif[1], unif[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [v, unif[1], unif[2]]; }, true)} />
        <SliderRow label="Uniformity G" value={unif[1]} min={0.5} max={1.0} step={0.005} defaultValue={0.99} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [unif[0], v, unif[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [unif[0], v, unif[2]]; }, true)} />
        <SliderRow label="Uniformity B" value={unif[2]} min={0.5} max={1.0} step={0.005} defaultValue={0.97} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [unif[0], unif[1], v]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.uniformity = [unif[0], unif[1], v]; }, true)} />
        <SliderRow label={t("grain.dmin_r", "Dmin Rot")} value={dMin[0]} min={0} max={0.15} step={0.002} defaultValue={0.03} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [v, dMin[1], dMin[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [v, dMin[1], dMin[2]]; }, true)} />
        <SliderRow label={t("grain.dmin_g", "Dmin Grün")} value={dMin[1]} min={0} max={0.15} step={0.002} defaultValue={0.03} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [dMin[0], v, dMin[2]]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [dMin[0], v, dMin[2]]; }, true)} />
        <SliderRow label={t("grain.dmin_b", "Dmin Blau")} value={dMin[2]} min={0} max={0.15} step={0.002} defaultValue={0.03} format={(v) => v.toFixed(3)} onChange={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [dMin[0], dMin[1], v]; })} onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.grain.density_min = [dMin[0], dMin[1], v]; }, true)} />
      </SubSection>
    </ModuleAccordion>
  );
}
