/**
 * How a host finds a Verisense over BLE (bindings/HOST.md): its serial service, by its UUIDs, and the
 * name it goes by. A platform's BLE link looks for these: `GattLink` (the package's `/gatt`) given
 * `VERISENSE_GATT`, which the web's `VerisenseBleLink` is.
 */

import type { GattProfile } from "../link.ts";

/** A Verisense's serial service, Nordic's UART service: the host writes one characteristic and is
 * notified on the other. The firmware reads each write as one whole request. */
export const VERISENSE_GATT: GattProfile = {
  service: "6e400001-b5a3-f393-e0a9-e50e24dcca9e",
  write: "6e400002-b5a3-f393-e0a9-e50e24dcca9e",
  notify: "6e400003-b5a3-f393-e0a9-e50e24dcca9e",
  wholeWrites: true,
};

/** The firmware update's service (`VerisenseDfu`), which the application and the bootloader offer. */
export const VERISENSE_DFU_SERVICE = "0000fe59-0000-1000-8000-00805f9b34fb";

/** What a Verisense's name starts with ("Verisense-00-E12345672F31"), unless its production
 * configuration gives it another prefix. */
export const VERISENSE_NAME_PREFIX = "Verisense";
