import { useEffect, useMemo, useState } from "react";
import { Film, Search } from "lucide-react";
import { protocolUrl } from "../../lib/tauri";
import type { Translator } from "../../lib/i18n";
import {
  profileCategory,
  type FilmFormatPreset,
  type StarterLook,
  type StudioRecipe,
  type ToningPreset,
  type UiSnapshot,
} from "../../types";
import { ModuleAccordion, SliderRow, SubSection, ToggleRow } from "../Controls";

const RGB = "240, 88, 88";

const CATEGORIES: { id: string; label: string; fb: string }[] = [
  { id: "all", label: "film.cat_all", fb: "Alle" },
  { id: "color_negative", label: "film.cat_negative", fb: "Negativ" },
  { id: "slide", label: "film.cat_slide", fb: "Dia" },
  { id: "cinema", label: "film.cat_cinema", fb: "Kino" },
  { id: "bw", label: "film.cat_bw", fb: "S/W" },
];

interface FilmModuleProps {
  expanded: boolean;
  onToggleExpand: () => void;
  snapshot: UiSnapshot;
  filmFormats: FilmFormatPreset[];
  starterLooks: StarterLook[];
  toningPresets: ToningPreset[];
  onSelectFilm: (id: string) => void;
  onCategoryPriority: (cat: string) => void;
  onRequestPresetThumbs: (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") => void;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onReset: () => void;
  onApplyStarterLook: (id: string) => void;
  onLoadPreset: (id: string) => void;
  onSavePreset: (name: string) => void;
  t: Translator;
}

export function FilmModule({
  expanded,
  onToggleExpand,
  snapshot,
  filmFormats,
  starterLooks,
  toningPresets,
  onSelectFilm,
  onCategoryPriority,
  onRequestPresetThumbs,
  onRecipeChange,
  onReset,
  onApplyStarterLook,
  onLoadPreset,
  onSavePreset,
  t,
}: FilmModuleProps) {
  const [cat, setCat] = useState("all");
  const [query, setQuery] = useState("");
  const [paperQuery, setPaperQuery] = useState("");
  const [darkroomOpen, setDarkroomOpen] = useState(false);
  const [showApprox, setShowApprox] = useState(true);
  const [presetName, setPresetName] = useState("");

  useEffect(() => {
    if (darkroomOpen && snapshot.activeSessionId !== null) {
      onRequestPresetThumbs("paper");
    }
  }, [darkroomOpen, snapshot.activeSessionId, onRequestPresetThumbs]);

  const filteredPapers = useMemo(() => {
    const pq = paperQuery.trim().toLowerCase();
    return snapshot.printCatalog.filter(
      (p) => !pq || p.display_name.toLowerCase().includes(pq) || p.id.toLowerCase().includes(pq)
    );
  }, [snapshot.printCatalog, paperQuery]);

  const recipe = snapshot.recipe;
  const activeThumbGen = snapshot.filmThumbGens[recipe.film_profile];

  const FLAGSHIP_ORDER = useMemo(
    () => [
      "kodak_portra_400",
      "fujifilm_reala_100",
      "cinestill_800t",
      "fujifilm_velvia_50",
      "kodak_trix_400",
      "kodak_gold_200",
      "kodak_ektar_100",
      "fujifilm_provia_100f",
      "ilford_hp5_plus",
      "kodak_portra_800",
      "kodak_portra_160",
    ],
    []
  );

  const filteredFilms = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = snapshot.filmCatalog.filter((f) => {
      if (!showApprox && f.is_approximate) return false;
      if (cat !== "all" && profileCategory(f) !== cat) return false;
      if (q && !f.display_name.toLowerCase().includes(q) && !f.id.toLowerCase().includes(q)) return false;
      return true;
    });
    return [...list].sort((a, b) => {
      const ia = FLAGSHIP_ORDER.indexOf(a.id);
      const ib = FLAGSHIP_ORDER.indexOf(b.id);
      if (ia !== -1 || ib !== -1) {
        return (ia === -1 ? 999 : ia) - (ib === -1 ? 999 : ib);
      }
      return a.display_name.localeCompare(b.display_name);
    });
  }, [snapshot.filmCatalog, cat, query, showApprox, FLAGSHIP_ORDER]);

  const formatIdx = useMemo(() => {
    if (!filmFormats.length) return 0;
    let best = 0;
    let bestDist = Infinity;
    filmFormats.forEach((f, i) => {
      const d = Math.abs(f.width_mm - recipe.runtime.camera.film_format_mm);
      if (d < bestDist) {
        bestDist = d;
        best = i;
      }
    });
    return best;
  }, [filmFormats, recipe.runtime.camera.film_format_mm]);

  const currentFormat = filmFormats[formatIdx];

  const updateRecipe = (fn: (r: StudioRecipe) => void, commit = false) => {
    const next: StudioRecipe = structuredClone(recipe);
    fn(next);
    onRecipeChange(next, commit);
  };

  const collapsedPreview = !expanded && recipe.film_active ? (
    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
      {activeThumbGen !== undefined && (
        <img
          src={protocolUrl(`/film-thumb/${recipe.film_profile}`, activeThumbGen)}
          alt=""
          style={{ width: 26, height: 18, objectFit: "cover", borderRadius: 3, border: "1px solid rgba(255,255,255,0.2)" }}
        />
      )}
      <span style={{ fontSize: 11, color: "rgba(255,232,188,0.82)", maxWidth: 96, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {snapshot.activeFilmName}
      </span>
    </div>
  ) : undefined;

  return (
    <ModuleAccordion
      rgb={RGB}
      icon={<Film size={15} strokeWidth={1.9} />}
      label={t("mod.film_title", "Film & Emulsion")}
      expanded={expanded}
      onToggleExpand={onToggleExpand}
      active={recipe.film_active}
      onToggleActive={() => updateRecipe((r) => { r.film_active = !r.film_active; }, true)}
      onReset={onReset}
      collapsedRight={collapsedPreview}
    >
      {/* Category underline tabs with | separators (sheet2) */}
      <div className="cat-tabs">
        {CATEGORIES.map((c, idx) => (
          <div key={c.id} className="cat-tab-wrap">
            {idx > 0 && <span className="cat-sep" />}
            <button
              type="button"
              className={`cat-tab ${cat === c.id ? "is-active" : ""}`}
              onClick={() => {
                setCat(c.id);
                onCategoryPriority(c.id);
              }}
            >
              {t(c.label, c.fb)}
            </button>
          </div>
        ))}
      </div>

      {/* Compact search + [≈] approximate toggle */}
      <div className="search-row">
        <div className="search-input-wrap">
          <Search size={12.5} className="search-input-icon" />
          <input
            type="search"
            className="search-input"
            placeholder={t("film.search_placeholder", "Film suchen…")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
        <button
          type="button"
          className={`mini-chip ${showApprox ? "is-active" : ""}`}
          style={{ height: 25, padding: "0 7px", fontSize: 11.5 }}
          onClick={() => setShowApprox(!showApprox)}
          title="Approximierte Profile anzeigen"
        >
          ≈
        </button>
      </div>

      {/* 3-column live film preview tiles (sheet1 / sheet2) */}
      <div className="film-grid thin-scroll">
        <button
          type="button"
          className={`film-tile ${!recipe.film_active ? "is-active" : ""}`}
          onClick={() => onSelectFilm("none")}
        >
          <div className="film-tile-thumb">
            {snapshot.filmThumbOrigGen > 0 ? (
              <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="Original" loading="lazy" />
            ) : (
              <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.04)" }} />
            )}
          </div>
          <span className="film-tile-name">{t("film.original", "Original")}</span>
        </button>

        {filteredFilms.map((film) => {
          const isActive = recipe.film_active && recipe.film_profile === film.id;
          const tg = snapshot.filmThumbGens[film.id];
          return (
            <button
              key={film.id}
              type="button"
              className={`film-tile ${isActive ? "is-active" : ""}`}
              onClick={() => onSelectFilm(film.id)}
              title={film.display_name}
            >
              <div className="film-tile-thumb">
                {tg !== undefined ? (
                  <img src={protocolUrl(`/film-thumb/${film.id}`, tg)} alt={film.display_name} loading="lazy" />
                ) : snapshot.filmThumbOrigGen > 0 ? (
                  <img
                    src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)}
                    alt=""
                    style={{ opacity: 0.45, filter: film.is_bw ? "grayscale(1)" : undefined }}
                  />
                ) : null}
                {film.is_approximate && <span className="approx-dot">≈</span>}
              </div>
              <span className="film-tile-name">
                {film.display_name
                  .replace(/^(Kodak|Fujifilm|Fuji|Ilford|Agfa|Lomography|Fomapan)\s+/i, "")
                  .replace(/\s*\([^)]*\)/g, "")
                  .trim()}
              </span>
            </button>
          );
        })}
      </div>

      {/* Primary 1-row sliders matching sheet1 */}
      <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 2 }}>
        <SliderRow
          label={t("film.exposure", "Belichtung")}
          value={recipe.runtime.camera.exposure_compensation_ev}
          min={-3}
          max={3}
          step={0.05}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${v.toFixed(2)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.camera.exposure_compensation_ev = v; }, true)}
        />
        {filmFormats.length > 0 && (
          <SliderRow
            label={t("film.format", "Format")}
            value={formatIdx}
            min={0}
            max={filmFormats.length - 1}
            step={1}
            defaultValue={Math.max(0, filmFormats.findIndex((f) => f.id === "35mm"))}
            format={() => currentFormat?.short_label ?? `${Math.round(recipe.runtime.camera.film_format_mm)}mm`}
            onChange={(i) => {
              const p = filmFormats[Math.round(i)];
              if (p) {
                updateRecipe((r) => {
                  r.runtime.camera.film_format_mm = p.width_mm;
                  if (p.recommended_lens_blur_um > 0) {
                    r.runtime.camera.lens_blur_um = p.recommended_lens_blur_um;
                  }
                });
              }
            }}
            onCommit={(i) => {
              const p = filmFormats[Math.round(i)];
              if (p) {
                updateRecipe((r) => { r.runtime.camera.film_format_mm = p.width_mm; }, true);
              }
            }}
          />
        )}
        <SliderRow
          label="Push / Pull"
          value={recipe.runtime.film_render.density_curve_gamma}
          min={0.65}
          max={1.45}
          step={0.01}
          defaultValue={1.0}
          format={(v) => {
            const diff = v - 1.0;
            return Math.abs(diff) < 0.005 ? "0" : `${diff > 0 ? "+" : ""}${diff.toFixed(2)}`;
          }}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.density_curve_gamma = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.density_curve_gamma = v; }, true)}
        />
      </div>

      {/* Collapsible Darkroom / Paper / DIR */}
      <SubSection title={t("film.section_darkroom", "Dunkelkammer & Papier")} onOpenChange={setDarkroomOpen}>
        <ToggleRow
          label={t("film.auto_exposure", "Auto-Belichtung")}
          checked={recipe.runtime.camera.auto_exposure}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.camera.auto_exposure = v; }, true)}
        />
        <ToggleRow
          label={t("film.direct_scan", "Direktscan (Negativ)")}
          checked={recipe.scan_film}
          small
          onChange={(v) => updateRecipe((r) => { r.scan_film = v; }, true)}
        />
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("film.paper_profile", "Fotopapier")}</span>
          <div className="search-input-wrap">
            <Search size={12} className="search-input-icon" />
            <input
              type="search"
              className="search-input"
              placeholder={t("film.paper_default", "Automatisch (Empfohlen)")}
              value={paperQuery}
              onChange={(e) => setPaperQuery(e.target.value)}
            />
          </div>
          <div className="film-grid thin-scroll" style={{ maxHeight: 132 }}>
            <button
              type="button"
              className={`film-tile ${!recipe.print_profile ? "is-active" : ""}`}
              onClick={() => updateRecipe((r) => { r.print_profile = null; }, true)}
              title={t("film.paper_default", "Automatisch (Empfohlen)")}
            >
              <div className="film-tile-thumb">
                {snapshot.filmThumbOrigGen > 0 ? (
                  <img src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)} alt="Auto" loading="lazy" />
                ) : (
                  <div style={{ width: "100%", height: "100%", background: "rgba(255,255,255,0.05)" }} />
                )}
              </div>
              <span className="film-tile-name">Auto</span>
            </button>
            {filteredPapers.map((p) => {
              const pg = snapshot.presetThumbGens.paper?.[p.id];
              const isAct = recipe.print_profile === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  className={`film-tile ${isAct ? "is-active" : ""}`}
                  onClick={() => updateRecipe((r) => { r.print_profile = p.id; r.scan_film = false; }, true)}
                  title={p.display_name}
                >
                  <div className="film-tile-thumb">
                    {pg !== undefined ? (
                      <img src={protocolUrl(`/thumb/preset/paper/${p.id}`, pg)} alt={p.display_name} loading="lazy" />
                    ) : snapshot.filmThumbOrigGen > 0 ? (
                      <img
                        src={protocolUrl("/film-thumb-orig", snapshot.filmThumbOrigGen)}
                        alt=""
                        style={{ opacity: 0.42, filter: p.is_bw ? "grayscale(1)" : undefined }}
                      />
                    ) : null}
                  </div>
                  <span className="film-tile-name">
                    {p.display_name.replace(/^(Kodak|Fujifilm|Fuji|Ilford|Agfa)\s+/i, "").trim()}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
        {toningPresets.length > 0 && (
          <div style={{ display: "flex", flexDirection: "column", gap: 5, marginTop: 2 }}>
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>{t("film.toning", "Dunkelkammer-Tonung")}</span>
            <div className="chip-row">
              {toningPresets.map((tp) => {
                const active = tp.id === "off"
                  ? !recipe.darkroom_toning.active
                  : recipe.darkroom_toning.active && recipe.darkroom_toning.preset_id === tp.id;
                return (
                  <button
                    key={tp.id}
                    type="button"
                    className={`mini-chip ${active ? "is-active" : ""}`}
                    onClick={() =>
                      updateRecipe((r) => {
                        r.darkroom_toning = {
                          ...tp.params,
                          shadow_tint: [...tp.params.shadow_tint] as [number, number, number],
                          highlight_tint: [...tp.params.highlight_tint] as [number, number, number],
                        };
                      }, true)
                    }
                    title={t(`catalog.toning.${tp.id}.desc`, tp.description)}
                  >
                    {t(`catalog.toning.${tp.id}.label`, tp.label)}
                  </button>
                );
              })}
            </div>
            {recipe.darkroom_toning.active && (
              <SliderRow
                label={t("lut.strength", "Stärke")}
                value={recipe.darkroom_toning.strength * 100}
                min={0}
                max={100}
                step={1}
                defaultValue={65}
                format={(v) => `${Math.round(v)}%`}
                onChange={(v) => updateRecipe((r) => { r.darkroom_toning.strength = v / 100; })}
                onCommit={(v) => updateRecipe((r) => { r.darkroom_toning.strength = v / 100; }, true)}
              />
            )}
          </div>
        )}
        <SliderRow
          label={t("film.print_exp", "Print-Bel.")}
          value={recipe.runtime.enlarger.print_exposure}
          min={0.3}
          max={2.2}
          step={0.02}
          defaultValue={1.0}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.print_exposure = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.print_exposure = v; }, true)}
        />
        <SliderRow
          label={t("film.y_filter", "Gelbfilter (Y)")}
          value={recipe.runtime.enlarger.y_filter_shift}
          min={-40}
          max={40}
          step={1}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_shift = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.y_filter_shift = v; }, true)}
        />
        <SliderRow
          label={t("film.m_filter", "Magentafilter (M)")}
          value={recipe.runtime.enlarger.m_filter_shift}
          min={-40}
          max={40}
          step={1}
          defaultValue={0}
          format={(v) => `${v >= 0 ? "+" : ""}${Math.round(v)}`}
          onChange={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_shift = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.enlarger.m_filter_shift = v; }, true)}
        />
        <ToggleRow
          label={t("film.dir_couplers", "DIR-Kuppler")}
          checked={recipe.runtime.film_render.dir_couplers.active}
          small
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.active = v; }, true)}
        />
        <SliderRow
          label={t("film.dir_amount", "DIR-Stärke")}
          value={recipe.runtime.film_render.dir_couplers.amount}
          min={0}
          max={2}
          step={0.05}
          defaultValue={1.0}
          onChange={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.amount = v; })}
          onCommit={(v) => updateRecipe((r) => { r.runtime.film_render.dir_couplers.amount = v; }, true)}
        />
      </SubSection>

      <SubSection title={t("film.section_looks", "Starter-Looks & Presets")}>
        <div className="chip-row">
          {starterLooks.slice(0, 8).map((lk) => (
            <button key={lk.id} type="button" className="mini-chip" onClick={() => onApplyStarterLook(lk.id)}>
              {lk.label}
            </button>
          ))}
        </div>
        {snapshot.presets.length > 0 && (
          <div className="chip-row" style={{ marginTop: 4 }}>
            {snapshot.presets.map((pr) => (
              <button
                key={pr.id}
                type="button"
                className={`mini-chip ${snapshot.selectedPresetId === pr.id ? "is-active" : ""}`}
                onClick={() => onLoadPreset(pr.id)}
              >
                {pr.name}
              </button>
            ))}
          </div>
        )}
        <div style={{ display: "flex", gap: 5, marginTop: 4 }}>
          <input
            type="text"
            className="search-input"
            style={{ paddingLeft: 8 }}
            placeholder={t("preset.name_placeholder", "Preset-Name…")}
            value={presetName}
            onChange={(e) => setPresetName(e.target.value)}
          />
          <button
            type="button"
            className="mini-chip is-active"
            onClick={() => {
              onSavePreset(presetName);
              setPresetName("");
            }}
          >
            {t("common.save", "Speichern")}
          </button>
        </div>
      </SubSection>
    </ModuleAccordion>
  );
}
