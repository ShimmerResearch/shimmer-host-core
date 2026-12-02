# Shimmer Capture (C#): the ExG card

**When:** 2026-12-02. **Commit:** the `DEV-1542_csharp_capture_exg` branch on `main` at `a5fc8bd`.
**Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor, its configuration taken as
an ECG/EMG/Resp (SR47-8-1) board's in the tests (the configuration window's `UseExgBoardForTest`,
and `new Configuration(bytes, identity)` with the board changed in the unit tests).

## What changed

The C# Capture app's configuration window gained the ExG card (`bindings/CAPTURE.md`, "The ExG
card"), in place of the ExG sensors' checkboxes on an ExG board: Off and each mode as radio buttons,
three unipolar inputs and custom only while held; what the chips hold; the gain and resolution up
front; under Advanced, the rest of the library's ExG settings and the two chips' register banks as
editable hex (a bank edit takes the edit again from its own bytes; anything but 10 bytes of hex is
refused, saying so, and changes nothing). The settings list leaves the ExG settings to the card. Also:
the sensors the board lacks greyed with the library's reason (`SensorUnavailable`), the settings it
holds back with why (`SettingGate`), each enabled sensor's rate against the sampling rate
(`RateRows`), and the library's calibration warning (`CalibrationWarnings`) on the calibration window
and in the log once per connection. The card's logic is in `ShimmerCapture.Core/Exg.cs`.

## Toolchains

.NET SDK 10.0.301 (the projects target net8.0, rolled forward); Avalonia 12.2.0 with
Avalonia.Headless for the UI tests. The native library prebuilt from `main`'s source (not rebuilt
for this run), found through `SHIMMER_HOST_CORE_LIBRARY`.

## Results

| Suite | Command, in `bindings/csharp` | Result |
|---|---|---|
| C# binding | `dotnet test tests\ShimmerResearch.HostCore.Tests --configuration Release` | 493 of 493 |
| Shimmer Capture | `dotnet test examples\Capture\ShimmerCapture.Tests --configuration Release` | 33 of 33, 4 of them new: on the GSR+ board no card, its ExG sensors held with a reason and the TCXO held; on an SR47 board the modes Off, ECG, EMG, Test signal and Respiration, the gain and resolution up front and the rate, reference electrode and respiration settings under Advanced, the chips holding EMG after ECG then EMG, the test signal's banks with 0x15 at bytes 3 and 4 of each and gain 1, chip 1's bank edited to 0x05 there making gain 6, five bad hex texts refused with nothing changed; the hex parsing and formatting; the rate rows' and the warning's words |
| Shimmer Capture's window | `dotnet test examples\Capture\ShimmerCapture.UiTests --configuration Release` | 5 of 5, 1 new: the card rendered headless on the edit taken as an SR47 board's, the same checks driven through its radio buttons and bank boxes, Advanced kept open across a rebuild, nothing written |
| The app | `dotnet build examples\Capture\ShimmerCapture\ShimmerCapture.csproj` | built, 0 warnings |

Seen in the unit test, not asserted: after the bank edit, Off (`SetExgMode(-1)`) changed chip 1's
bank from `00 ab 10 05 05 00 00 00 02 01` to `00 80 10 00 00 00 00 00 02 01`, where "The ExG card"
says Off keeps the registers. Recorded here for the library, not changed by this run.

## Not run

- A real ExG board, streaming in any ExG mode, and Write of an ExG configuration to a unit.
- macOS and Linux.
- The ExG card in the other apps (Java, Python, Swift), which have none yet.
