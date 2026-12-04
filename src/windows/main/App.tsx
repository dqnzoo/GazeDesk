import { useEffect } from 'react';
import { getConfig, onEngineState, onTrackingQuality, pauseEngine, resumeEngine } from '../../lib/ipc';
import { useGazeDeskStore } from '../../lib/stores';
import { getAccessibilityTokens } from '../../lib/theme';

export function MainApp() {
  const engineState = useGazeDeskStore((s) => s.engineState);
  const config = useGazeDeskStore((s) => s.config);
  const quality = useGazeDeskStore((s) => s.trackingQuality);
  const setConfig = useGazeDeskStore((s) => s.setConfig);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);
  const setTrackingQuality = useGazeDeskStore((s) => s.setTrackingQuality);

  useEffect(() => {
    void getConfig().then(setConfig).catch(() => undefined);
    const unState = onEngineState(setEngineState);
    const unQual = onTrackingQuality(setTrackingQuality);
    return () => {
      void unState.then((f) => f());
      void unQual.then((f) => f());
    };
  }, [setConfig, setEngineState, setTrackingQuality]);

  const tokens = getAccessibilityTokens(config?.ui.largeMode ?? false);

  return (
    <main className="min-h-screen p-6 space-y-4">
      <header className="flex items-center justify-between border-b border-slate-800 pb-4">
        <div>
          <h1 className="text-2xl font-bold">GazeDesk</h1>
          <p className="text-sm text-slate-400">
            Local-only gaze &amp; adaptive switch desktop control
          </p>
        </div>
        <button
          type="button"
          style={{ minWidth: tokens.minTargetPx, minHeight: tokens.minTargetPx }}
          onClick={() => (engineState.paused ? void resumeEngine() : void pauseEngine())}
          className="rounded-lg bg-amber-500 px-4 font-semibold text-slate-950 hover:bg-amber-400"
        >
          {engineState.paused ? 'Resume' : 'Pause'}
        </button>
      </header>
      <section className="grid grid-cols-2 gap-4 text-sm">
        <div className="rounded-lg border border-slate-800 bg-slate-900 p-4">
          <h2 className="font-semibold text-slate-200">Engine Mirror</h2>
          <p className="mt-2 text-slate-400">Mode: {engineState.mode}</p>
          <p className="text-slate-400">Cursor: {engineState.cursorMode}</p>
          <p className="text-slate-400">
            Quality: {quality ? `${Math.round(quality.score * 100)}%` : 'Waiting for vision'}
          </p>
        </div>
        <div className="rounded-lg border border-slate-800 bg-slate-900 p-4">
          <h2 className="font-semibold text-slate-200">Privacy Notice</h2>
          <p className="mt-2 text-slate-400">
            Camera processing runs 100% locally in WebView2. Raw frames are never saved or sent over
            the network.
          </p>
        </div>
      </section>
    </main>
  );
}
