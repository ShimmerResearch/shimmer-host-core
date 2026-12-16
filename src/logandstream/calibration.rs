//! A Shimmer3's and Shimmer3R's inertial sensor calibration, as the Java driver computes it, over
//! the maths in `common::kinematic`: the calibrations a host reads, the stale defaults the driver
//! warns of, and the gyro on-the-fly offset calibration with Apache Commons Math 2.2's mean and
//! standard deviation.
//!
//! The write side too (DEV-1256): a calibration set as the driver sets one (setCurrentValues), the
//! 21-byte record it generates from it (generateCalParamByteArray), the calibration dump it writes
//! (ShimmerDevice.calibByteDumpGenerate, `CalibrationDump`), and a calibration set into the
//! configuration bytes' calibration block (`Configuration::set_calibration`).

use crate::common::kinematic::{KinematicCalibration, Matrix};
use crate::common::time::rtc_ticks_from_ms;
use crate::logandstream::configure::{self, Configuration};
use crate::logandstream::model::DeviceModel;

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
        use crate::logandstream::model::{Imu, SENSOR_ANALOG_ACCEL};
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
/// its defaults, a record for a sensor the device does not carry is left out, and each record's
/// time goes through the driver's milliseconds, which can move it back by up to 32 ticks.
#[derive(Debug, Clone)]
pub struct CalibrationDump {
    /// ShimmerVerObject.generateVersionByteArrayNew: the hardware version, firmware identifier
    /// and major version, 2 bytes each LSB first, then the minor and internal versions.
    version: [u8; 8],
    /// By sensor ID, then range, as the driver's TreeMaps order them.
    calibrations: Vec<((u16, u8), KinematicCalibration)>,
}

impl CalibrationDump {
    /// The calibrations of a device's model, a connected device's as its handshake read them.
    pub fn of(model: &DeviceModel) -> Self {
        let [h0, h1] = u16::from(model.hardware_version).to_le_bytes();
        let [f0, f1] = model.firmware_identifier.to_le_bytes();
        let (major, minor, internal) = model.firmware_version;
        let [m0, m1] = major.to_le_bytes();
        let mut calibrations = model.calibrations.clone();
        calibrations.sort_by_key(|(key, _)| *key);
        CalibrationDump {
            version: [h0, h1, f0, f1, m0, m1, minor, internal],
            calibrations,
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
    /// and its 21-byte record (CalibDetails.generateCalibDump).
    pub fn bytes(&self) -> Vec<u8> {
        let mut dump = vec![0, 0];
        dump.extend(self.version);
        for ((sensor_id, range), calibration) in &self.calibrations {
            dump.extend(sensor_id.to_le_bytes());
            dump.extend([*range, 21]);
            dump.extend(rtc_ticks_from_ms(calibration.calib_time_ms));
            dump.extend(calibration.record());
        }
        let length = (dump.len() - 2) as u16;
        dump[..2].copy_from_slice(&length.to_le_bytes());
        dump
    }
}

impl Configuration {
    /// Sets a sensor's calibration in the configuration bytes, as the Java driver writes it there:
    /// each inertial sensor's calibration block holds the calibration of the range in use (each
    /// sensor class's configBytesGenerate), so that range's is the only one the bytes can take;
    /// the others are the calibration dump's alone (`CalibrationDump`). The calibration is set as
    /// `KinematicCalibration::set_current` sets it, and the 21 bytes of its block are all that
    /// change. Refused for a sensor or range the device has no calibration for, or a range not
    /// in use.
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
        let d = &self.device;
        let mut model = configure::device(
            d.hardware_version,
            d.firmware_identifier,
            d.firmware_version,
            d.expansion_board,
        );
        model.apply_config_bytes(&self.bytes);
        let mut calibration = model
            .calibration(sensor_id, range)
            .cloned()
            .ok_or_else(|| no_calibration(sensor_id, range))?;
        let blocks = model.calibration_blocks();
        let Some(&(at, _, in_use)) = blocks.iter().find(|&&(_, id, _)| id == sensor_id) else {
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
        calibration.set_current(offset, sensitivity, alignment)?;
        self.bytes[at..at + 21].copy_from_slice(&calibration.record());
        Ok(())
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
