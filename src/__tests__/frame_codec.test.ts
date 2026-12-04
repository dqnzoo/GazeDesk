import { describe, expect, it } from 'vitest';
import {
  decodeLandmarkFrame,
  encodeLandmarkFrame,
  FRAME_WIRE_LEN,
  FRAME_WIRE_VERSION,
  LANDMARK_FLOATS,
} from '../vision/frame_codec';
import { ConfigSchema } from '../lib/schemas';

describe('frame_codec 5808-byte LE wire format', () => {
  it('encodes and decodes a full face frame with transform bit-for-bit', () => {
    const landmarks = new Float32Array(LANDMARK_FLOATS);
    for (let i = 0; i < LANDMARK_FLOATS; i++) {
      landmarks[i] = i * 0.0005;
    }
    const transform = new Float32Array([
      1, 0, 0, 0,
      0, 1, 0, 0,
      0, 0, 1, 0,
      0, 0, 0, 1,
    ]);

    const encoded = encodeLandmarkFrame({
      captureLagMs: 8.25,
      faceFound: true,
      landmarks,
      transform,
    });

    expect(encoded.byteLength).toBe(FRAME_WIRE_LEN);
    expect(encoded[0]).toBe(FRAME_WIRE_VERSION);
    expect(encoded[1]).toBe(0b11);
    expect(encoded[2]).toBe(0);
    expect(encoded[3]).toBe(0);

    const decoded = decodeLandmarkFrame(encoded);
    expect(decoded.faceFound).toBe(true);
    expect(decoded.captureLagMs).toBeCloseTo(8.25, 5);
    expect(decoded.transform).not.toBeNull();
    expect(Array.from(decoded.transform!)).toEqual(Array.from(transform));
    expect(decoded.landmarks.length).toBe(LANDMARK_FLOATS);
    expect(decoded.landmarks[42]).toBeCloseTo(landmarks[42]!, 6);
  });

  it('encodes and decodes empty-face frame with zeroed payload and length 0', () => {
    const encoded = encodeLandmarkFrame({
      captureLagMs: 1.5,
      faceFound: false,
      landmarks: new Float32Array(0),
      transform: null,
    });

    expect(encoded.byteLength).toBe(FRAME_WIRE_LEN);
    expect(encoded[1]).toBe(0);
    for (let i = 8; i < FRAME_WIRE_LEN; i++) {
      expect(encoded[i]).toBe(0);
    }

    const decoded = decodeLandmarkFrame(encoded);
    expect(decoded.faceFound).toBe(false);
    expect(decoded.transform).toBeNull();
    expect(decoded.landmarks.length).toBe(0);
  });
});

describe('ConfigSchema validation', () => {
  it('rejects mirrored press paired with tap on the same switch', () => {
    const result = ConfigSchema.safeParse({
      profile: 'default',
      camera: { deviceId: null, width: 1280, height: 720, fps: 30 },
      calibration: { points: 9, settleMs: 350, collectMs: 900, displayLatencyMs: 50 },
      filter: { mincutoff: 0.8, beta: 0.01, deadzonePx: 8 },
      fixation: { minMs: 150, dispersionPx: 60 },
      click: {
        mode: 'dwell+switch',
        dwellMs: 900,
        cooldownMs: 500,
        longBlinkMs: 600,
        doubleBlink: false,
        wink: false,
      },
      switches: {
        preset: 'action_command',
        inputs: {
          A: { type: 'key', key: 'F13', device: 'any' },
          B: { type: 'key', key: 'F14', device: 'any' },
        },
        debounceMs: 30,
        minPressMs: 0,
        latchMs: 100,
        maxHoldS: 60,
        tapMaxMs: 250,
        longPressMs: 600,
        doubleTapMs: 350,
        chordMs: 2000,
        swallow: true,
        snapOnPress: true,
        bindings: [
          { switch: 'A', gesture: 'press', action: 'mouse.current' },
          { switch: 'A', gesture: 'tap', action: 'mode.next' },
        ],
      },
      snap: { enabled: true, radiusPx: 120, hysteresis: 1.5 },
      safety: { panicHotkey: 'Ctrl+Alt+Shift+G', confirmRisky: true, autoPauseNoFaceS: 3 },
      ui: { largeMode: false, sounds: true, theme: 'auto' },
      privacy: { saveFrames: false, recordLandmarks: false },
    });

    expect(result.success).toBe(false);
  });
});
