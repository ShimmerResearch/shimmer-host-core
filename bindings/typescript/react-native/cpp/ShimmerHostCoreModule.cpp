#include "ShimmerHostCoreModule.h"

#include "NativeCore.h"

#if defined(__APPLE__)
// ios/OnLoad.mm: asking takes Foundation, which this file does not have.
extern "C" bool ShimmerHostCoreOnMac(void);
#endif

namespace facebook::react {

ShimmerHostCoreModule::ShimmerHostCoreModule(std::shared_ptr<CallInvoker> jsInvoker)
    : NativeShimmerHostCoreCxxSpec(std::move(jsInvoker)) {}

jsi::Object ShimmerHostCoreModule::createCore(jsi::Runtime& rt) {
  return shimmer::makeCore(rt);
}

bool ShimmerHostCoreModule::onMac(jsi::Runtime&) {
#if defined(__APPLE__)
  return ShimmerHostCoreOnMac();
#else
  return false;
#endif
}

}  // namespace facebook::react
