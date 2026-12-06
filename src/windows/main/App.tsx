import { useCallback, useEffect, useState } from 'react';
import {
  confirmRisky,
  getCameraDevices,
  getConfig,
  getEngineState,
  listProfiles,
  onCalibrationPoint,
  onCalibrationResult,
  onCameraDevices,
  onCameraEvent,
  onEngineState,
  onSwitchCaptured,
  onSystemAlert,
  onTrackingQuality,
  onVisionPreview,
  pauseEngine,
  quickCorrection,
  quitApp,
  refreshCameraDevices,
  resumeEngine,
  saveConfig,
} from '../../lib/ipc';
import { DEFAULT_CONFIG, type CalibrationMethod, type Config, type ProfileInfo } from '../../lib/schemas';
import { useGazeDeskStore } from '../../lib/stores';
import { getAccessibilityTokens } from '../../lib/theme';
import { CalibrationPanel } from './CalibrationPanel';
import { ProfilesPanel } from './ProfilesPanel';
import { SettingsPanel } from './SettingsPanel';
import { SetupCoachPanel } from './SetupCoachPanel';

type MainTab = 'coach' | 'calibration' | 'settings' | 'profiles';

export function MainApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const config = useGazeDeskStore((s) => s.config);
  const quality = useGazeDeskStore((s) => s.trackingQuality);
  const preview = useGazeDeskStore((s) => s.visionPreview);
  const calibrationPoint = useGazeDeskStore((s) => s.calibrationPoint);
  const calibrationResult = useGazeDeskStore((s) => s.calibrationResult);
  const switchCaptured = useGazeDeskStore((s) => s.switchCaptured);
  const lastAlert = useGazeDeskStore((s) => s.lastAlert);
  const cameraEvent = useGazeDeskStore((s) => s.cameraEvent);
  const cameraDevices = useGazeDeskStore((s) => s.cameraDevices);

  const setConfig = useGazeDeskStore((s) => s.setConfig);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);
  const setTrackingQuality = useGazeDeskStore((s) => s.setTrackingQuality);
  const setVisionPreview = useGazeDeskStore((s) => s.setVisionPreview);
  const setCalibrationPoint = useGazeDeskStore((s) => s.setCalibrationPoint);
  const setCalibrationResult = useGazeDeskStore((s) => s.setCalibrationResult);
  const setSwitchCaptured = useGazeDeskStore((s) => s.setSwitchCaptured);
  const setLastAlert = useGazeDeskStore((s) => s.setLastAlert);
  const setCameraEvent = useGazeDeskStore((s) => s.setCameraEvent);
  const setCameraDevices = useGazeDeskStore((s) => s.setCameraDevices);

  const [tab, setTab] = useState<MainTab>('coach');
  const [previewEnabled, setPreviewEnabled] = useState(true);
  const [showGuide, setShowGuide] = useState(true);
  const [profiles, setProfiles] = useState<ProfileInfo[]>([]);
  const [calibPointsOverride, setCalibPointsOverride] = useState<4 | 9 | 13 | null>(null);
  const [calibModeOverride, setCalibModeOverride] = useState<CalibrationMethod | null>(null);

  const refreshData = useCallback(async () => {
    const [cfg, profs, eng, cams] = await Promise.all([
      getConfig().catch(() => null),
      listProfiles().catch(() => null),
      getEngineState().catch(() => null),
      getCameraDevices().catch(() => null),
    ]);
    if (cfg) setConfig(cfg);
    if (profs) setProfiles(profs);
    if (eng && typeof eng === 'object' && 'paused' in eng) setEngineState(eng);
    if (Array.isArray(cams)) setCameraDevices(cams);
  }, [setCameraDevices, setConfig, setEngineState]);

  useEffect(() => {
    void refreshData();
    const unsubs = [
      onEngineState(setEngineState),
      onTrackingQuality(setTrackingQuality),
      onVisionPreview(setVisionPreview),
      onCalibrationPoint(setCalibrationPoint),
      onCalibrationResult(setCalibrationResult),
      onSwitchCaptured(setSwitchCaptured),
      onSystemAlert(setLastAlert),
      onCameraEvent(setCameraEvent),
      onCameraDevices(setCameraDevices),
    ];
    return () => {
      for (const p of unsubs) {
        void p.then((f) => f());
      }
    };
  }, [
    refreshData,
    setEngineState,
    setTrackingQuality,
    setVisionPreview,
    setCalibrationPoint,
    setCalibrationResult,
    setSwitchCaptured,
    setLastAlert,
    setCameraEvent,
    setCameraDevices,
  ]);

  const effectiveConfig = config ?? DEFAULT_CONFIG;

  const handleChangeCamera = useCallback(
    (nextCamera: Config['camera']) => {
      const nextConfig: Config = { ...effectiveConfig, camera: nextCamera };
      setConfig(nextConfig);
      void saveConfig(nextConfig).catch((err) => {
        setLastAlert({
          level: 'error',
          code: 'CAMERA_CONFIG_SAVE_FAILED',
          message: err instanceof Error ? err.message : String(err),
        });
      });
    },
    [effectiveConfig, setConfig, setLastAlert],
  );
  const tokens = getAccessibilityTokens(
    effectiveConfig.ui.largeMode,
    effectiveConfig.ui.theme,
  );
  const activePoints = calibPointsOverride ?? effectiveConfig.calibration.points;
  const activeCalibMode = calibModeOverride ?? effectiveConfig.calibration.mode;

  return (
    <main
      data-testid="main-root"
      className="min-h-screen p-5 space-y-5"
      style={{
        backgroundColor: tokens.palette.bg,
        color: tokens.palette.text,
        fontSize: tokens.fontSizePx,
      }}
    >
      {/* Header */}
      <header
        className="flex flex-wrap items-center justify-between gap-4 border-b pb-4"
        style={{ borderColor: tokens.palette.border }}
      >
        <div>
          <h1 className="text-2xl font-bold">GazeDesk</h1>
          <p className="text-sm" style={{ color: tokens.palette.muted }}>
            Local-only gaze &amp; adaptive switch control • Profile:{' '}
            <strong>{effectiveConfig.profile}</strong> • Panic Hotkey:{' '}
            <kbd className="rounded border px-1.5 py-0.5 text-xs">
              {effectiveConfig.safety.panicHotkey}
            </kbd>
          </p>
        </div>

        <div className="flex flex-wrap items-center" style={{ gap: tokens.gapPx }}>
          <button
            type="button"
            data-testid="main-toggle-guide-btn"
            onClick={() => setShowGuide((v) => !v)}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surface,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
            className="rounded-xl border px-4 text-sm font-semibold"
          >
            {showGuide ? 'Hide Guide' : 'How to Use'}
          </button>

          <button
            type="button"
            data-testid="main-quick-correction-btn"
            onClick={() => void quickCorrection()}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surface,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
            className="rounded-xl border px-4 text-sm font-semibold"
          >
            Quick 1-Pt Correction
          </button>

          <button
            type="button"
            data-testid="main-pause-btn"
            onClick={() => (engineState.paused ? void resumeEngine() : void pauseEngine())}
            style={{
              minWidth: tokens.minTargetPx * 1.5,
              minHeight: tokens.minTargetPx,
              backgroundColor: engineState.paused ? tokens.palette.success : tokens.palette.warn,
              color: '#020617',
            }}
            className="rounded-xl px-5 font-bold"
          >
            {engineState.paused ? 'Resume' : 'Pause'}
          </button>

          <button
            type="button"
            data-testid="main-exit-btn"
            onClick={() => void quitApp()}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
            className="rounded-xl border px-4 text-sm font-semibold"
          >
            Exit
          </button>
        </div>
      </header>

      {/* First-run Privacy Notice & Quick Guide */}
      {showGuide && (
        <section
          data-testid="privacy-guide-banner"
          className="rounded-xl border p-4 space-y-2"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.accent,
          }}
        >
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 className="text-base font-bold">Privacy-First Local Processing &amp; Quick Start</h2>
              <p className="mt-1 text-sm" style={{ color: tokens.palette.muted }}>
                Camera frames and facial landmarks are processed 100% locally in memory —
                no raw video is ever saved to disk or sent over any network. Press{' '}
                <strong>{effectiveConfig.safety.panicHotkey}</strong> anytime for instant OS-level
                pause &amp; release.
              </p>
            </div>
            <button
              type="button"
              onClick={() => setShowGuide(false)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: 44,
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-3 text-xs font-semibold"
            >
              Dismiss
            </button>
          </div>
          <div className="grid gap-2 pt-1 text-xs sm:grid-cols-2 lg:grid-cols-4">
            <div className="rounded-lg border p-2.5" style={{ borderColor: tokens.palette.border }}>
              <strong>1. Setup Coach:</strong> Check your webcam preview below until Tracking Quality
              is &ge;75%.
            </div>
            <div className="rounded-lg border p-2.5" style={{ borderColor: tokens.palette.border }}>
              <strong>2. Calibrate:</strong> Open{' '}
              <button
                type="button"
                onClick={() => setTab('calibration')}
                className="underline font-semibold"
              >
                Calibration &amp; Heatmap
              </button>{' '}
              and click <strong>Start Calibration</strong> (look at each shrinking dot; Esc cancels).
            </div>
            <div className="rounded-lg border p-2.5" style={{ borderColor: tokens.palette.border }}>
              <strong>3. Start Control:</strong> Click <strong>Resume</strong> (top-right). Dwell
              ~0.9s on a target or press Switch A/B to click &amp; switch modes.
            </div>
            <div className="rounded-lg border p-2.5" style={{ borderColor: tokens.palette.border }}>
              <strong>4. Pause Anytime:</strong> Click <strong>Pause</strong> or press{' '}
              <strong>{effectiveConfig.safety.panicHotkey}</strong> to freeze &amp; release all
              inputs.
            </div>
          </div>
        </section>
      )}

      {/* Risky confirmation & System alert banners */}
      {engineState.riskyPending && (
        <div
          data-testid="main-risky-prompt"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border-2 p-3"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.warn,
          }}
        >
          <span className="text-sm font-semibold">
            Confirm risky target <strong>{engineState.riskyPending}</strong>?
          </span>
          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => void confirmRisky(true)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.warn,
                color: '#020617',
              }}
              className="rounded-lg px-4 font-bold"
            >
              Confirm
            </button>
            <button
              type="button"
              onClick={() => void confirmRisky(false)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-4 font-semibold"
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {lastAlert && (
        <div
          data-testid="main-system-alert"
          className="rounded-xl border px-4 py-2.5 text-sm"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor:
              lastAlert.level === 'error'
                ? tokens.palette.danger
                : lastAlert.level === 'warn'
                  ? tokens.palette.warn
                  : tokens.palette.accent,
          }}
        >
          <strong>[{lastAlert.code}]</strong> {lastAlert.message}
        </div>
      )}

      {/* Live Engine Mirror Summary */}
      <section className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
        <div
          className="rounded-xl border p-3"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <div className="text-xs" style={{ color: tokens.palette.muted }}>
            Click Mode
          </div>
          <div className="mt-1 font-bold uppercase" data-testid="main-mode-value">
            {engineState.mode}
            {engineState.modeLocked ? ' (Locked)' : ''}
          </div>
        </div>

        <div
          className="rounded-xl border p-3"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <div className="text-xs" style={{ color: tokens.palette.muted }}>
            Cursor State
          </div>
          <div className="mt-1 font-bold uppercase" data-testid="main-cursor-value">
            {engineState.paused ? 'PAUSED' : engineState.cursorMode}
          </div>
        </div>

        <div
          className="rounded-xl border p-3"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <div className="text-xs" style={{ color: tokens.palette.muted }}>
            Tracking Quality
          </div>
          <div className="mt-1 font-bold">
            {quality ? `${Math.round(quality.score * 100)}%` : 'Waiting'}
          </div>
        </div>

        <div
          className="rounded-xl border p-3"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <div className="text-xs" style={{ color: tokens.palette.muted }}>
            Gaze Confidence
          </div>
          <div className="mt-1 font-bold">
            {engineState.gazeValid ? `${Math.round(engineState.gazeConfidence * 100)}%` : 'Invalid'}
          </div>
        </div>
      </section>

      {/* Navigation Tabs */}
      <nav className="flex flex-wrap" style={{ gap: tokens.gapPx }} aria-label="GazeDesk sections">
        {(
          [
            { id: 'coach', label: 'Setup Coach' },
            { id: 'calibration', label: 'Calibration & Heatmap' },
            { id: 'settings', label: 'Settings & Switches' },
            { id: 'profiles', label: 'Profiles' },
          ] as const
        ).map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              data-testid={`tab-${item.id}`}
              aria-selected={active}
              onClick={() => setTab(item.id)}
              style={{
                minWidth: tokens.minTargetPx * 1.5,
                minHeight: tokens.minTargetPx,
                backgroundColor: active ? tokens.palette.accent : tokens.palette.surface,
                color: active ? tokens.palette.accentText : tokens.palette.text,
                borderColor: active ? tokens.palette.accent : tokens.palette.border,
              }}
              className="rounded-xl border-2 px-5 font-bold"
            >
              {item.label}
            </button>
          );
        })}
      </nav>

      {tab === 'coach' && (
        <SetupCoachPanel
          tokens={tokens}
          quality={quality}
          preview={preview}
          cameraEvent={cameraEvent}
          cameraConfig={effectiveConfig.camera}
          cameraDevices={cameraDevices}
          onChangeCamera={handleChangeCamera}
          onRefreshCameras={() => void refreshCameraDevices()}
          previewEnabled={previewEnabled}
          onTogglePreview={setPreviewEnabled}
        />
      )}

      {tab === 'calibration' && (
        <CalibrationPanel
          tokens={tokens}
          points={activePoints}
          onChangePoints={setCalibPointsOverride}
          mode={activeCalibMode}
          onChangeMode={setCalibModeOverride}
          calibrationPoint={calibrationPoint}
          calibrationResult={calibrationResult}
        />
      )}

      {tab === 'settings' && (
        <SettingsPanel
          tokens={tokens}
          config={effectiveConfig}
          cameraDevices={cameraDevices}
          onRefreshCameras={() => void refreshCameraDevices()}
          switchCaptured={switchCaptured}
          onClearCaptured={() => setSwitchCaptured(null)}
          onConfigSaved={(saved) => {
            setConfig(saved);
            void listProfiles().then(setProfiles).catch(() => undefined);
          }}
        />
      )}

      {tab === 'profiles' && (
        <ProfilesPanel
          tokens={tokens}
          profiles={profiles}
          currentConfig={effectiveConfig}
          onRefresh={refreshData}
        />
      )}
    </main>
  );
}
