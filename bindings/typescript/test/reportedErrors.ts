/**
 * The errors reported as uncaught (`reportError`), kept for a test to read instead of ending the run.
 * Tests run side by side, so each asks for its own by how they begin.
 */

const errors: string[] = [];

export function reportedErrors(): (beginning: string) => string[] {
  Object.assign(globalThis, { reportError: (e: unknown) => errors.push(e instanceof Error ? e.message : String(e)) });
  return (beginning) => errors.filter((e) => e.startsWith(beginning));
}
