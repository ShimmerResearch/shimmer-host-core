# Shimmer Capture, the same in every binding

Every binding ships an app on its own library, Shimmer Capture, and every one of them does the same
things, shows the same figures under the same names and writes the same files. Then a result from
one compares with a result from another: a stream that loses samples in one app and not in another
is the link or the platform, not the app. This is what they all do. Where an app does not do
something yet, its README says so. Which has run where, on which units and at which commit, is in
`TESTED.md`.

| Binding | The app | Where it runs |
|---|---|---|
| TypeScript | `typescript/examples/capture` (Shimmer Capture, Rust) | Chrome and Edge: Web Bluetooth, Web Serial |
| Python | `python/examples/capture` (Shimmer Capture) | Windows, macOS, Linux: bleak, the OS's serial ports |
| Android | `android/capture` (Shimmer Capture) | Android 7.0 on: BLE over Android's own Bluetooth, one device at a time. No Bluetooth Classic or USB yet (its README) |
| Swift | `swift/examples/Capture` (Shimmer Capture) | macOS 13 and iOS 16 on: CoreBluetooth; on macOS the serial ports too (Bluetooth Classic; USB is to come) |
| React Native | `typescript/react-native/example` (Shimmer Capture) | Android 7.0 on, iOS, and Macs with Apple silicon as "Designed for iPad": react-native-ble-plx. No Bluetooth Classic, and USB only to the recorded sensor (its README) |
| C# | `csharp/examples/Capture` (Shimmer Capture, Avalonia) | Windows: WinRT BLE and the serial ports; macOS and Linux: the serial ports (USB is to come) |
| Dart | `dart/capture` (Shimmer Capture, Flutter) | macOS, Windows, Linux, iOS, Android: BLE over universal_ble; no Bluetooth Classic or USB yet |
| Java | `java/examples/capture` (Java Shimmer Capture, Swing) | Windows, macOS, Linux: the serial ports, through jSerialComm (Bluetooth Classic, and USB through the dock protocol); one device at a time; no BLE, multi-slot base or module update yet (its README) |

The protocol, the decoding and the calibration are the library's in every app. An app moves bytes
between a link and the library, and shows what the library reports. It has no Shimmer code of its
own.

## Devices and links

- **Several devices at once,** each on its own link with its own protocol. The figures are a row per
  device; the commands act on the device chosen, and Start, Stop and Disconnect also on all.
- **Each device once.** Connect on a device already connected, or connecting, only chooses its row
  and logs that it is: a second link to it would put two protocols on one device, each taking the
  other's replies for its own (BLE stacks allow it). A device whose session ended is connected again
  in its row's place.
- **BLE:** a scan lists the Shimmers in range by the rule every binding applies (`HOST.md`,
  finding a Shimmer over BLE). A Shimmer3R is `Shimmer3R-XXXX-BLE`, or found by its serial service.
  A Shimmer3 advertises its stock BLE name, `S3BLE-XXXX`, and is listed under its device name,
  `Shimmer3-XXXX`, where the platform reports one. The link finds the device's serial service among those it offers, the
  Shimmer3R's IF820 CYSPP or the Shimmer3's RN4678 transparent UART, as every binding's BLE link
  does.
- **Bluetooth Classic,** where the platform has it: the serial port the operating system makes for
  a paired device (a COM port on Windows, `/dev/cu.<name>` on macOS, `/dev/rfcomm<n>` on Linux; a
  Web Serial port in Chrome). iOS has none. **On Android, every Classic link turns on the streaming
  keep-alive** (`HOST.md`, the streaming keep-alive on an Android Classic link; C ABI 39), or a
  Shimmer3 with an RN4678 loses about 5 % of its samples while it streams. None of the Android
  apps (Android, React Native, Flutter) has a Classic link yet; the first one to add one turns it on,
  and is checked on a Shimmer3 RN4678 at 256 Hz with nothing lost.
- **USB,** where the platform has it: a Shimmer3R's USB-C port or a Shimmer3's dock, a serial port
  that speaks the dock protocol (`HOST.md`, the USB link; a docked device, below): in Chrome a Web
  Serial port, in the Python and Java apps the operating system's USB serial ports. The Swift app's
  (serial ports on macOS; none on iOS) and the Android app's (it needs a USB serial driver) are to
  come.
- **A multi-slot base,** a Base6 or a Base15 (`HOST.md`, the base's link; below): two of its USB
  serial ports, its command port and the Shimmer's UART, whose selected slot is then a docked
  device. In the TypeScript app; the other apps' are to come.
- **The recorded sensor:** a device that answers from the conformance traces, for trying the app
  with nothing on the desk: the library's (C ABI 25, `HOST.md`, the recorded sensor), which each app
  keeps as one device across its connections. Its answers are those of `events_and_audio_view` (the handshake of
  `shimmer3r_session` with the firmware version set to v1.01.026, the first with the event markers
  and audio recording, and what the event markers and audio view does, below), then
  `if820_shimmer3r_v1_01_022` (the module's update, offered from v1.01.022), then
  `shimmer3r_session`, then
  `status_read_on_demand_while_ready`, `config_sampling_rate_written`, `data_rate_test`,
  `factory_test_leds`, `factory_test_chips_pass`, `factory_test_everything_fail`,
  `clock_read_and_set`, `bt_version_read`, `red_led_toggled`, `logging_started`, `logging_stopped`,
  `sd_log_config_updated`, `calibration_written`, `sd_card_browsed`, `sd_card_companions` and
  `names_view`, the first
  that recorded a write answering it, and a write made more than once answered as that trace
  answered it each time, in turn, the last answer again after that: a real Shimmer3R's side of a session (GSR+, recorded on LogAndStream v1.01.016 and answering as v1.01.026, 51.2 Hz), with
  about 12 s of stream after a start, cut to whole packets so that a Stop after it is acknowledged.
  It answers what was recorded, and keeps what a device keeps: a configuration or a calibration
  written reads back as written, and so do the names; its clock runs from when the handshake set
  it, so its drift is nought; its red LED turns on and off with the toggle, in its status; and the
  link's checksum is what the app asked for. The inquiry and the stream stay as recorded, so a
  sampling-rate write reads back in the configuration but the rate stays 51.2 Hz, and a sensor
  turned on adds no channel. The factory test's chips pass and everything fails, and the LED
  operating states are answered with the LEDs' report; logging starts and stops, but its status
  never says it logs, since the recorded unit is docked. Its module update channel answers as a
  healthy IF820: any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the
  module restarts, which drops the link.
- **Link options, where the platform has them,** shown as the platform names them: a short
  connection interval (Windows), the connection priority and the PHY (Android). Each app shows what
  it can read of its link: always the transport and the MTU, and the connection interval and PHY
  where the platform gives them.

## Reconnecting automatically

When a Bluetooth link (BLE or Classic) drops without the user asking, an app reconnects to the same
sensor by itself, with no chooser, and puts back what was running. It is a setting, **Reconnect
automatically if the link drops**, on by default, and the app remembers it. A cable (USB, a dock)
does not go out of range and is not reconnected; nor is the link a module update drops itself. The
policy is the library's (`reconnector_*`, C ABI 33; `HOST.md`, reconnecting): the first try 1 s after
the drop, then 2, 4, 8 and every 15 s, each allowed 30 s, until the sensor is back or the user
cancels.

- **A banner says so,** "The link dropped. Reconnecting over BLE (try 2)…", with the next wait after
  a failed try, and a **Cancel** button. Disconnect reads Cancel for the whole reconnect, and the
  connect buttons are held. Cancel ends it for good, and the link a cancelled try makes after that
  is closed.
- **A try is the connect the buttons run,** on the device (BLE: the platform's id) or the serial
  port (Classic) the app kept. A try that overruns is released (BLE: the device is disconnected,
  which ends a connect that never settles, DEV-845) and the next one made.
- **What comes back** is the library's plan, `plan_stream_resume`, from the status read once the
  handshake is done: the firmware stops the stream on a lost link and leaves an SD log running, so
  a stream is started again, and the log too only if its status says it ended with the link. A
  stream the sensor says it still runs is not started twice, and a log that was running on its own
  goes on.
- **A recording** that was open is saved when the link drops, whole, and goes on in a new file once
  the stream is back (an app whose file picker needs a click holds the new file and saves it at the
  end). Samples sent while the link was down are lost.
- **It gives up** only when the user cancels, or the policy's limits (none by default) run out: the
  app then says the sensor did not come back and leaves connecting to the user.
- **The recorded sensor** reconnects too, for trying all of it with nothing on the desk: a test
  drops its link and has the next tries refused.

## What each device shows

| Figure | What it is |
|---|---|
| Device | The advertised or paired name |
| Link | `BLE, MTU <n>` (with the interval and PHY where known), `Classic, <port>`, `USB, <port>`, or `Recorded` |
| State | The library's state: DISCONNECTED, CONNECTING, READY, STARTING, STREAMING, STOPPING, FAILED, TESTING, CONFIGURING, FACTORY_TESTING |
| Rate Hz | The sampling rate the device is configured for |
| Rx /s | Samples received in the last second |
| Samples | Samples received since the stream started |
| Missing | Samples missing, by gaps in the device's own timestamps: a step of more than one sampling period between consecutive `Timestamp` (calibrated, ms) values counts the samples that should have filled it, `round(step / period) - 1` |
| Reception | `received / (received + missing)`, in percent |
| PRR | `Packet_Reception_Rate_Trial` as the library reports it |
| Delay ms | Now and worst: each sample's arrival (`System_Timestamp`) minus its device time (`Timestamp`), less the least such difference so far. It grows when the link falls behind |
| Last sample | How long ago the last sample arrived; marked stalled after 1 s while streaming |
| Battery | `Batt_Percentage`, or the last BATTERY event's percent; `-` where neither is known |
| Link lost | Times the link was lost |
| Errors | ERROR events, with the last one's text |
| Data rate | The last data-rate test: KiB/s, packets missing and bytes dropped |
| Hardware / firmware | The INITIALISED summary, e.g. `Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 51.2 Hz, packet size 23` |

The chosen device also shows:

- its battery (volts, percent, the charger's state) and its status (each of the nine flags), from
  the last BATTERY and STATUS events; the red LED is the status's flag;
- where its firmware records audio, the status's two audio flags, Recording audio and Audio fault,
  which the device pushes whenever either changes; and whether its firmware has the event markers
  and audio recording at all (yes, no, or not asked yet), from the probes (`Event markers and audio
  recording`, below);
- its MAC address (`mac_address`, from its configuration), and its Bluetooth module's version once
  read;
- its clock once read, in this host's local time, and the difference from this host's clock (the
  device's less this host's at the middle of the round trip, with the round trip);
- its last factory test: the suite and how it ended (PASS, FAIL with its mask, no verdict for the
  LED suites, refused, not answered, not finished, the link lost), with the report;
- the clock drift while it is measured: in ppm and seconds a day, with the samples and the time
  they span.

## Commands

| Command | What it does | When |
|---|---|---|
| Connect | Opens the link and runs the handshake; a device already connected is only chosen | A device found |
| Read battery, Read status | `read_battery`, `read_status` | READY or STREAMING |
| Start, Stop | `start_streaming`, `stop_streaming` | READY; STREAMING |
| Record to CSV | Starts and stops a recording of the stream, as shimmer-capture-web records (below) | While streaming |
| Sampling rate | `set_sampling_rate` with 51.2, 102.4, 128, 204.8, 256, 512 or 1024 Hz; the result's rate and message shown | READY |
| Data-rate test (throughput) | `start_data_rate_test` for 5, 10 or 30 s: the link's throughput, shimmer-capture-web's Throughput; progress as it runs; the result's KiB/s, packets missing, bytes dropped and message, and the steady rate counted from 1 s in | READY |
| Factory self-test | `start_factory_test` with one of its suites: everything, the LEDs only, the chips only, or the LED operating states; the device's status is read first, and a device that is sensing (logging, say) is not sent the test, which ends refused, saying why. It holds the device until its report ends (about 35, 18, 15 and 75 s) and cannot be stopped, so every other command waits; it is said so while it runs. The result as the chosen device shows it, and the report with PASS, FAIL and WARNING picked out, to copy or save | READY |
| Read clock, Set clock | `read_real_time_clock`, shown as above. `set_real_time_clock` sets the device's clock from this host's (the device keeps UTC), then reads it back | READY |
| Toggle red LED | `toggle_led`, then `read_status`, whose red LED flag says whether it is on: the firmware's override, which holds the lower LED red to tell one device from another, and stays on across a disconnect until toggled again or the device loses power | READY or STREAMING |
| Read Bluetooth module | `read_bluetooth_module_version`: the module's own text (an RN4678's banner, the CYW20820's version), not the firmware's | READY |
| Clock drift | Reads the device's clock every 1, 10, 30 or 60 s while it is READY (a read is skipped while it is not, or while another command runs), and fits the differences by least squares against this host's time: the slope is the drift. A step in this host's clock (NTP setting it), seen as its wall clock moving against its monotonic one by more than a second, starts a new fit. Start, Stop, and save as CSV | READY |
| Start logging, Stop logging | `start_logging` (the device's clock set from this host's first, unless it logs already), `stop_logging`; then `read_status`, whose SD logging flag is shown: the device logs only if it can (an SD card in and usable, not docked or on USB), which an acknowledged start does not say. It logs on its own, so the app may stream meanwhile (shimmer-capture-web's stream and SD logging is a start of logging, then of the stream), disconnect, and stop it later. While it logs it refuses configuration writes and the tests | READY |
| Update the SD configuration file | `update_sd_log_config`: the device rewrites the configuration file on its SD card if its configuration changed since it was written (an SD card in, not docked); the result shown | READY |
| Configure | The configuration editor (below): edits the device's configuration, then Write writes it, or Revert takes it afresh; **Read from device** reads the configuration memory again for real (`read_configuration`, C ABI 34; over USB the dock's own read) and replaces the copy the app holds: the bytes that differ from what it held are marked in the Configuration image and told in the banner, and the edit is taken again from the new copy, after a question if there are unsaved edits | Edit: connected; Write and Read from device: READY (not while the sensor streams, logs or finishes a stop) |
| Calibration | The calibration view (below): a sensor's calibration at a range, edited, then Write writes it (`write_calibration`), or the defaults put in to write; **Read from sensor** asks for the calibration dump again (`read_calibration_dump`, C ABI 27) and refreshes the table, after a question if a calibration is edited or loaded and not written | View: connected; Write: READY |
| Event markers and audio | The event markers and audio view (below): whether the firmware has each, the event markers sent live and listed, the event channel's status and the audio recorder's status read | READY (the records arrive in any state once turned on) |
| SD card | The SD card view (below): a Shimmer3R's card over Bluetooth, its folders, a download of the files ticked, and the verified deleted | READY |
| Names | The names view (below): the names the device advertises, read, edited, written and read back; the stock names restored; the reboot on disconnect armed | READY |
| Disconnect | Stops a stream, then `link_lost` and closes the link | Connected |
| Remove ended | Drops the rows of devices no longer connected | Any |

## The configuration

The device's configuration is edited as the Java driver edits it, through the library's
`Configuration`, taken from what the handshake read (`edit_configuration`) and taken afresh after
every configuration write and on Revert. Nothing reaches the device until Write.

- **Sensors:** every sensor the library lists for the device, by the names below, each on or off.
  Turning one on is the library's `set_sensor_enabled`, with its rules: it turns off what the
  sensor conflicts with and applies its defaults (an ExG sensor's registers, the expansion power),
  and what else it changed is shown. On an ExG board its sensors (ECG, EMG, the test signal,
  respiration, three unipolar inputs, custom) are its modes, which the ExG card below shows in their
  place: turning one on sets the chips' registers for it, and the ExG settings refine them.
- **Settings:** every setting the library lists for the device (`settings`), under the Java
  driver's label made plain (an HTML label's tags taken out), in its order: a choice of its options,
  a number, or text. A value that is not among a choice's options is shown as itself. A read-only
  setting is shown, not changed, with why it is read-only. The list is read again after every
  change, as a change can change it.
- **What it breaks:** the configuration's problems as it stands (`problems`).
- **A change refused** (a value the setting does not take) says why and changes nothing.
- **How much it changes:** the bytes the edit changes of the device's configuration.
- **Write:** the firmware's own checks made on the edit first (`apply_firmware_rules`: what the
  device would correct when it takes the configuration, so that what is written is what reads back;
  how many bytes they changed is shown), then the ExG registers if they changed
  (`write_exg_registers`), which the chips take from their own command, then the configuration
  (`write_configuration`), read back as the handshake reads it; the result shown. The device refuses
  it while it is logging.
- **Raw audio records speech.** Where the edit's Audio Recording setting keeps raw audio
  (`audio_mode_records_speech` of the setting's value, not of the raw byte, which older firmware
  leaves at 0xFF) and the device's own does not already, Write asks first, saying so, and writes
  nothing if the answer is no.

The sensors' names:

| Sensor | Name |
|---|---|
| `accel_ln` | Low-noise accelerometer |
| `gyro` | Gyroscope |
| `mag` | Magnetometer |
| `accel_wr` | Wide-range accelerometer |
| `alt_accel` | High-g accelerometer |
| `alt_mag` | Second magnetometer |
| `pressure` | Pressure and temperature |
| `battery` | Battery voltage |
| `ext_exp_adc_a7` | External ADC A7 |
| `ext_exp_adc_a6` | External ADC A6 |
| `ext_exp_adc_a15` | External ADC A15 |
| `int_exp_adc_a1` | Internal ADC A1 |
| `int_exp_adc_a12` | Internal ADC A12 |
| `int_exp_adc_a13` | Internal ADC A13 |
| `int_exp_adc_a14` | Internal ADC A14 |
| `gsr` | GSR |
| `ppg` | PPG |
| `ecg` | ECG |
| `emg` | EMG |
| `exg_test` | ExG test signal |
| `exg_respiration` | Respiration |
| `exg_three_unipolar` | ExG three unipolar inputs |
| `exg_custom` | ExG custom |
| `bridge_amp` | Bridge amplifier |
| `resistance_amp` | Resistance amplifier |
| `skin_temperature_probe` | Skin temperature probe |

A sensor the library lists that is not here is shown by its key.

### The ExG card

On a device whose board has ExG (the library's `exg_modes` is not empty), the configuration shows an
**ECG/EMG (ExG)** card, as Consensys's ECG/EMG tile and shimmer-capture-web's card do. Every value
on it is the library's, read from and written to the same `Configuration` as the rest of the
editor, so the card, the sensors and the register banks below always agree, and Write writes what
the card shows.

- **Mode:** Off and each of the board's modes (`exg_modes`, in their order, by their labels): ECG,
  EMG, the test signal, respiration on an SR47, and three unipolar inputs, as Consensys's ECG/EMG
  tile offers them (custom is not offered: see below). One at a time: picking one is
  `set_exg_mode(index)`, which installs that mode's registers, gain included, as the Java driver's
  preset setters do; Off is `set_exg_mode(none)`, which turns the ExG sensors off and, as the Java
  driver does (`clearExgConfig`), clears the registers. A mode the board lacks is not offered; a mode the
  library holds (`sensor_unavailable` of its sensor) is shown, not picked, with the reason.
- **What the sensor holds:** the mode that is on (`exg_mode`). A device holding a custom
  configuration shows it as a row of its own, which picking another mode replaces; custom is
  offered only then.
- **Gain** for all four channels (`exg_gain`: 1, 2, 3, 4, 6, 8, 12), and **resolution**,
  16- or 24-bit (`exg_resolution`).
- **Advanced,** folded by default: the rest of the library's ExG settings for the mode, as it lists
  them: the reference electrode, lead-off detection, its current and threshold, and respiration's
  detection frequency and phase. The per-channel gains and the ExG rate are here too.
- **The register banks:** chip 1's and chip 2's 10 bytes (configuration bytes 10-19 and 20-29) as
  two hex fields, editable. An edit to either goes into the same configuration
  (`set_exg_registers`), and the card shows what it now holds. The edit is not made again from its
  bytes, which would lose the unit's calibrations for the ranges not in use.
- **Write** writes the configuration, then the ExG registers if they changed
  (`write_exg_registers`), as in **The configuration** above. The confirmation names the ExG
  registers as a step. Over USB the dock has no command for them, and the configuration carries
  them.

**Streaming:** the ExG panel's traces carry the library's names for the mode: ECG `LL-RA`, `LA-RA`
and `Vx-RL` (and `RESP` in respiration), EMG `CH1` and `CH2`, and the test chips' channels. A
recording keeps the column names of **Files**, whatever the mode.

## Calibration

Each inertial sensor's calibration at each range, as the library reads them (`calibrations`): what
the handshake read over each sensor's defaults, listed afresh after every configuration or
calibration write.

- **Chosen** by sensor (by the names above) and range (its label, the range the configuration has
  in use marked so, and chosen first).
- **Shown:** the offset per axis (raw counts), the sensitivity per axis (counts per unit) and the
  alignment, row by row, of the calibration in force; and whether it is the device's own (where it
  was read, and when it was calibrated where the dump dates it) or the defaults, which a device never
  calibrated at that range uses.
- **Write:** the values as edited, by `write_calibration`, which rounds them to what the device
  stores, as the Java driver does; the result shown. **Put the defaults in** fills in the defaults,
  to write; **Revert** the calibration in force again.
- Over USB the view is the configuration image's, read-only (see the docked device, below).
- The device rebuilds its calibrations from its configuration when a configuration is written, so
  a calibration is written after a configuration, not before; it is said so. The device refuses a
  write while it is logging.

## The SD card

A Shimmer3R's card over Bluetooth, without docking it, as shimmer-capture-web's SD card view does it
(the library's SD calls, C ABI 14). LogAndStream v1.01.011 or later; the library refuses the calls
on anything else, saying why, and the device refuses them while it streams, logs, or is docked or
on USB.

- **Read the card:** `sd_free_space`, shown as free of total, then `sd_list_directory` of `/`.
- **A folder** opens by its name, listed the first time it is opened (all its entries, 16 at a time,
  asking again from the next while more follow) and kept: going back up shows what was listed. The
  path is shown, each part of it opening its folder. **Read the card** again lists afresh.
- **Each entry:** a tick box, its name (a folder's opens it), its size, and when it was last written,
  in this host's local time (the card's FAT time is the device's clock, which keeps UTC). An entry
  that cannot be opened by its name (`name_truncated`) cannot be ticked, and a folder walk passes
  it over: the card cut its name at 64 characters, or it is a name no file on a host can have
  (`..`, a `/`, a `\` or a `:` in it, and the like), which no FAT card holds and only a device that
  is not what it says would send. The library keeps such an entry in the listing, flagged, so that
  the listing pages as the card does.
- **Download selected** asks for a folder where the platform has a folder picker (the browser's File
  System Access API) or uses the app's own (the recordings', `SD card/` under it), then takes the
  files under the ticked entries, folders walked (listing what was not listed), in listing order, and
  downloads each with `sd_download`, writing its bytes as they come. In TypeScript the walk is
  `sdWalk` (`src/capture.ts`): depth-first, a name the card gives cut short skipped and said, at
  most 8 folders deep; a listing that fails rejects with the `SdListingError` `sdListAll` gives,
  whose status tells a folder the card does not have (FatFs FR_NO_FILE, FR_NO_PATH:
  `SD_NOT_FOUND`) from a failure. The session's list-all gives the same error in Python
  (`SdListingError`), C# and Dart (`SdListingException`): the path, the result with its status,
  and how many entries were listed.
  - **The layout:** with **Consensys backup layout** (on unless turned off) each file goes to
    `sd_backup_path(<its path>, <the import stamp>)`, `<yyyy-MM-dd_HH.mm.ss>/<MAC>/<its path>`, the
    stamp this host's local time when the download started, which Consensys' "Import Data From
    Backup Directory" takes; without it, to its path on the card.
  - **Inside the folder only.** Before anything is made on disk for a file, its path is checked
    twice: `sd_backup_path` of it is not empty (the library's word: empty for a card path that
    would leave the folder, whichever the layout), and the file it names, with every `..` resolved,
    lies inside the folder chosen (the app's own check, in its platform's terms). Otherwise the
    download stops there, saying the file would be written outside the folder, and nothing is made
    for it. The library also refuses to send a download or a delete of such a path.
  - **Progress:** the file, which of how many, the bytes done of all, the rate, and the time left.
  - **Abort** (`sd_abort`) stops it; so does a link that drops. **Resume** carries on into the same
    folder and stamp, with the same device (by its MAC), also after a reconnection: a file whole in
    the folder already is not read again, one part held is downloaded from its size (`sd_download`'s
    offset), and the rest from the start.
- **Verified:** a file downloaded whole, its size the size the card listed, and read by the library's
  `SdDataFile` from the folder it went to without an error and with at least one record. Each file
  says whether it was, and why not.
- **The files written beside a data file** (above, `events/` and `audio/`) go with their session
  where the device has them: an event file where it said it has the event channel, a WAV and a
  fingerprint file where it said it records audio (the probes, in the event markers and audio
  view; not asked, none). Pairing them is the library's (`sd_companion_path`).
  - **Listed first,** with the layout on or off: once the ticked entries are walked, and before
    any file is downloaded, the folder of each session a file under `data/` is taken from is
    listed under each kind's root the device has (`sd_companion_path` of the session's folder),
    as a folder is, 16 at a time, and as a folder is, not again where the view already holds it
    (Read the card lists afresh): the sessions in the order their first files come, and for each,
    `events/` then `audio/`, the library's order of kinds. A listing the card refuses as not found
    (FR_NO_FILE or FR_NO_PATH, statuses 4 and 5) means that session has none of that kind, and is
    not a failure; any other refusal is shown, and that session has none of that kind in this
    download.
  - **With Consensys backup layout off,** each file under `data/` that a download takes brings its
    companions: for each kind the device has, in the library's order of kinds and extensions (the
    event file; the WAV, then the fingerprint file), the file `sd_companion_path` names, where its
    session's listing has it. Each data file is downloaded, then its companions, each to its path
    on the card; the progress counts them among the files and the bytes. A companion is verified
    as a data file is, but read by the library's parser for its kind (the WAV by its header, with
    its length) instead of `SdDataFile`.
  - **A companion ticked itself** (a file under `events/` or `audio/` that `sd_data_path_for_companion`
    knows) goes as one: with the layout off, at its path on the card, verified by its kind's
    parser; with the layout on, it stays on the card, and a download of nothing else says so. No
    file is taken twice: one ticked and also its data file's companion is downloaded, and deleted,
    once.
  - **With Consensys backup layout on,** they stay on the card: Consensys' importer reads the first
    folder under a device folder as data, whatever it is called. The view says how many it left:
    the companions those listings have of the data files it took.
- **Delete verified from the card**, after a confirmation: `sd_delete` of each verified file, in the
  order they were downloaded, then of each folder that leaves empty, deepest first, inside `data/`
  and, where the device has them, `events/` and `audio/` (the firmware deletes nothing else), as
  far as what was listed shows it empty; at one depth, in the order their files were downloaded,
  a folder under `data/` before its companions' under `events/` and `audio/`. A download lists no
  trial's folder under `events/` or `audio/`, so unless the view listed it, it stays. The card
  refuses a folder that is not empty. The view goes up to the nearest folder still there. A result that is not complete is
  shown, and the rest carries on.

**The recorded sensor** answers this view from `sd_card_browsed`, which holds what each app does with
it, in this order: read the card; open `data` (its 19 folders in two listings), its
`DefaultTrial_1790927000`, and that trial's `Shimmer_2F31-000`; tick both files there (`000` and
`001`, two real logged files) and download them; delete them, then the session's folder and the
trial's. The app lists nothing twice in that order, so that each listing is answered as recorded.

The files written beside them it answers from `sd_card_companions`, after `sd_card_browsed` in its
list: the same card with the `events/` and `audio/` trees the firmware writes, on a device that
has said yes to both probes (the event markers and audio view, which the app runs first). In the
download above, with Consensys backup layout on, before the two files: the session's folder
listed under `events/` (its two event files) and under `audio/` (not found: none); the view says
it left 2. Then, with the layout off, from `data`: open `Trial_00` and its `Shimmer_2F31-000`; tick
both files there (`000` and `001`) and download them: the session's folders under `events/` and
`audio/` listed first, then each data file followed by its event file, its WAV and its fingerprint
file, eight files, each verified; delete the eight in that order, then the session's folder under
`data/`, `events/` and `audio/`, and the trial's under `data/`. The card's root is still listed as
`sd_card_browsed` recorded it, without `events` and `audio`.

## The names

The names the device advertises over Bluetooth Classic and BLE and presents over USB, from the name
record in its expansion board's EEPROM (the library's names calls, C ABI 15). Shimmer3R LogAndStream
v1.01.009 or later, Shimmer3 v1.01.004 or later; the library refuses the calls on anything else,
saying why.

- **Read** (`read_names`): the four names fill the fields: Bluetooth Classic, BLE, USB product, and
  USB manufacturer. The view says whether they are the stock names (`stock_name`), the device's own,
  or not valid, when the device uses its stock names.
- **Each field** shows the most characters this device carries (`name_limit`: 16, the BLE prefix
  10 on a Shimmer3R and 8 on a Shimmer3, the manufacturer 24), and under it, as typed, the name it
  makes on this device (`name_preview`: `Acme-2F31-BT`, `AcmeBLE-2F31-BLE`, `Acme 2F31`, the
  manufacturer as it is) or why the device would not take it (`name_problem`: empty, too long, not
  printable ASCII, a comma).
- **Write** (`write_names`), once the names are read and while every one as typed is one the
  device takes: written and read back, the result shown. The device refuses it while it is logging.
- **Restore the stock names** (`restore_stock_names`): this hardware's, written and read back.
- **Reboot on disconnect** (`set_reboot_on_disconnect`): the device takes new names only at its next
  Bluetooth start, so this has it restart when the link drops, unless it is sensing then; the result
  shown.

**The recorded sensor** answers this view from `names_view`, which holds what each app does with it,
in this order: read; type `Acme`, `AcmeBLE`, `Acme`, `Acme Health Ltd.` and write; arm the reboot on
disconnect; restore the stock names. The record is read three times: the stock names, then each
time what was written, the Acme names and the stock names.

## Event markers and audio recording

A Shimmer3R on LogAndStream v1.01.026 or later records two things beside its data while it logs to
its SD card (the library's event channel and audio calls, C ABI 22): the user button's presses and
the TTL input's edges, each with its own time (`events/` on the card, and live to a host that asks),
and the microphone (`audio/`: a fingerprint, raw 16 kHz audio, or both). It can also give the sound
level as a channel in the data. Over Bluetooth only: the dock protocol has none of it.

- **Asked once, at READY.** `probe_audio`, then `probe_event_channel`. Neither changes the device.
  The audio probe sends nothing where the firmware's version answers, and on the one version that
  cannot say (v1.01.025, whose development builds may have it) waits a second for an answer. What
  each said is shown: yes, no, or not asked yet. The configuration is taken afresh after the two
  (`edit_configuration`), since they decide which of its settings the device has.
- **The settings are in the configuration editor,** listed by the library like every other setting,
  only where the device has them:
  - Button Mode, What Else Starts Logging and Record TTL Input (configuration byte 232), where it
    has the event markers;
  - Audio Recording (off, the fingerprint, the fingerprint and raw audio, raw audio) and Sound
    Level (configuration byte 233), where it records audio.

  Nothing is hidden or greyed by the app: a combination the firmware does not keep is corrected by
  the checks Write makes.
- **The sound level** is the `Sound_Level` channel, in nominal dB(A): in the plot's Sound level
  panel and a column of the recording, NaN where the device has no level yet. No command says whether a
  device has the channel: firmware without it clears the setting, so the configuration read back
  after Write answers.
- **Event markers on, off** (`set_event_stream`), from READY and only where the probe said yes:
  the device then sends every button and TTL record on this connection, in any state, until it is
  turned off or the link drops; the inputs' state first. The result is shown. They are off after
  connecting: the probe is itself a turning off.
- **Each record** is listed as it arrives, the newest first, at most the last 200: its sequence
  number, its time on the device's clock (`ticks`, at 32768 a second, as seconds), and what it is
  in the library's words (the event's text). A gap in the sequence numbers is records the link
  lost, and the count of them is shown; the numbers are 16 bits, so 0 follows 65535 with nothing
  lost. Clear empties the list and the count.
- **Read event status** (`read_event_channel_status`) and **Read audio status**
  (`read_audio_status`): each shown in the library's words (the event's text). From READY, each
  only where its probe said yes; the library refuses them otherwise, saying why.

- **On the plot.** While the chosen device streams, each button or TTL edge (a record of type 1)
  and each loss of edges (type 4) is drawn on every panel as a dashed vertical line at its time,
  with the library's words for it beside the line ("Button pressed"), in a colour for its input:
  the button, the TTL input, or none. The inputs' state (type 2) and heartbeats (type 3) are listed
  but not drawn. A record is placed by its distance from the latest sample the device sent: the low
  24 bits of the record's ticks less that sample's raw `Timestamp`, taken as a signed 24-bit
  difference (from -8388608 to 8388607 ticks), at 32768 ticks a second, added to where that
  sample is on the plot's time axis. The records and the packets' timestamps are the one clock, so
  this holds on whatever axis the plot has, and for a record that arrives after packets sampled
  later than its edge. A record that comes before the stream's first sample, or while the device
  is not streaming, is listed and not drawn. At most 500 are kept, in their order on the time
  axis, the earliest dropped first; Clear empties them with the samples. A label that would sit on
  the one before it (closer than 40 pixels, or the platform's nearest measure; one exactly 40 away
  is drawn) is left out; its line is drawn.
- **Save as CSV** writes every record in the list since it was last cleared, the oldest first, not
  just the 200 shown, as shimmer-capture-web writes it:
  - **named** `events_<source>_<time>.csv`: the source `live` or `file` (below), and the time it
    was saved in UTC, as `yyyy-mm-ddThh-mm-ss-mmmZ` (ISO 8601 with `:` and `.` as `-`);
  - **a row of names:** `source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped`;
  - **a row per record:** the source; the sequence number; the type (1 to 4); the library's words
    for it; the channel (0 the button, 1 the TTL input, empty for none); the button held, 1 or 0;
    the TTL input high, 1 or 0; the flags as `0x` and two lower-case hex digits; the ticks, a whole
    number; the record's time in milliseconds since the Unix epoch, `(ticks + offset) / 32.768`
    with three decimals, the offset the event file's `rtc_offset_ticks` and 0 for a live record;
    that time in UTC as ISO 8601 with milliseconds, any fraction of a millisecond cut, not rounded
    (`2026-11-16T09:30:00.125Z`); and the edges
    dropped;
  - **cells** as the recording's, and **lines** ending CRLF.

  It is offered where the list holds a record, and is saved where a recording is.
- **Open a file** from this host, one copied off the card or downloaded with its session (below),
  each read by the library whole:
  - **an event file** (`events/<trial>/<session>/<NNN>`, no extension), by `event_file_parse`.
    Its records replace the list, which then says it shows a file and which; a live record arriving
    after that clears the list and starts it afresh;
  - **a WAV** (`.WAV`), by `audio_wav_header_parse` with the file's length;
  - **a fingerprint file** (`.AFP`), by `audio_fingerprint_file_parse`.

  Which it is goes by the name's extension, in any case: `.WAV`, `.AFP`, and anything else an event
  file. What the library read is shown: the file's name, then each field of its first record (the
  header) as the library names it, `key: value`, a number as the recording writes one and text as
  it is; for a fingerprint file, then the count of its CHUNK records and of its LANDMARK records,
  as `CHUNK records: 2` and `LANDMARK records: 3`.
  A file the library does not read shows its name, then the refusal as the library words it, and
  the list is unchanged. Nothing plays the
  audio or draws the landmarks, and a file's records are not drawn on the plot.

**The recorded sensor** answers this view from `events_and_audio_view`, which holds what each app
does with it, in this order: the two probes, both answered yes; the configuration taken afresh,
with Button Mode set to record presses only, Record TTL Input turned on and Audio Recording set to
the fingerprint, checked and written; event markers on, the inputs' state and one button press and
release arriving; the event status and the audio status read; event markers off. Sound Level is
left as it is: a unit with the channel lists it in its inquiry, which the recorded stream does not
have. With this trace first in its list, the recorded sensor is a Shimmer3R on LogAndStream
v1.01.026.

## The Bluetooth module's update

A Shimmer3R's IF820 updated over BLE with an image the user picks: nothing is bundled
(bindings/HOST.md, the update channel; the library's update, C ABI 16). On the Bluetooth module's
card or sheet, beside its version:

- **Choose the image** (a file). **Update** once one is chosen, and only where the library and the
  link allow it: a Shimmer3R on LogAndStream v1.01.022 or later (`if820_unsupported` says why not),
  over BLE. It asks first, naming the device and the file.
- **While it runs:** the bytes the module has taken, of the whole, and what the update is doing
  (opening the service, preparing the module, sending, verifying, a stalled link reconnected); every
  other command waits. **Cancel** stops it before the image is verified, and the module keeps its
  firmware; after that it runs to its end.
- **The result:** taken (the module restarts, which ends the session: connect again to read its new
  version), cancelled, or not updated and why, with the bytes, CRC-32, write size and time taken.

**The recorded sensor** takes any image as a healthy module would, and restarts after it, reporting
the version the app says the image holds (`HOST.md`) once it has, where the app gives one.

## A docked device (USB)

A Shimmer3R on its USB-C cable, or a Shimmer3 in its dock, speaks the dock protocol (the library's
`DockProtocol`, C ABI 17; `HOST.md`, the USB link), not LogAndStream. The app connects it beside BLE
and Classic devices, in a row of its own, and does what the dock protocol does:

- **Connect:** the device identified, its MAC, its firmware and its expansion board shown (the
  Hardware / firmware figure is the dock's summary: `Shimmer3R GSR+ (SR48-8-1), LogAndStream
  v1.01.016, MAC E747AA7D2F31`); the Rate Hz figure is the configuration's. Then, with no button
  pressed, as over Bluetooth: the unit's own name (the configuration's `device_name`, `Shimmer_2F31`)
  as the Device label in place of the port's, the Bluetooth module's version, the battery with its
  charging state (`3.90 V, 72 %, charging`) and the clock. Each is its own read: one that fails is
  a warning in the log and leaves its field as it was, never a failed connect. Nothing is written
  to the unit. The status shows `not over USB` (the dock has no status read). A base's slot keeps
  its slot label as the Device.
- **The battery:** Read battery, the BATTERY event as over Bluetooth.
- **The clock:** read it, set it from this host's, and the clock drift, as over Bluetooth.
- **The configuration:** the configuration editor (above), on what the dock read; Write writes the
  changed 128-byte chunks and reads them back. The dock has no command for the ExG registers: they
  go as configuration bytes.
- **The card's calibration file** (C ABI 48; the TypeScript, Python and Java apps): **Calibration
  file…**, beside the configuration editor, opens a file picker for the unit's `Calibration/calib_<XXXX>` on its card, which is a
  drive while docked (`XXXX`, the last four hex digits of its MAC). The app gives the file to the
  configuration under edit (`applyCalibrationDump`), and again to each configuration it takes
  afresh (Revert, Read from device). A block that differs from the file's record for its range in
  use takes the file's, marked as an edit, and a range change writes the unit's own calibration for
  the new range, not the range's default. The log says `Calibration file calib_2F31: <n> records taken`, or
  `Calibration file <name> is not this device's calibration dump: nothing taken`; a file named for
  another unit is taken with a warning, `<name> is not named for this unit (calib_<XXXX>)`, since a
  dump names no MAC. Nothing is written back: the app types no calibration while docked, so the
  file already holds what a range change wrote (`HOST.md`, the USB link).
- **The names** (where the app has the names view): the name record, 80 bytes of the expansion
  board's memory at host offset 1936, read and written through the dock's memory calls and the
  library's name record (`dock_read_names`, `dock_build_names`), each name previewed and checked as
  over Bluetooth; Write writes the record and reads it back. The device takes new names at its next
  Bluetooth start.
- **The factory self-test:** each suite, its report saved as over Bluetooth. A docked Shimmer3 does
  not test its ExG chips, and says so with a FAIL line.
- **The Bluetooth module's version.**
- **The calibration, read-only,** from the configuration image the app holds: the dock has no
  calibration dump, so each inertial sensor's offset, sensitivity and alignment come from the image's
  calibration blocks for the range the image configures, as the library reads them
  (`DockSession.calibrations`, C ABI 36; `capture-polish.test.ts` checks them against the same
  unit's over Bluetooth); the other ranges show the sensor's defaults. The image carries no
  calibration date. A banner and a pill (`Calibration store: read from the configuration image`) say
  where the values come from; the values cannot be edited, written, saved as a dump or loaded.
  Connect over Bluetooth to change calibration.

**Greyed out, saying why** (a tooltip): Start, Stop and Record (the dock protocol cannot stream),
Read status, the sampling-rate shortcut (set it in the configuration), the data-rate test (it
measures a Bluetooth link), SD logging (a docked device does not log) and the SD configuration
file, the calibration's write and the dump's save and write (the dock reaches no calibration dump),
Read from sensor (there is no calibration dump to read), the SD card (it is the
computer's drive while docked), the red LED, the reboot on disconnect and the Bluetooth module's
update (only over BLE).

**The recorded sensor on USB** answers from `dock_capture_view`, which holds what each app does
over USB, in this order: connect; read the battery; read the clock, set it, read it back; read the
Bluetooth module's version; write a configuration edited (pressure on, the gyro's range); read the
names, write the Acme names and read them back, restore the stock names and read them back; run the
chips suite; close the port. Unlike the recorded sensor over Bluetooth, it keeps no state yet: a
frame recorded with another clock or configuration is answered as the recorded one of its command,
length, component and property, so a configuration write completes and reads back the
configuration recorded, and its clock reads the recorded time every time.

## A multi-slot base

A Base6 or a Base15 holds six or fifteen Shimmer3s. It is two of its four USB serial ports to the
app (`HOST.md`, the base's link): its command port, which speaks the base's own protocol (the
library's `SmartDockProtocol`, C ABI 18), and the Shimmer's UART, which the base routes to the slot
it selects and which speaks the dock protocol. The app shows the base in a view of its own:

- **Connect base:** the command port opened, the base identified (`Base6, firmware 0.5.0
  (identifier 3), 6 slots`), its slots read, and the slot it routes read. The app says how to pick
  each port: the command port is the base's channel B, the second of its four ports, and the
  Shimmer's UART its channel D, the fourth; where the platform cannot tell them apart, the person
  picks each, and a port that does not answer as the base does fails the connection, saying so.
- **The slots:** each slot, holding a Shimmer or empty, the one routed marked, with or without its
  SD card.
- **Choosing a slot:** Select, or With SD card, on a slot that holds a Shimmer. The slot is
  selected and left to settle (1.5 s, or 6 s with its SD card); then its Shimmer is connected on
  the Shimmer's UART as a docked device (above), with everything a docked device does and the same
  greying-out. The first select asks for the Shimmer's UART, where the app must ask.
- **Changing slot** ends the docked device first (its Shimmer leaves the port), then selects the
  new slot.
- **Release all slots:** the docked device ends, then the base routes none.
- **Disconnect base:** the docked device ends, then the command port.

**The recorded base** answers the command port from `smart_dock_capture_view`, which holds what
each app does with a base: connect a Base6 with Shimmers in slots 1, 2 and 4; read the slot routed
(none); select slots 1, 2 and 4, each without and then with its SD card, each left to settle;
release every slot; read the slots. Its Shimmer's UART is the recorded sensor on USB, whichever
slot is selected. It answers each command as recorded, and a command not recorded goes unanswered.

## The plot

The stream's channels, in panels by the start of their names (the library's names are the Java
driver's):

| Panel | Channels |
|---|---|
| Low-noise accel | `Accel_LN_*` |
| Wide-range accel | `Accel_WR_*` |
| Gyro | `Gyro_*` |
| Mag | `Mag_*` |
| Battery | `Battery` |
| Pressure | `Pressure_*` |
| Temperature | `Temperature_*`, `Skin_Temperature` |
| ADC | `Int_Exp_A<n>`, `Ext_Exp_A<n>` |
| ExG | `ExG1_CH*`, `ExG2_CH*`, `Test_CHIP*_CH*`, `ECG_*`, `EMG_*`, but not `*_Status<n>` |
| GSR | `GSR_*` |
| PPG | `PPG_A<n>`, `PPG<n>_A<n>` |
| Sound level | A Shimmer3R's `Sound_Level` (nominal dB(A), NaN where there is no level), alone: a few dB of change would be lost on an axis shared with the battery's percentage |
| Other | The rest, but the timestamps and the reception figures |

A window of 5, 10 or 30 s; calibrated or raw values; Clear. With several devices streaming, the plot
shows the chosen device.

A **Reception** chart shows, a point a second for each device, the samples received in that second,
and the reception and the worst delay over it, for up to ten minutes.

## Files

**A recording** is a CSV file per device and recording, as shimmer-capture-web writes it, so that one
script reads either's files:

- **Named** `<platform>_<MAC>_<yyyymmdd_hhmmss>.csv`: the platform as the device's identity names it
  (`Shimmer3R`, `Shimmer3`), the last four hex digits of its MAC in upper case (`0000` if it has
  none), and when the recording started, in this host's local time.
- **A row of names:** `HostTime_ms`, `TIMESTAMP`, then every channel the library decodes, in its
  order, as `<channel>_CAL` or `<channel>_RAW`, each name once per format; the raw `Timestamp` is
  `TIMESTAMP` alone.
- **A row of units:** `ms`, `ticks`, then each channel's, as the library gives them.
- **A row per sample:** when this host received it (whole milliseconds since the Unix epoch), the
  device's raw timestamp in ticks, then the values. A value is written as JavaScript writes a
  number: the shortest text that reads back to the same double, a whole number with no decimal point
  (`1420786`, `9.62`), NaN as `NaN`, infinities as `Infinity` and `-Infinity`.
- **Cells** as RFC 4180 has them (one with a comma or a quote quoted, its quotes doubled); **lines**
  end CRLF.
- **Written as it records** where the platform allows it (in a browser, to the file picked through
  the File System Access API; otherwise held, and saved when it stops), and closed, with what it
  holds, when the recording stops, when the stream stops, and when the link drops.

**A factory test's report** is saved as text, as the device printed it, named
`shimmer-factory-test-<device>-<yyyy-mm-ddThh-mm-ss>.txt` (the device's name as a recording's; the
time the test ended, in UTC).

**A clock drift** is saved as CSV, named `shimmer-clock-drift-<device>-<yyyy-mm-ddThh-mm-ss>.csv`
(the time it started, in UTC): a row of names, `host_ms,device_ms,round_trip_ms,offset_ms,fit`, then
a row per sample, the times in milliseconds since the Unix epoch, the fit counted from 1.

**The SD card's files** go where the SD card view says (above), each as the card holds it.

**The event markers' list** is saved as CSV as the event markers and audio view says (above), where
a recording is saved.

**The event log** lists what each device reported (errors, discards, battery, status, results) and
what the app did, with the time and the device's name. It can be filtered to errors, or warnings
and errors, and saved. **Copy summary** puts the devices' figures, the platform and the library's
version on the clipboard, for a bug report.

## Checked with no hardware

Each app has a check that drives every command against the recorded sensor and fails on any error:
connect and handshake, read battery and status, start, record and check the CSV (its names, units
and rows), stop, run the event markers and audio view as the recorded sensor holds it (the probes'
answers, the three settings written and read back, the markers on, the records listed, both
statuses read, the markers off), write
the sampling rate, edit the configuration (a sensor turned on, the gyro's range changed) and write
it, read the calibrations and write one (the gyro's, its offset changed), start logging and stop it,
update the SD configuration file, read the names, type the Acme names (each previewed with the
recorded unit's `2F31`) and write them, arm the reboot on disconnect, restore the stock names, read
the SD card, go down to `data/DefaultTrial_1790927000/Shimmer_2F31-000`, download both its files
(verified, under `<stamp>/e747aa7d2f31/`; the view saying it left the session's 2 event files on
the card, and it has no audio), delete them and their folders, turn Consensys backup layout off,
open `data/Trial_00/Shimmer_2F31-000`, download both its files with their event files, WAVs and
fingerprint files (eight, in that order, each verified, at its path on the card), delete the eight,
the session's folders under `data/`, `events/` and `audio/`, and the trial's under `data/`, and
turn the layout on again, run the data-rate test, run the factory test's chips suite and save its
report,
read the Bluetooth module's version and the MAC address, read the clock, set it, toggle the red LED
twice, measure the clock drift over 3 samples and save it, update the Bluetooth module with an image
of 1300 bytes (taken in 512-byte writes; the session ends as the module restarts) and connect again,
disconnect, connect again. Then over USB, against the recorded sensor on USB: connect (the MAC, the
firmware, the board), check that what the dock protocol cannot do is greyed out saying why, read the
battery, read the clock, set it, read the Bluetooth module's version, edit the configuration (a
sensor turned on, the gyro's range) and write it, read the names, write the Acme names (each
previewed) and restore the stock names (where the app has the names view), run the chips suite and
save its report, measure the clock drift, disconnect. Then against the recorded base (where the
app has the base view): connect it (its version, its slots, none routed, an empty slot not
selectable), select slot 1 without its SD card and, once it has settled, read its Shimmer's
battery as a docked device, with what the dock protocol cannot do greyed out; select slot 2 with
its SD card, its docked device ending first; release every slot, the docked device ending; and
disconnect the base. CI runs it. On
a real unit the check leaves out what changes it: the sampling-rate write, the configuration's write
(it only lists the configuration), the calibration's write (it only reads them), SD logging and the
configuration file, the event markers and audio view past its probes and its two status reads, the
names past their read and the SD card past its free space and root (or the
library's refusal, on a device without them), the factory test (which
writes a file to its SD card), setting the clock, the red LED, and the module's update, which is
never run on a unit from the check.

Each app's tests also hold its event markers to these cases, so that every app draws and saves
the same:

| A record's ticks | The latest sample's raw `Timestamp` | Where it is drawn, that sample at 12.5 s |
|---|---|---|
| 1000000 | 967232 | 13.5 s |
| 83616 | 100000 | 12.0 s |
| 16777472 (the timestamp wrapped since) | 16776960 | 12.515625 s |
| 16776960 (before the wrap) | 256 | 12.484375 s |
| 1250999896491 (0x0123456789AB) | 6782174 | 12.600006103515625 s |
| 8388608 (half the 24 bits away) | 0 | -243.5 s |

| A record | `unix_ms` | `time_utc` |
|---|---|---|
| live, ticks 58812707639296 | `1794821400125.000` | `2026-11-16T09:30:00.125Z` |
| live, ticks 58812707639297 | `1794821400125.031` | `2026-11-16T09:30:00.125Z` |
| from a file whose `rtc_offset_ticks` is -117964800, ticks 58812707639296 | `1794817800125.000` | `2026-11-16T08:30:00.125Z` |

## Toward retiring shimmer-capture-web

shimmer-capture-web (`ShimmerResearch/shimmer-capture-web`) is the web app in use
today. These apps are to replace it, so that it can be retired and one implementation of the protocol
serves every platform. In the browser it is the TypeScript app that replaces it; the others do what
this spec says, as for everything else.

**"Done" in the table below means the library and the TypeScript app do the thing at all, not that
the page matches shimmer-capture-web.** A line-by-line comparison (DEV-1542, 2026-11-25, 44 rows,
from the code of shimmer-capture-web's `main` at d64a861 and of this app, no hardware) found the
differences listed after the table. Retiring shimmer-capture-web waits for the ones marked
**blocks**, and for the distribution question at the end.

| Phase | What shimmer-capture-web does | In the library and the TypeScript app |
|---|---|---|
| Done | Stream, plot and record; the battery and the status; the sampling rate; the throughput test; the factory self-test | Yes |
| Done | **General:** the device's clock (read it; set it from this host), the red LED, the Bluetooth module's version, the MAC address; the clock drift (the device's clock against this host's, in ppm) | Yes |
| Done | **Configure:** every LogAndStream setting (sensors, ranges, rates, low-power and high-resolution modes, the GSR range, expansion power, the SD logging settings, the trial and experiment identifiers), the ExG mode and the sensor rules, written as one configuration | Yes: `Configuration`, the ExG registers; as a flat list, not capture-web's grouped form (row 21) |
| Done | **SD logging:** start and stop logging; update the SD card's configuration file | Yes |
| Done | **Calibration:** each sensor's offset, sensitivity and alignment at each range, the factory seed told apart from a device's own; write, and restore the seed | Yes: reading them since C ABI 13 |
| Done | **The SD card:** browse it, and download sessions in the layout Consensys imports, deleting what was verified | Yes: the SD file transfer, C ABI 14 |
| Done | **Device names:** the EEPROM record the advertised names come from; a reboot on the next disconnect | Yes: the name record, C ABI 15 |
| Done | **USB-C:** configuring, the clock, the names and the self-test over the dock protocol, a different command set | Yes: the dock protocol, C ABI 17; the USB link in the TypeScript and Python apps |
| Done | **Event markers and audio recording** (LogAndStream_Shimmer3R v1.01.026): the button and TTL settings, the microphone's and the sound level's; the markers live, on the plot and as CSV; the two statuses; the audio flags; the event and audio files opened from disk, and downloaded with their session | Yes: C ABI 22 |
| Done | **The Bluetooth module's update** (the Shimmer3R's IF820, over BLE) | Yes: the update, C ABI 16; each binding's BLE link reaches the module's own service; the model differs (row 35) |
| Done | **Automatic reconnect** (DEV-1483): the banner with Cancel, the retries, the stream put back | Yes: the policy and the plan, C ABI 33. In the TypeScript, React Native, Python, C#, Java and Android apps; the Swift and Flutter apps are still to do it |

### What is still different (DEV-1542)

Row numbers are the comparison's. **Closed** rows are closed in the TypeScript app and its binding
wrappers by DEV-1542 (`bindings/TESTED.md` says what ran for each); the Java, C# and Python apps
were not touched.

**Blocks the swap**

| Row | Difference | State |
|---|---|---|
| 1 | Auto-reconnect after a BLE or Classic drop, with a banner, Cancel, and the stream, log or recording resumed. A drop mid-recording ends the recording here | **Closed** in the TypeScript, React Native, Python, C#, Java and Android apps (DEV-1542): the policy is the library's (`reconnector_*`, C ABI 33; **Reconnecting automatically**, above), and a try given up on has its pending connect ended. No app but the TypeScript one has reconnected a real unit yet. The Swift and Flutter apps do not reconnect yet |
| 13 | The clock set while the sensor logs to its SD card (the streaming gate alone did not hold it) | **Closed**: held while it streams, logs or finishes a stop |
| 41 | Distribution: the page needs `vendor/host-core/` (the WebAssembly and its glue), built from this repository; deploying it to shimmer-capture-web's URL publishes both | **Closed**: this repository is public, so the page publishes nothing its source does not, under the same licence (`LICENSE`) |

**Should close before the swap**

| Row | Difference | State |
|---|---|---|
| 2 | Disconnect while connecting ends quietly, no error | **Closed**: the button reads Cancel; the end is logged, not toasted. Not covered: Cancel before the link has opened (the chooser, a BLE retry), which has no session to end |
| 6 | Platform advice: iOS, Android's Classic pairing, a wrong Classic port | **Closed** as advice (`transportAdvice`, `WRONG_CLASSIC_PORT_HINT`); the wrong-port hint shows on a failed Classic handshake only, which is a guess at the cause |
| 7 | The Bluetooth module's version read on connect (it showed `not read` until a button was pressed) | **Closed** (DEV-1542): read with the identity over Bluetooth, a failure a warning in the log, not a failed connection; the button stays. The firmware and hardware, MAC, SR number, inquiry and probes were already read by the core's handshake and the page |
| 8 | SR number: read, and program (factory only) | **Closed**: `?factory=1`, the wrappers `ShimmerSession`/`DockSession.writeExpansionBoard`; "the last number programmed is remembered" is not done |
| 11 | Stream and log together | **Closed**: `startStreamingAndLogging`, `stopStreamingAndLogging` on `ShimmerSession`; two buttons |
| 12 | A stop's tail: wait for the log to stop without false "still sensing" warnings | **Closed**: the status is asked 0.3 s after, then every second, up to 15 s; the give-up warning is not exercised by the recorded sensor |
| 18 | CSV columns: shimmer-capture-web's recording is `HostTime_ms`, `TIMESTAMP` (raw ticks), `TIMESTAMP_CAL`, `Timestamp_Unix_CAL`, every channel's `_RAW`, then every `_CAL`, in the SDK's upper-case names (`GYRO_X_RAW`, `LN_ACCEL_X_CAL`, `BATTERY_CAL`), a units row, CRLF; the library's is `Timestamp_CAL`, a `_CAL`/`_RAW` pair per channel in the Java driver's names, and seven channels the SDK has no field for | **Closed as a layout** (DEV-1542): the Record card's `CSV layout`, defaulting to `as shimmer-capture-web` (`recordingLayoutCaptureWeb`), tested against the header and units rows of a real 1,026-row Shimmer3R gyroscope recording and the recorded Shimmer3R and Shimmer3 sessions. `Timestamp_Unix_CAL` is written when the sensor's clock was read before the stream (the page reads it once per session, as shimmer-capture-web does on connect) and is the library's `RealTime` channel on the sensor's clock (`timeline`, C ABI 32; the SDK's value to the bit on the real recording's rows, held by `tests/logandstream/timeline.rs`); left out, with a log line, when the read failed. The raw columns, and the single-value calibrated columns, are in the packet's order when the layout is given the inquiry's channel IDs (`inquiryChannelIds`, as this page passes them): the order the firmware fills the packet in (log-and-stream-common `ShimSens_configureChannels`), so a Shimmer3R's magnetometer leads and an LSM303DLHC's axes run X, Z, Y; without them, the channel IDs rising (checked on a gyroscope-only stream). `GSR_RAW` is the counts, the library's raw `GSR_Skin_Resistance` (DEV-1805). An ADC line with a derived sensor on it, which the library names for the sensor (`PPG_A13`, `PPG1_A0`, `Resistance_Amp`), is the column of the line's channel ID, as shimmer-capture-web names it whatever is on the line (`PPG_A1` on a Shimmer3R is `PPG`, `PPG_A0` is `INT_ADC_0`); `Skin_Temperature` keeps the library's name, its calibrated value being degrees Celsius where the line's is millivolts. Not the same: the battery's divider, the pressure and ECG values are the library's, not diffed against the SDK's; a Shimmer3's file name is `Shimmer3_...`, where shimmer-capture-web writes `Shimmer3R_...` for every unit Confirmed against the live page on a Shimmer3 GSR+ over Classic (2026-11-27): raw columns run low-noise accel, gyro, wide-range accel, magnetometer; calibrated columns low-noise accel, wide-range accel, gyro, magnetometer; the live page names that file `Shimmer3R_813F_...csv` for a Shimmer3, and this page `Shimmer3_813F_...csv`. |
| 21 | The configuration form: a grouped sensor grid with rule banners, the ExG mode picker, the IMU rate helper, rate coverage | **Partly** (DEV-1542). In the TypeScript app: the sensors in groups with an "n of m on" count; the library's own rules shown as banners (what a change turned off or applied, and what the bytes break); the ExG card (**The ExG card**, above: Off and each mode the board has, one at a time by the library's sensor rules; what the chips hold; the gain and resolution; the rest of the ExG settings and the register banks under Advanced); each enabled sensor's rate against the sampling rate. Since C ABI 34 these are the library's: the card's modes are `exgModes` / `exgMode` / `setExgMode`, the rate rows are `rateRows`, a sensor the board lacks shows held with `sensorUnavailable`'s reason (the boards that carry it named), and the event-channel, audio and TCXO settings the library holds back show with `settingGate`'s. **Still the page's:** which sensors sit in which group (layout), and the labels the picker's Off choice and the rate rows carry. The card was exercised with the recorded sensor taken as an SR47 board (a test hook), never on a real ExG board; its logic is the package's `/capture` (`exgChoices`, `exgHolds`, `exgSettings`, `exgBankHex`, `setExgBank`), tested in Node on a configuration taken as an SR47 board's. The React Native app has the card, the held sensors and settings and the rate rows too, its logic tested in Node on a configuration taken as an SR47 board's. The C# app has the card too (its sensors in one list, not groups), the held sensors and settings and the rate rows, checked the same way with its configuration taken as an SR47 board's. The Python app has the card too, with the held sensors and settings, the rate rows and the calibration warning, tested the same way on the recorded sensor. The Java (Swing) and Android apps have it too, their logic in one shared class tested on JVM; the Swift and Flutter apps have it written but not yet compiled (#200) |
| 22 | Apply: the change list shown for confirmation, and "Apply stopped at step n" | **Closed**: one confirmation listing each change; the step message with a banner. The page cannot read the sensor's own configuration afresh without a new connection, so it says to connect again |
| 23 | The configuration image: hex view, Save and Load `.bin`, a read-back verification banner | **Closed** in the TypeScript, React Native, Python, C#, Java and Android apps, with Read from device in each; the Swift and Flutter apps are still to do it (DEV-1542): a hex view with the bytes that differ from the sensor's marked, Save .bin, Load .bin (a file of another length refused; loaded in place of the edit, written only by Write, which asks), and after a write the configuration read back and compared, apart from the bytes the firmware rewrites, which the library lists (`configRewrittenRanges`: the MAC and the configuration-file flag's bit; C ABI 34 over Bluetooth, 36 over the dock) |
| 27 | A Shimmer3's low-noise accelerometer still on the pre-2025 default (offset 2253, sensitivity 92) | **Closed**: the library's warning (`calibrationWarnings`; C ABI 30 over Bluetooth, 36 over the dock), once per connection in the log and a toast, and on the calibration card; the values are shown and used as stored |
| 32a | An SD download that the unit's dropped link ended: the library's line said twice, the file not named, and Resume dead after the automatic reconnect (the card's listing is gone with the session) | **Closed** (DEV-1542): the library's line once, then one naming the file and the bytes held, and saying the unit dropped the link while reading it (a damaged card or file can do this: the firmware drops the link when a card read stalls); Resume needs the run, not the listing. The recorded sensor cannot finish a resumed read (it answers from the start of a file), so the end of a resumed download is **Unverified** |
| 35 | The Bluetooth module's update: capture-web offers one bundled, checked image, only to an older module; this app takes any `.bin` the person picks | **Open**: decide the customer model first |
| 43 | A Shimmer3R's high-g accelerometer and second magnetometer | **Closed** (DEV-1542): decoded by the core (`src/logandstream/model.rs`, `Accel_HighG_*` and `Mag_Alt_*`, for a board that carries them), and the plot gives each its own panel ("High-g accelerometer", "Second magnetometer"). The recorded sensor's board has neither, so the panels are tested in Node on the channel names only; never seen drawn |
| 42 | CI that publishes the page | **Open** |

**Nice to have**

| Row | Difference | State |
|---|---|---|
| 3 | A connection strip with one link pill | **Closed** (DEV-1542): a strip slides in while the Sensor link card is out of view, with the link pill, the name, the battery, what the sensor is doing and a reconnect under way, mirrored from the fields above; Disconnect reads Cancel while connecting or reconnecting, as before (the strip itself has no button, as shimmer-capture-web's has none) |
| 4 | The raw TX/RX byte log (a transport tap) | **Closed** in the TypeScript binding and app (DEV-1542): `tapLink` (`typescript/src/linkTap.ts`) wraps any `Link` and reports each chunk written and read with its time, off until enabled; `RawByteLines` makes the hex lines (streaming frames counted, not printed, unless asked; a cap on lines a second); the page lists them in the event log under a **Log raw bytes** tick, picked out by the log's TX / RX filter, with the log's own copy and download. The other bindings have no tap |
| 5 | The link's checksum mode and its failed frames | **Closed**: `ShimmerSession.setCrcMode`, `crcMode`, `crcFailures`; a pill and a selector |
| 9, 10 | The battery: a selector, a refresh button, volts and percent; Refresh for the battery, status and clock | **Closed**: the library still reads every 60 s; the selector adds a read of the page's own |
| 15 | Pause the plot | **Closed** |
| 19 | A toast when a recording's file stops taking writes | **Closed** (30 s, and the recording ends) |
| 26 | The calibration dump saved and loaded as a file | **Closed** in the TypeScript app (DEV-1542): Save and Load of a JSON calibration file (each calibration's offset, sensitivity and alignment, loaded onto the card and written only by Write, which asks), and, since C ABI 26 (`calibrationDump`, `writeCalibrationDump`), Save the dump as capture-web's raw `.bin` and Load one: a loaded dump is only held, its length checked against its own first two bytes, and Write the dump asks the same question as a calibration write, then the library reads it back. Not in the other apps yet |
| 28 | A calibration summary logged at stream start | **Done** in the TypeScript app: one line at each stream start, per group the stream carries; and since DEV-1542 the stream clock line: what the time axis is anchored to, from the library's `timeline` (C ABI 32, `RealTime` channel): this host's clock, set from the first packet, until the sensor's clock has been read, then the sensor's own real-time clock (shimmer-capture-web's `rwc-aligned` exact to the tick on a Shimmer3R, `rwc-estimated` within half the read's round trip on a Shimmer3). The page reads the clock before each session's first stream, so the recording's `Timestamp_Unix_CAL` is the sensor's clock |
| 31 | Why SD logging would not start: docked, USB power, no card, a card error, logging off in the configuration | **Closed**: from the sensor's own status and stored configuration, shown beside the log buttons and after a start that did not log |
| 32 | The SD download's destination folder remembered | **Done** in the TypeScript app: the folder handle is kept in IndexedDB, write access asked again at the download click, "Choose folder…" changes it |
| 33 | Why a Shimmer3 or an older firmware cannot transfer SD files, one sentence per cause | **Closed** (DEV-1542): `sdTransferRefusal` in `typescript/src/capture.ts` has shimmer-capture-web's wording; the rule is the library's (`Protocol::sd_refusal`), kept in step by a test; said in the log at connect and beside the card's held buttons. The C ABI gives no query for the library's own refusal, so the page repeats its thresholds: a host-core gap (an `sd_refusal` call) if they ever change |
| 40 | Upload a CSV to the cloud | Not in shimmer-capture-web's `main` either |

**Decided**

- **Row 17, the CSV's file name.** shimmer-capture-web names every file `Shimmer3R_<MAC>_<time>.csv`,
  a Shimmer3's included. These apps name the platform as the device's identity gives it
  (`Shimmer3R_`, `Shimmer3_`), which is the same for a Shimmer3R. A script that reads
  `Shimmer3R_*.csv` will not find a Shimmer3's file here: match `Shimmer3*_*.csv`.
- Decided 2026-11-03 (the design note of #47, since folded into the pages in `docs/`): the recording is
  shimmer-capture-web's (its columns and their units, CRLF), in every app; where the Java driver has
  no such feature, the firmware's specification is the reference; multi-slot docks (Base6, Base15)
  were out of scope, and were brought back in on 2026-11-05 (`A multi-slot base`, above).

What the library does that no app does yet, besides: importing the SD card's files as recordings
(`SdDataFile`, which the apps use only to verify a download; and `SdSession`, a session's files read
as one, C ABI 19); showing the factory test's report test by test (`FactoryTestReport`, C ABI 19:
each test's verdict, values and text, and the tests that failed), where the apps show the report as
the device printed it; and a Verisense, which no app connects to yet: its session,
its firmware update, its calibration blob and its factory test report (`VerisenseSession`,
`VerisenseDfu`, `VerisenseCalibration`, `FactoryTestReport`, C ABI 20); and C ABI 21's other small
commands: the calibration dump applied again (`update_calibration_dump`), memory read and written by
address, the dock's clock set time, board identity and bootloader entry, and a Shimmer3 before
LogAndStream v0.5.4 configured by its settings' own commands (`configure`). Streaming and logging
together, the link's checksum mode and the SR number are in the TypeScript app since DEV-1542 (the
SR number on `?factory=1`); the other apps were not checked for them.
