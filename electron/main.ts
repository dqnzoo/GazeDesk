import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import {
  app,
  BrowserWindow,
  ipcMain,
  Menu,
  nativeImage,
  protocol,
  screen,
  session,
  Tray,
  type Rectangle,
} from 'electron';

interface RectI32 {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface MonitorInfo {
  id: string;
  name: string;
  rect: RectI32;
  scaleFactor: number;
  isPrimary: boolean;
}

interface WindowSyncPayload {
  paused: boolean;
  keyboardOpen: boolean;
  menuOpen: boolean;
  magnifierActive: boolean;
  magnifierBounds: RectI32 | null;
  gazeX: number;
  gazeY: number;
  primaryMonitor: RectI32;
}

interface NativeGazeDeskInstance {
  startEvents(cb: (json: string) => void): void;
  ingestFrame(bytes: Uint8Array): void;
  reportCameraEvent(eventJson: string): void;
  sendPreviewFrame(frameJson: string): void;
  isPreviewActive(): boolean;
  getConfigJson(): string;
  getEngineStateJson(): string;
  saveConfigJson(configJson: string): string;
  listProfilesJson(): string;
  selectProfileJson(name: string): string;
  deleteProfile(name: string): void;
  setPreviewActive(active: boolean): void;
  startSwitchCapture(): void;
  cancelSwitchCapture(): void;
  startCalibrationJson(monitorId: string | null, points: number | null, mode?: string | null): string;
  cancelCalibration(): void;
  quickCorrectionJson(): string;
  setMode(modeJson: string, locked: boolean): void;
  selectorChoose(choiceJson: string): void;
  keyboardKeyJson(payloadJson: string): void;
  pause(): void;
  resume(): void;
  undoLast(): void;
  confirmRisky(accepted: boolean): void;
  magnifierClick(x: number, y: number): void;
  magnifierDismiss(): void;
  getMonitorsJson(): string;
  applyWindowStyleHwnd(hwnd: Uint8Array, role: string, excludeFromCapture: boolean): boolean;
  clearMagnifierHwnd(): void;
  shutdown(): void;
}

interface NativeAddonModule {
  NativeGazeDesk: new (dataDir: string, logDir: string) => NativeGazeDeskInstance;
}

const MIME_BY_EXT: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.task': 'application/octet-stream',
  '.bin': 'application/octet-stream',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.txt': 'text/plain; charset=utf-8',
};

const COMMAND_ALLOWED_WINDOWS: Record<string, string[]> = {
  report_camera_event: ['vision'],
  report_camera_devices: ['vision'],
  send_preview_frame: ['vision'],
  get_preview_active: ['vision'],
  get_camera_devices: ['main'],
  refresh_camera_devices: ['main'],
  get_config: ['main', 'vision'],
  get_engine_state: ['main'],
  save_config: ['main'],
  list_profiles: ['main'],
  select_profile: ['main'],
  delete_profile: ['main'],
  set_preview_active: ['main'],
  start_switch_capture: ['main'],
  cancel_switch_capture: ['main'],
  start_calibration: ['main'],
  cancel_calibration: ['main', 'calibration'],
  quick_correction: ['main', 'selector'],
  set_mode: ['main', 'selector'],
  selector_choose: ['selector'],
  keyboard_key: ['keyboard'],
  pause: ['main', 'selector', 'keyboard'],
  resume: ['main', 'selector', 'keyboard'],
  confirm_risky: ['selector', 'main'],
  magnifier_click: ['magnifier'],
  magnifier_dismiss: ['magnifier'],
  quit_app: ['main'],
};

app.commandLine.appendSwitch('disable-features', 'CalculateNativeWinOcclusion');
app.commandLine.appendSwitch('disable-background-timer-throttling');
app.commandLine.appendSwitch('disable-renderer-backgrounding');

protocol.registerSchemesAsPrivileged([
  {
    scheme: 'gazedesk',
    privileges: {
      standard: true,
      secure: true,
      supportFetchAPI: true,
      corsEnabled: true,
      stream: true,
    },
  },
]);

function resolveUnpackedPath(...segments: string[]): string {
  const direct = path.join(__dirname, ...segments);
  if (__dirname.includes('app.asar')) {
    const unpacked = path.join(__dirname.replace('app.asar', 'app.asar.unpacked'), ...segments);
    if (fs.existsSync(unpacked)) {
      return unpacked;
    }
  }
  return direct;
}

const nodeRequire = createRequire(__filename);
const nativeAddonPath = resolveUnpackedPath('native', 'gazedesk_native.node');
const { NativeGazeDesk } = nodeRequire(nativeAddonPath) as NativeAddonModule;

const DEV_URL = process.env.GAZEDESK_DEV_URL?.trim() || '';
const PRELOAD_PATH = path.join(__dirname, 'preload.js');
const DIST_ROOT = path.resolve(__dirname, '..', 'dist');
const ICON_PNG_PATH = resolveUnpackedPath('icons', '32x32.png');
const ICON_ICO_PATH = resolveUnpackedPath('icons', 'icon.ico');

const windowsByLabel = new Map<string, BrowserWindow>();
const webContentsLabel = new Map<number, string>();

let nativeEngine: NativeGazeDeskInstance | null = null;
let tray: Tray | null = null;
let isQuitting = false;
let currentPaused = true;
let availableCameras: Array<{ deviceId: string; label: string; groupId?: string }> = [];

function windowEntryUrl(entry: string): string {
  if (DEV_URL) {
    return `${DEV_URL.replace(/\/$/, '')}/src/windows/${entry}/index.html`;
  }
  return `gazedesk://app/src/windows/${entry}/index.html`;
}

function registerWindow(label: string, win: BrowserWindow): void {
  windowsByLabel.set(label, win);
  const wcId = win.webContents.id;
  webContentsLabel.set(wcId, label);

  const emitMetricsEvents = () => {
    if (win.isDestroyed()) return;
    const phys = screen.dipToScreenRect(win, win.getContentBounds());
    const disp = screen.getDisplayMatching(win.getBounds());
    win.webContents.send('gazedesk:window-moved', { x: phys.x, y: phys.y });
    win.webContents.send('gazedesk:window-scale-changed', {
      scaleFactor: disp.scaleFactor > 0 ? disp.scaleFactor : 1,
    });
  };

  win.on('move', emitMetricsEvents);
  win.on('resize', emitMetricsEvents);
  win.on('closed', () => {
    windowsByLabel.delete(label);
    webContentsLabel.delete(wcId);
    if (label === 'magnifier') {
      nativeEngine?.clearMagnifierHwnd();
    }
  });
}

function physRectToDip(win: BrowserWindow | null, rect: RectI32): Rectangle {
  const safeRect: Rectangle = {
    x: Math.round(rect.x),
    y: Math.round(rect.y),
    width: Math.max(1, Math.round(rect.width)),
    height: Math.max(1, Math.round(rect.height)),
  };
  const dip = screen.screenToDipRect(win, safeRect);
  return {
    x: Math.round(dip.x),
    y: Math.round(dip.y),
    width: Math.max(1, Math.round(dip.width)),
    height: Math.max(1, Math.round(dip.height)),
  };
}

function baseWebPreferences(): Electron.WebPreferences {
  return {
    preload: PRELOAD_PATH,
    contextIsolation: true,
    nodeIntegration: false,
    sandbox: true,
    webSecurity: true,
  };
}

function createMainWindow(): BrowserWindow {
  const existing = windowsByLabel.get('main');
  if (existing && !existing.isDestroyed()) {
    return existing;
  }

  const icon = fs.existsSync(ICON_ICO_PATH)
    ? nativeImage.createFromPath(ICON_ICO_PATH)
    : nativeImage.createFromPath(ICON_PNG_PATH);

  const win = new BrowserWindow({
    title: 'GazeDesk',
    width: 1024,
    height: 740,
    resizable: true,
    show: false,
    icon: icon.isEmpty() ? undefined : icon,
    autoHideMenuBar: true,
    webPreferences: baseWebPreferences(),
  });

  registerWindow('main', win);

  win.on('close', (ev) => {
    if (isQuitting) return;
    if (currentPaused) {
      shutdownAndQuit();
      return;
    }
    ev.preventDefault();
    win.hide();
  });

  win.once('ready-to-show', () => {
    if (!win.isDestroyed()) {
      win.show();
    }
  });

  void win.loadURL(windowEntryUrl('main'));
  return win;
}

function createVisionWindow(): BrowserWindow {
  const existing = windowsByLabel.get('vision');
  if (existing && !existing.isDestroyed()) {
    return existing;
  }

  const win = new BrowserWindow({
    title: 'GazeDesk Vision',
    width: 64,
    height: 64,
    x: 0,
    y: 0,
    frame: false,
    transparent: true,
    opacity: 0.01,
    hasShadow: false,
    skipTaskbar: true,
    resizable: false,
    focusable: false,
    show: false,
    webPreferences: {
      ...baseWebPreferences(),
      backgroundThrottling: false,
    },
  });

  registerWindow('vision', win);
  win.on('close', (ev) => {
    if (!isQuitting) {
      ev.preventDefault();
    }
  });
  win.webContents.on('console-message', (ev) => {
    if (ev.level === 'error') {
      console.error(`[vision console] ${ev.message} (${ev.sourceId}:${ev.lineNumber})`);
    }
  });
  win.webContents.on('did-finish-load', () => {
    if (!win.isDestroyed() && nativeEngine) {
      win.webContents.send('gazedesk:event:preview_active', nativeEngine.isPreviewActive());
    }
  });
  win.setIgnoreMouseEvents(true, { forward: false });
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'overlay', false);
  win.showInactive();
  win.setIgnoreMouseEvents(true, { forward: false });
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'overlay', false);

  void win.loadURL(windowEntryUrl('vision'));
  return win;
}

function ensureOverlayWindow(label: string, physRect: RectI32): void {
  const existing = windowsByLabel.get(label);
  if (existing && !existing.isDestroyed()) {
    existing.setBounds(physRectToDip(existing, physRect));
    existing.setIgnoreMouseEvents(true, { forward: false });
    existing.setAlwaysOnTop(true, 'screen-saver');
    existing.showInactive();
    nativeEngine?.applyWindowStyleHwnd(existing.getNativeWindowHandle(), 'overlay', false);
    return;
  }

  const dip = physRectToDip(null, physRect);
  const win = new BrowserWindow({
    title: 'GazeDesk Overlay',
    x: dip.x,
    y: dip.y,
    width: dip.width,
    height: dip.height,
    frame: false,
    transparent: true,
    hasShadow: false,
    alwaysOnTop: true,
    skipTaskbar: true,
    resizable: false,
    focusable: false,
    show: false,
    webPreferences: baseWebPreferences(),
  });

  registerWindow(label, win);
  win.setBounds(physRectToDip(win, physRect));
  win.setAlwaysOnTop(true, 'screen-saver');
  win.setIgnoreMouseEvents(true, { forward: false });
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'overlay', false);
  win.showInactive();
  win.setIgnoreMouseEvents(true, { forward: false });
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'overlay', false);

  void win.loadURL(windowEntryUrl('overlay'));
}

function syncOverlayWindows(show: boolean): void {
  if (!show) {
    for (const [label, win] of windowsByLabel.entries()) {
      if (label === 'overlay' || label.startsWith('overlay-')) {
        if (!win.isDestroyed()) {
          win.hide();
        }
      }
    }
    return;
  }

  let monitors: MonitorInfo[] = [];
  try {
    if (nativeEngine) {
      monitors = JSON.parse(nativeEngine.getMonitorsJson()) as MonitorInfo[];
    }
  } catch {
    monitors = [];
  }

  monitors.forEach((mon, idx) => {
    const label = idx === 0 ? 'overlay' : `overlay-${idx}`;
    ensureOverlayWindow(label, mon.rect);
  });
}

function ensureToolWindow(
  label: string,
  title: string,
  entry: string,
  physRect: RectI32,
  excludeFromCapture: boolean,
): void {
  const existing = windowsByLabel.get(label);
  if (existing && !existing.isDestroyed()) {
    existing.setBounds(physRectToDip(existing, physRect));
    existing.setAlwaysOnTop(true, 'screen-saver');
    existing.showInactive();
    nativeEngine?.applyWindowStyleHwnd(
      existing.getNativeWindowHandle(),
      'tool',
      excludeFromCapture,
    );
    return;
  }

  const dip = physRectToDip(null, physRect);
  const win = new BrowserWindow({
    title,
    x: dip.x,
    y: dip.y,
    width: dip.width,
    height: dip.height,
    frame: false,
    alwaysOnTop: true,
    skipTaskbar: true,
    resizable: false,
    focusable: false,
    show: false,
    webPreferences: baseWebPreferences(),
  });

  registerWindow(label, win);
  win.setBounds(physRectToDip(win, physRect));
  win.setAlwaysOnTop(true, 'screen-saver');
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'tool', excludeFromCapture);
  win.showInactive();
  nativeEngine?.applyWindowStyleHwnd(win.getNativeWindowHandle(), 'tool', excludeFromCapture);

  void win.loadURL(windowEntryUrl(entry));
}

function closeWindowIfOpen(label: string): void {
  const win = windowsByLabel.get(label);
  if (win && !win.isDestroyed()) {
    win.close();
  }
}

function openCalibrationWindow(physRect: RectI32): void {
  const existing = windowsByLabel.get('calibration');
  if (existing && !existing.isDestroyed()) {
    existing.setBounds(physRectToDip(existing, physRect));
    existing.setAlwaysOnTop(true, 'screen-saver');
    existing.show();
    existing.focus();
    return;
  }

  const dip = physRectToDip(null, physRect);
  const win = new BrowserWindow({
    title: 'GazeDesk Calibration',
    x: dip.x,
    y: dip.y,
    width: dip.width,
    height: dip.height,
    frame: false,
    alwaysOnTop: true,
    skipTaskbar: true,
    resizable: false,
    focusable: true,
    show: false,
    webPreferences: baseWebPreferences(),
  });

  registerWindow('calibration', win);
  win.setBounds(physRectToDip(win, physRect));
  win.setAlwaysOnTop(true, 'screen-saver');
  win.once('ready-to-show', () => {
    if (!win.isDestroyed()) {
      win.show();
      win.focus();
    }
  });

  void win.loadURL(windowEntryUrl('calibration'));
}

function syncAuxWindows(sync: WindowSyncPayload): void {
  currentPaused = sync.paused;
  const primary = sync.primaryMonitor;

  syncOverlayWindows(!sync.paused);

  if (sync.keyboardOpen) {
    const kw = Math.max(640, Math.min(1280, Math.floor((primary.width * 7) / 10)));
    const kh = Math.max(260, Math.min(420, Math.floor(primary.height / 3)));
    const kx = primary.x + Math.floor((primary.width - kw) / 2);
    const ky = primary.y + primary.height - kh - 24;
    ensureToolWindow(
      'keyboard',
      'GazeDesk Keyboard',
      'keyboard',
      { x: kx, y: ky, width: kw, height: kh },
      false,
    );
  } else {
    closeWindowIfOpen('keyboard');
  }

  if (sync.menuOpen || !sync.paused) {
    const sw = Math.min(680, Math.max(1, primary.width));
    const sh = sync.menuOpen
      ? Math.min(440, Math.max(1, primary.height))
      : Math.min(96, Math.max(1, primary.height));
    const sx = primary.x + Math.floor((primary.width - sw) / 2);
    const maxY = primary.y + Math.max(0, primary.height - sh);
    const sy = Math.max(primary.y, Math.min(maxY, primary.y + 32));
    ensureToolWindow(
      'selector',
      'GazeDesk Selector',
      'selector',
      { x: sx, y: sy, width: sw, height: sh },
      false,
    );
  } else {
    closeWindowIfOpen('selector');
  }

  if (sync.magnifierActive) {
    const bounds = sync.magnifierBounds ?? {
      x: Math.max(
        primary.x,
        Math.min(
          primary.x + Math.max(0, primary.width - 180),
          Math.round(sync.gazeX) - 90,
        ),
      ),
      y: Math.max(
        primary.y,
        Math.min(
          primary.y + Math.max(0, primary.height - 180),
          Math.round(sync.gazeY) - 90,
        ),
      ),
      width: 180,
      height: 180,
    };
    const winW = Math.min(Math.max(1, primary.width), Math.max(1, bounds.width) * 2);
    const winH = Math.min(Math.max(1, primary.height), Math.max(1, bounds.height) * 2 + 48);
    const cx = bounds.x + Math.floor(bounds.width / 2);
    const cy = bounds.y + Math.floor(bounds.height / 2);
    const wx = Math.max(
      primary.x,
      Math.min(primary.x + Math.max(0, primary.width - winW), cx - Math.floor(winW / 2)),
    );
    const wy = Math.max(
      primary.y,
      Math.min(primary.y + Math.max(0, primary.height - winH), cy - Math.floor(winH / 2)),
    );
    ensureToolWindow(
      'magnifier',
      'GazeDesk Magnifier',
      'magnifier',
      { x: wx, y: wy, width: winW, height: winH },
      true,
    );
  } else {
    closeWindowIfOpen('magnifier');
  }
}

function broadcastEvent(event: string, payload: unknown): void {
  const channel = `gazedesk:event:${event}`;
  for (const win of windowsByLabel.values()) {
    if (!win.isDestroyed()) {
      win.webContents.send(channel, payload);
    }
  }
}

function sendEventToWindow(label: string, event: string, payload: unknown): void {
  const win = windowsByLabel.get(label);
  if (win && !win.isDestroyed()) {
    win.webContents.send(`gazedesk:event:${event}`, payload);
  }
}

function handleNativeEvent(rawJson: string): void {
  let msg: { event: string; payload: unknown };
  try {
    msg = JSON.parse(rawJson) as { event: string; payload: unknown };
  } catch {
    return;
  }

  switch (msg.event) {
    case 'window_sync':
      syncAuxWindows(msg.payload as WindowSyncPayload);
      break;
    case 'open_calibration':
      openCalibrationWindow(msg.payload as RectI32);
      break;
    case 'close_calibration':
      closeWindowIfOpen('calibration');
      break;
    case 'vision_reload': {
      const vision = windowsByLabel.get('vision');
      if (vision && !vision.isDestroyed()) {
        vision.webContents.reload();
      }
      break;
    }
    case 'tracking_quality':
    case 'vision_preview':
    case 'switch_captured':
      sendEventToWindow('main', msg.event, msg.payload);
      break;
    case 'preview_active':
      sendEventToWindow('vision', msg.event, msg.payload);
      break;
    case 'magnifier_frame':
      sendEventToWindow('magnifier', msg.event, msg.payload);
      break;
    case 'engine_state': {
      const st = msg.payload as { paused?: boolean };
      if (typeof st?.paused === 'boolean') {
        currentPaused = st.paused;
      }
      broadcastEvent('engine_state', msg.payload);
      break;
    }
    default:
      broadcastEvent(msg.event, msg.payload);
      break;
  }
}

function setupTray(): void {
  const icon = fs.existsSync(ICON_ICO_PATH)
    ? nativeImage.createFromPath(ICON_ICO_PATH)
    : nativeImage.createFromPath(ICON_PNG_PATH);

  tray = new Tray(icon);
  tray.setToolTip('GazeDesk');
  const menu = Menu.buildFromTemplate([
    {
      label: 'Start / Stop',
      click: () => {
        if (!nativeEngine) return;
        const state = JSON.parse(nativeEngine.getEngineStateJson()) as { paused: boolean };
        if (state.paused) nativeEngine.resume();
        else nativeEngine.pause();
      },
    },
    {
      label: 'Pause',
      click: () => nativeEngine?.pause(),
    },
    {
      label: 'Quick correction',
      click: () => nativeEngine?.quickCorrectionJson(),
    },
    {
      label: 'Undo',
      click: () => nativeEngine?.undoLast(),
    },
    {
      label: 'Settings',
      click: () => {
        const win = createMainWindow();
        win.show();
        if (win.isMinimized()) win.restore();
        win.focus();
      },
    },
    { type: 'separator' },
    {
      label: 'Exit',
      click: () => shutdownAndQuit(),
    },
  ]);
  tray.setContextMenu(menu);
  tray.on('click', () => {
    const win = createMainWindow();
    win.show();
    if (win.isMinimized()) win.restore();
    win.focus();
  });
}

function shutdownAndQuit(): void {
  if (isQuitting) return;
  isQuitting = true;
  for (const win of Array.from(windowsByLabel.values())) {
    if (!win.isDestroyed()) {
      win.destroy();
    }
  }
  try {
    nativeEngine?.shutdown();
  } catch {
    // Ignore shutdown errors during exit
  }
  nativeEngine = null;
  tray?.destroy();
  tray = null;
  app.quit();
}

function setupProtocolAndPermissions(): void {
  if (!DEV_URL) {
    protocol.handle('gazedesk', async (request) => {
      const url = new URL(request.url);
      let rel = decodeURIComponent(url.pathname).replace(/^\/+/, '');
      if (!rel) rel = 'src/windows/main/index.html';
      const resolved = path.resolve(DIST_ROOT, rel);
      if (!resolved.startsWith(DIST_ROOT) || !fs.existsSync(resolved) || fs.statSync(resolved).isDirectory()) {
        return new Response('Not Found', { status: 404 });
      }
      const ext = path.extname(resolved).toLowerCase();
      const contentType = MIME_BY_EXT[ext] ?? 'application/octet-stream';
      const data = await fs.promises.readFile(resolved);
      return new Response(data, {
        status: 200,
        headers: {
          'content-type': contentType,
          'content-length': String(data.byteLength),
        },
      });
    });

    session.defaultSession.webRequest.onHeadersReceived((details, callback) => {
      if (!details.url.startsWith('gazedesk://')) {
        callback({});
        return;
      }
      const headers = {
        ...details.responseHeaders,
        'Content-Security-Policy': [
          "default-src 'self' gazedesk:; script-src 'self' gazedesk: 'wasm-unsafe-eval'; worker-src 'self' gazedesk: blob:; connect-src 'self' gazedesk: blob:; img-src 'self' gazedesk: data: blob:; style-src 'self' gazedesk: 'unsafe-inline'",
        ],
      };
      callback({ responseHeaders: headers });
    });
  }

  const isVisionWebContents = (wc: Electron.WebContents | null): boolean => {
    if (!wc) return false;
    return webContentsLabel.get(wc.id) === 'vision';
  };

  session.defaultSession.setPermissionCheckHandler((webContents, permission) => {
    if (permission === 'media') {
      return isVisionWebContents(webContents);
    }
    return false;
  });

  session.defaultSession.setPermissionRequestHandler((webContents, permission, callback) => {
    if (permission === 'media') {
      callback(isVisionWebContents(webContents));
      return;
    }
    callback(false);
  });
}

function setupIpc(): void {
  ipcMain.on('gazedesk:ingest-frame', (event, bytes: Uint8Array) => {
    const label = webContentsLabel.get(event.sender.id);
    if (label !== 'vision' || !nativeEngine) return;
    try {
      nativeEngine.ingestFrame(bytes);
    } catch {
      // Ignore malformed frame packets
    }
  });

  ipcMain.handle('gazedesk:window-metrics', (event) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    if (!win || win.isDestroyed()) {
      return { originX: 0, originY: 0, scaleFactor: 1 };
    }
    const phys = screen.dipToScreenRect(win, win.getContentBounds());
    const disp = screen.getDisplayMatching(win.getBounds());
    return {
      originX: phys.x,
      originY: phys.y,
      scaleFactor: disp.scaleFactor > 0 ? disp.scaleFactor : 1,
    };
  });

  ipcMain.handle('gazedesk:command', (event, command: string, payload?: Record<string, unknown>) => {
    const senderWin = BrowserWindow.fromWebContents(event.sender);
    if (isQuitting || !nativeEngine || event.sender.isDestroyed() || senderWin?.isDestroyed()) {
      return undefined;
    }
    let label = webContentsLabel.get(event.sender.id);
    if (!label && senderWin) {
      for (const [k, w] of windowsByLabel.entries()) {
        if (w === senderWin) {
          label = k;
          break;
        }
      }
    }
    const resolvedLabel = label ?? 'unknown';
    const allowed = COMMAND_ALLOWED_WINDOWS[command];
    if (!allowed || !allowed.includes(resolvedLabel)) {
      if (isQuitting) {
        return undefined;
      }
      throw new Error(`unauthorized window '${resolvedLabel}' for command '${command}'`);
    }
    const engine = nativeEngine;
    if (!engine) {
      return undefined;
    }

    switch (command) {
      case 'report_camera_event':
        engine.reportCameraEvent(JSON.stringify(payload?.event));
        return undefined;
      case 'report_camera_devices': {
        const rawList = Array.isArray(payload?.devices) ? payload.devices : [];
        availableCameras = rawList
          .filter(
            (d): d is { deviceId: string; label?: unknown; groupId?: unknown } =>
              Boolean(d) && typeof d === 'object' && typeof d.deviceId === 'string' && d.deviceId.length > 0,
          )
          .map((d, idx) => ({
            deviceId: d.deviceId,
            label:
              typeof d.label === 'string' && d.label.trim().length > 0
                ? d.label.trim()
                : `Camera ${idx + 1}`,
            ...(typeof d.groupId === 'string' && d.groupId.length > 0 ? { groupId: d.groupId } : {}),
          }));
        sendEventToWindow('main', 'camera_devices', availableCameras);
        return undefined;
      }
      case 'get_camera_devices':
        return availableCameras;
      case 'refresh_camera_devices':
        sendEventToWindow('vision', 'refresh_camera_devices', null);
        return undefined;
      case 'send_preview_frame':
        engine.sendPreviewFrame(JSON.stringify(payload?.frame));
        return undefined;
      case 'get_preview_active':
        return engine.isPreviewActive();
      case 'get_config':
        return JSON.parse(engine.getConfigJson());
      case 'get_engine_state':
        return JSON.parse(engine.getEngineStateJson());
      case 'save_config': {
        const warnings = JSON.parse(engine.saveConfigJson(JSON.stringify(payload?.config)));
        try {
          const updated = JSON.parse(engine.getConfigJson()) as { camera?: unknown };
          if (updated?.camera) {
            sendEventToWindow('vision', 'camera_config', updated.camera);
          }
        } catch {
          // Ignore sync parse errors
        }
        return warnings;
      }
      case 'list_profiles':
        return JSON.parse(engine.listProfilesJson());
      case 'select_profile': {
        const info = JSON.parse(engine.selectProfileJson(String(payload?.name ?? '')));
        try {
          const updated = JSON.parse(engine.getConfigJson()) as { camera?: unknown };
          if (updated?.camera) {
            sendEventToWindow('vision', 'camera_config', updated.camera);
          }
        } catch {
          // Ignore sync parse errors
        }
        return info;
      }
      case 'delete_profile':
        engine.deleteProfile(String(payload?.name ?? ''));
        return undefined;
      case 'set_preview_active':
        engine.setPreviewActive(Boolean(payload?.active));
        return undefined;
      case 'start_switch_capture':
        engine.startSwitchCapture();
        return undefined;
      case 'cancel_switch_capture':
        engine.cancelSwitchCapture();
        return undefined;
      case 'start_calibration':
        return JSON.parse(
          engine.startCalibrationJson(
            typeof payload?.monitorId === 'string' ? payload.monitorId : null,
            typeof payload?.points === 'number' ? payload.points : null,
            typeof payload?.mode === 'string' ? payload.mode : null,
          ),
        );
      case 'cancel_calibration':
        engine.cancelCalibration();
        return undefined;
      case 'quick_correction':
        return JSON.parse(engine.quickCorrectionJson());
      case 'set_mode':
        engine.setMode(JSON.stringify(payload?.mode), Boolean(payload?.locked));
        return undefined;
      case 'selector_choose':
        engine.selectorChoose(JSON.stringify(payload?.choice));
        return undefined;
      case 'keyboard_key':
        engine.keyboardKeyJson(JSON.stringify(payload?.payload));
        return undefined;
      case 'pause':
        engine.pause();
        return undefined;
      case 'resume':
        engine.resume();
        return undefined;
      case 'confirm_risky':
        engine.confirmRisky(Boolean(payload?.accepted));
        return undefined;
      case 'magnifier_click':
        engine.magnifierClick(Number(payload?.x ?? 0), Number(payload?.y ?? 0));
        return undefined;
      case 'magnifier_dismiss':
        engine.magnifierDismiss();
        return undefined;
      case 'quit_app':
        setImmediate(() => shutdownAndQuit());
        return undefined;
      default:
        throw new Error(`unknown command '${command}'`);
    }
  });
}

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', () => {
    const win = windowsByLabel.get('main');
    if (win && !win.isDestroyed()) {
      if (win.isMinimized()) win.restore();
      win.show();
      win.focus();
    }
  });

  app.on('window-all-closed', () => {
    // Keep alive while tracking to tray unless shutdown requested.
    if (isQuitting) {
      app.quit();
    }
  });

  app.on('before-quit', () => {
    if (!isQuitting) {
      isQuitting = true;
      try {
        nativeEngine?.shutdown();
      } catch {
        // Ignore
      }
      nativeEngine = null;
    }
  });

  void app.whenReady().then(() => {
    setupProtocolAndPermissions();
    setupIpc();

    const dataDir = path.join(app.getPath('appData'), 'GazeDesk');
    const logDir = path.join(app.getPath('logs'));
    nativeEngine = new NativeGazeDesk(dataDir, logDir);
    nativeEngine.startEvents((json) => {
      if (json) {
        handleNativeEvent(json);
      }
    });

    const initialState = JSON.parse(nativeEngine.getEngineStateJson()) as { paused: boolean };
    currentPaused = initialState.paused;

    createMainWindow();
    createVisionWindow();
    if (!initialState.paused) {
      syncOverlayWindows(true);
    }
    setupTray();
  });
}
