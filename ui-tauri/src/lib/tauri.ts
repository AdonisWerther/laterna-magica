import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppLanguage,
  BootstrapPayload,
  CropAspectPreset,
  CropOrientation,
  CropParams,
  FrameRgba,
  HistogramData,
  LutColorSpace,
  LutFileFormat,
  ReferenceTransferControls,
  StudioRecipe,
  TemporalParams,
  UiPrefs,
  UiSnapshot,
  WorkingColorSpace,
} from "../types";

const IS_WINDOWS =
  typeof navigator !== "undefined" && /Windows/i.test(navigator.userAgent);

export const protocolUrl = (path: string, gen?: number): string => {
  const clean = path.startsWith("/") ? path : `/${path}`;
  const base = IS_WINDOWS
    ? `http://laterna.localhost${clean}`
    : `laterna://localhost${clean}`;
  return gen !== undefined ? `${base}?g=${gen}` : base;
};

export const api = {
  bootstrap: () => invoke<BootstrapPayload>("bootstrap_state"),
  getSnapshot: () => invoke<UiSnapshot>("get_snapshot"),
  fetchFrameRgba: async (kind: "processed" | "original"): Promise<FrameRgba | null> => {
    const raw = await invoke<ArrayBuffer>("get_frame_rgba", { kind });
    if (!raw || raw.byteLength < 8) return null;
    const dv = new DataView(raw);
    const width = dv.getUint32(0, true);
    const height = dv.getUint32(4, true);
    const expected = width * height * 4;
    if (width === 0 || height === 0 || raw.byteLength < 8 + expected) return null;
    return { width, height, data: new Uint8ClampedArray(raw, 8, expected) };
  },
  setLanguage: (language: AppLanguage) => invoke<Record<string, string>>("set_language", { language }),
  updateUiPrefs: (prefs: UiPrefs) => invoke<void>("update_ui_prefs", { prefs }),
  openMediaDialog: () => invoke<void>("open_media_dialog"),
  openFolderDialog: () => invoke<void>("open_folder_dialog"),
  activateSession: (sessionId: number) => invoke<void>("activate_session", { sessionId }),
  closeSession: (sessionId: number) => invoke<void>("close_session", { sessionId }),
  setSessionMeta: (sessionId: number, rating?: number, flagged?: boolean) =>
    invoke<void>("set_session_meta", { sessionId, rating: rating ?? null, flagged: flagged ?? null }),
  toggleBatchSelect: (sessionId: number, shiftRange: boolean) =>
    invoke<void>("toggle_batch_select", { sessionId, shiftRange }),
  selectAllSessions: () => invoke<void>("select_all_sessions"),
  clearBatchSelection: () => invoke<void>("clear_batch_selection"),
  syncActiveLookToBatch: () => invoke<number>("sync_active_look_to_batch"),
  updateRecipe: (recipe: StudioRecipe, commitUndo = true) =>
    invoke<void>("update_recipe", { recipe, commitUndo }),
  selectFilmProfile: (profileId: string) => invoke<void>("select_film_profile", { profileId }),
  undo: () => invoke<void>("undo"),
  redo: () => invoke<void>("redo"),
  resetModule: (module: string) => invoke<void>("reset_module", { module }),
  rotate90: (direction: "cw" | "ccw" | "180" | "reset") => invoke<void>("rotate_90", { direction }),
  setCropMode: (enabled: boolean) => invoke<void>("set_crop_mode", { enabled }),
  setCropPreset: (aspect: CropAspectPreset, orientation: CropOrientation) =>
    invoke<void>("set_crop_preset", { aspect, orientation }),
  applyCrop: (crop: CropParams) => invoke<void>("apply_crop", { crop }),
  resetCrop: () => invoke<void>("reset_crop"),
  applyStarterLook: (lookId: string) => invoke<void>("apply_starter_look", { lookId }),
  savePreset: (name: string) => invoke<void>("save_preset", { name }),
  loadPreset: (presetId: string) => invoke<void>("load_preset", { presetId }),
  importLutDialog: () => invoke<void>("import_lut_dialog"),
  exportLutDialog: (
    space: LutColorSpace,
    outputSpace: WorkingColorSpace,
    size: number,
    format: LutFileFormat
  ) => invoke<void>("export_lut_dialog", { space, outputSpace, size, format }),
  exportS9LutDialog: (space: LutColorSpace, size: number) =>
    invoke<void>("export_s9_lut_dialog", { space, size }),
  loadDepthMapDialog: () => invoke<void>("load_depth_map_dialog"),
  estimateAutoDepth: () => invoke<void>("estimate_auto_depth"),
  pickFocusPoint: (x: number, y: number) => invoke<void>("pick_focus_point", { x, y }),
  requestPresetThumbs: (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") =>
    invoke<void>("request_preset_thumbs", { kind }),
  clearDepthMap: () => invoke<void>("clear_depth_map"),
  loadReferenceImageDialog: () => invoke<void>("load_reference_image_dialog"),
  rerunReferenceMatch: () => invoke<void>("rerun_reference_match"),
  applyMatchCandidate: (index: number) => invoke<void>("apply_match_candidate", { index }),
  updateReferenceControls: (controls: ReferenceTransferControls) =>
    invoke<void>("update_reference_controls", { controls }),
  clearReferenceGrade: () => invoke<void>("clear_reference_grade"),
  clearReferenceMatch: () => invoke<void>("clear_reference_match"),
  loadSecondExposureDialog: () => invoke<void>("load_second_exposure_dialog"),
  clearSecondExposure: () => invoke<void>("clear_second_exposure"),
  updateVideoState: (payload: {
    frame?: number;
    trimIn?: number;
    trimOut?: number | null;
    temporal?: TemporalParams;
    previewMaxDim?: number;
    outputMaxDim?: number | null;
    codec?: string;
    crf?: number;
    encoderPreset?: string;
    audioCopy?: boolean;
    parallelEncode?: boolean;
    useHardwareEncoder?: boolean;
    overwrite?: boolean;
    loopEnabled?: boolean;
  }) => invoke<void>("update_video_state", payload),
  videoTogglePlayback: () => invoke<void>("video_toggle_playback"),
  exportPhotoDialog: () => invoke<void>("export_photo_dialog"),
  exportVideoDialog: () => invoke<void>("export_video_dialog"),
  exportSelectedBatchDialog: () => invoke<void>("export_selected_batch_dialog"),
  cancelExport: () => invoke<void>("cancel_export"),
  checkAppUpdate: () => invoke<void>("check_app_update"),
  downloadAppUpdate: () => invoke<void>("download_app_update"),
  cancelAppUpdate: () => invoke<void>("cancel_app_update"),
  applyAppUpdateAndRestart: () => invoke<void>("apply_app_update_and_restart"),
  openExternalUrl: (url: string) => invoke<void>("open_external_url", { url }),
  checkProfileUpdate: () => invoke<void>("check_profile_update"),
  installProfileUpdate: () => invoke<void>("install_profile_update"),
  rollbackProfileOverlay: () => invoke<void>("rollback_profile_overlay"),
  resetProfileOverlay: () => invoke<void>("reset_profile_overlay"),
  importProfileDialog: (kind: "json" | "zip" | "dir") =>
    invoke<void>("import_profile_dialog", { kind }),
  confirmCloseDecision: (decision: "save_and_quit" | "discard_and_quit" | "cancel") =>
    invoke<void>("confirm_close_decision", { decision }),
  setFilmCategoryPriority: (category: string) =>
    invoke<void>("set_film_category_priority", { category }),
};

export interface PreviewReadyPayload {
  gen: number;
  width: number;
  height: number;
  elapsedMs: number;
  backend: string;
  histogram: HistogramData;
}

export interface VideoFrameReadyPayload {
  gen: number;
  frame: number;
  width: number;
  height: number;
  elapsedMs: number;
  backend: string;
  histogram: HistogramData;
}

export interface FilmThumbReadyPayload {
  gen: number;
  profileId: string;
}

export interface PresetThumbReadyPayload {
  kind: string;
  id: string;
  gen: number;
}

export interface StripThumbReadyPayload {
  sessionId: number;
  gen: number;
}

export const events = {
  onSnapshot: (cb: (s: UiSnapshot) => void): Promise<UnlistenFn> =>
    listen<UiSnapshot>("state-snapshot", (e) => cb(e.payload)),
  onStateChanged: (cb: () => void): Promise<UnlistenFn> =>
    listen("state-changed", () => cb()),
  onPreviewReady: (cb: (p: PreviewReadyPayload) => void): Promise<UnlistenFn> =>
    listen<PreviewReadyPayload>("preview-ready", (e) => cb(e.payload)),
  onVideoFrameReady: (cb: (p: VideoFrameReadyPayload) => void): Promise<UnlistenFn> =>
    listen<VideoFrameReadyPayload>("video-frame-ready", (e) => cb(e.payload)),
  onFilmThumbReady: (cb: (p: FilmThumbReadyPayload) => void): Promise<UnlistenFn> =>
    listen<FilmThumbReadyPayload>("film-thumb-ready", (e) => cb(e.payload)),
  onPresetThumbReady: (cb: (p: PresetThumbReadyPayload) => void): Promise<UnlistenFn> =>
    listen<PresetThumbReadyPayload>("preset-thumb-ready", (e) => cb(e.payload)),
  onStripThumbReady: (cb: (p: StripThumbReadyPayload) => void): Promise<UnlistenFn> =>
    listen<StripThumbReadyPayload>("strip-thumb-ready", (e) => cb(e.payload)),
  onPlaybackState: (cb: (p: { playing: boolean }) => void): Promise<UnlistenFn> =>
    listen<{ playing: boolean }>("playback-state", (e) => cb(e.payload)),
  onRequestCloseConfirm: (cb: () => void): Promise<UnlistenFn> =>
    listen("request-close-confirm", () => cb()),
};
