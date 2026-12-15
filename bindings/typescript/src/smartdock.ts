/**
 * The Consensys Base6 and Base15 docks: a multi-slot dock's own command port. The package's
 * `/smartdock`.
 *
 *     const base = new SmartDockSession(lib, link);   // lib: a HostCore; link: the command port
 *
 * `SmartDockProtocol` selects a slot, whose Shimmer is then a `DockSession`'s (the package's
 * `/logandstream`) on the base's other port; `SmartDockSession` runs one over a link
 * (`requestSmartDockPort`, from the package's `/web`, in a browser).
 */

export { SETTLE_WITHOUT_SD_CARD_MS, SETTLE_WITH_SD_CARD_MS, SmartDockProtocol } from "./smartdock/protocol.ts";
export { SmartDockSession, type SmartDockSessionHandlers } from "./smartdock/session.ts";
export {
  ActiveSlot,
  SlotAccess,
  SmartDockOutcome,
  SmartDockRequest,
  SmartDockResult,
  type SmartDockVersion,
} from "./smartdock/types.ts";
