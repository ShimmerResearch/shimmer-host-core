//! The Verisense data blocks' cases from the Java driver's own tests (API_00008, API_00011,
//! API_00015 and API_00019) and from other hosts' tests, each ported as its scenario: the same
//! inputs and the same results, through `verisense::data_block`. Where a case disagrees with the
//! references (the driver where it is right, the firmware where it is not), the test asserts the
//! reference and says so. tests/verisense/data_block.rs checks the same decoding against the
//! driver's own output, bit for bit.

use crate::common;

use common::same;
use shimmer_host_core::verisense::data_block::{
    decode_data_block, decode_stream_payload, hub_ppg_columns_warning, is_continuous,
    light_rate_hz, Adc, DataBlock, DataConfig, DataState, Light, Lis2dw12, Lsm6ds3, Lsm6dsv, Ppg,
    SkinTemperature, ACCEL_1, ADC, ALGO_HUB, BIOZ, FLICKER, GYRO_ACCEL2, HUB_PPG_COLUMNS_WARNING,
    LIGHT, LSM6DSV, PPG, SKIN_TEMP,
};
use shimmer_host_core::verisense::operational_config::OperationalConfig;
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

fn firmware(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

fn board(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

/// `[sensor ID][ticks, 3 bytes][data]`.
fn block(id: u8, ticks: u32, data: &[u8]) -> Vec<u8> {
    let mut b = vec![id];
    b.extend_from_slice(&ticks.to_le_bytes()[..3]);
    b.extend_from_slice(data);
    b
}

/// A block decoded alone, its last sample at 1000 ms.
fn decode(config: &DataConfig, id: u8, data: &[u8]) -> Result<DataBlock, String> {
    decode_data_block(config, &block(id, 0, data), 1000.0, &mut DataState::new())
}

fn words(w: &[u16]) -> Vec<u8> {
    w.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn calibrated(b: &DataBlock, sample: usize, channel: &str) -> f64 {
    b.samples[sample].value(channel).unwrap().calibrated
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

// --- Time ------------------------------------------------------------------------------------------

/// An operational configuration with the LIS2DW12 on at 25 Hz in low-power mode, ±8 g, on a
/// first-generation IMU.
fn lis2dw12_config() -> OperationalConfig {
    let mut op = vec![0u8; 72];
    op[0] = 0x5A;
    op[1] = 0x98;
    op[5] = 0x30;
    op[6] = 0x20;
    OperationalConfig::new(board(61, 4), firmware(1, 2, 110), &op).unwrap()
}

fn stream_payload(id: u8, ticks: u32, data: &[u8]) -> Vec<u8> {
    let mut p = block(id, ticks, data);
    p.extend_from_slice(&[0, 0]);
    p
}

/// A stream carries only each block's ticks, which wrap each minute: the minutes are counted from
/// 0 at the first block, one each time the ticks go back (`parseDataBlockMetaData`). Ten blocks'
/// ticks, wrapping twice: each end time is the minutes and the ticks, in milliseconds.
#[test]
fn the_streamed_ticks_count_the_minutes_from_the_first_block() {
    let ticks: [u32; 10] = [
        1551929, 1594006, 1636085, 1930631, 6628, 48704, 1437284, 1942215, 18213, 60292,
    ];
    let minutes = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2];
    let config = lis2dw12_config();
    let mut state = DataState::new();
    let mut ends = Vec::new();
    for (t, m) in ticks.iter().zip(minutes) {
        let b = decode_stream_payload(&config, &stream_payload(ACCEL_1, *t, &[0; 192]), &mut state)
            .unwrap();
        let want = (m as f64 * 60.0 + *t as f64 / 32768.0) * 1000.0;
        assert!(same(b.end_time_ms, want), "{}", t);
        assert_eq!(b.end_ticks, *t);
        ends.push(b.end_time_ms);
    }
    let round = |x: f64| (x * 10000.0).round() / 10000.0;
    assert_eq!(round(ends[0]), 47361.1145);
    assert_eq!(round(ends[1]), 48645.2026);
    assert_eq!(round(ends[4]), 60202.2705);
    // The first ticks need no earlier block: 100, then 200, are themselves.
    let mut state = DataState::new();
    for t in [100u32, 200] {
        let b = decode_stream_payload(&config, &stream_payload(ACCEL_1, t, &[0; 192]), &mut state)
            .unwrap();
        assert!(same(b.end_time_ms, t as f64 / 32768.0 * 1000.0));
    }
}

/// A new state starts the minutes, the battery's estimate and each sensor's last block again.
#[test]
fn a_new_state_starts_the_minutes_again() {
    let config = lis2dw12_config();
    let mut state = DataState::new();
    for t in [1900000u32, 100] {
        decode_stream_payload(&config, &stream_payload(ACCEL_1, t, &[0; 192]), &mut state).unwrap();
    }
    let b = decode_stream_payload(&config, &stream_payload(ACCEL_1, 50, &[0; 192]), &mut state)
        .unwrap();
    assert!(b.end_time_ms > 120_000.0);
    let mut state = DataState::new();
    let b = decode_stream_payload(&config, &stream_payload(ACCEL_1, 50, &[0; 192]), &mut state)
        .unwrap();
    assert!(same(b.end_time_ms, 50.0 / 32768.0 * 1000.0));
    assert_eq!(b.continuous, None);
}

/// A block's samples are timed back from its end at the sensor's rate, the last at the end
/// (`calculateStartTimeMs`): one sample at the end; four at 100 Hz from 30 ms before it.
#[test]
fn samples_are_timed_back_from_the_block_end_at_the_rate() {
    let mut config = DataConfig::new(board(61, 4), firmware(1, 2, 110));
    config.accel1 = Some(Lis2dw12 {
        range: 0,
        rate_hz: 50.0,
    });
    let one = decode(&config, ACCEL_1, &[0; 6]).unwrap();
    assert_eq!(one.samples.len(), 1);
    assert!(same(one.samples[0].time_ms, 1000.0));
    config.accel1 = Some(Lis2dw12 {
        range: 0,
        rate_hz: 100.0,
    });
    let four = decode(&config, ACCEL_1, &[0; 24]).unwrap();
    let times: Vec<f64> = four.samples.iter().map(|s| s.time_ms).collect();
    assert!(close(times[0], 970.0, 1e-9) && close(times[1], 980.0, 1e-9));
    assert!(close(times[3], 1000.0, 1e-9));
}

/// The ADC at 128 Hz (code 19): sixteen GSR samples 7.8125 ms apart, the last at the block's end,
/// so that consecutive blocks, a block's span apart, never overlap.
#[test]
fn consecutive_blocks_do_not_overlap() {
    let mut config = DataConfig::new(board(62, 0), firmware(1, 2, 110));
    config.adc = Some(Adc {
        battery: false,
        gsr_range: Some(4),
        vprog: false,
        rate_hz: 128.0,
    });
    let span = 16.0 * 1000.0 / 128.0;
    let mut state = DataState::new();
    let mut timeline = Vec::new();
    for k in 1..=2 {
        let b = decode_data_block(
            &config,
            &block(ADC, 0, &[0; 32]),
            k as f64 * span,
            &mut state,
        )
        .unwrap();
        assert!(close(
            b.samples[1].time_ms - b.samples[0].time_ms,
            1000.0 / 128.0,
            1e-9
        ));
        assert!(close(b.samples[15].time_ms, k as f64 * span, 1e-9));
        timeline.extend(b.samples.iter().map(|s| s.time_ms));
    }
    assert!(timeline.windows(2).all(|w| w[1] > w[0]));
}

/// The ADC's rate codes are 32768 Hz over the code's divider (`ADC_SAMPLING_RATES`): 23 51.2 Hz,
/// 12 655.36 Hz, 40 1 Hz, 19 128 Hz; 0 is off, so the channels' blocks cannot be timed and are
/// refused. A code past the table reads as its slowest, 0.64 Hz, as the driver reads it.
#[test]
fn the_adc_rate_codes_are_32768_hz_over_their_dividers() {
    let rate = |code: u8| {
        let mut op = vec![0u8; 72];
        op[0] = 0x5A;
        op[1] = 0x18;
        op[2] = 0x80;
        op[50] = code;
        let config = OperationalConfig::new(board(62, 0), firmware(1, 2, 110), &op).unwrap();
        DataConfig::of(&config).sampling_rate(ADC).unwrap()
    };
    assert_eq!(rate(23), 51.2);
    assert_eq!(rate(12), 655.36);
    assert_eq!(rate(40), 1.0);
    assert_eq!(rate(19), 128.0);
    assert_eq!(rate(0), 0.0);
    assert_eq!(rate(63), 0.64);
    let mut config = DataConfig::new(board(62, 0), firmware(1, 2, 110));
    config.adc = Some(Adc {
        battery: true,
        gsr_range: None,
        vprog: false,
        rate_hz: 0.0,
    });
    assert!(decode(&config, ADC, &[0; 4])
        .unwrap_err()
        .contains("rate is off"));
}

// --- Which sensors a configuration streams, under which IDs ----------------------------------------

fn op_config(
    hardware: HardwareVersion,
    version: FirmwareVersion,
    edit: &[(usize, u8)],
) -> DataConfig {
    let mut op = vec![0u8; 92];
    op[0] = 0x5A;
    op[9] = 9;
    op[1] = 0x18;
    for &(at, byte) in edit {
        op[at] |= byte;
    }
    DataConfig::of(&OperationalConfig::new(hardware, version, &op).unwrap())
}

fn ids(config: &DataConfig) -> Vec<u8> {
    let known = [
        ADC,
        ACCEL_1,
        GYRO_ACCEL2,
        PPG,
        LSM6DSV,
        LIGHT,
        ALGO_HUB,
        SKIN_TEMP,
    ];
    known
        .into_iter()
        .filter(|&id| config.sampling_rate(id).is_some())
        .collect()
}

/// Each sensor's blocks come under one data block ID (recordBuffers.h, SENSOR_IDS), read
/// straight from the operational configuration's enable bits: the accel and gyro under 3 on a
/// first-generation board's LSM6DS3 and under 6 on a second-generation board's LSM6DSV, with the
/// mag; the GSR, the battery and the charging voltage all under the ADC's 1; the PPG's 4; the
/// LIS2DW12's 2; the ambient light's 7, the algorithm hub's 8 and the skin temperature's 9. The
/// BioZ's 5 and flicker's 10 have no decoder.
#[test]
fn each_sensor_streams_under_its_data_block_id() {
    let gen1 = (board(61, 4), firmware(1, 2, 119));
    let gen2 = (board(68, 9), firmware(2, 2, 0));
    assert_eq!(ids(&op_config(gen1.0, gen1.1, &[(1, 0x60)])), [GYRO_ACCEL2]);
    assert_eq!(ids(&op_config(gen2.0, gen2.1, &[(1, 0x60)])), [LSM6DSV]);
    assert_eq!(ids(&op_config(gen2.0, gen2.1, &[(4, 0x04)])), [LSM6DSV]);
    assert_eq!(ids(&op_config(gen1.0, gen1.1, &[(1, 0x80)])), [ACCEL_1]);
    assert_eq!(ids(&op_config(gen2.0, gen2.1, &[(4, 0x08)])), [LIGHT]);
    assert_eq!(ids(&op_config(gen2.0, gen2.1, &[(4, 0x10)])), [SKIN_TEMP]);
    assert_eq!(ids(&op_config(gen2.0, gen2.1, &[(2, 0x70)])), [PPG]);
    let sr68_8 = (board(68, 8), firmware(1, 2, 119));
    for edit in [(2, 0x80), (3, 0x02), (3, 0x04)] {
        assert_eq!(
            ids(&op_config(sr68_8.0, sr68_8.1, &[edit])),
            [ADC],
            "{:?}",
            edit
        );
    }
    let adc = op_config(sr68_8.0, sr68_8.1, &[(2, 0x80), (3, 0x06)])
        .adc
        .unwrap();
    assert!(adc.battery && adc.vprog && adc.gsr_range.is_some());
    let hub = op_config(gen2.0, gen2.1, &[(4, 0x20)]);
    assert_eq!(ids(&hub), [ALGO_HUB]);
    for id in [BIOZ, FLICKER] {
        assert!(decode(&hub, id, &[0; 15])
            .unwrap_err()
            .contains("no decoder"));
    }
}

// --- The inertial sensors --------------------------------------------------------------------------

/// The LIS2DW12: six bytes a sample, three axes signed LSB first, calibrated with its default
/// calibration (no offset, the range's sensitivity, the default alignment: X from Y, Y from Z, Z
/// from X), as the driver applies it where no other calibration is set.
#[test]
fn the_lis2dw12_takes_six_bytes_a_sample_at_its_default_calibration() {
    let mut config = DataConfig::new(board(61, 4), firmware(1, 2, 110));
    for (range, sensitivity) in [1671.665922915, 835.832961457, 417.916480729, 208.958240364]
        .into_iter()
        .enumerate()
    {
        config.accel1 = Some(Lis2dw12 {
            range: range as u8,
            rate_hz: 25.0,
        });
        let b = decode(&config, ACCEL_1, &words(&[1000, 0xFC18, 4096, 0, 0, 0])).unwrap();
        assert_eq!(b.samples.len(), 2);
        let v = &b.samples[0];
        assert_eq!(v.value("Accel1_X").unwrap().raw, Some(1000.0));
        assert_eq!(v.value("Accel1_Y").unwrap().raw, Some(-1000.0));
        assert!(close(
            calibrated(&b, 0, "Accel1_X"),
            -1000.0 / sensitivity,
            1e-12
        ));
        assert!(close(
            calibrated(&b, 0, "Accel1_Y"),
            4096.0 / sensitivity,
            1e-12
        ));
        assert!(close(
            calibrated(&b, 0, "Accel1_Z"),
            1000.0 / sensitivity,
            1e-12
        ));
        assert_eq!(v.value("Accel1_X").unwrap().units, "m/(s^2)");
    }
}

/// The LSM6DS3: the gyro's six bytes then the accel's, twelve a sample with both on and six with
/// either alone.
#[test]
fn the_lsm6ds3_takes_twelve_bytes_a_sample_with_both_and_six_with_one() {
    let mut config = DataConfig::new(board(62, 0), firmware(1, 2, 110));
    config.gyro_accel2 = Some(Lsm6ds3 {
        gyro_range: Some(0),
        accel_range: Some(0),
        rate_hz: 52.0,
    });
    let both = decode(&config, GYRO_ACCEL2, &[0; 48]).unwrap();
    assert_eq!(both.samples.len(), 4);
    let names: Vec<&str> = both.samples[0].values.iter().map(|v| v.channel).collect();
    assert_eq!(
        names,
        ["Gyro_X", "Gyro_Y", "Gyro_Z", "Accel2_X", "Accel2_Y", "Accel2_Z"]
    );
    config.gyro_accel2 = Some(Lsm6ds3 {
        gyro_range: Some(1),
        accel_range: None,
        rate_hz: 52.0,
    });
    let gyro = decode(&config, GYRO_ACCEL2, &words(&[1000, 0, 0, 0, 0, 0])).unwrap();
    assert_eq!(gyro.samples.len(), 2);
    // Gyro Z from raw X (the LSM6DS3's default alignment: X from -Y, Y from -Z), at 500 dps.
    assert!(close(
        calibrated(&gyro, 0, "Gyro_Z"),
        1000.0 / 57.142857143,
        1e-12
    ));
}

/// A second-generation configuration: the LSM6DSV's accel at ±4 g, its gyro at ±500 dps, both at
/// 60 Hz, the mag at 30 Hz (API_00008's).
fn lsm6dsv_config(accel: bool, gyro: bool, mag: bool) -> DataConfig {
    let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 9));
    config.lsm6dsv = Some(Lsm6dsv {
        accel: accel.then_some((1, 60.0)),
        gyro: gyro.then_some((2, 60.0)),
        mag_rate_hz: mag.then_some(30.0),
        accel_op_mode: accel.then_some(0),
        gyro_op_mode: gyro.then_some(0),
    });
    config
}

fn entry(tag: u8, x: i16, y: i16, z: i16) -> Vec<u8> {
    let mut e = vec![tag << 3];
    for v in [x, y, z] {
        e.extend_from_slice(&v.to_le_bytes());
    }
    e
}

fn fifo(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut d = (entries.len() as u16).to_le_bytes().to_vec();
    for e in entries {
        d.extend_from_slice(e);
    }
    d
}

/// The LSM6DSV's tagged FIFO (API_00008 test001): a timestamp entry skipped, the accel's, gyro's
/// and mag's entries each a stream; the accel's at ±4 g, the gyro's at ±500 dps and the mag's at
/// 667 LSB/gauss, with the second generation's alignments (accel and gyro X, Y, Z from raw Y, Z,
/// X; the mag's from X, Z, Y). The driver pairs each accel sample with a gyro one in one sample;
/// here each stream has its own.
#[test]
fn the_lsm6dsv_fifo_is_read_by_tag() {
    let data = fifo(&[
        entry(0x04, 0, 0, 0),
        entry(0x01, 10, -20, 30),
        entry(0x02, 100, -200, 300),
        entry(0x0E, -150, 5, 150),
        entry(0x01, 11, -21, 31),
        entry(0x02, 101, -201, 301),
    ]);
    let b = decode(&lsm6dsv_config(true, true, true), LSM6DSV, &data).unwrap();
    assert_eq!(b.samples.len(), 5);
    let accel = &b.samples[0];
    assert_eq!(accel.value("Accel2_X").unwrap().raw, Some(100.0));
    assert!(accel.value("Gyro_X").is_none() && accel.value("Mag_X").is_none());
    assert!(close(
        calibrated(&b, 0, "Accel2_X"),
        -200.0 / 835.832961457,
        1e-4
    ));
    assert!(close(
        calibrated(&b, 0, "Accel2_Y"),
        300.0 / 835.832961457,
        1e-4
    ));
    assert!(close(
        calibrated(&b, 0, "Accel2_Z"),
        100.0 / 835.832961457,
        1e-4
    ));
    assert_eq!(b.samples[1].value("Accel2_X").unwrap().raw, Some(101.0));
    let gyro = &b.samples[2];
    assert_eq!(gyro.value("Gyro_X").unwrap().raw, Some(10.0));
    assert!(close(
        calibrated(&b, 2, "Gyro_X"),
        -20.0 / 57.142857143,
        1e-4
    ));
    assert!(close(
        calibrated(&b, 2, "Gyro_Y"),
        30.0 / 57.142857143,
        1e-4
    ));
    assert!(close(
        calibrated(&b, 2, "Gyro_Z"),
        10.0 / 57.142857143,
        1e-4
    ));
    assert_eq!(b.samples[3].value("Gyro_X").unwrap().raw, Some(11.0));
    let mag = &b.samples[4];
    assert_eq!(mag.value("Mag_X").unwrap().raw, Some(-150.0));
    assert!(mag.value("Accel2_X").is_none() && mag.value("Gyro_X").is_none());
    assert!(close(calibrated(&b, 4, "Mag_X"), -150.0 / 667.0, 1e-4));
    assert!(close(calibrated(&b, 4, "Mag_Y"), 150.0 / 667.0, 1e-4));
    assert!(close(calibrated(&b, 4, "Mag_Z"), 5.0 / 667.0, 1e-4));
}

/// The gyro alone (API_00008 test002) is the reference stream; the mag alone (test003), which
/// the firmware cannot produce as the sensor hub needs the accel or gyro running, is timed at its
/// own rate, where the driver times it at the accel and gyro's rate of 0 Hz.
#[test]
fn the_lsm6dsv_gyro_or_mag_alone() {
    let gyro = fifo(&[
        entry(0x01, 1, 2, 3),
        entry(0x04, 0, 0, 0),
        entry(0x01, 4, 5, 6),
        entry(0x01, 7, 8, 9),
    ]);
    let b = decode(&lsm6dsv_config(false, true, false), LSM6DSV, &gyro).unwrap();
    assert_eq!(b.samples.len(), 3);
    assert_eq!(b.samples[1].value("Gyro_X").unwrap().raw, Some(4.0));
    let mag = fifo(&[entry(0x0E, -100, 0, 100), entry(0x0E, -101, 1, 101)]);
    let b = decode(&lsm6dsv_config(false, false, true), LSM6DSV, &mag).unwrap();
    assert_eq!(b.samples.len(), 2);
    assert_eq!(b.samples[0].value("Mag_X").unwrap().raw, Some(-100.0));
    assert_eq!(b.samples[1].value("Mag_X").unwrap().raw, Some(-101.0));
    assert!(close(b.samples[0].time_ms, 1000.0 - 1000.0 / 30.0, 1e-9));
    // The entries any of three tags parse to; others are skipped.
    let b = decode(
        &lsm6dsv_config(true, true, true),
        LSM6DSV,
        &fifo(&[
            entry(0x02, 1, 2, 3),
            entry(0x01, 4, 5, 6),
            entry(0x0E, 7, 8, 9),
        ]),
    )
    .unwrap();
    assert_eq!(b.samples.len(), 3);
}

/// The LSM6DSV's gyro at the datasheet's 4.375 mdps/LSB at ±125 dps, doubling per range: full
/// scale at ±500 dps reads about 573.4 dps, not 500.
#[test]
fn the_lsm6dsv_gyro_sensitivity_doubles_per_range() {
    for (range, dps_per_lsb) in [0.004375, 0.00875, 0.0175, 0.035, 0.07]
        .into_iter()
        .enumerate()
    {
        let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 9));
        config.lsm6dsv = Some(Lsm6dsv {
            accel: None,
            gyro: Some((range as u8, 15.0)),
            mag_rate_hz: None,
            accel_op_mode: None,
            gyro_op_mode: Some(0),
        });
        let b = decode(&config, LSM6DSV, &fifo(&[entry(0x01, 0, 0, 1000)])).unwrap();
        // Gyro Y from raw Z.
        assert!(close(
            calibrated(&b, 0, "Gyro_Y"),
            1000.0 * dps_per_lsb,
            1e-6
        ));
        if range == 2 {
            let b = decode(&config, LSM6DSV, &fifo(&[entry(0x01, 0, 0, 32767)])).unwrap();
            assert!(close(calibrated(&b, 0, "Gyro_Y"), 573.4, 0.05));
        }
    }
}

/// The LSM6DSV's accel at the datasheet's 0.061 mg/LSB at ±2 g, as the driver and the firmware's
/// calibration seed (asm_calibration.c, SC_ACCEL_SENS) have it, not full scale over 32768 (the doc,
/// §9.1.3): 0.0576% apart.
#[test]
fn the_lsm6dsv_accel_is_at_the_datasheets_sensitivity() {
    let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 9));
    config.lsm6dsv = Some(Lsm6dsv {
        accel: Some((0, 15.0)),
        gyro: None,
        mag_rate_hz: None,
        accel_op_mode: Some(0),
        gyro_op_mode: None,
    });
    let b = decode(&config, LSM6DSV, &fifo(&[entry(0x02, 0, 0, 32767)])).unwrap();
    // Accel Y from raw Z.
    let y = calibrated(&b, 0, "Accel2_Y");
    assert!(same(y, 32767.0 / 1671.665922915) || close(y, 32767.0 / 1671.665922915, 1e-12));
    assert!(!close(y, 2.0 / 32768.0 * 9.80665 * 32767.0, 1e-3));
}

/// The LSM6DSV's streams each on their own rate (the doc, §4.3): accel and gyro interleaved at 60
/// Hz each a sixtieth of a second apart, not half that, each's last at the block's end; the mag's,
/// sparser, spread over the accel's span, 6 accel samples at 60 Hz being 0.1 s and 2 mag ones 50 ms
/// apart, not at the mag's nominal rate, its last at the end too.
#[test]
fn the_lsm6dsv_streams_are_timed_each_on_its_own_rate() {
    let a = || entry(0x02, 0, 0, 0);
    let g = || entry(0x01, 0, 0, 0);
    let m = || entry(0x0E, 0, 0, 0);
    let b = decode(
        &lsm6dsv_config(true, true, false),
        LSM6DSV,
        &fifo(&[a(), g(), a(), g(), a(), g()]),
    )
    .unwrap();
    let t: Vec<f64> = b.samples.iter().map(|s| s.time_ms).collect();
    assert!(close(t[1] - t[0], 1000.0 / 60.0, 1e-9) && close(t[4] - t[3], 1000.0 / 60.0, 1e-9));
    assert!(close(t[2], 1000.0, 1e-9) && close(t[5], 1000.0, 1e-9));
    let mut config = lsm6dsv_config(true, false, true);
    config.lsm6dsv.as_mut().unwrap().mag_rate_hz = Some(15.0);
    let b = decode(
        &config,
        LSM6DSV,
        &fifo(&[a(), a(), a(), m(), a(), a(), a(), m()]),
    )
    .unwrap();
    let mag: Vec<f64> = b
        .samples
        .iter()
        .filter(|s| s.value("Mag_X").is_some())
        .map(|s| s.time_ms)
        .collect();
    assert!(close(mag[1] - mag[0], 1000.0 / 20.0, 1e-9));
    assert!(close(mag[1], 1000.0, 1e-9));
}

// --- The battery -----------------------------------------------------------------------------------

/// The battery's word (the doc, §9.3.1): the voltage in bits 11-0, the USB connection in bit 15,
/// the charger's status in bits 14-13. 0xCABC: USB in, charger status 2, count 0xABC.
#[test]
fn the_battery_word_holds_the_usb_and_charger_bits() {
    let mut config = DataConfig::new(board(68, 8), firmware(1, 2, 110));
    config.adc = Some(Adc {
        battery: true,
        gsr_range: None,
        vprog: false,
        rate_hz: 51.2,
    });
    let b = decode(&config, ADC, &words(&[0xCABC])).unwrap();
    let s = &b.samples[0];
    assert_eq!(s.value("Battery").unwrap().raw, Some(0xABC as f64));
    assert_eq!(s.value("USB_Connection_State").unwrap().calibrated, 1.0);
    assert_eq!(s.value("Charger_State").unwrap().calibrated, 2.0);
}

/// The battery behind each board's divider (measureBatteryVoltage, hal_asm_battery.c): 2.0 on the
/// GSR+ (SR62), 2.469 on the second-generation boards, none on the others; each count against
/// its board's full scale, 3.0 V on the GSR+ and 1.8 V on the others.
#[test]
fn the_battery_is_scaled_by_each_boards_divider() {
    let full_scale = |count: f64, volts: f64| count * (((volts / 4.0 * 1000.0) / 0.25) / 4095.0);
    let battery = |major: u8, minor: u8| {
        let mut config = DataConfig::new(board(major, minor), firmware(2, 1, 3));
        config.adc = Some(Adc {
            battery: true,
            gsr_range: None,
            vprog: false,
            rate_hz: 51.2,
        });
        calibrated(
            &decode(&config, ADC, &words(&[0x0FFF])).unwrap(),
            0,
            "Battery",
        )
    };
    assert!(same(battery(62, 0), full_scale(4095.0, 3.0) * 2.0));
    assert!(same(battery(68, 9), full_scale(4095.0, 1.8) * 2.469));
    assert!(same(battery(61, 5), full_scale(4095.0, 1.8) * 2.469));
    assert!(same(battery(68, 8), full_scale(4095.0, 1.8)));
    assert!(same(battery(61, 4), full_scale(4095.0, 1.8)));
    assert!(battery(62, 0) > battery(68, 8));
}

// --- The GSR ---------------------------------------------------------------------------------------

fn gsr_config(major: u8, minor: u8, range: u8) -> DataConfig {
    let mut config = DataConfig::new(board(major, minor), firmware(2, 1, 3));
    config.adc = Some(Adc {
        battery: false,
        gsr_range: Some(range),
        vprog: false,
        rate_hz: 51.2,
    });
    config
}

/// One GSR word: the range in bits 15-14 and the code; its resistance, conductance and range.
fn gsr(config: &DataConfig, range: u16, code: u16) -> (f64, f64, f64) {
    let b = decode(config, ADC, &words(&[range << 14 | code])).unwrap();
    (
        calibrated(&b, 0, "GSR_Skin_Resistance"),
        calibrated(&b, 0, "GSR_Skin_Conductance"),
        calibrated(&b, 0, "GSR_Range"),
    )
}

/// The second generation's front end (every board but the GSR+): the feedback resistors 21, 150,
/// 562 and 1740 kΩ, the amplifier's reference 1.8 V x 100/361 = 0.4986 V, 1.8 V full scale.
fn gen2_kohms(code: f64, range: usize) -> f64 {
    let volts = code * ((1.8 / 4.0 / 0.25) / 4095.0);
    [21.0, 150.0, 562.0, 1740.0][range] / ((volts / (1.8 * 100.0 / 361.0)) - 1.0)
}

fn gsr_plus_kohms(code: f64, range: usize) -> f64 {
    let volts = code * ((3.0 / 4.0 / 0.25) / 4095.0);
    [40.2, 287.0, 1000.0, 3300.0][range] / ((volts / 0.5) - 1.0)
}

/// An open circuit on range 3 (codes 1134-1138 at the amplifier's reference) reads as open, on a
/// second-generation Pulse+ and IMU, in auto-range and on fixed range 3: at least 4.7 MΩ, at most
/// its conductance (API_00015 test001-004).
#[test]
fn an_open_circuit_on_range_3_reads_open() {
    for (major, minor) in [(68, 9), (61, 5), (68, 5)] {
        for setting in [4, 3] {
            let config = gsr_config(major, minor, setting);
            for code in 1134..=1138 {
                let (kohms, us, _) = gsr(&config, 3, code);
                assert!(
                    kohms >= 4700.0,
                    "SR{}-{} {} {}",
                    major,
                    minor,
                    setting,
                    code
                );
                assert!(us > 0.0 && us <= 1000.0 / 4700.0);
            }
        }
    }
}

/// The open-circuit limit, 1138, is the first code above 0.5 V at the second generation's 1.8 V
/// full scale, above its 0.4986 V reference, so that it decodes to a resistance and the three
/// codes below it to the open circuit (API_00015 test005); its reference is the divider's
/// (test006), and a real 2.7 MΩ load decodes as the amplifier equation gives it (test007), at about
/// 0.36 µS and well above the 0.03 µS below which hosts call an electrode disconnected.
#[test]
fn the_second_generation_open_circuit_limit() {
    let volts = |code: f64| code * ((1.8 / 4.0 / 0.25) / 4095.0);
    assert!(volts(1138.0) > 0.5 && volts(1137.0) < 0.5);
    assert!(gen2_kohms(1138.0, 3) > 0.0 && gen2_kohms(1134.0, 3) < 0.0);
    assert!(close(1.8 * 100.0 / 361.0, 0.4986, 0.00005));
    let config = gsr_config(68, 9, 4);
    for code in 1135..1138 {
        let (kohms, _, range) = gsr(&config, 3, code);
        assert!(same(kohms, gen2_kohms(1138.0, 3)) && kohms > 4700.0 && range == 3.0);
    }
    let (kohms, us, _) = gsr(&config, 3, 1850);
    assert!(same(kohms, gen2_kohms(1850.0, 3)));
    assert!((kohms - 2700.0).abs() < 100.0 && close(us, 0.36, 0.02) && us > 0.03);
    // The GSR+ keeps the Shimmer3's: 683 the first code above 0.5 V at 3.0 V.
    let v3 = |code: f64| code * ((3.0 / 4.0 / 0.25) / 4095.0);
    assert!(v3(683.0) > 0.5 && v3(682.0) < 0.5);
}

/// A code below the front end's limit decodes as range 3 at the limit on every range in
/// auto-range, the range channel still giving the range it was measured on (API_00019 test004-
/// 006): the codes a second-generation unit gave as the electrodes came off (0 and 1131 on range
/// 0, 1131 and 1137 on range 1, 1132 on range 2); on the GSR+, 0 and 682. The conductance is below
/// the 0.03 µS hosts call disconnected.
#[test]
fn a_code_below_the_limit_reads_open_on_every_range_in_auto_range() {
    for (major, minor, codes, open) in [
        (
            68,
            9,
            vec![(0, 0), (0, 1131), (1, 1131), (1, 1137), (2, 1132)],
            gen2_kohms(1138.0, 3),
        ),
        (
            61,
            5,
            vec![(0, 0), (0, 1131), (1, 1131), (1, 1137), (2, 1132)],
            gen2_kohms(1138.0, 3),
        ),
        (
            62,
            0,
            vec![(0, 0), (0, 682), (1, 0), (1, 682), (2, 682)],
            gsr_plus_kohms(683.0, 3),
        ),
    ] {
        let config = gsr_config(major, minor, 4);
        for (range, code) in codes {
            let (kohms, us, reported) = gsr(&config, range, code);
            assert!(
                same(kohms, open),
                "SR{} range {} code {}",
                major,
                range,
                code
            );
            assert!(us > 0.0 && us < 0.03);
            assert_eq!(reported, range as f64);
        }
    }
}

/// On a fixed range, an open circuit reads the top of the range's window (8-63, 63-220, 220-680
/// and 680-4700 kΩ), on both front ends (API_00019 test007).
#[test]
fn an_open_circuit_on_a_fixed_range_reads_the_top_of_its_window() {
    for range in 0..4u8 {
        let top = [63.0, 220.0, 680.0, 4700.0][range as usize];
        for (major, minor) in [(68, 9), (62, 0)] {
            let (kohms, _, _) = gsr(&gsr_config(major, minor, range), 0, 0);
            assert_eq!(kohms, top, "SR{} range {}", major, range);
        }
    }
}

/// From the limit up, each code decodes by the amplifier equation on its own range, held to the
/// range's window on a fixed range and to 8 kΩ at least in auto-range (`nudgeGsrResistance`).
#[test]
fn every_code_from_the_limit_up_decodes_by_the_amplifier_equation() {
    for (major, minor, limit) in [(68, 9, 1138u16), (61, 5, 1138), (62, 0, 683)] {
        let equation = |code: u16, range: usize| {
            if major == 62 {
                gsr_plus_kohms(code as f64, range)
            } else {
                gen2_kohms(code as f64, range)
            }
        };
        let auto = gsr_config(major, minor, 4);
        for range in 0..4u16 {
            let fixed = gsr_config(major, minor, range as u8);
            let (low, high) =
                [(8.0, 63.0), (63.0, 220.0), (220.0, 680.0), (680.0, 4700.0)][range as usize];
            for code in (limit..=4095).step_by(7) {
                let r = equation(code, range as usize);
                assert!(r > 0.0);
                assert!(same(gsr(&auto, range, code).0, r.max(8.0)));
                assert!(same(gsr(&fixed, 0, code).0, r.min(high).max(low)));
            }
        }
    }
}

/// The second generation's front end on a resistor sweep (33 kΩ on range 0, 100 kΩ on 1, 470 kΩ on
/// 2, 2.7 MΩ on 3): each code the load gives decodes back to it within 1% (the ADC's
/// quantisation), on an SR61-5 and an SR68-9 alike; the GSR+ decodes its own codes on its own
/// resistors.
#[test]
fn a_resistor_sweep_decodes_back_to_its_loads() {
    let code = |load: f64, feedback: f64, reference: f64, full_scale: f64| {
        ((reference * (1.0 + feedback / load) * 4095.0) / full_scale).round() as u16
    };
    for (major, minor) in [(61, 5), (68, 9)] {
        let config = gsr_config(major, minor, 4);
        for (load, range, us) in [
            (33.0, 0, 30.3),
            (100.0, 1, 10.0),
            (470.0, 2, 2.13),
            (2700.0, 3, 0.37),
        ] {
            let c = code(load, [21.0, 150.0, 562.0, 1740.0][range], 0.4986, 1.8);
            let (kohms, conductance, reported) = gsr(&config, range as u16, c);
            assert_eq!(reported, range as f64);
            assert!(
                ((kohms - load) / load).abs() < 0.01,
                "{} vs {}",
                kohms,
                load
            );
            assert!(close(conductance, us, 0.05));
        }
    }
    let config = gsr_config(62, 0, 4);
    let c = code(100.0, 287.0, 0.5, 3.0);
    assert!(((gsr(&config, 1, c).0 - 100.0) / 100.0).abs() < 0.01);
}

/// The GSR alone: one sample per two bytes. Two words, two samples.
#[test]
fn the_gsr_alone_takes_two_bytes_a_sample() {
    let b = decode(&gsr_config(62, 0, 4), ADC, &[0x00, 0x08, 0x00, 0x08]).unwrap();
    assert_eq!(b.samples.len(), 2);
    assert!(b.samples[0].value("Battery").is_none());
}

// --- The PPG ---------------------------------------------------------------------------------------

fn ppg_config(red: bool, ir: bool, green: bool, blue: bool, rate_hz: f64) -> DataConfig {
    let mut config = DataConfig::new(board(63, 1), firmware(1, 2, 110));
    config.ppg = Some(Ppg {
        red,
        ir,
        green,
        blue,
        adc_range: 1,
        rate_hz,
        hub: false,
        fw_control: false,
        both_pds: false,
    });
    config
}

/// The PPG: three bytes a sample for each channel on, most significant first, 19 bits, each to
/// nA by its ADC range (`calibratePpg`), never negative.
#[test]
fn the_ppg_takes_three_bytes_a_channel() {
    let b = decode(
        &ppg_config(true, true, false, false, 100.0),
        PPG,
        &[0xFF, 0xFF, 0xFF, 0x01, 0x02, 0x03, 0, 0, 0, 0, 0, 0],
    )
    .unwrap();
    assert_eq!(b.samples.len(), 2);
    assert_eq!(
        b.samples[0].value("PPG_Red").unwrap().raw,
        Some(0x7FFFF as f64)
    );
    assert_eq!(
        b.samples[0].value("PPG_IR").unwrap().raw,
        Some(0x10203 as f64)
    );
    for s in &b.samples {
        for v in &s.values {
            assert!(v.calibrated >= 0.0);
        }
    }
    assert!(same(
        calibrated(&b, 0, "PPG_IR"),
        ((0x10203 as f64 / 64.0) * 15.625) / 1000.0
    ));
    // With no channel on, the configuration has the PPG off, and its block is refused, as the
    // firmware sends none.
    let mut off = ppg_config(true, false, false, false, 100.0);
    off.ppg = None;
    assert!(decode(&off, PPG, &[0; 3]).unwrap_err().contains("off"));
}

/// The PPG's rate (PPG_SR, byte 60 bits 4-2) over its averaging (SMP_AVE, byte 59 bits 7-5), as
/// the MAX86916 decimates (its datasheet, FIFO Configuration); the rate itself with no averaging.
#[test]
fn the_ppg_rate_is_its_sample_rate_over_its_averaging() {
    let rate = |average: u8, code: u8| {
        let mut op = vec![0u8; 72];
        op[0] = 0x5A;
        op[1] = 0x18;
        op[2] = 0x30;
        op[59] = average << 5;
        op[60] = code << 2;
        let config = OperationalConfig::new(board(63, 1), firmware(1, 2, 110), &op).unwrap();
        DataConfig::of(&config).sampling_rate(PPG).unwrap()
    };
    assert_eq!(rate(0, 2), 200.0);
    assert_eq!(rate(2, 2), 50.0);
    assert_eq!(rate(3, 7), 400.0);
    assert_eq!(rate(7, 1), 100.0 / 32.0);
}

/// On a second-generation Pulse+, the PPG block is the MAX86176's through the algorithm hub: before
/// firmware v2.02.000, green, IR and red whichever are on, 24 bits each least significant first,
/// nine bytes a sample with no count first; on a first-generation board, the MAX86916's channels by
/// name.
#[test]
fn the_second_generation_ppg_is_the_hubs_three_channels() {
    let mut config = DataConfig::new(board(68, 9), firmware(2, 1, 3));
    config.ppg = Some(Ppg {
        red: true,
        ir: false,
        green: false,
        blue: false,
        adc_range: 0,
        rate_hz: 100.0,
        hub: true,
        fw_control: false,
        both_pds: false,
    });
    let data = [
        1, 0, 0, 2, 0, 0, 3, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0, 0x80, 0, 1, 0,
    ];
    let b = decode(&config, PPG, &data).unwrap();
    assert_eq!(b.samples.len(), 2);
    let names: Vec<&str> = b.samples[0].values.iter().map(|v| v.channel).collect();
    assert_eq!(names, ["PPG_Green", "PPG_IR", "PPG_Red"]);
    assert_eq!(calibrated(&b, 0, "PPG_Red"), 3.0);
    assert_eq!(calibrated(&b, 1, "PPG_Green"), 0xFFFFFF as f64);
    assert_eq!(calibrated(&b, 1, "PPG_IR"), 0x800000 as f64);
    let first = decode(&ppg_config(true, false, true, false, 100.0), PPG, &[0; 6]).unwrap();
    let names: Vec<&str> = first.samples[0].values.iter().map(|v| v.channel).collect();
    assert_eq!(names, ["PPG_Red", "PPG_Green"]);
}

/// A second-generation Pulse+'s configuration on `version`, with the PPG's enables (GEN_CFG_1,
/// byte 2: green 0x40, red 0x20, IR 0x10, blue 0x04), PPG_SR (byte 60, bits 4-2) and SMP_AVE
/// (byte 59, bits 7-5).
fn hub_config(version: FirmwareVersion, enables: u8, sample_rate: u8, average: u8) -> DataConfig {
    op_config(
        board(68, 9),
        version,
        &[(2, enables), (59, average << 5), (60, sample_rate << 2)],
    )
}

fn channels(b: &DataBlock) -> Vec<&'static str> {
    b.samples[0].values.iter().map(|v| v.channel).collect()
}

fn raw(b: &DataBlock, sample: usize, channel: &str) -> f64 {
    b.samples[sample].value(channel).unwrap().raw.unwrap()
}

/// From firmware v2.02.000 the hub's PPG block is its sample count, then that many samples of the
/// green, IR and red channels that are on, in that order, 24 bits each least significant first,
/// signed (the firmware's storage format doc, §4.4, and how the firmware drains the hub into a
/// block). Before it, samples of three
/// channels with no count, whichever are on: the same bytes read by the firmware that wrote them.
#[test]
fn the_hub_ppg_block_from_v2_02_000_counts_its_samples_of_the_channels_on() {
    let v2_2 = firmware(2, 2, 0);
    // Green and red, two samples: 13 bytes.
    let data = [
        2, 0x01, 0x02, 0x03, 0xFF, 0xFF, 0x07, 0x00, 0x00, 0xF8, 0x14, 0x15, 0x06,
    ];
    let b = decode(&hub_config(v2_2, 0x40 | 0x20, 0, 0), PPG, &data).unwrap();
    assert_eq!(b.samples.len(), 2);
    assert_eq!(channels(&b), ["PPG_Green", "PPG_Red"]);
    assert_eq!(raw(&b, 0, "PPG_Green"), 0x030201 as f64);
    assert_eq!(raw(&b, 0, "PPG_Red"), 524287.0);
    assert_eq!(raw(&b, 1, "PPG_Green"), -524288.0);
    assert_eq!(calibrated(&b, 1, "PPG_Red"), 0x061514 as f64);
    assert_eq!(b.samples[1].value("PPG_Red").unwrap().units, "no_units");
    // IR alone, three samples: 10 bytes.
    let data = [3, 1, 0, 0, 2, 0, 0, 3, 0, 0];
    let b = decode(&hub_config(v2_2, 0x10, 0, 0), PPG, &data).unwrap();
    assert_eq!(channels(&b), ["PPG_IR"]);
    let ir: Vec<f64> = (0..3).map(|k| raw(&b, k, "PPG_IR")).collect();
    assert_eq!(ir, [1.0, 2.0, 3.0]);
    // All three, one sample: 10 bytes, which firmware before v2.02.000 never writes (its samples
    // are 9 bytes, with no count).
    let data = [1, 1, 0, 0, 2, 0, 0, 3, 0, 0];
    let b = decode(&hub_config(v2_2, 0x70, 0, 0), PPG, &data).unwrap();
    assert_eq!(b.samples.len(), 1);
    assert_eq!(channels(&b), ["PPG_Green", "PPG_IR", "PPG_Red"]);
    assert_eq!(
        (
            raw(&b, 0, "PPG_Green"),
            raw(&b, 0, "PPG_IR"),
            raw(&b, 0, "PPG_Red")
        ),
        (1.0, 2.0, 3.0)
    );
    let v2_1 = firmware(2, 1, 5);
    assert!(decode(&hub_config(v2_1, 0x70, 0, 0), PPG, &data)
        .unwrap_err()
        .contains("samples of 9 bytes"));
    // Firmware v2.01.005, two samples of all three with no count: 18 bytes, and the same with only
    // green on, which before v2.02.000 records all three.
    let data = [1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0, 5, 0, 0, 6, 0, 0];
    for enables in [0x70, 0x40] {
        let b = decode(&hub_config(v2_1, enables, 0, 0), PPG, &data).unwrap();
        assert_eq!(b.samples.len(), 2);
        assert_eq!(channels(&b), ["PPG_Green", "PPG_IR", "PPG_Red"]);
        assert_eq!(raw(&b, 1, "PPG_Red"), 6.0);
    }
}

/// From firmware v2.02.000 each hub PPG value is a signed 24-bit integer, least significant first:
/// the MAX86176's 20-bit two's-complement reading, its FIFO tag stripped and its sign extended from
/// bit 23, -524288 to 524287, an exposure overflow reading full scale, 0x07FFFF. Before
/// it, the FIFO word as it is, unsigned and unmasked, its overflow 0xB7FFFF, and the values as the
/// firmware wrote them.
#[test]
fn hub_ppg_values_from_v2_02_000_are_signed() {
    let values = [
        ([0xFF, 0xFF, 0xFF], -1.0, 0xFFFFFF),
        ([0xFF, 0xFF, 0x07], 524287.0, 0x07FFFF),
        ([0x00, 0x00, 0xF8], -524288.0, 0xF80000),
        // Bit 23 is the sign: a word the firmware never writes, bit 19 alone, is positive.
        ([0x00, 0x00, 0x08], 524288.0, 0x080000),
        ([0xFF, 0xFF, 0xB7], -4718593.0, 0xB7FFFF),
        ([0x34, 0x12, 0x00], 4660.0, 0x001234),
    ];
    for (bytes, signed, unsigned) in values {
        let mut data = vec![1u8];
        data.extend(bytes);
        let b = decode(&hub_config(firmware(2, 2, 0), 0x10, 0, 0), PPG, &data).unwrap();
        let v = b.samples[0].value("PPG_IR").unwrap();
        assert_eq!(
            (v.raw, v.calibrated),
            (Some(signed), signed),
            "{:02x?}",
            bytes
        );
        let mut data = bytes.to_vec();
        data.extend([0u8; 6]);
        let b = decode(&hub_config(firmware(2, 1, 5), 0x70, 0, 0), PPG, &data).unwrap();
        let v = b.samples[0].value("PPG_Green").unwrap();
        let unsigned = unsigned as f64;
        assert_eq!(
            (v.raw, v.calibrated),
            (Some(unsigned), unsigned),
            "{:02x?}",
            bytes
        );
    }
}

/// On a Pulse+ before firmware v2.02.000 the hub PPG's "IR" is green on photodiode 3 and its "red"
/// IR on photodiode 2, its FIFO tag in bits 23-20, and red was not recorded: a host warns of it
/// (`hub_ppg_columns_warning`). Not from v2.02.000, nor for a first-generation PPG, nor
/// with the PPG off.
#[test]
fn a_pulse_plus_hub_ppg_before_v2_02_000_is_warned_of() {
    for version in [firmware(2, 0, 4), firmware(2, 1, 3), firmware(2, 1, 99)] {
        for board in [board(68, 9), board(68, 10)] {
            let config = op_config(board, version, &[(2, 0x70)]);
            assert_eq!(
                hub_ppg_columns_warning(&config),
                Some(HUB_PPG_COLUMNS_WARNING)
            );
        }
    }
    assert_eq!(
        hub_ppg_columns_warning(&hub_config(firmware(2, 2, 0), 0x70, 0, 0)),
        None
    );
    assert_eq!(
        hub_ppg_columns_warning(&op_config(board(68, 9), firmware(2, 1, 3), &[])),
        None
    );
    assert_eq!(
        hub_ppg_columns_warning(&ppg_config(true, true, true, true, 100.0)),
        None
    );
    for words in ["photodiode 3", "photodiode 2", "Red was not recorded"] {
        assert!(HUB_PPG_COLUMNS_WARNING.contains(words));
    }
}

/// From firmware v2.02.000 each set of the green, IR and red enables is the block's channels, in
/// that order, 3 bytes each; blue is ignored (the Pulse+ has no blue LED), and a configuration with
/// none of the three has no hub PPG, as the firmware picks the hub PPG's channels.
#[test]
fn each_set_of_hub_ppg_enables_is_the_blocks_channels() {
    let v2_2 = firmware(2, 2, 0);
    for enables in 1..8u8 {
        let (green, ir, red) = (enables & 1 != 0, enables & 2 != 0, enables & 4 != 0);
        let bits = (green as u8) << 6 | (ir as u8) << 4 | (red as u8) << 5;
        let expected: Vec<&str> = [(green, "PPG_Green"), (ir, "PPG_IR"), (red, "PPG_Red")]
            .iter()
            .filter(|c| c.0)
            .map(|c| c.1)
            .collect();
        for blue in [0, 0x04] {
            let config = hub_config(v2_2, bits | blue, 0, 0);
            let n = expected.len();
            let mut data = vec![2u8];
            data.extend((0..2 * n).flat_map(|i| [i as u8, 0, 0x10]));
            let b = decode(&config, PPG, &data).unwrap();
            assert_eq!(b.samples.len(), 2, "{:#04x}", bits);
            assert_eq!(channels(&b), expected, "{:#04x}", bits);
            for (i, channel) in expected.iter().enumerate() {
                assert_eq!(raw(&b, 1, channel), (0x100000 + n + i) as f64);
            }
        }
    }
    // Blue alone: no hub PPG, and a block of it refused.
    let blue = hub_config(v2_2, 0x04, 0, 0);
    assert_eq!(blue.sampling_rate(PPG), None);
    assert!(decode(&blue, PPG, &[0]).unwrap_err().contains("off"));
    // A configuration made by hand with blue and green on holds green alone.
    let mut config = DataConfig::new(board(68, 9), v2_2);
    config.ppg = Some(Ppg {
        red: false,
        ir: false,
        green: true,
        blue: true,
        adc_range: 0,
        rate_hz: 25.0,
        hub: true,
        fw_control: false,
        both_pds: false,
    });
    let b = decode(&config, PPG, &[1, 7, 0, 0]).unwrap();
    assert_eq!(channels(&b), ["PPG_Green"]);
}

/// A counted hub PPG block whose bytes are not its count's is refused, as is one with no count, or
/// on a configuration with none of green, IR and red on; a count of none is a block of no samples.
#[test]
fn a_hub_ppg_block_that_is_not_its_count_is_refused() {
    let config = hub_config(firmware(2, 2, 0), 0x40 | 0x20, 0, 0);
    let refused: [&[u8]; 3] = [&[2, 1, 2, 3, 4, 5, 6], &[1, 1, 2, 3, 4, 5, 6, 7], &[]];
    for data in refused {
        assert!(decode(&config, PPG, data).is_err(), "{:?}", data);
    }
    assert!(decode(&config, PPG, &[2, 1, 2, 3, 4, 5, 6])
        .unwrap_err()
        .contains("2 samples of 6 bytes is 13 bytes"));
    assert!(decode(&config, PPG, &[])
        .unwrap_err()
        .contains("sample count"));
    assert_eq!(decode(&config, PPG, &[0]).unwrap().samples.len(), 0);
    let mut blue = DataConfig::new(board(68, 9), firmware(2, 2, 0));
    blue.ppg = Some(Ppg {
        red: false,
        ir: false,
        green: false,
        blue: true,
        adc_range: 0,
        rate_hz: 25.0,
        hub: true,
        fw_control: false,
        both_pds: false,
    });
    assert!(decode(&blue, PPG, &[0])
        .unwrap_err()
        .contains("none of green, IR and red"));
}

/// The hub's PPG runs at 25 Hz, or from firmware v2.02.000 at 200 Hz where PPG_SR is 2 (200 Hz) or
/// above; firmware before it ignores PPG_SR there, and the MAX86176 averages nothing, so SMP_AVE
/// plays no part (the doc, §4.4, and the rate the firmware sets the hub's PPG to). Not the
/// MAX86916's rate over its averaging. Its gap window is ±10% of it.
#[test]
fn the_hub_ppg_runs_at_25_hz_or_from_v2_02_000_at_200_hz() {
    for version in [firmware(2, 0, 4), firmware(2, 1, 3), firmware(2, 1, 99)] {
        for code in 0..8 {
            for average in [0, 3, 7] {
                let config = hub_config(version, 0x70, code, average);
                assert_eq!(
                    config.sampling_rate(PPG),
                    Some(25.0),
                    "{} {}",
                    version,
                    code
                );
            }
        }
    }
    for version in [firmware(2, 2, 0), firmware(2, 3, 1), firmware(3, 0, 0)] {
        for code in 0..8 {
            for average in [0, 3, 7] {
                let config = hub_config(version, 0x10, code, average);
                let rate = if code >= 2 { 200.0 } else { 25.0 };
                assert_eq!(
                    config.sampling_rate(PPG),
                    Some(rate),
                    "{} {}",
                    version,
                    code
                );
                assert_eq!(config.gap_window(PPG), Some((rate * 0.9, rate * 1.1)));
            }
        }
    }
    // A 200 Hz block of 24 samples, 5 ms apart, the last at the block's end.
    let config = hub_config(firmware(2, 2, 0), 0x10, 2, 0);
    let mut data = vec![24u8];
    data.extend([0u8; 72]);
    let b = decode(&config, PPG, &data).unwrap();
    assert_eq!((b.samples.len(), b.sampling_rate), (24, 200.0));
    for (k, s) in b.samples.iter().enumerate() {
        assert!(close(s.time_ms, 1000.0 - 5.0 * (23 - k) as f64, 1e-9));
    }
}

/// A streamed hub PPG block is the block and its CRC, with no LED currents, as the firmware streams
/// a block: from firmware v2.02.000, counted.
#[test]
fn a_streamed_hub_ppg_block_has_no_led_currents() {
    let mut op = vec![0u8; 92];
    op[0] = 0x5A;
    op[1] = 0x18;
    op[2] = 0x40 | 0x20;
    op[9] = 9;
    let config = OperationalConfig::new(board(68, 9), firmware(2, 2, 0), &op).unwrap();
    let payload = stream_payload(PPG, 32768, &[1, 1, 0, 0, 2, 0, 0]);
    let b = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    assert_eq!(b.samples.len(), 1);
    assert_eq!(channels(&b), ["PPG_Green", "PPG_Red"]);
    assert_eq!(raw(&b, 0, "PPG_Red"), 2.0);
    assert_eq!(b.end_time_ms, 1000.0);
}

// --- The slow sensors ------------------------------------------------------------------------------

/// A second-generation Pulse+ with the ambient light at gain 2.5x (index 2), the 100 ms default
/// exposure, the rate index a payload header holds, and the dark channel as given (API_00011).
fn light_config(rate_index: u8, gain_index: u8, dark_channel: bool) -> DataConfig {
    let mut config = DataConfig::new(board(68, 9), firmware(2, 0, 9));
    config.light = Some(Light {
        gain_index,
        exposure_index: 0,
        dark_channel,
        rate_index,
    });
    config.skin_temperature = Some(SkinTemperature {
        refresh_code: 6,
        extended: false,
    });
    config
}

/// Each rate index decodes to its rate (slowSensorRateMs, hal_slowSensorSampler.c: 2000, 1000,
/// 500, 200, 100 and 50 ms): 0.5, 1, 2, 5 and 10 Hz, and 20 Hz held to the 100 ms exposure's 10
/// Hz; 0 is not stored and 7-15 reserved, neither a rate, each taking the exposure's bound, 10 Hz
/// (API_00011 test001-005).
#[test]
fn each_light_rate_index_is_its_rate() {
    for (index, hz) in [(1, 0.5), (2, 1.0), (3, 2.0), (4, 5.0), (5, 10.0), (6, 10.0)] {
        let config = light_config(index, 2, false);
        assert_eq!(config.sampling_rate(LIGHT), Some(hz), "{}", index);
    }
    for index in [0, 7, 9, 15] {
        assert_eq!(
            light_config(index, 2, false).sampling_rate(LIGHT),
            Some(10.0)
        );
    }
    // Gain 5.0x (index 3), rate index 2 and the dark channel share header byte 30; each decodes
    // on its own.
    let light = Light {
        gain_index: 0x93 & 0x07,
        exposure_index: 0,
        dark_channel: 0x93 & 0x80 != 0,
        rate_index: (0x93 >> 3) & 0x0F,
    };
    assert_eq!(
        (light.gain_index, light.rate_index, light.dark_channel),
        (3, 2, true)
    );
    assert_eq!(light_rate_hz(&light), 1.0);
}

/// The light's gap window from its rate: [rate/1.5, rate x 1.1]; with the rate not known, over
/// the whole table, [0.5/1.5, 20 x 1.1] (API_00011 test008, test014).
#[test]
fn the_light_gap_window_is_its_rate_over_1_5_to_1_1_times() {
    assert_eq!(
        light_config(2, 2, false).gap_window(LIGHT),
        Some((1.0 / 1.5, 1.0 * 1.1))
    );
    assert_eq!(
        light_config(0, 2, false).gap_window(LIGHT),
        Some((0.5 / 1.5, 20.0 * 1.1))
    );
    // The skin temperature's, from 32 Hz refresh, 16 Hz medical output: widened 15% each way.
    let w = light_config(2, 2, false).gap_window(SKIN_TEMP).unwrap();
    assert!(same(w.0, (16.0 / 1.15) / 1.5) && same(w.1, (16.0 * 1.15) * 1.1));
}

/// Light blocks of 10 samples, each `spacing` seconds after the one before, judged by the gap
/// window from the first boundary on (`is_continuous`, `isSamplingRateOutsideOfLimits`).
fn walk(config: &DataConfig, id: u8, samples: usize, first: f64, spacings: &[f64]) -> Vec<bool> {
    let window = config.gap_window(id).unwrap();
    let mut end = first;
    spacings
        .iter()
        .map(|s| {
            let previous = end;
            end += s;
            let tick = |t: f64| ((t * 32768.0).round() / 32768.0) * 1000.0;
            is_continuous(window, tick(previous), tick(end), samples)
        })
        .collect()
}

/// At 1 Hz a block of 10 comes every 10 s and follows on; a block dropped, 20 s after the one
/// before, is a gap at the first boundary; one that took a period more for a failed read (11 s)
/// follows on, as does the VD6283's cadence at 10 Hz alternating 1.0 and 1.1 s, and 20 s blocks at
/// 0.5 Hz; an overlapping block (0.1 s) is a gap; a boundary across a minute is a non-event
/// (API_00011 test006-013).
#[test]
fn the_light_blocks_follow_on_by_the_window() {
    let one_hz = light_config(2, 2, false);
    assert_eq!(walk(&one_hz, LIGHT, 10, 10.0, &[20.0]), [false]);
    assert!(walk(&one_hz, LIGHT, 10, 100.0, &[10.0; 40])
        .iter()
        .all(|&c| c));
    let mut failed_read = [10.0; 20];
    failed_read[10] = 11.0;
    assert!(walk(&one_hz, LIGHT, 10, 100.0, &failed_read)
        .iter()
        .all(|&c| c));
    let bimodal: Vec<f64> = (0..20)
        .map(|i| if i % 2 == 0 { 1.0 } else { 1.1 })
        .collect();
    assert!(walk(&light_config(5, 2, false), LIGHT, 10, 100.0, &bimodal)
        .iter()
        .all(|&c| c));
    assert!(
        walk(&light_config(1, 2, false), LIGHT, 10, 100.0, &[20.0; 10])
            .iter()
            .all(|&c| c)
    );
    assert_eq!(walk(&one_hz, LIGHT, 10, 100.0, &[0.1]), [false]);
    assert_eq!(walk(&one_hz, LIGHT, 10, 55.0, &[10.0]), [true]);
    // The window from the rate alone: a dropped block halves the rate, 0.5 Hz, outside; 1 Hz in.
    let window = one_hz.gap_window(LIGHT).unwrap();
    assert!(!is_continuous(window, 0.0, 20_000.0, 10));
    assert!(is_continuous(window, 0.0, 10_000.0, 10));
}

/// With the rate not known, the wide window keeps 1 Hz blocks together, and cannot see 20 s of
/// loss at 1 Hz (10 samples over 30 s), though 60 s is still a gap; the exposure's 10 Hz bound
/// ±10%, the window once used, made every healthy 1 Hz boundary a gap (API_00011 test014, test015,
/// test021).
#[test]
fn the_light_window_without_its_rate() {
    let unknown = light_config(0, 2, false);
    assert!(walk(&unknown, LIGHT, 10, 100.0, &[10.0; 10])
        .iter()
        .all(|&c| c));
    let window = unknown.gap_window(LIGHT).unwrap();
    assert!(is_continuous(window, 0.0, 30_000.0, 10));
    assert!(!is_continuous(window, 0.0, 60_000.0, 10));
    let exposure_bound = light_config(0, 2, false).sampling_rate(LIGHT).unwrap();
    assert_eq!(exposure_bound, 10.0);
    let old = (exposure_bound * 0.9, exposure_bound * 1.1);
    assert!(!is_continuous(old, 0.0, 10_000.0, 10));
    assert!(is_continuous(
        light_config(2, 2, false).gap_window(LIGHT).unwrap(),
        0.0,
        10_000.0,
        10
    ));
}

/// The skin temperature: at 16 Hz output (32 Hz refresh, medical) a 16-sample block spans about 1
/// s; the chip's slip and catch-up (1.125 then 0.875 s) follows on, a dropped block (8 Hz) does
/// not; the 1.63x start-up boundary follows on and a dropped block on a 12.5% catch-up (1.75x) does
/// not, by little. At the slowest, 0.25 Hz (0.5 Hz refresh), blocks 64 s apart follow on, where the
/// minute-wrapped ticks' 4 Hz would not (API_00011 test016-018).
#[test]
fn the_skin_temperature_blocks_follow_on_by_the_window() {
    let config = light_config(2, 2, false);
    assert_eq!(config.sampling_rate(SKIN_TEMP), Some(16.0));
    assert!(
        walk(&config, SKIN_TEMP, 16, 10.0, &[1.125, 0.875, 1.0, 1.0])
            .iter()
            .all(|&c| c)
    );
    let window = config.gap_window(SKIN_TEMP).unwrap();
    let inside = |hz: f64| !(hz < window.0 || hz > window.1);
    assert!(!inside(8.0));
    assert!(inside(16.0 / 1.633));
    assert!(!inside(16.0 / (2.0 * 0.875)));
    assert!((window.0 - 16.0 / (2.0 * 0.875)) / window.0 < 0.10);
    let mut slowest = light_config(2, 2, false);
    slowest.skin_temperature = Some(SkinTemperature {
        refresh_code: 0,
        extended: false,
    });
    assert_eq!(slowest.sampling_rate(SKIN_TEMP), Some(0.25));
    assert!(slowest.gap_window(SKIN_TEMP).unwrap().1 < 1.0);
    assert!(walk(&slowest, SKIN_TEMP, 16, 10.0, &[64.0; 3])
        .iter()
        .all(|&c| c));
    let w = slowest.gap_window(SKIN_TEMP).unwrap();
    assert!(4.0 > w.1);
}

/// The window is a function of the configuration alone: the same every time, and none for a
/// sensor that is off, so nothing is held for a sensor a recording does not have; a fast sensor's
/// stays its rate ±10% (API_00011 test019, test020, test027).
#[test]
fn the_gap_window_is_the_configurations_alone() {
    let config = light_config(2, 2, false);
    let first = config.gap_window(LIGHT);
    for _ in 0..50 {
        assert_eq!(config.gap_window(LIGHT), first);
    }
    let mut no_skin = config.clone();
    no_skin.skin_temperature = None;
    assert_eq!(no_skin.gap_window(SKIN_TEMP), None);
    assert!(no_skin.gap_window(LIGHT).is_some());
    let mut fast = config.clone();
    fast.lsm6dsv = Some(Lsm6dsv {
        accel: Some((0, 960.0)),
        gyro: None,
        mag_rate_hz: None,
        accel_op_mode: Some(0),
        gyro_op_mode: None,
    });
    assert_eq!(fast.gap_window(LSM6DSV), Some((960.0 * 0.9, 960.0 * 1.1)));
}

/// The ambient light: six channels of 24 bits LSB first, 18 bytes a sample, normalised for the
/// gain and exposure, with the illuminance and colour temperature after them; slot 1 the visible
/// light, or with the dark channel on the dark reading, named for it.
#[test]
fn the_ambient_light_takes_eighteen_bytes_a_sample() {
    let mut data = Vec::new();
    for count in [1000u32, 2000, 3000, 4000, 5000, 6000] {
        data.extend_from_slice(&count.to_le_bytes()[..3]);
    }
    let b = decode(&light_config(2, 0, false), LIGHT, &data).unwrap();
    let s = &b.samples[0];
    let names: Vec<&str> = s.values.iter().map(|v| v.channel).collect();
    assert_eq!(
        names,
        [
            "Light_Red",
            "Light_Visible",
            "Light_Blue",
            "Light_Green",
            "Light_IR",
            "Light_Clear",
            "Light_Lux",
            "Light_CCT"
        ]
    );
    assert_eq!(s.value("Light_Clear").unwrap().raw, Some(6000.0));
    // Gain 1x, exposure 100 ms: the count scaled by 100800/100000.
    assert!(same(
        calibrated(&b, 0, "Light_Red"),
        (1.008 * (1000.0 / 256.0)) / 1.0
    ));
    assert!(s.value("Light_Lux").unwrap().calibrated > 0.0);
    let dark = decode(&light_config(2, 0, true), LIGHT, &data).unwrap();
    assert!(dark.samples[0].value("Light_Visible").is_none());
    assert_eq!(
        dark.samples[0].value("Light_Dark").unwrap().raw,
        Some(2000.0)
    );
}

/// The skin temperature: the object's then the ambient's, 16 bits signed, in hundredths of a
/// degree.
#[test]
fn the_skin_temperature_takes_four_bytes_a_sample() {
    let b = decode(
        &light_config(2, 0, false),
        SKIN_TEMP,
        &words(&[3650, 0xF060]),
    )
    .unwrap();
    assert_eq!(calibrated(&b, 0, "SkinTemp_Object"), 36.5);
    assert_eq!(calibrated(&b, 0, "SkinTemp_Ambient"), -40.0);
    assert_eq!(
        b.samples[0].value("SkinTemp_Object").unwrap().units,
        "Degrees Celsius"
    );
}

/// An LSM6DSV block is its entry count and its entries exactly (recordBuffers.c,
/// processCurrentPayloadRecBuffer: 2 + entries x 7 bytes): one with a byte past its entries, or
/// with entries past its bytes, is refused.
#[test]
fn an_lsm6dsv_block_is_its_entries_exactly() {
    let config = lsm6dsv_config(true, false, false);
    let mut data = fifo(&[entry(0x02, 1, 2, 3)]);
    assert_eq!(decode(&config, LSM6DSV, &data).unwrap().samples.len(), 1);
    data.push(0);
    assert!(decode(&config, LSM6DSV, &data)
        .unwrap_err()
        .contains("entries"));
    data.truncate(8);
    assert!(decode(&config, LSM6DSV, &data)
        .unwrap_err()
        .contains("entries"));
}

/// A boundary whose rate cannot be worked out is a gap, as the driver reports it ("Unable to
/// calculate sampling rate"): a block of no samples, or an end time that is not a number.
#[test]
fn a_boundary_with_no_rate_is_a_gap() {
    let window = (0.9, 1.1);
    assert!(is_continuous(window, 0.0, 10_000.0, 10));
    assert!(!is_continuous(window, 0.0, 10_000.0, 0));
    assert!(!is_continuous(window, f64::NAN, 10_000.0, 10));
    assert!(!is_continuous(window, 0.0, f64::NAN, 10));
    assert!(!is_continuous(window, 10_000.0, 10_000.0, 10));
}

// --- Other hosts' streamed payloads ----------------------------------------------------------------

/// A case of tests/data/java_verisense_data.txt: its operational configuration on its board and
/// firmware, and its first payload.
fn reference_case(name: &str) -> (OperationalConfig, Vec<u8>) {
    let text = common::repo_text("tests/data/java_verisense_data.txt");
    let field = |kind: &str| -> Vec<String> {
        text.lines()
            .map(|l| l.split('\t').map(str::to_string).collect::<Vec<_>>())
            .find(|f| f[0] == kind && f[1] == name)
            .unwrap()
    };
    let unhex = |s: &str| -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    };
    let case = field("CASE");
    let n = |i: usize| case[i].parse::<u16>().unwrap();
    let config = OperationalConfig::new(
        board(n(2) as u8, n(3) as u8),
        firmware(n(4) as u8, n(5) as u8, n(6)),
        &unhex(&case[8]),
    )
    .unwrap();
    (config, unhex(&field("BLOCK")[3]))
}

/// Other hosts' tests' streamed payloads, each on the board and firmware it was written for, the
/// Java driver's decoding of which tests/data/java_verisense_data.txt holds: an SR61's LIS2DW12 at
/// ±8 g within their tolerance of what they expect; the GSR+'s auto-range GSR as they expect, its
/// battery behind the firmware's divider of 2.0 where they expect none; a Pulse+ SR68-7's GSR on its
/// 0.4986 V reference, about 0.1% above what they expect; and an LSM6DS3 block whose FIFO rate their configuration has off, refused.
#[test]
fn other_hosts_streamed_payloads_decode_as_the_references_have_them() {
    let (config, payload) = reference_case("hosts_accel1");
    let b = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    assert_eq!(b.samples.len(), 32);
    assert!(close(
        calibrated(&b, 0, "Accel1_X"),
        -0.38285161599968776,
        0.2
    ));
    assert!(close(
        calibrated(&b, 0, "Accel1_Y"),
        -9.877571692791944,
        0.2
    ));
    assert!(close(
        calibrated(&b, 0, "Accel1_Z"),
        -0.22971096959981263,
        0.2
    ));

    let (config, payload) = reference_case("hosts_gsr");
    let b = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    let s = &b.samples[0];
    assert!(same(
        s.value("GSR_Skin_Resistance").unwrap().calibrated,
        279.7704447632712
    ));
    assert!(same(
        s.value("GSR_Skin_Conductance").unwrap().calibrated,
        3.5743589743589737
    ));
    let battery = s.value("Battery").unwrap();
    let millivolts = battery.raw.unwrap() * (((3.0 / 4.0 * 1000.0) / 0.25) / 4095.0);
    assert!(close(millivolts, 2295.238095238095, 10.0));
    assert!(same(battery.calibrated, millivolts * 2.0));

    let (config, payload) = reference_case("hosts_gsr_pulse_plus");
    let b = decode_stream_payload(&config, &payload, &mut DataState::new()).unwrap();
    let kohms = calibrated(&b, 0, "GSR_Skin_Resistance");
    assert!(same(kohms, gen2_kohms(1168.0, 3)));
    assert!(close(kohms / 58593.08594329789, 1.001, 0.0005));

    let op =
        "5a777400000000007f00d80f0000040c800000000000000000000000000003f4183c000a0f00183c000a0f\
              00183c000a0f00ffffaa01033c000e00006328cccc1e000a0000000001";
    let op: Vec<u8> = (0..op.len() / 2)
        .map(|i| u8::from_str_radix(&op[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let config = OperationalConfig::new(board(61, 0), firmware(1, 2, 87), &op).unwrap();
    let error = decode_stream_payload(
        &config,
        &stream_payload(GYRO_ACCEL2, 1000, &[0; 24]),
        &mut DataState::new(),
    )
    .unwrap_err();
    assert!(error.contains("rate is off"), "{}", error);
}

/// A Pulse+ configuration on v2.02.000 with these channel enables (byte 2) and PPG_BOTH_PDS
/// (byte 4's bit 6) set.
fn both_pds_config(enables: u8) -> DataConfig {
    op_config(board(68, 10), firmware(2, 2, 0), &[(2, enables), (4, 0x40)])
}

/// With PPG_BOTH_PDS each of green, IR and red that is on is followed by its second photodiode:
/// green's 3, IR's and red's 1, two signed 24-bit values each least significant first, the six the
/// MAX86176's FIFO words in their order where all three are on (verisense-firmware's storage format
/// doc, §4.4; its sensor hub doc, §4.3). The vectors of the firmware change, V1 to V4 and V6.
#[test]
fn a_hub_ppg_block_with_both_photodiodes_holds_two_values_for_each_channel_on() {
    let six = [
        "PPG_Green",
        "PPG_Green_PD3",
        "PPG_IR",
        "PPG_IR_PD1",
        "PPG_Red",
        "PPG_Red_PD1",
    ];
    // V1: all three, one sample, 19 bytes.
    let v1 = [
        0x01, 0xB0, 0x2A, 0x02, 0xA0, 0x55, 0x02, 0x10, 0x6E, 0x06, 0xC8, 0xF1, 0x06, 0x40, 0x3A,
        0x06, 0xF0, 0xD2, 0x06,
    ];
    let config = both_pds_config(0x70);
    assert!(config.ppg.as_ref().unwrap().both_pds);
    let b = decode(&config, PPG, &v1).unwrap();
    assert_eq!(channels(&b), six);
    let values = [142000.0, 152992.0, 421392.0, 455112.0, 408128.0, 447216.0];
    for (channel, value) in six.iter().zip(values) {
        assert_eq!(raw(&b, 0, channel), value, "{}", channel);
        assert_eq!(calibrated(&b, 0, channel), value, "{}", channel);
    }
    // V2: IR and red, two samples, their second photodiodes at full scale.
    let v2 = [
        0x02, 0x10, 0x6E, 0x06, 0xFF, 0xFF, 0x07, 0x40, 0x3A, 0x06, 0xFF, 0xFF, 0x07, 0x11, 0x6E,
        0x06, 0xFF, 0xFF, 0x07, 0x41, 0x3A, 0x06, 0xFF, 0xFF, 0x07,
    ];
    let b = decode(&both_pds_config(0x10 | 0x20), PPG, &v2).unwrap();
    assert_eq!(channels(&b), ["PPG_IR", "PPG_IR_PD1", "PPG_Red", "PPG_Red_PD1"]);
    assert_eq!(b.samples.len(), 2);
    assert_eq!(raw(&b, 1, "PPG_IR"), 421393.0);
    assert_eq!(raw(&b, 1, "PPG_IR_PD1"), 524287.0);
    assert_eq!(raw(&b, 1, "PPG_Red"), 408129.0);
    assert_eq!(raw(&b, 0, "PPG_Red_PD1"), 524287.0);
    // V3: green alone, signed.
    let b = decode(&both_pds_config(0x40), PPG, &[1, 0xD8, 0xFF, 0xFF, 0, 0, 0xF8]).unwrap();
    assert_eq!(channels(&b), ["PPG_Green", "PPG_Green_PD3"]);
    assert_eq!(raw(&b, 0, "PPG_Green"), -40.0);
    assert_eq!(raw(&b, 0, "PPG_Green_PD3"), -524288.0);
    // V4: the bit clear, the block as before.
    let b = decode(
        &hub_config(firmware(2, 2, 0), 0x70, 0, 0),
        PPG,
        &[1, 0xB0, 0x2A, 0x02, 0x10, 0x6E, 0x06, 0x40, 0x3A, 0x06],
    )
    .unwrap();
    assert_eq!(channels(&b), ["PPG_Green", "PPG_IR", "PPG_Red"]);
    // V6: a count of two with one sample's bytes is refused.
    let mut v6 = v1;
    v6[0] = 2;
    let error = decode(&config, PPG, &v6).unwrap_err();
    assert!(error.contains("of 2 samples of 18 bytes is 37 bytes"), "{}", error);
}

/// Every set of green, IR and red with both photodiodes, at 25 and at 200 Hz: two values for each
/// channel on, the block's samples timed at the configuration's rate.
#[test]
fn each_set_of_channels_with_both_photodiodes_is_the_blocks_channels() {
    for enables in 1..8u8 {
        let (green, ir, red) = (enables & 1 != 0, enables & 2 != 0, enables & 4 != 0);
        let bits = (green as u8) << 6 | (ir as u8) << 4 | (red as u8) << 5;
        let expected: Vec<&str> = [
            (green, ["PPG_Green", "PPG_Green_PD3"]),
            (ir, ["PPG_IR", "PPG_IR_PD1"]),
            (red, ["PPG_Red", "PPG_Red_PD1"]),
        ]
        .iter()
        .filter(|c| c.0)
        .flat_map(|c| c.1)
        .collect();
        for (sample_rate, hz) in [(0u8, 25.0), (2, 200.0)] {
            let config = op_config(
                board(68, 9),
                firmware(2, 2, 0),
                &[(2, bits), (4, 0x60), (60, sample_rate << 2)],
            );
            assert_eq!(config.sampling_rate(PPG), Some(hz));
            let n = expected.len();
            let mut data = vec![8u8];
            data.extend((0..8 * n).flat_map(|i| [i as u8, 0, 0]));
            let b = decode(&config, PPG, &data).unwrap();
            assert_eq!(b.samples.len(), 8, "{:#04x}", bits);
            assert_eq!(channels(&b), expected, "{:#04x}", bits);
            for (i, channel) in expected.iter().enumerate() {
                assert_eq!(raw(&b, 7, channel), (7 * n + i) as f64);
            }
        }
    }
}

/// Before v2.02.000 the firmware ignores the bit: its blocks are read as they were.
#[test]
fn before_v2_02_000_the_bit_changes_nothing() {
    let config = op_config(board(68, 10), firmware(2, 1, 5), &[(2, 0x70), (4, 0x40)]);
    assert!(!config.ppg.as_ref().unwrap().both_pds);
    let b = decode(&config, PPG, &[1u8; 18]).unwrap();
    assert_eq!(b.samples.len(), 2);
    assert_eq!(channels(&b), ["PPG_Green", "PPG_IR", "PPG_Red"]);
}

// --- The algorithm hub -----------------------------------------------------------------------------

/// One of the algorithm hub's samples: the acceleration, the heart rate and its confidence, the SpO2
/// and its confidence, the activity class and the skin contact (the doc, §4.7).
#[allow(clippy::too_many_arguments)]
fn hub_sample(
    accel: [i16; 3],
    hr: u16,
    hr_confidence: u8,
    spo2: u16,
    spo2_confidence: u8,
    activity: u8,
    contact: u8,
) -> Vec<u8> {
    let mut b: Vec<u8> = accel.iter().flat_map(|a| a.to_le_bytes()).collect();
    b.extend(hr.to_le_bytes());
    b.push(hr_confidence);
    b.extend(spo2.to_le_bytes());
    b.extend([spo2_confidence, activity, contact]);
    b
}

/// The algorithm hub's block (sensor ID 8): a count, then 14 bytes a sample at 25 Hz. The heart rate
/// and the SpO2 are held in tenths, their confidences in percent, and the activity class, the skin
/// contact and the acceleration are as the hub gives them.
#[test]
fn the_algorithm_hubs_block_holds_the_heart_rate_and_spo2() {
    let config = op_config(board(68, 10), firmware(2, 2, 0), &[(4, 0x20)]);
    assert_eq!(config.sampling_rate(ALGO_HUB), Some(25.0));
    let mut data = vec![2];
    data.extend(hub_sample([100, -200, 300], 723, 95, 984, 88, 1, 3));
    data.extend(hub_sample([0, 0, 0], 0, 0, 0, 0, 0, 1));
    let b = decode(&config, ALGO_HUB, &data).unwrap();
    assert_eq!(b.samples.len(), 2);
    assert_eq!(b.sampling_rate, 25.0);
    assert_eq!(b.samples[1].time_ms - b.samples[0].time_ms, 40.0);
    let shown: Vec<(&str, &str, f64, f64)> = b.samples[0]
        .values
        .iter()
        .map(|v| (v.channel, v.units, v.raw.unwrap(), v.calibrated))
        .collect();
    assert_eq!(
        shown,
        [
            ("AlgorithmAccel_X", "no_units", 100.0, 100.0),
            ("AlgorithmAccel_Y", "no_units", -200.0, -200.0),
            ("AlgorithmAccel_Z", "no_units", 300.0, 300.0),
            ("HeartRate", "BPM", 723.0, 72.3),
            ("HeartRate_Confidence", "%", 95.0, 95.0),
            ("SpO2", "%", 984.0, 98.4),
            ("SpO2_Confidence", "%", 88.0, 88.0),
            ("Activity", "no_units", 1.0, 1.0),
            ("SkinContact", "no_units", 3.0, 3.0),
        ]
    );
    // Off the skin: no reading, which its confidence says.
    assert_eq!(calibrated(&b, 1, "HeartRate"), 0.0);
    assert_eq!(calibrated(&b, 1, "HeartRate_Confidence"), 0.0);
    assert_eq!(calibrated(&b, 1, "SkinContact"), 1.0);
    // A full block, 32 samples.
    let mut full = vec![32];
    full.extend(hub_sample([0; 3], 600, 100, 970, 100, 0, 3).repeat(32));
    assert_eq!(
        decode(&config, ALGO_HUB, &full).unwrap().samples.len(),
        32
    );
}

/// Bytes that are not the block's count, a block with none, and a block from a device whose
/// configuration has the hub off are refused; and only a Pulse+ from revision 9 has it.
#[test]
fn an_algorithm_hub_block_that_is_not_its_count_is_refused() {
    let config = op_config(board(68, 9), firmware(2, 2, 0), &[(4, 0x20)]);
    let sample = hub_sample([0; 3], 600, 90, 970, 90, 0, 3);
    for (count, samples) in [(1u8, 2usize), (3, 2), (0, 1)] {
        let mut data = vec![count];
        data.extend(sample.repeat(samples));
        let e = decode(&config, ALGO_HUB, &data).unwrap_err();
        assert!(e.contains("this one holds"), "{}", e);
    }
    let mut short = vec![1];
    short.extend(&sample[..13]);
    assert!(decode(&config, ALGO_HUB, &short).is_err());
    assert!(decode(&config, ALGO_HUB, &[])
        .unwrap_err()
        .contains("holds no bytes"));
    assert!(decode(&config, ALGO_HUB, &[0]).unwrap().samples.is_empty());

    let mut data = vec![1];
    data.extend(&sample);
    let off = op_config(board(68, 9), firmware(2, 2, 0), &[(2, 0x40)]);
    assert!(decode(&off, ALGO_HUB, &data)
        .unwrap_err()
        .contains("has the algorithm hub off"));
    // The enable bit on a board with no hub is nobody's.
    for hardware in [board(68, 8), board(61, 6)] {
        assert!(!op_config(hardware, firmware(2, 2, 0), &[(4, 0x20)]).algorithm_hub);
    }
}
