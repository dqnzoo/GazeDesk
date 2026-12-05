import { describe, expect, it } from 'vitest';
import {
  bindingsForPreset,
  ConfigSchema,
  DEFAULT_CONFIG,
  filterToResponsiveness,
  responsivenessToFilter,
  validateConfig,
  type Config,
} from '../lib/schemas';

function cloneDefault(): Config {
  return structuredClone(DEFAULT_CONFIG);
}

describe('Config validation parity with Rust Config::validate()', () => {
  it('accepts DEFAULT_CONFIG cleanly', () => {
    const report = validateConfig(cloneDefault());
    expect(report.valid).toBe(true);
    expect(report.errors).toEqual([]);
    // Default has B double_tap -> DOUBLE_TAP_DELAY warning
    expect(report.warnings.some((w) => w.code === 'DOUBLE_TAP_DELAY')).toBe(true);
  });

  it('rejects press combined with delayed gesture on same switch', () => {
    const cfg = cloneDefault();
    cfg.switches.bindings = [
      { switch: 'A', gesture: 'press', action: 'mouse.left' },
      { switch: 'A', gesture: 'long_press', action: 'menu.open' },
    ];
    const report = validateConfig(cfg);
    expect(report.valid).toBe(false);
    expect(report.errors.some((e) => e.includes('press'))).toBe(true);
  });

  it('rejects duplicate (switch, gesture) bindings', () => {
    const cfg = cloneDefault();
    cfg.switches.bindings = [
      { switch: 'B', gesture: 'tap', action: 'mode.next' },
      { switch: 'B', gesture: 'tap', action: 'snap.toggle' },
    ];
    const report = validateConfig(cfg);
    expect(report.valid).toBe(false);
    expect(report.errors.some((e) => e.includes('Duplicate'))).toBe(true);
  });

  it('rejects B or AB bindings when inputs.B is null', () => {
    const cfg = cloneDefault();
    cfg.switches.inputs.B = null;
    cfg.switches.bindings = [{ switch: 'AB', gesture: 'chord', action: 'app.pause' }];
    const report = validateConfig(cfg);
    expect(report.valid).toBe(false);
    expect(report.errors.some((e) => e.includes('switches.inputs.B'))).toBe(true);
  });

  it('rejects out-of-range maxHoldS, dwellMs, calibration.points, and snap.radiusPx', () => {
    const badHold = cloneDefault();
    badHold.switches.maxHoldS = 601;
    expect(ConfigSchema.safeParse(badHold).success).toBe(false);

    const zeroHold = cloneDefault();
    zeroHold.switches.maxHoldS = 0;
    expect(ConfigSchema.safeParse(zeroHold).success).toBe(false);

    const badDwell = cloneDefault();
    badDwell.click.dwellMs = 300;
    expect(ConfigSchema.safeParse(badDwell).success).toBe(false);

    const badPoints = cloneDefault();
    // @ts-expect-error testing invalid runtime payload
    badPoints.calibration.points = 5;
    expect(ConfigSchema.safeParse(badPoints).success).toBe(false);

    const badRadius = cloneDefault();
    badRadius.snap.radiusPx = 200;
    expect(ConfigSchema.safeParse(badRadius).success).toBe(false);
  });

  it('emits NO_PAUSE_PATH and SWALLOWED_TYPING_KEY warnings', () => {
    const cfg = cloneDefault();
    cfg.switches.inputs.A = { type: 'key', key: 'Space', device: 'any' };
    cfg.switches.swallow = true;
    cfg.switches.bindings = [{ switch: 'A', gesture: 'press', action: 'mouse.current' }];
    cfg.ui.selectorPause = false;

    const report = validateConfig(cfg);
    expect(report.valid).toBe(true);
    expect(report.warnings.some((w) => w.code === 'NO_PAUSE_PATH')).toBe(true);
    expect(report.warnings.some((w) => w.code === 'SWALLOWED_TYPING_KEY')).toBe(true);
  });

  it('maps smoothing slider round-trip cleanly and builds valid presets', () => {
    const { mincutoff, beta } = responsivenessToFilter(0.5);
    expect(mincutoff).toBeCloseTo(0.9, 2);
    expect(beta).toBeGreaterThan(0.01);
    expect(filterToResponsiveness(mincutoff)).toBeCloseTo(0.5, 2);

    const oneBtn = bindingsForPreset('one_button', false);
    expect(oneBtn.every((b) => b.switch === 'A')).toBe(true);
  });
});
