export const NUM_LANDMARKS = 478;
export const LANDMARK_FLOATS = NUM_LANDMARKS * 3; // 1434
export const FRAME_WIRE_VERSION = 1;
export const FRAME_WIRE_LEN = 5808;

const FLAG_FACE_FOUND = 0b0000_0001;
const FLAG_TRANSFORM_PRESENT = 0b0000_0010;

export interface WireLandmarkFrame {
  captureLagMs: number;
  faceFound: boolean;
  landmarks: Float32Array;
  transform: Float32Array | null;
}

export function encodeLandmarkFrame(frame: WireLandmarkFrame): Uint8Array {
  if (!Number.isFinite(frame.captureLagMs) || frame.captureLagMs < 0) {
    throw new RangeError('captureLagMs must be finite and >= 0');
  }
  if (frame.faceFound) {
    if (frame.landmarks.length !== LANDMARK_FLOATS) {
      throw new RangeError(`Expected ${LANDMARK_FLOATS} landmark floats, got ${frame.landmarks.length}`);
    }
    for (let i = 0; i < frame.landmarks.length; i++) {
      if (!Number.isFinite(frame.landmarks[i])) {
        throw new RangeError('Non-finite float in landmarks');
      }
    }
  } else if (frame.landmarks.length !== 0) {
    throw new RangeError('Empty-face frame must have 0 landmarks');
  }

  if (frame.transform !== null) {
    if (frame.transform.length !== 16) {
      throw new RangeError(`Expected 16 transform floats, got ${frame.transform.length}`);
    }
    for (let i = 0; i < 16; i++) {
      if (!Number.isFinite(frame.transform[i])) {
        throw new RangeError('Non-finite float in transform');
      }
    }
  }

  const bytes = new Uint8Array(FRAME_WIRE_LEN);
  const view = new DataView(bytes.buffer);

  bytes[0] = FRAME_WIRE_VERSION;
  let flags = 0;
  if (frame.faceFound) flags |= FLAG_FACE_FOUND;
  if (frame.transform !== null) flags |= FLAG_TRANSFORM_PRESENT;
  bytes[1] = flags;
  bytes[2] = 0;
  bytes[3] = 0;

  view.setFloat32(4, frame.captureLagMs, true);

  if (frame.transform !== null) {
    for (let i = 0; i < 16; i++) {
      view.setFloat32(8 + i * 4, frame.transform[i] ?? 0, true);
    }
  }

  if (frame.faceFound) {
    for (let i = 0; i < LANDMARK_FLOATS; i++) {
      view.setFloat32(72 + i * 4, frame.landmarks[i] ?? 0, true);
    }
  }

  return bytes;
}

export function decodeLandmarkFrame(bytes: Uint8Array): WireLandmarkFrame {
  if (bytes.byteLength !== FRAME_WIRE_LEN) {
    throw new RangeError(`Expected ${FRAME_WIRE_LEN} bytes, got ${bytes.byteLength}`);
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);

  const version = bytes[0];
  if (version !== FRAME_WIRE_VERSION) {
    throw new Error(`Unsupported wire version: ${String(version)}`);
  }

  const flags = bytes[1] ?? 0;
  if ((flags & ~(FLAG_FACE_FOUND | FLAG_TRANSFORM_PRESENT)) !== 0) {
    throw new Error(`Invalid flags byte: ${flags}`);
  }
  if ((bytes[2] ?? 0) !== 0 || (bytes[3] ?? 0) !== 0) {
    throw new Error('Reserved header bytes must be zero');
  }

  const captureLagMs = view.getFloat32(4, true);
  if (!Number.isFinite(captureLagMs) || captureLagMs < 0) {
    throw new Error('Invalid captureLagMs');
  }

  const faceFound = (flags & FLAG_FACE_FOUND) !== 0;
  const transformPresent = (flags & FLAG_TRANSFORM_PRESENT) !== 0;

  let transform: Float32Array | null = null;
  if (transformPresent) {
    transform = new Float32Array(16);
    for (let i = 0; i < 16; i++) {
      const val = view.getFloat32(8 + i * 4, true);
      if (!Number.isFinite(val)) throw new Error('Non-finite float in transform');
      transform[i] = val;
    }
  }

  let landmarks = new Float32Array(0);
  if (faceFound) {
    landmarks = new Float32Array(LANDMARK_FLOATS);
    for (let i = 0; i < LANDMARK_FLOATS; i++) {
      const val = view.getFloat32(72 + i * 4, true);
      if (!Number.isFinite(val)) throw new Error('Non-finite float in landmarks');
      landmarks[i] = val;
    }
  }

  return { captureLagMs, faceFound, landmarks, transform };
}
