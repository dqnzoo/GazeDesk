import { z } from 'zod';

export const RectI32Schema = z.object({
  x: z.number().int(),
  y: z.number().int(),
  width: z.number().int(),
  height: z.number().int(),
});

export const MouseButtonSchema = z.enum(['left', 'right', 'middle']);
export const InteractionModeSchema = z.enum(['left', 'right', 'double', 'middle', 'drag', 'scroll']);
export const CursorModeSchema = z.enum(['gaze', 'frozen', 'assisted']);
export const DwellPhaseSchema = z.enum(['idle', 'armed', 'dwelling', 'fire', 'cooldown']);
export const FreezeReasonSchema = z.enum([
  'blink',
  'paused',
  'menuOpen',
  'buttonHeld',
  'physicalMouseOverride',
  'lowConfidence',
  'watchdogTimeout',
  'calibration',
]);

export const EngineStateSchema = z.object({
  mode: InteractionModeSchema,
  modeLocked: z.boolean(),
  dwellPhase: DwellPhaseSchema,
  dwellProgress: z.number(),
  snapRect: RectI32Schema.nullable(),
  snapLabel: z.string().nullable(),
  gazeX: z.number(),
  gazeY: z.number(),
  gazeValid: z.boolean(),
  gazeConfidence: z.number(),
  heldButtons: z.array(MouseButtonSchema),
  paused: z.boolean(),
  locked: z.boolean(),
  cursorMode: CursorModeSchema,
  freezeReason: FreezeReasonSchema.nullable(),
  dragActive: z.boolean(),
  menuOpen: z.boolean(),
  menuHighlight: z.number().int(),
  keyboardOpen: z.boolean(),
  keyboardSuggestions: z.array(z.string()),
  magnifierActive: z.boolean(),
  magnifierBounds: RectI32Schema.nullable(),
  driftHint: z.boolean(),
  browserA11yEmpty: z.boolean(),
  riskyPending: z.string().nullable(),
  lastError: z.string().nullable(),
});

export const CalibrationMethodSchema = z.enum(['head_and_eye', 'eyes_only']);

export const CalibrationPhaseSchema = z.enum([
  'reminder',
  'settle',
  'collect',
  'validating',
  'complete',
  'cancelled',
]);

export const CalibrationPointEventSchema = z.object({
  index: z.number().int(),
  total: z.number().int(),
  x: z.number().int(),
  y: z.number().int(),
  phase: CalibrationPhaseSchema,
  progress: z.number(),
  stage: z.string().nullable().optional(),
  instruction: z.string().nullable().optional(),
});

export const RegionAccuracySchema = z.object({
  region: z.string(),
  medianErrorPx: z.number(),
  rating: z.enum(['good', 'ok', 'poor']),
});

export const CalibrationResultSchema = z.object({
  medianErrorPx: z.number(),
  rating: z.enum(['good', 'ok', 'poor']),
  modelKind: z.string(),
  regions: z.array(RegionAccuracySchema),
  passed: z.boolean(),
  message: z.string(),
});

export const QualityIssueSchema = z.enum(['light', 'distance', 'angle', 'eyesHidden', 'glare']);

export const TrackingQualityEventSchema = z.object({
  score: z.number(),
  issues: z.array(QualityIssueSchema),
  faceBox: z.tuple([z.number(), z.number(), z.number(), z.number()]).nullable(),
});

export const CameraEventKindSchema = z.enum([
  'started',
  'lost',
  'permissionDenied',
  'gpuFallback',
  'modelMissing',
]);

export const CameraEventSchema = z.object({
  kind: CameraEventKindSchema,
  detail: z.string(),
});

export const VisionPreviewFrameSchema = z.object({
  width: z.number().int(),
  height: z.number().int(),
  jpegBase64: z.string(),
  faceBox: z.tuple([z.number(), z.number(), z.number(), z.number()]).nullable(),
});

export const SelectorChoiceSchema = z.enum([
  'modeLeft',
  'modeRight',
  'modeDouble',
  'modeMiddle',
  'modeDrag',
  'modeScroll',
  'toggleKeyboard',
  'togglePause',
  'openMagnifier',
  'toggleSnap',
  'quickCorrection',
  'undo',
]);

export const KeyboardKeyPayloadSchema = z.object({
  kind: z.enum(['char', 'vk', 'shortcut', 'suggestion']),
  value: z.string(),
  modifiers: z.array(z.string()),
});

export const ConfigWarningSchema = z.object({
  code: z.string(),
  message: z.string(),
});

export const MonitorInfoSchema = z.object({
  id: z.string(),
  name: z.string(),
  rect: RectI32Schema,
  scaleFactor: z.number(),
  isPrimary: z.boolean(),
});

export const MonitorLayoutSignatureSchema = z.object({
  virtualDesktop: RectI32Schema,
  monitors: z.array(MonitorInfoSchema),
});

export const ProfileInfoSchema = z.object({
  name: z.string(),
  calibratedAt: z.string().nullable(),
  medianErrorPx: z.number().nullable(),
  layoutMismatch: z.boolean(),
  active: z.boolean(),
});

export const MagnifierFrameSchema = z.object({
  originX: z.number().int(),
  originY: z.number().int(),
  width: z.number().int(),
  height: z.number().int(),
  scale: z.number(),
  rgbaBase64: z.string(),
});

export const SystemAlertSchema = z.object({
  level: z.enum(['info', 'warn', 'error']),
  code: z.string(),
  message: z.string(),
});

export const SwitchCapturedEventSchema = z.object({
  sourceType: z.string(),
  keyOrButton: z.string(),
  deviceId: z.string(),
});

export const SwitchInputSpecSchema = z.object({
  type: z.enum(['key', 'mouse', 'gamepad', 'hid']),
  key: z.string().min(1),
  device: z.string().min(1),
});

export const SwitchPresetSchema = z.enum(['one_button', 'mouse_buttons', 'action_command', 'custom']);
export const SwitchTargetSchema = z.enum(['A', 'B', 'AB']);
export const SwitchGestureSchema = z.enum([
  'press',
  'tap',
  'double_tap',
  'long_press',
  'hold',
  'chord',
]);

export const SwitchBindingSchema = z.object({
  switch: SwitchTargetSchema,
  gesture: SwitchGestureSchema,
  action: z.string().min(1),
});

export const CameraDeviceInfoSchema = z.object({
  deviceId: z.string(),
  label: z.string(),
  groupId: z.string().optional(),
});

export const CAMERA_RESOLUTION_PRESETS: Array<{
  id: string;
  label: string;
  width: number;
  height: number;
  fps: number;
}> = [
  { id: '1280x720@30', label: '720p • 30 fps (Recommended)', width: 1280, height: 720, fps: 30 },
  { id: '1920x1080@30', label: '1080p • 30 fps (High Detail)', width: 1920, height: 1080, fps: 30 },
  { id: '1280x720@60', label: '720p • 60 fps (Low Latency)', width: 1280, height: 720, fps: 60 },
  { id: '640x480@30', label: '480p • 30 fps (Low CPU)', width: 640, height: 480, fps: 30 },
];

export const ConfigSchema = z
  .object({
    profile: z.string().min(1),
    camera: z.object({
      deviceId: z.string().nullable(),
      width: z.number().int().positive(),
      height: z.number().int().positive(),
      fps: z.number().int().positive(),
    }),
    calibration: z.object({
      mode: CalibrationMethodSchema.default('head_and_eye'),
      points: z.union([z.literal(4), z.literal(9), z.literal(13)]),
      settleMs: z.number().int().nonnegative(),
      collectMs: z.number().int().positive(),
      displayLatencyMs: z.number().int().nonnegative(),
    }),
    filter: z.object({
      mincutoff: z.number().positive(),
      beta: z.number().nonnegative(),
      deadzonePx: z.number().int().nonnegative(),
    }),
    fixation: z.object({
      minMs: z.number().int().positive(),
      dispersionPx: z.number().int().positive(),
    }),
    click: z.object({
      mode: z.string().min(1),
      dwellMs: z.number().int().min(400).max(2500),
      cooldownMs: z.number().int().nonnegative(),
      longBlinkMs: z.number().int().positive(),
      doubleBlink: z.boolean(),
      wink: z.boolean(),
    }),
    switches: z.object({
      preset: SwitchPresetSchema,
      inputs: z.object({
        A: SwitchInputSpecSchema,
        B: SwitchInputSpecSchema.nullable(),
      }),
      debounceMs: z.number().int().nonnegative(),
      minPressMs: z.number().int().nonnegative(),
      latchMs: z.number().int().nonnegative(),
      maxHoldS: z.number().int().min(1).max(600),
      tapMaxMs: z.number().int().positive(),
      longPressMs: z.number().int().positive(),
      doubleTapMs: z.number().int().positive(),
      chordMs: z.number().int().positive(),
      swallow: z.boolean(),
      snapOnPress: z.boolean(),
      bindings: z.array(SwitchBindingSchema),
    }),
    snap: z.object({
      enabled: z.boolean(),
      radiusPx: z.number().int().min(60).max(160),
      hysteresis: z.number().positive(),
    }),
    safety: z.object({
      panicHotkey: z.string().min(1),
      confirmRisky: z.boolean(),
      autoPauseNoFaceS: z.number().int().positive(),
    }),
    ui: z.object({
      largeMode: z.boolean(),
      sounds: z.boolean(),
      theme: z.string().min(1),
      selectorPause: z.boolean().optional().default(true),
    }),
    privacy: z.object({
      saveFrames: z.boolean(),
      recordLandmarks: z.boolean(),
    }),
  })
  .superRefine((cfg, ctx) => {
    const seen = new Set<string>();
    const hasPress = new Set<string>();
    const hasDelayed = new Map<string, string>();

    for (const b of cfg.switches.bindings) {
      if ((b.switch === 'B' || b.switch === 'AB') && cfg.switches.inputs.B === null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          message: `Binding for ${b.switch} requires switches.inputs.B`,
          path: ['switches', 'bindings'],
        });
      }
      const key = `${b.switch}:${b.gesture}`;
      if (seen.has(key)) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          message: `Duplicate binding (${b.switch}, ${b.gesture})`,
          path: ['switches', 'bindings'],
        });
      }
      seen.add(key);

      if (b.gesture === 'press') {
        hasPress.add(b.switch);
      } else if (b.gesture === 'tap' || b.gesture === 'double_tap' || b.gesture === 'long_press') {
        hasDelayed.set(b.switch, b.gesture);
      }
    }

    for (const sw of hasPress) {
      const delayed = hasDelayed.get(sw);
      if (delayed) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          message: `Switch ${sw} cannot combine mirrored 'press' with '${delayed}'`,
          path: ['switches', 'bindings'],
        });
      }
    }
  });

export type RectI32 = z.infer<typeof RectI32Schema>;
export type MouseButton = z.infer<typeof MouseButtonSchema>;
export type CursorMode = z.infer<typeof CursorModeSchema>;
export type DwellPhase = z.infer<typeof DwellPhaseSchema>;
export type FreezeReason = z.infer<typeof FreezeReasonSchema>;
export type CalibrationMethod = z.infer<typeof CalibrationMethodSchema>;
export type CalibrationPhase = z.infer<typeof CalibrationPhaseSchema>;
export type RegionAccuracy = z.infer<typeof RegionAccuracySchema>;
export type CameraEventKind = z.infer<typeof CameraEventKindSchema>;
export type EngineState = z.infer<typeof EngineStateSchema>;
export type Config = z.infer<typeof ConfigSchema>;
export type CameraEvent = z.infer<typeof CameraEventSchema>;
export type CameraDeviceInfo = z.infer<typeof CameraDeviceInfoSchema>;
export type CalibrationPointEvent = z.infer<typeof CalibrationPointEventSchema>;
export type CalibrationResult = z.infer<typeof CalibrationResultSchema>;
export type TrackingQualityEvent = z.infer<typeof TrackingQualityEventSchema>;
export type QualityIssue = z.infer<typeof QualityIssueSchema>;
export type VisionPreviewFrame = z.infer<typeof VisionPreviewFrameSchema>;
export type SelectorChoice = z.infer<typeof SelectorChoiceSchema>;
export type KeyboardKeyPayload = z.infer<typeof KeyboardKeyPayloadSchema>;
export type ConfigWarning = z.infer<typeof ConfigWarningSchema>;
export type MonitorInfo = z.infer<typeof MonitorInfoSchema>;
export type MonitorLayoutSignature = z.infer<typeof MonitorLayoutSignatureSchema>;
export type ProfileInfo = z.infer<typeof ProfileInfoSchema>;
export type MagnifierFrame = z.infer<typeof MagnifierFrameSchema>;
export type SystemAlert = z.infer<typeof SystemAlertSchema>;
export type SwitchCapturedEvent = z.infer<typeof SwitchCapturedEventSchema>;
export type SwitchPreset = z.infer<typeof SwitchPresetSchema>;
export type SwitchTarget = z.infer<typeof SwitchTargetSchema>;
export type SwitchGesture = z.infer<typeof SwitchGestureSchema>;
export type SwitchBinding = z.infer<typeof SwitchBindingSchema>;
export type SwitchInputSpec = z.infer<typeof SwitchInputSpecSchema>;
export type InteractionMode = z.infer<typeof InteractionModeSchema>;

export const DEFAULT_ENGINE_STATE: EngineState = {
  mode: 'left',
  modeLocked: false,
  dwellPhase: 'idle',
  dwellProgress: 0,
  snapRect: null,
  snapLabel: null,
  gazeX: 0,
  gazeY: 0,
  gazeValid: false,
  gazeConfidence: 0,
  heldButtons: [],
  paused: false,
  locked: false,
  cursorMode: 'gaze',
  freezeReason: null,
  dragActive: false,
  menuOpen: false,
  menuHighlight: 0,
  keyboardOpen: false,
  keyboardSuggestions: [],
  magnifierActive: false,
  magnifierBounds: null,
  driftHint: false,
  browserA11yEmpty: false,
  riskyPending: null,
  lastError: null,
};

export const DEFAULT_CONFIG: Config = {
  profile: 'default',
  camera: { deviceId: null, width: 1280, height: 720, fps: 30 },
  calibration: {
    mode: 'head_and_eye',
    points: 9,
    settleMs: 350,
    collectMs: 900,
    displayLatencyMs: 50,
  },
  filter: { mincutoff: 0.8, beta: 0.01, deadzonePx: 8 },
  fixation: { minMs: 150, dispersionPx: 60 },
  click: {
    mode: 'dwell+switch',
    dwellMs: 900,
    cooldownMs: 500,
    longBlinkMs: 600,
    doubleBlink: false,
    wink: false,
  },
  switches: {
    preset: 'action_command',
    inputs: {
      A: { type: 'key', key: 'F13', device: 'any' },
      B: { type: 'key', key: 'F14', device: 'any' },
    },
    debounceMs: 30,
    minPressMs: 0,
    latchMs: 100,
    maxHoldS: 60,
    tapMaxMs: 250,
    longPressMs: 600,
    doubleTapMs: 350,
    chordMs: 2000,
    swallow: true,
    snapOnPress: true,
    bindings: [
      { switch: 'A', gesture: 'press', action: 'mouse.current' },
      { switch: 'B', gesture: 'tap', action: 'mode.next' },
      { switch: 'B', gesture: 'long_press', action: 'menu.open' },
      { switch: 'B', gesture: 'double_tap', action: 'snap.toggle' },
      { switch: 'AB', gesture: 'chord', action: 'app.pause' },
    ],
  },
  snap: { enabled: true, radiusPx: 120, hysteresis: 1.5 },
  safety: { panicHotkey: 'Ctrl+Alt+Shift+G', confirmRisky: true, autoPauseNoFaceS: 3 },
  ui: { largeMode: false, sounds: true, theme: 'auto', selectorPause: true },
  privacy: { saveFrames: false, recordLandmarks: false },
};

function isCommonTypingKey(key: string): boolean {
  const trimmed = key.trim();
  const lower = trimmed.toLowerCase();
  if (
    lower === 'space' ||
    lower === 'enter' ||
    lower === 'return' ||
    lower === 'tab' ||
    lower === 'backspace'
  ) {
    return true;
  }
  return /^[a-z0-9]$/i.test(trimmed);
}

export function computeConfigWarnings(cfg: Config): ConfigWarning[] {
  const warnings: ConfigWarning[] = [];

  const hasPauseBinding = cfg.switches.bindings.some((b) => b.action === 'app.pause');
  const hasAbChord = cfg.switches.bindings.some(
    (b) => b.switch === 'AB' && b.gesture === 'chord',
  );
  if (!hasPauseBinding && !hasAbChord && !(cfg.ui.selectorPause ?? true)) {
    warnings.push({
      code: 'NO_PAUSE_PATH',
      message:
        'No pause path configured (no app.pause binding, no AB chord, and selector pause is disabled).',
    });
  }

  for (const sw of ['A', 'B'] as const) {
    const hasDoubleTap = cfg.switches.bindings.some(
      (b) => b.switch === sw && b.gesture === 'double_tap',
    );
    if (hasDoubleTap) {
      warnings.push({
        code: 'DOUBLE_TAP_DELAY',
        message: `Double-tap binding on switch ${sw} delays single tap by ${cfg.switches.doubleTapMs} ms.`,
      });
    }
  }

  if (cfg.switches.swallow) {
    const entries: Array<['A' | 'B', SwitchInputSpec | null]> = [
      ['A', cfg.switches.inputs.A],
      ['B', cfg.switches.inputs.B],
    ];
    for (const [label, spec] of entries) {
      if (spec && spec.type === 'key' && isCommonTypingKey(spec.key)) {
        warnings.push({
          code: 'SWALLOWED_TYPING_KEY',
          message: `Switch ${label} uses common typing key '${spec.key}' with swallow enabled.`,
        });
      }
    }
  }

  return warnings;
}

export interface ConfigValidationReport {
  valid: boolean;
  errors: string[];
  warnings: ConfigWarning[];
}

export const ProfileDataSchema = z.object({
  version: z.number().int(),
  name: z.string(),
  config: ConfigSchema,
  earBaseline: z.tuple([z.number(), z.number()]).nullable(),
  modelJson: z.string().nullable(),
  calibratedAt: z.string().nullable(),
  medianErrorPx: z.number().nullable(),
  monitorLayout: MonitorLayoutSignatureSchema.nullable(),
});

export type ProfileData = z.infer<typeof ProfileDataSchema>;

export function validateConfig(cfg: Config): ConfigValidationReport {
  const parsed = ConfigSchema.safeParse(cfg);
  if (!parsed.success) {
    const errors = parsed.error.issues.map((issue) => issue.message);
    return { valid: false, errors, warnings: computeConfigWarnings(cfg) };
  }
  return { valid: true, errors: [], warnings: computeConfigWarnings(parsed.data) };
}

export const validateConfigWithWarnings = validateConfig;

export const SWITCH_ACTION_OPTIONS: Array<{ value: string; label: string }> = [
  { value: 'mouse.current', label: 'Current Click Mode' },
  { value: 'mouse.left', label: 'Left Click' },
  { value: 'mouse.right', label: 'Right Click' },
  { value: 'mouse.double', label: 'Double Click' },
  { value: 'mouse.drag', label: 'Drag / Drop' },
  { value: 'mode.next', label: 'Cycle Click Mode' },
  { value: 'menu.open', label: 'Open Selector Menu' },
  { value: 'snap.toggle', label: 'Toggle UI Snap' },
  { value: 'keyboard.toggle', label: 'Toggle Keyboard' },
  { value: 'magnifier.open', label: 'Open Magnifier' },
  { value: 'quick.correction', label: 'Quick 1-Pt Correction' },
  { value: 'action.undo', label: 'Undo Last Action' },
  { value: 'app.pause', label: 'Pause / Resume GazeDesk' },
];

export function bindingsForPreset(preset: SwitchPreset, hasB: boolean): SwitchBinding[] {
  switch (preset) {
    case 'one_button':
      return [
        { switch: 'A', gesture: 'tap', action: 'mouse.current' },
        { switch: 'A', gesture: 'double_tap', action: 'mode.next' },
        { switch: 'A', gesture: 'long_press', action: 'menu.open' },
      ];
    case 'mouse_buttons':
      return hasB
        ? [
            { switch: 'A', gesture: 'press', action: 'mouse.left' },
            { switch: 'B', gesture: 'press', action: 'mouse.right' },
            { switch: 'AB', gesture: 'chord', action: 'app.pause' },
          ]
        : [{ switch: 'A', gesture: 'press', action: 'mouse.left' }];
    case 'action_command':
      return hasB
        ? [
            { switch: 'A', gesture: 'press', action: 'mouse.current' },
            { switch: 'B', gesture: 'tap', action: 'mode.next' },
            { switch: 'B', gesture: 'long_press', action: 'menu.open' },
            { switch: 'B', gesture: 'double_tap', action: 'snap.toggle' },
            { switch: 'AB', gesture: 'chord', action: 'app.pause' },
          ]
        : [{ switch: 'A', gesture: 'press', action: 'mouse.current' }];
    case 'custom':
      return [];
  }
}

/**
 * Maps a single 0..1 Smooth-vs-Responsive slider (0 = smoothest, 1 = fastest)
 * onto OneEuro filter parameters: mincutoff in [0.3, 1.5] and beta in [0.001, 0.05].
 */
export function responsivenessToFilter(responsiveness: number): { mincutoff: number; beta: number } {
  const t = Math.min(1, Math.max(0, responsiveness));
  const mincutoff = Number((0.3 + t * 1.2).toFixed(2));
  const beta = Number((0.001 + t * 0.049).toFixed(4));
  return { mincutoff, beta };
}

export function filterToResponsiveness(mincutoff: number): number {
  return Math.min(1, Math.max(0, (mincutoff - 0.3) / 1.2));
}
