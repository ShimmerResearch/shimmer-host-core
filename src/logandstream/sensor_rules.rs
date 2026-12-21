//! Turning sensors on and off in the configuration bytes (DEV-1256), with the Java driver's rules
//! (ShimmerDevice.setSensorEnabledState): the sensors a change conflicts with turned off, each
//! sensor's defaults, and the expansion board's power.
//!
//! The bytes hold which sensors are on as bits (bytes 3-5), the derived channels and algorithms
//! as derived-sensor bits (bytes 31-33, 118-122), and the ExG chips' modes in their registers. The
//! driver reads them into its sensor map (configBytesParse), changes the map, and writes the bits
//! back from it (refreshEnabledSensorsFromSensorMap). So a change here owns every bit of bytes 3-5
//! that a Java sensor has, and of the derived-sensor bits those of the derived channels (a PPG's,
//! the bridge amplifier's probes) and of the algorithms the driver turns off when a sensor they
//! need goes (the orientation and the gyro's on-the-fly calibration,
//! algorithmRequiredSensorCheck). The other derived-sensor bits stay the device's. The ExG chips'
//! enable bits (four of bytes 3 and 5) and registers are `exg::apply_sensor_defaults`'s, which
//! this module calls where the driver calls setDefaultConfigForSensor for an ExG sensor.

use crate::logandstream::configure::Configuration;
use crate::logandstream::exg;
use crate::logandstream::model::{Feature, Imu, SHIMMER_3R};
use crate::logandstream::sensors::{exg_mode, ExgChip, ExgMode};
use crate::logandstream::settings::{CALIBRATION_ALT_ACCEL, SETUP_0, SETUP_1, SETUP_2, SETUP_3};

/// Which expansion boards carry a sensor, from each SensorDetailsRef's compatible versions, for
/// the firmware the library supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Boards {
    Any,
    Never,
    /// A Shimmer3R whose board carries the ADXL371, or the LIS3MDL.
    HighG,
    AltMag,
    /// On a Shimmer3, any of these boards; on a Shimmer3R, any of these from the revision given.
    Of(&'static [u8], &'static [(u8, u8)]),
}

const GSR_BOARDS: Boards = Boards::Of(&[14, 48], &[(48, 3), (14, 0)]);
const INT_A1_BOARDS: Boards = Boards::Of(&[36, 38], &[(38, 3), (44, 0)]);
const INT_A12_BOARDS: Boards =
    Boards::Of(&[36, 38, 14, 48, 44], &[(38, 3), (14, 0), (48, 3), (44, 0)]);
const INT_A14_BOARDS: Boards = Boards::Of(&[36, 38, 44], &[(38, 3), (44, 0)]);
const EXG_BOARDS: Boards = Boards::Of(&[37, 47, 59], &[(47, 3)]);
const RESPIRATION_BOARDS: Boards = Boards::Of(&[47], &[(47, 3)]);
const BRIDGE_BOARDS: Boards = Boards::Of(&[8, 49], &[(49, 3)]);
const DELUXE_BOARDS: Boards = Boards::Of(&[38], &[(38, 3)]);

/// One of the Java driver's sensors (Configuration.Shimmer3.SENSOR_ID), as its SensorDetailsRef
/// describes it.
struct Sensor {
    /// The Java sensor ID; for the inertial sensors and pressure the Shimmer3's (the Shimmer3R's
    /// LSM6DSV, LIS2DW12, LIS2MDL, ADXL371, LIS3MDL and BMP390 or BMP581 take their places).
    id: u16,
    /// The library's key; for an input behind a PPG, which a host does not turn on itself, the
    /// PPG's.
    key: &'static str,
    /// An input behind a PPG, or a part LogAndStream does not have.
    hidden: bool,
    /// Its bit of bytes 3-5.
    bit: u32,
    /// For a derived channel, its derived-sensor bit, which says what its input is.
    derived: u64,
    /// It needs the internal expansion board's power.
    power: bool,
    /// The sensors it turns off (mListOfSensorIdsConflicting).
    conflicts: &'static [u16],
    boards: Boards,
    /// For a PPG: its inputs, in the order the driver picks the one it is on (the one on, else
    /// the last).
    inputs: &'static [u16],
}

const fn sensor(id: u16, key: &'static str, bit: u32) -> Sensor {
    Sensor {
        id,
        key,
        hidden: false,
        bit,
        derived: 0,
        power: false,
        conflicts: &[],
        boards: Boards::Any,
        inputs: &[],
    }
}

const fn powered(
    id: u16,
    key: &'static str,
    bit: u32,
    conflicts: &'static [u16],
    boards: Boards,
) -> Sensor {
    Sensor {
        power: true,
        conflicts,
        boards,
        ..sensor(id, key, bit)
    }
}

const fn ppg_input(
    id: u16,
    key: &'static str,
    bit: u32,
    derived: u64,
    conflicts: &'static [u16],
    boards: Boards,
) -> Sensor {
    Sensor {
        hidden: true,
        derived,
        ..powered(id, key, bit, conflicts, boards)
    }
}

const fn ppg(id: u16, key: &'static str, inputs: &'static [u16], boards: Boards) -> Sensor {
    Sensor {
        inputs,
        ..powered(id, key, 0, &[], boards)
    }
}

// Java sensor IDs.
const ACCEL_LN: u16 = 2;
const GYRO: u16 = 30;
const MAG: u16 = 32;
const ACCEL_WR: u16 = 31;
const ALT_ACCEL: u16 = 33;
const ALT_MAG: u16 = 34;
const MPU_TEMPERATURE: u16 = 35;
const PRESSURE: u16 = 36;
const GSR: u16 = 19;
const INT_A1: u16 = 17;
const INT_A12: u16 = 7;
const INT_A13: u16 = 10;
const INT_A14: u16 = 13;
const BRIDGE_AMP: u16 = 15;
const RESISTANCE_AMP: u16 = 16;
const SKIN_TEMPERATURE: u16 = 104;
const PPG_A12: u16 = 8;
const PPG_A13: u16 = 11;
const PPG1_A12: u16 = 9;
const PPG1_A13: u16 = 12;
const PPG2_A1: u16 = 18;
const PPG2_A14: u16 = 14;
const ECG: u16 = 100;
const EMG: u16 = 101;
const EXG_TEST: u16 = 102;
const EXG_RESPIRATION: u16 = 103;
const EXG_THREE_UNIPOLAR: u16 = 106;
const EXG_CUSTOM: u16 = 116;
const EXG_IDS: [u16; 6] = [
    ECG,
    EMG,
    EXG_TEST,
    EXG_RESPIRATION,
    EXG_CUSTOM,
    EXG_THREE_UNIPOLAR,
];

/// How many of the driver's sensors `SENSORS` holds.
const COUNT: usize = 35;

/// The ExG chips' channels' bits: chip 1 and 2 at 24 bits, chip 1 and 2 at 16 bits.
const EXG_BITS: [u32; 4] = [0x10, 0x08, 0x10_0000, 0x08_0000];

/// The sensors' map (Configuration.Shimmer3.mSensorMapRef and each sensor class's), the conflicts
/// and boards as each SensorDetailsRef lists them.
static SENSORS: [Sensor; COUNT] = [
    sensor(ACCEL_LN, "accel_ln", 0x80),
    sensor(GYRO, "gyro", 0x40),
    sensor(MAG, "mag", 0x20),
    sensor(ACCEL_WR, "accel_wr", 0x1000),
    Sensor {
        boards: Boards::HighG,
        ..sensor(ALT_ACCEL, "alt_accel", 0x40_0000)
    },
    Sensor {
        boards: Boards::AltMag,
        ..sensor(ALT_MAG, "alt_mag", 0x20_0000)
    },
    Sensor {
        hidden: true,
        boards: Boards::Never,
        ..sensor(MPU_TEMPERATURE, "mpu9x50_temperature", 0x2_0000)
    },
    sensor(PRESSURE, "pressure", 0x4_0000),
    sensor(3, "battery", 0x2000),
    sensor(4, "ext_exp_adc_a7", 0x02),
    sensor(5, "ext_exp_adc_a6", 0x01),
    sensor(6, "ext_exp_adc_a15", 0x800),
    Sensor {
        conflicts: &[113, 18, 14, 16, 104, 19, 100, 101, 102, 116, 103, 106],
        boards: INT_A1_BOARDS,
        ..sensor(INT_A1, "int_exp_adc_a1", 0x400)
    },
    Sensor {
        conflicts: &[105, 8, 11, 110, 9, 12, 100, 101, 102, 116, 103, 106, 16, 15],
        boards: INT_A12_BOARDS,
        ..sensor(INT_A12, "int_exp_adc_a12", 0x200)
    },
    Sensor {
        conflicts: &[105, 8, 11, 110, 9, 12, 100, 101, 102, 116, 103, 106, 16, 15],
        boards: INT_A12_BOARDS,
        ..sensor(INT_A13, "int_exp_adc_a13", 0x100)
    },
    Sensor {
        conflicts: &[113, 18, 14, 19, 100, 101, 102, 116, 103, 106, 16, 15],
        boards: INT_A14_BOARDS,
        ..sensor(INT_A14, "int_exp_adc_a14", 0x80_0000)
    },
    powered(
        GSR,
        "gsr",
        0x04,
        &[17, 13, 100, 101, 102, 116, 103, 106, 16, 15],
        GSR_BOARDS,
    ),
    powered(
        ECG,
        "ecg",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 101, 102, 116, 103, 106],
        EXG_BOARDS,
    ),
    powered(
        EMG,
        "emg",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 100, 102, 116, 103, 106],
        EXG_BOARDS,
    ),
    powered(
        EXG_TEST,
        "exg_test",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 100, 101, 116, 103, 106],
        EXG_BOARDS,
    ),
    powered(
        EXG_RESPIRATION,
        "exg_respiration",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 100, 101, 116, 102, 106],
        RESPIRATION_BOARDS,
    ),
    powered(
        EXG_CUSTOM,
        "exg_custom",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 100, 101, 102, 103, 106],
        EXG_BOARDS,
    ),
    powered(
        EXG_THREE_UNIPOLAR,
        "exg_three_unipolar",
        0,
        &[17, 7, 10, 13, 19, 16, 15, 100, 101, 102, 103, 116],
        EXG_BOARDS,
    ),
    powered(
        BRIDGE_AMP,
        "bridge_amp",
        0x8000,
        &[7, 10, 13, 19, 100, 101, 102, 116, 103, 106],
        BRIDGE_BOARDS,
    ),
    Sensor {
        derived: 0x01,
        ..powered(
            RESISTANCE_AMP,
            "resistance_amp",
            0x400,
            &[17, 7, 104, 19, 100, 101, 102, 116, 103, 106],
            BRIDGE_BOARDS,
        )
    },
    Sensor {
        derived: 0x02,
        ..powered(
            SKIN_TEMPERATURE,
            "skin_temperature_probe",
            0x400,
            &[17, 7, 16, 19, 100, 101, 102, 116, 103, 106],
            BRIDGE_BOARDS,
        )
    },
    ppg(105, "ppg", &[PPG_A12, PPG_A13], GSR_BOARDS),
    ppg_input(
        PPG_A12,
        "ppg",
        0x200,
        0x04,
        &[17, 13, 100, 101, 102, 116, 103, 106, 16, 15, 11, 7, 10],
        GSR_BOARDS,
    ),
    ppg_input(
        PPG_A13,
        "ppg",
        0x100,
        0x04,
        &[17, 13, 100, 101, 102, 116, 103, 106, 16, 15, 8, 7, 10],
        GSR_BOARDS,
    ),
    ppg(110, "ppg1", &[PPG1_A12, PPG1_A13], DELUXE_BOARDS),
    ppg_input(
        PPG1_A12,
        "ppg1",
        0x200,
        0x08,
        &[19, 100, 101, 102, 116, 103, 106, 16, 15, 12, 7, 10],
        DELUXE_BOARDS,
    ),
    ppg_input(
        PPG1_A13,
        "ppg1",
        0x100,
        0x08,
        &[19, 100, 101, 102, 103, 106, 16, 15, 9, 7, 10],
        DELUXE_BOARDS,
    ),
    ppg(113, "ppg2", &[PPG2_A1, PPG2_A14], DELUXE_BOARDS),
    ppg_input(
        PPG2_A1,
        "ppg2",
        0x400,
        0x10,
        &[19, 100, 101, 102, 103, 106, 16, 15, 14, 17, 13],
        DELUXE_BOARDS,
    ),
    ppg_input(
        PPG2_A14,
        "ppg2",
        0x80_0000,
        0x10,
        &[19, 100, 101, 102, 116, 103, 106, 16, 15, 18, 17, 13],
        DELUXE_BOARDS,
    ),
];

/// The derived-sensor bits of the algorithms the driver turns off when a sensor they need goes
/// (Configuration.Shimmer3.DerivedSensorsBitMask; OrientationModule6DOF and 9DOF,
/// GyroOnTheFlyCalModule), with the sensors each needs and a name for the note.
const ALGORITHMS: [(u64, &[u16], &str); 5] = [
    (
        3 << 22,
        &[ACCEL_LN, GYRO],
        "6DOF orientation from the low-noise accel",
    ),
    (
        3 << 18,
        &[ACCEL_WR, GYRO],
        "6DOF orientation from the wide-range accel",
    ),
    (
        3 << 20,
        &[ACCEL_LN, GYRO, MAG],
        "9DOF orientation from the low-noise accel",
    ),
    (
        3 << 16,
        &[ACCEL_WR, GYRO, MAG],
        "9DOF orientation from the wide-range accel",
    ),
    (1 << 29, &[GYRO], "the gyro's on-the-fly calibration"),
];
/// Those algorithms' bits: the orientation's 16-23 and the gyro calibration's 29.
const ALGORITHM_BITS: u64 = 0x20FF_0000;
/// The derived channels' bits.
const CHANNEL_BITS: u64 = 0x1F;

fn index(id: u16) -> usize {
    SENSORS.iter().position(|s| s.id == id).unwrap()
}

fn is_exg(id: u16) -> bool {
    EXG_IDS.contains(&id)
}

/// The sensors' state as the driver's sensor map holds it, with what it remembers beside the
/// map: the MPU9x50's low-power mode, and the algorithms on.
struct Rules {
    on: [bool; COUNT],
    /// SensorMPU9X50.mLowPowerGyro.
    mpu_low_power: bool,
    /// The algorithms' derived-sensor bits.
    algorithms: u64,
}

impl Rules {
    /// As configBytesParse reads the bytes into the sensor map
    /// (sensorMapUpdateFromEnabledSensorsVars and its special cases): a sensor is on if its bit
    /// is, a derived channel if its derived-sensor bit is too, and an internal ADC is not while
    /// a derived channel on its input is (handleSpecCasesBeforeSensorMapUpdatePerSensor); the ExG
    /// sensor on is the mode the registers hold, if a chip's channel is on
    /// (internalCheckExgModeAndUpdateSensorMap); a PPG is on if an input is.
    fn read(config: &Configuration) -> Rules {
        let b = &config.bytes;
        let bits = b[3] as u32 | (b[4] as u32) << 8 | (b[5] as u32) << 16;
        let derived = derived_sensors(config);
        let exg = EXG_BITS.map(|bit| bits & bit != 0);
        let chip = |at: usize| {
            let mut registers = [0u8; 10];
            registers.copy_from_slice(&b[at..at + 10]);
            ExgChip { registers }
        };
        let mode = exg
            .contains(&true)
            .then(|| match exg_mode(&[chip(10), chip(20)], exg) {
                ExgMode::Ecg => ECG,
                ExgMode::Respiration => EXG_RESPIRATION,
                ExgMode::Emg => EMG,
                ExgMode::TestSignal => EXG_TEST,
                ExgMode::ThreeUnipolar => EXG_THREE_UNIPOLAR,
                ExgMode::Custom => EXG_CUSTOM,
            });
        let derived_on = |s: &Sensor| derived & s.derived == s.derived;
        let mut on = [false; COUNT];
        for (i, s) in SENSORS.iter().enumerate() {
            on[i] = if is_exg(s.id) {
                mode == Some(s.id)
            } else if [INT_A1, INT_A12, INT_A13, INT_A14].contains(&s.id)
                && s.conflicts.iter().any(|&c| {
                    let c = &SENSORS[index(c)];
                    c.derived != 0 && derived_on(c)
                })
            {
                false
            } else {
                bits & s.bit != 0 && derived_on(s)
            };
        }
        for (i, s) in SENSORS.iter().enumerate() {
            if !s.inputs.is_empty() {
                on[i] = s.inputs.iter().any(|&input| on[index(input)]);
            }
        }
        Rules {
            on,
            mpu_low_power: b[SETUP_1] == 0xFF,
            algorithms: derived & ALGORITHM_BITS,
        }
    }

    fn on(&self, id: u16) -> bool {
        self.on[index(id)]
    }

    /// ShimmerDevice.setSensorEnabledState and setSensorEnabledStateCommon.
    fn turn(&mut self, config: &mut Configuration, i: usize, on: bool) {
        let mut i = i;
        if !SENSORS[i].inputs.is_empty() {
            // ShimmerObject.handleSpecCasesBeforeSetSensorState: a PPG turns its input.
            self.on[i] = on;
            i = self.input(i);
        }
        self.on[i] = on;
        // An ExG sensor going on takes its mode before the one it replaces goes off: the driver
        // marks it on in its map first, so the other's clearExgConfig does not run, and the
        // bytes must show the new mode before `exg::apply_sensor_defaults` turns the other off.
        let exg_first = on && is_exg(SENSORS[i].id);
        if exg_first {
            self.defaults(config, i, true);
        }
        // sensorMapConflictCheckandCorrect, whether the sensor goes on or off.
        for &c in SENSORS[i].conflicts {
            let c = index(c);
            self.on[c] = false;
            self.defaults(config, c, false);
        }
        self.correct_hardware(config);
        if !exg_first {
            self.defaults(config, i, self.on[i]);
        }
        // refreshEnabledSensorsFromSensorMap, then algorithmRequiredSensorCheck.
        self.correct_hardware(config);
        for (bits, needs, _) in ALGORITHMS {
            if needs.iter().any(|&id| !self.on(id)) {
                self.algorithms &= !bits;
            }
        }
    }

    /// The input a PPG turns: the one it is on, else its default (mPpgAdcSelectionGsrBoard and
    /// the Proto3 Deluxe's two, as handleSpecCasesAfterSensorMapUpdateFromEnabledSensors sets
    /// them).
    fn input(&self, i: usize) -> usize {
        let inputs = SENSORS[i].inputs;
        let default = if SENSORS[i].id == 113 {
            inputs[0]
        } else {
            inputs[1]
        };
        let id = inputs
            .iter()
            .copied()
            .find(|&id| self.on(id))
            .unwrap_or(default);
        index(id)
    }

    /// sensorMapCheckandCorrectHwDependencies: each sensor the board does not have turned off,
    /// with its defaults. On a Shimmer3 that includes the MPU9x50's accel and motion-processing
    /// channels, which the Java driver offers on a Shimmer4 only (SensorMPU9150, SensorMPU9250:
    /// listOfCompatibleVersionInfoShimmer4) and turns off on every Shimmer3, so each change
    /// re-derives the gyro's rate (SensorMPU9X50.setDefaultMpu9150AccelSensorConfig and
    /// setDefaultMpu9150MplSensorConfig).
    fn correct_hardware(&mut self, config: &mut Configuration) {
        for (i, s) in SENSORS.iter().enumerate() {
            if s.boards != Boards::Any && present(config, s) && !fitted(config, s) {
                self.on[i] = false;
                self.defaults(config, i, false);
            }
        }
    }

    /// setDefaultConfigForSensor: what each sensor sets when it goes on or off, as its sensor
    /// class or ShimmerObject sets it.
    fn defaults(&mut self, config: &mut Configuration, i: usize, on: bool) {
        let s = &SENSORS[i];
        let r3 = config.device.hardware_version == SHIMMER_3R;
        let rate = config.java_sampling_rate();
        match s.id {
            // ShimmerObject.setDefaultGsrSensorConfig: auto-range.
            GSR if !on => config.set_field(SETUP_3, 1, 0x07, 4),
            // ShimmerObject.setDefault*Configuration: the mode's channels (the ExG enable bits)
            // and registers; or clearExgConfig once none is on. The ExG area's.
            id if is_exg(id) => exg::apply_sensor_defaults(config, s.key, on),
            // SensorLSM6DSV.setDefaultLSM6DSVAccelSensorConfig: range 0. The LSM6DSV runs the
            // low-noise accel and the gyro at one rate, so the accel turned on while the gyro is
            // off also takes the rate the sampling rate needs, where the driver sets the range
            // alone and leaves the rate as it stands: power-down, or 1.875 Hz, which firmware
            // before LogAndStream v1.01.014 runs as is and later firmware raises
            // (ShimConfig_checkAndCorrectConfig). Turned off while the gyro is off, it is
            // power-down, as the gyro turned off last leaves it; the driver leaves the rate.
            ACCEL_LN if on && r3 => {
                config.set_accel_ln_range(0);
                if !self.on(GYRO) {
                    config.bytes[SETUP_1] = lsm6dsv_rate(true, rate, false);
                }
            }
            ACCEL_LN if r3 && !self.on(GYRO) => {
                config.bytes[SETUP_1] = lsm6dsv_rate(false, rate, false);
            }
            GYRO if r3 => {
                // setDefaultLSM6DSVGyroSensorConfig: range 1, and the rate for the sampling rate.
                // Not its low-power mode when the gyro goes off: that is the rate the low-noise
                // accel runs at too, and 1.875 Hz while it stays on repeats each reading about
                // 27 times at 51.2 Hz on firmware before LogAndStream v1.01.014, which raises it
                // to cover the sampling rate (ShimConfig_checkAndCorrectConfig). With both off it
                // is power-down, as the driver has it.
                let imu_on = self.on(GYRO) || self.on(ACCEL_LN);
                config.bytes[SETUP_1] = lsm6dsv_rate(imu_on, rate, false);
                config.set_gyro_range(1);
            }
            GYRO => {
                // SensorMPU9X50.setDefaultMpu9150GyroSensorConfig, its accel off.
                self.mpu_low_power = !on;
                config.bytes[SETUP_1] = mpu9x50_rate(self.on(GYRO), rate, self.mpu_low_power);
                config.set_gyro_range(1);
            }
            MAG if !r3 => {
                // SensorLSM303.setDefaultLsm303MagSensorConfig; the LSM303AH has one range.
                if !on && config.device.imu == Imu::Shimmer3 {
                    config.set_mag_range(1);
                }
                let code = lsm303_mag_rate(config.device.imu, self.on(MAG), rate, !on);
                config.set_field(SETUP_2, 2, 0x07, code);
            }
            ACCEL_WR => {
                // SensorLSM303 and SensorLIS2DW12.setDefault*AccelSensorConfig.
                if !on {
                    config.set_wr_accel_range(0);
                }
                config.set_wr_accel_low_power(!on, self.on(ACCEL_WR));
            }
            ALT_ACCEL if !r3 => {
                // SensorMPU9X50.setDefaultMpu9150AccelSensorConfig(false).
                if !self.on(GYRO) {
                    self.mpu_low_power = true;
                    config.bytes[SETUP_1] = 0xFF;
                }
                config.set_field(SETUP_3, 6, 0x03, 0);
            }
            // SensorADXL371.setDefaultAdxl371AccelSensorConfig: its one range, so only its
            // calibration in use.
            ALT_ACCEL if on => config.rewrite_calibration_block(CALIBRATION_ALT_ACCEL),
            // SensorLIS3MDL.setDefaultLisMagAltSensorConfig.
            ALT_MAG if on && r3 => config.set_alt_mag_range(0),
            MPU_TEMPERATURE if self.on(GYRO) => {
                // SensorMPU9X50.setDefaultMpu9150MplSensorConfig(false).
                config.bytes[SETUP_1] = mpu9x50_rate(true, rate, self.mpu_low_power);
            }
            // SensorBMP180, 280, 390 and 581.setDefault*PressureSensorConfig.
            PRESSURE if !on => config.set_pressure_resolution(0),
            _ => {}
        }
    }

    /// The sensor that needs the internal expansion power, if one is on: of those the board
    /// has, as the driver turns the others off before it decides (configBytesGenerate).
    fn needs_power(&self, config: &Configuration) -> Option<&'static str> {
        SENSORS
            .iter()
            .enumerate()
            .find(|&(i, s)| s.power && self.on[i] && fitted(config, s))
            .map(|(_, s)| s.key)
    }

    /// checkIfInternalExpBrdPowerIsNeeded: on while a sensor that needs it is on; as `requested`
    /// while only an internal ADC is, which may be wired to something that does; else off.
    fn expansion_power(&self, config: &Configuration, requested: u8) -> u8 {
        let adc_on = [INT_A1, INT_A12, INT_A13, INT_A14]
            .iter()
            .any(|&id| self.on(id) && fitted(config, &SENSORS[index(id)]));
        match (self.needs_power(config), adc_on) {
            (Some(_), _) => 1,
            (None, true) => requested,
            (None, false) => 0,
        }
    }

    /// The bits back into the bytes, as refreshEnabledSensorsFromSensorMap and configBytesGenerate
    /// write them: bytes 3-5 from the map, every bit a Java sensor has (the ExG chips' channels
    /// are `exg::apply_sensor_defaults`'s); the derived channels' and the algorithms'
    /// derived-sensor bits; the expansion power.
    fn write(&self, config: &mut Configuration) {
        let known = SENSORS.iter().fold(0, |m, s| m | s.bit);
        let b = &config.bytes;
        let mut bits = (b[3] as u32 | (b[4] as u32) << 8 | (b[5] as u32) << 16) & !known;
        let mut derived = self.algorithms;
        for (i, s) in SENSORS.iter().enumerate() {
            if self.on[i] {
                bits |= s.bit;
                derived |= s.derived;
            }
        }
        let power = self.expansion_power(config, config.bits(SETUP_3, 0, 0x01));
        let held = derived_sensors(config);
        let derived_bytes = config.device.derived_sensor_bytes();
        let b = &mut config.bytes;
        b[3..6].copy_from_slice(&bits.to_le_bytes()[..3]);
        let owned = if b[31] == 0xFF && b[32] == 0xFF {
            u64::MAX // the driver read them as unset, and writes all eight
        } else {
            CHANNEL_BITS | ALGORITHM_BITS
        };
        let derived = (held & !owned) | (derived & owned);
        for (k, &at) in derived_bytes.iter().enumerate() {
            b[at] = (derived >> (8 * k)) as u8;
        }
        config.set_field(SETUP_3, 0, 0x01, power);
    }
}

/// The derived-sensor bits, as ShimmerObject.parseEnabledDerivedSensorsForMaps reads them: none
/// unless bytes 31 and 32 are both set (not 0xFF); from bytes 31-33 then 118-122, or 31-33 alone
/// on firmware with three (`DeviceModel::derived_sensor_bytes`).
fn derived_sensors(config: &Configuration) -> u64 {
    let b = &config.bytes;
    if b[31] == 0xFF && b[32] == 0xFF {
        return 0;
    }
    config
        .device
        .derived_sensor_bytes()
        .iter()
        .enumerate()
        .fold(0, |d, (k, &at)| d | (b[at] as u64) << (8 * k))
}

/// The release can write the sensor: one that is a derived channel, or reads one, needs the
/// derived-sensor bytes, which a Shimmer3 release without configuration memory has no command for
/// (the Java driver's writeDerivedChannels is from version code 6; `setting_commands`).
fn offered(config: &Configuration, s: &Sensor) -> bool {
    config.device.has(Feature::ConfigurationMemory)
        || (s.derived == 0 && s.inputs.iter().all(|&i| SENSORS[index(i)].derived == 0))
}

/// The sensor is in the driver's map for this device: the Shimmer3R's ADXL371 and LIS3MDL only
/// where the board carries them, and the MPU9x50's temperature only on a Shimmer3.
fn present(config: &Configuration, s: &Sensor) -> bool {
    let r3 = config.device.hardware_version == SHIMMER_3R;
    match s.boards {
        Boards::HighG | Boards::AltMag if r3 => fitted(config, s),
        Boards::Never => !r3,
        _ => true,
    }
}

/// The board carries the sensor (ShimmerDevice.isVerCompatibleWithAnyOf). A Shimmer3R's needs
/// LogAndStream v0.1.0 or later, except on an SR14 board.
fn fitted(config: &Configuration, s: &Sensor) -> bool {
    let d = &config.device;
    let [board, rev, _] = d.expansion_board;
    match s.boards {
        Boards::Any => true,
        Boards::Never => false,
        Boards::HighG => d.has_high_g_accel(),
        Boards::AltMag => d.has_alt_mag(),
        Boards::Of(_, shimmer3r) if d.hardware_version == SHIMMER_3R => {
            shimmer3r.iter().any(|&(b, min_rev)| {
                b == board && rev >= min_rev && (b == 14 || d.firmware_version >= (0, 1, 0))
            })
        }
        Boards::Of(shimmer3, _) => shimmer3.contains(&board),
    }
}

/// SensorMPU9X50.setMPU9150GyroAccelRateFromFreq: the divider of the gyro's 8 kHz output (its
/// low-pass filter off), or 255 (31.25 Hz) in low-power mode or while the gyro is off.
fn mpu9x50_rate(on: bool, rate: f64, low_power: bool) -> u8 {
    if !on || low_power {
        return 0xFF;
    }
    (8000.0 / rate.clamp(4.0, 8000.0) - 1.0).floor().min(255.0) as u8
}

/// SensorLSM6DSV.getGyroRateFromFreq: power-down while off, 1.875 Hz in low-power mode.
fn lsm6dsv_rate(on: bool, rate: f64, low_power: bool) -> u8 {
    const LADDER: [(f64, u8); 10] = [
        (7.5, 2),
        (30.0, 4),
        (60.0, 5),
        (120.0, 6),
        (240.0, 7),
        (480.0, 8),
        (960.0, 9),
        (1920.0, 10),
        (3840.0, 11),
        (7680.0, 12),
    ];
    match (on, low_power) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => LADDER
            .iter()
            .find(|&&(limit, _)| rate <= limit)
            .map_or(0, |&(_, code)| code),
    }
}

/// SensorLSM303DLHC and SensorLSM303AH.getMagRateFromFreq: low-power mode's fastest is 15 Hz on
/// the LSM303DLHC and 20 Hz on the LSM303AH (Shimmer's choice).
fn lsm303_mag_rate(imu: Imu, on: bool, rate: f64, low_power: bool) -> u8 {
    if !on {
        return 0;
    }
    if imu == Imu::Shimmer3 {
        match rate {
            r if r <= 0.75 => 0,
            r if r <= 1.0 => 1,
            r if r <= 3.0 => 2,
            r if r <= 7.5 => 3,
            r if r <= 15.0 || low_power => 4,
            r if r <= 30.0 => 5,
            r if r <= 75.0 => 6,
            _ => 7,
        }
    } else {
        match rate {
            r if r < 10.0 => 0,
            r if r < 20.0 || low_power => 1,
            r if r < 50.0 => 2,
            _ => 3,
        }
    }
}

/// The rate each LSM6DSV code runs at (SensorLSM6DSV.ListofLSM6DSVGyroRate); none for power-down
/// or a code it does not have.
fn lsm6dsv_hz(code: u8) -> Option<f64> {
    const HZ: [f64; 12] = [
        1.875, 7.5, 12.0, 30.0, 60.0, 120.0, 240.0, 480.0, 960.0, 1920.0, 3840.0, 7680.0,
    ];
    HZ.get((code as usize).wrapping_sub(1)).copied()
}

/// The most a LIS2DW12 delivers in any of its low-power modes.
const LIS2DW12_LOW_POWER_MAX_HZ: f64 = 200.0;

/// The rate a LIS2DW12 code runs at in its mode (SensorLIS2DW12.ListofLIS2DW12AccelRateHpm and
/// ListofLIS2DW12AccelRateLpm; the firmware's ShimConfig_lis2dw12OdrToHz agrees): code 1 is
/// 12.5 Hz in high-performance mode and 1.6 Hz in a low-power one, and codes 7-9 give 200 Hz in a
/// low-power mode. None for power-down or a code it does not have.
fn lis2dw12_hz(code: u8, high_performance: bool) -> Option<f64> {
    const HIGH_PERFORMANCE: [f64; 9] = [12.5, 12.5, 25.0, 50.0, 100.0, 200.0, 400.0, 800.0, 1600.0];
    const LOW_POWER: [f64; 9] = [1.6, 12.5, 25.0, 50.0, 100.0, 200.0, 200.0, 200.0, 200.0];
    let table = if high_performance {
        &HIGH_PERFORMANCE
    } else {
        &LOW_POWER
    };
    table.get((code as usize).wrapping_sub(1)).copied()
}

impl Configuration {
    /// The sensors this device can turn on: those its hardware and expansion board carry, by the
    /// library's keys (the ExG chips' modes by `exg::EXG_SENSORS`).
    pub fn sensors(&self) -> Vec<&'static str> {
        SENSORS
            .iter()
            .filter(|s| !s.hidden && present(self, s) && fitted(self, s) && offered(self, s))
            .map(|s| s.key)
            .collect()
    }

    fn sensor_index(&self, key: &str) -> Option<usize> {
        SENSORS
            .iter()
            .position(|s| {
                s.key == key && !s.hidden && present(self, s) && fitted(self, s) && offered(self, s)
            })
    }

    /// Whether the sensor is on, as the Java driver reads the bytes (configBytesParse); None for a
    /// sensor this device does not have.
    pub fn sensor_enabled(&self, key: &str) -> Option<bool> {
        let i = self.sensor_index(key)?;
        Some(Rules::read(self).on[i])
    }

    /// Turns a sensor on or off as the Java driver's setSensorEnabledState does: whether it goes
    /// on or off, the sensors it conflicts with go off; the sensors the board does not have go
    /// off; each sensor that changed takes its defaults (a rate re-derived, a range reset, the
    /// ExG chips' registers, through `exg::apply_sensor_defaults`); the expansion power follows
    /// the sensors that need it; and an algorithm that needs a sensor now off goes off. Ok holds
    /// one plain note for each other change the rules made. Refused for a sensor this device does
    /// not have.
    pub fn set_sensor_enabled(&mut self, key: &str, on: bool) -> Result<Vec<String>, String> {
        let i = self
            .sensor_index(key)
            .ok_or_else(|| format!("this device has no sensor {}", key))?;
        let before = Rules::read(self);
        let settings: Vec<(&'static str, Option<i64>)> = self
            .settings()
            .iter()
            .filter(|s| s.key != "internal_exp_power")
            .map(|s| (s.key, self.get(s.key)))
            .collect();
        let power_before = self.bits(SETUP_3, 0, 0x01);
        let turned = if SENSORS[i].inputs.is_empty() {
            i
        } else {
            before.input(i)
        };
        let mut rules = Rules::read(self);
        rules.turn(self, i, on);
        rules.write(self);

        let mut notes = Vec::new();
        let mut noted: Vec<&str> = vec![key];
        for (j, s) in SENSORS.iter().enumerate() {
            if before.on[j] == rules.on[j] || noted.contains(&s.key) || !present(self, s) {
                continue;
            }
            noted.push(s.key);
            let why = if !fitted(self, s) {
                ": this board does not have it".to_string()
            } else if SENSORS[turned].conflicts.contains(&s.id) {
                format!(": it conflicts with {}", key)
            } else {
                String::new()
            };
            let state = if rules.on[j] { "on" } else { "off" };
            notes.push(format!("{} turned {}{}", s.key, state, why));
        }
        let power = self.bits(SETUP_3, 0, 0x01);
        if power != power_before {
            notes.push(match rules.needs_power(self) {
                Some(needs) => format!("internal_exp_power turned on: {} needs it", needs),
                None if power == 1 => "internal_exp_power turned on".to_string(),
                None => "internal_exp_power turned off: nothing on needs it".to_string(),
            });
        }
        for (bits, needs, name) in ALGORITHMS {
            if before.algorithms & bits != 0 && rules.algorithms & bits == 0 {
                let gone: Vec<&str> = needs
                    .iter()
                    .filter(|&&id| !rules.on(id))
                    .map(|&id| SENSORS[index(id)].key)
                    .collect();
                notes.push(format!(
                    "{} turned off: it needs {}",
                    name,
                    gone.join(" and ")
                ));
            }
        }
        for (k, value) in settings {
            let now = self.get(k);
            if let (true, Some(v)) = (now != value, now) {
                notes.push(format!("{} set to {}", k, v));
            }
        }
        Ok(notes)
    }

    /// What the bytes as they stand break, one plain sentence each: sensors that are on together
    /// though they conflict, a sensor on that the board does not have, a sensor on that needs the
    /// internal expansion power while it is off, an IMU whose rate does not keep up with the
    /// sampling rate while its sensors are on, so that each sample repeats its last reading, and a
    /// Shimmer3R wide-range accel that does not keep up, above all one in a low-power mode above
    /// 200 Hz.
    pub fn problems(&self) -> Vec<String> {
        let rules = Rules::read(self);
        let mut problems = Vec::new();
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        for (i, s) in SENSORS.iter().enumerate() {
            if !rules.on[i] || !s.inputs.is_empty() {
                continue;
            }
            if !fitted(self, s)
                && !problems
                    .iter()
                    .any(|p: &String| p.starts_with(&format!("{} is on", s.key)))
            {
                problems.push(format!("{} is on, but this board does not have it", s.key));
            }
            for &c in s.conflicts {
                let other = SENSORS[index(c)].key;
                let pair = if s.key <= other {
                    (s.key, other)
                } else {
                    (other, s.key)
                };
                if rules.on(c) && !pairs.contains(&pair) {
                    pairs.push(pair);
                    problems.push(if s.key == other {
                        format!("{} is on two inputs at once", s.key)
                    } else {
                        format!("{} and {} are both on, and conflict", pair.0, pair.1)
                    });
                }
            }
        }
        if let (0, Some(needs)) = (self.bits(SETUP_3, 0, 0x01), rules.needs_power(self)) {
            problems.push(format!(
                "the internal expansion power is off, but {} needs it",
                needs
            ));
        }
        problems.extend(self.imu_rate_problem(&rules));
        problems.extend(self.wr_accel_rate_problem(&rules));
        problems
    }

    /// The wide-range accel check, Shimmer3R only: the LIS2DW12's rate in its mode below the
    /// sampling rate while accel_wr is on. The firmware gives the part
    /// `(wrAccelHrMode << 2) | lpMode` as its power mode (log-and-stream-common
    /// ShimConfig_wrAccelModeGet), so config setup byte 0 bit 0, high-performance mode, alone
    /// decides the mode: with it clear the part is in a low-power mode whatever bit 1 says, and no
    /// low-power mode delivers more than 200 Hz. The Java driver never writes that above 200 Hz,
    /// because turning the sensor on turns high-performance mode on
    /// (SensorLIS2DW12.setDefaultLIS2DW12AccelSensorConfig). The firmware gates the read on the
    /// part's data-ready line whenever the sampling rate is the faster (hal_lis2dw12.c,
    /// lis2dw12_is_shimmer_freq_higher), so a packet it has no new reading for goes out without
    /// one rather than repeating the last. Nothing for a divider the clock cannot take or a code
    /// with no rate.
    fn wr_accel_rate_problem(&self, rules: &Rules) -> Option<String> {
        let sampling = self.sampling_rate();
        if self.device.hardware_version != SHIMMER_3R
            || !sampling.is_finite()
            || !rules.on(ACCEL_WR)
        {
            return None;
        }
        let code = self.bits(SETUP_0, 4, 0x0F);
        let high_performance = self.bits(SETUP_0, 0, 0x01) == 1;
        let unfilled = |hz: f64| (100.0 * (1.0 - hz / sampling)).round();
        if !high_performance && sampling > LIS2DW12_LOW_POWER_MAX_HZ {
            return Some(format!(
                "the wide-range accel is in a low-power mode (config byte 0 bit 0, high-performance \
                 mode, is off), which delivers at most {} Hz, below the sampling rate of {} Hz: \
                 about {}% of packets carry no new wide-range reading; turn wr_accel_low_power off",
                LIS2DW12_LOW_POWER_MAX_HZ,
                sampling,
                unfilled(LIS2DW12_LOW_POWER_MAX_HZ)
            ));
        }
        if code == 0 {
            return Some(
                "the wide-range accel is powered down (wr_accel_rate 0) while accel_wr is on, so \
                 its channels hold no readings"
                    .to_string(),
            );
        }
        let hz = lis2dw12_hz(code, high_performance)?;
        (hz < sampling).then(|| {
            format!(
                "the wide-range accel runs at {} Hz (wr_accel_rate {}{}), below the sampling rate \
                 of {} Hz: about {}% of packets carry no new wide-range reading",
                hz,
                code,
                if high_performance {
                    ""
                } else {
                    ", low-power mode"
                },
                sampling,
                unfilled(hz)
            )
        })
    }

    /// The IMU rate check: the gyro's rate (a Shimmer3's MPU9x50, the low-pass filter off) or the
    /// LSM6DSV's (a Shimmer3R's gyro and low-noise accel) below the sampling rate while a sensor
    /// it runs is on. Nothing for a sampling rate the divider cannot give or an LSM6DSV code with
    /// no rate.
    fn imu_rate_problem(&self, rules: &Rules) -> Option<String> {
        let sampling = self.sampling_rate();
        if !sampling.is_finite() {
            return None;
        }
        let code = self.bytes[SETUP_1];
        let r3 = self.device.hardware_version == SHIMMER_3R;
        let users: Vec<&str> = if r3 {
            vec!["accel_ln", "gyro"]
        } else {
            vec!["gyro"]
        }
        .into_iter()
        .filter(|k| rules.on[SENSORS.iter().position(|s| s.key == *k).unwrap()])
        .collect();
        if users.is_empty() {
            return None;
        }
        let imu_hz = if r3 {
            if code == 0 {
                return Some(format!(
                    "the IMU is powered down (imu_rate 0) while {} is on, so its channels hold no readings",
                    users.join(" and ")
                ));
            }
            lsm6dsv_hz(code)?
        } else {
            8000.0 / (code as f64 + 1.0)
        };
        (imu_hz < sampling).then(|| {
            format!(
                "the IMU runs at {} Hz (imu_rate {}), below the sampling rate of {} Hz: each {} \
                 reading repeats about {:.1} times",
                imu_hz,
                code,
                sampling,
                users.join(" and "),
                sampling / imu_hz
            )
        })
    }

    /// The internal expansion power as the Java driver writes it when it is asked for
    /// `requested` (checkIfInternalExpBrdPowerIsNeeded in configBytesGenerate): on while a sensor
    /// that needs it is on, `requested` while only an internal ADC is, else off.
    pub(crate) fn expansion_power(&self, requested: u8) -> u8 {
        Rules::read(self).expansion_power(self, requested)
    }
}

// --- Why a sensor cannot be turned on, the ExG modes and the rate rows (ABI 34) ----------------

/// An ExG mode a host picks: the library's sensor, and the label a picker shows. The order is the
/// picker's.
const EXG_MODES: [(&str, &str); 6] = [
    ("ecg", "ECG"),
    ("emg", "EMG"),
    ("exg_test", "Test signal"),
    ("exg_respiration", "Respiration"),
    ("exg_three_unipolar", "Three unipolar inputs"),
    ("exg_custom", "Custom"),
];

/// One enabled sensor's own rate against the sampling rate (`Configuration::rate_rows`).
#[derive(Debug, Clone, PartialEq)]
pub struct RateRow {
    /// The sensor's key: "gyro", "accel_wr" or "mag".
    pub sensor: &'static str,
    /// The rate its setting holds, in hertz.
    pub hz: f64,
    /// The sensor takes a sample at least as often as the stream's.
    pub covers: bool,
}

impl Configuration {
    /// Why the sensor cannot be turned on, or None when it can. A sensor that conflicts with one
    /// that is on can be: turning it on turns the other off (`set_sensor_enabled`), so that is no
    /// reason. The reasons are the ones `sensors` leaves a sensor out for: the board does not carry
    /// it (with the boards that do, and this one named), the hardware has no such part, or this
    /// release cannot write it. A key the library has no sensor of is its own reason.
    pub fn sensor_unavailable(&self, key: &str) -> Option<String> {
        let Some(s) = SENSORS.iter().find(|s| s.key == key && !s.hidden) else {
            return Some(format!("this library has no sensor {}", key));
        };
        let r3 = self.device.hardware_version == SHIMMER_3R;
        if !present(self, s) {
            return Some(match s.boards {
                Boards::Never => format!("{} is a Shimmer3 part: a Shimmer3R does not have it", key),
                Boards::HighG => format!("{}: this Shimmer3R's board has no high-g accelerometer", key),
                _ => format!("{}: this Shimmer3R's board has no second magnetometer", key),
            });
        }
        if !fitted(self, s) {
            let board =
                crate::logandstream::expansion_board::board_label(self.device.expansion_board[0]);
            let needs = |id: u8, rev: Option<u8>| {
                let label = crate::logandstream::expansion_board::board_label(id);
                match rev {
                    Some(rev) if rev > 0 => format!("{} from revision {}", label, rev),
                    _ => label,
                }
            };
            let list: Vec<String> = match s.boards {
                Boards::Of(_, shimmer3r) if r3 => {
                    shimmer3r.iter().map(|&(id, rev)| needs(id, Some(rev))).collect()
                }
                Boards::Of(shimmer3, _) => shimmer3.iter().map(|&id| needs(id, None)).collect(),
                _ => Vec::new(),
            };
            return Some(if list.is_empty() {
                format!("{}: this board does not have it (it is {})", key, board)
            } else {
                format!(
                    "{} needs one of these boards: {}; this one is {}",
                    key,
                    list.join(", "),
                    board
                )
            });
        }
        if !offered(self, s) {
            return Some(format!(
                "{}: this firmware release has no command that writes it (it needs configuration memory)",
                key
            ));
        }
        None
    }

    /// The ExG modes this device has, each the library's sensor and the label a picker shows, in
    /// the picker's order: none for a device without ExG.
    pub fn exg_modes(&self) -> Vec<(&'static str, &'static str)> {
        let sensors = self.sensors();
        EXG_MODES
            .iter()
            .filter(|(key, _)| sensors.contains(key))
            .copied()
            .collect()
    }

    /// The index in `exg_modes` of the mode that is on (the first, where more are), None for off.
    pub fn exg_mode(&self) -> Option<usize> {
        self.exg_modes()
            .iter()
            .position(|(key, _)| self.sensor_enabled(key) == Some(true))
    }

    /// Puts the ExG chips in mode `mode`, an index in `exg_modes`, or off for None: the sensor on
    /// (its preset's registers and the resolution's enable bits, the other ExG sensors turned off
    /// with it), or the one that is on turned off. Two modes are never on together. The notes are
    /// `set_sensor_enabled`'s. Refused for an index the device does not have.
    pub fn set_exg_mode(&mut self, mode: Option<usize>) -> Result<Vec<String>, String> {
        match mode {
            Some(i) => {
                let (key, _) = *self
                    .exg_modes()
                    .get(i)
                    .ok_or_else(|| format!("this device has no ExG mode {}", i))?;
                self.set_sensor_enabled(key, true)
            }
            None => match self.exg_mode() {
                Some(i) => {
                    let (key, _) = self.exg_modes()[i];
                    self.set_sensor_enabled(key, false)
                }
                None => Ok(Vec::new()),
            },
        }
    }

    /// Replaces ExG chip `chip`'s (0 or 1) ten register bytes, configuration bytes 10-19 and then
    /// 20-29, with `registers`, as a host sets a bank it edits by hand. Only those bytes change,
    /// so the mode the chips are in, the sensors and the ExG settings then read what the bank
    /// holds, and all the configuration knows of the device it was read from stays: the
    /// calibrations its dump gave for the ranges not in use, which a later range change writes,
    /// and the button mode it was read in. A host that made a new configuration from the edit's
    /// bytes instead lost both. Refused for another chip, or for anything but ten bytes.
    pub fn set_exg_registers(&mut self, chip: usize, registers: &[u8]) -> Result<(), String> {
        const REGISTERS: usize = 10;
        if chip > 1 {
            return Err(format!("no ExG chip {}: the chips are 0 and 1", chip));
        }
        if registers.len() != REGISTERS {
            return Err(format!(
                "an ExG chip's registers are {} bytes, not {}",
                REGISTERS,
                registers.len()
            ));
        }
        let at = 10 + chip * REGISTERS;
        self.bytes[at..at + REGISTERS].copy_from_slice(registers);
        Ok(())
    }

    /// Each enabled sensor's own rate against the sampling rate: the gyroscope's (`imu_rate`), the
    /// wide-range accelerometer's (`wr_accel_rate`) and the magnetometer's (`mag_rate`), in that
    /// order, each as its setting's option reads. A sensor that is off, or whose rate has no hertz
    /// (power-down), has no row. Whether a slower sensor is a fault is `problems`'s.
    pub fn rate_rows(&self) -> Vec<RateRow> {
        let sampling = self.sampling_rate();
        let mut rows = Vec::new();
        for (sensor, setting) in [
            ("gyro", "imu_rate"),
            ("accel_wr", "wr_accel_rate"),
            ("mag", "mag_rate"),
        ] {
            if self.sensor_enabled(sensor) != Some(true) {
                continue;
            }
            let (Some(value), Some(setting)) = (self.get(setting), self.setting(setting)) else {
                continue;
            };
            let hz = setting
                .rates_hz
                .iter()
                .find(|(v, _)| *v == value)
                .map(|(_, hz)| *hz);
            if let Some(hz) = hz {
                rows.push(RateRow { sensor, hz, covers: hz >= sampling });
            }
        }
        rows
    }
}
