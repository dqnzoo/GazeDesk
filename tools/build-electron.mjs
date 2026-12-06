import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const electronTsConfig = path.join(root, 'electron', 'tsconfig.json');
const distElectron = path.join(root, 'dist-electron');
const tscJs = path.join(root, 'node_modules', 'typescript', 'bin', 'tsc');

execFileSync(process.execPath, [tscJs, '-p', electronTsConfig], {
  cwd: root,
  stdio: 'inherit',
});

fs.writeFileSync(
  path.join(distElectron, 'package.json'),
  JSON.stringify({ type: 'commonjs' }, null, 2) + '\n',
);

const iconsSrc = path.join(root, 'electron', 'icons');
const iconsDest = path.join(distElectron, 'icons');
if (fs.existsSync(iconsSrc)) {
  fs.mkdirSync(iconsDest, { recursive: true });
  for (const entry of fs.readdirSync(iconsSrc)) {
    fs.copyFileSync(path.join(iconsSrc, entry), path.join(iconsDest, entry));
  }
}

const nativeSrc = path.join(root, 'electron', 'native', 'gazedesk_native.node');
const nativeDestDir = path.join(distElectron, 'native');
if (fs.existsSync(nativeSrc)) {
  fs.mkdirSync(nativeDestDir, { recursive: true });
  fs.copyFileSync(nativeSrc, path.join(nativeDestDir, 'gazedesk_native.node'));
}

console.log('Built dist-electron/ successfully.');
