require "json"

package = JSON.parse(File.read(File.join(__dir__, "package.json")))

Pod::Spec.new do |s|
  s.name         = "ShimmerHostCoreReactNative"
  s.version      = package["version"]
  s.summary      = package["description"]
  s.homepage     = "https://github.com/ShimmerResearch/shimmer-host-core"
  s.license      = { :type => "LicenseRef-Shimmer-Hardware" }
  s.authors      = "Shimmer Research"

  s.platforms    = { :ios => min_ios_version_supported }
  s.source       = { :git => "https://github.com/ShimmerResearch/shimmer-host-core.git", :tag => "v#{s.version}" }

  # The native module, C++ alone (cpp/, shared with Android), and the core: the static library as the
  # XCFramework, with its header, both built by scripts/build-core.sh into core/.
  s.source_files = "ios/**/*.{h,m,mm}", "cpp/**/*.{h,cpp}"
  s.private_header_files = "ios/**/*.h"
  s.vendored_frameworks = "core/ios/CShimmerHostCore.xcframework"
  s.pod_target_xcconfig = {
    "HEADER_SEARCH_PATHS" => "\"$(PODS_TARGET_SRCROOT)/core/include\"",
  }

  install_modules_dependencies(s)
end
