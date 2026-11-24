//! The non-inertial sensors' conversions, as the Java sensor classes compute them, expression for
//! expression so the doubles come out identical: the microcontroller's ADC (SensorADC), the bridge
//! amplifier (ShimmerObject.buildMsg), the GSR+ front end (SensorGSR), the ADS1292R ExG chips
//! (SensorEXG), the skin temperature probe (SensorBridgeAmp) and the BMP180, BMP280, BMP390 and
//! BMP581 pressure sensors (SensorBMP180, CalibDetailsBmp180, SensorBMP280, CalibDetailsBmp280,
//! CalibDetailsBmp390, CalibDetailsBmp581). The inertial sensors are in `calibration`.

/// SensorADC.calibrateU12AdcValueToMillivolts with a 3 V reference: the count less the offset, at
/// the reference over the gain per 4095 counts.
fn u12_millivolts(raw: f64, offset: f64, gain: f64) -> f64 {
    (raw - offset) * (((3.0 * 1000.0) / gain) / 4095.0)
}

/// SensorADC.calibrateU12AdcValueToMillivolts with the MSP430's and the Shimmer3R's properties
/// (MICROCONTROLLER_ADC_PROPERTIES.SHIMMER2R3_3V0: offset 0, 3 V reference, gain 1). The Java
/// decodes a Shimmer3R's ADCs as 12-bit too.
pub fn adc_millivolts(raw: f64) -> f64 {
    u12_millivolts(raw, 0.0, 1.0)
}

/// The bridge amplifier's high-gain and low-gain channels in millivolts, as ShimmerObject.buildMsg
/// converts them on a Shimmer3 and a Shimmer3R alike: offset 60, gain 551, and offset 1950, gain
/// 183.7.
pub fn bridge_amp_millivolts(high: f64, low: f64) -> (f64, f64) {
    (
        u12_millivolts(high, 60.0, 551.0),
        u12_millivolts(low, 1950.0, 183.7),
    )
}

/// SensorADC.calibrateU12AdcValueToVolts, with the same properties.
fn adc_volts(raw: f64) -> f64 {
    (raw - 0.0) * ((3.0 / 1.0) / 4095.0)
}

/// SensorBridgeAmp.calibratePhillipsSkinTemperatureData: degrees Celsius.
pub fn skin_temperature(raw: f64) -> f64 {
    let x = (200.0 * raw) / ((10.1) * 3000.0 - raw);
    -27.42 * x.ln() + 56.502
}

// --- GSR (SensorGSR) ----------------------------------------------------------------------------

/// The GSR range setting that lets the firmware switch ranges itself; the range each sample was
/// measured on is then in its top two bits.
pub const GSR_AUTO_RANGE: u8 = 4;
/// The feedback resistor of each range, kOhm.
const GSR_REF_RESISTORS_KOHMS: [f64; 4] = [40.2, 287.0, 1000.0, 3300.0];
/// The resistance each fixed range can report, kOhm; in auto-range only the lowest bound applies.
const GSR_RESISTANCE_MIN_MAX_KOHMS: [[f64; 2]; 4] =
    [[8.0, 63.0], [63.0, 220.0], [220.0, 680.0], [680.0, 4700.0]];
/// The first code above the amplifier's 0.5 V reference: a code below it is an open circuit.
pub const GSR_UNCAL_LIMIT_RANGE3: f64 = 683.0;
const GSR_AMPLIFIER_REF_VOLTAGE: f64 = 0.5;

/// One GSR sample: the range it was measured on, its 12-bit code, and the code decoded (raised to
/// the open-circuit limit on range 3, as the conductance channel's raw value shows it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gsr {
    pub range: u8,
    pub code: f64,
    pub code_decoded: f64,
    pub kohms: f64,
    pub microsiemens: f64,
}

/// ShimmerObject.buildMsg's GSR: the code and range from the 16-bit word, then
/// calibrateGsrDataToKOhmsWithOpenCircuitLimit (DEV-1070: any code below the reference is open,
/// decoded as range 3 at the limit), nudgeGsrResistance, and the conductance. The setting is three
/// bits, and the firmware measures in auto range for any above 4 ("never larger than 4":
/// log-and-stream-common `Configuration/shimmer_config.c`, ShimConfig_checkAndCorrectConfig), so
/// 5, 6 and 7 are decoded as auto range.
pub fn gsr(word: f64, range_setting: u8) -> Gsr {
    let range_setting = range_setting.min(GSR_AUTO_RANGE);
    let word = word as i64;
    let code = (word & 4095) as f64;
    let range = if range_setting == GSR_AUTO_RANGE {
        ((49152 & word) >> 14) as u8
    } else {
        range_setting
    };
    let code_decoded = if range == 3 && code < GSR_UNCAL_LIMIT_RANGE3 {
        GSR_UNCAL_LIMIT_RANGE3
    } else {
        code
    };
    let kohms = if code_decoded < GSR_UNCAL_LIMIT_RANGE3 {
        gsr_amplifier_kohms(GSR_UNCAL_LIMIT_RANGE3, 3)
    } else {
        gsr_amplifier_kohms(code_decoded, range)
    };
    let kohms = if range_setting == GSR_AUTO_RANGE {
        java_max(GSR_RESISTANCE_MIN_MAX_KOHMS[0][0], kohms)
    } else {
        // UtilShimmer.nudgeDouble
        let [min, max] = GSR_RESISTANCE_MIN_MAX_KOHMS[range_setting as usize];
        java_max(min, java_min(max, kohms))
    };
    Gsr {
        range,
        code,
        code_decoded,
        kohms,
        microsiemens: (1.0 / kohms) * 1000.0,
    }
}

/// SensorGSR.calibrateGsrDataToKOhmsUsingAmplifierEq: R = Rf / (V/Vref - 1).
fn gsr_amplifier_kohms(code: f64, range: u8) -> f64 {
    let r_feedback = GSR_REF_RESISTORS_KOHMS[range as usize];
    let volts = adc_volts(code);
    r_feedback / ((volts / GSR_AMPLIFIER_REF_VOLTAGE) - 1.0)
}

/// Math.max, which, unlike f64::max, passes NaN through.
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

// --- ExG (ShimmerObject's ExG configuration checks, SensorEXG) ---------------------------------

/// The ADS1292R's settings that the decode depends on, from its ten registers (CONFIG1 first).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExgChip {
    pub registers: [u8; 10],
}

impl ExgChip {
    /// CH1SET / CH2SET bits 0-3: what the channel's inputs are connected to.
    fn input(&self, channel: usize) -> u8 {
        self.registers[3 + channel] & 0x0F
    }

    /// CH1SET / CH2SET bits 4-6, as SensorEXG.convertEXGGainSettingToValue reads them; -1 if invalid.
    pub fn gain(&self, channel: usize) -> i32 {
        match (self.registers[3 + channel] >> 4) & 0x07 {
            0 => 6,
            1 => 1,
            2 => 2,
            3 => 3,
            4 => 4,
            5 => 8,
            6 => 12,
            _ => -1,
        }
    }
}

const EXG_NORMAL: u8 = 0;
const EXG_SHORTED: u8 = 1;
const EXG_TEST_SIGNAL: u8 = 5;
const EXG_RLDIN_TO_NEG: u8 = 7;
const EXG_ROUTE_CH3_TO_CH1: u8 = 9;

/// How the ExG chips are configured, as ShimmerObject.isEXGUsingDefault*Configuration decide it;
/// the channels are named for it. Respiration is ECG with chip 2's respiration circuitry on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExgMode {
    Ecg,
    Respiration,
    Emg,
    TestSignal,
    ThreeUnipolar,
    Custom,
}

/// The mode, from both chips' registers and which of their channels are logged or streamed
/// (`enabled`: chip 1 24-bit, chip 2 24-bit, chip 1 16-bit, chip 2 16-bit).
pub fn exg_mode(chips: &[ExgChip; 2], enabled: [bool; 4]) -> ExgMode {
    let [c1, c2] = chips;
    let [e1_24, e2_24, e1_16, e2_16] = enabled;
    let inputs = [c1.input(0), c1.input(1), c2.input(0), c2.input(1)];
    let both = (e1_16 && e2_16) || (e1_24 && e2_24);
    let chip1_only = (e1_16 && !e2_16) || (e1_24 && !e2_24);
    let respiration =
        both && (c2.registers[8] >> 6) & 0x01 == 1 && (c2.registers[8] >> 7) & 0x01 == 1;
    let ecg = both && inputs == [EXG_NORMAL, EXG_NORMAL, EXG_NORMAL, EXG_RLDIN_TO_NEG];
    // In the precedence buildMsg gives them: ECG or respiration first.
    if respiration {
        ExgMode::Respiration
    } else if ecg {
        ExgMode::Ecg
    } else if chip1_only && inputs == [EXG_ROUTE_CH3_TO_CH1, EXG_NORMAL, EXG_SHORTED, EXG_SHORTED] {
        ExgMode::Emg
    } else if both && inputs == [EXG_TEST_SIGNAL; 4] {
        ExgMode::TestSignal
    } else if both
        && inputs
            == [
                EXG_RLDIN_TO_NEG,
                EXG_RLDIN_TO_NEG,
                EXG_SHORTED,
                EXG_RLDIN_TO_NEG,
            ]
    {
        ExgMode::ThreeUnipolar
    } else {
        ExgMode::Custom
    }
}

/// buildMsg's millivolts per count: ((2.42 * 1000) / gain) / (2^23 - 1) for 24-bit data, and with
/// twice the gain over 2^15 - 1 for 16-bit.
pub fn exg_millivolts_per_count(gain: i32, sixteen_bit: bool) -> f64 {
    if sixteen_bit {
        ((2.42 * 1000.0) / ((gain * 2) as f64)) / (2f64.powi(15) - 1.0)
    } else {
        ((2.42 * 1000.0) / gain as f64) / (2f64.powi(23) - 1.0)
    }
}

// --- BMP180 (SensorBMP180, CalibDetailsBmp180) ------------------------------------------------

/// A Shimmer3's BMP180's calibration coefficients, AC1 to MD: the Java's defaults until the
/// device's are read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bmp180 {
    ac: [f64; 6],
    b: [f64; 2],
    m: [f64; 3],
}

impl Default for Bmp180 {
    /// CalibDetailsBmp180's field defaults, AC4 among them as the Java has it (332741, which no
    /// 16-bit register holds).
    fn default() -> Self {
        Bmp180 {
            ac: [408.0, -72.0, -14383.0, 332741.0, 32757.0, 23153.0],
            b: [6190.0, 4.0],
            m: [-32767.0, -8711.0, 2868.0],
        }
    }
}

impl Bmp180 {
    /// CalibDetailsBmp180.parseCalParamByteArray: eleven big-endian words, AC4 to AC6 unsigned and
    /// the rest signed. None if the whole record is 0xFF or zeros, which the Java ignores: an SD
    /// header's is 24 bytes, its last two zero, so a header never written still parses.
    pub fn parse(record: &[u8]) -> Option<Self> {
        if record.len() < 22 || record.iter().all(|&b| b == 0xFF) || record.iter().all(|&b| b == 0)
        {
            return None;
        }
        let u16be = |i: usize| u16::from_be_bytes([record[2 * i], record[2 * i + 1]]);
        let word = |i: usize| match i {
            3..=5 => u16be(i) as f64,
            _ => u16be(i) as i16 as f64,
        };
        Some(Bmp180 {
            ac: [word(0), word(1), word(2), word(3), word(4), word(5)],
            b: [word(6), word(7)],
            m: [word(8), word(9), word(10)],
        })
    }

    /// AC1 to AC6, B1, B2, MB, MC and MD, as the compensation uses them.
    pub fn coefficients(&self) -> [f64; 11] {
        let [ac1, ac2, ac3, ac4, ac5, ac6] = self.ac;
        let [b1, b2] = self.b;
        let [mb, mc, md] = self.m;
        [ac1, ac2, ac3, ac4, ac5, ac6, b1, b2, mb, mc, md]
    }

    /// SensorBMP180.calibratePressureSensorData: the pressure word brought down to the sensor's
    /// bits for the oversampling setting (0-3), then CalibDetailsBmp180's double-precision version
    /// of the datasheet's compensation: (pressure in Pa, temperature in deg C).
    pub fn compensate(&self, up: f64, ut: f64, oversampling: u8) -> (f64, f64) {
        let [ac1, ac2, ac3, ac4, ac5, ac6] = self.ac;
        let [b1, b2] = self.b;
        let [_, mc, md] = self.m;
        let up = up / f64::from(1u32 << (8 - oversampling)); // UP / Math.pow(2, 8 - oss)
        let x1 = (ut - ac6) * (ac5 / 32768.0);
        let x2 = mc * 2048.0 / (x1 + md);
        let b5 = x1 + x2;
        let t = (b5 + 8.0) / 16.0;
        let b6 = b5 - 4000.0;
        let x1 = (b2 * (math_pow(b6, 2) / 4096.0)) / 2048.0;
        let x2 = ac2 * b6 / 2048.0;
        let x3 = x1 + x2;
        let b3 = ((ac1 * 4.0 + x3) * f64::from(1u32 << oversampling) + 2.0) / 4.0;
        let x1 = ac3 * b6 / 8192.0;
        let x2 = (b1 * (math_pow(b6, 2) / 4096.0)) / 65536.0;
        let x3 = ((x1 + x2) + 2.0) / 4.0;
        let b4 = ac4 * (x3 + 32768.0) / 32768.0;
        let b7 = (up - b3) * f64::from(50000u32 >> oversampling);
        let p = if b7 < 2147483648.0 {
            (b7 * 2.0) / b4
        } else {
            (b7 / b4) * 2.0
        };
        let x1 = ((p / 256.0) * (p / 256.0) * 3038.0) / 65536.0;
        let x2 = (-7357.0 * p) / 65536.0;
        let p = p + ((x1 + x2 + 3791.0) / 16.0);
        (p, t / 10.0)
    }
}

// --- BMP280 (SensorBMP280, CalibDetailsBmp280) ------------------------------------------------

/// The BMP280's trimming coefficients, dig_T1 to dig_P9: Bosch's defaults until the device's are
/// read, as the Java starts with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bmp280 {
    t: [f64; 3],
    p: [f64; 9],
}

impl Default for Bmp280 {
    /// CalibDetailsBmp280.DEFAULT_COMPENSATION_VALUES.
    fn default() -> Self {
        Bmp280 {
            t: [27504.0, 26435.0, -1000.0],
            p: [
                36477.0, -10685.0, 3024.0, 2855.0, 140.0, -7.0, 15500.0, -14600.0, 6000.0,
            ],
        }
    }
}

impl Bmp280 {
    /// CalibDetailsBmp280.parseCalParamByteArray: 24 bytes, little-endian, dig_T1 and dig_P1
    /// unsigned and the rest signed. None for all 0xFF or all zeros, which the Java ignores.
    pub fn parse(record: &[u8]) -> Option<Self> {
        if record.len() < 24 || record.iter().all(|&b| b == 0xFF) || record.iter().all(|&b| b == 0)
        {
            return None;
        }
        let u16le = |i: usize| u16::from_le_bytes([record[2 * i], record[2 * i + 1]]);
        let word = |i: usize| match i {
            0 | 3 => u16le(i) as f64,
            _ => u16le(i) as i16 as f64,
        };
        Some(Bmp280 {
            t: [word(0), word(1), word(2)],
            p: [
                word(3),
                word(4),
                word(5),
                word(6),
                word(7),
                word(8),
                word(9),
                word(10),
                word(11),
            ],
        })
    }

    /// SensorBMP280.calibratePressureSensorData: the 16-bit temperature and 24-bit pressure words
    /// brought to the sensor's 20 bits, then CalibDetailsBmp280's double-precision compensation
    /// (Bosch's): (pressure in Pa, temperature in deg C).
    pub fn compensate(&self, up: f64, ut: f64) -> (f64, f64) {
        let [t1, t2, t3] = self.t;
        let [p1, p2, p3, p4, p5, p6, p7, p8, p9] = self.p;
        let adc_t = ut * 16.0; // UT * Math.pow(2, 4)
        let adc_p = up / 16.0;
        let var1 = ((adc_t) / 16384.0 - t1 / 1024.0) * t2;
        let var2 = (((adc_t) / 131072.0 - t1 / 8192.0) * (adc_t / 131072.0 - t1 / 8192.0)) * t3;
        let t_fine = var1 + var2;
        let temperature = t_fine / 5120.0;
        let var1 = (t_fine / 2.0) - 64000.0;
        let var2 = var1 * var1 * p6 / 32768.0;
        let var2 = var2 + var1 * p5 * 2.0;
        let var2 = (var2 / 4.0) + (p4 * 65536.0);
        let var1 = (p3 * var1 * var1 / 524288.0 + p2 * var1) / 524288.0;
        let var1 = (1.0 + var1 / 32768.0) * p1;
        let p = 1048576.0 - adc_p;
        let p = (p - (var2 / 4096.0)) * 6250.0 / var1;
        let var1 = p9 * p * p / 2147483648.0;
        let var2 = p * p8 / 32768.0;
        let p = p + (var1 + var2 + p7) / 16.0;
        (p, temperature)
    }
}

// --- BMP390 (CalibDetailsBmp390) ---------------------------------------------------------------

/// The BMP390's trimming coefficients, quantised as Bosch's BMP3 API does.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bmp390 {
    t: [f64; 3],
    p: [f64; 11],
}

const BMP3_MIN_PRES: f64 = 30000.0;
const BMP3_MAX_PRES: f64 = 125000.0;
const BMP3_MIN_TEMP: f64 = -40.0;
const BMP3_MAX_TEMP: f64 = 85.0;

impl Bmp390 {
    /// CalibDetailsBmp390.parseCalParamByteArray: the 21 bytes of registers 0x31-0x45. None for
    /// all 0xFF or all zeros, which the Java ignores. `record` may run longer, as the SD header's
    /// does; the Java checks the whole of it.
    pub fn parse(record: &[u8]) -> Option<Self> {
        if record.len() < 21 || record.iter().all(|&b| b == 0xFF) || record.iter().all(|&b| b == 0)
        {
            return None;
        }
        let r = record;
        let u16le = |i: usize| (r[i + 1] as i32) << 8 | r[i] as i32;
        let i16le = |i: usize| u16le(i) as i16 as f64;
        let i8 = |i: usize| r[i] as i8 as f64;
        Some(Bmp390 {
            t: [
                i16le(0) / 0.00390625,
                i16le(2) / 1073741824.0,
                i8(4) / 281474976710656.0,
            ],
            p: [
                (i16le(5) - 16384.0) / 1048576.0,
                (i16le(7) - 16384.0) / 536870912.0,
                i8(9) / 4294967296.0,
                i8(10) / 137438953472.0,
                u16le(11) as f64 / 0.125,
                u16le(13) as f64 / 64.0,
                i8(15) / 256.0,
                i8(16) / 32768.0,
                i16le(17) / 281474976710656.0,
                i8(19) / 281474976710656.0,
                i8(20) / 36893488147419103232.0,
            ],
        })
    }

    /// CalibDetailsBmp390.calibratePressureSensorData: (pressure in Pa, temperature in deg C).
    pub fn compensate(&self, up: f64, ut: f64) -> (f64, f64) {
        let [t1, t2, t3] = self.t;
        let [p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, p11] = self.p;
        let partial_t1 = ut - t1;
        let partial_t2 = partial_t1 * t2;
        // As the Java's two ifs: clamped, and NaN passes through.
        let t_lin =
            (partial_t2 + (partial_t1 * partial_t1) * t3).clamp(BMP3_MIN_TEMP, BMP3_MAX_TEMP);
        let partial_data1 = p6 * t_lin;
        let partial_data2 = p7 * math_pow(t_lin, 2);
        let partial_data3 = p8 * math_pow(t_lin, 3);
        let partial_out1 = p5 + partial_data1 + partial_data2 + partial_data3;
        let partial_data1 = p2 * t_lin;
        let partial_data2 = p3 * math_pow(t_lin, 2);
        let partial_data3 = p4 * math_pow(t_lin, 3);
        let partial_out2 = up * (p1 + partial_data1 + partial_data2 + partial_data3);
        let partial_data1 = math_pow(up, 2);
        let partial_data2 = p9 + p10 * t_lin;
        let partial_data3 = partial_data1 * partial_data2;
        let partial_data4 = partial_data3 + math_pow(up, 3) * p11;
        let pressure =
            (partial_out1 + partial_out2 + partial_data4).clamp(BMP3_MIN_PRES, BMP3_MAX_PRES);
        (pressure, t_lin)
    }
}

// --- BMP581 (CalibDetailsBmp581) ---------------------------------------------------------------

/// CalibDetailsBmp581.calibratePressureSensorData: a BMP581 compensates itself, so its words are
/// only scaled, pressure (unsigned) by 64 and temperature, read as unsigned 24 bits and
/// sign-extended here (signExtend24, DEV-1102), by 65536: (pressure in Pa, temperature in deg C).
pub fn bmp581(up: f64, ut: f64) -> (f64, f64) {
    let bits = (ut as i64) & 0xFFFFFF;
    let signed = if bits & 0x800000 != 0 {
        bits - 0x1000000
    } else {
        bits
    };
    (up / 64.0, signed as f64 / 65536.0)
}

/// Math.pow(x, n) for n = 2, 3, 4, rounded once, as Math.pow is. Some fits cancel terms of some
/// 10^5 down to a percentage, so a power rounded twice, as `powf` or repeated multiplication may
/// give, moves the result by about 1e-10. The square is kept exactly as a double-double (hi + lo)
/// and multiplied out with fused multiply-adds.
pub fn math_pow(x: f64, n: u32) -> f64 {
    let hi = x * x;
    let lo = x.mul_add(x, -hi);
    match n {
        2 => hi,
        3 => {
            let p = hi * x;
            p + (hi.mul_add(x, -p) + lo * x)
        }
        4 => {
            let p = hi * hi;
            p + (hi.mul_add(hi, -p) + 2.0 * hi * lo)
        }
        _ => unreachable!("only squares, cubes and fourth powers"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CalibDetailsBmp390.main's worked example, and what the Java prints for it.
    #[test]
    fn bmp390_matches_the_java_example() {
        let coefficients = [
            0xE7, 0x6B, 0xF0, 0x4A, 0xF9, 0xAB, 0x1C, 0x9B, 0x15, 0x06, 0x01, 0xD2, 0x49, 0x18,
            0x5F, 0x03, 0xFA, 0x3A, 0x0F, 0x07, 0xF5,
        ];
        let b = Bmp390::parse(&coefficients).unwrap();
        assert_eq!(b.t[0], 27623.0 / 0.00390625);
        let (pressure, temperature) = b.compensate(0x640D00 as f64, 0x7FBA00 as f64);
        assert!((80000.0..110000.0).contains(&pressure), "{}", pressure);
        assert!((15.0..35.0).contains(&temperature), "{}", temperature);
    }

    #[test]
    fn gsr_auto_range_takes_the_range_from_the_word() {
        let g = gsr((2 << 14 | 2000) as f64, GSR_AUTO_RANGE);
        assert_eq!((g.range, g.code), (2, 2000.0));
        // An open circuit on range 0 reads as range 3 at the limit, not as the 8 kOhm floor.
        let open = gsr(100.0, GSR_AUTO_RANGE);
        assert_eq!(open.range, 0);
        assert_eq!(open.kohms, gsr_amplifier_kohms(683.0, 3));
        assert!(open.kohms > 4000000.0);
    }

    #[test]
    fn exg_gain_codes() {
        let mut chip = ExgChip::default();
        chip.registers[3] = 0x15;
        chip.registers[4] = 0x60;
        assert_eq!((chip.gain(0), chip.gain(1)), (1, 12));
        assert_eq!((chip.input(0), chip.input(1)), (5, 0));
    }
}
