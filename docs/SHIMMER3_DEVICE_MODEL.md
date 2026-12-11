# Shimmer3 and Shimmer3R: the device model

What the library knows about a Shimmer3 or Shimmer3R once it has the device's identity and
configuration: which channels a packet carries, how each one is calibrated, and how its values are
held to the Java driver's. The same model decodes a streamed packet, a docked device's
configuration and an SD data file's records, so a value comes out the same whichever way it
reached the host.

The byte layouts are the firmware's, and this page does not repeat them:
log-and-stream-common's [streaming data format](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_STREAMING_DATA_FORMAT.md),
[calibration](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CALIBRATION.md) and
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md). The code is `src/model.rs`
(identity, firmware rules, packet layout, decoding), `src/calibration.rs` (the inertial sensors)
and `src/sensors.rs` (the other sensors' conversions).

## The channels decoded

Decoded: the timestamp, low-noise and wide-range accel, gyro (with its on-the-fly offset
recalibration), mag, battery, the ADCs (named for the PPG, resistance amplifier or skin temperature
probe on them), ExG (named for the chips' mode, with ECG LL-LA), GSR (range, skin resistance, skin
conductance), the bridge amplifier, pressure and temperature (BMP180 with its oversampling, BMP280,
BMP390, BMP581), and the channels the Java adds to every packet (battery %, reception rate, system
timestamps), for the Shimmer3R (LSM6DSV, LIS2DW12, LIS2MDL, and the ADXL371 high-g accel and
LIS3MDL second mag) and both Shimmer3 sensor generations (KXTC9-2050, MPU9250, LSM303AHTR;
KXRB5-2042, MPU9150, LSM303DLHC; and the alternative accel and mag, the MPU9x50's or ICM-20948's
own, raw only as the Java gives them). A Shimmer3R's sound level (0x38, DEV-1413), which the
firmware has and the Java does not, is decoded too ([the sound level](SHIMMER3_EVENTS_AND_AUDIO.md#the-sound-level)). A channel ID the Java does not know is
only sized, so the packet layout stays right. As the Java does, a Shimmer3R decodes the high-g
accel and second mag even on a board that does not carry them, at their default calibrations. The
channels decoded last (DEV-1339, and the Shimmer3's alternative accel and mag, DEV-1451) are
checked against the Java driver's buildMsg, streamed and from SD data files, every value to the
last bit: 42 cases, 630 packets, every range of the second mag and every BMP180 oversampling
(`tests/data/java_sensor_decode.txt`, made by `tools/java-reference`).

## Checked against the Java driver

Checked against the Java driver, every value to the last bit:

- the 15 Java protocol tests, ported;
- two recorded sessions (a Shimmer3R, and a Shimmer3 whose stream has gaps) replayed through the
  whole state machine: the channel list is the Java export's, column for column, and every value
  of every sample equals the Java decoder's (493 and 414 samples); also split one byte at a time,
  or corrupted;
- calibration the recordings never exercise: a crafted Shimmer3R calibration dump, and four
  Shimmer3 cases (each sensor generation at its defaults and with a dump, the newer one's BMP280
  at its default coefficients);
- two long SD recordings, every channel raw and calibrated against the database ConsensysPRO
  v2.2.11 imported each into: a Shimmer3R (13 minutes, every inertial sensor at a range other than
  its default, GSR, PPG, BMP390; 38,954 records) and a Shimmer3 (15 minutes at 102.4 Hz, its clock
  never set, inertial sensors, battery, GSR, PPG, BMP280; 93,994 records, with four gaps where the
  firmware dropped samples). Both cross a timestamp wrap, with the gyro's on-the-fly calibration on;
- three short SD data files (a Shimmer3 GSR+, a Shimmer3R GSR+ with BMP390, a Shimmer3R ExG in
  test signal mode): all 9,983 records, every channel of their Consensys exports. The exports
  predate DEV-1070 and DEV-1095, so six GSR samples and the real-time clock are checked against
  those rules as they are now.

The wide-range accel, ADC, ExG, GSR and BMP390 decoders have so far been checked only through SD
data files, and the BMP280 through them and the Shimmer3 cases above; a streamed recording with
those sensors would check the Bluetooth configuration path (InfoMem, the inquiry, the coefficients
reply) as well.

## What the Java driver does that is kept, so the values match

Three things the Java does are kept so that the values match: Math.pow's single rounding in the
battery fit; the LSM303DLHC quirk (the driver decodes that mag with its range-1 calibration
whatever range is configured, because `SensorLSM303DLHC.setLSM303MagRange` updates the wide-range
accel's calibration in use instead); and a Shimmer3 SD header's BMP180 coefficients never written
(all 0xFF) read as coefficients, as `ShimmerSDLog` passes them on with two zero bytes after them, so
that the check for a blank block does not see one.

## The device's calibrations

**The device's calibrations** (DEV-1134, C ABI 13): `calibration_count` lists every inertial
calibration the device has, one per sensor and range, by the calibration dump's sensor ID then
range, as the handshake read them (the dump, and the configuration's blocks for the ranges in use)
over each sensor's defaults; and for each, its sensor ID and range as `write_calibration` takes
them, its sensor as the configuration names it (`gyro`), its range as the configuration's range
setting labels it (`+/- 250dps`), and `calibration_values`: the calibration in force (each part the
device's where it gave it, else the default) and the defaults, whether all of the device's own is
in force, where it was read and when it was calibrated. They are the model's own, which decodes
to the Java driver's output to the bit; `tests/calibration_read.rs` holds them to it, and the
`calibrations_read` trace to every binding.
Not yet run on a device.

## Calibration warnings

**What to tell a person about them** (DEV-1527, C ABI 30): `calibration_warning_count`, with each
warning's key and message, for a connection and for an SD data file's header. Today there is one,
`stale_ln_accel_default`: a Shimmer3 whose own low-noise accel calibration is the pre-2025 default
record (offset 2253, sensitivity 92, the Kionix alignment), which LogAndStream wrote before DEV-4
(February 2025) and which reads about 17 % high on every Shimmer3. The rule is the Java driver's
(SensorKionixAccel): values alone decide it, only a record read from the device counts, and the
record stays in force, so decoded values are unchanged and a host only warns. The recorded Shimmer3
(3E36) holds it in its calibration dump, and its SD recording in its header; both are warned of
(`tests/calibration_warnings.rs`, three traces). Its configuration's low-noise accel block holds the
same record, so over the dock (C ABI 36, `dock_calibration_warning_*`) it is warned of too
(`tests/dock.rs`, one trace). An SD session does not carry the calls yet.

## A firmware that will not serve the pressure sensor's coefficients

**A firmware that will not serve the pressure sensor's coefficients** (DEV-1614): the handshake
goes on without them. LogAndStream_Shimmer3R v1.01.006 refuses GET_PRESSURE_CALIBRATION_COEFFICIENTS
(a NACK) on a board with a BMP581. The handshake does not ask it there when the SR-number rule
finds one, as the Java driver does not, but a board the rule does not know is asked. A NACK to it
is taken as the answer straight away, and no answer at all ends after the usual 2 s, the BMP180's
and BMP280's commands on a Shimmer3 before version code 9 included. Either way a DISCARDED event
says that pressure and temperature stream raw only, and their calibrated values are NaN for a
BMP180, BMP280 or BMP390, rather than compensated with a BMP180's or BMP280's defaults or an
earlier link's coefficients (`DeviceModel::pressure_coefficients_unserved`). A BMP581 compensates
on-chip and is calibrated all the same. The Java driver drops the link instead, as it does for any
command not answered while connecting (`NUMBER_OF_TX_RETRIES_LIMIT` 0). Checked on scripted
devices and the recorded Shimmer3R's handshake (`tests/pressure_coefficients_unserved.rs`, the
traces `pressure_raw_only_*`); not yet run on a unit that refuses it.
