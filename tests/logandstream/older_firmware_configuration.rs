//! Configuring a Shimmer3 on a LogAndStream release without configuration memory (before v0.5.4),
//! against a device scripted after the firmware (`common::older_shimmer3`). The handshake reads
//! the settings by their own commands; `Configuration::of_older` edits them in the
//! configuration's layout; and `configure` writes each one that changed by its own command, in the
//! order of the Java driver's ShimmerBluetooth.configureFromClone where it does not use the
//! configuration memory, then reads them back with an inquiry, as writeEnabledSensors does. From
//! v0.5.4 `configure` is `write_configuration`. Each boundary is run on the last release before it
//! and the first after it. A whole command sequence, a refusal and the boundary are traced
//! (C ABI 21).

use crate::common;

use common::older_shimmer3::*;
use common::*;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::protocol::{Event, Output};

const START_MS: u64 = 1790960000000;

/// The configuration result in an output: whether it is complete, and its message.
fn result(events: &[Event]) -> Option<(bool, String)> {
    events.iter().find_map(|e| match e {
        Event::ConfigurationResult {
            complete, message, ..
        } => Some((*complete, message.clone())),
        _ => None,
    })
}

/// Runs a `configure` against the device until READY with nothing awaited, and returns its
/// result.
fn configure(p: &mut Traced, dev: &mut OlderShimmer3, bytes: &[u8], now: u64) -> (bool, String) {
    let from = p.lines().len();
    let out = p.configure(bytes, now);
    settle(p, dev, out, now);
    let results: Vec<(bool, String)> = p.lines()[from..]
        .iter()
        .filter_map(|l| l.strip_prefix("event\tconfigresult\t"))
        .map(|rest| {
            let (values, message) = rest.split_once('\t').unwrap();
            let complete = !values.starts_with("0000000000000000");
            (complete, message.to_string())
        })
        .collect();
    assert_eq!(results.len(), 1, "one result: {:?}", results);
    results[0].clone()
}

fn connected(release: Release, board: [u8; 3]) -> (Traced, OlderShimmer3, u64) {
    connected_traced(release, board, "")
}

/// `connected`, recording a conformance trace of that name (none if it is empty).
fn connected_traced(release: Release, board: [u8; 3], name: &str) -> (Traced, OlderShimmer3, u64) {
    let mut dev = OlderShimmer3::new(release);
    dev.board = board;
    let mut p = Traced::new(name);
    let now = handshake_older(&mut p, &mut dev, START_MS);
    assert_eq!(p.state(), State::Ready, "{:?}", release);
    dev.requests.clear();
    (p, dev, now)
}

const GSR_BOARD: [u8; 3] = [48, 2, 0];
const EXG_BOARD: [u8; 3] = [47, 2, 0];
/// An ExG chip's registers with no ExG sensor on (SensorEXG.clearExgConfig).
const CLEARED_EXG: [u8; 10] = [0x00, 0x80, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x01];

/// What the handshake read by the settings' own commands, in the configuration's layout: the
/// divider and the config setup bytes from the inquiry, the sensors its channels show, both ExG
/// chips' registers; nothing else.
#[test]
fn the_handshake_reads_a_release_s_settings_into_the_configuration_s_layout() {
    let (p, dev, _) = connected((0, 5, 3), GSR_BOARD);
    let held = p.model().older_config().expect("the settings read");
    let mut expected = vec![0u8; 384];
    expected[0..2].copy_from_slice(&640u16.to_le_bytes());
    expected[2] = 1; // the inquiry's buffer size
    expected[3..6].copy_from_slice(&[0x84, 0x00, 0x00]); // the low-noise accel and GSR
    expected[6..10].copy_from_slice(&dev.setup);
    expected[10..20].copy_from_slice(&dev.exg[0]);
    expected[20..30].copy_from_slice(&dev.exg[1]);
    assert_eq!(held, &expected[..]);
    // The configuration memory's own configuration is not there to edit.
    assert!(p.model().config.is_empty());
    assert!(Configuration::of(p.model()).is_none());
    assert!(Configuration::of_older(p.model()).is_some());
}

/// Before v0.5.4 the configuration offers only what a command carries: no names, trial or
/// Bluetooth settings, and no sensor that needs the derived-sensor bytes; from v0.5.4 all of them.
#[test]
fn a_release_without_configuration_memory_offers_only_what_its_commands_carry() {
    let (p, _, _) = connected((0, 5, 3), GSR_BOARD);
    let mut older = Configuration::of_older(p.model()).unwrap();
    let keys: Vec<&str> = older.settings().iter().map(|s| s.key).collect();
    for key in [
        "wr_accel_range",
        "wr_accel_rate",
        "wr_accel_low_power",
        "gyro_range",
        "mag_range",
        "mag_rate",
        "pressure_resolution",
        "gsr_range",
        "internal_exp_power",
    ] {
        assert!(keys.contains(&key), "{} offered", key);
    }
    for key in [
        "bluetooth_baud_rate",
        "bluetooth_disabled",
        "button_start",
        "single_touch",
        "tcxo",
        "trial_id",
        "configuration_time",
        "device_name",
        "trial_name",
    ] {
        assert!(!keys.contains(&key), "{} not offered", key);
    }
    assert!(older.set_text("device_name", "Shimmer_1").is_err());
    assert!(!older.sensors().contains(&"ppg"));
    assert!(older.set_sensor_enabled("ppg", true).is_err());

    let (p, _, _) = connected((0, 5, 4), GSR_BOARD);
    assert!(Configuration::of_older(p.model()).is_none());
    let config = Configuration::of(p.model()).unwrap();
    let keys: Vec<&str> = config.settings().iter().map(|s| s.key).collect();
    assert!(keys.contains(&"device_name") && keys.contains(&"bluetooth_baud_rate"));
    assert!(config.sensors().contains(&"ppg"));
}

/// Each setting that changed goes out as its own command, byte for byte, in the Java driver's
/// order (configureFromClone: the sampling rate, then the wide-range accel's range, the GSR
/// range, the gyro's range, the mag's range, the pressure resolution, the wide-range accel's
/// modes, the rates, the ExG chips, the expansion power, and the sensors last), each ACKed, then
/// an inquiry reads them back. The device holds them, and so does the model. Traced, the settings
/// read before and after as a host reads them.
#[test]
fn each_changed_setting_goes_out_as_its_command_in_the_java_driver_s_order() {
    let (mut p, mut dev, now) = connected_traced(
        (0, 5, 3),
        GSR_BOARD,
        "older_configuration_by_setting_commands",
    );
    let held = p.older_configuration(now + 5).expect("the settings read");
    let mut config = Configuration::of_older(p.model()).unwrap();
    assert_eq!(config.bytes(), &held[..]);
    config.set_sampling_rate(102.4);
    config.set("wr_accel_range", 2).unwrap();
    config.set("gsr_range", 3).unwrap();
    config.set("gyro_range", 3).unwrap();
    config.set("mag_range", 4).unwrap();
    config.set("pressure_resolution", 2).unwrap();
    config.set_sensor_enabled("battery", true).unwrap();
    config.set("internal_exp_power", 1).unwrap();

    let (complete, message) = configure(&mut p, &mut dev, config.bytes(), now + 10);
    assert_eq!(
        dev.requests,
        [
            vec![0x05, 0x40, 0x01], // SET_SAMPLING_RATE: 32768 / 320
            vec![0x09, 0x02],       // SET_ACCEL_SENSITIVITY
            vec![0x21, 0x03],       // SET_GSR_RANGE
            vec![0x49, 0x03],       // SET_MPU9150_GYRO_RANGE
            vec![0x37, 0x04],       // SET_MAG_GAIN
            vec![0x52, 0x02],       // SET_BMP180_PRES_RESOLUTION
            vec![0x46, 0x01],       // SET_LSM303DLHC_ACCEL_HRMODE: on with a new rate
            vec![0x4C, 0xFF],       // SET_MPU9150_SAMPLING_RATE: the gyro off
            // SET_EXG_REGS: a sensor change sets both chips' registers to the driver's defaults
            // where no ExG sensor is on (clearExgConfig), on this board as on any.
            [&[0x61, 0, 0, 10][..], &CLEARED_EXG].concat(),
            [&[0x61, 1, 0, 10][..], &CLEARED_EXG].concat(),
            vec![0x5E, 0x01],             // SET_INTERNAL_EXP_POWER_ENABLE
            vec![0x08, 0x84, 0x20, 0x00], // SET_SENSORS: the battery too
            vec![0x01],                   // INQUIRY
        ]
    );
    assert!(complete, "{}", message);
    assert_eq!(
        message,
        "configuration: 12 setting command(s) written and read back"
    );
    assert_eq!(dev.exg, [CLEARED_EXG; 2]);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(dev.divider, 320);
    assert_eq!(dev.setup, [0x09, 0xFF, 0x83, 0x27]);
    assert_eq!(dev.channels, [0x00, 0x01, 0x02, 0x03, 0x1C]);
    let m = p.model();
    assert_eq!(m.sampling_rate, 102.4);
    assert_eq!((m.gyro_range, m.wr_accel_range, m.gsr_range), (3, 2, 3));
    assert_eq!(
        m.packet_size,
        2 + 4 * 2 + 2,
        "a 2-byte timestamp, then the channels"
    );
    let held = m.older_config().unwrap().to_vec();
    assert_eq!(held[..2], config.bytes()[..2]);
    assert_eq!(held[3..30], config.bytes()[3..30]);
    assert_eq!(p.older_configuration(now + 900).as_deref(), Some(&held[..]));
    // Nothing left to write.
    dev.requests.clear();
    let (complete, message) = configure(&mut p, &mut dev, &held, now + 1000);
    assert!(complete);
    assert_eq!(
        message,
        "configuration: already the device's; nothing written"
    );
    assert!(dev.requests.is_empty());
}

/// An ExG chip's registers go out whole (SET_EXG_REGS, as writeEXGConfiguration sends them), and
/// the model takes them once ACKed, as processAckFromSetCommand does: a new sampling rate on an
/// ExG board moves both chips' data rate.
#[test]
fn the_exg_chips_registers_go_out_whole_and_are_taken_once_acknowledged() {
    let (mut p, mut dev, now) = connected((0, 5, 3), EXG_BOARD);
    let mut config = Configuration::of_older(p.model()).unwrap();
    config.set_sampling_rate(512.0);
    let (complete, message) = configure(&mut p, &mut dev, config.bytes(), now + 10);
    assert!(complete, "{}", message);
    let chip = |n: u8, registers: &[u8; 10]| {
        let mut w = vec![0x61, n, 0, 10, 0x03]; // CONFIG1: 1 kSPS for 512 Hz
        w.extend_from_slice(&registers[1..]);
        w
    };
    let exg = OlderShimmer3::new((0, 5, 3)).exg;
    assert_eq!(
        dev.requests,
        [
            vec![0x05, 0x40, 0x00],
            vec![0x46, 0x01],
            vec![0x4C, 0xFF],
            chip(0, &exg[0]),
            chip(1, &exg[1]),
            vec![0x01],
        ]
    );
    assert_eq!(dev.exg[0][0], 0x03);
    assert_eq!(dev.exg[1][0], 0x03);
    assert_eq!(p.model().exg_chips[0].registers[0], 0x03);
    assert_eq!(p.model().exg_chips[1].registers[0], 0x03);
    assert_eq!(
        p.model().older_config().unwrap()[10..30],
        config.bytes()[10..30]
    );
}

/// A refused command (NACK) ends the commands there: the rest are not sent, the settings are
/// read back, and the result is not complete. The model keeps what the device holds. Traced.
#[test]
fn a_refused_command_ends_the_write_and_the_settings_are_read_back() {
    let (mut p, mut dev, now) =
        connected_traced((0, 5, 3), GSR_BOARD, "older_configuration_refused");
    dev.refuse = Some(0x21);
    let mut config = Configuration::of_older(p.model()).unwrap();
    config.set("gsr_range", 3).unwrap();
    config.set("gyro_range", 3).unwrap();
    config.set_sensor_enabled("battery", true).unwrap();
    let (complete, message) = configure(&mut p, &mut dev, config.bytes(), now + 10);
    assert_eq!(dev.requests, [vec![0x21, 0x03], vec![0x01]]);
    assert!(!complete);
    assert_eq!(
        message,
        "configuration: refused (NACK); the setting commands after it were not sent, and the \
         device's settings were read back"
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!((p.model().gsr_range, p.model().gyro_range), (0, 1));
    assert_eq!(p.model().channel_ids, [0x00, 0x01, 0x02, 0x1C]);
}

/// Bytes no command carries are refused unsent, saying which; bytes of another length fail the
/// protocol.
#[test]
fn what_no_command_carries_is_refused_unsent() {
    let (mut p, mut dev, now) = connected((0, 5, 3), GSR_BOARD);
    let mut bytes = p.model().older_config().unwrap().to_vec();
    bytes[2] = 8; // the buffer size
    bytes[31] = 0x01; // a derived sensor
    bytes[200] = 0x10; // the experiment bytes
    bytes[0] = 0x40; // and a setting that has a command
    let out = p.configure(&bytes, now + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        result(&out.events),
        Some((
            false,
            "configuration: not sent; byte(s) 2, 31, 200 have no setting command, and \
             LogAndStream v0.05.003 has no configuration memory (GET_INFOMEM, SET_INFOMEM); it \
             came with v0.05.004"
                .to_string()
        ))
    );
    assert_eq!(p.state(), State::Ready);
    let out: Output = p.configure(&bytes[..383], now + 20);
    settle(&mut p, &mut dev, out, now + 20);
    assert_eq!(p.state(), State::Failed);
}

/// At the boundary: v0.5.3, the last release without configuration memory, writes by setting
/// commands; v0.5.4, the first with it, writes its configuration memory (SET_INFOMEM) as
/// `write_configuration` does, unchanged. Each traced; on v0.5.4 there are no older settings to
/// edit.
#[test]
fn from_v0_5_4_configure_writes_the_configuration_memory_as_before() {
    let (mut p, mut dev, now) =
        connected_traced((0, 5, 3), GSR_BOARD, "older_configuration_v0_5_3");
    let mut config = Configuration::of_older(p.model()).unwrap();
    config.set("gsr_range", 2).unwrap();
    configure(&mut p, &mut dev, config.bytes(), now + 10);
    assert_eq!(dev.requests, [vec![0x21, 0x02], vec![0x01]]);

    let (mut p, mut dev, now) =
        connected_traced((0, 5, 4), GSR_BOARD, "older_configuration_v0_5_4");
    assert_eq!(p.older_configuration(now + 5), None);
    let mut config = Configuration::of(p.model()).unwrap();
    config.set("gsr_range", 2).unwrap();
    let (complete, message) = configure(&mut p, &mut dev, config.bytes(), now + 10);
    assert!(complete, "{}", message);
    let opcodes: Vec<u8> = dev.requests.iter().map(|w| w[0]).collect();
    assert_eq!(opcodes, [0x8C, 0x8E, 0x8E, 0x8E, 0x01]);
    assert_eq!(dev.requests[0][..4], [0x8C, 128, 0x00, 0x18]);
    assert_eq!(dev.config[9], 0x04);
    assert_eq!(
        message,
        "configuration: 1 configuration chunk(s) written and read back"
    );
}
