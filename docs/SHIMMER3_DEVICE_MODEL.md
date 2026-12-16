# Shimmer3 and Shimmer3R: the device model

What the library knows about a Shimmer3 or Shimmer3R once it has the device's identity and
configuration: which channels a packet carries, how each one is calibrated, and how the values are
held to the Java driver's. The same model decodes a streamed packet, a docked device's
configuration and an SD data file's records, so a value comes out the same whichever way it
reached the host.

The byte layouts are the firmware's, and this page does not repeat them: see log-and-stream-common's
[streaming data format](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_STREAMING_DATA_FORMAT.md),
[calibration](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CALIBRATION.md) and
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md).
The code is `src/logandstream/model.rs` (identity, firmware rules, packet layout and decoding),
`src/logandstream/calibration.rs` (the inertial sensors' calibration, over the maths in
`src/common/kinematic.rs`) and `src/logandstream/sensors.rs` (the other sensors'
conversions).

## The channels decoded

The model decodes:

- the timestamp;
- low-noise and wide-range accel, gyro (with its on-the-fly offset recalibration) and mag;
- battery;
- the ADCs, each named for the PPG, resistance amplifier or skin temperature probe on it;
- ExG, named for the chips' mode, with ECG LL-LA;
- GSR: range, skin resistance and skin conductance;
- the bridge amplifier;
- pressure and temperature: BMP180 (with its oversampling), BMP280, BMP390 and BMP581;
- the channels the Java driver adds to every packet: battery %, reception rate and system
  timestamps.

It does so for these sensors:

| Device | Sensors |
|---|---|
| Shimmer3R | LSM6DSV, LIS2DW12 and LIS2MDL, with the ADXL371 high-g accel and the LIS3MDL second mag |
| Shimmer3, newer sensors | KXTC9-2050, MPU9250 and LSM303AHTR |
| Shimmer3, earlier sensors | KXRB5-2042, MPU9150 and LSM303DLHC |
| Shimmer3, alternative accel and mag | The MPU9x50's or ICM-20948's own, raw only as the Java driver gives them |

The model also decodes a Shimmer3R's sound level (0x38, DEV-1413), which the firmware has and the
Java driver does not ([the sound level](SHIMMER3_EVENTS_AND_AUDIO.md#the-sound-level)).

A channel ID the Java driver does not know is only sized, so the packet layout stays right. As the
Java driver does, a Shimmer3R decodes the high-g accel and second mag even on a board that does not
carry them, at their default calibrations.

## Checked against the Java driver

Checked against the Java driver, every value to the last bit:

- **The 16 Java protocol tests**, ported (`tests/logandstream/javapc_*.rs`).
- **Two recorded sessions**, a Shimmer3R and a Shimmer3 whose stream has gaps, replayed through
  the whole state machine, also split one byte at a time, or corrupted. The channel list is the
  Java export's, column for column, and every value of every sample equals the Java decoder's (493
  and 414 samples).
- **Calibration the recordings never exercise:** a crafted Shimmer3R calibration dump, and four
  Shimmer3 cases: each sensor generation at its defaults and with a dump, the newer one's BMP280 at
  its default coefficients.
- **Two long SD recordings**, every channel raw and calibrated, against the database ConsensysPRO
  v2.2.11 imported each into. Both cross a timestamp wrap, with the gyro's on-the-fly calibration
  on.
  - A Shimmer3R: 13 minutes, every inertial sensor at a range other than its default, GSR, PPG,
    BMP390; 38,954 records.
  - A Shimmer3: 15 minutes at 102.4 Hz, its clock never set, inertial sensors, battery, GSR, PPG,
    BMP280; 93,994 records, with four gaps where the firmware dropped samples.
- **Three short SD data files**, a Shimmer3 GSR+, a Shimmer3R GSR+ with BMP390 and a Shimmer3R ExG
  in test signal mode: all 9,983 records, every channel of their Consensys exports. The exports
  predate DEV-1070 and DEV-1095, so six GSR samples and the real-time clock are checked against
  those rules as they are now.
- **The channels decoded last** (DEV-1339, and the Shimmer3's alternative accel and mag, DEV-1451),
  against the Java driver's buildMsg, streamed and from SD data files. That is 42 cases and 630
  packets, with every range of the second mag and every BMP180 oversampling
  (`tests/data/java_sensor_decode.txt`, made by `tools/java-reference`).

The wide-range accel, ADC, ExG, GSR and BMP390 decoders have so far been checked only through SD
data files, and the BMP280 through them and the Shimmer3 cases above. A streamed recording with
those sensors would also check the Bluetooth configuration path: InfoMem (the configuration
memory), the inquiry (the reply that lists the channels) and the coefficients reply.

### Java driver quirks kept

Three things the Java driver does are kept, so that the values match:

- **Math.pow's single rounding** in the battery fit.
- **The LSM303DLHC quirk.** The driver decodes that mag with its range-1 calibration, whatever
  range is configured, because `SensorLSM303DLHC.setLSM303MagRange` updates the wide-range accel's
  calibration in use instead.
- **A Shimmer3 SD header's BMP180 coefficients never written** (all 0xFF) are read as
  coefficients. `ShimmerSDLog` passes them on with two zero bytes after them, so the check for a
  blank block does not see one.

## The device's calibrations

`calibration_count` lists every inertial calibration the device has, one per sensor and range, by
the calibration dump's sensor ID, then range. They are what the handshake read (the dump, and the
configuration's blocks for the ranges in use), over each sensor's defaults. Each one has:

- **its sensor ID and range**, as `write_calibration` takes them;
- **its sensor**, as the configuration names it (`gyro`);
- **its range**, as the configuration's range setting labels it (`+/- 250dps`);
- **`calibration_values`:** the calibration in force (each part the device's where it gave it,
  else the default) and the defaults, whether all of the device's own is in force, where it was
  read, and when it was calibrated.

They are the model's own, which decodes to the Java driver's output to the bit.
`tests/logandstream/calibration_read.rs` holds them to the model, and the `calibrations_read` trace
holds every binding to them.

*Added in C ABI 13 (DEV-1134). Not yet run on a device.*

### Calibration warnings

`calibration_warning_count` says what to tell a person about the device's calibrations: each
warning's key and message, for a connection and for an SD data file's header. Over the dock,
`dock_calibration_warning_*` does the same (C ABI 36). An SD session does not carry the calls yet.

Today there is one warning, `stale_ln_accel_default`. It is for a Shimmer3 whose own low-noise
accel calibration is the pre-2025 default record (offset 2253, sensitivity 92, the Kionix
alignment). LogAndStream wrote that record before DEV-4 (February 2025), and it reads about 17 %
high on every Shimmer3.

The rule is the Java driver's (SensorKionixAccel). The values alone decide it, and only a record
read from the device counts. The record stays in force, so decoded values are unchanged and a host
only warns.

The recorded Shimmer3 (3E36) holds the record in its calibration dump, and its SD recording in its
header. Both are warned of (`tests/logandstream/calibration_warnings.rs`, three traces). Its
configuration's low-noise accel block holds the same record, so it is warned of over the dock too
(`tests/logandstream/dock.rs`, one trace).

*Added in C ABI 30 (DEV-1527); over the dock in C ABI 36.*

## Pressure coefficients the firmware will not serve

If the firmware will not give the pressure sensor's coefficients, the handshake goes on without
them.

LogAndStream_Shimmer3R v1.01.006 refuses GET_PRESSURE_CALIBRATION_COEFFICIENTS (a NACK) on a board
with a BMP581. Like the Java driver, the handshake does not send it there when the SR-number rule,
which knows the BMP581 boards by their SR number, finds one. A board the rule does not know is
asked.

- **A NACK** is taken as the answer straight away.
- **No answer at all** ends after the usual 2 s. This includes the BMP180's and BMP280's commands
  on a Shimmer3 before version code 9.

Either way, a DISCARDED event (for information only) says that pressure and temperature stream raw
only. Their calibrated values are NaN for a BMP180, BMP280 or BMP390, rather than compensated with
a BMP180's or BMP280's defaults or an earlier link's coefficients
(`DeviceModel::pressure_coefficients_unserved`). A BMP581 compensates on-chip and is calibrated all
the same.

The Java driver drops the link instead, as it does for any command not answered while connecting
(`NUMBER_OF_TX_RETRIES_LIMIT` 0).

*DEV-1614. Checked on scripted devices and the recorded Shimmer3R's handshake
(`tests/logandstream/pressure_coefficients_unserved.rs`; traces `pressure_raw_only_*`). Not yet run
on a unit that refuses it.*
