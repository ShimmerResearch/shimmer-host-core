/**
 * The shared tests' assertions (bindings/typescript/test/conformance/common.ts's Assert), as
 * node:assert/strict means them: equal is Object.is; deepEqual compares prototypes, own enumerable
 * keys and elements, recursively, with Object.is at the leaves; a RegExp for throws is tested against
 * String(error).
 */

import type { Assert } from '../../../test/conformance/common.ts';

function same(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
  if (ArrayBuffer.isView(a)) {
    const x = a as unknown as ArrayLike<unknown>;
    const y = b as unknown as ArrayLike<unknown>;
    if (x.length !== y.length) return false;
    for (let i = 0; i < x.length; i++) if (!Object.is(x[i], y[i])) return false;
    return true;
  }
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && same((a as never)[k], (b as never)[k]));
}

const show = (v: unknown): string => {
  try {
    return JSON.stringify(v, (_, x) => (ArrayBuffer.isView(x) ? Array.from(x as unknown as ArrayLike<number>) : x));
  } catch {
    return String(v);
  }
};

function fail(message: string | undefined, what: string): never {
  throw new Error(message ? `${message}: ${what}` : what);
}

export const assert: Assert = {
  equal(actual, expected, message) {
    if (!Object.is(actual, expected)) fail(message, `${show(actual)} is not ${show(expected)}`);
  },
  deepEqual(actual, expected, message) {
    if (!same(actual, expected)) fail(message, `${show(actual)} is not deeply ${show(expected)}`);
  },
  notDeepEqual(actual, expected, message) {
    if (same(actual, expected)) fail(message, `${show(actual)} is deeply ${show(expected)}`);
  },
  ok(value, message) {
    if (!value) fail(message, `${show(value)} is not truthy`);
  },
  throws(fn, expected, message) {
    let error: unknown;
    let threw = false;
    try {
      fn();
    } catch (e) {
      threw = true;
      error = e;
    }
    if (!threw) fail(message, 'nothing was thrown');
    const held = expected instanceof RegExp ? expected.test(String(error)) : expected(error);
    if (!held) fail(message, `threw ${String(error)}, which does not match ${String(expected)}`);
  },
  match(value, pattern, message) {
    if (!pattern.test(value)) fail(message, `${show(value)} does not match ${String(pattern)}`);
  },
};
