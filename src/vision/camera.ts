import { reportCameraEvent } from '../lib/ipc';

export interface CameraOptions {
  deviceId: string | null;
  width: number;
  height: number;
  fps: number;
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
    await videoEl.play();

    const [track] = stream.getVideoTracks();
    if (track) {
      track.addEventListener('ended', () => {
        void reportCameraEvent({ kind: 'lost', detail: 'Video track ended' });
        onStreamLost();
      });
    }

    await reportCameraEvent({
      kind: 'started',
      detail: `${options.width}x${options.height}@${options.fps}`,
    });
    return stream;
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    const denied = msg.toLowerCase().includes('permission') || msg.toLowerCase().includes('denied');
    await reportCameraEvent({
      kind: denied ? 'permissionDenied' : 'lost',
      detail: msg,
    });
    return null;
  }
}
