# Shimmer Capture (Python): reconnecting automatically, Read from device, the configuration image

- **When:** 2026-12-02
- **Commit:** the `DEV-1542_python_capture_parity2` branch on `main` at `0586887f`, with the changes below
- **Where:** a Windows 11 laptop, shared with three other sessions building at the same time
- **Toolchains:** Python 3.10.5, PySide6 6.12.1, pyqtgraph 0.14.0, pytest 9.2.0; the native library
  built from the same source as `main` (`cargo build --release`), not rebuilt for this run
- **Units:** none; the recorded sensor only, over Bluetooth's protocol and over the dock's

## What changed

The Python app reached the TypeScript app in three things (`bindings/CAPTURE.md`, "Reconnecting
automatically", and rows 1 and 23 of its parity table):

- **Reconnecting automatically.** A BLE or Classic link that drops without Disconnect is
  reconnected by the app: the tries are the library's `Reconnector`'s, each the app's own connect on
  the device or port the session had; a banner with a line per device and Cancel; Disconnect reads
  Cancel for a device being reconnected; the setting, on by default and remembered; what was
  running put back as `plan_stream_resume` says, a recording going on in a new file. USB is not
  reconnected. The recorded sensor reconnects as one device across its links, with a hook that
  refuses its next tries. The rules and the run are `examples/capture/autoreconnect.py`, with no
  window in them.
- **Read from device.** The configuration read again (`read_configuration`, Bluetooth and USB), in
  place of the app's copy and of the edit, the bytes that differ named; a question first where the
  edit has changes not yet written.
- **The configuration image.** Save .bin, Load .bin (a file of another length refused; loaded in
  place of the edit and written only by Write, which asks), and after a configuration write the
  read-back compared with what was written, apart from `config_rewritten_ranges`.

Also fixed, since the reconnect needs it: a session ended while its link was still opening left the
link that opened afterwards open, with a handshake running on it. The test was written first and
failed on the unchanged code (the link closed once, not twice).

## Results

| What | Result |
|---|---|
| `python -m pytest -q` in `bindings/python` | 667 passed (628 before, and the 39 new tests) |
| `python -m pytest -q tests/test_capture_reconnect.py` | 25 passed. Which links are reconnected and when it applies; the banner's and the log's lines; the library's plan for each case of what was running (9 cases); the run on a clock the test moves: tries at 1 s, then 2, 4, 8, 15 and 15 s later, each allowed 30 s; a try that overruns released at 30 s, the link it makes afterwards closed, and one that never reports taken as over after the 5 s settle; Cancel, during a try and before the first; giving up at a policy's limit of 2 tries; a session ended while its link opens. On the recorded sensor, with waits of 30 ms: the link dropped while it streams and records and two tries refused, the first recording whole (names, units and each row), the third try on the same device, the stream and a new recording back; a device that was only connected back with nothing started, and reconnected a second time; Cancel with every try refused, and no try after it; Disconnect not a drop, and a USB drop not reconnected; a limit of 2 tries giving up. The window, off-screen: the banner with the device's name, Disconnect reading Cancel, the row RECONNECTING, Connect held for that device, the session that came back in the same row streaming and recording to a second file; Cancel by the Disconnect button and by the banner's own; the setting off, a USB link's drop, and the setting remembered across two windows |
| `python -m pytest -q tests/test_capture_configuration.py` | 14 passed. The read's verdict (the same, 1 byte, 10 bytes with 8 named, another length, a failed read) and its question; the recorded sensor read again over Bluetooth (its first read differs from its handshake at bytes 232 and 233) and over USB (at 5, 8 and 61 to 66), then a read that matches; no read asked before the handshake or while streaming; the window's Read from device over both, asking about an edit and keeping it on a no; the image's name; a file of another length; the read-back held to what was written apart from the firmware's bytes and bit; a write verified on the recorded sensor, and no verdict for a sampling-rate write; over USB the verdict naming the bytes the dock's own result counts; the window saving an image with an edit in it, refusing a 128-byte file, loading the saved image without writing, asking on Write, and showing "Verified" after it |
| `python -m pytest -q tests/test_capture.py tests/test_capture_reconnect.py` (after the first change) | 88 passed |
| `python examples/capture --self-test`, off-screen (`QT_QPA_PLATFORM=offscreen`) | passed, exit 0: the window drew; the check against the recorded sensor, over Bluetooth and over USB; the window's controls drove the recorded sensor, with the new steps: the link dropped while it streams and the next try refused, the banner and Disconnect reading Cancel, reconnected on the second try 4.8 s after the drop (the library's default waits) and streaming again; Read from device; Save .bin; Load .bin refused for a 128-byte file, then the saved image loaded; Revert |

**Not run:** any device. A real drop (out of range, power off) over BLE or over Classic; a BLE try
that overruns its 30 s and is released; a stream and an SD log put back on a unit (the recorded
sensor's status never says it logs, so `START_STREAMING_AND_LOGGING` was reached only in the plan's
unit test); Read from device, Save and Load .bin and the read-back on a unit; Linux and macOS.

## Findings

- The recorded sensor on USB answers a configuration write's read-back with what its recording
  (`dock_capture_view`) read back, whatever was written: after a write of any edit it holds byte 5
  as 0x04, byte 8 as 0x0E and bytes 61 to 66 as 0x16 0x44, and the dock protocol's own result says
  "the device stored 8 (or 10) byte(s) other than written". Over Bluetooth's protocol it reads back
  as written. So a read-back that verifies cannot be shown on the recorded sensor over USB.
- The recorded sensor's first read of its configuration after the handshake, with nothing written,
  differs from the handshake's (bytes 232 and 233 over Bluetooth's protocol; 5, 8 and 61 to 66 over
  USB): it answers the second read from the next recording of one.
- A recording is named to the second, so one that starts in the same second as the one before it
  would take its name and replace it. A reconnect cannot do that with the library's default waits
  (the first try is 1 s after the drop); the tests, with waits of 30 ms, wait out the second first.
