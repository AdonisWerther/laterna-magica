import { Crop, Frame, RotateCcw, RotateCw } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  CropAspectInfo,
  CropAspectPreset,
  CropOrientation,
  FrameAspectRatio,
  PaperFramePreset,
  StudioRecipe,
} from "../../types";
import { ModuleAccordion, SliderRow, SubSection } from "../Controls";

const RGB = "44, 198, 238";

interface FrameModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  recipe: StudioRecipe;
  framePresets: PaperFramePreset[];
  cropAspects: CropAspectInfo[];
  cropMode: boolean;
  cropOrientation: CropOrientation;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onRotate: (dir: "ccw" | "cw") => void;
  onToggleCrop: () => void;
  onCropPreset: (aspect: CropAspectPreset, orient: CropOrientation) => void;
  onFlipCropOrientation: () => void;
  onReset: () => void;
  t: Translator;
}

function swatchGeometry(aspect: FrameAspectRatio): { w: number; h: number; chin: number } {
  switch (aspect) {
    case "polaroid600":
      return { w: 30, h: 36, chin: 9 };
    case "instax_mini":
      return { w: 22, h: 35, chin: 8 };
    case "instax_square":
      return { w: 29, h: 35, chin: 7 };
    case "instax_wide":
      return { w: 38, h: 28, chin: 6 };
    case "x_pan":
      return { w: 40, h: 20, chin: 3 };
    default:
      return { w: 32, h: 28, chin: 3 };
  }
}

export function FrameModule({
  expanded,
  onToggleExpand,
  recipe,
  framePresets,
  cropAspects,
  cropMode,
  cropOrientation,
  onRecipeChange,
  onRotate,
  onToggleCrop,
  onCropPreset,
  onFlipCropOrientation,
  onReset,
  t,
}: FrameModuleProps) {
  const pf = recipe.paper_frame;
  const visiblePresets = framePresets.filter((p) => p.id !== "off");

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Frame size={15} strokeWidth={1.9} />}
      label={t("mod.frame_title", "Labor & Rahmen")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={pf.active}
      onToggleActive={() => updateRecipe((r) => { r.paper_frame.active = !r.paper_frame.active; }, true)}
      onReset={onReset}
    >
      {/* Visual frame swatch cards (scrollable 3-col grid) */}
      <div className="frame-swatches thin-scroll" style={{ maxHeight: 196 }}>
        {visiblePresets.map((p) => {
          const isActive = pf.active && pf.preset_id === p.id;
          const g = swatchGeometry(p.params.aspect_ratio);
          const color =
            p.params.color_mode === "custom_color"
              ? `rgb(${p.params.custom_color_srgb[0]},${p.params.custom_color_srgb[1]},${p.params.custom_color_srgb[2]})`
              : "#f0eee9";
          const st = p.params.style ?? "classic";
          const extraStyle: React.CSSProperties =
            st === "film_strip35mm"
              ? {
                  background: "#12100e",
                  padding: "6px 3px",
                  position: "relative",
                  borderTop: "2px dashed rgba(242,238,228,0.85)",
                  borderBottom: "2px dashed rgba(242,238,228,0.85)",
                }
              : st === "negative_carrier"
              ? {
                  background: "#15171b",
                  border: "1px solid rgba(255,255,255,0.22)",
                  padding: "3px",
                }
              : {
                  background: color,
                  padding: `3px 3px ${Math.max(3, g.chin)}px 3px`,
                };
          return (
            <button
              key={p.id}
              type="button"
              className={`frame-swatch ${isActive ? "is-active" : ""}`}
              title={t(`catalog.frame.${p.id}.desc`, p.description)}
              onClick={() =>
                updateRecipe((r) => {
                  if (r.paper_frame.active && r.paper_frame.preset_id === p.id) {
                    r.paper_frame.active = false;
                  } else {
                    r.paper_frame = {
                      ...p.params,
                      active: true,
                      custom_color_srgb: [...p.params.custom_color_srgb] as [number, number, number],
                    };
                  }
                }, true)
              }
            >
              <div
                className="frame-paper-mock"
                style={{
                  width: g.w,
                  height: g.h,
                  ...extraStyle,
                }}
              >
                <div
                  className="frame-window-mock"
                  style={{
                    width: "100%",
                    height: "100%",
                    borderRadius: st === "slide_mount" ? 3 : 0,
                  }}
                />
              </div>
              <span style={{ maxWidth: "100%", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {t(`catalog.frame.${p.id}.label`, p.label.replace(/\s*\(.+\)/, ""))}
              </span>
            </button>
          );
        })}
      </div>

      {/* Primary border sliders */}
      <SliderRow
        label={t("frame.border_width", "Randbreite")}
        value={pf.border_thickness * 200}
        min={0}
        max={50}
        step={1}
        defaultValue={11}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.paper_frame.border_thickness = v / 200; r.paper_frame.active = true; })}
        onCommit={(v) => updateRecipe((r) => { r.paper_frame.border_thickness = v / 200; r.paper_frame.active = true; }, true)}
      />
      <SliderRow
        label={t("frame.chin", "Polaroid-Steg")}
        value={pf.bottom_chin_extra * 200}
        min={0}
        max={60}
        step={1}
        defaultValue={0}
        format={(v) => String(Math.round(v))}
        onChange={(v) => updateRecipe((r) => { r.paper_frame.bottom_chin_extra = v / 200; })}
        onCommit={(v) => updateRecipe((r) => { r.paper_frame.bottom_chin_extra = v / 200; }, true)}
      />
      <SliderRow
        label={t("frame.texture", "Papierstruktur")}
        value={pf.paper_texture * 100}
        min={0}
        max={100}
        step={1}
        defaultValue={35}
        format={(v) => `${Math.round(v)}%`}
        onChange={(v) => updateRecipe((r) => { r.paper_frame.paper_texture = v / 100; })}
        onCommit={(v) => updateRecipe((r) => { r.paper_frame.paper_texture = v / 100; }, true)}
      />

      {/* Rotation & Crop controls */}
      <SubSection title={t("frame.crop_rotate", "Zuschnitt & Rotation")}>
        <div style={{ display: "flex", gap: 5 }}>
          <button type="button" className="mini-chip" style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 4 }} onClick={() => onRotate("ccw")}>
            <RotateCcw size={12} /> 90°
          </button>
          <button type="button" className="mini-chip" style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 4 }} onClick={() => onRotate("cw")}>
            <RotateCw size={12} /> 90°
          </button>
          <button type="button" className={`mini-chip ${cropMode ? "is-active" : ""}`} style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 4 }} onClick={onToggleCrop}>
            <Crop size={12} /> {t("crop.toggle", "Crop")}
          </button>
          <button type="button" className="mini-chip" onClick={onFlipCropOrientation} title="Ausrichtung wechseln">
            {cropOrientation === "landscape" ? "Quer" : "Hoch"}
          </button>
        </div>

        <div className="chip-row">
          {cropAspects.map((a) => (
            <button
              key={a.id}
              type="button"
              className={`mini-chip ${recipe.crop.aspect === a.preset && cropMode ? "is-active" : ""}`}
              onClick={() => onCropPreset(a.preset, cropOrientation)}
            >
              {t(a.i18n_key, a.id.replace(/_/g, " "))}
            </button>
          ))}
        </div>
      </SubSection>
    </ModuleAccordion>
  );
}
