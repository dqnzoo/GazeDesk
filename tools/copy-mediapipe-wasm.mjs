import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const srcDir = path.join(root, 'node_modules', '@mediapipe', 'tasks-vision', 'wasm');
const destDir = path.join(root, 'public', 'mediapipe');

if (!fs.existsSync(srcDir)) {
  console.error(`MediaPipe WASM source directory not found: ${srcDir}`);
  process.exit(1);
}

fs.mkdirSync(destDir, { recursive: true });
for (const entry of fs.readdirSync(srcDir)) {
  fs.copyFileSync(path.join(srcDir, entry), path.join(destDir, entry));
}
console.log(`Copied MediaPipe WASM files to ${destDir}`);
