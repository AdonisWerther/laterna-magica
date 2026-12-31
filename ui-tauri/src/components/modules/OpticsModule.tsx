import { useRef } from "react";
import { Aperture, Loader2, Sparkles } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type { BokehPreset, CaPreset, StudioRecipe, UiSnapshot } from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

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
  const active = vb.active || ca.active || co.active;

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
              className={`mini-chip ${vb.active && vb.style === p.params.style ? "is-active" : ""}`}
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
                  r.chromatic_aberration = { ...p.params };
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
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
            <button type="button" className="mini-chip" onClick={onClearDepthMap} title="Tiefenkarte entfernen">
              ×
            </button>
          )}
        </div>
        {snapshot.depthMapName && (
          <div style={{ fontSize: 10.5, color: "var(--text-muted)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span>{snapshot.depthMapName}</span>
            {snapshot.depthProvider && <span style={{ color: "rgb(245,140,56)" }}>{snapshot.depthProvider}</span>}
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

      <SubSection title={t("optics.creative_section", "Kreative Optik")}>
        <SliderRow
          label={t("optics.creative_vignette", "Vignette (Kreativ)")}
          value={co.vignette_amount * 100}
          min={-100}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${v > 0 ? "+" : ""}${Math.round(v)}`}
          onChange={(v) =>
            updateRecipe((r) => {
              r.creative_optics.vignette_amount = v / 100;
              r.creative_optics.active =
                Math.abs(v) > 0.5 ||
                r.creative_optics.soft_focus_amount > 0.005 ||
                r.creative_optics.blur_vignette_amount > 0.005;
            })
          }
          onCommit={(v) =>
            updateRecipe((r) => {
              r.creative_optics.vignette_amount = v / 100;
              r.creative_optics.active =
                Math.abs(v) > 0.5 ||
                r.creative_optics.soft_focus_amount > 0.005 ||
                r.creative_optics.blur_vignette_amount > 0.005;
            }, true)
          }
        />
        <SliderRow
          label={t("optics.soft_focus", "Soft Focus / Pro-Mist")}
          value={co.soft_focus_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) =>
            updateRecipe((r) => {
              r.creative_optics.soft_focus_amount = v / 100;
              r.creative_optics.active =
                v > 0.5 ||
                Math.abs(r.creative_optics.vignette_amount) > 0.005 ||
                r.creative_optics.blur_vignette_amount > 0.005;
            })
          }
          onCommit={(v) =>
            updateRecipe((r) => {
              r.creative_optics.soft_focus_amount = v / 100;
              r.creative_optics.active =
                v > 0.5 ||
                Math.abs(r.creative_optics.vignette_amount) > 0.005 ||
                r.creative_optics.blur_vignette_amount > 0.005;
            }, true)
          }
        />
        <SliderRow
          label={t("optics.blur_vignette", "Blur-Vignette")}
          value={co.blur_vignette_amount * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) =>
            updateRecipe((r) => {
              r.creative_optics.blur_vignette_amount = v / 100;
              r.creative_optics.active =
                v > 0.5 ||
                Math.abs(r.creative_optics.vignette_amount) > 0.005 ||
                r.creative_optics.soft_focus_amount > 0.005;
            })
          }
          onCommit={(v) =>
            updateRecipe((r) => {
              r.creative_optics.blur_vignette_amount = v / 100;
              r.creative_optics.active =
                v > 0.5 ||
                Math.abs(r.creative_optics.vignette_amount) > 0.005 ||
                r.creative_optics.soft_focus_amount > 0.005;
            }, true)
          }
        />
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
