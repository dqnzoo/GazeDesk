import { useEffect, useRef } from 'react';
import {
  getConfig,
  getPreviewActive,
  onCameraConfig,
  onPreviewActive,
  onRefreshCameraDevices,
  reportCameraDevices,
} from '../../lib/ipc';
import { DEFAULT_CONFIG } from '../../lib/schemas';
import { CameraManager, enumerateVideoInputDevices } from '../../vision/camera';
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

    const unCamConfigPromise = onCameraConfig((nextCam) => {
      if (disposed || !nextCam) return;
      void camera?.updateOptions(nextCam);
    });

    const unRefreshDevicesPromise = onRefreshCameraDevices(() => {
      if (disposed) return;
      void enumerateVideoInputDevices()
        .then((devices) => reportCameraDevices(devices))
        .catch(() => undefined);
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

      const [loadedLandmarker, cfg] = await Promise.all([
        createLocalFaceLandmarker(),
        getConfig().catch(() => null),
      ]);
      landmarker = loadedLandmarker;
      if (disposed) {
        landmarker?.close();
        return;
      }

      const initialCamera = cfg?.camera ?? DEFAULT_CONFIG.camera;

      camera = new CameraManager(video, {
        camera: initialCamera,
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
        onDevicesChanged: (devices) => {
          if (disposed) return;
          void reportCameraDevices(devices).catch(() => undefined);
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
      void unCamConfigPromise.then((unlisten) => unlisten());
      void unRefreshDevicesPromise.then((unlisten) => unlisten());
    };
  }, []);

  return <video ref={videoRef} muted playsInline width={64} height={64} />;
}
