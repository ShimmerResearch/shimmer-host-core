/** The values a Consensys Base6's or Base15's command port gives, as the C ABI numbers them. */

import { EventType, eventValue } from "../types.ts";

/** What a `SmartDockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_BASE_REQUEST_). */
export const BaseRequest = {
  READ_OCCUPANCY: 0,
  READ_ACTIVE_SLOT: 1,
  SELECT_SLOT: 2,
  DISCONNECT_ALL_SLOTS: 3,
} as const;

export type BaseRequest = (typeof BaseRequest)[keyof typeof BaseRequest];

/** How it ended, by the C ABI's fixed codes (SHIMMER_BASE_). */
export const BaseOutcome = {
  COMPLETE: 0,
  /** The base answered E. */
  REFUSED: 1,
  /** No answer within 1000 ms, or 10000 ms for a slot change. */
  UNANSWERED: 2,
  /** The answer does not hold what it holds. */
  MALFORMED_REPLY: 3,
  /** A slot change the base answered with another slot, or none. */
  OTHER_SLOT: 4,
  /** The link was lost, or the protocol failed, first. */
  UNFINISHED: 5,
} as const;

export type BaseOutcome = (typeof BaseOutcome)[keyof typeof BaseOutcome];

/** How a slot is routed to the Shimmer's UART, by the C ABI's fixed codes (SHIMMER_SLOT_): with its
 * SD card, the host sees the card as a USB drive too. */
export const SlotAccess = {
  WITHOUT_SD_CARD: 0,
  WITH_SD_CARD: 1,
} as const;

export type SlotAccess = (typeof SlotAccess)[keyof typeof SlotAccess];

/** How a `SmartDockProtocol` request ended: every call but `connect` ends with exactly one, in the
 * order the calls were made. */
export interface BaseResult {
  readonly request: BaseRequest;
  readonly outcome: BaseOutcome;
  readonly complete: boolean;
  /** What was done, or why not. */
  readonly message: string;
}

export const BaseResult = {
  /** A BASE_RESULT's result; null for any other event. */
  of: eventValue([EventType.BASE_RESULT], (e) => baseResultFrom(e.values, e.message)),
};

/** From BASE_RESULT's two values, in the C ABI's order. */
export function baseResultFrom(v: ArrayLike<number>, message: string): BaseResult {
  const outcome = v[1] as BaseOutcome;
  return { request: v[0] as BaseRequest, outcome, complete: outcome === BaseOutcome.COMPLETE, message };
}

/** The slot a base routes to the Shimmer's UART, numbered from 1. */
export interface ActiveSlot {
  readonly slot: number;
  readonly access: SlotAccess;
}

export const ActiveSlot = {
  /** An ACTIVE_SLOT's slot, or null for none; null for any other event. */
  of: eventValue([EventType.ACTIVE_SLOT], (e) => activeSlotFrom(e.values)),
};

/** From ACTIVE_SLOT's two values: null for none (0 and -1). */
export function activeSlotFrom(v: ArrayLike<number>): ActiveSlot | null {
  return v[0] ? { slot: v[0], access: v[1] as SlotAccess } : null;
}

/** A base's versions, as it answers SDV$: its hardware is 1 for a Base15, 2 for a Base6. */
export interface BaseVersion {
  readonly hardware: number;
  readonly firmwareIdentifier: number;
  readonly major: number;
  readonly minor: number;
  readonly internal: number;
}
