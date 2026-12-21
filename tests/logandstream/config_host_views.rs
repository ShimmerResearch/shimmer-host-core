//! What a host shows beside a configuration's sensors and settings (C ABI 34): why a sensor cannot
//! be turned on, the ExG modes as a picker's choices, each sensor's rate against the sampling rate,
//! and why a setting is held or hidden. The rules are the library's own; these tests hold the
//! views to them. The reference for the ExG modes' bytes is the Java driver's
//! (`tests/data/java_config_sensors.txt`: ShimmerDevice.setSensorEnabledState for each ExG sensor),
//! and for the devices' boards the SR numbers the driver's SensorDetailsRef lists.

use crate::common;

use common::repo_text;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::exg::EXG_SENSORS;
use shimmer_host_core::logandstream::model::{SHIMMER_3, SHIMMER_3R};

const SENSORS: &str = "tests/data/java_config_sensors.txt";

struct Device {
    name: String,
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    bytes: Vec<u8>,
}

impl Device {
    fn config(&self) -> Configuration {
        Configuration::for_device(self.hardware, self.firmware, self.board, &self.bytes).unwrap()
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The Java reference's devices and its sensor lines.
fn reference() -> (Vec<Device>, Vec<Vec<String>>) {
    let mut devices = Vec::new();
    let mut records = Vec::new();
    for line in repo_text(SENSORS).lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<String> = line.split('\t').map(str::to_string).collect();
        if f[0] == "DEVICE" {
            let n = |i: usize| f[i].parse::<u16>().unwrap();
            devices.push(Device {
                name: f[1].clone(),
                hardware: n(2) as u8,
                firmware: (n(3), n(4) as u8, n(5) as u8),
                board: [n(6) as u8, n(7) as u8, n(8) as u8],
                bytes: unhex(&f[9]),
            });
        } else {
            records.push(f);
        }
    }
    (devices, records)
}

fn device(devices: &[Device], name: &str) -> Device {
    let d = devices.iter().find(|d| d.name == name).unwrap();
    Device {
        name: d.name.clone(),
        bytes: d.bytes.clone(),
        ..*d
    }
}

fn with_changes(bytes: &[u8], changes: &str) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    if changes != "-" {
        for change in changes.split(',') {
            let (at, value) = change.split_once('=').unwrap();
            bytes[at.parse::<usize>().unwrap()] = u8::from_str_radix(value, 16).unwrap();
        }
    }
    bytes
}

// --- Why a sensor cannot be turned on --------------------------------------------------------

/// A GSR+ board has no ExG: ecg is unavailable, and the reason names the boards that carry it and
/// this one. On an ECG/EMG board it is available.
#[test]
fn a_sensor_the_board_lacks_is_unavailable_with_the_board_named() {
    let (devices, _) = reference();
    let gsr = device(&devices, "shimmer3r_2f31").config();
    let why = gsr.sensor_unavailable("ecg").expect("ecg is unavailable on a GSR+ board");
    assert!(why.contains("GSR+ (SR48)"), "{}", why);
    assert!(why.contains("ECG/EMG/Resp (SR47)"), "{}", why);
    assert!(gsr.sensor_unavailable("gsr").is_none(), "its own board's sensor");

    let exg = device(&devices, "shimmer3_exg").config();
    assert_eq!(exg.sensor_unavailable("ecg"), None);
    let why = exg.sensor_unavailable("gsr").expect("no GSR on an ECG/EMG board");
    assert!(why.contains("ECG/EMG/Resp (SR47)"), "{}", why);

    let mini = device(&devices, "shimmer3_mini").config();
    assert!(mini.sensor_unavailable("bridge_amp").unwrap().contains("Bridge Amplifier+"));
}

/// A sensor in conflict with one that is on is not blocked: turning it on turns the other off.
#[test]
fn a_sensor_that_conflicts_with_one_that_is_on_is_available() {
    let (devices, _) = reference();
    let emg = device(&devices, "shimmer3_exg_emg").config();
    assert_eq!(emg.sensor_enabled("emg"), Some(true));
    assert_eq!(emg.sensor_unavailable("ecg"), None, "ecg conflicts with the emg that is on");
    let mut turned = emg;
    let notes = turned.set_sensor_enabled("ecg", true).unwrap();
    assert!(notes.iter().any(|n| n.starts_with("emg turned off")), "{:?}", notes);
}

/// Every sensor the device offers is available, and every other one the library names is not.
#[test]
fn a_sensor_is_unavailable_exactly_where_it_is_not_offered() {
    let (devices, _) = reference();
    let every: Vec<&str> = devices
        .iter()
        .flat_map(|d| d.config().sensors())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert!(every.len() > 20, "{:?}", every);
    for d in &devices {
        let c = d.config();
        let offered = c.sensors();
        for key in &every {
            assert_eq!(
                c.sensor_unavailable(key).is_none(),
                offered.contains(key),
                "{} {}",
                d.name,
                key
            );
        }
    }
    let c = device(&devices, "shimmer3r_2f31").config();
    assert_eq!(
        c.sensor_unavailable("no_such_sensor").as_deref(),
        Some("this library has no sensor no_such_sensor")
    );
}

/// The Shimmer3R's second magnetometer and high-g accelerometer, and the Shimmer3's MPU
/// temperature, are parts the other hardware does not have.
#[test]
fn a_part_the_hardware_does_not_have_says_so() {
    let (devices, _) = reference();
    let r3 = device(&devices, "shimmer3r_2f31").config();
    for key in ["alt_accel", "alt_mag"] {
        if r3.sensors().contains(&key) {
            continue;
        }
        if let Some(why) = r3.sensor_unavailable(key) {
            assert!(why.contains("Shimmer3R"), "{}", why);
        }
    }
}

// --- The ExG modes ----------------------------------------------------------------------------

#[test]
fn the_exg_modes_are_a_pickers_choices_in_its_order() {
    let (devices, _) = reference();
    let labels = |c: &Configuration| c.exg_modes().iter().map(|m| m.1).collect::<Vec<_>>();
    for name in ["shimmer3_exg", "shimmer3r_exg"] {
        let c = device(&devices, name).config();
        assert_eq!(
            labels(&c),
            ["ECG", "EMG", "Test signal", "Respiration", "Three unipolar inputs", "Custom"],
            "{}",
            name
        );
        assert_eq!(c.exg_mode(), None, "{}: none on", name);
    }
    // A board without ExG has no modes.
    for name in ["shimmer3r_2f31", "shimmer3_3e36", "shimmer3_mini", "shimmer3_bridge"] {
        let c = device(&devices, name).config();
        assert!(c.exg_modes().is_empty(), "{}", name);
        assert_eq!(c.exg_mode(), None);
    }
    // An SR37 board carries ECG/EMG but not respiration.
    let c = Configuration::for_device(
        SHIMMER_3,
        (3, 1, 1),
        [37, 4, 0],
        &device(&devices, "shimmer3_exg").bytes,
    )
    .unwrap();
    let modes = labels(&c);
    assert!(modes.contains(&"ECG") && modes.contains(&"EMG"), "{:?}", modes);
}

/// Each mode sets the registers the Java driver's setSensorEnabledState sets for its sensor, and
/// reads back as that mode; two are never on together.
#[test]
fn each_mode_writes_what_the_java_driver_writes_and_reads_back() {
    let (devices, records) = reference();
    let mut checked = 0;
    for name in ["shimmer3_exg", "shimmer3r_exg"] {
        let d = device(&devices, name);
        let modes = d.config().exg_modes();
        assert_eq!(
            modes.iter().map(|m| m.0).collect::<Vec<_>>().len(),
            EXG_SENSORS.len()
        );
        for (i, (sensor, label)) in modes.iter().enumerate() {
            let line = records
                .iter()
                .find(|f| f[1] == name && f[2] == *sensor && f[3] == "on")
                .unwrap_or_else(|| panic!("{} {}", name, sensor));
            let java = with_changes(&d.bytes, &line[4]);
            let mut c = d.config();
            c.set_exg_mode(Some(i)).unwrap();
            assert_eq!(c.bytes()[..java.len()], java[..], "{} {}", name, label);
            assert_eq!(c.exg_mode(), Some(i), "{} {}", name, label);
            let on: Vec<&str> = EXG_SENSORS
                .iter()
                .copied()
                .filter(|k| c.sensor_enabled(k) == Some(true))
                .collect();
            assert_eq!(on, vec![*sensor], "{} {}: one mode on", name, label);
            checked += 1;

            // Another mode over it: the first is off.
            let other = (i + 1) % modes.len();
            c.set_exg_mode(Some(other)).unwrap();
            assert_eq!(c.exg_mode(), Some(other));
            assert_ne!(c.sensor_enabled(sensor), Some(true), "{} {}", name, label);
        }
    }
    assert_eq!(checked, 12);
}

#[test]
fn a_mode_turned_off_clears_the_chips_and_an_index_out_of_range_is_refused() {
    let (devices, _) = reference();
    let d = device(&devices, "shimmer3_exg");
    let mut c = d.config();
    c.set_exg_mode(Some(0)).unwrap();
    assert_eq!(c.exg_mode(), Some(0));
    let mut by_sensor = d.config();
    by_sensor.set_sensor_enabled("ecg", true).unwrap();
    by_sensor.set_sensor_enabled("ecg", false).unwrap();
    c.set_exg_mode(None).unwrap();
    assert_eq!(c.exg_mode(), None);
    assert_eq!(c.bytes(), by_sensor.bytes(), "off as the sensor's own off");
    assert_eq!(c.set_exg_mode(None).unwrap(), Vec::<String>::new(), "already off");
    assert!(c.set_exg_mode(Some(6)).is_err());
    let none = device(&devices, "shimmer3r_2f31");
    assert!(none.config().set_exg_mode(Some(0)).is_err(), "no ExG on this board");
    assert_eq!(none.config().set_exg_mode(None).unwrap().len(), 0);
}

// --- The rate rows ----------------------------------------------------------------------------

/// A gyroscope slower than the sampling rate has a row that is not covered, `problems` names the
/// gyroscope, and a sampling rate the gyroscope keeps up with covers every row.
#[test]
fn a_sensor_slower_than_the_sampling_rate_is_not_covered_and_problems_names_it() {
    let (devices, _) = reference();
    let mut c = device(&devices, "shimmer3r_2f31").config();
    let rows = c.rate_rows();
    let gyro = rows.iter().find(|r| r.sensor == "gyro").unwrap();
    assert_eq!((gyro.hz, gyro.covers), (60.0, true), "60 Hz against 51.2 Hz");

    c.set("imu_rate", 5).unwrap(); // 60 Hz
    c.set_sampling_rate(102.4);
    let gyro = c.rate_rows().into_iter().find(|r| r.sensor == "gyro").unwrap();
    // The sampling rate re-derives the gyroscope's rate; a gyroscope held at 60 Hz is slower.
    c.set("imu_rate", 5).unwrap();
    let slower = c.rate_rows().into_iter().find(|r| r.sensor == "gyro").unwrap();
    assert_eq!((slower.hz, slower.covers), (60.0, false), "{:?} then {:?}", gyro, slower);
    assert!(
        c.problems().iter().any(|p| p.contains("gyro") && p.contains("60")),
        "{:?}",
        c.problems()
    );

    c.set_sampling_rate(51.2);
    assert!(c.rate_rows().iter().all(|r| r.covers), "{:?}", c.rate_rows());
    assert!(!c.problems().iter().any(|p| p.contains("gyro")), "{:?}", c.problems());
}

/// A sensor that is off, or that has no hertz (power-down), has no row; the others' figures are
/// their settings' options as the library lists them.
#[test]
fn a_sensor_that_is_off_or_powered_down_has_no_row_and_the_rest_read_their_options() {
    let (devices, _) = reference();
    let mut c = device(&devices, "shimmer3r_2f31_all").config();
    let sensors = |c: &Configuration| c.rate_rows().iter().map(|r| r.sensor).collect::<Vec<_>>();
    assert_eq!(sensors(&c), ["gyro", "accel_wr", "mag"]);
    let wr = c.rate_rows().into_iter().find(|r| r.sensor == "accel_wr").unwrap();
    assert_eq!((wr.hz, wr.covers), (1.6, false));
    c.set("imu_rate", 0).unwrap();
    assert_eq!(sensors(&c), ["accel_wr", "mag"], "powered down");
    c.set_sensor_enabled("mag", false).unwrap();
    assert_eq!(sensors(&c), ["accel_wr"]);
    let none = device(&devices, "shimmer3r_2f31_none").config();
    assert!(none.rate_rows().is_empty());
    // A Shimmer3's gyroscope rate has no option labels, so no row of its own (`problems` has it).
    let s3 = device(&devices, "shimmer3_3e36_all").config();
    assert_eq!(sensors(&s3), ["accel_wr", "mag"]);
}

// --- Why a setting is held --------------------------------------------------------------------

#[test]
fn a_shimmer3_has_an_audio_gate_and_the_tcxo_is_always_held() {
    let (devices, _) = reference();
    let s3 = device(&devices, "shimmer3_3e36").config();
    for key in ["audio_mode", "sound_level"] {
        assert!(s3.setting_gate(key).unwrap().contains("no microphone"), "{}", key);
    }
    assert!(s3.setting_gate("tcxo").unwrap().contains("firmware clears"));
    assert_eq!(s3.setting_gate("gyro_range"), None);
    assert_eq!(s3.setting_gate("no_such_setting"), None);
}

/// Before the firmware has said it has the event channel and records audio, both are gated; once
/// it has (a Shimmer3R from v1.01.026, after the probes), neither is; the TCXO still is.
#[test]
fn a_shimmer3r_s_event_and_audio_gates_open_when_the_device_says_it_has_them() {
    let (devices, _) = reference();
    let d = device(&devices, "shimmer3r_2f31");
    let mut c = d.config();
    for key in ["button_mode", "log_triggers", "ttl_input"] {
        assert!(c.setting_gate(key).unwrap().contains("event channel"), "{}", key);
    }
    for key in ["audio_mode", "sound_level"] {
        assert!(c.setting_gate(key).unwrap().contains("does not record audio"), "{}", key);
        assert!(!c.settings().iter().any(|s| s.key == key), "{} is hidden while gated", key);
    }
    c.set_event_channel(true);
    c.set_audio(true);
    for key in ["button_mode", "ttl_input", "audio_mode", "sound_level"] {
        assert!(c.settings().iter().any(|s| s.key == key), "{} is offered once free", key);
        assert_eq!(c.setting_gate(key), None, "{}", key);
    }
    // The log triggers are held while the button mode is "As before", which this device's byte
    // 232 holds: the firmware does not read them in it. Not offered, until the mode leaves it.
    let offered = |c: &Configuration| c.settings().iter().any(|s| s.key == "log_triggers");
    assert!(c.setting_gate("log_triggers").unwrap().contains("As before"));
    assert!(!offered(&c));
    c.set("button_mode", 2).unwrap();
    assert_eq!(c.setting_gate("log_triggers"), None);
    assert!(offered(&c));
    assert!(c.setting_gate("tcxo").is_some());
    assert_eq!(c.device().hardware_version, SHIMMER_3R);
}

// --- The views, traced for every binding to replay ---------------------------------------------

const START_MS: u64 = 1790960000000;

/// The recorded Shimmer3R's handshake with its expansion board's reply (SR48-8-1, GSR+) changed to
/// `board`.
fn session_with_board(board: [u8; 3]) -> Vec<common::Entry> {
    let mut entries = common::load_session(common::SHIMMER3R_SESSION);
    let reply = entries
        .iter_mut()
        .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x65, 0x03]))
        .expect("the expansion board's reply");
    reply.data = [&[0xFF, 0x65, 0x03][..], &board].concat();
    entries
}

/// On the recorded unit's GSR+ board: ecg is held with the boards named, gsr is free, no ExG modes;
/// its gyroscope at 60 Hz is slower than a 102.4 Hz stream, until the stream's rate comes down; and
/// the event and audio settings are gated until the device has said it has them.
#[test]
fn the_views_on_a_gsr_board_traced() {
    let mut p = common::Traced::new("config_host_views_gsr");
    common::handshake_with(&mut p, common::load_session(common::SHIMMER3R_SESSION), START_MS);
    let t = START_MS + 20_000;
    let why = p.config_view("sensorunavailable", "-", "ecg", t);
    assert!(why.contains("GSR+ (SR48)") && why.contains("ECG/EMG/Resp (SR47)"), "{}", why);
    assert_eq!(p.config_view("sensorunavailable", "-", "gsr", t + 1), "gsr\tnone");
    assert_eq!(p.config_view("sensorunavailable", "-", "nonesuch", t + 2), "nonesuch\tthis library has no sensor nonesuch");
    assert_eq!(p.config_view("exgmodes", "-", "", t + 3).split('\t').nth(1), Some("none"));

    let rows = p.config_view("raterows", "-", "", t + 4);
    assert!(rows.starts_with("gyro:") && rows.contains(":1 mag:"), "{}", rows);
    let slow = p.config_view("raterows", "sampling=102.4,imu_rate=5", "", t + 5);
    assert!(slow.starts_with("gyro:") && slow.contains(":0"), "{}", slow);
    assert!(slow.contains("gyro"), "the problems name the gyroscope: {}", slow);
    let covered = p.config_view("raterows", "sampling=102.4,imu_rate=5,sampling=51.2", "", t + 6);
    assert!(!covered.contains(":0 ") && covered.ends_with("none"), "{}", covered);

    for (i, key) in ["button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level", "tcxo", "gyro_range"]
        .iter()
        .enumerate()
    {
        p.config_view("settinggate", "-", key, t + 10 + i as u64);
    }
    for (i, key) in ["button_mode", "audio_mode", "tcxo"].iter().enumerate() {
        p.config_view("settinggate", "eventchannel=1,audio=1", key, t + 20 + i as u64);
    }
}

/// On an SR47 board: every ExG mode is a choice, each sets the Java driver's registers, one at a
/// time; and the board has no GSR.
#[test]
fn the_views_on_an_ecg_emg_board_traced() {
    let mut p = common::Traced::new("config_host_views_exg");
    common::handshake_with(&mut p, session_with_board([47, 8, 1]), START_MS);
    let t = START_MS + 20_000;
    assert_eq!(p.config_view("sensorunavailable", "-", "ecg", t), "ecg\tnone");
    let why = p.config_view("sensorunavailable", "-", "gsr", t + 1);
    assert!(why.contains("ECG/EMG/Resp (SR47)"), "{}", why);
    let modes = p.config_view("exgmodes", "-", "", t + 2);
    assert!(modes.starts_with("-1\tECG|EMG|Test signal|Respiration|Three unipolar inputs|Custom\t"), "{}", modes);
    for (i, label) in ["ecg", "emg", "test", "respiration", "unipolar", "custom"].iter().enumerate() {
        let on = p.config_view("exgmodes", &format!("exgmode={}", i), "", t + 3 + i as u64);
        assert!(on.starts_with(&format!("{}\t", i)), "{} {}", label, on);
    }
    // Another mode over one, and off.
    let over = p.config_view("exgmodes", "exgmode=0,exgmode=2", "", t + 10);
    assert!(over.starts_with("2\t"), "{}", over);
    let off = p.config_view("exgmodes", "exgmode=1,exgmode=-1", "", t + 11);
    assert!(off.starts_with("-1\t"), "{}", off);
    // A conflicting sensor is not held.
    assert_eq!(p.config_view("sensorunavailable", "sensor:emg=1", "ecg", t + 12), "ecg\tnone");
}
