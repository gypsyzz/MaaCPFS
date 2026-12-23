// How long the screenshot panel waits after a picture before the next (设置 → 性能设置 → 截图刷新间隔), apart from the panel
// for the tests.

export const SHOT_SECONDS = {low: 1, high: 60, usual: 3};

export function shotIntervalMs(seconds: unknown): number {
  const number = Number(seconds);
  return (Number.isInteger(number) && number >= SHOT_SECONDS.low && number <= SHOT_SECONDS.high ? number : SHOT_SECONDS.usual) * 1000;
}
