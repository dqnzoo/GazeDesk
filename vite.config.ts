import { resolve } from 'node:path';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, 'src/windows/main/index.html'),
        vision: resolve(__dirname, 'src/windows/vision/index.html'),
        calibration: resolve(__dirname, 'src/windows/calibration/index.html'),
        overlay: resolve(__dirname, 'src/windows/overlay/index.html'),
        selector: resolve(__dirname, 'src/windows/selector/index.html'),
        keyboard: resolve(__dirname, 'src/windows/keyboard/index.html'),
        magnifier: resolve(__dirname, 'src/windows/magnifier/index.html'),
      },
    },
  },
});
