/**
 * Every conformance trace and Verisense vector file replayed through the native core, and the shared
 * tests run on it, as the Node tests replay and run them on the WebAssembly one
 * (bindings/typescript/test/conformance): the same code, from the same source, on the engine an app
 * ships. Each line a call produced must be the file's exactly, numbers by their IEEE bits. Then the
 * native core's own rules (checks.ts).
 */

import { LogAndStream, type Core } from '@shimmerresearch/logandstream';
import { nativeCore } from '@shimmerresearch/logandstream-react-native';

import { apiTests } from '../../../test/conformance/api.ts';
import type { Equal } from '../../../test/conformance/common.ts';
import { configurationTests } from '../../../test/conformance/configuration.ts';
import { replayTrace } from '../../../test/conformance/traces.ts';
import { replayVerisenseVectors } from '../../../test/conformance/verisense.ts';
import { assert } from './assert';
import { captureCheck } from './capture/check';
import { runChecks } from './checks';
import conformance from './conformance.generated.json';

export interface Outcome {
  /** A file's name, a shared test's or a check's. */
  readonly file: string;
  /** Null when it replayed identically. */
  readonly error: string | null;
}

export interface Report {
  readonly outcomes: readonly Outcome[];
  /** The core's functions, and those no replay called. */
  readonly functions: number;
  readonly notCalled: readonly string[];
  readonly ms: number;
}

/** Throws at the first line of a call's output that differs from the file's. */
const equal: Equal = (got, expected, where) => {
  const n = Math.max(got.length, expected.length);
  for (let i = 0; i < n; i++) {
    if (got[i] !== expected[i]) {
      throw new Error(`${where}: line ${i + 1} of it is\n  ${got[i] ?? '(nothing)'}\nnot\n  ${expected[i] ?? '(nothing)'}`);
    }
  }
};

/** `core`, counting the calls made to each of its functions. */
function counting(core: Core): { core: Core; calls: Map<string, number> } {
  const calls = new Map<string, number>();
  const functions = core as unknown as Record<string, (...args: unknown[]) => unknown>;
  const wrapped: Record<string, unknown> = {};
  for (const name of Object.keys(functions)) {
    const f = functions[name]!;
    calls.set(name, 0);
    wrapped[name] = (...args: unknown[]) => {
      calls.set(name, calls.get(name)! + 1);
      return f(...args);
    };
  }
  return { core: wrapped as unknown as Core, calls };
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** Replays every file, giving the UI a turn between files. */
export async function replayAll(onProgress: (done: number, total: number) => void): Promise<Report> {
  const started = Date.now();
  const { core, calls } = counting(nativeCore());
  const lib = new LogAndStream(core);
  const files: [string, (text: string) => void][] = [
    ...Object.keys(conformance.traces).map(
      (name): [string, (text: string) => void] => [name, (text) => replayTrace(lib, text, equal)],
    ),
    ...Object.keys(conformance.verisense).map(
      (name): [string, (text: string) => void] => [name, (text) => replayVerisenseVectors(lib, text, equal)],
    ),
  ];
  const texts: Record<string, string> = { ...conformance.traces, ...conformance.verisense };
  for (const [name, run] of [
    ...apiTests(lib, conformance.traces, assert),
    ...configurationTests(lib, conformance.traces, assert),
  ]) {
    files.push([`test: ${name}`, () => run()]);
  }
  const outcomes: Outcome[] = [];
  for (const [file, replay] of files) {
    let error: string | null = null;
    try {
      replay(texts[file]!);
    } catch (e) {
      error = message(e);
    }
    outcomes.push({ file, error });
    onProgress(outcomes.length, files.length);
    await new Promise<void>((resolve) => setTimeout(() => resolve(), 0));
  }
  for (const check of await runChecks()) outcomes.push({ file: `check: ${check.name}`, error: check.error });
  for (const step of await captureCheck(lib)) outcomes.push({ file: `capture: ${step.name}`, error: step.error });
  const notCalled = [...calls].filter(([, n]) => n === 0).map(([name]) => name);
  return { outcomes, functions: calls.size, notCalled, ms: Date.now() - started };
}
