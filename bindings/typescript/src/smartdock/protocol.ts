/** A multi-slot dock's own protocol (C ABI 18), from the shimmer-host-core library through its C
 * ABI. */

import { check, type Core, type Handle } from "../core.ts";
import {
  EventType,
  monotonicMs,
  wallMs,
  type BaseVersion,
  type Event,
  type Output,
  type State,
} from "../types.ts";
import type { HostCore } from "../library.ts";
import { activeSlotFrom, baseResultFrom, type SlotAccess } from "./types.ts";

type Times = [monotonicMs?: number, wallMs?: number];

/** How long a slot is left to settle once the base confirms it, before its Shimmer is spoken to:
 * without its SD card, and with it (the Java dock's waits). */
export const SETTLE_WITHOUT_SD_CARD_MS = 1500;
export const SETTLE_WITH_SD_CARD_MS = 6000;

/**
 * A multi-slot dock's own protocol: a Base6's or a Base15's command port, as Consensys's
 * SmartDockUart and SmartDockUartListener speak it. ASCII commands, each answered with one line: the
 * base's version, which slots hold a Shimmer, which slot is routed to the Shimmer's UART, and
 * routing a slot, with or without its SD card, or none.
 *
 * Driven as `DockProtocol` is: the host opens the command port (bindings/HOST.md, the base's link),
 * calls `connect()`, passes every chunk it reads to `receive()`, calls `tick()` when
 * `nextDeadline` is due, writes each of `Output.writes` as one write, and calls `linkLost()` when
 * the port goes. Every request ends with one BASE_RESULT (`base`), in the order made; calls made
 * while one is under way wait their turn. Both clocks default to now.
 *
 * The hand-over: once `selectSlot()` has ended complete, the base's other port, the Shimmer's UART,
 * is that slot's Shimmer's. The host connects a new `DockProtocol` on it, and ends that one with
 * `linkLost()` before it makes the next slot change.
 *
 * One object serves one base; close it when done (or `using` it).
 */
export class SmartDockProtocol {
  private readonly core: Core;
  private b: Handle;

  /** A multi-slot dock's own protocol, for a Base6's or a Base15's command port; the slot it
   * selects is then a `DockProtocol`'s, on the base's other port. Close it when done. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
    this.b = core.smartdockNew();
  }

  // --- Calls from the host -------------------------------------------------------------------

  /** Call once the command port is open: SDV$ (a Base15's or a Base6's hardware), then SDQ$; an
   * OCCUPANCY, READY and INITIALISED naming the base, or an ERROR and FAILED. */
  connect(...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockConnect(b, m, w), t);
  }

  /** Bytes read from the command port, in the order they arrived. */
  receive(data: Uint8Array, ...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockReceive(b, data, m, w), t);
  }

  /** Call when `nextDeadline` is due: a command unanswered, a command to send again, or a slot
   * settled. */
  tick(...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockTick(b, m, w), t);
  }

  /** The command port went: every request not yet ended ends unfinished; DISCONNECTED for good. */
  linkLost(reason: string, ...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockLinkLost(b, reason, m, w), t);
  }

  /** SDQ$, as SmartDockUart.getQueryConnectedSlots: an OCCUPANCY, then its result. */
  readOccupancy(...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockReadOccupancy(b, m, w), t);
  }

  /** SDP$, as SmartDockUart.getSmartDockActiveSlot: an ACTIVE_SLOT, then its result. */
  readActiveSlot(...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockReadActiveSlot(b, m, w), t);
  }

  /** Routes `slot` (from 1, as the base's labels number them) to the Shimmer's UART, with or
   * without its SD card, as SmartDockUart.setSmartDockActiveSlot: SDP,NN$ or SDC,NN$. Once the base
   * confirms it and it has settled (`SETTLE_WITHOUT_SD_CARD_MS`, `SETTLE_WITH_SD_CARD_MS`), an
   * ACTIVE_SLOT and its result. A slot the base does not have fails the protocol. */
  selectSlot(slot: number, access: SlotAccess, ...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockSelectSlot(b, slot, access, m, w), t);
  }

  /** SDD$, routing no slot: an ACTIVE_SLOT of none, then its result. */
  disconnectAllSlots(...t: Times): Output {
    return this.call((b, m, w) => this.core.smartdockDisconnectAllSlots(b, m, w), t);
  }

  // --- Queries -------------------------------------------------------------------------------

  /** DISCONNECTED, CONNECTING, READY or FAILED. */
  get state(): State {
    const code = this.core.smartdockState(this.handle());
    check(code, "base");
    return code as State;
  }

  /** When to call `tick()` next, on the monotonic clock; null if nothing is pending. */
  get nextDeadline(): number | null {
    const deadline = this.core.smartdockNextDeadline(this.handle());
    return deadline < 0 ? null : deadline;
  }

  /** The base's version as SDV$ gave it; null before. */
  get baseVersion(): BaseVersion | null {
    const b = this.handle();
    const items: number[] = [];
    for (let item = 1; item <= 5; item++) items.push(this.core.smartdockBase(b, item));
    if (items.some((v) => v < 0)) return null;
    const [hardware, firmwareIdentifier, major, minor, internal] = items;
    return { hardware: hardware!, firmwareIdentifier: firmwareIdentifier!, major: major!, minor: minor!, internal: internal! };
  }

  /** How many slots the base has: 15 or 6 once identified, else 0. */
  get slotCount(): number {
    const count = this.core.smartdockSlotCount(this.handle());
    check(count, "base");
    return count;
  }

  /** Frees the core's base. Further calls throw; closing again does nothing. */
  close(): void {
    if (this.b) {
      this.core.smartdockFree(this.b);
      this.b = 0;
    }
  }

  [Symbol.dispose](): void {
    this.close();
  }

  // --- Internals -----------------------------------------------------------------------------

  private handle(): Handle {
    if (!this.b) throw new Error("this SmartDockProtocol is closed");
    return this.b;
  }

  private call(f: (b: Handle, mono: number, wall: number) => number, [mono, wall]: Times): Output {
    const b = this.handle();
    const m = Math.floor(mono ?? monotonicMs());
    const w = Math.floor(wall ?? wallMs());
    check(f(b, m, w), "base");
    return this.drain(b);
  }

  /** Everything the last call produced: every write, then every event. */
  private drain(b: Handle): Output {
    const writes: Uint8Array<ArrayBuffer>[] = [];
    for (let w = this.core.smartdockNextWrite(b); w; w = this.core.smartdockNextWrite(b)) writes.push(w);
    const events: Event[] = [];
    for (let kind = this.core.smartdockNextEvent(b); kind !== 0; kind = this.core.smartdockNextEvent(b)) {
      events.push(this.event(b, kind));
    }
    return { writes, events };
  }

  private event(b: Handle, kind: number): Event {
    const message = this.core.smartdockEventText(b) ?? "";
    const values = this.core.smartdockEventValues(b);
    switch (kind) {
      case EventType.STATE_CHANGED:
        return { type: kind, state: this.core.smartdockEventState(b) as State };
      case EventType.OCCUPANCY:
        return { type: kind, values, occupancy: Array.from(values, (v) => v !== 0) };
      case EventType.ACTIVE_SLOT:
        return { type: kind, values, activeSlot: activeSlotFrom(values) };
      case EventType.BASE_RESTARTED:
        return { type: kind };
      case EventType.BASE_RESULT:
        return { type: kind, values, base: baseResultFrom(values, message), message };
      case EventType.INITIALISED:
      case EventType.ERROR:
      case EventType.DISCARDED:
      case EventType.LINK_LOST:
        return { type: kind, message };
      default:
        throw new Error(`unknown base event kind ${kind} from the shimmer-host-core library`);
    }
  }
}
