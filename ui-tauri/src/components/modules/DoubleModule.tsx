import { Blend, Plus } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type {
  DoubleExposureMode,
  DoubleExposurePreset,
  OpticalColorFilter,
  SplitzerMode,
  StudioRecipe,
  UiSnapshot,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "46, 204, 152";

const GELS: { id: OpticalColorFilter; color: string; label: string }[] = [
  { id: "none", color: "#d8dce4", label: "Ohne" },
  { id: "orange21", color: "#e5894b", label: "Orange 21" },
  { id: "red25", color: "#d94b4b", label: "Rot 25" },
  { id: "blue80_a", color: "#3d83f2", label: "Blau 80A" },
  { id: "cyan", color: "#2cc2d8", label: "Cyan" },
  { id: "magenta", color: "#a852f2", label: "Magenta" },
  { id: "green11", color: "#4ac97a", label: "Grün 11" },
];

interface DoubleModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  presets: DoubleExposurePreset[];
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onLoadSecond: () => void;
  onClearSecond: () => void;
  onReset: () => void;
  t: Translator;
}

export function DoubleModule({
  expanded,
  onToggleExpand,
  snapshot,
  presets,
  onRecipeChange,
  onLoadSecond,
  onClearSecond,
  onReset,
  t,
}: DoubleModuleProps) {
  const recipe = snapshot.recipe;
  const de = recipe.double_exposure;

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Blend size={15} strokeWidth={1.9} />}
      label={t("mod.double_title", "Doppelbelichtung")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={de.active}
      onToggleActive={() => updateRecipe((r) => { r.double_exposure.active = !r.double_exposure.active; }, true)}
      onReset={onReset}
    >
      {/* Side-by-side Exposure 1 & 2 cards (sheet3) */}
      <div className="de-cards-row">
        <div className="de-card">
          <div className="de-card-thumb">
            {snapshot.filmThumbOrigGen > 0 ? (
              <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="1. Belichtung" />
            ) : (
              <span style={{ fontSize: 10, color: "var(--text-muted)" }}>Basis</span>
            )}
          </div>
          <span style={{ fontSize: 10, color: "rgba(236,239,244,0.7)" }}>{t("double.exp1", "1. Belichtung (Basis)")}</span>
        </div>

        <button
          type="button"
          className="mod-icon-btn"
          style={{ width: 22, height: 22, borderRadius: "50%", background: "rgba(255,255,255,0.1)", color: "#fff" }}
          onClick={onLoadSecond}
          title={t("double.load_exp2", "2. Bild laden")}
        >
          <Plus size={12} />
        </button>

        <div className="de-card">
          <div className="de-card-thumb" onClick={onLoadSecond} style={{ cursor: "pointer" }}>
            {snapshot.exp2ThumbGen > 0 ? (
              <>
                <img src={protocolUrl("/exp2-thumb", snapshot.exp2ThumbGen)} alt="2. Belichtung" />
                <span className="de-change-pill">{t("common.change", "Ändern")}</span>
              </>
            ) : (
              <span style={{ fontSize: 10, color: "var(--text-muted)" }}>+ Laden</span>
            )}
          </div>
          <span style={{ fontSize: 10, color: "rgba(236,239,244,0.7)" }}>{t("double.exp2", "2. Belichtung")}</span>
        </div>
      </div>

      {/* Mode segmented bar matching sheet3 */}
      <SegmentedBar<DoubleExposureMode>
        rgb={RGB}
        value={de.mode}
        options={[
          { value: "in_camera_emulsion", label: t("double.mode_incam", "In-Kamera") },
          { value: "negative_sandwich", label: t("double.mode_sandwich", "Sandwich") },
          { value: "paper_split_print", label: t("double.mode_split", "Split-Print") },
        ]}
        onChange={(m) => updateRecipe((r) => { r.double_exposure.mode = m; r.double_exposure.active = true; }, true)}
      />

      {/* Circular spectral gel swatches matching sheet3 */}
      <div className="de-gel-row">
        {GELS.map((g) => (
          <button
            key={g.id}
            type="button"
            className={`de-gel-swatch ${de.exp2_filter === g.id ? "is-active" : ""}`}
            style={{ background: g.color }}
            title={g.label}
            onClick={() => updateRecipe((r) => { r.double_exposure.exp2_filter = g.id; r.double_exposure.active = true; }, true)}
          />
        ))}
      </div>

      {/* Primary 1-row sliders matching sheet3 */}
      <SliderRow
        label={t("double.mix_ev", "Misch-EV")}
        value={de.exp2_ev}
        min={-3}
        max={2}
        step={0.05}
        defaultValue={-1.0}
        format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)}`}
        onChange={(v) => updateRecipe((r) => { r.double_exposure.exp2_ev = v; })}
        onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp2_ev = v; }, true)}
      />
      <SliderRow
        label={t("double.offset", "Versatz X/Y")}
        value={de.offset_x * 100}
        min={-50}
        max={50}
        step={1}
        defaultValue={0}
        format={(v) => `${Math.round(v)}%`}
        onChange={(v) => updateRecipe((r) => { r.double_exposure.offset_x = v / 100; })}
        onCommit={(v) => updateRecipe((r) => { r.double_exposure.offset_x = v / 100; }, true)}
      />
      <SliderRow
        label={t("double.splitzer", "Splitzer")}
        value={de.splitzer_position * 100}
        min={10}
        max={90}
        step={1}
        defaultValue={50}
        format={(v) => `${Math.round(v)}%`}
        onChange={(v) => updateRecipe((r) => { r.double_exposure.splitzer_position = v / 100; if (r.double_exposure.splitzer_mode === "off") r.double_exposure.splitzer_mode = "left_right"; })}
        onCommit={(v) => updateRecipe((r) => { r.double_exposure.splitzer_position = v / 100; }, true)}
      />
      <SliderRow
        label={t("double.intermittency", "Intermittenz")}
        value={de.intermittency_decay * 100}
        min={0}
        max={65}
        step={1}
        defaultValue={8}
        format={(v) => `${Math.round(v)}%`}
        onChange={(v) => updateRecipe((r) => { r.double_exposure.intermittency_decay = v / 100; })}
        onCommit={(v) => updateRecipe((r) => { r.double_exposure.intermittency_decay = v / 100; }, true)}
      />

      <SubSection title={t("double.advanced", "Chemie, Geometrie & Presets")}>
        <div className="chip-row">
          {presets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${de.preset_id === p.id ? "is-active" : ""}`}
              onClick={() =>
                updateRecipe((r) => {
                  r.double_exposure = {
                    ...r.double_exposure,
                    active: true,
                    preset_id: p.id,
                    mode: p.mode,
                    exp1_ev: p.exp1_ev,
                    exp2_ev: p.exp2_ev,
                    sdr_highlight_expand: p.sdr_highlight_expand,
                    intermittency_decay: p.intermittency_decay,
                    reciprocity_p: p.reciprocity_p,
                    clayden_desensitize: p.clayden_desensitize,
                    pre_flash_fog: p.pre_flash_fog,
                    redscale_exp2: p.redscale_exp2,
                    exp1_filter: p.exp1_filter,
                    exp1_filter_strength: p.exp1_filter_strength,
                    exp2_filter: p.exp2_filter,
                    exp2_filter_strength: p.exp2_filter_strength,
                    filter_factor_comp: p.filter_factor_comp,
                    sandwich_density_balance: p.sandwich_density_balance,
                    sandwich_base_layers: p.sandwich_base_layers,
                    darkroom_enlarger_comp_ev: p.darkroom_enlarger_comp_ev,
                    paper_split_ratio: p.paper_split_ratio,
                  };
                }, true)
              }
            >
              {p.label}
            </button>
          ))}
        </div>
        <SliderRow
          label={t("double.exp1_ev", "Basis-EV")}
          value={de.exp1_ev}
          min={-3}
          max={2}
          step={0.05}
          defaultValue={-1.0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(1)}`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp1_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp1_ev = v; }, true)}
        />
        <SliderRow
          label={t("double.rotation", "Drehung")}
          value={de.rotation_deg}
          min={-180}
          max={180}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}°`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.rotation_deg = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.rotation_deg = v; }, true)}
        />
        <select
          className="glass-select"
          value={de.splitzer_mode}
          onChange={(e) => updateRecipe((r) => { r.double_exposure.splitzer_mode = e.target.value as SplitzerMode; }, true)}
        >
          <option value="off">Splitzer: Aus</option>
          <option value="left_right">Links / Rechts</option>
          <option value="top_bottom">Oben / Unten</option>
          <option value="diagonal">Diagonal</option>
          <option value="radial_center">Radial</option>
        </select>
        <ToggleRow
          label={t("double.swap", "Belichtungen tauschen")}
          checked={de.swap_exposures}
          small
          onChange={(v) => updateRecipe((r) => { r.double_exposure.swap_exposures = v; }, true)}
        />
        {snapshot.secondExposurePath && (
          <button type="button" className="mini-chip" onClick={onClearSecond}>
            {t("double.clear_exp2", "2. Bild entfernen")}
          </button>
        )}
      </SubSection>
    </ModuleAccordion>
  );
}
