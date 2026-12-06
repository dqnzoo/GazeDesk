import { useEffect, useState } from 'react';
import {
  cancelCalibration,
  getWindowMetrics,
  onCalibrationPoint,
  onCalibrationResult,
  onWindowMoved,
  onWindowScaleChanged,
  type WindowMetrics,
} from '../../lib/ipc';
import type { CalibrationPhase, CalibrationPointEvent, CalibrationResult } from '../../lib/schemas';
import { getAccessibilityTokens, playChime } from '../../lib/theme';

function formatErrorPx(value: number | null | undefined): string {
  return typeof value === 'number' && Number.isFinite(value) ? `${value.toFixed(1)} px` : 'N/A';
}

const PHASE_LABELS: Record<CalibrationPhase, string> = {
  reminder: 'Look at the target dot',
  settle: 'Hold steady...',
  collect: 'Collecting samples...',
  validating: 'Validating accuracy...',
  complete: 'Calibration complete',
  cancelled: 'Calibration cancelled',
};

export function CalibrationApp() {
  const [point, setPoint] = useState<CalibrationPointEvent | null>(null);
  const [result, setResult] = useState<CalibrationResult | null>(null);
  const [metrics, setMetrics] = useState<WindowMetrics>(() => ({
    originX: 0,
    originY: 0,
    scaleFactor: typeof window !== 'undefined' && window.devicePixelRatio > 0 ? window.devicePixelRatio : 1,
  }));
  const tokens = getAccessibilityTokens(false);

  useEffect(() => {
    const unPoint = onCalibrationPoint((ev) => {
      setPoint(ev);
      if (ev.phase !== 'complete') {
        setResult(null);
      }
    });
    const unResult = onCalibrationResult((res) => {
      setResult(res);
      playChime(res.passed ? 'success' : 'alert', true);
    });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void cancelCalibration();
      }
    };
    window.addEventListener('keydown', onKey);

    let active = true;
    let unMoved: (() => void) | undefined;
    let unScale: (() => void) | undefined;

    try {
      void getWindowMetrics()
        .then((m) => {
          if (!active) return;
          setMetrics({
            originX: m.originX,
            originY: m.originY,
            scaleFactor: m.scaleFactor > 0 ? m.scaleFactor : 1,
          });
        })
        .catch(() => undefined);

      unMoved = onWindowMoved((pos) => {
        if (!active) return;
        setMetrics((prev) => ({ ...prev, originX: pos.x, originY: pos.y }));
      });

      unScale = onWindowScaleChanged((data) => {
        if (!active) return;
        setMetrics((prev) => ({
          ...prev,
          scaleFactor: data.scaleFactor > 0 ? data.scaleFactor : 1,
        }));
      });
    } catch {
      // Safe fallback in non-Electron browser/Vitest environments
    }

    return () => {
      active = false;
      unMoved?.();
      unScale?.();
      window.removeEventListener('keydown', onKey);
      void unPoint.then((f) => f());
      void unResult.then((f) => f());
    };
  }, []);

  const scale = metrics.scaleFactor > 0 ? metrics.scaleFactor : 1;
  const targetCssX = point ? (point.x - metrics.originX) / scale : 0;
  const targetCssY = point ? (point.y - metrics.originY) / scale : 0;

  const ringProgress = point ? Math.max(0, Math.min(1, point.progress)) : 0;
  const ringRadius = 26;
  const ringCirc = 2 * Math.PI * ringRadius;
  const ringOffset = ringCirc * (1 - ringProgress);
  const showDot = point && point.phase !== 'complete' && point.phase !== 'cancelled' && !result;

  return (
    <div
      data-testid="calibration-root"
      className="relative h-screen w-screen overflow-hidden select-none"
      style={{ backgroundColor: tokens.palette.bg, color: tokens.palette.text }}
    >
      {/* Top phase bar + Esc cancel */}
      <div className="relative z-10 flex items-center justify-between px-6 py-4">
        <div className="space-y-1">
          <div className="text-lg font-semibold" data-testid="calibration-phase">
            {result
              ? result.passed
                ? 'Calibration Complete'
                : 'Calibration Needs Attention'
              : point
                ? PHASE_LABELS[point.phase]
                : 'Preparing calibration...'}
          </div>
          {point && !result && (
            <div className="text-sm" style={{ color: tokens.palette.muted }}>
              Point {point.index + 1} of {point.total} — Press Esc to cancel
            </div>
          )}
        </div>

        <button
          type="button"
          onClick={() => void cancelCalibration()}
          style={{
            minWidth: tokens.minTargetPx,
            minHeight: tokens.minTargetPx,
            borderColor: tokens.palette.border,
            backgroundColor: tokens.palette.surface,
            color: tokens.palette.text,
          }}
          className="rounded-xl border px-5 font-semibold hover:opacity-90"
        >
          Cancel (Esc)
        </button>
      </div>

      {/* Calibration Target Dot with 600 ms shrink animation */}
      {showDot && point && (
        <div
          key={`${point.index}-${point.phase === 'reminder' || point.phase === 'settle' ? 'shrink' : 'hold'}`}
          data-testid="calibration-target"
          className={`absolute ${
            point.phase === 'reminder' || point.phase === 'settle'
              ? 'calib-shrink-600'
              : '-translate-x-1/2 -translate-y-1/2'
          }`}
          style={{ left: targetCssX, top: targetCssY }}
        >
          <svg width="72" height="72" viewBox="0 0 72 72">
            <circle
              cx="36"
              cy="36"
              r={ringRadius}
              fill="none"
              stroke={tokens.palette.border}
              strokeWidth="4"
            />
            {point.phase === 'collect' && (
              <circle
                cx="36"
                cy="36"
                r={ringRadius}
                fill="none"
                stroke={tokens.palette.accent}
                strokeWidth="5"
                strokeLinecap="round"
                strokeDasharray={ringCirc}
                strokeDashoffset={ringOffset}
                transform="rotate(-90 36 36)"
              />
            )}
            <circle
              cx="36"
              cy="36"
              r="14"
              fill={point.phase === 'collect' ? tokens.palette.accent : '#f8fafc'}
            />
            <circle cx="36" cy="36" r="4" fill="#020617" />
          </svg>
        </div>
      )}

      {/* Completion Accuracy Summary */}
      {result && (
        <div
          data-testid="calibration-summary"
          className="mx-auto mt-10 max-w-2xl rounded-2xl border p-6 shadow-2xl"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.border,
          }}
        >
          <div className="flex items-center justify-between gap-4">
            <div>
              <h2 className="text-2xl font-bold">
                Median Error: {formatErrorPx(result.medianErrorPx)}
              </h2>
              <p className="mt-1 text-sm" style={{ color: tokens.palette.muted }}>
                Model: {result.modelKind} • Rating: {result.rating.toUpperCase()}
              </p>
            </div>
            <span
              className="rounded-full px-4 py-1.5 text-sm font-bold uppercase"
              style={{
                backgroundColor: result.passed ? tokens.palette.success : tokens.palette.warn,
                color: '#020617',
              }}
            >
              {result.passed ? 'Passed' : 'Recalibrate Recommended'}
            </span>
          </div>

          <p className="mt-3 text-base">{result.message}</p>

          {result.regions.length > 0 && (
            <div className="mt-5 grid grid-cols-3 gap-3">
              {result.regions.map((region) => {
                const badgeColor =
                  region.rating === 'good'
                    ? tokens.palette.success
                    : region.rating === 'ok'
                      ? tokens.palette.warn
                      : tokens.palette.danger;
                return (
                  <div
                    key={region.region}
                    className="rounded-xl border p-3"
                    style={{
                      backgroundColor: tokens.palette.surfaceAlt,
                      borderColor: badgeColor,
                    }}
                  >
                    <div className="text-xs font-semibold uppercase" style={{ color: tokens.palette.muted }}>
                      {region.region}
                    </div>
                    <div className="mt-1 text-lg font-bold">
                      {formatErrorPx(region.medianErrorPx)}
                    </div>
                    <div className="text-xs font-semibold uppercase" style={{ color: badgeColor }}>
                      {region.rating}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          <div className="mt-6 flex justify-end">
            <button
              type="button"
              onClick={() => void cancelCalibration()}
              style={{
                minWidth: tokens.minTargetPx * 2,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.accent,
                color: tokens.palette.accentText,
              }}
              className="rounded-xl px-6 font-bold"
            >
              Done
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
