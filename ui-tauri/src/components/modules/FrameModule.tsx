import { Crop, FlipHorizontal2, Frame, RotateCcw, RotateCw } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  CropAspectInfo,
  CropAspectPreset,
  CropOrientation,
  FrameAspectRatio,
  FrameColorMode,
  FrameFitMode,
  PaperFramePreset,
  PaperFrameStyle,
  PaperSurfaceFinish,
  Rotation90,
  StudioRecipe,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection } from "../Controls";

const RGB = "44, 198, 238";

const FRAME_ASPECTS: { value: FrameAspectRatio; label: string }[] = [
  { value: "original", label: "Original" },
  { value: "ratio1x1", label: "1:1 Quadrat" },
  { value: "ratio5x4", label: "5:4 Quer (4×5\")" },
  { value: "ratio4x5", label: "4:5 Hoch" },
  { value: "ratio3x2", label: "3:2 Kleinbild Quer" },
  { value: "ratio2x3", label: "2:3 Kleinbild Hoch" },
  { value: "ratio4x3", label: "4:3 Quer" },
  { value: "ratio3x4", label: "3:4 Hoch" },
  { value: "ratio7x6", label: "7:6 Mittelformat Quer" },
  { value: "ratio6x7", label: "6:7 Mittelformat Hoch" },
  { value: "ratio16x9", label: "16:9 Breitbild" },
  { value: "ratio9x16", label: "9:16 Hochkant" },
  { value: "x_pan", label: "XPan (65:24)" },
  { value: "ratio6x12", label: "6×12 Panorama (2:1)" },
  { value: "ratio6x17", label: "6×17 Panorama (3:1)" },
  { value: "din_a", label: "DIN A Quer (√2:1)" },
  { value: "din_a_portrait", label: "DIN A Hoch (1:√2)" },
  { value: "cinema_academy", label: "Academy (1.37:1)" },
  { value: "cinema_flat", label: "Cinema Flat (1.85:1)" },
  { value: "cinema_scope", label: "CinemaScope (2.39:1)" },
  { value: "polaroid600", label: "Polaroid 600" },
  { value: "instax_mini", label: "Instax Mini" },
  { value: "instax_square", label: "Instax Square" },
  { value: "instax_wide", label: "Instax Wide" },
];

const ASPECT_SWAP_MAP: Partial<Record<FrameAspectRatio, FrameAspectRatio>> = {
  ratio4x5: "ratio5x4",
  ratio5x4: "ratio4x5",
  ratio3x2: "ratio2x3",
  ratio2x3: "ratio3x2",
  ratio4x3: "ratio3x4",
  ratio3x4: "ratio4x3",
  ratio16x9: "ratio9x16",
  ratio9x16: "ratio16x9",
  ratio7x6: "ratio6x7",
  ratio6x7: "ratio7x6",
  din_a: "din_a_portrait",
  din_a_portrait: "din_a",
};

const QUICK_PAPER_COLORS: { label: string; rgb: [number, number, number]; hex: string }[] = [
  { label: "Warmweiß", rgb: [244, 241, 234], hex: "#f4f1ea" },
  { label: "Reinweiß", rgb: [250, 250, 250], hex: "#fafafa" },
  { label: "Creme", rgb: [236, 228, 210], hex: "#ece4d2" },
  { label: "Elfenbein", rgb: [232, 223, 208], hex: "#e8dfd0" },
  { label: "Schiefer", rgb: [42, 45, 50], hex: "#2a2d32" },
  { label: "Schwarz", rgb: [18, 18, 20], hex: "#121214" },
];

const SURFACE_FINISHES: { value: PaperSurfaceFinish; label: string }[] = [
  { value: "baryta_fiber", label: "Baryt" },
  { value: "rc_pearl", label: "RC Pearl" },
  { value: "instant_gloss", label: "Glanz" },
  { value: "matte_cotton", label: "Matt" },
];

function rgbToHex(rgb: [number, number, number]): string {
  const c = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${c(rgb[0])}${c(rgb[1])}${c(rgb[2])}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  if (clean.length !== 6) return [244, 241, 234];
  return [
    parseInt(clean.slice(0, 2), 16) || 0,
    parseInt(clean.slice(2, 4), 16) || 0,
    parseInt(clean.slice(4, 6), 16) || 0,
  ];
}

function rotationLabel(rot: Rotation90): string {
  switch (rot) {
    case "deg90": return "90°";
    case "deg180": return "180°";
    case "deg270": return "270°";
    default: return "0°";
  }
}

interface FrameModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  recipe: StudioRecipe;
  framePresets: PaperFramePreset[];
  cropAspects: CropAspectInfo[];
  cropMode: boolean;
  cropOrientation: CropOrientation;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onRotate: (dir: "ccw" | "cw" | "180" | "reset") => void;
  onToggleCrop: () => void;
  onResetCrop: () => void;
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
  onResetCrop,
  onCropPreset,
  onFlipCropOrientation,
  onReset,
  t,
}: FrameModuleProps) {
  const pf = recipe.paper_frame;
  const visiblePresets = framePresets.filter((p) => p.id !== "off");
  const canSwapAspect = Boolean(ASPECT_SWAP_MAP[pf.aspect_ratio]);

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
              <div className="frame-paper-mock" style={{ width: g.w, height: g.h, ...extraStyle }}>
                <div
                  className="frame-window-mock"
                  style={{ width: "100%", height: "100%", borderRadius: st === "slide_mount" ? 3 : 0 }}
                />
              </div>
              <span style={{ maxWidth: "100%", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {t(`catalog.frame.${p.id}.label`, p.label.replace(/\s*\(.+\)/, ""))}
              </span>
            </button>
          );
        })}
      </div>

      {/* Style & Aspect Geometry */}
      <SegmentedBar<PaperFrameStyle>
        rgb={RGB}
        value={pf.style}
        options={[
          { value: "classic", label: "Klassisch" },
          { value: "negative_carrier", label: "Carrier" },
          { value: "film_strip35mm", label: "35mm" },
          { value: "slide_mount", label: "Dia" },
        ]}
        onChange={(st) => updateRecipe((r) => { r.paper_frame.style = st; r.paper_frame.active = true; r.paper_frame.preset_id = "custom"; }, true)}
      />

      <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
        <select
          className="glass-select"
          value={pf.aspect_ratio}
          onChange={(e) => {
            const ar = e.target.value as FrameAspectRatio;
            updateRecipe((r) => {
              r.paper_frame.aspect_ratio = ar;
              r.paper_frame.active = true;
              r.paper_frame.preset_id = "custom";
              if (ar === "polaroid600") r.paper_frame.bottom_chin_extra = Math.max(r.paper_frame.bottom_chin_extra, 0.16);
              else if (ar === "instax_mini" || ar === "instax_square") r.paper_frame.bottom_chin_extra = Math.max(r.paper_frame.bottom_chin_extra, 0.14);
              else if (ar === "instax_wide") r.paper_frame.bottom_chin_extra = Math.max(r.paper_frame.bottom_chin_extra, 0.1);
            }, true);
          }}
        >
          {FRAME_ASPECTS.map((fa) => (
            <option key={fa.value} value={fa.value}>{fa.label}</option>
          ))}
        </select>
        <button
          type="button"
          className="mini-chip"
          disabled={!canSwapAspect}
          title="Hoch-/Querformat tauschen"
          onClick={() => {
            const swapped = ASPECT_SWAP_MAP[pf.aspect_ratio];
            if (swapped) {
              updateRecipe((r) => { r.paper_frame.aspect_ratio = swapped; r.paper_frame.preset_id = "custom"; }, true);
            }
          }}
        >
          <FlipHorizontal2 size={12} />
        </button>
      </div>

      <SegmentedBar<FrameFitMode>
        rgb={RGB}
        value={pf.fit_mode}
        options={[
          { value: "contain", label: "Einpassen (Contain)" },
          { value: "cover", label: "Ausfüllen (Cover)" },
        ]}
        onChange={(fm) => updateRecipe((r) => { r.paper_frame.fit_mode = fm; }, true)}
      />

      {/* Full physical margin sliders (0..35%) */}
      <SliderRow
        label={t("frame.border_width", "Randbreite")}
        value={pf.border_thickness * 100}
        min={0}
        max={35}
        step={0.5}
        defaultValue={5.5}
        format={(v) => `${v.toFixed(1)}%`}
        onChange={(v) => updateRecipe((r) => { r.paper_frame.border_thickness = v / 100; r.paper_frame.active = true; r.paper_frame.preset_id = "custom"; })}
        onCommit={(v) => updateRecipe((r) => { r.paper_frame.border_thickness = v / 100; r.paper_frame.active = true; r.paper_frame.preset_id = "custom"; }, true)}
      />
      <SliderRow
        label={t("frame.chin", "Polaroid-Steg")}
        value={pf.bottom_chin_extra * 100}
        min={0}
        max={35}
        step={0.5}
        defaultValue={0}
        format={(v) => `${v.toFixed(1)}%`}
        onChange={(v) => updateRecipe((r) => { r.paper_frame.bottom_chin_extra = v / 100; r.paper_frame.preset_id = "custom"; })}
        onCommit={(v) => updateRecipe((r) => { r.paper_frame.bottom_chin_extra = v / 100; r.paper_frame.preset_id = "custom"; }, true)}
      />

      {/* Papier-Material, Farbe & Fase */}
      <SubSection title={t("frame.material_section", "Papier-Material, Farbe & Fase")}>
        <SegmentedBar<FrameColorMode>
          rgb={RGB}
          value={pf.color_mode}
          options={[
            { value: "selected_paper", label: "Fotopapier" },
            { value: "paper_tinted", label: "Getönt" },
            { value: "custom_color", label: "Eigene" },
          ]}
          onChange={(cm) => updateRecipe((r) => { r.paper_frame.color_mode = cm; r.paper_frame.preset_id = "custom"; }, true)}
        />
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
          <input
            type="color"
            value={rgbToHex(pf.custom_color_srgb)}
            onChange={(e) =>
              updateRecipe((r) => {
                r.paper_frame.custom_color_srgb = hexToRgb(e.target.value);
                r.paper_frame.color_mode = "custom_color";
                r.paper_frame.preset_id = "custom";
              }, true)
            }
            style={{ width: 26, height: 22, border: "none", background: "transparent", padding: 0, cursor: "pointer" }}
            title="Rahmenfarbe wählen"
          />
          {QUICK_PAPER_COLORS.map((qc) => {
            const active =
              pf.color_mode === "custom_color" &&
              pf.custom_color_srgb[0] === qc.rgb[0] &&
              pf.custom_color_srgb[1] === qc.rgb[1] &&
              pf.custom_color_srgb[2] === qc.rgb[2];
            return (
              <button
                key={qc.label}
                type="button"
                className={`color-swatch-chip ${active ? "is-active" : ""}`}
                style={{ background: qc.hex }}
                title={qc.label}
                onClick={() =>
                  updateRecipe((r) => {
                    r.paper_frame.custom_color_srgb = [...qc.rgb];
                    r.paper_frame.color_mode = "custom_color";
                    r.paper_frame.preset_id = "custom";
                  }, true)
                }
              />
            );
          })}
        </div>
        <div className="chip-row">
          {SURFACE_FINISHES.map((sf) => (
            <button
              key={sf.value}
              type="button"
              className={`mini-chip ${pf.surface_finish === sf.value ? "is-active" : ""}`}
              onClick={() => updateRecipe((r) => { r.paper_frame.surface_finish = sf.value; r.paper_frame.preset_id = "custom"; }, true)}
            >
              {sf.label}
            </button>
          ))}
        </div>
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
        <SliderRow
          label={t("frame.inner_bevel", "Innenkante / Fase")}
          value={pf.inner_bevel * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={25}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.paper_frame.inner_bevel = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.paper_frame.inner_bevel = v / 100; }, true)}
        />
      </SubSection>

      {/* Rotation & Crop controls */}
      <SubSection title={t("frame.crop_rotate", "Zuschnitt & Rotation")}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: 10.5, color: "var(--text-muted)" }}>
          <span>Aktuelle Drehung</span>
          <span className="info-badge is-accent tabular">{rotationLabel(recipe.rotation)}</span>
        </div>
        <div style={{ display: "flex", gap: 4 }}>
          <button type="button" className="mini-chip" style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 3 }} onClick={() => onRotate("ccw")}>
            <RotateCcw size={11} /> -90°
          </button>
          <button type="button" className="mini-chip" style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 3 }} onClick={() => onRotate("cw")}>
            <RotateCw size={11} /> +90°
          </button>
          <button type="button" className="mini-chip" style={{ flex: 0.9 }} onClick={() => onRotate("180")}>
            180°
          </button>
          <button type="button" className="mini-chip" style={{ flex: 0.9 }} onClick={() => onRotate("reset")}>
            0°
          </button>
        </div>
        <div style={{ display: "flex", gap: 4 }}>
          <button type="button" className={`mini-chip ${cropMode ? "is-active" : ""}`} style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", gap: 4 }} onClick={onToggleCrop}>
            <Crop size={12} /> {t("crop.toggle", "Crop")}
          </button>
          <button type="button" className="mini-chip" style={{ flex: 1 }} onClick={onResetCrop}>
            Crop Reset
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
