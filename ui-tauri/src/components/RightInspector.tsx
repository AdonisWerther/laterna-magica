import type { Translator } from "../lib/i18n";
import type {
  BootstrapPayload,
  CropAspectPreset,
  CropOrientation,
  HistogramData,
  LutColorSpace,
  LutFileFormat,
  ModuleId,
  ReferenceTransferControls,
  StudioRecipe,
  TemporalParams,
  UiSnapshot,
  WorkingColorSpace,
} from "../types";
import { Histogram } from "./Histogram";
import { DoubleModule } from "./modules/DoubleModule";
import { FilmModule } from "./modules/FilmModule";
import { FrameModule } from "./modules/FrameModule";
import { GrainModule } from "./modules/GrainModule";
import { LutModule } from "./modules/LutModule";
import { MatchModule } from "./modules/MatchModule";
import { OpticsModule } from "./modules/OpticsModule";
import { ScanDefectsModule } from "./modules/ScanDefectsModule";
import { VideoModule } from "./modules/VideoModule";

interface RightInspectorProps {
  boot: BootstrapPayload;
  snapshot: UiSnapshot;
  histogram: HistogramData | null;
  expandedModule: ModuleId | null;
  onToggleModule: (m: ModuleId) => void;
  onSelectFilm: (id: string) => void;
  onCategoryPriority: (cat: string) => void;
  onRequestPresetThumbs: (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") => void;
  onRecipeChange: (next: StudioRecipe, commit?: boolean) => void;
  onTemporalChange: (next: TemporalParams) => void;
  onUpdateVideoState: (patch: {
    frame?: number;
    trimIn?: number;
    trimOut?: number | null;
    previewMaxDim?: number;
  }) => void;
  onResetModule: (m: ModuleId) => void;
  onApplyStarterLook: (id: string) => void;
  onLoadPreset: (id: string) => void;
  onSavePreset: (name: string) => void;
  onLoadDepthMap: () => void;
  onEstimateAutoDepth: () => void;
  onClearDepthMap: () => void;
  showDepthOverlay: boolean;
  onToggleDepthOverlay: (v: boolean) => void;
  onFocusPick: (x: number, y: number) => void;
  onLoadRef: () => void;
  onRerunMatch: () => void;
  onClearMatch: () => void;
  onApplyMatchCandidate: (idx: number) => void;
  onUpdateMatchControls: (c: ReferenceTransferControls) => void;
  onToggleRefGrade: () => void;
  onClearRefGrade: () => void;
  onJumpToLut: () => void;
  onLoadSecondExp: () => void;
  onClearSecondExp: () => void;
  onRotate: (dir: "ccw" | "cw" | "180" | "reset") => void;
  onToggleCrop: () => void;
  onResetCrop: () => void;
  onCropPreset: (aspect: CropAspectPreset, orient: CropOrientation) => void;
  cropOrientation: CropOrientation;
  onFlipCropOrientation: () => void;
  onImportLut: () => void;
  onExportLut: (space: LutColorSpace, outputSpace: WorkingColorSpace, size: number, format: LutFileFormat) => void;
  t: Translator;
}

export function RightInspector(props: RightInspectorProps) {
  const { boot, snapshot, histogram, expandedModule, onToggleModule, t } = props;

  return (
    <aside className="glass-panel inspector-dock" aria-label="Inspector">
      <Histogram data={histogram} />

      <div className="modules-list thin-scroll">
        <FilmModule
          expanded={expandedModule === "film"}
          onToggleExpand={() => onToggleModule("film")}
          snapshot={snapshot}
          filmFormats={boot.filmFormats}
          starterLooks={boot.starterLooks}
          toningPresets={boot.toningPresets}
          onSelectFilm={props.onSelectFilm}
          onCategoryPriority={props.onCategoryPriority}
          onRequestPresetThumbs={props.onRequestPresetThumbs}
          onRecipeChange={props.onRecipeChange}
          onReset={() => props.onResetModule("film")}
          onApplyStarterLook={props.onApplyStarterLook}
          onLoadPreset={props.onLoadPreset}
          onSavePreset={props.onSavePreset}
          onClearRefGrade={props.onClearRefGrade}
          t={t}
        />

        <OpticsModule
          expanded={expandedModule === "optics"}
          onToggleExpand={() => onToggleModule("optics")}
          snapshot={snapshot}
          bokehPresets={boot.bokehPresets}
          caPresets={boot.caPresets}
          onRecipeChange={props.onRecipeChange}
          onReset={() => props.onResetModule("optics")}
          onLoadDepthMap={props.onLoadDepthMap}
          onEstimateAutoDepth={props.onEstimateAutoDepth}
          onClearDepthMap={props.onClearDepthMap}
          showDepthOverlay={props.showDepthOverlay}
          onToggleDepthOverlay={props.onToggleDepthOverlay}
          onFocusPick={props.onFocusPick}
          t={t}
        />

        <GrainModule
          expanded={expandedModule === "grain"}
          onToggleExpand={() => onToggleModule("grain")}
          recipe={snapshot.recipe}
          halationPresets={boot.halationPresets}
          onRecipeChange={props.onRecipeChange}
          onReset={() => props.onResetModule("grain")}
          t={t}
        />

        <MatchModule
          expanded={expandedModule === "match"}
          onToggleExpand={() => onToggleModule("match")}
          snapshot={snapshot}
          onLoadRef={props.onLoadRef}
          onRerun={props.onRerunMatch}
          onClear={props.onClearMatch}
          onApplyCandidate={props.onApplyMatchCandidate}
          onUpdateControls={props.onUpdateMatchControls}
          onToggleGrade={props.onToggleRefGrade}
          onSavePreset={props.onSavePreset}
          onJumpToLut={props.onJumpToLut}
          onReset={() => props.onResetModule("match")}
          t={t}
        />

        <DoubleModule
          expanded={expandedModule === "double"}
          onToggleExpand={() => onToggleModule("double")}
          snapshot={snapshot}
          presets={boot.doubleExposurePresets}
          onRecipeChange={props.onRecipeChange}
          onLoadSecond={props.onLoadSecondExp}
          onClearSecond={props.onClearSecondExp}
          onReset={() => props.onResetModule("double")}
          t={t}
        />

        <FrameModule
          expanded={expandedModule === "frame"}
          onToggleExpand={() => onToggleModule("frame")}
          recipe={snapshot.recipe}
          framePresets={boot.framePresets}
          cropAspects={boot.cropAspects}
          cropMode={snapshot.cropMode}
          cropOrientation={props.cropOrientation}
          onRecipeChange={props.onRecipeChange}
          onRotate={props.onRotate}
          onToggleCrop={props.onToggleCrop}
          onResetCrop={props.onResetCrop}
          onCropPreset={props.onCropPreset}
          onFlipCropOrientation={props.onFlipCropOrientation}
          onReset={() => props.onResetModule("frame")}
          t={t}
        />

        <VideoModule
          expanded={expandedModule === "video"}
          onToggleExpand={() => onToggleModule("video")}
          snapshot={snapshot}
          onRecipeChange={props.onRecipeChange}
          onTemporalChange={props.onTemporalChange}
          onUpdateVideoState={props.onUpdateVideoState}
          onReset={() => props.onResetModule("video")}
          t={t}
        />

        <ScanDefectsModule
          expanded={expandedModule === "scan_defects"}
          onToggleExpand={() => onToggleModule("scan_defects")}
          snapshot={snapshot}
          scannerPresets={boot.scannerPresets}
          lightLeakPresets={boot.lightLeakPresets}
          scratchPresets={boot.scratchPresets}
          texturePresets={boot.texturePresets}
          onRequestPresetThumbs={props.onRequestPresetThumbs}
          onRecipeChange={props.onRecipeChange}
          onReset={() => props.onResetModule("scan_defects")}
          t={t}
        />

        <LutModule
          expanded={expandedModule === "lut"}
          onToggleExpand={() => onToggleModule("lut")}
          snapshot={snapshot}
          onRecipeChange={props.onRecipeChange}
          onImportLut={props.onImportLut}
          onExportLut={props.onExportLut}
          onReset={() => props.onResetModule("lut")}
          t={t}
        />
      </div>
    </aside>
  );
}
