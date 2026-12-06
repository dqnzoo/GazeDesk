import { FaceLandmarker, FilesetResolver } from '@mediapipe/tasks-vision';
import { ingestFrameBytes, reportCameraEvent, sendPreviewFrame } from '../lib/ipc';
import type { VisionPreviewFrame } from '../lib/schemas';
import { encodeLandmarkFrame, LANDMARK_FLOATS, NUM_LANDMARKS } from './frame_codec';
import { VisionWatchdog } from './watchdog';

export const PREVIEW_INTERVAL_MS = 83; // ~12 fps throttled preview
export const PREVIEW_MAX_WIDTH = 320;

export interface LandmarkerPoint {
  x: number;
  y: number;
  z: number;
}

export interface LocalLandmarkerResult {
  faceLandmarks: Array<Array<LandmarkerPoint>>;
  facialTransformationMatrixes?: Array<{ data: Float32Array | number[] }>;
}

export interface LocalLandmarker {
  detectForVideo(video: HTMLVideoElement, timestampMs: number): LocalLandmarkerResult;
  close(): void;
}

function looksLikeHtmlDocument(bytes: Uint8Array): boolean {
  const sampleLen = Math.min(bytes.byteLength, 128);
  let text = '';
  for (let i = 0; i < sampleLen; i++) {
    text += String.fromCharCode(bytes[i]!);
  }
  const trimmed = text.trimStart().toLowerCase();
  return trimmed.startsWith('<!doctype') || trimmed.startsWith('<html');
}

export async function createLocalFaceLandmarker(): Promise<LocalLandmarker | null> {
  const modelUrl = '/models/face_landmarker.task';
  let modelBytes: Uint8Array;
  try {
    const resp = await fetch(modelUrl);
    if (!resp.ok) {
      await reportCameraEvent({
        kind: 'modelMissing',
        detail: `Offline model not found at ${modelUrl} (status ${resp.status})`,
      });
      return null;
    }
    modelBytes = new Uint8Array(await resp.arrayBuffer());
    if (modelBytes.byteLength < 1024 || looksLikeHtmlDocument(modelBytes)) {
      await reportCameraEvent({
        kind: 'modelMissing',
        detail: `Offline model at ${modelUrl} returned HTML or empty payload (${modelBytes.byteLength} bytes)`,
      });
      return null;
    }
  } catch {
    await reportCameraEvent({
      kind: 'modelMissing',
      detail: `Failed to load offline model at ${modelUrl}`,
    });
    return null;
  }

  let vision: Awaited<ReturnType<typeof FilesetResolver.forVisionTasks>>;
  try {
    vision = await FilesetResolver.forVisionTasks('/mediapipe');
  } catch (wasmErr) {
    await reportCameraEvent({
      kind: 'modelMissing',
      detail: `Failed to load local MediaPipe WASM runtime: ${
        wasmErr instanceof Error ? wasmErr.message : String(wasmErr)
      }`,
    });
    return null;
  }

  try {
    return await FaceLandmarker.createFromOptions(vision, {
      baseOptions: {
        modelAssetBuffer: modelBytes.slice(),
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
    try {
      return await FaceLandmarker.createFromOptions(vision, {
        baseOptions: {
          modelAssetBuffer: modelBytes.slice(),
          delegate: 'CPU',
        },
        runningMode: 'VIDEO',
        numFaces: 1,
        outputFaceBlendshapes: false,
        outputFacialTransformationMatrixes: true,
      });
    } catch (cpuErr) {
      await reportCameraEvent({
        kind: 'modelMissing',
        detail: `Failed to initialize FaceLandmarker model: ${
          cpuErr instanceof Error ? cpuErr.message : String(cpuErr)
        }`,
      });
      return null;
    }
  }
}

export function computeFaceBoundingBox(
  face: Array<LandmarkerPoint> | undefined,
): [number, number, number, number] | null {
  if (!face || face.length === 0) return null;
  let minX = 1;
  let minY = 1;
  let maxX = 0;
  let maxY = 0;
  for (let i = 0; i < face.length; i++) {
    const pt = face[i]!;
    if (pt.x < minX) minX = pt.x;
    if (pt.y < minY) minY = pt.y;
    if (pt.x > maxX) maxX = pt.x;
    if (pt.y > maxY) maxY = pt.y;
  }
  return [
    Math.max(0, Math.min(1, minX)),
    Math.max(0, Math.min(1, minY)),
    Math.max(0, Math.min(1, maxX)),
    Math.max(0, Math.min(1, maxY)),
  ];
}

export function capturePreviewJpeg(
  video: HTMLVideoElement,
  faceBox: [number, number, number, number] | null,
  canvas?: HTMLCanvasElement,
): VisionPreviewFrame | null {
  const srcW = video.videoWidth || 320;
  const srcH = video.videoHeight || 180;
  const targetW = Math.min(PREVIEW_MAX_WIDTH, srcW);
  const targetH = Math.max(1, Math.round((srcH * targetW) / srcW));

  const targetCanvas = canvas ?? document.createElement('canvas');
  targetCanvas.width = targetW;
  targetCanvas.height = targetH;
  const ctx = targetCanvas.getContext('2d');
  if (!ctx) return null;

  ctx.drawImage(video, 0, 0, targetW, targetH);
  const dataUrl = targetCanvas.toDataURL('image/jpeg', 0.65);
  const commaIdx = dataUrl.indexOf(',');
  const jpegBase64 = commaIdx >= 0 ? dataUrl.slice(commaIdx + 1) : dataUrl;
  return {
    width: targetW,
    height: targetH,
    jpegBase64,
    faceBox,
  };
}

export interface VisionLoopDeps {
  ingest?: (bytes: Uint8Array) => Promise<void>;
  sendPreview?: (frame: VisionPreviewFrame) => Promise<void>;
  nowMs?: () => number;
  previewIntervalMs?: number;
  previewEncoder?: (
    video: HTMLVideoElement,
    faceBox: [number, number, number, number] | null,
  ) => VisionPreviewFrame | null;
}

export interface VisionLoopHandle {
  stop: () => void;
  setPreviewActive: (active: boolean) => void;
  getWatchdog: () => VisionWatchdog;
  stepOnce: () => boolean;
}

type VideoFrameCallbackCapable = HTMLVideoElement & {
  requestVideoFrameCallback?: (cb: () => void) => number;
  cancelVideoFrameCallback?: (handle: number) => void;
};

export function startVisionLoop(
  video: HTMLVideoElement,
  landmarker: LocalLandmarker,
  initialPreviewActive = false,
  deps: VisionLoopDeps = {},
): VisionLoopHandle {
  const ingest = deps.ingest ?? ingestFrameBytes;
  const sendPreview = deps.sendPreview ?? sendPreviewFrame;
  const nowMs = deps.nowMs ?? (() => performance.now());
  const previewIntervalMs = deps.previewIntervalMs ?? PREVIEW_INTERVAL_MS;
  const previewCanvas = typeof document !== 'undefined' ? document.createElement('canvas') : undefined;
  const encodePreview =
    deps.previewEncoder ?? ((v, box) => capturePreviewJpeg(v, box, previewCanvas));

  const watchdog = new VisionWatchdog();
  let active = true;
  let busy = false;
  let previewActive = initialPreviewActive;
  let lastPreviewSentMs = -Infinity;
  let pendingVfcId: number | null = null;
  let pendingRafId: number | null = null;
  let fallbackTimerId: ReturnType<typeof setTimeout> | null = null;
  let lastVfcFiredMs = -Infinity;

  const processFrame = (): boolean => {
    if (!active) return false;
    if (busy) {
      watchdog.markSkipped();
      return false;
    }
    if (video.readyState < 2) {
      return false;
    }

    busy = true;
    try {
      const t0 = nowMs();
      const res = landmarker.detectForVideo(video, t0);
      const face = res.faceLandmarks[0];
      const lag = Math.max(0, nowMs() - t0);

      let faceBox: [number, number, number, number] | null = null;
      if (face && face.length >= NUM_LANDMARKS) {
        const landmarks = new Float32Array(LANDMARK_FLOATS);
        for (let i = 0; i < NUM_LANDMARKS; i++) {
          const pt = face[i]!;
          landmarks[i * 3] = pt.x;
          landmarks[i * 3 + 1] = pt.y;
          landmarks[i * 3 + 2] = pt.z;
        }
        const matData = res.facialTransformationMatrixes?.[0]?.data;
        const transform = matData && matData.length === 16 ? Float32Array.from(matData) : null;

        const bytes = encodeLandmarkFrame({
          captureLagMs: lag,
          faceFound: true,
          landmarks,
          transform,
        });
        void ingest(bytes).catch(() => undefined);
        faceBox = computeFaceBoundingBox(face);
      } else {
        const bytes = encodeLandmarkFrame({
          captureLagMs: lag,
          faceFound: false,
          landmarks: new Float32Array(0),
          transform: null,
        });
        void ingest(bytes).catch(() => undefined);
      }

      const tickNow = nowMs();
      watchdog.markFrame(tickNow);

      if (previewActive && tickNow - lastPreviewSentMs >= previewIntervalMs) {
        const preview = encodePreview(video, faceBox);
        if (preview) {
          lastPreviewSentMs = tickNow;
          void sendPreview(preview).catch(() => undefined);
        }
      }
      return true;
    } catch (err) {
      watchdog.markError(err instanceof Error ? err.message : String(err));
      return false;
    } finally {
      busy = false;
    }
  };

  const scheduleFallbackTimer = () => {
    if (!active || fallbackTimerId !== null) return;
    fallbackTimerId = setTimeout(() => {
      fallbackTimerId = null;
      if (!active) return;
      if (nowMs() - lastVfcFiredMs >= 80) {
        processFrame();
      }
      scheduleFallbackTimer();
    }, 33);
  };

  const scheduleNext = () => {
    if (!active) return;
    const vfcVideo = video as VideoFrameCallbackCapable;
    if (typeof vfcVideo.requestVideoFrameCallback === 'function') {
      pendingVfcId = vfcVideo.requestVideoFrameCallback(() => {
        pendingVfcId = null;
        lastVfcFiredMs = nowMs();
        processFrame();
        scheduleNext();
      });
      scheduleFallbackTimer();
    } else if (typeof requestAnimationFrame === 'function') {
      pendingRafId = requestAnimationFrame(() => {
        pendingRafId = null;
        lastVfcFiredMs = nowMs();
        processFrame();
        scheduleNext();
      });
      scheduleFallbackTimer();
    } else {
      scheduleFallbackTimer();
    }
  };

  scheduleNext();

  return {
    stop() {
      active = false;
      const vfcVideo = video as VideoFrameCallbackCapable;
      if (pendingVfcId !== null && typeof vfcVideo.cancelVideoFrameCallback === 'function') {
        vfcVideo.cancelVideoFrameCallback(pendingVfcId);
      }
      if (pendingRafId !== null && typeof cancelAnimationFrame === 'function') {
        cancelAnimationFrame(pendingRafId);
      }
      if (fallbackTimerId !== null) {
        clearTimeout(fallbackTimerId);
      }
      pendingVfcId = null;
      pendingRafId = null;
      fallbackTimerId = null;
    },
    setPreviewActive(next: boolean) {
      previewActive = next;
    },
    getWatchdog() {
      return watchdog;
    },
    stepOnce: processFrame,
  };
}
