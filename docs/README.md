# shimmer-host-core documentation

What the library does, device family by device family, and how it is built, tested and released.
These pages describe the library. The devices' byte layouts and the firmware's own behaviour are
specified in the firmware repositories' documents, which these pages link to rather than repeat
([below](#the-firmwares-documents)).

## Start here

| Page | What it covers |
|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | How the library is put together: the protocol objects, how a host drives them, the C ABI, and where each part lives. **Read this first.** |
| [FIRMWARE_SUPPORT.md](FIRMWARE_SUPPORT.md) | Which firmware the library takes, and what each release changes for a host |

## Shimmer3 and Shimmer3R

| Page | What it covers |
|---|---|
| [SHIMMER3_BLUETOOTH_SESSION.md](SHIMMER3_BLUETOOTH_SESSION.md) | One Bluetooth link's session: checksums, the battery and status, keeping the link awake, sample times, SD logging, the data-rate and factory tests, reconnecting, the Bluetooth module's update, and what was seen on real units |
| [SHIMMER3_CONFIGURATION.md](SHIMMER3_CONFIGURATION.md) | The configuration memory, the calibration dump and the expansion board's EEPROM: editing and writing a configuration, memory by address, the device's names and the SR number |
| [SHIMMER3_DEVICE_MODEL.md](SHIMMER3_DEVICE_MODEL.md) | The channels decoded and how they are checked against the Java driver, the device's calibrations and their warnings |
| [SHIMMER3_SD_CARD.md](SHIMMER3_SD_CARD.md) | SD data files, a session's files read as one, and a Shimmer3R's card over Bluetooth |
| [SHIMMER3_EVENTS_AND_AUDIO.md](SHIMMER3_EVENTS_AND_AUDIO.md) | The event channel (button and TTL records), a Shimmer3R's audio recording, and its sound level |
| [SHIMMER3_DOCKS.md](SHIMMER3_DOCKS.md) | The dock protocol over USB-C and a dock's UART, and the Base6 and Base15 |
| [LSL.md](LSL.md) | A device's samples as a Lab Streaming Layer stream: the stream's description, the clock that stamps it, the clock offset, and the optional outlet |

## Verisense and NeuroLynQ

| Page | What it covers |
|---|---|
| [VERISENSE.md](VERISENSE.md) | A Verisense's messages, configuration, data and files, its session, the calibration blob and the firmware update |
| [NEUROLYNQ.md](NEUROLYNQ.md) | The Span and the nodes it polls, a node over its own link and its storage, the Backup tree a download fills, a trial's plan, and the port probe |

## Hosting the library

| Page | What it covers |
|---|---|
| [bindings/HOST.md](../bindings/HOST.md) | The link and the session every binding offers: what a transport and a host must do, and where each binding stands |
| [bindings/CAPTURE.md](../bindings/CAPTURE.md) | Shimmer Capture, the example app every binding ships, the same in each |
| Each binding's README | [Android](../bindings/android/README.md), [C#](../bindings/csharp/README.md), [Dart](../bindings/dart/README.md), [Python](../bindings/python/README.md), [Swift](../bindings/swift/README.md), [TypeScript](../bindings/typescript/README.md) and [React Native](../bindings/typescript/REACT_NATIVE.md) |
| [include/shimmer_host_core.h](../include/shimmer_host_core.h) | The C ABI itself, with each call's rules |

## Building, testing and releasing

| Page | What it covers |
|---|---|
| [BUILDING.md](BUILDING.md) | Building the core and each binding, running their tests, and where a binding finds the library |
| [TESTING.md](TESTING.md) | How the library is held to the Java driver and the firmware, the conformance traces, CI, and the hardware tests |
| [conformance/README.md](../conformance/README.md) | The trace format, and the test that replays the traces in each binding |
| [tests/data/README.md](../tests/data/README.md) | Where every reference file came from, against which driver commit |
| [hil/README.md](../hil/README.md), [hil/SPEC.md](../hil/SPEC.md) | The hardware-in-the-loop runners, and the contract every runner meets |
| [bindings/TESTED.md](../bindings/TESTED.md) | What has run where: each binding by platform, link and unit, with a file per run |
| [RELEASING.md](RELEASING.md) | How a binding is released, one at a time, behind its hardware test |
| [ROADMAP.md](ROADMAP.md) | What is next |

## The firmware's documents

Each part of the library follows a firmware document. log-and-stream-common's documents are public;
verisense-firmware's are in a private repository.

| Here | The firmware's document |
|---|---|
| The Bluetooth session: commands, framing, ACKs, checksums | [SHIMMER3_BT_COMMUNICATION_PROTOCOL](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md) |
| Packets and channels | [SHIMMER3_STREAMING_DATA_FORMAT](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_STREAMING_DATA_FORMAT.md) |
| Calibration | [SHIMMER3_CALIBRATION](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CALIBRATION.md) |
| The configuration memory | [SHIMMER3_CONFIGURATION_INFOMEM](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md) |
| The device's names and the SR number | [SHIMMER3_EEPROM_MEMORY_MAP](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EEPROM_MEMORY_MAP.md) |
| The device's clock, and each sample's time on it | [SHIMMER3_TIMEKEEPING](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_TIMEKEEPING.md) |
| SD data files | [SHIMMER3_SD_CARD_FORMAT](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_SD_CARD_FORMAT.md) |
| The SD card over Bluetooth | [SHIMMER3R_SD_FILE_TRANSFER](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_SD_FILE_TRANSFER.md) |
| The event channel | [SHIMMER3_EVENT_CHANNEL](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EVENT_CHANNEL.md) |
| Audio and the sound level | [SHIMMER3R_AUDIO](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_AUDIO.md) |
| The factory test's report | [SHIMMER3R_FACTORY_TEST_REPORT](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_FACTORY_TEST_REPORT.md) |
| USB and the docks | [SHIMMER3_DOCK_PROTOCOL](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_DOCK_PROTOCOL.md) |
| Firmware releases | [SHIMMER3_RELEASE_AND_VERSIONING](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_RELEASE_AND_VERSIONING.md) |
| A Verisense's messages and session | [VERISENSE_COMMUNICATION_PROTOCOL](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_COMMUNICATION_PROTOCOL.md) |
| A Verisense's configuration | [VERISENSE_OPERATIONAL_CONFIGURATION](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_OPERATIONAL_CONFIGURATION.md), [VERISENSE_PRODUCTION_CONFIGURATION](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_PRODUCTION_CONFIGURATION.md) |
| A Verisense's data and files | [VERISENSE_SENSOR_DATA_STORAGE_FORMAT](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md) |
| A Verisense's calibration blob | [VERISENSE_CALIBRATION](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_CALIBRATION.md) |
| A Verisense's algorithm hub and PPG | [VERISENSE_SENSOR_HUB_ALGORITHMS](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_SENSOR_HUB_ALGORITHMS.md) |
| A Verisense's factory test report | [VERISENSE_FACTORY_TEST_REPORT](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_FACTORY_TEST_REPORT.md) |
| A Verisense's firmware update | [VERISENSE_DFU_AND_PROGRAMMING](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_DFU_AND_PROGRAMMING.md) |
| NeuroLynQ | [VERISENSE_NEUROLYNQ_ARCHITECTURE](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_NEUROLYNQ_ARCHITECTURE.md) and the NeuroLynQ documents beside it |

Each set has its own index, with a list of the firmware-side traps:
[log-and-stream-common](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/README.md) and [verisense-firmware](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/README.md).

## Things that catch people out

What a host sees, and where the page that explains it is.

| Symptom | Look at |
|---|---|
| A damaged packet decodes as a good sample | The link's checksums are off, so nothing from the device is checked: [the checksum mode the handshake turns on](SHIMMER3_BLUETOOTH_SESSION.md#the-mode-the-handshake-turns-on) |
| A device reached again over Web Bluetooth, or on iOS, answers in the last link's checksum mode | The firmware turns checksums off only at boot and on a disconnect it sees: [the checksum mode the handshake turns on](SHIMMER3_BLUETOOTH_SESSION.md#the-mode-the-handshake-turns-on) |
| A Bluetooth Classic command times out after the link has been quiet | A Classic link quiet for 10-20 s answers its next command only after about 1.8 s: [keeping the link awake](SHIMMER3_BLUETOOTH_SESSION.md#keeping-the-link-awake) |
| A Shimmer3R streaming over BLE from a Mac ignores its stop, and macOS drops the link 30 s later | macOS reads the Device Name mid-stream and the unit never answers: [a Shimmer3R's first command on a Mac](SHIMMER3_BLUETOOTH_SESSION.md#a-shimmer3rs-first-command-on-a-mac) |
| An Android phone loses a few per cent of a Shimmer3's Classic stream, in gaps about 6 s apart | Android puts the link into sniff mode, and an RN4678 holds its data: [keeping a stream awake on Android](SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android) |
| A log start is acknowledged and nothing is logged | Released firmware acknowledges a start it cannot carry out, so the status says whether it logs: [logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card) |
| Calibrated pressure and temperature are NaN | The firmware would not give the pressure sensor's coefficients: [the device model](SHIMMER3_DEVICE_MODEL.md#pressure-coefficients-the-firmware-will-not-serve) |
| A Shimmer3's low-noise accel reads about 17 % high | The device holds the pre-2025 default calibration record: [calibration warnings](SHIMMER3_DEVICE_MODEL.md#calibration-warnings) |
| A stock Verisense takes a NeuroLynQ host's first `$` as a configuration write | `$` is a Verisense write header, so a port that may be a Verisense is asked READ STATUS first: [the port probe](NEUROLYNQ.md#the-port-probe) |
| A ShimmerGQ keeps its old radio channel after a settings write | A GQ stores the write and applies it only when it next starts: [a node over its own link](NEUROLYNQ.md#a-node-over-its-own-link) |
| A fitted NeuroLynQ slot window is a millisecond or more out | An FTDI bridge's 16 ms latency timer moves the replies; check the fit's residual: [planning a trial](NEUROLYNQ.md#planning-a-trial) |
| The SD card calls are refused on a Shimmer3R that has them | v1.01.009 and v1.01.010 corrupt every block, so they are refused there: [the SD card over Bluetooth](SHIMMER3_SD_CARD.md#the-sd-card-over-bluetooth) |
| A build has a feature its version says it lacks | Builds before a release report the release before them, so the library asks the device: [the event channel](SHIMMER3_EVENTS_AND_AUDIO.md#the-event-channel), [audio recording](SHIMMER3_EVENTS_AND_AUDIO.md#audio-recording) |
| A status read and a status the firmware pushed are taken for each other | The firmware frames the two alike, so a push that crosses a read is taken for its reply: [the bytes the protocol last read](SHIMMER3_CONFIGURATION.md#the-bytes-the-protocol-last-read) |
| The sound level reads NaN for its first quarter-second | `0x8000` means there is no level yet, and calibrates to NaN: [the sound level](SHIMMER3_EVENTS_AND_AUDIO.md#the-sound-level) |
| A value matches the Java driver's even where the driver looks wrong | The driver's quirks are kept so values match to the bit: [what the Java driver does that is kept](SHIMMER3_DEVICE_MODEL.md#java-driver-quirks-kept) |
| A Pulse+ from revision 9 streams no PPG | The released firmware measures the PPG only while the hub's algorithm runs: [the algorithm hub](VERISENSE.md#the-algorithm-hub) |

## Conventions

- **Shimmer3** is the MSP430 generation and **Shimmer3R** the STM32 one. Where a page says a
  behaviour applies to both, it is the same on each.
- **C ABI *n*** is the version of the C ABI in which a call first appeared
  (`SHIMMER_HOST_CORE_ABI_VERSION`).
- **DEV-*nnnn*** is the Jira ticket behind a feature. The PRs that built it carry the same key.
- **Commands in capitals** (SET_CRC, GET_STATUS) are the firmware's names for them.
- **Refused unsent**: the library does not send a command that the device's firmware lacks or would
  get wrong, and the result says why.
- **Not yet run on a device**: checked only against recorded or scripted devices.
  [bindings/TESTED.md](../bindings/TESTED.md) has what has run on units since a page was written.

## Keeping these pages right

- **Change behaviour, change the page in the same PR.** A new feature goes in its device family's
  page, not in the top-level README, which stays a summary.
- **Write for the reader, not for the PR.** Fold a change into its section and re-read the section
  whole: say what the library does, in short sentences, with the evidence (C ABI, ticket, tests)
  in one closing line. [AGENTS.md](../AGENTS.md#how-the-pages-are-written) has the rules, and
  `python tools/check_docs.py` checks the links and flags long sentences.
- **State the rule, and cite the firmware or the Java driver where they agree.** Never cite another
  host API's port as the reference: the library is meant to replace those ports.
- **Link to the firmware's documents for byte layouts** rather than copying them here.
- **This repository is public.** A page names no customer and no person, and names a machine by its
  model and OS, never by its name or a home-folder path.
