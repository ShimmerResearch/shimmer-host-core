//! Configuration writes on a Shimmer3 release without configuration memory (before LogAndStream
//! v0.5.4, `model::Feature::ConfigurationMemory`): the configuration bytes a host edits are written
//! as the Java driver writes them to such a release, one setting per command.
//!
//! The handshake reads such a release's settings by their own commands (`DeviceModel::older_config`
//! keeps them in the configuration's layout, so that `configure::Configuration::of_older` edits
//! them as it edits any configuration). A write then sends, for each setting whose bits changed,
//! its command, in the order of the Java driver's configureFromClone where it does not use the
//! configuration memory (ShimmerBluetooth.configureFromClone): the sampling rate
//! (writeShimmerAndSensorsSamplingRate), the wide-range accel's range, the GSR range, the gyro's
//! range, the mag's range, the pressure resolution, the wide-range accel's high-resolution and
//! low-power modes (enableLowPowerAccel), the wide-range accel's, gyro's and mag's rates, each ExG
//! chip's registers, the internal expansion power and, last, the enabled sensors
//! (writeEnabledSensors), followed by an inquiry. The driver sends every one of them, some twice;
//! here each is sent once, where the driver last sends it, and only if it changed.
//!
//! Only these settings have a command. Bytes the commands do not carry (the names, the trial and
//! Bluetooth settings, the derived channels, which the driver writes only from version code 6) are
//! refused if they differ; the calibration blocks are not settings (a range change rewrites its
//! block, and the device keeps one calibration per sensor whatever its range), and are left out.

/// One setting's command: its name, opcode, and the configuration bits it carries (byte, shift,
/// mask), its value sent as one byte. The sampling rate, the ExG registers and the sensors, which
/// carry more than one byte, are `SAMPLING_RATE`, `EXG_REGS` and `SENSORS`.
struct Field {
    name: &'static str,
    opcode: u8,
    index: usize,
    shift: u32,
    mask: u8,
}

const fn field(name: &'static str, opcode: u8, index: usize, shift: u32, mask: u8) -> Field {
    Field {
        name,
        opcode,
        index,
        shift,
        mask,
    }
}

pub(crate) const SET_SAMPLING_RATE_COMMAND: u8 = 0x05;
pub(crate) const SET_SENSORS_COMMAND: u8 = 0x08;
pub(crate) const SET_ACCEL_SENSITIVITY_COMMAND: u8 = 0x09;
pub(crate) const SET_GSR_RANGE_COMMAND: u8 = 0x21;
pub(crate) const SET_MAG_GAIN_COMMAND: u8 = 0x37;
pub(crate) const SET_MAG_SAMPLING_RATE_COMMAND: u8 = 0x3A;
pub(crate) const SET_ACCEL_SAMPLING_RATE_COMMAND: u8 = 0x40;
pub(crate) const SET_LSM303DLHC_ACCEL_LPMODE_COMMAND: u8 = 0x43;
pub(crate) const SET_LSM303DLHC_ACCEL_HRMODE_COMMAND: u8 = 0x46;
pub(crate) const SET_MPU9150_GYRO_RANGE_COMMAND: u8 = 0x49;
pub(crate) const SET_MPU9150_SAMPLING_RATE_COMMAND: u8 = 0x4C;
pub(crate) const SET_BMP180_PRES_RESOLUTION_COMMAND: u8 = 0x52;
pub(crate) const SET_INTERNAL_EXP_POWER_ENABLE_COMMAND: u8 = 0x5E;
pub(crate) const SET_EXG_REGS_COMMAND: u8 = 0x61;

/// Configuration bytes (log-and-stream-common docs/SHIMMER3_CONFIGURATION_INFOMEM.md §2).
const SAMPLING_RATE: std::ops::Range<usize> = 0..2;
const SENSORS: std::ops::Range<usize> = 3..6;
const EXG_REGS: [std::ops::Range<usize>; 2] = [10..20, 20..30];
/// The four calibration blocks a Shimmer3 has: the low-noise accel's, gyro's, mag's and
/// wide-range accel's.
const CALIBRATION_BLOCKS: std::ops::Range<usize> = 34..118;

/// The single-byte settings before the ExG registers, in the driver's order: configureFromClone's
/// writeAccelRange, writeGSRRange, writeGyroRange, writeMagRange, writePressureResolution and
/// enableLowPowerAccel (enableHighResolutionMode: HRMODE, then LPMODE), then its three rates.
const BEFORE_EXG: [Field; 10] = [
    field(
        "SET_ACCEL_SENSITIVITY",
        SET_ACCEL_SENSITIVITY_COMMAND,
        6,
        2,
        0x03,
    ),
    field("SET_GSR_RANGE", SET_GSR_RANGE_COMMAND, 9, 1, 0x07),
    field(
        "SET_MPU9150_GYRO_RANGE",
        SET_MPU9150_GYRO_RANGE_COMMAND,
        8,
        0,
        0x03,
    ),
    field("SET_MAG_GAIN", SET_MAG_GAIN_COMMAND, 8, 5, 0x07),
    field(
        "SET_BMP180_PRES_RESOLUTION",
        SET_BMP180_PRES_RESOLUTION_COMMAND,
        9,
        4,
        0x03,
    ),
    field(
        "SET_LSM303DLHC_ACCEL_HRMODE",
        SET_LSM303DLHC_ACCEL_HRMODE_COMMAND,
        6,
        0,
        0x01,
    ),
    field(
        "SET_LSM303DLHC_ACCEL_LPMODE",
        SET_LSM303DLHC_ACCEL_LPMODE_COMMAND,
        6,
        1,
        0x01,
    ),
    field(
        "SET_ACCEL_SAMPLING_RATE",
        SET_ACCEL_SAMPLING_RATE_COMMAND,
        6,
        4,
        0x0F,
    ),
    field(
        "SET_MPU9150_SAMPLING_RATE",
        SET_MPU9150_SAMPLING_RATE_COMMAND,
        7,
        0,
        0xFF,
    ),
    field(
        "SET_MAG_SAMPLING_RATE",
        SET_MAG_SAMPLING_RATE_COMMAND,
        8,
        2,
        0x07,
    ),
];
/// configureFromClone's writeInternalExpPower, after the ExG registers.
const AFTER_EXG: [Field; 1] = [field(
    "SET_INTERNAL_EXP_POWER_ENABLE",
    SET_INTERNAL_EXP_POWER_ENABLE_COMMAND,
    9,
    0,
    0x01,
)];

/// Whether an opcode is one of these settings' commands.
pub fn is_setting_command(opcode: u8) -> bool {
    matches!(
        opcode,
        SET_SAMPLING_RATE_COMMAND | SET_SENSORS_COMMAND | SET_EXG_REGS_COMMAND
    ) || BEFORE_EXG
        .iter()
        .chain(&AFTER_EXG)
        .any(|f| f.opcode == opcode)
}

/// The bits of each configuration byte a command carries, or that a write leaves out (the
/// calibration blocks).
fn carried(index: usize) -> u8 {
    let single = BEFORE_EXG
        .iter()
        .chain(&AFTER_EXG)
        .filter(|f| f.index == index)
        .fold(0, |m, f| m | f.mask << f.shift);
    let whole = SAMPLING_RATE.contains(&index)
        || SENSORS.contains(&index)
        || EXG_REGS.iter().any(|r| r.contains(&index))
        || CALIBRATION_BLOCKS.contains(&index);
    if whole {
        0xFF
    } else {
        single
    }
}

/// A command to send: its name, its bytes, and the configuration bytes it carries.
pub struct SettingCommand {
    pub name: String,
    pub data: Vec<u8>,
    pub bytes: std::ops::Range<usize>,
}

/// The commands that write `new` over `held`, in the driver's order, each only if its bits
/// changed. Err lists the bytes that differ in bits no command carries: nothing is to be sent.
pub fn commands(held: &[u8], new: &[u8]) -> Result<Vec<SettingCommand>, Vec<usize>> {
    let uncarried: Vec<usize> = (0..held.len().min(new.len()))
        .filter(|&i| (held[i] ^ new[i]) & !carried(i) != 0)
        .collect();
    if !uncarried.is_empty() {
        return Err(uncarried);
    }
    let mut out = Vec::new();
    let mut whole = |name: &str, data: Vec<u8>, bytes: std::ops::Range<usize>| {
        if held[bytes.clone()] != new[bytes.clone()] {
            out.push(SettingCommand {
                name: name.to_string(),
                data,
                bytes,
            });
        }
    };
    whole(
        "SET_SAMPLING_RATE",
        [&[SET_SAMPLING_RATE_COMMAND][..], &new[SAMPLING_RATE]].concat(),
        SAMPLING_RATE,
    );
    let single = |out: &mut Vec<SettingCommand>, f: &Field| {
        let value = |b: &[u8]| (b[f.index] >> f.shift) & f.mask;
        if value(held) != value(new) {
            out.push(SettingCommand {
                name: f.name.to_string(),
                data: vec![f.opcode, value(new)],
                bytes: f.index..f.index + 1,
            });
        }
    };
    for f in &BEFORE_EXG {
        single(&mut out, f);
    }
    for (chip, bytes) in EXG_REGS.iter().enumerate() {
        if held[bytes.clone()] != new[bytes.clone()] {
            let mut data = vec![SET_EXG_REGS_COMMAND, chip as u8, 0, 10];
            data.extend_from_slice(&new[bytes.clone()]);
            out.push(SettingCommand {
                name: format!("SET_EXG_REGS@{}", chip),
                data,
                bytes: bytes.clone(),
            });
        }
    }
    for f in &AFTER_EXG {
        single(&mut out, f);
    }
    if held[SENSORS] != new[SENSORS] {
        out.push(SettingCommand {
            name: "SET_SENSORS".to_string(),
            data: [&[SET_SENSORS_COMMAND][..], &new[SENSORS]].concat(),
            bytes: SENSORS,
        });
    }
    Ok(out)
}

/// An acknowledged command's setting, into the configuration bytes, as the Java driver's
/// processAckFromSetCommand takes each into its model.
pub fn apply(config: &mut [u8], data: &[u8]) {
    let opcode = data[0];
    match opcode {
        SET_SAMPLING_RATE_COMMAND => config[SAMPLING_RATE].copy_from_slice(&data[1..3]),
        SET_SENSORS_COMMAND => config[SENSORS].copy_from_slice(&data[1..4]),
        SET_EXG_REGS_COMMAND => {
            if let Some(bytes) = EXG_REGS.get(data[1] as usize) {
                config[bytes.clone()].copy_from_slice(&data[4..14]);
            }
        }
        _ => {
            if let Some(f) = BEFORE_EXG
                .iter()
                .chain(&AFTER_EXG)
                .find(|f| f.opcode == opcode)
            {
                let mask = f.mask << f.shift;
                config[f.index] = (config[f.index] & !mask) | ((data[1] & f.mask) << f.shift);
            }
        }
    }
}
