// Registers the C++ native module on iOS; on Android the app's CMake build registers it from
// react-native.config.js.
#import <Foundation/Foundation.h>
#import <ReactCommon/CxxTurboModuleUtils.h>

#import "ShimmerLogAndStreamModule.h"

@interface ShimmerLogAndStreamOnLoad : NSObject
@end

@implementation ShimmerLogAndStreamOnLoad

using namespace facebook::react;

+ (void)load
{
  registerCxxModuleToGlobalModuleMap(
      std::string(ShimmerLogAndStreamModule::kModuleName),
      [](std::shared_ptr<CallInvoker> jsInvoker) {
        return std::make_shared<ShimmerLogAndStreamModule>(jsInvoker);
      });
}

@end
