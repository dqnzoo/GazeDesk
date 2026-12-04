import { create } from 'zustand';
import {
  DEFAULT_ENGINE_STATE,
  type Config,
  type EngineState,
  type SystemAlert,
  type TrackingQualityEvent,
} from './schemas';

interface GazeDeskStore {
  engineState: EngineState;
  config: Config | null;
  trackingQuality: TrackingQualityEvent | null;
  lastAlert: SystemAlert | null;
  setEngineState: (next: EngineState) => void;
  setConfig: (next: Config) => void;
  setTrackingQuality: (next: TrackingQualityEvent) => void;
  setLastAlert: (next: SystemAlert) => void;
}

export const useGazeDeskStore = create<GazeDeskStore>((set) => ({
  engineState: DEFAULT_ENGINE_STATE,
  config: null,
  trackingQuality: null,
  lastAlert: null,
  setEngineState: (engineState) => set({ engineState }),
  setConfig: (config) => set({ config }),
  setTrackingQuality: (trackingQuality) => set({ trackingQuality }),
  setLastAlert: (lastAlert) => set({ lastAlert }),
}));
