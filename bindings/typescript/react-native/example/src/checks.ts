/**
 * The native core's own rules, which no replay reaches because the binding's classes never break
 * them: what a handle is (a stale one, one of another kind, one from another core, a lent block once
 * its lender has moved on), and what it does with an argument that is not what C takes. And that
 * react-native-ble-plx, which the BLE link runs over, is linked into the app and answers.
 */

import type { Core, Handle } from '@shimmerresearch/host-core';
import { BleManager } from 'react-native-ble-plx';
import { nativeCore } from '@shimmerresearch/host-core-react-native';

import conformance from './conformance.generated.json';

export interface Check {
  readonly name: string;
  /** Null when it held. */
  readonly error: string | null;
}

function throws(what: () => unknown, pattern: RegExp): void {
  try {
    what();
  } catch (e) {
    const text = e instanceof Error ? e.message : String(e);
    if (!pattern.test(text)) throw new Error(`threw "${text}", not ${pattern}`);
    return;
  }
  throw new Error(`did not throw (${pattern})`);
}

function equal(got: unknown, expected: unknown, what: string): void {
  if (got !== expected) throw new Error(`${what}: ${String(got)}, not ${String(expected)}`);
}

const unhex = (text: string): Uint8Array => {
  const out = new Uint8Array(text.length >> 1);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(text.slice(2 * i, 2 * i + 2), 16);
  return out;
};

/** A Verisense stream's configuration and two payloads it decodes, from the vector files. */
function twoDecodablePayloads(): { board: number[]; config: Uint8Array; payloads: [Uint8Array, Uint8Array] } {
  for (const text of Object.values(conformance.verisense) as string[]) {
    const lines = text.split('\n');
    for (let i = 0; i < lines.length; i++) {
      const call = lines[i]!.split('\t');
      if (call[0] !== 'call' || call[1] !== 'stream') continue;
      const decoded: Uint8Array[] = [];
      for (let k = i + 1; k < lines.length && decoded.length < 2; k++) {
        const next = lines[k]!.split('\t');
        if (next[0] !== 'call') continue;
        if (next[1] !== 'decode') break;
        if (!(lines[k + 1] ?? '').startsWith('refused')) decoded.push(unhex(next[2]!));
      }
      if (decoded.length === 2) {
        return { board: call.slice(2, 7).map(Number), config: unhex(call[7]!), payloads: [decoded[0]!, decoded[1]!] };
      }
    }
  }
  throw new Error('no stream in the Verisense vectors decodes two payloads');
}

const CHECKS: [string, (core: Core) => void | Promise<void>][] = [
  [
    'a freed handle throws, and freeing it again does too',
    (core) => {
      const p = core.logandstreamNew();
      core.logandstreamFree(p);
      throws(() => core.logandstreamState(p), /logandstreamState: handle \d+ is not open/);
      throws(() => core.logandstreamFree(p), /not open/);
    },
  ],
  [
    'a handle of another kind throws',
    (core) => {
      const p = core.logandstreamNew();
      const f = core.logandstreamSdDataFileNew();
      try {
        throws(() => core.logandstreamSdDataFileRecords(p), /is a protocol, not a SD data file reader/);
        throws(() => core.logandstreamState(f), /is a SD data file reader, not a protocol/);
      } finally {
        core.logandstreamFree(p);
        core.logandstreamSdDataFileFree(f);
      }
    },
  ],
  [
    "another core's handle is not open in this one",
    (core) => {
      const other = nativeCore();
      const p = other.logandstreamNew();
      try {
        throws(() => core.logandstreamState(p), /not open/);
      } finally {
        other.logandstreamFree(p);
      }
    },
  ],
  [
    '0 is no handle: C gets NULL',
    (core) => {
      core.logandstreamFree(0);
      core.logandstreamConfigFree(0);
    },
  ],
  [
    'a call with too few or too many arguments throws',
    (core) => {
      const loose = core as unknown as Record<string, (...args: unknown[]) => unknown>;
      throws(() => loose.logandstreamState!(), /logandstreamState takes 1 argument, not 0/);
      throws(() => loose.abiVersion!(1), /abiVersion takes 0 arguments, not 1/);
    },
  ],
  [
    'an argument that is not what C takes throws, naming it',
    (core) => {
      const p = core.logandstreamNew();
      const loose = core as unknown as Record<string, (...args: unknown[]) => unknown>;
      try {
        throws(() => loose.logandstreamReceive!(p, [1, 2], 0, 0), /logandstreamReceive: argument 2 is not a Uint8Array/);
        throws(() => core.logandstreamTick(p, 1.5, 0), /logandstreamTick: argument 2 is not a whole number/);
        throws(() => loose.logandstreamLinkLost!(p, 7, 0, 0), /logandstreamLinkLost: argument 2 is not a string/);
        throws(() => core.logandstreamState(-1 as Handle), /logandstreamState: argument 1 is not a handle/);
        throws(() => core.logandstreamWriteCalibration(p, 0, 0, [0, 0], [1, 1, 1], new Array(9).fill(0), 0, 0), /argument 4 is not 3 numbers/);
      } finally {
        core.logandstreamFree(p);
      }
    },
  ],
  [
    'a Uint8Array is read from its own part of its buffer, and an empty one is taken',
    (core) => {
      const p = core.logandstreamNew();
      try {
        const buffer = new Uint8Array([0xff, 0xff, 0xff, 0x00, 0xff]);
        equal(core.verisenseCrcCheck(buffer.subarray(1, 3)), core.verisenseCrcCheck(new Uint8Array([0xff, 0xff])), 'a part');
        equal(core.logandstreamReceive(p, new Uint8Array(0), 0, 0), 0, 'an empty receive');
      } finally {
        core.logandstreamFree(p);
      }
    },
  ],
  [
    "a stream's block handle ends when it decodes again, and with the stream",
    (core) => {
      const { board, config, payloads } = twoDecodablePayloads();
      const c = core.verisenseConfigNew(board[0]!, board[1]!, board[2]!, board[3]!, board[4]!, config);
      const s = core.verisenseStreamNew(c);
      core.verisenseConfigFree(c);
      try {
        equal(core.verisenseStreamDecode(s, payloads[0]), 0, 'the first decode');
        const first = core.verisenseStreamBlock(s);
        equal(core.verisenseStreamBlock(s), first, 'the same block asked for twice');
        core.verisenseBlockFieldCount(first);
        equal(core.verisenseStreamDecode(s, payloads[1]), 0, 'the second decode');
        throws(() => core.verisenseBlockFieldCount(first), /not open/);
        const second = core.verisenseStreamBlock(s);
        core.verisenseBlockFieldCount(second);
        core.verisenseStreamFree(s);
        throws(() => core.verisenseBlockFieldCount(second), /not open/);
      } catch (e) {
        try {
          core.verisenseStreamFree(s);
        } catch {}
        throw e;
      }
    },
  ],
];

const BLE_STATES = ['Unknown', 'Resetting', 'Unsupported', 'Unauthorized', 'PoweredOff', 'PoweredOn'];

CHECKS.push([
  "react-native-ble-plx is linked: its BleManager starts, and says the radio's state",
  async () => {
    const manager = new BleManager();
    try {
      const state = await manager.state();
      if (!BLE_STATES.includes(state)) throw new Error(`the radio's state is ${String(state)}`);
    } finally {
      await manager.destroy();
    }
  },
]);

export async function runChecks(): Promise<Check[]> {
  const core = nativeCore();
  const results: Check[] = [];
  for (const [name, check] of CHECKS) {
    try {
      await check(core);
      results.push({ name, error: null });
    } catch (e) {
      results.push({ name, error: e instanceof Error ? e.message : String(e) });
    }
  }
  return results;
}
