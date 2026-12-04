import { useEffect, useState } from 'react';
import { magnifierDismiss, onMagnifierFrame } from '../../lib/ipc';
import type { MagnifierFrame } from '../../lib/schemas';

export function MagnifierApp() {
  const [frame, setFrame] = useState<MagnifierFrame | null>(null);

  useEffect(() => {
    const unlisten = onMagnifierFrame(setFrame);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void magnifierDismiss();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      void unlisten.then((f) => f());
    };
  }, []);

  return (
    <div className="flex h-screen w-screen items-center justify-center border-2 border-sky-400 bg-slate-900">
      <span className="text-xs text-slate-300">
        {frame ? `${frame.width}x${frame.height} (${frame.scale}x)` : 'Magnifier ready'}
      </span>
    </div>
  );
}
