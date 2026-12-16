//! The handshake against a device still in an earlier link's checksum mode.
//!
//! The firmware (log-and-stream-common `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §3.3, §8.1)
//! turns its checksum mode off at boot and on a disconnect it sees, not on connect, so a host that
//! comes back over a link the firmware never saw drop (Web Bluetooth's `disconnect()`, iOS) finds
//! the previous link's mode, and "cannot count on the mode being off when it connects". SET_CRC 0
//! brings it back (§8.2); its ACK is a bare 0xFF whatever mode was in force, as the firmware
//! switches the mode before it composes the ACK (`Comms/shimmer_bt_uart.c`, ShimBt_processCmd,
//! ShimBt_sendRsp).
//!
//! The scripted device answers each command as the recorded Shimmer3R did, framed in whatever mode
//! it is in, starting in a previous link's: not streaming, so the core sends no STOP and no early
//! SET_CRC 0. The default handshake (SET_CRC 1) brings it into step; so must a handshake with
//! checksums off (`set_handshake_crc_mode(0)`), by sending SET_CRC 0.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::{
    Event, SET_CRC_COMMAND, SET_RWC_COMMAND, START_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;

/// A frame as the device sends it with `crc_bytes` of checksum.
fn framed(frame: &[u8], crc_bytes: usize) -> Vec<u8> {
    [frame, &crc(frame)[..crc_bytes]].concat()
}

/// The recorded Shimmer3R handshake as (command, its reply's frame without the checksum), up to
/// START_STREAMING.
fn recorded_replies() -> Vec<(Vec<u8>, Vec<u8>)> {
    let entries = load_session(SHIMMER3R_SESSION);
    let mut out = Vec::new();
    let mut mode = 0usize;
    let mut i = 0;
    while i < entries.len() {
        if !entries[i].tx {
            i += 1;
            continue;
        }
        let tx = entries[i].data.clone();
        let rx: Vec<&Entry> = entries[i + 1..].iter().take_while(|e| !e.tx).collect();
        if tx.first() == Some(&START_STREAMING_COMMAND) {
            break;
        }
        if tx.first() == Some(&SET_CRC_COMMAND) {
            mode = tx[1] as usize;
        }
        let reply: Vec<u8> = rx.iter().flat_map(|e| e.data.clone()).collect();
        let frame = if reply.is_empty() {
            reply
        } else {
            let (frame, checksum) = reply.split_at(reply.len() - mode);
            assert_eq!(checksum, &crc(frame)[..mode], "one frame per reply");
            frame.to_vec()
        };
        out.push((tx, frame));
        i += 1 + rx.len();
    }
    out
}

/// A device that answers as the recorded one did, in the checksum mode it is in.
struct StaleDevice {
    replies: Vec<(Vec<u8>, Vec<u8>)>,
    mode: usize,
}

impl StaleDevice {
    fn left_in(mode: usize) -> Self {
        StaleDevice {
            replies: recorded_replies(),
            mode,
        }
    }

    fn answer(&mut self, write: &[u8]) -> Option<Vec<u8>> {
        if write[0] == SET_CRC_COMMAND {
            // Switched before the ACK is composed; 3 and above taken as off.
            self.mode = if write[1] <= 2 { write[1] as usize } else { 0 };
            return Some(framed(&[0xFF], self.mode));
        }
        let (_, frame) = self.replies.iter().find(|(tx, _)| {
            tx[0] == write[0] && (write[0] == SET_RWC_COMMAND || tx.as_slice() == write)
        })?;
        if frame.is_empty() {
            return None;
        }
        Some(framed(frame, self.mode))
    }
}

/// The handshake against the device, each reply 20 ms after its command; the time it ended.
fn handshake_against(p: &mut Traced, dev: &mut StaleDevice) -> u64 {
    let mut now = START_MS;
    let mut pending: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut out = p.connect(now);
    for _ in 0..10_000 {
        for w in out.writes {
            if let Some(r) = dev.answer(&w) {
                pending.push((now + 20, r));
            }
        }
        if matches!(p.state(), State::Ready | State::Failed) {
            return now;
        }
        out = if !pending.is_empty() {
            let (t, data) = pending.remove(0);
            now = now.max(t);
            p.receive(&data, now)
        } else if let Some(d) = p.next_deadline() {
            now = d;
            p.tick(now)
        } else {
            panic!("the handshake stalled in {:?}", p.state());
        };
    }
    panic!("the handshake did not end");
}

/// A stream started after the handshake, three packets framed in the device's mode: how many
/// samples came out, and what was discarded.
fn samples_after(p: &mut Traced, dev: &StaleDevice, t: u64) -> (usize, Vec<String>) {
    p.start_streaming(t + 100);
    p.receive(&framed(&[0xFF], dev.mode), t + 120);
    let mut stream = Vec::new();
    for n in 1..=3u8 {
        let mut packet = vec![0x00];
        packet.extend(std::iter::repeat_n(n, 23));
        stream.extend(framed(&packet, dev.mode));
    }
    stream.push(0x00); // the next packet's start, so a packet is taken without checksums too
    let out = p.receive(&stream, t + 130);
    let samples = out
        .events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count();
    let discarded = out
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.clone()),
            _ => None,
        })
        .collect();
    (samples, discarded)
}

/// The default handshake's SET_CRC 1 brings a device left at one byte or two into step: every
/// sample of the stream after it comes out.
#[test]
fn the_default_handshake_brings_a_device_left_in_another_mode_into_step() {
    for left in [1, 2] {
        let mut p = Traced::untraced();
        let mut dev = StaleDevice::left_in(left);
        let t = handshake_against(&mut p, &mut dev);
        assert_eq!(p.state(), State::Ready, "left in {}", left);
        assert_eq!(
            (p.crc_mode() as usize, dev.mode),
            (1, 1),
            "left in {}",
            left
        );
        let (samples, discarded) = samples_after(&mut p, &dev, t);
        assert_eq!(samples, 3, "left in {}: {:?}", left, discarded);
    }
}

/// A handshake with checksums off sends SET_CRC 0, once, so the core and a device left at one
/// byte or two agree on the mode after it, and every sample of the stream comes out. Without it
/// the device kept its mode while the core framed for none, and none of the three samples came
/// out.
#[test]
fn a_handshake_with_checksums_off_turns_off_a_mode_the_device_kept() {
    for left in [1, 2] {
        let mut p = Traced::untraced();
        p.set_handshake_crc_mode(0, START_MS - 100);
        let mut dev = StaleDevice::left_in(left);
        let t = handshake_against(&mut p, &mut dev);
        assert_eq!(p.state(), State::Ready, "left in {}", left);
        let crc_writes: Vec<Vec<u8>> = p
            .writes()
            .into_iter()
            .filter(|w| w[0] == SET_CRC_COMMAND)
            .collect();
        let modes = (p.crc_mode() as usize, dev.mode);
        let (samples, discarded) = samples_after(&mut p, &dev, t);
        assert_eq!(
            modes,
            (0, 0),
            "left in {}: the core and the device disagree on the mode; {} of 3 samples, SET_CRC \
             writes {:?}, discarded {:?}",
            left,
            samples,
            crc_writes,
            discarded
        );
        assert_eq!(samples, 3, "left in {}: {:?}", left, discarded);
        assert_eq!(
            crc_writes,
            vec![vec![SET_CRC_COMMAND, 0]],
            "left in {}",
            left
        );
    }
}
