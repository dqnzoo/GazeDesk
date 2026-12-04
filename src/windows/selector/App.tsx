import { useEffect } from 'react';
import { onEngineState, selectorChoose } from '../../lib/ipc';
import type { SelectorChoice } from '../../lib/schemas';
import { useGazeDeskStore } from '../../lib/stores';

const CHOICES: Array<{ choice: SelectorChoice; label: string }> = [
  { choice: 'modeLeft', label: 'Left' },
  { choice: 'modeRight', label: 'Right' },
  { choice: 'modeDouble', label: 'Double' },
  { choice: 'modeDrag', label: 'Drag' },
  { choice: 'modeScroll', label: 'Scroll' },
  { choice: 'toggleKeyboard', label: 'Keys' },
  { choice: 'undo', label: 'Undo' },
  { choice: 'togglePause', label: 'Pause' },
];

export function SelectorApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);

  useEffect(() => {
    const unlisten = onEngineState(setEngineState);
    return () => {
      void unlisten.then((f) => f());
    };
  }, [setEngineState]);

  return (
    <div className="flex flex-wrap gap-2 p-2">
      {CHOICES.map((item) => (
        <button
          key={item.choice}
          type="button"
          onClick={() => void selectorChoose(item.choice)}
          className="min-h-16 min-w-16 rounded-lg border border-slate-700 bg-slate-800 px-3 text-sm font-semibold hover:bg-slate-700"
        >
          {item.label}
        </button>
      ))}
      <span className="self-center px-2 text-xs text-slate-400">
        {engineState.paused ? 'PAUSED' : engineState.mode}
      </span>
    </div>
  );
}
