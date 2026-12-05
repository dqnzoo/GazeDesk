import { useEffect, useRef, type MouseEvent } from 'react';
import {
  magnifierClick,
  magnifierDismiss,
  onEngineState,
  onMagnifierFrame,
} from '../../lib/ipc';
import { useGazeDeskStore } from '../../lib/stores';

function decodeBase64ToBytes(b64: string): Uint8ClampedArray {
  const binary = atob(b64);
  const bytes = new Uint8ClampedArray(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return bytes;
}

export function MagnifierApp() {
  const frame = useGazeDeskStore((s) => s.magnifierFrame);
  const engineState = useGazeDeskStore((s) => s.engineState);
  const setMagnifierFrame = useGazeDeskStore((s) => s.setMagnifierFrame);
  const setEngineState = useGazeDeskStore((s) => s.setEngineState);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const unFrame = onMagnifierFrame(setMagnifierFrame);
    const unState = onEngineState(setEngineState);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void magnifierDismiss();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      void unFrame.then((f) => f());
      void unState.then((f) => f());
    };
  }, [setMagnifierFrame, setEngineState]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !frame) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const rgba = decodeBase64ToBytes(frame.rgbaBase64);
    const expectedLen = frame.width * frame.height * 4;
    if (rgba.length >= expectedLen && frame.width > 0 && frame.height > 0) {
      const clamped = rgba.length === expectedLen ? rgba : rgba.subarray(0, expectedLen);
      const imageData = new ImageData(new Uint8ClampedArray(clamped), frame.width, frame.height);
      const offscreen = document.createElement('canvas');
      offscreen.width = frame.width;
      offscreen.height = frame.height;
      const offCtx = offscreen.getContext('2d');
      if (offCtx) {
        offCtx.putImageData(imageData, 0, 0);
        ctx.imageSmoothingEnabled = false;
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(offscreen, 0, 0, canvas.width, canvas.height);
      }
    }
  }, [frame]);

  const scale = frame?.scale ?? 2;
  const displayWidth = frame ? Math.round(frame.width * scale) : 320;
  const displayHeight = frame ? Math.round(frame.height * scale) : 240;

  let gazeCanvasX: number | null = null;
  let gazeCanvasY: number | null = null;
  if (frame && engineState.gazeValid) {
    gazeCanvasX = (engineState.gazeX - frame.originX) * scale;
    gazeCanvasY = (engineState.gazeY - frame.originY) * scale;
  }

  const handleCanvasClick = (e: MouseEvent<HTMLCanvasElement>) => {
    if (!frame || !canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const normX = (e.clientX - rect.left) / rect.width;
    const normY = (e.clientY - rect.top) / rect.height;
    const screenX = Math.round(frame.originX + normX * frame.width);
    const screenY = Math.round(frame.originY + normY * frame.height);
    void magnifierClick(screenX, screenY);
  };

  const progress = Math.max(0, Math.min(1, engineState.dwellProgress));
  const ringR = 18;
  const ringCirc = 2 * Math.PI * ringR;
  const ringOffset = ringCirc * (1 - progress);

  return (
    <div
      data-testid="magnifier-root"
      className="relative flex h-screen w-screen flex-col overflow-hidden border-2 border-sky-400 bg-slate-950 text-slate-100 select-none"
    >
      <div className="flex items-center justify-between border-b border-slate-800 bg-slate-900/95 px-3 py-1.5 text-xs">
        <span className="font-semibold text-sky-300" data-testid="magnifier-info">
          {frame
            ? `Magnifier ${frame.scale.toFixed(1)}x (${frame.originX}, ${frame.originY})`
            : 'Magnifier Lens Ready'}
        </span>
        <button
          type="button"
          data-testid="magnifier-dismiss-btn"
          onClick={() => void magnifierDismiss()}
          className="min-h-10 min-w-16 rounded border border-slate-600 bg-slate-800 px-3 py-1 font-semibold hover:bg-slate-700"
        >
          Dismiss (Esc)
        </button>
      </div>

      <div className="relative flex flex-1 items-center justify-center overflow-hidden">
        {frame ? (
          <div className="relative" style={{ width: displayWidth, height: displayHeight }}>
            <canvas
              ref={canvasRef}
              data-testid="magnifier-canvas"
              width={displayWidth}
              height={displayHeight}
              onClick={handleCanvasClick}
              className="block h-full w-full cursor-crosshair"
            />
            {gazeCanvasX !== null && gazeCanvasY !== null && (
              <div
                data-testid="magnifier-gaze-reticle"
                className="pointer-events-none absolute -translate-x-1/2 -translate-y-1/2"
                style={{ left: gazeCanvasX, top: gazeCanvasY }}
              >
                <svg width="44" height="44" viewBox="0 0 44 44">
                  <circle
                    cx="22"
                    cy="22"
                    r={ringR}
                    fill="none"
                    stroke="rgba(56,189,248,0.4)"
                    strokeWidth="3"
                  />
                  {progress > 0 && (
                    <circle
                      cx="22"
                      cy="22"
                      r={ringR}
                      fill="none"
                      stroke="#38bdf8"
                      strokeWidth="4"
                      strokeLinecap="round"
                      strokeDasharray={ringCirc}
                      strokeDashoffset={ringOffset}
                      transform="rotate(-90 22 22)"
                    />
                  )}
                  <circle cx="22" cy="22" r="3" fill="#38bdf8" />
                </svg>
              </div>
            )}
          </div>
        ) : (
          <div className="p-4 text-center text-sm text-slate-400">
            Waiting for magnified screen region...
          </div>
        )}
      </div>
    </div>
  );
}
