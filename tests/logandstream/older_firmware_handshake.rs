//! The handshake and the session on a Shimmer3's older LogAndStream releases, against a device
//! scripted after the firmware (`common::older_shimmer3`): what each release is asked for, in the
//! Java driver's order (ShimmerBluetooth.initializeShimmer3or3R), and only what it answers; a
//! stream with 2-byte timestamps; the configuration at its older addresses; and the commands a
//! release does not have, refused unsent, saying why. Each boundary is run on the last release
//! before it and the first after it.
//!
//! The traces `older_shimmer3_*` keep these runs for every binding.

use crate::common;

use common::older_shimmer3::*;
use common::*;
use shimmer_host_core::common::kinematic::INFOMEM;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::Sample;
use shimmer_host_core::logandstream::model::{
    Feature, Format, Imu, SENSOR_ANALOG_ACCEL, SENSOR_LSM303_ACCEL, SENSOR_LSM303_MAG,
    SENSOR_MPU9X50_GYRO,
};
use shimmer_host_core::logandstream::protocol::{Event, Output, BATTERY_READ_PERIOD_MS};

const START_MS: u64 = 1790960000000;

/// The opcode of each command written.
fn opcodes(dev: &OlderShimmer3) -> Vec<u8> {
    dev.requests.iter().map(|w| w[0]).collect()
}

fn samples_of(out: &Output) -> Vec<Sample> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

/// Starts streaming from READY and delivers each packet, `[0x00][packet]`, 20 ms apart; the
/// samples, and the time after the last. The framer frames a packet once the next one's header
/// byte has come, so the last packet given is only that header's carrier.
fn stream(
    p: &mut Traced,
    dev: &mut OlderShimmer3,
    now: u64,
    packets: &[Vec<u8>],
) -> (Vec<Sample>, u64) {
    let out = p.start_streaming(now);
    let mut t = run_until(p, dev, out, now, |p| p.state() == State::Streaming);
    let mut samples = Vec::new();
    for packet in packets {
        t += 20;
        let out = p.receive(&[&[0x00][..], packet].concat(), t);
        samples.extend(samples_of(&out));
    }
    (samples, t)
}

/// What the handshake asks a release for, in order, as the Java driver asks it.
#[test]
fn each_release_is_asked_only_for_what_it_answers() {
    const VERSION: [u8; 2] = [0x3F, 0x2E];
    const BOARD: u8 = 0x66;
    const ALL_CALIBRATION: u8 = 0x2C;
    const BMP180: u8 = 0x59;
    const PRESSURE: u8 = 0xA7;
    const EXG: u8 = 0x63;
    const INFOMEM: u8 = 0x8E;
    const CALIB_DUMP: u8 = 0x9A;
    const STATUS: u8 = 0x72;
    const BATTERY: u8 = 0x95;
    const INQUIRY: u8 = 0x01;
    const SET_RWC: u8 = 0x8F;
    const SET_CRC: u8 = 0x8B;
    let legacy = |board: bool, status: bool| {
        let mut o = VERSION.to_vec();
        if board {
            o.push(BOARD);
        }
        o.extend([ALL_CALIBRATION, BMP180, EXG, EXG]);
        if status {
            o.push(STATUS);
        }
        o.push(INQUIRY);
        if status {
            o.push(SET_RWC);
        }
        o
    };
    let infomem = |crc: bool, pressure: u8, dump: bool, battery: bool| {
        let mut o = VERSION.to_vec();
        o.push(BOARD);
        if crc {
            o.push(SET_CRC);
        }
        o.extend([INFOMEM; 3]);
        o.push(pressure);
        if dump {
            o.push(CALIB_DUMP);
        }
        o.push(STATUS);
        if battery {
            o.push(BATTERY);
        }
        o.extend([INQUIRY, SET_RWC]);
        o
    };
    let cases: Vec<((u16, u8, u8), Vec<u8>)> = vec![
        ((0, 1, 0), legacy(false, false)),
        ((0, 2, 255), legacy(false, false)), // version code 4: no board read
        ((0, 3, 0), legacy(true, false)),    // version code 5: the board
        ((0, 5, 1), legacy(true, false)),
        ((0, 5, 2), legacy(true, true)), // the status, and so the clock
        ((0, 5, 3), legacy(true, true)),
        ((0, 5, 4), infomem(false, BMP180, false, false)), // the configuration memory
        ((0, 5, 8), infomem(false, BMP180, false, false)),
        ((0, 5, 9), infomem(false, BMP180, false, true)), // the battery
        ((0, 6, 6), infomem(false, BMP180, false, true)),
        ((0, 6, 7), infomem(false, BMP180, true, true)), // the calibration dump
        ((0, 13, 6), infomem(false, BMP180, true, true)),
        ((0, 13, 7), infomem(true, BMP180, true, true)), // checksums, version code 8
        ((0, 16, 5), infomem(true, BMP180, true, true)),
        ((0, 16, 6), infomem(true, PRESSURE, true, true)), // version code 9
    ];
    for (release, expected) in cases {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        handshake_older(&mut p, &mut dev, START_MS);
        assert_eq!(p.state(), State::Ready, "{:?}", release);
        assert_eq!(opcodes(&dev), expected, "{:?}", release);
    }
}

#[test]
fn the_exg_registers_are_asked_for_chip_by_chip_and_both_banks_kept() {
    let mut dev = OlderShimmer3::new((0, 5, 3));
    let mut p = Traced::untraced();
    handshake_older(&mut p, &mut dev, START_MS);
    let exg: Vec<&Vec<u8>> = dev.requests.iter().filter(|w| w[0] == 0x63).collect();
    assert_eq!(exg, [&vec![0x63, 0, 0, 10], &vec![0x63, 1, 0, 10]]);
    assert_eq!(p.model().exg_chips[0].registers, dev.exg[0]);
    assert_eq!(p.model().exg_chips[1].registers, dev.exg[1]);
}

/// EXG_REGS_RESPONSE's length is its own count byte, however the reply is cut; a reply with
/// another opcode fails the handshake, as any unexpected reply does.
#[test]
fn an_exg_registers_reply_is_read_to_its_count_and_another_reply_is_refused() {
    // The handshake on v0.5.3 up to the first GET_EXG_REGS.
    let mut dev = OlderShimmer3::new((0, 5, 3));
    let mut p = Traced::untraced();
    let out = p.connect(START_MS);
    let now = run_until(&mut p, &mut dev, out, START_MS, |p| {
        p.writes().last().is_some_and(|w| w[0] == 0x63)
    });
    let mut whole = vec![0xFF, 0x62, 10];
    whole.extend(dev.exg[0]);
    // A byte at a time: nothing is taken until the tenth register.
    for (i, &b) in whole.iter().enumerate() {
        let out = p.receive(&[b], now + 1 + i as u64);
        let asked_again = out.writes.iter().any(|w| w[0] == 0x63);
        assert_eq!(asked_again, i == whole.len() - 1, "byte {}", i);
    }
    assert_eq!(p.model().exg_chips[0].registers, dev.exg[0]);

    let out = p.receive(&[0xFF, 0x58, 10], now + 50);
    assert_eq!(p.state(), State::Failed);
    let error = out.events.iter().find_map(|e| match e {
        Event::Error(m) => Some(m.clone()),
        _ => None,
    });
    assert!(error.unwrap().contains("expected response 0x62"));
}

/// A link lost between the two chips' reads: nothing of chip 2 is taken, and one protocol object
/// serves one link, so the next device's reply cannot land in this one's model.
#[test]
fn a_link_lost_between_the_exg_reads_takes_nothing_of_the_second_chip() {
    let mut dev = OlderShimmer3::new((0, 5, 3));
    let mut p = Traced::untraced();
    let out = p.connect(START_MS);
    let now = run_until(&mut p, &mut dev, out, START_MS, |p| {
        p.writes().iter().filter(|w| w[0] == 0x63).count() == 2
    });
    p.link_lost("gone", now + 1);
    let mut chip2 = vec![0xFF, 0x62, 10];
    chip2.extend([0x55; 10]);
    p.receive(&chip2, now + 5);
    assert_eq!(p.state(), State::Disconnected);
    assert_eq!(p.model().exg_chips[1].registers, [0; 10]);
}

/// Below version code 5 the board is not asked for, as the Java driver does not ask it: the
/// sensors are the earlier IMU's, whose mag is big-endian.
#[test]
fn below_version_code_5_the_board_is_not_read_and_the_imu_is_the_earlier_one() {
    for (release, asked) in [((0, 2, 255), false), ((0, 3, 0), true)] {
        let mut dev = OlderShimmer3::new(release);
        dev.channels = vec![0x07, 0x08, 0x09];
        dev.board = [31, 6, 0]; // the newer IMU, if it were read
        let mut p = Traced::untraced();
        handshake_older(&mut p, &mut dev, START_MS);
        assert_eq!(
            dev.requests.iter().any(|w| w[0] == 0x66),
            asked,
            "{:?}",
            release
        );
        let imu = if asked {
            Imu::Shimmer3NewImu
        } else {
            Imu::Shimmer3
        };
        assert_eq!(p.model().imu, imu, "{:?}", release);
        let (samples, _) = stream(
            &mut p,
            &mut dev,
            START_MS + 5000,
            &[
                vec![0, 0, 1, 2, 3, 4, 5, 6],
                vec![0x80, 2, 1, 2, 3, 4, 5, 6],
            ],
        );
        let mag_x = samples[0].values[p.model().channel_index("Mag_X", Format::Raw).unwrap()];
        // Bytes 01 02: big-endian on the earlier IMU's LSM303DLHC, little on the LSM303AHTR.
        let expected = if asked { 0x0201 } else { 0x0102 };
        assert_eq!(mag_x, expected as f64, "{:?}", release);
    }
}

fn errors(out: &Output) -> Vec<String> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// LogAndStream v0.5.3, the last release before the configuration memory and the 3-byte
/// timestamp: the calibration, the BMP180's coefficients and both ExG chips' registers read by
/// their own commands, the calibration applied at each sensor's range in use once the inquiry
/// gives the ranges; then a stream whose 2-byte timestamp wraps every 2 s, unwrapped as the Java
/// driver unwraps it (TimestampUnwrap with a 2^16 modulo); then the stop.
#[test]
fn a_release_before_v0_5_4_streams_with_2_byte_timestamps() {
    let mut dev = OlderShimmer3::new((0, 5, 3));
    dev.setup = [0x00, 0x00, 0x02, 0x00]; // the gyro at range 2, 1000 dps
    let mut p = Traced::new("older_shimmer3_v0_5_3_handshake_and_stream");
    let now = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().timestamp_bytes(), 2);
    assert_eq!(p.model().packet_size, 2 + 8);

    let views = p.calibrations(now + 1);
    let source = |sensor: u16, range: u8| {
        views
            .iter()
            .find(|v| v.sensor_id == sensor && v.range == range)
            .map(|v| v.source)
    };
    assert_eq!(source(SENSOR_ANALOG_ACCEL, 0), Some(INFOMEM));
    assert_eq!(source(SENSOR_MPU9X50_GYRO, 2), Some(INFOMEM));
    assert_eq!(
        source(SENSOR_MPU9X50_GYRO, 1),
        Some(0),
        "not the range in use"
    );
    assert_eq!(source(SENSOR_LSM303_MAG, 1), Some(INFOMEM));
    assert_eq!(source(SENSOR_LSM303_ACCEL, 0), Some(INFOMEM));

    let ticks: [u16; 6] = [64000, 64640, 65280, 384, 1024, 1664];
    let packets: Vec<Vec<u8>> = ticks
        .iter()
        .map(|t| [&t.to_le_bytes()[..], &[1, 0, 2, 0, 3, 0, 0xD0, 0x07]].concat())
        .collect();
    let (samples, t) = stream(&mut p, &mut dev, now + 10, &packets);
    let ms = p
        .model()
        .channel_index("Timestamp", Format::Calibrated)
        .unwrap();
    let unwrapped: Vec<f64> = samples
        .iter()
        .map(|s| s.values[ms] * 32768.0 / 1000.0)
        .collect();
    assert_eq!(unwrapped, [64000.0, 64640.0, 65280.0, 65920.0, 66560.0]);

    let out = p.stop_streaming(t + 20);
    run_until(&mut p, &mut dev, out, t + 20, |p| p.state() == State::Ready);
    assert_eq!(p.state(), State::Ready);
}

/// A release before version code 5 (LogAndStream v0.2.x): no board read.
#[test]
fn a_release_before_version_code_5_is_handshaken_without_the_board() {
    let mut dev = OlderShimmer3::new((0, 2, 0));
    let mut p = Traced::new("older_shimmer3_v0_2_0_handshake_without_the_board");
    handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    assert!(!dev.requests.iter().any(|w| w[0] == 0x66));
    assert_eq!(p.model().expansion_board, [0; 3]);
}

/// LogAndStream v0.5.15, the last release that addresses its configuration at the MSP430's
/// information memory pages (0x1800, 0x1880, 0x1900): read there, the MAC address among it, and
/// a change written there and read back there.
#[test]
fn a_release_before_v0_5_16_is_read_and_written_at_0x1800() {
    let mut dev = OlderShimmer3::new((0, 5, 15));
    let mut p = Traced::new("older_shimmer3_v0_5_15_configuration_at_0x1800");
    let now = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    let reads: Vec<&Vec<u8>> = dev.requests.iter().filter(|w| w[0] == 0x8E).collect();
    assert_eq!(
        reads,
        [
            &vec![0x8E, 128, 0x00, 0x18],
            &vec![0x8E, 128, 0x80, 0x18],
            &vec![0x8E, 128, 0x00, 0x19]
        ]
    );
    assert_eq!(p.mac_address(now + 1).as_deref(), Some("000666013E36"));

    let mut bytes = p.model().config.clone();
    bytes[130] = 0x42; // in the second chunk
    dev.requests.clear();
    let out = p.write_configuration(&bytes, now + 10);
    settle(&mut p, &mut dev, out, now + 10);
    assert_eq!(dev.requests[0][..4], [0x8C, 128, 0x80, 0x18]);
    assert_eq!(dev.config[130], 0x42);
    assert_eq!(p.model().config[130], 0x42);
    let reads = dev.requests.iter().filter(|w| w[0] == 0x8E).count();
    assert_eq!(reads, 3, "read back from 0x1800");
}

/// What LogAndStream v0.5.3 does not have is refused at once, each with its result saying why,
/// and nothing is sent: a calibration write (no calibration dump; the dump's own write is below),
/// logging and the SD configuration file, the Bluetooth module's version, the data-rate test,
/// the battery and the clock read. The clock, which every LogAndStream release takes, is set. A configuration write,
/// which it has no configuration memory for, goes out by the settings' own commands, as
/// `configure` sends them (`tests/logandstream/older_firmware_configuration.rs`): the sampling rate
/// and the ExG registers are written so, and whole configuration bytes that change what no command
/// carries are refused unsent.
#[test]
fn what_a_release_does_not_have_is_refused_unsent() {
    let mut dev = OlderShimmer3::new((0, 5, 3));
    let mut p = Traced::new("older_shimmer3_v0_5_3_commands_refused");
    let mut now = handshake_older(&mut p, &mut dev, START_MS);
    let alignment = [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]];
    let mut messages = Vec::new();
    for call in 0..9 {
        now += 10;
        let out = match call {
            0 => p.set_sampling_rate(102.4, now),
            1 => p.write_configuration(&[0; 384], now),
            2 => p.write_exg_registers(&[0; 20], now),
            3 => p.write_calibration(SENSOR_MPU9X50_GYRO, 1, [0.0; 3], [65.5; 3], alignment, now),
            4 => p.start_logging(now),
            5 => p.stop_logging(now),
            6 => p.update_sd_log_config(now),
            7 => p.read_bluetooth_module_version(now),
            _ => p.start_data_rate_test(1000, now),
        };
        if call == 0 || call == 2 {
            // Written by the settings' own commands, then read back.
            assert!(!out.writes.is_empty(), "call {}", call);
            let from = p.lines().len();
            now = settle(&mut p, &mut dev, out, now);
            let results: Vec<String> = p.lines()[from..]
                .iter()
                .filter_map(|l| l.strip_prefix("event\tconfigresult\t"))
                .map(String::from)
                .collect();
            assert_eq!(results.len(), 1, "call {}: {:?}", call, results);
            assert!(
                !results[0].starts_with("0000000000000000"),
                "call {}: complete",
                call
            );
            messages.push(results[0].split_once('\t').unwrap().1.to_string());
            assert_eq!(p.state(), State::Ready);
            continue;
        }
        assert!(out.writes.is_empty(), "call {}", call);
        let message = out
            .events
            .iter()
            .find_map(|e| match e {
                Event::ConfigurationResult {
                    complete: false,
                    message,
                    ..
                }
                | Event::LoggingResult {
                    complete: false,
                    message,
                    ..
                }
                | Event::CommandResult {
                    complete: false,
                    text: message,
                    ..
                }
                | Event::DataRateResult {
                    complete: false,
                    message,
                    ..
                } => Some(message.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("call {}: {:?}", call, out.events));
        messages.push(message);
        assert_eq!(p.state(), State::Ready);
    }
    let memory =
        "LogAndStream v0.05.003 has no configuration memory (GET_INFOMEM, SET_INFOMEM); it \
                  came with v0.05.004";
    let dump = "LogAndStream v0.05.003 has no calibration dump; it came with v0.06.007";
    let logging = "LogAndStream v0.05.003 has no SD logging commands; it came with v0.05.004";
    assert_eq!(
        messages,
        [
            "sampling rate 102.4 Hz: 3 setting command(s) written and read back".to_string(),
            format!(
                "configuration: not sent; byte(s) 2 have no setting command, and {}",
                memory
            ),
            "ExG registers: 2 setting command(s) written and read back".to_string(),
            format!("calibration: not sent; {}", dump),
            format!("SD logging start: not sent; {}", logging),
            format!("SD logging stop: not sent; {}", logging),
            format!("SD configuration file update: not sent; {}", logging),
            "Bluetooth module version: not sent; LogAndStream v0.05.003 has no Bluetooth module \
             version read; it came with v0.13.007"
                .to_string(),
            "data-rate test: not sent; LogAndStream v0.05.003 has no data-rate test; it came with \
             v0.16.004"
                .to_string(),
        ]
    );
    let sent = dev.requests.len();
    let out = p.read_battery(now + 10);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(m)]
        if m == "read_battery() not sent; LogAndStream v0.05.003 has no battery read; it came \
                 with v0.05.009"));
    let out = p.read_real_time_clock(now + 15);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(m)]
        if m == "read_real_time_clock() not sent; LogAndStream v0.05.003 has no clock read \
                 (GET_RWC); it came with v0.05.004"));
    let out = p.set_real_time_clock(now + 20);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(out.writes[0][0], 0x8F);
    settle(&mut p, &mut dev, out, now + 20);
    assert_eq!(dev.requests.len(), sent + 1, "only the clock was sent");
}

/// The clock is read (GET_RWC) from v0.5.4, version code 6, the first release the Java driver
/// reads it on (ShimmerBluetooth.initialiseStreaming); before it the read is refused unsent. The
/// clock is set on every release (above). (Not traced past v0.5.3's refusal, above: the simulated
/// device does not answer GET_RWC.)
#[test]
fn the_clock_is_read_only_from_v0_5_4() {
    for (release, refused) in [((0, 5, 3), true), ((0, 5, 4), false)] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        let now = handshake_older(&mut p, &mut dev, START_MS);
        let out = p.read_real_time_clock(now + 10);
        let discarded = out.events.iter().any(|e| matches!(e, Event::Discarded(_)));
        assert_eq!(discarded, refused, "{:?}: {:?}", release, out.events);
        if refused {
            assert!(out.writes.is_empty());
        } else {
            assert_eq!(out.writes, [vec![0x91]], "{:?}", release);
        }
    }
}

/// A calibration dump is written from v0.6.7, the first release with one; before it the write is
/// refused unsent. (Not traced: the C ABI writes calibrations one at a time.)
#[test]
fn a_calibration_dump_is_written_only_from_v0_6_7() {
    for (release, refused) in [((0, 6, 6), true), ((0, 6, 7), false)] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        let now = handshake_older(&mut p, &mut dev, START_MS);
        let out = p.write_calibration_dump(&[0x0A, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], now + 10);
        assert_eq!(out.writes.is_empty(), refused, "{:?}", release);
        let message = out.events.iter().find_map(|e| match e {
            Event::ConfigurationResult { message, .. } => Some(message.clone()),
            _ => None,
        });
        assert_eq!(
            message.is_some_and(|m| m.ends_with("has no calibration dump; it came with v0.06.007")),
            refused
        );
    }
}

/// The dump applied again (UPD_CALIB_DUMP) came with the calibration dump, in the same firmware
/// change: from v0.6.7, and refused unsent before it.
#[test]
fn the_calibration_dump_is_applied_again_only_from_v0_6_7() {
    for (release, refused) in [((0, 6, 6), true), ((0, 6, 7), false)] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        let now = handshake_older(&mut p, &mut dev, START_MS);
        let out = p.update_calibration_dump(now + 10);
        if refused {
            assert!(out.writes.is_empty());
        } else {
            assert_eq!(out.writes, vec![vec![0x9B]]);
        }
        let message = out.events.iter().find_map(|e| match e {
            Event::ConfigurationResult { message, .. } => Some(message.clone()),
            _ => None,
        });
        let why = "calibration dump update: not sent; LogAndStream v0.06.006 has no calibration \
                   dump; it came with v0.06.007";
        assert_eq!(message, refused.then(|| why.to_string()), "{:?}", release);
    }
}

/// LogAndStream v0.16.3 has no data-rate test (BLE v0.16.002 had one, v0.16.003 not; every release
/// from v0.16.004 has), and no factory test the library can read: the data-rate test is refused
/// at once, and a factory test fails the protocol, as a suite a firmware does not run does.
#[test]
fn the_data_rate_test_and_the_factory_test_are_refused_before_their_releases() {
    let mut dev = OlderShimmer3::new((0, 16, 3));
    let mut p = Traced::new("older_shimmer3_v0_16_3_tests_refused");
    let now = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready);
    let out = p.start_data_rate_test(1000, now + 10);
    assert!(out.writes.is_empty());
    assert!(
        matches!(&out.events[..], [Event::DataRateResult { complete: false, message, .. }]
        if message.ends_with("has no data-rate test; it came with v0.16.004"))
    );
    let out = p.start_factory_test(2, now + 20);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out),
        ["start_factory_test() given suite 2, which LogAndStream v0.16.003 does not run"]
    );
    assert_eq!(p.state(), State::Failed);
}

/// Runs the link READY and idle until `until`, the device answering each read.
fn idle(p: &mut Traced, dev: &mut OlderShimmer3, from: u64, until: u64) -> u64 {
    let mut t = from;
    while let Some(d) = p.next_deadline().filter(|&d| d <= until) {
        let out = p.tick(d);
        t = run_until(p, dev, out, d, |p| {
            p.state() == State::Ready && p.next_deadline().is_none_or(|n| n > d + 2500)
        });
    }
    t
}

/// The battery is read on its timer only from v0.5.9, and the status keeps a READY link awake
/// only from v0.5.2; asked for on a release without it, each says why and nothing is sent.
#[test]
fn the_battery_and_the_status_are_read_only_on_releases_that_answer_them() {
    for (release, status, battery) in [
        ((0, 5, 1), false, false),
        ((0, 5, 2), true, false),
        ((0, 5, 9), true, true),
    ] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        let now = handshake_older(&mut p, &mut dev, START_MS);
        dev.requests.clear();
        // A quiet minute and more: the status every 5 s of quiet, the battery once.
        let t = idle(&mut p, &mut dev, now, now + BATTERY_READ_PERIOD_MS + 1000);
        let asked = |op: u8| dev.requests.iter().any(|w| w[0] == op);
        assert_eq!(asked(0x72), status, "{:?} status", release);
        assert_eq!(asked(0x95), battery, "{:?} battery", release);
        let out = p.read_status(t + 1);
        if !status {
            assert!(out.writes.is_empty());
            assert!(
                matches!(&out.events[..], [Event::Discarded(m)] if m.contains("has no status read"))
            );
        }
        assert_eq!(p.model().has(Feature::StatusRead), status);
    }
}

/// Checksums run from version code 8, so a Shimmer3 on LogAndStream v1.00.008 keeps its CRC, as
/// it does in the Java driver (only a Shimmer3R before v1.00.011 drops it when sensing stops):
/// SET_CRC goes in the handshake, and every reply after it carries one.
#[test]
fn a_shimmer3_on_v1_00_008_runs_with_its_checksum() {
    for (release, crc) in [
        ((0, 13, 6), false),
        ((0, 13, 7), true),
        ((1, 0, 8), true),
        ((1, 0, 10), true),
    ] {
        let mut dev = OlderShimmer3::new(release);
        let mut p = Traced::untraced();
        handshake_older(&mut p, &mut dev, START_MS);
        assert_eq!(p.state(), State::Ready, "{:?}", release);
        assert_eq!(
            dev.requests.contains(&vec![0x8B, 0x01]),
            crc,
            "{:?}",
            release
        );
        assert_eq!(dev.crc_bytes, usize::from(crc));
    }
}
