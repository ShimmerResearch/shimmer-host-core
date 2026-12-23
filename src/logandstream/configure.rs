//! Configuration writes (DEV-1256): what a change makes of the configuration bytes (InfoMem), as
//! the Java driver derives it.
//!
//! A `Configuration` is a device's bytes under edit, with the device they belong to: a connected
//! device's, as its handshake read them, or bytes read some other way (a docked device, a file),
//! with the hardware, firmware and expansion board they came from. Changes chain, each on the
//! bytes the last one left, and nothing reaches the device until the host writes `bytes()`
//! (LogAndStreamProtocol::write_configuration).
//!
//! A change is edited into the bytes the device holds: only the fields it owns change, each as
//! the driver sets it, and every other byte stays as the device has it.
//! The driver itself regenerates the whole image from its model when it writes (configBytesGenerate),
//! which also rewrites fields a change has nothing to do with: reserved bytes to 0, a board's
//! absent ExG registers cleared, the derived channels rebuilt. The reference,
//! tests/data/java_config_sampling_rate.txt, is checked on the fields each change owns.
//!
//! The firmware stores each sensor's own output rate independently of the sampling rate, and
//! nothing in the protocol couples them: a sensor slower than the sampling rate repeats its
//! readings, and one left powered down sends zeros, both in packets that pass every check. So a
//! new sampling rate re-derives every sensor's rate, as setShimmerAndSensorsSamplingRate does
//! (log-and-stream-common docs/SHIMMER3_CONFIGURATION_INFOMEM.md §10.6).

use crate::common::kinematic::{KinematicCalibration, INFOMEM, RADIO_DUMP};
use crate::logandstream::audio;
use crate::logandstream::calibration::CalibrationFileRecord;
use crate::logandstream::event_channel;
use crate::logandstream::model::{
    DeviceModel, Feature, Imu, LOGANDSTREAM, SENSOR_LSM303_MAG, SHIMMER_3R,
};
use crate::logandstream::settings::CALIBRATION_MAG;

/// The sampling clock: the rate is 32768 Hz over the stored divider.
const SAMPLING_CLOCK_HZ: f64 = 32768.0;
/// ShimmerObject.calcMaxSamplingRate, for a Shimmer3 or Shimmer3R.
const MAX_SAMPLING_RATE_HZ: f64 = 2048.0;

// Configuration bytes (log-and-stream-common docs/SHIMMER3_CONFIGURATION_INFOMEM.md §2).
const SENSORS_0: usize = 3;
const SENSORS_1: usize = 4;
const SENSORS_2: usize = 5;
/// Wide-range accel: rate in bits 7-4, range 3-2, low-power mode 1, high-resolution mode 0.
const SETUP_0: usize = 6;
/// The gyro's rate: the MPU9x50's divider, or the LSM6DSV's code (gyro and low-noise accel).
const SETUP_1: usize = 7;
/// Mag: range in bits 7-5, rate 4-2; gyro range 1-0.
const SETUP_2: usize = 8;
const EXG_CHIP_1_CONFIG1: usize = 10;
const EXG_CHIP_2_CONFIG1: usize = 20;
/// Shimmer3R: the ADXL371's rate in bits 7-6.
const SETUP_4: usize = 130;
/// Shimmer3R: the LIS3MDL's rate in bits 5-0.
const SETUP_5: usize = 131;

// Enable bits.
const LN_ACCEL: (usize, u8) = (SENSORS_0, 0x80);
const GYRO: (usize, u8) = (SENSORS_0, 0x40);
const MAG: (usize, u8) = (SENSORS_0, 0x20);
const WR_ACCEL: (usize, u8) = (SENSORS_1, 0x10);
const ALT_ACCEL: (usize, u8) = (SENSORS_2, 0x40);
const ALT_MAG: (usize, u8) = (SENSORS_2, 0x20);

/// Java's Math.round: halves round up, and a rate that is not a number rounds to 0, so the driver
/// sets it as 0 Hz and writes the divider 0xFFFF (32768 / 0, saturated).
fn java_round(x: f64) -> f64 {
    if x.is_nan() {
        return 0.0;
    }
    (x + 0.5).floor()
}

/// The rate the driver sets when asked for `rate` (ShimmerDevice.correctSamplingRate): clamped to
/// 1-2048 Hz, the clock divided by the next divider up if that is within 0.05 of exact, else by the
/// one below, then rounded to two decimals. Below about 18 Hz that rounding moves the divider the
/// driver writes (13.1072 Hz, divider 2500, becomes 13.11 Hz, divider 2499), as it does here.
pub fn corrected_sampling_rate(rate: f64) -> f64 {
    let rate = rate.clamp(1.0, MAX_SAMPLING_RATE_HZ);
    let ticks = SAMPLING_CLOCK_HZ / rate;
    let divider = if ticks.ceil() - ticks < 0.05 {
        ticks.ceil()
    } else {
        ticks.floor()
    };
    java_round(SAMPLING_CLOCK_HZ / divider * 100.0) / 100.0
}

/// The divider the driver writes for a rate it set (ShimmerDevice.convertSamplingRateFreqToBytes).
pub(crate) fn sampling_rate_divider(rate: f64) -> u16 {
    java_round(SAMPLING_CLOCK_HZ / rate) as u16
}

pub(crate) fn set_bits(config: &mut [u8], index: usize, mask: u8, shift: u32, value: u8) {
    config[index] = (config[index] & !(mask << shift)) | ((value & mask) << shift);
}

/// A Shimmer3 LSM303DLHC's mag range as the bytes set it: config setup byte 2, bits 5 to 7.
fn lsm303dlhc_mag_range(bytes: &[u8]) -> u8 {
    (bytes[SETUP_2] >> 5) & 0x07
}

/// Files a Shimmer3 LSM303DLHC's mag block under the mag range the bytes set. The firmware files
/// the block in its calibration dump under that range, and fills it from the dump's record for that
/// range (ShimCalib_configBytesToCalibDump and ShimCalib_calibDumpToConfigBytesAndSdHeaderAll, both
/// by `configBytes->magRange`). The model files the block under range 1, the range the Java driver
/// decodes the mag with whatever range is set (`DeviceModel::calibration_blocks`). So calibrations
/// taken from a model hold the block under range 1, unless a calibration dump gave range 1 its own
/// record.
///
/// Here the range set takes the block, unless a calibration dump gave that range its own record or
/// the block is blank. Range 1, when it is not the range set, goes back to its default unless a
/// dump gave it a record.
fn refile_lsm303dlhc_mag(
    device: &DeviceModel,
    bytes: &[u8],
    calibrations: &mut [((u16, u8), KinematicCalibration)],
) {
    let set = lsm303dlhc_mag_range(bytes);
    if set == 1 {
        return;
    }
    let block = &bytes[CALIBRATION_MAG..CALIBRATION_MAG + 21];
    for ((sensor_id, range), c) in calibrations.iter_mut() {
        if *sensor_id != SENSOR_LSM303_MAG || c.source >= RADIO_DUMP {
            continue;
        }
        if *range == 1 {
            if let Some(default) = device.calibration(SENSOR_LSM303_MAG, 1) {
                *c = default.clone();
            }
        } else if *range == set {
            c.parse(block, INFOMEM);
        }
    }
}

/// A device's configuration bytes under edit (see the module's documentation).
#[derive(Debug)]
pub struct Configuration {
    /// The device the bytes belong to, as its identity alone sets it up: hardware, firmware and
    /// expansion board decide which settings and sensors exist and how a change is made.
    pub(crate) device: DeviceModel,
    pub(crate) bytes: Vec<u8>,
    /// The device's calibrations, by sensor ID and range: a connected device's as its handshake
    /// read them (its configuration's calibration blocks, then its calibration dump), else the
    /// defaults with the blocks the bytes hold; then as the host gave them
    /// (`apply_calibration_dump`, `set_calibration_for_range`). A range change writes the new
    /// range's into its block, as the Java driver's model does.
    ///
    /// A Shimmer3 LSM303DLHC's mag block is held under the mag range the bytes set, where the
    /// firmware files it (`refile_lsm303dlhc_mag`), not under range 1 as the model decodes it.
    pub(crate) calibrations: Vec<((u16, u8), KinematicCalibration)>,
    /// The given dump's records for a sensor or range the device has no calibration for, as the
    /// dump held them, for the dump to write back (`calibration_dump`).
    pub(crate) kept_records: Vec<CalibrationFileRecord>,
    /// Whether the host has given the unit's calibration dump (`apply_calibration_dump`) and it
    /// held a record for this device: only then is there a dump to write back
    /// (`calibration_dump`).
    pub(crate) dump_given: bool,
    /// Whether the firmware has configuration byte 232 (the event channel, DEV-971), as the device
    /// answered: its settings exist only then (`set_event_channel`).
    pub(crate) event_channel: bool,
    /// Whether the firmware has configuration byte 233 (audio recording, DEV-99), as the device
    /// answered: its setting exists only then (`set_audio`). A Shimmer3R's only.
    pub(crate) audio: bool,
    /// Whether the host has set the log triggers (`log_triggers`) since the bytes were read: a
    /// button mode set away from "As before" then keeps them as set, rather than carrying the
    /// undock start into them.
    pub(crate) log_triggers_set: bool,
    /// Whether byte 232's button mode was "As before" as the bytes were read (true where they
    /// have no byte 232). Only then did undock start logging by Start Logging On Button Press,
    /// so only then does a button mode set away from it carry that into the log triggers: a mode
    /// set to "As before" and back before a write leaves the triggers the device holds.
    pub(crate) read_as_before: bool,
    /// Whether the log triggers the bytes hold are the ones a button mode set away from "As
    /// before" carried the undock start into. Set back to "As before", those are cleared, as the
    /// firmware clears them; triggers a device or a host put there are left.
    pub(crate) triggers_carried: bool,
}

impl Configuration {
    /// The configuration a connected device holds, as its handshake read it. None until the
    /// handshake has read it, or for hardware the library does not support.
    pub fn of(model: &DeviceModel) -> Option<Self> {
        let mut device = device(
            model.hardware_version,
            model.firmware_identifier,
            model.firmware_version,
            model.expansion_board,
        );
        // The pressure sensor a Shimmer3R's coefficients reply named outweighs the SR-number rule
        // (`DeviceModel::pressure_sensor`), and decides the pressure settings: the reply again.
        if !model.pressure_coefficients.is_empty() {
            device.apply_pressure_coefficients(&model.pressure_coefficients);
        }
        let mut configuration = Self::new(device, &model.config, model.calibrations.clone())?;
        configuration.set_event_channel(model.event_channel == Some(true));
        configuration.set_audio(model.audio == Some(true));
        Some(configuration)
    }

    /// The settings a connected Shimmer3 holds on a release without configuration memory (before
    /// LogAndStream v0.5.4), as its handshake read them by their own commands
    /// (`DeviceModel::older_config`), to edit as any configuration is edited and write with
    /// `LogAndStreamProtocol::configure`. It offers only the settings those commands carry
    /// (`setting_commands`). None until the handshake has read them, and on a release with
    /// configuration memory, whose configuration is `of`'s.
    pub fn of_older(model: &DeviceModel) -> Option<Self> {
        let bytes = model.older_config()?;
        let device = device(
            model.hardware_version,
            model.firmware_identifier,
            model.firmware_version,
            model.expansion_board,
        );
        Self::new(device, bytes, model.calibrations.clone())
    }

    /// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
    /// device with this hardware version, firmware version and expansion board. None for bytes too
    /// short to be a configuration, or hardware or firmware the library does not support.
    pub fn for_device(
        hardware: u8,
        firmware: (u16, u8, u8),
        board: [u8; 3],
        bytes: &[u8],
    ) -> Option<Self> {
        let device = device(hardware, LOGANDSTREAM, firmware, board);
        if device.unsupported_firmware().is_some()
            || !device.has(Feature::ConfigurationMemory)
            || bytes.len() < device.config_byte_length()
        {
            return None;
        }
        let mut read = self::device(hardware, LOGANDSTREAM, firmware, board);
        read.apply_config_bytes(bytes);
        Self::new(device, bytes, read.calibrations)
    }

    fn new(
        device: DeviceModel,
        bytes: &[u8],
        calibrations: Vec<((u16, u8), KinematicCalibration)>,
    ) -> Option<Self> {
        if bytes.len() < device.config_byte_length() || !device.is_supported_hardware() {
            return None;
        }
        let mut calibrations = calibrations;
        if device.imu == Imu::Shimmer3 {
            refile_lsm303dlhc_mag(&device, bytes, &mut calibrations);
        }
        Some(Configuration {
            device,
            bytes: bytes.to_vec(),
            calibrations,
            kept_records: Vec::new(),
            dump_given: false,
            event_channel: false,
            audio: false,
            log_triggers_set: false,
            read_as_before: bytes
                .get(event_channel::BUTTON_LOG_MODE_BYTE)
                .is_none_or(|&b| event_channel::button_mode(b) == 0),
            triggers_carried: false,
        })
    }

    /// The mag range the bytes set: a Shimmer3 LSM303DLHC's, whose calibration block the firmware
    /// files under it.
    pub(crate) fn lsm303dlhc_mag_range(&self) -> u8 {
        lsm303dlhc_mag_range(&self.bytes)
    }

    /// Whether the firmware has the event channel and configuration byte 232 (DEV-971), which
    /// brings the byte's three settings in: `button_mode`, `log_triggers` and `ttl_input`. A
    /// connected device's configuration (`of`) has what the device answered when asked
    /// (`LogAndStreamProtocol::probe_event_channel`); bytes read some other way have it only once
    /// the host says so here, from what it knows of the device. The version cannot say: no release
    /// has the byte yet, and the builds that do report the version of the release before them.
    pub fn event_channel(&self) -> bool {
        self.event_channel
    }

    /// Says whether the firmware has the event channel (`event_channel`).
    pub fn set_event_channel(&mut self, has: bool) {
        self.event_channel = has && self.bytes.len() > event_channel::BUTTON_LOG_MODE_BYTE;
    }

    /// What this device's board supports of the event channel's inputs, as the firmware decides it
    /// (`event_channel::BoardSupport::of`): on a Shimmer3R with an SR48-6-0 board a press is not
    /// recorded and there is no TTL input; every other board has both.
    pub fn board_support(&self) -> event_channel::BoardSupport {
        event_channel::BoardSupport::of(
            self.device.hardware_version,
            Some(self.device.expansion_board),
        )
    }

    /// What byte 232 does on this device as the bytes stand, worked out as the firmware works it
    /// out (`event_channel::describe_bytes`, for this board): whether a press starts and stops
    /// logging, with a double press or not, whether presses are recorded, whether undocking starts
    /// logging, whether nothing can start it, whether the button does nothing. None without the
    /// event channel (`event_channel`), whose firmware does not read the byte.
    pub fn button_log_mode_behaviour(&self) -> Option<event_channel::ButtonLogModeBehaviour> {
        if !self.event_channel {
            return None;
        }
        event_channel::describe_bytes(&self.bytes, self.board_support())
    }

    /// Whether the bytes were never written: the first six are 0xFF, as an erased configuration
    /// memory reads (the Java driver's ConfigByteLayout). A device answers with such bytes until a
    /// host writes it a configuration.
    pub fn blank(&self) -> bool {
        self.bytes.get(..6) == Some(&[0xFF; 6][..])
    }

    /// Makes the firmware's own checks on byte 232 (`event_channel::apply_button_log_mode_rules`)
    /// for this device's board, so that what is written is what the device holds after: the byte
    /// corrected, single touch cleared, and Start Logging On Button Press (`button_start`) held at
    /// the button mode's nearest equivalent. A host calls it before writing the bytes. Nothing
    /// without the event channel. The offsets of the bytes it changed.
    pub fn apply_button_log_mode_rules(&mut self) -> Vec<usize> {
        if !self.event_channel {
            return Vec::new();
        }
        let board = event_channel::BoardSupport::of(
            self.device.hardware_version,
            Some(self.device.expansion_board),
        );
        event_channel::apply_button_log_mode_rules(&mut self.bytes, board)
    }

    /// Whether the firmware records audio and has configuration byte 233 (DEV-99), which brings
    /// its setting in: `audio_mode`. A connected device's configuration (`of`) has what the device
    /// answered when asked (`LogAndStreamProtocol::probe_audio`); bytes read some other way have it
    /// only once the host says so here. Only a Shimmer3R has a microphone. LogAndStream_Shimmer3R
    /// v1.01.026 is the first release with the byte (`audio::records_audio`); the builds before it
    /// that have it report v1.01.025, the release they were cut from.
    pub fn audio(&self) -> bool {
        self.audio
    }

    /// Says whether the firmware records audio (`audio`). Ignored on a Shimmer3, which has no
    /// microphone and whose firmware holds the byte at 0.
    pub fn set_audio(&mut self, has: bool) {
        self.audio = has
            && self.device.hardware_version == SHIMMER_3R
            && self.bytes.len() > audio::AUDIO_MODE_BYTE;
    }

    /// Makes the firmware's own check on byte 233 (`audio::apply_audio_mode_rules`), so that what
    /// is written is what the device holds after: the byte corrected, and read as off where a
    /// reserved gain preset or bit 7 is set. A host calls it before writing the bytes. Nothing
    /// without audio. The offsets of the bytes it changed.
    pub fn apply_audio_mode_rules(&mut self) -> Vec<usize> {
        if !self.audio {
            return Vec::new();
        }
        audio::apply_audio_mode_rules(&mut self.bytes, true)
    }

    /// Clears the TCXO setting, byte 218 (ExperimentConfig1) bit 4, as the firmware does when it
    /// takes a configuration: no LogAndStream build supports a TCXO
    /// (`ShimConfig_checkAndCorrectConfig`, under `#if !IS_SUPPORTED_TCXO`, which holds on
    /// Shimmer3, where `main.c` defines it as 0, and on Shimmer3R, which does not define it). A
    /// host calls it before writing the bytes, so what is written is what the device holds after.
    /// The offsets of the bytes it changed: none, or byte 218.
    pub fn apply_tcxo_rule(&mut self) -> Vec<usize> {
        const EXPERIMENT_1: usize = 218;
        const TCXO: u8 = 0x10;
        match self.bytes.get_mut(EXPERIMENT_1) {
            Some(byte) if *byte & TCXO != 0 => {
                *byte &= !TCXO;
                vec![EXPERIMENT_1]
            }
            _ => Vec::new(),
        }
    }

    /// Makes on these bytes the checks the firmware of the connected device `device` will make
    /// when it takes them (`ShimConfig_checkAndCorrectConfig`), so that what is written is what
    /// reads back: the TCXO rule always (`apply_tcxo_rule`); byte 232's rules, for that device's
    /// board, where it has said it has the event channel
    /// (`event_channel::apply_button_log_mode_rules`); and byte 233's rule where it has said it
    /// records audio (`audio::apply_audio_mode_rules`). It goes by the device the bytes are about
    /// to be written to, not by what this configuration was told of the device it came from
    /// (`set_event_channel`, `set_audio`), which decide only the settings it offers. A host calls
    /// it before writing the bytes. The offsets of the bytes it changed, each once.
    pub fn apply_firmware_rules(&mut self, device: &DeviceModel) -> Vec<usize> {
        let mut changed = self.apply_tcxo_rule();
        let mut add = |more: Vec<usize>| {
            for at in more {
                if !changed.contains(&at) {
                    changed.push(at);
                }
            }
        };
        if device.event_channel == Some(true) {
            let board = event_channel::BoardSupport::of(
                device.hardware_version,
                Some(device.expansion_board),
            );
            add(event_channel::apply_button_log_mode_rules(
                &mut self.bytes,
                board,
            ));
        }
        if device.audio == Some(true) {
            add(audio::apply_audio_mode_rules(&mut self.bytes, true));
        }
        changed
    }

    /// Why a setting is held or hidden on this configuration, or None when it is free: what a host
    /// shows beside it, where `apply_firmware_rules` and `set_event_channel`/`set_audio` only act.
    ///
    /// - `button_mode`, `log_triggers`, `ttl_input`: the event channel, until the device has said
    ///   its firmware has byte 232 (`event_channel`).
    /// - `log_triggers`, while `button_mode` is "As before": the firmware does not read them then,
    ///   and clears them (`event_channel::correct`). Not offered by `settings` then, but not
    ///   refused: a host may set them before the mode, and leaving "As before" keeps what it set.
    /// - `audio_mode`, `sound_level`: audio, which a Shimmer3 never has (no microphone), and a
    ///   Shimmer3R's firmware has from LogAndStream v1.01.026 (`audio::records_audio`), until the
    ///   device has said its firmware has byte 233 (`audio`).
    /// - `tcxo`, which is not a setting here: always held, because the firmware clears it on every
    ///   write (`apply_tcxo_rule`).
    pub fn setting_gate(&self, key: &str) -> Option<&'static str> {
        match key {
            "log_triggers" if self.event_channel && self.button_mode_as_before() => Some(
                "not read while button_mode is \"As before\": button_start decides whether undock starts logging, and the firmware clears the log triggers",
            ),
            "button_mode" | "log_triggers" | "ttl_input" if !self.event_channel => Some(
                "this firmware has no event channel (configuration byte 232), as far as the device has said: the settings come in once it reports one",
            ),
            "audio_mode" | "sound_level" if self.device.hardware_version != SHIMMER_3R => {
                Some("a Shimmer3 has no microphone, so no audio recording")
            }
            "audio_mode" | "sound_level" if !self.audio => Some(
                "this firmware does not record audio (configuration byte 233): a Shimmer3R's LogAndStream records it from v1.01.026, once the device has said so",
            ),
            "tcxo" => Some(
                "the firmware clears the TCXO setting on every configuration it takes (no LogAndStream build supports a TCXO), so it cannot be kept",
            ),
            _ => None,
        }
    }

    /// Whether byte 232's button mode, as the firmware reads it, is "As before" (0).
    pub(crate) fn button_mode_as_before(&self) -> bool {
        event_channel::button_mode(self.bytes[event_channel::BUTTON_LOG_MODE_BYTE]) == 0
    }

    /// The bytes as edited so far, to write to the device.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The device the bytes belong to: its hardware, firmware and expansion board.
    pub fn device(&self) -> &DeviceModel {
        &self.device
    }

    /// The sampling rate the bytes hold: the clock over the stored divider.
    pub fn sampling_rate(&self) -> f64 {
        SAMPLING_CLOCK_HZ / u16::from_le_bytes([self.bytes[0], self.bytes[1]]) as f64
    }

    /// Sets the sampling rate as the driver's writeShimmerAndSensorsSamplingRate sets it: the
    /// rate corrected (`corrected_sampling_rate`), and every sensor's own rate re-derived from it.
    pub fn set_sampling_rate(&mut self, rate: f64) {
        let rate = corrected_sampling_rate(rate);
        let old = self.bytes.clone();
        let device = &self.device;
        let config = &mut self.bytes;
        let [lsb, msb] = sampling_rate_divider(rate).to_le_bytes();
        config[0] = lsb;
        config[1] = msb;
        let on = |(index, mask): (usize, u8)| old[index] & mask != 0;
        match device.imu {
            Imu::Shimmer3R => {
                // LSM6DSV: one rate for the gyro and the low-noise accel.
                // Its low-power mode (code 1, 1.875 Hz) is the gyro's, kept only while the gyro is
                // on: the low-noise accel alone takes the rate the sampling rate needs.
                let lp = old[SETUP_1] == 1 && on(GYRO);
                config[SETUP_1] = match (on(GYRO) || on(LN_ACCEL), lp) {
                    (false, _) => 0,
                    (true, true) => 1,
                    (true, false) => lsm6dsv_rate(rate),
                };
                // LIS2DW12: in a low-power mode, the firmware's ladder rather than the driver's
                // 1.6 Hz (`settings::lis2dw12_low_power_rate`).
                let lp = old[SETUP_0] & 0x02 != 0;
                let code = match (on(WR_ACCEL), lp) {
                    (false, _) => 0,
                    (true, true) => crate::logandstream::settings::lis2dw12_low_power_rate(rate),
                    (true, false) => lis2dw12_rate(rate),
                };
                set_bits(config, SETUP_0, 0x0F, 4, code);
                // LIS2MDL.
                let lp = (old[SETUP_2] >> 2) & 0x07 == 0;
                let code = if on(MAG) && !lp {
                    lis2mdl_rate(rate)
                } else {
                    0
                };
                set_bits(config, SETUP_2, 0x07, 2, code);
                if device.has_high_g_accel() {
                    let code = if on(ALT_ACCEL) { adxl371_rate(rate) } else { 0 };
                    set_bits(config, SETUP_4, 0x03, 6, code);
                }
                if device.has_alt_mag() {
                    let lp = old[SETUP_5] & 0x3F == LIS3MDL_LOW_POWER;
                    let code = match (on(ALT_MAG), lp) {
                        (false, _) => 0,
                        (true, true) => LIS3MDL_LOW_POWER,
                        (true, false) => lis3mdl_rate(rate),
                    };
                    set_bits(config, SETUP_5, 0x3F, 0, code);
                }
            }
            Imu::Shimmer3 | Imu::Shimmer3NewImu => {
                let older = device.imu == Imu::Shimmer3;
                // LSM303: the driver takes both parts out of low-power mode, and the accel into
                // high-resolution mode, whenever it sets the rate.
                let code = match (on(WR_ACCEL), older) {
                    (false, _) => 0,
                    (true, true) => lsm303dlhc_accel_rate(rate),
                    (true, false) => lsm303ah_accel_rate(rate),
                };
                set_bits(config, SETUP_0, 0x0F, 4, code);
                set_bits(config, SETUP_0, 0x03, 0, 0x01);
                let code = match (on(MAG), older) {
                    (false, _) => 0,
                    (true, true) => lsm303dlhc_mag_rate(rate),
                    (true, false) => lsm303ah_mag_rate(rate),
                };
                set_bits(config, SETUP_2, 0x07, 2, code);
                config[SETUP_1] = if on(GYRO) { mpu9x50_rate(rate) } else { 0xFF };
                if device.has_exg_board() {
                    let code = exg_rate(rate);
                    set_bits(config, EXG_CHIP_1_CONFIG1, 0x07, 0, code);
                    set_bits(config, EXG_CHIP_2_CONFIG1, 0x07, 0, code);
                }
            }
            Imu::Unknown => {}
        }
    }
}

/// A model of the device with this identity alone, as connecting sets it up before the
/// configuration is read.
pub(crate) fn device(
    hardware: u8,
    firmware_id: u16,
    firmware: (u16, u8, u8),
    board: [u8; 3],
) -> DeviceModel {
    let (major, minor, internal) = firmware;
    let [major0, major1] = major.to_le_bytes();
    let [id0, id1] = firmware_id.to_le_bytes();
    let mut device = DeviceModel::new();
    device.apply_hardware_version(hardware);
    device.apply_firmware_version(&[id0, id1, major0, major1, minor, internal]);
    device.apply_expansion_board(&board);
    device
}

impl DeviceModel {
    /// The configuration bytes with the sampling rate set (`Configuration::set_sampling_rate`).
    /// None until the configuration has been read.
    pub fn config_with_sampling_rate(&self, rate: f64) -> Option<Vec<u8>> {
        let mut config = Configuration::of(self)?;
        config.set_sampling_rate(rate);
        Some(config.into_bytes())
    }
}

/// The first code whose rate is at least `rate`, from a ladder of (rate, code); else `top`.
fn ladder(rate: f64, steps: &[(f64, u8)], top: u8) -> u8 {
    steps
        .iter()
        .find(|(limit, _)| rate <= *limit)
        .map_or(top, |&(_, code)| code)
}

/// The same with each limit exclusive.
fn ladder_below(rate: f64, steps: &[(f64, u8)], top: u8) -> u8 {
    steps
        .iter()
        .find(|(limit, _)| rate < *limit)
        .map_or(top, |&(_, code)| code)
}

/// SensorLSM6DSV: its ODR code (1 is 1.875 Hz, which is also its low-power mode).
fn lsm6dsv_rate(rate: f64) -> u8 {
    ladder(
        rate,
        &[
            (7.5, 2),
            (30.0, 4),
            (60.0, 5),
            (120.0, 6),
            (240.0, 7),
            (480.0, 8),
            (960.0, 9),
            (1920.0, 10),
            (3840.0, 11),
        ],
        12,
    )
}

/// SensorLIS2DW12 (1 is 12.5 Hz in high-performance mode, 1.6 Hz in low power).
fn lis2dw12_rate(rate: f64) -> u8 {
    ladder(
        rate,
        &[
            (12.5, 1),
            (25.0, 3),
            (50.0, 4),
            (100.0, 5),
            (200.0, 6),
            (400.0, 7),
            (800.0, 8),
        ],
        9,
    )
}

/// SensorLIS2MDL: 10, 20, 50 or 100 Hz.
fn lis2mdl_rate(rate: f64) -> u8 {
    ladder(rate, &[(10.0, 0), (20.0, 1), (50.0, 2)], 3)
}

/// SensorADXL371: 320, 640, 1280 or 2560 Hz.
fn adxl371_rate(rate: f64) -> u8 {
    ladder(rate, &[(320.0, 0), (640.0, 1), (1280.0, 2)], 3)
}

/// SensorLIS3MDL's low-power rate, which its low-power mode also reads back from.
const LIS3MDL_LOW_POWER: u8 = 0x08;

/// SensorLIS3MDL: a mode and a rate in one code.
fn lis3mdl_rate(rate: f64) -> u8 {
    match rate {
        r if r > 560.0 => 0x01,
        r if r > 300.0 => 0x11,
        r if r > 155.0 => 0x21,
        r if r > 50.0 => 0x31,
        r if r > 20.0 => 0x3E,
        r if r > 10.0 => 0x3A,
        _ => LIS3MDL_LOW_POWER,
    }
}

/// SensorLSM303DLHC's accel.
fn lsm303dlhc_accel_rate(rate: f64) -> u8 {
    ladder(
        rate,
        &[
            (1.0, 1),
            (10.0, 2),
            (25.0, 3),
            (50.0, 4),
            (100.0, 5),
            (200.0, 6),
            (400.0, 7),
        ],
        9,
    )
}

/// SensorLSM303DLHC's mag.
fn lsm303dlhc_mag_rate(rate: f64) -> u8 {
    ladder(
        rate,
        &[
            (0.75, 0),
            (1.0, 1),
            (3.0, 2),
            (7.5, 3),
            (15.0, 4),
            (30.0, 5),
            (75.0, 6),
        ],
        7,
    )
}

/// SensorLSM303AH's accel.
fn lsm303ah_accel_rate(rate: f64) -> u8 {
    ladder_below(
        rate,
        &[
            (12.5, 1),
            (25.0, 2),
            (50.0, 3),
            (100.0, 4),
            (200.0, 5),
            (400.0, 6),
            (800.0, 7),
            (1600.0, 8),
            (3200.0, 9),
        ],
        10,
    )
}

/// SensorLSM303AH's mag.
fn lsm303ah_mag_rate(rate: f64) -> u8 {
    ladder_below(rate, &[(10.0, 0), (20.0, 1), (50.0, 2)], 3)
}

/// SensorMPU9X50: the gyro's sample-rate divider off its 8 kHz output (the driver's low-pass
/// filter is off on LogAndStream), at most 255.
fn mpu9x50_rate(rate: f64) -> u8 {
    let rate = rate.clamp(4.0, 8000.0);
    (8000.0 / rate - 1.0).floor().min(255.0) as u8
}

/// ShimmerObject.setExGRateFromFreq: the ADS1292R's data rate, which a Shimmer3 ties to the
/// sampling rate (a Shimmer3R does not).
pub(crate) fn exg_rate(rate: f64) -> u8 {
    ladder(
        rate,
        &[
            (125.0, 0),
            (250.0, 1),
            (500.0, 2),
            (1000.0, 3),
            (2000.0, 4),
            (4000.0, 5),
            (8000.0, 6),
        ],
        2,
    )
}
