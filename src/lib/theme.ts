export interface AccessibilityTokens {
  minTargetPx: number;
  fontSizePx: number;
  gapPx: number;
  focusRingPx: number;
}

export function getAccessibilityTokens(largeMode: boolean): AccessibilityTokens {
  return largeMode
    ? { minTargetPx: 96, fontSizePx: 20, gapPx: 14, focusRingPx: 4 }
    : { minTargetPx: 64, fontSizePx: 16, gapPx: 10, focusRingPx: 3 };
}
