import { FaceLandmarker, FilesetResolver } from '@mediapipe/tasks-vision';
import { reportCameraEvent } from '../lib/ipc';

export interface LocalLandmarker {
  detectForVideo(video: HTMLVideoElement, timestampMs: number): {
    faceLandmarks: Array<Array<{ x: number; y: number; z: number }>>;
    facialTransformationMatrixes?: Array<{ data: Float32Array | number[] }>;
  };
  close(): void;
}

export async function createLocalFaceLandmarker(): Promise<LocalLandmarker | null> {
  const modelUrl = '/models/face_landmarker.task';
  try {
    const probe = await fetch(modelUrl, { method: 'HEAD' });
    if (!probe.ok) {
      await reportCameraEvent({
        kind: 'modelMissing',
        detail: `Offline model not found at ${modelUrl} (status ${probe.status})`,
      });
      return null;
    }
  } catch {
    await reportCameraEvent({
      kind: 'modelMissing',
      detail: `Failed to check offline model at ${modelUrl}`,
    });
    return null;
  }

  const vision = await FilesetResolver.forVisionTasks('/mediapipe');
  try {
    return await FaceLandmarker.createFromOptions(vision, {
      baseOptions: {
        modelAssetPath: modelUrl,
        delegate: 'GPU',
      },
      runningMode: 'VIDEO',
      numFaces: 1,
      outputFaceBlendshapes: false,
      outputFacialTransformationMatrixes: true,
    });
  } catch (gpuErr) {
    await reportCameraEvent({
      kind: 'gpuFallback',
      detail: `GPU delegate unavailable, falling back to CPU: ${
        gpuErr instanceof Error ? gpuErr.message : String(gpuErr)
      }`,
    });
    return await FaceLandmarker.createFromOptions(vision, {
      baseOptions: {
        modelAssetPath: modelUrl,
        delegate: 'CPU',
      },
      runningMode: 'VIDEO',
      numFaces: 1,
      outputFaceBlendshapes: false,
      outputFacialTransformationMatrixes: true,
    });
  }
}
