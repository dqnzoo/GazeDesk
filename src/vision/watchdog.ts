export class VisionWatchdog {
  private lastTickMs = 0;

  public markFrame(nowMs: number): void {
    this.lastTickMs = nowMs;
  }

  public msSinceLastFrame(nowMs: number): number {
    if (this.lastTickMs === 0) return 0;
    return Math.max(0, nowMs - this.lastTickMs);
  }
}
