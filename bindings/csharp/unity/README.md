# shimmer-host-core for Unity

A Unity package of the C# binding (`com.shimmerresearch.hostcore`): a Shimmer3 or Shimmer3R in a
Unity app, through the same `ShimmerSession` as any .NET host. It is not a binding of its own. It
adds what Unity lacks: the native library placed where Unity loads it, a BLE link for each
platform, and a way to hand the session's events to Unity's main thread.

> **Not yet run in Unity.** The pieces are written and the parts that can be checked without Unity
> have been: below. Everything else waits for a Unity install.

## What it holds

| Part | Where | State |
|---|---|---|
| The C# binding for `netstandard2.0` and the assemblies it needs | `Runtime/Plugins/*.dll`, put there by `assemble.ps1` | Built. On .NET Framework 4.8, which has no `NativeLibrary` resolver, as Unity's Mono has not, it loaded the library beside it and streamed from the recorded sensor: 245 samples in 5 s at 51.2 Hz |
| The library for Windows, 64-bit | `Runtime/Plugins/x86_64/` | Built by `assemble.ps1` |
| The library for Android, `arm64-v8a` (a Quest) and `armeabi-v7a` | `Runtime/Plugins/Android/libs/<abi>/` | Built by `assemble.ps1` with cargo-ndk |
| A BLE link for Android | `Runtime/AndroidBleLink.cs` and `Runtime/Plugins/Android/ShimmerGattLink.java` | The Java compiles against Android's API. The C# has not been compiled: it needs Unity's own assemblies |
| `MainThread.Post`, which runs an action on Unity's main thread | `Runtime/MainThread.cs` | Not compiled |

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

On Android the app asks for the Bluetooth permissions first: `BLUETOOTH_SCAN` and
`BLUETOOTH_CONNECT` from Android 12, location before it.

## Still to do

- **Run it in Unity**: the editor on Windows with the recorded sensor, then an Android build on a
  phone with a Shimmer3R over BLE, counting samples.
- **Unity's import settings** for each native library (platform and CPU), as `.meta` files.
- **IL2CPP**: a `link.xml` so the binding is not stripped, and a check that the assemblies above
  do not clash with Unity's own.
- **iOS**, which links the library statically, so the binding's imports name `__Internal` there;
  **macOS** and **Linux** libraries; a BLE link for each of iOS, macOS and Windows.
- **A sample scene**, built by code with flat colours and no textures, kept under about 5 MB.
- **The release gate** (`docs/RELEASING.md`) on each platform it claims.
