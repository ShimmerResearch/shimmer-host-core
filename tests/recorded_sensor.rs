//! The recorded sensor (`recorded`), through its own interface: answered as recorded, a stream
//! stopped after the packet in flight, and the device's state a replay cannot give: the link's
//! checksum mode followed, memory written then read back, the clock, the red LED and the module's
//! version after its update; the test hooks; and writes answered in the order they were made
//! (DEV-1741), down to a handshake whose first command is sent again while its reply is held up.

use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::if820::crc32;
use shimmer_host_core::logandstream::protocol::{Event, LogAndStreamProtocol, Output};
use shimmer_host_core::recorded::{Action, Answers, RecordedSensor, Setting};

/// A trace's text, by its folder of `conformance` and its name: `traces/<name>` from whichever
/// family's folder holds it, or `library-traces/<name>`.
fn trace(name: &str) -> String {
    let conformance = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance");
    let path = match name.strip_prefix("traces/") {
        Some(bare) => std::fs::read_dir(conformance.join("traces"))
            .unwrap()
            .map(|e| e.unwrap().path().join(bare).with_extension("trace"))
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("no trace {bare} in conformance/traces")),
        None => conformance.join(name).with_extension("trace"),
    };
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A sensor and the host's clock, delivering every send at once.
struct Host {
    sensor: RecordedSensor,
    now: u64,
}

impl Host {
    fn new(traces: &[&str]) -> Self {
        let mut sensor = RecordedSensor::new();
        for t in traces {
            sensor.add_trace(&trace(t)).unwrap();
        }
        sensor.open(0);
        Host { sensor, now: 1000 }
    }

    /// The bytes the actions send, each reported sent, and what reporting it sends.
    fn deliver(&mut self, actions: Vec<Action>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut actions = std::collections::VecDeque::from(actions);
        while let Some(a) = actions.pop_front() {
            if let Action::Send { id, bytes, .. } = a {
                out.extend(bytes);
                actions.extend(self.sensor.sent(id));
            }
        }
        out
    }

    fn write(&mut self, w: &str) -> Vec<u8> {
        self.now += 100;
        let actions = self.sensor.write(&unhex(w), self.now).unwrap();
        self.deliver(actions)
    }

    /// The writes of a Shimmer3R's handshake, as host-core makes them.
    fn handshake(&mut self) {
        for w in ["3f", "2e", "660300", "8b01", "8e800000", "8e808000", "8e800001", "a7"] {
            self.write(w);
        }
    }
}

/// Whether `frame` ends in the checksum of `mode` over the rest.
fn checks(frame: &[u8], mode: usize) -> bool {
    let n = frame.len() - mode;
    crc(&frame[..n])[..mode] == frame[n..]
}

const SESSION: &[&str] = &["traces/shimmer3r_session"];

#[test]
fn answers_each_write_as_recorded() {
    let mut h = Host::new(SESSION);
    assert_eq!(h.sensor.answers(), Some(Answers::LogAndStream));
    assert_eq!(hex(&h.write("3f")), "ff250a");
    assert_eq!(hex(&h.write("2e")), "ff2f030001000110");
    assert_eq!(hex(&h.write("660300")), "ff6503300801");
    assert_eq!(hex(&h.write("8b01")), "fff4");
    let page = h.write("8e800000");
    assert_eq!(page.len(), 132);
    assert!(page.starts_with(&[0xFF, 0x8D, 0x80]));
    assert!(checks(&page, 1));
    // A write nothing recorded goes unanswered.
    assert!(h.write("d0").is_empty());
}

#[test]
fn replies_keep_their_recorded_chunks_and_times() {
    let mut h = Host::new(SESSION);
    for w in ["3f", "2e", "660300", "8b01"] {
        h.write(w);
    }
    let actions = h.sensor.write(&unhex("8e800000"), h.now).unwrap();
    let sends: Vec<(u64, usize)> = actions
        .iter()
        .filter_map(|a| match a {
            Action::Send { after_ms, bytes, .. } => Some((*after_ms, bytes.len())),
            _ => None,
        })
        .collect();
    // Two chunks, as the link delivered them: 13 bytes after 20 ms, then the rest after 142.
    assert_eq!(sends, vec![(20, 13), (142, 119)]);
}

#[test]
fn a_trace_with_no_first_line_is_a_protocol_trace() {
    let mut sensor = RecordedSensor::new();
    sensor.add_trace("write\t3f\ncall\treceive\t10\t0\tff2503\n").unwrap();
    sensor.open(0);
    let out = sensor.write(&[0x3F], 0).unwrap();
    assert!(matches!(&out[..], [Action::Send { bytes, .. }] if bytes == &[0xFF, 0x25, 0x03]));
}

#[test]
fn a_stream_is_cut_to_whole_packets_and_a_stop_ends_it_after_the_packet_in_flight() {
    let mut h = Host::new(SESSION);
    h.handshake();
    h.now += 100;
    let actions = h.sensor.write(&[0x07], h.now).unwrap();
    let sends: Vec<(u32, Vec<u8>)> = actions
        .into_iter()
        .filter_map(|a| match a {
            Action::Send { id, bytes, .. } => Some((id, bytes)),
            _ => None,
        })
        .collect();
    let total: usize = sends.iter().map(|(_, b)| b.len()).sum();
    // The ACK, then whole packets: a header, 23 bytes and a checksum byte.
    assert_eq!((total - 2) % 25, 0);
    // Half of it delivered, then a stop: the packet in flight is finished, then the stop's ACK.
    let half = sends.len() / 2;
    let mut sent = 0;
    for (id, b) in &sends[..half] {
        h.sensor.sent(*id);
        sent += b.len();
    }
    let out = h.write("20");
    let in_flight = (25 - (sent - 2) % 25) % 25;
    assert_eq!(out.len(), in_flight + 2, "{}", hex(&out));
    assert_eq!(hex(&out[in_flight..]), "fff4");
}

#[test]
fn the_link_checksum_mode_is_followed_whatever_the_recordings_were_made_in() {
    let mut h = Host::new(SESSION);
    h.handshake();
    // Two bytes: its ACK comes in the new mode.
    assert_eq!(hex(&h.write("8b02")), "fff465");
    let status = h.write("72");
    assert_eq!(status.len(), 5 + 2, "{}", hex(&status));
    assert!(checks(&status, 2));
    let page = h.write("8e808000");
    assert_eq!(page.len(), 3 + 128 + 2);
    assert!(checks(&page, 2));
    // The stream too: each packet with a two-byte checksum.
    h.now += 100;
    let actions = h.sensor.write(&[0x07], h.now).unwrap();
    let stream = h.deliver(actions);
    assert_eq!(hex(&stream[..3]), "fff465");
    let packets = &stream[3..];
    assert_eq!(packets.len() % 26, 0);
    for p in packets.chunks(26) {
        assert_eq!(p[0], 0x00);
        assert!(checks(p, 2));
    }
    assert_eq!(hex(&h.write("20")), "fff465");
    // Off: no checksum at all.
    assert_eq!(hex(&h.write("8b00")), "ff");
    assert_eq!(h.write("72").len(), 5);
    // A new link starts without one.
    h.sensor.close();
    h.sensor.open(h.now);
    assert_eq!(hex(&h.write("3f")), "ff250a");
}

#[test]
fn memory_written_reads_back_as_written_and_any_address_is_answered() {
    let mut h = Host::new(SESSION);
    h.handshake();
    // The MAC, six bytes of the configuration at 0xE0, which no recording read on its own.
    let mac = h.write("8e06e000");
    assert_eq!(hex(&mac), format!("ff8d06e747aa7d2f31{}", hex(&crc(&unhex("ff8d06e747aa7d2f31"))[..1])));
    // The first page written, then read back as written.
    let mut page = h.write("8e800000")[3..131].to_vec();
    page[0] = 0x40;
    page[3] ^= 0x04;
    let mut w = unhex("8c800000");
    w.extend(&page);
    assert_eq!(hex(&h.write(&hex(&w))), "fff4");
    let back = h.write("8e800000");
    assert_eq!(&back[3..131], &page[..]);
    // The calibration dump, the expansion board's memory and its ID page the same way.
    // No recording writes any of these: the device acknowledges them itself.
    assert_eq!(hex(&h.write("98021000aabb")), "fff4");
    let dump = h.write("9a021000");
    assert_eq!(hex(&dump[..7]), "ff99021000aabb");
    assert_eq!(hex(&h.write("670300000102030405")), "fff4");
    assert_eq!(hex(&h.write("69030000")[..6]), "ff6803010203");
    assert_eq!(hex(&h.write("640300302a01")), "fff4");
    assert_eq!(hex(&h.write("660300")[..6]), "ff6503302a01");
}

#[test]
fn the_clock_runs_from_when_it_was_set() {
    let mut h = Host::new(&["traces/clock_read_and_set"]);
    h.handshake();
    let first = h.write("91");
    let ticks = |r: &[u8]| u64::from_le_bytes(r[2..10].try_into().unwrap());
    let t0 = ticks(&first);
    // 100 ms later: 3276.8 ticks on.
    let t1 = ticks(&h.write("91"));
    assert_eq!(t1 - t0, 3276);
    let set: u64 = 0x0035_5FF0_C132_F100;
    let mut w = vec![0x8F];
    w.extend(set.to_le_bytes());
    assert_eq!(hex(&h.write(&hex(&w))), "fff4");
    assert_eq!(ticks(&h.write("91")), set + 3276);
}

/// The ticks in a GET_RWC reply, `[ACK][0x90][8 bytes]`.
fn rwc(reply: &[u8]) -> u64 {
    u64::from_le_bytes(reply[2..10].try_into().unwrap())
}

/// SET_RWC of these ticks, in hex.
fn set_rwc(ticks: u64) -> String {
    format!("8f{}", hex(&ticks.to_le_bytes()))
}

/// What a clock that read `ticks` at `at_ms` reads at `now_ms`: 32768 ticks a second.
fn ticks_at(ticks: u64, at_ms: u64, now_ms: u64) -> u64 {
    ticks + (now_ms - at_ms) * 32768 / 1000
}

const HOUR: u64 = 3600 * 32768;

// A clock set while sensing waits until streaming and logging have both stopped, as the firmware's
// does (log-and-stream-common's ShimRtc_setRwc, docs/SHIMMER3_TIMEKEEPING.md §3): it is ACKed, and
// the clock reads on unchanged until then, so a session keeps one timeline.

#[test]
fn a_clock_set_while_streaming_waits_for_the_stop_and_the_latest_wins() {
    let mut h = Host::new(&["traces/clock_read_and_set", "traces/shimmer3r_session"]);
    h.handshake();
    let t0 = rwc(&h.write("91"));
    let at0 = h.now;
    h.write("07");
    // Two sets while streaming, each acknowledged; the clock reads on as it was.
    assert_eq!(hex(&h.write(&set_rwc(t0 + HOUR))), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    assert_eq!(hex(&h.write(&set_rwc(t0 + 2 * HOUR))), "fff4");
    let at_later = h.now;
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    // At the stop, the later set, as if made when it arrived.
    assert_eq!(hex(&h.write("20")), "fff4");
    assert_eq!(
        rwc(&h.write("91")),
        ticks_at(t0 + 2 * HOUR, at_later, h.now)
    );
    // Not sensing, a set takes at once.
    assert_eq!(hex(&h.write(&set_rwc(t0 + 3 * HOUR))), "fff4");
    let at_idle = h.now;
    assert_eq!(rwc(&h.write("91")), ticks_at(t0 + 3 * HOUR, at_idle, h.now));
}

#[test]
fn a_clock_set_while_streaming_takes_when_the_link_ends() {
    let mut h = Host::new(&["traces/clock_read_and_set", "traces/shimmer3r_session"]);
    h.handshake();
    let t0 = rwc(&h.write("91"));
    let at0 = h.now;
    h.write("07");
    h.write(&set_rwc(t0 + HOUR));
    let at_set = h.now;
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    // The firmware stops streaming when the host disconnects, and with nothing logging, the set
    // takes then.
    h.sensor.drop_link("out of range");
    h.sensor.open(h.now);
    assert_eq!(hex(&h.write("8b01")), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0 + HOUR, at_set, h.now));
}

#[test]
fn a_clock_set_while_streaming_and_logging_waits_until_logging_stops_too_whatever_the_link() {
    let mut h = Host::new(&[
        "traces/clock_read_and_set",
        "traces/streaming_and_logging_started_and_stopped",
    ]);
    h.handshake();
    let t0 = rwc(&h.write("91"));
    let at0 = h.now;
    // START_SDBT, then a set.
    assert_eq!(hex(&h.write("70")[..2]), "fff4");
    assert_eq!(hex(&h.write(&set_rwc(t0 + HOUR))), "fff4");
    let at_set = h.now;
    // The stream stopped, but logging carries on: still waiting.
    assert_eq!(hex(&h.write("20")), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    // So it does on a new link.
    h.sensor.close();
    h.sensor.open(h.now);
    assert_eq!(hex(&h.write("8b01")), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    // Both stopped (STOP_SDBT): the set, as if made when it arrived.
    assert_eq!(hex(&h.write("97")), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0 + HOUR, at_set, h.now));
}

#[test]
fn a_clock_set_while_logging_alone_waits_for_its_stop() {
    let mut h = Host::new(&[
        "traces/clock_read_and_set",
        "traces/logging_started",
        "traces/logging_stopped",
    ]);
    h.handshake();
    let t0 = rwc(&h.write("91"));
    let at0 = h.now;
    assert_eq!(hex(&h.write("92")), "fff4");
    assert_eq!(hex(&h.write(&set_rwc(t0 + HOUR))), "fff4");
    let at_set = h.now;
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    assert_eq!(hex(&h.write("93")), "fff4");
    assert_eq!(rwc(&h.write("91")), ticks_at(t0 + HOUR, at_set, h.now));
}

#[test]
fn a_stop_recorded_with_packets_before_its_ack_still_stops() {
    // The only STOP recorded here was answered by the packets in flight, then its ACK.
    let mut h = Host::new(&[
        "traces/clock_read_and_set",
        "traces/shimmer3r_session",
        "traces/checksums_off_unanswered",
    ]);
    h.handshake();
    let t0 = rwc(&h.write("91"));
    let at0 = h.now;
    h.write("07");
    h.write(&set_rwc(t0 + HOUR));
    let at_set = h.now;
    assert_eq!(rwc(&h.write("91")), ticks_at(t0, at0, h.now));
    let stop = h.write("20");
    assert_eq!(stop[0], 0x00, "{}", hex(&stop));
    assert_eq!(rwc(&h.write("91")), ticks_at(t0 + HOUR, at_set, h.now));
}

#[test]
fn the_red_led_is_in_the_status() {
    let mut h = Host::new(&["traces/red_led_toggled"]);
    h.handshake();
    let before = h.write("72");
    assert_eq!(before[3] & 0x80, 0);
    assert_eq!(hex(&h.write("06")), "fff4");
    let after = h.write("72");
    assert_eq!(after[3] & 0x80, 0x80);
    assert!(checks(&after, 1));
    h.write("06");
    assert_eq!(h.write("72")[3] & 0x80, 0);
}

#[test]
fn the_hooks_hold_fail_and_push() {
    let mut h = Host::new(SESSION);
    h.handshake();
    let hold = h.sensor.hold(&[0x72]);
    assert!(h.write("72").is_empty());
    assert_eq!(h.sensor.held(hold), 1);
    let out = h.sensor.release(hold, h.now);
    let status = h.deliver(out);
    assert_eq!(hex(&status[..3]), "ff8a71");
    // A NACK, framed as the link is, and the recording left for the write after.
    h.sensor.fail_next(&[0x92], &[0xFE]);
    assert_eq!(hex(&h.write("92")), "fec5");
    // A status pushed unasked, framed as the link is.
    let out = h.sensor.push(&unhex("8a712500"), h.now);
    let pushed = h.deliver(out);
    assert_eq!(hex(&pushed[..4]), "8a712500");
    assert!(checks(&pushed, 1));
    // Dropped: the host is told, and writes are refused.
    let out = h.sensor.drop_link("out of range");
    assert_eq!(out, vec![Action::Cancel, Action::Lost { reason: "out of range".into() }]);
    assert!(h.sensor.write(&[0x72], h.now).is_err());
}

#[test]
fn a_hold_releases_only_the_link_still_open() {
    let mut h = Host::new(SESSION);
    let hold = h.sensor.hold(&[0x3F]);
    h.write("3f");
    h.sensor.close();
    h.sensor.open(h.now);
    h.write("3f");
    assert_eq!(h.sensor.held(hold), 2);
    let out = h.sensor.release(hold, h.now);
    assert_eq!(hex(&h.deliver(out)), "ff250a");
}

#[test]
fn the_module_update_channel_takes_an_image_and_the_device_reports_the_new_version() {
    let mut h = Host::new(&["traces/shimmer3r_session", "traces/bt_version_read"]);
    h.handshake();
    let old = h.write("a1");
    assert!(String::from_utf8_lossy(&old).contains("v01.04.16.16"));
    h.sensor.set_version_after_update("CYW20820 app=v01.04.18.18");
    let s = &mut h.sensor;
    assert_eq!(s.update_open(0), vec![Action::UpdateOpened { after_ms: 30 }]);
    let image: Vec<u8> = (0..1000u32).map(|i| i as u8).collect();
    let mut prepare = vec![2];
    prepare.extend((image.len() as u32).to_le_bytes());
    s.update_write(false, &prepare, 0);
    for chunk in image.chunks(512) {
        assert_eq!(s.update_write(true, chunk, 0), vec![Action::UpdateWritten { after_ms: 5 }]);
    }
    let mut verify = vec![3];
    verify.extend(crc32(&image).to_le_bytes());
    let out = s.update_write(false, &verify, 0);
    assert!(out.contains(&Action::UpdateStatus { after_ms: 15, status: 0 }));
    assert!(out.iter().any(|a| matches!(a, Action::DropAfter { .. })));
    s.drop_link("the Bluetooth module restarted on its new firmware");
    s.open(h.now);
    h.write("8b01");
    let new = h.write("a1");
    assert_eq!(&new[3..new.len() - 1], b"CYW20820 app=v01.04.18.18");
    assert!(checks(&new, 1));
}

#[test]
fn the_update_channel_can_refuse_stall_and_restart_late() {
    let mut h = Host::new(&["traces/shimmer3r_session", "traces/bt_version_read"]);
    h.sensor.set_version_after_update("NEW");
    h.sensor.set(Setting::UpdateStallAbove, 63);
    h.sensor.set(Setting::UpdateLateRestart, 1);
    let s = &mut h.sensor;
    s.update_open(0);
    s.update_write(false, &[2, 4, 0, 0, 0], 0);
    assert!(s.update_write(true, &[0; 64], 0).is_empty(), "a write over 63 bytes stalls");
    assert_eq!(s.update_write(true, &[1, 2, 3, 4], 0), vec![Action::UpdateWritten { after_ms: 5 }]);
    let mut verify = vec![3];
    verify.extend(crc32(&[1, 2, 3, 4]).to_le_bytes());
    assert!(s.update_write(false, &verify, 0).contains(&Action::UpdateStatus { after_ms: 15, status: 0 }));
    s.drop_link("restarted");
    // Late: the old version for one more connection.
    s.open(0);
    h.handshake();
    assert!(String::from_utf8_lossy(&h.write("a1")).contains("v01.04.16.16"));
    h.sensor.close();
    h.sensor.open(0);
    h.write("8b01");
    assert!(String::from_utf8_lossy(&h.write("a1")).contains("NEW"));
    // Refused.
    h.sensor.set(Setting::UpdateRefuseVerify, 1);
    let s = &mut h.sensor;
    s.update_open(0);
    s.update_write(false, &[2, 4, 0, 0, 0], 0);
    s.update_write(true, &[1, 2, 3, 4], 0);
    let out = s.update_write(false, &verify, 0);
    assert!(out.contains(&Action::UpdateStatus { after_ms: 15, status: 3 }));
    assert!(!out.iter().any(|a| matches!(a, Action::DropAfter { .. })));
}

#[test]
fn a_verisense_stream_is_cut_to_whole_messages() {
    let mut sensor = RecordedSensor::new();
    sensor.add_trace(&trace("traces/verisense_session_streaming")).unwrap();
    assert_eq!(sensor.answers(), Some(Answers::Verisense));
    sensor.open(0);
    let out = sensor.write(&unhex("2a010001"), 0).unwrap();
    let mut joined = Vec::new();
    for a in &out {
        if let Action::Send { bytes, .. } = a {
            joined.extend(bytes);
        }
    }
    // Whole messages: header, length, that many bytes.
    let mut at = 0;
    while at < joined.len() {
        at += 3 + u16::from_le_bytes([joined[at + 1], joined[at + 2]]) as usize;
    }
    assert_eq!(at, joined.len());
    assert!(sensor.add_trace(&trace("traces/shimmer3r_session")).is_err());
}

#[test]
fn the_setting_commands_of_a_running_device_are_acknowledged_and_change_nothing_read() {
    let mut h = Host::new(SESSION);
    h.handshake();
    let before = h.write("01");
    for command in ["05 0040", "08 400000", "21 04", "5e 01"] {
        assert_eq!(hex(&h.write(&command.replace(' ', ""))), "fff4", "{command}");
    }
    assert_eq!(h.write("01"), before, "the inquiry is as recorded");
}

/// The sends among the actions: each one's id, delay and bytes.
fn sends(actions: &[Action]) -> Vec<(u32, u64, Vec<u8>)> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Send { id, after_ms, bytes } => Some((*id, *after_ms, bytes.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_write_made_while_a_reply_is_on_its_way_is_answered_once_every_reply_before_it_is_delivered() {
    let mut h = Host::new(SESSION);
    // GET_SHIMMER_VERSION twice and GET_FW_VERSION, none answered yet: only the first is answered now.
    let first = sends(&h.sensor.write(&[0x3F], h.now).unwrap());
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].1, hex(&first[0].2).as_str()), (31, "ff250a"));
    assert!(h.sensor.write(&[0x3F], h.now).unwrap().is_empty(), "the second waits for the first");
    assert!(h.sensor.write(&[0x2E], h.now).unwrap().is_empty(), "GET_FW_VERSION waits for both");
    // Each comes as the reply before it is delivered, at its recorded time from then.
    let second = sends(&h.sensor.sent(first[0].0));
    assert_eq!(second.len(), 1);
    assert_eq!((second[0].1, hex(&second[0].2).as_str()), (31, "ff250a"));
    let third = sends(&h.sensor.sent(second[0].0));
    assert_eq!(third.len(), 1);
    assert_eq!((third[0].1, hex(&third[0].2).as_str()), (18, "ff2f030001000110"));
    assert!(h.sensor.sent(third[0].0).is_empty());
    // Nothing on its way: answered at once again.
    assert_eq!(hex(&h.write("660300")), "ff6503300801");
}

#[test]
fn a_reply_in_chunks_is_waited_for_to_its_last_chunk_and_a_write_unanswered_waits_for_nothing() {
    let mut h = Host::new(SESSION);
    h.handshake();
    // A configuration read answered in two chunks (20 and 142 ms).
    let page = sends(&h.sensor.write(&unhex("8e800000"), h.now).unwrap());
    assert_eq!(page.len(), 2);
    assert!(h.sensor.write(&[0x72], h.now).unwrap().is_empty());
    assert!(h.sensor.sent(page[0].0).is_empty(), "the page's second chunk is still on its way");
    let status = sends(&h.sensor.sent(page[1].0));
    assert_eq!(hex(&status[0].2[..3]), "ff8a71");
    h.deliver(status.into_iter().map(|(id, after_ms, bytes)| Action::Send { id, after_ms, bytes }).collect());
    // A write nothing recorded goes unanswered, and holds nothing up.
    assert!(h.sensor.write(&[0xD0], h.now).unwrap().is_empty());
    assert_eq!(hex(&h.write("660300")), "ff65033008017f", "with the handshake's checksum byte");
}

#[test]
fn a_command_made_while_streaming_waits_for_the_start_s_ack_alone_and_is_answered_among_the_packets() {
    let mut h = Host::new(SESSION);
    h.handshake();
    h.now += 100;
    let stream = sends(&h.sensor.write(&[0x07], h.now).unwrap());
    assert!(stream.len() > 10, "the ACK and the stream's chunks");
    let last_ms = stream.last().unwrap().1;
    // A status read before the START's ACK has been delivered waits for the ACK, and no more.
    assert!(h.sensor.write(&[0x72], h.now).unwrap().is_empty());
    let status = sends(&h.sensor.sent(stream[0].0));
    assert_eq!(status.len(), 1, "answered once the ACK is delivered");
    assert!(status[0].1 < last_ms, "its reply falls among the packets still to come");
    // With the ACK delivered, a read is answered at once, among the packets, the stream on its way.
    h.sensor.sent(stream[1].0);
    h.sensor.sent(status[0].0);
    let battery = sends(&h.sensor.write(&[0x95], h.now).unwrap());
    assert!(!battery.is_empty());
    assert!(battery[0].1 < last_ms);
}

#[test]
fn a_stop_cancels_the_answers_waiting_with_every_send_on_its_way() {
    let mut h = Host::new(SESSION);
    h.handshake();
    let status = sends(&h.sensor.write(&[0x72], h.now).unwrap());
    assert!(h.sensor.write(&[0x95], h.now).unwrap().is_empty(), "the battery read waits for the status");
    let stop = h.sensor.write(&[0x20], h.now).unwrap();
    assert_eq!(stop.first(), Some(&Action::Cancel));
    let acked = sends(&stop);
    assert_eq!(hex(&acked.last().unwrap().2), "fff4", "the stop's ACK, at once");
    // The status was cancelled, never delivered, and the battery read with it.
    assert!(h.sensor.sent(status[0].0).is_empty());
    assert!(h.sensor.sent(acked[0].0).is_empty());
    assert_eq!(hex(&h.write("660300")), "ff65033008017f", "with the handshake's checksum byte");
}

#[test]
fn a_held_write_released_is_answered_after_the_replies_on_their_way_and_a_new_link_starts_with_none() {
    let mut h = Host::new(SESSION);
    h.handshake();
    let hold = h.sensor.hold(&[0x72]);
    assert!(h.sensor.write(&[0x72], h.now).unwrap().is_empty());
    // A held write holds nothing else up.
    let battery = sends(&h.sensor.write(&[0x95], h.now).unwrap());
    assert!(!battery.is_empty());
    assert!(h.sensor.release(hold, h.now).is_empty(), "released behind the battery's reply");
    let status: Vec<_> = battery.iter().flat_map(|b| sends(&h.sensor.sent(b.0))).collect();
    assert_eq!(hex(&status[0].2[..3]), "ff8a71");
    // What waits when the link ends is never sent, and a new link waits for none of it.
    assert!(h.sensor.write(&[0x95], h.now).unwrap().is_empty());
    h.sensor.close();
    h.sensor.open(h.now);
    assert!(h.sensor.sent(status[0].0).is_empty());
    assert_eq!(hex(&h.write("3f")), "ff250a");
}

/// Where the device's thread stalls in `Wire`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stall {
    /// Before the first reply to GET_SHIMMER_VERSION is reported sent: the thread does not run.
    BeforeItIsSent,
    /// Once it is reported sent, before the host has it: the thread is held handing it over, as a
    /// slow reader holds it.
    AfterItIsSent,
}

/// A host's protocol and the recorded sensor on one clock, as a binding runs them: the device's
/// sends delivered on one thread, one at a time, in the order they fall due (and, at the same
/// time, the order they were made), each reported sent before the host has it, and whatever that
/// report returns carried out. The device's thread stalls at the first reply to
/// GET_SHIMMER_VERSION (0x3F) until the host has sent 0x3F again, as a machine under load stalls
/// it for over the command's 2 s.
struct Wire {
    sensor: RecordedSensor,
    protocol: LogAndStreamProtocol,
    stall: Stall,
    now: u64,
    order: u64,
    /// The sends on their way: when each falls due, the order it was made, its id and bytes.
    due: Vec<(u64, u64, u32, Vec<u8>)>,
    /// The stall's state: not yet, stalled (with the bytes held, after they are sent), or over.
    stalled: Option<Option<Vec<u8>>>,
    stall_over: bool,
    shimmer_versions_asked: usize,
    /// The wire, in order: what each side sent, and when.
    log: Vec<String>,
    events: Vec<Event>,
}

impl Wire {
    fn new(stall: Stall) -> Self {
        let mut sensor = RecordedSensor::new();
        sensor.add_trace(&trace("traces/shimmer3r_session")).unwrap();
        sensor.open(0);
        Wire {
            sensor,
            protocol: LogAndStreamProtocol::new(),
            stall,
            now: 0,
            order: 0,
            due: Vec::new(),
            stalled: None,
            stall_over: false,
            shimmer_versions_asked: 0,
            log: Vec::new(),
            events: Vec::new(),
        }
    }

    fn time(&self) -> Time {
        Time::new(self.now, 1_790_960_000_000 + self.now)
    }

    fn carry_out(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Send { id, after_ms, bytes } => {
                    self.order += 1;
                    self.due.push((self.now + after_ms, self.order, id, bytes));
                }
                Action::Cancel => self.due.clear(),
                _ => {}
            }
        }
    }

    /// What the host's protocol did: its writes made to the device, its events kept.
    fn host(&mut self, out: Output) {
        self.events.extend(out.events);
        for w in out.writes {
            self.log.push(format!("{:5} ms  host writes {}", self.now, hex(&w)));
            if w == [0x3F] {
                self.shimmer_versions_asked += 1;
            }
            let actions = self.sensor.write(&w, self.now).unwrap();
            self.carry_out(actions);
        }
    }

    fn receive(&mut self, bytes: Vec<u8>) {
        self.log.push(format!("{:5} ms  device sends {}", self.now, hex(&bytes)));
        let out = self.protocol.receive(&bytes, self.time());
        self.host(out);
    }

    /// The first send due, if it is due by `self.now`.
    fn first_due(&self) -> Option<usize> {
        (0..self.due.len())
            .min_by_key(|&i| (self.due[i].0, self.due[i].1))
            .filter(|&i| self.due[i].0 <= self.now)
    }

    /// Runs until the handshake ends, one way or the other: its result.
    fn handshake(&mut self) -> Result<(), String> {
        let out = self.protocol.connect(self.time());
        self.host(out);
        while self.now < 60_000 {
            if let Some(e) = self.events.iter().find_map(|e| match e {
                Event::Error(e) => Some(e.clone()),
                _ => None,
            }) {
                return Err(e);
            }
            if self.events.iter().any(|e| matches!(e, Event::Initialised(_))) {
                return Ok(());
            }
            // The stall ends once the host has asked again.
            if self.stalled.is_some() && self.shimmer_versions_asked >= 2 {
                self.stall_over = true;
                if let Some(Some(held)) = self.stalled.take() {
                    self.receive(held);
                }
                continue;
            }
            if self.stalled.is_none() {
                if let Some(i) = self.first_due() {
                    let first_reply = !self.stall_over && self.due[i].3.starts_with(&[0xFF, 0x25]);
                    if first_reply && self.stall == Stall::BeforeItIsSent {
                        self.log.push(format!("{:5} ms  first 0x25 due: the device's thread stalls", self.now));
                        self.stalled = Some(None);
                        continue;
                    }
                    let (_, _, id, bytes) = self.due.remove(i);
                    let after = self.sensor.sent(id);
                    self.carry_out(after);
                    if first_reply {
                        self.log.push(format!("{:5} ms  first 0x25 sent: held handing it over", self.now));
                        self.stalled = Some(Some(bytes));
                        continue;
                    }
                    self.receive(bytes);
                    continue;
                }
            }
            let deadline = self.protocol.next_deadline();
            if deadline.is_some_and(|d| d <= self.now) {
                let out = self.protocol.tick(self.time());
                self.host(out);
                if self.protocol.next_deadline().is_some_and(|d| d <= self.now) {
                    self.now += 1;
                }
                continue;
            }
            // Nothing due now: on to the next deadline or send.
            let next_send = if self.stalled.is_none() { self.due.iter().map(|d| d.0).min() } else { None };
            match [deadline, next_send].into_iter().flatten().min() {
                Some(next) => self.now = next.max(self.now + 1),
                None => return Err(format!("nothing left to happen at {} ms", self.now)),
            }
        }
        Err("no end to the handshake in 60 s".into())
    }
}

/// DEV-1741: a real device answers in the order it was written to, and the protocol relies on it.
/// GET_SHIMMER_VERSION goes 2 s unanswered and is sent again; the first reply then comes, and
/// GET_FW_VERSION is written at once. Its reply must not overtake the second GET_SHIMMER_VERSION's,
/// which the protocol drops while GET_FW_VERSION waits.
#[test]
fn a_late_reply_to_a_command_sent_again_does_not_let_the_next_reply_overtake_the_second() {
    let mut failed = Vec::new();
    for stall in [Stall::BeforeItIsSent, Stall::AfterItIsSent] {
        let mut wire = Wire::new(stall);
        let result = wire.handshake();
        if result.is_err() || wire.shimmer_versions_asked != 2 || wire.protocol.state() != State::Ready {
            failed.push(format!(
                "{stall:?}: {result:?}, GET_SHIMMER_VERSION sent {} times, {:?}\n{}",
                wire.shimmer_versions_asked,
                wire.protocol.state(),
                wire.log.join("\n")
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}
