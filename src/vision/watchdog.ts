export interface VisionHealthSnapshot {
  frameCount: number;
  skippedFrames: number;
  errorCount: number;
  lastError: string | null;
  msSinceLastFrame: number;
  fps: number;
  stalled: boolean;
}

export class VisionWatchdog {
  private lastTickMs = 0;
  private frameTimestamps: number[] = [];
  private frameCount = 0;
  private skippedFrames = 0;
  private errorCount = 0;
  private lastError: string | null = null;

  public markFrame(nowMs: number): void {
    this.lastTickMs = nowMs;
    this.frameCount += 1;
    this.frameTimestamps.push(nowMs);
    const cutoff = nowMs - 1000;
    while (this.frameTimestamps.length > 0 && (this.frameTimestamps[0] ?? 0) < cutoff) {
      this.frameTimestamps.shift();
    }
  }

  public markSkipped(): void {
    this.skippedFrames += 1;
  }

  public markError(reason: string): void {
    this.errorCount += 1;
    this.lastError = reason;
  }

  public msSinceLastFrame(nowMs: number): number {
    if (this.lastTickMs === 0) return 0;
    return Math.max(0, nowMs - this.lastTickMs);
  }

  public isStalled(nowMs: number, thresholdMs = 500): boolean {
    if (this.lastTickMs === 0) return false;
    return this.msSinceLastFrame(nowMs) >= thresholdMs;
  }

  public currentFps(nowMs: number): number {
    const cutoff = nowMs - 1000;
    while (this.frameTimestamps.length > 0 && (this.frameTimestamps[0] ?? 0) < cutoff) {
      this.frameTimestamps.shift();
    }
    return this.frameTimestamps.length;
  }

  public snapshot(nowMs: number, stallThresholdMs = 500): VisionHealthSnapshot {
    return {
      frameCount: this.frameCount,
      skippedFrames: this.skippedFrames,
      errorCount: this.errorCount,
      lastError: this.lastError,
      msSinceLastFrame: this.msSinceLastFrame(nowMs),
      fps: this.currentFps(nowMs),
      stalled: this.isStalled(nowMs, stallThresholdMs),
    };
  }

  public reset(): void {
    this.lastTickMs = 0;
    this.frameTimestamps = [];
    this.frameCount = 0;
    this.skippedFrames = 0;
    this.errorCount = 0;
    this.lastError = null;
  }
}
