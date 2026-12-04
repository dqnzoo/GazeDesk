import { useEffect, useState } from 'react';
import { cancelCalibration, onCalibrationPoint } from '../../lib/ipc';
import type { CalibrationPointEvent } from '../../lib/schemas';

export function CalibrationApp() {
  const [point, setPoint] = useState<CalibrationPointEvent | null>(null);

  useEffect(() => {
    const unlisten = onCalibrationPoint(setPoint);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void cancelCalibration();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
      void unlisten.then((f) => f());
    };
  }, []);

  return (
    <div className="relative h-screen w-screen bg-slate-950 text-slate-100 select-none">
      <div className="p-6 text-center text-lg">
        {point
          ? `Calibration point ${point.index + 1}/${point.total} (${point.phase}) — Press Esc to cancel`
          : 'Waiting for calibration target...'}
      </div>
    </div>
  );
}
