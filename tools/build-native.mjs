import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const env = { ...process.env };

if (process.platform === 'win32') {
  const userProfile = env.USERPROFILE || '';
  const localAppData = env.LOCALAPPDATA || '';
  const cargoBin = path.join(userProfile, '.cargo', 'bin');
  const gnuSelfContained = path.join(
    userProfile,
    '.rustup',
    'toolchains',
    'stable-x86_64-pc-windows-gnu',
    'lib',
    'rustlib',
    'x86_64-pc-windows-gnu',
    'bin',
    'self-contained',
  );

  let winlibsBin = '';
  const wingetDir = path.join(localAppData, 'Microsoft', 'WinGet', 'Packages');
  if (fs.existsSync(wingetDir)) {
    for (const entry of fs.readdirSync(wingetDir)) {
      if (entry.startsWith('BrechtSanders.WinLibs.POSIX.MSVCRT')) {
        const candidate = path.join(wingetDir, entry, 'mingw64', 'bin');
        if (fs.existsSync(candidate)) {
          winlibsBin = candidate;
          break;
        }
      }
    }
  }

  const parts = (env.PATH || '')
    .split(';')
    .filter((p) => p && p.toLowerCase() !== 'c:\\mingw\\bin');
  const prefix = [cargoBin, winlibsBin, gnuSelfContained].filter(Boolean);
  env.PATH = [...prefix, ...parts].join(';');
  env.CC_x86_64_pc_windows_gnu = 'x86_64-w64-mingw32-gcc.exe';

  if (!env.CARGO_TARGET_DIR && root.includes(' ')) {
    env.CARGO_TARGET_DIR = path.join(localAppData, 'GazeDesk', 'target');
  }
}

execFileSync('cargo', ['build', '--release', '-p', 'gazedesk-native'], {
  cwd: root,
  env,
  stdio: 'inherit',
});

const targetBase = env.CARGO_TARGET_DIR || path.join(root, 'target');
const dllPath = path.join(targetBase, 'release', 'gazedesk_native.dll');
if (!fs.existsSync(dllPath)) {
  throw new Error(`Expected native addon DLL not found at ${dllPath}`);
}

const nativeDir = path.join(root, 'electron', 'native');
fs.mkdirSync(nativeDir, { recursive: true });
fs.copyFileSync(dllPath, path.join(nativeDir, 'gazedesk_native.node'));

const distNativeDir = path.join(root, 'dist-electron', 'native');
fs.mkdirSync(distNativeDir, { recursive: true });
fs.copyFileSync(dllPath, path.join(distNativeDir, 'gazedesk_native.node'));

console.log(`Copied gazedesk_native.node to ${nativeDir}`);
