export type ThemeMode = 'auto' | 'dark' | 'light' | 'high-contrast';

export interface AccessibilityPalette {
  bg: string;
  surface: string;
  surfaceAlt: string;
  border: string;
  text: string;
  muted: string;
  accent: string;
  accentText: string;
  success: string;
  warn: string;
  danger: string;
}

export interface AccessibilityTokens {
  theme: Exclude<ThemeMode, 'auto'>;
  minTargetPx: number;
  fontSizePx: number;
  gapPx: number;
  focusRingPx: number;
  palette: AccessibilityPalette;
}

export function resolveThemeMode(theme: string | ThemeMode = 'auto'): Exclude<ThemeMode, 'auto'> {
  if (theme === 'light' || theme === 'dark' || theme === 'high-contrast') {
    return theme;
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    if (window.matchMedia('(prefers-contrast: more)').matches) {
      return 'high-contrast';
    }
    if (window.matchMedia('(prefers-color-scheme: light)').matches) {
      return 'light';
    }
  }
  return 'dark';
}

const PALETTES: Record<Exclude<ThemeMode, 'auto'>, AccessibilityPalette> = {
  dark: {
    bg: '#020617',
    surface: '#0f172a',
    surfaceAlt: '#1e293b',
    border: '#334155',
    text: '#f8fafc',
    muted: '#94a3b8',
    accent: '#38bdf8',
    accentText: '#020617',
    success: '#22c55e',
    warn: '#f59e0b',
    danger: '#ef4444',
  },
  light: {
    bg: '#f8fafc',
    surface: '#ffffff',
    surfaceAlt: '#e2e8f0',
    border: '#cbd5e1',
    text: '#0f172a',
    muted: '#475569',
    accent: '#0284c7',
    accentText: '#ffffff',
    success: '#15803d',
    warn: '#b45309',
    danger: '#dc2626',
  },
  'high-contrast': {
    bg: '#000000',
    surface: '#0a0a0a',
    surfaceAlt: '#171717',
    border: '#ffffff',
    text: '#ffffff',
    muted: '#e5e5e5',
    accent: '#00e5ff',
    accentText: '#000000',
    success: '#00ff66',
    warn: '#ffd600',
    danger: '#ff4d4d',
  },
};

export function getAccessibilityTokens(
  largeMode: boolean,
  theme: string | ThemeMode = 'auto',
): AccessibilityTokens {
  const resolved = resolveThemeMode(theme);
  const palette = PALETTES[resolved];

  return largeMode
    ? { theme: resolved, minTargetPx: 96, fontSizePx: 20, gapPx: 14, focusRingPx: 4, palette }
    : { theme: resolved, minTargetPx: 64, fontSizePx: 16, gapPx: 10, focusRingPx: 3, palette };
}

export type ChimeKind = 'click' | 'dwell' | 'success' | 'alert' | 'pause';

let sharedAudioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const Ctor =
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  if (!sharedAudioCtx) {
    sharedAudioCtx = new Ctor();
  }
  return sharedAudioCtx;
}

/**
 * Plays a gentle Web Audio API chime when `soundsEnabled` is true.
 * Safe no-op in headless/jsdom environments without AudioContext.
 */
export function playChime(kind: ChimeKind, soundsEnabled: boolean): void {
  if (!soundsEnabled) return;
  const ctx = getAudioContext();
  if (!ctx) return;

  try {
    if (ctx.state === 'suspended') {
      void ctx.resume();
    }
    const now = ctx.currentTime;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = 'sine';

    const specs: Record<ChimeKind, { freq: number; endFreq: number; dur: number; vol: number }> = {
      click: { freq: 580, endFreq: 660, dur: 0.08, vol: 0.08 },
      dwell: { freq: 440, endFreq: 520, dur: 0.06, vol: 0.05 },
      success: { freq: 523.25, endFreq: 783.99, dur: 0.16, vol: 0.09 },
      alert: { freq: 340, endFreq: 260, dur: 0.18, vol: 0.09 },
      pause: { freq: 420, endFreq: 310, dur: 0.14, vol: 0.07 },
    };

    const spec = specs[kind];
    osc.frequency.setValueAtTime(spec.freq, now);
    osc.frequency.exponentialRampToValueAtTime(spec.endFreq, now + spec.dur);

    gain.gain.setValueAtTime(0.001, now);
    gain.gain.linearRampToValueAtTime(spec.vol, now + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + spec.dur);

    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now);
    osc.stop(now + spec.dur + 0.01);
  } catch {
    // Ignore audio hardware/context errors in restricted environments
  }
}
