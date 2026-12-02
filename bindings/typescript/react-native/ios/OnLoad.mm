// Registers the C++ native module on iOS; on Android the app's CMake build registers it from
// react-native.config.js.
#import <Foundation/Foundation.h>
#import <ReactCommon/CxxTurboModuleUtils.h>

#import "ShimmerHostCoreModule.h"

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
