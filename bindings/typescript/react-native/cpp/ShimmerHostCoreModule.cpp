#include "ShimmerHostCoreModule.h"

#include "NativeCore.h"

namespace facebook::react {

ShimmerHostCoreModule::ShimmerHostCoreModule(std::shared_ptr<CallInvoker> jsInvoker)
    : NativeShimmerHostCoreCxxSpec(std::move(jsInvoker)) {}

jsi::Object ShimmerHostCoreModule::createCore(jsi::Runtime& rt) {
  return shimmer::makeCore(rt);
}

}  // namespace facebook::react
