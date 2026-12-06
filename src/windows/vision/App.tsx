import { useEffect, useRef } from 'react';
import { getPreviewActive, onPreviewActive } from '../../lib/ipc';
import { CameraManager } from '../../vision/camera';
import {
  createLocalFaceLandmarker,
  startVisionLoop,
  type LocalLandmarker,
  type VisionLoopHandle,
} from '../../vision/landmarker';

export function VisionApp() {
  const videoRef = useRef<HTMLVideoElement | null>(null);

  useEffect(() => {
    let disposed = false;
    let landmarker: LocalLandmarker | null = null;
    let loop: VisionLoopHandle | null = null;
    let camera: CameraManager | null = null;
    let previewActive = false;

    const unPreviewPromise = onPreviewActive((active) => {
      previewActive = active;
      loop?.setPreviewActive(active);
    });

    void getPreviewActive()
      .then((active) => {
        if (disposed) return;
        previewActive = Boolean(active);
        loop?.setPreviewActive(previewActive);
      })
      .catch(() => undefined);

    async function init() {
      const video = videoRef.current;
      if (!video || disposed) return;

      landmarker = await createLocalFaceLandmarker();
      if (disposed) {
        landmarker?.close();
        return;
      }

      camera = new CameraManager(video, {
        camera: { deviceId: null, width: 1280, height: 720, fps: 30 },
        retryDelayMs: 2000,
        onStreamReady: () => {
          if (disposed || !landmarker) return;
          loop?.stop();
          loop = startVisionLoop(video, landmarker, previewActive);
        },
        onStreamLost: () => {
          loop?.stop();
          loop = null;
        },
      });

      await camera.start();
    }

    void init();

    return () => {
      disposed = true;
      loop?.stop();
      camera?.stop();
      landmarker?.close();
      void unPreviewPromise.then((unlisten) => unlisten());
    };
  }, []);

  return <video ref={videoRef} muted playsInline width={64} height={64} />;
}
