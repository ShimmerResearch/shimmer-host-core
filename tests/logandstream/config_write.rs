//! Configuration writes against the Java driver (DEV-1256). tests/data/java_config_sampling_rate.txt
//! holds what the driver writes when the sampling rate is set, for each configuration in
//! tests/data/config_write_devices.txt (tools/java-reference/ConfigWriteReference.java). The core
//! edits a change into the bytes the device holds, where the driver regenerates them all, so each
//! change is checked on the fields it owns, and every other byte must be the device's own.

use crate::common;

use crate::config_settings::{lis2dw12_low_power_code, lsm6dsv_code};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::configure::{corrected_sampling_rate, Configuration};
use shimmer_host_core::logandstream::model::{DeviceModel, SHIMMER_3, SHIMMER_3R};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, CONFIG_LAST_CHUNK_PAUSE_MS, SET_INFOMEM_COMMAND,
};

const START_MS: u64 = 1790960000000;

struct Device {
    name: String,
    model: DeviceModel,
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn devices() -> Vec<Device> {
    repo_text("tests/data/config_write_devices.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| f[i].parse::<u8>().unwrap();
            let mut model = DeviceModel::new();
            model.apply_hardware_version(n(1));
            model.apply_firmware_version(&[3, 0, n(2), 0, n(3), n(4)]); // LogAndStream
            model.apply_expansion_board(&[n(5), n(6), n(7)]);
            model.apply_config_bytes(&unhex(f[8]));
            Device {
                name: f[0].to_string(),
                model,
            }
        })
        .collect()
}

/// The bits of each byte that setting the sampling rate owns on this device.
fn owned_by_sampling_rate(model: &DeviceModel) -> Vec<(usize, u8)> {
    let mut owned = vec![(0, 0xFF), (1, 0xFF), (6, 0xF0), (7, 0xFF), (8, 0x1C)];
    if model.hardware_version == 3 {
        owned.push((6, 0x03)); // the LSM303's low-power and high-resolution modes
        if model.has_exg_board() {
            owned.extend([(10, 0x07), (20, 0x07)]);
        }
    }
    if model.has_high_g_accel() {
        owned.push((130, 0xC0));
    }
    if model.has_alt_mag() {
        owned.push((131, 0x3F));
    }
    owned
}

#[test]
fn setting_the_sampling_rate_writes_what_the_java_driver_writes() {
    let devices = devices();
    let mut checked = 0;
    for line in repo_text("tests/data/java_config_sampling_rate.txt").lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        let device = devices.iter().find(|d| d.name == f[0]).unwrap();
        let asked: f64 = f[1].parse().unwrap();
        let java_rate: f64 = f[2].parse().unwrap();
        let mut java = unhex(f[3]);
        let what = format!("{} at {} Hz", device.name, asked);
        let held = &device.model.config;
        if device.model.hardware_version == SHIMMER_3R {
            if held[4] & 0x10 != 0 && held[6] & 0x02 != 0 {
                // Not the driver's: the LIS2DW12 on in a low-power mode takes the slowest rate
                // that keeps up, as the firmware corrects it, where the driver keeps code 1,
                // 1.6 Hz in that mode, at every sampling rate.
                assert_eq!(java[6] >> 4, 1, "{}: the driver's 1.6 Hz", what);
                java[6] = (java[6] & 0x0F) | (lis2dw12_low_power_code(java_rate) << 4);
            }
            if held[3] & 0xC0 == 0x80 && held[7] == 1 {
                // Not the driver's: the LSM6DSV's low-power rate is the gyro's, so with the gyro
                // off and the low-noise accel on it takes the rate the sampling rate needs.
                assert_eq!(java[7], 1, "{}: the driver's 1.875 Hz", what);
                java[7] = lsm6dsv_code(java_rate);
            }
        }

        assert_eq!(
            corrected_sampling_rate(asked),
            java_rate,
            "{}: the rate set",
            what
        );
        let ours = device.model.config_with_sampling_rate(asked).unwrap();
        let mut owned = [0u8; 134];
        for (index, mask) in owned_by_sampling_rate(&device.model) {
            owned[index] |= mask;
        }
        for (i, &mask) in owned.iter().enumerate() {
            assert_eq!(
                ours[i] & mask,
                java[i] & mask,
                "{}: byte {} (bits {:02x}): ours {:02x}, the driver's {:02x}",
                what,
                i,
                mask,
                ours[i],
                java[i]
            );
            assert_eq!(
                ours[i] & !mask,
                held[i] & !mask,
                "{}: byte {}, which the change does not own, changed",
                what,
                i
            );
        }
        assert_eq!(ours[134..], held[134..], "{}: bytes 134 on changed", what);
        checked += 1;
    }
    assert_eq!(checked, 504, "every reference line");
}

#[test]
fn nothing_is_written_before_the_configuration_is_read() {
    let mut model = DeviceModel::new();
    model.apply_hardware_version(10);
    assert_eq!(model.config_with_sampling_rate(51.2), None);
}

// --- Writing to a device ---------------------------------------------------------------------

/// The recorded Shimmer3R, answering what a configuration write sends, with checksums on (one
/// byte) as its handshake leaves them: SET_INFOMEM stores the chunk (or, while it logs to its SD
/// card, is refused) and corrects it as the firmware's GSR rule does, GET_INFOMEM answers from
/// what it holds, the inquiry from its configuration and its recorded channels, and anything else
/// as recorded.
struct Shimmer3R {
    config: Vec<u8>,
    recorded: SessionResponder,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
    logging: bool,
    /// The configuration as the handshake read it, for the bytes the firmware keeps as its own
    /// when `owns_its_bytes` is set: the MAC address and the configuration-file flag.
    initial: Vec<u8>,
    owns_its_bytes: bool,
    /// What the device runs once setting commands have changed it, while the stored `config` is as
    /// it was; the stored configuration, applied, replaces it.
    running: Option<Vec<u8>>,
    /// Every command written to it, in order.
    requests: Vec<Vec<u8>>,
}

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

impl Shimmer3R {
    /// After the recorded handshake, holding the configuration the protocol read.
    fn after(p: &Traced) -> Self {
        let entries = load_session(SHIMMER3R_SESSION);
        let inquiry = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [0x01]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect::<Vec<u8>>();
        Shimmer3R {
            config: p.model().config.clone(),
            recorded: SessionResponder::new(entries),
            channels: inquiry[11..inquiry.len() - 1].to_vec(),
            logging: false,
            initial: p.model().config.clone(),
            owns_its_bytes: false,
            running: None,
            requests: Vec::new(),
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.requests.push(w.to_vec());
        let length = || w[1] as usize;
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            // The setting commands of a running device: the running configuration, not the
            // stored one; a device that logs refuses them as it refuses a configuration.
            0x05 | 0x08 | 0x21 | 0x5E if self.logging => framed(vec![0xFE]),
            0x05 | 0x08 | 0x21 | 0x5E => {
                let stored = self.config.clone();
                let running = self.running.get_or_insert(stored);
                match w[0] {
                    0x05 => running[0..2].copy_from_slice(&w[1..3]),
                    0x08 => running[3..6].copy_from_slice(&w[1..4]),
                    0x21 => running[9] = (running[9] & !0x0E) | ((w[1] & 0x07) << 1),
                    _ => running[9] = (running[9] & !0x01) | (w[1] & 0x01),
                }
                framed(vec![0xFF])
            }
            SET_INFOMEM_COMMAND if self.logging => framed(vec![0xFE]),
            SET_INFOMEM_COMMAND => {
                self.running = None;
                self.config[at()..at() + length()].copy_from_slice(&w[4..4 + length()]);
                // GSR and the internal ADC that shares its input: the ADC loses
                // (ShimConfig_checkAndCorrectConfig; log-and-stream-common
                // docs/SHIMMER3_CONFIGURATION_INFOMEM.md §10.1), and the ACK says nothing.
                if self.config[3] & 0x04 != 0 {
                    self.config[4] &= !0x04;
                }
                if self.owns_its_bytes {
                    // The firmware writes its own MAC address and configuration-file flag back
                    // over what it is sent.
                    self.config[224..230].copy_from_slice(&self.initial[224..230]);
                    self.config[230] = (self.config[230] & 0xFE) | (self.initial[230] & 0x01);
                }
                framed(vec![0xFF])
            }
            0x8E => {
                let mut f = vec![0xFF, 0x8D, length() as u8];
                f.extend_from_slice(&self.config[at()..at() + length()]);
                framed(f)
            }
            0x01 => {
                let c = self.running.as_ref().unwrap_or(&self.config);
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                f.extend_from_slice(&c[130..133]);
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().flat_map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Runs the protocol against the device from `out` until it is READY again: each write answered
/// 20 ms after it, each deadline ticked. The events of every call.
fn run(p: &mut Traced, device: &mut Shimmer3R, out: Output, start: u64) -> Vec<Event> {
    let mut events = out.events.clone();
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.iter().map(|w| (start + 20, w.clone())).collect();
    let mut t = start;
    while p.state() != State::Ready || !pending.is_empty() {
        assert!(t < start + 10_000, "the write did not finish");
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while not READY");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        events.extend(out.events);
    }
    events
}

fn result(events: &[Event]) -> (bool, f64, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete,
                sampling_rate,
                message,
            } => Some((*complete, *sampling_rate, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

#[test]
fn setting_the_sampling_rate_writes_the_changed_chunk_reads_it_back_and_reinitialises() {
    let mut p = Traced::new("config_sampling_rate_written");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut device = Shimmer3R::after(&p);
    let expected = p.model().config_with_sampling_rate(256.0).unwrap();

    let out = p.set_sampling_rate(256.0, t0 + 10);
    let mut chunk = vec![SET_INFOMEM_COMMAND, 0x80, 0x00, 0x00];
    chunk.extend_from_slice(&expected[..128]);
    assert_eq!(out.writes, vec![chunk], "only the first chunk changed");
    assert_eq!(p.state(), State::Configuring);
    // The ACK: the next command waits, as the Java driver waits after the last chunk.
    let ack = device.answer(&out.writes[0]);
    let after_ack = p.receive(&ack, t0 + 30);
    assert!(after_ack.writes.is_empty());
    assert_eq!(
        p.next_deadline(),
        Some(t0 + 30 + CONFIG_LAST_CHUNK_PAUSE_MS)
    );

    let events = run(&mut p, &mut device, Output::default(), t0 + 30);

    assert!(events.iter().any(|e| matches!(e, Event::Initialised(_))));
    let (complete, rate, message) = result(&events);
    assert!(complete, "{}", message);
    assert_eq!(rate, 256.0);
    assert_eq!(
        message,
        "sampling rate 256 Hz: 1 configuration chunk(s) written and read back"
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, expected, "read back");
    assert_eq!(device.config, expected);
    assert_eq!(p.sampling_rate(), 256.0);
}

#[test]
fn the_device_s_own_sampling_rate_writes_nothing() {
    let mut p = Traced::new("config_sampling_rate_unchanged");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);

    let out = p.set_sampling_rate(51.2, t0 + 10);

    assert!(out.writes.is_empty());
    let (complete, rate, message) = result(&out.events);
    assert!(complete);
    assert_eq!(rate, 51.2);
    assert!(message.ends_with("nothing written"), "{}", message);
    assert_eq!(p.state(), State::Ready, "never CONFIGURING");
}

#[test]
fn a_device_logging_to_its_sd_card_refuses_the_configuration() {
    let mut p = Traced::new("config_sampling_rate_refused");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    device.logging = true;

    let out = p.set_sampling_rate(256.0, t0 + 10);
    let events = run(&mut p, &mut device, out, t0 + 10);

    let (complete, rate, message) = result(&events);
    assert!(!complete);
    assert_eq!(rate, 51.2, "unchanged");
    assert!(message.contains("refused (NACK)"), "{}", message);
    assert!(events.iter().all(|e| !matches!(e, Event::Error(_))));
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, held, "read back, unchanged");
}

#[test]
fn setting_the_sampling_rate_before_the_handshake_is_refused() {
    let mut p = Traced::new("config_sampling_rate_before_the_handshake");
    p.connect(START_MS);

    let out = p.set_sampling_rate(256.0, START_MS + 10);

    // Refused unsent, with no `ConfigurationResult` of its own, and the handshake goes on
    // (DEV-1694).
    assert_refused_in_state(&out, "set_sampling_rate", State::Connecting);
    assert_eq!(p.state(), State::Connecting);
}

// --- Configuration bytes from the host --------------------------------------------------------

/// What a host such as Consensys writes to set the recorded Shimmer3R to `asked` Hz: the bytes the
/// Java driver's model generates (the reference holds bytes 0-133) over the rest of the device's.
fn java_bytes_for(held: &[u8], asked: f64) -> (f64, Vec<u8>) {
    let line = repo_text("tests/data/java_config_sampling_rate.txt")
        .lines()
        .map(|l| l.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .find(|f| f.len() == 4 && f[0] == "shimmer3r_2f31" && f[1].parse::<f64>() == Ok(asked))
        .unwrap();
    let java = unhex(&line[3]);
    let bytes = [&java[..], &held[java.len()..]].concat();
    (line[2].parse().unwrap(), bytes)
}

/// SET_INFOMEM for each 128-byte chunk of `bytes` that differs from `held`.
fn chunks_written(held: &[u8], bytes: &[u8]) -> Vec<Vec<u8>> {
    (0..bytes.len())
        .step_by(128)
        .filter(|&at| bytes[at..at + 128] != held[at..at + 128])
        .map(|at| {
            [
                vec![SET_INFOMEM_COMMAND, 0x80, at as u8, (at >> 8) as u8],
                bytes[at..at + 128].to_vec(),
            ]
            .concat()
        })
        .collect()
}

/// For each rate the reference holds, the bytes the Java driver generates, written as they are,
/// leave the device at the rate the driver sets, holding exactly those bytes.
#[test]
fn the_bytes_the_java_driver_generates_set_its_sampling_rate() {
    let rates: Vec<f64> = repo_text("tests/data/java_config_sampling_rate.txt")
        .lines()
        .filter(|l| l.starts_with("shimmer3r_2f31 "))
        .map(|l| l.split_whitespace().nth(1).unwrap().parse().unwrap())
        .collect();
    assert_eq!(rates.len(), 36);
    let reference = devices()
        .into_iter()
        .find(|d| d.name == "shimmer3r_2f31")
        .unwrap();
    for asked in rates {
        let mut p = Traced::untraced();
        let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
        let held = p.model().config.clone();
        assert_eq!(
            held, reference.model.config,
            "the reference is the recording's own"
        );
        let (java_rate, bytes) = java_bytes_for(&held, asked);
        let mut device = Shimmer3R::after(&p);

        let out = p.write_configuration(&bytes, t0 + 10);
        let first: Vec<_> = chunks_written(&held, &bytes).into_iter().take(1).collect();
        assert_eq!(
            out.writes, first,
            "{} Hz: the first changed chunk, if any",
            asked
        );
        let events = run(&mut p, &mut device, out, t0 + 10);

        // The rate the device runs at is its clock over the driver's divider; the reference holds
        // the rate as the driver shows it, rounded.
        let divider = u16::from_le_bytes([bytes[0], bytes[1]]);
        let device_rate = 32768.0 / divider as f64;
        assert!(
            (device_rate - java_rate).abs() <= 1e-3 * java_rate,
            "{} Hz",
            asked
        );
        let (complete, rate, message) = result(&events);
        assert!(complete, "{} Hz: {}", asked, message);
        assert_eq!(rate, device_rate, "{} Hz", asked);
        assert_eq!(p.sampling_rate(), device_rate, "{} Hz", asked);
        assert_eq!(p.model().config, bytes, "{} Hz: read back", asked);
    }
}

#[test]
fn writing_configuration_bytes_writes_the_changed_chunks_reads_them_back_and_reinitialises() {
    let mut p = Traced::new("config_bytes_written");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let (_, bytes) = java_bytes_for(&held, 256.0);
    let mut device = Shimmer3R::after(&p);

    let out = p.write_configuration(&bytes, t0 + 10);
    assert_eq!(out.writes, chunks_written(&held, &bytes)[..1]);
    assert_eq!(p.state(), State::Configuring);
    let events = run(&mut p, &mut device, out, t0 + 10);

    assert!(events.iter().any(|e| matches!(e, Event::Initialised(_))));
    let (complete, rate, message) = result(&events);
    assert!(complete, "{}", message);
    assert_eq!(rate, 256.0);
    let chunks = chunks_written(&held, &bytes).len();
    assert_eq!(
        message,
        format!(
            "configuration: {} configuration chunk(s) written and read back",
            chunks
        )
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, bytes, "read back");
}

#[test]
fn the_device_s_own_configuration_writes_nothing() {
    let mut p = Traced::new("config_bytes_unchanged");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();

    let out = p.write_configuration(&held, t0 + 10);

    assert!(out.writes.is_empty());
    let (complete, rate, message) = result(&out.events);
    assert!(complete);
    assert_eq!(rate, 51.2);
    assert_eq!(
        message,
        "configuration: already the device's; nothing written"
    );
    assert_eq!(p.state(), State::Ready, "never CONFIGURING");
}

#[test]
fn configuration_bytes_of_another_length_fail_the_protocol() {
    let mut p = Traced::new("config_bytes_wrong_length");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();

    let out = p.write_configuration(&held[..128], t0 + 10);

    assert!(out.writes.is_empty());
    assert!(out.events.iter().any(|e| matches!(e,
        Event::Error(m) if m == "write_configuration() given 128 bytes; the device's configuration is 384")));
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn writing_configuration_bytes_before_the_handshake_is_refused() {
    let mut p = Traced::new("config_bytes_before_the_handshake");
    p.connect(START_MS);

    let out = p.write_configuration(&[0; 384], START_MS + 10);

    // Refused unsent, and the handshake goes on (DEV-1694).
    assert_refused_in_state(&out, "write_configuration", State::Connecting);
    assert_eq!(p.state(), State::Connecting);
}

#[test]
fn a_link_lost_during_a_configuration_write_ends_it_with_a_result() {
    let mut p = Traced::new("config_sampling_rate_link_lost");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    p.set_sampling_rate(256.0, t0 + 10);

    let out = p.link_lost("device switched off", t0 + 20);

    let (complete, _, message) = result(&out.events);
    assert!(!complete);
    assert!(
        message.ends_with("not finished; the link was lost"),
        "{}",
        message
    );
    assert_eq!(p.state(), State::Disconnected);
    assert_eq!(p.next_deadline(), None);
}

// --- Edited configurations written (the traces a binding replays) ----------------------------

/// Writes what an edit of the device's own configuration makes, against the recorded Shimmer3R;
/// the bytes written, and the result.
fn write_edit(
    p: &mut Traced,
    t0: u64,
    edit: impl FnOnce(&mut Configuration),
) -> (Vec<u8>, (bool, f64, String)) {
    let mut config = Configuration::of(p.model()).unwrap();
    edit(&mut config);
    write_bytes(p, t0, config.into_bytes())
}

fn write_bytes(p: &mut Traced, t0: u64, bytes: Vec<u8>) -> (Vec<u8>, (bool, f64, String)) {
    let mut device = Shimmer3R::after(p);
    let out = p.write_configuration(&bytes, t0 + 10);
    let events = run(p, &mut device, out, t0 + 10);
    (bytes, result(&events))
}

/// A sensor turned on in the device's own configuration: written, and on in what is read back.
/// (This device answers the inquiry with its recorded channels, so the channel list stays.)
#[test]
fn a_sensor_turned_on_is_written_and_read_back() {
    let mut p = Traced::new("config_sensor_turned_on");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);

    let (bytes, (complete, _, message)) = write_edit(&mut p, t0, |c| {
        assert_eq!(c.sensor_enabled("pressure"), Some(false));
        c.set_sensor_enabled("pressure", true).unwrap();
    });

    assert!(complete, "{}", message);
    assert_eq!(p.model().config, bytes, "read back");
    let read_back = Configuration::of(p.model()).unwrap();
    assert_eq!(read_back.sensor_enabled("pressure"), Some(true));
}

#[test]
fn a_gsr_range_is_written_and_read_back() {
    let mut p = Traced::new("config_gsr_range");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(p.model().gsr_range, 4, "auto-range, as recorded");

    let (bytes, (complete, _, message)) = write_edit(&mut p, t0, |c| {
        c.set("gsr_range", 1).unwrap();
    });

    assert!(complete, "{}", message);
    assert_eq!(bytes[9] & 0x0E, 1 << 1, "byte 9 bits 3-1");
    assert_eq!(p.model().gsr_range, 1);
}

/// GSR needs the expansion board's power, so turning it on turns the power on too
/// (checkIfInternalExpBrdPowerIsNeeded), and the rules say so.
#[test]
fn gsr_turned_on_turns_the_expansion_power_on_with_it() {
    let mut p = Traced::new("config_expansion_power");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(p.model().config[9] & 0x01, 0, "off, as recorded");

    let mut notes = Vec::new();
    let (bytes, (complete, _, message)) = write_edit(&mut p, t0, |c| {
        notes = c.set_sensor_enabled("gsr", true).unwrap();
        assert_eq!(c.get("internal_exp_power"), Some(1));
    });

    assert!(complete, "{}", message);
    assert!(!notes.is_empty(), "the rules say what else they changed");
    assert_eq!(bytes[9] & 0x01, 0x01, "byte 9 bit 0");
    assert_eq!(p.model().config[9] & 0x01, 0x01, "read back");
}

/// Bytes the host built itself, with GSR and the internal ADC that shares its input both on: the
/// device takes them, corrects them, and the result says how many bytes it stored otherwise.
#[test]
fn a_configuration_the_device_corrects_is_reported_with_the_bytes_it_stored_otherwise() {
    let mut p = Traced::new("config_corrected_by_the_device");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);

    let mut config = Configuration::of(p.model()).unwrap();
    config.set_sensor_enabled("gsr", true).unwrap();
    let mut bytes = config.into_bytes();
    bytes[4] |= 0x04;
    let (bytes, (complete, _, message)) = write_bytes(&mut p, t0, bytes);

    assert!(complete, "{}", message);
    assert!(
        message.ends_with("; the device stored 1 byte(s) other than written"),
        "{}",
        message
    );
    assert_eq!(
        p.model().config[4],
        bytes[4] & !0x04,
        "the device's, read back"
    );
}

// --- The bytes the firmware rewrites (C ABI 34) -----------------------------------------------

/// What the model lists as the firmware's own: the MAC address (bytes 224-229) and the
/// configuration-file flag (byte 230, bit 0), on a Shimmer3R and a Shimmer3 alike; nothing for a
/// device whose layout it does not know, or before the handshake says which it is.
#[test]
fn the_bytes_the_firmware_rewrites_are_the_mac_and_the_configuration_file_flag() {
    let mut p = Traced::new("config_rewritten_by_the_firmware");
    assert!(p.config_rewritten_bytes(START_MS).is_empty(), "before the handshake");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let ranges = p.config_rewritten_bytes(t0 + 5);
    let got: Vec<(usize, usize, u8)> = ranges.iter().map(|r| (r.start, r.length, r.mask)).collect();
    assert_eq!(got, [(224, 6, 0xFF), (230, 1, 0x01)]);
    for r in &ranges {
        assert!(r.start + r.length <= p.model().config.len(), "{}", r.what);
    }

    for hardware in [SHIMMER_3, SHIMMER_3R] {
        let mut m = DeviceModel::new();
        m.apply_hardware_version(hardware);
        assert_eq!(m.config_rewritten_bytes(), &ranges[..], "hardware {}", hardware);
    }
    let mut other = DeviceModel::new();
    other.apply_hardware_version(0x77);
    assert!(other.config_rewritten_bytes().is_empty());
    assert!(DeviceModel::new().config_rewritten_bytes().is_empty());

    // A write of bytes with those ranges changed, which the firmware puts back, is not held
    // against it: the result reports nothing stored otherwise.
    let mut config = p.model().config.clone();
    config[224] ^= 0xFF;
    config[229] ^= 0x5A;
    config[230] ^= 0x01;
    let mut device = Shimmer3R::after(&p);
    device.owns_its_bytes = true;
    let out = p.write_configuration(&config, t0 + 10);
    let (complete, _, message) = result(&run(&mut p, &mut device, out, t0 + 10));
    assert!(complete, "{}", message);
    assert!(!message.contains("other than written"), "{}", message);
    assert_ne!(p.model().config[224..231], config[224..231], "the device kept its own");
}

/// Bytes outside those ranges, or the other bits of byte 230, are the host's to be told about:
/// the firmware corrected one and the result says so.
#[test]
fn a_byte_changed_outside_the_firmware_s_own_is_still_reported() {
    let mut p = Traced::new("");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let mut config = p.model().config.clone();
    config[224] ^= 0xFF;
    config[230] ^= 0x01; // the flag's bit, the firmware's
    config[3] |= 0x04; // GSR on, which the device corrects the ADC against
    config[4] |= 0x04;
    let mut device = Shimmer3R::after(&p);
    device.owns_its_bytes = true;
    let out = p.write_configuration(&config, t0 + 10);
    let (_, _, message) = result(&run(&mut p, &mut device, out, t0 + 10));
    assert!(
        message.ends_with("; the device stored 1 byte(s) other than written"),
        "{}",
        message
    );
}

// --- Settings on the running device (C ABI 35) ---------------------------------------------------

/// The opcodes written to the device, in order.
fn opcodes(device: &Shimmer3R) -> Vec<u8> {
    device.requests.iter().map(|w| w[0]).collect()
}

#[test]
fn running_settings_send_the_setting_commands_and_leave_the_stored_configuration_alone() {
    let mut p = Traced::new("running_settings_written");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    device.requests.clear();
    let sensors = [held[3] ^ 0x40, held[4], held[5]];
    let divider = (32768.0 / corrected_sampling_rate(256.0)).round() as u16;
    let gsr = ((held[9] >> 1) & 0x07) ^ 1; // another range than the stored one
    let power = held[9] & 1 == 0; // the other power

    let out = p.write_running_settings(256.0, Some(sensors), Some(gsr), Some(power), t0 + 10);
    assert_eq!(p.state(), State::Configuring);
    assert_eq!(out.writes, vec![vec![0x05, divider as u8, (divider >> 8) as u8]]);
    let events = run(&mut p, &mut device, out, t0 + 10);

    // The driver's order: the rate, the GSR range, the expansion power, the sensors, then the
    // inquiry. No SET_INFOMEM: nothing is stored.
    assert_eq!(opcodes(&device), vec![0x05, 0x21, 0x5E, 0x08, 0x01]);
    assert_eq!(device.requests[3], vec![0x08, sensors[0], sensors[1], sensors[2]]);
    assert_eq!(device.config, held, "the stored configuration is as it was");
    assert!(events.iter().any(|e| matches!(e, Event::Initialised(_))));
    let (complete, rate, message) = result(&events);
    assert!(complete, "{}", message);
    assert_eq!(rate, 32768.0 / divider as f64, "the rate the inquiry reports");
    assert_eq!(
        message,
        "running settings: sampling rate 256 Hz, sensors ".to_string()
            + &format!("{:02X}{:02X}{:02X}", sensors[0], sensors[1], sensors[2])
            + &format!(
                ", GSR range {}, internal expansion power {}: 4 setting command(s) written and read back",
                gsr,
                if power { "on" } else { "off" }
            )
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().config, held, "the library's stored copy is untouched");
    assert_eq!(&p.model().running_config()[3..6], &sensors);
    assert_eq!(p.sampling_rate(), 32768.0 / divider as f64);
}

#[test]
fn a_setting_is_compared_with_what_the_device_runs_not_what_it_stores() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    let other = [held[3] ^ 0x40, held[4], held[5]];
    let own = [held[3], held[4], held[5]];

    let out = p.write_running_settings(0.0, Some(other), None, None, t0 + 10);
    run(&mut p, &mut device, out, t0 + 10);
    device.requests.clear();

    // Back to the stored sensors: they differ from what runs, so the command goes, though they are
    // the stored configuration's own.
    let out = p.write_running_settings(0.0, Some(own), None, None, t0 + 5_000);
    run(&mut p, &mut device, out, t0 + 5_000);
    assert_eq!(opcodes(&device), vec![0x08, 0x01]);
    assert_eq!(device.running.as_ref().unwrap()[3..6], own);

    // And the same again is already what runs: nothing is sent.
    device.requests.clear();
    let out = p.write_running_settings(0.0, Some(own), None, None, t0 + 10_000);
    assert!(out.writes.is_empty());
    let (complete, _, message) = result(&out.events);
    assert!(complete);
    assert_eq!(message, "running settings: sensors ".to_string() + &format!("{:02X}{:02X}{:02X}", own[0], own[1], own[2]) + ": already the device's; nothing written");
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_stored_configuration_write_takes_over_from_the_running_settings() {
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    let out = p.write_running_settings(0.0, Some([held[3] ^ 0x40, held[4], held[5]]), None, None, t0 + 10);
    run(&mut p, &mut device, out, t0 + 10);
    assert_ne!(p.model().running_config(), &held[..]);

    let (_, bytes) = java_bytes_for(&held, 256.0);
    let out = p.write_configuration(&bytes, t0 + 5_000);
    run(&mut p, &mut device, out, t0 + 5_000);
    assert_eq!(p.model().running_config(), &p.model().config[..], "what is stored now runs");
}

#[test]
fn writing_back_the_stored_bytes_undoes_a_running_setting() {
    // The device runs a setting the stored configuration does not have: writing the stored bytes
    // again must change the device back, not be taken for what the device already has.
    let mut p = Traced::untraced();
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    let out = p.write_running_settings(0.0, Some([held[3] ^ 0x40, held[4], held[5]]), None, None, t0 + 10);
    run(&mut p, &mut device, out, t0 + 10);
    assert_ne!(p.model().running_config(), &held[..]);
    let before = opcodes(&device).len();

    let out = p.write_configuration(&held, t0 + 5_000);
    run(&mut p, &mut device, out, t0 + 5_000);
    assert!(opcodes(&device).len() > before, "something was sent");
    assert_eq!(p.model().running_config(), &held[..], "the device runs the stored bytes again");
}

#[test]
fn a_device_that_logs_refuses_the_running_settings() {
    let mut p = Traced::new("running_settings_refused");
    let t0 = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let held = p.model().config.clone();
    let mut device = Shimmer3R::after(&p);
    device.logging = true;

    let out = p.write_running_settings(0.0, Some([held[3] ^ 0x40, held[4], held[5]]), None, None, t0 + 10);
    let events = run(&mut p, &mut device, out, t0 + 10);
    let (complete, _, message) = result(&events);
    assert!(!complete);
    assert!(message.contains("refused (NACK)"), "{}", message);
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.model().running_config(), &held[..], "nothing was taken");
}

#[test]
fn running_settings_are_for_ready_only() {
    let mut p = Traced::untraced();
    let out = p.write_running_settings(128.0, None, None, None, START_MS);
    assert_refused_in_state(&out, "write_running_settings", State::Disconnected);
    assert_eq!(p.state(), State::Disconnected);
}
