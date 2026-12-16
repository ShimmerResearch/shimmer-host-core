/** The boards a host offers when it programs a sensor's SR number (C ABI 24). */

import type { HostCore } from "../library.ts";
import type { SrBoard } from "./types.ts";

/** The boards to offer when a host programs a sensor's SR number (C ABI 24), in SR order: for a
 * Shimmer3R (hardware version 10) its five fourth-generation boards (SR31, SR38, SR47, SR48,
 * SR49); for any other, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards, never
 * a dock or the Span. `LogAndStreamProtocol.writeExpansionBoard` and
 * `DockProtocol.writeExpansionBoard` program one. */
export function srBoards(lib: HostCore, hardwareVersion: number): SrBoard[] {
  const core = lib.core;
  return Array.from({ length: core.logandstreamSrBoardCount(hardwareVersion) }, (_, i) => ({
    id: core.logandstreamSrBoardId(hardwareVersion, i),
    name: core.logandstreamSrBoardName(hardwareVersion, i) ?? "",
    label: core.logandstreamSrBoardLabel(hardwareVersion, i) ?? "",
  }));
}
