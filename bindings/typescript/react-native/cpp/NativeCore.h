// The core's C ABI (include/shimmer_logandstream.h) as the `Core` the TypeScript binding's classes
// call (bindings/typescript/src/core.ts): a plain JavaScript object with a JSI function for each C
// function, named as `Core` names it, taking and returning values where C has pointers.
//
// Handles are small whole numbers from a table of this core's own, never pointers: on Android arm64
// a pointer carries a tag in its top byte, past what a JavaScript number holds exactly; and a handle
// that is stale, or of the wrong kind, throws rather than reaching the core.
#pragma once

#include <jsi/jsi.h>

namespace shimmer {

/// A new `Core`. Whatever is still open in it when the runtime lets go of it is freed then.
facebook::jsi::Object makeCore(facebook::jsi::Runtime& rt);

}  // namespace shimmer
