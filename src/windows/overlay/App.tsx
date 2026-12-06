import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { onEngineState, onSystemAlert } from '../../lib/ipc';
import type { FreezeReason, InteractionMode } from '../../lib/schemas';
import { useGazeDeskStore } from '../../lib/stores';

interface WindowMetrics {
  originX: number;
  originY: number;
  scaleFactor: number;
}

const MODE_BADGE: Record<InteractionMode, string> = {
  left: 'L',
  right: 'R',
  double: '2x',
  middle: 'M',
  drag: 'Drag',
  scroll: 'Scroll',
};

const FREEZE_LABELS: Record<FreezeReason, string> = {
  blink: 'Blink latch',
  paused: 'Paused',
  menuOpen: 'Menu open',
  buttonHeld: 'Button held',
  physicalMouseOverride: 'Mouse override (2s)',
  lowConfidence: 'Low confidence',
  watchdogTimeout: 'Camera watchdog',
  calibration: 'Calibrating',
};

export function OverlayApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const lastAlert = useGazeDeskStore((s) => s.lastAlert);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);
  const setLastAlert = useGazeDeskStore((s) => s.setLastAlert);
  const [metrics, setMetrics] = useState<WindowMetrics>(() => ({
    originX: 0,
    originY: 0,
    scaleFactor: typeof window !== 'undefined' && window.devicePixelRatio > 0 ? window.devicePixelRatio : 1,
  }));

  useEffect(() => {
    const unState = onEngineState(setEngineState);
    const unAlert = onSystemAlert(setLastAlert);

    let active = true;
    let unMoved: (() => void) | undefined;
    let unScale: (() => void) | undefined;

    try {
      const win = getCurrentWindow();
      void Promise.all([win.innerPosition(), win.scaleFactor()])
        .then(([pos, scale]) => {
          if (!active) return;
          setMetrics({
            originX: pos.x,
            originY: pos.y,
            scaleFactor: scale > 0 ? scale : 1,
          });
        })
        .catch(() => undefined);

      void win
        .onMoved(({ payload }) => {
          if (!active) return;
          setMetrics((prev) => ({ ...prev, originX: payload.x, originY: payload.y }));
        })
        .then((fn) => {
          if (active) unMoved = fn;
          else fn();
        })
        .catch(() => undefined);

      void win
        .onScaleChanged(({ payload }) => {
          if (!active) return;
          setMetrics((prev) => ({
            ...prev,
            scaleFactor: payload.scaleFactor > 0 ? payload.scaleFactor : 1,
          }));
        })
        .then((fn) => {
          if (active) unScale = fn;
          else fn();
        })
        .catch(() => undefined);
    } catch {
      // Safe fallback in non-Tauri browser/Vitest environments
    }

    return () => {
      active = false;
      unMoved?.();
      unScale?.();
      void unState.then((f) => f());
      void unAlert.then((f) => f());
    };
  }, [setEngineState, setLastAlert]);

  const scale = metrics.scaleFactor > 0 ? metrics.scaleFactor : 1;
  const snapCss = engineState.snapRect
    ? {
        left: (engineState.snapRect.x - metrics.originX) / scale,
        top: (engineState.snapRect.y - metrics.originY) / scale,
        width: engineState.snapRect.width / scale,
        height: engineState.snapRect.height / scale,
      }
    : null;
  const gazeCssX = (engineState.gazeX - metrics.originX) / scale;
  const gazeCssY = (engineState.gazeY - metrics.originY) / scale;

  const progress = Math.max(0, Math.min(1, engineState.dwellProgress));
  const ringRadius = 22;
  const ringCirc = 2 * Math.PI * ringRadius;
  const ringOffset = ringCirc * (1 - progress);
  const isDwelling =
    engineState.dwellPhase === 'armed' ||
    engineState.dwellPhase === 'dwelling' ||
    engineState.dwellPhase === 'fire';
  const isFrozen = engineState.paused || engineState.cursorMode === 'frozen';

  return (
    <div
      data-testid="overlay-root"
      className="pointer-events-none fixed inset-0 overflow-hidden select-none"
    >
      {/* Snap target highlight box + label */}
      {snapCss && (
        <div
          data-testid="snap-highlight"
          className={`absolute rounded-lg border-4 transition-all duration-75 ${
            engineState.riskyPending
              ? 'border-amber-400 bg-amber-400/10 shadow-[0_0_20px_rgba(251,191,36,0.45)]'
              : 'border-sky-400 bg-sky-400/10 shadow-[0_0_16px_rgba(56,189,248,0.35)]'
          }`}
          style={{
            left: snapCss.left,
            top: snapCss.top,
            width: snapCss.width,
            height: snapCss.height,
          }}
        >
          {engineState.snapLabel && (
            <div className="absolute -top-7 left-0 max-w-xs truncate rounded bg-slate-950/90 px-2 py-0.5 text-xs font-semibold text-sky-200 border border-sky-400/60">
              {engineState.snapLabel}
            </div>
          )}
        </div>
      )}

      {/* Gaze cursor ring + dwell progress arc */}
      {(engineState.gazeValid || isFrozen) && (
        <div
          data-testid="gaze-cursor"
          className="absolute -translate-x-1/2 -translate-y-1/2 transition-transform duration-75"
          style={{
            left: gazeCssX,
            top: gazeCssY,
          }}
        >
          <svg width="56" height="56" viewBox="0 0 56 56" className="overflow-visible">
            <circle
              cx="28"
              cy="28"
              r={ringRadius}
              fill="none"
              stroke={isFrozen ? 'rgba(245, 158, 11, 0.45)' : 'rgba(148, 163, 184, 0.45)'}
              strokeWidth="4"
              strokeDasharray={engineState.gazeValid ? undefined : '4 4'}
            />
            {isDwelling && (
              <circle
                data-testid="dwell-arc"
                cx="28"
                cy="28"
                r={ringRadius}
                fill="none"
                stroke={engineState.riskyPending ? '#fbbf24' : '#38bdf8'}
                strokeWidth="5"
                strokeLinecap="round"
                strokeDasharray={ringCirc}
                strokeDashoffset={ringOffset}
                transform="rotate(-90 28 28)"
              />
            )}
            <circle
              cx="28"
              cy="28"
              r="4"
              fill={isFrozen ? '#f59e0b' : '#38bdf8'}
            />
          </svg>
          <div className="mt-0.5 text-center">
            <span className="inline-block rounded bg-slate-950/90 px-1.5 py-0.5 text-[11px] font-bold text-slate-100 border border-slate-700">
              {MODE_BADGE[engineState.mode]}
              {engineState.modeLocked ? ' [L]' : ''}
            </span>
          </div>
        </div>
      )}

      {/* Top status & hint banners */}
      <div className="absolute top-4 left-1/2 -translate-x-1/2 flex flex-col items-center gap-2">
        {(engineState.paused || engineState.cursorMode === 'frozen' || engineState.dragActive) && (
          <div
            data-testid="overlay-status-badge"
            className="rounded-full border border-amber-400/70 bg-slate-950/90 px-4 py-1.5 text-sm font-semibold text-amber-300 shadow-lg"
          >
            {engineState.paused
              ? 'GazeDesk Paused'
              : engineState.dragActive
                ? 'Drag Active'
                : `Cursor Frozen${engineState.freezeReason ? `: ${FREEZE_LABELS[engineState.freezeReason]}` : ''}`}
          </div>
        )}

        {engineState.riskyPending && (
          <div
            data-testid="overlay-risky-cue"
            className="rounded-lg border-2 border-amber-400 bg-slate-950/95 px-4 py-2 text-sm font-semibold text-amber-200 shadow-lg"
          >
            Confirm risky action ({engineState.riskyPending}) — dwell or press switch again
          </div>
        )}

        {engineState.browserA11yEmpty && (
          <div
            data-testid="overlay-browser-a11y-banner"
            className="rounded-lg border border-sky-400/70 bg-slate-950/90 px-4 py-1.5 text-xs font-medium text-sky-200 shadow"
          >
            Browser accessibility targets unavailable — use Magnifier or enable browser accessibility
          </div>
        )}

        {engineState.driftHint && (
          <div
            data-testid="overlay-drift-banner"
            className="rounded-lg border border-amber-400/60 bg-slate-950/90 px-4 py-1.5 text-xs font-medium text-amber-200 shadow"
          >
            Gaze drift detected — run Quick 1-Pt Correction if cursor feels offset
          </div>
        )}

        {(lastAlert || engineState.lastError) && (
          <div
            data-testid="overlay-alert-banner"
            className={`rounded-lg border px-4 py-1.5 text-xs font-medium shadow ${
              lastAlert?.level === 'error' || engineState.lastError
                ? 'border-red-400/70 bg-slate-950/95 text-red-200'
                : 'border-slate-600 bg-slate-950/90 text-slate-200'
            }`}
          >
            {engineState.lastError ?? lastAlert?.message}
          </div>
        )}
      </div>
    </div>
  );
}
