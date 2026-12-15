//! The ExG chips' settings in the configuration bytes (DEV-1256): the two ADS1292R chips' registers,
//! bytes 10-19 (chip 1) and 20-29 (chip 2), read and set as the Java driver sets them, and the
//! registers each ExG sensor loads when it is turned on.
//!
//! The driver holds the registers only as their settings (ExGConfigBytesDetails: each a field of a
//! register, by its mask and shift), and regenerates a chip's ten registers from them whenever one
//! of its settings changes (generateExgByteArray): so a setting rewrites its chip's whole bank, the
//! bits no setting covers dropped and the datasheet's must-be bits forced
//! (setExgByteArrayConstants). The registers are ShimmerObject's, which a Shimmer3 or Shimmer3R
//! uses: its presets and setters, not SensorEXG's, which differ.
//!
//! The ExG resolution, 16 or 24 bits, is held in the four ExG enable bits (bytes 3 and 5), as the
//! driver derives it (checkExgResolutionFromEnabledSensorsVar): 16-bit if either chip's 16-bit bit
//! is on, else 24-bit. With no ExG channel on there is nothing to hold it, and it reads as the
//! driver's default, 24-bit.

use crate::common::setting::Setting;
use crate::logandstream::configure::{corrected_sampling_rate, exg_rate, Configuration};
use crate::logandstream::model::{DeviceModel, SHIMMER_3, SHIMMER_3R};
use crate::logandstream::sensors::{exg_mode, ExgChip, ExgMode};

/// The ECG/EMG/Resp expansion board (ShimmerVerDetails.HW_ID_SR_CODES.EXP_BRD_EXG_UNIFIED).
const SR_EXG_UNIFIED: u8 = 47;

/// Each chip's first register (CONFIG1) in the configuration bytes.
const CHIP_START: [usize; 2] = [10, 20];

/// The ExG enable bits (ConfigByteLayoutShimmer3 maskExg1_24bitFlag and the others): chip 1 and
/// chip 2 in 24-bit, then in 16-bit.
const ENABLE_BITS: [(usize, u8); 4] = [(3, 0x10), (3, 0x08), (5, 0x10), (5, 0x08)];

/// A setting's field in a chip's registers: (register, shift, mask), as ExGConfigBytesDetails
/// mMapOfExGSettingsChip1 places it.
type Field = (usize, u32, u8);

const DATA_RATE: Field = (0, 0, 0x07);
const LEAD_OFF_COMPARATORS: Field = (1, 6, 0x01);
const REFERENCE_BUFFER: Field = (1, 5, 0x01);
const OSCILLATOR_CLOCK: Field = (1, 3, 0x01);
const TEST_SIGNAL: Field = (1, 1, 0x01);
const TEST_SIGNAL_SQUARE_WAVE: Field = (1, 0, 0x01);
const COMPARATOR_THRESHOLD: Field = (2, 5, 0x07);
const LEAD_OFF_CURRENT: Field = (2, 2, 0x03);
const LEAD_OFF_AC: Field = (2, 0, 0x01);
const CH1_POWER_DOWN: Field = (3, 7, 0x01);
const CH1_GAIN: Field = (3, 4, 0x07);
const CH1_INPUT: Field = (3, 0, 0x0F);
const CH2_POWER_DOWN: Field = (4, 7, 0x01);
const CH2_GAIN: Field = (4, 4, 0x07);
const CH2_INPUT: Field = (4, 0, 0x0F);
const RLD_BUFFER: Field = (5, 5, 0x01);
const RLD_LEAD_OFF_SENSE: Field = (5, 4, 0x01);
/// The four RLD input bits, channel 2's negative input down to channel 1's positive: the
/// reference electrode.
const RLD_INPUTS: Field = (5, 0, 0x0F);
/// Lead-off detection on channel 2's negative and positive inputs, then channel 1's.
const LEAD_OFF_INPUTS: [Field; 4] = [(6, 3, 0x01), (6, 2, 0x01), (6, 1, 0x01), (6, 0, 0x01)];
const RESPIRATION_DEMOD: Field = (8, 7, 0x01);
const RESPIRATION_MOD: Field = (8, 6, 0x01);
const RESPIRATION_PHASE: Field = (8, 2, 0x0F);
const RESPIRATION_64KHZ: Field = (9, 2, 0x01);
const RLD_REFERENCE_HALF_SUPPLY: Field = (9, 1, 0x01);

/// The bits of each register that some setting covers and generateExgByteArray keeps, and the
/// must-be bits setExgByteArrayConstants forces on (CONFIG2 bit 7, LOFF bit 4, RESP1 bit 1, RESP2
/// bit 0); every other bit is cleared, CONFIG2's VREF_4V among them (`CONFIG2_VREF_4V`), as
/// setExgByteArrayConstants clears it.
const KEPT: [u8; 10] = [0x87, 0x6B, 0xED, 0xFF, 0xFF, 0xFF, 0x3F, 0x40, 0xFD, 0x86];
const MUST_BE_ON: [u8; 10] = [0x00, 0x80, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x01];

/// CONFIG2's VREF_4V bit (TI's ADS1292R datasheet, SBAS502C, 8.6.1.3 Table 19): set, the 4.033 V
/// internal reference; clear, 2.42 V, the chip's default. 8.3.6 "Reference" allows 4.033 V only
/// with a 5 V analog supply ("When using a 3-V analog supply, the internal reference must be set
/// to 2.42 V"), and no Shimmer ExG board has one. So every register image the library writes has
/// it clear (`reference_at_2v42`), as the Java driver writes them (setExgByteArrayConstants) and as
/// the firmware keeps them from its next releases (log-and-stream-common's
/// ShimExgRegs_correctConfig2). The data is converted at 2.42 V whatever the bit says
/// (`sensors::exg_millivolts_per_count`).
pub(crate) const CONFIG2_VREF_4V: u8 = 0x10;

/// Clears VREF_4V in both chips' CONFIG2: `registers` holds the chips' twenty registers from chip
/// 1's CONFIG1, as SET_EXG_REGS and `write_exg_registers` take them. A shorter slice is cleared as
/// far as it goes.
pub(crate) fn reference_at_2v42(registers: &mut [u8]) {
    for chip in 0..2 {
        if let Some(config2) = registers.get_mut(chip * 10 + 1) {
            *config2 &= !CONFIG2_VREF_4V;
        }
    }
}

/// `reference_at_2v42` in configuration bytes, where chip 1's registers start at byte 10, so its
/// CONFIG2 is byte 11 and chip 2's byte 21; the older settings (`Configuration::of_older`) hold them
/// at the same bytes.
pub(crate) fn config_reference_at_2v42(bytes: &mut [u8]) {
    if let Some(registers) = bytes.get_mut(CHIP_START[0]..) {
        reference_at_2v42(registers);
    }
}

/// Input selections (CH1SET / CH2SET bits 0-3).
const INPUT_NORMAL: u8 = 0;
const INPUT_SHORTED: u8 = 1;
const INPUT_TEST_SIGNAL: u8 = 5;
const INPUT_RLDIN_TO_NEG: u8 = 7;
const INPUT_ROUTE_CH3_TO_CH1: u8 = 9;

/// PGA gain codes (EXG_SETTING_OPTIONS.REG4.CH1_PGA_GAIN).
const GAIN_1: u8 = 1;
const GAIN_4: u8 = 4;
const GAIN_12: u8 = 6;

/// The two chips' registers, as the configuration bytes hold them.
struct Chips([[u8; 10]; 2]);

impl Chips {
    fn of(config: &Configuration) -> Self {
        let mut chips = [[0u8; 10]; 2];
        for (chip, &at) in chips.iter_mut().zip(&CHIP_START) {
            chip.copy_from_slice(&config.bytes[at..at + 10]);
        }
        Chips(chips)
    }

    /// As ExGConfigBytesDetails.startNewExGConig leaves them: every setting 0.
    fn cleared() -> Self {
        Chips([[0; 10]; 2])
    }

    fn field(&self, chip: usize, (register, shift, mask): Field) -> u8 {
        (self.0[chip][register] >> shift) & mask
    }

    fn set(&mut self, chip: usize, (register, shift, mask): Field, value: u8) {
        let r = &mut self.0[chip][register];
        *r = (*r & !(mask << shift)) | ((value & mask) << shift);
    }

    fn set_both(&mut self, field: Field, value: u8) {
        self.set(0, field, value);
        self.set(1, field, value);
    }

    /// Writes the chips in `regenerated` back to the bytes, each as generateExgByteArray makes it
    /// from its settings; the other is left as the bytes hold it.
    fn write(&self, config: &mut Configuration, regenerated: &[usize]) {
        for &chip in regenerated {
            let at = CHIP_START[chip];
            for (i, r) in self.0[chip].iter().enumerate() {
                config.bytes[at + i] = (r & KEPT[i]) | MUST_BE_ON[i];
            }
        }
    }

    fn exg_chips(&self) -> [ExgChip; 2] {
        self.0.map(|registers| ExgChip { registers })
    }

    fn inputs(&self) -> [u8; 4] {
        [
            self.field(0, CH1_INPUT),
            self.field(0, CH2_INPUT),
            self.field(1, CH1_INPUT),
            self.field(1, CH2_INPUT),
        ]
    }
}

/// The ExG enable bits, in exg_mode's order: chip 1 and chip 2 in 24-bit, then in 16-bit.
fn enabled(config: &Configuration) -> [bool; 4] {
    ENABLE_BITS.map(|(i, mask)| config.bytes[i] & mask != 0)
}

fn set_enabled(config: &mut Configuration, bits: [bool; 4]) {
    for ((i, mask), on) in ENABLE_BITS.into_iter().zip(bits) {
        if on {
            config.bytes[i] |= mask;
        } else {
            config.bytes[i] &= !mask;
        }
    }
}

/// ShimmerObject.mExGResolution as checkExgResolutionFromEnabledSensorsVar leaves it: 16-bit (0)
/// if either chip's 16-bit bit is on, else 24-bit (1).
fn resolution(config: &Configuration) -> u8 {
    let [_, _, e1_16, e2_16] = enabled(config);
    if e1_16 || e2_16 {
        0
    } else {
        1
    }
}

/// ShimmerObject.isEXGUsingDefaultEMGConfiguration.
fn is_emg(config: &Configuration, chips: &Chips) -> bool {
    let [e1_24, e2_24, e1_16, e2_16] = enabled(config);
    let chip1_only = (e1_16 && !e2_16) || (e1_24 && !e2_24);
    chip1_only
        && chips.inputs()
            == [
                INPUT_ROUTE_CH3_TO_CH1,
                INPUT_NORMAL,
                INPUT_SHORTED,
                INPUT_SHORTED,
            ]
}

/// ShimmerObject.isEXGUsingDefaultThreeUnipolarConfiguration.
fn is_three_unipolar(config: &Configuration, chips: &Chips) -> bool {
    let [e1_24, e2_24, e1_16, e2_16] = enabled(config);
    let both = (e1_16 && e2_16) || (e1_24 && e2_24);
    both && chips.inputs()
        == [
            INPUT_RLDIN_TO_NEG,
            INPUT_RLDIN_TO_NEG,
            INPUT_SHORTED,
            INPUT_RLDIN_TO_NEG,
        ]
}

/// The ExG sensor the driver's sensor map has on for these bytes
/// (ShimmerObject.internalCheckExgModeAndUpdateSensorMap): none while no ExG channel is on.
fn sensor_on(config: &Configuration) -> Option<&'static str> {
    let bits = enabled(config);
    if !bits.contains(&true) {
        return None;
    }
    Some(match exg_mode(&Chips::of(config).exg_chips(), bits) {
        ExgMode::Ecg => "ecg",
        ExgMode::Emg => "emg",
        ExgMode::TestSignal => "exg_test",
        ExgMode::Respiration => "exg_respiration",
        ExgMode::ThreeUnipolar => "exg_three_unipolar",
        ExgMode::Custom => "exg_custom",
    })
}

/// The ExG settings exist on a Shimmer3 with an ExG board, SR37 or SR47, and a Shimmer3R with an
/// SR47 (CompatibilityInfoForMaps.listOfCompatibleVersionInfoExgGeneral).
fn has_exg(device: &DeviceModel) -> bool {
    match device.hardware_version {
        SHIMMER_3 => device.has_exg_board(),
        SHIMMER_3R => device.expansion_board[0] == SR_EXG_UNIFIED,
        _ => false,
    }
}

/// Respiration only on an SR47 (listOfCompatibleVersionInfoExgRespiration).
fn has_respiration(device: &DeviceModel) -> bool {
    has_exg(device) && device.expansion_board[0] == SR_EXG_UNIFIED
}

/// ShimmerVerObject.isSupportedExgChipClocksJoined: an SR47 from revision 4, and every one on a
/// Shimmer3R, ties the two chips' clocks together, and chip 1 drives its clock out.
fn chip_clocks_joined(device: &DeviceModel) -> bool {
    let [id, rev, _] = device.expansion_board;
    id == SR_EXG_UNIFIED && (device.hardware_version == SHIMMER_3R || rev >= 4)
}

// --- Settings -------------------------------------------------------------------------------------

const GAINS: &[(i64, &str)] = &[
    (0, "6"),
    (1, "1"),
    (2, "2"),
    (3, "3"),
    (4, "4"),
    (5, "8"),
    (6, "12"),
];

const fn setting(
    key: &'static str,
    label: &'static str,
    options: &'static [(i64, &'static str)],
) -> Setting {
    Setting {
        key,
        label,
        options,
        text: false,
        read_only: None,
        rates_hz: &[],
    }
}

// SensorEXG's configuration options, under the driver's configuration labels
// (SensorEXG.GuiLabelConfig), with its option lists.
static RESOLUTION: Setting = setting(
    "exg_resolution",
    "Resolution",
    &[(0, "16-bit"), (1, "24-bit")],
);
/// Every channel of both chips at once (ShimmerObject.setExGGainSetting(value)); it reads as chip
/// 1's channel 1 (getExGGainSetting).
static GAIN: Setting = setting("exg_gain", "Gain", GAINS);
/// One channel's gain, as ShimmerBluetooth.writeEXGGainSetting(chip, channel, gain) sets it. The
/// driver has no configuration label for these: each is named for its chip and its register
/// setting (ExGConfigBytesDetails.EXG_SETTINGS.REG4_CHANNEL_1_PGA_GAIN and REG5's).
static CHANNEL_GAINS: [Setting; 4] = [
    setting("exg_chip1_ch1_gain", "Chip 1 Channel 1 PGA Gain", GAINS),
    setting("exg_chip1_ch2_gain", "Chip 1 Channel 2 PGA Gain", GAINS),
    setting("exg_chip2_ch1_gain", "Chip 2 Channel 1 PGA Gain", GAINS),
    setting("exg_chip2_ch2_gain", "Chip 2 Channel 2 PGA Gain", GAINS),
];
/// Both chips' data rate; it reads as chip 1's.
static RATE: Setting = setting(
    "exg_rate",
    "ExG Rate",
    &[
        (0, "125 Hz"),
        (1, "250 Hz"),
        (2, "500 Hz"),
        (3, "1 kHz"),
        (4, "2 kHz"),
        (5, "4 kHz"),
        (6, "8 kHz"),
    ],
);
/// Chip 1's RLD inputs. The electrodes offered depend on how the chips are configured
/// (ShimmerObject.checkWhichExgRefElectrodeValuesToUse): ECG, EMG, test signal, respiration, three
/// unipolar inputs, or anything else.
static REFERENCE_ELECTRODE: [Setting; 6] = [
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[(13, "Inverse Wilson CT"), (0, "Fixed Potential")],
    ),
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[(0, "Fixed Potential"), (3, "Inverse of Ch1")],
    ),
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[(0, "Test Signal")],
    ),
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[(0, "Fixed Potential")],
    ),
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[(0, "Fixed Potential"), (5, "Inverse of Ch1+Ch2")],
    ),
    setting(
        "exg_reference_electrode",
        "Reference Electrode",
        &[
            (0, "Fixed Potential"),
            (3, "Inverse of Ch1"),
            (13, "Inverse Wilson CT"),
            (7, "3-Ch Single-ended"),
        ],
    ),
];
static LEAD_OFF_DETECTION: Setting = setting(
    "exg_lead_off_detection",
    "Lead-Off Detection",
    &[(0, "Off"), (1, "DC Current")],
);
static LEAD_OFF_CURRENT_SETTING: Setting = setting(
    "exg_lead_off_current",
    "Lead-Off Current",
    &[(0, "6 nA"), (1, "22 nA"), (2, "6 uA"), (3, "22 uA")],
);
static LEAD_OFF_COMPARATOR: Setting = setting(
    "exg_lead_off_comparator",
    "Lead-Off Comparator Threshold",
    &[
        (0, "Pos:95%-Neg:5%"),
        (1, "Pos:92.5%-Neg:7.5%"),
        (2, "Pos:90%-Neg:10%"),
        (3, "Pos:87.5%-Neg:12.5%"),
        (4, "Pos:85%-Neg:15%"),
        (5, "Pos:80%-Neg:20%"),
        (6, "Pos:75%-Neg:25%"),
        (7, "Pos:70%-Neg:30%"),
    ],
);
/// Chip 2's respiration modulation clock.
static RESPIRATION_FREQ: Setting = setting(
    "exg_respiration_detect_freq",
    "Respiration Detection Freq",
    &[(0, "32 kHz"), (1, "64 kHz")],
);
/// Chip 2's respiration demodulation phase, in steps that depend on the modulation clock
/// (ShimmerObject.checkWhichExgRespPhaseValuesToUse): 32 kHz, then 64 kHz.
static RESPIRATION_PHASES: [Setting; 2] = [
    setting(
        "exg_respiration_detect_phase",
        "Respiration Detection Phase",
        &[
            (0, "0\u{B0}"),
            (1, "11.25\u{B0}"),
            (2, "22.5\u{B0}"),
            (3, "33.75\u{B0}"),
            (4, "45\u{B0}"),
            (5, "56.25\u{B0}"),
            (6, "67.5\u{B0}"),
            (7, "78.75\u{B0}"),
            (8, "90\u{B0}"),
            (9, "101.25\u{B0}"),
            (10, "112.5\u{B0}"),
            (11, "123.75\u{B0}"),
            (12, "135\u{B0}"),
            (13, "146.25\u{B0}"),
            (14, "157.5\u{B0}"),
            (15, "168.75\u{B0}"),
        ],
    ),
    setting(
        "exg_respiration_detect_phase",
        "Respiration Detection Phase",
        &[
            (0, "0\u{B0}"),
            (1, "22.5\u{B0}"),
            (2, "45\u{B0}"),
            (3, "67.5\u{B0}"),
            (4, "90\u{B0}"),
            (5, "112.5\u{B0}"),
            (6, "135\u{B0}"),
            (7, "157.5\u{B0}"),
        ],
    ),
];

/// The reference electrodes offered for how the chips are configured, in the driver's precedence
/// (respiration, ECG, EMG, test signal, three unipolar inputs, else custom).
fn reference_electrode(config: &Configuration) -> &'static Setting {
    let index = match exg_mode(&Chips::of(config).exg_chips(), enabled(config)) {
        ExgMode::Ecg => 0,
        ExgMode::Emg => 1,
        ExgMode::TestSignal => 2,
        ExgMode::Respiration => 3,
        ExgMode::ThreeUnipolar => 4,
        ExgMode::Custom => 5,
    };
    &REFERENCE_ELECTRODE[index]
}

fn respiration_phase(config: &Configuration) -> &'static Setting {
    &RESPIRATION_PHASES[Chips::of(config).field(1, RESPIRATION_64KHZ) as usize]
}

/// The ExG settings this device's configuration has, for `Configuration::settings`.
pub(crate) fn settings(config: &Configuration) -> Vec<&'static Setting> {
    let device = &config.device;
    if !has_exg(device) {
        return Vec::new();
    }
    let mut settings = vec![&RESOLUTION, &GAIN];
    settings.extend(&CHANNEL_GAINS);
    settings.extend([
        &RATE,
        reference_electrode(config),
        &LEAD_OFF_DETECTION,
        &LEAD_OFF_CURRENT_SETTING,
        &LEAD_OFF_COMPARATOR,
    ]);
    if has_respiration(device) {
        settings.extend([&RESPIRATION_FREQ, respiration_phase(config)]);
    }
    settings
}

/// The chip and field a channel gain's key names.
fn channel_gain(key: &str) -> Option<(usize, Field)> {
    match key {
        "exg_chip1_ch1_gain" => Some((0, CH1_GAIN)),
        "exg_chip1_ch2_gain" => Some((0, CH2_GAIN)),
        "exg_chip2_ch1_gain" => Some((1, CH1_GAIN)),
        "exg_chip2_ch2_gain" => Some((1, CH2_GAIN)),
        _ => None,
    }
}

/// An ExG setting's value as the driver's getConfigValueUsingConfigLabel reads it, or None if this
/// configuration has no such setting.
pub(crate) fn get(config: &Configuration, key: &str) -> Option<i64> {
    settings(config).iter().find(|s| s.key == key)?;
    let chips = Chips::of(config);
    let value = match key {
        "exg_resolution" => resolution(config),
        "exg_gain" => chips.field(0, CH1_GAIN),
        "exg_rate" => chips.field(0, DATA_RATE),
        "exg_reference_electrode" => chips.field(0, RLD_INPUTS),
        "exg_lead_off_detection" => lead_off_detection(&chips),
        "exg_lead_off_current" => chips.field(0, LEAD_OFF_CURRENT),
        "exg_lead_off_comparator" => chips.field(0, COMPARATOR_THRESHOLD),
        "exg_respiration_detect_freq" => chips.field(1, RESPIRATION_64KHZ),
        "exg_respiration_detect_phase" => chips.field(1, RESPIRATION_PHASE),
        _ => {
            let (chip, field) = channel_gain(key)?;
            chips.field(chip, field)
        }
    };
    Some(value as i64)
}

/// ShimmerObject.getEXGLeadOffCurrentMode: off (0) unless chip 1's RLD lead-off sense or either
/// chip's lead-off detection is on; then DC (1) or AC (2), by chip 1's lead-off frequency. The
/// driver offers only off and DC, but reads AC too.
fn lead_off_detection(chips: &Chips) -> u8 {
    let detecting = chips.field(0, RLD_LEAD_OFF_SENSE) == 1
        || (0..2).any(|chip| LEAD_OFF_INPUTS.iter().any(|&f| chips.field(chip, f) == 1));
    match (detecting, chips.field(0, LEAD_OFF_AC)) {
        (false, _) => 0,
        (true, 0) => 1,
        (true, _) => 2,
    }
}

/// Sets an ExG setting as the driver's setConfigValueUsingConfigLabel sets it; None if this
/// configuration has no such setting. A value that is not one of the setting's options is refused,
/// where the driver would take a reference electrode or respiration phase it does not offer and
/// then replace it with its first option (checkConfigOptionValues).
pub(crate) fn set(config: &mut Configuration, key: &str, value: i64) -> Option<Result<(), String>> {
    let setting = *settings(config).iter().find(|s| s.key == key)?;
    if !setting.options.iter().any(|&(v, _)| v == value) {
        return Some(Err(format!("{} does not take {}", key, value)));
    }
    let v = value as u8;
    let mut chips = Chips::of(config);
    let regenerated: &[usize] = match key {
        "exg_resolution" => {
            // ShimmerObject.setExGResolution: each chip's channels move to the new resolution.
            let [e1_24, e2_24, e1_16, e2_16] = enabled(config);
            let (chip1, chip2) = (e1_24 || e1_16, e2_24 || e2_16);
            let bits = if v == 0 {
                [false, false, chip1, chip2]
            } else {
                [chip1, chip2, false, false]
            };
            set_enabled(config, bits);
            &[]
        }
        "exg_gain" => {
            chips.set_both(CH1_GAIN, v);
            chips.set_both(CH2_GAIN, v);
            &[0, 1]
        }
        "exg_rate" => {
            chips.set_both(DATA_RATE, v);
            &[0, 1]
        }
        "exg_reference_electrode" => {
            chips.set(0, RLD_INPUTS, v);
            &[0]
        }
        "exg_lead_off_detection" => {
            set_lead_off_detection(config, &mut chips, v == 1);
            &[0, 1]
        }
        "exg_lead_off_current" => {
            chips.set_both(LEAD_OFF_CURRENT, v);
            &[0, 1]
        }
        "exg_lead_off_comparator" => {
            chips.set_both(COMPARATOR_THRESHOLD, v);
            &[0, 1]
        }
        "exg_respiration_detect_freq" => {
            // setEXG2RespirationDetectFreq: the phase goes to the clock's default, 112.5 degrees
            // at 32 kHz and 157.5 at 64 kHz.
            chips.set(1, RESPIRATION_64KHZ, v);
            chips.set(1, RESPIRATION_PHASE, if v == 0 { 10 } else { 7 });
            &[1]
        }
        "exg_respiration_detect_phase" => {
            chips.set(1, RESPIRATION_PHASE, v);
            &[1]
        }
        _ => {
            let (chip, field) = channel_gain(key)?;
            chips.set(chip, field, v);
            &CHIP_INDEXES[chip..=chip]
        }
    };
    chips.write(config, regenerated);
    Some(Ok(()))
}

const CHIP_INDEXES: [usize; 2] = [0, 1];

/// ShimmerObject.setEXGLeadOffCurrentMode, off or DC. With EMG's registers, chip 2's second
/// channel is powered up for lead-off detection, and down without it.
fn set_lead_off_detection(config: &Configuration, chips: &mut Chips, on: bool) {
    chips.set_both(LEAD_OFF_AC, 0);
    chips.set_both(LEAD_OFF_COMPARATORS, on as u8);
    chips.set(0, RLD_LEAD_OFF_SENSE, on as u8);
    // Channel 2's negative and positive inputs, then channel 1's: chip 1 senses both positive
    // inputs and channel 1's negative, unless its inputs are three unipolar ones; chip 2 senses
    // channel 2's positive input.
    let ch1_neg = !is_three_unipolar(config, chips);
    let sensed = [[false, on, on && ch1_neg, on], [false, on, false, false]];
    for (chip, inputs) in sensed.iter().enumerate() {
        for (&field, &sense) in LEAD_OFF_INPUTS.iter().zip(inputs) {
            chips.set(chip, field, sense as u8);
        }
    }
    if on {
        chips.set_both(LEAD_OFF_CURRENT, 1); // 22 nA
        chips.set_both(COMPARATOR_THRESHOLD, 2); // positive 90%, negative 10%
    }
    if is_emg(config, chips) {
        chips.set(1, CH2_POWER_DOWN, !on as u8);
    }
}

// --- The ExG sensors ------------------------------------------------------------------------------

/// The ExG sensors, as the Java driver names them for the host (Configuration.Shimmer3.SENSOR_ID
/// HOST_ECG, HOST_EMG, HOST_EXG_TEST, HOST_EXG_RESPIRATION, HOST_EXG_CUSTOM,
/// HOST_EXG_THREE_UNIPOLAR): each a mode of the two chips rather than a sensor of its own.
pub const EXG_SENSORS: [&str; 6] = [
    "ecg",
    "emg",
    "exg_test",
    "exg_respiration",
    "exg_custom",
    "exg_three_unipolar",
];

/// The chips' registers and the ExG enable bits as the Java driver sets them when an ExG sensor is
/// turned on or off (ShimmerObject.setDefaultConfigForSensor).
///
/// Turning one on loads its preset (setDefaultECGConfiguration, setDefaultEMGConfiguration,
/// setEXGTestSignal, setDefaultRespirationConfiguration, setEXGCustom, setExgThreeUnipolarInput):
/// every register setting cleared, then the preset's, both chips' data rate from the
/// configuration's sampling rate, and the enable bits of the chips it uses at the current
/// resolution. Nothing on a device without that sensor: respiration needs an SR47.
///
/// Turning one off clears the registers and the enable bits (clearExgConfig) if no ExG sensor is
/// left on: if the chips are configured as this sensor, or as none. The ExG sensors are each
/// other's conflicts, so the driver turns every other one off with it; and it turns a new one on
/// before it turns the others off. Turn the new one on first: the other way round the enable bits,
/// which hold the resolution, are cleared before the new sensor's are set.
///
/// Does nothing for a key that is not one of `EXG_SENSORS`.
pub fn apply_sensor_defaults(config: &mut Configuration, sensor: &str, on: bool) {
    if !EXG_SENSORS.contains(&sensor) {
        return;
    }
    if !on {
        if sensor_on(config).is_none_or(|s| s == sensor) {
            Chips::cleared().write(config, &CHIP_INDEXES);
            set_enabled(config, [false; 4]);
        }
        return;
    }
    let device = &config.device;
    if !has_exg(device) || (sensor == "exg_respiration" && !has_respiration(device)) {
        return;
    }
    // Every preset: continuous conversion, and the reference buffer on at 2.42 V.
    let mut chips = Chips::cleared();
    chips.set_both(REFERENCE_BUFFER, 1);
    let mut gain = GAIN_4;
    let mut chip2_used = true;
    match sensor {
        "ecg" => {
            chips.set(1, CH2_INPUT, INPUT_RLDIN_TO_NEG);
            chips.set(0, RLD_BUFFER, 1);
            chips.set(0, RLD_INPUTS, 13); // the Inverse Wilson CT reference electrode
            chips.set(0, RLD_REFERENCE_HALF_SUPPLY, 1);
        }
        "emg" => {
            gain = GAIN_12;
            chip2_used = false;
            chips.set(0, CH1_INPUT, INPUT_ROUTE_CH3_TO_CH1);
            chips.set(1, CH1_POWER_DOWN, 1);
            chips.set(1, CH1_INPUT, INPUT_SHORTED);
            chips.set(1, CH2_POWER_DOWN, 1);
            chips.set(1, CH2_INPUT, INPUT_SHORTED);
            chips.set(0, RLD_BUFFER, 1);
            chips.set(0, RLD_REFERENCE_HALF_SUPPLY, 1);
        }
        "exg_test" => {
            gain = GAIN_1;
            chips.set_both(TEST_SIGNAL, 1);
            chips.set_both(TEST_SIGNAL_SQUARE_WAVE, 1);
            chips.set_both(CH1_INPUT, INPUT_TEST_SIGNAL);
            chips.set_both(CH2_INPUT, INPUT_TEST_SIGNAL);
        }
        "exg_respiration" => {
            chips.set(0, RLD_BUFFER, 1);
            chips.set(0, RLD_REFERENCE_HALF_SUPPLY, 1);
            chips.set(1, RESPIRATION_DEMOD, 1);
            chips.set(1, RESPIRATION_MOD, 1);
            chips.set(1, RESPIRATION_PHASE, 10); // 112.5 degrees at 32 kHz
        }
        "exg_custom" => {
            chips.set_both(TEST_SIGNAL, 1);
            chips.set_both(TEST_SIGNAL_SQUARE_WAVE, 1);
            chips.set_both(CH2_INPUT, INPUT_RLDIN_TO_NEG);
        }
        _ => {
            // Three unipolar inputs.
            chips.set(0, CH1_INPUT, INPUT_RLDIN_TO_NEG);
            chips.set(0, CH2_INPUT, INPUT_RLDIN_TO_NEG);
            chips.set(1, CH1_INPUT, INPUT_SHORTED);
            chips.set(1, CH2_INPUT, INPUT_RLDIN_TO_NEG);
            chips.set(0, RLD_BUFFER, 1);
            chips.set(0, RLD_REFERENCE_HALF_SUPPLY, 1);
        }
    }
    chips.set_both(CH1_GAIN, gain);
    chips.set_both(CH2_GAIN, gain);
    // setDefaultExgCommon.
    if chip_clocks_joined(device) {
        chips.set(0, OSCILLATOR_CLOCK, 1);
    }
    let rate = exg_rate(corrected_sampling_rate(config.sampling_rate()));
    chips.set_both(DATA_RATE, rate);
    let sixteen_bit = resolution(config) == 0;
    chips.write(config, &CHIP_INDEXES);
    // setExgChannelBitsPerMode.
    set_enabled(
        config,
        [
            !sixteen_bit,
            !sixteen_bit && chip2_used,
            sixteen_bit,
            sixteen_bit && chip2_used,
        ],
    );
}
