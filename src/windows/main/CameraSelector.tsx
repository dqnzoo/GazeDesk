import {
  CAMERA_RESOLUTION_PRESETS,
  type CameraDeviceInfo,
  type Config,
} from '../../lib/schemas';
import type { AccessibilityTokens } from '../../lib/theme';

interface CameraSelectorProps {
  tokens: AccessibilityTokens;
  value: Config['camera'];
  devices: CameraDeviceInfo[];
  onChange: (next: Config['camera']) => void;
  onRefresh: () => void;
  disabled?: boolean;
  testIdPrefix?: string;
}

export function CameraSelector({
  tokens,
  value,
  devices,
  onChange,
  onRefresh,
  disabled = false,
  testIdPrefix = 'camera',
}: CameraSelectorProps) {
  const currentPresetId = `${value.width}x${value.height}@${value.fps}`;
  const hasCurrentPreset = CAMERA_RESOLUTION_PRESETS.some((p) => p.id === currentPresetId);
  const selectedId = value.deviceId ?? '';
  const selectedMissing =
    selectedId.length > 0 && !devices.some((dev) => dev.deviceId === selectedId);

  return (
    <div className="space-y-2" data-testid={`${testIdPrefix}-selector`}>
      <div className="flex flex-wrap items-end gap-2">
        <label className="min-w-[200px] flex-1 space-y-1 text-xs">
          <span className="font-semibold" style={{ color: tokens.palette.muted }}>
            Camera Source (Built-in / External USB)
          </span>
          <select
            data-testid={`${testIdPrefix}-device-select`}
            aria-label="Camera Source"
            disabled={disabled}
            value={selectedId}
            onChange={(e) => {
              const raw = e.target.value;
              onChange({
                ...value,
                deviceId: raw.length > 0 ? raw : null,
              });
            }}
            className="w-full rounded-lg border px-3 py-2 text-sm"
            style={{
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
          >
            <option value="">System Default Camera</option>
            {devices.map((dev) => (
              <option key={dev.deviceId} value={dev.deviceId}>
                {dev.label}
              </option>
            ))}
            {selectedMissing && (
              <option value={selectedId}>
                Saved Camera ({selectedId.slice(0, 8)}... — not detected)
              </option>
            )}
          </select>
        </label>

        <label className="min-w-[190px] space-y-1 text-xs">
          <span className="font-semibold" style={{ color: tokens.palette.muted }}>
            Resolution &amp; Frame Rate
          </span>
          <select
            data-testid={`${testIdPrefix}-preset-select`}
            aria-label="Camera Resolution"
            disabled={disabled}
            value={currentPresetId}
            onChange={(e) => {
              const preset = CAMERA_RESOLUTION_PRESETS.find((p) => p.id === e.target.value);
              if (!preset) return;
              onChange({
                ...value,
                width: preset.width,
                height: preset.height,
                fps: preset.fps,
              });
            }}
            className="w-full rounded-lg border px-3 py-2 text-sm"
            style={{
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
          >
            {CAMERA_RESOLUTION_PRESETS.map((preset) => (
              <option key={preset.id} value={preset.id}>
                {preset.label}
              </option>
            ))}
            {!hasCurrentPreset && (
              <option value={currentPresetId}>
                Custom ({value.width}x{value.height} @ {value.fps} fps)
              </option>
            )}
          </select>
        </label>

        <button
          type="button"
          data-testid={`${testIdPrefix}-refresh-btn`}
          disabled={disabled}
          onClick={onRefresh}
          style={{
            minWidth: tokens.minTargetPx,
            minHeight: tokens.minTargetPx,
            backgroundColor: tokens.palette.surfaceAlt,
            borderColor: tokens.palette.border,
            color: tokens.palette.text,
          }}
          className="rounded-lg border px-3 text-xs font-semibold"
        >
          Refresh
        </button>
      </div>
    </div>
  );
}
