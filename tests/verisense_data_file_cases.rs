//! ASM_PC's file parser tests (DEV-1381), ported as their scenarios on synthetic files: the
//! settings a payload header holds, the payloads a malformed one leaves, midday and midnight, and
//! recovering the clock of payloads stored before it was set. Where a test read a recording, the
//! file here is built from the firmware's storage format (docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md;
//! recordBuffers.c, PayloadPackaging), or taken from tests/data/java_verisense_files.txt, whose
//! files ASM_PC's parser itself has read (tests/verisense_data_file.rs).

mod common;

use common::repo_text;
use shimmer_logandstream::verisense::data_block::{ACCEL_1, LIGHT, LSM6DSV, PPG};
use shimmer_logandstream::verisense::data_file::{
    read_data_file, recover_rtc, DataFile, Problem, Restart, RunStart, RESET_REASON_REPORTED,
};
use shimmer_logandstream::verisense::message::crc16_ccitt;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const TICKS_PER_MINUTE: u64 = 60 * 32768;

/// A file of the reference, by its name.
fn reference_file(name: &str) -> Vec<u8> {
    let line = repo_text("tests/data/java_verisense_files.txt")
        .lines()
        .find(|l| l.starts_with(&format!("FILE\t{}\t", name)))
        .unwrap()
        .to_string();
    let hex = line.rsplit('\t').next().unwrap();
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A device storing payloads, as recordBuffers.c's PayloadPackaging writes them: its firmware and
/// board, its configuration bytes (from the header's byte 4), its counters and its clocks.
#[derive(Clone)]
struct Device {
    firmware: (u8, u8, u16),
    board: (u8, u8),
    design: u8,
    config: Vec<u8>,
    index: u16,
    reset_counter: u16,
    first_index: u16,
    reset_reason: u8,
    /// The real-world clock's offset from the microcontroller's, in minutes and ticks.
    offset: (u64, u64),
}

impl Device {
    fn new(firmware: (u8, u8, u16), board: (u8, u8)) -> Device {
        let fw = FirmwareVersion {
            major: firmware.0,
            minor: firmware.1,
            internal: firmware.2,
        };
        let design = shimmer_logandstream::verisense::data_file::payload_design(fw);
        let n = match design {
            13.. => 32,
            12 => 25,
            _ => 24,
        };
        let mut config = vec![0u8; n];
        config[0] = 0x10;
        Device {
            firmware,
            board,
            design,
            config,
            index: 0,
            reset_counter: 0,
            first_index: 0,
            reset_reason: RESET_REASON_REPORTED,
            offset: (0, 0),
        }
    }

    /// The LIS2DW12 at 25 Hz in low-power mode, ±4 g.
    fn with_lis2dw12(mut self) -> Device {
        self.config[0] |= 0x80 | (1 << 2);
        self.config[1] = (3 << 4) | 1;
        self
    }

    /// A reset: the counter on, the reason in the next payload, the first index after it, and the
    /// clock's offsets lost.
    fn boot(&mut self, reason: u8) {
        self.reset_counter += 1;
        self.reset_reason = reason;
        self.first_index = self.index;
        self.offset = (0, 0);
    }

    fn set_clock(&mut self, minutes: u64, ticks: u64) {
        self.offset = (minutes, ticks);
    }

    /// A payload of `blocks` ((sensor ID, its last sample's ticks since boot, its samples)),
    /// packaged at `packaged` ticks since boot.
    fn payload(&mut self, blocks: &[(u8, u64, Vec<u8>)], packaged: u64) -> Vec<u8> {
        let mut c = self.config.clone();
        c[2] = self.firmware.0;
        c[3] = self.firmware.1;
        c[4..6].copy_from_slice(&self.firmware.2.to_le_bytes());
        c[6] = self.reset_reason;
        c[7..9].copy_from_slice(&self.reset_counter.to_le_bytes());
        c[9..11].copy_from_slice(&self.first_index.to_le_bytes());
        c[11] = self.board.0;
        c[12] = self.board.1;
        self.reset_reason = RESET_REASON_REPORTED;
        let offset = self.offset.0 * TICKS_PER_MINUTE + self.offset.1;
        let mut body = c;
        for (id, end, data) in blocks {
            // Before payload design v11 the blocks carry the real-world clock's ticks.
            let t = if self.design >= 11 {
                *end
            } else {
                end + offset
            } % TICKS_PER_MINUTE;
            body.push(*id);
            body.extend_from_slice(&t.to_le_bytes()[..3]);
            body.extend_from_slice(data);
        }
        let le =
            |body: &mut Vec<u8>, v: u64, n: usize| body.extend_from_slice(&v.to_le_bytes()[..n]);
        let rwc = packaged + offset;
        if self.design >= 11 {
            le(&mut body, self.offset.0, 4);
            le(&mut body, self.offset.1, 3);
        } else {
            le(&mut body, rwc / TICKS_PER_MINUTE, 4);
            le(&mut body, rwc % TICKS_PER_MINUTE, 3);
        }
        le(&mut body, 92, 2);
        le(&mut body, 3900, 2);
        if self.design >= 10 {
            le(&mut body, packaged / TICKS_PER_MINUTE, 4);
            le(&mut body, packaged % TICKS_PER_MINUTE, 3);
        }
        let mut p = self.index.to_le_bytes().to_vec();
        p.extend_from_slice(&(body.len() as u16).to_le_bytes());
        p.extend_from_slice(&body);
        let crc = crc16_ccitt(&p);
        p.extend_from_slice(&crc.to_le_bytes());
        self.index = self.index.wrapping_add(1);
        p
    }

    /// `n` payloads of two LIS2DW12 blocks each at 25 Hz, the first block ending at `from` ticks
    /// since boot; returns the bytes and where the last block ended.
    fn lis2dw12_payloads(&mut self, n: usize, from: u64) -> (Vec<u8>, u64) {
        let span = (32.0 / 25.0 * 32768.0_f64).round() as u64;
        let mut file = Vec::new();
        let mut end = from;
        for _ in 0..n {
            let blocks = [
                (ACCEL_1, end, vec![7u8; 192]),
                (ACCEL_1, end + span, vec![9u8; 192]),
            ];
            file.extend(self.payload(&blocks, end + span + 300));
            end += 2 * span;
        }
        (file, end - span)
    }
}

/// One payload of one LIS2DW12 block, its configuration edited.
fn one_payload(device: &mut Device, edit: impl Fn(&mut Vec<u8>)) -> DataFile {
    edit(&mut device.config);
    let p = device.payload(&[(ACCEL_1, 200_000, vec![1u8; 192])], 200_300);
    read_data_file(&p)
}

// --- The payload header -----------------------------------------------------------------------------

/// ASM_PC_00010 (Test_01-21) and ASM_PC_00009's ASM_0320 and ASM_0324: the LIS2DW12's rate, range,
/// mode and low-power mode, each from a payload header (byte 5's ODR, MODE and LP_MODE, byte 4's
/// range): the rate the mode's table gives the ODR, the range as it is.
#[test]
fn each_lis2dw12_setting_is_read_from_the_payload_header() {
    // (ODR code, range, mode, LP mode, rate)
    let settings: [(u8, u8, u8, u8, f64); 23] = [
        (1, 1, 0, 0, 1.6),
        (3, 1, 0, 0, 25.0),
        (3, 0, 0, 0, 25.0),
        (3, 1, 0, 0, 25.0),
        (3, 2, 0, 0, 25.0),
        (3, 3, 0, 0, 25.0),
        (2, 1, 0, 1, 12.5),
        (3, 0, 0, 1, 25.0),
        (3, 1, 0, 1, 25.0),
        (3, 2, 0, 1, 25.0),
        (3, 3, 0, 1, 25.0),
        (4, 1, 0, 2, 50.0),
        (5, 1, 0, 3, 100.0),
        (9, 1, 0, 3, 200.0),
        (1, 1, 1, 3, 12.5),
        (4, 1, 1, 3, 50.0),
        (9, 1, 1, 3, 1600.0),
        (3, 0, 1, 3, 25.0),
        (3, 1, 1, 3, 25.0),
        (3, 2, 1, 3, 25.0),
        (3, 3, 1, 3, 25.0),
        // ASM_0320 and ASM_0324: 200 Hz in low-power mode 1, ±4 g.
        (6, 1, 0, 0, 200.0),
        (8, 1, 0, 0, 200.0),
    ];
    for (odr, range, mode, lp, rate) in settings {
        let mut device = Device::new((1, 2, 99), (61, 2));
        let file = one_payload(&mut device, |c| {
            c[0] = 0x80 | 0x10 | (range << 2);
            c[1] = (odr << 4) | (mode << 2) | lp;
        });
        let p = &file.payloads[0];
        let accel = p.data_config.accel1.unwrap();
        assert_eq!(
            (accel.range, accel.rate_hz),
            (range, rate),
            "{:?}",
            (odr, mode)
        );
        assert_eq!((p.config[1] >> 2 & 0x03, p.config[1] & 0x03), (mode, lp));
        assert_eq!(p.blocks[0].block.sampling_rate, rate);
    }
}

/// ASM_PC_00005 Test_006 and Test_007, ASM_PC_00009's ASM_0701 and ASM_2372, and ASM_PC_00020's
/// generated files: the firmware version (an internal version past 127 among them), the reset
/// reason in the first payload after a boot and cleared after it, the reset counter and the first
/// payload index after the boot, each payload's own.
#[test]
fn the_header_holds_the_firmware_the_reset_reason_the_counter_and_the_first_index() {
    let mut device = Device::new((1, 2, 200), (61, 2)).with_lis2dw12();
    device.reset_counter = 6;
    device.index = 35;
    device.boot(0x02);
    let (mut bytes, end) = device.lis2dw12_payloads(2, 400_000);
    device.boot(0x01 | 0x04);
    bytes.extend(device.lis2dw12_payloads(1, end + 40_000).0);
    let file = read_data_file(&bytes);
    let headers: Vec<(u8, u16, u16, u16)> = file
        .payloads
        .iter()
        .map(|p| {
            (
                p.reset_reason,
                p.reset_counter,
                p.first_index_after_reset,
                p.index,
            )
        })
        .collect();
    assert_eq!(
        headers,
        [(0x02, 7, 35, 35), (0xFF, 7, 35, 36), (0x05, 8, 37, 37)]
    );
    for p in &file.payloads {
        assert_eq!(
            p.firmware,
            FirmwareVersion {
                major: 1,
                minor: 2,
                internal: 200
            }
        );
        assert_eq!(
            p.hardware,
            HardwareVersion {
                major: 61,
                minor: 2
            }
        );
        assert_eq!(p.design, 12);
    }
    // A reset reason starts the parser afresh; the cleared one does not.
    let restarts: Vec<Option<Restart>> = file.payloads.iter().map(|p| p.restart).collect();
    assert_eq!(restarts, [None, None, Some(Restart::Reset)]);
}

/// ASM_PC_00009's ASM_0166_OriginalFile: a payload of the format before the extended configuration
/// (byte 4's EXT_CFG clear: no firmware version, two configuration bytes) fails to parse.
#[test]
fn a_payload_without_the_extended_configuration_is_refused() {
    let mut p = vec![0u8, 0, 10, 0, 0x80, 0x31];
    p.extend_from_slice(&[0u8; 10]);
    let crc = crc16_ccitt(&p);
    p.extend_from_slice(&crc.to_le_bytes());
    let file = read_data_file(&p);
    assert!(file.payloads.is_empty());
    assert_eq!(
        file.problems,
        [Problem::UnsupportedDesign {
            offset: 0,
            index: 0,
            firmware: None
        }]
    );
}

/// ASM_PC_00005 Test_028-043: the second generation's LSM6DSV, from a payload header's bytes
/// 18-20 and 29 (each a raw register value but the mag's rate code): the accel alone, the gyro
/// alone, with the mag, each range of each, and the rates from 15 to 1920 Hz.
#[test]
fn each_lsm6dsv_setting_is_read_from_the_payload_header() {
    // (accel on, gyro on, mag on, accel ODR and range, gyro ODR and range, mag code), and the
    // expected (accel, gyro, mag rate).
    type Expected = (Option<(u8, f64)>, Option<(u8, f64)>, Option<f64>);
    type Case = (bool, bool, bool, (u8, u8), (u8, u8), u8, Expected);
    let cases: [Case; 16] = [
        (
            true,
            false,
            false,
            (5, 1),
            (0, 0),
            0,
            (Some((1, 60.0)), None, None),
        ),
        (
            false,
            true,
            false,
            (0, 0),
            (5, 2),
            0,
            (None, Some((2, 60.0)), None),
        ),
        (
            true,
            false,
            true,
            (5, 1),
            (0, 0),
            1,
            (Some((1, 60.0)), None, Some(30.0)),
        ),
        (
            true,
            true,
            false,
            (5, 1),
            (5, 2),
            0,
            (Some((1, 60.0)), Some((2, 60.0)), None),
        ),
        (
            true,
            true,
            true,
            (5, 1),
            (5, 2),
            1,
            (Some((1, 60.0)), Some((2, 60.0)), Some(30.0)),
        ),
        (
            true,
            false,
            false,
            (5, 0),
            (0, 0),
            0,
            (Some((0, 60.0)), None, None),
        ),
        (
            true,
            false,
            false,
            (5, 2),
            (0, 0),
            0,
            (Some((2, 60.0)), None, None),
        ),
        (
            true,
            false,
            false,
            (5, 3),
            (0, 0),
            0,
            (Some((3, 60.0)), None, None),
        ),
        (
            false,
            true,
            false,
            (0, 0),
            (5, 0),
            0,
            (None, Some((0, 60.0)), None),
        ),
        (
            false,
            true,
            false,
            (0, 0),
            (5, 3),
            0,
            (None, Some((3, 60.0)), None),
        ),
        (
            false,
            true,
            false,
            (0, 0),
            (5, 4),
            0,
            (None, Some((4, 60.0)), None),
        ),
        (
            true,
            true,
            false,
            (10, 1),
            (10, 2),
            0,
            (Some((1, 1920.0)), Some((2, 1920.0)), None),
        ),
        (
            true,
            true,
            false,
            (3, 1),
            (3, 2),
            0,
            (Some((1, 15.0)), Some((2, 15.0)), None),
        ),
        (
            true,
            false,
            true,
            (5, 1),
            (0, 0),
            0,
            (Some((1, 60.0)), None, Some(15.0)),
        ),
        (
            true,
            false,
            true,
            (5, 1),
            (0, 0),
            2,
            (Some((1, 60.0)), None, Some(60.0)),
        ),
        (
            true,
            false,
            true,
            (5, 1),
            (0, 0),
            3,
            (Some((1, 60.0)), None, Some(120.0)),
        ),
    ];
    for (accel, gyro, mag, xl, g, m, expected) in cases {
        let mut device = Device::new((2, 0, 9), (68, 9));
        device.config[0] |= (accel as u8) << 6 | (gyro as u8) << 5;
        device.config[14] = xl.0 | xl.1 << 4;
        device.config[15] = g.0 | g.1 << 4;
        device.config[16] = m;
        device.config[25] = (mag as u8) << 2;
        let p = device.payload(&[], 1000);
        let file = read_data_file(&p);
        let d = file.payloads[0].data_config.lsm6dsv.unwrap();
        assert_eq!((d.accel, d.gyro, d.mag_rate_hz), expected);
    }
}

/// The LSM6DSV's operating modes (DEV-1638): the accel's in a payload header's byte 18, bits 7-6,
/// and the gyro's in byte 20, bit 2, beside the fields they share those bytes with, each read from
/// its own bits (the firmware's storage format doc, §3; backupConfigSettings, main.c). Files from
/// firmware without the modes hold 0 there, high-performance, which is what it ran.
#[test]
fn the_lsm6dsv_modes_are_read_from_the_payload_header_beside_their_neighbours() {
    for (accel, gyro, accel_mode, gyro_mode) in [
        (true, true, 0u8, 0u8),
        (true, true, 1, 1),
        (true, true, 2, 0),
        (true, true, 3, 1),
        (false, true, 3, 1),
        (true, false, 3, 1),
    ] {
        let mut device = Device::new((2, 0, 9), (68, 9));
        device.config[0] |= (accel as u8) << 6 | (gyro as u8) << 5;
        // The GSR in auto-range at 128 Hz, its range in byte 20's bits 7-5.
        device.config[13] = 0x80;
        device.config[24] = 19;
        // The accel at 60 Hz, ±4 g; the gyro at 60 Hz, 500 dps; the mag at 60 Hz.
        device.config[14] = accel_mode << 6 | 1 << 4 | 5;
        device.config[15] = 2 << 4 | 5;
        device.config[16] = 4 << 5 | gyro_mode << 2 | 2;
        device.config[25] = 0x04;
        let p = device.payload(&[], 1000);
        let file = read_data_file(&p);
        let data = &file.payloads[0].data_config;
        let d = data.lsm6dsv.unwrap();
        assert_eq!(d.accel, accel.then_some((1, 60.0)));
        assert_eq!(d.gyro, gyro.then_some((2, 60.0)));
        assert_eq!(d.mag_rate_hz, Some(60.0));
        assert_eq!(d.accel_op_mode, accel.then_some(accel_mode));
        assert_eq!(d.gyro_op_mode, gyro.then_some(gyro_mode));
        assert_eq!(data.adc.unwrap().gsr_range, Some(4));
    }
}

/// ASM_PC_00005 Test_024-026 and Test_044-053 and 056: the GSR at each fixed range and in
/// auto-range, and the battery, from a payload header (byte 17's enables, byte 20's range, byte
/// 28's rate), on the GSR+, the second-generation IMU and the Pulse+; and before payload design
/// v12, which has no ADC rate, none.
#[test]
fn each_gsr_range_and_the_battery_are_read_from_the_payload_header() {
    for board in [(62, 2), (61, 5), (68, 9)] {
        let firmware = if board.0 == 62 {
            (1, 2, 91)
        } else {
            (2, 0, 13)
        };
        for range in 0..5u8 {
            let mut device = Device::new(firmware, board);
            device.config[13] = 0x80 | 0x02;
            device.config[16] = range << 5;
            device.config[24] = 33; // 5.12 Hz
            let file = read_data_file(&device.payload(&[], 1000));
            let adc = file.payloads[0].data_config.adc.unwrap();
            assert_eq!(
                (adc.battery, adc.gsr_range, adc.vprog),
                (true, Some(range), false)
            );
            assert_eq!(adc.rate_hz, 5.12);
        }
        let mut device = Device::new(firmware, board);
        device.config[13] = 0x02;
        device.config[24] = 19;
        let file = read_data_file(&device.payload(&[], 1000));
        let adc = file.payloads[0].data_config.adc.unwrap();
        assert_eq!(
            (adc.battery, adc.gsr_range, adc.rate_hz),
            (true, None, 128.0)
        );
    }
    let mut device = Device::new((1, 2, 87), (62, 2));
    device.config[13] = 0x80 | 0x02;
    assert!(read_data_file(&device.payload(&[], 1000)).payloads[0]
        .data_config
        .adc
        .is_none());
}

// --- Files the parser cannot read whole ---------------------------------------------------------------

/// ASM_PC_00009's ASM_0707: the payloads read before a malformed one are kept: a file cut short in
/// its last payload, and a payload with a block of no known length.
#[test]
fn the_payloads_before_a_malformed_one_are_kept() {
    let cut = read_data_file(&reference_file("cut_short"));
    assert_eq!(cut.payloads.len(), 1);
    assert_eq!(cut.payloads[0].blocks.len(), 2);
    assert!(matches!(cut.problems[..], [Problem::CutShort { .. }]));
    let mut device = Device::new((1, 2, 99), (61, 2)).with_lis2dw12();
    let (mut bytes, _) = device.lis2dw12_payloads(2, 300_000);
    bytes.extend(device.payload(&[(10, 500_000, vec![0u8; 8])], 500_100));
    let file = read_data_file(&bytes);
    assert_eq!(file.payloads.len(), 2);
    assert!(matches!(
        file.problems[..],
        [Problem::Unreadable { index: 2, .. }]
    ));
}

/// On a Pulse+ before firmware v2.02.000 the reader warns that the hub PPG's "IR" and "red" hold
/// other measurements: once a run, at the first payload with a PPG block, and again after
/// a configuration change starts a new run; its values are as the firmware wrote them, unsigned. Not
/// from v2.02.000.
#[test]
fn a_pulse_plus_hub_ppg_before_v2_02_000_is_warned_of_once_a_run() {
    let firmware = FirmwareVersion {
        major: 2,
        minor: 1,
        internal: 3,
    };
    let mut device = Device::new((2, 1, 3), (68, 9));
    device.config[13] = 0x70;
    let block = |end: u64| {
        let mut data = vec![0u8; 32 * 9];
        data[..3].copy_from_slice(&[0xFF, 0xFF, 0xB7]);
        (PPG, end, data)
    };
    let mut bytes = device.payload(&[], 99_000);
    bytes.extend(device.payload(&[block(100_000)], 100_200));
    bytes.extend(device.payload(&[block(140_000)], 140_200));
    device.config[17] = 1 << 2;
    bytes.extend(device.payload(&[block(180_000)], 180_200));
    let file = read_data_file(&bytes);
    assert_eq!(
        file.problems,
        [
            Problem::HubPpgColumns {
                payload: 1,
                firmware
            },
            Problem::HubPpgColumns {
                payload: 3,
                firmware
            },
        ]
    );
    let first = &file.payloads[1].blocks[0].block.samples[0];
    assert_eq!(first.value("PPG_Green").unwrap().raw, Some(0xB7FFFF as f64));
    let mut device = Device::new((2, 2, 0), (68, 9));
    device.config[13] = 0x70;
    let mut counted = vec![0u8; 10];
    counted[0] = 1;
    let file = read_data_file(&device.payload(&[(PPG, 100_000, counted)], 100_200));
    assert!(file.problems.is_empty(), "{:?}", file.problems);
}

/// From firmware v2.02.000 a second-generation PPG block is counted (the doc, §4.4): one whose
/// count runs past the footer cannot be walked, and nor can one under a header with none of green,
/// IR and red on (blue alone, which the hub ignores), as the firmware writes no such block; each
/// payload is skipped and the next read. The header's PPG then is off. A counted block holds the
/// channels on, at the rate header byte 21's PPG_SR gives.
#[test]
fn a_counted_hub_ppg_block_that_cannot_be_walked_skips_its_payload() {
    let hub = |enables: u8, sample_rate: u8| {
        let mut device = Device::new((2, 2, 0), (68, 9));
        device.config[13] = enables;
        device.config[17] = sample_rate << 2;
        device
    };
    // Green alone at 200 Hz, two samples; then a count of 9 past the footer.
    let mut device = hub(0x40, 3);
    let mut bytes = device.payload(&[(PPG, 100_000, vec![2, 1, 0, 0, 2, 0, 0])], 100_200);
    bytes.extend(device.payload(&[(PPG, 101_000, vec![9, 1, 0, 0])], 101_200));
    bytes.extend(device.payload(&[(PPG, 102_000, vec![1, 3, 0, 0])], 102_200));
    let file = read_data_file(&bytes);
    assert_eq!(file.payloads.len(), 2);
    assert!(matches!(
        file.problems[..],
        [Problem::Unreadable { index: 1, .. }]
    ));
    let first = &file.payloads[0].blocks[0].block;
    assert_eq!((first.samples.len(), first.sampling_rate), (2, 200.0));
    let names: Vec<&str> = first.samples[0].values.iter().map(|v| v.channel).collect();
    assert_eq!(names, ["PPG_Green"]);
    // Blue alone.
    let mut device = hub(0x04, 0);
    let bytes = device.payload(&[(PPG, 100_000, vec![1, 1, 0, 0])], 100_200);
    let file = read_data_file(&bytes);
    assert!(file.payloads.is_empty());
    assert!(matches!(
        &file.problems[..],
        [Problem::Unreadable { index: 0, reason, .. }] if reason.contains("none of green, IR and red")
    ));
    let mut device = hub(0x04, 0);
    let file = read_data_file(&device.payload(&[], 1000));
    assert!(file.payloads[0].data_config.ppg.is_none());
    // Before v2.02.000, blue alone started the hub's PPG, all three channels at 25 Hz.
    let mut device = Device::new((2, 1, 3), (68, 9));
    device.config[13] = 0x04;
    device.config[17] = 3 << 2;
    let file = read_data_file(&device.payload(&[], 1000));
    let ppg = file.payloads[0].data_config.ppg.clone().unwrap();
    assert_eq!((ppg.hub, ppg.rate_hz), (true, 25.0));
}

// --- The firmware's own PPG (PPG_FW_CONTROL) ------------------------------------------------------

/// A Pulse+ payload with the channels given (header byte 17), GEN_CFG_3 (header byte 29), the LED
/// bytes (header bytes 23-27) and PPG_SR at 200 Hz (header byte 21) with SMP_AVE 1 (byte 22),
/// holding a PPG block of two samples of green, IR and red (all three columns, with no count,
/// before v2.02.000), or none with no channel on.
fn fw_control_payload(
    firmware: (u8, u8, u16),
    channels: u8,
    gen_cfg_3: u8,
    leds: [u8; 5],
) -> DataFile {
    let samples = if firmware >= (2, 2, 0) { 2 } else { 32 };
    fw_control_payload_at(firmware, channels, gen_cfg_3, leds, (2, 0), samples)
}

/// The same, with header byte 21's PPG_SR and byte 22's SMP_AVE codes given, and a block of
/// `samples` samples of green, IR and red (from v2.02.000 counted, each sample's three values
/// its index, its index + 1 and its index + 2).
fn fw_control_payload_at(
    firmware: (u8, u8, u16),
    channels: u8,
    gen_cfg_3: u8,
    leds: [u8; 5],
    (sample_rate, average): (u8, u8),
    samples: u8,
) -> DataFile {
    let mut device = Device::new(firmware, (68, 9));
    device.config[13] = channels;
    device.config[17] = sample_rate << 2;
    device.config[18] = average << 5;
    device.config[19..24].copy_from_slice(&leds);
    device.config[25] = gen_cfg_3;
    let blocks = if channels == 0 {
        vec![]
    } else if firmware >= (2, 2, 0) {
        let mut data = vec![samples];
        for i in 0..samples {
            data.extend([i, 0, 0, i + 1, 0, 0, i + 2, 0, 0]);
        }
        vec![(PPG, 100_000, data)]
    } else {
        vec![(PPG, 100_000, vec![1u8; samples as usize * 9])]
    };
    read_data_file(&device.payload(&blocks, 100_200))
}

/// The LED drive in mA (green, IR, red) a payload gives.
fn led_drive(file: &DataFile) -> Option<(f64, f64, f64)> {
    file.payloads[0]
        .ppg_led_drive
        .map(|d| (d.green_ma, d.ir_ma, d.red_ma))
}

/// The six vectors of the firmware's own PPG, on a Pulse+ with green, IR and red on (header byte 17
/// 0x70) unless said: whether the firmware ran it (header byte 29's bit 7 set, its ALGO_HUB_EN
/// clear, a channel on, from v2.02.000), and where it did, each LED's drive, code × 0.125 mA ×
/// (range + 1) (verisense-firmware's storage format doc, header bytes 21-27 and 29).
#[test]
fn a_payload_header_says_whether_the_firmware_ran_the_ppg_and_its_led_drive() {
    let v2_2_0 = (2, 2, 0);
    // V1: 10 mA each, the 32 mA range.
    let v1 = fw_control_payload(v2_2_0, 0x70, 0x82, [0x50, 0x50, 0x50, 0, 0]);
    assert_eq!(v1.payloads[0].ppg_fw_control, Some(true));
    assert_eq!(led_drive(&v1), Some((10.0, 10.0, 10.0)));
    // V2: green and red at code 160 in the 64 mA range, IR at 0.
    let v2 = fw_control_payload(v2_2_0, 0x70, 0x82, [0xA0, 0x00, 0xA0, 0, 0x11]);
    assert_eq!(v2.payloads[0].ppg_fw_control, Some(true));
    assert_eq!(led_drive(&v2), Some((40.0, 0.0, 40.0)));
    // V3: full scale in the 128 mA range.
    let v3 = fw_control_payload(v2_2_0, 0x70, 0x82, [0xFF, 0xFF, 0xFF, 0, 0x3F]);
    assert_eq!(v3.payloads[0].ppg_fw_control, Some(true));
    assert_eq!(led_drive(&v3), Some((127.5, 127.5, 127.5)));
    // V4: ALGO_HUB_EN set, so the algorithm ran.
    let v4 = fw_control_payload(v2_2_0, 0x70, 0xA2, [0; 5]);
    assert_eq!(v4.payloads[0].ppg_fw_control, Some(false));
    assert_eq!(led_drive(&v4), None);
    // V5: v2.01.005 copies the bit without acting on it; its header records no mode, and its LED
    // bytes are not read.
    let v5 = fw_control_payload((2, 1, 5), 0x70, 0x82, [0x50, 0x50, 0x50, 0, 0]);
    assert_eq!(v5.payloads[0].ppg_fw_control, None);
    assert_eq!(led_drive(&v5), None);
    assert!(matches!(v5.problems[..], [Problem::HubPpgColumns { .. }]));
    // V6: no PPG channel on, and no PPG block.
    let v6 = fw_control_payload(v2_2_0, 0x00, 0x82, [0; 5]);
    assert_eq!(v6.payloads[0].ppg_fw_control, Some(false));
    assert_eq!(led_drive(&v6), None);
    for f in [&v1, &v2, &v3, &v4, &v6] {
        assert!(f.problems.is_empty(), "{:?}", f.problems);
    }
    // Another board's header has no such field, whatever its byte 29 holds.
    let mut imu = Device::new(v2_2_0, (61, 5));
    imu.config[25] = 0x80;
    let file = read_data_file(&imu.payload(&[], 1000));
    assert_eq!(file.payloads[0].ppg_fw_control, None);
}

/// The shared vectors V7-V15 as a payload header records them: header byte 21 holds the PPG_SR
/// code the firmware ran (`fw_ppg_sample_rate_code`), byte 22 SMP_AVE, and the rate is the one
/// divided by the other (verisense-firmware's storage format doc, §4.4). Each: (PPG_SR and SMP_AVE
/// asked for, the rate, the PPG_SR code run).
const FW_PPG_RATE_VECTORS: [(&str, u8, u8, f64, u8); 9] = [
    ("V7", 0, 1, 25.0, 0),
    ("V8", 0, 0, 50.0, 0),
    ("V9", 2, 0, 200.0, 2),
    ("V10", 3, 0, 200.0, 2),
    ("V11", 5, 2, 200.0, 4),
    ("V12", 5, 3, 125.0, 5),
    ("V13", 5, 5, 31.25, 5),
    ("V14", 0, 7, 1.5625, 0),
    ("V15", 0, 2, 12.5, 0),
];

/// The firmware's own PPG is timed at header byte 21's PPG_SR over byte 22's SMP_AVE, byte 21
/// being the code it ran; each block's samples 1/rate apart, the last at the block's end. With
/// ALGO_HUB_EN, or with the bit clear, the hub's rule as before: 200 Hz from PPG_SR's code 2.
#[test]
fn the_firmwares_own_ppg_is_timed_at_ppg_sr_over_smp_ave() {
    let read = |gen_cfg_3: u8, codes: (u8, u8), samples: u8| {
        let file = fw_control_payload_at(
            (2, 2, 0),
            0x70,
            gen_cfg_3,
            [0x50, 0x50, 0x50, 0, 0],
            codes,
            samples,
        );
        assert!(file.problems.is_empty(), "{:?}", file.problems);
        let ppg = file.payloads[0].data_config.ppg.clone().unwrap();
        let block = file.payloads[0].blocks[0].block.clone();
        assert_eq!(block.sampling_rate, ppg.rate_hz);
        assert_eq!(block.samples.len(), samples as usize);
        let names: Vec<&str> = block.samples[0].values.iter().map(|v| v.channel).collect();
        assert_eq!(names, ["PPG_Green", "PPG_IR", "PPG_Red"]);
        (ppg.rate_hz, ppg.fw_control, block)
    };
    for (name, _, ave, hz, run) in FW_PPG_RATE_VECTORS {
        let (rate, fw_control, block) = read(0x82, (run, ave), 2);
        assert_eq!((rate, fw_control), (hz, true), "{}", name);
        let apart = block.samples[1].time_ms - block.samples[0].time_ms;
        assert!((apart - 1000.0 / hz).abs() < 1e-9, "{}: {} ms", name, apart);
        assert_eq!(block.samples[1].time_ms, block.end_time_ms, "{}", name);
    }
    // Above 25 Hz a block holds up to 24 samples: 24 at 200 Hz, 5 ms apart, the last at the end.
    let (rate, _, block) = read(0x82, (2, 0), 24);
    assert_eq!(rate, 200.0);
    assert_eq!(block.samples[23].time_ms, block.end_time_ms);
    for (i, pair) in block.samples.windows(2).enumerate() {
        assert!(
            (pair[1].time_ms - pair[0].time_ms - 5.0).abs() < 1e-9,
            "sample {}",
            i
        );
        let values: Vec<f64> = pair[0].values.iter().map(|v| v.calibrated).collect();
        assert_eq!(values, [i as f64, i as f64 + 1.0, i as f64 + 2.0]);
    }
    // Outside the mode: the hub's 25 or 200 Hz, SMP_AVE unread.
    for gen_cfg_3 in [0x02, 0xA2] {
        assert_eq!(read(gen_cfg_3, (2, 0), 2).0, 200.0);
        assert_eq!(read(gen_cfg_3, (0, 1), 2).0, 25.0);
        assert_eq!(read(gen_cfg_3, (5, 3), 2).0, 200.0);
        assert!(!read(gen_cfg_3, (5, 3), 2).1);
    }
}

/// The LED drive changes as the firmware's AGC steps and, like the first generation's LED bytes,
/// starts no new run; the mode's bit, in GEN_CFG_3, does.
#[test]
fn the_led_drive_changing_starts_no_new_run() {
    let mut device = Device::new((2, 2, 0), (68, 10));
    device.config[13] = 0x40;
    // PPG_SR 50 Hz over SMP_AVE 2: 25 Hz, a sample a block, the blocks 40 ms apart.
    device.config[18] = 1 << 5;
    device.config[25] = 0x80;
    let block = |end: u64| (PPG, end, vec![1, 5, 0, 0]);
    device.config[19] = 0x50;
    let mut bytes = device.payload(&[block(100_000)], 100_200);
    device.config[19] = 0x40;
    device.config[23] = 0x01;
    bytes.extend(device.payload(&[block(101_311)], 101_500));
    device.config[25] = 0x00;
    bytes.extend(device.payload(&[block(102_622)], 102_800));
    let file = read_data_file(&bytes);
    assert!(file.problems.is_empty(), "{:?}", file.problems);
    let restarts: Vec<Option<Restart>> = file.payloads.iter().map(|p| p.restart).collect();
    assert_eq!(restarts, [None, None, Some(Restart::ConfigurationChanged)]);
    let modes: Vec<Option<bool>> = file.payloads.iter().map(|p| p.ppg_fw_control).collect();
    assert_eq!(modes, [Some(true), Some(true), Some(false)]);
    let green: Vec<Option<f64>> = file
        .payloads
        .iter()
        .map(|p| p.ppg_led_drive.map(|d| d.green_ma))
        .collect();
    assert_eq!(green, [Some(10.0), Some(16.0), None]);
}

/// ASM_PC_00011's Test_004_ASM_1248: a 24-byte file of an erased bank does not hang the parser.
#[test]
fn a_24_byte_erased_file_is_read_at_once() {
    let file = read_data_file(&[0xFF; 24]);
    assert!(file.payloads.is_empty());
    assert_eq!(file.problems, [Problem::Erased { offset: 0 }]);
}

/// ASM_PC_00009's ASM_0319: an LIS2DW12 rate the header has off (its ODR 0) raises an error: its
/// blocks cannot be timed and are refused, and the parser refuses the whole file.
#[test]
fn an_lis2dw12_rate_of_off_refuses_its_blocks() {
    let file = read_data_file(&reference_file("rate_off"));
    let refused = file
        .problems
        .iter()
        .filter(|p| matches!(p, Problem::NotDecoded { sensor_id: ACCEL_1, reason, .. } if reason.contains("rate is off")))
        .count();
    assert_eq!(refused, 2);
}

// --- Midday and midnight ------------------------------------------------------------------------------

/// ASM_PC_00009's ASM_1665, ASM_2201 and ASM_2211: midnight inside a block splits it at the sample
/// after it, a second and no more off, and the block's second half keeps its place: its samples
/// are its bytes', and the blocks after it are read where they are.
#[test]
fn a_block_split_at_midnight_keeps_its_place() {
    let bytes = reference_file("midnight_inside_a_payload");
    let file = read_data_file(&bytes);
    let p = &file.payloads[0];
    let accel: Vec<_> = p
        .blocks
        .iter()
        .filter(|b| b.block.sensor_id == ACCEL_1)
        .collect();
    let split = accel.iter().find(|b| b.split_at.is_some()).unwrap();
    let k = split.split_at.unwrap();
    let samples = &split.block.samples;
    let day = |ms: f64| (ms / 86_400_000.0).floor();
    assert!(day(samples[k - 1].time_ms) < day(samples[k].time_ms));
    assert!(samples[k].time_ms - samples[k - 1].time_ms < 1000.0);
    // Its second half's values are its bytes' (32 samples of 6 bytes after the 4-byte header);
    // every block before it is 4 bytes and 192.
    let at = p.offset + 4 + p.config.len() + split.index * (4 + 192) + 4;
    let x = |i: usize| i16::from_le_bytes([bytes[at + 6 * i], bytes[at + 6 * i + 1]]) as f64;
    for (i, s) in samples.iter().enumerate().skip(k) {
        assert_eq!(s.values[0].raw, Some(x(i)), "sample {}", i);
    }
    assert_eq!(accel.len(), 4);
}

/// ASM_PC_00009's ASM_1802: midday between two blocks of a payload starts a new run at the second.
#[test]
fn midday_between_blocks_starts_a_run() {
    let file = read_data_file(&reference_file("midday_between_blocks"));
    let runs: Vec<Option<RunStart>> = file.payloads[0].blocks.iter().map(|b| b.run).collect();
    assert_eq!(
        runs,
        [
            Some(RunStart::Start),
            None,
            Some(RunStart::MiddayOrMidnight),
            None
        ]
    );
    // Midday between payloads starts the parser afresh.
    let file = read_data_file(&reference_file("midday_between_payloads"));
    let restarts: Vec<_> = file.payloads.iter().map(|p| p.restart).collect();
    assert_eq!(
        restarts,
        [None, None, Some(Restart::MiddayOrMidnight), None]
    );
}

/// ASM_PC_00005 Test_060 and Test_061: midnight and midday through the second generation's LSM6DSV,
/// whose block is split by its reference stream, beside fixed-length ADC blocks.
#[test]
fn an_lsm6dsv_block_split_at_midnight_is_split_by_its_reference_stream() {
    for name in [
        "gen2_midnight_lsm6dsv_and_adc_sr61_5",
        "gen2_midday_lsm6dsv_sr68_10",
    ] {
        let file = read_data_file(&reference_file(name));
        let split: Vec<_> = file
            .payloads
            .iter()
            .flat_map(|p| &p.blocks)
            .filter(|b| b.split_at.is_some())
            .collect();
        assert_eq!(split.len(), 1, "{}", name);
        assert_eq!(split[0].block.sensor_id, LSM6DSV);
        let k = split[0].split_at.unwrap();
        let s = &split[0].block.samples;
        assert!(s[k - 1].values[0].channel.starts_with("Accel2"));
        assert!(s[k].values[0].channel.starts_with("Accel2"));
    }
}

/// The ambient light's reserved rate index is warned of once a run, not at each payload
/// (`warnIfLightRateFieldUnusable`); its flag is cleared with the gap windows when midday between
/// payloads starts the parser afresh, which it decides after reading the payload's contents, so the
/// warning comes again at the payload after.
#[test]
fn the_light_rate_warning_is_given_once_a_run() {
    let mut d = Device::new((2, 2, 0), (68, 9));
    d.config[25] = 0x08;
    d.config[26] = 9 << 3;
    // Midday at 250,000 ticks since boot.
    let noon = 20_578 * 1440 + 720;
    d.set_clock(noon - 1, TICKS_PER_MINUTE - 250_000);
    let mut bytes = Vec::new();
    for end in [100_000, 200_000, 300_000, 400_000] {
        bytes.extend(d.payload(&[(LIGHT, end, vec![5u8; 180])], end + 300));
    }
    let file = read_data_file(&bytes);
    let restarts: Vec<Option<Restart>> = file.payloads.iter().map(|p| p.restart).collect();
    assert_eq!(
        restarts,
        [None, None, Some(Restart::MiddayOrMidnight), None]
    );
    assert_eq!(
        file.problems,
        [
            Problem::LightRate {
                payload: 0,
                index: 9
            },
            Problem::LightRate {
                payload: 3,
                index: 9
            }
        ]
    );
}

/// The ambient light's rate index the firmware stored, on firmware v2.02.000, which stores it, is
/// not warned of (`warnIfLightRateFieldUnusable`; API_00011 test025), and its blocks are timed at
/// its rate: index 2, 1 Hz.
#[test]
fn a_stored_light_rate_on_firmware_that_stores_it_is_not_warned_of() {
    let mut d = Device::new((2, 2, 0), (68, 9));
    d.config[25] = 0x08;
    d.config[26] = 2 << 3;
    let mut bytes = Vec::new();
    for end in [100_000, 200_000] {
        bytes.extend(d.payload(&[(LIGHT, end, vec![5u8; 180])], end + 300));
    }
    let file = read_data_file(&bytes);
    assert_eq!(file.payloads[0].design, 14);
    assert!(file.problems.is_empty(), "{:?}", file.problems);
    let rates: Vec<f64> = file
        .payloads
        .iter()
        .flat_map(|p| &p.blocks)
        .map(|b| b.block.sampling_rate)
        .collect();
    assert_eq!(rates, [1.0, 1.0]);
}

/// The ambient light's reserved rate index is warned of whatever the firmware: before v2.02.000,
/// which does not store the rate, as from it (`warnIfLightRateFieldUnusable`; API_00011 test026,
/// on v2.00.009 and v2.02.000), as no firmware writes a reserved index.
#[test]
fn a_reserved_light_rate_index_is_warned_of_whatever_the_firmware() {
    for (firmware, design) in [((2, 0, 9), 13), ((2, 2, 0), 14)] {
        let mut d = Device::new(firmware, (68, 9));
        d.config[25] = 0x08;
        d.config[26] = 9 << 3;
        let file = read_data_file(&d.payload(&[(LIGHT, 100_000, vec![5u8; 180])], 100_300));
        assert_eq!(file.payloads[0].design, design);
        assert_eq!(
            file.problems,
            [Problem::LightRate {
                payload: 0,
                index: 9
            }],
            "{:?}",
            firmware
        );
    }
}

// --- The real-world clock ------------------------------------------------------------------------------

/// What `recover_rtc` gives each payload of `files`: its offset, and whether it is said not to be
/// recovered.
fn offsets(files: &[DataFile]) -> Vec<Vec<(u16, Option<f64>, bool)>> {
    files
        .iter()
        .map(|f| {
            f.payloads
                .iter()
                .enumerate()
                .map(|(n, p)| {
                    let unrecovered = f
                        .problems
                        .contains(&Problem::ClockNotRecovered { payload: n });
                    (p.reset_counter, p.rwc_offset_ms, unrecovered)
                })
                .collect()
        })
        .collect()
}

const SET: (u64, u64) = (29_600_000, 12_345);
const SET_LATER: (u64, u64) = (29_600_900, 777);

fn ms((minutes, ticks): (u64, u64)) -> f64 {
    (minutes as f64 * 60.0 + ticks as f64 / 32768.0) * 1000.0
}

/// ASM_PC_00019 Test_001, Test_003, Test_008, Test_010 and Test_014, and its ASM-1207 and ASM-1111:
/// a device's boots, each a group by its reset counter. Boot 1 has its clock set; boot 2 records
/// without it, then has it set; boot 3 records without it and is powered off; boot 4 has it set.
/// Boot 2's payloads before the clock was set take the offset of its first after; boot 3's are
/// recovered from nothing, not even boot 4's, and are said not to be; and a boot whose payloads'
/// index starts again (an erase) is recovered whole.
#[test]
fn the_payloads_of_each_boot_before_its_clock_was_set_are_recovered_by_boot() {
    let mut d = Device::new((1, 2, 91), (62, 2)).with_lis2dw12();
    d.config[13] = 0x02;
    d.config[24] = 22;
    d.boot(0x01);
    d.set_clock(SET.0, SET.1);
    let (mut first, end) = d.lis2dw12_payloads(2, 300_000);
    d.boot(0x01);
    first.extend(d.lis2dw12_payloads(2, 100_000).0);
    // The host sets the clock; the next file starts with the payload after.
    d.set_clock(SET_LATER.0, SET_LATER.1);
    let (mut second, end2) = d.lis2dw12_payloads(2, end + 200_000);
    d.boot(0x01);
    second.extend(d.lis2dw12_payloads(2, 50_000).0);
    d.boot(0x01);
    d.set_clock(SET.0 + 2000, 0);
    second.extend(d.lis2dw12_payloads(1, end2).0);

    let files = recover_rtc(&[&first, &second]);
    let set = Some(ms(SET));
    let later_ms = ms(SET_LATER);
    let later = Some(later_ms);
    let other = Some(ms((SET.0 + 2000, 0)));
    assert_eq!(
        offsets(&files),
        [
            vec![
                (1, set, false),
                (1, set, false),
                (2, later, false),
                (2, later, false)
            ],
            vec![
                (2, later, false),
                (2, later, false),
                (3, Some(0.0), true),
                (3, Some(0.0), true),
                (4, other, false)
            ]
        ]
    );
    // Recovered, a sample is its microcontroller time plus the offset.
    let plain = read_data_file(&first);
    let (p, q) = (&files[0].payloads[2], &plain.payloads[2]);
    let (b, c) = (&p.blocks[0].block, &q.blocks[0].block);
    assert_eq!(b.end_time_ms, c.end_time_ms + later_ms);

    // ASM-1111: an erase starts the boot's payload index again; the boot is still one group.
    let mut d = Device::new((1, 2, 99), (61, 2)).with_lis2dw12();
    d.reset_counter = 11;
    d.index = 400;
    let (mut bytes, end) = d.lis2dw12_payloads(2, 100_000);
    d.index = 0;
    bytes.extend(d.lis2dw12_payloads(2, end + 300_000).0);
    d.set_clock(SET.0, SET.1);
    bytes.extend(d.lis2dw12_payloads(1, end + 900_000).0);
    let files = recover_rtc(&[&bytes]);
    let indexes: Vec<(u16, Option<f64>)> = files[0]
        .payloads
        .iter()
        .map(|p| (p.index, p.rwc_offset_ms))
        .collect();
    assert_eq!(indexes, [400, 401, 0, 1, 2].map(|i| (i, Some(ms(SET)))));
    assert!(files[0].problems.is_empty());
}

/// The payload that recovers a boot is the one after its last without the clock, its index the
/// next: where that payload is missing (a file not synced), the boot is not recovered, though a
/// later payload of it has the clock set.
#[test]
fn a_boot_whose_next_payload_is_missing_is_not_recovered() {
    let mut d = Device::new((1, 2, 99), (61, 2)).with_lis2dw12();
    d.reset_counter = 3;
    let (mut bytes, end) = d.lis2dw12_payloads(2, 100_000);
    d.index += 1;
    d.set_clock(SET.0, SET.1);
    bytes.extend(d.lis2dw12_payloads(1, end + 200_000).0);
    let files = recover_rtc(&[&bytes]);
    assert_eq!(
        offsets(&files),
        [vec![
            (3, Some(0.0), true),
            (3, Some(0.0), true),
            (3, Some(ms(SET)), false)
        ]]
    );
}

/// ASM_PC_00019 Test_009 and Test_013 (ASM-1705), and Test_010: payloads from before design v10
/// (here v1.02.083, design v9) hold no microcontroller clock, so are not recovered; from v10
/// (v1.02.085) they are, PPG among them.
#[test]
fn payloads_without_the_microcontroller_clock_are_not_recovered() {
    for (firmware, recovered) in [((1, 2, 83), false), ((1, 2, 85), true)] {
        let mut d = Device::new(firmware, (63, 3)).with_lis2dw12();
        d.config[13] = 0x20 | 0x10 | 0x40 | 0x04;
        d.config[17] = 3;
        d.reset_counter = 4;
        let mut bytes = d.payload(&[(PPG, 280_000, vec![3u8; 17 * 12])], 280_300);
        d.set_clock(SET.0, SET.1);
        bytes.extend(d.payload(&[(PPG, 300_000, vec![3u8; 17 * 12])], 300_300));
        let files = recover_rtc(&[&bytes]);
        let p = &files[0].payloads[0];
        assert_eq!(p.design, if recovered { 10 } else { 9 });
        if recovered {
            assert_eq!(p.rwc_offset_ms, Some(ms(SET)));
            assert!(p.blocks[0].block.end_time_ms > 1.7e12);
        } else {
            assert_eq!(p.rwc_offset_ms, None);
            assert!(p.blocks[0].block.end_time_ms < 1e6);
        }
        assert!(files[0].problems.is_empty());
    }
}

// --- Both photodiodes of each PPG colour (PPG_BOTH_PDS) -------------------------------------------

/// A Pulse+ payload with green, IR and red on (header byte 17) and GEN_CFG_3 (header byte 29),
/// holding one PPG block of one sample: six values from v2.02.000 with byte 29's bit 6, three
/// otherwise; before v2.02.000, 32 samples of nine bytes with no count, as that firmware's
/// block is walked.
fn both_pds_payload(firmware: (u8, u8, u16), hardware: (u8, u8), gen_cfg_3: u8) -> DataFile {
    let mut device = Device::new(firmware, hardware);
    device.config[13] = 0x70;
    device.config[25] = gen_cfg_3;
    let six = [
        0xB0, 0x2A, 0x02, 0xA0, 0x55, 0x02, 0x10, 0x6E, 0x06, 0xC8, 0xF1, 0x06, 0x40, 0x3A, 0x06,
        0xF0, 0xD2, 0x06,
    ];
    let data = if firmware < (2, 2, 0) {
        six[..9].repeat(32)
    } else if gen_cfg_3 & 0x40 != 0 {
        [&[1u8][..], &six[..]].concat()
    } else {
        [&[1u8][..], &six[..3], &six[6..9], &six[12..15]].concat()
    };
    read_data_file(&device.payload(&[(PPG, 100_000, data)], 100_200))
}

/// A payload's header says whether its PPG blocks hold both photodiodes (header byte 29's bit 6,
/// from v2.02.000, on a Pulse+ from revision 9 with a PPG channel on), and its blocks are read so:
/// the six FIFO words, each channel followed by its second photodiode.
#[test]
fn a_payload_header_says_whether_its_ppg_holds_both_photodiodes() {
    let both = both_pds_payload((2, 2, 0), (68, 10), 0x60);
    assert_eq!(both.payloads[0].ppg_both_pds, Some(true));
    assert!(both.problems.is_empty(), "{:?}", both.problems);
    let block = &both.payloads[0].blocks[0].block;
    let names: Vec<&str> = block.samples[0].values.iter().map(|v| v.channel).collect();
    assert_eq!(
        names,
        [
            "PPG_Green",
            "PPG_Green_PD3",
            "PPG_IR",
            "PPG_IR_PD1",
            "PPG_Red",
            "PPG_Red_PD1"
        ]
    );
    let raw: Vec<f64> = block.samples[0]
        .values
        .iter()
        .map(|v| v.raw.unwrap())
        .collect();
    assert_eq!(
        raw,
        [142000.0, 152992.0, 421392.0, 455112.0, 408128.0, 447216.0]
    );
    // With PPG_FW_CONTROL too.
    let fw = both_pds_payload((2, 2, 0), (68, 9), 0xC0);
    assert_eq!(fw.payloads[0].ppg_both_pds, Some(true));
    assert_eq!(fw.payloads[0].ppg_fw_control, Some(true));
    assert_eq!(fw.payloads[0].blocks[0].block.samples[0].values.len(), 6);
    // The bit clear: three values.
    let three = both_pds_payload((2, 2, 0), (68, 10), 0x20);
    assert_eq!(three.payloads[0].ppg_both_pds, Some(false));
    assert_eq!(three.payloads[0].blocks[0].block.samples[0].values.len(), 3);
    // v2.01.005 copies the bit without acting on it: no such field, and three columns.
    let older = both_pds_payload((2, 1, 5), (68, 10), 0x60);
    assert_eq!(older.payloads[0].ppg_both_pds, None);
    assert_eq!(older.payloads[0].blocks[0].block.samples[0].values.len(), 3);
    // Another board's header has no such field, whatever its byte 29 holds.
    let mut imu = Device::new((2, 2, 0), (61, 5));
    imu.config[25] = 0x40;
    let file = read_data_file(&imu.payload(&[], 1000));
    assert_eq!(file.payloads[0].ppg_both_pds, None);
}
