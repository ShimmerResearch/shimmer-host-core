# SD logging and the event opt-in while streaming (#111) on a Shimmer3R, over Bluetooth Classic

- **When:** 2026-11-13
- **Commit:** `098905b`, the #111 branch (merged to main as `f42e2e6`), release build
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.14.5 with pyserial; the library 0.1.0 (ABI 22)
- **Unit:** s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, its configuration as found
  (51.2 Hz, packet size 23), an SD card in. Off USB throughout, not logging at the start.
- **Link:** Bluetooth Classic (the paired device's serial port), one link, the bench otherwise idle.
- **How:** a scratch script over the Python binding's `Session`, with a serial link as
  `examples/capture/links.py` makes one. Nothing was written to the configuration. Each logging
  trial left a session of about 10 s on the card.

## Logging started and stopped while streaming: 5 trials

Each trial: stream 3 s, `start_logging()` while streaming, stream 5 s, stop the stream and read the
status; stream 3 s, `stop_logging()` while streaming, stream 3 s, stop the stream and read the
status. Each stream's samples were checked for gaps by their calibrated timestamps.

| | Trial 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Start acknowledged, ms from the call | 48 | 32 | 50 | 29 | 57 |
| State after the start | STREAMING | STREAMING | STREAMING | STREAMING | STREAMING |
| Samples, the stream it started in (missing) | 404 (0) | 403 (0) | 402 (0) | 405 (0) | 407 (0) |
| Status after that stream: logging | yes | yes | yes | yes | yes |
| Stop acknowledged, ms from the call | 217 | 84 | 66 | 43 | 114 |
| Samples, the stream it stopped in (missing) | 319 (0) | 313 (0) | 311 (0) | 313 (0) | 313 (0) |
| Status after that stream: logging | no | no | no | no | no |

Every start and stop was acknowledged, between 29 and 217 ms after the call, well inside the 2 s
the library waits. No sample was lost: the largest step between timestamps was one sample period
(19.53 ms) in every stream, the start's and the stop's included.

## The event stream opted in to and out of while streaming: 5 trials

The probe at READY first: acknowledged, the firmware has the event channel. Each trial: stream 2 s,
`set_event_stream(True)` while streaming, 3 s, `set_event_stream(False)`, 1 s, stop.

| | Trial 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|
| Opt-in acknowledged, ms from the call | 30 | 47 | 33 | 44 | 96 |
| Records (the inputs' state, sent at the opt-in) | 1 | 1 | 1 | 1 | 1 |
| Opt-out acknowledged | yes | yes | yes | yes | yes |
| Samples (missing) | 306 (0) | 305 (0) | 305 (0) | 306 (0) | 307 (0) |

No error, discard or link loss in any trial.

## Not run, and why

| What | Why |
|---|---|
| BLE | this sitting was Bluetooth Classic only |
| Other checksum modes on the link | the unit's mode as found; the other modes are covered without hardware |
| Higher sampling rates, more sensors | the unit's configuration as found, 51.2 Hz |
| A slow or nearly full SD card | the card in the unit; its opening time did not show in the ACK, which came before 60 ms each time |
| Shimmer3 | no Shimmer3 with the event channel or this firmware family on the bench in this sitting |
