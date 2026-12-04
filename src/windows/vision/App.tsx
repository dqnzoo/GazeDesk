import { useEffect, useRef } from 'react';
import { ingestFrameBytes, onPreviewActive } from '../../lib/ipc';
import { startCameraStream } from '../../vision/camera';
import {
  encodeLandmarkFrame,
  LANDMARK_FLOATS,
  NUM_LANDMARKS,
} from '../../vision/frame_codec';
import { createLocalFaceLandmarker, type LocalLandmarker } from '../../vision/landmarker';
import { VisionWatchdog } from '../../vision/watchdog';

export function VisionApp() {
  const videoRef = useRef<HTMLVideoElement | null>(null);

  useEffect(() => {
    let active = true;
    let busy = false;
    let landmarker: LocalLandmarker | null = null;
    const watchdog = new VisionWatchdog();
    const unPreview = onPreviewActive(() => undefined);

    async function init() {
      const video = videoRef.current;
      if (!video) return;

      landmarker = await createLocalFaceLandmarker();
      await startCameraStream(
        video,
        { deviceId: null, width: 1280, height: 720, fps: 30 },
        () => undefined,
      );

      const step = () => {
        if (!active || !video) return;
        if (!busy && landmarker && video.readyState >= 2) {
          busy = true;
          try {
            const t0 = performance.now();
            const res = landmarker.detectForVideo(video, t0);
            const face = res.faceLandmarks[0];
            const lag = Math.max(0, performance.now() - t0);

            if (face && face.length >= NUM_LANDMARKS) {
              const landmarks = new Float32Array(LANDMARK_FLOATS);
              for (let i = 0; i < NUM_LANDMARKS; i++) {
                const pt = face[i]!;
                landmarks[i * 3] = pt.x;
                landmarks[i * 3 + 1] = pt.y;
                landmarks[i * 3 + 2] = pt.z;
              }
              const matData = res.facialTransformationMatrixes?.[0]?.data;
              const transform =
                matData && matData.length === 16 ? Float32Array.from(matData) : null;

              const bytes = encodeLandmarkFrame({
                captureLagMs: lag,
                faceFound: true,
                landmarks,
                transform,
              });
              void ingestFrameBytes(bytes);
            } else {
              const bytes = encodeLandmarkFrame({
                captureLagMs: lag,
                faceFound: false,
                landmarks: new Float32Array(0),
                transform: null,
              });
              void ingestFrameBytes(bytes);
            }
            watchdog.markFrame(performance.now());
          } finally {
            busy = false;
          }
        }
        if ('requestVideoFrameCallback' in video) {
          (
            video as HTMLVideoElement & {
              requestVideoFrameCallback: (cb: () => void) => void;
            }
          ).requestVideoFrameCallback(step);
        }
      };

      if ('requestVideoFrameCallback' in video) {
        (
          video as HTMLVideoElement & {
            requestVideoFrameCallback: (cb: () => void) => void;
          }
        ).requestVideoFrameCallback(step);
      }
    }

    void init();
    return () => {
      active = false;
      landmarker?.close();
      void unPreview.then((f) => f());
    };
  }, []);

  return <video ref={videoRef} muted playsInline width={64} height={64} />;
}
