import { Clapperboard } from "lucide-react";
import type { Translator } from "../../lib/i18n";
import type {
  AnalogVideoModel,
  DefectPolarity,
  StudioRecipe,
  TapePreset,
  TapeSpeed,
  TemporalParams,
  UiSnapshot,
  VhsPhysPreset,
  VhsPhysStandard,
} from "../../types";
import { ModuleAccordion, SegmentedBar, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "96, 134, 248";

const VHS_PRESETS: VhsPhysPreset[] = [
  "pristine",
  "good",
  "worn",
  "bad",
  "ruined",
  "dirty-heads",
  "mistracked",
  "stretched",
  "dry-caps",
  "humid-attic",
  "phone-buzz",
  "ham-radio",
  "ground-loop",
];

interface VideoModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onTemporalChange: (next: TemporalParams) => void;
  onReset: () => void;
  t: Translator;
}

export function VideoModule({
  expanded,
  onToggleExpand,
  snapshot,
  onRecipeChange,
  onTemporalChange,
  onReset,
  t,
}: VideoModuleProps) {
  const recipe = snapshot.recipe;
  const av = recipe.analog_video;
  const temp = snapshot.video.temporal;
  const isVideo = snapshot.mediaMode === "video";

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const updateTemp = (fn: (tm: TemporalParams) => void) => {
    const next: TemporalParams = structuredClone(temp);
    fn(next);
    onTemporalChange(next);
  };

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Clapperboard size={15} strokeWidth={1.9} />}
      label={t("mod.video_title", "Video & VHS")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={av.enabled}
      onToggleActive={() => updateRecipe((r) => { r.analog_video.enabled = !r.analog_video.enabled; }, true)}
      onReset={onReset}
    >
      <ToggleRow
        label={t("video.enable_analog", "Analog-Video aktiv")}
        checked={av.enabled}
        onChange={(v) => updateRecipe((r) => { r.analog_video.enabled = v; }, true)}
      />

      <SegmentedBar<AnalogVideoModel>
        rgb={RGB}
        value={av.model}
        options={[
          { value: "vhs_phys", label: "VHS-Phys" },
          { value: "ntsc_rs", label: "ntsc-rs + CRT" },
        ]}
        onChange={(m) => updateRecipe((r) => { r.analog_video.model = m; r.analog_video.enabled = true; }, true)}
      />

      {av.model === "vhs_phys" ? (
        <>
          <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("video.vhs_preset", "Zustand / Preset")}</span>
            <select
              className="glass-select"
              value={av.vhs_phys.preset}
              onChange={(e) => updateRecipe((r) => { r.analog_video.vhs_phys.preset = e.target.value as VhsPhysPreset; r.analog_video.enabled = true; }, true)}
            >
              {VHS_PRESETS.map((p) => (
                <option key={p} value={p}>
                  {p}
                </option>
              ))}
            </select>
          </div>
          <SegmentedBar<VhsPhysStandard>
            rgb={RGB}
            value={av.vhs_phys.standard}
            options={[
              { value: "ntsc", label: "NTSC" },
              { value: "pal", label: "PAL" },
              { value: "pal60", label: "PAL-60" },
            ]}
            onChange={(std) => updateRecipe((r) => { r.analog_video.vhs_phys.standard = std; }, true)}
          />
        </>
      ) : (
        <>
          <div className="chip-row">
            {(["clean", "vhs_good", "vhs_worn", "vhs_damaged"] as TapePreset[]).map((p) => (
              <button
                key={p}
                type="button"
                className={`mini-chip ${av.tape.preset === p ? "is-active" : ""}`}
                onClick={() => updateRecipe((r) => { r.analog_video.tape.preset = p; r.analog_video.enabled = true; }, true)}
              >
                {p.replace("_", " ")}
              </button>
            ))}
          </div>
          <SegmentedBar<TapeSpeed>
            rgb={RGB}
            value={av.tape.tape_speed}
            options={[
              { value: "sp", label: "SP" },
              { value: "lp", label: "LP" },
              { value: "ep", label: "EP" },
            ]}
            onChange={(sp) => updateRecipe((r) => { r.analog_video.tape.tape_speed = sp; }, true)}
          />
          <SliderRow
            label={t("video.wear", "Verschleiß")}
            value={av.tape.wear}
            min={0}
            max={2.5}
            step={0.05}
            defaultValue={1}
            onChange={(v) => updateRecipe((r) => { r.analog_video.tape.wear = v; })}
            onCommit={(v) => updateRecipe((r) => { r.analog_video.tape.wear = v; }, true)}
          />
          <SubSection title={t("video.crt", "CRT-Röhre")}>
            <ToggleRow
              label={t("video.crt_enabled", "CRT aktiv")}
              checked={av.crt.enabled}
              small
              onChange={(v) => updateRecipe((r) => { r.analog_video.crt.enabled = v; }, true)}
            />
            <SliderRow
              label={t("video.scanlines", "Scanlines")}
              value={av.crt.scanline_strength * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={15}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_video.crt.scanline_strength = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_video.crt.scanline_strength = v / 100; }, true)}
            />
            <SliderRow
              label={t("video.curvature", "Wölbung")}
              value={av.crt.curvature * 100}
              min={0}
              max={60}
              step={1}
              defaultValue={8}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_video.crt.curvature = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_video.crt.curvature = v / 100; }, true)}
            />
            <SliderRow
              label={t("video.bloom", "Bloom")}
              value={av.crt.bloom * 100}
              min={0}
              max={100}
              step={1}
              defaultValue={15}
              format={(v) => `${Math.round(v)}%`}
              onChange={(v) => updateRecipe((r) => { r.analog_video.crt.bloom = v / 100; })}
              onCommit={(v) => updateRecipe((r) => { r.analog_video.crt.bloom = v / 100; }, true)}
            />
          </SubSection>
        </>
      )}

      {/* Video-specific temporal & B&W-safe damage controls */}
      {isVideo && temp?.film_shutter && temp?.film_breath && temp?.gate_weave && temp?.film_damage && (
        <SubSection title={t("video.temporal", "Film-Bewegung & Schäden")} defaultOpen>
          <ToggleRow
            label={t("video.shutter", "Verschlusswinkel")}
            checked={temp.film_shutter.enabled}
            small
            onChange={(v) => updateTemp((tm) => { tm.film_shutter.enabled = v; })}
          />
          {temp.film_shutter.enabled && (
            <SliderRow
              label="Shutter"
              value={temp.film_shutter.angle_deg}
              min={0}
              max={360}
              step={5}
              defaultValue={180}
              format={(v) => `${Math.round(v)}°`}
              onChange={(v) => updateTemp((tm) => { tm.film_shutter.angle_deg = v; })}
            />
          )}
          <ToggleRow
            label={t("video.breath", "Film Breath")}
            checked={temp.film_breath.enabled}
            small
            onChange={(v) => updateTemp((tm) => { tm.film_breath.enabled = v; })}
          />
          <ToggleRow
            label={t("video.weave", "Gate Weave")}
            checked={temp.gate_weave.enabled}
            small
            onChange={(v) => updateTemp((tm) => { tm.gate_weave.enabled = v; })}
          />
          <ToggleRow
            label={t("video.damage", "Film-Schäden")}
            checked={temp.film_damage.enabled}
            small
            onChange={(v) => updateTemp((tm) => { tm.film_damage.enabled = v; })}
          />
          {temp.film_damage.enabled && (
            <SegmentedBar<DefectPolarity>
              rgb={RGB}
              value={temp.film_damage.polarity}
              options={[
                { value: "auto", label: "Auto" },
                { value: "bright", label: "Hell" },
                { value: "dark", label: "Dunkel" },
                { value: "mixed", label: "Gemischt" },
              ]}
              onChange={(pol) => updateTemp((tm) => { tm.film_damage.polarity = pol; })}
            />
          )}
        </SubSection>
      )}
    </ModuleAccordion>
  );
}
