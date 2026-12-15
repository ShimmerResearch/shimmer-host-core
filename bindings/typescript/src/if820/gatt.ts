/** A Shimmer3R's Bluetooth module update services over BLE (bindings/HOST.md), by their UUIDs: what a
 * link's update channel (`UpdateChannel`) finds beside the serial service. */

/** A Shimmer3R's Bluetooth module update service (Infineon's OTA firmware upgrade), and the same
 * for signed images, with their control point and data characteristic. Neither is advertised. */
export const IF820_UPDATE_GATT = {
  service: "ae5d1e47-5c13-43a0-8635-82ad38a1381f",
  secureService: "c7261110-f425-447a-a1bd-9d7246768bd8",
  controlPoint: "a3dd50bf-f7a7-4e99-838e-570a086c661b",
  data: "a2e86c7a-d961-4091-b74f-2409e72efe26",
} as const;

/** Which of the two update services a link found: the plain one, or the one for signed images. */
export type UpdateService = "plain" | "secure";
