//! A Shimmer3's and Shimmer3R's inertial sensor calibration, as the Java driver computes it, over
//! the maths in `common::kinematic`: the calibrations a host reads, the stale defaults the driver
//! warns of, and the gyro on-the-fly offset calibration with Apache Commons Math 2.2's mean and
//! standard deviation.
//!
//! The write side too (DEV-1256): a calibration set as the driver sets one (setCurrentValues), the
//! 21-byte record it generates from it (generateCalParamByteArray), the calibration dump it writes
//! (ShimmerDevice.calibByteDumpGenerate, `CalibrationDump`), and a calibration set into the
//! configuration bytes' calibration block (`Configuration::set_calibration`).

use crate::common::kinematic::{
    decode_record, encode_record, KinematicCalibration, Matrix, FILE_DUMP, USER_MODIFIED,
};
use crate::common::time::rtc_ticks_from_ms;
use crate::logandstream::configure::{self, Configuration};
use crate::logandstream::model::{default_calibrations, DeviceModel, Imu, SENSOR_LSM303_MAG};

/// One of a device's calibrations as a host shows it (ABI 13): what `KinematicCalibration` holds,
/// with the sensor and range named as the configuration names them.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationView {
    /// The calibration dump's sensor ID, as `write_calibration` takes it.
    pub sensor_id: u16,
    pub range: u8,
    /// The sensor's name, as the configuration's sensors name it ("accel_ln", "gyro", ...).
    pub sensor_key: &'static str,
    /// The range's label, as the configuration's range setting labels it ("+/- 250dps").
    pub range_label: String,
    /// The calibration in force, then the defaults: each the offset, the sensitivity (its
    /// diagonal) and the alignment (row by row), `write_calibration`'s order.
    pub in_force: [f64; 15],
    pub defaults: [f64; 15],
    /// Whether the device's own calibration is in force: all three of its parts read from the
    /// device. Each part falls back to its default on its own, as in the Java.
    pub own: bool,
    /// Where it was read from (`SD_HEADER`, `INFOMEM`, `RADIO_DUMP`; `UNKNOWN` for none).
    pub source: u8,
    /// When it was calibrated, in milliseconds since the epoch, as a calibration dump dates it; 0
    /// if undated.
    pub calib_time_ms: i64,
}

fn flatten(offset: [f64; 3], sensitivity: &Matrix, alignment: &Matrix) -> [f64; 15] {
    let mut v = [0.0; 15];
    v[..3].copy_from_slice(&offset);
    for i in 0..3 {
        v[3 + i] = sensitivity[i][i];
    }
    for (i, row) in alignment.iter().enumerate() {
        v[6 + 3 * i..9 + 3 * i].copy_from_slice(row);
    }
    v
}

/// The configuration's sensor, and its range setting, that a calibration's sensor ID belongs to.
fn sensor_of(sensor_id: u16) -> (&'static str, &'static str) {
    use crate::logandstream::model::*;
    match sensor_id {
        SENSOR_ANALOG_ACCEL | SENSOR_LSM6DSV_ACCEL_LN => ("accel_ln", "accel_ln_range"),
        SENSOR_MPU9X50_GYRO | SENSOR_LSM6DSV_GYRO => ("gyro", "gyro_range"),
        SENSOR_LSM303_ACCEL | SENSOR_LIS2DW12_ACCEL_WR => ("accel_wr", "wr_accel_range"),
        SENSOR_LSM303_MAG | SENSOR_LIS2MDL_MAG => ("mag", "mag_range"),
        SENSOR_ADXL371_ACCEL_HIGHG => ("alt_accel", "alt_accel_range"),
        SENSOR_LIS3MDL_MAG_ALT => ("alt_mag", "alt_mag_range"),
        _ => ("", ""),
    }
}

impl DeviceModel {
    /// Every calibration the device has, by sensor ID then range, as the calibration dump orders
    /// them: what the handshake read (its calibration dump, and its configuration's blocks for the
    /// ranges in use) over each sensor's defaults. A range is labelled as the configuration's range
    /// setting labels it; a sensor with one range and no such setting (the Shimmer3's analog accel)
    /// as "± 2g".
    pub fn calibration_views(&self) -> Vec<CalibrationView> {
        let settings = Configuration::of(self).map(|c| c.settings()).unwrap_or_default();
        let mut calibrations = self.calibrations.clone();
        calibrations.sort_by_key(|(key, _)| *key);
        calibrations
            .into_iter()
            .map(|((sensor_id, range), c)| {
                let (sensor_key, range_setting) = sensor_of(sensor_id);
                let range_label = settings
                    .iter()
                    .find(|s| s.key == range_setting)
                    .and_then(|s| s.options.iter().find(|(v, _)| *v == i64::from(range)))
                    .map_or_else(
                        || {
                            if sensor_id == crate::logandstream::model::SENSOR_ANALOG_ACCEL {
                                "± 2g".to_string()
                            } else {
                                format!("range {}", range)
                            }
                        },
                        |(_, label)| label.to_string(),
                    );
                let own = c.current_offset.is_some()
                    && c.current_sensitivity.is_some()
                    && c.current_alignment.is_some();
                CalibrationView {
                    sensor_id,
                    range,
                    sensor_key,
                    range_label,
                    in_force: flatten(
                        c.current_offset.unwrap_or(c.default_offset),
                        &c.current_sensitivity.unwrap_or(c.default_sensitivity),
                        &c.current_alignment.unwrap_or(c.default_alignment),
                    ),
                    defaults: flatten(
                        c.default_offset,
                        &c.default_sensitivity,
                        &c.default_alignment,
                    ),
                    own,
                    source: c.source,
                    calib_time_ms: c.calib_time_ms,
                }
            })
            .collect()
    }

    /// What a host should tell a person about the calibrations the device holds (C ABI 30), in a
    /// fixed order: today only `CalibrationWarning::StaleLnAccelDefault`, a Shimmer3 whose own
    /// low-noise accel calibration is the pre-2025 default. The record stays in force, so decoded
    /// values are unchanged: this only says so. Found afresh from what was read (the calibration
    /// dump, the configuration's blocks, or an SD file's header), so none before the handshake.
    pub fn calibration_warnings(&self) -> Vec<CalibrationWarning> {
        use crate::logandstream::model::SENSOR_ANALOG_ACCEL;
        if !matches!(self.imu, Imu::Shimmer3 | Imu::Shimmer3NewImu) {
            return Vec::new();
        }
        let stale = self.calibrations.iter().any(|((sensor_id, _), c)| {
            *sensor_id == SENSOR_ANALOG_ACCEL
                && match (c.current_offset, c.current_sensitivity, c.current_alignment) {
                    (Some(offset), Some(sensitivity), Some(alignment)) => {
                        is_stale_kxtc9_default(&offset, &sensitivity, &alignment)
                    }
                    // A part not read from the device is its default, not the unit's record.
                    _ => false,
                }
        });
        if stale {
            vec![CalibrationWarning::StaleLnAccelDefault]
        } else {
            Vec::new()
        }
    }
}

// --- The pre-2025 KXTC9-2050 default record (DEV-1527) ------------------------------------------
//
// LogAndStream before log-and-stream-common 8dce5c2 (DEV-4, February 2025) wrote the KXTC9-2050's
// figures at 3.3 V into a new-IMU Shimmer3's own low-noise accel calibration record
// (ShimCalib_setDefaultKionixCalib). Every Shimmer3 runs the part from the 3.0 V rail that is also
// the ADC's reference, where it reads 2047 at zero g and 83 counts per m/s² (the defaults here,
// `model::default_calibrations`), so a unit first set up then reads gravity about 17 % high. The
// rule, as the Java driver has it (SensorKionixAccel.isStaleKxtc9DefaultCalibration), is to warn,
// never to substitute: applying 2047/83 in its place would change a customer's calibrated output
// after nothing more than an update.

/// The offset the firmware wrote, per axis.
pub const STALE_KXTC9_DEFAULT_OFFSET: f64 = 2253.0;
/// The sensitivity the firmware wrote, per axis.
pub const STALE_KXTC9_DEFAULT_SENSITIVITY: f64 = 92.0;
/// The Kionix low-noise accel's default alignment, which the stale record carries.
const KIONIX_LN_ACCEL_DEFAULT_ALIGNMENT: Matrix =
    [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];

/// What a host says, once a connection or an SD file, when it finds the record: the Java driver's
/// words (SensorKionixAccel.STALE_LN_ACCEL_DEFAULT_WARNING).
pub const STALE_LN_ACCEL_DEFAULT_WARNING: &str = "This sensor's low-noise accelerometer still has \
the pre-2025 default calibration (offset 2253, sensitivity 92), which reads about 17 % high on a \
Shimmer3. Raw data is unaffected. Recalibrate the low-noise accelerometer in Consensys to correct \
it.";

/// Something about a calibration the device holds that a host should tell a person about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationWarning {
    /// A Shimmer3's own low-noise accel calibration is the pre-2025 KXTC9-2050 default record.
    StaleLnAccelDefault,
}

impl CalibrationWarning {
    /// A stable key, for a host to tell warnings apart without reading their text.
    pub fn key(self) -> &'static str {
        match self {
            CalibrationWarning::StaleLnAccelDefault => "stale_ln_accel_default",
        }
    }

    /// What to tell a person.
    pub fn message(self) -> &'static str {
        match self {
            CalibrationWarning::StaleLnAccelDefault => STALE_LN_ACCEL_DEFAULT_WARNING,
        }
    }
}

/// Whether a low-noise accel calibration is exactly the pre-2025 KXTC9-2050 default record: offset
/// 2253 and sensitivity 92 on every axis, with the Kionix default alignment. Values alone decide
/// it, as in the Java driver: the firmware wrote the record with no date, but a host that wrote the old
/// defaults back to a unit stored the same values with one, and either way they are wrong for the
/// hardware. A real calibration does not land on exactly these numbers.
pub fn is_stale_kxtc9_default(offset: &[f64; 3], sensitivity: &Matrix, alignment: &Matrix) -> bool {
    (0..3).all(|i| {
        offset[i] == STALE_KXTC9_DEFAULT_OFFSET
            && sensitivity[i][i] == STALE_KXTC9_DEFAULT_SENSITIVITY
    }) && *alignment == KIONIX_LN_ACCEL_DEFAULT_ALIGNMENT
}

fn no_calibration(sensor_id: u16, range: u8) -> String {
    format!(
        "the device has no calibration for sensor {} at range {}",
        sensor_id, range
    )
}

/// A device's calibrations under edit, for its calibration dump: every sensor and range it has a
/// calibration for, as its model holds them (what the handshake read from its dump and its
/// configuration bytes, over each sensor's defaults). Changes chain, and `bytes` is the dump to
/// write (LogAndStreamProtocol::write_calibration_dump).
///
/// The Java driver regenerates the whole dump from its model when it writes one
/// (ShimmerDevice.calibByteDumpGenerate), and so does this: a calibration never read goes in at
/// its defaults, and each record's time goes through the driver's milliseconds, which can move it
/// back by up to 32 ticks.
///
/// Unlike the driver's, it keeps the records the device's dump held for a sensor or range the
/// device has no calibration for, byte for byte. The firmware takes a dump written whole, so a
/// record left out would be gone from the unit: a Shimmer3's alternative accelerometer's and mag's
/// (sensors 33 and 34), say, or a Shimmer3R's high-g accelerometer's and second mag's (40 and 41)
/// where its board is taken not to carry them.
#[derive(Debug, Clone)]
pub struct CalibrationDump {
    /// ShimmerVerObject.generateVersionByteArrayNew: the hardware version, firmware identifier
    /// and major version, 2 bytes each LSB first, then the minor and internal versions.
    version: [u8; 8],
    /// By sensor ID, then range, as the driver's TreeMaps order them.
    calibrations: Vec<((u16, u8), KinematicCalibration)>,
    /// The records the device's dump held that are none of `calibrations`, as it held them.
    kept: Vec<CalibrationFileRecord>,
}

/// Keeps a dump's record that the device has no calibration for, in place of one kept for the same
/// sensor and range.
pub(crate) fn keep_record(kept: &mut Vec<CalibrationFileRecord>, record: CalibrationFileRecord) {
    kept.retain(|k| (k.sensor_id, k.range) != (record.sensor_id, record.range));
    kept.push(record);
}

impl CalibrationDump {
    /// The calibrations of a device's model, a connected device's as its handshake read them, with
    /// the records its dump held besides.
    pub fn of(model: &DeviceModel) -> Self {
        Self::with(model, model.calibrations.clone(), model.kept_records.clone())
    }

    /// A device's dump holding these calibrations, and these records as they are.
    fn with(
        device: &DeviceModel,
        mut calibrations: Vec<((u16, u8), KinematicCalibration)>,
        kept: Vec<CalibrationFileRecord>,
    ) -> Self {
        let [h0, h1] = u16::from(device.hardware_version).to_le_bytes();
        let [f0, f1] = device.firmware_identifier.to_le_bytes();
        let (major, minor, internal) = device.firmware_version;
        let [m0, m1] = major.to_le_bytes();
        calibrations.sort_by_key(|(key, _)| *key);
        CalibrationDump {
            version: [h0, h1, f0, f1, m0, m1, minor, internal],
            calibrations,
            kept,
        }
    }

    /// Sets a sensor's calibration at one range, as `KinematicCalibration::set_current` sets it.
    /// Refused for a sensor or range the device has no calibration for.
    pub fn set(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
    ) -> Result<(), String> {
        let (_, calibration) = self
            .calibrations
            .iter_mut()
            .find(|(key, _)| *key == (sensor_id, range))
            .ok_or_else(|| no_calibration(sensor_id, range))?;
        calibration.set_current(offset, sensitivity, alignment)
    }

    /// The dump, as calibByteDumpGenerate makes it: its length (2 bytes LSB first, not counting
    /// themselves) and the version, then for each sensor and range its sensor ID (2 bytes LSB
    /// first), range, record length and calibration time (8 bytes of 32768 Hz ticks, LSB first),
    /// and its 21-byte record (CalibDetails.generateCalibDump). The records kept as they are take
    /// their places by sensor and range among them.
    pub fn bytes(&self) -> Vec<u8> {
        let v = self.version;
        let mut file = CalibrationFile::new(
            u16::from_le_bytes([v[0], v[1]]),
            u16::from_le_bytes([v[2], v[3]]),
            u16::from_le_bytes([v[4], v[5]]),
            v[6],
            v[7],
        );
        file.records = self
            .calibrations
            .iter()
            .map(|((sensor_id, range), calibration)| CalibrationFileRecord {
                sensor_id: *sensor_id,
                range: *range,
                time: rtc_ticks_from_ms(calibration.calib_time_ms),
                bytes: calibration.record().to_vec(),
            })
            .chain(self.kept.iter().cloned())
            .collect();
        file.records.sort_by_key(|r| (r.sensor_id, r.range));
        file.bytes()
    }
}

impl Configuration {
    /// Sets a sensor's calibration in the configuration bytes, as the Java driver writes it there:
    /// each inertial sensor's calibration block holds the calibration of the range in use (each
    /// sensor class's configBytesGenerate), so that range's is the only one the bytes can take;
    /// the others are the calibration dump's alone (`CalibrationDump`). The calibration is set as
    /// `KinematicCalibration::set_current` sets it, and the 21 bytes of its block are all that
    /// change. It keeps the time it was calibrated, as the Java's setCurrentValues does. Refused
    /// for a sensor or range the device has no calibration for, or a range not in use.
    ///
    /// A Shimmer3 LSM303DLHC's mag block takes the calibration of the mag range set, where the
    /// firmware files it (`filed_blocks`). The Java driver writes range 1's there whatever range
    /// is set, which the firmware then files as the range set's.
    ///
    /// The firmware keeps the two in step: a configuration written from its start makes it
    /// rebuild its calibration dump from the configuration, and a dump written makes it set the
    /// configuration's blocks from the dump.
    pub fn set_calibration(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
    ) -> Result<(), String> {
        if self.held(sensor_id, range).is_none() {
            return Err(no_calibration(sensor_id, range));
        }
        let blocks = self.filed_blocks();
        let Some(&(_, _, in_use)) = blocks.iter().find(|&&(_, id, _)| id == sensor_id) else {
            return Err(format!(
                "the configuration bytes hold no calibration for sensor {}",
                sensor_id
            ));
        };
        if in_use != range {
            return Err(format!(
                "the configuration bytes hold sensor {}'s calibration at range {}, the range in \
                 use; range {}'s is held in the calibration dump only",
                sensor_id, in_use, range
            ));
        }
        self.type_calibration(sensor_id, range, offset, sensitivity, alignment, None)
    }

    /// A model of the device as the edited bytes set it up: its ranges in use, and so which
    /// sensor and range each calibration block holds.
    fn model_of_the_bytes(&self) -> DeviceModel {
        let d = &self.device;
        let mut model = configure::device(
            d.hardware_version,
            d.firmware_identifier,
            d.firmware_version,
            d.expansion_board,
        );
        model.apply_config_bytes(&self.bytes);
        model
    }

    /// The configuration bytes' calibration blocks as the firmware files them: each one's offset,
    /// and the sensor and range whose calibration it holds, the range in use as the edited bytes
    /// set it. As the model's (`DeviceModel::calibration_blocks`), except a Shimmer3 LSM303DLHC's
    /// mag block. The model files that one under range 1, the range the Java driver decodes the
    /// mag with. The firmware files it under the mag range set (ShimCalib_configBytesToCalibDump,
    /// `configBytes->magRange`).
    pub(crate) fn filed_blocks(&self) -> Vec<(usize, u16, u8)> {
        let mut blocks = self.model_of_the_bytes().calibration_blocks();
        if self.device.imu == Imu::Shimmer3 {
            let set = self.lsm303dlhc_mag_range();
            for block in blocks.iter_mut().filter(|b| b.1 == SENSOR_LSM303_MAG) {
                block.2 = set;
            }
        }
        blocks
    }

    fn held(&self, sensor_id: u16, range: u8) -> Option<&KinematicCalibration> {
        self.calibrations
            .iter()
            .find(|(key, _)| *key == (sensor_id, range))
            .map(|(_, c)| c)
    }

    /// A calibration a person typed: held for its range as `USER_MODIFIED`, dated `time_ms` where
    /// given, and written into the sensor's block where that range is in use.
    fn type_calibration(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
        time_ms: Option<i64>,
    ) -> Result<(), String> {
        if time_ms.is_some_and(|t| t < 0) {
            return Err("a calibration time before 1970".into());
        }
        let block = self
            .filed_blocks()
            .into_iter()
            .find(|&(_, id, in_use)| id == sensor_id && in_use == range);
        let (_, held) = self
            .calibrations
            .iter_mut()
            .find(|(key, _)| *key == (sensor_id, range))
            .ok_or_else(|| no_calibration(sensor_id, range))?;
        held.set_current(offset, sensitivity, alignment)?;
        held.source = USER_MODIFIED;
        if let Some(t) = time_ms {
            held.calib_time_ms = t;
        }
        let record = held.record();
        if let Some((at, _, _)) = block {
            self.bytes[at..at + 21].copy_from_slice(&record);
        }
        Ok(())
    }
}

// --- The unit's calibrations, given by the host (DEV-1801) --------------------------------------
//
// A unit read over Bluetooth gives its calibration dump, and its configuration is edited with
// every range's calibration to hand (`Configuration::of`). A unit read through a dock or its USB
// port gives only its configuration bytes: the dock protocol has no calibration read. Its
// calibrations are in the file it keeps on its SD card, /Calibration/calib_<MAC>, a calibration
// dump byte for byte, which the host can read once the card is a drive (as Consensys does:
// AbstractDock.parseCalibDumpFile). These give that file's calibrations, or one a person typed, to
// the configuration, and give back the dump to write to the card.
//
// The firmware's rules they follow (log-and-stream-common, both platforms):
// - A configuration written through a dock is stored as it is; the calibration dump is not
//   touched (shimmer_dock_usart.c, UART_PROP_INFOMEM).
// - At undock, while not sensing, the card's file is read into the dump, and each sensor's
//   calibration for its range in use is then written from the dump into the configuration and the
//   SD header (LogAndStream_syncConfigAndCalibOnSd, ShimCalib_calibDumpToConfigBytesAndSdHeaderAll).
//   With no file, the file is written from the dump, which holds the unit's own records.
// - Unless a calibration was written over Bluetooth while the unit was docked
//   (ShimBt_updateCalibDumpFile sets the RAM calibration flag). Then undock writes the dump to the
//   file instead, and does not set the configuration from it.
// So, docked, the card's file is the unit's calibration: a calibration block written through a
// dock lasts only until undock, unless the file holds it too. Consensys reads the file at dock
// (AbstractDock.parseCalibDumpFile, FILE_DUMP, which outranks INFOMEM), so the configuration it
// writes carries the file's records in its blocks, and it writes the file after the configuration
// (AbstractDock.writeCalibFile). The library does the same: a file given puts its records in the
// blocks for the ranges in use, and the dump to write holds the file's records.

impl Configuration {
    /// Takes the unit's calibrations from a calibration dump the host read: the bytes of the SD
    /// card's /Calibration/calib_<MAC>, or a GET_CALIB_DUMP reply. Each record for a sensor and
    /// range the device has replaces what the configuration held for it, with its time, as
    /// Consensys takes a card's file (AbstractDock.parseCalibDumpFile, calibByteDumpParse with
    /// CALIB_READ_SOURCE.FILE_DUMP). A blank record and a short one are passed over, and so is one
    /// for a range a person typed a calibration for (`set_calibration_for_range`), which the file
    /// is older than. One for a sensor or range the device does not have is not taken, but is kept
    /// as it is for `calibration_dump`.
    ///
    /// Docked, the card's file is the unit's calibration: at undock the unit sets each block for a
    /// range in use from it. So the block for a range in use takes the file's record now, where
    /// the two differ (a block an earlier docked range change set to the range's default, say), as
    /// the configuration Consensys writes does; the bytes change nowhere else. A range change then
    /// writes the unit's own calibration for the new range. Gives how many records were taken: 0
    /// means the bytes were not this kind of device's calibration dump, changes nothing, and
    /// leaves no dump to write back.
    pub fn apply_calibration_dump(&mut self, dump: &[u8]) -> usize {
        let mut taken = Vec::new();
        let mut kept = self.kept_records.clone();
        for r in CalibrationFile::parse(dump).records {
            let key = (r.java_sensor_id(), r.range);
            let Some((_, c)) = self.calibrations.iter_mut().find(|(k, _)| *k == key) else {
                keep_record(&mut kept, r);
                continue;
            };
            if c.source == USER_MODIFIED || decode_record(&r.bytes, c.sensitivity_scale()).is_none()
            {
                continue;
            }
            c.parse_dump_record(r.time, &r.bytes, FILE_DUMP);
            taken.push(key);
        }
        for (at, sensor_id, range) in self.filed_blocks() {
            if !taken.contains(&(sensor_id, range)) {
                continue;
            }
            if let Some(record) = self.held(sensor_id, range).map(|c| c.record()) {
                self.bytes[at..at + 21].copy_from_slice(&record);
            }
        }
        if !taken.is_empty() {
            self.dump_given = true;
            self.kept_records = kept;
        }
        taken.len()
    }

    /// Sets the unit's calibration for a sensor at any of its ranges, as a person types one: set
    /// as `KinematicCalibration::set_current` sets it, dated `calib_time_ms` (milliseconds since
    /// 1970, the host's clock, as the firmware dates a calibration by its own when it files one),
    /// and held for the range. For the range in use the sensor's calibration block takes it too;
    /// for another range the bytes do not change, and a later change to that range writes it. A
    /// dump given later (`apply_calibration_dump`) leaves it as typed, and it is in
    /// `calibration_dump`.
    ///
    /// A Shimmer3 LSM303DLHC's mag block holds the mag range set's calibration, as the firmware
    /// files it. Refused for a sensor or range the device has no calibration for, a value that is
    /// not a number, or a time before 1970.
    pub fn set_calibration_for_range(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
        calib_time_ms: i64,
    ) -> Result<(), String> {
        self.type_calibration(
            sensor_id,
            range,
            offset,
            sensitivity,
            alignment,
            Some(calib_time_ms),
        )
    }

    /// The unit's calibration dump as the configuration now has it, for the host to write to the
    /// SD card's /Calibration/calib_<MAC> after a docked configuration write (the library touches
    /// no file system). None until the host has given the card's file (`apply_calibration_dump`):
    /// with no file, the unit writes one from its own dump at undock, and a dump of defaults
    /// written in its place would replace every record the file then left out.
    ///
    /// It holds every sensor and range the device has, as the configuration holds them: the
    /// file's records, the calibrations typed since, and for a record the file lacks, what the
    /// bytes held as read, else the default. Every block the configuration writes comes from what
    /// it holds (a range change, a typed calibration), so the blocks need no folding in. A block it
    /// did not write is the unit's, and at undock the file replaces it, so the file's record wins
    /// there. A record the file holds for a sensor or range the configuration has no calibration
    /// for is in it as the file held it, where the Java driver leaves it out
    /// (`CalibrationDump`), so writing the dump takes nothing off the card.
    pub fn calibration_dump(&self) -> Option<CalibrationDump> {
        self.dump_given.then(|| {
            CalibrationDump::with(
                &self.device,
                self.calibrations.clone(),
                self.kept_records.clone(),
            )
        })
    }
}

// --- Calibrations apart from a device (C ABI 46) ------------------------------------------------
//
// What a host needs to show, edit and save calibrations with no device connected: a calibration
// dump as bytes (from a file, or to write to one), a calibration's 21-byte record, and each
// sensor's defaults. The layouts are the ones above, as calibByteDumpParse and calibByteDumpGenerate
// read and write them, and the defaults are `model::default_calibrations`.

/// One record of a calibration dump, as it stands in the bytes: its sensor ID and range, its time
/// (8 bytes of 32768 Hz ticks, LSB first; all zero for a calibration never dated, the firmware's
/// mark for its defaults), and its calibration bytes (21 for an inertial sensor's record).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalibrationFileRecord {
    pub sensor_id: u16,
    pub range: u8,
    pub time: [u8; 8],
    pub bytes: Vec<u8>,
}

impl CalibrationFileRecord {
    /// Whether it is undated: its time all zero.
    pub fn is_default(&self) -> bool {
        self.time == [0; 8]
    }

    /// The sensor ID as the Java driver computes it (ShimmerDevice.calibByteDumpParse), sign
    /// extension and all: a low byte of 0x80 or more fills the high byte.
    pub(crate) fn java_sensor_id(&self) -> u16 {
        let [lo, hi] = self.sensor_id.to_le_bytes();
        (((hi as i8 as i32) << 8 | lo as i8 as i32) & 0xFFFF) as u16
    }
}

/// A calibration dump held as bytes, apart from a device: its stated length, the version of the
/// device that wrote it, and every record it holds, whatever the sensor, as it holds them.
///
/// Parsing is lenient, as the Java driver's calibByteDumpParse is: fewer than 2 bytes state no
/// length, fewer than 10 hold no version (all zero), and records are read from byte 10 while more
/// than 12 bytes remain, a record whose calibration bytes run past the end ending them. A dump
/// that is all zero holds none. The sensor ID is read as the 2 bytes LSB first that `bytes` writes,
/// so a dump goes round unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CalibrationFile {
    /// The first 2 bytes, LSB first: how many bytes follow them, as the dump states it.
    pub stated_length: u16,
    pub hardware_version: u16,
    pub firmware_identifier: u16,
    pub firmware_major: u16,
    pub firmware_minor: u8,
    pub firmware_internal: u8,
    pub records: Vec<CalibrationFileRecord>,
}

impl CalibrationFile {
    pub fn parse(dump: &[u8]) -> Self {
        let u16le = |i: usize| u16::from_le_bytes([dump[i], dump[i + 1]]);
        let mut file = CalibrationFile::default();
        if dump.len() >= 2 {
            file.stated_length = u16le(0);
        }
        if dump.len() >= 10 {
            file.hardware_version = u16le(2);
            file.firmware_identifier = u16le(4);
            file.firmware_major = u16le(6);
            file.firmware_minor = dump[8];
            file.firmware_internal = dump[9];
        }
        if dump.iter().all(|&b| b == 0) {
            return file;
        }
        let mut i = 10;
        while dump.len().saturating_sub(i) > 12 {
            let end = i + 12 + dump[i + 3] as usize;
            if end > dump.len() {
                break;
            }
            file.records.push(CalibrationFileRecord {
                sensor_id: u16le(i),
                range: dump[i + 2],
                time: dump[i + 4..i + 12].try_into().unwrap(),
                bytes: dump[i + 12..end].to_vec(),
            });
            i = end;
        }
        file
    }

    /// A new dump of a device's version, holding no records.
    pub fn new(
        hardware_version: u16,
        firmware_identifier: u16,
        firmware_major: u16,
        firmware_minor: u8,
        firmware_internal: u8,
    ) -> Self {
        CalibrationFile {
            stated_length: 8,
            hardware_version,
            firmware_identifier,
            firmware_major,
            firmware_minor,
            firmware_internal,
            records: Vec::new(),
        }
    }

    /// Adds a record after the others. Refused for more than 255 calibration bytes, which its
    /// length byte cannot state.
    pub fn add(&mut self, record: CalibrationFileRecord) -> Result<(), String> {
        if record.bytes.len() > 255 {
            return Err(format!(
                "a record holds at most 255 calibration bytes, not {}",
                record.bytes.len()
            ));
        }
        self.records.push(record);
        self.stated_length = (self.bytes().len() - 2) as u16;
        Ok(())
    }

    /// The dump, as calibByteDumpGenerate lays it out: its length (2 bytes LSB first, not counting
    /// themselves, kept to 16 bits), the version (hardware, firmware identifier and major version,
    /// 2 bytes each LSB first, then the minor and internal versions), then each record: sensor ID
    /// (2 bytes LSB first), range, how many calibration bytes, time, and the bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let mut dump = vec![0, 0];
        dump.extend(self.hardware_version.to_le_bytes());
        dump.extend(self.firmware_identifier.to_le_bytes());
        dump.extend(self.firmware_major.to_le_bytes());
        dump.extend([self.firmware_minor, self.firmware_internal]);
        for r in &self.records {
            dump.extend(r.sensor_id.to_le_bytes());
            dump.extend([r.range, r.bytes.len() as u8]);
            dump.extend(r.time);
            dump.extend(&r.bytes);
        }
        let length = (dump.len() - 2) as u16;
        dump[..2].copy_from_slice(&length.to_le_bytes());
        dump
    }
}

/// A calibration's 21-byte record read (CalibDetailsKinematic.parseCalParamByteArray): its 15
/// values, `write_calibration`'s order (offset, sensitivity, alignment row by row), the
/// sensitivities divided by `sensitivity_scale` (`calibration_sensitivity_scale`). None for a
/// record that holds no calibration: shorter than 21 bytes, or all 0xFF or all zero.
pub fn parse_calibration_record(record: &[u8], sensitivity_scale: f64) -> Option<[f64; 15]> {
    let (offset, sensitivity, alignment) = decode_record(record, sensitivity_scale)?;
    Some(flatten(offset, &sensitivity, &alignment))
}

/// A calibration's 21-byte record (CalibDetailsKinematic.generateCalParamByteArray) from its
/// offset, sensitivity and alignment (row by row), the sensitivities times `sensitivity_scale`:
/// offsets truncated toward zero, sensitivities and alignment rounded half up, a value beyond its
/// bytes keeping its low bytes.
pub fn calibration_record(
    offset: [f64; 3],
    sensitivity: [f64; 3],
    alignment: [f64; 9],
    sensitivity_scale: f64,
) -> [u8; 21] {
    let [x, y, z] = sensitivity;
    let sensitivity = [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]];
    let a = alignment;
    let alignment = [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]];
    encode_record(offset, &sensitivity, &alignment, sensitivity_scale)
}

/// Every default calibration an IMU's sensors have, by sensor ID then range: a Shimmer3R's with
/// its high-g accel and second mag, which a host editing a dump may meet.
fn defaults_of(imu: Imu) -> Vec<((u16, u8), KinematicCalibration)> {
    let all = imu == Imu::Shimmer3R;
    let mut d = default_calibrations(imu, all, all);
    d.sort_by_key(|(key, _)| *key);
    d
}

/// The ranges a sensor of an IMU has defaults for, lowest first; none for a sensor it does not
/// have.
pub fn default_calibration_ranges(imu: Imu, sensor_id: u16) -> Vec<u8> {
    defaults_of(imu)
        .into_iter()
        .filter(|((id, _), _)| *id == sensor_id)
        .map(|((_, range), _)| range)
        .collect()
}

/// The range whose defaults apply to a sensor at `range`: that range if it has defaults, else the
/// sensor's lowest, the range the Java driver sets it to (range 1, ± 1.3 Ga, for a Shimmer3's
/// LSM303DLHC mag; range 0 for every other); None for a sensor the IMU does not have.
pub fn default_calibration_range(imu: Imu, sensor_id: u16, range: u8) -> Option<u8> {
    let ranges = default_calibration_ranges(imu, sensor_id);
    if ranges.contains(&range) {
        Some(range)
    } else {
        ranges.first().copied()
    }
}

/// A sensor's default calibration at a range, its 15 values in `write_calibration`'s order, with
/// the range they are for (`default_calibration_range`); None for a sensor the IMU does not have.
pub fn default_calibration(imu: Imu, sensor_id: u16, range: u8) -> Option<(u8, [f64; 15])> {
    let range = default_calibration_range(imu, sensor_id, range)?;
    defaults_of(imu)
        .into_iter()
        .find(|(key, _)| *key == (sensor_id, range))
        .map(|(_, c)| {
            let values = flatten(
                c.default_offset,
                &c.default_sensitivity,
                &c.default_alignment,
            );
            (range, values)
        })
}

/// What a sensor's records divide their sensitivities by: 100 for a gyro, 1 for the other
/// inertial sensors; None for a sensor ID that is not an inertial sensor's.
pub fn calibration_sensitivity_scale(sensor_id: u16) -> Option<f64> {
    [Imu::Shimmer3, Imu::Shimmer3NewImu, Imu::Shimmer3R]
        .into_iter()
        .flat_map(defaults_of)
        .find(|((id, _), _)| *id == sensor_id)
        .map(|(_, c)| c.sensitivity_scale())
}

/// The units a sensor's calibrated values are in, the Java driver's: "m/(s^2)" for an accel,
/// "deg/s" for a gyro, "local_flux" for a mag; None for a sensor ID that is not an inertial
/// sensor's.
pub fn calibration_unit(sensor_id: u16) -> Option<&'static str> {
    match sensor_of(sensor_id).0 {
        "accel_ln" | "accel_wr" | "alt_accel" => Some("m/(s^2)"),
        "gyro" => Some("deg/s"),
        "mag" | "alt_mag" => Some("local_flux"),
        _ => None,
    }
}

/// Apache Commons Math 2.2 Mean.evaluate: the sum's mean, then a correction pass.
fn mean<'a>(values: impl Iterator<Item = &'a f64> + Clone) -> f64 {
    let n = values.clone().count() as f64;
    let mut total = 0.0;
    for v in values.clone() {
        total += v;
    }
    let xbar = total / n;
    let mut correction = 0.0;
    for v in values {
        correction += v - xbar;
    }
    xbar + (correction / n)
}

/// Commons Math 2.2 DescriptiveStatistics.getStandardDeviation (bias-corrected Variance).
fn standard_deviation<'a>(values: impl Iterator<Item = &'a f64> + Clone) -> f64 {
    let n = values.clone().count();
    if n == 1 {
        return 0.0;
    }
    let m = mean(values.clone());
    let (mut accum, mut accum2) = (0.0, 0.0);
    for v in values {
        let dev = v - m;
        accum += dev * dev;
        accum2 += dev;
    }
    let n = n as f64;
    ((accum - (accum2 * accum2 / n)) / (n - 1.0)).sqrt()
}

/// GyroOnTheFlyCalModule / OnTheFlyGyroOffsetCal: while the device lies still, re-estimates the
/// gyro offset. Once a window of round(fs) samples is full, if every calibrated axis varies by
/// less than 1.2 deg/s, the mean of the raw values becomes the offset, from the next packet on.
#[derive(Debug, Default, Clone)]
pub struct GyroOnTheFly {
    pub window: usize,
    cal: [std::collections::VecDeque<f64>; 3],
    uncal: [std::collections::VecDeque<f64>; 3],
}

const OTF_THRESHOLD: f64 = 1.2;

impl GyroOnTheFly {
    /// setBufferSizeFromSamplingRate: Java's Math.round, so halves round up. Values already in
    /// the window are kept (oldest first to go if it shrinks), as DescriptiveStatistics does. A
    /// rate that is not a finite number above 0 (a sampling divider of 0 gives an infinite one)
    /// gives a window of 0, which is no window: nothing is kept and no offset estimated.
    pub fn set_window(&mut self, sampling_rate: f64) {
        self.window = if sampling_rate.is_finite() && sampling_rate > 0.0 {
            (sampling_rate + 0.5).floor() as usize
        } else {
            0
        };
        for d in self.cal.iter_mut().chain(self.uncal.iter_mut()) {
            while d.len() > self.window {
                d.pop_front();
            }
        }
    }

    pub fn update(
        &mut self,
        calibration: &mut KinematicCalibration,
        cal: [f64; 3],
        uncal: [f64; 3],
    ) {
        // A window of 0 is not a window: the Java builds no buffers for it. Filled, a window that
        // can never be full would keep every value it is given.
        if self.window == 0 {
            return;
        }
        let window = self.window;
        for axis in 0..3 {
            if self.cal[axis].len() == window {
                self.cal[axis].pop_front();
                self.uncal[axis].pop_front();
            }
            self.cal[axis].push_back(cal[axis]);
            self.uncal[axis].push_back(uncal[axis]);
        }
        if self.cal[1].len() == window
            && self
                .cal
                .iter()
                .all(|d| standard_deviation(d.iter()) < OTF_THRESHOLD)
        {
            calibration.update_offset([
                mean(self.uncal[0].iter()),
                mean(self.uncal[1].iter()),
                mean(self.uncal[2].iter()),
            ]);
        }
    }
}
