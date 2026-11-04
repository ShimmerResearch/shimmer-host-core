// The native module: a C++ Turbo Module, one source for iOS and Android. Its one method makes the
// `Core` (bindings/typescript/src/core.ts) the TypeScript binding's classes call: NativeCore.h.
#pragma once

#include <ShimmerLogAndStreamSpecJSI.h>

#include <memory>

namespace facebook::react {

class ShimmerLogAndStreamModule : public NativeShimmerLogAndStreamCxxSpec<ShimmerLogAndStreamModule> {
 public:
  explicit ShimmerLogAndStreamModule(std::shared_ptr<CallInvoker> jsInvoker);

  /// A new `Core`, with a handle table of its own.
  jsi::Object createCore(jsi::Runtime& rt);
};

}  // namespace facebook::react
