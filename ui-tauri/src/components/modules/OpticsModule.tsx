import { useRef } from "react";
import { Aperture, Loader2, Sparkles } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type { BokehPreset, CaPreset, DepthSource, StudioRecipe, UiSnapshot } from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "245, 140, 56";

interface OpticsModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  bokehPresets: BokehPreset[];
  caPresets: CaPreset[];
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  onLoadDepthMap: () => void;
  onEstimateAutoDepth: () => void;
  onClearDepthMap: () => void;
  showDepthOverlay: boolean;
  onToggleDepthOverlay: (v: boolean) => void;
  onFocusPick: (x: number, y: number) => void;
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
  onEstimateAutoDepth,
  onClearDepthMap,
  showDepthOverlay,
  onToggleDepthOverlay,
  onFocusPick,
  t,
}: OpticsModuleProps) {
  const boxRef = useRef<HTMLDivElement>(null);
  const draggingRef = useRef(false);
  const recipe = snapshot.recipe;
  const vb = recipe.vintage_bokeh;
  const ca = recipe.chromatic_aberration;
  const co = recipe.creative_optics;
  const cam = recipe.runtime.camera;
  const active = vb.active || ca.active || co.active;
  const hasDepthData = Boolean(snapshot.depthMapName) || snapshot.depthPreviewGen > 0;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const syncCreativeActive = (r: StudioRecipe) => {
    const c = r.creative_optics;
    c.active =
      Math.abs(c.vignette_amount) > 0.005 ||
      c.soft_focus_amount > 0.005 ||
      c.blur_vignette_amount > 0.005;
  };

  const editCa = (fn: (c: StudioRecipe["chromatic_aberration"]) => void, commit: boolean) => {
    updateRecipe((r) => {
      fn(r.chromatic_aberration);
      r.chromatic_aberration.preset_id = "custom";
      if (
        r.chromatic_aberration.lateral_strength > 0.001 ||
        r.chromatic_aberration.axial_strength > 0.001
      ) {
        r.chromatic_aberration.active = true;
      }
    }, commit);
  };

  const setFocusFromEvent = (e: React.MouseEvent, commit: boolean) => {
    if (!boxRef.current) return;
    const rect = boxRef.current.getBoundingClientRect();
    const x = Math.min(1, Math.max(0, (e.clientX - rect.left) / Math.max(1, rect.width)));
    const y = Math.min(1, Math.max(0, (e.clientY - rect.top) / Math.max(1, rect.height)));
    if (commit) {
      onFocusPick(x, y);
    } else {
      updateRecipe((r) => {
        r.vintage_bokeh.focus_x = x;
        r.vintage_bokeh.focus_y = y;
        r.vintage_bokeh.active = true;
      }, false);
    }
  };

  const approxFStop = (blurStrength: number) =>
    `f/${(1.0 + (1 - Math.min(1, blurStrength / 0.04)) * 7).toFixed(1)}`;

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
          const next = !(
            r.vintage_bokeh.active ||
            r.chromatic_aberration.active ||
            r.creative_optics.active
          );
          r.vintage_bokeh.active = next;
          if (!next) {
            r.chromatic_aberration.active = false;
            r.creative_optics.active = false;
          }
        }, true)
      }
      onReset={onReset}
    >
      {/* Optional Exposure in LUT + Analog Optics mode */}
      {recipe.mode === "lut_plus_analog_optics" && (
        <SliderRow
          label={t("film.exposure", "Belichtung (EV)")}
          value={cam.exposure_compensation_ev}
          min={-3.0}
          max={3.0}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; }, true)}
        />
      )}

      {/* Interactive focus-zone reticle mini preview */}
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
          <g transform={`translate(${vb.focus_x * 184}, ${vb.focus_y * 115}) rotate(${vb.zone_angle_deg})`}>
            <line x1={-220} y1={0} x2={220} y2={0} stroke="rgba(165,228,255,0.45)" strokeDasharray="3 3" strokeWidth="0.9" />
            <line x1={0} y1={-160} x2={0} y2={160} stroke="rgba(165,228,255,0.45)" strokeDasharray="3 3" strokeWidth="0.9" />
            <ellipse
              cx={0}
              cy={0}
              rx={Math.max(8, vb.focus_radius * 46 * Math.sqrt(Math.max(0.3, vb.zone_aspect)))}
              ry={Math.max(8, (vb.focus_radius * 46) / Math.sqrt(Math.max(0.3, vb.zone_aspect)))}
              fill="rgba(56,182,255,0.14)"
              stroke="rgba(120,214,255,0.95)"
              strokeWidth="1.8"
            />
            <circle cx={0} cy={0} r={3.5} fill="rgba(255,255,255,0.9)" />
          </g>
        </svg>
      </div>

      {/* Quick toggles */}
      <ToggleRow
        label={t("optics.bokeh_active", "Vintage Bokeh aktiv")}
        checked={vb.active}
        onChange={(on) => updateRecipe((r) => { r.vintage_bokeh.active = on; }, true)}
      />
      <ToggleRow
        label={t("optics.helios_look", "Helios-Look")}
        checked={vb.active && vb.style === "helios_swirl"}
        small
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

      {/* 1. Bokeh-Optik & Presets (strictly Bokeh ONLY) */}
      <SubSection title={t("optics.section_bokeh", "Bokeh-Optik & Presets")} defaultOpen>
        <div className="chip-row">
          {bokehPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${vb.active && vb.style === p.params.style ? "is-active" : ""}`}
              title={t(`catalog.bokeh.${p.id}.desc`, p.description)}
              onClick={() =>
                updateRecipe((r) => {
                  r.vintage_bokeh = {
                    ...r.vintage_bokeh,
                    ...p.params,
                    focus_x: r.vintage_bokeh.focus_x,
                    focus_y: r.vintage_bokeh.focus_y,
                    focus_depth: r.vintage_bokeh.focus_depth,
                    invert_depth: r.vintage_bokeh.invert_depth,
                    depth_source: r.vintage_bokeh.depth_source,
                  };
                }, true)
              }
            >
              {t(`catalog.bokeh.${p.id}.label`, p.label)}
            </button>
          ))}
        </div>

        <SliderRow
          label={t("optics.aperture", "Blende / Stärke")}
          value={vb.blur_strength}
          min={0}
          max={0.04}
          step={0.001}
          defaultValue={0.016}
          format={(v) => `${approxFStop(v)} · ${(v * 100).toFixed(1)}%`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.blur_strength = v; r.vintage_bokeh.active = v > 0.0005; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.blur_strength = v; r.vintage_bokeh.active = v > 0.0005; }, true)}
        />
        <SliderRow
          label={t("optics.swirly_bokeh", "Swirly Bokeh")}
          value={vb.swirl_amount}
          min={0}
          max={1.0}
          step={0.01}
          defaultValue={0.65}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.swirl_amount = v; r.vintage_bokeh.active = true; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.swirl_amount = v; r.vintage_bokeh.active = true; }, true)}
        />
        <SliderRow
          label={t("optics.ring_strength", "Sphärische Ab. (Ring)")}
          value={vb.ring_strength}
          min={-0.5}
          max={1.0}
          step={0.02}
          defaultValue={0.18}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.ring_strength = v; r.vintage_bokeh.active = true; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.ring_strength = v; r.vintage_bokeh.active = true; }, true)}
        />
        <SliderRow
          label={t("optics.highlight_boost", "Lichter-Bokeh-Bloom")}
          value={vb.highlight_boost}
          min={0}
          max={2.0}
          step={0.05}
          defaultValue={0.6}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.highlight_boost = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.highlight_boost = v; }, true)}
        />
        <SliderRow
          label={t("optics.focus_zone", "Schärfenzone")}
          value={vb.focus_radius}
          min={0}
          max={0.85}
          step={0.01}
          defaultValue={0.24}
          format={(v) => `${Math.round(v * 100)}%`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_radius = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_radius = v; }, true)}
        />
        <SliderRow
          label={t("optics.falloff", "Übergangsbreite")}
          value={vb.falloff}
          min={0.05}
          max={0.9}
          step={0.01}
          defaultValue={0.35}
          format={(v) => `${Math.round(v * 100)}%`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.falloff = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.falloff = v; }, true)}
        />
        <SliderRow
          label={t("optics.zone_aspect", "Zonen-Verhältnis")}
          value={vb.zone_aspect}
          min={0.3}
          max={3.0}
          step={0.05}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.zone_aspect = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.zone_aspect = v; }, true)}
        />
        <SliderRow
          label={t("optics.zone_angle", "Schärfeebene Winkel")}
          value={vb.zone_angle_deg}
          min={-90}
          max={90}
          step={1}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${Math.round(v)}°`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.zone_angle_deg = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.zone_angle_deg = v; }, true)}
        />
        <SliderRow
          label={t("optics.anamorphic_squeeze", "Anamorph-Stauchung")}
          value={vb.anamorphic_squeeze}
          min={1.0}
          max={2.2}
          step={0.02}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.anamorphic_squeeze = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.anamorphic_squeeze = v; }, true)}
        />
        <SliderRow
          label={t("optics.vignette", "Opt. Vignette / Cat-Eye")}
          value={vb.optical_vignette}
          min={0}
          max={0.6}
          step={0.01}
          defaultValue={0.12}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.optical_vignette = v; })}
          onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.optical_vignette = v; }, true)}
        />
      </SubSection>

      {/* 2. Tiefenkarte (KI & Extern) — cleanly separated from Bokeh & CA */}
      <SubSection title={t("optics.section_depth", "Tiefenkarte (KI & Extern)")} defaultOpen>
        <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
          <button
            type="button"
            className={`mini-chip ${vb.depth_source === "auto_ai" ? "is-active" : ""}`}
            style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 5 }}
            disabled={snapshot.depthEstimating || snapshot.mediaMode !== "photo" || snapshot.activeSessionId === null}
            onClick={onEstimateAutoDepth}
          >
            {snapshot.depthEstimating ? <Loader2 size={11.5} className="spin-icon" /> : <Sparkles size={11.5} />}
            <span>
              {snapshot.depthEstimating
                ? t("optics.auto_depth_busy", "KI rechnet…")
                : t("optics.auto_depth", "Auto-Tiefe (KI)")}
            </span>
          </button>
          <button type="button" className="mini-chip" onClick={onLoadDepthMap}>
            {t("optics.load_depth", "Map…")}
          </button>
          {snapshot.depthMapName && (
            <button type="button" className="mini-chip" onClick={onClearDepthMap} title={t("optics.clear_depth", "Tiefenkarte entfernen")}>
              ×
            </button>
          )}
        </div>

        {hasDepthData && (
          <SegmentedBar<DepthSource>
            rgb={RGB}
            value={vb.depth_source}
            options={[
              { value: "radial_zone", label: t("optics.depth_radial", "Radial") },
              { value: "auto_ai", label: t("optics.depth_ai_short", "KI-Tiefe") },
              { value: "external_map", label: t("optics.depth_external", "Extern") },
            ]}
            onChange={(src) => updateRecipe((r) => { r.vintage_bokeh.depth_source = src; }, true)}
          />
        )}

        {snapshot.depthMapName && (
          <div style={{ fontSize: 10.5, color: "var(--text-muted)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{snapshot.depthMapName}</span>
            {snapshot.depthProvider && <span style={{ color: "rgb(245,140,56)", flexShrink: 0, marginLeft: 6 }}>{snapshot.depthProvider}</span>}
          </div>
        )}

        {snapshot.depthPreviewGen > 0 && (
          <ToggleRow
            label={t("optics.show_depth_overlay", "Tiefenkarte anzeigen")}
            checked={showDepthOverlay}
            small
            onChange={onToggleDepthOverlay}
          />
        )}

        {vb.depth_source !== "radial_zone" && (
          <>
            <SliderRow
              label={t("optics.focus_depth", "Fokus-Ebene")}
              value={vb.focus_depth * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={35}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_depth = v / 100; r.vintage_bokeh.active = true; })}
              onCommit={(v) => updateRecipe((r) => { r.vintage_bokeh.focus_depth = v / 100; r.vintage_bokeh.active = true; }, true)}
            />
            <ToggleRow
              label={t("optics.invert_depth", "Tiefe invertieren")}
              checked={vb.invert_depth}
              small
              onChange={(v) => updateRecipe((r) => { r.vintage_bokeh.invert_depth = v; }, true)}
            />
          </>
        )}
      </SubSection>

      {/* 3. Chromatische Aberration (Spektrale CA) — cleanly separated + ALL 9 v1.0.1 sliders */}
      <SubSection title={t("optics.section_ca", "Chromatische Aberration (Spektrale CA)")} defaultOpen>
        <div className="chip-row">
          {caPresets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${ca.preset_id === p.id && ca.active ? "is-active" : ""}`}
              title={t(`catalog.ca.${p.id}.desc`, p.description)}
              onClick={() =>
                updateRecipe((r) => {
                  r.chromatic_aberration = { ...p.params };
                }, true)
              }
            >
              {t(`catalog.ca.${p.id}.label`, p.label)}
            </button>
          ))}
        </div>

        <ToggleRow
          label={t("optics.ca_active", "CA aktiv")}
          checked={ca.active}
          small
          onChange={(on) => updateRecipe((r) => { r.chromatic_aberration.active = on; }, true)}
        />

        <span className="rgb-group-label">{t("optics.ca_lateral_group", "Laterale Dispersion (Quer-CA)")}</span>
        <SliderRow
          label={t("optics.ca_lateral_strength", "Laterale Stärke")}
          value={ca.lateral_strength}
          min={0}
          max={1.0}
          step={0.01}
          defaultValue={0.35}
          format={(v) => v.toFixed(2)}
          onChange={(v) => editCa((c) => { c.lateral_strength = v; }, false)}
          onCommit={(v) => editCa((c) => { c.lateral_strength = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_red_cyan", "Rot / Cyan-Versatz")}
          value={ca.red_cyan}
          min={-1.0}
          max={1.0}
          step={0.02}
          defaultValue={0.85}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => editCa((c) => { c.red_cyan = v; }, false)}
          onCommit={(v) => editCa((c) => { c.red_cyan = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_blue_yellow", "Blau / Gelb-Versatz")}
          value={ca.blue_yellow}
          min={-1.0}
          max={1.0}
          step={0.02}
          defaultValue={-0.95}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => editCa((c) => { c.blue_yellow = v; }, false)}
          onCommit={(v) => editCa((c) => { c.blue_yellow = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_radial_power", "Radialer Exponent")}
          value={ca.radial_power}
          min={1.0}
          max={3.0}
          step={0.05}
          defaultValue={2.0}
          format={(v) => `r^${v.toFixed(2)}`}
          onChange={(v) => editCa((c) => { c.radial_power = v; }, false)}
          onCommit={(v) => editCa((c) => { c.radial_power = v; }, true)}
        />

        <span className="rgb-group-label">{t("optics.ca_axial_group", "Axiale LoCA (Längs-CA / Farbsäume)")}</span>
        <SliderRow
          label={t("optics.ca_axial_strength", "LoCA-Stärke")}
          value={ca.axial_strength}
          min={0}
          max={1.0}
          step={0.01}
          defaultValue={0.25}
          format={(v) => v.toFixed(2)}
          onChange={(v) => editCa((c) => { c.axial_strength = v; }, false)}
          onCommit={(v) => editCa((c) => { c.axial_strength = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_axial_threshold", "LoCA-Lichter-Schw.")}
          value={ca.axial_threshold}
          min={0.15}
          max={0.95}
          step={0.01}
          defaultValue={0.45}
          format={(v) => `${Math.round(v * 100)}%`}
          onChange={(v) => editCa((c) => { c.axial_threshold = v; }, false)}
          onCommit={(v) => editCa((c) => { c.axial_threshold = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_purple_green", "Lila / Grün-Balance")}
          value={ca.axial_purple_green}
          min={-1.0}
          max={1.0}
          step={0.02}
          defaultValue={-0.25}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => editCa((c) => { c.axial_purple_green = v; }, false)}
          onCommit={(v) => editCa((c) => { c.axial_purple_green = v; }, true)}
        />

        <span className="rgb-group-label">{t("optics.ca_decenter_group", "Optisches Zentrum (Dezentrierung)")}</span>
        <SliderRow
          label={t("optics.ca_center_x", "Zentrum X")}
          value={ca.center_x}
          min={0.3}
          max={0.7}
          step={0.005}
          defaultValue={0.5}
          format={(v) => `${(v * 100).toFixed(1)}%`}
          onChange={(v) => editCa((c) => { c.center_x = v; }, false)}
          onCommit={(v) => editCa((c) => { c.center_x = v; }, true)}
        />
        <SliderRow
          label={t("optics.ca_center_y", "Zentrum Y")}
          value={ca.center_y}
          min={0.3}
          max={0.7}
          step={0.005}
          defaultValue={0.5}
          format={(v) => `${(v * 100).toFixed(1)}%`}
          onChange={(v) => editCa((c) => { c.center_y = v; }, false)}
          onCommit={(v) => editCa((c) => { c.center_y = v; }, true)}
        />
      </SubSection>

      {/* 4. Kreative Optik (ALL 8 sliders) */}
      <SubSection title={t("optics.creative_section", "Kreative Optik")}>
        <ToggleRow
          label={t("optics.creative_active", "Kreative Optik aktiv")}
          checked={co.active}
          small
          onChange={(on) => updateRecipe((r) => { r.creative_optics.active = on; }, true)}
        />
        <SliderRow
          label={t("optics.creative_vignette", "Vignette (Kreativ)")}
          value={co.vignette_amount * 100}
          min={-100}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${v > 0 ? "+" : ""}${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.vignette_amount = v / 100; syncCreativeActive(r); })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.vignette_amount = v / 100; syncCreativeActive(r); }, true)}
        />
        <SliderRow
          label={t("optics.vignette_midpoint", "Vignette Mittelpunkt")}
          value={co.vignette_midpoint * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={50}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.vignette_midpoint = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.vignette_midpoint = v / 100; }, true)}
        />
        <SliderRow
          label={t("optics.vignette_feather", "Vignette Weichheit")}
          value={co.vignette_feather * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={60}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.vignette_feather = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.vignette_feather = v / 100; }, true)}
        />
        <SliderRow
          label={t("optics.vignette_cx", "Vignette Zentrum X")}
          value={co.vignette_center_x * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={50}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.vignette_center_x = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.vignette_center_x = v / 100; }, true)}
        />
        <SliderRow
          label={t("optics.vignette_cy", "Vignette Zentrum Y")}
          value={co.vignette_center_y * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={50}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.vignette_center_y = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.vignette_center_y = v / 100; }, true)}
        />
        <SliderRow
          label={t("optics.soft_focus", "Soft Focus / Pro-Mist")}
          value={co.soft_focus_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.soft_focus_amount = v / 100; syncCreativeActive(r); })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.soft_focus_amount = v / 100; syncCreativeActive(r); }, true)}
        />
        <SliderRow
          label={t("optics.soft_focus_radius", "Soft-Focus Radius")}
          value={co.soft_focus_radius}
          min={0.004}
          max={0.045}
          step={0.001}
          defaultValue={0.014}
          format={(v) => `${(v * 100).toFixed(1)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.soft_focus_radius = v; })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.soft_focus_radius = v; }, true)}
        />
        <SliderRow
          label={t("optics.blur_vignette", "Blur-Vignette")}
          value={co.blur_vignette_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.creative_optics.blur_vignette_amount = v / 100; syncCreativeActive(r); })}
          onCommit={(v) => updateRecipe((r) => { r.creative_optics.blur_vignette_amount = v / 100; syncCreativeActive(r); }, true)}
        />
      </SubSection>

      {/* 5. Vor-Konditionierung, Linse & Spektrale UV/IR-Filter */}
      <SubSection title={t("optics.precond", "Vor-Konditionierung, Linse & UV/IR-Filter")}>
        <SliderRow
          label={t("optics.lens_blur", "Linsen-Unschärfe")}
          value={cam.lens_blur_um}
          min={0}
          max={25}
          step={0.1}
          defaultValue={0}
          format={(v) => `${v.toFixed(1)} µm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.lens_blur_um = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.lens_blur_um = v; }, true)}
        />
        <SliderRow
          label={t("optics.softness", "Pre-Weichzeichnung")}
          value={recipe.preconditioning.softening_sigma}
          min={0}
          max={2.5}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v.toFixed(2)} px`}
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

        <span className="rgb-group-label">{t("optics.uv_filter", "UV-Sperrfilter")}</span>
        <SliderRow
          label={t("optics.uv_strength", "UV-Stärke")}
          value={cam.filter_uv[0]}
          min={0}
          max={1}
          step={0.02}
          defaultValue={0}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [v, r.runtime.camera.filter_uv[1], r.runtime.camera.filter_uv[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [v, r.runtime.camera.filter_uv[1], r.runtime.camera.filter_uv[2]]; }, true)}
        />
        <SliderRow
          label={t("optics.uv_cutoff", "UV-Grenzwellenl.")}
          value={cam.filter_uv[1]}
          min={360}
          max={450}
          step={1}
          defaultValue={410}
          format={(v) => `${Math.round(v)} nm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [r.runtime.camera.filter_uv[0], v, r.runtime.camera.filter_uv[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [r.runtime.camera.filter_uv[0], v, r.runtime.camera.filter_uv[2]]; }, true)}
        />
        <SliderRow
          label={t("optics.uv_width", "UV-Flankenbreite")}
          value={cam.filter_uv[2]}
          min={2}
          max={40}
          step={1}
          defaultValue={8}
          format={(v) => `${Math.round(v)} nm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [r.runtime.camera.filter_uv[0], r.runtime.camera.filter_uv[1], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_uv = [r.runtime.camera.filter_uv[0], r.runtime.camera.filter_uv[1], v]; }, true)}
        />

        <span className="rgb-group-label">{t("optics.ir_filter", "IR-Sperrfilter")}</span>
        <SliderRow
          label={t("optics.ir_strength", "IR-Stärke")}
          value={cam.filter_ir[0]}
          min={0}
          max={1}
          step={0.02}
          defaultValue={0}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [v, r.runtime.camera.filter_ir[1], r.runtime.camera.filter_ir[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [v, r.runtime.camera.filter_ir[1], r.runtime.camera.filter_ir[2]]; }, true)}
        />
        <SliderRow
          label={t("optics.ir_cutoff", "IR-Grenzwellenl.")}
          value={cam.filter_ir[1]}
          min={620}
          max={720}
          step={1}
          defaultValue={675}
          format={(v) => `${Math.round(v)} nm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [r.runtime.camera.filter_ir[0], v, r.runtime.camera.filter_ir[2]]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [r.runtime.camera.filter_ir[0], v, r.runtime.camera.filter_ir[2]]; }, true)}
        />
        <SliderRow
          label={t("optics.ir_width", "IR-Flankenbreite")}
          value={cam.filter_ir[2]}
          min={4}
          max={50}
          step={1}
          defaultValue={15}
          format={(v) => `${Math.round(v)} nm`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [r.runtime.camera.filter_ir[0], r.runtime.camera.filter_ir[1], v]; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.filter_ir = [r.runtime.camera.filter_ir[0], r.runtime.camera.filter_ir[1], v]; }, true)}
        />
      </SubSection>
    </ModuleAccordion>
  );
}
