import { useState } from 'react';
import {
  deleteProfile,
  saveConfig,
  selectProfile,
  startCalibration,
} from '../../lib/ipc';
import type { Config, ProfileInfo } from '../../lib/schemas';
import type { AccessibilityTokens } from '../../lib/theme';

interface ProfilesPanelProps {
  tokens: AccessibilityTokens;
  profiles: ProfileInfo[];
  currentConfig: Config;
  onRefresh: () => Promise<void>;
}

export function ProfilesPanel({
  tokens,
  profiles,
  currentConfig,
  onRefresh,
}: ProfilesPanelProps) {
  const [newName, setNewName] = useState('');
  const [mismatchProfile, setMismatchProfile] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const handleSelect = async (name: string) => {
    setStatus(null);
    const info = await selectProfile(name);
    if (info.layoutMismatch) {
      setMismatchProfile(info.name);
    } else {
      setMismatchProfile(null);
    }
    await onRefresh();
  };

  const handleCreate = async () => {
    const trimmed = newName.trim();
    if (!trimmed) return;
    await saveConfig({ ...currentConfig, profile: trimmed });
    setNewName('');
    setStatus(`Created profile '${trimmed}'.`);
    await onRefresh();
  };

  const handleDelete = async (name: string) => {
    await deleteProfile(name);
    setStatus(`Deleted profile '${name}'.`);
    await onRefresh();
  };

  const hasMismatch = mismatchProfile !== null || profiles.some((p) => p.active && p.layoutMismatch);

  return (
    <section
      data-testid="profiles-panel"
      className="space-y-4 rounded-xl border p-4"
      style={{ backgroundColor: tokens.palette.surface, borderColor: tokens.palette.border }}
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold">Calibration &amp; User Profiles</h2>
          <p className="text-xs" style={{ color: tokens.palette.muted }}>
            Each profile saves switch bindings, dwell tuning, and monitor-specific calibration.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <input
            type="text"
            placeholder="New profile name"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            className="rounded-lg border px-3 py-2 text-sm"
            style={{
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
          />
          <button
            type="button"
            onClick={() => void handleCreate()}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.accent,
              color: tokens.palette.accentText,
            }}
            className="rounded-lg px-4 text-sm font-bold"
          >
            Create
          </button>
        </div>
      </div>

      {hasMismatch && (
        <div
          data-testid="layout-mismatch-prompt"
          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border-2 p-3"
          style={{
            backgroundColor: tokens.palette.surfaceAlt,
            borderColor: tokens.palette.warn,
          }}
        >
          <div className="text-sm">
            <strong>Monitor layout changed</strong> since this profile was calibrated. Recalibration
            is recommended for accurate snapping.
          </div>
          <button
            type="button"
            onClick={() => void startCalibration()}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.warn,
              color: '#020617',
            }}
            className="rounded-lg px-4 text-sm font-bold"
          >
            Recalibrate Now
          </button>
        </div>
      )}

      {status && (
        <div className="text-sm" style={{ color: tokens.palette.success }}>
          {status}
        </div>
      )}

      <div className="space-y-2">
        {profiles.map((p) => (
          <div
            key={p.name}
            data-testid={`profile-row-${p.name}`}
            className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-3"
            style={{
              backgroundColor: tokens.palette.surfaceAlt,
              borderColor: p.active ? tokens.palette.accent : tokens.palette.border,
            }}
          >
            <div>
              <div className="flex items-center gap-2 font-bold">
                <span>{p.name}</span>
                {p.active && (
                  <span
                    className="rounded px-2 py-0.5 text-xs uppercase"
                    style={{
                      backgroundColor: tokens.palette.accent,
                      color: tokens.palette.accentText,
                    }}
                  >
                    Active
                  </span>
                )}
                {p.layoutMismatch && (
                  <span
                    className="rounded px-2 py-0.5 text-xs uppercase"
                    style={{
                      backgroundColor: tokens.palette.warn,
                      color: '#020617',
                    }}
                  >
                    Layout Mismatch
                  </span>
                )}
              </div>
              <div className="text-xs" style={{ color: tokens.palette.muted }}>
                {p.calibratedAt ? `Calibrated: ${p.calibratedAt}` : 'Not yet calibrated'}
                {p.medianErrorPx !== null ? ` • Median error: ${p.medianErrorPx.toFixed(1)} px` : ''}
              </div>
            </div>

            <div className="flex items-center gap-2">
              {!p.active && (
                <button
                  type="button"
                  onClick={() => void handleSelect(p.name)}
                  style={{
                    minWidth: tokens.minTargetPx,
                    minHeight: tokens.minTargetPx,
                    backgroundColor: tokens.palette.surface,
                    borderColor: tokens.palette.border,
                  }}
                  className="rounded-lg border px-4 text-sm font-semibold"
                >
                  Select
                </button>
              )}
              {p.name !== 'default' && !p.active && (
                <button
                  type="button"
                  onClick={() => void handleDelete(p.name)}
                  style={{
                    minWidth: tokens.minTargetPx,
                    minHeight: tokens.minTargetPx,
                    borderColor: tokens.palette.danger,
                    color: tokens.palette.danger,
                  }}
                  className="rounded-lg border px-4 text-sm font-semibold"
                >
                  Delete
                </button>
              )}
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
