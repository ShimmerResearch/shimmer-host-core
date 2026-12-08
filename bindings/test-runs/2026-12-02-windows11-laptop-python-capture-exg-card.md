# Shimmer Capture (Python): the ExG card

- **When:** 2026-12-02
- **Commit:** the `DEV-1542_python_capture_exg` branch on `main` at `a5fc8bd`, with the change below
- **Where:** a Windows 11 laptop
- **Toolchains:** Python 3.10.5, PySide6 6.12.1, pyqtgraph 0.14.0, pytest 9.2.0; the native library
  built from the same source as `main` (`cargo build --release`), not rebuilt for this run
- **Units:** none; the recorded sensor only, its edit read as an ECG/EMG/Resp board (SR47-8-1) by
  the window's test hook `use_exg_board_for_test()`

## What changed

The Python app's configuration editor reached the TypeScript app's (`bindings/CAPTURE.md`, "The ExG
card"):

- On a board with ExG, the ExG card in place of the ExG sensors' tick boxes: Off and each mode as a
  radio button (three unipolar inputs and custom only while held), "The chips hold: ...", the gain
  and resolution up front, and under Advanced the rest of the library's ExG settings and the two
  chips' register banks (configuration bytes 10-19 and 20-29) as editable hex. A bank edited makes a
  new `Configuration` of the edited bytes, read as the device is; anything but 10 bytes of hex is
  refused, saying so, and changes nothing. The settings list leaves the `exg_*` settings to the card.
- The sensors the board does not carry, greyed, with `sensor_unavailable`'s reason; the event
  channel's, audio's and the TCXO's settings, where `setting_gate` says why they are held; and each
  enabled sensor's rate against the sampling rate (`rate_rows`).
- The library's calibration warning (`calibration_warnings`, a Shimmer3's low-noise accelerometer
  still on the pre-2025 default): in the log once a connection, and on that sensor's calibration in
  the Calibration tab.

## Results

| What | Result |
|---|---|
| `python -m pytest -q` in `bindings/python` | 628 passed (625 before, and the three new tests) |
| `python -m pytest -q tests/test_capture.py` | 63 passed. The new ones: the SR47 edit's card offers Off, ECG, EMG, Test signal and Respiration; the test signal puts 0x15 at bytes 3 and 4 of each bank at gain "1"; chip 1's bank edited to 0x05/0x05 makes gain "6" and keeps the event channel's and audio's settings; four kinds of bad hex refused, the edit unchanged; the recorded sensor's own board (SR48) has no card, holds its ExG sensors with the boards that carry them named, holds the TCXO only, and its gyroscope and magnetometer rows keep up with 51.2 Hz; the window, off-screen (`QT_QPA_PLATFORM=offscreen`) and connected to the recorded sensor, shows the card, picks ECG, EMG, the test signal and Off one at a time, keeps the gain and resolution on the card and no `exg_*` setting in the Settings list, folds Advanced, takes a bank edit and refuses bad hex, and Revert takes the recording's own board again, nothing written |
| `python examples/capture --self-test`, off-screen | passed: the window drew; the check against the recorded sensor, over Bluetooth and over USB; the window's controls drove the recorded sensor |

**Not run:** a real ExG board, streaming in an ExG mode, and Write of an ExG configuration to a unit;
a Shimmer3 whose low-noise accelerometer is on the pre-2025 default (the recorded Shimmer3R gives no
warning, so the warning's display is tested on its selection only); Linux and macOS.

## Findings

- Off after the test signal changes chip 1's second register (configuration byte 11, 0xab to 0x80),
  as the library turns the test signal's sensor off. `bindings/CAPTURE.md` says Off "keeps the
  registers"; the test does not assert that, and the spec's wording may want a look.
