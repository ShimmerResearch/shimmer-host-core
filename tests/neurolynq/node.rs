//! A NeuroLynQ node over its own link (`neurolynq::node`): a ShimmerGQ in its dock, or a Verisense
//! running the node firmware over USB.
//!
//! Every frame marked "captured" below is a byte-for-byte copy of one a docked ShimmerGQ (SR56,
//! firmware 1.1.1) sent or took on its dock's FT2232H second port at 115200 baud: on 18 and 20 Sep
//! 2026, and on 10 Dec 2026 (the LED, the clocks, InfoMem from 0, the bootloader refusal). The
//! rest are built after the firmware (`shimmerGQ-firmware` `SR56_GQ_802154/main.c`) and the node
//! firmware's document, and each test says which. A capture is never edited to make a test pass.

use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::frame::{request_frame, DATA_RESPONSE, READ};
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::rtc_ms_from_ticks;
use shimmer_host_core::common::time::{rtc_bytes, Time};
use shimmer_host_core::neurolynq::node::{
    NodeEvent, NodeKind, NodeOutcome, NodeOutput, NodeProtocol, NodeRequest, LED_HOLD_OFF,
    LED_HOLD_ON, LED_RELEASE, REPLY_TIMEOUT_MS,
};
use shimmer_host_core::neurolynq::radio::RadioSettings;

const WALL_MS: u64 = 1_797_000_000_000;

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

fn at(ms: u64) -> Time {
    Time::new(ms, WALL_MS + ms)
}

// --- Captured frames ---------------------------------------------------------------------------

const TX_VER: &str = "24 03 02 01 03 CA DC";
/// Hardware 57, firmware id 9, version 1.1.1.
const RX_VER_GQ: &str = "24 02 09 01 03 39 09 00 01 00 01 01 8B 96";
const TX_MAC: &str = "24 03 02 01 02 FB EF";
const RX_MAC: &str = "24 02 08 01 02 AA BB CC DD 01 A4 C9 10";
const TX_CARD_ID: &str = "24 03 04 03 02 10 00 F9 D4";
/// Board 57, revision 2, special revision 0, then the MAC again.
const RX_CARD_ID: &str = "24 02 12 03 02 39 02 00 FF FF AA BB CC DD 01 A4 FF FF FF FF FF E3 BF";
const TX_STORED: &str = "24 03 05 01 06 07 00 01 F9 C9";
/// InfoMem 0x0100 on 10 Dec: channel 19, group 0x3AEC, address 1, window 131.
const RX_STORED_DEC: &str = "24 02 09 01 06 13 3A EC 00 01 00 83 B9 D1";
/// InfoMem 0x0100 on 20 Sep: channel 19, group 0x9BC8, address 2, window 131.
const RX_STORED_19: &str = "24 02 09 01 06 13 9B C8 00 02 00 83 D3 AD";
/// The same after the channel 20 write.
const RX_STORED_20: &str = "24 02 09 01 06 14 9B C8 00 02 00 83 97 B4";
const TX_LIVE: &str = "24 03 02 09 00 38 20";
/// 18 Sep: docked since it was powered, so its radio never started.
const RX_LIVE_ZEROS: &str = "24 02 09 09 00 00 00 00 00 00 00 00 06 18";
/// 20 Sep, before and after the channel 20 write: it never moved.
const RX_LIVE_19: &str = "24 02 09 09 00 13 9B C8 00 02 00 83 E7 04";
const TX_WRITE_CHANNEL_20: &str = "24 01 09 09 00 14 9B C8 00 02 00 83 59 65";
const TX_WRITE_CHANNEL_19: &str = "24 01 09 09 00 13 9B C8 00 02 00 83 1D 7C";
const RX_ACK: &str = "24 FF D9 B2";
const TX_BATTERY: &str = "24 03 02 02 02 AB B6";
/// ADC 0x0AEE, charger 0x80.
const RX_BATTERY: &str = "24 02 05 02 02 EE 0A 80 79 05";
const TX_LOCAL_TIME: &str = "24 03 02 01 05 6C 76";
/// 18 Sep: 58646962835132 ticks, 2026-09-18T20:27:50.115Z.
const RX_LOCAL_TIME_SET: &str = "24 02 0A 01 05 BC 0E 63 CF 56 35 00 00 7C B7";
const TX_CLOCK_SET_TIME: &str = "24 03 02 01 04 5D 45";
/// 10 Dec: not set since it started.
const RX_CLOCK_SET_TIME_ZERO: &str = "24 02 0A 01 04 00 00 00 00 00 00 00 00 38 E0";
const TX_LED_HOLD_ON: &str = "24 01 03 01 07 03 5A 12";
const TX_LED_RELEASE: &str = "24 01 03 01 07 00 39 22";
/// A GQ's answer to a LED write: the CRC of nothing, with no `$`.
const RX_GQ_EMPTY: &str = "CA B0";
const TX_LED_READ: &str = "24 03 02 01 07 0E 10";
const RX_LED_HELD_ON: &str = "24 02 03 01 07 03 88 FC";
const RX_LED_RELEASED: &str = "24 02 03 01 07 00 EB CC";
const TX_INFOMEM_0_128: &str = "24 03 05 01 06 80 00 00 12 67";
const RX_INFOMEM_0_128: &str = "24 02 82 01 06 80 00 00 14 40 00 00 00 00 09 02 E0 54 40 C0 30 07 \
     00 02 03 00 00 00 00 00 00 00 00 00 00 00 00 80 00 00 00 00 00 00 \
     00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
     00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
     00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
     00 00 00 00 00 00 00 00 00 00 00 00 00 0C 00 00 00 00 00 00 00 00 \
     00 74 BB";
const RX_BAD_CMD: &str = "24 FC BA 82";
const RX_BAD_ARG: &str = "24 FD 9B 92";
const RX_BAD_CRC: &str = "24 FE F8 A2";
/// A Span's version: hardware 7, firmware id 11, 2.1.0 (an SR9, 18 Sep).
const RX_VER_SPAN: &str = "24 02 09 01 03 07 0B 00 02 00 01 00 33 FD";

// --- Built frames ------------------------------------------------------------------------------

/// A DATA_RESPONSE as `UartSendRsp` builds one (main.c:2724): the CRC over the frame, a byte of 0
/// after an odd length.
fn data_response(component: u8, property: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![
        b'$',
        DATA_RESPONSE,
        2 + payload.len() as u8,
        component,
        property,
    ];
    frame.extend_from_slice(payload);
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

/// A Verisense node's version: hardware 64, firmware id 9, 1.0.4 (the node firmware's document).
fn ver_node() -> Vec<u8> {
    data_response(0x01, 0x03, &[64, 9, 0, 1, 0, 0, 4])
}

/// The power-on notice, as a GQ sends it when it starts docked (main.c:326-329).
const RX_POWER_ON: &str = "24 02 03 01 08 00 D5 DC";

fn results(out: &NodeOutput) -> Vec<(NodeRequest, NodeOutcome, String)> {
    out.events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::RequestResult {
                request,
                outcome,
                text,
            } => Some((*request, *outcome, text.clone())),
            _ => None,
        })
        .collect()
}

fn one_result(out: &NodeOutput) -> (NodeRequest, NodeOutcome, String) {
    let r = results(out);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    r.into_iter().next().unwrap()
}

/// A docked GQ through `connect`, READY, with the stored settings `stored` (a captured InfoMem
/// reply).
fn ready_gq(stored: &str) -> NodeProtocol {
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    node.receive(&unhex(RX_VER_GQ), at(5));
    node.receive(&unhex(RX_MAC), at(10));
    node.receive(&unhex(RX_CARD_ID), at(15));
    node.receive(&unhex(stored), at(20));
    assert_eq!(node.state(), State::Ready);
    node
}

/// A Verisense node through `connect`, READY.
fn ready_node() -> NodeProtocol {
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    node.receive(&ver_node(), at(5));
    node.receive(
        &data_response(0x01, 0x02, &[0xC1, 0x7E, 0x24, 0x10, 0x01, 0x02]),
        at(10),
    );
    node.receive(
        &data_response(
            0x03,
            0x02,
            &[
                64, 6, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ],
        ),
        at(15),
    );
    node.receive(&unhex(RX_STORED_19), at(20));
    assert_eq!(node.state(), State::Ready);
    node
}

fn one_write(out: &NodeOutput) -> Vec<u8> {
    assert_eq!(out.writes.len(), 1, "{:?}", out.writes);
    out.writes[0].clone()
}

// --- Tests -------------------------------------------------------------------------------------

#[test]
fn connect_identifies_a_gq_with_the_captured_bytes() {
    let mut node = NodeProtocol::new();
    let out = node.connect(at(0));
    assert_eq!(one_write(&out), unhex(TX_VER));
    assert_eq!(out.events, vec![NodeEvent::StateChanged(State::Connecting)]);
    assert_eq!(node.next_deadline(), Some(REPLY_TIMEOUT_MS));
    assert_eq!(
        one_write(&node.receive(&unhex(RX_VER_GQ), at(5))),
        unhex(TX_MAC)
    );
    assert_eq!(node.kind(), Some(NodeKind::ShimmerGq));
    assert_eq!(
        one_write(&node.receive(&unhex(RX_MAC), at(10))),
        unhex(TX_CARD_ID)
    );
    // The identity page split across two reads.
    let card = unhex(RX_CARD_ID);
    assert!(node.receive(&card[..9], at(14)).is_empty());
    assert_eq!(
        one_write(&node.receive(&card[9..], at(15))),
        unhex(TX_STORED)
    );
    let out = node.receive(&unhex(RX_STORED_DEC), at(20));
    assert!(out.writes.is_empty());
    let settings = RadioSettings {
        channel: 19,
        group: 0x3AEC,
        address: 1,
        window_ticks: 131,
    };
    assert_eq!(
        out.events[0],
        NodeEvent::RadioSettings {
            settings,
            stored: true
        }
    );
    let NodeEvent::Initialised(text) = &out.events[1] else {
        panic!("{:?}", out.events)
    };
    assert!(
        text.starts_with("ShimmerGQ, hardware 57, firmware "),
        "{}",
        text
    );
    assert!(text.contains("MAC AABBCCDD01A4"), "{}", text);
    assert_eq!(out.events[2], NodeEvent::StateChanged(State::Ready));
    assert_eq!(node.mac(), Some("AABBCCDD01A4"));
    assert_eq!(node.board(), Some([57, 2, 0]));
    assert_eq!(node.stored_settings(), Some(settings));
    let v = node.version().unwrap();
    assert_eq!(
        (v.hardware, v.firmware_id, v.major, v.minor, v.internal),
        (57, 9, 1, 1, 1)
    );
    assert_eq!(node.next_deadline(), None);
    // connect again is not sent.
    let out = node.connect(at(30));
    assert!(out.writes.is_empty());
    assert!(matches!(out.events[..], [NodeEvent::Discarded(_)]));
}

#[test]
fn connect_identifies_a_verisense_node() {
    let node = ready_node();
    assert_eq!(node.kind(), Some(NodeKind::VerisenseNode));
    assert_eq!(node.mac(), Some("C17E24100102"));
    assert_eq!(node.board(), Some([64, 6, 0]));
}

#[test]
fn a_span_or_another_device_fails_the_connection_after_its_version() {
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    let out = node.receive(&unhex(RX_VER_SPAN), at(5));
    assert!(out.writes.is_empty());
    let NodeEvent::Error(text) = &out.events[0] else {
        panic!("{:?}", out.events)
    };
    assert!(text.contains("hardware 7 with firmware id 11"), "{}", text);
    assert!(
        text.contains("a Span: connect with a SpanProtocol"),
        "{}",
        text
    );
    assert_eq!(node.state(), State::Failed);
    assert_eq!(node.kind(), None);
    // A Shimmer3's LogAndStream firmware on a dock: hardware 3, firmware id 3.
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    node.receive(&data_response(0x01, 0x03, &[3, 3, 0, 1, 0, 0, 1]), at(5));
    assert_eq!(node.state(), State::Failed);
    // Calls are not sent once it failed.
    let (request, outcome, _) = one_result(&node.read_battery(at(10)));
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadBattery, NodeOutcome::NotSent)
    );
}

#[test]
fn an_unanswered_connect_fails_without_asking_again() {
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    assert!(node.tick(at(REPLY_TIMEOUT_MS - 1)).is_empty());
    let out = node.tick(at(REPLY_TIMEOUT_MS));
    assert!(out.writes.is_empty());
    let NodeEvent::Error(text) = &out.events[0] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(
        text,
        "connect: no reply to READ MAIN_PROCESSOR VER within 500 ms"
    );
    assert_eq!(node.state(), State::Failed);
}

#[test]
fn the_battery_reads_as_captured() {
    let mut node = ready_gq(RX_STORED_DEC);
    assert_eq!(one_write(&node.read_battery(at(100))), unhex(TX_BATTERY));
    let out = node.receive(&unhex(RX_BATTERY), at(160));
    let NodeEvent::Battery(battery) = &out.events[0] else {
        panic!("{:?}", out.events)
    };
    assert_eq!((battery.adc, battery.charger_status), (0x0AEE, 0x80));
    assert!((battery.volts - 4.075).abs() < 0.001, "{}", battery.volts);
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadBattery, NodeOutcome::Complete)
    );
    assert_eq!(
        text,
        "battery read: 4.075 V (ADC 2798), charger status 0x80"
    );
}

#[test]
fn the_clocks_read_as_captured() {
    let mut node = ready_gq(RX_STORED_DEC);
    assert_eq!(
        one_write(&node.read_real_time_clock(at(100))),
        unhex(TX_LOCAL_TIME)
    );
    let out = node.receive(&unhex(RX_LOCAL_TIME_SET), at(160));
    // 2026-09-18T20:27:50.115Z.
    assert_eq!(out.events[0], NodeEvent::RealTimeClock(1_789_763_270_115));
    assert_eq!(one_result(&out).1, NodeOutcome::Complete);

    assert_eq!(
        one_write(&node.read_clock_set_time(at(200))),
        unhex(TX_CLOCK_SET_TIME)
    );
    let out = node.receive(&unhex(RX_CLOCK_SET_TIME_ZERO), at(260));
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadClockSetTime, NodeOutcome::Complete)
    );
    assert_eq!(
        text,
        "clock set time read: 0: not set since the node started"
    );
    assert_eq!(node.clock_set_time(), Some(0));
}

#[test]
fn the_clock_is_set_to_the_wall_clock_when_sent() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    // Made at 101, sent at 160 when the battery read ends: stamped 160.
    assert!(node.set_real_time_clock(at(101)).writes.is_empty());
    let out = node.receive(&unhex(RX_BATTERY), at(160));
    let mut expected = vec![0x24, 0x01, 0x0A, 0x01, 0x04];
    expected.extend_from_slice(&rtc_bytes(WALL_MS + 160));
    let check = crc(&expected);
    expected.extend_from_slice(&check);
    assert_eq!(one_write(&out), expected);
    let (request, outcome, text) = one_result(&node.receive(&unhex(RX_ACK), at(200)));
    assert_eq!(
        (request, outcome),
        (NodeRequest::SetRealTimeClock, NodeOutcome::Complete)
    );
    let ms = rtc_ms_from_ticks(rtc_bytes(WALL_MS + 160));
    assert_eq!(text, format!("clock set: set to {} ms since 1970", ms));
}

#[test]
fn a_gq_answers_a_led_write_with_two_bytes_as_captured() {
    let mut node = ready_gq(RX_STORED_DEC);
    assert_eq!(
        one_write(&node.set_led(LED_HOLD_ON, at(100))),
        unhex(TX_LED_HOLD_ON)
    );
    assert_eq!(
        one_write(&node.receive(&unhex(RX_GQ_EMPTY), at(140))),
        unhex(TX_LED_READ)
    );
    let (request, outcome, text) = one_result(&node.receive(&unhex(RX_LED_HELD_ON), at(180)));
    assert_eq!(
        (request, outcome),
        (NodeRequest::SetLed, NodeOutcome::Complete)
    );
    assert_eq!(text, "LED: held on");

    // The two bytes split across reads.
    assert_eq!(
        one_write(&node.set_led(LED_RELEASE, at(200))),
        unhex(TX_LED_RELEASE)
    );
    assert!(node.receive(&[0xCA], at(240)).is_empty());
    assert_eq!(
        one_write(&node.receive(&[0xB0], at(241))),
        unhex(TX_LED_READ)
    );
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_LED_RELEASED), at(280)));
    assert_eq!(outcome, NodeOutcome::Complete);
    assert_eq!(text, "LED: released to the node");
}

#[test]
fn a_led_read_back_otherwise_is_not_stored() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.set_led(LED_HOLD_OFF, at(100));
    node.receive(&unhex(RX_GQ_EMPTY), at(140));
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_LED_HELD_ON), at(180)));
    assert_eq!(outcome, NodeOutcome::NotStored);
    assert_eq!(text, "LED: wrote 2 (held off) but reads back 3 (held on)");
    // A state a node does not take is not sent.
    let out = node.set_led(4, at(200));
    assert!(out.writes.is_empty());
    assert_eq!(one_result(&out).1, NodeOutcome::NotSent);
}

#[test]
fn a_node_acks_a_led_write() {
    let mut node = ready_node();
    assert_eq!(
        one_write(&node.set_led(LED_HOLD_ON, at(100))),
        unhex(TX_LED_HOLD_ON)
    );
    assert_eq!(
        one_write(&node.receive(&unhex(RX_ACK), at(140))),
        unhex(TX_LED_READ)
    );
    let (_, outcome, _) = one_result(&node.receive(&unhex(RX_LED_HELD_ON), at(180)));
    assert_eq!(outcome, NodeOutcome::Complete);
}

#[test]
fn a_radio_settings_write_is_stored_as_captured_and_not_applied_by_a_gq() {
    let mut node = ready_gq(RX_STORED_19);
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 2,
        window_ticks: 131,
    };
    assert_eq!(
        one_write(&node.write_radio_settings(channel_20, at(100))),
        unhex(TX_WRITE_CHANNEL_20)
    );
    assert_eq!(
        one_write(&node.receive(&unhex(RX_ACK), at(160))),
        unhex(TX_STORED)
    );
    let out = node.receive(&unhex(RX_STORED_20), at(220));
    assert_eq!(
        out.events[0],
        NodeEvent::RadioSettings {
            settings: channel_20,
            stored: true
        }
    );
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (NodeRequest::WriteRadioSettings, NodeOutcome::Complete)
    );
    assert!(
        text.contains("a ShimmerGQ runs on its old settings until it next starts"),
        "{}",
        text
    );
    assert_eq!(node.stored_settings(), Some(channel_20));

    // The live settings never moved (20 Sep).
    assert_eq!(
        one_write(&node.read_live_radio_settings(at(300))),
        unhex(TX_LIVE)
    );
    let out = node.receive(&unhex(RX_LIVE_19), at(360));
    assert_eq!(
        out.events[0],
        NodeEvent::RadioSettings {
            settings: RadioSettings {
                channel: 19,
                ..channel_20
            },
            stored: false
        }
    );
    // A live read does not change what InfoMem is known to hold.
    assert_eq!(node.stored_settings(), Some(channel_20));

    // The restore, as captured.
    let channel_19 = RadioSettings {
        channel: 19,
        ..channel_20
    };
    assert_eq!(
        one_write(&node.write_radio_settings(channel_19, at(400))),
        unhex(TX_WRITE_CHANNEL_19)
    );
    node.receive(&unhex(RX_ACK), at(460));
    assert_eq!(
        one_result(&node.receive(&unhex(RX_STORED_19), at(520))).1,
        NodeOutcome::Complete
    );
}

#[test]
fn a_radio_settings_write_read_back_otherwise_is_not_stored() {
    let mut node = ready_gq(RX_STORED_19);
    node.write_radio_settings(
        RadioSettings {
            channel: 20,
            group: 0x9BC8,
            address: 2,
            window_ticks: 131,
        },
        at(100),
    );
    node.receive(&unhex(RX_ACK), at(160));
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_STORED_19), at(220)));
    assert_eq!(outcome, NodeOutcome::NotStored);
    assert!(
        text.starts_with("radio settings write: wrote channel 20"),
        "{}",
        text
    );
}

#[test]
fn a_node_applies_a_radio_settings_write() {
    let mut node = ready_node();
    let s = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 2,
        window_ticks: 131,
    };
    node.write_radio_settings(s, at(100));
    node.receive(&unhex(RX_ACK), at(160));
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_STORED_20), at(220)));
    assert_eq!(outcome, NodeOutcome::Complete);
    assert!(
        text.starts_with("radio settings write: stored and applied: "),
        "{}",
        text
    );
}

#[test]
fn radio_settings_a_node_does_not_take_are_not_sent() {
    let mut node = ready_gq(RX_STORED_19);
    let good = RadioSettings {
        channel: 19,
        group: 0x9BC8,
        address: 2,
        window_ticks: 131,
    };
    for (s, why) in [
        (
            RadioSettings {
                channel: 10,
                ..good
            },
            "channel 10 is not",
        ),
        (
            RadioSettings {
                channel: 27,
                ..good
            },
            "channel 27 is not",
        ),
        (
            RadioSettings { address: 0, ..good },
            "address 0x0000 is the Span's",
        ),
        (
            RadioSettings {
                address: 0xFFFF,
                ..good
            },
            "address 0xFFFF is every node's",
        ),
    ] {
        let out = node.write_radio_settings(s, at(100));
        assert!(out.writes.is_empty());
        let (request, outcome, text) = one_result(&out);
        assert_eq!(
            (request, outcome),
            (NodeRequest::WriteRadioSettings, NodeOutcome::NotSent)
        );
        assert!(text.contains(why), "{}", text);
    }
}

#[test]
fn live_settings_of_a_radio_never_started_read_zero() {
    let mut node = ready_gq(RX_STORED_19);
    node.read_live_radio_settings(at(100));
    let out = node.receive(&unhex(RX_LIVE_ZEROS), at(160));
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::Complete);
    assert!(
        text.contains("all zero: a GQ's radio has not started"),
        "{}",
        text
    );
}

#[test]
fn infomem_is_read_in_chunks_of_128_as_captured() {
    let mut node = ready_gq(RX_STORED_DEC);
    assert_eq!(
        one_write(&node.read_infomem(0, 384, at(100))),
        unhex(TX_INFOMEM_0_128)
    );
    let first = unhex(RX_INFOMEM_0_128);
    let out = node.receive(&first, at(200));
    assert_eq!(
        one_write(&out),
        request_frame(READ, 0x01, 0x06, &[0x80, 0x80, 0x00])
    );
    let second: Vec<u8> = (0..128).map(|i| i as u8).collect();
    let out = node.receive(&data_response(0x01, 0x06, &second), at(300));
    assert_eq!(one_write(&out).len(), 10);
    let third = vec![0xFF; 128];
    let out = node.receive(&data_response(0x01, 0x06, &third), at(400));
    let NodeEvent::InfoMem { offset, bytes } = &out.events[0] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(*offset, 0);
    assert_eq!(bytes.len(), 384);
    assert_eq!(&bytes[..128], &first[5..133]);
    assert_eq!(&bytes[128..256], &second[..]);
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadInfoMem, NodeOutcome::Complete)
    );
    assert_eq!(text, "InfoMem read: 384 byte(s) from 0");
}

#[test]
fn infomem_over_the_radio_settings_is_read_as_infomem() {
    let mut node = ready_gq(RX_STORED_DEC);
    assert_eq!(
        one_write(&node.read_infomem(0x100, 7, at(100))),
        unhex(TX_STORED)
    );
    let out = node.receive(&unhex(RX_STORED_19), at(160));
    assert!(
        matches!(out.events[0], NodeEvent::InfoMem { offset: 256, .. }),
        "{:?}",
        out.events
    );
    assert_eq!(out.events.len(), 2);
}

#[test]
fn infomem_ranges_the_node_does_not_take_are_not_sent() {
    let mut node = ready_gq(RX_STORED_DEC);
    for (offset, length, why) in [
        (0, 0, "no bytes"),
        (
            0x1F8,
            16,
            "InfoMem 16 byte(s) at 504 runs past its 512 bytes",
        ),
    ] {
        let out = node.read_infomem(offset, length, at(100));
        assert!(out.writes.is_empty());
        let (_, outcome, text) = one_result(&out);
        assert_eq!(outcome, NodeOutcome::NotSent);
        assert!(text.ends_with(why), "{}", text);
    }
    let out = node.write_infomem(0x1FF, &[0, 0], at(100));
    assert_eq!(one_result(&out).1, NodeOutcome::NotSent);
    // Had it been sent, the GQ answers BAD_ARG (captured, 10 Dec).
    node.read_infomem(0, 8, at(200));
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_BAD_ARG), at(260)));
    assert_eq!(outcome, NodeOutcome::BadArgument);
    assert!(
        text.starts_with("InfoMem read: READ MAIN_PROCESSOR INFOMEM@0: refused (BAD_ARG)"),
        "{}",
        text
    );
}

#[test]
fn infomem_is_written_in_chunks_each_acked() {
    let mut node = ready_gq(RX_STORED_DEC);
    let image: Vec<u8> = (0..200).map(|i| i as u8).collect();
    let out = node.write_infomem(0x80, &image, at(100));
    let first = one_write(&out);
    assert_eq!(
        &first[..8],
        &[0x24, 0x01, 0x85, 0x01, 0x06, 0x80, 0x80, 0x00]
    );
    assert_eq!(&first[8..136], &image[..128]);
    let second = one_write(&node.receive(&unhex(RX_ACK), at(160)));
    assert_eq!(
        &second[..8],
        &[0x24, 0x01, 0x4D, 0x01, 0x06, 72, 0x00, 0x01]
    );
    assert_eq!(&second[8..80], &image[128..]);
    let (request, outcome, text) = one_result(&node.receive(&unhex(RX_ACK), at(220)));
    assert_eq!(
        (request, outcome),
        (NodeRequest::WriteInfoMem, NodeOutcome::Complete)
    );
    assert_eq!(
        text,
        "InfoMem write: 200 byte(s) written at 128; the node keeps its own MAC at 224 to 229"
    );
}

#[test]
fn the_bootloader_is_not_sent_to_a_gq_and_entered_by_a_node() {
    let mut node = ready_gq(RX_STORED_DEC);
    let out = node.enter_bootloader(0, at(100));
    assert!(out.writes.is_empty());
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::NotSent);
    assert!(
        text.contains("a ShimmerGQ has no bootloader entry"),
        "{}",
        text
    );

    let mut node = ready_node();
    // Captured from the GQ, which refuses it: the frame is the same.
    assert_eq!(
        one_write(&node.enter_bootloader(0, at(100))),
        unhex("24 01 02 01 09 82 77")
    );
    let (_, outcome, text) = one_result(&node.receive(&unhex(RX_ACK), at(140)));
    assert_eq!(outcome, NodeOutcome::Complete);
    assert_eq!(
        text,
        "bootloader entry: the node restarts into its bootloader; the link goes with it"
    );
    let write = one_write(&node.enter_bootloader(5, at(200)));
    assert_eq!(&write[..6], &[0x24, 0x01, 0x03, 0x01, 0x09, 5]);
    // A node that refuses (BAD_CMD, as the GQ answers it).
    let (_, outcome, _) = one_result(&node.receive(&unhex(RX_BAD_CMD), at(240)));
    assert_eq!(outcome, NodeOutcome::BadCommand);
}

#[test]
fn refusals_and_bad_replies_end_the_request_and_the_next_goes_on() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    node.read_live_radio_settings(at(101));
    let out = node.receive(&unhex(RX_BAD_CRC), at(160));
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::BadCrc);
    assert!(text.contains("asking again may work"), "{}", text);
    assert_eq!(one_write(&out), unhex(TX_LIVE));
    // A short reply.
    let out = node.receive(&data_response(0x09, 0x00, &[19, 0x9B]), at(220));
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::MalformedReply);
    assert_eq!(
        text,
        "live radio settings read: the reply to READ RADIO_802154 SETTINGS: settings of 2 byte(s), not 7"
    );
}

#[test]
fn a_damaged_frame_ends_the_request_it_came_during() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    let mut damaged = unhex(RX_BATTERY);
    damaged[6] ^= 0x01;
    let out = node.receive(&damaged, at(160));
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::DamagedReply);
    assert_eq!(
        text,
        "battery read: a frame whose CRC failed came in reply to READ BAT VALUE"
    );
    assert!(matches!(out.events.last(), Some(NodeEvent::Discarded(_))));
}

#[test]
fn an_unanswered_request_ends_and_the_next_is_sent() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    node.read_clock_set_time(at(101));
    let out = node.tick(at(100 + REPLY_TIMEOUT_MS));
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadBattery, NodeOutcome::Unanswered)
    );
    assert_eq!(
        text,
        "battery read: no reply to READ BAT VALUE within 500 ms"
    );
    assert_eq!(one_write(&out), unhex(TX_CLOCK_SET_TIME));
}

#[test]
fn a_call_not_sent_while_another_is_under_way_ends_in_its_turn() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    let out = node.set_led(9, at(101));
    assert!(out.is_empty());
    node.read_clock_set_time(at(102));
    let out = node.receive(&unhex(RX_BATTERY), at(160));
    let r = results(&out);
    assert_eq!(
        r.iter().map(|(q, o, _)| (*q, *o)).collect::<Vec<_>>(),
        vec![
            (NodeRequest::ReadBattery, NodeOutcome::Complete),
            (NodeRequest::SetLed, NodeOutcome::NotSent)
        ]
    );
    assert_eq!(one_write(&out), unhex(TX_CLOCK_SET_TIME));
}

#[test]
fn a_call_before_ready_is_not_sent() {
    let mut node = NodeProtocol::new();
    let out = node.read_battery(at(0));
    assert!(out.writes.is_empty());
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, NodeOutcome::NotSent);
    assert_eq!(text, "battery read: not sent; called in state Disconnected");
    assert_eq!(node.connect(at(1)).writes.len(), 1);
}

#[test]
fn the_power_on_notice_comes_at_any_time_and_other_frames_are_dropped() {
    let mut node = NodeProtocol::new();
    let out = node.receive(&unhex(RX_POWER_ON), at(0));
    assert_eq!(out.events, vec![NodeEvent::PowerOnReset]);
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    // Noise, a reply to something not asked, the notice, then the reply.
    let mut data = unhex("00 11");
    data.extend(unhex(RX_LED_HELD_ON));
    data.extend(unhex(RX_POWER_ON));
    data.extend(unhex(RX_BATTERY));
    let out = node.receive(&data, at(160));
    assert!(out.events.contains(&NodeEvent::PowerOnReset));
    assert_eq!(one_result(&out).1, NodeOutcome::Complete);
    assert_eq!(
        out.events.last(),
        Some(&NodeEvent::Discarded(
            "10 unexpected byte(s) dropped".into()
        ))
    );
    // CA B0 when no LED write is awaited is two bytes of junk.
    let out = node.receive(&unhex(RX_GQ_EMPTY), at(200));
    assert_eq!(
        out.events,
        vec![NodeEvent::Discarded("2 unexpected byte(s) dropped".into())]
    );
}

#[test]
fn a_lost_link_ends_every_call() {
    let mut node = ready_gq(RX_STORED_DEC);
    node.read_battery(at(100));
    node.read_live_radio_settings(at(101));
    node.set_led(7, at(102));
    let out = node.link_lost("unplugged", at(103));
    let r = results(&out);
    assert_eq!(
        r.iter().map(|(_, o, _)| *o).collect::<Vec<_>>(),
        vec![
            NodeOutcome::Unfinished,
            NodeOutcome::Unfinished,
            NodeOutcome::NotSent
        ]
    );
    assert!(r[0].2.ends_with("the link was lost"));
    assert_eq!(
        out.events.last(),
        Some(&NodeEvent::StateChanged(State::Disconnected))
    );
    assert!(node.read_battery(at(104)).is_empty());
    assert!(node.receive(&unhex(RX_ACK), at(105)).is_empty());
    assert!(node.tick(at(10_000)).is_empty());
}

// --- Conformance traces ------------------------------------------------------------------------
//
// The cases above through a traced node (conformance/README.md, "Node traces"), written to
// `conformance/staged-traces/node/`: the C ABI test and the TypeScript binding replay them.

use crate::common;

use common::trace::TracedNode;

const T0: u64 = 1_797_100_000_000;

/// A traced GQ connected, READY, with the stored settings of 20 Sep; the next free time.
fn traced_gq(name: &str) -> (TracedNode, u64) {
    let mut node = TracedNode::new(name);
    node.connect(T0);
    node.receive(&unhex(RX_VER_GQ), T0 + 60);
    node.receive(&unhex(RX_MAC), T0 + 120);
    node.receive(&unhex(RX_CARD_ID), T0 + 180);
    node.receive(&unhex(RX_STORED_19), T0 + 240);
    assert_eq!(node.state(), State::Ready);
    (node, T0 + 300)
}

#[test]
fn trace_connect() {
    let mut node = TracedNode::new("node_connect");
    node.query(T0 - 1);
    node.connect(T0);
    node.receive(&unhex(RX_VER_GQ), T0 + 60);
    node.receive(&unhex(RX_MAC), T0 + 120);
    let card = unhex(RX_CARD_ID);
    node.receive(&card[..9], T0 + 170);
    node.receive(&card[9..], T0 + 180);
    node.receive(&unhex(RX_STORED_DEC), T0 + 240);
    node.query(T0 + 241);
    node.connect(T0 + 242);
}

#[test]
fn trace_connect_to_a_span() {
    let mut node = TracedNode::new("node_connect_span");
    node.connect(T0);
    node.receive(&unhex(RX_VER_SPAN), T0 + 60);
    node.query(T0 + 61);
    node.read_battery(T0 + 62);
}

#[test]
fn trace_connect_unanswered() {
    let mut node = TracedNode::new("node_connect_unanswered");
    node.connect(T0);
    node.tick(T0 + REPLY_TIMEOUT_MS);
    node.link_lost("unplugged", T0 + REPLY_TIMEOUT_MS + 1);
}

#[test]
fn trace_connect_a_verisense_node() {
    let mut node = TracedNode::new("node_connect_verisense");
    node.receive(&unhex(RX_POWER_ON), T0 - 10);
    node.connect(T0);
    node.receive(&ver_node(), T0 + 60);
    node.receive(
        &data_response(0x01, 0x02, &[0xC1, 0x7E, 0x24, 0x10, 0x01, 0x02]),
        T0 + 120,
    );
    node.receive(
        &data_response(
            0x03,
            0x02,
            &[
                64, 6, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ],
        ),
        T0 + 180,
    );
    node.receive(&unhex(RX_STORED_19), T0 + 240);
    node.query(T0 + 241);
    node.set_led(LED_HOLD_ON, T0 + 300);
    node.receive(&unhex(RX_ACK), T0 + 340);
    node.receive(&unhex(RX_LED_HELD_ON), T0 + 380);
    node.enter_bootloader(5, T0 + 400);
    node.receive(&unhex(RX_ACK), T0 + 440);
}

#[test]
fn trace_reads() {
    let (mut node, t) = traced_gq("node_reads");
    node.read_battery(t);
    node.read_real_time_clock(t + 1);
    node.read_clock_set_time(t + 2);
    node.read_live_radio_settings(t + 3);
    node.receive(&unhex(RX_BATTERY), t + 60);
    node.receive(&unhex(RX_LOCAL_TIME_SET), t + 120);
    node.receive(&unhex(RX_CLOCK_SET_TIME_ZERO), t + 180);
    node.receive(&unhex(RX_LIVE_ZEROS), t + 240);
    node.read_radio_settings(t + 300);
    node.receive(&unhex(RX_STORED_19), t + 360);
    node.query(t + 361);
}

#[test]
fn trace_clock_set() {
    let (mut node, t) = traced_gq("node_clock_set");
    node.set_real_time_clock(t);
    node.receive(&unhex(RX_ACK), t + 60);
}

#[test]
fn trace_radio_settings() {
    let (mut node, t) = traced_gq("node_radio_settings");
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 2,
        window_ticks: 131,
    };
    node.write_radio_settings(channel_20, t);
    node.receive(&unhex(RX_ACK), t + 60);
    node.receive(&unhex(RX_STORED_20), t + 120);
    node.read_live_radio_settings(t + 200);
    node.receive(&unhex(RX_LIVE_19), t + 260);
    node.write_radio_settings(
        RadioSettings {
            channel: 19,
            ..channel_20
        },
        t + 300,
    );
    node.receive(&unhex(RX_ACK), t + 360);
    // Read back as channel 20: not stored.
    node.receive(&unhex(RX_STORED_20), t + 420);
    node.write_radio_settings(
        RadioSettings {
            channel: 10,
            ..channel_20
        },
        t + 500,
    );
    node.write_radio_settings(
        RadioSettings {
            address: 0xFFFF,
            ..channel_20
        },
        t + 501,
    );
}

#[test]
fn trace_led() {
    let (mut node, t) = traced_gq("node_led");
    node.set_led(LED_HOLD_ON, t);
    node.receive(&unhex(RX_GQ_EMPTY), t + 40);
    node.receive(&unhex(RX_LED_HELD_ON), t + 80);
    node.set_led(LED_RELEASE, t + 100);
    node.receive(&[0xCA], t + 140);
    node.receive(&[0xB0], t + 141);
    node.receive(&unhex(RX_LED_RELEASED), t + 180);
    node.set_led(LED_HOLD_OFF, t + 200);
    node.receive(&unhex(RX_GQ_EMPTY), t + 240);
    node.receive(&unhex(RX_LED_HELD_ON), t + 280);
    node.set_led(4, t + 300);
    node.enter_bootloader(0, t + 301);
    // CA B0 with no LED write in flight.
    node.receive(&unhex(RX_GQ_EMPTY), t + 302);
}

#[test]
fn trace_infomem() {
    let (mut node, t) = traced_gq("node_infomem");
    node.read_infomem(0, 200, t);
    node.receive(&unhex(RX_INFOMEM_0_128), t + 100);
    let rest: Vec<u8> = (0..72).collect();
    node.receive(&data_response(0x01, 0x06, &rest), t + 200);
    let image: Vec<u8> = (0..150).map(|i| (i * 3) as u8).collect();
    node.write_infomem(0xC0, &image, t + 300);
    node.receive(&unhex(RX_ACK), t + 360);
    node.receive(&unhex(RX_ACK), t + 420);
    node.read_infomem(0x1F8, 16, t + 500);
    node.write_infomem(0, &[], t + 501);
    node.read_infomem(0, 8, t + 502);
    node.receive(&unhex(RX_BAD_ARG), t + 560);
}

#[test]
fn trace_failures() {
    let (mut node, t) = traced_gq("node_failures");
    node.read_battery(t);
    node.read_live_radio_settings(t + 1);
    node.read_clock_set_time(t + 2);
    node.read_battery(t + 3);
    node.receive(&unhex(RX_BAD_CRC), t + 60);
    node.receive(&data_response(0x09, 0x00, &[19, 0x9B]), t + 120);
    node.tick(t + 120 + REPLY_TIMEOUT_MS);
    let mut damaged = unhex(RX_BATTERY);
    damaged[6] ^= 0x01;
    let mut data = unhex("00 11");
    data.extend(unhex(RX_POWER_ON));
    data.extend(damaged);
    node.receive(&data, t + 700);
    node.read_battery(t + 800);
    node.set_led(9, t + 801);
    node.link_lost("unplugged", t + 802);
    node.read_battery(t + 803);
}
