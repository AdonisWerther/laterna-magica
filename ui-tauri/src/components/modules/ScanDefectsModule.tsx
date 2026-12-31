import { useEffect } from "react";
import { Dices, ScanLine } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type {
  DefectPolarity,
  LightLeakEdge,
  LightLeakMotionMode,
  LightLeakPreset,
  LightLeakStyle,
  ScannerPreset,
  ScratchPreset,
  StudioRecipe,
  TexturePreset,
  UiSnapshot,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "166, 98, 246";

const LEAK_EDGES: { value: LightLeakEdge; key: string; fb: string }[] = [
  { value: "right", key: "defects.edge.right", fb: "Rechts" },
  { value: "left", key: "defects.edge.left", fb: "Links" },
  { value: "top", key: "defects.edge.top", fb: "Oben" },
  { value: "bottom", key: "defects.edge.bottom", fb: "Unten" },
  { value: "corner_top_left", key: "defects.edge.corner_tl", fb: "Ecke OL" },
  { value: "corner_bottom_right", key: "defects.edge.corner_br", fb: "Ecke UR" },
  { value: "vertical_hinge_band", key: "defects.edge.hinge", fb: "Scharnier" },
  { value: "sprocket_edge", key: "defects.edge.sprocket", fb: "Perforation" },
];

interface ScanDefectsModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  scannerPresets: ScannerPreset[];
  lightLeakPresets: LightLeakPreset[];
  scratchPresets: ScratchPreset[];
  texturePresets: TexturePreset[];
  onRequestPresetThumbs: (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") => void;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  t: Translator;
}

function randomSeed(): number {
  return Math.floor(Math.random() * 1_000_000_000) + 1;
}

export function ScanDefectsModule({
  expanded,
  onToggleExpand,
  snapshot,
  scannerPresets,
  lightLeakPresets,
  scratchPresets,
  texturePresets,
  onRequestPresetThumbs,
  onRecipeChange,
  onReset,
  t,
}: ScanDefectsModuleProps) {
  const recipe = snapshot.recipe;
  const ll = recipe.analog_defects.light_leaks;
  const sc = recipe.analog_defects.scratches;
  const tx = recipe.analog_defects.textures;
  const sfx = recipe.scanner_fx;
  const scn = recipe.runtime.scanner;
  const glare = recipe.runtime.film_render.glare;

  useEffect(() => {
    if (expanded && snapshot.activeSessionId !== null) {
      onRequestPresetThumbs("scanner");
      onRequestPresetThumbs("leak");
      onRequestPresetThumbs("scratch");
      onRequestPresetThumbs("texture");
    }
  }, [expanded, snapshot.activeSessionId, onRequestPresetThumbs]);

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const syncGlare = (
    fn: (g: { active: boolean; percent: number; roughness: number; blur: number }) => void,
    commit: boolean
  ) => {
    updateRecipe((r) => {
      fn(r.runtime.film_render.glare);
      r.runtime.print_render.glare = { ...r.runtime.film_render.glare };
    }, commit);
  };

  const thumbFallback = snapshot.filmThumbOrigGen > 0 ? protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen) : "";

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<ScanLine size={15} strokeWidth={1.9} />}
      label={t("mod.scan_title", "Scan & Defekte")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={
        ll.active ||
        sc.active ||
        tx.active ||
        sfx.light_noise_amount > 0.001 ||
        sfx.shadow_noise_amount > 0.001 ||
        glare.active
      }
      onReset={onReset}
    >
      {/* Scrollable Scanner Live-Preview Grid */}
      <div className="film-grid thin-scroll" style={{ maxHeight: 120 }}>
        {scannerPresets.map((p) => {
          const g = snapshot.presetThumbGens.scanner?.[p.id];
          const isAct = sfx.preset_id === p.id;
          return (
            <button
              key={p.id}
              type="button"
              className={`film-tile ${isAct ? "is-active" : ""}`}
              title={t(`catalog.scanner.${p.id}.desc`, p.description)}
              onClick={() =>
                updateRecipe((r) => {
                  r.scanner_fx = { ...p.scanner_fx };
                  r.runtime.scanner.unsharp_mask = [...p.unsharp_mask] as [number, number];
                  r.runtime.scanner.lens_blur = p.lens_blur;
                  r.runtime.scanner.white_correction = p.white_correction;
                  r.runtime.scanner.black_correction = p.black_correction;
                  r.runtime.scanner.white_level = p.white_level;
                  r.runtime.scanner.black_level = p.black_level;
                  r.runtime.film_render.glare = {
                    active: p.glare_active,
                    percent: p.glare_percent,
                    roughness: p.glare_roughness,
                    blur: p.glare_blur,
                  };
                  r.runtime.print_render.glare = { ...r.runtime.film_render.glare };
                }, true)
              }
            >
              <div className="film-tile-thumb">
                {g !== undefined ? (
                  <img src={protocolUrl(`/thumb/preset/scanner/${p.id}`, g)} alt={p.label} loading="lazy" />
                ) : thumbFallback ? (
                  <img src={thumbFallback} alt="" style={{ opacity: 0.45 }} />
                ) : null}
              </div>
              <span className="film-tile-name">{t(`catalog.scanner.${p.id}.short`, p.label.replace(/\s*\(.+\)/, ""))}</span>
            </button>
          );
        })}
      </div>

      {/* Scanner-Optik, Rauschen, Glare & Kalibrierung */}
      <SubSection title={t("scanner.optics_section", "Scanner-Optik, Rauschen, Glare & Kalibrierung")}>
        <SliderRow
          label={t("scanner.blur", "Scanner-Unschärfe")}
          value={scn.lens_blur}
          min={0}
          max={3.0}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v.toFixed(2)} px`}
          onChange={(v) => updateRecipe((r) => { r.runtime.scanner.lens_blur = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.scanner.lens_blur = v; }, true)}
        />
        <SliderRow
          label={t("grain.usm_radius", "USM-Radius")}
          value={scn.unsharp_mask[0]}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={0.7}
          format={(v) => `${v.toFixed(2)} px`}
          onChange={(v) => updateRecipe((r) => { r.runtime.scanner.unsharp_mask = [v, r.runtime.scanner.unsharp_mask[1]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.scanner.unsharp_mask = [v, r.runtime.scanner.unsharp_mask[1]]; }, true)}
        />
        <SliderRow
          label={t("scanner.usm_strength", "USM-Stärke")}
          value={scn.unsharp_mask[1]}
          min={0}
          max={2.0}
          step={0.05}
          defaultValue={0.7}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.runtime.scanner.unsharp_mask = [r.runtime.scanner.unsharp_mask[0], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.scanner.unsharp_mask = [r.runtime.scanner.unsharp_mask[0], v]; }, true)}
        />

        <span className="rgb-group-label">{t("scanner.noise_group", "Scanner-Sensorrauschen (Photon / Read)")}</span>
        <SliderRow
          label={t("scanner.light_noise", "Licht-Rauschen")}
          value={sfx.light_noise_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.scanner_fx.light_noise_amount = v / 100; r.scanner_fx.preset_id = "custom"; })}
          onCommit={(v) => updateRecipe((r) => { r.scanner_fx.light_noise_amount = v / 100; r.scanner_fx.preset_id = "custom"; }, true)}
        />
        <SliderRow
          label={t("scanner.shadow_noise", "Schatten-Rauschen")}
          value={sfx.shadow_noise_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.scanner_fx.shadow_noise_amount = v / 100; r.scanner_fx.preset_id = "custom"; })}
          onCommit={(v) => updateRecipe((r) => { r.scanner_fx.shadow_noise_amount = v / 100; r.scanner_fx.preset_id = "custom"; }, true)}
        />
        <SliderRow
          label={t("scanner.chroma_noise", "Farbrausch-Anteil")}
          value={sfx.chroma_noise_ratio * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={30}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.scanner_fx.chroma_noise_ratio = v / 100; r.scanner_fx.preset_id = "custom"; })}
          onCommit={(v) => updateRecipe((r) => { r.scanner_fx.chroma_noise_ratio = v / 100; r.scanner_fx.preset_id = "custom"; }, true)}
        />

        <span className="rgb-group-label">{t("scanner.glare_group", "Betrachtungs-Glare (Film & Papier synchron)")}</span>
        <ToggleRow
          label={t("scanner.glare_active", "Glare aktiv")}
          checked={glare.active}
          small
          onChange={(v) => syncGlare((g) => { g.active = v; }, true)}
        />
        {glare.active && (
          <>
            <SliderRow
              label={t("scanner.glare_pct", "Glare-Prozent")}
              value={glare.percent}
              min={0}
              max={0.5}
              step={0.005}
              defaultValue={0.03}
              format={(v) => `${v.toFixed(3)}%`}
              onChange={(v) => syncGlare((g) => { g.percent = v; }, false)}
              onCommit={(v) => syncGlare((g) => { g.percent = v; }, true)}
            />
            <SliderRow
              label={t("scanner.glare_roughness", "Glare-Rauigkeit")}
              value={glare.roughness}
              min={0}
              max={2.0}
              step={0.05}
              defaultValue={0.7}
              format={(v) => v.toFixed(2)}
              onChange={(v) => syncGlare((g) => { g.roughness = v; }, false)}
              onCommit={(v) => syncGlare((g) => { g.roughness = v; }, true)}
            />
            <SliderRow
              label={t("scanner.glare_blur", "Glare-Blur")}
              value={glare.blur}
              min={0}
              max={5.0}
              step={0.1}
              defaultValue={0.5}
              format={(v) => `${v.toFixed(1)} px`}
              onChange={(v) => syncGlare((g) => { g.blur = v; }, false)}
              onCommit={(v) => syncGlare((g) => { g.blur = v; }, true)}
            />
          </>
        )}

        <span className="rgb-group-label">{t("scanner.wb_group", "Weiß- / Schwarzpunkt-Kalibrierung")}</span>
        <ToggleRow
          label={t("scanner.white_corr", "Weißpunkt-Korrektur")}
          checked={scn.white_correction}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.scanner.white_correction = v; }, true)}
        />
        {scn.white_correction && (
          <SliderRow
            label={t("scanner.white_level", "Weiß-Pegel")}
            value={scn.white_level}
            min={0.8}
            max={1.0}
            step={0.005}
            defaultValue={0.98}
            format={(v) => v.toFixed(3)}
            onChange={(v) => updateRecipe((r) => { r.runtime.scanner.white_level = v; })}
            onCommit={(v) => updateRecipe((r) => { r.runtime.scanner.white_level = v; }, true)}
          />
        )}
        <ToggleRow
          label={t("scanner.black_corr", "Schwarzpunkt-Korrektur")}
          checked={scn.black_correction}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.scanner.black_correction = v; }, true)}
        />
        {scn.black_correction && (
          <SliderRow
            label={t("scanner.black_level", "Schwarz-Pegel")}
            value={scn.black_level}
            min={0.0}
            max={0.15}
            step={0.002}
            defaultValue={0.01}
            format={(v) => v.toFixed(3)}
            onChange={(v) => updateRecipe((r) => { r.runtime.scanner.black_level = v; })}
            onCommit={(v) => updateRecipe((r) => { r.runtime.scanner.black_level = v; }, true)}
          />
        )}
      </SubSection>

      {/* Lichtlecks (vollständig) */}
      <SubSection title={t("defects.light_leaks", "Lichtlecks")} defaultOpen>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <div style={{ flex: 1 }}>
            <ToggleRow
              label={t("defects.leaks_on", "Lichtleck aktiv")}
              checked={ll.active}
              small
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.active = v; }, true)}
            />
          </div>
          <button
            type="button"
            className="mini-chip"
            title={t("defects.randomize", "Neu würfeln")}
            onClick={() => updateRecipe((r) => { r.analog_defects.light_leaks.seed = randomSeed(); r.analog_defects.light_leaks.active = true; }, true)}
          >
            <Dices size={12} />
          </button>
        </div>
        <ToggleRow
          label={t("defects.auto_seed", "Auto-Zufall pro Bild/Export")}
          checked={ll.auto_randomize_seed}
          small
          onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.auto_randomize_seed = v; }, true)}
        />
        <div className="film-grid thin-scroll" style={{ maxHeight: 146 }}>
          {lightLeakPresets.map((p) => {
            const g = snapshot.presetThumbGens.leak?.[p.id];
            const isAct = p.id === "off" ? !ll.active : ll.active && ll.preset_id === p.id;
            return (
              <button
                key={p.id}
                type="button"
                className={`film-tile ${isAct ? "is-active" : ""}`}
                title={t(`catalog.leak.${p.id}.desc`, p.description)}
                onClick={() =>
                  updateRecipe((r) => {
                    r.analog_defects.light_leaks = {
                      ...p.params,
                      drift_offset: [...p.params.drift_offset] as [number, number],
                      seed: p.params.active ? randomSeed() : p.params.seed,
                    };
                  }, true)
                }
              >
                <div className="film-tile-thumb">
                  {g !== undefined ? (
                    <img src={protocolUrl(`/thumb/preset/leak/${p.id}`, g)} alt={p.label} loading="lazy" />
                  ) : thumbFallback ? (
                    <img src={thumbFallback} alt="" style={{ opacity: 0.45 }} />
                  ) : null}
                </div>
                <span className="film-tile-name">{t(`catalog.leak.${p.id}.label`, p.label)}</span>
              </button>
            );
          })}
        </div>
        {ll.active && (
          <>
            <div style={{ display: "flex", gap: 5 }}>
              <select
                className="glass-select"
                value={ll.style ?? "classic_warm"}
                onChange={(e) => updateRecipe((r) => { r.analog_defects.light_leaks.style = e.target.value as LightLeakStyle; r.analog_defects.light_leaks.preset_id = "custom"; }, true)}
              >
                <option value="classic_warm">Classic Warm</option>
                <option value="white_overexposure">White Burn</option>
                <option value="sprocket_holes">Sprocket Holes</option>
                <option value="prism_spectrum">Prism Spectrum</option>
                <option value="soft_haze">Soft Haze</option>
              </select>
              <select
                className="glass-select"
                value={ll.motion_mode}
                onChange={(e) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_mode = e.target.value as LightLeakMotionMode; }, true)}
              >
                <option value="static">{t("defects.motion.static", "Statisch")}</option>
                <option value="door_seal_drift">{t("defects.motion.drift", "Dichtungs-Drift")}</option>
                <option value="reel_pulse">{t("defects.motion.pulse", "Rollen-Puls")}</option>
                <option value="film_burn_flash">{t("defects.motion.burn", "Film-Burn Flash")}</option>
                <option value="light_piping">{t("defects.motion.piping", "Light Piping")}</option>
              </select>
            </div>
            <div className="chip-row">
              {LEAK_EDGES.map((ed) => (
                <button
                  key={ed.value}
                  type="button"
                  className={`mini-chip ${ll.edge === ed.value ? "is-active" : ""}`}
                  onClick={() => updateRecipe((r) => { r.analog_defects.light_leaks.edge = ed.value; r.analog_defects.light_leaks.preset_id = "custom"; }, true)}
                >
                  {t(ed.key, ed.fb)}
                </button>
              ))}
            </div>
            <SliderRow
              label={t("defects.intensity", "Intensität")}
              value={ll.intensity * 100}
              min={0}
              max={200}
              step={1}
              defaultValue={55}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.intensity = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.intensity = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.position", "Position")}
              value={ll.position * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={50}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.position = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.position = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.width", "Breite")}
              value={ll.width * 100}
              min={5}
              max={85}
              step={1}
              defaultValue={30}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.width = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.width = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.warmth", "Farbwärme")}
              value={ll.warmth * 100}
              min={-100}
              max={100}
              step={1}
              defaultValue={50}
              format={(v) => `${v >= 0 ? "+" : ""}${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.warmth = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.warmth = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.flare", "Streuung (Flare)")}
              value={ll.flare_spread * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={45}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.flare_spread = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.flare_spread = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.organic", "Organik / Rauigkeit")}
              value={ll.organic_roughness * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={50}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.organic_roughness = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.organic_roughness = v / 100; }, true)}
            />
            {ll.motion_mode !== "static" && (
              <>
                <span className="rgb-group-label">{t("defects.motion_group", "Dynamische Video-Bewegung")}</span>
                <SliderRow
                  label={t("defects.motion_speed", "Geschwindigkeit")}
                  value={ll.motion_speed}
                  min={0.1}
                  max={4.0}
                  step={0.05}
                  defaultValue={1.0}
                  format={(v) => `${v.toFixed(2)}×`}
                  onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_speed = v; })}
                  onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_speed = v; }, true)}
                />
                <SliderRow
                  label={t("defects.motion_amount", "Bewegungs-Stärke")}
                  value={ll.motion_amount * 100}
                  min={0}
                  max={100}
                  step={1}
                  defaultValue={70}
                  format={(v) => `${Math.round(v)}%`}
                  onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_amount = v / 100; })}
                  onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_amount = v / 100; }, true)}
                />
                <SliderRow
                  label={t("defects.motion_phase", "Start-Phase")}
                  value={ll.motion_phase_sec}
                  min={0}
                  max={10.0}
                  step={0.1}
                  defaultValue={0}
                  format={(v) => `${v.toFixed(1)} s`}
                  onChange={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_phase_sec = v; })}
                  onCommit={(v) => updateRecipe((r) => { r.analog_defects.light_leaks.motion_phase_sec = v; }, true)}
                />
              </>
            )}
          </>
        )}
      </SubSection>

      {/* Kratzer & Staub (vollständig) */}
      <SubSection title={t("defects.scratches_dust", "Kratzer & Staub")}>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <div style={{ flex: 1 }}>
            <ToggleRow
              label={t("defects.scratches_on", "Staub & Kratzer aktiv")}
              checked={sc.active}
              small
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.active = v; }, true)}
            />
          </div>
          <button
            type="button"
            className="mini-chip"
            title={t("defects.randomize", "Neu würfeln")}
            onClick={() => updateRecipe((r) => { r.analog_defects.scratches.seed = randomSeed(); r.analog_defects.scratches.active = true; }, true)}
          >
            <Dices size={12} />
          </button>
        </div>
        <ToggleRow
          label={t("defects.auto_seed", "Auto-Zufall pro Bild/Export")}
          checked={sc.auto_randomize_seed}
          small
          onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.auto_randomize_seed = v; }, true)}
        />
        <div className="film-grid thin-scroll" style={{ maxHeight: 132 }}>
          {scratchPresets.map((p) => {
            const g = snapshot.presetThumbGens.scratch?.[p.id];
            const isAct = p.id === "off" ? !sc.active : sc.active && sc.preset_id === p.id;
            return (
              <button
                key={p.id}
                type="button"
                className={`film-tile ${isAct ? "is-active" : ""}`}
                title={t(`catalog.scratch.${p.id}.desc`, p.description)}
                onClick={() =>
                  updateRecipe((r) => {
                    r.analog_defects.scratches = {
                      ...p.params,
                      seed: p.params.active ? randomSeed() : p.params.seed,
                    };
                  }, true)
                }
              >
                <div className="film-tile-thumb">
                  {g !== undefined ? (
                    <img src={protocolUrl(`/thumb/preset/scratch/${p.id}`, g)} alt={p.label} loading="lazy" />
                  ) : thumbFallback ? (
                    <img src={thumbFallback} alt="" style={{ opacity: 0.45 }} />
                  ) : null}
                </div>
                <span className="film-tile-name">{t(`catalog.scratch.${p.id}.label`, p.label)}</span>
              </button>
            );
          })}
        </div>
        {sc.active && (
          <>
            <SegmentedBar<DefectPolarity>
              rgb={RGB}
              value={sc.polarity}
              options={[
                { value: "auto", label: t("defects.pol.auto", "Auto") },
                { value: "bright", label: t("defects.pol.bright", "Hell") },
                { value: "dark", label: t("defects.pol.dark", "Dunkel") },
                { value: "mixed", label: t("defects.pol.mixed", "Gem.") },
              ]}
              onChange={(pol) => updateRecipe((r) => { r.analog_defects.scratches.polarity = pol; }, true)}
            />
            <SliderRow
              label={t("defects.dust", "Staub-Dichte")}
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
              label={t("defects.scratches", "Kratzer-Dichte")}
              value={sc.scratch_density * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={30}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_density = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_density = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.scratch_intensity", "Kratzer-Intensität")}
              value={sc.scratch_intensity * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={55}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_intensity = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_intensity = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.scratch_width", "Kratzer-Breite")}
              value={sc.scratch_width}
              min={0.25}
              max={2.5}
              step={0.05}
              defaultValue={1.0}
              format={(v) => `${v.toFixed(2)}×`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_width = v; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.scratch_width = v; }, true)}
            />
            <SliderRow
              label={t("defects.emulsion_scratches", "Farb-Emulsionskr.")}
              value={sc.emulsion_color_scratches * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={25}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.emulsion_color_scratches = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.emulsion_color_scratches = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.hairs", "Haare & Fussel")}
              value={sc.hair_fibers * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={20}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.scratches.hair_fibers = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.scratches.hair_fibers = v / 100; }, true)}
            />
          </>
        )}
      </SubSection>

      {/* Texturen & Alterung */}
      <SubSection title={t("defects.textures", "Texturen & Alterung")}>
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <div style={{ flex: 1 }}>
            <ToggleRow
              label={t("defects.textures_on", "Texturen aktiv")}
              checked={tx.active}
              small
              onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.active = v; }, true)}
            />
          </div>
          <button
            type="button"
            className="mini-chip"
            title={t("defects.randomize", "Neu würfeln")}
            onClick={() => updateRecipe((r) => { r.analog_defects.textures.seed = randomSeed(); r.analog_defects.textures.active = true; }, true)}
          >
            <Dices size={12} />
          </button>
        </div>
        <ToggleRow
          label={t("defects.auto_seed", "Auto-Zufall pro Bild/Export")}
          checked={tx.auto_randomize_seed}
          small
          onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.auto_randomize_seed = v; }, true)}
        />
        <div className="film-grid thin-scroll" style={{ maxHeight: 146 }}>
          {texturePresets.map((p) => {
            const g = snapshot.presetThumbGens.texture?.[p.id];
            const isAct = p.id === "off" ? !tx.active : tx.active && tx.preset_id === p.id;
            return (
              <button
                key={p.id}
                type="button"
                className={`film-tile ${isAct ? "is-active" : ""}`}
                title={t(`catalog.texture.${p.id}.desc`, p.description)}
                onClick={() =>
                  updateRecipe((r) => {
                    r.analog_defects.textures = {
                      ...p.params,
                      seed: p.params.active ? randomSeed() : p.params.seed,
                    };
                  }, true)
                }
              >
                <div className="film-tile-thumb">
                  {g !== undefined ? (
                    <img src={protocolUrl(`/thumb/preset/texture/${p.id}`, g)} alt={p.label} loading="lazy" />
                  ) : thumbFallback ? (
                    <img src={thumbFallback} alt="" style={{ opacity: 0.45 }} />
                  ) : null}
                </div>
                <span className="film-tile-name">{t(`catalog.texture.${p.id}.label`, p.label)}</span>
              </button>
            );
          })}
        </div>
        {tx.active && (
          <>
            <SliderRow
              label={t("defects.water_stains", "Wasserflecken")}
              value={tx.water_stains * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={0}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.water_stains = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.textures.water_stains = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.chemical_stains", "Chemie-Schlieren")}
              value={tx.chemical_stains * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={0}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.chemical_stains = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.textures.chemical_stains = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.paper_creases", "Knicke")}
              value={tx.paper_creases * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={0}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.paper_creases = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.textures.paper_creases = v / 100; }, true)}
            />
            <SliderRow
              label={t("defects.paper_grain", "Papierfaser")}
              value={tx.paper_grain * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={0}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_defects.textures.paper_grain = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_defects.textures.paper_grain = v / 100; }, true)}
            />
          </>
        )}
      </SubSection>
    </ModuleAccordion>
  );
}
