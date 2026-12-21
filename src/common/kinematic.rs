//! Inertial sensor calibration's maths, as the Java driver computes it, expression for
//! expression so the doubles come out identical: UtilCalibration (cofactor inverse,
//! multiply), CalibArraysKinematic and CalibDetailsKinematic (defaults, the 21-byte record,
//! rounding) and UtilShimmer (BigDecimal HALF_UP rounding). A Shimmer3's or Shimmer3R's
//! calibrations (`logandstream::calibration`) and a Verisense's IMU both use it.

use crate::common::time::rtc_ms_from_ticks;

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

/// Calibration read sources, lowest priority first (CalibDetails.CALIB_READ_SOURCE).
pub const UNKNOWN: u8 = 0;
pub const SD_HEADER: u8 = 1;
pub const INFOMEM: u8 = 3;
pub const RADIO_DUMP: u8 = 4;
/// A calibration dump the host gave: the file a unit keeps on its SD card.
pub const FILE_DUMP: u8 = 5;
/// A calibration a person typed (`Configuration::set_calibration_for_range`). It outranks a
/// file given after it.
pub const USER_MODIFIED: u8 = 6;

const ALIGNMENT_SCALE: f64 = 100.0;

/// A record holds no calibration: too short, or blank (all 0xFF or all zero), as
/// UtilShimmer.isAllFF and isAllZeros find it.
fn is_blank(record: &[u8]) -> bool {
    record.len() < 21 || record.iter().all(|&b| b == 0xFF) || record.iter().all(|&b| b == 0)
}

/// CalibDetailsKinematic.parseCalParamByteArray's arithmetic: a 21-byte record's offsets and
/// sensitivities as big-endian i16, each sensitivity divided by `sensitivity_scale` (100 for a
/// gyro, 1 otherwise), then the alignment matrix as nine i8 / 100, row by row. None for a record
/// that holds no calibration (`is_blank`). Bytes past the 21st are not read.
pub fn decode_record(record: &[u8], sensitivity_scale: f64) -> Option<([f64; 3], Matrix, Matrix)> {
    if is_blank(record) {
        return None;
    }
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
        row[i] /= sensitivity_scale;
    }
    Some(([f[0], f[1], f[2]], sensitivity, alignment))
}

/// CalibDetailsKinematic.generateCalParamByteArray's arithmetic: offsets cast to whole counts
/// (truncated toward zero), sensitivities times `sensitivity_scale` and rounded half up, each as
/// big-endian i16; then the alignment in hundredths, rounded half up, as i8. A value beyond what
/// its bytes hold keeps its low bytes, as the Java's (int) cast does, and one that is not a number
/// is 0.
pub fn encode_record(
    offset: [f64; 3],
    sensitivity: &Matrix,
    alignment: &Matrix,
    sensitivity_scale: f64,
) -> [u8; 21] {
    let mut r = [0u8; 21];
    for i in 0..3 {
        let o = offset[i] as i32;
        let s = java_round(sensitivity[i][i] * sensitivity_scale) as i32;
        r[2 * i..2 * i + 2].copy_from_slice(&[(o >> 8) as u8, o as u8]);
        r[6 + 2 * i..8 + 2 * i].copy_from_slice(&[(s >> 8) as u8, s as u8]);
        for j in 0..3 {
            r[12 + 3 * i + j] = java_round(alignment[i][j] * ALIGNMENT_SCALE) as i32 as u8;
        }
    }
    r
}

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

    /// CalibDetailsKinematic.parseCalParamByteArray: a 21-byte record, offsets and sensitivities
    /// as big-endian i16, then the alignment matrix as nine i8 / 100. A record shorter than that,
    /// whose length a device's calibration dump states, holds no calibration and is skipped.
    pub fn parse(&mut self, record: &[u8], source: u8) {
        if source < self.source {
            return;
        }
        let Some((offset, sensitivity, alignment)) = decode_record(record, self.sensitivity_scale)
        else {
            return;
        };
        self.source = source;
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

    /// What a record's sensitivities are divided by: 100 for a gyro, 1 otherwise.
    pub fn sensitivity_scale(&self) -> f64 {
        self.sensitivity_scale
    }

    /// CalibDetails.parseCalibDump: a calibration dump's record, with the time it was calibrated
    /// (the record's 8 bytes of 32768 Hz ticks, LSB first). A record that holds no calibration
    /// (blank, or too short) leaves the time too.
    pub fn parse_dump_record(&mut self, time: [u8; 8], record: &[u8], source: u8) {
        let time_ms = rtc_ms_from_ticks(time);
        if (time_ms > self.calib_time_ms || source >= self.source) && !is_blank(record) {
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
        encode_record(offset, &sensitivity, &alignment, self.sensitivity_scale)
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
