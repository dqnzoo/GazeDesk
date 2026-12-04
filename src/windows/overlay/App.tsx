import { useEffect } from 'react';
import { onEngineState } from '../../lib/ipc';
import { useGazeDeskStore } from '../../lib/stores';

export function OverlayApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);

  useEffect(() => {
    const unlisten = onEngineState(setEngineState);
    return () => {
      void unlisten.then((f) => f());
    };
  }, [setEngineState]);

  return (
    <div className="pointer-events-none fixed inset-0">
      {engineState.snapRect && (
        <div
          className="absolute rounded border-4 border-sky-400"
          style={{
            left: engineState.snapRect.x,
            top: engineState.snapRect.y,
            width: engineState.snapRect.width,
            height: engineState.snapRect.height,
          }}
        />
      )}
    </div>
  );
}
