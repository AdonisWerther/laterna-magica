import { useRef } from "react";
import { Aperture } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type { BokehPreset, CaPreset, StudioRecipe, UiSnapshot } from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "56, 182, 255";

interface OpticsModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  bokehPresets: BokehPreset[];
  caPresets: CaPreset[];
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  onLoadDepthMap: () => void;
  onClearDepthMap: () => void;
  t: Translator;
}

export function OpticsModule({
  expanded,
  onToggleExpand,
  snapshot,
  bokehPresets,
  caPresets,
  onRecipeChange,
  onReset,
  onLoadDepthMap,
  onClearDepthMap,
  t,
}: OpticsModuleProps) {
  const boxRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const recipe = snapshot.recipe;
  const vb = recipe.vintage_bokeh;
  const ca = recipe.chromatic_aberration;
  const active = vb.active || ca.active;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const setFocusFromEvent = (e: React.MouseEvent, commit: boolean) => {
    if (!boxRef.current) return;
    const rect = boxRef.current.getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const y = Math.min(1, Math.max(0, (e.clientY - rect.top) / Math.max(1, rect.height)));
    updateRecipe((r) => {
      r.vintage_bokeh.focus_x = x;
      r.vintage_bokeh.focus_y = y;
      r.vintage_bokeh.active = true;
    }, commit);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Aperture size={15} strokeWidth={1.9} />}
      label={t("mod.optics_title", "Optik & Bokeh")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={active}
      onToggleActive={() =>
        updateRecipe((r) => {
          const next = !(r.vintage_bokeh.active || r.chromatic_aberration.active);
          r.vintage_bokeh.active = next;
        }, true)
      }
      onReset={onReset}
    >
      {/* Live photo mini focus-zone preview (sheet2) */}
      <div
        ref={boxRef}
        className="focus-preview"
        onMouseDown={(e) => {
          draggingRef.current = true;
          setFocusFromEvent(e, false);
        }}
        onMouseMove={(e) => {
          if (draggingRef.current) setFocusFromEvent(e, false);
        }}
        onMouseUp={(e) => {
          if (draggingRef.current) {
            draggingRef.current = false;
            setFocusFromEvent(e, true);
          }
        }}
        onMouseLeave={() => {
          draggingRef.current = false;
        }}
      >
        {snapshot.filmThumbOrigGen > 0 && (
          <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="" draggable={false} />
        )}
        <svg style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }} viewBox="0 0 184 115">
          <line x1={vb.focus_x * 184} y1={0} x2={vb.focus_x * 184} y2={115} stroke="rgba(165,228,255,0.65)" strokeDasharray="3 3" strokeWidth="1" />
          <line x1={0} y1={vb.focus_y * 115} x2={184} y2={vb.focus_y * 115} stroke="rgba(165,228,255,0.65)" strokeDasharray="3 3" strokeWidth="1" />
          <circle
            cx={vb.focus_x * 184}
            cy={vb.focus_y * 115}
            r={Math.max(10, vb.focus_radius * 46)}
            fill="rgba(56,182,255,0.16)"
            stroke="rgba(120,214,255,0.95)"
            strokeWidth="2"
          />
          <circle cx={vb.focus_x * 184} cy={vb.focus_y * 115} r={Math.max(4, vb.focus_radius * 22)} fill="none" stroke="rgba(255,255,255,0.85)" strokeWidth="1.2" />
        </svg>
      </div>

      {/* Main 1-row sliders matching sheet2 */}
      <SliderRow
        label={t("optics.swirly_bokeh", "Swirly Bokeh")}
        value={vb.swirl_amount * 100}
        min={0}
        max={100}
        step={1}
        defaultValue={78}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.swirl_amount = v / 100; r.vintage_bokeh.active = true; })}
        onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.swirl_amount = v / 100; r.vintage_bokeh.active = true; }, true)}
      />
      <SliderRow
        label={t("optics.aperture", "Blende")}
        value={vb.blur_strength}
        min={0}
        max={0.04}
        step={0.001}
        defaultValue={0.016}
        format={(v) => `f/${(1.0 + (1 - Math.min(1, v / 0.04)) * 7).toFixed(1)}`}
        onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.blur_strength = v; r.vintage_bokeh.active = v > 0.0005; })}
        onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.blur_strength = v; r.vintage_bokeh.active = v > 0.0005; }, true)}
      />
      <SliderRow
        label={t("optics.spectral_ca", "Spektrale CA")}
        value={ca.lateral_strength * 100}
        min={0}
        max={100}
        step={1}
        defaultValue={35}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.chromatic_aberration.lateral_strength = v / 100; r.chromatic_aberration.active = v > 0.5; })}
        onCommit={(v) => updateRecipe((r) => { r.chromatic_aberration.lateral_strength = v / 100; r.chromatic_aberration.active = v > 0.5; }, true)}
      />
      <SliderRow
        label={t("optics.vignette", "Vignettierung")}
        value={vb.optical_vignette * 100}
        min={0}
        max={60}
        step={1}
        defaultValue={12}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.optical_vignette = v / 100; })}
        onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.optical_vignette = v / 100; }, true)}
      />
      <SliderRow
        label={t("optics.focus_zone", "Schärfenzone")}
        value={vb.focus_radius * 100}
        min={0}
        max={85}
        step={1}
        defaultValue={24}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_radius = v / 100; })}
        onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_radius = v / 100; }, true)}
      />

      <ToggleRow
        label={t("optics.helios_look", "Helios-Look")}
        checked={vb.active && vb.style === "helios_swirl"}
        onChange={(on) =>
          updateRecipe((r) => {
            r.vintage_bokeh.active = on;
            if (on) {
              r.vintage_bokeh.style = "helios_swirl";
              r.vintage_bokeh.swirl_amount = 0.85;
              r.vintage_bokeh.ring_strength = 0.18;
              r.vintage_bokeh.blur_strength = Math.max(0.016, r.vintage_bokeh.blur_strength);
            }
          }, true)
        }
      />

      <SubSection title={t("optics.presets_depth", "Presets & Tiefenkarte")}>
        <div className="chip-row">
          {bokehPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${vb.active && vb.style === p.style ? "is-active" : ""}`}
              onClick={() =>
                updateRecipe((r) => {
                  r.vintage_bokeh.active = p.id !== "off";
                  r.vintage_bokeh.style = p.style;
                  r.vintage_bokeh.blur_strength = p.blur_strength;
                  r.vintage_bokeh.swirl_amount = p.swirl_amount;
                  r.vintage_bokeh.ring_strength = p.ring_strength;
                  r.vintage_bokeh.highlight_boost = p.highlight_boost;
                  r.vintage_bokeh.anamorphic_squeeze = p.anamorphic_squeeze;
                  r.vintage_bokeh.optical_vignette = p.optical_vignette;
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        <div className="chip-row">
          {caPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${ca.preset_id === p.id && ca.active ? "is-active" : ""}`}
              onClick={() =>
                updateRecipe((r) => {
                  r.chromatic_aberration.preset_id = p.id;
                  r.chromatic_aberration.active = p.id !== "neutral";
                  r.chromatic_aberration.lateral_strength = p.lateral_strength;
                  r.chromatic_aberration.red_cyan = p.red_cyan;
                  r.chromatic_aberration.blue_yellow = p.blue_yellow;
                  r.chromatic_aberration.axial_strength = p.axial_strength;
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
          <button type="button" className="mini-chip" style={{ flex: 1 }} onClick={onLoadDepthMap}>
            {snapshot.depthMapName ? snapshot.depthMapName : t("optics.load_depth", "Tiefenkarte laden…")}
          </button>
          {snapshot.depthMapName && (
            <button type="button" className="mini-chip" onClick={onClearDepthMap}>
              ×
            </button>
          )}
        </div>
      </SubSection>

      <SubSection title={t("optics.precond", "Vor-Konditionierung & Linse")}>
        <SliderRow
          label={t("optics.softness", "Weichzeichnung")}
          value={recipe.preconditioning.softening_sigma}
          min={0}
          max={2}
          step={0.05}
          defaultValue={0}
          onChange={(v) => updateRecipe((r) => { r.preconditioning.softening_sigma = v; })}
          onCommit={(v) => updateRecipe((r) => { r.preconditioning.softening_sigma = v; }, true)}
        />
        <SliderRow
          label={t("optics.headroom", "Lichter-Kompr.")}
          value={recipe.preconditioning.highlight_headroom * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.preconditioning.highlight_headroom = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.preconditioning.highlight_headroom = v / 100; }, true)}
        />
        <SliderRow
          label={t("optics.lens_blur", "Linsen-Unschärfe")}
          value={recipe.runtime.camera.lens_blur_um}
          min={0}
          max={12}
          step={0.2}
          defaultValue={0}
          format={(v) => `${v.toFixed(1)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.lens_blur_um = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.lens_blur_um = v; }, true)}
        />
      </SubSection>
    </ModuleAccordion>
  );
}
