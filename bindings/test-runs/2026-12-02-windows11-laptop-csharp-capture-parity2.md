# Shimmer Capture (C#): automatic reconnect, Read from device, the configuration image

**When:** 2026-12-02. **Commit:** the `DEV-1542_csharp_capture_parity2` branch at `1925ee67`, on
`main` at `0586887f`. **Machine:** a Windows 11 laptop, shared with other builds while this ran.
**Hardware:** none; the recorded sensor.

## What changed

The C# Capture app gained three things `bindings/CAPTURE.md` describes:

- **Reconnecting automatically.** When a link drops unasked, the app connects again to the device
  or port it kept, timed by the binding's `Reconnector` (C ABI 33), with a banner and Cancel on the
  chosen device, Disconnect reading Cancel, the setting (on by default, remembered in a file), and
  the stream and the recording put back from `Reconnector.PlanStreamResume`. A disconnect asked
  for, a connect that never finished and the link the module update drops are not reconnected. The
  recorded sensor reconnects too: `CaptureModel.DropRecorded` and `RefuseRecorded` are a test's.
  The run over timers is `AutoReconnect`, and the rules and words `Reconnecting`, in
  `ShimmerCapture.Core/Reconnect.cs`.
- **Read from device,** in Configure...: the configuration read again from the sensor in place of
  the app's copy, saying which bytes differ, asking first where the edit has changes not written.
- **The configuration image:** Save .bin, Load .bin (a file of another length refused; loaded in
  place of the edit, written only by Write), and after a write the read-back compared with what
  was written apart from the bytes the firmware rewrites. No hex view.

The binding (`bindings/csharp/src`) was not changed.

## Toolchains

.NET SDK 10.0.301 (the projects target net8.0, rolled forward); Avalonia with Avalonia.Headless for
the UI tests. The native library prebuilt from `main`'s source (not rebuilt for this run), found
through `SHIMMER_HOST_CORE_LIBRARY`.

## Results

| Suite | Command, in `bindings/csharp` | Result |
|---|---|---|
| Shimmer Capture | `dotnet test examples\Capture\ShimmerCapture.Tests --configuration Release` | 54 of 54, 21 of them new (33 of 33 before the change, on the same machine) |
| Shimmer Capture's window | `dotnet test examples\Capture\ShimmerCapture.UiTests --configuration Release` | 7 of 7, 2 new |
| The app | `dotnet build examples\Capture\ShimmerCapture\ShimmerCapture.csproj --configuration Release` | built, 0 warnings |

The new unit tests, all with no hardware:

- **The reconnect's rules and words (4):** which links are reconnected, and that the setting off
  or a module update's drop is not; the setting on by default and remembered across models; the
  banner's and the log's lines; the library's plan for each case of what was running and what the
  status says, with the app's line for each.
- **The run on a clock the test moves (4):** tries at 1 s, then 2, 4, 8, 15 and 15 s after each
  failure; a try released at 30 s, taken as failed 5 s later, and the link it makes after that
  closed; Cancel, and the link a cancelled try makes after that closed; giving up at the policy's
  limit of tries.
- **The app against the recorded sensor (6),** its waits shortened to 50 to 300 ms: a drop while
  streaming and recording, the first CSV whole, the stream back after 1 try and the recording in a
  new file, then a second drop reconnected in its turn; a device only connected coming back READY
  with nothing started; two refused tries and the third connecting, with the banner's lines seen;
  Connect held and Disconnect as Cancel, no try after it; nothing reconnected with the setting
  off, after a disconnect asked for, or after a connect that never finished; the link the module
  update drops not reconnected.
- **Read from device and the configuration image (7):** the verdicts' words and offsets, the
  question asked, the image's name, the file refused, the read-back compared apart from the
  rewritten bytes and bits; then on the recorded sensor, a re-read replacing the copy, a read with
  byte 10 changed by the sensor's `FailNext` named as "at 10", a write verified by its read-back,
  an image saved, files of three wrong lengths refused, the image loaded with nothing written, and
  written only by Write.

The new UI tests: the banner with Cancel after a drop with two tries refused, the connect button
reading Cancel, the sensor back, then the banner's Cancel ending a second reconnect and the
setting's box; and the configuration window's Read from device (no question with no edit; the
question with one, Cancel keeping the edit and Read replacing it), an image saved, a short file
refused, the image loaded and then written, with "Verified:" shown.

Seen, not asserted: against the recorded sensor the first Read from device after a connection
reported 2 bytes differing from the handshake's copy (232 and 233, `FF FF` held and `25 01` read),
with nothing written in between; a second read matched the first. The tests allow for it. Recorded
here for the recorded sensor, not changed by this run.

## Not run

- The C# binding's own tests (`tests\ShimmerResearch.HostCore.Tests`): the binding was not changed.
- Any real unit. Not checked on hardware: a reconnect over BLE or Bluetooth Classic; whether closing
  a BLE link on Windows ends a connect still pending when a try overruns; the SD log restarted with
  the stream (the recorded sensor's status never says it logs); a read from a unit and a write's
  read-back on one.
- macOS and Linux.
- The `--check` run from the command line (`ShimmerCapture --check recorded`), beyond the unit test
  that runs the same check.
