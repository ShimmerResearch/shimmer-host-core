/**
 * The IF820: a Shimmer3R's Bluetooth module, and its update. The package's `/if820`.
 *
 *     if (if820UpdateAvailable(lib, banner, latest)) await session.updateModule(image);
 *
 * `If820Update` is one update of the module's firmware, which `ShimmerSession.updateModule()` (the
 * package's `/logandstream`) runs over a link's update channel (`Link.moduleUpdate()`), found by
 * its services (`IF820_UPDATE_GATT`); `if820UpdateAvailable` says whether an image is an update
 * for the module a banner names, and `if820UpdateOffered` the same for an image that may be a test
 * build, which `if820UpdateInstalled` says the module now runs; `if820Crc32` is the CRC an image is checked against before it is
 * sent, and `If820Unsupported` names why a device's module may not be updated. Nothing here names
 * `/logandstream`: the session names this.
 */

export { IF820_UPDATE_GATT, type UpdateService } from "./if820/gatt.ts";
export {
  If820Update,
  If820Unsupported,
  if820Crc32,
  if820UpdateAvailable,
  if820UpdateInstalled,
  if820UpdateOffered,
  type ModuleUpdateResult,
  type UpdateStep,
} from "./if820/update.ts";
