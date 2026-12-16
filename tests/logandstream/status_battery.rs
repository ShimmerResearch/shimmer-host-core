//! The status and battery cases: which firmware sends how many status bytes, how a reply or a push
//! reaches the host (with its ACK, after it, three bytes or one byte per read), and what may follow
//! it in the same read. The numbers are the Java driver's (ShimmerBluetooth.parseStatusByte,
//! ShimmerBattStatusDetails), as in tests/logandstream/status.rs and tests/logandstream/battery.rs,
//! whose cases this file does not repeat.
//!
//! The cases hold the library to its own design: the handshake reads both versions, so the status
//! width is known from READY on, and until then it is one byte, as the Java driver's
//! isSupportedUSBPluggedInStatus says; checksums are on (one byte) from the handshake's SET_CRC
//! on; the library never turns the firmware's ACK prefix off
//! (SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE), but a host before it may have, so a push without its
//! ACK is read as one with it is; every reply, asked for
//! or not, is an event, and a read already on its way answers a second request for it; and a read
//! that goes unanswered is given up without an error.
//!
//! Not covered here, as the library does not have them: version reads on demand or before a
//! status read (the handshake reads both once per link, and a new link is a new protocol);
//! two-byte checksums (the library turns one-byte checksums on, always); a READY device whose
//! versions could not be read (the handshake fails instead); firmware gates on the status and
//! battery reads (a Shimmer3 before LogAndStream v0.5.2 and v0.5.9 is not asked for them,
//! tests/logandstream/older_firmware_handshake.rs); sensor setters, and so their
//! NACKs (the commands the library expects refused are covered in tests/logandstream/data_rate.rs
//! and tests/logandstream/config_write.rs); and the transport, such as a reply that lands before
//! its write has finished, or a write that fails (the library does no I/O: a failed write is the
//! host's `link_lost`).
//!
//! Already covered elsewhere: the hardware version read whole and after its ACK (every handshake;
//! tests/logandstream/protocol.rs), a push with its ACK prefix while READY
//! (tests/logandstream/status.rs), and a battery read before the device is connected
//! (tests/logandstream/battery.rs).

use crate::common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::*;
use shimmer_host_core::common::battery::BatteryStatus;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{DeviceModel, DeviceStatus};
use shimmer_host_core::logandstream::protocol::{
    Event, DEFAULT_TIMEOUT_MS, GET_SHIMMER_VERSION_COMMAND_NEW, GET_STATUS_COMMAND,
    GET_VBATT_COMMAND, INQUIRY_COMMAND, SETTLE_MS, START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
/// An ACK with its checksum, as every reply carries once the handshake has turned checksums on.
const ACK: [u8; 2] = [0xFF, 0xF4];
const SHIMMER3R: u8 = 10;
const SHIMMER3: u8 = 3;
/// Docked, RTC set, SD card in. As a byte it is also GET_SHIMMER_VERSION_RESPONSE.
const DOCKED: u8 = 0x25;
/// The same sensor taken out of its dock.
const UNDOCKED: u8 = 0x24;
/// Docked, sensing, RTC set, SD logging, SD card in: a recording on the dock.
const RECORDING_DOCKED: u8 = 0x2F;
/// Sensing, RTC set, SD logging, SD card in: a recording, undocked.
const RECORDING: u8 = 0x2E;
/// 2560 counts, fully charged: 3.7284 V.
const BATTERY_ADC: u16 = 0x0A00;

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

/// `[ACK][0x8A][0x71][status bytes]`, with its checksum.
fn status_frame(status: &[u8]) -> Vec<u8> {
    with_crc(&[&[0xFF, 0x8A, 0x71][..], status].concat())
}

/// `[ACK][0x8A][0x94][adc LSB][adc MSB][charger status]`, with its checksum.
fn battery_frame(adc: u16, charger_status: u8) -> Vec<u8> {
    let a = adc.to_le_bytes();
    with_crc(&[0xFF, 0x8A, 0x94, a[0], a[1], charger_status])
}

/// A data packet of `size` bytes, with its checksum.
fn packet(size: usize, fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, size));
    with_crc(&p)
}

fn statuses(events: &[Event]) -> Vec<DeviceStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
            _ => None,
        })
        .collect()
}

fn batteries(events: &[Event]) -> Vec<BatteryStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Battery(b) => Some(*b),
            _ => None,
        })
        .collect()
}

fn discarded(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn samples(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count()
}

/// How the bytes of one message reach the host.
#[derive(Clone, Copy, Debug)]
enum Reads {
    /// In one read, as one BLE notification carries a reply and its ACK.
    Whole,
    /// The ACK in a read of its own, the rest in the next.
    AfterTheAck,
    /// In reads of at most this many bytes, as a byte stream hands them over.
    Of(usize),
}

impl Reads {
    fn cut(self, bytes: &[u8]) -> Vec<Vec<u8>> {
        match self {
            Reads::Whole => vec![bytes.to_vec()],
            Reads::AfterTheAck => vec![bytes[..1].to_vec(), bytes[1..].to_vec()],
            Reads::Of(n) => bytes.chunks(n).map(<[u8]>::to_vec).collect(),
        }
    }
}

/// Receives `bytes` cut as `reads` says, a millisecond apart from `t`: each read's events.
fn receive_in(p: &mut Traced, bytes: &[u8], reads: Reads, t: u64) -> Vec<Vec<Event>> {
    reads
        .cut(bytes)
        .iter()
        .enumerate()
        .map(|(i, read)| p.receive(read, t + i as u64).events)
        .collect()
}

/// A firmware release, and how many status bytes it sends, read off the firmware source: Shimmer3R
/// LogAndStream added the second byte (USB plugged in) in v1.00.024, and no Shimmer3 release sends
/// it. v1.00.050 only renamed the count.
#[derive(Clone, Copy, Debug)]
struct Release {
    name: &'static str,
    hardware: u8,
    /// LogAndStream major, minor, internal.
    version: (u8, u8, u8),
    width: usize,
}

const RELEASES: [Release; 5] = [
    Release {
        name: "Shimmer3R LogAndStream v1.00.023", // the last without the second byte
        hardware: SHIMMER3R,
        version: (1, 0, 23),
        width: 1,
    },
    Release {
        name: "Shimmer3R LogAndStream v1.00.024", // the first with it
        hardware: SHIMMER3R,
        version: (1, 0, 24),
        width: 2,
    },
    Release {
        name: "Shimmer3R LogAndStream v1.00.049",
        hardware: SHIMMER3R,
        version: (1, 0, 49),
        width: 2,
    },
    Release {
        name: "Shimmer3R LogAndStream v1.00.050",
        hardware: SHIMMER3R,
        version: (1, 0, 50),
        width: 2,
    },
    Release {
        name: "Shimmer3 LogAndStream v1.01.005", // past v1.00.024, on hardware without the byte
        hardware: SHIMMER3,
        version: (1, 1, 5),
        width: 1,
    },
];

impl Release {
    /// The recorded session of this hardware, its firmware version reply made this release's.
    fn session(&self) -> Vec<Entry> {
        let path = if self.hardware == SHIMMER3R {
            SHIMMER3R_SESSION
        } else {
            SHIMMER3_SESSION
        };
        let mut entries = load_session(path);
        let reply = entries
            .iter_mut()
            .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x2F]))
            .expect("the FW_VERSION reply");
        let (major, minor, internal) = self.version;
        reply.data = vec![0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
        // And the reply to the handshake's GET_STATUS, this release's width.
        let tx = entries
            .iter()
            .position(|e| e.tx && e.data == [GET_STATUS_COMMAND])
            .expect("GET_STATUS");
        let frame = [&[0xFF, 0x8A, 0x71][..], &self.status(DOCKED)].concat();
        entries[tx + 1].data = [&frame[..], &crc(&frame)[..1]].concat();
        entries
    }

    /// The status bytes this release sends: `first`, then USB plugged in if it sends a second.
    fn status(&self, first: u8) -> Vec<u8> {
        [first, 0x01][..self.width].to_vec()
    }

    /// USB plugged in, as this release reports it.
    fn usb(&self) -> Option<bool> {
        (self.width == 2).then_some(true)
    }
}

/// Every RX entry cut into reads of at most `n` bytes, at the time it was recorded.
fn in_reads(entries: Vec<Entry>, n: usize) -> Vec<Entry> {
    entries
        .into_iter()
        .flat_map(|e| {
            if e.tx {
                return vec![e];
            }
            e.data
                .chunks(n)
                .map(|c| Entry {
                    time_ms: e.time_ms,
                    tx: false,
                    data: c.to_vec(),
                })
                .collect()
        })
        .collect()
}

/// Where bytes are put among the replies to a command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// In the same read, ahead of the reply.
    Ahead,
    /// In a read of their own, right after the reply.
    OwnReadAfter,
    /// In the same read, behind the reply.
    Behind,
}

/// Puts `bytes` among the recorded replies to the first write of `opcode`.
fn put(entries: &mut Vec<Entry>, opcode: u8, at: At, bytes: &[u8]) {
    let tx = entries
        .iter()
        .position(|e| e.tx && e.data[0] == opcode)
        .expect("the command");
    let last = tx + entries[tx + 1..].iter().take_while(|e| !e.tx).count();
    match at {
        At::Ahead => {
            entries[tx + 1].data.splice(0..0, bytes.iter().copied());
        }
        At::OwnReadAfter => {
            let time_ms = entries[last].time_ms;
            entries.insert(
                last + 1,
                Entry {
                    time_ms,
                    tx: false,
                    data: bytes.to_vec(),
                },
            );
        }
        At::Behind => entries[last].data.extend_from_slice(bytes),
    }
}

/// The handshake as common's `handshake` runs it, against `entries` (a recorded session, perhaps
/// edited): connects at START_MS and answers each write as recorded, delayed as recorded, until
/// READY. Returns the time then, and every event on the way.
fn handshake_on(p: &mut Traced, entries: Vec<Entry>) -> (u64, Vec<Event>) {
    let mut responder = SessionResponder::new(entries);
    let mut pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>> = BinaryHeap::new();
    let mut order = 0;
    let mut events = Vec::new();
    let mut now = START_MS;
    let mut out = p.connect(now);
    loop {
        for w in &out.writes {
            if let Some((tx_time, rx)) = responder.answer(w) {
                for e in rx {
                    order += 1;
                    pending.push(Reverse((
                        now + e.time_ms.saturating_sub(tx_time),
                        order,
                        e.data,
                    )));
                }
            }
        }
        events.extend(out.events);
        if p.state() == State::Ready {
            return (now, events);
        }
        assert_ne!(
            p.state(),
            State::Failed,
            "the handshake failed: {:?}",
            events
        );
        let next_delivery = pending.peek().map(|Reverse((t, _, _))| *t);
        out = match (next_delivery, p.next_deadline()) {
            (Some(t), d) if d.is_none_or(|d| t <= d) => {
                let Reverse((when, _, data)) = pending.pop().unwrap();
                now = now.max(when);
                p.receive(&data, now)
            }
            (_, Some(d)) => {
                now = d;
                p.tick(now)
            }
            _ => panic!("the handshake stalled"),
        };
    }
}

/// A device on `release`, READY: the protocol (untraced) and the time.
fn ready_as(release: &Release) -> (Traced, u64) {
    let mut p = Traced::untraced();
    let (t, _) = handshake_on(&mut p, release.session());
    (p, t)
}

/// A recorded device, READY: the protocol (untraced) and the time.
fn ready(session: &str) -> (Traced, u64) {
    let mut p = Traced::untraced();
    let t = handshake(&mut p, session, START_MS);
    (p, t)
}

/// Starts streaming at `t`, the ACK at `t + 20`.
fn start(p: &mut Traced, t: u64) {
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&ACK, t + 20);
    assert_eq!(p.state(), State::Streaming);
}

// --- How many status bytes ------------------------------------------------------------------

#[test]
fn the_status_width_follows_the_hardware_and_the_firmware_as_the_java_driver_reads_them() {
    let count = |hardware: Option<u8>, firmware: Option<(u8, u8, u8, u8)>| {
        let mut m = DeviceModel::new();
        if let Some(h) = hardware {
            m.apply_hardware_version(h);
        }
        if let Some((id, major, minor, internal)) = firmware {
            m.apply_firmware_version(&[id, 0, major, 0, minor, internal]);
        }
        m.status_byte_count()
    };
    let shimmer3r =
        |major, minor, internal| count(Some(SHIMMER3R), Some((3, major, minor, internal)));
    for (version, width) in [
        ((0, 0, 2), 1),
        ((1, 0, 10), 1),
        ((1, 0, 23), 1),
        ((1, 0, 24), 2),
        ((1, 0, 49), 2),
        ((1, 0, 50), 2),
        ((1, 1, 0), 2),
        ((1, 1, 17), 2),
        ((2, 0, 0), 2),
    ] {
        let (major, minor, internal) = version;
        assert_eq!(
            shimmer3r(major, minor, internal),
            width,
            "Shimmer3R {:?}",
            version
        );
    }
    // Shimmer3 LogAndStream is at v1.01.x too: the version alone would say two.
    assert_eq!(count(Some(SHIMMER3), Some((3, 1, 1, 5))), 1);
    assert_eq!(count(Some(SHIMMER3), None), 1);
    // Firmware other than LogAndStream (ID 2), and other hardware.
    assert_eq!(count(Some(SHIMMER3R), Some((2, 1, 1, 17))), 1);
    assert_eq!(count(Some(58), Some((3, 1, 1, 17))), 1);
    // Until both versions are read the width is one, as the Java driver's
    // isSupportedUSBPluggedInStatus says; the handshake reads both before READY.
    assert_eq!(count(None, None), 1);
    assert_eq!(count(None, Some((3, 1, 1, 17))), 1);
    assert_eq!(count(Some(SHIMMER3R), None), 1);
}

#[test]
fn every_release_answers_a_status_read_whole_and_the_next_read_still_works() {
    // The regression this guards against: sized by the hardware alone, every Shimmer3R status would
    // be two bytes, and against v1.00.023 the second would swallow the checksum and the next reply.
    // Over a byte stream the whole handshake comes in 3-byte reads too.
    for release in RELEASES {
        for reads in [Reads::Whole, Reads::Of(3)] {
            let what = format!("{} in {:?}", release.name, reads);
            let mut entries = release.session();
            if let Reads::Of(n) = reads {
                entries = in_reads(entries, n);
            }
            let mut p = Traced::untraced();
            let (t, _) = handshake_on(&mut p, entries);
            assert_eq!(p.model().status_byte_count(), release.width, "{}", what);

            let asked = t + 1000;
            assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
            // Docked, RTC set, SD logging, SD card in.
            let reply = status_frame(&release.status(0x2D));
            let events = receive_in(&mut p, &reply, reads, asked + 30).concat();
            let s = statuses(&events);
            assert_eq!(s.len(), 1, "{}: {:?}", what, events);
            assert!(
                s[0].docked && s[0].sd_logging && !s[0].streaming,
                "{}",
                what
            );
            assert_eq!(s[0].usb_plugged_in, release.usb(), "{}", what);
            assert_eq!(
                events.len(),
                1,
                "{}: nothing dropped, no checksum mismatch",
                what
            );

            assert_eq!(
                p.read_battery(asked + 100).writes,
                vec![vec![GET_VBATT_COMMAND]],
                "{}",
                what
            );
            let reply = battery_frame(BATTERY_ADC, 0x40);
            let events = receive_in(&mut p, &reply, reads, asked + 130).concat();
            assert_eq!(events.len(), 1, "{}: {:?}", what, events);
            assert_eq!(batteries(&events)[0].adc, BATTERY_ADC, "{}", what);
            assert_eq!(p.state(), State::Ready);
        }
    }
}

#[test]
fn every_release_push_is_reported_once_all_of_it_has_come_and_the_next_command_still_works() {
    for release in RELEASES {
        for reads in [Reads::Whole, Reads::Of(3), Reads::Of(1)] {
            let what = format!("{} in {:?}", release.name, reads);
            let (mut p, t) = ready_as(&release);
            // Docked: the firmware pushes its status when the sensor is docked.
            let push = status_frame(&release.status(DOCKED));
            let per_read = receive_in(&mut p, &push, reads, t + 1000);

            let (last, before) = per_read.split_last().unwrap();
            assert!(before.iter().all(Vec::is_empty), "{}: {:?}", what, before);
            assert_eq!(last.len(), 1, "{}: {:?}", what, last);
            assert_eq!(
                statuses(last)[0],
                DeviceStatus {
                    docked: true,
                    sensing: false,
                    rtc_set: true,
                    sd_logging: false,
                    streaming: false,
                    sd_present: true,
                    sd_error: false,
                    red_led_on: false,
                    usb_plugged_in: release.usb(),
                    audio_recording: release.usb().map(|_| false),
                    audio_fault: release.usb().map(|_| false),
                },
                "{}",
                what
            );

            // The next command's bare ACK, cut the same way, is still its own.
            let at = t + 1100;
            assert_eq!(
                p.start_streaming(at).writes,
                vec![vec![START_STREAMING_COMMAND]]
            );
            let events = receive_in(&mut p, &ACK, reads, at + 20).concat();
            assert_eq!(
                events,
                vec![Event::StateChanged(State::Streaming)],
                "{}",
                what
            );
        }
    }
}

#[test]
fn a_push_during_the_handshake_is_read_by_the_versions_known_so_far() {
    // A push that comes before both versions are known is read at once, as the Java driver reads
    // it: one status byte until the firmware version is read (isSupportedUSBPluggedInStatus). So
    // from a release that sends two, the push before the firmware version loses its USB byte,
    // dropped as a stray byte, and the handshake goes on; after the firmware version it is read
    // whole. Status 0x25 is also GET_SHIMMER_VERSION_RESPONSE, which a push ahead of that reply
    // must not be taken for. Checksums are off until SET_CRC, which comes after the versions.
    for release in RELEASES {
        for (opcode, at) in [
            (GET_SHIMMER_VERSION_COMMAND_NEW, At::Ahead),
            (GET_SHIMMER_VERSION_COMMAND_NEW, At::OwnReadAfter), // the hardware known, not the width
            (INQUIRY_COMMAND, At::Behind),                       // both known, checksums on
        ] {
            let what = format!("{}, {:?} the reply to 0x{:02X}", release.name, at, opcode);
            let versions_known = opcode == INQUIRY_COMMAND;
            let mut push = [&[0xFF, 0x8A, 0x71][..], &release.status(DOCKED)].concat();
            if versions_known {
                push = with_crc(&push);
            }
            let mut entries = release.session();
            put(&mut entries, opcode, at, &push);
            let mut p = if release.hardware == SHIMMER3 && at == At::Ahead {
                Traced::new("status_pushed_ahead_of_the_hardware_version")
            } else {
                Traced::untraced()
            };

            let (_, events) = handshake_on(&mut p, entries);

            let (major, minor, internal) = release.version;
            assert_eq!(p.model().hardware_version, release.hardware, "{}", what);
            assert_eq!(
                p.model().firmware_version,
                (major as u16, minor, internal),
                "{}",
                what
            );
            assert!(!p.channels().is_empty(), "{}", what);
            // The push, and the handshake's own read, which comes before the inquiry.
            let s = statuses(&events);
            assert_eq!(s.len(), 2, "{}: {:?}", what, events);
            let (push, own) = if versions_known {
                (s[1], s[0])
            } else {
                (s[0], s[1])
            };
            assert_eq!(own.usb_plugged_in, release.usb(), "{}", what);
            assert!(push.docked && push.rtc_set && push.sd_present, "{}", what);
            if versions_known {
                assert_eq!(push.usb_plugged_in, release.usb(), "{}", what);
                assert!(discarded(&events).is_empty(), "{}: {:?}", what, events);
            } else {
                assert_eq!(push.usb_plugged_in, None, "{}", what);
                let dropped: &[&str] = if release.width == 2 {
                    &["1 unexpected byte(s) dropped"]
                } else {
                    &[]
                };
                assert_eq!(discarded(&events), dropped, "{}", what);
            }
        }
    }
}

// --- Reading the status bits ----------------------------------------------------------------

#[test]
fn each_status_bit_reads_as_its_own_field() {
    let fields = |s: DeviceStatus| {
        [
            s.docked,
            s.sensing,
            s.rtc_set,
            s.sd_logging,
            s.streaming,
            s.sd_present,
            s.sd_error,
            s.red_led_on,
        ]
    };
    // Each bit alone, so that a swapped pair cannot hide behind a shared fixture.
    for bit in 0..8 {
        let f = fields(DeviceStatus::from_bytes(&[1 << bit]));
        for (i, on) in f.iter().enumerate() {
            assert_eq!(*on, i == bit, "bit {} read as field {}", bit, i);
        }
    }
    let clear = DeviceStatus::from_bytes(&[0x00, 0x00]);
    assert_eq!(fields(clear), [false; 8]);
    assert_eq!(clear.usb_plugged_in, Some(false));
    // A Shimmer3 omits the second byte: USB not said, which is not USB unplugged.
    assert_eq!(DeviceStatus::from_bytes(&[0x21]).usb_plugged_in, None);
    assert_eq!(
        DeviceStatus::from_bytes(&[0x21, 0x00]).usb_plugged_in,
        Some(false)
    );
    assert_eq!(
        DeviceStatus::from_bytes(&[0x21, 0x01]).usb_plugged_in,
        Some(true)
    );
    // The Java driver reads only bit 0 of the second byte.
    assert_eq!(
        DeviceStatus::from_bytes(&[0x21, 0xFE]).usb_plugged_in,
        Some(false)
    );
}

// --- Replies, however they arrive -----------------------------------------------------------

#[test]
fn a_status_or_battery_reply_is_read_however_it_is_split_and_reported_once() {
    // Every reply is an event, asked for or not, so the point is that the answer is reported
    // once, whole, with nothing left over to spoil the next command's bare ACK.
    for (session, status, expected) in [
        (
            SHIMMER3R_SESSION,
            vec![RECORDING_DOCKED, 0x01],
            DeviceStatus {
                docked: true,
                sensing: true,
                rtc_set: true,
                sd_logging: true,
                streaming: false,
                sd_present: true,
                sd_error: false,
                red_led_on: false,
                usb_plugged_in: Some(true),
                audio_recording: Some(false),
                audio_fault: Some(false),
            },
        ),
        (
            SHIMMER3_SESSION,
            vec![RECORDING],
            DeviceStatus {
                docked: false,
                sensing: true,
                rtc_set: true,
                sd_logging: true,
                streaming: false,
                sd_present: true,
                sd_error: false,
                red_led_on: false,
                usb_plugged_in: None,
                audio_recording: None,
                audio_fault: None,
            },
        ),
    ] {
        for reads in [Reads::Whole, Reads::AfterTheAck, Reads::Of(3), Reads::Of(1)] {
            let what = format!("{} in {:?}", session, reads);
            let (mut p, t) = ready(session);
            let asked = t + 1000;

            assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
            let events = receive_in(&mut p, &status_frame(&status), reads, asked + 30).concat();
            assert_eq!(events, vec![Event::Status(expected)], "{}", what);

            assert_eq!(
                p.read_battery(asked + 100).writes,
                vec![vec![GET_VBATT_COMMAND]]
            );
            let reply = battery_frame(BATTERY_ADC, 0x40);
            let events = receive_in(&mut p, &reply, reads, asked + 130).concat();
            assert_eq!(events.len(), 1, "{}: {:?}", what, events);
            let b = batteries(&events)[0];
            assert_eq!(b.adc, BATTERY_ADC);
            assert!((b.volts - 3.7284).abs() < 1e-4, "{}: {} V", what, b.volts);
            assert!(
                (0.0..=100.0).contains(&b.percent),
                "{}: {} %",
                what,
                b.percent
            );
            assert_eq!(b.charging_text(), "fully charged");

            assert_eq!(
                p.start_streaming(asked + 200).writes,
                vec![vec![START_STREAMING_COMMAND]]
            );
            let events = receive_in(&mut p, &ACK, reads, asked + 220).concat();
            assert_eq!(
                events,
                vec![Event::StateChanged(State::Streaming)],
                "{}",
                what
            );
        }
    }
}

#[test]
fn a_message_behind_a_reply_in_the_same_read_is_left_whole() {
    let mut p = Traced::new("replies_and_pushes_in_one_read");
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);

    // The battery reply is fixed-width: a push right behind it is the host's only news that the
    // sensor was docked.
    assert_eq!(
        p.read_battery(t + 1000).writes,
        vec![vec![GET_VBATT_COMMAND]]
    );
    let read = [battery_frame(BATTERY_ADC, 0x40), status_frame(&[DOCKED])].concat();
    let out = p.receive(&read, t + 1030);
    assert!(
        matches!(out.events[..], [Event::Battery(b), Event::Status(s)] if b.adc == BATTERY_ADC && s.docked),
        "{:?}",
        out.events
    );

    // The status reply with a push behind it: the reply, then the push.
    assert_eq!(
        p.read_status(t + 2000).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    let read = [status_frame(&[RECORDING]), status_frame(&[DOCKED])].concat();
    let out = p.receive(&read, t + 2030);
    assert_eq!(
        statuses(&out.events),
        vec![
            DeviceStatus::from_bytes(&[RECORDING]),
            DeviceStatus::from_bytes(&[DOCKED])
        ]
    );
    assert_eq!(out.events.len(), 2, "{:?}", out.events);

    // Two pushes back to back, with nothing asked: in order.
    let read = [status_frame(&[UNDOCKED]), status_frame(&[DOCKED])].concat();
    let out = p.receive(&read, t + 3000);
    let docked: Vec<bool> = statuses(&out.events).iter().map(|s| s.docked).collect();
    assert_eq!(docked, vec![false, true]);
    assert_eq!(out.events.len(), 2, "{:?}", out.events);

    // A battery reply nobody asked for (a late one) is a battery, not a status.
    let out = p.receive(&battery_frame(BATTERY_ADC, 0x40), t + 4000);
    assert!(
        matches!(out.events[..], [Event::Battery(_)]),
        "{:?}",
        out.events
    );
    assert_eq!(p.state(), State::Ready);

    // A Shimmer3R's two-byte push behind its battery reply, over a byte stream.
    let (mut p, t) = ready(SHIMMER3R_SESSION);
    p.read_battery(t + 1000);
    let read = [
        battery_frame(BATTERY_ADC, 0x40),
        status_frame(&[0x00, 0x00]),
    ]
    .concat();
    let events = receive_in(&mut p, &read, Reads::Of(3), t + 1030).concat();
    assert!(
        matches!(events[..], [Event::Battery(_), Event::Status(s)] if s.usb_plugged_in == Some(false)),
        "{:?}",
        events
    );
}

// --- Replies that do not come whole ---------------------------------------------------------

#[test]
fn an_answer_short_of_its_second_status_byte_is_given_up_and_the_next_read_still_works() {
    // A Shimmer3R on LogAndStream v1.00.024 or later sends two status bytes, so one is a message
    // cut short. The library times out rather than report USB as not said, without an error, as
    // for any status read that goes unanswered.
    let mut p = Traced::new("status_answer_short_of_a_byte");
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let asked = t + 1000;
    assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
    let short = with_crc(&[0xFF, 0x8A, 0x71, RECORDING_DOCKED]);
    assert_ne!(short[4], 0xFF, "a checksum that is not an ACK");

    assert!(
        p.receive(&short, asked + 30).is_empty(),
        "waits for the rest"
    );
    let out = p.tick(asked + DEFAULT_TIMEOUT_MS);

    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "no response to GET_STATUS within 2000 ms; carrying on".into()
        )]
    );
    assert_eq!(p.state(), State::Ready);
    // What was left of the answer goes before the next reply, which is read whole.
    let next = asked + DEFAULT_TIMEOUT_MS + 100;
    assert_eq!(p.read_battery(next).writes, vec![vec![GET_VBATT_COMMAND]]);
    let out = p.receive(&battery_frame(BATTERY_ADC, 0x40), next + 30);
    assert_eq!(discarded(&out.events), vec!["4 unexpected byte(s) dropped"]);
    assert_eq!(batteries(&out.events)[0].adc, BATTERY_ADC);
}

#[test]
fn a_read_answered_with_its_ack_alone_is_given_up_without_an_error() {
    // The library carries on, without an error: the status and the battery are only reported.
    // The firmware sends the ACK, the reply and one checksum over both as one message, so the ACK
    // comes alone, without a checksum of its own, when the rest is lost.
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        for (command, name) in [
            (GET_STATUS_COMMAND, "GET_STATUS"),
            (GET_VBATT_COMMAND, "GET_VBATT"),
        ] {
            let (mut p, t) = ready(session);
            let asked = t + 1000;
            let out = if command == GET_STATUS_COMMAND {
                p.read_status(asked)
            } else {
                p.read_battery(asked)
            };
            assert_eq!(out.writes, vec![vec![command]]);
            let out = p.receive(&[0xFF], asked + 30);
            assert!(out.is_empty(), "{} {}: {:?}", session, name, out.events);

            let out = p.tick(asked + DEFAULT_TIMEOUT_MS);

            assert_eq!(
                out.events,
                vec![Event::Discarded(format!(
                    "no response to {} within 2000 ms; carrying on",
                    name
                ))],
                "{}",
                session
            );
            assert_eq!(p.state(), State::Ready);
        }
    }
}

#[test]
fn a_hardware_version_reply_cut_short_is_not_taken_for_a_hardware_version() {
    // [ACK][0x25] and no version byte: not reported as hardware 0. The library waits for the
    // byte, asks again when it does not come, and reads the second answer.
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let asked = START_MS + SETTLE_MS;
    assert_eq!(
        p.tick(asked).writes,
        vec![vec![GET_SHIMMER_VERSION_COMMAND_NEW]]
    );
    assert!(p.receive(&[0xFF, 0x25], asked + 10).is_empty());

    let out = p.tick(asked + DEFAULT_TIMEOUT_MS);
    assert_eq!(
        discarded(&out.events),
        vec!["no response to GET_SHIMMER_VERSION within 2000 ms; asking again"]
    );
    assert_eq!(out.writes, vec![vec![GET_SHIMMER_VERSION_COMMAND_NEW]]);
    assert_eq!(p.model().hardware_version, 0, "not yet read");

    let out = p.receive(&[0xFF, 0x25, SHIMMER3R], asked + DEFAULT_TIMEOUT_MS + 10);
    assert_eq!(discarded(&out.events), vec!["1 unexpected byte(s) dropped"]);
    assert_eq!(p.model().hardware_version, SHIMMER3R);
    assert_eq!(p.state(), State::Connecting);
}

#[test]
fn a_push_short_of_a_byte_while_streaming_is_dropped_by_its_checksum() {
    // The second status byte lost on the way: the push's checksum no longer matches, and the
    // stream framer drops it and finds the next packet. The complete push after it is reported.
    let (mut p, t0) = ready(SHIMMER3R_SESSION);
    start(&mut p, t0);
    let size = p.model().packet_size;
    let (whole, short) = short_push();
    assert!(
        ![0x00, 0xFF].contains(&short[4]),
        "a checksum that is not a header"
    );

    let read = [
        packet(size, 0x11),
        short,
        packet(size, 0x22),
        whole,
        packet(size, 0x33),
    ]
    .concat();
    let out = p.receive(&read, t0 + 1000);

    assert_eq!(samples(&out.events), 3);
    assert_eq!(statuses(&out.events), vec![SD_LOGGING_USB_IN]);
    assert_eq!(discarded(&out.events), vec!["5 unexpected byte(s) dropped"]);
}

/// SD logging, an SD card in, USB plugged in.
const SD_LOGGING_USB_IN: DeviceStatus = DeviceStatus {
    docked: false,
    sensing: false,
    rtc_set: false,
    sd_logging: true,
    streaming: false,
    sd_present: true,
    sd_error: false,
    red_led_on: false,
    usb_plugged_in: Some(true),
    audio_recording: Some(false),
    audio_fault: Some(false),
};

/// A Shimmer3R's push of SD_LOGGING_USB_IN, whole and with its second status byte lost: the
/// checksum the firmware put on the whole push follows the first status byte. Its bit 0 is not
/// the USB bit sent, so a checksum read as the second status byte shows.
fn short_push() -> (Vec<u8>, Vec<u8>) {
    let whole = status_frame(&[0x28, 0x01]);
    let short = [&whole[..4], &whole[5..]].concat();
    assert_eq!(short[4] & 0x01, 0x00);
    (whole, short)
}

#[test]
fn a_push_short_of_a_byte_while_ready_is_not_reported() {
    // A push one status byte short, while READY, must not be reported with USB as not said. With
    // checksums on, the library can tell, as its stream framer does while streaming (above): the
    // short push fails its checksum and is dropped a byte at a time, up to the [ACK][0x8A] that
    // starts the next push, and the complete push after it is reported.
    let (mut p, t) = ready(SHIMMER3R_SESSION);
    let (whole, short) = short_push();

    let mut events = p.receive(&short, t + 1000).events;
    events.extend(p.receive(&whole, t + 1010).events);

    assert_eq!(statuses(&events), vec![SD_LOGGING_USB_IN], "{:?}", events);
    assert!(
        matches!(events.last(), Some(Event::Status(_))),
        "the complete push is the last thing reported: {:?}",
        events
    );
    assert_eq!(
        p.read_battery(t + 1100).writes,
        vec![vec![GET_VBATT_COMMAND]]
    );
    let out = p.receive(&battery_frame(BATTERY_ADC, 0x40), t + 1130);
    assert_eq!(batteries(&out.events).len(), 1, "{:?}", out.events);
}

#[test]
fn bytes_no_reply_explains_are_dropped_and_the_next_read_still_works() {
    let (mut p, t) = ready(SHIMMER3R_SESSION);
    // A stray NACK with no command in flight.
    let out = p.receive(&[0xFE], t + 1000);
    assert_eq!(discarded(&out.events), vec!["1 unexpected byte(s) dropped"]);
    // What starts as a status without its ACK prefix (which the firmware sends once a host has
    // turned the prefix off) but fails its checksum: noise. One whose checksum checks out is
    // reported (below).
    let mut bad = with_crc(&[0x8A, 0x71, 0x01, 0x01]);
    *bad.last_mut().unwrap() ^= 0x01;
    assert!(
        ![0x00, 0x8A, 0xFF].contains(&bad[4]),
        "a checksum that starts nothing"
    );
    let out = p.receive(&bad, t + 1010);
    assert_eq!(discarded(&out.events), vec!["5 unexpected byte(s) dropped"]);
    assert!(statuses(&out.events).is_empty());

    assert_eq!(
        p.read_status(t + 1100).writes,
        vec![vec![GET_STATUS_COMMAND]]
    );
    let out = p.receive(&status_frame(&[DOCKED, 0x00]), t + 1130);
    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert!(statuses(&out.events)[0].docked);
}

#[test]
fn a_push_without_its_ack_prefix_is_reported_as_one_with_it_is() {
    // The firmware leaves the prefix off where a host before this one turned it off and the link
    // dropped without the firmware seeing it (log-and-stream-common
    // docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §5.4); its checksum is then over the rest. Whole,
    // and a byte at a time, while READY; tests/logandstream/framing.rs has it before an ACK and
    // while streaming.
    let push = with_crc(&[0x8A, 0x71, DOCKED, 0x01]);
    for whole in [true, false] {
        let (mut p, t) = ready(SHIMMER3R_SESSION);
        let events: Vec<Event> = if whole {
            p.receive(&push, t + 1000).events
        } else {
            push.iter()
                .flat_map(|b| p.receive(&[*b], t + 1000).events)
                .collect()
        };
        assert_eq!(
            statuses(&events),
            vec![DeviceStatus::from_bytes(&[DOCKED, 0x01])],
            "whole {}: {:?}",
            whole,
            events
        );
        assert!(
            discarded(&events).is_empty(),
            "whole {}: {:?}",
            whole,
            events
        );
        // And the next read is answered.
        assert_eq!(
            p.read_status(t + 1100).writes,
            vec![vec![GET_STATUS_COMMAND]]
        );
        let out = p.receive(&status_frame(&[UNDOCKED, 0x00]), t + 1130);
        assert_eq!(out.events.len(), 1, "{:?}", out.events);
        assert!(!statuses(&out.events)[0].docked);
    }
}

// --- Reads asked together, while streaming, and a link that goes ----------------------------

#[test]
fn reads_asked_together_go_once_and_reads_asked_in_turn_each_go() {
    // A read already on its way answers a second request for it, so two reads asked together go
    // once. Nothing else is written: the versions were read once, by the handshake.
    let (mut p, t) = ready(SHIMMER3_SESSION);
    let asked = t + 1000;
    assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
    assert!(p.read_status(asked + 1).writes.is_empty(), "asked together");
    let out = p.receive(&status_frame(&[DOCKED]), asked + 30);
    assert_eq!(
        statuses(&out.events),
        vec![DeviceStatus::from_bytes(&[DOCKED])]
    );
    assert_eq!(
        p.read_status(asked + 100).writes,
        vec![vec![GET_STATUS_COMMAND]],
        "asked in turn"
    );
    let out = p.receive(&status_frame(&[UNDOCKED]), asked + 130);
    assert_eq!(
        statuses(&out.events),
        vec![DeviceStatus::from_bytes(&[UNDOCKED])]
    );

    assert_eq!(
        p.read_battery(asked + 200).writes,
        vec![vec![GET_VBATT_COMMAND]]
    );
    assert!(
        p.read_battery(asked + 201).writes.is_empty(),
        "asked together"
    );
    let out = p.receive(&battery_frame(0x0A00, 0x40), asked + 230);
    assert_eq!(batteries(&out.events)[0].adc, 0x0A00);
    assert_eq!(
        p.read_battery(asked + 300).writes,
        vec![vec![GET_VBATT_COMMAND]],
        "asked in turn"
    );
    let out = p.receive(&battery_frame(0x0A10, 0x40), asked + 330);
    assert_eq!(batteries(&out.events)[0].adc, 0x0A10);
}

#[test]
fn a_shimmer3_status_is_read_while_it_streams() {
    // A Shimmer3's status is read while it streams, as the Java driver's readStatusLogAndStream
    // reads it: its one-byte reply comes among the packets.
    let mut p = Traced::new("shimmer3_status_read_while_streaming");
    let t0 = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    start(&mut p, t0);
    let size = p.model().packet_size;
    let asked = t0 + 1000;
    assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);

    // RTC set, streaming, SD card in.
    let read = [
        packet(size, 0x11),
        status_frame(&[0x34]),
        packet(size, 0x22),
    ]
    .concat();
    let out = p.receive(&read, asked + 40);

    assert_eq!(samples(&out.events), 2);
    let s = statuses(&out.events);
    assert_eq!(s.len(), 1, "{:?}", out.events);
    assert!(s[0].streaming && s[0].rtc_set && s[0].sd_present && !s[0].docked);
    assert_eq!(s[0].usb_plugged_in, None);
    assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
    p.stop_streaming(asked + 100);
    p.receive(&ACK, asked + 120);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_status_read_before_the_device_is_connected_is_ignored() {
    let mut p = Traced::untraced();
    let out = p.read_status(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "read_status() called in state Disconnected; ignored".into()
        )]
    );
}

#[test]
fn a_lost_link_ends_the_reads_on_their_way_and_those_waiting_their_turn() {
    // READY: a status read in flight, and a battery read waiting for it.
    let (mut p, t) = ready(SHIMMER3_SESSION);
    let asked = t + 1000;
    assert_eq!(p.read_status(asked).writes, vec![vec![GET_STATUS_COMMAND]]);
    assert!(
        p.read_battery(asked + 1).writes.is_empty(),
        "waits its turn"
    );

    let out = p.link_lost("dropped", asked + 10);

    assert_eq!(
        out.events,
        vec![
            Event::LinkLost("dropped".into()),
            Event::StateChanged(State::Disconnected)
        ]
    );
    assert_eq!(p.next_deadline(), None, "nothing left waiting");
    assert!(
        p.tick(asked + 60_000).is_empty(),
        "the battery read never goes"
    );
    assert!(
        p.receive(&status_frame(&[DOCKED]), asked + 20).is_empty(),
        "a late reply reaches nobody"
    );
    assert!(p.read_status(asked + 30).is_empty());

    // Streaming: a battery read whose reply is awaited among the packets.
    let (mut p, t0) = ready(SHIMMER3R_SESSION);
    start(&mut p, t0);
    assert_eq!(
        p.read_battery(t0 + 1000).writes,
        vec![vec![GET_VBATT_COMMAND]]
    );
    p.link_lost("dropped", t0 + 1010);
    assert_eq!(p.next_deadline(), None);
    assert!(p
        .receive(&battery_frame(BATTERY_ADC, 0x40), t0 + 1020)
        .is_empty());
}
