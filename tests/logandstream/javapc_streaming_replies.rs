//! Replies among the data packets, as the Java driver's ShimmerDriverPC tests and Android's
//! ShimmerAndroidInstrumentDriver tests script them: a bare ACK with its checksum between packets
//! (API_00027, AAPI_00002), a status the firmware pushes while another reply is awaited
//! (API_00030, AAPI_00003), and replies that come with no packet before them, in the pause the
//! firmware makes in its packets (API_00032, AAPI_00005). Their scenarios are kept: the same
//! 9-byte packets, whose payload holds a 0x00 and a 0xFF a resynchronising parser would take for
//! a frame's start, the same replies, each checksum mode, and the bytes arriving in reads of every
//! size, one byte at a time as the Java driver's IO thread reads them and in whatever reads
//! Android's parser gets.
//!
//! The reference is the Java driver's streaming parser: ShimmerBluetooth.processWhileStreaming,
//! processPacket, processAckAtStartOfBuffer and isBareAckCrcSoFar. Android's Shimmer.java overrides
//! that parser; its tests expect what the Java driver's do, except where a case says otherwise.
//!
//! The framing goes through `DataPacketFramer`, told what is awaited as the protocol tells it, and
//! the sessions through the protocol, against the recorded Shimmer3R (checksums on, one byte, and
//! two status bytes). The commands those tests send mid-stream (SET_RWC, START_LOGGING_ONLY,
//! STOP_LOGGING_ONLY, GET_DIR) are not the library's: the one command it sends a streaming device
//! that is answered by a bare ACK is STOP_STREAMING, and after that ACK the bytes are no longer
//! stream. So where the Java stream goes on past an ACK, the framer is asked to go on
//! (`push(&[])`), as its own documentation allows.

use crate::common;

use common::*;
use shimmer_host_core::common::battery::BatteryStatus;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::framing::{DataPacketFramer, Frame};
use shimmer_host_core::logandstream::model::DeviceStatus;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_VBATT_COMMAND, INSTREAM_CMD_RESPONSE, START_STREAMING_COMMAND,
    STATUS_RESPONSE, STOP_STREAMING_COMMAND, VBATT_RESPONSE,
};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const DATA_PACKET: u8 = 0x00;
/// The Java tests' packets: a 3-byte timestamp and three 2-byte channels after the header.
const PACKET_SIZE: usize = 9;
/// The recorded Shimmer3R's packets, for the sessions.
const SIZE: usize = 23;
/// Status byte 0: docked, sensing, clock set and streaming (API_00030's STATUS_DOCKED_AND_STREAMING).
const DOCKED_AND_STREAMING: u8 = 0x17;
/// SD card in, streaming, clock set and sensing, and logging (AAPI_00003's
/// STATUS_STREAMING_AND_LOGGING).
const STREAMING_AND_LOGGING: u8 = 0x3E;

/// `bytes`, then `crc_bytes` of their checksum, low byte first, as the firmware appends it.
fn with_crc(bytes: &[u8], crc_bytes: usize) -> Vec<u8> {
    let mut v = bytes.to_vec();
    v.extend_from_slice(&crc(bytes)[..crc_bytes]);
    v
}

/// Has a 0x00 and a 0xFF in it, which a resynchronising parser would take for a frame's start.
fn payload(i: u8) -> Vec<u8> {
    vec![0x10 * i, 0x00, 0x01, 0xFF, 0x07, 0x3C, 0x08, 0x3F, 0x09]
}

/// Has no 0x00 or 0xFF in it, nor in its checksum.
fn payload_without_frame_starts(i: u8) -> Vec<u8> {
    vec![0x10 + i, 0x20, 0x01, 0x11, 0x07, 0x3C, 0x08, 0x3F, 0x09]
}

/// The same pattern over the recorded Shimmer3R's packet size.
fn long_payload(i: u8) -> Vec<u8> {
    payload(i).iter().cycle().take(SIZE).copied().collect()
}

fn data_packet(payload: &[u8], crc_bytes: usize) -> Vec<u8> {
    with_crc(&[&[DATA_PACKET][..], payload].concat(), crc_bytes)
}

/// The reply to a command answered by an ACK alone.
fn bare_ack(crc_bytes: usize) -> Vec<u8> {
    with_crc(&[ACK], crc_bytes)
}

/// GET_VBATT's reply: ADC 0x0B24, charger status 0x80.
fn battery_reply(crc_bytes: usize) -> Vec<u8> {
    with_crc(
        &[ACK, INSTREAM_CMD_RESPONSE, VBATT_RESPONSE, 0x24, 0x0B, 0x80],
        crc_bytes,
    )
}

/// A status frame, GET_STATUS's reply or the firmware's push: a Shimmer3R's two status bytes.
fn status_frame(status: u8, crc_bytes: usize) -> Vec<u8> {
    with_crc(
        &[ACK, INSTREAM_CMD_RESPONSE, STATUS_RESPONSE, status, 0x00],
        crc_bytes,
    )
}

fn packet(i: u8) -> Frame {
    Frame::Packet(payload(i))
}

fn battery_frame() -> Frame {
    Frame::InStream {
        opcode: VBATT_RESPONSE,
        payload: vec![0x24, 0x0B, 0x80],
    }
}

fn status_frame_out(status: u8) -> Frame {
    Frame::InStream {
        opcode: STATUS_RESPONSE,
        payload: vec![status, 0x00],
    }
}

/// A framer for the Java tests' Shimmer3R (LogAndStream v1.01.007: two status bytes).
fn framer(crc_bytes: usize) -> DataPacketFramer {
    DataPacketFramer::new(PACKET_SIZE, crc_bytes).with_status_bytes(2)
}

/// `bytes` pushed `read` at a time, and every frame. The framer stops at the ACK it was told to
/// expect, so that its caller can say what the bytes after it are; here the stream goes on.
fn frame_on(f: &mut DataPacketFramer, bytes: &[u8], read: usize) -> Vec<Frame> {
    let mut frames = Vec::new();
    for chunk in bytes.chunks(read) {
        let mut got = f.push(chunk);
        while got.last() == Some(&Frame::Ack) {
            frames.append(&mut got);
            got = f.push(&[]);
        }
        frames.append(&mut got);
    }
    frames
}

/// Each read passed to the protocol in turn, at `t`: what they produced, together.
fn receive_in_reads(p: &mut Traced, bytes: &[u8], read: usize, t: u64) -> Output {
    let mut out = Output::default();
    for chunk in bytes.chunks(read) {
        let o = p.receive(chunk, t);
        out.writes.extend(o.writes);
        out.events.extend(o.events);
    }
    out
}

fn samples(events: &[Event]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Sample(s) => Some(s.packet.clone()),
            _ => None,
        })
        .collect()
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

fn discarded(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) | Event::Error(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

/// The events other than samples, in order.
fn others(events: &[Event]) -> Vec<Event> {
    events
        .iter()
        .filter(|e| !matches!(e, Event::Sample(_)))
        .cloned()
        .collect()
}

/// The recorded Shimmer3R, through its handshake and streaming: the time it started.
fn streaming(p: &mut Traced) -> u64 {
    let t = handshake(p, SHIMMER3R_SESSION, START_MS);
    assert_eq!(
        p.start_streaming(t).writes,
        vec![vec![START_STREAMING_COMMAND]]
    );
    p.receive(&bare_ack(1), t + 20);
    assert_eq!(p.state(), State::Streaming);
    t + 20
}

// --- A bare ACK between packets (API_00027, AAPI_00002) ---------------------------------------

#[test]
fn a_bare_ack_between_packets_is_taken_on_its_checksum_and_the_packets_after_it_frame_on() {
    // DEV-1147 and DEV-1148: the firmware appends the link checksum to every reply, a bare ACK
    // included (FF F4 65, or FF F4 with one checksum byte), so the byte after an ACK between
    // packets is its checksum, not the next packet's header. Two commands answered by an ACK
    // mid-stream (in the Java tests, startSDLogging's SET_RWC and START_LOGGING_ONLY): each ACK is
    // taken, every packet before and after it comes out once and in order, and the lone header at
    // the end stays buffered. With no checksum the next header confirms the packet before it, as
    // in ShimmerBluetooth.processPacket.
    for crc_bytes in 0..=2 {
        let first = [
            data_packet(&payload(1), crc_bytes),
            bare_ack(crc_bytes),
            data_packet(&payload(2), crc_bytes),
            data_packet(&payload(3), crc_bytes),
        ]
        .concat();
        let second = [
            data_packet(&payload(4), crc_bytes),
            bare_ack(crc_bytes),
            data_packet(&payload(5), crc_bytes),
            vec![DATA_PACKET],
        ]
        .concat();
        for read in 1..=first.len().max(second.len()) {
            let mut f = framer(crc_bytes);
            f.expect_ack();
            let mut frames = frame_on(&mut f, &first, read);
            f.expect_ack();
            frames.extend(frame_on(&mut f, &second, read));

            assert_eq!(
                frames,
                vec![
                    packet(1),
                    Frame::Ack,
                    packet(2),
                    packet(3),
                    packet(4),
                    Frame::Ack,
                    packet(5)
                ],
                "{} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
            assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
        }
    }
}

#[test]
fn a_packet_failing_only_its_second_checksum_byte_is_dropped_alone() {
    // A two-byte checksum whose low byte matches and high byte does not. Before a bare ACK that is
    // awaited (API_00027 and AAPI_00002 bareAckWithTwoByteCrcAfterACorruptPacket): the ACK's own
    // checksum shows it is one, so only the packet is dropped (ShimmerBluetooth.processPacket,
    // isBareAckCrcSoFar), and the stream frames on. Before another packet
    // (twoByteCrcFailingOnItsSecondByteDropsOnlyThatPacket): the packet is dropped, and only it,
    // so the next packet's header is not skipped. However the reads cut the bytes.
    let size = 1 + PACKET_SIZE + 2;
    let mut before_ack = data_packet(&payload(1), 2);
    before_ack[1 + PACKET_SIZE + 1] ^= 0x01;
    let bytes = [
        before_ack,
        bare_ack(2),
        data_packet(&payload(2), 2),
        vec![DATA_PACKET],
    ]
    .concat();
    for read in 1..=bytes.len() {
        let mut f = framer(2);
        f.expect_ack();
        assert_eq!(
            frame_on(&mut f, &bytes, read),
            vec![Frame::Dropped(size), Frame::Ack, packet(2)],
            "before an ACK, reads of {}",
            read
        );
        assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
    }

    let mut before_packet = data_packet(&payload_without_frame_starts(1), 2);
    before_packet[size - 1] ^= 0x01;
    // Nothing after its header could start a frame, so the stream can only line up again on the
    // next packet.
    assert!(!before_packet[1..].contains(&DATA_PACKET) && !before_packet[1..].contains(&ACK));
    let bytes = [
        before_packet,
        data_packet(&payload_without_frame_starts(2), 2),
        data_packet(&payload_without_frame_starts(3), 2),
        vec![DATA_PACKET],
    ]
    .concat();
    for read in 1..=bytes.len() {
        let mut f = framer(2);
        assert_eq!(
            frame_on(&mut f, &bytes, read),
            vec![
                Frame::Dropped(size),
                Frame::Packet(payload_without_frame_starts(2)),
                Frame::Packet(payload_without_frame_starts(3))
            ],
            "before a packet, reads of {}",
            read
        );
        assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
    }
}

// --- In-stream replies between packets (API_00027, AAPI_00002, AAPI_00003) -------------------

#[test]
fn in_stream_replies_between_packets_are_taken_once_however_the_reads_cut_them() {
    // A status the firmware pushes when the user button starts SD logging, with nothing awaited,
    // then the battery read's reply (DEV-1149: Android parsed a reply split at its checksum twice,
    // and passed the packet before it on twice). Each reply is taken once, whole, with its
    // checksum, and no packet is lost or repeated, in every checksum mode.
    for crc_bytes in 0..=2 {
        let pushed = [
            data_packet(&payload(1), crc_bytes),
            status_frame(STREAMING_AND_LOGGING, crc_bytes),
            data_packet(&payload(2), crc_bytes),
        ]
        .concat();
        let answered = [
            data_packet(&payload(3), crc_bytes),
            battery_reply(crc_bytes),
            data_packet(&payload(4), crc_bytes),
            vec![DATA_PACKET],
        ]
        .concat();
        for read in 1..=pushed.len().max(answered.len()) {
            let mut f = framer(crc_bytes);
            let mut frames = frame_on(&mut f, &pushed, read);
            f.expect_in_stream_reply(VBATT_RESPONSE);
            frames.extend(frame_on(&mut f, &answered, read));

            assert_eq!(
                frames,
                vec![
                    packet(1),
                    status_frame_out(STREAMING_AND_LOGGING),
                    packet(2),
                    packet(3),
                    battery_frame(),
                    packet(4)
                ],
                "{} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
            assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
        }
    }

    // Through the protocol, with the one checksum byte it asks for.
    let pushed = [
        data_packet(&long_payload(1), 1),
        status_frame(STREAMING_AND_LOGGING, 1),
        data_packet(&long_payload(2), 1),
    ]
    .concat();
    let answered = [
        data_packet(&long_payload(3), 1),
        battery_reply(1),
        data_packet(&long_payload(4), 1),
    ]
    .concat();
    for read in 1..=pushed.len().max(answered.len()) {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        let out = receive_in_reads(&mut p, &pushed, read, t + 100);
        assert_eq!(samples(&out.events), [long_payload(1), long_payload(2)]);
        let s = statuses(&out.events);
        assert_eq!(s.len(), 1, "reads of {}: {:?}", read, out.events);
        assert!(s[0].streaming && s[0].sd_logging && s[0].sensing && s[0].sd_present);

        assert_eq!(
            p.read_battery(t + 200).writes,
            vec![vec![GET_VBATT_COMMAND]]
        );
        let more = receive_in_reads(&mut p, &answered, read, t + 230);
        assert_eq!(samples(&more.events), [long_payload(3), long_payload(4)]);
        let b = batteries(&more.events);
        assert_eq!(b.len(), 1, "reads of {}: {:?}", read, more.events);
        assert_eq!((b[0].adc, b[0].charger_status), (0x0B24, 0x80));
        assert!(discarded(&out.events).is_empty() && discarded(&more.events).is_empty());
        assert_eq!(p.state(), State::Streaming);
    }
}

// --- A status push answers nothing awaited (API_00030, API_00032, AAPI_00003, AAPI_00005) -----

#[test]
fn a_status_push_answers_neither_the_battery_read_nor_the_stop_awaited() {
    // DEV-1262: the firmware pushes its status unasked (a dock, the button, a low-battery stop),
    // and a reply is matched to what awaits it by its opcode, never by its ACK
    // (ShimmerBluetooth.isReplyToCommandInFlight). A push with no packet before it, at the start of
    // the bytes (anotherReplyAtTheStartIsNotTaken), and one between packets, while the battery
    // read's reply is awaited: each push is a status, and the battery read still awaits its own
    // reply, which then comes. The library reports a push whose checksum holds wherever it falls;
    // the Java driver's parser drops one at the start of its buffer unless it is the reply due
    // (processAckAtStartOfBuffer, then processPacket's resync), and Android's AAPI_00005
    // aReplyThatIsNotDueIsNotTaken asserts that it is not decoded.
    for crc_bytes in 0..=2 {
        let bytes = [
            status_frame(DOCKED_AND_STREAMING, crc_bytes),
            data_packet(&payload(1), crc_bytes),
            status_frame(DOCKED_AND_STREAMING, crc_bytes),
            data_packet(&payload(2), crc_bytes),
            battery_reply(crc_bytes),
            data_packet(&payload(3), crc_bytes),
            vec![DATA_PACKET],
        ]
        .concat();
        for read in 1..=bytes.len() {
            let mut f = framer(crc_bytes);
            f.expect_in_stream_reply(VBATT_RESPONSE);
            assert_eq!(
                frame_on(&mut f, &bytes, read),
                vec![
                    status_frame_out(DOCKED_AND_STREAMING),
                    packet(1),
                    status_frame_out(DOCKED_AND_STREAMING),
                    packet(2),
                    battery_frame(),
                    packet(3)
                ],
                "battery awaited, {} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
            assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
        }
    }

    // The stop's ACK awaited too (statusPushWhileASetCommandAwaitsItsAck, and
    // responsesThatAnswerNoQueuedCommandLeaveTheQueueAlone): the battery reply, then a push, and
    // neither is taken for the ACK, which then ends the stream. With no checksum a lone 0xFF at
    // the end of a read is taken for the stop's ACK once nothing else is awaited, as the Java
    // driver takes the first byte after STOP_STREAMING for its answer
    // (processNotStreamingWaitForAck); so there each frame comes in a read of its own, as BLE
    // notifications bring them.
    for crc_bytes in 0..=2 {
        let frames_sent = [
            data_packet(&payload(1), crc_bytes),
            status_frame(DOCKED_AND_STREAMING, crc_bytes),
            data_packet(&payload(2), crc_bytes),
            battery_reply(crc_bytes),
            data_packet(&payload(3), crc_bytes),
            status_frame(DOCKED_AND_STREAMING, crc_bytes),
            data_packet(&payload(4), crc_bytes),
            bare_ack(crc_bytes),
        ];
        let bytes = frames_sent.concat();
        let reads: Vec<Vec<Vec<u8>>> = if crc_bytes == 0 {
            vec![frames_sent.to_vec()]
        } else {
            (1..=bytes.len())
                .map(|n| bytes.chunks(n).map(<[u8]>::to_vec).collect())
                .collect()
        };
        for split in reads {
            let mut f = framer(crc_bytes);
            f.expect_in_stream_reply(VBATT_RESPONSE);
            f.expect_ack();
            let frames: Vec<Frame> = split.iter().flat_map(|r| f.push(r)).collect();
            assert_eq!(
                frames,
                vec![
                    packet(1),
                    status_frame_out(DOCKED_AND_STREAMING),
                    packet(2),
                    battery_frame(),
                    packet(3),
                    status_frame_out(DOCKED_AND_STREAMING),
                    packet(4),
                    Frame::Ack
                ],
                "stop awaited, {} checksum byte(s), reads of {}",
                crc_bytes,
                split[0].len()
            );
        }
    }

    // Through the protocol: the battery asked for, then the stop.
    let bytes = [
        status_frame(DOCKED_AND_STREAMING, 1),
        data_packet(&long_payload(1), 1),
        status_frame(DOCKED_AND_STREAMING, 1),
        data_packet(&long_payload(2), 1),
        battery_reply(1),
        data_packet(&long_payload(3), 1),
        status_frame(DOCKED_AND_STREAMING, 1),
        data_packet(&long_payload(4), 1),
        bare_ack(1),
    ]
    .concat();
    for read in 1..=bytes.len() {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        assert_eq!(
            p.read_battery(t + 100).writes,
            vec![vec![GET_VBATT_COMMAND]]
        );
        assert_eq!(
            p.stop_streaming(t + 110).writes,
            vec![vec![STOP_STREAMING_COMMAND]]
        );

        let out = receive_in_reads(&mut p, &bytes, read, t + 150);

        assert_eq!(
            samples(&out.events),
            (1..=4).map(long_payload).collect::<Vec<_>>(),
            "reads of {}",
            read
        );
        let status = Event::Status(DeviceStatus::from_bytes(&[DOCKED_AND_STREAMING, 0x00]));
        let battery = Event::Battery(BatteryStatus::from_reply(&[0x24, 0x0B, 0x80]));
        assert_eq!(
            others(&out.events),
            vec![
                status.clone(),
                status.clone(),
                battery,
                status,
                Event::StateChanged(State::Ready)
            ],
            "reads of {}",
            read
        );
        assert_eq!(p.state(), State::Ready);
    }
}

// --- Replies with no packet before them (API_00032, AAPI_00005) -----------------------------

#[test]
fn replies_in_a_pause_after_a_bare_ack_are_taken_with_no_packet_before_them() {
    // DEV-1291: after STOP_LOGGING_ONLY the firmware sends no packets for about 100 ms while it
    // closes its SD file, and answers a command sent then at once, so the reply comes straight
    // after the ACK before it. The status read's reply and the battery read's in every checksum
    // mode (Android sends both reads straight out, so they can come with no checksum too), and a
    // second bare ACK with a checksum: each is taken, and the packets after it frame on.
    let pause = |crc_bytes: usize, awaited: &dyn Fn(&mut DataPacketFramer), reply: Vec<u8>| {
        let ack = [data_packet(&payload(1), crc_bytes), bare_ack(crc_bytes)].concat();
        let rest = [
            reply,
            data_packet(&payload(2), crc_bytes),
            data_packet(&payload(3), crc_bytes),
            vec![DATA_PACKET],
        ]
        .concat();
        (1..=rest.len())
            .map(|read| {
                let mut f = framer(crc_bytes);
                f.expect_ack();
                let mut frames = frame_on(&mut f, &ack, read);
                awaited(&mut f);
                frames.extend(frame_on(&mut f, &rest, read));
                assert_eq!(f.take_buffered(), vec![DATA_PACKET], "reads of {}", read);
                (read, frames)
            })
            .collect::<Vec<_>>()
    };
    for crc_bytes in 0..=2 {
        let expect_status = |f: &mut DataPacketFramer| f.expect_in_stream_reply(STATUS_RESPONSE);
        for (read, frames) in pause(
            crc_bytes,
            &expect_status,
            status_frame(DOCKED_AND_STREAMING, crc_bytes),
        ) {
            assert_eq!(
                frames,
                vec![
                    packet(1),
                    Frame::Ack,
                    status_frame_out(DOCKED_AND_STREAMING),
                    packet(2),
                    packet(3)
                ],
                "status, {} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
        }
        let expect_battery = |f: &mut DataPacketFramer| f.expect_in_stream_reply(VBATT_RESPONSE);
        for (read, frames) in pause(crc_bytes, &expect_battery, battery_reply(crc_bytes)) {
            assert_eq!(
                frames,
                vec![packet(1), Frame::Ack, battery_frame(), packet(2), packet(3)],
                "battery, {} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
        }
    }
    // A bare ACK in the pause, which a checksum alone tells from a data byte
    // (ShimmerBluetooth.processAckAtStartOfBuffer).
    for crc_bytes in 1..=2 {
        let expect_ack = |f: &mut DataPacketFramer| f.expect_ack();
        for (read, frames) in pause(crc_bytes, &expect_ack, bare_ack(crc_bytes)) {
            assert_eq!(
                frames,
                vec![packet(1), Frame::Ack, Frame::Ack, packet(2), packet(3)],
                "bare ACK, {} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
        }
    }
}

#[test]
fn a_bare_ack_straight_after_a_battery_reply_is_taken() {
    // AAPI_00005 bareAckStraightAfterAnUnqueuedReadsReply: the battery read went straight out
    // while an ACK was awaited, and the ACK comes right after its reply, with no packet between.
    // Both are taken, in every checksum mode; with none, the ACK is the last thing awaited once the
    // reply is in, so it is taken as it comes.
    for crc_bytes in 0..=2 {
        let bytes = [
            data_packet(&payload(1), crc_bytes),
            battery_reply(crc_bytes),
            bare_ack(crc_bytes),
            data_packet(&payload(2), crc_bytes),
            data_packet(&payload(3), crc_bytes),
            vec![DATA_PACKET],
        ]
        .concat();
        for read in 1..=bytes.len() {
            let mut f = framer(crc_bytes);
            f.expect_ack();
            f.expect_in_stream_reply(VBATT_RESPONSE);
            assert_eq!(
                frame_on(&mut f, &bytes, read),
                vec![packet(1), battery_frame(), Frame::Ack, packet(2), packet(3)],
                "{} checksum byte(s), reads of {}",
                crc_bytes,
                read
            );
            assert_eq!(f.take_buffered(), vec![DATA_PACKET]);
        }
    }

    // Through the protocol, where the ACK is the stop's: the battery asked for, then the stop.
    let bytes = [
        data_packet(&long_payload(1), 1),
        battery_reply(1),
        bare_ack(1),
    ]
    .concat();
    for read in 1..=bytes.len() {
        let mut p = Traced::untraced();
        let t = streaming(&mut p);
        p.read_battery(t + 100);
        p.stop_streaming(t + 110);

        let out = receive_in_reads(&mut p, &bytes, read, t + 150);

        assert_eq!(samples(&out.events), [long_payload(1)], "reads of {}", read);
        assert_eq!(batteries(&out.events).len(), 1, "reads of {}", read);
        assert!(discarded(&out.events).is_empty(), "{:?}", out.events);
        assert_eq!(p.state(), State::Ready);
    }
}
