import { useEffect, useMemo, useState } from 'react';
import {
  cancelSwitchCapture,
  saveConfig,
  startSwitchCapture,
} from '../../lib/ipc';
import {
  bindingsForPreset,
  filterToResponsiveness,
  responsivenessToFilter,
  SWITCH_ACTION_OPTIONS,
  validateConfig,
  type CameraDeviceInfo,
  type Config,
  type ConfigWarning,
  type SwitchBinding,
  type SwitchCapturedEvent,
  type SwitchGesture,
  type SwitchInputSpec,
  type SwitchPreset,
  type SwitchTarget,
} from '../../lib/schemas';
import { playChime, type AccessibilityTokens } from '../../lib/theme';
import { CameraSelector } from './CameraSelector';

interface SettingsPanelProps {
  tokens: AccessibilityTokens;
  config: Config;
  cameraDevices: CameraDeviceInfo[];
  onRefreshCameras: () => void;
  switchCaptured: SwitchCapturedEvent | null;
  onClearCaptured: () => void;
  onConfigSaved: (saved: Config, warnings: ConfigWarning[]) => void;
}

const GESTURES: SwitchGesture[] = ['press', 'tap', 'double_tap', 'long_press', 'hold', 'chord'];
const INPUT_TYPES: Array<SwitchInputSpec['type']> = ['key', 'mouse', 'gamepad', 'hid'];

function normalizeCapturedType(sourceType: string): SwitchInputSpec['type'] {
  const lower = sourceType.toLowerCase();
  if (lower.includes('mouse')) return 'mouse';
  if (lower.includes('gamepad')) return 'gamepad';
  if (lower.includes('hid')) return 'hid';
  return 'key';
}

export function SettingsPanel({
  tokens,
  config,
  cameraDevices,
  onRefreshCameras,
  switchCaptured,
  onClearCaptured,
  onConfigSaved,
}: SettingsPanelProps) {
  const [draft, setDraft] = useState<Config>(config);
  const [capturingTarget, setCapturingTarget] = useState<'A' | 'B' | null>(null);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraft(config);
  }, [config]);

  useEffect(() => {
    if (!capturingTarget || !switchCaptured) return;
    const mapped: SwitchInputSpec = {
      type: normalizeCapturedType(switchCaptured.sourceType),
      key: switchCaptured.keyOrButton,
      device: switchCaptured.deviceId || 'any',
    };
    setDraft((prev) => ({
      ...prev,
      switches: {
        ...prev.switches,
        inputs: {
          ...prev.switches.inputs,
          [capturingTarget]: mapped,
        },
      },
    }));
    setCapturingTarget(null);
    onClearCaptured();
    void cancelSwitchCapture().catch(() => undefined);
  }, [capturingTarget, switchCaptured, onClearCaptured]);

  const validation = useMemo(() => validateConfig(draft), [draft]);
  const responsiveness = filterToResponsiveness(draft.filter.mincutoff);

  const beginCapture = (target: 'A' | 'B') => {
    onClearCaptured();
    setCapturingTarget(target);
    void startSwitchCapture().catch(() => undefined);
  };

  const abortCapture = () => {
    setCapturingTarget(null);
    onClearCaptured();
    void cancelSwitchCapture().catch(() => undefined);
  };

  const handleSave = async () => {
    if (!validation.valid) return;
    setSaving(true);
    setSaveMessage(null);
    setSaveError(null);
    try {
      const warnings = await saveConfig(draft);
      onConfigSaved(draft, warnings);
      setSaveMessage(
        warnings.length > 0
          ? `Settings saved with ${warnings.length} warning(s).`
          : 'Settings saved.',
      );
      playChime('success', draft.ui.sounds);
    } catch (err) {
      setSaveError(err instanceof Error ? err.message : String(err));
      playChime('alert', draft.ui.sounds);
    } finally {
      setSaving(false);
    }
  };

  const updateBinding = (idx: number, patch: Partial<SwitchBinding>) => {
    setDraft((prev) => ({
      ...prev,
      switches: {
        ...prev.switches,
        preset: 'custom',
        bindings: prev.switches.bindings.map((b, i) => (i === idx ? { ...b, ...patch } : b)),
      },
    }));
  };

  const addBinding = () => {
    setDraft((prev) => ({
      ...prev,
      switches: {
        ...prev.switches,
        preset: 'custom',
        bindings: [
          ...prev.switches.bindings,
          { switch: 'A', gesture: 'tap', action: 'mouse.current' },
        ],
      },
    }));
  };

  const removeBinding = (idx: number) => {
    setDraft((prev) => ({
      ...prev,
      switches: {
        ...prev.switches,
        preset: 'custom',
        bindings: prev.switches.bindings.filter((_, i) => i !== idx),
      },
    }));
  };

  return (
    <section data-testid="settings-panel" className="space-y-4">
      {/* Live Validation Banner */}
      {(validation.errors.length > 0 || validation.warnings.length > 0) && (
        <div className="space-y-2" data-testid="config-validation-panel">
          {validation.errors.map((err, i) => (
            <div
              key={`err-${i}`}
              data-testid="config-error"
              className="rounded-xl border-2 px-4 py-2 text-sm font-semibold"
              style={{
                backgroundColor: tokens.palette.surface,
                borderColor: tokens.palette.danger,
                color: tokens.palette.danger,
              }}
            >
              Error: {err}
            </div>
          ))}
          {validation.warnings.map((w) => (
            <div
              key={w.code}
              data-testid={`config-warning-${w.code}`}
              className="rounded-xl border px-4 py-2 text-sm"
              style={{
                backgroundColor: tokens.palette.surface,
                borderColor: tokens.palette.warn,
                color: tokens.palette.warn,
              }}
            >
              Warning ({w.code}): {w.message}
            </div>
          ))}
        </div>
      )}

      <div
        className="rounded-xl border p-4 space-y-3"
        style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
      >
        <div>
          <h2 className="text-lg font-bold">Camera &amp; Video Input</h2>
          <p className="text-xs" style={{ color: tokens.palette.muted }}>
            Select an external USB webcam or built-in camera, then click Save Settings (changes in
            Setup Coach apply right away).
          </p>
        </div>
        <CameraSelector
          tokens={tokens}
          value={draft.camera}
          devices={cameraDevices}
          onChange={(camera) => setDraft((p) => ({ ...p, camera }))}
          onRefresh={onRefreshCameras}
          testIdPrefix="settings-camera"
        />
      </div>

      <div className="grid gap-4 md:grid-cols-2">
        {/* Dwell, Smoothing & Snapping */}
        <div
          className="rounded-xl border p-4 space-y-4"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <h2 className="text-lg font-bold">Gaze, Dwell &amp; Snap</h2>

          <label className="block space-y-1 text-sm">
            <span className="font-semibold">Click Trigger Mode</span>
            <select
              value={draft.click.mode}
              onChange={(e) =>
                setDraft((p) => ({ ...p, click: { ...p.click, mode: e.target.value } }))
              }
              className="w-full rounded-lg border px-3 py-2"
              style={{
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.border,
                color: tokens.palette.text,
              }}
            >
              <option value="dwell+switch">Dwell + Switch</option>
              <option value="dwell">Dwell Only</option>
              <option value="switch">Switch Only</option>
              <option value="blink">Blink + Switch</option>
            </select>
          </label>

          <label className="block space-y-1 text-sm">
            <div className="flex justify-between">
              <span className="font-semibold">Dwell Time</span>
              <span>{draft.click.dwellMs} ms</span>
            </div>
            <input
              type="range"
              aria-label="Dwell Time"
              min={400}
              max={2500}
              step={50}
              value={draft.click.dwellMs}
              onChange={(e) =>
                setDraft((p) => ({
                  ...p,
                  click: { ...p.click, dwellMs: Number(e.target.value) },
                }))
              }
              className="w-full"
            />
          </label>

          <label className="block space-y-1 text-sm">
            <div className="flex justify-between">
              <span className="font-semibold">Cursor Smoothing (Smooth ↔ Responsive)</span>
              <span>{Math.round(responsiveness * 100)}%</span>
            </div>
            <input
              type="range"
              aria-label="Cursor Smoothing"
              min={0}
              max={1}
              step={0.05}
              value={responsiveness}
              onChange={(e) => {
                const next = responsivenessToFilter(Number(e.target.value));
                setDraft((p) => ({
                  ...p,
                  filter: { ...p.filter, mincutoff: next.mincutoff, beta: next.beta },
                }));
              }}
              className="w-full"
            />
          </label>

          <div className="flex items-center justify-between gap-2 text-sm">
            <label className="flex items-center gap-2 font-semibold">
              <input
                type="checkbox"
                checked={draft.snap.enabled}
                onChange={(e) =>
                  setDraft((p) => ({ ...p, snap: { ...p.snap, enabled: e.target.checked } }))
                }
              />
              Enable UI Target Snapping
            </label>
          </div>

          <label className="block space-y-1 text-sm">
            <div className="flex justify-between">
              <span className="font-semibold">Snap Radius</span>
              <span>{draft.snap.radiusPx} px</span>
            </div>
            <input
              type="range"
              aria-label="Snap Radius"
              min={60}
              max={160}
              step={5}
              value={draft.snap.radiusPx}
              onChange={(e) =>
                setDraft((p) => ({
                  ...p,
                  snap: { ...p.snap, radiusPx: Number(e.target.value) },
                }))
              }
              className="w-full"
            />
          </label>

          <div className="grid grid-cols-2 gap-3 text-sm">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={draft.click.doubleBlink}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    click: { ...p.click, doubleBlink: e.target.checked },
                  }))
                }
              />
              Double-blink click
            </label>
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={draft.click.wink}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    click: { ...p.click, wink: e.target.checked },
                  }))
                }
              />
              Wink gestures
            </label>
          </div>
        </div>

        {/* Accessibility, Theme & Safety */}
        <div
          className="rounded-xl border p-4 space-y-4"
          style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
        >
          <h2 className="text-lg font-bold">Accessibility, Audio &amp; Safety</h2>

          <div className="grid grid-cols-2 gap-3 text-sm">
            <label className="flex items-center gap-2 font-semibold">
              <input
                type="checkbox"
                data-testid="toggle-large-mode"
                checked={draft.ui.largeMode}
                onChange={(e) =>
                  setDraft((p) => ({ ...p, ui: { ...p.ui, largeMode: e.target.checked } }))
                }
              />
              Large Mode (&ge;96 px targets)
            </label>

            <label className="flex items-center gap-2 font-semibold">
              <input
                type="checkbox"
                data-testid="toggle-sounds"
                checked={draft.ui.sounds}
                onChange={(e) =>
                  setDraft((p) => ({ ...p, ui: { ...p.ui, sounds: e.target.checked } }))
                }
              />
              Audio Feedback Chimes
            </label>

            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={draft.safety.confirmRisky}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    safety: { ...p.safety, confirmRisky: e.target.checked },
                  }))
                }
              />
              Confirm Risky Targets
            </label>

            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={draft.ui.selectorPause ?? true}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    ui: { ...p.ui, selectorPause: e.target.checked },
                  }))
                }
              />
              Selector Pause Button
            </label>
          </div>

          <div className="flex items-end gap-3 text-sm">
            <label className="flex-1 space-y-1">
              <span className="font-semibold">Color Theme</span>
              <select
                data-testid="theme-select"
                value={draft.ui.theme}
                onChange={(e) =>
                  setDraft((p) => ({ ...p, ui: { ...p.ui, theme: e.target.value } }))
                }
                className="w-full rounded-lg border px-3 py-2"
                style={{
                  backgroundColor: tokens.palette.surfaceAlt,
                  borderColor: tokens.palette.border,
                  color: tokens.palette.text,
                }}
              >
                <option value="auto">Auto (System)</option>
                <option value="dark">Calm Dark</option>
                <option value="light">Accessible Light</option>
                <option value="high-contrast">High Contrast</option>
              </select>
            </label>

            <button
              type="button"
              onClick={() => playChime('click', true)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-4 text-sm font-semibold"
            >
              Test Chime
            </button>
          </div>

          <div className="grid grid-cols-2 gap-3 text-sm">
            <label className="space-y-1">
              <span className="font-semibold">Max Hold Cap (1–600 s)</span>
              <input
                type="number"
                min={1}
                max={600}
                value={draft.switches.maxHoldS}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    switches: { ...p.switches, maxHoldS: Number(e.target.value) || 0 },
                  }))
                }
                className="w-full rounded-lg border px-3 py-2"
                style={{
                  backgroundColor: tokens.palette.surfaceAlt,
                  borderColor: tokens.palette.border,
                  color: tokens.palette.text,
                }}
              />
            </label>

            <label className="space-y-1">
              <span className="font-semibold">OS Panic Hotkey</span>
              <input
                type="text"
                value={draft.safety.panicHotkey}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    safety: { ...p.safety, panicHotkey: e.target.value },
                  }))
                }
                className="w-full rounded-lg border px-3 py-2"
                style={{
                  backgroundColor: tokens.palette.surfaceAlt,
                  borderColor: tokens.palette.border,
                  color: tokens.palette.text,
                }}
              />
            </label>
          </div>
        </div>
      </div>

      {/* Switch Capture Wizard & Bindings Editor */}
      <div
        className="rounded-xl border p-4 space-y-4"
        style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-lg font-bold">Adaptive Switch Setup &amp; Bindings</h2>
            <p className="text-xs" style={{ color: tokens.palette.muted }}>
              Use Capture Wizard to bind any keyboard, mouse, or HID switch without conflicts.
            </p>
          </div>

          <label className="flex items-center gap-2 text-sm">
            <span className="font-semibold">Preset:</span>
            <select
              data-testid="switch-preset-select"
              value={draft.switches.preset}
              onChange={(e) => {
                const preset = e.target.value as SwitchPreset;
                const hasB = draft.switches.inputs.B !== null;
                setDraft((p) => ({
                  ...p,
                  switches: {
                    ...p.switches,
                    preset,
                    bindings:
                      preset === 'custom' ? p.switches.bindings : bindingsForPreset(preset, hasB),
                  },
                }));
              }}
              className="rounded-lg border px-3 py-2"
              style={{
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.border,
                color: tokens.palette.text,
              }}
            >
              <option value="action_command">2-Switch: Action + Command</option>
              <option value="mouse_buttons">2-Switch: Left / Right Mouse</option>
              <option value="one_button">1-Switch: Tap / Double / Long</option>
              <option value="custom">Custom</option>
            </select>
          </label>
        </div>

        {capturingTarget && (
          <div
            data-testid="switch-capture-banner"
            className="flex flex-wrap items-center justify-between gap-3 rounded-lg border-2 p-3"
            style={{
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.accent,
            }}
          >
            <span className="text-sm font-semibold">
              Press your physical switch now to assign Switch {capturingTarget}...
            </span>
            <button
              type="button"
              onClick={abortCapture}
              className="rounded-lg border px-3 py-1.5 text-sm font-semibold"
              style={{ borderColor: tokens.palette.border }}
            >
              Cancel Capture
            </button>
          </div>
        )}

        <div
        className="rounded-xl border p-4 space-y-3"
        style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
      >
        <div>
          <h2 className="text-lg font-bold">Camera &amp; Video Input</h2>
          <p className="text-xs" style={{ color: tokens.palette.muted }}>
            Select an external USB webcam or built-in camera, then click Save Settings (changes in
            Setup Coach apply right away).
          </p>
        </div>
        <CameraSelector
          tokens={tokens}
          value={draft.camera}
          devices={cameraDevices}
          onChange={(camera) => setDraft((p) => ({ ...p, camera }))}
          onRefresh={onRefreshCameras}
          testIdPrefix="settings-camera"
        />
      </div>

      <div className="grid gap-4 md:grid-cols-2">
          {/* Switch A */}
          <div
            className="rounded-lg border p-3 space-y-2 text-sm"
            style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
          >
            <div className="flex items-center justify-between">
              <span className="font-bold">Switch A</span>
              <button
                type="button"
                data-testid="capture-switch-a-btn"
                onClick={() => beginCapture('A')}
                style={{
                  minWidth: tokens.minTargetPx,
                  minHeight: 44,
                  backgroundColor: tokens.palette.accent,
                  color: tokens.palette.accentText,
                }}
                className="rounded-lg px-3 text-xs font-bold"
              >
                Capture Switch A
              </button>
            </div>
            <div className="grid grid-cols-3 gap-2">
              <select
                aria-label="Switch A Type"
                value={draft.switches.inputs.A.type}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    switches: {
                      ...p.switches,
                      inputs: {
                        ...p.switches.inputs,
                        A: {
                          ...p.switches.inputs.A,
                          type: e.target.value as SwitchInputSpec['type'],
                        },
                      },
                    },
                  }))
                }
                className="rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
              >
                {INPUT_TYPES.map((t) => (
                  <option key={t} value={t}>
                    {t}
                  </option>
                ))}
              </select>
              <input
                type="text"
                aria-label="Switch A Key"
                value={draft.switches.inputs.A.key}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    switches: {
                      ...p.switches,
                      inputs: {
                        ...p.switches.inputs,
                        A: { ...p.switches.inputs.A, key: e.target.value },
                      },
                    },
                  }))
                }
                className="rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
              />
              <input
                type="text"
                aria-label="Switch A Device"
                value={draft.switches.inputs.A.device}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    switches: {
                      ...p.switches,
                      inputs: {
                        ...p.switches.inputs,
                        A: { ...p.switches.inputs.A, device: e.target.value },
                      },
                    },
                  }))
                }
                className="rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
              />
            </div>
          </div>

          {/* Switch B */}
          <div
            className="rounded-lg border p-3 space-y-2 text-sm"
            style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
          >
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2 font-bold">
                <input
                  type="checkbox"
                  checked={draft.switches.inputs.B !== null}
                  onChange={(e) =>
                    setDraft((p) => ({
                      ...p,
                      switches: {
                        ...p.switches,
                        inputs: {
                          ...p.switches.inputs,
                          B: e.target.checked
                            ? { type: 'key', key: 'F14', device: 'any' }
                            : null,
                        },
                      },
                    }))
                  }
                />
                Switch B
              </label>

              {draft.switches.inputs.B && (
                <button
                  type="button"
                  data-testid="capture-switch-b-btn"
                  onClick={() => beginCapture('B')}
                  style={{
                    minWidth: tokens.minTargetPx,
                    minHeight: 44,
                    backgroundColor: tokens.palette.accent,
                    color: tokens.palette.accentText,
                  }}
                  className="rounded-lg px-3 text-xs font-bold"
                >
                  Capture Switch B
                </button>
              )}
            </div>

            {draft.switches.inputs.B ? (
              <div className="grid grid-cols-3 gap-2">
                <select
                  aria-label="Switch B Type"
                  value={draft.switches.inputs.B.type}
                  onChange={(e) =>
                    setDraft((p) => ({
                      ...p,
                      switches: {
                        ...p.switches,
                        inputs: {
                          ...p.switches.inputs,
                          B: p.switches.inputs.B
                            ? {
                                ...p.switches.inputs.B,
                                type: e.target.value as SwitchInputSpec['type'],
                              }
                            : null,
                        },
                      },
                    }))
                  }
                  className="rounded border px-2 py-1.5"
                  style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
                >
                  {INPUT_TYPES.map((t) => (
                    <option key={t} value={t}>
                      {t}
                    </option>
                  ))}
                </select>
                <input
                  type="text"
                  aria-label="Switch B Key"
                  value={draft.switches.inputs.B.key}
                  onChange={(e) =>
                    setDraft((p) => ({
                      ...p,
                      switches: {
                        ...p.switches,
                        inputs: {
                          ...p.switches.inputs,
                          B: p.switches.inputs.B
                            ? { ...p.switches.inputs.B, key: e.target.value }
                            : null,
                        },
                      },
                    }))
                  }
                  className="rounded border px-2 py-1.5"
                  style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
                />
                <input
                  type="text"
                  aria-label="Switch B Device"
                  value={draft.switches.inputs.B.device}
                  onChange={(e) =>
                    setDraft((p) => ({
                      ...p,
                      switches: {
                        ...p.switches,
                        inputs: {
                          ...p.switches.inputs,
                          B: p.switches.inputs.B
                            ? { ...p.switches.inputs.B, device: e.target.value }
                            : null,
                        },
                      },
                    }))
                  }
                  className="rounded border px-2 py-1.5"
                  style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
                />
              </div>
            ) : (
              <p className="text-xs" style={{ color: tokens.palette.muted }}>
                Single-switch mode active.
              </p>
            )}
          </div>
        </div>

        <div className="flex flex-wrap gap-4 text-sm">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={draft.switches.swallow}
              onChange={(e) =>
                setDraft((p) => ({
                  ...p,
                  switches: { ...p.switches, swallow: e.target.checked },
                }))
              }
            />
            Swallow switch key from other apps
          </label>

          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={draft.switches.snapOnPress}
              onChange={(e) =>
                setDraft((p) => ({
                  ...p,
                  switches: { ...p.switches, snapOnPress: e.target.checked },
                }))
              }
            />
            Snap on press
          </label>
        </div>

        {/* Bindings Table */}
        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-sm font-semibold">Switch Bindings</span>
            <button
              type="button"
              data-testid="add-binding-btn"
              onClick={addBinding}
              className="rounded-lg border px-3 py-1.5 text-xs font-semibold"
              style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
            >
              + Add Binding
            </button>
          </div>

          {draft.switches.bindings.map((binding, idx) => (
            <div key={idx} className="grid grid-cols-12 items-center gap-2 text-sm">
              <select
                aria-label={`Binding ${idx + 1} Switch`}
                value={binding.switch}
                onChange={(e) =>
                  updateBinding(idx, { switch: e.target.value as SwitchTarget })
                }
                className="col-span-2 rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
              >
                <option value="A">A</option>
                <option value="B">B</option>
                <option value="AB">AB</option>
              </select>

              <select
                aria-label={`Binding ${idx + 1} Gesture`}
                value={binding.gesture}
                onChange={(e) =>
                  updateBinding(idx, { gesture: e.target.value as SwitchGesture })
                }
                className="col-span-3 rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
              >
                {GESTURES.map((g) => (
                  <option key={g} value={g}>
                    {g}
                  </option>
                ))}
              </select>

              <select
                aria-label={`Binding ${idx + 1} Action`}
                value={binding.action}
                onChange={(e) => updateBinding(idx, { action: e.target.value })}
                className="col-span-5 rounded border px-2 py-1.5"
                style={{ backgroundColor: tokens.palette.surfaceAlt, borderColor: tokens.palette.border }}
              >
                {SWITCH_ACTION_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>

              <button
                type="button"
                onClick={() => removeBinding(idx)}
                className="col-span-2 rounded border px-2 py-1.5 text-xs font-semibold"
                style={{ borderColor: tokens.palette.danger, color: tokens.palette.danger }}
              >
                Remove
              </button>
            </div>
          ))}
        </div>
      </div>

      {/* Save Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="text-sm">
          {saveMessage && <span style={{ color: tokens.palette.success }}>{saveMessage}</span>}
          {saveError && <span style={{ color: tokens.palette.danger }}>{saveError}</span>}
        </div>
        <button
          type="button"
          data-testid="save-settings-btn"
          disabled={!validation.valid || saving}
          onClick={() => void handleSave()}
          style={{
            minWidth: tokens.minTargetPx * 2,
            minHeight: tokens.minTargetPx,
            backgroundColor: validation.valid ? tokens.palette.accent : tokens.palette.surfaceAlt,
            color: validation.valid ? tokens.palette.accentText : tokens.palette.muted,
          }}
          className="rounded-xl px-6 font-bold disabled:opacity-60"
        >
          {saving ? 'Saving...' : 'Save Settings'}
        </button>
      </div>
    </section>
  );
}
