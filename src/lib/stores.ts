import { create } from 'zustand';
import {
  DEFAULT_ENGINE_STATE,
  type CalibrationPointEvent,
  type CalibrationResult,
  type CameraDeviceInfo,
  type CameraEvent,
  type Config,
  type EngineState,
  type MagnifierFrame,
  type SwitchCapturedEvent,
  type SystemAlert,
  type TrackingQualityEvent,
  type VisionPreviewFrame,
} from './schemas';

interface GazeDeskStore {
  engineState: EngineState;
  config: Config | null;
  trackingQuality: TrackingQualityEvent | null;
  calibrationPoint: CalibrationPointEvent | null;
  calibrationResult: CalibrationResult | null;
  visionPreview: VisionPreviewFrame | null;
  magnifierFrame: MagnifierFrame | null;
  lastAlert: SystemAlert | null;
  switchCaptured: SwitchCapturedEvent | null;
  cameraEvent: CameraEvent | null;
  cameraDevices: CameraDeviceInfo[];
  setEngineState: (next: EngineState) => void;
  setConfig: (next: Config) => void;
  setTrackingQuality: (next: TrackingQualityEvent) => void;
  setCalibrationPoint: (next: CalibrationPointEvent | null) => void;
  setCalibrationResult: (next: CalibrationResult | null) => void;
  setVisionPreview: (next: VisionPreviewFrame | null) => void;
  setMagnifierFrame: (next: MagnifierFrame | null) => void;
  setLastAlert: (next: SystemAlert | null) => void;
  setSwitchCaptured: (next: SwitchCapturedEvent | null) => void;
  setCameraEvent: (next: CameraEvent | null) => void;
  setCameraDevices: (next: CameraDeviceInfo[]) => void;
}

export const useGazeDeskStore = create<GazeDeskStore>((set) => ({
  engineState: DEFAULT_ENGINE_STATE,
  config: null,
  trackingQuality: null,
  calibrationPoint: null,
  calibrationResult: null,
  visionPreview: null,
  magnifierFrame: null,
  lastAlert: null,
  switchCaptured: null,
  cameraEvent: null,
  cameraDevices: [],
  setEngineState: (engineState) => set({ engineState }),
  setConfig: (config) => set({ config }),
  setTrackingQuality: (trackingQuality) => set({ trackingQuality }),
  setCalibrationPoint: (calibrationPoint) => set({ calibrationPoint }),
  setCalibrationResult: (calibrationResult) => set({ calibrationResult }),
  setVisionPreview: (visionPreview) => set({ visionPreview }),
  setMagnifierFrame: (magnifierFrame) => set({ magnifierFrame }),
  setLastAlert: (lastAlert) => set({ lastAlert }),
  setSwitchCaptured: (switchCaptured) => set({ switchCaptured }),
  setCameraEvent: (cameraEvent) => set({ cameraEvent }),
  setCameraDevices: (cameraDevices) => set({ cameraDevices }),
}));
