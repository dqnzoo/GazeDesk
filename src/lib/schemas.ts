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
      preset: z.enum(['one_button', 'mouse_buttons', 'action_command', 'custom']),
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

export type EngineState = z.infer<typeof EngineStateSchema>;
export type Config = z.infer<typeof ConfigSchema>;
export type CameraEvent = z.infer<typeof CameraEventSchema>;
export type CalibrationPointEvent = z.infer<typeof CalibrationPointEventSchema>;
export type CalibrationResult = z.infer<typeof CalibrationResultSchema>;
export type TrackingQualityEvent = z.infer<typeof TrackingQualityEventSchema>;
export type VisionPreviewFrame = z.infer<typeof VisionPreviewFrameSchema>;
export type SelectorChoice = z.infer<typeof SelectorChoiceSchema>;
export type KeyboardKeyPayload = z.infer<typeof KeyboardKeyPayloadSchema>;
export type ConfigWarning = z.infer<typeof ConfigWarningSchema>;
export type ProfileInfo = z.infer<typeof ProfileInfoSchema>;
export type MagnifierFrame = z.infer<typeof MagnifierFrameSchema>;
export type SystemAlert = z.infer<typeof SystemAlertSchema>;
export type SwitchCapturedEvent = z.infer<typeof SwitchCapturedEventSchema>;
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
