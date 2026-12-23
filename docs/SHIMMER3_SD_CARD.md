# Shimmer3 and Shimmer3R: the SD card

The library reads the files a Shimmer3 or Shimmer3R logs to its SD card, from bytes the host passes
in: from a card reader, a dock or USB-C port that gives the PC the card, or a download. It reads one
file, or a session's files as one recording. On a Shimmer3R it also lists, downloads and deletes the
card's files over Bluetooth.

Starting and stopping a log is a Bluetooth command:
[Logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card). The files the
firmware writes beside a data file, the event file and the audio files, are in
[SHIMMER3_EVENTS_AND_AUDIO.md](SHIMMER3_EVENTS_AND_AUDIO.md). The formats are the firmware's:
log-and-stream-common's [SD card format](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_SD_CARD_FORMAT.md) and
[SD file transfer](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_SD_FILE_TRANSFER.md). The code is `src/logandstream/sd_data_file.rs`,
`src/logandstream/sd_session.rs` and `src/logandstream/sd_transfer.rs`.

## SD data files

`SdDataFile` reads a file the firmware logs to its SD card as Consensys imports it (the Java
`ShimmerSDLog`), from the same firmware. The header configures the device. Each record then decodes
to the same channels as a streamed packet, with the SD clocks (real time from the RTC offset) in
place of the Bluetooth-only channels. The gyro's on-the-fly offset calibration runs as it does when
streaming. Each file starts at its first record's own counter time (DEV-1095). The host passes the
bytes in, in any chunks.

Files from every Shimmer3 LogAndStream release are read:

- **before v0.5.4**, with 2-byte timestamps, whose first record keeps the header's time;
- **before v0.6.13**, with no board in the header.

A file logged with SD sync (nodes synchronised while logging) is refused. SD sync is not supported,
and Consensys PRO imports those files.

In Java and Python the class is `SdDataFile`. A file it does not read is thrown as
`SdDataFileException` in Java, and raised as `SdDataFileError` in Python.

*Added in C ABI 3, in every binding. The 30 GSR sessions the Java Advance API logged on LogAndStream
v0.11.0 read as Consensys exported them, every record to the last bit.*

## A session's files, read as one

`SdSession` (`sd_session`) reads a session's files (`000`, `001`, ...) as one recording, as Consensys
imports a session (the Java `UtilDock` and `ParserLoggedDataToDatabase`).

`session_files` chooses the files from the names in the session's directory, in the order of their
numbers. It leaves out a name with a dot. It refuses any other name that is not a number, a number
given twice, or no data file at all. Each file is then read by an `SdDataFile` of its own, with
INITIALISED once.

A file whose header is not the first's (the MAC address, the sampling rate, the enabled sensors, the
trial ID, and so the channels) is refused with an ERROR that names it and says why, and the session
goes on. A file holding only its header adds nothing. A session with no sample in any file ends with
an ERROR.

Each file keeps its own header's clocks, which run on across the files. The gyro's on-the-fly
calibration starts afresh in each, as the Java's CSV export has it. The records counted and dropped
are the session's. In the C ABI and every binding an ERROR is an event rather than thrown, since the
session goes on.

*Added in C ABI 19, in every binding. Tests: `tests/logandstream/sd_session.rs`.*

## The SD card over Bluetooth

A host can list, read and delete a Shimmer3R's card without docking it, as log-and-stream-common's
`docs/SHIMMER3R_SD_FILE_TRANSFER.md` specifies and the firmware implements
(`Comms/shimmer_sd_file_transfer.c`). The Java driver has
none. The code is `src/logandstream/sd_transfer.rs`.

Only a Shimmer3R on LogAndStream v1.01.011 or later has it. The library refuses the calls unsent on
v1.01.009 and v1.01.010, which corrupt every block, on earlier releases, and on a Shimmer3, whose
firmware compiles the commands out and ignores them. The device answers them only while it is idle:
not sensing, not docked and not on USB.

From READY, each ending with one SD_RESULT:

- **`sd_free_space`** (0xC8);
- **`sd_list_directory`** (0xCC), 16 entries at a time, read with `sd_entry_*`;
- **`sd_file_info`** (0xC2);
- **`sd_delete`** (0xCA), inside `data/`, `events/` on firmware with the event channel, and `audio/` on
  firmware that records audio;
- **`sd_download`** (0xC4), from an offset: 0 for a new file, or the size of the file the host
  already holds, to resume it.

### Downloading a file

A download reads the file in windows of 128 KiB, and the state is TRANSFERRING meanwhile. Other
commands wait, as during the data-rate test. The device streams data frames (`8A C5`: a session, a
sequence number, a length, the bytes and a CRC) and a status frame (`8A C6`: the next offset, or
the end). Each carries its own CRC-16, whatever the link's checksum mode.

- **Each frame's own CRC-16 and sequence** are checked. Each verified run of bytes is an SD_DATA,
  with its offset, for the host to write. The download then ends with one result: complete, the
  size, or why not.
- **A bad block, a gap, or a window quiet for 6 s** is asked for again from the last byte held,
  three times in a row at most.
- **Late frames of an earlier window** are passed over by their session.

`sd_abort` (0xC7) stops it, once the window's status frame and the abort's own ACK have both come, in
either order. Failing that, it stops 2 s after the abort, or 2 s after the window's last data frame
if one came since, while the device drains what it had queued. It never waits more than 20 s after
the abort (`ABORT_WAIT_MS`, `ABORT_MAX_MS`; DEV-1714). A download keeps the link until every ACK owed to it has come, so that none is
taken for the next command's reply. The first read waits for a command in flight, as any command
does.

### Card names and host paths

`sd_backup_path` gives the Consensys backup layout, `<import stamp>/<MAC>/<the card's path>`. The
MAC is twelve lower-case hex digits, never the device's name, which can be edited and is not unique.
The layout is the library's, so every app files a card the same way.

A card path that would leave the folder a host chose has no backup path: `..`, an empty name, a `\`
or a `:` in one, and the like (`sd_transfer::local_path_problem`). A download or a delete of it is
not sent.

A listing keeps an entry with a name no host file can have, so that it pages as the card does. The
entry is flagged as one that cannot be opened by its name, as a name the card cut at 64 characters
is. A FAT card holds no such name: only a device that is not what it says sends one.

*Added in C ABI 14 (DEV-1134). Tests: `tests/logandstream/sd_transfer.rs` drives it against a card
scripted after the firmware's builders (`000`/`001` real logged files in one session). It holds the
codec to known answers: the firmware's CRC vectors, the read command, a listing, its dates and the
layout. 26 traces carry it to every binding. A download and its abort have run on Shimmer3R-10E0
over BLE and Bluetooth Classic, and on Shimmer3R-2F31, both on v1.01.029, on 2026-11-29 and 30
(`bindings/test-runs/2026-11-29-windows11-laptop-hil-sd-abort-10e0.md`,
`bindings/test-runs/2026-11-30-windows11-laptop-hil-sd-abort-2f31.md`). The listing, the file
details and deleting have not run on a device yet.*
