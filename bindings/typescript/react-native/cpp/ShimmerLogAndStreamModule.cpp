#include "ShimmerLogAndStreamModule.h"

#include "NativeCore.h"

namespace facebook::react {

ShimmerLogAndStreamModule::ShimmerLogAndStreamModule(std::shared_ptr<CallInvoker> jsInvoker)
    : NativeShimmerLogAndStreamCxxSpec(std::move(jsInvoker)) {}

jsi::Object ShimmerLogAndStreamModule::createCore(jsi::Runtime& rt) {
  return shimmer::makeCore(rt);
}

}  // namespace facebook::react
