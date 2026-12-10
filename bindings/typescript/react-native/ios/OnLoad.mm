// Registers the C++ native module on iOS; on Android the app's CMake build registers it from
// react-native.config.js. And answers the module's `onMac`, which takes Foundation.
#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#import <ReactCommon/CxxTurboModuleUtils.h>

#import "ShimmerHostCoreModule.h"

/// Whether the app runs on a Mac: built for Mac Catalyst, or an iOS app run there as "Designed for
/// iPad" (iOS 14 and later; before that an iOS app could not run on a Mac).
extern "C" bool ShimmerHostCoreOnMac(void)
{
#if TARGET_OS_MACCATALYST
  return true;
#else
  if (@available(iOS 14.0, *)) {
    return NSProcessInfo.processInfo.isiOSAppOnMac;
  }
  return false;
#endif
}

@interface ShimmerHostCoreOnLoad : NSObject
@end

@implementation ShimmerHostCoreOnLoad

using namespace facebook::react;

+ (void)load
{
  registerCxxModuleToGlobalModuleMap(
      std::string(ShimmerHostCoreModule::kModuleName),
      [](std::shared_ptr<CallInvoker> jsInvoker) {
        return std::make_shared<ShimmerHostCoreModule>(jsInvoker);
      });
}

@end
