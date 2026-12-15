// The native module: a C++ Turbo Module, one source for iOS and Android. `createCore` makes the
// `Core` (bindings/typescript/src/core.ts) the TypeScript binding's classes call: NativeCore.h.
// `onMac` says whether the app runs on a Mac, which only the platform knows.
#pragma once

#include <ShimmerHostCoreSpecJSI.h>

#include <memory>

namespace facebook::react {

class ShimmerHostCoreModule : public NativeShimmerHostCoreCxxSpec<ShimmerHostCoreModule> {
 public:
  explicit ShimmerHostCoreModule(std::shared_ptr<CallInvoker> jsInvoker);

  /// A new `Core`, with a handle table of its own.
  jsi::Object createCore(jsi::Runtime& rt);

  /// Whether the app runs on a Mac: an iOS app run there as "Designed for iPad", or Mac Catalyst.
  /// Always false on Android. A BLE link on a Mac has a Shimmer3R's first command wait for the
  /// link's quiet spell (bindings/HOST.md).
  bool onMac(jsi::Runtime& rt);
};

}  // namespace facebook::react
