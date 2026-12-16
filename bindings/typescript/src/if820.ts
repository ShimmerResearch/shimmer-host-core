/**
 * The IF820: a Shimmer3R's Bluetooth module, and its update. The package's `/if820`.
 *
 *     if (if820UpdateAvailable(lib, banner, latest)) await session.updateModule(image);
 *
 * `If820Update` is one update of the module's firmware, which `ShimmerSession.updateModule()` (the
 * package's `/logandstream`) runs over a link's update channel (`Link.moduleUpdate()`), found by
 * its services (`IF820_UPDATE_GATT`); `if820UpdateAvailable` says whether an image is an update
 * for the module a banner names. Nothing here names `/logandstream`: the session names this.
 */

export { IF820_UPDATE_GATT, type UpdateService } from "./if820/gatt.ts";
export { If820Update, if820UpdateAvailable, type ModuleUpdateResult, type UpdateStep } from "./if820/update.ts";
