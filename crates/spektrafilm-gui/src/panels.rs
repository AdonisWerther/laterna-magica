use egui::Ui;

use crate::state::StudioAppState;
use crate::tabs;

pub enum PanelAction {
    None,
    ImportLutDialog,
    ImportPresetBundleDialog,
    ExportPresetBundleDialog,
    OpenS9LutExportDialog,
    ImportSpektrafilmJsonDialog,
    ImportSpektrafilmZipDialog,
    ImportSpektrafilmDirDialog,
    CheckGithubRelease,
    InstallGithubRelease,
    RollbackSpektrafilmOverlay,
    ResetSpektrafilmOverlay,
    CheckAppUpdate,
    DownloadAppUpdate,
    CancelAppUpdateDownload,
    ApplyAppUpdateAndRestart,
    OpenAppReleaseInBrowser,
    LoadDepthMapDialog,
    ClearDepthMap,
    LoadReferenceImageDialog,
    RerunReferenceMatch,
    SaveMatchPreset,
    LoadSecondExposureDialog,
    ClearSecondExposure,
    OpenVideoDialog,
    OpenVideoExportDialog,
    SwitchToPhotoMode,
    SwitchToVideoMode,
}

/// Entry point for the modular right studio inspector panel.
pub fn show_right_panel(ui: &mut Ui, state: &mut StudioAppState) -> PanelAction {
    tabs::show_studio_inspector(ui, state)
}
