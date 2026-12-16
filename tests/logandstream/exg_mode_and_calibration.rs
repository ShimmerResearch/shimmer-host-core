//! The ADS1292R ExG chips as a configuration describes them: the mode their registers and the
//! enabled channels name (ECG, respiration, EMG, test signal or custom), which names the channels,
//! and each channel's millivolts per count from its gain. The reference is the Java driver:
//! ShimmerObject's isEXGUsingDefault*Configuration checks and buildMsg's ExG sections, and
//! SensorEXG.convertEXGGainSettingToValue. The register banks are the Java's own for each mode
//! (SensorEXG's ECG, EMG, test signal, respiration and custom arrays), and a Shimmer3R's 16-bit
//! ECG, EMG and test-signal banks, which differ from them in the oscillator-clock bit and gains.
//!
//! Two cases hold the Java's behaviour where a reading closer to the chip's datasheet would
//! differ:
//!
//! - the 4.033 V reference (CONFIG2 bit 4) is not applied: buildMsg converts with 2.42 V,
//!   whatever the register says;
//! - gain setting 7, which the chip does not define, is gain -1, as convertEXGGainSettingToValue
//!   has it, so the channel reads inverted.
//!
//! Not covered here, because the library has no such thing: changing the registers (a mode's
//! preset, single settings, the bits every write must set, the data rate a preset sets), the
//! commands that read and write them on a running device (GET_EXG_REGS and SET_EXG_REGS) and the
//! register fields that only such changes use (lead-off, the right-leg drive, the respiration
//! phase and frequency). A width setting for both chips is a configuration-editing notion too: each
//! chip is decoded at the width its channels arrive in.

use crate::common;

use common::same;
use shimmer_host_core::logandstream::model::{DeviceModel, Format};
use shimmer_host_core::logandstream::sensors::{
    exg_millivolts_per_count, exg_mode, ExgChip, ExgMode,
};

const START_MS: u64 = 1790960000000;

// The inquiry's ExG channel IDs: each chip's status, then its two channels, at 24 or 16 bits.
const CHIP1_24BIT: [u8; 3] = [0x1D, 0x1E, 0x1F];
const CHIP2_24BIT: [u8; 3] = [0x20, 0x21, 0x22];
const CHIP1_16BIT: [u8; 3] = [0x1D, 0x23, 0x24];
const CHIP2_16BIT: [u8; 3] = [0x20, 0x25, 0x26];

/// Which channels are enabled, as `exg_mode` takes them: chip 1 at 24 bits, chip 2 at 24 bits,
/// chip 1 at 16 bits, chip 2 at 16 bits.
const BOTH_24BIT: [bool; 4] = [true, true, false, false];
const BOTH_16BIT: [bool; 4] = [false, false, true, true];
const ONLY_CHIP1_24BIT: [bool; 4] = [true, false, false, false];
const ONLY_CHIP1_16BIT: [bool; 4] = [false, false, true, false];

/// The Java's register banks for each mode (SensorEXG), chip 1 then chip 2.
type Banks = ([u8; 10], [u8; 10]);
const ECG: Banks = (
    [2, 160, 16, 64, 64, 45, 0, 0, 2, 3],
    [2, 160, 16, 64, 71, 0, 0, 0, 2, 1],
);
const EMG: Banks = (
    [2, 160, 16, 105, 96, 32, 0, 0, 2, 3],
    [2, 160, 16, 129, 129, 0, 0, 0, 2, 1],
);
const TEST_SIGNAL: Banks = (
    [2, 163, 16, 5, 5, 0, 0, 0, 2, 1],
    [2, 163, 16, 5, 5, 0, 0, 0, 2, 1],
);
const RESPIRATION: Banks = (
    [2, 160, 16, 64, 64, 32, 0, 0, 2, 3],
    [2, 160, 16, 64, 71, 0, 0, 0, 234, 1],
);
const CUSTOM: Banks = (
    [2, 163, 16, 7, 7, 0, 0, 0, 2, 1],
    [2, 163, 16, 7, 7, 0, 0, 0, 2, 1],
);
/// The chips at power-on: every register 0, so both channels at gain setting 0, gain 6.
const ZEROED: Banks = ([0; 10], [0; 10]);

fn chips((chip1, chip2): Banks) -> [ExgChip; 2] {
    [ExgChip { registers: chip1 }, ExgChip { registers: chip2 }]
}

/// The configuration bytes of a Shimmer3 at 51.2 Hz with its ExG chips set to these registers
/// (bytes 10-19 and 20-29), its calibration blocks never written.
fn config((chip1, chip2): Banks) -> Vec<u8> {
    let mut c = vec![0u8; 384];
    c[0..2].copy_from_slice(&640u16.to_le_bytes());
    c[10..20].copy_from_slice(&chip1);
    c[20..30].copy_from_slice(&chip2);
    c[34..118].fill(0xFF);
    c
}

/// A Shimmer3 with an ECG/EMG/Resp board (SR47-4-0) on LogAndStream v1.01.003, its chips set to
/// these registers (None: the configuration not read), streaming the channels listed.
fn shimmer3(banks: Option<Banks>, channels: &[u8]) -> DeviceModel {
    let mut m = DeviceModel::new();
    m.apply_hardware_version(3);
    m.apply_firmware_version(&[3, 0, 1, 0, 1, 3]);
    m.apply_expansion_board(&[47, 4, 0]);
    if let Some(banks) = banks {
        m.apply_config_bytes(&config(banks));
    }
    // 51.2 Hz, the settings bytes, the channel count and the buffer size, then the channels.
    let mut inquiry = vec![0x80, 0x02, 0x00, 0x00, 0x00, 0x00, channels.len() as u8, 1];
    inquiry.extend_from_slice(channels);
    m.apply_inquiry(&inquiry);
    m.prepare_for_streaming();
    m
}

/// A packet carrying one value per channel, each as the firmware sends it: a status byte, a
/// 24-bit or a 16-bit big-endian word.
fn packet(m: &DeviceModel, values: &[i32]) -> Vec<u8> {
    let mut p = vec![0x00, 0x10, 0x00];
    for (&id, &v) in m.channel_ids.iter().zip(values) {
        let be = (v as u32).to_be_bytes();
        match id {
            0x1D | 0x20 => p.push(v as u8),
            0x1E..=0x22 => p.extend_from_slice(&be[1..]),
            _ => p.extend_from_slice(&be[2..]),
        }
    }
    assert_eq!(p.len(), m.packet_size);
    p
}

/// The calibrated values of these channels, decoded from one packet of these values.
fn calibrated(m: &mut DeviceModel, values: &[i32], names: &[&str]) -> Vec<f64> {
    let p = packet(m, values);
    let sample = m.decode(&p, START_MS);
    names
        .iter()
        .map(|name| {
            let i = m
                .channel_index(name, Format::Calibrated)
                .unwrap_or_else(|| panic!("{} among {:?}", name, m.channels()));
            sample.values[i]
        })
        .collect()
}

/// The ExG channels decoded, by name, without the chips' status channels, sorted.
fn exg_channels(m: &DeviceModel) -> Vec<&'static str> {
    let mut names: Vec<&str> = m
        .channels()
        .iter()
        .filter(|c| c.format == Format::Calibrated)
        .map(|c| c.name)
        .filter(|n| {
            ["ECG_", "EMG_", "Test_", "ExG"]
                .iter()
                .any(|p| n.starts_with(p))
        })
        .filter(|n| !n.starts_with("ECG_EMG_Status"))
        .collect();
    names.sort();
    names
}

fn sorted<'a>(names: &[&'a str]) -> Vec<&'a str> {
    let mut v = names.to_vec();
    v.sort();
    v
}

fn close(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

// --- The mode -------------------------------------------------------------------------------

/// Each of the Java's banks, with the chips its mode uses enabled, names its mode, and the
/// channels are named for it.
#[test]
fn each_mode_s_registers_name_the_mode_and_its_channels() {
    let both = [CHIP1_24BIT, CHIP2_24BIT].concat();
    let cases: [(Banks, &[u8], ExgMode, &[&str]); 5] = [
        (
            ECG,
            &both,
            ExgMode::Ecg,
            &[
                "ECG_LL-RA_24BIT",
                "ECG_LA-RA_24BIT",
                "ECG_Vx-RL_24BIT",
                "ECG_LL-LA_24BIT",
            ],
        ),
        (
            EMG,
            &CHIP1_24BIT,
            ExgMode::Emg,
            &["EMG_CH1_24BIT", "EMG_CH2_24BIT"],
        ),
        (
            TEST_SIGNAL,
            &both,
            ExgMode::TestSignal,
            &[
                "Test_CHIP1_CH1_24BIT",
                "Test_CHIP1_CH2_24BIT",
                "Test_CHIP2_CH1_24BIT",
                "Test_CHIP2_CH2_24BIT",
            ],
        ),
        (
            RESPIRATION,
            &both,
            ExgMode::Respiration,
            &[
                "ECG_LL-RA_24BIT",
                "ECG_LA-RA_24BIT",
                "ECG_Vx-RL_24BIT",
                "ECG_RESP_24BIT",
                "ECG_LL-LA_24BIT",
            ],
        ),
        (
            CUSTOM,
            &both,
            ExgMode::Custom,
            &[
                "ExG1_CH1_24BIT",
                "ExG1_CH2_24BIT",
                "ExG2_CH1_24BIT",
                "ExG2_CH2_24BIT",
            ],
        ),
    ];
    for (banks, channels, mode, names) in cases {
        let m = shimmer3(Some(banks), channels);
        // Chip 1 at 24 bits, and chip 2 too unless the mode uses chip 1 alone.
        let enabled = [true, channels.len() == 6, false, false];
        assert_eq!(m.exg_chips, chips(banks));
        assert_eq!(exg_mode(&m.exg_chips, enabled), mode, "{:?}", banks);
        assert_eq!(exg_channels(&m), sorted(names), "{:?}", mode);
    }
}

/// ECG, respiration and the test signal need both chips enabled at one width, EMG chip 1 alone;
/// registers that would name a mode name custom when the wrong chips are enabled.
#[test]
fn the_mode_depends_on_which_chips_are_enabled() {
    assert_eq!(exg_mode(&chips(ECG), BOTH_24BIT), ExgMode::Ecg);
    assert_eq!(exg_mode(&chips(ECG), BOTH_16BIT), ExgMode::Ecg);
    assert_eq!(exg_mode(&chips(ECG), ONLY_CHIP1_24BIT), ExgMode::Custom);
    // One chip at each width is not both at one.
    assert_eq!(
        exg_mode(&chips(ECG), [true, false, false, true]),
        ExgMode::Custom
    );

    assert_eq!(exg_mode(&chips(EMG), ONLY_CHIP1_16BIT), ExgMode::Emg);
    assert_eq!(exg_mode(&chips(EMG), ONLY_CHIP1_24BIT), ExgMode::Emg);
    assert_eq!(exg_mode(&chips(EMG), BOTH_24BIT), ExgMode::Custom);

    assert_eq!(
        exg_mode(&chips(TEST_SIGNAL), BOTH_16BIT),
        ExgMode::TestSignal
    );
    assert_eq!(
        exg_mode(&chips(TEST_SIGNAL), ONLY_CHIP1_24BIT),
        ExgMode::Custom
    );

    // Chip 2's respiration circuitry is on, but chip 2 is not enabled.
    assert_eq!(
        exg_mode(&chips(RESPIRATION), ONLY_CHIP1_16BIT),
        ExgMode::Custom
    );
    assert_eq!(
        exg_mode(&chips(RESPIRATION), ONLY_CHIP1_24BIT),
        ExgMode::Custom
    );

    // And through the configuration: ECG's registers with only chip 1 streaming.
    let m = shimmer3(Some(ECG), &CHIP1_24BIT);
    assert_eq!(
        exg_channels(&m),
        sorted(&["ExG1_CH1_24BIT", "ExG1_CH2_24BIT"])
    );
}

/// Respiration is ECG's input selection with chip 2's modulation and demodulation circuitry on
/// (RESP1 bits 6 and 7), so it is read first; as in the Java, those two bits decide it whatever the
/// inputs are.
#[test]
fn respiration_is_read_before_ecg() {
    assert_eq!(
        exg_mode(&chips(RESPIRATION), BOTH_16BIT),
        ExgMode::Respiration
    );
    assert_eq!(
        exg_mode(&chips(RESPIRATION), BOTH_24BIT),
        ExgMode::Respiration
    );

    let (chip1, mut chip2) = TEST_SIGNAL;
    chip2[8] = RESPIRATION.1[8];
    assert_eq!(
        exg_mode(&chips((chip1, chip2)), BOTH_24BIT),
        ExgMode::Respiration
    );

    // One of the two bits is not enough.
    let (chip1, mut chip2) = ECG;
    chip2[8] = 0x82;
    assert_eq!(exg_mode(&chips((chip1, chip2)), BOTH_24BIT), ExgMode::Ecg);
    chip2[8] = 0x42;
    assert_eq!(exg_mode(&chips((chip1, chip2)), BOTH_24BIT), ExgMode::Ecg);
}

/// A Shimmer3R's 16-bit banks differ from the Java's in the oscillator-clock bit and, for EMG and
/// the test signal, the gains; the mode reads only the input selections, so they name the same
/// modes.
#[test]
fn a_shimmer3r_s_banks_name_the_same_modes() {
    let ecg = (
        [0x02, 0xA8, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03],
        [0x02, 0xA0, 0x10, 0x40, 0x47, 0x00, 0x00, 0x00, 0x02, 0x01],
    );
    let emg = (
        [0x02, 0xA8, 0x10, 0x69, 0x60, 0x20, 0x00, 0x00, 0x02, 0x03],
        [0x02, 0xA0, 0x10, 0xE1, 0xE1, 0x00, 0x00, 0x00, 0x02, 0x01],
    );
    let test_signal = (
        [0x02, 0xAB, 0x10, 0x15, 0x15, 0x00, 0x00, 0x00, 0x02, 0x01],
        [0x02, 0xA3, 0x10, 0x15, 0x15, 0x00, 0x00, 0x00, 0x02, 0x01],
    );
    assert_eq!(exg_mode(&chips(ecg), BOTH_16BIT), ExgMode::Ecg);
    assert_eq!(exg_mode(&chips(emg), ONLY_CHIP1_16BIT), ExgMode::Emg);
    assert_eq!(
        exg_mode(&chips(test_signal), BOTH_16BIT),
        ExgMode::TestSignal
    );
}

/// With no ExG channel streaming, nothing is decoded as ExG, whatever the registers say.
#[test]
fn without_exg_channels_nothing_is_decoded_as_exg() {
    for banks in [ECG, ZEROED] {
        let m = shimmer3(Some(banks), &[0x00, 0x01, 0x02]);
        assert_eq!(m.exg_chips, chips(banks));
        assert!(exg_channels(&m).is_empty(), "{:?}", m.channels());
        assert!(m.channels().iter().all(|c| !c.name.contains("Status")));
    }
}

// --- Millivolts per count -------------------------------------------------------------------

/// CH1SET and CH2SET bits 4-6, as convertEXGGainSettingToValue reads them: 6, 1, 2, 3, 4, 8, 12,
/// and -1 for 7, which the chip does not define. The power-down bit and the input selection
/// around them play no part.
#[test]
fn the_gain_settings_are_6_1_2_3_4_8_12() {
    for (setting, gain) in [
        (0, 6),
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 4),
        (5, 8),
        (6, 12),
        (7, -1),
    ] {
        let mut chip = ExgChip::default();
        chip.registers[3] = setting << 4 | 0x09;
        chip.registers[4] = 0x80 | setting << 4 | 0x07;
        assert_eq!((chip.gain(0), chip.gain(1)), (gain, gain), "{}", setting);
    }
}

/// A 24-bit word's full scale is the 2.42 V reference over the gain: 403.3 mV at gain 6.
#[test]
fn a_24_bit_channel_reads_2_42_v_over_the_gain_at_full_scale() {
    let mut m = shimmer3(Some(ZEROED), &CHIP1_24BIT);
    let per_count = exg_millivolts_per_count(6, false);
    for (raw, mv) in [
        (8388607, 403.3333333),
        (1_000_000, 48.0810859),
        (-1_000_000, -48.0810859),
        (0, 0.0),
    ] {
        let v = calibrated(
            &mut m,
            &[0, raw, raw],
            &["ExG1_CH1_24BIT", "ExG1_CH2_24BIT"],
        );
        for got in v {
            assert!(same(got, raw as f64 * per_count), "{}: {}", raw, got);
            assert!(close(got, mv, 1e-6), "{}: {} mV, not {}", raw, got, mv);
        }
    }
}

/// A 16-bit word is the 24-bit one's bits 22-7, so its full scale is half the 24-bit one's: the
/// Java converts with twice the gain over 2^15 - 1.
#[test]
fn a_16_bit_channel_reads_half_the_24_bit_full_scale() {
    let mut m = shimmer3(Some(ZEROED), &CHIP1_16BIT);
    for (raw, mv) in [(32767, 201.6666667), (1000, 6.1545661)] {
        let v = calibrated(
            &mut m,
            &[0, raw, raw],
            &["ExG1_CH1_16BIT", "ExG1_CH2_16BIT"],
        );
        for got in v {
            assert!(same(got, raw as f64 * exg_millivolts_per_count(6, true)));
            assert!(close(got, mv, 1e-6), "{}: {} mV, not {}", raw, got, mv);
        }
    }
}

/// The same input reads the same millivolts at either width, to within the 0.003 % by which the
/// two full-scale denominators (2^23 - 1 and 128 x (2^15 - 1)) differ.
#[test]
fn both_widths_read_the_same_input_alike() {
    let raw = 1_048_576;
    let mut wide = shimmer3(Some(ZEROED), &CHIP1_24BIT);
    let mv24 = calibrated(&mut wide, &[0, raw, 0], &["ExG1_CH1_24BIT"])[0];
    let mut narrow = shimmer3(Some(ZEROED), &CHIP1_16BIT);
    let mv16 = calibrated(&mut narrow, &[0, raw / 128, 0], &["ExG1_CH1_16BIT"])[0];
    assert!(close(mv16 / mv24, 1.0, 1e-4), "{} / {}", mv16, mv24);
}

/// Each channel takes its own gain: chip 1's first channel at setting 6 (gain 12) halves its full
/// scale, and its second channel, and chip 2's, keep gain 6.
#[test]
fn each_channel_s_gain_is_read_from_its_own_register() {
    let (mut chip1, chip2) = ZEROED;
    chip1[3] = 6 << 4;
    let both = [CHIP1_24BIT, CHIP2_24BIT].concat();
    let mut m = shimmer3(Some((chip1, chip2)), &both);
    let full = 8388607;
    let v = calibrated(
        &mut m,
        &[0, full, full, 0, full, full],
        &[
            "ExG1_CH1_24BIT",
            "ExG1_CH2_24BIT",
            "ExG2_CH1_24BIT",
            "ExG2_CH2_24BIT",
        ],
    );
    let expected = [2420.0 / 12.0, 2420.0 / 6.0, 2420.0 / 6.0, 2420.0 / 6.0];
    for (got, want) in v.iter().zip(expected) {
        assert!(close(*got, want, 1e-9), "{:?}", v);
    }
}

/// CONFIG2 bit 4 selects the chip's 4.033 V reference, but the Java's buildMsg converts every ExG
/// channel with 2.42 V (ShimmerObject.buildMsg: ((2.42 * 1000) / gain) / (2^23 - 1)), and so does
/// this library: the bit changes nothing.
#[test]
fn the_4_033_v_reference_bit_is_not_applied_as_in_the_java() {
    let (mut chip1, chip2) = ZEROED;
    chip1[1] = 0x10;
    let mut m = shimmer3(Some((chip1, chip2)), &CHIP1_24BIT);
    let v = calibrated(
        &mut m,
        &[0, 1_000_000, 8388607],
        &["ExG1_CH1_24BIT", "ExG1_CH2_24BIT"],
    );
    assert!(close(v[0], 48.0810859, 1e-6), "{}", v[0]);
    assert!(close(v[1], 2420.0 / 6.0, 1e-9), "{}", v[1]);

    chip1[3] = 6 << 4; // gain 12
    let mut m = shimmer3(Some((chip1, chip2)), &CHIP1_24BIT);
    let v = calibrated(&mut m, &[0, 1_000_000, 0], &["ExG1_CH1_24BIT"]);
    assert!(close(v[0], 24.0405429, 1e-6), "{}", v[0]);
}

/// Until the configuration is read, the chips are at their power-on registers, every one 0: gain
/// 6 on every channel, as the Java's ExG settings start.
#[test]
fn registers_not_yet_read_leave_every_channel_at_gain_6() {
    let channels = [CHIP1_24BIT, CHIP2_16BIT].concat();
    let mut unread = shimmer3(None, &channels);
    assert_eq!(unread.exg_chips, chips(ZEROED));
    let mut zeroed = shimmer3(Some(ZEROED), &channels);
    let values = [0, 8388607, -5, 0, 32767, -7];
    let names = [
        "ExG1_CH1_24BIT",
        "ExG1_CH2_24BIT",
        "ExG2_CH1_16BIT",
        "ExG2_CH2_16BIT",
    ];
    let a = calibrated(&mut unread, &values, &names);
    let b = calibrated(&mut zeroed, &values, &names);
    assert!(
        a.iter().zip(&b).all(|(x, y)| same(*x, *y)),
        "{:?} {:?}",
        a,
        b
    );
    assert!(close(a[0], 2420.0 / 6.0, 1e-9));
    assert!(close(a[2], 2420.0 / 12.0, 1e-9));
}

/// Gain setting 7 is not a gain the chip has. The Java's convertEXGGainSettingToValue answers -1
/// for it, and buildMsg divides by that, so the channel reads inverted; this library does the
/// same, rather than falling back to gain 6.
#[test]
fn gain_setting_7_reads_as_gain_minus_1_as_in_the_java() {
    let (mut chip1, chip2) = ZEROED;
    chip1[3] = 7 << 4;
    let mut m = shimmer3(Some((chip1, chip2)), &CHIP1_24BIT);
    assert_eq!(m.exg_chips[0].gain(0), -1);
    let v = calibrated(
        &mut m,
        &[0, 8388607, 8388607],
        &["ExG1_CH1_24BIT", "ExG1_CH2_24BIT"],
    );
    assert!(close(v[0], -2420.0, 1e-9), "{}", v[0]);
    assert!(close(v[1], 2420.0 / 6.0, 1e-9), "{}", v[1]);
}
