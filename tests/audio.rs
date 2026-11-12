//! A Shimmer3R's audio recording (DEV-99), as log-and-stream-common specifies it and its firmware
//! implements it (the Java driver has none of it):
//!
//! - configuration byte 233's rule on all 256 values (`Configuration/shimmer_audio_mode.c`, whose
//!   host test `Test/host/test_audio_mode.c` checks the same), its setting, and the firmware's
//!   check before a write (docs/SHIMMER3_CONFIGURATION_INFOMEM.md §8.5);
//! - status byte 1's audio bits and GET_AUDIO_STATUS (docs/SHIMMER3R_AUDIO.md §5), against a device
//!   scripted after the recorded Shimmer3R: one that answers, one that drops the command as
//!   firmware without audio does, and one whose version rules it out;
//! - the WAV and the fingerprint file, packed here as `Audio/shimmer_audio_file.c` packs them with
//!   the values its host test `Test/host/test_audio_file.c` uses (docs/SHIMMER3R_AUDIO.md §3);
//! - the `audio/` companion files and an SD header's byte 226.
//!
//! The protocol's runs are conformance traces, `audio_*`, and the files read are file records
//! traces, `file_records_audio_*`, which the C ABI (22) and every binding replay.
//!
//! Nothing here has run against a device: no release records audio yet.

mod common;

use common::*;
use shimmer_logandstream::audio::*;
use shimmer_logandstream::configure::Configuration;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::{DeviceStatus, LOGANDSTREAM, SHIMMER_3, SHIMMER_3R};
use shimmer_logandstream::protocol::{Event, Output, State, GET_STATUS_COMMAND};
use shimmer_logandstream::sd_data_file::SdDataFile;
use shimmer_logandstream::sd_transfer::{
    companion_kind_of, companion_path, data_path_for_companion, CompanionKind, COMPANION_KINDS,
};

const START_MS: u64 = 1790960000000;

// --- Configuration byte 233 ----------------------------------------------------------------------

#[test]
fn every_value_either_stands_with_bits_5_and_6_cleared_or_reads_as_off() {
    for raw in 0..=255u8 {
        let fixed = correct(raw);
        let valid = raw & 0x80 == 0 && raw & 0x0C == 0;
        // Bit 4, the sound level (DEV-1413), stands with the rest.
        assert_eq!(fixed, if valid { raw & 0x1F } else { 0 }, "0x{:02X}", raw);
        assert_eq!(fixed & 0xE0, 0);
        assert_eq!(correct(fixed), fixed, "correcting twice changes nothing");
        assert_eq!(mode(raw), fixed & 0x03);
        assert_eq!(gain_preset(raw), 0);
        let m = mode(raw);
        assert_eq!(records_fingerprint(raw), m == 1 || m == 2);
        assert_eq!(records_raw_audio(raw), m == 2 || m == 3);
    }
}

#[test]
fn erased_flash_a_zeroing_host_and_reserved_values_read_as_off() {
    assert_eq!(correct(0xFF), 0);
    assert_eq!(correct(0x00), 0);
    assert_eq!(correct(0x83), 0, "raw audio, bit 7 set");
    assert_eq!(correct(0x05), 0, "fingerprint, gain preset 1");
    assert_eq!(correct(0x0F), 0, "raw audio, gain preset 3");
    assert_eq!(correct(0x73), 0x13, "unused bits cleared, mode and sound level kept");
    assert_eq!(correct(0x63), 0x03, "unused bits cleared, the mode kept");
}

#[test]
fn a_mode_is_encoded_at_the_default_gain_and_nothing_outside_0_to_3() {
    assert_eq!([0, 1, 2, 3].map(encode), [0, 1, 2, 3]);
    assert_eq!(encode(4), 0);
    assert_eq!(encode(-1), 0);
}

#[test]
fn the_two_modes_that_keep_raw_audio_record_speech() {
    assert_eq!([0, 1, 2, 3].map(mode_records_speech), [false, false, true, true]);
    let values: Vec<i64> = AUDIO_MODE_OPTIONS.iter().map(|&(v, _)| v).collect();
    assert_eq!(values, [0, 1, 2, 3]);
    assert!(AUDIO_MODE_OPTIONS[2].1.contains("speech"));
    assert!(AUDIO_MODE_OPTIONS[3].1.contains("speech"));
    assert_eq!(describe_mode(MODE_FINGERPRINT_RAW), "Fingerprint + raw");
}

#[test]
fn audio_may_be_recorded_only_by_a_shimmer3r_on_logandstream_v1_01_025_or_later() {
    assert!(may_record_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 25)));
    assert!(may_record_audio(SHIMMER_3R, LOGANDSTREAM, (1, 2, 0)));
    assert!(!may_record_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 24)));
    assert!(!may_record_audio(SHIMMER_3R, 1, (1, 1, 25)), "not LogAndStream");
    assert!(!may_record_audio(SHIMMER_3, LOGANDSTREAM, (1, 1, 25)), "no microphone");
}

#[test]
fn audio_is_recorded_by_version_from_v1_01_026_the_first_release_with_it() {
    assert!(!records_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 24)));
    assert!(!records_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 25)), "the builds before it: ask");
    assert!(records_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 26)));
    assert!(records_audio(SHIMMER_3R, LOGANDSTREAM, (1, 1, 27)));
    assert!(records_audio(SHIMMER_3R, LOGANDSTREAM, (1, 2, 0)));
    assert!(!records_audio(SHIMMER_3R, 1, (1, 1, 26)), "not LogAndStream");
    assert!(!records_audio(SHIMMER_3, LOGANDSTREAM, (1, 1, 26)), "no microphone");
}

/// The recorded Shimmer3R's configuration, on firmware that records audio or not.
fn configuration(audio: bool) -> Configuration {
    let mut p = Traced::untraced();
    handshake_with(&mut p, session_on(SHIMMER3R_SESSION, (1, 1, 25)), START_MS);
    let mut c = Configuration::of(p.model()).expect("a configuration");
    c.set_audio(audio);
    c
}

fn keys(c: &Configuration) -> Vec<&'static str> {
    c.settings().iter().map(|s| s.key).collect()
}

/// The recorded Shimmer3R's configuration with byte 233 set to `b233`, on firmware that records
/// audio.
fn with_byte_233(b233: u8) -> Configuration {
    let c = configuration(true);
    let mut bytes = c.bytes().to_vec();
    bytes[AUDIO_MODE_BYTE] = b233;
    let mut c2 = Configuration::for_device(SHIMMER_3R, (1, 1, 25), c.device().expansion_board, &bytes)
        .expect("a configuration");
    c2.set_audio(true);
    c2
}

#[test]
fn byte_233s_setting_exists_only_where_a_shimmer3rs_firmware_records_audio() {
    let without = configuration(false);
    assert!(!without.audio());
    assert!(!keys(&without).contains(&"audio_mode"));
    assert_eq!(without.get("audio_mode"), None);
    let with = configuration(true);
    assert!(with.audio());
    let all = keys(&with);
    assert!(all.contains(&"audio_mode"));
    assert!(all.contains(&"sound_level"));
    let others: Vec<_> = all
        .iter()
        .filter(|&&k| k != "audio_mode" && k != "sound_level")
        .copied()
        .collect();
    assert_eq!(others, keys(&without));
    let mut without = without;
    assert!(without.set("audio_mode", 1).is_err());
    assert!(without.set("sound_level", 1).is_err());
    assert_eq!(without.get("sound_level"), None);

    // A Shimmer3 has no microphone: saying it records audio changes nothing.
    let mut p = Traced::untraced();
    handshake_with(&mut p, session_on(SHIMMER3_SESSION, (1, 1, 6)), START_MS);
    let mut s3 = Configuration::of(p.model()).expect("a configuration");
    s3.set_audio(true);
    assert!(!s3.audio());
    assert!(!keys(&s3).contains(&"audio_mode"));
    assert!(!keys(&s3).contains(&"sound_level"));
}

#[test]
fn a_byte_with_bit_7_or_a_reserved_gain_preset_reads_off_and_is_written_from_0() {
    let mut c = with_byte_233(0xFF);
    assert_eq!(c.get("audio_mode"), Some(0));
    c.set("audio_mode", 3).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x03);

    // Mode 2 with gain preset 1: the firmware reads the byte as off.
    let mut c = with_byte_233(0x06);
    assert_eq!(c.get("audio_mode"), Some(0));
    c.set("audio_mode", 1).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x01);

    // Unused bits do not turn the byte off.
    assert_eq!(with_byte_233(0x72).get("audio_mode"), Some(2));
    // An unedited configuration leaves the byte as it was.
    assert_eq!(with_byte_233(0x83).bytes()[AUDIO_MODE_BYTE], 0x83);
}

// --- Byte 233's bit 4: the sound level (DEV-1413) --------------------------------------------------

#[test]
fn bit_4_survives_the_firmwares_correction_and_bits_5_and_6_do_not() {
    assert_eq!(SOUND_LEVEL, 0x10);
    assert_eq!(correct(0x10), 0x10);
    assert_eq!(correct(0x12), 0x12);
    assert_eq!(correct(0x73), 0x13);
    assert_eq!(correct(0x60), 0x00);
    // Bit 7 or a reserved gain preset still turns the whole byte off, bit 4 with it.
    assert_eq!(correct(0x90), 0);
    assert_eq!(correct(0x14), 0);
    assert_eq!(correct(0xFF), 0);
}

#[test]
fn the_sound_level_is_independent_of_the_mode() {
    for m in 0..4i64 {
        let byte = with_sound_level(encode(m), true);
        assert_eq!(byte, 0x10 | m as u8);
        assert_eq!(mode(byte), m as u8);
        assert!(sound_level(byte));
        assert_eq!(with_sound_level(byte, false), m as u8);
        assert!(!sound_level(encode(m)));
    }
    // A mode that records speech still does with the sound level on.
    assert!(mode_records_speech(0x12));
    assert!(mode_records_speech(0x13));
    assert!(!mode_records_speech(0x11));
    assert!(!mode_records_speech(0x10));
    for raw in 0..=255u8 {
        assert_eq!(sound_level(raw), correct(raw) & 0x10 != 0, "0x{:02X}", raw);
        let on = with_sound_level(raw, true);
        let off = with_sound_level(raw, false);
        assert_eq!(on, correct(raw) | 0x10, "0x{:02X}", raw);
        assert_eq!(off, correct(raw) & !0x10, "0x{:02X}", raw);
        assert_eq!(mode(on), mode(raw));
        assert_eq!(mode(off), mode(raw));
    }
}

#[test]
fn the_byte_read_back_says_whether_a_unit_has_the_sound_level() {
    // 0x11: the fingerprint, and the sound level.
    let written = with_sound_level(encode(i64::from(MODE_FINGERPRINT)), true);
    assert_eq!(written, 0x11);
    // Firmware with the channel keeps bit 4; firmware before it clears it.
    assert_eq!(sound_level_supported_by_readback(written, 0x11), Some(true));
    assert_eq!(
        sound_level_supported_by_readback(written, 0x01),
        Some(false)
    );
    // Bit 4 not written: the byte read back says nothing about the channel.
    assert_eq!(sound_level_supported_by_readback(0x01, 0x01), None);
    // Nor does a byte the firmware reads as off.
    assert_eq!(sound_level_supported_by_readback(0x90, 0x00), None);
}

#[test]
fn the_sound_level_setting_round_trips_and_leaves_the_mode_alone() {
    let mut c = with_byte_233(0x02);
    assert_eq!(c.get("sound_level"), Some(0));
    c.set("sound_level", 1).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x12);
    assert_eq!(c.get("sound_level"), Some(1));
    assert_eq!(c.get("audio_mode"), Some(2));
    c.set("audio_mode", 1).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x11);
    c.set("sound_level", 0).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x01);
    assert!(c.set("sound_level", 2).is_err());

    // Erased flash reads off, and the bit is written over it from 0.
    let mut c = with_byte_233(0xFF);
    assert_eq!(c.get("sound_level"), Some(0));
    c.set("sound_level", 1).unwrap();
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x10);

    // An unedited configuration keeps it, and the firmware's check keeps it too.
    let mut c = with_byte_233(0x13);
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x13);
    assert_eq!(c.get("sound_level"), Some(1));
    assert!(c.apply_audio_mode_rules().is_empty());
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x13);
}

#[test]
fn a_mode_that_is_not_an_option_is_refused() {
    let mut c = configuration(true);
    assert!(c.set("audio_mode", 4).is_err());
}

#[test]
fn the_firmwares_check_corrects_the_byte_before_a_write() {
    let mut c = with_byte_233(0x7B); // mode 3, gain preset 2: off
    assert_eq!(c.apply_audio_mode_rules(), [AUDIO_MODE_BYTE]);
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0);
    let mut c = with_byte_233(0x73);
    assert_eq!(c.apply_audio_mode_rules(), [AUDIO_MODE_BYTE]);
    assert_eq!(c.bytes()[AUDIO_MODE_BYTE], 0x13);
    assert!(c.apply_audio_mode_rules().is_empty());
    // Not without audio.
    let mut c = configuration(false);
    let before = c.bytes().to_vec();
    assert!(c.apply_audio_mode_rules().is_empty());
    assert_eq!(c.bytes(), &before[..]);

    // On bytes alone: hardware without a microphone holds the byte at 0.
    let mut bytes = vec![0u8; 384];
    bytes[AUDIO_MODE_BYTE] = 0x03;
    assert_eq!(apply_audio_mode_rules(&mut bytes, false), [AUDIO_MODE_BYTE]);
    assert_eq!(bytes[AUDIO_MODE_BYTE], 0);
    assert!(apply_audio_mode_rules(&mut [0u8; 100], true).is_empty());
}

// --- Status byte 1 -------------------------------------------------------------------------------

#[test]
fn status_byte_1_is_read_bit_by_bit_usb_then_audio_recording_and_fault() {
    // A unit recording audio on battery sends 0x02 in byte 1: USB is bit 0 alone.
    let s = DeviceStatus::from_bytes(&[0x0A, 0x02]);
    assert_eq!(
        (s.usb_plugged_in, s.audio_recording, s.audio_fault),
        (Some(false), Some(true), Some(false))
    );
    let s = DeviceStatus::from_bytes(&[0x00, 0x05]);
    assert_eq!(
        (s.usb_plugged_in, s.audio_recording, s.audio_fault),
        (Some(true), Some(false), Some(true))
    );
    let s = DeviceStatus::from_bytes(&[0x21]);
    assert_eq!((s.audio_recording, s.audio_fault), (None, None));
    // As the C ABI gives them: after USB, audio recording and audio fault, -1 without the byte.
    assert_eq!(
        DeviceStatus::from_bytes(&[0x0A, 0x02]).values()[8..],
        [0.0, 1.0, 0.0]
    );
    assert_eq!(
        DeviceStatus::from_bytes(&[0x00, 0x05]).values()[8..],
        [1.0, 0.0, 1.0]
    );
    assert_eq!(
        DeviceStatus::from_bytes(&[0x21]).values()[8..],
        [-1.0, -1.0, -1.0]
    );
    assert_eq!(DeviceStatus::from_bytes(&[0x21]).values().len(), 11);
}

// --- GET_AUDIO_STATUS ----------------------------------------------------------------------------

/// The status payload of a unit four minutes into a raw audio and fingerprint session.
const STATUS: [u8; 32] = [
    1, // version
    2, // mode: fingerprint and raw
    STATE_RECORDING,
    FAULT_OVERRUN,
    0xF0, 0x00, 0x00, 0x00, // 240 s
    0x00, 0x00, 0x01, 0x00, // 65536 silence samples
    0x8C, 0x00, // 140 escape drains
    0x00, 0x00, // no write errors
    0x0E, 0x01, 0x00, 0x00, // 270 ADF errors
    0x0A, 0x01, 0x00, 0x00, // 266 of them saturation
    0x3B, 0x00, 0x00, 0x00, // 59 chunks
    0x03, 0x00, 0x00, 0x00, // 3 skipped
];

const DECODED: AudioStatus = AudioStatus {
    version: 1,
    mode: 2,
    state: STATE_RECORDING,
    fault: FAULT_OVERRUN,
    seconds: 240,
    silence_samples: 65536,
    escape_drains: 140,
    write_errors: 0,
    adf_errors: 270,
    adf_saturation: 266,
    fingerprint_chunks: 59,
    fingerprint_chunks_skipped: 3,
};

#[test]
fn the_status_is_read() {
    assert_eq!(AudioStatus::parse(&STATUS), Some(DECODED));
    assert_eq!(AudioStatus::parse(&STATUS[..31]), None);
    let mut longer = STATUS.to_vec();
    longer.push(0xAA);
    assert_eq!(AudioStatus::parse(&longer), Some(DECODED), "a later version's extra bytes");
    assert!(DECODED.summary().contains("240 s"));
    // As the C ABI gives them, in the struct's order.
    assert_eq!(
        DECODED.values(),
        [1.0, 2.0, 2.0, 4.0, 240.0, 65536.0, 140.0, 0.0, 270.0, 266.0, 59.0, 3.0]
    );
    assert!(is_fault_fatal(FAULT_WRITE) && !is_fault_fatal(FAULT_OVERRUN) && !is_fault_fatal(FAULT_FP_BEHIND));
    assert_eq!(describe_state(STATE_FAULT), "Stopped by a fault");
}

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// The recorded Shimmer3R after its handshake, with audio or without: firmware without it drops
/// 0xBC and answers nothing.
struct Device {
    recorded: SessionResponder,
    audio: bool,
    asked: usize,
}

impl Device {
    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        match w[0] {
            GET_AUDIO_STATUS_COMMAND => {
                self.asked += 1;
                if !self.audio {
                    return Vec::new();
                }
                let mut reply = vec![0xFF, AUDIO_STATUS_RESPONSE];
                reply.extend(STATUS);
                vec![framed(reply)]
            }
            GET_STATUS_COMMAND => vec![framed(vec![0xFF, 0x8A, 0x71, 0x24, 0x00])],
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().map(|e| e.data).collect(),
                None => panic!("nothing scripted for {:02X?}", w),
            },
        }
    }
}

/// The recorded Shimmer3R on `version`, READY, and the time; the run recorded as the conformance
/// trace `name` (none if it is empty).
fn ready(name: &str, version: (u8, u8, u8), audio: bool) -> (Traced, u64, Device) {
    let entries = session_on(SHIMMER3R_SESSION, version);
    let mut p = Traced::new(name);
    let t = handshake_with(&mut p, entries.clone(), START_MS);
    let device = Device {
        recorded: SessionResponder::new(entries),
        audio,
        asked: 0,
    };
    (p, t, device)
}

/// Every write and event from `out` on, the device answering each write 20 ms after it, until
/// nothing is left to answer and `done` holds for an event; and the time then.
fn run(
    p: &mut Traced,
    device: &mut Device,
    out: Output,
    start: u64,
    done: impl Fn(&Event) -> bool,
) -> (Vec<Vec<u8>>, Vec<Event>, u64) {
    let mut writes = out.writes.clone();
    let mut events = out.events;
    let mut pending: Vec<(u64, Vec<u8>)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !events.iter().any(&done) {
        assert!(t < start + 10_000, "the call did not finish: {:?}", events);
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let mut out = Output::default();
                for (i, chunk) in device.answer(&w).into_iter().enumerate() {
                    let o = p.receive(&chunk, t + i as u64);
                    out.writes.extend(o.writes);
                    out.events.extend(o.events);
                }
                out
            }
            _ => {
                t = deadline.expect("a deadline while the call is unfinished");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        writes.extend(out.writes);
        events.extend(out.events);
    }
    (writes, events, t)
}

fn is_support(e: &Event) -> bool {
    matches!(e, Event::AudioSupport { .. })
}

/// The one audio support result: the answer, and its message.
fn support(events: &[Event]) -> (Option<bool>, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::AudioSupport { supported, message } => Some((*supported, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn failed_or_error(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Error(_)))
}

#[test]
fn the_probe_finds_audio_when_the_unit_answers() {
    let (mut p, t, mut device) = ready("audio_probe_answered", (1, 1, 25), true);
    assert_eq!(p.audio_query(t), None);
    // Before the device has said so, its configuration has none of byte 233's settings, and the
    // firmware's checks on bytes about to be written leave the byte alone: only the TCXO goes.
    let c = Configuration::of(p.model()).unwrap();
    assert!(!c.audio());
    assert!(!keys(&c).contains(&"audio_mode"));
    let mut bytes = c.bytes().to_vec();
    bytes[AUDIO_MODE_BYTE] = 0x73; // raw audio and the sound level, with bits 5 and 6
    bytes[232] = 0x7C;
    bytes[218] |= 0x10; // the TCXO
    let (changed, after) = p.firmware_rules(&bytes, t).unwrap();
    assert_eq!(changed, 1);
    assert_eq!((after[AUDIO_MODE_BYTE], after[218] & 0x10), (0x73, 0));

    let out = p.probe_audio(t);
    assert_eq!(out.writes, [vec![GET_AUDIO_STATUS_COMMAND]]);
    let (_, events, t) = run(&mut p, &mut device, out, t, is_support);
    let (supported, message) = support(&events);
    assert_eq!(supported, Some(true), "{}", message);
    assert_eq!(p.audio_query(t + 1), Some(true));
    assert_eq!(device.asked, 1);
    assert_eq!(p.state(), State::Ready);
    assert!(!failed_or_error(&events), "{:?}", events);
    // A connected device's configuration now has byte 233's settings.
    let c = Configuration::of(p.model()).unwrap();
    assert!(c.audio());
    assert!(keys(&c).contains(&"audio_mode"));
    assert!(keys(&c).contains(&"sound_level"));
    // And the firmware's check is made for it: byte 233 corrected, the TCXO cleared, and byte
    // 232 left, the device not having said it has the event channel.
    let (changed, after) = p.firmware_rules(&bytes, t + 2).unwrap();
    assert_eq!(changed, 2);
    assert_eq!(
        (after[AUDIO_MODE_BYTE], after[232], after[218] & 0x10),
        (0x13, 0x7C, 0)
    );
}

/// The status a unit pushes when its recorder starts and when its session's audio has failed:
/// status byte 1's bits 1 and 2, the STATUS event's two values after USB.
#[test]
fn a_status_pushed_or_read_carries_the_audio_bits() {
    let (mut p, t, mut device) = ready("audio_status_pushed_with_its_bits", (1, 1, 26), true);
    let out = p.probe_audio(t);
    assert_eq!(support(&out.events).0, Some(true));
    let audio_values = |events: &[Event]| -> Vec<Vec<f64>> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Status(s) => Some(s.values()[8..].to_vec()),
                _ => None,
            })
            .collect()
    };
    // Logging on battery, the recorder running.
    let out = p.receive(&framed(vec![0xFF, 0x8A, 0x71, 0x2C, 0x02]), t + 100);
    assert_eq!(audio_values(&out.events), [[0.0, 1.0, 0.0]]);
    // Logging stopped and USB plugged in, the session's audio degraded: the fault stays.
    let out = p.receive(&framed(vec![0xFF, 0x8A, 0x71, 0x24, 0x05]), t + 200);
    assert_eq!(audio_values(&out.events), [[1.0, 0.0, 1.0]]);
    // A read, answered with neither.
    let out = p.read_status(t + 300);
    let is_status = |e: &Event| matches!(e, Event::Status(_));
    let (_, events, _) = run(&mut p, &mut device, out, t + 300, is_status);
    assert_eq!(audio_values(&events), [[0.0, 0.0, 0.0]]);
    assert!(!failed_or_error(&events), "{:?}", events);
}

#[test]
fn firmware_older_than_the_builds_with_audio_is_never_asked() {
    let (mut p, t, device) = ready("audio_not_asked_v1_01_024", (1, 1, 24), true);
    assert_eq!(p.audio_query(t), None);
    let out = p.probe_audio(t);
    assert!(out.writes.is_empty(), "{:?}", out.writes);
    let (supported, message) = support(&out.events);
    assert_eq!(supported, Some(false));
    assert!(message.contains("not asked"), "{}", message);
    assert_eq!(p.audio_query(t), Some(false));
    assert_eq!(device.asked, 0);
    // So its status is not asked for either.
    let out = p.read_audio_status(t);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(_)]));
}

#[test]
fn the_first_release_with_audio_is_not_asked_and_has_it() {
    let (mut p, t, device) = ready("audio_not_asked_v1_01_026", (1, 1, 26), true);
    assert_eq!(p.audio_query(t), None);
    let out = p.probe_audio(t);
    assert!(out.writes.is_empty(), "{:?}", out.writes);
    let (supported, message) = support(&out.events);
    assert_eq!(supported, Some(true), "{}", message);
    assert!(message.contains("not asked"), "{}", message);
    assert!(message.contains("v1.01.026"), "{}", message);
    assert_eq!(p.audio_query(t), Some(true));
    assert_eq!(device.asked, 0);
    assert_eq!(p.state(), State::Ready);
    // A connected device's configuration has byte 233's setting, as after a probe answered.
    let c = Configuration::of(p.model()).unwrap();
    assert!(c.audio());
    assert!(keys(&c).contains(&"audio_mode"));
}

#[test]
fn silence_says_the_firmware_does_not_record_audio_and_the_link_carries_on() {
    let (mut p, t, mut device) = ready("audio_probe_unanswered", (1, 1, 25), false);
    let out = p.probe_audio(t);
    let (_, events, t) = run(&mut p, &mut device, out, t, is_support);
    let (supported, message) = support(&events);
    assert_eq!(supported, Some(false));
    assert!(message.contains("does not record audio"), "{}", message);
    assert!(message.contains(&AUDIO_PROBE_TIMEOUT_MS.to_string()), "{}", message);
    assert_eq!(p.audio_query(t), Some(false));
    assert_eq!(p.state(), State::Ready);
    assert!(!failed_or_error(&events), "{:?}", events);
    // So its status is not asked for, and the link still answers what is.
    let out = p.read_audio_status(t);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(why)] if why.contains("does not record audio")));
    assert_eq!(device.asked, 1);
    let out = p.read_status(t + 10);
    let is_status = |e: &Event| matches!(e, Event::Status(_));
    let (_, events, _) = run(&mut p, &mut device, out, t + 10, is_status);
    assert!(!failed_or_error(&events), "{:?}", events);
    assert_eq!(p.state(), State::Ready);
}

use shimmer_logandstream::protocol::AUDIO_PROBE_TIMEOUT_MS;

#[test]
fn the_status_is_asked_for_only_once_the_device_has_said_it_records_audio() {
    let (mut p, t, mut device) = ready("audio_status_read", (1, 1, 25), true);
    let out = p.read_audio_status(t);
    assert!(out.writes.is_empty());
    assert!(matches!(&out.events[..], [Event::Discarded(why)] if why.contains("probe_audio")));

    let out = p.probe_audio(t);
    let (_, _, t) = run(&mut p, &mut device, out, t, is_support);
    let out = p.read_audio_status(t);
    assert_eq!(out.writes, [vec![GET_AUDIO_STATUS_COMMAND]]);
    let is_status = |e: &Event| matches!(e, Event::AudioStatus(_));
    let (_, events, _) = run(&mut p, &mut device, out, t, is_status);
    let status = events
        .iter()
        .find_map(|e| match e {
            Event::AudioStatus(s) => Some(*s),
            _ => None,
        })
        .unwrap();
    assert_eq!(status, DECODED);
    assert!(!failed_or_error(&events), "{:?}", events);
}

#[test]
fn a_probe_cut_short_by_a_lost_link_ends_unanswered() {
    let (mut p, t, _) = ready("audio_probe_link_lost", (1, 1, 25), false);
    let out = p.probe_audio(t);
    assert_eq!(out.writes, [vec![GET_AUDIO_STATUS_COMMAND]]);
    let out = p.link_lost("gone", t + 10);
    let (supported, message) = support(&out.events);
    assert_eq!(supported, None);
    assert!(message.contains("link was lost"), "{}", message);
    assert_eq!(p.audio_query(t + 11), None);
}

#[test]
fn the_calls_are_taken_only_from_ready() {
    let runs = [
        ("audio_probe_out_of_place", false),
        ("audio_status_read_out_of_place", true),
    ];
    for (name, read) in runs {
        let (mut p, t, _) = ready(name, (1, 1, 25), true);
        p.start_streaming(t);
        p.receive(&framed(vec![0xFF]), t + 20);
        let out = if read { p.read_audio_status(t + 30) } else { p.probe_audio(t + 30) };
        assert!(out.writes.is_empty());
        assert_eq!(p.state(), State::Failed);
    }
}

// --- The files -----------------------------------------------------------------------------------

/// `ShimAudioFileInfo`, with the values of the firmware host test's `sample()`.
#[derive(Clone)]
struct Info {
    hw_id: u8,
    mode: u8,
    open_reason: u8,
    file_index: u16,
    data_file_ts: u64,
    config_time: u32,
    fw_id: u16,
    fw_major: u16,
    fw_minor: u8,
    fw_internal: u8,
    mac: [u8; 6],
    first_sample_ticks: u64,
    decimation: u32,
    gain: i32,
    closed: u8,
    fault: u8,
    samples: u32,
    last_sample_ticks: u64,
    silence_samples: u32,
    escape_drains: u16,
    write_errors: u16,
    adf_error_events: u32,
    adf_saturation: u32,
    adf_overflow: u32,
}

fn sample() -> Info {
    Info {
        hw_id: 10,
        mode: 3,
        open_reason: 1,
        file_index: 0x0102,
        data_file_ts: 0x0123_4567_89AB_CDEF,
        config_time: 0x1122_3344,
        fw_id: 3,
        fw_major: 1,
        fw_minor: 1,
        fw_internal: 26,
        mac: [0xCF, 0x9B, 0x9E, 0x36, 0x15, 0xBC],
        first_sample_ticks: 0x0000_3569_D5D3_0000,
        decimation: 24,
        gain: -8,
        closed: 1,
        fault: 4,
        samples: 57_600_000, // an hour
        last_sample_ticks: 0x0000_3569_E1D3_0000,
        silence_samples: 2048,
        escape_drains: 3,
        write_errors: 5,
        adf_error_events: 700,
        adf_saturation: 650,
        adf_overflow: 1,
    }
}

fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out[at..at + bytes.len()].copy_from_slice(bytes);
}

/// `packIdentity` and `packSessionSummary`.
fn pack_identity(out: &mut [u8], i: &Info) {
    put(out, 44, b"SAUD");
    out[48] = 1;
    out[49] = i.hw_id;
    out[50] = i.mode;
    out[51] = i.open_reason;
    put(out, 52, &i.file_index.to_le_bytes());
    put(out, 56, &i.data_file_ts.to_le_bytes());
    put(out, 64, &i.config_time.to_le_bytes());
    put(out, 68, &i.fw_id.to_le_bytes());
    put(out, 70, &i.fw_major.to_le_bytes());
    out[72] = i.fw_minor;
    out[73] = i.fw_internal;
    put(out, 74, &i.mac);
    put(out, 80, &i.first_sample_ticks.to_le_bytes());
    put(out, 88, &i.decimation.to_le_bytes());
    put(out, 92, &i.gain.to_le_bytes());
    out[96] = i.closed;
    out[97] = i.fault;
    put(out, 116, &i.escape_drains.to_le_bytes());
    put(out, 118, &i.write_errors.to_le_bytes());
    put(out, 120, &i.adf_error_events.to_le_bytes());
    put(out, 124, &i.adf_saturation.to_le_bytes());
    put(out, 128, &i.adf_overflow.to_le_bytes());
}

/// `ShimAudioFile_packHeader`.
fn wav_header(i: &Info) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    let data_bytes = i.samples.wrapping_mul(2);
    put(&mut out, 0, b"RIFF");
    put(&mut out, 4, &(512 - 8 + data_bytes).to_le_bytes());
    put(&mut out, 8, b"WAVE");
    put(&mut out, 12, b"fmt ");
    put(&mut out, 16, &16u32.to_le_bytes());
    put(&mut out, 20, &1u16.to_le_bytes());
    put(&mut out, 22, &1u16.to_le_bytes());
    put(&mut out, 24, &16000u32.to_le_bytes());
    put(&mut out, 28, &32000u32.to_le_bytes());
    put(&mut out, 32, &2u16.to_le_bytes());
    put(&mut out, 34, &16u16.to_le_bytes());
    put(&mut out, 36, b"shim");
    put(&mut out, 40, &(504u32 - 36 - 8).to_le_bytes());
    pack_identity(&mut out, i);
    put(&mut out, 100, &i.samples.to_le_bytes());
    put(&mut out, 104, &i.last_sample_ticks.to_le_bytes());
    put(&mut out, 112, &i.silence_samples.to_le_bytes());
    put(&mut out, 504, b"data");
    put(&mut out, 508, &data_bytes.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpHeader`: chunks, last chunk's ticks, records, chunks skipped.
fn fp_header(i: &Info, chunks: u32, last_chunk_ticks: u64, records: u32, skipped: u32) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    put(&mut out, 0, b"SAFP");
    for (at, v) in [(4, 1u16), (6, 512), (8, 16000), (10, 256), (12, 16), (14, 4)] {
        put(&mut out, at, &v.to_le_bytes());
    }
    put(&mut out, 16, &80000u32.to_le_bytes());
    put(&mut out, 20, &64000u32.to_le_bytes());
    pack_identity(&mut out, i);
    put(&mut out, 100, &chunks.to_le_bytes());
    put(&mut out, 104, &last_chunk_ticks.to_le_bytes());
    put(&mut out, 112, &records.to_le_bytes());
    put(&mut out, 132, &skipped.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpChunkHeader`.
fn chunk_header(chunk: u32, start_ticks: u64, records: u16) -> Vec<u8> {
    let mut out = 0x4843u16.to_le_bytes().to_vec();
    out.extend(records.to_le_bytes());
    out.extend(chunk.to_le_bytes());
    out.extend(start_ticks.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpRecord`.
fn record(t1: u16, f1: u8, f2: u8, dt: u8) -> Vec<u8> {
    assert!(t1 <= 0x1FF && dt <= 0x3F);
    let df = (i32::from(f2) - i32::from(f1)) as u32 & 0x3F;
    (u32::from(t1) | u32::from(dt) << 9 | df << 15 | u32::from(f1 & 0x7F) << 21)
        .to_le_bytes()
        .to_vec()
}

/// audfprint's hash, as `audio_fingerprint.h` `af_hash` builds it.
fn audfprint_hash(f1: u8, f2: u8, dt: u8) -> u32 {
    u32::from(f1 & 0x7F) << 25 | ((i32::from(f2) - i32::from(f1)) as u32 & 0x3F) << 19 | u32::from(dt)
}

#[test]
fn a_wavs_header_is_read_at_the_offsets_the_firmware_writes() {
    let h = AudioWavHeader::parse(&wav_header(&sample())).unwrap();
    let id = &h.identity;
    assert_eq!((id.format_version, id.hardware_version, id.mode, id.opened_for), (1, 10, 3, 1));
    assert_eq!(id.file_number, 0x0102);
    assert_eq!(id.data_file_ticks, 0x0123_4567_89AB_CDEF);
    assert_eq!(id.config_time, 0x1122_3344);
    assert_eq!((id.firmware_identifier, id.firmware_version), (3, (1, 1, 26)));
    assert_eq!(id.mac, "CF9B9E3615BC");
    assert_eq!((id.decimation, id.gain), (24, -8));
    assert!(id.closed);
    assert_eq!(id.fault, 4);
    assert_eq!((id.escape_drains, id.write_errors), (3, 5));
    assert_eq!((id.adf_errors, id.adf_saturation, id.adf_overflow), (700, 650, 1));
    assert_eq!(h.data_offset, 512);
    assert_eq!(h.samples_in_header, 57_600_000);
    assert_eq!(h.data_bytes_in_header, 115_200_000);
    assert_eq!(h.samples, Some(57_600_000));
    assert_eq!(h.first_sample_ticks, 0x0000_3569_D5D3_0000);
    assert_eq!(h.last_sample_ticks, 0x0000_3569_E1D3_0000);
    assert_eq!(h.silence_samples, 2048);
}

#[test]
fn a_wav_cut_short_has_its_sample_count_from_its_length_not_its_header() {
    let info = Info {
        closed: 0,
        samples: 0,
        last_sample_ticks: 0,
        ..sample()
    };
    let mut file = wav_header(&info);
    file.extend(vec![0u8; 2 * 1000 + 1]);
    let h = AudioWavHeader::parse(&file).unwrap();
    assert!(!h.identity.closed);
    assert_eq!(h.samples_in_header, 0);
    assert_eq!(h.samples, Some(1000));
    // Given only the header, a cut-short file's length is unknown.
    assert_eq!(AudioWavHeader::parse(&wav_header(&info)).unwrap().samples, None);
}

#[test]
fn what_is_not_a_shimmer_audio_wav_is_refused() {
    let mut plain = wav_header(&sample());
    put(&mut plain, 36, b"LIST");
    assert!(AudioWavHeader::parse(&plain).unwrap_err().contains("shim"));
    assert!(AudioWavHeader::parse(&[0u8; 512]).unwrap_err().contains("RIFF"));
    assert!(AudioWavHeader::parse(&[0u8; 100]).unwrap_err().contains("512"));
    let mut future = wav_header(&sample());
    future[48] = 2;
    assert!(AudioWavHeader::parse(&future).unwrap_err().contains("version 2"));
}

#[test]
fn samples_are_placed_between_the_first_and_last_clocks_not_at_n_over_16000_s() {
    // 16001 samples a nominal second apart at the audio clock, measured 32769 ticks.
    let (first, last) = (1000, 1000 + 32769);
    assert_eq!(sample_ticks(first, last, 0, 16001), Some(1000.0));
    assert_eq!(sample_ticks(first, last, 16000, 16001), Some(1000.0 + 32769.0));
    assert_eq!(sample_ticks(first, last, 8000, 16001), Some(1000.0 + 32769.0 / 2.0));
    assert_eq!(sample_ticks(5, 0, 1, 10), None);
    assert_eq!(sample_ticks(first, last, 0, 1), None);
}

#[test]
fn a_fingerprint_files_header_is_read_its_identity_the_wavs() {
    let info = Info { mode: 1, ..sample() };
    let h = AudioFingerprintHeader::parse(&fp_header(&info, 899, 0x0000_3569_E1D2_0000, 1_234_567, 7))
        .unwrap();
    assert_eq!((h.layout_version, h.header_length, h.sample_rate_hz, h.frame_hop_samples), (1, 512, 16000, 256));
    assert_eq!((h.chunk_header_length, h.record_length), (16, 4));
    assert_eq!((h.chunk_samples, h.chunk_hop_samples), (80000, 64000));
    assert_eq!(h.identity.mode, 1);
    assert_eq!(h.identity.file_number, 0x0102);
    assert_eq!(h.identity.data_file_ticks, 0x0123_4567_89AB_CDEF);
    assert_eq!(h.first_chunk_ticks, 0x0000_3569_D5D3_0000);
    assert!(h.identity.closed);
    assert_eq!(h.identity.fault, 4);
    assert_eq!((h.chunks, h.last_chunk_ticks, h.records), (899, 0x0000_3569_E1D2_0000, 1_234_567));
    assert_eq!((h.identity.escape_drains, h.identity.write_errors), (3, 5));
    assert_eq!((h.identity.adf_errors, h.identity.adf_saturation, h.identity.adf_overflow), (700, 650, 1));
    assert_eq!(h.chunks_skipped, 7);
    // Bytes 44-95 are the WAV's, byte for byte.
    let wav = AudioWavHeader::parse(&wav_header(&info)).unwrap();
    assert_eq!(h.identity, wav.identity);
}

#[test]
fn a_record_is_audfprints_hash_and_its_frame() {
    let raw = u32::from_le_bytes(record(312, 200, 180, 62).try_into().unwrap());
    let r = FingerprintRecord::from_raw(raw);
    assert_eq!((r.t1, r.dt, r.df, r.f1), (312, 62, ((180i32 - 200) & 63) as u8, 200 & 127));
    assert_eq!(r.hash, audfprint_hash(200, 180, 62));
    let rising = FingerprintRecord::from_raw(u32::from_le_bytes(record(0, 3, 40, 2).try_into().unwrap()));
    assert_eq!(rising.hash, audfprint_hash(3, 40, 2));
}

#[test]
fn the_chunks_are_walked_and_a_skipped_one_leaves_a_gap_in_their_numbers() {
    let mut file = fp_header(&sample(), 2, 0, 3, 0);
    file.extend(chunk_header(0, 100_000, 2));
    file.extend(record(1, 10, 12, 3));
    file.extend(record(2, 20, 25, 4));
    file.extend(chunk_header(2, 100_000 + 2 * 131_072, 1));
    file.extend(record(300, 30, 31, 5));
    let f = AudioFingerprintFile::parse(&file).unwrap();
    let got: Vec<_> = f.chunks.iter().map(|c| (c.index, c.start_ticks, c.records.len())).collect();
    assert_eq!(got, [(0, 100_000, 2), (2, 362_144, 1)]);
    assert_eq!(f.chunks[1].records[0].hash, audfprint_hash(30, 31, 5));
    assert!(!f.last_chunk_truncated);
    assert_eq!(f.trailing_bytes, 0);
    // t1 300 frames of 256 samples at 16 kHz is 4.8 s, 157286.4 ticks.
    let ticks = f.chunks[1].record_ticks(&f.chunks[1].records[0]);
    assert!((ticks - (362_144.0 + 157_286.4)).abs() < 1e-6, "{}", ticks);
}

#[test]
fn a_last_chunk_cut_short_is_flagged_and_the_walk_stops_at_what_is_not_a_chunk() {
    let info = Info { closed: 0, ..sample() };
    let mut cut = fp_header(&info, 0, 0, 0, 0);
    cut.extend(chunk_header(0, 5, 1));
    cut.extend(record(1, 1, 2, 3));
    cut.extend(chunk_header(1, 6, 3));
    cut.extend(record(1, 1, 2, 3));
    cut.extend([0xAA, 0xBB]);
    let f = AudioFingerprintFile::parse(&cut).unwrap();
    assert!(!f.header.identity.closed);
    let got: Vec<_> = f.chunks.iter().map(|c| (c.declared_records, c.records.len())).collect();
    assert_eq!(got, [(1, 1), (3, 1)]);
    assert!(f.last_chunk_truncated);

    let mut junk = fp_header(&sample(), 899, 0, 0, 7);
    junk.extend([0u8; 20]);
    let j = AudioFingerprintFile::parse(&junk).unwrap();
    assert!(j.chunks.is_empty());
    assert_eq!(j.trailing_bytes, 20);
}

#[test]
fn what_is_not_a_fingerprint_file_is_refused() {
    assert!(AudioFingerprintHeader::parse(&wav_header(&sample())).unwrap_err().contains("SAFP"));
    let mut later = fp_header(&sample(), 899, 0, 0, 7);
    later[4] = 2;
    assert!(AudioFingerprintHeader::parse(&later).unwrap_err().contains("version 2"));
    let short = fp_header(&sample(), 899, 0, 0, 7);
    assert!(AudioFingerprintHeader::parse(&short[..300]).unwrap_err().contains("cut short"));
    assert_eq!(FILE_HEADER_LENGTH, 512);
}

fn keys_of(record: &shimmer_logandstream::verisense::fields::Record) -> Vec<&'static str> {
    record.iter().map(|(key, _)| *key).collect()
}

const IDENTITY_KEYS: [&str; 21] = [
    "format_version",
    "hardware_version",
    "mode",
    "opened_for",
    "file_number",
    "data_file_ticks",
    "config_time",
    "firmware_identifier",
    "firmware_major",
    "firmware_minor",
    "firmware_internal",
    "mac",
    "decimation",
    "gain",
    "closed",
    "fault",
    "escape_drains",
    "write_errors",
    "adf_errors",
    "adf_saturation",
    "adf_overflow",
];

/// WAV headers as the C ABI gives them, a file records trace: one closed, one cut short (from its
/// header alone, with the file's length, and with the file's bytes), and each that is refused.
#[test]
fn wav_headers_are_read_into_a_record_of_named_fields() {
    use shimmer_logandstream::verisense::fields::Value;
    let mut files = TracedFileRecords::new("file_records_audio_wav_headers");

    let closed = files.audio_wav_header(&wav_header(&sample()), 0).unwrap();
    assert_eq!(closed.samples, Some(57_600_000));
    let fields = closed.fields();
    let mut keys = IDENTITY_KEYS.to_vec();
    keys.extend([
        "data_offset",
        "samples_in_header",
        "data_bytes_in_header",
        "samples",
        "first_sample_ticks",
        "last_sample_ticks",
        "silence_samples",
    ]);
    assert_eq!(keys_of(&fields), keys);
    assert_eq!(fields[11].1, Value::Text("CF9B9E3615BC".into()));
    assert_eq!(fields[13].1, Value::Number(-8.0), "the gain is signed");
    assert_eq!(fields[24].1, Value::Number(57_600_000.0));

    let info = Info {
        closed: 0,
        samples: 0,
        last_sample_ticks: 0,
        ..sample()
    };
    let cut = wav_header(&info);
    // Its header alone: how many samples it holds is not known, and the field is not there.
    let alone = files.audio_wav_header(&cut, 0).unwrap();
    assert_eq!(alone.samples, None);
    assert!(!keys_of(&alone.fields()).contains(&"samples"));
    // With the file's length, as a host reads a large file: 1000 samples and a byte left over.
    let by_length = files.audio_wav_header(&cut, 512 + 2 * 1000 + 1).unwrap();
    assert_eq!(by_length.samples, Some(1000));
    // A file that is its header and nothing more holds none.
    assert_eq!(files.audio_wav_header(&cut, 512).unwrap().samples, Some(0));
    // With the file's own bytes and no length given: from the bytes.
    let mut file = cut.clone();
    file.extend(vec![0u8; 2 * 20 + 1]);
    let whole = files.audio_wav_header(&file, 0).unwrap();
    assert_eq!(whole.samples, Some(20));
    assert_eq!(whole, AudioWavHeader::parse(&file).unwrap());
    // A closed file keeps its header's count whatever length is given.
    let h = files
        .audio_wav_header(&wav_header(&sample()), 1000)
        .unwrap();
    assert_eq!(h.samples, Some(57_600_000));

    // Refused: another chunk where `shim` goes, no RIFF header, too short, a later version.
    let mut plain = wav_header(&sample());
    put(&mut plain, 36, b"LIST");
    assert!(files
        .audio_wav_header(&plain, 0)
        .unwrap_err()
        .contains("shim"));
    assert!(files
        .audio_wav_header(&[0u8; 512], 0)
        .unwrap_err()
        .contains("RIFF"));
    assert!(files
        .audio_wav_header(&[0u8; 100], 0)
        .unwrap_err()
        .contains("512"));
    let mut future = wav_header(&sample());
    future[48] = 2;
    assert!(files
        .audio_wav_header(&future, 0)
        .unwrap_err()
        .contains("version 2"));
    assert!(files.audio_wav_header(&[], 0).is_err());
}

/// Fingerprint files as the C ABI gives them, a file records trace: one whole, one whose last
/// chunk is cut short, one with bytes after its header that are no chunk, and each refused.
#[test]
fn fingerprint_files_are_read_into_records_of_named_fields() {
    use shimmer_logandstream::verisense::fields::Value;
    let mut files = TracedFileRecords::new("file_records_audio_fingerprint_files");

    let info = Info {
        mode: 1,
        ..sample()
    };
    let mut file = fp_header(&info, 2, 100_000 + 2 * 131_072, 3, 1);
    file.extend(chunk_header(0, 100_000, 2));
    file.extend(record(1, 10, 12, 3));
    file.extend(record(2, 20, 25, 4));
    file.extend(chunk_header(2, 100_000 + 2 * 131_072, 1));
    file.extend(record(300, 30, 31, 5));
    let whole = files.audio_fingerprint_file(&file).unwrap();
    let records = whole.fields();
    assert_eq!(
        records.len(),
        1 + 2 + 3,
        "the header, two chunks and three landmarks"
    );
    let mut keys = IDENTITY_KEYS.to_vec();
    keys.extend([
        "layout_version",
        "header_length",
        "sample_rate_hz",
        "frame_hop_samples",
        "chunk_header_length",
        "record_length",
        "chunk_samples",
        "chunk_hop_samples",
        "first_chunk_ticks",
        "chunks",
        "last_chunk_ticks",
        "records",
        "chunks_skipped",
        "last_chunk_truncated",
        "trailing_bytes",
    ]);
    assert_eq!(keys_of(&records[0]), keys);
    let kinds: Vec<&Value> = records[1..].iter().map(|r| &r[0].1).collect();
    let (chunk, landmark) = (Value::Text("CHUNK".into()), Value::Text("LANDMARK".into()));
    assert_eq!(kinds, [&chunk, &landmark, &landmark, &chunk, &landmark]);
    assert_eq!(
        keys_of(&records[1]),
        [
            "kind",
            "index",
            "start_ticks",
            "declared_records",
            "records"
        ]
    );
    assert_eq!(
        keys_of(&records[2]),
        [
            "kind",
            "raw",
            "t1",
            "dt",
            "df",
            "f1",
            "hash",
            "record_ticks"
        ]
    );
    // The second chunk is number 2, one having been skipped, and its landmark 4.8 s into it.
    assert_eq!(records[4][1].1, Value::Number(2.0));
    assert_eq!(
        records[5][6].1,
        Value::Number(f64::from(audfprint_hash(30, 31, 5)))
    );
    let Value::Number(ticks) = records[5][7].1 else {
        panic!("record_ticks is a number");
    };
    assert!((ticks - (362_144.0 + 157_286.4)).abs() < 1e-6, "{}", ticks);

    // Cut short: the last chunk says three records and holds one, then two stray bytes.
    let open = Info {
        closed: 0,
        ..sample()
    };
    let mut cut = fp_header(&open, 0, 0, 0, 0);
    cut.extend(chunk_header(0, 5, 1));
    cut.extend(record(1, 1, 2, 3));
    cut.extend(chunk_header(1, 6, 3));
    cut.extend(record(1, 1, 2, 3));
    cut.extend([0xAA, 0xBB]);
    let f = files.audio_fingerprint_file(&cut).unwrap();
    assert!(f.last_chunk_truncated);
    assert_eq!(f.fields().len(), 1 + 2 + 2);

    // Bytes after the header that are no chunk: the header alone, and the bytes counted.
    let mut junk = fp_header(&sample(), 899, 0, 0, 7);
    junk.extend([0u8; 20]);
    let j = files.audio_fingerprint_file(&junk).unwrap();
    assert_eq!((j.chunks.len(), j.trailing_bytes), (0, 20));

    // Refused: a WAV, a later layout, a header cut short, too short to tell.
    assert!(files
        .audio_fingerprint_file(&wav_header(&sample()))
        .unwrap_err()
        .contains("SAFP"));
    let mut later = fp_header(&sample(), 899, 0, 0, 7);
    later[4] = 2;
    assert!(files
        .audio_fingerprint_file(&later)
        .unwrap_err()
        .contains("version 2"));
    let short = fp_header(&sample(), 899, 0, 0, 7);
    assert!(files
        .audio_fingerprint_file(&short[..300])
        .unwrap_err()
        .contains("cut short"));
    assert!(files.audio_fingerprint_file(&short[..10]).is_err());
}

// --- The SD card ---------------------------------------------------------------------------------

#[test]
fn the_audio_files_are_the_second_companion_a_wav_and_a_fingerprint_per_data_file() {
    let audio = &COMPANION_KINDS[1];
    assert_eq!(
        *audio,
        CompanionKind {
            root: "audio",
            label: "audio file",
            extensions: &[".WAV", ".AFP"]
        }
    );
    let path = |p: &str, e: &str| companion_path(p, audio, e);
    assert_eq!(path("data/T_1/S-000/001", ".WAV").as_deref(), Some("audio/T_1/S-000/001.WAV"));
    assert_eq!(path("data/T_1/S-000/001", ".afp").as_deref(), Some("audio/T_1/S-000/001.AFP"));
    assert_eq!(path("data/T_1/S-000", "").as_deref(), Some("audio/T_1/S-000"));
    let back = |p: &str| data_path_for_companion(p, COMPANION_KINDS);
    assert_eq!(back("audio/T_1/S-000/001.WAV").as_deref(), Some("data/T_1/S-000/001"));
    assert_eq!(back("AUDIO/T_1/S-000/001.afp").as_deref(), Some("data/T_1/S-000/001"));
    assert_eq!(companion_kind_of("audio/T_1/S-000/001.AFP", COMPANION_KINDS), Some(audio));
    assert_eq!(companion_kind_of("audiox/T_1", COMPANION_KINDS), None);
}

#[test]
fn a_shimmer3r_sd_headers_byte_226_is_kept_raw_and_a_shimmer3_has_none() {
    let bytes = repo_bytes("tests/data/sd/shimmer3r_bmp390_gsr.bin");
    let mut file = SdDataFile::new();
    assert_eq!(file.model().sd_audio_mode(), None);
    file.receive(&bytes);
    assert_eq!(file.model().sd_audio_mode(), Some(bytes[226]));

    let bytes = repo_bytes("tests/data/sd/shimmer3_gsr_ppg.bin");
    let mut file = SdDataFile::new();
    file.receive(&bytes);
    assert_eq!(file.model().sd_audio_mode(), None);
}
