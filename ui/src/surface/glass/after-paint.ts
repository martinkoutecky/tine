// What is to happen once the next frame is on the screen, and not before: the letter one typed is seen first.

/** One for the whole window, for good: WebKit never gives a channel back (bin/walls holds this). */
const painted = new MessageChannel();
const waiting: (() => void)[] = [];
painted.port1.onmessage = () => waiting.shift()?.();

export function afterPaint(does: () => void): void {
  requestAnimationFrame(() => {
    waiting.push(does);
    painted.port2.postMessage(null);
  });
}
