import { useEffect } from 'react';
import { keyboardKey, onEngineState } from '../../lib/ipc';
import { useGazeDeskStore } from '../../lib/stores';

const KEYS = ['Q', 'W', 'E', 'R', 'T', 'Y', 'U', 'I', 'O', 'P'];

export function KeyboardApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);

  useEffect(() => {
    const unlisten = onEngineState(setEngineState);
    return () => {
      void unlisten.then((f) => f());
    };
  }, [setEngineState]);

  return (
    <div className="p-3 space-y-2">
      <div className="flex gap-2">
        {engineState.keyboardSuggestions.map((word) => (
          <button
            key={word}
            type="button"
            onClick={() => void keyboardKey({ kind: 'suggestion', value: word, modifiers: [] })}
            className="min-h-12 rounded bg-slate-800 px-3 text-sm font-medium"
          >
            {word}
          </button>
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        {KEYS.map((ch) => (
          <button
            key={ch}
            type="button"
            onClick={() => void keyboardKey({ kind: 'char', value: ch.toLowerCase(), modifiers: [] })}
            className="min-h-16 min-w-16 rounded-lg border border-slate-700 bg-slate-800 font-bold"
          >
            {ch}
          </button>
        ))}
      </div>
    </div>
  );
}
