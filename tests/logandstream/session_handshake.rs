//! The handshake as a byte stream hands it over: a status push that comes before the versions,
//! cut into 3-byte and 1-byte reads; every reply of the recorded handshakes a byte per read; the
//! configuration bytes it reads, and the MAC address among them; and a link lost while it reads
//! the expansion board.
//!
//! The reference is the Java driver. Until both versions are read, a status is one byte, as its
//! isSupportedUSBPluggedInStatus says (ShimmerBluetooth.java:2720), and it is read as soon as that
//! byte is in (processInstreamResponse, ShimmerBluetooth.java:1351-1360); the MAC address is
//! configuration bytes 224-229 (ConfigByteLayoutShimmer3.idxMacAddress, 128 + 96).

use crate::common;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::DeviceStatus;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_DAUGHTER_CARD_ID_COMMAND, GET_FW_VERSION_COMMAND, GET_INFOMEM_COMMAND,
    GET_SHIMMER_VERSION_COMMAND_NEW, GET_STATUS_COMMAND, SETTLE_MS,
};

const START_MS: u64 = 1790960000000;
const SHIMMER3R: u8 = 10;
const SHIMMER3: u8 = 3;
/// Docked, RTC set, SD card in.
const DOCKED: u8 = 0x25;

/// A firmware release, and how many status bytes it sends: Shimmer3R LogAndStream added the
/// second (USB plugged in) in v1.00.024, and no Shimmer3 release sends it.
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
        name: "Shimmer3R LogAndStream v1.00.023",
        hardware: SHIMMER3R,
        version: (1, 0, 23),
        width: 1,
    },
    Release {
        name: "Shimmer3R LogAndStream v1.00.024",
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
        name: "Shimmer3 LogAndStream v1.01.005",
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

/// What a handshake produced: every write, and every event.
struct Handshake {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
}

/// Connects at START_MS and answers each write with the RX entries recorded after it, delayed as
/// recorded, ticking through the protocol's deadlines, until READY.
fn handshake_on(p: &mut Traced, entries: Vec<Entry>) -> Handshake {
    let mut responder = SessionResponder::new(entries);
    let mut pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>> = BinaryHeap::new();
    let mut order = 0;
    let mut done = Handshake {
        writes: Vec::new(),
        events: Vec::new(),
    };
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
        done.writes.extend(out.writes);
        done.events.extend(out.events);
        if p.state() == State::Ready {
            return done;
        }
        assert_ne!(
            p.state(),
            State::Failed,
            "the handshake failed: {:?}",
            done.events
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

fn statuses(events: &[Event]) -> Vec<DeviceStatus> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Status(s) => Some(*s),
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

fn initialised(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Initialised(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

// --- A status push before the versions ----------------------------------------------------------

#[test]
fn a_push_before_the_versions_is_read_as_one_status_byte_however_a_byte_stream_cuts_it() {
    // The firmware pushes its status when the sensor is docked, here just ahead of the hardware
    // version's reply, and the reads cut both anywhere. Before the versions are read the status is
    // one byte, so from a release that sends two the push loses its USB byte, which is dropped as
    // a stray byte ahead of the reply's ACK; nothing else is lost, and the handshake goes on.
    for release in RELEASES {
        for n in [3, 1] {
            let what = format!("{} in {}-byte reads", release.name, n);
            let push = [&[0xFF, 0x8A, 0x71][..], &release.status(DOCKED)].concat();
            let mut entries = release.session();
            let tx = entries
                .iter()
                .position(|e| e.tx && e.data == [GET_SHIMMER_VERSION_COMMAND_NEW])
                .unwrap();
            entries[tx + 1].data.splice(0..0, push);
            let mut p = Traced::untraced();

            let done = handshake_on(&mut p, in_reads(entries, n));

            let (major, minor, internal) = release.version;
            assert_eq!(p.model().hardware_version, release.hardware, "{}", what);
            assert_eq!(
                p.model().firmware_version,
                (major as u16, minor, internal),
                "{}",
                what
            );
            // The push, then the handshake's own read.
            let s = statuses(&done.events);
            assert_eq!(s.len(), 2, "{}: {:?}", what, done.events);
            assert!(s[0].docked && s[0].rtc_set && s[0].sd_present, "{}", what);
            assert_eq!(s[0].usb_plugged_in, None, "{}", what);
            assert_eq!(
                s[1].usb_plugged_in.is_some(),
                release.width == 2,
                "{}",
                what
            );
            let dropped: &[&str] = if release.width == 2 {
                &["1 unexpected byte(s) dropped"]
            } else {
                &[]
            };
            assert_eq!(discarded(&done.events), dropped, "{}", what);
            assert_eq!(initialised(&done.events).len(), 1, "{}", what);
        }
    }
}

#[test]
fn a_one_byte_push_before_the_versions_is_reported_as_soon_as_its_byte_comes() {
    // Docked, SD card in, a byte at a time. The status is reported with the read that brings its
    // one byte, not held for the byte after it, and the reply behind it is read as usual.
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let asked = START_MS + SETTLE_MS;
    assert_eq!(
        p.tick(asked).writes,
        vec![vec![GET_SHIMMER_VERSION_COMMAND_NEW]]
    );
    for (i, b) in [0xFF, 0x8A, 0x71].into_iter().enumerate() {
        assert!(p.receive(&[b], asked + 10 + i as u64).is_empty());
    }

    let out = p.receive(&[0x21], asked + 13);

    assert_eq!(
        out.events,
        vec![Event::Status(DeviceStatus {
            docked: true,
            sensing: false,
            rtc_set: false,
            sd_logging: false,
            streaming: false,
            sd_present: true,
            sd_error: false,
            red_led_on: false,
            usb_plugged_in: None,
            audio_recording: None,
            audio_fault: None,
        })]
    );
    assert!(out.writes.is_empty());
    let out = p.receive(&[0xFF, 0x25, SHIMMER3R], asked + 20);
    assert_eq!(out.writes, vec![vec![GET_FW_VERSION_COMMAND]]);
    assert!(out.events.is_empty(), "{:?}", out.events);
    assert_eq!(p.model().hardware_version, SHIMMER3R);
}

// --- Every reply a byte at a time ---------------------------------------------------------------

#[test]
fn every_reply_of_the_handshake_a_byte_per_read_leaves_the_device_as_whole_replies_do() {
    // The versions, the expansion board, the configuration (InfoMem), the pressure coefficients,
    // the calibration dump, the battery and the inquiry, each a byte per read: every reply that
    // carries its own length is reassembled, and the device is the same as from whole replies.
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let mut whole = Traced::untraced();
        let expected = handshake_on(&mut whole, load_session(session));
        let mut bytewise = Traced::untraced();

        let done = handshake_on(&mut bytewise, in_reads(load_session(session), 1));

        assert_eq!(done.writes, expected.writes, "{}", session);
        assert_eq!(done.events, expected.events, "{}", session);
        assert!(discarded(&done.events).is_empty(), "{}", session);
        assert_eq!(
            format!("{:?}", bytewise.model()),
            format!("{:?}", whole.model()),
            "{}",
            session
        );
        assert_eq!(bytewise.model().config.len(), 384, "{}", session);
        assert!(!bytewise.channels().is_empty(), "{}", session);
    }
}

// --- The configuration bytes --------------------------------------------------------------------

#[test]
fn the_configuration_the_handshake_reads_holds_the_mac_address_at_bytes_224_to_229() {
    // Every firmware the library accepts addresses the configuration flat, from 0, in three
    // 128-byte reads. Read from anywhere else, bytes 224-229 would be other settings. The two
    // recorded units' MAC addresses are in their recordings' headers.
    for (session, mac) in [
        (SHIMMER3R_SESSION, [0xE7, 0x47, 0xAA, 0x7D, 0x2F, 0x31]),
        (SHIMMER3_SESSION, [0xE8, 0xEB, 0x1B, 0x71, 0x3E, 0x36]),
    ] {
        let mut p = Traced::untraced();

        let done = handshake_on(&mut p, load_session(session));

        let reads: Vec<&Vec<u8>> = done
            .writes
            .iter()
            .filter(|w| w[0] == GET_INFOMEM_COMMAND)
            .collect();
        assert_eq!(
            reads,
            [
                &vec![GET_INFOMEM_COMMAND, 0x80, 0x00, 0x00],
                &vec![GET_INFOMEM_COMMAND, 0x80, 0x80, 0x00],
                &vec![GET_INFOMEM_COMMAND, 0x80, 0x00, 0x01],
            ],
            "{}",
            session
        );
        assert_eq!(p.model().config[224..230], mac, "{}", session);
    }
}

// --- A link lost during the handshake -----------------------------------------------------------

#[test]
fn a_link_lost_while_the_expansion_board_is_read_leaves_the_device_unready() {
    // The board read is part of the handshake, not a read it can do without: lost there, the
    // device is never INITIALISED, its board is never set, and the reply that comes late reaches
    // nobody.
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let mut t = START_MS + SETTLE_MS;
    assert_eq!(
        p.tick(t).writes,
        vec![vec![GET_SHIMMER_VERSION_COMMAND_NEW]]
    );
    t += 20;
    assert_eq!(
        p.receive(&[0xFF, 0x25, SHIMMER3], t).writes,
        vec![vec![GET_FW_VERSION_COMMAND]]
    );
    t += 20;
    // LogAndStream v1.01.003.
    let out = p.receive(&[0xFF, 0x2F, 0x03, 0x00, 0x01, 0x00, 0x01, 0x03], t);
    assert_eq!(
        out.writes,
        vec![vec![GET_DAUGHTER_CARD_ID_COMMAND, 0x03, 0x00]]
    );
    t += 10;

    let out = p.link_lost("dropped", t);

    assert_eq!(
        out.events,
        vec![
            Event::LinkLost("dropped".into()),
            Event::StateChanged(State::Disconnected)
        ]
    );
    assert!(out.writes.is_empty());
    assert_eq!(p.next_deadline(), None);
    let late: Output = p.receive(&[0xFF, 0x65, 0x03, 48, 4, 2], t + 10);
    assert!(late.is_empty(), "{:?}", late.events);
    assert!(p.tick(t + 10_000).is_empty());
    assert_eq!(p.model().expansion_board, [0, 0, 0], "never set");
    assert_eq!(p.state(), State::Disconnected);
}
