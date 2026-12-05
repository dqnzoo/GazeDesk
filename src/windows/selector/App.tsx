import { useEffect } from 'react';
import {
  confirmRisky,
  onEngineState,
  onSystemAlert,
  selectorChoose,
  setMode,
} from '../../lib/ipc';
import type { InteractionMode, SelectorChoice } from '../../lib/schemas';
import { useGazeDeskStore } from '../../lib/stores';
import { getAccessibilityTokens } from '../../lib/theme';

interface SelectorItem {
  choice: SelectorChoice;
  label: string;
  modeMatch?: InteractionMode;
}

const CHOICES: SelectorItem[] = [
  { choice: 'modeLeft', label: 'Left', modeMatch: 'left' },
  { choice: 'modeRight', label: 'Right', modeMatch: 'right' },
  { choice: 'modeDouble', label: 'Double', modeMatch: 'double' },
  { choice: 'modeMiddle', label: 'Middle', modeMatch: 'middle' },
  { choice: 'modeDrag', label: 'Drag', modeMatch: 'drag' },
  { choice: 'modeScroll', label: 'Scroll', modeMatch: 'scroll' },
  { choice: 'toggleKeyboard', label: 'Keyboard' },
  { choice: 'openMagnifier', label: 'Magnifier' },
  { choice: 'togglePause', label: 'Pause' },
  { choice: 'toggleSnap', label: 'Snap' },
  { choice: 'quickCorrection', label: 'Quick correction' },
  { choice: 'undo', label: 'Undo' },
];

export function SelectorApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const config = useGazeDeskStore((s) => s.config);
  const lastAlert = useGazeDeskStore((s) => s.lastAlert);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);
  const setLastAlert = useGazeDeskStore((s) => s.setLastAlert);

  useEffect(() => {
    const unState = onEngineState(setEngineState);
    const unAlert = onSystemAlert(setLastAlert);
    return () => {
      void unState.then((f) => f());
      void unAlert.then((f) => f());
    };
  }, [setEngineState, setLastAlert]);

  const tokens = getAccessibilityTokens(config?.ui.largeMode ?? false, config?.ui.theme ?? 'auto');
  const highlightIdx = CHOICES.length > 0 ? engineState.menuHighlight % CHOICES.length : 0;

  return (
    <div
      data-testid="selector-root"
      className="min-h-screen p-3 select-none space-y-3"
      style={{ backgroundColor: tokens.palette.bg, color: tokens.palette.text }}
    >
      {/* Risky confirmation banner (selector is allowed to invoke confirm_risky) */}
      {engineState.riskyPending && (
        <div
          data-testid="selector-risky-banner"
          className="flex flex-wrap items-center justify-between gap-2 rounded-xl border-2 p-3"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.warn,
          }}
        >
          <span className="text-sm font-semibold">
            Confirm risky action: <strong>{engineState.riskyPending}</strong>?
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
                color: tokens.palette.text,
                borderColor: tokens.palette.border,
              }}
              className="rounded-lg border px-4 font-semibold"
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {/* Docked Selector Toolbar */}
      <div
        data-testid="selector-toolbar"
        className="flex flex-wrap items-center"
        style={{ gap: tokens.gapPx }}
      >
        {CHOICES.map((item, idx) => {
          const isActiveMode = item.modeMatch !== undefined && engineState.mode === item.modeMatch;
          const isPausedButton = item.choice === 'togglePause' && engineState.paused;
          const isSwitchHighlighted = engineState.menuOpen && idx === highlightIdx;
          const displayLabel =
            item.choice === 'togglePause' && engineState.paused ? 'Resume' : item.label;

          return (
            <button
              key={item.choice}
              type="button"
              data-testid={`selector-btn-${item.choice}`}
              data-highlighted={isSwitchHighlighted ? 'true' : 'false'}
              aria-pressed={isActiveMode || isPausedButton}
              onClick={() => void selectorChoose(item.choice)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                fontSize: tokens.fontSizePx,
                backgroundColor: isPausedButton
                  ? tokens.palette.warn
                  : isActiveMode
                    ? tokens.palette.accent
                    : tokens.palette.surface,
                color: isPausedButton || isActiveMode ? tokens.palette.accentText : tokens.palette.text,
                borderColor: isSwitchHighlighted
                  ? tokens.palette.success
                  : isActiveMode
                    ? tokens.palette.accent
                    : tokens.palette.border,
                boxShadow: isSwitchHighlighted ? `0 0 0 ${tokens.focusRingPx}px ${tokens.palette.success}` : undefined,
              }}
              className="rounded-xl border-2 px-3 font-semibold transition-colors"
            >
              {displayLabel}
            </button>
          );
        })}

        <button
          type="button"
          data-testid="selector-lock-mode"
          aria-pressed={engineState.modeLocked}
          onClick={() => void setMode(engineState.mode, !engineState.modeLocked)}
          style={{
            minWidth: tokens.minTargetPx,
            minHeight: tokens.minTargetPx,
            backgroundColor: engineState.modeLocked ? tokens.palette.surfaceAlt : tokens.palette.surface,
            borderColor: engineState.modeLocked ? tokens.palette.accent : tokens.palette.border,
            color: tokens.palette.text,
          }}
          className="rounded-xl border-2 px-3 text-sm font-semibold"
        >
          {engineState.modeLocked ? 'Locked' : 'One-shot'}
        </button>

        <div className="ml-auto flex items-center gap-2 px-2 text-xs" style={{ color: tokens.palette.muted }}>
          <span data-testid="selector-status">
            {engineState.paused
              ? 'PAUSED'
              : `${engineState.mode.toUpperCase()}${engineState.dragActive ? ' (DRAG)' : ''}`}
          </span>
        </div>
      </div>

      {/* 1500 ms Radial Menu Display with switch menuHighlight */}
      {engineState.menuOpen && (
        <div
          data-testid="selector-radial-menu"
          className="radial-reveal-1500 relative mx-auto my-2 flex h-72 w-72 items-center justify-center rounded-full border-2"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.accent,
          }}
        >
          <div className="text-center text-xs font-bold uppercase" style={{ color: tokens.palette.muted }}>
            Radial Menu
            <div className="mt-1 text-sm" style={{ color: tokens.palette.text }}>
              {CHOICES[highlightIdx]?.label ?? ''}
            </div>
          </div>

          {CHOICES.map((item, idx) => {
            const angle = (idx / CHOICES.length) * Math.PI * 2 - Math.PI / 2;
            const radius = 108;
            const x = Math.cos(angle) * radius;
            const y = Math.sin(angle) * radius;
            const isHighlighted = idx === highlightIdx;
            return (
              <button
                key={`radial-${item.choice}`}
                type="button"
                data-testid={`radial-item-${idx}`}
                data-highlighted={isHighlighted ? 'true' : 'false'}
                onClick={() => void selectorChoose(item.choice)}
                style={{
                  transform: `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`,
                  minWidth: 64,
                  minHeight: 40,
                  backgroundColor: isHighlighted ? tokens.palette.accent : tokens.palette.surfaceAlt,
                  color: isHighlighted ? tokens.palette.accentText : tokens.palette.text,
                  borderColor: isHighlighted ? tokens.palette.success : tokens.palette.border,
                }}
                className="absolute rounded-lg border-2 px-2 py-1 text-xs font-bold shadow"
              >
                {item.label}
              </button>
            );
          })}
        </div>
      )}

      {lastAlert && (
        <div
          className="rounded-lg border px-3 py-1.5 text-xs"
          style={{
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.border,
            color: tokens.palette.muted,
          }}
        >
          {lastAlert.message}
        </div>
      )}
    </div>
  );
}
