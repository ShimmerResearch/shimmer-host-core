# Shimmer Capture (React Native): automatic reconnect, Read from device, the configuration image

**When:** 2026-12-02. **Commit:** the `DEV-1542_rn_capture_parity2` branch on `main` at `0586887f`,
its third commit, `ba3dfe98`. **Machine:** a Windows 11 laptop. **Hardware:** none; the recorded
sensor, over Bluetooth and on USB.

## What changed

The React Native example caught up with three more of `CAPTURE.md`'s features, each with its rules
in a module without UI and tested in Node:

- **Reconnecting automatically** (`example/src/capture/reconnect.ts`, `device.ts`, `model.ts`). A
  dropped BLE link, or the recorded sensor's, is reconnected in the device's own row: each try is
  the app's connect on the target it kept, timed by the library's `startAutoReconnect` (C ABI 33);
  a banner with the try, the next wait and Cancel; Disconnect is Cancel meanwhile and the connect
  button is held; the stream started again as `planStreamResume` says, and a recording that was
  open, saved whole at the drop, gone on in a new file. The setting is on by default and kept in the
  app's folder. Not reconnected: the recorded sensor on USB, the link the module's update drops, a
  first connect that never completed, and anything after Cancel. The recorded sensor is now one
  device across its connections, and the model can drop its link and refuse its next tries.
- **Read from device** (`configImage.ts`, `device.ts`). The configuration read again
  (`readConfiguration`, C ABI 34; over USB the dock's own read), the app's copy replaced, which
  bytes differ said (`configurationReadVerdict`), and unsaved edits asked about first.
- **The configuration image** (`configImage.ts`, `device.ts`). Save .bin
  (`configurationImageName`), Load .bin in the edit's place with a file of another length refused
  (`configurationImageProblem`), the read-back verdict after a complete write (`readBackVerdict`),
  and the image as hex (`hexRows`).

The app's check (`example/src/capture/check.ts`) gained a step: the recorded sensor's link dropped
while it streams, the same row back and streaming again.

## Toolchains

Node 24.16; the TypeScript binding installed and built with `npm ci` and `npm run build`
(TypeScript 7.0.2); the example's own TypeScript 5.9.3; the WebAssembly core prebuilt from the same
Rust source (`SHIMMER_HOST_CORE_WASM`), not rebuilt here.

## Results

| Suite | Command | Result |
|---|---|---|
| React Native | `npm test` in `bindings/typescript/react-native` | 70 of 70: the 47 before, `reconnect.test.ts`'s 13 and `configImage.test.ts`'s 10. The app's check on the recorded sensor passed whole with its new reconnect step, on the one recorded device kept across its connections |
| The reconnect | among them, `test/reconnect.test.ts` | 13 of 13. The rules: which drop is reconnected; the banner and the log's lines; what is put back, from the library's plan; the setting's file; a link that never opens. On the recorded sensor: a drop while READY back on the first try in the same row, the connect held and the row kept meanwhile; a drop while streaming and recording with two tries refused, back on the third, streaming, both recording files whole; Cancel through Disconnect all, no try after it, and the user's next connect; Cancel during a try, no link left open; a policy of two tries giving up; a try that overran released, the next one connecting, and the abandoned link opening late left out; the setting off and remembered by a new model, a dropped USB link, and the drop after a module update, none reconnected |
| The configuration image | among them, `test/configImage.test.ts` | 10 of 10. Read from device: every byte as held; a byte the device changed found at its offset; unsaved edits asked about, a no (and no answer) reading nothing, a yes reading; over the dock; refused when not connected. Save .bin: the edit's bytes under the image's name. Load .bin: files of other lengths refused; the saved file loaded in the edit's place, nothing written until Write; the read-back verified after Write; a read-back with one byte other than written said, with its offset; the rows' marks; and the same over the dock |
| React Native example | `npm ci`, `npm run conformance`, then `npm run typecheck` in `bindings/typescript/react-native` | 378 traces and 9 Verisense vector files bundled; typecheck clean |

`npm ci` in `bindings/typescript/react-native` itself fails, as that package has no lock file; its
tests need none of its dependencies, and ran without them.

## Not run

- The app's native builds (Android, iOS) and its test mode on a phone or simulator: they cannot be
  built on this machine, so the screen itself was not seen: the setting's switch, the banner and
  its Cancel, the Read from device, Save .bin and Load .bin buttons, the file picker and the hex
  rows are typechecked only.
- Any unit. Not checked on hardware: a real BLE drop and the reconnect over react-native-ble-plx (a
  connect that never settles ended by the try's release; the platform's id still good after the
  drop), the stream and an SD log put back by a real status, Read from device and the read-back
  verdict against a real sensor's rewritten bytes, and the settings file and a saved image in the
  app's real folder.
