//! BMP280 and BMP390 compensation: the coefficient blocks read as the Java driver reads them, and
//! raw words compensated to pascals and degrees Celsius.
//!
//! Checked against the Java driver (SensorBMP280.calibratePressureSensorData,
//! CalibDetailsBmp280, CalibDetailsBmp390) and the datasheets' worked examples: BST-BMP280-DS001
//! §8.2 for the BMP280, and for the BMP390 the Java driver's own example coefficients
//! (CalibDetailsBmp390.main) with values computed by Bosch's floating-point compensation, which
//! the Java follows.

use shimmer_host_core::logandstream::sensors::{Bmp280, Bmp390};

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// BST-BMP280-DS001 §8.2's trimming coefficients as the register block holds them: little-endian
/// pairs, dig_T1 and dig_P1 unsigned and the rest signed.
fn bmp280_datasheet_block() -> Vec<u8> {
    let words: [i32; 12] = [
        27504, 26435, -1000, 36477, -10685, 3024, 2855, 140, -7, 15500, -14600, 6000,
    ];
    words
        .iter()
        .flat_map(|&w| (w as u16).to_le_bytes())
        .collect()
}

/// The datasheet's raw readings, 20 bits each, as a Shimmer's packet carries them: the
/// temperature's top 16 bits, the pressure shifted up into 24.
const ADC_T: f64 = 519888.0;
const ADC_P: f64 = 415148.0;
const UT: f64 = ADC_T / 16.0;
const UP: f64 = ADC_P * 16.0;

const BMP390_BLOCK: [u8; 21] = [
    0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18, 0x5F, 0x03,
    0xFA, 0x3A, 0x0F, 0x07, 0xF5,
];

// --- BMP280 -----------------------------------------------------------------------------------

/// The datasheet's coefficients are also the Java's defaults (CalibDetailsBmp280
/// DEFAULT_COMPENSATION_VALUES), so the block reads as the defaults: dig_P1 (36477) only if read
/// unsigned, and the negative ones only if read signed.
#[test]
fn the_bmp280_datasheet_block_reads_as_its_signed_and_unsigned_words() {
    assert_eq!(
        Bmp280::parse(&bmp280_datasheet_block()),
        Some(Bmp280::default())
    );
}

#[test]
fn the_bmp280_reproduces_the_datasheet_example() {
    let b = Bmp280::parse(&bmp280_datasheet_block()).unwrap();
    let (pa, celsius) = b.compensate(UP, UT);
    assert!(close(celsius, 25.0824779, 1e-6), "{}", celsius);
    assert!(close(pa / 1000.0, 100.6532668, 1e-6), "{}", pa);
    // The datasheet states 25.08 deg C and 100653 Pa.
    assert_eq!((celsius * 100.0).round(), 2508.0);
    assert_eq!(pa.round(), 100653.0);
}

/// The packet's temperature word is the top 16 of 20 bits; read as the 20-bit value, the
/// temperature is not just off but unphysical.
#[test]
fn the_bmp280_temperature_word_is_shifted_back_to_20_bits() {
    let b = Bmp280::default();
    let (_, celsius) = b.compensate(UP, UT / 16.0);
    assert!(celsius < -100.0, "{}", celsius);
}

/// dig_P1 = 0 divides by zero; the Java has no guard (its `return 0` is commented out), and the
/// infinities that follow make the pressure NaN. The temperature does not depend on it.
#[test]
fn a_bmp280_with_dig_p1_zero_reads_nan_pressure_and_its_temperature() {
    let mut block = bmp280_datasheet_block();
    block[6] = 0;
    block[7] = 0;
    let b = Bmp280::parse(&block).unwrap();
    let (pa, celsius) = b.compensate(UP, UT);
    assert!(pa.is_nan(), "{}", pa);
    assert!(close(celsius, 25.0824779, 1e-6));
}

// --- BMP390 -----------------------------------------------------------------------------------

#[test]
fn the_bmp390_reproduces_the_java_example_for_both_samples() {
    let b = Bmp390::parse(&BMP390_BLOCK).unwrap();
    let (pa, celsius) = b.compensate(0x640D00 as f64, 0x7FBA00 as f64);
    assert!(close(pa / 1000.0, 100.9118245, 1e-6), "{}", pa);
    assert!(close(celsius, 23.1701699, 1e-6), "{}", celsius);
    let (pa, celsius) = b.compensate(0x641700 as f64, 0x7FCF00 as f64);
    assert!(close(pa / 1000.0, 100.9128176, 1e-6), "{}", pa);
    assert!(close(celsius, 23.265872, 1e-6), "{}", celsius);
}

/// Bosch declares par_T1 and par_T2 unsigned (bmp3_defs.h), but the Java reads both through a
/// `(short)` cast (CalibDetailsBmp390.parseCalParamByteArray), and the library reads them as the
/// Java does. A par_T1 register of 0x8000 is then -32768, the reference temperature is far out,
/// and the temperature is clamped to the top of Bosch's range.
#[test]
fn the_bmp390_reads_par_t1_signed_as_the_java_does() {
    let mut block = BMP390_BLOCK;
    block[0] = 0x00;
    block[1] = 0x80;
    let b = Bmp390::parse(&block).unwrap();
    let (_, celsius) = b.compensate(0x640D00 as f64, 0x7FBA00 as f64);
    assert_eq!(celsius, 85.0);
}

/// Bosch's limits, which the Java applies: -40 to 85 deg C, 30 to 125 kPa.
#[test]
fn the_bmp390_clamps_to_its_compensation_limits() {
    let b = Bmp390::parse(&BMP390_BLOCK).unwrap();
    assert_eq!(b.compensate(0.0, 0.0), (125000.0, -40.0));
    assert_eq!(
        b.compensate(0xFFFFFF as f64, 0xFFFFFF as f64),
        (30000.0, 85.0)
    );
}

#[test]
fn a_bmp390_block_shorter_than_21_bytes_is_no_coefficients() {
    assert_eq!(Bmp390::parse(&BMP390_BLOCK[..20]), None);
}
