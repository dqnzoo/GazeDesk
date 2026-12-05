import { useEffect, useState } from 'react';
import { keyboardKey, onEngineState, pauseEngine, resumeEngine } from '../../lib/ipc';
import type { KeyboardKeyPayload } from '../../lib/schemas';
import { useGazeDeskStore } from '../../lib/stores';
import { getAccessibilityTokens } from '../../lib/theme';

type ModifierKey = 'Shift' | 'Ctrl' | 'Alt';

const QWERTY_ROWS: string[][] = [
  ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'],
  ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', "'"],
  ['z', 'x', 'c', 'v', 'b', 'n', 'm', ',', '.', '?'],
];

const SYMBOL_ROWS: string[][] = [
  ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'],
  ['!', '@', '#', '$', '%', '^', '&', '*', '(', ')'],
  ['-', '_', '=', '+', '[', ']', ';', ':', '/', '\\'],
];

interface QuickAction {
  id: string;
  label: string;
  kind: KeyboardKeyPayload['kind'];
  value: string;
}

const QUICK_ACTIONS: QuickAction[] = [
  { id: 'copy', label: 'Copy', kind: 'shortcut', value: 'Ctrl+C' },
  { id: 'paste', label: 'Paste', kind: 'shortcut', value: 'Ctrl+V' },
  { id: 'undo', label: 'Undo', kind: 'shortcut', value: 'Ctrl+Z' },
  { id: 'tab', label: 'Tab', kind: 'vk', value: 'Tab' },
  { id: 'backspace', label: 'Backspace', kind: 'vk', value: 'Back' },
  { id: 'enter', label: 'Enter', kind: 'vk', value: 'Return' },
];

export function KeyboardApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const config = useGazeDeskStore((s) => s.config);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);

  const [symbolsLayer, setSymbolsLayer] = useState(false);
  const [modifiers, setModifiers] = useState<ModifierKey[]>([]);
  const [hoveredKey, setHoveredKey] = useState<string | null>(null);

  useEffect(() => {
    const unlisten = onEngineState(setEngineState);
    return () => {
      void unlisten.then((f) => f());
    };
  }, [setEngineState]);

  const tokens = getAccessibilityTokens(config?.ui.largeMode ?? false, config?.ui.theme ?? 'auto');
  const shiftActive = modifiers.includes('Shift');
  const rows = symbolsLayer ? SYMBOL_ROWS : QWERTY_ROWS;
  const suggestions = engineState.keyboardSuggestions.slice(0, 5);

  const toggleModifier = (mod: ModifierKey) => {
    setModifiers((prev) => (prev.includes(mod) ? prev.filter((m) => m !== mod) : [...prev, mod]));
  };

  const emitKey = (kind: KeyboardKeyPayload['kind'], value: string) => {
    const activeMods = [...modifiers];
    void keyboardKey({ kind, value, modifiers: activeMods });
    if (activeMods.length > 0) {
      setModifiers([]);
    }
  };

  return (
    <div
      data-testid="keyboard-root"
      className="min-h-screen p-3 select-none space-y-2.5"
      style={{ backgroundColor: tokens.palette.bg, color: tokens.palette.text }}
    >
      {/* Top-5 Word Prediction Bar */}
      <div
        data-testid="keyboard-suggestions"
        className="flex flex-wrap items-center"
        style={{ gap: tokens.gapPx }}
      >
        {suggestions.length > 0 ? (
          suggestions.map((word) => (
            <button
              key={word}
              type="button"
              data-testid={`suggestion-${word}`}
              onPointerEnter={() => setHoveredKey(`sug:${word}`)}
              onPointerLeave={() => setHoveredKey(null)}
              onClick={() => void keyboardKey({ kind: 'suggestion', value: word, modifiers: [] })}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: tokens.palette.surfaceAlt,
                borderColor: tokens.palette.accent,
                color: tokens.palette.text,
              }}
              className="relative overflow-hidden rounded-xl border-2 px-4 font-semibold"
            >
              {hoveredKey === `sug:${word}` && (
                <span
                  aria-hidden="true"
                  className="dwell-fill-500 pointer-events-none absolute inset-0 opacity-25"
                  style={{ backgroundColor: tokens.palette.accent }}
                />
              )}
              <span className="relative z-10">{word}</span>
            </button>
          ))
        ) : (
          <span className="text-xs px-2" style={{ color: tokens.palette.muted }}>
            Suggestions appear as you type
          </span>
        )}

        <button
          type="button"
          data-testid="keyboard-pause"
          onClick={() => (engineState.paused ? void resumeEngine() : void pauseEngine())}
          style={{
            minWidth: tokens.minTargetPx,
            minHeight: tokens.minTargetPx,
            backgroundColor: engineState.paused ? tokens.palette.warn : tokens.palette.surface,
            borderColor: tokens.palette.border,
            color: engineState.paused ? '#020617' : tokens.palette.text,
          }}
          className="ml-auto rounded-xl border-2 px-4 text-sm font-bold"
        >
          {engineState.paused ? 'Resume' : 'Pause'}
        </button>
      </div>

      {/* Quick Shortcuts Bar */}
      <div className="flex flex-wrap items-center" style={{ gap: tokens.gapPx }}>
        {QUICK_ACTIONS.map((action) => (
          <button
            key={action.id}
            type="button"
            data-testid={`keyboard-quick-${action.id}`}
            onPointerEnter={() => setHoveredKey(`quick:${action.id}`)}
            onPointerLeave={() => setHoveredKey(null)}
            onClick={() => emitKey(action.kind, action.value)}
            style={{
              minWidth: tokens.minTargetPx,
              minHeight: tokens.minTargetPx,
              backgroundColor: tokens.palette.surface,
              borderColor: tokens.palette.border,
              color: tokens.palette.text,
            }}
            className="relative overflow-hidden rounded-xl border px-3 text-sm font-semibold"
          >
            {hoveredKey === `quick:${action.id}` && (
              <span
                aria-hidden="true"
                className="dwell-fill-500 pointer-events-none absolute inset-0 opacity-25"
                style={{ backgroundColor: tokens.palette.accent }}
              />
            )}
            <span className="relative z-10">{action.label}</span>
          </button>
        ))}
      </div>

      {/* Main Character / Symbol Rows */}
      <div className="space-y-2">
        {rows.map((row, rowIdx) => (
          <div key={rowIdx} className="flex flex-wrap justify-center" style={{ gap: tokens.gapPx }}>
            {row.map((rawKey) => {
              const display = !symbolsLayer && shiftActive ? rawKey.toUpperCase() : rawKey;
              const hoverId = `key:${rawKey}`;
              return (
                <button
                  key={rawKey}
                  type="button"
                  data-testid={`keyboard-key-${rawKey}`}
                  onPointerEnter={() => setHoveredKey(hoverId)}
                  onPointerLeave={() => setHoveredKey(null)}
                  onClick={() => emitKey('char', rawKey)}
                  style={{
                    minWidth: tokens.minTargetPx,
                    minHeight: tokens.minTargetPx,
                    fontSize: tokens.fontSizePx,
                    backgroundColor: tokens.palette.surface,
                    borderColor: tokens.palette.border,
                    color: tokens.palette.text,
                  }}
                  className="relative overflow-hidden rounded-xl border-2 font-bold"
                >
                  {hoveredKey === hoverId && (
                    <span
                      aria-hidden="true"
                      className="dwell-fill-500 pointer-events-none absolute inset-0 opacity-25"
                      style={{ backgroundColor: tokens.palette.accent }}
                    />
                  )}
                  <span className="relative z-10">{display}</span>
                </button>
              );
            })}
          </div>
        ))}
      </div>

      {/* Bottom Modifier + Space + Layer Row */}
      <div className="flex flex-wrap items-center justify-center" style={{ gap: tokens.gapPx }}>
        {(['Shift', 'Ctrl', 'Alt'] as const).map((mod) => {
          const active = modifiers.includes(mod);
          return (
            <button
              key={mod}
              type="button"
              data-testid={`keyboard-mod-${mod.toLowerCase()}`}
              aria-pressed={active}
              onClick={() => toggleModifier(mod)}
              style={{
                minWidth: tokens.minTargetPx,
                minHeight: tokens.minTargetPx,
                backgroundColor: active ? tokens.palette.accent : tokens.palette.surface,
                borderColor: active ? tokens.palette.accent : tokens.palette.border,
                color: active ? tokens.palette.accentText : tokens.palette.text,
              }}
              className="rounded-xl border-2 px-4 font-bold"
            >
              {mod}
            </button>
          );
        })}

        <button
          type="button"
          data-testid="keyboard-layer-toggle"
          aria-pressed={symbolsLayer}
          onClick={() => setSymbolsLayer((v) => !v)}
          style={{
            minWidth: tokens.minTargetPx,
            minHeight: tokens.minTargetPx,
            backgroundColor: symbolsLayer ? tokens.palette.accent : tokens.palette.surface,
            borderColor: tokens.palette.border,
            color: symbolsLayer ? tokens.palette.accentText : tokens.palette.text,
          }}
          className="rounded-xl border-2 px-4 font-bold"
        >
          {symbolsLayer ? 'ABC' : '?123'}
        </button>

        <button
          type="button"
          data-testid="keyboard-key-space"
          onPointerEnter={() => setHoveredKey('key:space')}
          onPointerLeave={() => setHoveredKey(null)}
          onClick={() => emitKey('vk', 'Space')}
          style={{
            minWidth: tokens.minTargetPx * 3,
            minHeight: tokens.minTargetPx,
            backgroundColor: tokens.palette.surface,
            borderColor: tokens.palette.border,
            color: tokens.palette.text,
          }}
          className="relative overflow-hidden rounded-xl border-2 px-8 font-bold"
        >
          {hoveredKey === 'key:space' && (
            <span
              aria-hidden="true"
              className="dwell-fill-500 pointer-events-none absolute inset-0 opacity-25"
              style={{ backgroundColor: tokens.palette.accent }}
            />
          )}
          <span className="relative z-10">Space</span>
        </button>
      </div>
    </div>
  );
}
