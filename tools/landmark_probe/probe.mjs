import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const featuresPath = path.join(root, 'crates', 'gazedesk-core', 'src', 'features.rs');
const featuresSrc = fs.readFileSync(featuresPath, 'utf8');

const EXPECTED = {
  LEFT_EYE_OUTER: 33,
  LEFT_EYE_INNER: 133,
  LEFT_EAR_INDICES: [33, 160, 158, 133, 153, 144],
  LEFT_IRIS_CENTER: 468,
  LEFT_IRIS_RING: [468, 469, 470, 471, 472],
  RIGHT_EYE_INNER: 362,
  RIGHT_EYE_OUTER: 263,
  RIGHT_EAR_INDICES: [362, 385, 387, 263, 373, 380],
  RIGHT_IRIS_CENTER: 473,
  RIGHT_IRIS_RING: [473, 474, 475, 476, 477],
  POSE_INDICES: [1, 152, 33, 263, 61, 291],
};

function parseUsizeConst(src, name) {
  const re = new RegExp(`pub const ${name}:\\s*usize\\s*=\\s*(\\d+);`);
  const m = src.match(re);
  if (!m) throw new Error(`Missing constant ${name} in features.rs`);
  return Number(m[1]);
}

function parseArrayConst(src, name) {
  const re = new RegExp(`pub const ${name}:\\s*\\[usize;\\s*\\d+\\]\\s*=\\s*\\[([^\\]]+)\\];`);
  const m = src.match(re);
  if (!m) throw new Error(`Missing array constant ${name} in features.rs`);
  return m[1].split(',').map((s) => Number(s.trim()));
}

function parseRangeConst(src, name) {
  const re = new RegExp(`pub const ${name}:[^=]+=\\s*(\\d+)\\.\\.=(\\d+);`);
  const m = src.match(re);
  if (!m) throw new Error(`Missing range constant ${name} in features.rs`);
  const start = Number(m[1]);
  const end = Number(m[2]);
  const out = [];
  for (let i = start; i <= end; i++) out.push(i);
  return out;
}

const actual = {
  LEFT_EYE_OUTER: parseUsizeConst(featuresSrc, 'LEFT_EYE_OUTER'),
  LEFT_EYE_INNER: parseUsizeConst(featuresSrc, 'LEFT_EYE_INNER'),
  LEFT_EAR_INDICES: parseArrayConst(featuresSrc, 'LEFT_EAR_INDICES'),
  LEFT_IRIS_CENTER: parseUsizeConst(featuresSrc, 'LEFT_IRIS_CENTER'),
  LEFT_IRIS_RING: parseRangeConst(featuresSrc, 'LEFT_IRIS_RING'),
  RIGHT_EYE_INNER: parseUsizeConst(featuresSrc, 'RIGHT_EYE_INNER'),
  RIGHT_EYE_OUTER: parseUsizeConst(featuresSrc, 'RIGHT_EYE_OUTER'),
  RIGHT_EAR_INDICES: parseArrayConst(featuresSrc, 'RIGHT_EAR_INDICES'),
  RIGHT_IRIS_CENTER: parseUsizeConst(featuresSrc, 'RIGHT_IRIS_CENTER'),
  RIGHT_IRIS_RING: parseRangeConst(featuresSrc, 'RIGHT_IRIS_RING'),
  POSE_INDICES: parseArrayConst(featuresSrc, 'POSE_INDICES'),
};

let failures = 0;
for (const [key, expVal] of Object.entries(EXPECTED)) {
  const actVal = actual[key];
  const same = JSON.stringify(actVal) === JSON.stringify(expVal);
  if (!same) {
    console.error(`MISMATCH ${key}: expected ${JSON.stringify(expVal)}, got ${JSON.stringify(actVal)}`);
    failures++;
  } else {
    console.log(`OK ${key}: ${JSON.stringify(actVal)}`);
  }
}

// Verify all indices are strictly within 0..478 (MediaPipe FaceLandmarker with iris refinement)
const allIndices = new Set([
  actual.LEFT_EYE_OUTER,
  actual.LEFT_EYE_INNER,
  ...actual.LEFT_EAR_INDICES,
  ...actual.LEFT_IRIS_RING,
  actual.RIGHT_EYE_INNER,
  actual.RIGHT_EYE_OUTER,
  ...actual.RIGHT_EAR_INDICES,
  ...actual.RIGHT_IRIS_RING,
  ...actual.POSE_INDICES,
]);

for (const idx of allIndices) {
  if (!Number.isInteger(idx) || idx < 0 || idx >= 478) {
    console.error(`OUT OF RANGE landmark index: ${idx}`);
    failures++;
  }
}

// Verify EAR corner consistency: EAR[0] == outer/inner corner, EAR[3] == opposite corner
if (actual.LEFT_EAR_INDICES[0] !== actual.LEFT_EYE_OUTER || actual.LEFT_EAR_INDICES[3] !== actual.LEFT_EYE_INNER) {
  console.error('LEFT_EAR_INDICES horizontal corners must match LEFT_EYE_OUTER and LEFT_EYE_INNER');
  failures++;
}
if (actual.RIGHT_EAR_INDICES[0] !== actual.RIGHT_EYE_INNER || actual.RIGHT_EAR_INDICES[3] !== actual.RIGHT_EYE_OUTER) {
  console.error('RIGHT_EAR_INDICES horizontal corners must match RIGHT_EYE_INNER and RIGHT_EYE_OUTER');
  failures++;
}

// Synthetic geometry sanity check (mirrors gazedesk-core::features math)
function dist2d(a, b) {
  return Math.hypot(a[0] - b[0], a[1] - b[1]);
}
function computeEar(pts, indices) {
  const [p1, p2, p3, p4, p5, p6] = indices.map((i) => pts[i]);
  const horiz = dist2d(p1, p4);
  return (dist2d(p2, p6) + dist2d(p3, p5)) / (2 * horiz);
}
function computeIrisOffset(pts, cornerA, cornerB, irisIdx) {
  const a = pts[cornerA];
  const b = pts[cornerB];
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const w = Math.hypot(dx, dy);
  const ux = dx / w;
  const uy = dy / w;
  const vx = -uy;
  const vy = ux;
  const cx = 0.5 * (a[0] + b[0]);
  const cy = 0.5 * (a[1] + b[1]);
  const iris = pts[irisIdx];
  const rx = iris[0] - cx;
  const ry = iris[1] - cy;
  return [(rx * ux + ry * uy) / w, (rx * vx + ry * vy) / w];
}

const pts = Array.from({ length: 478 }, () => [0.5, 0.5]);
// Left eye width 0.06, EAR = 0.30, iris +0.10 along X
pts[33] = [0.40, 0.48];
pts[160] = [0.42, 0.471];
pts[158] = [0.44, 0.471];
pts[133] = [0.46, 0.48];
pts[153] = [0.44, 0.489];
pts[144] = [0.42, 0.489];
pts[468] = [0.436, 0.48];
// Right eye width 0.06, EAR = 0.30, iris +0.10 along X
pts[362] = [0.54, 0.48];
pts[385] = [0.56, 0.471];
pts[387] = [0.58, 0.471];
pts[263] = [0.60, 0.48];
pts[373] = [0.58, 0.489];
pts[380] = [0.56, 0.489];
pts[473] = [0.576, 0.48];

const earL = computeEar(pts, actual.LEFT_EAR_INDICES);
const earR = computeEar(pts, actual.RIGHT_EAR_INDICES);
const irisL = computeIrisOffset(pts, actual.LEFT_EYE_OUTER, actual.LEFT_EYE_INNER, actual.LEFT_IRIS_CENTER);
const irisR = computeIrisOffset(pts, actual.RIGHT_EYE_INNER, actual.RIGHT_EYE_OUTER, actual.RIGHT_IRIS_CENTER);

if (Math.abs(earL - 0.30) > 1e-4 || Math.abs(earR - 0.30) > 1e-4) {
  console.error(`Unexpected EAR: L=${earL}, R=${earR}`);
  failures++;
}
if (Math.abs(irisL[0] - 0.10) > 1e-4 || Math.abs(irisR[0] - 0.10) > 1e-4) {
  console.error(`Unexpected iris offset: L=${irisL}, R=${irisR}`);
  failures++;
}

console.log(`Geometry sanity check: EAR=[${earL.toFixed(3)}, ${earR.toFixed(3)}], irisL=[${irisL[0].toFixed(3)}, ${irisL[1].toFixed(3)}], irisR=[${irisR[0].toFixed(3)}, ${irisR[1].toFixed(3)}]`);

if (failures > 0) {
  process.exit(1);
}
console.log(`ALL ${allIndices.size} LANDMARK INDICES VERIFIED CLEANLY.`);
