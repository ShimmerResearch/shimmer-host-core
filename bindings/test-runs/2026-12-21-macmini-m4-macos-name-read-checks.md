# macOS's GAP name read: a long connection, and a reconnect after a crash mid-stream, on a Shimmer3R from a Mac (DEV-1622)

- **When:** 2026-12-21
- **Commit:** `12e528ae` (main), driven by a local script over the Python example Capture's session, with the Mac's first-command wait on as shipped; nothing committed changed
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.13.14 and bleak 3.1.0, run from Terminal.app
- **Units:** Shimmer3R-B26C: Shimmer3R PROTO3 Deluxe (SR38-4-0), LogAndStream v1.01.032 **with the 128-byte CYSPP packetization of shimmer3r-firmware#358, a test build**, IF820 v1.4.16.16, 256 Hz, MAC D726AE4CB26C, undocked and off USB

The question was where the Mac's wait could fall short: does macOS read the name more than once in a
long connection, and does a unit still busy from a crashed app take the read during its handshake?
macOS's reads were timed from bluetoothd's log ("Reading GAP name characteristic value"), and each
was matched to B26C's connection by its link-up and link-down lines.

| What | Result |
|---|---|
| **One connection of 6 min 44 s:** idle 60 s, stream 180 s, idle 30 s, logging started for 40 s and stopped, idle 60 s, a status every 10 s | **one name read**, 4.7 s after link-up, and none after it; **43 of 43 statuses answered** |
| **A crash mid-stream, then a reconnect, 3 rounds:** stream 10 s, exit the process with no stop and no disconnect; reconnect at once; idle 3 s; stream 30 s with a status every 5 s; stop | macOS dropped the link as the process exited and the new link was up 0.5 s later. **The unit had stopped streaming**: the reconnect got the same 1183 bytes as a clean connect, and no samples. The read came 4.7 s after link-up, during the handshake, with the unit idle. **24 of 24 statuses answered, and 3 of 3 after the stop** |

```
python chk.py long     # one long connection
python chk.py crash    # stream, then os._exit(0) mid-stream
python chk.py after    # reconnect at once, then stream with statuses
```

**Not run:** a link lost by range or power rather than by the app exiting; a Shimmer3; released
Shimmer3R firmware (the reconnect behaviour is the firmware's own disconnect handling, not the
packetization change, but it was seen only on this build); several units connected at once.

## Findings

- **No second read** in a connection 16 times longer than any measured before (25 s). Two other
  reads in the window belonged to two other peripherals, each following its own link-up by 2 to 4 s.
- **A Shimmer3R stops streaming when its BLE link drops**, so an app that crashes mid-stream and
  reconnects meets an idle unit, and macOS's read during the handshake is answered.
- **No matrix cell** claims this run: it checks a platform behaviour, not a binding.
