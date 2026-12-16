/** What a host does around a Verisense, by the shimmer-host-core library through its C ABI. */

import type { Core, Handle } from "../core.ts";
import type { HostCore } from "../library.ts";

/** An advertised name in its parts, `<prefix>-<passkey ID>-<ID>`. */
export interface VerisenseAdvertisedName {
  /** Its dashes kept: "My-Trial" of "My-Trial-00-21071503ABCD". */
  readonly prefix: string;
  readonly passkeyId: string;
  readonly uniqueId: string;
}

/**
 * What a host does around a Verisense, named by the library so that every host does it the same
 * (C ABI 23): finding a unit by its advertised name, pairing it, naming the files it syncs (which
 * stay the host's to write) and saying what its charger status and firmware version mean.
 * Each call stands alone.
 *
 * Where the library refuses (an ID too short to give a PIN, an empty data source, a folder that is
 * empty or holds a path separator, a duplicate's index under 2), a RangeError says why in the
 * library's words; a number out of its field's range is a RangeError too. Times are milliseconds
 * since 1970, written as UTC: pass the device's clock to name a file by local time.
 *
 *     const pin = new VerisenseUtilities(lib).pairingPin("2107150342A9");   // "175169"
 */
export class VerisenseUtilities {
  /** The folder under a sensor's for its synced binary files. */
  static readonly BINARY_FILES = "BinaryFiles";
  /** The folder under a sensor's for its calibration CSV files. */
  static readonly CALIBRATION_PARAMETERS = "CalibrationParameters";
  /** The folder under a sensor's for the calibration blobs read from it. */
  static readonly SENSOR_CALIBRATION = "SensorCalibration";

  private readonly core: Core;

  /** What a host does around a Verisense (C ABI 23): its advertised name, its pairing PIN and
   * passkey, the names of the files it syncs, its charger status and firmware version as text. */
  constructor(lib: HostCore) {
    const core = lib.core;
    this.core = core;
  }

  /** The six-digit PIN a unit with no passkey set pairs with, from its ID (trimmed, a leading
   * "Verisense-" dropped). Throws a RangeError, with why, unless at least 8 hex digits are left. */
  pairingPin(uniqueId: string): string {
    return this.given((m) => this.core.verisensePairingPin(m, uniqueId), "an ID");
  }

  /** The fixed passkey a passkey ID stands for: "123456" for "01"; null for any other, which has
   * none to write. */
  defaultPasskeyForId(passkeyId: string): string | null {
    return this.core.verisenseDefaultPasskey(passkeyId);
  }

  /** An advertised name in its parts; null for a name that is not one (fewer than three parts, or
   * one empty: a name without a passkey ID is not split). */
  parseAdvertisedName(name: string): VerisenseAdvertisedName | null {
    return this.withMessages((m) => {
      const part = (i: number): string | null => this.core.verisenseAdvertisedNamePart(m, name, i);
      const prefix = part(0);
      if (prefix === null) return null;
      return { prefix, passkeyId: part(1) ?? "", uniqueId: part(2) ?? "" };
    });
  }

  /** The advertised name of its parts, each trimmed, joined by dashes; null where any part is empty. */
  buildAdvertisedName(prefix: string, passkeyId: string, uniqueId: string): string | null {
    return this.withMessages((m) => this.core.verisenseBuildAdvertisedName(m, prefix, passkeyId, uniqueId));
  }

  /** The four-hex-digit MAC ID at the end of an advertised name, in upper case; null where its last
   * part has fewer than four hex digits. */
  macIdFromName(name: string): string | null {
    return this.withMessages((m) => this.core.verisenseMacIdFromName(m, name));
  }

  /** The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a
   * name, in upper case; empty where it holds fewer. */
  deviceFileTag(idOrName: string): string {
    return this.given((m) => this.core.verisenseDeviceFileTag(m, idOrName), "an ID or a name");
  }

  /** A synced binary file's name, yyMMdd_HHmmss_00000.bin: when it was synced, and its first
   * payload's index (0 to 65535). */
  uploadBinaryFileName(uploadTimeMs: number, firstPayloadIndex: number): string {
    return this.given(
      (m) => this.core.verisenseBinaryFileName(m, uploadTimeMs, firstPayloadIndex),
      `a payload's index of ${firstPayloadIndex}`,
    );
  }

  /** A calibration blob's name, yyMMdd_HHmmss_XXXX.calib: when it was read, and its CRC (0 to
   * 65535, `verisenseCalibrationCrc`). */
  calibrationFileName(readTimeMs: number, calibrationCrc: number): string {
    return this.given(
      (m) => this.core.verisenseCalibrationFileName(m, readTimeMs, calibrationCrc),
      `a CRC of ${calibrationCrc}`,
    );
  }

  /** A parsed CSV file's name, yyMMdd_HHmmss_<source>_00000.csv: when its data starts, what it
   * holds (trimmed), and its first payload's index (0 to 65535). Throws a RangeError, with why, for
   * a source empty once trimmed. */
  parsedCsvFileName(startTimeMs: number, dataSource: string, firstPayloadIndex: number): string {
    return this.given(
      (m) => this.core.verisenseParsedCsvFileName(m, startTimeMs, dataSource, firstPayloadIndex),
      `a payload's index of ${firstPayloadIndex}`,
    );
  }

  /** The three folders a sensor's files go in, the trial's, the participant's and the sensor's,
   * each trimmed; its BINARY_FILES, CALIBRATION_PARAMETERS and SENSOR_CALIBRATION go under the
   * last. Throws a RangeError, with why, where any is empty, "." or "..", or holds a slash or a
   * backslash. */
  sensorFolderSegments(trialId: string, participantId: string, sensorUniqueId: string): [string, string, string] {
    return this.withMessages((m) => {
      const folder = (i: number): string =>
        this.given(() => this.core.verisenseSensorFolder(m, trialId, participantId, sensorUniqueId, i), "a folder", m);
      return [folder(0), folder(1), folder(2)];
    });
  }

  /** A file's name as its duplicate `duplicateIndex`: " (n)" before its extension. Throws a
   * RangeError, with why, for an index under 2. */
  applyDuplicateSuffix(fileName: string, duplicateIndex: number): string {
    return this.given(
      (m) => this.core.verisenseDuplicateFileName(m, fileName, duplicateIndex),
      `a duplicate's index of ${duplicateIndex}`,
    );
  }

  /** The first of `fileName`, then its duplicates from " (2)" up, that none of the names already
   * there is. Throws a RangeError for a name holding a NUL, which no file name does. */
  nextAvailableDuplicateFileName(fileName: string, existing: readonly string[]): string {
    if (existing.some((name) => name.includes("\0"))) throw new RangeError("a file name holds no NUL");
    const bytes = utf8Bytes(existing.map((name) => name + "\0").join(""));
    return this.given((m) => this.core.verisenseNextAvailableFileName(m, fileName, bytes), "the names already there");
  }

  /** What a charger status value (0 to 7) means on the charger of the board of this hardware
   * version (0 to 255 each) and internal version (0 to 65535): "Not read yet" for 7, "Unknown" for
   * a value its chip does not give or a board whose chip is not known. */
  chargerStatusText(hardwareMajor: number, hardwareMinor: number, hardwareInternal: number, statusValue: number): string {
    const text = this.core.verisenseChargerStatusText(hardwareMajor, hardwareMinor, hardwareInternal, statusValue);
    if (text === null) {
      throw new RangeError(
        `hardware v${hardwareMajor}.${hardwareMinor}.${hardwareInternal} or a charger status of ${statusValue} is out of range`,
      );
    }
    return text;
  }

  /** A firmware version as major.minor.internal, each unpadded ("2.1.3"): 0 to 255, 0 to 255 and 0
   * to 65535. */
  firmwareVersionText(major: number, minor: number, internal: number): string {
    return this.given(
      (m) => this.core.verisenseFirmwareVersionText(m, major, minor, internal),
      `firmware v${major}.${minor}.${internal}`,
    );
  }

  /** Runs `f` on a Verisense's messages of its own, which hold the text it gives until it is
   * copied; frees them after. */
  private withMessages<T>(f: (m: Handle) => T): T {
    const m = this.core.verisenseNew();
    try {
      return f(m);
    } finally {
      this.core.verisenseFree(m);
    }
  }

  /** The text a call gave; where it gave none, a RangeError: the library's refusal, or else `what`
   * out of range. On messages of its own, or on `m`. */
  private given(f: (m: Handle) => string | null, what: string, m?: Handle): string {
    const call = (m: Handle): string => {
      const text = f(m);
      if (text !== null) return text;
      const refusal = this.core.verisenseRefusal(m);
      throw new RangeError(refusal ? refusal : `${what} is out of range`);
    };
    return m === undefined ? this.withMessages(call) : call(m);
  }
}

/** Text as UTF-8, without TextEncoder, which not every engine has (a lone surrogate as U+FFFD). */
function utf8Bytes(text: string): Uint8Array {
  const out: number[] = [];
  for (const ch of text) {
    let c = ch.codePointAt(0)!;
    if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 0x3f), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
  }
  return new Uint8Array(out);
}
