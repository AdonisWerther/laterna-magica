import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, events, protocolUrl } from "./lib/tauri";
import { createTranslator } from "./lib/i18n";
import type {
  AppTab,
  BootstrapPayload,
  CropOrientation,
  CropParams,
  FrameRgba,
  HistogramData,
  ModuleId,
  StudioRecipe,
  UiPrefs,
  UiSnapshot,
} from "./types";
import { AppUpdateModal } from "./components/AppUpdateModal";
import { CanvasStage } from "./components/CanvasStage";
import { CatalogView } from "./components/CatalogView";
import { CloseConfirmModal } from "./components/CloseConfirmModal";
import { ExportView } from "./components/ExportView";
import { Filmstrip } from "./components/Filmstrip";
import { RightInspector } from "./components/RightInspector";
import { SettingsModal } from "./components/SettingsModal";
import { TopBar } from "./components/TopBar";
import { VideoTransportBar } from "./components/VideoTransportBar";

export default function App() {
  const [boot, setBoot] = useState<BootstrapPayload | null>(null);
  const [snapshot, setSnapshot] = useState<UiSnapshot | null>(null);
  const [dict, setDict] = useState<Record<string, string>>({});
  const [tab, setTab] = useState<AppTab>("develop");
  const [expandedModule, setExpandedModule] = useState<ModuleId | null>("film");
  const [processedFrame, setProcessedFrame] = useState<FrameRgba | null>(null);
  const [originalFrame, setOriginalFrame] = useState<FrameRgba | null>(null);
  const [histogram, setHistogram] = useState<HistogramData | null>(null);
  const [splitEnabled, setSplitEnabled] = useState(true);
  const [splitPos, setSplitPos] = useState(0.5);
  const [holdOriginal, setHoldOriginal] = useState(false);
  const [zoom, setZoom] = useState(0);
  const [cropDraft, setCropDraft] = useState<CropParams>({
    active: false,
    x0: 0,
    y0: 0,
    x1: 1,
    y1: 1,
    aspect: "free",
    orientation: "landscape",
  });
  const [cropOrientation, setCropOrientation] = useState<CropOrientation>("landscape");
  const [showSettings, setShowSettings] = useState(false);
  const [showCloseConfirm, setShowCloseConfirm] = useState(false);
  const [showUpdateModal, setShowUpdateModal] = useState(false);
  const [showDepthOverlay, setShowDepthOverlay] = useState(false);

  const lastOrigGenRef = useRef(0);
  const fetchProcBusyRef = useRef(false);
  const fetchProcPendingRef = useRef(false);

  const t = useMemo(() => createTranslator(dict), [dict]);

  const loadProcessedFrame = useCallback(async () => {
    if (fetchProcBusyRef.current) {
      fetchProcPendingRef.current = true;
      return;
    }
    fetchProcBusyRef.current = true;
    try {
      const f = await api.fetchFrameRgba("processed");
      if (f) setProcessedFrame(f);
    } finally {
      fetchProcBusyRef.current = false;
      if (fetchProcPendingRef.current) {
        fetchProcPendingRef.current = false;
        void loadProcessedFrame();
      }
    }
  }, []);

  const loadOriginalFrame = useCallback(async () => {
    const f = await api.fetchFrameRgba("original");
    if (f) setOriginalFrame(f);
  }, []);

  const applyPrefsCss = useCallback((prefs: UiPrefs) => {
    const root = document.documentElement;
    root.style.setProperty("--glass-opacity", String(Math.min(0.96, Math.max(0.35, prefs.glass_opacity))));
    const ambient = prefs.ambient_bg_opacity > 0.001 ? Math.max(0.08, prefs.ambient_bg_opacity) : 0;
    root.style.setProperty("--ambient-opacity", String(ambient));
  }, []);

  // Bootstrap + Tauri event listeners
  useEffect(() => {
    let alive = true;
    const unlisteners: (() => void)[] = [];

    (async () => {
      // Subscribe to events BEFORE bootstrapping so zero initial preview-ready/histogram events are missed
      unlisteners.push(
        await events.onSnapshot((s) => {
          if (!alive) return;
          setSnapshot(s);
          applyPrefsCss(s.prefs);
          if (s.lastHistogram) setHistogram(s.lastHistogram);
          if (s.cropMode) {
            setCropDraft(s.cropDraft);
          }
          if (s.processedGen === 0) {
            setProcessedFrame(null);
          }
          if (s.originalGen !== lastOrigGenRef.current) {
            lastOrigGenRef.current = s.originalGen;
            if (s.originalGen > 0) void loadOriginalFrame();
            else setOriginalFrame(null);
          }
          if (s.mediaMode === "video") {
            setSplitEnabled(false);
          }
          if (s.activeSessionId === null) {
            setProcessedFrame(null);
            setOriginalFrame(null);
            setHistogram(null);
          }
        })
      );

      unlisteners.push(
        await events.onPreviewReady((p) => {
          if (!alive) return;
          setHistogram(p.histogram);
          void loadProcessedFrame();
        })
      );

      unlisteners.push(
        await events.onVideoFrameReady((p) => {
          if (!alive) return;
          setHistogram(p.histogram);
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  ambientGen: p.gen,
                  processedGen: p.gen,
                  video: { ...prev.video, frame: p.frame },
                }
              : prev
          );
          void loadProcessedFrame();
        })
      );

      unlisteners.push(
        await events.onFilmThumbReady((p) => {
          if (!alive) return;
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  filmThumbGens: { ...prev.filmThumbGens, [p.profileId]: p.gen },
                }
              : prev
          );
        })
      );

      unlisteners.push(
        await events.onPresetThumbReady((p) => {
          if (!alive) return;
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  presetThumbGens: {
                    ...prev.presetThumbGens,
                    [p.kind]: { ...(prev.presetThumbGens[p.kind] ?? {}), [p.id]: p.gen },
                  },
                }
              : prev
          );
        })
      );

      unlisteners.push(
        await events.onStripThumbReady((p) => {
          if (!alive) return;
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  sessions: prev.sessions.map((s) =>
                    s.id === p.sessionId ? { ...s, hasThumb: true, thumbGen: p.gen } : s
                  ),
                }
              : prev
          );
        })
      );

      unlisteners.push(
        await events.onPlaybackState((p) => {
          if (!alive) return;
          setSnapshot((prev) => (prev ? { ...prev, video: { ...prev.video, playing: p.playing } } : prev));
        })
      );

      unlisteners.push(
        await events.onRequestCloseConfirm(() => {
          if (alive) setShowCloseConfirm(true);
        })
      );

      unlisteners.push(
        await events.onStateChanged(async () => {
          const s = await api.getSnapshot();
          if (alive) setSnapshot(s);
        })
      );

      const b = await api.bootstrap();
      if (!alive) return;
      setBoot(b);
      setSnapshot(b.snapshot);
      setDict(b.translations);
      applyPrefsCss(b.snapshot.prefs);
      if (b.snapshot.lastHistogram) setHistogram(b.snapshot.lastHistogram);
      if (b.snapshot.originalGen > 0) {
        lastOrigGenRef.current = b.snapshot.originalGen;
        void loadOriginalFrame();
      }
      if (b.snapshot.processedGen > 0) {
        void loadProcessedFrame();
      }
    })();

    return () => {
      alive = false;
      for (const u of unlisteners) u();
    };
  }, [applyPrefsCss, loadOriginalFrame, loadProcessedFrame]);

  // Keyboard shortcuts
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput = target && (target.tagName === "INPUT" || target.tagName === "SELECT" || target.tagName === "TEXTAREA");
      if (inInput) return;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void api.openMediaDialog();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !e.shiftKey) {
        e.preventDefault();
        void api.undo();
      } else if ((e.ctrlKey || e.metaKey) && (e.key.toLowerCase() === "y" || (e.shiftKey && e.key.toLowerCase() === "z"))) {
        e.preventDefault();
        void api.redo();
      } else if (e.code === "Space" && !e.repeat) {
        e.preventDefault();
        setHoldOriginal(true);
      } else if (e.key === "Escape") {
        setShowSettings(false);
        setShowUpdateModal(false);
        if (snapshot?.cropMode) void api.setCropMode(false);
      }
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space") setHoldOriginal(false);
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [snapshot?.cropMode]);

  const handleTabChange = (nextTab: AppTab) => {
    setTab(nextTab);
    if (nextTab === "match") setExpandedModule("match");
    else if (nextTab === "double") setExpandedModule("double");
    else if (nextTab === "develop" && (expandedModule === "match" || expandedModule === "double")) {
      setExpandedModule("film");
    }
  };

  const handleRecipeChange = useCallback((next: StudioRecipe, commit = false) => {
    setSnapshot((prev) => (prev ? { ...prev, recipe: next } : prev));
    void api.updateRecipe(next, commit);
  }, []);

  const handleRequestPresetThumbs = useCallback(
    (kind: "paper" | "scanner" | "leak" | "scratch" | "texture") => {
      void api.requestPresetThumbs(kind);
    },
    []
  );

  const handleFocusPick = useCallback((x: number, y: number) => {
    void api.pickFocusPoint(x, y);
  }, []);

  if (!boot || !snapshot) {
    return (
      <div style={{ width: "100vw", height: "100vh", background: "#0c0e12", display: "flex", alignItems: "center", justifyContent: "center", color: "rgba(236,239,244,0.62)", fontSize: 13 }}>
        Laterna Magica…
      </div>
    );
  }

  const showWorkspace = tab === "develop" || tab === "match" || tab === "double";

  return (
    <>
      {/* Layer 01: Full-bleed blurred ambient photo backdrop */}
      <div className="ambient-layer" aria-hidden="true">
        {snapshot.ambientGen > 0 && (
          <img
            src={protocolUrl("/ambient", snapshot.ambientGen)}
            alt=""
            className="ambient-img"
            draggable={false}
          />
        )}
      </div>
      <div className="ambient-vignette" aria-hidden="true" />

      <div className="app-shell">
        <TopBar
          tab={tab}
          onTabChange={handleTabChange}
          snapshot={snapshot}
          t={t}
          onExportClick={() => {
            if (snapshot.mediaMode === "video") void api.exportVideoDialog();
            else void api.exportPhotoDialog();
          }}
          onSyncBatchClick={() => void api.syncActiveLookToBatch()}
          onOpenSettings={() => setShowSettings(true)}
          onOpenUpdate={() => setShowUpdateModal(true)}
        />

        {tab === "catalog" && (
          <CatalogView
            snapshot={snapshot}
            onActivate={(id) => {
              void api.activateSession(id);
              setTab("develop");
            }}
            onClose={(id) => void api.closeSession(id)}
            onToggleBatch={(id, shift) => void api.toggleBatchSelect(id, shift)}
            onSelectAll={() => void api.selectAllSessions()}
            onClearBatch={() => void api.clearBatchSelection()}
            onOpenMedia={() => void api.openMediaDialog()}
            onOpenFolder={() => void api.openFolderDialog()}
            t={t}
          />
        )}

        {tab === "export" && (
          <ExportView
            snapshot={snapshot}
            onRecipeChange={handleRecipeChange}
            onVideoExportConfig={(patch) => void api.updateVideoState(patch)}
            onExportActive={() => {
              if (snapshot.mediaMode === "video") void api.exportVideoDialog();
              else void api.exportPhotoDialog();
            }}
            onExportBatch={() => void api.exportSelectedBatchDialog()}
            onCancelExport={() => void api.cancelExport()}
            onOpenMedia={() => void api.openMediaDialog()}
            t={t}
          />
        )}

        {showWorkspace && (
          <main className="workspace-body">
            <div className="left-column">
              <CanvasStage
                snapshot={snapshot}
                processedFrame={processedFrame}
                originalFrame={originalFrame}
                splitEnabled={
                  splitEnabled &&
                  snapshot.mediaMode !== "video" &&
                  Boolean(
                    originalFrame &&
                      processedFrame &&
                      originalFrame.width === processedFrame.width &&
                      originalFrame.height === processedFrame.height
                  )
                }
                splitPos={splitPos}
                onSplitPosChange={setSplitPos}
                holdOriginal={holdOriginal}
                zoom={zoom}
                onZoomChange={setZoom}
                showFocusOverlay={expandedModule === "optics"}
                showDepthOverlay={showDepthOverlay}
                onFocusPick={handleFocusPick}
                cropDraft={cropDraft}
                onCropDraftChange={setCropDraft}
                onApplyCrop={(c) => void api.applyCrop(c)}
                onCancelCrop={() => void api.setCropMode(false)}
                onResetCrop={() => void api.resetCrop()}
                onOpenMedia={() => void api.openMediaDialog()}
                t={t}
              />

              {snapshot.mediaMode === "video" && snapshot.video.info && (
                <VideoTransportBar
                  video={snapshot.video}
                  onTogglePlay={() => void api.videoTogglePlayback()}
                  onSeek={(frame) => void api.updateVideoState({ frame })}
                  onToggleLoop={() => void api.updateVideoState({ loopEnabled: !snapshot.video.loopEnabled })}
                />
              )}

              {snapshot.prefs.show_filmstrip && (
                <Filmstrip
                  snapshot={snapshot}
                  zoom={zoom}
                  onZoomChange={setZoom}
                  splitEnabled={
                  splitEnabled &&
                  snapshot.mediaMode !== "video" &&
                  Boolean(
                    originalFrame &&
                      processedFrame &&
                      originalFrame.width === processedFrame.width &&
                      originalFrame.height === processedFrame.height
                  )
                }
                  onToggleSplit={() => setSplitEnabled(!splitEnabled)}
                  holdOriginal={holdOriginal}
                  onHoldOriginalChange={setHoldOriginal}
                  onActivateSession={(id) => void api.activateSession(id)}
                  onCloseSession={(id) => void api.closeSession(id)}
                  onToggleBatch={(id, shift) => void api.toggleBatchSelect(id, shift)}
                  onClearBatch={() => void api.clearBatchSelection()}
                  onSyncBatch={() => void api.syncActiveLookToBatch()}
                  onSetRating={(id, r) => void api.setSessionMeta(id, r, undefined)}
                  onToggleFlag={(id, f) => void api.setSessionMeta(id, undefined, f)}
                  onUndo={() => void api.undo()}
                  onRedo={() => void api.redo()}
                  onRotate={(dir) => void api.rotate90(dir)}
                  onToggleCrop={() => void api.setCropMode(!snapshot.cropMode)}
                  onOpenMedia={() => void api.openMediaDialog()}
                  t={t}
                />
              )}
            </div>

            <RightInspector
              boot={boot}
              snapshot={snapshot}
              histogram={histogram}
              expandedModule={expandedModule}
              onToggleModule={(m) => setExpandedModule((cur) => (cur === m ? null : m))}
              onSelectFilm={(id) => void api.selectFilmProfile(id)}
              onCategoryPriority={(cat) => void api.setFilmCategoryPriority(cat)}
              onRequestPresetThumbs={handleRequestPresetThumbs}
              onRecipeChange={handleRecipeChange}
              onTemporalChange={(temporal) => void api.updateVideoState({ temporal })}
              onUpdateVideoState={(patch) => void api.updateVideoState(patch)}
              onResetModule={(m) => void api.resetModule(m)}
              onApplyStarterLook={(id) => void api.applyStarterLook(id)}
              onLoadPreset={(id) => void api.loadPreset(id)}
              onSavePreset={(name) => void api.savePreset(name)}
              onLoadDepthMap={() => void api.loadDepthMapDialog()}
              onEstimateAutoDepth={() => void api.estimateAutoDepth()}
              onClearDepthMap={() => {
                setShowDepthOverlay(false);
                void api.clearDepthMap();
              }}
              showDepthOverlay={showDepthOverlay}
              onToggleDepthOverlay={setShowDepthOverlay}
              onFocusPick={handleFocusPick}
              onLoadRef={() => void api.loadReferenceImageDialog()}
              onRerunMatch={() => void api.rerunReferenceMatch()}
              onClearMatch={() => void api.clearReferenceMatch()}
              onApplyMatchCandidate={(idx) => void api.applyMatchCandidate(idx)}
              onUpdateMatchControls={(c) => void api.updateReferenceControls(c)}
              onToggleRefGrade={() => {
                if (snapshot.recipe.reference_grade.active) void api.clearReferenceGrade();
                else if (snapshot.selectedMatchIndex !== null) void api.applyMatchCandidate(snapshot.selectedMatchIndex);
              }}
              onClearRefGrade={() => void api.clearReferenceGrade()}
              onJumpToLut={() => setExpandedModule("lut")}
              onLoadSecondExp={() => void api.loadSecondExposureDialog()}
              onClearSecondExp={() => void api.clearSecondExposure()}
              onRotate={(dir) => void api.rotate90(dir)}
              onToggleCrop={() => void api.setCropMode(!snapshot.cropMode)}
              onResetCrop={() => void api.resetCrop()}
              onCropPreset={(aspect, orient) => void api.setCropPreset(aspect, orient)}
              cropOrientation={cropOrientation}
              onFlipCropOrientation={() => setCropOrientation((o) => (o === "landscape" ? "portrait" : "landscape"))}
              onImportLut={() => void api.importLutDialog()}
              onExportLut={(space, outSpace, size, format) =>
                void api.exportLutDialog(space, outSpace, size, format)
              }
              t={t}
            />
          </main>
        )}

        {showSettings && (
          <SettingsModal
            version={boot.version}
            snapshot={snapshot}
            onClose={() => setShowSettings(false)}
            onLanguageChange={async (lang) => {
              const newDict = await api.setLanguage(lang);
              setDict(newDict);
            }}
            onPrefsChange={(prefs) => {
              applyPrefsCss(prefs);
              void api.updateUiPrefs(prefs);
            }}
            onCheckAppUpdate={() => void api.checkAppUpdate()}
            onOpenUpdateModal={() => {
              setShowSettings(false);
              setShowUpdateModal(true);
            }}
            onCheckProfileUpdate={() => void api.checkProfileUpdate()}
            onInstallProfileUpdate={() => void api.installProfileUpdate()}
            onRollbackProfiles={() => void api.rollbackProfileOverlay()}
            onResetProfiles={() => void api.resetProfileOverlay()}
            onImportProfile={(kind) => void api.importProfileDialog(kind)}
            t={t}
          />
        )}

        {showCloseConfirm && (
          <CloseConfirmModal
            exporting={snapshot.exporting}
            onSaveAndQuit={() => void api.confirmCloseDecision("save_and_quit")}
            onDiscardAndQuit={() => void api.confirmCloseDecision("discard_and_quit")}
            onCancel={() => setShowCloseConfirm(false)}
            t={t}
          />
        )}

        {showUpdateModal && (
          <AppUpdateModal
            update={snapshot.appUpdate}
            onDownload={() => void api.downloadAppUpdate()}
            onCancelDownload={() => void api.cancelAppUpdate()}
            onApplyRestart={() => void api.applyAppUpdateAndRestart()}
            onOpenRelease={(url) => void api.openExternalUrl(url)}
            onClose={() => setShowUpdateModal(false)}
            t={t}
          />
        )}
      </div>
    </>
  );
}
