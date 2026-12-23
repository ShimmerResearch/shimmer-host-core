# What is next

The work planned next, in no fixed order. The tickets are in Jira, under the umbrella ticket
DEV-1134 (DEV-1381 for Verisense). What has already run, binding by binding, is in
[bindings/TESTED.md](../bindings/TESTED.md), and the bindings' release order is in
[RELEASING.md](RELEASING.md#the-waves).

1. **The USB connection** in the Swift app (serial ports on macOS) and the Android app (a USB
   serial driver), as the TypeScript, Python and Java apps have it (`bindings/CAPTURE.md`).
2. **Android over a real device:** the AAR behind ShimmerAndroidAPI's Bluetooth transport, beside
   its ShimmerBluetooth driver, as the desktop capture example does.
3. **More of each binding on the same ABI:**
   - React Native, through the TypeScript binding. Its native core, BLE link and Shimmer Capture
     are in (`bindings/typescript/react-native`). S2, its BLE throughput spike on a phone, is to
     come (`bindings/typescript/REACT_NATIVE.md`).
   - For Swift, the BLE link on an iPhone.
   - Every binding's link and session brought to `bindings/HOST.md`.
   - Publishing the packages: the jar, the wheels, the AAR, the npm package, the XCFramework and
     the NuGet package.
4. **Verisense (DEV-1381):**
   - A BLE link for a Verisense in each binding, driving `VerisenseSession` and `VerisenseDfu`, as
     `bindings/HOST.md` has one for LogAndStream.
   - A file decoded with the calibration blob its payloads' CRC names.
   - C#'s Verisense messages, configuration, data and files classes, and its replay of the vectors
     besides `utilities`.
5. **Swift:** its USB and Classic HIL runners on a unit, and its tests on iOS, last run on the
   Simulator at C ABI 21. At C ABI 40 it was compiled and run on a Mac (2026-12-10,
   `bindings/TESTED.md`): the binding's tests, Swift Capture's, and the BLE HIL on a Shimmer3R.
   The NeuroLynQ Span (C ABI 41) is written on Windows, and still to be compiled and run.
6. **Dart:** a USB link and a dock session. At C ABI 40 its tests ran on a Mac (2026-12-10,
   `bindings/TESTED.md`); at C ABI 42, with the NeuroLynQ Span, on Windows only.
7. **The Capture apps:** a session's files read as one, and the factory test's report shown test by
   test, through `SdSession` and `FactoryTestReport`.
8. **The event channel (DEV-971):** in the library, the C ABI (22, with the button mode as two parts
   in 23), its traces, every binding and the Capture apps. It has run on a Shimmer3R on
   LogAndStream v1.01.026 (2026-11-13: markers live, button presses recorded). Still to come: the
   TTL input's records on a unit.
9. **Audio recording (DEV-99):** in the library, the C ABI (22), its traces, every binding and the
   Capture apps. On Shimmer3Rs on v1.01.026, its probe answered and its status was read
   (2026-11-13). Still to come: a recording on a unit.
10. **Reconnecting (DEV-1484):** an optional reconnect in the Java, Python, C#, Swift and Dart
    sessions, as TypeScript's `ReconnectingSession` has it, and the setting in each Capture app.
11. **The LSL stream (DEV-1685):** the stream's description and clock in the Swift, Dart and
    TypeScript bindings, as Python, Java and C# have them ([LSL.md](LSL.md)), so that
    `lsl_stream_clock` can move to `traces/`. And the sync-pulse hardware test that gates freezing
    the clock's rule.
12. **NeuroLynQ (DEV-1726):** a node over its own link, its storage and the Backup tree, a trial's
    plan and the port probe in Java and Android, Python, C#, Swift and Dart, as TypeScript has
    them. The node's staged traces then move to `conformance/traces/neurolynq/`. A ShimmerGQ's sessions are
    imported from its card, so a GQ's storage over its dock is not planned.
