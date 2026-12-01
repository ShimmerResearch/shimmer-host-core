# sd.abort on a second Shimmer3R, with the review's fix: the fixed core and main's, over Classic

- **When:** 2026-11-30
- **Commits:**
  - **The fix:** `ce8794f`, the download telling its ACK from a 0xFF that is not one
    ([run](2026-11-28-windows11-laptop-sd-abort-ack.md)), on the change in `0036e68`
  - **Main's core:** `cc3a17c`, for comparison
  - **The HIL item:** `hil/test_sd_abort.py` with the file rule this branch now has: a file of 64 KiB
    to 1 MiB whose path the device takes (96 characters at most), not one of the microphone's files;
    in a file of one window or less, "short of a window's end" is short of the end of what it sends
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC), each core built in its own new target directory; Python 3.10.11
  with bleak, pyserial and tomli
- **Unit:** Shimmer3R-2F31, GSR+ (SR48-8-1), LogAndStream v1.01.029, undocked on its battery, neither
  logging nor sensing. The link checksum was one byte, as the handshake leaves it.
- **Link:** Bluetooth Classic, through the serial port Windows makes for the paired unit. BLE could not
  be used on this laptop: Windows held a stale pairing, and every attempt failed to enable
  notifications (`Unreachable`) before the library was involved.

## The file

The card's largest data file under `data/` was 86,856 bytes, less than one 128 KiB window. Its larger
files were the microphone's, whose paths (106 to 108 characters) the device does not take. Before the
file rule changed, the item picked one of those and its download was refused unsent ("the path is 108
characters; the device takes 1 to 96"). So each download here is one window, and the three aims are
byte 40,960, and 2 KiB and 8 KiB short of the file's end.

## Results

| Core | Runs | Aborts | The closing frame first | An ACK first | Result |
|---|---|---|---|---|---|
| Fixed, `ce8794f` | 3 | 16 | 10 | 6 | **passed, 3 of 3**: every status read after an abort got its own reply; every second abort sent nothing |
| Main, `cc3a17c` | 3 | 2 each before it stopped | 1 each | 1 each | **failed, 3 of 3**: at the first abort whose closing frame came first, the status read after it failed with `expected response 0x8A to GET_STATUS, got 0xF4` |

In two of the fixed core's runs, and in each of main's, one download was complete before its abort
could be sent; the item notes it and goes on. The fixed core's result came 47 to 641 ms after the
abort: 47 to 235 ms when the closing frame came first, 250 to 641 ms when the ACK did.

**Not run:**

| What | Why |
|---|---|
| BLE | the stale pairing above; the core and its ACK rule are the same on every link |
| A file of more than one window | none on this card; Shimmer3R-10E0's run covered it ([run](2026-11-29-windows11-laptop-hil-sd-abort-10e0.md)) |
