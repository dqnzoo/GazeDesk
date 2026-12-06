import { cancelCalibration, quickCorrection, startCalibration } from '../../lib/ipc';
import type { CalibrationMethod, CalibrationPointEvent, CalibrationResult } from '../../lib/schemas';
import type { AccessibilityTokens } from '../../lib/theme';

interface CalibrationPanelProps {
  tokens: AccessibilityTokens;
  points: 4 | 9 | 13;
  onChangePoints: (pts: 4 | 9 | 13) => void;
  mode: CalibrationMethod;
  onChangeMode: (mode: CalibrationMethod) => void;
  calibrationPoint: CalibrationPointEvent | null;
  calibrationResult: CalibrationResult | null;
}

function formatErrorPx(value: number | null | undefined): string {
  return typeof value === 'number' && Number.isFinite(value) ? `${value.toFixed(1)} px` : 'N/A';
}

export function CalibrationPanel({
  tokens,
  points,
  onChangePoints,
  mode,
  onChangeMode,
  calibrationPoint,
  calibrationResult,
}: CalibrationPanelProps) {
  const isRunning =
    calibrationPoint !== null &&
    calibrationPoint.phase !== 'complete' &&
    calibrationPoint.phase !== 'cancelled';

  return (
    <section
      data-testid="calibration-panel"
      className="space-y-4 rounded-xl border p-4"
      style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h2 className="text-lg font-bold">Gaze Calibration &amp; Accuracy Heatmap</h2>
          <p className="text-xs" style={{ color: tokens.palette.muted }}>
            Two-Pass Head + Eye blends eye-only gaze (Stage 1) and head-only pointing (Stage 2) for
            natural head + eye tracking; 9 points is recommended (13 for wide monitors).
          </p>
        </div>

        <div className="flex flex-wrap items-center" style={{ gap: tokens.gapPx }}>
          {([
            { id: 'head_and_eye', label: 'Two-Pass Head + Eye' },
            { id: 'eyes_only', label: 'Eyes Only' },
          ] as const).map((opt) => (
            <button
              key={opt.id}
              type="button"
              data-testid={`calib-mode-${opt.id}`}
              onClick={() => onChangeMode(opt.id)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: mode === opt.id ? tokens.palette.accent : tokens.palette.surfaceAlt,
                color: mode === opt.id ? tokens.palette.accentText : tokens.palette.text,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-3 text-sm font-semibold"
            >
              {opt.label}
            </button>
          ))}

          {([4, 9, 13] as const).map((cnt) => (
            <button
              key={cnt}
              type="button"
              data-testid={`calib-points-${cnt}`}
              onClick={() => onChangePoints(cnt)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: points === cnt ? tokens.palette.accent : tokens.palette.surfaceAlt,
                color: points === cnt ? tokens.palette.accentText : tokens.palette.text,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-3 font-semibold"
            >
              {cnt} pts
            </button>
          ))}

          <button
            type="button"
            data-testid="start-calibration-btn"
            onClick={() => void startCalibration(undefined, points, mode)}
            style={{
              minWidth: tokens.minTargetPx * 2,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.accent,
              color: tokens.palette.accentText,
            }}
            className="rounded-lg px-5 font-bold"
          >
            Start Calibration
          </button>

          {isRunning && (
            <button
              type="button"
              onClick={() => void cancelCalibration()}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.danger,
                color: tokens.palette.text,
              }}
              className="rounded-lg border px-4 font-semibold"
            >
              Cancel
            </button>
          )}

          <button
            type="button"
            data-testid="quick-correction-btn"
            onClick={() => void quickCorrection()}
            style={{
              minWidth: tokens.minTargetPx * 1.5,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
            className="rounded-lg border px-4 font-semibold"
          >
            Quick 1-Pt Correction
          </button>
        </div>
      </div>

      {isRunning && calibrationPoint && (
        <div
          className="rounded-lg border p-3 text-sm"
          style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.accent }}
        >
          <div>
            Calibrating point {calibrationPoint.index + 1} / {calibrationPoint.total} (
            {calibrationPoint.phase})
          </div>
          {calibrationPoint.instruction && (
            <div className="mt-1 text-xs" style={{ color: tokens.palette.muted }}>
              {calibrationPoint.instruction}
            </div>
          )}
        </div>
      )}

      {calibrationResult ? (
        <div className="space-y-3" data-testid="calibration-heatmap">
          <div
            className="flex flex-wrap items-center justify-between gap-2 rounded-lg border p-3"
            style={{
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: calibrationResult.passed ? tokens.palette.success : tokens.palette.warn,
            }}
          >
            <div>
              <div className="font-bold">
                Overall Median Error: {formatErrorPx(calibrationResult.medianErrorPx)} (
                {calibrationResult.rating.toUpperCase()})
              </div>
              <div className="text-xs" style={{ color: tokens.palette.muted }}>
                Model: {calibrationResult.modelKind} — {calibrationResult.message}
              </div>
            </div>
            <span
              className="rounded-full px-3 py-1 text-xs font-bold uppercase"
              style={{
                backgroundColor: calibrationResult.passed
                  ? tokens.palette.success
                  : tokens.palette.warn,
                color: '#020617',
              }}
            >
              {calibrationResult.passed ? 'Passed' : 'Needs Refit'}
            </span>
          </div>

          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            {calibrationResult.regions.map((region) => {
              const color =
                region.rating === 'good'
                  ? tokens.palette.success
                  : region.rating === 'ok'
                    ? tokens.palette.warn
                    : tokens.palette.danger;
              return (
                <div
                  key={region.region}
                  className="rounded-lg border-2 p-3"
                  style={{
                    backgroundColor: tokens.palette.surfaceAlt,
                    borderColor: color,
                  }}
                >
                  <div className="text-xs font-semibold uppercase" style={{ color: tokens.palette.muted }}>
                    {region.region}
                  </div>
                  <div className="mt-1 text-lg font-bold">
                    {formatErrorPx(region.medianErrorPx)}
                  </div>
                  <div className="text-xs font-bold uppercase" style={{ color }}>
                    {region.rating}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      ) : (
        <div
          className="rounded-lg border p-4 text-sm"
          style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border, color: tokens.palette.muted }}
        >
          No calibration accuracy report yet. Run calibration to inspect regional accuracy.
        </div>
      )}
    </section>
  );
}
