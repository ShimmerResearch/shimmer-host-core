# The Unity package: the C# binding in the Unity editor and a Windows player, and on an Android phone over BLE, with the Vitals walk sample

- **When:** 2026-12-17 and 2026-12-18
- **Commit:** `da039b86` (the probes), `72942d05` (the walk), `158a88e0` (the walk with labels and the heart) (`DEV-1770_unity_package`), on `main` at `d90ba90a`, C ABI 44
- **Where:** windows11-laptop, Windows 11 (the editor and the Windows player); redmi9at-android10, Android 10, armeabi-v7a (the phone)
- **Toolchains:** Unity 6000.3.31f1 (6.3 LTS), Personal; the editor's Mono; the Android player IL2CPP, ARM64 and ARMv7, minimum API 25, with the Android SDK's NDK 27.2.12479018 and JDK 17; the library 0.1.0 (C ABI 44)
- **Units:** the recorded sensor (`conformance/traces`): Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz; Shimmer3R-9A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz; Shimmer3R-2F31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz, with GSR and PPG switched on for this run (an Optical Pulse probe on a finger)

| What | Result |
|---|---|
| The editor, batch mode: a probe script opens a `ShimmerSession` on the recorded sensor and streams for 25 s | passed: ready with the recording's identity, 245 samples by 5 s; the recording holds 493 samples (about 9.6 s) and then is quiet, as `RecordedSensor` is |
| The phone: a probe app opens an `AndroidBleLink` to Shimmer3R-9A3F and streams for 30 s | passed: ready in 2.6 s with 31 channels; 1,527 samples in 30.0 s (245, 501, 757, 1,013, 1,270 and 1,525 at 5 s steps), no errors |
| The Vitals walk, a Windows player (Mono) on the recorded sensor, screenshots at 7 to 33 s | passed: the scene draws in flat colours, the walls scroll, and the recording plays again when it runs out (1,003 samples by 29 s) |
| The Vitals walk on the phone, Shimmer3R-9A3F over BLE | passed: BLE, MTU 517, 51.2 Hz; 1,362 samples in about 26.5 s; no errors in the log |
| The Vitals walk on the phone, Shimmer3R-2F31 over BLE, GSR and PPG on, recorded on the phone's screen for 50 and 90 s | passed: the walls show `GSR_Skin_Conductance`, `PPG_A1` (with the heart) and `Accel_LN_X`; 2,521 samples by 60 s; no errors in the log |

**Not run:** a Meta Quest or any `arm64-v8a` device (none here); a Shimmer3; Bluetooth Classic and USB, which the package has no link for; the Windows library in a standalone player streaming from a unit (the Windows player ran on the recorded sensor only); iOS, macOS and Linux.

## Findings

- **On an Android 10 phone, `connectGatt` to an address the phone has not scanned fails.** The link now scans for the address first (up to 20 s), and every connection to a unit that was advertising succeeded after that.
- **A plain `.so` in a package is left out of the APK.** The library goes in an `.androidlib` with its manifest, which also declares the Bluetooth permissions.
- **IL2CPP leaves the physics module out of a build that uses no physics**, so `GameObject.CreatePrimitive` fails adding its `BoxCollider`. The sample draws its cubes with a `MeshFilter` and `MeshRenderer` instead.
- **Unity's built-in text shader draws through the walls**, so the sample carries a small shader for its labels that tests depth.
- **After the app on the phone closed, the Shimmer3R often went silent over BLE** (v1.01.031: 2F31 after 4 of 5, 9A3F after the one close noted): no advertising heard by the phone or a PC until the unit was power cycled. Once, the unit answered a PC a few seconds after the close. Not yet taken up.
