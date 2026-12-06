import { contextBridge, ipcRenderer } from 'electron';

export interface WindowMetricsPayload {
  originX: number;
  originY: number;
  scaleFactor: number;
}

contextBridge.exposeInMainWorld('gazedesk', {
  ingestFrameBytes: (bytes: Uint8Array): void => {
    ipcRenderer.send('gazedesk:ingest-frame', bytes);
  },

  invoke: <T = unknown>(command: string, payload?: unknown): Promise<T> => {
    return ipcRenderer.invoke('gazedesk:command', command, payload) as Promise<T>;
  },

  on: (event: string, callback: (payload: unknown) => void): (() => void) => {
    const channel = `gazedesk:event:${event}`;
    const listener = (_ev: Electron.IpcRendererEvent, data: unknown) => {
      callback(data);
    };
    ipcRenderer.on(channel, listener);
    return () => {
      ipcRenderer.removeListener(channel, listener);
    };
  },

  getWindowMetrics: (): Promise<WindowMetricsPayload> => {
    return ipcRenderer.invoke('gazedesk:window-metrics') as Promise<WindowMetricsPayload>;
  },

  onWindowMoved: (callback: (pos: { x: number; y: number }) => void): (() => void) => {
    const listener = (_ev: Electron.IpcRendererEvent, data: { x: number; y: number }) => {
      callback(data);
    };
    ipcRenderer.on('gazedesk:window-moved', listener);
    return () => {
      ipcRenderer.removeListener('gazedesk:window-moved', listener);
    };
  },

  onWindowScaleChanged: (callback: (data: { scaleFactor: number }) => void): (() => void) => {
    const listener = (_ev: Electron.IpcRendererEvent, data: { scaleFactor: number }) => {
      callback(data);
    };
    ipcRenderer.on('gazedesk:window-scale-changed', listener);
    return () => {
      ipcRenderer.removeListener('gazedesk:window-scale-changed', listener);
    };
  },
});
