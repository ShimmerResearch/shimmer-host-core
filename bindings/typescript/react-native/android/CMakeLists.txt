# The native module for Android: the app's CMake build takes this (react-native.config.js). The core
# is linked as a static library, built for each ABI by scripts/build-core.sh into core/android/.
cmake_minimum_required(VERSION 3.13)
project(ShimmerHostCoreReactNative)

set(CORE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/../core)
set(CORE_LIBRARY ${CORE_DIR}/android/${ANDROID_ABI}/libshimmer_host_core.a)
if(NOT EXISTS ${CORE_LIBRARY})
    message(FATAL_ERROR "No core for ${ANDROID_ABI} at ${CORE_LIBRARY}: run npm run build:core in the package first")
endif()
add_library(shimmer_host_core STATIC IMPORTED)
set_target_properties(shimmer_host_core PROPERTIES IMPORTED_LOCATION ${CORE_LIBRARY})

add_library(
    shimmerresearch-host-core-react-native STATIC
    ../cpp/ShimmerHostCoreModule.cpp
    ../cpp/NativeCore.cpp
    ../cpp/NativeCoreFunctions.cpp
)

set_target_properties(
    shimmerresearch-host-core-react-native PROPERTIES
    CXX_STANDARD 20
    CXX_STANDARD_REQUIRED ON
    CXX_EXTENSIONS OFF
)

target_include_directories(
    shimmerresearch-host-core-react-native PUBLIC
    ../cpp
    ${CORE_DIR}/include
)

target_link_libraries(
    shimmerresearch-host-core-react-native
    jsi
    reactnative
    react_codegen_ShimmerHostCoreSpec
    shimmer_host_core
    log
)
