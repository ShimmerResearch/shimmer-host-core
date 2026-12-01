//! Inertial sensor calibration, as the Java driver computes it, expression for expression so the
//! doubles come out identical: UtilCalibration (cofactor inverse, multiply), CalibArraysKinematic
//! and CalibDetailsKinematic (defaults, the 21-byte record, rounding), UtilShimmer (BigDecimal
//! HALF_UP rounding), and the gyro on-the-fly offset calibration with Apache Commons Math 2.2's
//! mean and standard deviation.
//!
//! The write side too (DEV-1256): a calibration set as the driver sets one (setCurrentValues), the
//! 21-byte record it generates from it (generateCalParamByteArray), the calibration dump it writes
//! (ShimmerDevice.calibByteDumpGenerate, `CalibrationDump`), and a calibration set into the
//! configuration bytes' calibration block (`Configuration::set_calibration`).

use crate::configure::{self, Configuration};
use crate::model::DeviceModel;

pub type Matrix = [[f64; 3]; 3];

/// UtilCalibration.matrixInverse3x3, term for term.
pub fn inverse3x3(m: &Matrix) -> Matrix {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let deter = a * e * i + b * f * g + c * d * h - c * e * g - b * d * i - a * f * h;
    [
        [
            (1.0 / deter) * (e * i - f * h),
            (1.0 / deter) * (c * h - b * i),
            (1.0 / deter) * (b * f - c * e),
        ],
        [
            (1.0 / deter) * (f * g - d * i),
            (1.0 / deter) * (a * i - c * g),
            (1.0 / deter) * (c * d - a * f),
        ],
        [
            (1.0 / deter) * (d * h - e * g),
            (1.0 / deter) * (g * b - a * h),
            (1.0 / deter) * (a * e - b * d),
        ],
    ]
}

/// UtilCalibration.matrixMultiplication for 3x3 by 3x3: accumulates from 0.0 in k order.
fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                r[i][j] += a[i][k] * b[k][j];
            }
        }
    }
    r
}

/// UtilShimmer.applyPrecisionCorrection: `new BigDecimal(value).setScale(places, HALF_UP)`.
/// The exact decimal expansion of the double is rounded half up, then parsed back.
pub fn precision_correction(value: f64, places: usize) -> f64 {
    // A double of magnitude 2^-10 or more has at most 62 fractional digits, so 80 is its exact
    // expansion; anything smaller rounds to zero at the precisions used here (2 places at most).
    let exact = format!("{:.80}", value.abs());
    let (int_part, frac) = exact.split_once('.').unwrap();
    let mut digits: Vec<u8> = int_part
        .bytes()
        .chain(frac.bytes().take(places))
        .map(|d| d - b'0')
        .collect();
    let round_up = frac.as_bytes().get(places).is_some_and(|&d| d >= b'5');
    if round_up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let split = digits.len() - places;
    let mut text: String = if value.is_sign_negative() {
        "-".into()
    } else {
        String::new()
    };
    text.extend(digits[..split].iter().map(|d| (b'0' + d) as char));
    if places > 0 {
        text.push('.');
        text.extend(digits[split..].iter().map(|d| (b'0' + d) as char));
    }
    // BigDecimal has no negative zero: -0.004 rounds to 0.00, which is +0.0.
    text.parse::<f64>().unwrap() + 0.0
}

/// UtilShimmer.nudgeDoubleArray: clamp into range, then round.
fn nudge(value: f64, lo: f64, hi: f64, places: usize) -> f64 {
    precision_correction(value.clamp(lo, hi), places)
}

/// CalibDetailsKinematic.calculatePrecision.
fn precision(scale: f64) -> usize {
    ((scale.log10() + 1.0) as i64 - 1) as usize
}

/// Java's Math.round, kept a double as generateCalParamByteArray keeps it: the nearest integer,
/// halves up. Not a number stays one, and casts to 0 as Math.round's does.
fn java_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB: milliseconds to the device clock's
/// 32768 Hz ticks, `(long) (ms * 32.768)`, so truncated; 8 bytes, LSB first.
pub fn rtc_ticks_from_ms(ms: i64) -> [u8; 8] {
    ((ms as f64 * 32.768) as i64).to_le_bytes()
}

/// UtilShimmer.convertShimmerRtcDataBytesToMilliSecondsLSB: the device clock's 32768 Hz ticks (8
/// bytes, LSB first) to milliseconds, `(long) (ticks / 32.768)`, so truncated. Ticks to
/// milliseconds and back can lose up to 32 ticks, as in the Java.
pub fn rtc_ms_from_ticks(ticks: [u8; 8]) -> i64 {
    (i64::from_le_bytes(ticks) as f64 / 32.768) as i64
}

/// Calibration read sources, lowest priority first (CalibDetails.CALIB_READ_SOURCE).
pub const UNKNOWN: u8 = 0;
pub const SD_HEADER: u8 = 1;
pub const INFOMEM: u8 = 3;
pub const RADIO_DUMP: u8 = 4;

/// One inertial sensor at one range: its defaults, and the current values read from the device.
/// Each current array falls back to its default on its own, as in the Java ("valid").
#[derive(Debug, Clone)]
pub struct KinematicCalibration {
    pub default_offset: [f64; 3],
    pub default_sensitivity: Matrix,
    pub default_alignment: Matrix,
    default_matrix: Matrix,
    pub current_offset: Option<[f64; 3]>,
    pub current_sensitivity: Option<Matrix>,
    pub current_alignment: Option<Matrix>,
    current_matrix: Option<Matrix>,
    pub source: u8,
    /// When it was calibrated, in milliseconds since the epoch, as a calibration dump dates it
    /// (CalibDetails.mCalibTimeMs); 0 until a dump is read.
    pub calib_time_ms: i64,
    sensitivity_scale: f64,
}

const ALIGNMENT_SCALE: f64 = 100.0;

/// inverse(alignment) x inverse(sensitivity), as CalibArraysKinematic precomputes it.
fn premultiplied(alignment: &Matrix, sensitivity: &Matrix) -> Matrix {
    multiply(&inverse3x3(alignment), &inverse3x3(sensitivity))
}

impl KinematicCalibration {
    /// The defaults: an offset and a sensitivity per axis, and the alignment matrix. Records read
    /// from the device later divide their sensitivities by `sensitivity_scale`.
    pub fn new(
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: [[i8; 3]; 3],
        sensitivity_scale: f64,
    ) -> Self {
        let [x, y, z] = sensitivity;
        let sens = [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]];
        let align = alignment.map(|row| row.map(|v| v as f64));
        KinematicCalibration {
            default_offset: offset,
            default_sensitivity: sens,
            default_alignment: align,
            default_matrix: premultiplied(&align, &sens),
            current_offset: None,
            current_sensitivity: None,
            current_alignment: None,
            current_matrix: None,
            source: UNKNOWN,
            calib_time_ms: 0,
            sensitivity_scale,
        }
    }

    /// A record holds no calibration: too short, or blank (all 0xFF or all zero).
    fn is_blank(record: &[u8]) -> bool {
        record.len() < 21 || record.iter().all(|&b| b == 0xFF) || record.iter().all(|&b| b == 0)
    }

    /// CalibDetailsKinematic.parseCalParamByteArray: a 21-byte record, offsets and sensitivities
    /// as big-endian i16, then the alignment matrix as nine i8 / 100. A record shorter than that,
    /// whose length a device's calibration dump states, holds no calibration and is skipped.
    pub fn parse(&mut self, record: &[u8], source: u8) {
        if source < self.source || Self::is_blank(record) {
            return;
        }
        self.source = source;
        let i16be = |i: usize| i16::from_be_bytes([record[i], record[i + 1]]) as f64;
        let f: Vec<f64> = (0..6)
            .map(|k| i16be(2 * k))
            .chain((12..21).map(|i| record[i] as i8 as f64))
            .collect();
        let am: Vec<f64> = (0..9).map(|i| f[6 + i] / ALIGNMENT_SCALE).collect();
        let alignment = [
            [am[0], am[1], am[2]],
            [am[3], am[4], am[5]],
            [am[6], am[7], am[8]],
        ];
        let mut sensitivity = [[f[3], 0.0, 0.0], [0.0, f[4], 0.0], [0.0, 0.0, f[5]]];
        for (i, row) in sensitivity.iter_mut().enumerate() {
            row[i] /= self.sensitivity_scale;
        }
        let offset = [f[0], f[1], f[2]];
        self.set_nudged(offset, sensitivity, alignment);
    }

    /// CalibDetailsKinematic.setCurrentValues with its values nudged: each clamped into what its
    /// bytes in a record can hold and rounded to their precision (UtilShimmer.nudgeDoubleArray),
    /// as a record read from the device is.
    fn set_nudged(&mut self, offset: [f64; 3], sensitivity: Matrix, alignment: Matrix) {
        let bounds = |scale: f64| {
            let places = precision(scale);
            (
                precision_correction(-32768.0 / scale, places),
                precision_correction(32767.0 / scale, places),
                places,
            )
        };
        let (a_lo, a_hi) = (
            precision_correction(-128.0 / 100.0, 2),
            precision_correction(127.0 / 100.0, 2),
        );
        let (s_lo, s_hi, s_places) = bounds(self.sensitivity_scale);
        let (o_lo, o_hi, o_places) = bounds(1.0);
        let alignment = alignment.map(|row| row.map(|v| nudge(v, a_lo, a_hi, 2)));
        let sensitivity = sensitivity.map(|row| row.map(|v| nudge(v, s_lo, s_hi, s_places)));
        self.current_alignment = Some(alignment);
        self.current_sensitivity = Some(sensitivity);
        self.current_offset = Some(offset.map(|v| nudge(v, o_lo, o_hi, o_places)));
        self.current_matrix = Some(premultiplied(&alignment, &sensitivity));
    }

    /// Sets the calibration as the Java driver's CalibDetailsKinematic.setCurrentValues does
    /// (nudged): an offset and a sensitivity per axis, and the alignment matrix, each clamped into
    /// what a record can hold and rounded to its precision (offsets to whole counts, a gyro's
    /// sensitivity to hundredths, the alignment to hundredths). Refused if a value is not a
    /// number, for which the Java throws. Where it came from (`source`) and when it was calibrated
    /// (`calib_time_ms`) are left as they were, as in the Java.
    pub fn set_current(
        &mut self,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
    ) -> Result<(), String> {
        let mut values = offset
            .iter()
            .chain(&sensitivity)
            .chain(alignment.iter().flatten());
        if values.any(|v| v.is_nan()) {
            return Err("a calibration value is not a number".into());
        }
        let [x, y, z] = sensitivity;
        let sensitivity = [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]];
        self.set_nudged(offset, sensitivity, alignment);
        Ok(())
    }

    /// CalibDetails.parseCalibDump: a calibration dump's record, with the time it was calibrated
    /// (the record's 8 bytes of 32768 Hz ticks, LSB first). A record that holds no calibration
    /// (blank, or too short) leaves the time too.
    pub fn parse_dump_record(&mut self, time: [u8; 8], record: &[u8], source: u8) {
        let time_ms = rtc_ms_from_ticks(time);
        if (time_ms > self.calib_time_ms || source >= self.source) && !Self::is_blank(record) {
            self.calib_time_ms = time_ms;
            self.parse(record, source);
        }
    }

    /// CalibDetailsKinematic.generateCalParamByteArray: the 21-byte record of the calibration in
    /// force, the current one if all three of its parts are set and the defaults otherwise, as
    /// `parse` reads it: offsets cast to whole counts (truncated toward zero, so an offset the
    /// gyro's on-the-fly calibration set loses its fraction), sensitivities scaled and rounded
    /// half up, each as big-endian i16; then the alignment in hundredths, rounded half up, as i8.
    /// A value beyond what its bytes hold keeps its low bytes, as the Java's (int) cast does.
    pub fn record(&self) -> [u8; 21] {
        let (offset, sensitivity, alignment) = match (
            self.current_offset,
            self.current_sensitivity,
            self.current_alignment,
        ) {
            (Some(o), Some(s), Some(a)) => (o, s, a),
            _ => (
                self.default_offset,
                self.default_sensitivity,
                self.default_alignment,
            ),
        };
        let mut r = [0u8; 21];
        for i in 0..3 {
            let o = offset[i] as i32;
            let s = java_round(sensitivity[i][i] * self.sensitivity_scale) as i32;
            r[2 * i..2 * i + 2].copy_from_slice(&[(o >> 8) as u8, o as u8]);
            r[6 + 2 * i..8 + 2 * i].copy_from_slice(&[(s >> 8) as u8, s as u8]);
            for j in 0..3 {
                r[12 + 3 * i + j] = java_round(alignment[i][j] * ALIGNMENT_SCALE) as i32 as u8;
            }
        }
        r
    }

    /// CalibArraysKinematic.updateOffsetVector: replaces the offset as is, not rounded.
    pub fn update_offset(&mut self, offset: [f64; 3]) {
        self.current_offset = Some(offset);
    }

    /// UtilCalibration.calibrateInertialSensorData: inv(R) inv(K) (U - b).
    pub fn apply(&self, u: [f64; 3]) -> [f64; 3] {
        let b = self.current_offset.unwrap_or(self.default_offset);
        let m = self.current_matrix.unwrap_or(self.default_matrix);
        let d = [u[0] - b[0], u[1] - b[1], u[2] - b[2]];
        let mut r = [0.0; 3];
        for i in 0..3 {
            for k in 0..3 {
                r[i] += m[i][k] * d[k];
            }
        }
        r
    }
}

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
    use crate::model::*;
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
                            if sensor_id == crate::model::SENSOR_ANALOG_ACCEL {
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
        use crate::model::{Imu, SENSOR_ANALOG_ACCEL};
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_matches_java_bigdecimal_half_up() {
        assert_eq!(precision_correction(0.07, 2), 0.07);
        assert_eq!(precision_correction(-0.99, 2), -0.99);
        assert_eq!(precision_correction(113.99, 2), 113.99);
        assert_eq!(precision_correction(327.67, 2), 327.67);
        assert_eq!(precision_correction(-32768.0, 0), -32768.0);
        // A true tie in binary rounds up, as HALF_UP does: 0.125 is exact.
        assert_eq!(precision_correction(0.125, 2), 0.13);
        assert_eq!(precision_correction(-0.125, 2), -0.13);
        // The double nearest 0.135 is just above it, and the one nearest 0.145 just below; BigDecimal
        // rounds the exact value, not the decimal it was written as.
        assert_eq!(precision_correction(0.135, 2), 0.14);
        assert_eq!(precision_correction(0.145, 2), 0.14);
        assert_eq!(precision_correction(2.675, 2), 2.67);
        assert_eq!(precision_correction(1.005, 2), 1.0);
        assert_eq!(precision_correction(9.995, 2), 9.99);
        assert_eq!(precision_correction(99.5, 0), 100.0);
    }
}
