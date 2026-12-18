# Puts the built binding and the native library into the Unity package, where Unity takes them from:
# the managed assemblies in Runtime/Plugins/, the Windows library in Runtime/Plugins/x86_64/, and
# Android's in Runtime/Plugins/Android/ShimmerHostCore.androidlib/libs/<abi>/. None of them is kept in git (.gitignore).
#
#   pwsh bindings/csharp/unity/assemble.ps1            # Windows and Android
#   pwsh bindings/csharp/unity/assemble.ps1 -NoAndroid # Windows only
#
# Needs the .NET SDK and Rust; Android needs cargo-ndk and the NDK (bindings/android/README.md).
param([switch]$NoAndroid)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../../..").Path
$package = Join-Path $PSScriptRoot 'com.shimmerresearch.hostcore'
$plugins = Join-Path $package 'Runtime/Plugins'

# The binding for netstandard2.0, the target Unity takes, and the assemblies it needs there.
$project = Join-Path $root 'bindings/csharp/src/ShimmerResearch.HostCore/ShimmerResearch.HostCore.csproj'
$out = Join-Path $root 'target/unity/managed'
dotnet publish $project -c Release -f netstandard2.0 -o $out --nologo -v quiet
if ($LASTEXITCODE -ne 0) { throw 'the C# binding did not build' }
foreach ($name in 'ShimmerResearch.HostCore', 'Microsoft.Bcl.AsyncInterfaces', 'System.Threading.Tasks.Extensions',
                  'System.Runtime.CompilerServices.Unsafe', 'System.IO.Ports') {
    Copy-Item (Join-Path $out "$name.dll") $plugins -Force
}

# The library for Windows, 64-bit.
Push-Location $root
try {
    cargo build --release --lib
    if ($LASTEXITCODE -ne 0) { throw 'the library did not build for Windows' }
} finally { Pop-Location }
$x64 = New-Item -ItemType Directory -Force (Join-Path $plugins 'x86_64')
Copy-Item (Join-Path $root 'target/release/shimmer_host_core.dll') $x64 -Force

# The library for Android's two ARM ABIs: a Quest is arm64-v8a, many phones still armeabi-v7a.
if (-not $NoAndroid) {
    $libs = Join-Path $plugins 'Android/ShimmerHostCore.androidlib/libs'
    Push-Location $root
    try {
        cargo ndk -t arm64-v8a -t armeabi-v7a --platform 24 -o $libs build --release --lib
        if ($LASTEXITCODE -ne 0) { throw 'the library did not build for Android' }
    } finally { Pop-Location }
}
Write-Host "assembled $package"
