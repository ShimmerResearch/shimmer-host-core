/**
 * How a host finds a Shimmer3 or Shimmer3R over BLE (bindings/HOST.md): the serial services it
 * offers, by their UUIDs, and the names it goes by. Every platform's BLE link uses these: `GattLink`
 * (the package's `/gatt`), and through it the web's `BleLink` and React Native's `BlePlxLink`.
 */

/** The device's serial service over BLE. */
export interface GattProfile {
  readonly service: string;
  readonly write: string;
  readonly notify: string;
  /** The module's RX flow characteristic, notified: subscribed to as well, best effort. */
  readonly rxFlow?: string;
}

const CA102 = "65333333-a115-11e2-9e9a-0800200ca102";
/** Shimmer3R: CA102 offers notify and write without response, and carries both directions; CA103 is
 * the IF820 CYSPP's RX flow. */
export const SHIMMER3R_GATT: GattProfile = {
  service: "65333333-a115-11e2-9e9a-0800200ca100",
  write: CA102,
  notify: CA102,
  rxFlow: "65333333-a115-11e2-9e9a-0800200ca103",
};
/** Shimmer3 (RN4678): its data characteristic offers notifications and indications. */
export const SHIMMER3_GATT: GattProfile = {
  service: "49535343-fe7d-4ae5-8fa9-9fafd205e455",
  write: "49535343-8841-43f4-a8d4-ecbe34729bb3",
  notify: "49535343-1e4d-4bd9-ba61-23c647249616",
};

// --- Finding a Shimmer over BLE (bindings/HOST.md) ----------------------------------------------
//
// A device has two names: the local name in its advertisement, and its device name, which a
// platform reads and caches. A Shimmer3 advertises its stock BLE name, S3BLE-XXXX, while its device
// name is its Classic one, Shimmer3-XXXX.

/** The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's
 * stock BLE name, S3BLE-XXXX. */
export const SHIMMER_NAME_PREFIXES: readonly string[] = ["Shimmer", "S3BLE"];

/** Whether a device is a Shimmer: either of its names starts with one of `SHIMMER_NAME_PREFIXES`, or
 * it advertises the Shimmer3R's serial service (which a renamed Shimmer3R still does). */
export function isShimmer(
  advertised: string | null | undefined,
  device: string | null | undefined,
  services: readonly string[] | null | undefined = [],
): boolean {
  if ((services ?? []).some((u) => u.toLowerCase() === SHIMMER3R_GATT.service)) return true;
  return [advertised, device].some((n) => !!n && SHIMMER_NAME_PREFIXES.some((p) => n.startsWith(p)));
}

/** Whether a device answers to `name`: its advertised name or its device name starts with it. */
export function matchesShimmerName(name: string, advertised: string | null | undefined, device: string | null | undefined): boolean {
  return [advertised, device].some((n) => !!n && n.startsWith(name));
}

/** The name a scan lists a device under: its device name where the platform reports one, else its
 * advertised name; null for neither. */
export function shownShimmerName(advertised: string | null | undefined, device: string | null | undefined): string | null {
  return device || advertised || null;
}
