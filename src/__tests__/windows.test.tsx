// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { DEFAULT_CONFIG, DEFAULT_ENGINE_STATE, type EngineState } from '../lib/schemas';
import { useGazeDeskStore } from '../lib/stores';
import { CalibrationApp } from '../windows/calibration/App';
import { KeyboardApp } from '../windows/keyboard/App';
import { MagnifierApp } from '../windows/magnifier/App';
import { MainApp } from '../windows/main/App';
import { OverlayApp } from '../windows/overlay/App';
import { SelectorApp } from '../windows/selector/App';

type ListenHandler = (event: { payload: unknown }) => void;
const listeners = new Map<string, ListenHandler>();

let mockWindowPos = { x: 0, y: 0 };
let mockScaleFactor = 1;
let onMovedHandler: ((event: { payload: { x: number; y: number } }) => void) | null = null;
let onScaleChangedHandler: ((event: { payload: { scaleFactor: number } }) => void) | null = null;

vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: vi.fn(() => ({
    innerPosition: vi.fn(() => Promise.resolve(mockWindowPos)),
    scaleFactor: vi.fn(() => Promise.resolve(mockScaleFactor)),
    onMoved: vi.fn((cb: (event: { payload: { x: number; y: number } }) => void) => {
      onMovedHandler = cb;
      return Promise.resolve(() => {
        onMovedHandler = null;
      });
    }),
    onScaleChanged: vi.fn((cb: (event: { payload: { scaleFactor: number } }) => void) => {
      onScaleChangedHandler = cb;
      return Promise.resolve(() => {
        onScaleChangedHandler = null;
      });
    }),
  })),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn((cmd: string) => {
    if (cmd === 'get_config') return Promise.resolve(DEFAULT_CONFIG);
    if (cmd === 'list_profiles') {
      return Promise.resolve([
        {
          name: 'default',
          calibratedAt: '2026-12-05T10:00:00Z',
          medianErrorPx: 18.4,
          layoutMismatch: true,
          active: true,
        },
      ]);
    }
    if (cmd === 'save_config') return Promise.resolve([]);
    return Promise.resolve(undefined);
  }),
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn((eventName: string, cb: ListenHandler) => {
    listeners.set(eventName, cb);
    return Promise.resolve(() => {
      listeners.delete(eventName);
    });
  }),
}));

function resetStore(overrides: Partial<EngineState> = {}) {
  useGazeDeskStore.setState({
    engineState: { ...DEFAULT_ENGINE_STATE, ...overrides },
    config: structuredClone(DEFAULT_CONFIG),
    trackingQuality: null,
    calibrationPoint: null,
    calibrationResult: null,
    visionPreview: null,
    magnifierFrame: null,
    lastAlert: null,
    switchCaptured: null,
    cameraEvent: null,
  });
}

beforeEach(() => {
  listeners.clear();
  mockWindowPos = { x: 0, y: 0 };
  mockScaleFactor = 1;
  onMovedHandler = null;
  onScaleChangedHandler = null;
  vi.clearAllMocks();
  resetStore();
});

afterEach(() => {
  cleanup();
});

describe('Window UI components from mocked EngineState / IPC', () => {
  it('OverlayApp is strictly click-through and displays snap, dwell, risky, and hint banners without invoking commands', () => {
    resetStore({
      gazeValid: true,
      gazeX: 400,
      gazeY: 300,
      dwellPhase: 'dwelling',
      dwellProgress: 0.65,
      snapRect: { x: 350, y: 260, width: 140, height: 48 },
      snapLabel: 'Delete Message',
      riskyPending: 'Delete Message',
      cursorMode: 'frozen',
      freezeReason: 'physicalMouseOverride',
      browserA11yEmpty: true,
      driftHint: true,
    });

    render(<OverlayApp />);

    const root = screen.getByTestId('overlay-root');
    expect(root.className).toContain('pointer-events-none');
    expect(screen.getByTestId('snap-highlight')).toBeTruthy();
    expect(screen.getByText('Delete Message')).toBeTruthy();
    expect(screen.getByTestId('dwell-arc')).toBeTruthy();
    expect(screen.getByTestId('overlay-risky-cue').textContent).toContain('Delete Message');
    expect(screen.getByTestId('overlay-status-badge').textContent).toContain('Mouse override');
    expect(screen.getByTestId('overlay-browser-a11y-banner')).toBeTruthy();
    expect(screen.getByTestId('overlay-drift-banner')).toBeTruthy();

    // Overlay must never call invoke()
    expect(invoke).not.toHaveBeenCalled();
  });

  it('SelectorApp renders toolbar + 1500ms radial menu with menuHighlight and dispatches selector_choose', () => {
    resetStore({
      mode: 'right',
      menuOpen: true,
      menuHighlight: 2, // modeDouble
    });

    render(<SelectorApp />);

    expect(screen.getByTestId('selector-radial-menu')).toBeTruthy();
    expect(screen.getByTestId('radial-item-2').getAttribute('data-highlighted')).toBe('true');

    fireEvent.click(screen.getByTestId('selector-btn-undo'));
    expect(invoke).toHaveBeenCalledWith('selector_choose', { choice: 'undo' });

    fireEvent.click(screen.getByTestId('selector-lock-mode'));
    expect(invoke).toHaveBeenCalledWith('set_mode', { mode: 'right', locked: true });
  });

  it('KeyboardApp renders top-5 suggestions, symbols toggle, and latching Shift modifier', () => {
    resetStore({
      keyboardOpen: true,
      keyboardSuggestions: ['hello', 'help', 'here', 'home', 'happy', 'hidden'],
    });

    render(<KeyboardApp />);

    // Top-5 suggestions rendered, 6th excluded
    expect(screen.getByTestId('suggestion-hello')).toBeTruthy();
    expect(screen.getByTestId('suggestion-happy')).toBeTruthy();
    expect(screen.queryByTestId('suggestion-hidden')).toBeNull();

    fireEvent.click(screen.getByTestId('suggestion-hello'));
    expect(invoke).toHaveBeenCalledWith('keyboard_key', {
      payload: { kind: 'suggestion', value: 'hello', modifiers: [] },
    });

    // Latch Shift, press 'a', verify modifier sent & Shift unlatches
    fireEvent.click(screen.getByTestId('keyboard-mod-shift'));
    fireEvent.click(screen.getByTestId('keyboard-key-a'));
    expect(invoke).toHaveBeenCalledWith('keyboard_key', {
      payload: { kind: 'char', value: 'a', modifiers: ['Shift'] },
    });

    // Next press has empty modifiers
    fireEvent.click(screen.getByTestId('keyboard-key-b'));
    expect(invoke).toHaveBeenCalledWith('keyboard_key', {
      payload: { kind: 'char', value: 'b', modifiers: [] },
    });

    // Toggle symbols layer
    fireEvent.click(screen.getByTestId('keyboard-layer-toggle'));
    expect(screen.getByTestId('keyboard-key-1')).toBeTruthy();
  });

  it('MainApp renders privacy guide, Setup Coach quality issues, Settings validation, and Profile layout mismatch', async () => {
    render(<MainApp />);

    expect(screen.getByTestId('privacy-guide-banner')).toBeTruthy();

    // Emit tracking quality issue via store
    useGazeDeskStore.getState().setTrackingQuality({
      score: 0.42,
      issues: ['light', 'distance'],
      faceBox: [0.2, 0.2, 0.8, 0.8],
    });
    expect(await screen.findByTestId('quality-issue-light')).toBeTruthy();
    expect(screen.getByTestId('quality-issue-distance')).toBeTruthy();

    // Switch to Settings tab and trigger Switch Capture wizard
    fireEvent.click(screen.getByTestId('tab-settings'));
    expect(screen.getByTestId('settings-panel')).toBeTruthy();
    fireEvent.click(screen.getByTestId('capture-switch-a-btn'));
    expect(invoke).toHaveBeenCalledWith('start_switch_capture');
    expect(screen.getByTestId('switch-capture-banner')).toBeTruthy();

    // Switch to Profiles tab and verify layout mismatch prompt
    fireEvent.click(screen.getByTestId('tab-profiles'));
    await waitFor(() => {
      expect(screen.getByTestId('layout-mismatch-prompt')).toBeTruthy();
    });
  });

  it('CalibrationApp cancels on Esc and displays completion accuracy summary', async () => {
    render(<CalibrationApp />);

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(invoke).toHaveBeenCalledWith('cancel_calibration');

    listeners.get('calibration_result')?.({
      payload: {
        medianErrorPx: 22.5,
        rating: 'good',
        modelKind: 'RidgePoly2',
        regions: [{ region: 'center', medianErrorPx: 18.0, rating: 'good' }],
        passed: true,
        message: 'Calibration passed.',
      },
    });

    expect(await screen.findByTestId('calibration-summary')).toBeTruthy();
    expect(screen.getByText(/22\.5 px/)).toBeTruthy();
  });

  it('MagnifierApp dismisses on Esc and renders MagnifierFrame info', () => {
    useGazeDeskStore.getState().setMagnifierFrame({
      originX: 100,
      originY: 200,
      width: 4,
      height: 4,
      scale: 3,
      rgbaBase64: btoa(String.fromCharCode(...new Array(4 * 4 * 4).fill(255))),
    });

    render(<MagnifierApp />);
    expect(screen.getByTestId('magnifier-info').textContent).toContain('3.0x');

    fireEvent.keyDown(window, { key: 'Escape' });
    expect(invoke).toHaveBeenCalledWith('magnifier_dismiss');
  });

  it('OverlayApp converts negative/offset secondary-monitor physical coordinates and HiDPI scaleFactor=1.5 into CSS pixels', async () => {
    mockWindowPos = { x: -1920, y: 120 };
    mockScaleFactor = 1.5;

    resetStore({
      gazeValid: true,
      gazeX: -1320,
      gazeY: 420,
      snapRect: { x: -1470, y: 270, width: 150, height: 60 },
      snapLabel: 'Secondary Button',
    });

    render(<OverlayApp />);

    await waitFor(() => {
      const cursor = screen.getByTestId('gaze-cursor');
      expect(cursor.style.left).toBe('400px');
      expect(cursor.style.top).toBe('200px');
    });

    const snap = screen.getByTestId('snap-highlight');
    expect(snap.style.left).toBe('300px');
    expect(snap.style.top).toBe('100px');
    expect(snap.style.width).toBe('100px');
    expect(snap.style.height).toBe('40px');

    // Verify dynamic window move and scale change updates
    onMovedHandler?.({ payload: { x: -1620, y: 120 } });
    onScaleChangedHandler?.({ payload: { scaleFactor: 2 } });

    await waitFor(() => {
      const cursor = screen.getByTestId('gaze-cursor');
      expect(cursor.style.left).toBe('150px');
      expect(cursor.style.top).toBe('150px');
    });
  });

  it('CalibrationApp maps secondary-monitor physical point with scaleFactor=1.5 and handles non-finite medianErrorPx safely', async () => {
    mockWindowPos = { x: -1920, y: 0 };
    mockScaleFactor = 1.5;

    render(<CalibrationApp />);

    listeners.get('calibration_point')?.({
      payload: {
        index: 0,
        total: 9,
        x: -960,
        y: 540,
        phase: 'collect',
        progress: 0.5,
      },
    });

    await waitFor(() => {
      const target = screen.getByTestId('calibration-target');
      expect(target.style.left).toBe('640px');
      expect(target.style.top).toBe('360px');
    });

    listeners.get('calibration_result')?.({
      payload: {
        medianErrorPx: Number.NaN,
        rating: 'poor',
        modelKind: 'None',
        regions: [{ region: 'center', medianErrorPx: Number.POSITIVE_INFINITY, rating: 'poor' }],
        passed: false,
        message: 'Calibration failed: insufficient valid points.',
      },
    });

    const summary = await screen.findByTestId('calibration-summary');
    expect(summary.textContent).toContain('Median Error: N/A');
    expect(summary.textContent).toContain('N/A');
  });

  it('MainApp CalibrationPanel renders N/A safely when calibrationResult has non-finite medianErrorPx', async () => {
    useGazeDeskStore.getState().setCalibrationResult({
      medianErrorPx: Number.NaN,
      rating: 'poor',
      modelKind: 'None',
      regions: [{ region: 'top-left', medianErrorPx: Number.NaN, rating: 'poor' }],
      passed: false,
      message: 'Validation failed.',
    });

    render(<MainApp />);
    fireEvent.click(screen.getByTestId('tab-calibration'));

    const heatmap = await screen.findByTestId('calibration-heatmap');
    expect(heatmap.textContent).toContain('Overall Median Error: N/A');
  });
});
