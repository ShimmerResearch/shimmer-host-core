/**
 * Calls a host's handler from a connection or a session. What it throws is the host's fault and must
 * not stop the work that called it, so it is reported as a page reports what an event listener throws:
 * as an uncaught error, with `reportError` or, where the platform has none, from a timer of its own.
 */
export function callHost(handler: () => void): void {
  try {
    handler();
  } catch (e) {
    const { reportError } = globalThis as { reportError?: (e: unknown) => void };
    if (typeof reportError === "function") reportError(e);
    else {
      setTimeout(() => {
        throw e;
      });
    }
  }
}
