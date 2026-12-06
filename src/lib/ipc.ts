import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  CalibrationPointEvent,
  CalibrationResult,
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

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function ingestFrameBytes(bytes: Uint8Array): Promise<void> {
  await invoke('ingest_frame', bytes);
}

export async function reportCameraEvent(event: CameraEvent): Promise<void> {
  await invoke('report_camera_event', { event });
}

export async function sendPreviewFrame(frame: VisionPreviewFrame): Promise<void> {
  await invoke('send_preview_frame', { frame });
}

export async function getConfig(): Promise<Config> {
  return invoke<Config>('get_config');
}

export async function getEngineState(): Promise<EngineState> {
  return invoke<EngineState>('get_engine_state');
}

export async function saveConfig(config: Config): Promise<ConfigWarning[]> {
  return invoke<ConfigWarning[]>('save_config', { config });
}

export async function listProfiles(): Promise<ProfileInfo[]> {
  return invoke<ProfileInfo[]>('list_profiles');
}

export async function selectProfile(name: string): Promise<ProfileInfo> {
  return invoke<ProfileInfo>('select_profile', { name });
}

export async function deleteProfile(name: string): Promise<void> {
  await invoke('delete_profile', { name });
}

export async function setPreviewActive(active: boolean): Promise<void> {
  await invoke('set_preview_active', { active });
}

export async function startSwitchCapture(): Promise<void> {
  await invoke('start_switch_capture');
}

export async function cancelSwitchCapture(): Promise<void> {
  await invoke('cancel_switch_capture');
}

export async function startCalibration(
  monitorId?: string,
  points?: number,
): Promise<CalibrationPointEvent> {
  return invoke<CalibrationPointEvent>('start_calibration', { monitorId, points });
}

export async function cancelCalibration(): Promise<void> {
  await invoke('cancel_calibration');
}

export async function quickCorrection(): Promise<CalibrationPointEvent> {
  return invoke<CalibrationPointEvent>('quick_correction');
}

export async function setMode(mode: InteractionMode, locked: boolean): Promise<void> {
  await invoke('set_mode', { mode, locked });
}

export async function selectorChoose(choice: SelectorChoice): Promise<void> {
  await invoke('selector_choose', { choice });
}

export async function keyboardKey(payload: KeyboardKeyPayload): Promise<void> {
  await invoke('keyboard_key', { payload });
}

export async function pauseEngine(): Promise<void> {
  await invoke('pause');
}

export async function resumeEngine(): Promise<void> {
  await invoke('resume');
}

export async function quitApp(): Promise<void> {
  await invoke('quit_app');
}

export async function confirmRisky(accepted: boolean): Promise<void> {
  await invoke('confirm_risky', { accepted });
}

export async function magnifierClick(x: number, y: number): Promise<void> {
  await invoke('magnifier_click', { x, y });
}

export async function magnifierDismiss(): Promise<void> {
  await invoke('magnifier_dismiss');
}

export function onEngineState(cb: (state: EngineState) => void): Promise<UnlistenFn> {
  return listen<EngineState>('engine_state', (ev) => cb(ev.payload));
}

export function onCalibrationPoint(cb: (ev: CalibrationPointEvent) => void): Promise<UnlistenFn> {
  return listen<CalibrationPointEvent>('calibration_point', (ev) => cb(ev.payload));
}

export function onCalibrationResult(cb: (ev: CalibrationResult) => void): Promise<UnlistenFn> {
  return listen<CalibrationResult>('calibration_result', (ev) => cb(ev.payload));
}

export function onTrackingQuality(cb: (ev: TrackingQualityEvent) => void): Promise<UnlistenFn> {
  return listen<TrackingQualityEvent>('tracking_quality', (ev) => cb(ev.payload));
}

export function onVisionPreview(cb: (ev: VisionPreviewFrame) => void): Promise<UnlistenFn> {
  return listen<VisionPreviewFrame>('vision_preview', (ev) => cb(ev.payload));
}

export function onPreviewActive(cb: (active: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>('preview_active', (ev) => cb(ev.payload));
}

export function onSwitchCaptured(cb: (ev: SwitchCapturedEvent) => void): Promise<UnlistenFn> {
  return listen<SwitchCapturedEvent>('switch_captured', (ev) => cb(ev.payload));
}

export function onMagnifierFrame(cb: (ev: MagnifierFrame) => void): Promise<UnlistenFn> {
  return listen<MagnifierFrame>('magnifier_frame', (ev) => cb(ev.payload));
}

export function onSystemAlert(cb: (ev: SystemAlert) => void): Promise<UnlistenFn> {
  return listen<SystemAlert>('system_alert', (ev) => cb(ev.payload));
}

export function onCameraEvent(cb: (ev: CameraEvent) => void): Promise<UnlistenFn> {
  return listen<CameraEvent>('camera_event', (ev) => cb(ev.payload));
}
