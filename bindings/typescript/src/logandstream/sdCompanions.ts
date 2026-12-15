/** The kinds of file the firmware writes beside a data file on its SD card (C ABI 22). Each is read
 * into records of named fields by `FileRecords`. */

import type { HostCore } from "../library.ts";
import type { SdCompanionKind } from "./types.ts";

/** The kinds of file the firmware writes beside a data file (C ABI 22), each with a root of its
 * own on the card and the data file's path under it: events/ for the event file, which has the
 * data file's name, and audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to
 * it. A kind's place here is the `kind` `LogAndStreamProtocol.sdCompanionPath` takes. */
export function sdCompanionKinds(lib: HostCore): SdCompanionKind[] {
  const core = lib.core;
  return Array.from({ length: core.logandstreamSdCompanionKindCount() }, (_, kind) => ({
    name: core.logandstreamSdCompanionKindName(kind) ?? "",
    extensions: Array.from(
      { length: core.logandstreamSdCompanionExtensionCount(kind) },
      (_, i) => core.logandstreamSdCompanionExtension(kind, i) ?? "",
    ),
  }));
}
