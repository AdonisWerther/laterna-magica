import { useEffect } from "react";
import { Dices, ScanLine } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type {
  DefectPolarity,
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
        sfx.shadow_noise_amount > 0.001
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
            <div style={{ display: "flex", gap: 5 }}>
              <select
                className="glass-select"
                value={ll.style ?? "classic_warm"}
                onChange={(e) => updateRecipe((r) => { r.analog_defects.light_leaks.style = e.target.value as LightLeakStyle; }, true)}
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
                <option value="static">Statisch</option>
                <option value="door_seal_drift">Dichtungs-Drift</option>
                <option value="reel_pulse">Rollen-Puls</option>
                <option value="film_burn_flash">Film-Burn Flash</option>
                <option value="light_piping">Light Piping</option>
              </select>
            </div>
          </>
        )}
      </SubSection>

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
