//! Builds liblsl (the pinned submodule, or `LIBLSL_SRC`) as a static library with CMake and links
//! it. Our own few lines, not the `lsl` crate's, which is stale. Needs CMake 3.23+ and a C++
//! compiler; `CMAKE` names the cmake executable where it is not on PATH.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| {
        panic!("could not run {cmd:?}: {e} (is CMake 3.23+ on PATH, or CMAKE set?)")
    });
    assert!(status.success(), "{cmd:?} failed: {status}");
}

/// The CMake settings for macOS and iOS. liblsl builds `lsl.framework` on Apple platforms unless
/// told otherwise, and this links `liblsl.a`. CMake builds for the host unless told the target's
/// architecture and, for iOS, its SDK. Its deployment target is the one rustc links for, which is
/// `MACOSX_DEPLOYMENT_TARGET` or `IPHONEOS_DEPLOYMENT_TARGET` where set, else rustc's default for
/// the target: liblsl built for a newer OS than the link calls what the older one lacks
/// (`___chkstk_darwin` on iOS before 13).
fn apple(configure: &mut Command, target_os: &str) {
    configure.arg("-DLSL_FRAMEWORK=OFF");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64".to_string(),
        a => a.to_string(),
    };
    configure.arg(format!("-DCMAKE_OSX_ARCHITECTURES={arch}"));
    let variable = if target_os == "ios" {
        // aarch64-apple-ios-sim says "sim"; x86_64-apple-ios is only ever the Simulator.
        let simulator =
            env::var("CARGO_CFG_TARGET_ABI").as_deref() == Ok("sim") || arch == "x86_64";
        let sdk = if simulator {
            "iphonesimulator"
        } else {
            "iphoneos"
        };
        configure
            .arg("-DCMAKE_SYSTEM_NAME=iOS")
            .arg(format!("-DCMAKE_OSX_SYSROOT={sdk}"));
        "IPHONEOS_DEPLOYMENT_TARGET"
    } else {
        "MACOSX_DEPLOYMENT_TARGET"
    };
    println!("cargo:rerun-if-env-changed={variable}");
    // Prints `<variable>=<version>`, the variable's value where set.
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let printed = Command::new(&rustc)
        .args(["--target", &env::var("TARGET").unwrap()])
        .args(["--print", "deployment-target"])
        .output()
        .unwrap_or_else(|e| panic!("could not run {rustc}: {e}"));
    let printed = String::from_utf8_lossy(&printed.stdout);
    let version = printed
        .trim()
        .split_once('=')
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| panic!("rustc printed no deployment target: {printed:?}"));
    configure.arg(format!("-DCMAKE_OSX_DEPLOYMENT_TARGET={version}"));
}

/// The CMake settings for Android: the NDK's toolchain file, the target's ABI and the platform
/// level. Without them CMake builds liblsl for the host and nothing links. `ANDROID_NDK_HOME` (set
/// by cargo-ndk) names the NDK; `ANDROID_PLATFORM` sets the level, else `android-24`. NDK builds
/// need a single-config generator, so Ninja is used (`NINJA` names it where it is not on PATH).
fn android(configure: &mut Command) {
    let ndk = env::var("ANDROID_NDK_HOME")
        .or_else(|_| env::var("ANDROID_NDK_ROOT"))
        .expect("ANDROID_NDK_HOME is not set (cargo-ndk sets it)");
    println!("cargo:rerun-if-env-changed=ANDROID_NDK_HOME");
    println!("cargo:rerun-if-env-changed=ANDROID_PLATFORM");
    println!("cargo:rerun-if-env-changed=NINJA");
    let abi = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64-v8a",
        "arm" => "armeabi-v7a",
        "x86_64" => "x86_64",
        "x86" => "x86",
        a => panic!("no Android ABI for {a}"),
    };
    let platform = env::var("ANDROID_PLATFORM").unwrap_or_else(|_| "android-24".into());
    configure
        .arg("-G")
        .arg("Ninja")
        .arg(format!(
            "-DCMAKE_TOOLCHAIN_FILE={}",
            PathBuf::from(ndk)
                .join("build/cmake/android.toolchain.cmake")
                .display()
        ))
        .arg(format!("-DANDROID_ABI={abi}"))
        // The link below is against c++_shared; the app packages libc++_shared.so.
        .arg("-DANDROID_STL=c++_shared")
        .arg(format!("-DANDROID_PLATFORM={platform}"));
    if let Ok(n) = env::var("NINJA") {
        configure.arg(format!("-DCMAKE_MAKE_PROGRAM={n}"));
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=LIBLSL_SRC");
    println!("cargo:rerun-if-env-changed=CMAKE");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = env::var("LIBLSL_SRC")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("liblsl"));
    assert!(
        src.join("CMakeLists.txt").exists(),
        "liblsl sources not found at {src:?}: run `git submodule update --init lsl-outlet/liblsl`"
    );
    // Naming any path turns off cargo's rebuild on every change, so name all of liblsl's: a bumped
    // submodule or an edit under `LIBLSL_SRC` changes sources, not just the top CMakeLists.txt.
    for path in ["CMakeLists.txt", "cmake", "src", "include"] {
        println!("cargo:rerun-if-changed={}", src.join(path).display());
    }

    // CMake's cache records the source directory it was configured for and refuses another, so each
    // source tree (the submodule, or a checkout named by LIBLSL_SRC) gets its own build directory.
    let tree = src.canonicalize().unwrap_or_else(|_| src.clone());
    let tag = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        tree.hash(&mut h);
        h.finish()
    };
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join(format!("liblsl-build-{tag:016x}"));
    let cmake = env::var("CMAKE").unwrap_or_else(|_| "cmake".into());
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");

    let mut configure = Command::new(&cmake);
    configure
        .arg("-S")
        .arg(&src)
        .arg("-B")
        .arg(&out)
        .arg("-DLSL_BUILD_STATIC=ON")
        .arg("-DLSL_BUILD_EXAMPLES=OFF")
        .arg("-DLSL_UNITTESTS=OFF")
        .arg("-DLSL_BUNDLED_BOOST=ON")
        // LTO objects cannot be linked by rustc's linker.
        .arg("-DLSL_OPTIMIZATIONS=OFF")
        .arg("-DCMAKE_BUILD_TYPE=Release")
        .arg("-DCMAKE_POSITION_INDEPENDENT_CODE=ON");
    // liblsl fetches pugixml 1.15 with CMake's FetchContent, so the first build needs the network;
    // `PUGIXML_SRC` points it at a checkout instead.
    println!("cargo:rerun-if-env-changed=PUGIXML_SRC");
    if let Ok(p) = env::var("PUGIXML_SRC") {
        configure.arg(format!("-DFETCHCONTENT_SOURCE_DIR_PUGIXML={p}"));
    } else {
        // CMake keeps a -D in its cache, so a build that once had PUGIXML_SRC would go on using that
        // checkout (or fail once it is gone) after the variable is unset.
        configure.arg("-UFETCHCONTENT_SOURCE_DIR_PUGIXML");
    }
    if msvc {
        // Match the core's static C runtime (.cargo/config.toml, +crt-static).
        configure
            .arg("-DCMAKE_POLICY_DEFAULT_CMP0091=NEW")
            .arg("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded");
    }
    if target_os == "android" {
        android(&mut configure);
    }
    if target_os == "macos" || target_os == "ios" {
        apple(&mut configure, &target_os);
    }
    run(&mut configure);
    run(Command::new(&cmake)
        .arg("--build")
        .arg(&out)
        .arg("--config")
        .arg("Release")
        .arg("--target")
        .arg("lsl")
        .arg("--parallel"));

    // Single-config generators put the library in `out`, multi-config (Visual Studio) in
    // `out/Release`.
    println!("cargo:rustc-link-search=native={}", out.display());
    println!(
        "cargo:rustc-link-search=native={}",
        out.join("Release").display()
    );
    // liblsl's XML library is a separate static library, fetched and built by its CMake.
    let pugi = out.join("_deps").join("pugixml-build");
    println!("cargo:rustc-link-search=native={}", pugi.display());
    println!(
        "cargo:rustc-link-search=native={}",
        pugi.join("Release").display()
    );
    println!("cargo:rustc-link-lib=static=lsl");
    println!("cargo:rustc-link-lib=static=pugixml");
    match target_os.as_str() {
        "windows" => {
            for l in ["iphlpapi", "winmm", "mswsock", "ws2_32"] {
                println!("cargo:rustc-link-lib={l}");
            }
        }
        "macos" | "ios" => println!("cargo:rustc-link-lib=c++"),
        "android" => println!("cargo:rustc-link-lib=c++_shared"),
        _ => println!("cargo:rustc-link-lib=stdc++"),
    }
}
