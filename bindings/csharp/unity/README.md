# shimmer-host-core for Unity

A Unity package of the C# binding (`com.shimmerresearch.hostcore`): a Shimmer3 or Shimmer3R in a
Unity app, through the same `ShimmerSession` as any .NET host. It is not a binding of its own. It
adds what Unity lacks: the native library placed where Unity loads it, a BLE link for each
platform, and a way to hand the session's events to Unity's main thread.

> **Pre-Alpha.** Run in Unity 6.3 LTS (6000.3.31f1) on two targets so far: the editor on Windows,
> streaming from the recorded sensor, and an Android phone (Android 10, 32-bit ARM), streaming from a
> Shimmer3R over BLE. Not yet run on a Quest, nor on any other platform.

## What it holds

| Part | Where | State |
|---|---|---|
| The C# binding for `netstandard2.0` and the assemblies it needs | `Runtime/Plugins/*.dll`, put there by `assemble.ps1` | In the editor (Mono, Windows) it streamed from the recorded sensor: 245 samples in 5 s at 51.2 Hz. Under IL2CPP on Android it streamed from a device |
| The library for Windows, 64-bit | `Runtime/Plugins/x86_64/` | Built by `assemble.ps1`; loaded by the editor |
| An Android library: the BLE link's Java, the library for `arm64-v8a` (a Quest) and `armeabi-v7a`, and the Bluetooth permissions | `Runtime/Plugins/Android/ShimmerHostCore.androidlib/` (the libraries in `libs/<abi>/`, put there by `assemble.ps1` with cargo-ndk) | Gradle builds it into the app. On a phone (Android 10, `armeabi-v7a`) a Shimmer3R over BLE gave 1,527 samples in 30 s at 51.2 Hz, ready 2.6 s after the link opened. `arm64-v8a` is built and packaged, not yet run |
| A BLE link for Android | `Runtime/AndroidBleLink.cs`, over the Java above | It scans for the address it is given, then connects. It compiles on every platform, so an app builds in the editor, and it opens only on an Android device |
| `MainThread.Post`, which runs an action on Unity's main thread | `Runtime/MainThread.cs` | Compiled; used by the phone run |
| The Vitals walk sample (below) | `Samples~/VitalsWalk/`: one script, one scene and a label shader, 33 KB | Run as a Windows player on the recorded sensor, and on the phone above with a Shimmer3R over BLE (51.2 Hz, nothing dropped over 26 s) |

The binaries are build outputs and stay out of git (`.gitignore`). Assemble them, with the .NET
SDK, Rust and, for Android, cargo-ndk and the NDK:

```
pwsh bindings/csharp/unity/assemble.ps1
```

Then add the package to a Unity project by its folder: Window > Package Manager > Add package from
disk, `bindings/csharp/unity/com.shimmerresearch.hostcore/package.json`.

## Use

```csharp
using ShimmerResearch.HostCore.LogAndStream;
using ShimmerResearch.HostCore.Unity;

var session = new ShimmerSession(new AndroidBleLink("C4:1C:09:39:9A:3F", "Shimmer3R-9A3F"));
session.Sample += values => MainThread.Post(() => Show(values)); // samples come on another thread
await session.OpenAsync();
await session.StartStreamingAsync();
```

The package's manifest declares the Bluetooth permissions; the app still asks the user for them at
run time before it opens the link: `BLUETOOTH_SCAN` and `BLUETOOTH_CONNECT` from Android 12, fine
location before it (the link scans for the device's address before connecting).

For Android, set the scripting backend to IL2CPP, which `arm64-v8a` needs, and tick both ARM
architectures in Player Settings: a Quest is `arm64-v8a`, and some phones are `armeabi-v7a` only.

## The Vitals walk sample

Window > Package Manager > the package > Samples > Vitals walk > Import, then open its
`VitalsWalk` scene. A walk round a blocky landscape past three measuring stations, each a wall of
blocks scrolling one live signal: GSR, PPG, ECG, ExG, respiration or temperature where the device
streams them, its motion where it does not. It is built in code from flat-coloured cubes, with no
textures, models or Asset Store content, and needs no input setup: the walk goes on its own, with a
Pause button.

Each station takes one channel per signal, the first whose name matches (`GSR_Skin_Conductance`,
not every GSR channel), and its plinth names the channel with its units and newest value. A PPG's
station has a blocky heart beside it that swells with the newest part of the wave, so it beats with
the pulse; there is no beat detection, so no heart rate yet. A Shimmer3R's PPG reads only while it
streams: the firmware powers the PPG connector, and so the probe's LED, when sampling starts.

- **On Android** it connects to the Shimmer at the `Address` set on the `Vitals walk` object, over
  BLE.
- **Elsewhere** (the editor, a desktop player) it plays the recorded sensor from the repository's
  `conformance/traces`, found beside the package when the package is added from a clone, or named
  by `RecordedTraces`, `SHIMMER_TRACES` or `-shimmerTraces <dir>`. The recording holds about 10 s
  of streaming and is played again when it runs out.

Under the built-in render pipeline the blocks use Unity's default material, which the scene names
so that a player build keeps its shader; under URP or HDRP they use the pipeline's default. They
are drawn without colliders, so a build that uses no physics, as IL2CPP strips it, still works.
The labels use the sample's own `VitalsWalkLabel.shader` (built-in pipeline), named by the scene:
Unity's text shader draws through the walls.

## Still to do

- **A Quest**, and an `arm64-v8a` device generally.
- **The Windows library's import settings** (editor and standalone, x86_64) in its `.meta` file. The
  editor found it by its folder; a standalone build is untried.
- **IL2CPP stripping at a higher level**: the phone build used the default level, and nothing was
  stripped that the run needed. A `link.xml` if a stricter level strips the binding.
- **iOS**, which links the library statically, so the binding's imports name `__Internal` there;
  **macOS** and **Linux** libraries; a BLE link for each of iOS, macOS and Windows.
- **The release gate** (`docs/RELEASING.md`) on each platform it claims.
