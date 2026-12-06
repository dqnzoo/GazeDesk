import { reportCameraEvent } from '../lib/ipc';
import type { CameraDeviceInfo } from '../lib/schemas';

export interface CameraOptions {
  deviceId: string | null;
  width: number;
  height: number;
  fps: number;
}

export const DEFAULT_CAMERA_OPTIONS: CameraOptions = {
  deviceId: null,
  width: 1280,
  height: 720,
  fps: 30,
};

export interface CameraControllerOptions {
  camera?: Partial<CameraOptions>;
  retryDelayMs?: number;
  onStreamReady?: (stream: MediaStream) => void;
  onStreamLost?: (reason: string) => void;
  onPermissionDenied?: (detail: string) => void;
  onDevicesChanged?: (devices: CameraDeviceInfo[]) => void;
}

export async function enumerateVideoInputDevices(): Promise<CameraDeviceInfo[]> {
  if (!navigator.mediaDevices || typeof navigator.mediaDevices.enumerateDevices !== 'function') {
    return [];
  }
  try {
    const all = await navigator.mediaDevices.enumerateDevices();
    const seen = new Set<string>();
    const result: CameraDeviceInfo[] = [];
    let unnamedCount = 0;
    for (const dev of all) {
      if (dev.kind !== 'videoinput' || !dev.deviceId || seen.has(dev.deviceId)) {
        continue;
      }
      seen.add(dev.deviceId);
      const trimmed = dev.label.trim();
      const label = trimmed.length > 0 ? trimmed : `Camera ${++unnamedCount}`;
      result.push({
        deviceId: dev.deviceId,
        label,
        ...(dev.groupId ? { groupId: dev.groupId } : {}),
      });
    }
    return result;
  } catch {
    return [];
  }
}

function isDeviceNotFoundError(err: unknown): boolean {
  if (err && typeof err === 'object' && 'name' in err) {
    const name = String((err as { name: unknown }).name);
    if (name === 'OverconstrainedError' || name === 'NotFoundError') {
      return true;
    }
  }
  return false;
}

function formatStartedDetail(track: MediaStreamTrack | undefined, opts: CameraOptions): string {
  const settings = typeof track?.getSettings === 'function' ? track.getSettings() : undefined;
  const w = typeof settings?.width === 'number' && settings.width > 0 ? settings.width : opts.width;
  const h = typeof settings?.height === 'number' && settings.height > 0 ? settings.height : opts.height;
  const fps =
    typeof settings?.frameRate === 'number' && settings.frameRate > 0
      ? Math.round(settings.frameRate)
      : opts.fps;
  const label = track?.label?.trim();
  return label ? `${label} (${w}x${h}@${fps})` : `${w}x${h}@${fps}`;
}
function isPermissionDeniedError(err: unknown): boolean {
  if (err && typeof err === 'object') {
    const name = 'name' in err ? String((err as { name: unknown }).name) : '';
    if (name === 'NotAllowedError' || name === 'PermissionDeniedError') {
      return true;
    }
  }
  const msg = err instanceof Error ? err.message : String(err);
  const lower = msg.toLowerCase();
  return lower.includes('permission') || lower.includes('denied') || lower.includes('notallowed');
}

export async function startCameraStream(
  videoEl: HTMLVideoElement,
  options: CameraOptions,
  onStreamLost: () => void,
): Promise<MediaStream | null> {
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
    await reportCameraEvent({
      kind: 'lost',
      detail: 'navigator.mediaDevices.getUserMedia unavailable in this WebView context',
    });
    return null;
  }

  try {
    const constraints: MediaStreamConstraints = {
      video: {
        deviceId: options.deviceId ? { exact: options.deviceId } : undefined,
        width: { ideal: options.width },
        height: { ideal: options.height },
        frameRate: { ideal: options.fps },
      },
      audio: false,
    };

    const stream = await navigator.mediaDevices.getUserMedia(constraints);
    videoEl.srcObject = stream;
    if (typeof videoEl.play === 'function') {
      await videoEl.play();
    }

    const [track] = stream.getVideoTracks();
    if (track) {
      track.addEventListener(
        'ended',
        () => {
          void reportCameraEvent({ kind: 'lost', detail: 'Video track ended' });
          onStreamLost();
        },
        { once: true },
      );
    }

    await reportCameraEvent({
      kind: 'started',
      detail: `${options.width}x${options.height}@${options.fps}`,
    });
    return stream;
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    const denied = isPermissionDeniedError(err);
    await reportCameraEvent({
      kind: denied ? 'permissionDenied' : 'lost',
      detail: msg,
    });
    return null;
  }
}

export class CameraManager {
  private readonly videoEl: HTMLVideoElement;
  private cameraOptions: CameraOptions;
  private readonly retryDelayMs: number;
  private readonly callbacks: Omit<CameraControllerOptions, 'camera' | 'retryDelayMs'>;

  private active = false;
  private currentStream: MediaStream | null = null;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private connecting = false;
  private connectGeneration = 0;
  private deviceChangeListener: (() => void) | null = null;

  constructor(videoEl: HTMLVideoElement, opts: CameraControllerOptions = {}) {
    this.videoEl = videoEl;
    this.cameraOptions = { ...DEFAULT_CAMERA_OPTIONS, ...opts.camera };
    this.retryDelayMs = opts.retryDelayMs ?? 2000;
    this.callbacks = {
      onStreamReady: opts.onStreamReady,
      onStreamLost: opts.onStreamLost,
      onPermissionDenied: opts.onPermissionDenied,
      onDevicesChanged: opts.onDevicesChanged,
    };
  }

  public getOptions(): CameraOptions {
    return { ...this.cameraOptions };
  }

  public async start(): Promise<void> {
    this.active = true;
    this.attachDeviceChangeListener();
    void this.notifyDevicesChanged();
    await this.attemptConnect();
  }

  public stop(): void {
    this.active = false;
    this.connectGeneration++;
    if (this.retryTimer !== null) {
      clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    this.detachDeviceChangeListener();
    this.stopCurrentStream();
  }

  public async updateOptions(next: Partial<CameraOptions>): Promise<void> {
    const merged: CameraOptions = { ...this.cameraOptions, ...next };
    if (
      merged.deviceId === this.cameraOptions.deviceId &&
      merged.width === this.cameraOptions.width &&
      merged.height === this.cameraOptions.height &&
      merged.fps === this.cameraOptions.fps
    ) {
      return;
    }
    this.cameraOptions = merged;
    if (!this.active) return;

    this.connectGeneration++;
    this.connecting = false;
    if (this.retryTimer !== null) {
      clearTimeout(this.retryTimer);
      this.retryTimer = null;
    }
    this.stopCurrentStream();
    this.callbacks.onStreamLost?.('Switching camera configuration');
    await this.attemptConnect();
  }

  private async notifyDevicesChanged(): Promise<void> {
    if (!this.callbacks.onDevicesChanged) return;
    const devices = await enumerateVideoInputDevices();
    if (this.active) {
      this.callbacks.onDevicesChanged(devices);
    }
  }

  private attachDeviceChangeListener(): void {
    if (this.deviceChangeListener || !navigator.mediaDevices?.addEventListener) return;
    this.deviceChangeListener = () => {
      if (!this.active) return;
      void this.notifyDevicesChanged();
      const tracks = this.currentStream?.getVideoTracks() ?? [];
      const hasLiveTrack = tracks.some((t) => t.readyState === 'live');
      if (!hasLiveTrack) {
        void this.handleLost('Camera device change detected without live video track');
      }
    };
    navigator.mediaDevices.addEventListener('devicechange', this.deviceChangeListener);
  }

  private detachDeviceChangeListener(): void {
    if (this.deviceChangeListener && navigator.mediaDevices?.removeEventListener) {
      navigator.mediaDevices.removeEventListener('devicechange', this.deviceChangeListener);
    }
    this.deviceChangeListener = null;
  }

  private stopCurrentStream(): void {
    if (this.currentStream) {
      for (const track of this.currentStream.getTracks()) {
        track.stop();
      }
      this.currentStream = null;
    }
    this.videoEl.srcObject = null;
  }

  private scheduleRetry(): void {
    if (!this.active || this.retryTimer !== null) return;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      if (this.active) {
        void this.attemptConnect();
      }
    }, this.retryDelayMs);
  }

  private async handleLost(reason: string): Promise<void> {
    this.stopCurrentStream();
    await reportCameraEvent({ kind: 'lost', detail: reason });
    this.callbacks.onStreamLost?.(reason);
    this.scheduleRetry();
  }

  private async attemptConnect(): Promise<void> {
    if (!this.active || this.connecting) return;
    this.connecting = true;
    const gen = this.connectGeneration;
    try {
      if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
        await reportCameraEvent({
          kind: 'lost',
          detail: 'navigator.mediaDevices.getUserMedia unavailable in this WebView context',
        });
        this.callbacks.onStreamLost?.('getUserMedia unavailable');
        this.scheduleRetry();
        return;
      }

      const opts = this.cameraOptions;
      const constraints: MediaStreamConstraints = {
        video: {
          deviceId: opts.deviceId ? { exact: opts.deviceId } : undefined,
          width: { ideal: opts.width },
          height: { ideal: opts.height },
          frameRate: { ideal: opts.fps },
        },
        audio: false,
      };

      const stream = await navigator.mediaDevices.getUserMedia(constraints);
      if (!this.active || gen !== this.connectGeneration) {
        for (const t of stream.getTracks()) t.stop();
        return;
      }

      const [track] = stream.getVideoTracks();
      if (!track) {
        for (const t of stream.getTracks()) t.stop();
        await this.handleLost('Camera stream contained no video track');
        return;
      }

      this.currentStream = stream;
      this.videoEl.srcObject = stream;
      if (typeof this.videoEl.play === 'function') {
        await this.videoEl.play();
      }

      track.addEventListener(
        'ended',
        () => {
          if (!this.active || gen !== this.connectGeneration) return;
          void this.handleLost('Video track ended');
        },
        { once: true },
      );

      void this.notifyDevicesChanged();
      await reportCameraEvent({
        kind: 'started',
        detail: formatStartedDetail(track, opts),
      });
      this.callbacks.onStreamReady?.(stream);
    } catch (err) {
      if (!this.active || gen !== this.connectGeneration) return;
      const rawMsg = err instanceof Error ? err.message : String(err);
      const msg =
        this.cameraOptions.deviceId && isDeviceNotFoundError(err)
          ? `Selected external camera not connected or busy (${rawMsg})`
          : rawMsg;
      if (isPermissionDeniedError(err)) {
        await reportCameraEvent({ kind: 'permissionDenied', detail: msg });
        this.callbacks.onPermissionDenied?.(msg);
      } else {
        await reportCameraEvent({ kind: 'lost', detail: msg });
        this.callbacks.onStreamLost?.(msg);
        this.scheduleRetry();
      }
    } finally {
      if (gen === this.connectGeneration) {
        this.connecting = false;
      }
    }
  }
}
