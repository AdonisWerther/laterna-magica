import { Blend, Plus } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import type {
  DoubleExposureFitMode,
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
  { id: "red25", color: "#d94b4b", label: "Rot 25 (R)" },
  { id: "orange21", color: "#e5894b", label: "Orange 21" },
  { id: "yellow8", color: "#eab93a", label: "Gelb 8" },
  { id: "green11", color: "#4ac97a", label: "Grün 11" },
  { id: "cyan", color: "#2cc2d8", label: "Cyan" },
  { id: "blue80_a", color: "#3d83f2", label: "Blau 80A" },
  { id: "magenta", color: "#a852f2", label: "Magenta" },
  { id: "warm85_b", color: "#e09b5c", label: "Warm 85B" },
  { id: "cool82_c", color: "#6ea7e8", label: "Kühl 82C" },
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
      {/* Side-by-side Exposure 1 & 2 cards */}
      <div className="de-cards-row">
        <div className="de-card">
          <div className="de-card-thumb">
            {snapshot.filmThumbOrigGen > 0 ? (
              <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="1. Belichtung" />
            ) : (
              <span style={{ fontSize: 10, color: "var(--text-muted)" }}>{t("double.base", "Basis")}</span>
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
              <span style={{ fontSize: 10, color: "var(--text-muted)" }}>+ {t("double.load_short", "Laden")}</span>
            )}
          </div>
          <span style={{ fontSize: 10, color: "rgba(236,239,244,0.7)" }}>{t("double.exp2", "2. Belichtung")}</span>
        </div>
      </div>

      {snapshot.secondExposurePath && (
        <div style={{ display: "flex", justifyContent: "flex-end" }}>
          <button type="button" className="mini-chip" onClick={onClearSecond}>
            {t("double.clear_exp2", "2. Bild entfernen")}
          </button>
        </div>
      )}

      {/* Mode segmented bar */}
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

      {/* Spectral Optical Gels — BOTH Exposure 1 & Exposure 2 (all 10 gels!) */}
      <span className="de-gel-label">{t("double.gel_exp2", "Optisches Gel — 2. Belichtung")}</span>
      <div className="de-gel-row">
        {GELS.map((g) => (
          <button
            key={`e2-${g.id}`}
            type="button"
            className={`de-gel-swatch ${de.exp2_filter === g.id ? "is-active" : ""}`}
            style={{ background: g.color }}
            title={`Exp 2: ${g.label}`}
            onClick={() => updateRecipe((r) => { r.double_exposure.exp2_filter = g.id; r.double_exposure.active = true; }, true)}
          />
        ))}
      </div>
      {de.exp2_filter !== "none" && (
        <SliderRow
          label={t("double.gel_strength_2", "Gel-Stärke Exp 2")}
          value={de.exp2_filter_strength * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp2_filter_strength = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp2_filter_strength = v / 100; }, true)}
        />
      )}

      <span className="de-gel-label">{t("double.gel_exp1", "Optisches Gel — 1. Belichtung (Basis)")}</span>
      <div className="de-gel-row">
        {GELS.map((g) => (
          <button
            key={`e1-${g.id}`}
            type="button"
            className={`de-gel-swatch ${de.exp1_filter === g.id ? "is-active" : ""}`}
            style={{ background: g.color }}
            title={`Exp 1: ${g.label}`}
            onClick={() => updateRecipe((r) => { r.double_exposure.exp1_filter = g.id; r.double_exposure.active = true; }, true)}
          />
        ))}
      </div>
      {de.exp1_filter !== "none" && (
        <SliderRow
          label={t("double.gel_strength_1", "Gel-Stärke Exp 1")}
          value={de.exp1_filter_strength * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={100}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp1_filter_strength = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp1_filter_strength = v / 100; }, true)}
        />
      )}
      <ToggleRow
        label={t("double.filter_factor_comp", "Filterfaktor-Kompensation")}
        checked={de.filter_factor_comp}
        small
        onChange={(v) => updateRecipe((r) => { r.double_exposure.filter_factor_comp = v; }, true)}
      />

      {/* 1. Presets & Radiometrie */}
      <SubSection title={t("double.radiometry", "Presets & Radiometrie")} defaultOpen>
        <div className="chip-row">
          {presets.map((p) => (
            <button
              key={p.id}
              type="button"
              className={`mini-chip ${de.preset_id === p.id ? "is-active" : ""}`}
              title={t(`catalog.double_preset.${p.id}.desc`, p.description)}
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
              {t(`catalog.double_preset.${p.id}.label`, p.label)}
            </button>
          ))}
        </div>
        <ToggleRow
          label={t("double.swap", "Belichtungen tauschen")}
          checked={de.swap_exposures}
          small
          onChange={(v) => updateRecipe((r) => { r.double_exposure.swap_exposures = v; }, true)}
        />
        <ToggleRow
          label={t("double.auto_ev_balance", "Auto-EV-Balance")}
          checked={de.auto_balance_ev}
          small
          onChange={(v) => updateRecipe((r) => { r.double_exposure.auto_balance_ev = v; }, true)}
        />
        <SliderRow
          label={t("double.exp1_ev", "Basis-EV (Exp 1)")}
          value={de.exp1_ev}
          min={-3.0}
          max={2.0}
          step={0.05}
          defaultValue={-1.0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp1_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp1_ev = v; }, true)}
        />
        <SliderRow
          label={t("double.mix_ev", "Misch-EV (Exp 2)")}
          value={de.exp2_ev}
          min={-3.0}
          max={2.0}
          step={0.05}
          defaultValue={-1.0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp2_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp2_ev = v; }, true)}
        />
        <SliderRow
          label={t("double.sdr_expand", "SDR-Lichter-Exp.")}
          value={de.sdr_highlight_expand * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={30}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.sdr_highlight_expand = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.sdr_highlight_expand = v / 100; }, true)}
        />
      </SubSection>

      {/* 2. Fotochemie (Reziprozität & Latenz) */}
      <SubSection title={t("double.photochemistry", "Fotochemie (Reziprozität & Latenz)")}>
        <SliderRow
          label={t("double.intermittency", "Intermittenz-Effekt")}
          value={de.intermittency_decay * 100}
          min={0}
          max={65}
          step={1}
          defaultValue={8}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.intermittency_decay = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.intermittency_decay = v / 100; }, true)}
        />
        <SliderRow
          label="Schwarzschild p"
          value={de.reciprocity_p}
          min={0.75}
          max={1.0}
          step={0.01}
          defaultValue={0.85}
          format={(v) => v.toFixed(2)}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.reciprocity_p = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.reciprocity_p = v; }, true)}
        />
        <SliderRow
          label={t("double.clayden", "Clayden-Desens.")}
          value={de.clayden_desensitize * 100}
          min={0}
          max={85}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.clayden_desensitize = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.clayden_desensitize = v / 100; }, true)}
        />
        <SliderRow
          label={t("double.preflash_fog", "Grundschleier (Fog)")}
          value={de.pre_flash_fog}
          min={0}
          max={0.08}
          step={0.002}
          defaultValue={0}
          format={(v) => v.toFixed(3)}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.pre_flash_fog = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.pre_flash_fog = v; }, true)}
        />
        <SliderRow
          label="Redscale Exp 2"
          value={de.redscale_exp2 * 100}
          min={0}
          max={100}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.redscale_exp2 = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.redscale_exp2 = v / 100; }, true)}
        />
      </SubSection>

      {/* 3. Dunkelkammer (Mode B Sandwich / Mode C Split-Print) */}
      {de.mode !== "in_camera_emulsion" && (
        <SubSection title={t("double.darkroom_section", "Dunkelkammer (Sandwich / Split-Print)")} defaultOpen>
          <select
            className="glass-select"
            value={de.second_film_profile ?? ""}
            onChange={(e) =>
              updateRecipe((r) => {
                r.double_exposure.second_film_profile = e.target.value === "" ? null : e.target.value;
              }, true)
            }
          >
            <option value="">{t("double.film2_same", "2. Filmstock: Gleicher Film")}</option>
            {snapshot.filmCatalog.map((f) => (
              <option key={f.id} value={f.id}>{f.display_name}</option>
            ))}
          </select>
          <SliderRow
            label="Gamma Exp 2"
            value={de.exp2_density_gamma}
            min={0.65}
            max={1.45}
            step={0.01}
            defaultValue={1.0}
            format={(v) => `${v.toFixed(2)}×`}
            onChange={(v) => updateRecipe((r) => { r.double_exposure.exp2_density_gamma = v; })}
            onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp2_density_gamma = v; }, true)}
          />
          <SliderRow
            label={t("double.enlarger_comp", "Vergrößerer-Komp.")}
            value={de.darkroom_enlarger_comp_ev}
            min={-2.0}
            max={3.0}
            step={0.05}
            defaultValue={0}
            format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)} EV`}
            onChange={(v) => updateRecipe((r) => { r.double_exposure.darkroom_enlarger_comp_ev = v; })}
            onCommit={(v) => updateRecipe((r) => { r.double_exposure.darkroom_enlarger_comp_ev = v; }, true)}
          />
          {de.mode === "negative_sandwich" ? (
            <>
              <SliderRow
                label={t("double.density_balance", "Dichte-Balance")}
                value={de.sandwich_density_balance}
                min={0.25}
                max={1.75}
                step={0.02}
                defaultValue={1.0}
                format={(v) => v.toFixed(2)}
                onChange={(v) => updateRecipe((r) => { r.double_exposure.sandwich_density_balance = v; })}
                onCommit={(v) => updateRecipe((r) => { r.double_exposure.sandwich_density_balance = v; }, true)}
              />
              <SliderRow
                label={t("double.base_layers", "Träger-Schichten")}
                value={de.sandwich_base_layers}
                min={1.0}
                max={2.0}
                step={0.05}
                defaultValue={2.0}
                format={(v) => `${v.toFixed(2)}×`}
                onChange={(v) => updateRecipe((r) => { r.double_exposure.sandwich_base_layers = v; })}
                onCommit={(v) => updateRecipe((r) => { r.double_exposure.sandwich_base_layers = v; }, true)}
              />
            </>
          ) : (
            <SliderRow
              label={t("double.split_ratio", "Split-Verhältnis")}
              value={de.paper_split_ratio * 100}
              min={10}
              max={90}
              step={1}
              defaultValue={50}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.double_exposure.paper_split_ratio = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.double_exposure.paper_split_ratio = v / 100; }, true)}
            />
          )}
        </SubSection>
      )}

      {/* 4. Ausrichtung & Splitzer */}
      <SubSection title={t("double.alignment", "Ausrichtung & Splitzer")}>
        <SegmentedBar<DoubleExposureFitMode>
          rgb={RGB}
          value={de.fit_mode}
          options={[
            { value: "cover", label: "Cover" },
            { value: "contain", label: "Contain" },
            { value: "stretch", label: "Stretch" },
          ]}
          onChange={(fm) => updateRecipe((r) => { r.double_exposure.fit_mode = fm; }, true)}
        />
        <SliderRow
          label={t("double.offset_x", "Versatz X")}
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
          label={t("double.offset_y", "Versatz Y")}
          value={de.offset_y * 100}
          min={-50}
          max={50}
          step={1}
          defaultValue={0}
          format={(v) => `${Math.round(v)}%`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.offset_y = v / 100; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.offset_y = v / 100; }, true)}
        />
        <SliderRow
          label={t("double.scale", "Skalierung")}
          value={de.scale}
          min={0.5}
          max={2.0}
          step={0.01}
          defaultValue={1.0}
          format={(v) => `${v.toFixed(2)}×`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.scale = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.scale = v; }, true)}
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
        <SliderRow
          label={t("double.softness_exp2", "Weichzeichnung Exp 2")}
          value={de.exp2_softness_sigma}
          min={0}
          max={8.0}
          step={0.1}
          defaultValue={0}
          format={(v) => `${v.toFixed(1)} px`}
          onChange={(v) => updateRecipe((r) => { r.double_exposure.exp2_softness_sigma = v; })}
          onCommit={(v) => updateRecipe((r) => { r.double_exposure.exp2_softness_sigma = v; }, true)}
        />
        <div style={{ display: "flex", gap: 6 }}>
          <button
            type="button"
            className={`mini-chip ${de.flip_horizontal ? "is-active" : ""}`}
            style={{ flex: 1 }}
            onClick={() => updateRecipe((r) => { r.double_exposure.flip_horizontal = !r.double_exposure.flip_horizontal; }, true)}
          >
            {t("double.flip_h", "Spiegeln H")}
          </button>
          <button
            type="button"
            className={`mini-chip ${de.flip_vertical ? "is-active" : ""}`}
            style={{ flex: 1 }}
            onClick={() => updateRecipe((r) => { r.double_exposure.flip_vertical = !r.double_exposure.flip_vertical; }, true)}
          >
            {t("double.flip_v", "Spiegeln V")}
          </button>
        </div>

        <span className="rgb-group-label">{t("double.splitzer", "Splitzer-Blende")}</span>
        <div className="chip-row">
          {(
            [
              ["off", t("common.off", "Aus")],
              ["left_right", "L/R"],
              ["top_bottom", "T/B"],
              ["diagonal", "Diag"],
              ["radial_center", "Radial"],
            ] as [SplitzerMode, string][]
          ).map(([val, lbl]) => (
            <button
              key={val}
              type="button"
              className={`mini-chip ${de.splitzer_mode === val ? "is-active" : ""}`}
              onClick={() => updateRecipe((r) => { r.double_exposure.splitzer_mode = val; }, true)}
            >
              {lbl}
            </button>
          ))}
        </div>
        {de.splitzer_mode !== "off" && (
          <>
            <SliderRow
              label={t("double.splitzer_pos", "Splitzer-Position")}
              value={de.splitzer_position * 100}
              min={10}
              max={90}
              step={1}
              defaultValue={50}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.double_exposure.splitzer_position = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.double_exposure.splitzer_position = v / 100; }, true)}
            />
            <SliderRow
              label={t("double.splitzer_feather", "Splitzer-Weichheit")}
              value={de.splitzer_feather * 100}
              min={0}
              max={45}
              step={1}
              defaultValue={15}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.double_exposure.splitzer_feather = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.double_exposure.splitzer_feather = v / 100; }, true)}
            />
            <ToggleRow
              label={t("double.splitzer_swap", "Masken-Seiten tauschen")}
              checked={de.splitzer_swap}
              small
              onChange={(v) => updateRecipe((r) => { r.double_exposure.splitzer_swap = v; }, true)}
            />
          </>
        )}
        <button
          type="button"
          className="mini-chip"
          style={{ width: "100%", textAlign: "center" }}
          onClick={() =>
            updateRecipe((r) => {
              r.double_exposure.offset_x = 0;
              r.double_exposure.offset_y = 0;
              r.double_exposure.scale = 1.0;
              r.double_exposure.rotation_deg = 0;
              r.double_exposure.flip_horizontal = false;
              r.double_exposure.flip_vertical = false;
              r.double_exposure.exp2_softness_sigma = 0;
            }, true)
          }
        >
          {t("double.reset_align", "Ausrichtung zurücksetzen")}
        </button>
      </SubSection>
    </ModuleAccordion>
  );
}
