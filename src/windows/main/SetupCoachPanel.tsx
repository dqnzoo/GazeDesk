import { useEffect, useRef } from 'react';
import { setPreviewActive } from '../../lib/ipc';
import type {
  CameraDeviceInfo,
  CameraEvent,
  Config,
  QualityIssue,
  TrackingQualityEvent,
  VisionPreviewFrame,
} from '../../lib/schemas';
import type { AccessibilityTokens } from '../../lib/theme';
import { CameraSelector } from './CameraSelector';

const ISSUE_ADVICE: Record<QualityIssue, { title: string; tip: string }> = {
  light: {
    title: 'Low or uneven lighting',
    tip: 'Face a soft light source or brighten the room so your eyes are clearly visible.',
  },
  distance: {
    title: 'Distance out of range',
    tip: 'Sit comfortably about 45–75 cm from the camera so your face fills the guide box.',
  },
  angle: {
    title: 'Head angle too steep',
    tip: 'Center your face toward the monitor and avoid tilting far sideways or up/down.',
  },
  eyesHidden: {
    title: 'Eyes partially occluded',
    tip: 'Keep hair, frames, or hands clear of your eyes and eyelids.',
  },
  glare: {
    title: 'Lens or glasses glare',
    tip: 'Angle screen brightness or room lights slightly to reduce reflections on glasses.',
  },
};

interface SetupCoachPanelProps {
  tokens: AccessibilityTokens;
  quality: TrackingQualityEvent | null;
  preview: VisionPreviewFrame | null;
  cameraEvent: CameraEvent | null;
  cameraConfig: Config['camera'];
  cameraDevices: CameraDeviceInfo[];
  onChangeCamera: (next: Config['camera']) => void;
  onRefreshCameras: () => void;
  previewEnabled: boolean;
  onTogglePreview: (enabled: boolean) => void;
}

export function SetupCoachPanel({
  tokens,
  quality,
  preview,
  cameraEvent,
  cameraConfig,
  cameraDevices,
  onChangeCamera,
  onRefreshCameras,
  previewEnabled,
  onTogglePreview,
}: SetupCoachPanelProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    void setPreviewActive(previewEnabled).catch(() => undefined);
    return () => {
      void setPreviewActive(false).catch(() => undefined);
    };
  }, [previewEnabled]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !preview) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const img = new Image();
    img.onload = () => {
      canvas.width = preview.width || 320;
      canvas.height = preview.height || 180;
      ctx.save();
      ctx.scale(-1, 1);
      ctx.drawImage(img, -canvas.width, 0, canvas.width, canvas.height);
      ctx.restore();

      const box = preview.faceBox ?? quality?.faceBox ?? null;
      if (box) {
        const [x1, y1, x2, y2] = box;
        // Mirror normalized X coordinates for visual-only Setup Coach preview
        const mx1 = (1 - x2) * canvas.width;
        const mx2 = (1 - x1) * canvas.width;
        const my1 = y1 * canvas.height;
        const my2 = y2 * canvas.height;
        ctx.strokeStyle = tokens.palette.accent;
        ctx.lineWidth = 3;
        ctx.strokeRect(mx1, my1, Math.max(4, mx2 - mx1), Math.max(4, my2 - my1));
      }
    };
    img.src = `data:image/jpeg;base64,${preview.jpegBase64}`;
  }, [preview, quality?.faceBox, tokens.palette.accent]);

  const qualityPct = quality ? Math.round(quality.score * 100) : 0;

  return (
    <section
      data-testid="setup-coach-panel"
      className="grid gap-4 md:grid-cols-2"
    >
      <div
        className="rounded-xl border p-4 space-y-3"
        style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
      >
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-lg font-bold">Mirrored Camera Coach</h2>
            <p className="text-xs" style={{ color: tokens.palette.muted }}>
              Visual-only mirror; raw landmarks stay unmirrored in memory.
            </p>
          </div>
          <button
            type="button"
            data-testid="toggle-preview-btn"
            onClick={() => onTogglePreview(!previewEnabled)}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: previewEnabled ? tokens.palette.accent : tokens.palette.surfaceAlt,
              color: previewEnabled ? tokens.palette.accentText : tokens.palette.text,
              borderColor: tokens.palette.border,
            }}
            className="rounded-lg border px-4 text-sm font-semibold"
          >
            {previewEnabled ? 'Pause Preview' : 'Show Preview'}
          </button>
        </div>

        <CameraSelector
          tokens={tokens}
          value={cameraConfig}
          devices={cameraDevices}
          onChange={onChangeCamera}
          onRefresh={onRefreshCameras}
          testIdPrefix="coach-camera"
        />

        <div
          className="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-lg border"
          style={{ backgroundColor: tokens.palette.bg, borderColor: tokens.palette.border }}
        >
          {previewEnabled && preview ? (
            <canvas
              ref={canvasRef}
              data-testid="setup-coach-canvas"
              className="h-full w-full object-contain"
            />
          ) : (
            <span className="px-4 text-center text-sm" style={{ color: tokens.palette.muted }}>
              {previewEnabled
                ? 'Waiting for vision preview stream...'
                : 'Preview paused to save CPU/GPU'}
            </span>
          )}
        </div>

        {cameraEvent && (
          <div
            data-testid="camera-event-status"
            className="rounded-lg border px-3 py-2 text-xs"
            style={{
              borderColor:
                cameraEvent.kind === 'started'
                  ? tokens.palette.success
                  : cameraEvent.kind === 'gpuFallback'
                    ? tokens.palette.warn
                    : tokens.palette.danger,
              backgroundColor: tokens.palette.surfaceAlt,
            }}
          >
            <strong>Camera ({cameraEvent.kind}):</strong> {cameraEvent.detail}
          </div>
        )}
      </div>

      <div
        className="rounded-xl border p-4 space-y-4"
        style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
      >
        <div>
          <div className="flex items-center justify-between">
            <h2 className="text-lg font-bold">Tracking Quality</h2>
            <span className="text-xl font-bold" data-testid="quality-score">
              {quality ? `${qualityPct}%` : '—'}
            </span>
          </div>
          <div
            className="mt-2 h-3 w-full overflow-hidden rounded-full"
            style={{ backgroundColor: tokens.palette.surfaceAlt }}
          >
            <div
              className="h-full transition-all duration-150"
              style={{
                width: `${qualityPct}%`,
                backgroundColor:
                  qualityPct >= 75
                    ? tokens.palette.success
                    : qualityPct >= 45
                      ? tokens.palette.warn
                      : tokens.palette.danger,
              }}
            />
          </div>
        </div>

        <div className="space-y-2">
          <h3 className="text-sm font-semibold" style={{ color: tokens.palette.muted }}>
            Live Framing Guidance
          </h3>
          {quality && quality.issues.length > 0 ? (
            quality.issues.map((issue) => (
              <div
                key={issue}
                data-testid={`quality-issue-${issue}`}
                className="rounded-lg border p-3 text-sm"
                style={{
                  backgroundColor: tokens.palette.surfaceAlt,
                  borderColor: tokens.palette.warn,
                }}
              >
                <div className="font-semibold">{ISSUE_ADVICE[issue].title}</div>
                <div className="mt-0.5 text-xs" style={{ color: tokens.palette.muted }}>
                  {ISSUE_ADVICE[issue].tip}
                </div>
              </div>
            ))
          ) : (
            <div
              className="rounded-lg border p-3 text-sm"
              style={{
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: quality ? tokens.palette.success : tokens.palette.border,
              }}
            >
              {quality
                ? 'Framing and lighting look good. Ready to calibrate!'
                : 'Waiting for face landmark frames from vision window.'}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
