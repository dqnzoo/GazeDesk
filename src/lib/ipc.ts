import type {
  CalibrationMethod,
  CalibrationPointEvent,
  CalibrationResult,
  CameraDeviceInfo,
  CameraEvent,
  Config,
  ConfigWarning,
  EngineState,
  InteractionMode,
  KeyboardKeyPayload,
  MagnifierFrame,
  ProfileInfo,
  SelectorChoice,
  SwitchCapturedEvent,
  SystemAlert,
  TrackingQualityEvent,
  VisionPreviewFrame,
} from './schemas';

export type UnlistenFn = () => void;

export interface WindowMetrics {
  originX: number;
  originY: number;
  scaleFactor: number;
}

export interface GazedeskElectronBridge {
  ingestFrameBytes: (bytes: Uint8Array) => void;
  invoke: <T = unknown>(command: string, payload?: unknown) => Promise<T>;
  on: (event: string, callback: (payload: unknown) => void) => UnlistenFn;
  getWindowMetrics: () => Promise<WindowMetrics>;
  onWindowMoved: (callback: (pos: { x: number; y: number }) => void) => UnlistenFn;
  onWindowScaleChanged: (callback: (data: { scaleFactor: number }) => void) => UnlistenFn;
}

declare global {
  interface Window {
    gazedesk?: GazedeskElectronBridge;
  }
}

export function isDesktopRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.gazedesk !== 'undefined';
}

function getBridge(): GazedeskElectronBridge {
  if (typeof window === 'undefined' || !window.gazedesk) {
    throw new Error('GazeDesk Electron bridge is not available in this context');
  }
  return window.gazedesk;
}

async function invokeCommand<T>(command: string, payload?: unknown): Promise<T> {
  const bridge = getBridge();
  return payload === undefined ? bridge.invoke<T>(command) : bridge.invoke<T>(command, payload);
}

function listenEvent<T>(eventName: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (typeof window === 'undefined' || !window.gazedesk) {
    return Promise.resolve(() => undefined);
  }
  const unsub = window.gazedesk.on(eventName, (payload) => cb(payload as T));
  return Promise.resolve(unsub);
}

export async function getWindowMetrics(): Promise<WindowMetrics> {
  return getBridge().getWindowMetrics();
}

export function onWindowMoved(cb: (pos: { x: number; y: number }) => void): UnlistenFn {
  if (typeof window === 'undefined' || !window.gazedesk) {
    return () => undefined;
  }
  return window.gazedesk.onWindowMoved(cb);
}

export function onWindowScaleChanged(cb: (data: { scaleFactor: number }) => void): UnlistenFn {
  if (typeof window === 'undefined' || !window.gazedesk) {
    return () => undefined;
  }
  return window.gazedesk.onWindowScaleChanged(cb);
}

export async function ingestFrameBytes(bytes: Uint8Array): Promise<void> {
  getBridge().ingestFrameBytes(bytes);
}

export async function reportCameraEvent(event: CameraEvent): Promise<void> {
  await invokeCommand('report_camera_event', { event });
}

export async function reportCameraDevices(devices: CameraDeviceInfo[]): Promise<void> {
  await invokeCommand('report_camera_devices', { devices });
}

export async function getCameraDevices(): Promise<CameraDeviceInfo[]> {
  return invokeCommand<CameraDeviceInfo[]>('get_camera_devices');
}

export async function refreshCameraDevices(): Promise<void> {
  await invokeCommand('refresh_camera_devices');
}

export async function sendPreviewFrame(frame: VisionPreviewFrame): Promise<void> {
  await invokeCommand('send_preview_frame', { frame });
}

export async function getConfig(): Promise<Config> {
  return invokeCommand<Config>('get_config');
}

export async function getEngineState(): Promise<EngineState> {
  return invokeCommand<EngineState>('get_engine_state');
}

export async function saveConfig(config: Config): Promise<ConfigWarning[]> {
  return invokeCommand<ConfigWarning[]>('save_config', { config });
}

export async function listProfiles(): Promise<ProfileInfo[]> {
  return invokeCommand<ProfileInfo[]>('list_profiles');
}

export async function selectProfile(name: string): Promise<ProfileInfo> {
  return invokeCommand<ProfileInfo>('select_profile', { name });
}

export async function deleteProfile(name: string): Promise<void> {
  await invokeCommand('delete_profile', { name });
}

export async function setPreviewActive(active: boolean): Promise<void> {
  await invokeCommand('set_preview_active', { active });
}

export async function getPreviewActive(): Promise<boolean> {
  return invokeCommand<boolean>('get_preview_active');
}

export async function startSwitchCapture(): Promise<void> {
  await invokeCommand('start_switch_capture');
}

export async function cancelSwitchCapture(): Promise<void> {
  await invokeCommand('cancel_switch_capture');
}

export async function startCalibration(
  monitorId?: string,
  points?: number,
  mode?: CalibrationMethod,
): Promise<CalibrationPointEvent> {
  return invokeCommand<CalibrationPointEvent>('start_calibration', { monitorId, points, mode });
}

export async function cancelCalibration(): Promise<void> {
  await invokeCommand('cancel_calibration');
}

export async function quickCorrection(): Promise<CalibrationPointEvent> {
  return invokeCommand<CalibrationPointEvent>('quick_correction');
}

export async function setMode(mode: InteractionMode, locked: boolean): Promise<void> {
  await invokeCommand('set_mode', { mode, locked });
}

export async function selectorChoose(choice: SelectorChoice): Promise<void> {
  await invokeCommand('selector_choose', { choice });
}

export async function keyboardKey(payload: KeyboardKeyPayload): Promise<void> {
  await invokeCommand('keyboard_key', { payload });
}

export async function pauseEngine(): Promise<void> {
  await invokeCommand('pause');
}

export async function resumeEngine(): Promise<void> {
  await invokeCommand('resume');
}

export async function quitApp(): Promise<void> {
  await invokeCommand('quit_app');
}

export async function confirmRisky(accepted: boolean): Promise<void> {
  await invokeCommand('confirm_risky', { accepted });
}

export async function magnifierClick(x: number, y: number): Promise<void> {
  await invokeCommand('magnifier_click', { x, y });
}

export async function magnifierDismiss(): Promise<void> {
  await invokeCommand('magnifier_dismiss');
}

export function onEngineState(cb: (state: EngineState) => void): Promise<UnlistenFn> {
  return listenEvent<EngineState>('engine_state', cb);
}

export function onCalibrationPoint(cb: (ev: CalibrationPointEvent) => void): Promise<UnlistenFn> {
  return listenEvent<CalibrationPointEvent>('calibration_point', cb);
}

export function onCalibrationResult(cb: (ev: CalibrationResult) => void): Promise<UnlistenFn> {
  return listenEvent<CalibrationResult>('calibration_result', cb);
}

export function onTrackingQuality(cb: (ev: TrackingQualityEvent) => void): Promise<UnlistenFn> {
  return listenEvent<TrackingQualityEvent>('tracking_quality', cb);
}

export function onVisionPreview(cb: (ev: VisionPreviewFrame) => void): Promise<UnlistenFn> {
  return listenEvent<VisionPreviewFrame>('vision_preview', cb);
}

export function onPreviewActive(cb: (active: boolean) => void): Promise<UnlistenFn> {
  return listenEvent<boolean>('preview_active', cb);
}

export function onSwitchCaptured(cb: (ev: SwitchCapturedEvent) => void): Promise<UnlistenFn> {
  return listenEvent<SwitchCapturedEvent>('switch_captured', cb);
}

export function onMagnifierFrame(cb: (ev: MagnifierFrame) => void): Promise<UnlistenFn> {
  return listenEvent<MagnifierFrame>('magnifier_frame', cb);
}

export function onSystemAlert(cb: (ev: SystemAlert) => void): Promise<UnlistenFn> {
  return listenEvent<SystemAlert>('system_alert', cb);
}

export function onCameraEvent(cb: (ev: CameraEvent) => void): Promise<UnlistenFn> {
  return listenEvent<CameraEvent>('camera_event', cb);
}

export function onCameraDevices(cb: (devices: CameraDeviceInfo[]) => void): Promise<UnlistenFn> {
  return listenEvent<CameraDeviceInfo[]>('camera_devices', cb);
}

export function onCameraConfig(cb: (camera: Config['camera']) => void): Promise<UnlistenFn> {
  return listenEvent<Config['camera']>('camera_config', cb);
}

export function onRefreshCameraDevices(cb: () => void): Promise<UnlistenFn> {
  return listenEvent<unknown>('refresh_camera_devices', () => cb());
}
