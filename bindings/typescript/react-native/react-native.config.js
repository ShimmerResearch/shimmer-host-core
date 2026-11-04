/**
 * The native module is C++ alone, one source for iOS and Android: on Android the app's CMake build
 * takes android/CMakeLists.txt; on iOS the podspec.
 *
 * @type {import('@react-native-community/cli-types').UserDependencyConfig}
 */
module.exports = {
  dependency: {
    platforms: {
      android: {
        cxxModuleCMakeListsModuleName: 'shimmerresearch-logandstream-react-native',
        cxxModuleCMakeListsPath: 'CMakeLists.txt',
        cxxModuleHeaderName: 'ShimmerLogAndStreamModule',
      },
    },
  },
};
