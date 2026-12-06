// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CameraManager, enumerateVideoInputDevices } from '../vision/camera';
import { decodeLandmarkFrame, FRAME_WIRE_LEN, NUM_LANDMARKS } from '../vision/frame_codec';
import {
  createLocalFaceLandmarker,
  startVisionLoop,
  type LocalLandmarker,
} from '../vision/landmarker';
import { VisionWatchdog } from '../vision/watchdog';

const invokeMock = vi.fn().mockResolvedValue(undefined);

beforeEach(() => {
  window.gazedesk = {
    ingestFrameBytes: vi.fn(),
    invoke: invokeMock,
    on: vi.fn(() => () => undefined),
    getWindowMetrics: vi.fn().mockResolvedValue({ originX: 0, originY: 0, scaleFactor: 1 }),
    onWindowMoved: vi.fn(() => () => undefined),
    onWindowScaleChanged: vi.fn(() => () => undefined),
  };
});

afterEach(() => {
  delete window.gazedesk;
  vi.clearAllMocks();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe('Vision loop, watchdog & offline model fallback', () => {
  it('encodes 5808-byte landmark frames and throttles preview only when active', () => {
    const video = document.createElement('video');
    Object.defineProperty(video, 'readyState', { value: 4, configurable: true });

    let timeMs = 1000;
    const landmarks = Array.from({ length: NUM_LANDMARKS }, (_, i) => ({
      x: (i % 10) * 0.05,
      y: 0.5,
      z: -0.02,
    }));

    let detectFace = true;
    const fakeLandmarker: LocalLandmarker = {
      detectForVideo: () =>
        detectFace
          ? {
              faceLandmarks: [landmarks],
              facialTransformationMatrixes: [
                { data: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] },
              ],
            }
          : { faceLandmarks: [] },
      close: vi.fn(),
    };

    const ingested: Uint8Array[] = [];
    const previews: Array<{ width: number; height: number }> = [];

    const loop = startVisionLoop(video, fakeLandmarker, false, {
      nowMs: () => timeMs,
      previewIntervalMs: 100,
      ingest: async (bytes) => {
        ingested.push(bytes);
      },
      previewEncoder: (_v, box) => ({
        width: 320,
        height: 180,
        jpegBase64: 'AAAA',
        faceBox: box,
      }),
      sendPreview: async (p) => {
        previews.push({ width: p.width, height: p.height });
      },
    });

    // Step 1: previewActive = false -> ingests face frame, sends 0 previews
    expect(loop.stepOnce()).toBe(true);
    expect(ingested).toHaveLength(1);
    expect(ingested[0]!.byteLength).toBe(FRAME_WIRE_LEN);
    const decodedFace = decodeLandmarkFrame(ingested[0]!);
    expect(decodedFace.faceFound).toBe(true);
    expect(decodedFace.landmarks).toHaveLength(NUM_LANDMARKS * 3);
    expect(previews).toHaveLength(0);

    // Step 2: previewActive = true -> sends preview
    loop.setPreviewActive(true);
    timeMs = 1100;
    detectFace = false;
    expect(loop.stepOnce()).toBe(true);
    expect(ingested).toHaveLength(2);
    const decodedEmpty = decodeLandmarkFrame(ingested[1]!);
    expect(decodedEmpty.faceFound).toBe(false);
    expect(decodedEmpty.landmarks).toHaveLength(0);
    expect(previews).toHaveLength(1);

    // Step 3: within 100ms throttle window -> preview is throttled
    timeMs = 1140;
    expect(loop.stepOnce()).toBe(true);
    expect(previews).toHaveLength(1);

    const health = loop.getWatchdog().snapshot(1200, 500);
    expect(health.frameCount).toBe(3);
    expect(health.stalled).toBe(false);
    expect(loop.getWatchdog().isStalled(1700, 500)).toBe(true);

    loop.stop();
  });

  it('VisionWatchdog records errors, skips, and FPS window', () => {
    const wd = new VisionWatchdog();
    wd.markFrame(100);
    wd.markFrame(200);
    wd.markSkipped();
    wd.markError('detector error');

    const snap = wd.snapshot(300, 500);
    expect(snap.frameCount).toBe(2);
    expect(snap.skippedFrames).toBe(1);
    expect(snap.errorCount).toBe(1);
    expect(snap.lastError).toBe('detector error');
    expect(snap.fps).toBe(2);
    expect(snap.stalled).toBe(false);
    expect(wd.isStalled(900, 500)).toBe(true);
  });

  it('emits CameraEvent modelMissing when face_landmarker.task is absent or returns HTML fallback', async () => {
    vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(null, { status: 404 }));

    const result = await createLocalFaceLandmarker();
    expect(result).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith('report_camera_event', {
      event: expect.objectContaining({ kind: 'modelMissing' }),
    });

    vi.clearAllMocks();
    vi.spyOn(globalThis, 'fetch').mockResolvedValue(
      new Response('<!doctype html><html><body>SPA</body></html>', {
        status: 200,
        headers: { 'content-type': 'text/html' },
      }),
    );

    const htmlResult = await createLocalFaceLandmarker();
    expect(htmlResult).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith('report_camera_event', {
      event: expect.objectContaining({ kind: 'modelMissing' }),
    });
  });

  it('CameraManager requests 1280x720@30fps and retries after 2s on track ended', async () => {
    vi.useFakeTimers();
    const endedListeners: Array<() => void> = [];
    const fakeTrack = {
      readyState: 'live',
      stop: vi.fn(),
      addEventListener: vi.fn((ev: string, cb: () => void) => {
        if (ev === 'ended') endedListeners.push(cb);
      }),
    };
    const fakeStream = {
      getVideoTracks: () => [fakeTrack],
      getTracks: () => [fakeTrack],
    } as unknown as MediaStream;

    const getUserMedia = vi.fn().mockResolvedValue(fakeStream);
    Object.defineProperty(navigator, 'mediaDevices', {
      value: {
        getUserMedia,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      },
      configurable: true,
    });

    const video = document.createElement('video');
    video.play = vi.fn().mockResolvedValue(undefined);

    const onStreamLost = vi.fn();
    const manager = new CameraManager(video, { retryDelayMs: 2000, onStreamLost });
    await manager.start();

    expect(getUserMedia).toHaveBeenCalledTimes(1);
    expect(getUserMedia).toHaveBeenCalledWith(
      expect.objectContaining({
        video: expect.objectContaining({
          width: { ideal: 1280 },
          height: { ideal: 720 },
          frameRate: { ideal: 30 },
        }),
      }),
    );

    // Simulate camera disconnect
    endedListeners[0]?.();
    await vi.advanceTimersByTimeAsync(0);
    expect(onStreamLost).toHaveBeenCalledTimes(1);

    // After 2000ms retry delay, getUserMedia is called again
    await vi.advanceTimersByTimeAsync(2000);
    expect(getUserMedia).toHaveBeenCalledTimes(2);

    manager.stop();
  });

  it('enumerateVideoInputDevices filters videoinputs and CameraManager switches devices cleanly on updateOptions', async () => {
    const stopA = vi.fn();
    const trackA = {
      label: 'Integrated Webcam',
      readyState: 'live',
      stop: stopA,
      getSettings: () => ({ width: 1280, height: 720, frameRate: 30 }),
      addEventListener: vi.fn(),
    };
    const trackB = {
      label: 'Logitech USB C920',
      readyState: 'live',
      stop: vi.fn(),
      getSettings: () => ({ width: 1920, height: 1080, frameRate: 30 }),
      addEventListener: vi.fn(),
    };

    const getUserMedia = vi
      .fn()
      .mockResolvedValueOnce({ getVideoTracks: () => [trackA], getTracks: () => [trackA] })
      .mockResolvedValueOnce({ getVideoTracks: () => [trackB], getTracks: () => [trackB] });
    const enumerateDevices = vi.fn().mockResolvedValue([
      { kind: 'audioinput', deviceId: 'mic-1', label: 'Mic' },
      { kind: 'videoinput', deviceId: 'cam-1', label: 'Integrated Webcam' },
      { kind: 'videoinput', deviceId: 'cam-2', label: 'Logitech USB C920' },
      { kind: 'videoinput', deviceId: 'cam-2', label: 'Duplicate' },
    ]);

    Object.defineProperty(navigator, 'mediaDevices', {
      value: {
        getUserMedia,
        enumerateDevices,
        addEventListener: vi.fn(),
        removeEventListener: vi.fn(),
      },
      configurable: true,
    });

    const devices = await enumerateVideoInputDevices();
    expect(devices).toEqual([
      { deviceId: 'cam-1', label: 'Integrated Webcam' },
      { deviceId: 'cam-2', label: 'Logitech USB C920' },
    ]);

    const video = document.createElement('video');
    video.play = vi.fn().mockResolvedValue(undefined);
    const manager = new CameraManager(video);
    await manager.start();

    await manager.updateOptions({ deviceId: 'cam-2', width: 1920, height: 1080, fps: 30 });

    expect(stopA).toHaveBeenCalledTimes(1);
    expect(getUserMedia).toHaveBeenNthCalledWith(
      2,
      expect.objectContaining({
        video: expect.objectContaining({
          deviceId: { exact: 'cam-2' },
          width: { ideal: 1920 },
          height: { ideal: 1080 },
          frameRate: { ideal: 30 },
        }),
      }),
    );

    manager.stop();
  });
});
