//! The NeuroLynQ Span (`neurolynq::span`) and the radio's bytes (`neurolynq::radio`).
//!
//! Every frame marked "captured" below is a byte-for-byte copy of one a real device sent or took:
//! a Span (SR9, firmware 2.1.0) and two ShimmerGQ nodes (SR56) on 18 to 19 Sep 2026, on the Span's
//! FT2232H second port at 230400 baud. The rest are built after the firmware (`shimmerGQ-firmware`
//! `SR9_SPAN/main.c`, `SR56_GQ_802154/main.c`) and the Java Span driver, and each test says which.
//! A capture is never edited to make a test pass.

use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::frame::{
    request_frame, ACK_RESPONSE, BAD_CRC_RESPONSE, DATA_RESPONSE, READ,
};
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::neurolynq::radio::{
    self, am, NodeData, NodeStatus, RadioSettings, RxFrame, SpanVersion, BROADCAST,
    COMPONENT_RADIO_802154, PROPERTY_RX_DATA, PROPERTY_SETTINGS, PROPERTY_SPECTRUM_SCAN,
};
use shimmer_host_core::neurolynq::span::{
    SpanEvent, SpanOutcome, SpanOutput, SpanProtocol, SpanRequest, REPLY_TIMEOUT_MS, RETRIES,
    SEND_REFUSAL_MS,
};

const WALL_MS: u64 = 1_789_732_800_000;

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

fn at(ms: u64) -> Time {
    Time::new(ms, WALL_MS + ms)
}

// --- Captured frames ---------------------------------------------------------------------------

const TX_GET_VER: &str = "24 03 02 01 03 CA DC";
const RX_VER_SPAN_2_1_0: &str = "24 02 09 01 03 07 0B 00 02 00 01 00 33 FD";
const TX_GET_SETTINGS: &str = "24 03 02 09 00 38 20";
/// Channel 22, group 0x0022, address 0, window 0x0334: the firmware's own default window.
const RX_SETTINGS_FACTORY: &str = "24 02 09 09 00 16 00 22 00 00 03 34 EB E1";
/// Channel 19, group 0x9BC8, as the desktop application left it.
const RX_SETTINGS_TRIAL: &str = "24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8";
const TX_WRITE_CHANNEL_20: &str = "24 01 09 09 00 14 9B C8 00 00 03 34 56 89";
const RX_ACK: &str = "24 FF D9 B2";
const RX_SETTINGS_CHANNEL_20: &str = "24 02 09 09 00 14 9B C8 00 00 03 34 AC F1";
const TX_SPECTRUM_SCAN: &str = "24 03 02 09 07 AF B9";
const RX_SPECTRUM: &str = "24 02 58 09 07 D4 D3 D3 D2 D2 D2 D2 D2 D2 D2 D1 D1 D0 D0 D0 D2 D1 D1 \
     CE CF CF CF CF D1 CF CF CF CF CE CF D1 D0 D0 D0 E0 D0 D2 D3 D0 CF D0 D0 D0 D1 D0 CF CF D1 D0 \
     D0 CF CF CF CF CF D3 D0 D0 CF D4 CF CF CF CF F3 F1 CE CE CF CF CF CF CF CF CF CF D3 D2 CF CF \
     D0 CF CF CF CF CF C1 10";
const RX_BAD_CMD: &str = "24 FC BA 82";
const RX_BAD_CRC: &str = "24 FE F8 A2";
const TX_GET_STATUS_BROADCAST: &str = "24 01 06 09 05 FF FF 9C 00 15 CD";
const TX_GET_DATA_BROADCAST: &str = "24 01 06 09 05 FF FF 9A 00 B5 7F";
/// Node 0x0001 idle: status 0, battery 0x09FB, charger 0xC0, 2240 KB, RSSI 0xE9.
const RX_STATUS_NODE_1: &str = "24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C";
/// The two nodes answering one GET_STATUS broadcast, in one read.
const RX_STATUS_TWO_NODES: &str = "24 02 10 09 06 00 00 00 01 9D 00 98 09 C0 C0 08 00 00 EC 5E 46 \
     24 02 10 09 06 00 00 00 02 9D 00 C7 09 C0 A0 05 00 00 F2 AC 89";
/// Node 0x0001's first GET_DATA, answered RSP_STATUS with the streaming bit, split across two
/// reads as it arrived.
const RX_STATUS_STREAMING_SPLIT: [&str; 2] = [
    "24 02 10 09 06 00",
    "00 00 01 9D 10 FB 09 C0 C0 08 00 00 E9 5C F8",
];
/// RSP_DATA: GSR word 0x02A8, 0x42AA, 0x82AE and 0xC2BC (ranges 0 to 3), no heart rate.
const RX_DATA_RANGE_0: &str = "24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E";
const RX_DATA_RANGE_1: &str = "24 02 0B 09 06 00 00 00 01 9B AA 42 FF E9 74 8E";
const RX_DATA_RANGE_2_SPLIT: [&str; 2] = ["24 02 0B 09 06 00 00 00 01 9B AE", "82 FF E9 72 62"];
const RX_DATA_RANGE_3: &str = "24 02 0B 09 06 00 00 00 01 9B BC C2 FF E9 10 89";

// --- Built frames ------------------------------------------------------------------------------

/// A DATA_RESPONSE as the Span's firmware builds one (UartTx, main.c:396-490).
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

/// An RX_DATA as `SR7RadioCb` builds one (main.c:234-256).
fn rx_data(destination: u16, source: u16, radio_payload: &[u8], rssi: i8) -> Vec<u8> {
    let frame = RxFrame {
        destination,
        source,
        am: radio_payload[0],
        data: radio_payload[1..].to_vec(),
        rssi_raw: rssi,
    };
    data_response(COMPONENT_RADIO_802154, PROPERTY_RX_DATA, &frame.payload())
}

fn results(out: &SpanOutput) -> Vec<(SpanRequest, SpanOutcome, String)> {
    out.events
        .iter()
        .filter_map(|e| match e {
            SpanEvent::RequestResult {
                request,
                outcome,
                text,
            } => Some((*request, *outcome, text.clone())),
            _ => None,
        })
        .collect()
}

fn one_result(out: &SpanOutput) -> (SpanRequest, SpanOutcome, String) {
    let r = results(out);
    assert_eq!(r.len(), 1, "{:?}", out.events);
    r.into_iter().next().unwrap()
}

/// A Span connected and READY at 1000 ms, with the trial's settings.
fn ready() -> SpanProtocol {
    let mut span = SpanProtocol::new();
    let out = span.connect(at(0));
    assert_eq!(out.writes, vec![unhex(TX_GET_VER)]);
    let out = span.receive(&unhex(RX_VER_SPAN_2_1_0), at(5));
    assert_eq!(out.writes, vec![unhex(TX_GET_SETTINGS)]);
    let out = span.receive(&unhex(RX_SETTINGS_TRIAL), at(10));
    assert!(out.writes.is_empty());
    assert_eq!(span.state(), State::Ready);
    span
}

// --- The codec, against the captures ---------------------------------------------------------

#[test]
fn requests_are_the_captured_bytes() {
    assert_eq!(request_frame(READ, 0x01, 0x03, &[]), unhex(TX_GET_VER));
    assert_eq!(
        request_frame(READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS, &[]),
        unhex(TX_GET_SETTINGS)
    );
    assert_eq!(
        request_frame(READ, COMPONENT_RADIO_802154, PROPERTY_SPECTRUM_SCAN, &[]),
        unhex(TX_SPECTRUM_SCAN)
    );
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 0,
        window_ticks: 0x0334,
    };
    assert_eq!(
        request_frame(
            0x01,
            COMPONENT_RADIO_802154,
            PROPERTY_SETTINGS,
            &channel_20.bytes()
        ),
        unhex(TX_WRITE_CHANNEL_20)
    );
    assert_eq!(
        radio::send_raw_frame(BROADCAST, &radio::get_status()),
        unhex(TX_GET_STATUS_BROADCAST)
    );
    assert_eq!(
        radio::send_raw_frame(BROADCAST, &radio::get_data()),
        unhex(TX_GET_DATA_BROADCAST)
    );
}

#[test]
fn version_and_settings_read_as_captured() {
    let ver = unhex(RX_VER_SPAN_2_1_0);
    let v = SpanVersion::parse(&ver[5..ver.len() - 2]).unwrap();
    assert!(v.is_span());
    assert_eq!(v.text(), "2.1.0");
    let s = unhex(RX_SETTINGS_FACTORY);
    let settings = RadioSettings::parse(&s[5..s.len() - 2]).unwrap();
    assert_eq!(
        settings,
        RadioSettings {
            channel: 22,
            group: 0x0022,
            address: 0,
            window_ticks: 820
        }
    );
    assert_eq!(settings.bytes().to_vec(), s[5..12].to_vec());
}

#[test]
fn radio_frames_read_as_captured() {
    let f = unhex(RX_STATUS_NODE_1);
    let frame = RxFrame::parse(&f[5..f.len() - 2]).unwrap();
    assert_eq!(
        (frame.destination, frame.source, frame.am),
        (0x0000, 0x0001, am::RSP_STATUS)
    );
    assert_eq!(frame.rssi_raw, -23);
    assert_eq!(frame.rssi_dbm(), -68);
    assert_eq!(frame.payload(), f[5..f.len() - 2].to_vec());
    // LEN is the radio payload plus seven (main.c:240).
    assert_eq!(f[2] as usize, frame.radio_payload().len() + 7);
    let status = NodeStatus::parse(&frame.data).unwrap();
    assert_eq!(
        status,
        NodeStatus {
            status: 0,
            battery_adc: 0x09FB,
            charger: 0xC0,
            used_kib: Some(2240)
        }
    );

    let reading = |text: &str| {
        let f = unhex(text);
        let frame = RxFrame::parse(&f[5..f.len() - 2]).unwrap();
        assert_eq!(frame.am, am::RSP_DATA);
        NodeData::parse(&frame.data).unwrap()
    };
    let r = reading(RX_DATA_RANGE_0);
    assert_eq!((r.gsr_range, r.gsr_adc, r.heart_rate), (0, 680, None));
    let r = reading(RX_DATA_RANGE_1);
    assert_eq!((r.gsr_range, r.gsr_adc), (1, 682));
    let r = reading(&format!(
        "{} {}",
        RX_DATA_RANGE_2_SPLIT[0], RX_DATA_RANGE_2_SPLIT[1]
    ));
    assert_eq!((r.gsr_range, r.gsr_adc), (2, 686));
    let r = reading(RX_DATA_RANGE_3);
    assert_eq!((r.gsr_range, r.gsr_adc), (3, 700));
    assert_eq!(
        NodeData::parse(&[0x01]),
        None,
        "a docked node's single byte holds no reading"
    );
    assert_eq!(
        NodeData::parse(&[0xA8, 0x02, 72]).unwrap().heart_rate,
        Some(72)
    );
}

#[test]
fn the_spectrum_reads_as_captured() {
    let f = unhex(RX_SPECTRUM);
    let points = radio::spectrum_dbm(&f[5..f.len() - 2]).unwrap();
    assert_eq!(points.len(), radio::SPECTRUM_POINTS);
    assert_eq!(points[0], Some(0xD4u8 as i8 as i16 - 45));
    // The busy neighbour at 2464 MHz, around -58 dBm.
    assert_eq!(points[64], Some(-58));
    let mut nrf = vec![0xD0u8; radio::SPECTRUM_POINTS];
    nrf[3] = 0x80;
    assert_eq!(radio::spectrum_dbm(&nrf).unwrap()[3], None);
    assert_eq!(radio::spectrum_dbm(&nrf[..85]), None);
}

// --- connect -----------------------------------------------------------------------------------

#[test]
fn connect_identifies_the_span_and_reads_its_settings() {
    let mut span = SpanProtocol::new();
    let out = span.connect(at(0));
    assert_eq!(out.events, vec![SpanEvent::StateChanged(State::Connecting)]);
    assert_eq!(span.next_deadline(), Some(REPLY_TIMEOUT_MS));
    span.receive(&unhex(RX_VER_SPAN_2_1_0), at(5));
    let out = span.receive(&unhex(RX_SETTINGS_TRIAL), at(10));
    let settings = RadioSettings {
        channel: 19,
        group: 0x9BC8,
        address: 0,
        window_ticks: 820,
    };
    assert_eq!(
        out.events,
        vec![
            SpanEvent::Settings(settings),
            SpanEvent::Initialised(
                "Span, firmware 2.1.0, channel 19, group 0x9BC8, address 0x0000, window 820 ticks \
                 (25.024 ms)"
                    .into()
            ),
            SpanEvent::StateChanged(State::Ready),
        ]
    );
    assert_eq!(span.settings(), Some(settings));
    assert_eq!(span.version().unwrap().text(), "2.1.0");
    assert_eq!(span.next_deadline(), None);
}

#[test]
fn a_device_that_is_not_a_span_fails_the_connection() {
    let mut span = SpanProtocol::new();
    span.connect(at(0));
    // A ShimmerGQ node in its dock: hardware 56, firmware id 9.
    let gq = data_response(0x01, 0x03, &[56, 9, 0, 0, 0, 9, 0]);
    let out = span.receive(&gq, at(5));
    assert!(out.writes.is_empty());
    assert!(
        matches!(&out.events[0], SpanEvent::Error(e) if e.contains("hardware 56 with firmware id 9"))
    );
    assert_eq!(span.state(), State::Failed);
}

#[test]
fn an_unanswered_connect_is_asked_again_then_fails() {
    let mut span = SpanProtocol::new();
    span.connect(at(0));
    let mut now = 0;
    for _ in 0..RETRIES {
        now += REPLY_TIMEOUT_MS;
        let out = span.tick(at(now));
        assert_eq!(out.writes, vec![unhex(TX_GET_VER)]);
        assert!(matches!(&out.events[0], SpanEvent::Discarded(d) if d.ends_with("asking again")));
    }
    let out = span.tick(at(now + REPLY_TIMEOUT_MS));
    assert!(out.writes.is_empty());
    assert!(
        matches!(&out.events[0], SpanEvent::Error(e) if e == "connect: no reply to READ VER within 2000 ms")
    );
    assert_eq!(span.state(), State::Failed);
}

// --- Requests to the Span ----------------------------------------------------------------------

#[test]
fn a_settings_write_is_read_back_as_captured() {
    let mut span = ready();
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 0,
        window_ticks: 820,
    };
    let out = span.write_settings(channel_20, at(1000));
    assert_eq!(out.writes, vec![unhex(TX_WRITE_CHANNEL_20)]);
    let out = span.receive(&unhex(RX_ACK), at(1010));
    assert_eq!(out.writes, vec![unhex(TX_GET_SETTINGS)]);
    let out = span.receive(&unhex(RX_SETTINGS_CHANNEL_20), at(1020));
    assert_eq!(out.events[0], SpanEvent::Settings(channel_20));
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::WriteSettings, SpanOutcome::Complete)
    );
    assert_eq!(
        text,
        "settings write: channel 20, group 0x9BC8, address 0x0000, window 820 ticks (25.024 ms)"
    );
}

#[test]
fn a_settings_write_read_back_otherwise_is_not_applied() {
    let mut span = ready();
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 0,
        window_ticks: 820,
    };
    span.write_settings(channel_20, at(1000));
    span.receive(&unhex(RX_ACK), at(1010));
    let out = span.receive(&unhex(RX_SETTINGS_TRIAL), at(1020));
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, SpanOutcome::NotApplied);
    assert!(
        text.contains("wrote channel 20") && text.contains("read back channel 19"),
        "{}",
        text
    );
}

#[test]
fn a_channel_outside_the_band_is_not_sent() {
    let mut span = ready();
    let mut s = span.settings().unwrap();
    s.channel = 27;
    let out = span.write_settings(s, at(1000));
    assert!(out.writes.is_empty());
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::WriteSettings, SpanOutcome::NotSent)
    );
    assert_eq!(
        text,
        "settings write: not sent; channel 27 is not a 2.4 GHz 802.15.4 channel (11 to 26)"
    );
    assert_eq!(span.state(), State::Ready);
}

#[test]
fn a_spectrum_scan_as_captured() {
    let mut span = ready();
    let out = span.spectrum_scan(at(1000));
    assert_eq!(out.writes, vec![unhex(TX_SPECTRUM_SCAN)]);
    let out = span.receive(&unhex(RX_SPECTRUM), at(1500));
    assert!(
        matches!(&out.events[0], SpanEvent::Spectrum(p) if p.len() == 86 && p[64] == Some(-58))
    );
    assert_eq!(one_result(&out).1, SpanOutcome::Complete);
}

#[test]
fn a_refusal_is_asked_again_and_ends_the_call_on_the_last_try() {
    let mut span = ready();
    span.read_settings(at(1000));
    for i in 0..RETRIES {
        let out = span.receive(&unhex(RX_BAD_CRC), at(1010 + i as u64));
        assert_eq!(out.writes, vec![unhex(TX_GET_SETTINGS)]);
        assert!(results(&out).is_empty());
    }
    let out = span.receive(&unhex(RX_BAD_CRC), at(1100));
    let (request, outcome, _) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::ReadSettings, SpanOutcome::BadCrc)
    );
    assert_eq!(span.state(), State::Ready, "a refused call keeps the link");
    let out = span.spectrum_scan(at(1200));
    span.receive(&unhex(RX_BAD_CMD), at(1210));
    assert_eq!(out.writes, vec![unhex(TX_SPECTRUM_SCAN)]);
}

#[test]
fn a_damaged_frame_does_not_end_the_request() {
    let mut span = ready();
    span.read_settings(at(1000));
    let mut damaged = unhex(RX_STATUS_NODE_1);
    let n = damaged.len();
    damaged[n - 1] ^= 0xFF;
    let out = span.receive(&damaged, at(1005));
    assert!(results(&out).is_empty());
    assert!(matches!(out.events.last(), Some(SpanEvent::Discarded(d)) if d.contains("dropped")));
    let out = span.receive(&unhex(RX_SETTINGS_TRIAL), at(1010));
    assert_eq!(one_result(&out).1, SpanOutcome::Complete);
}

// --- Radio commands ----------------------------------------------------------------------------

#[test]
fn a_broadcast_ends_after_its_sweep_counting_the_nodes_that_answered() {
    let mut span = ready();
    let out = span.request_status(BROADCAST, at(1000));
    assert_eq!(out.writes, vec![unhex(TX_GET_STATUS_BROADCAST)]);
    // 131 ticks x 50 slots.
    assert_eq!(span.next_deadline(), Some(1200));
    let out = span.receive(&unhex(RX_STATUS_TWO_NODES), at(1020));
    let sources: Vec<u16> = out
        .events
        .iter()
        .filter_map(|e| match e {
            SpanEvent::NodeStatus { received, .. } => Some(received.frame.source),
            _ => None,
        })
        .collect();
    assert_eq!(sources, vec![1, 2]);
    assert!(results(&out).is_empty());
    let out = span.tick(at(1199));
    assert!(out.is_empty());
    let out = span.tick(at(1200));
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::RequestStatus, SpanOutcome::Complete)
    );
    assert_eq!(
        text,
        "GET_STATUS: to every node; 2 node(s) answered within the 200 ms sweep"
    );
}

#[test]
fn calls_wait_their_turn_and_a_sync_is_stamped_when_sent() {
    let mut span = ready();
    span.set_sweep(radio::WINDOW_TICKS_NEUROLYNQ, 2);
    span.request_data(BROADCAST, at(1000));
    let out = span.sync(BROADCAST, at(1001));
    assert!(
        out.writes.is_empty(),
        "the SYNC waits for the GET_DATA's sweep"
    );
    let out = span.tick(at(1008));
    let sync_frame = radio::send_raw_frame(BROADCAST, &radio::sync(WALL_MS + 1008));
    assert_eq!(out.writes, vec![sync_frame]);
    assert_eq!(results(&out)[0].0, SpanRequest::RequestData);
}

#[test]
fn split_frames_arrive_as_one_event_each() {
    let mut span = ready();
    span.request_data(BROADCAST, at(1000));
    let out = span.receive(&unhex(RX_STATUS_STREAMING_SPLIT[0]), at(1010));
    assert!(out.events.is_empty());
    let out = span.receive(&unhex(RX_STATUS_STREAMING_SPLIT[1]), at(1011));
    match &out.events[..] {
        [SpanEvent::NodeStatus { received, status }] => {
            assert_eq!(received.at, at(1011));
            assert!(status.is(radio::status::STREAMING));
        }
        other => panic!("{:?}", other),
    }
    span.receive(&unhex(RX_DATA_RANGE_2_SPLIT[0]), at(1020));
    let out = span.receive(&unhex(RX_DATA_RANGE_2_SPLIT[1]), at(1021));
    assert!(matches!(&out.events[..], [SpanEvent::NodeData { data, .. }] if data.gsr_adc == 686));
}

#[test]
fn a_command_to_one_node_ends_with_its_answer() {
    let mut span = ready();
    let out = span.request_data(0x0001, at(1000));
    assert_eq!(
        out.writes,
        vec![radio::send_raw_frame(1, &radio::get_data())]
    );
    // Another node's answer does not end it.
    let other = rx_data(0, 2, &[am::RSP_DATA, 0xA8, 0x02, 0xFF], -20);
    let out = span.receive(&other, at(1010));
    assert!(results(&out).is_empty());
    let out = span.receive(&unhex(RX_DATA_RANGE_0), at(1015));
    assert!(matches!(&out.events[0], SpanEvent::NodeData { data, .. } if data.gsr_adc == 680));
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::RequestData, SpanOutcome::Complete)
    );
    assert_eq!(text, "GET_DATA: node 0x0001 answered RSP_DATA");
}

#[test]
fn a_node_that_does_not_answer_is_not_asked_again() {
    let mut span = ready();
    span.sync(0x0003, at(1000));
    let out = span.tick(at(1000 + REPLY_TIMEOUT_MS));
    assert!(out.writes.is_empty());
    let (request, outcome, text) = one_result(&out);
    assert_eq!(
        (request, outcome),
        (SpanRequest::Sync, SpanOutcome::Unanswered)
    );
    assert_eq!(text, "SYNC: node 0x0003 did not answer within 2000 ms");
}

#[test]
fn radio_commands_carry_their_arguments() {
    let mut span = ready();
    span.set_sweep(radio::WINDOW_TICKS_NEUROLYNQ, 1);
    // Each broadcast's sweep is 4 ms here; the next tick, 10 ms on, ends it.
    fn sent(span: &mut SpanProtocol, out: SpanOutput, now: &mut u64) -> Vec<Vec<u8>> {
        *now += 10;
        span.tick(at(*now));
        out.writes
    }
    let mut now = 1000;
    let o = span.start_recording(BROADCAST, 0x0102, at(now));
    assert_eq!(
        sent(&mut span, o, &mut now),
        vec![radio::send_raw_frame(BROADCAST, &[0x9E, 1, 0x01, 0x02])]
    );
    let o = span.stop_recording(BROADCAST, at(now));
    assert_eq!(
        sent(&mut span, o, &mut now),
        vec![radio::send_raw_frame(BROADCAST, &[0x9E, 0])]
    );
    let o = span.stop_all(BROADCAST, at(now));
    assert_eq!(
        sent(&mut span, o, &mut now),
        vec![radio::send_raw_frame(BROADCAST, &[0x9E, 2])]
    );
    let o = span.test_command(BROADCAST, radio::test::SET_LED, 3, at(now));
    assert_eq!(
        sent(&mut span, o, &mut now),
        vec![radio::send_raw_frame(BROADCAST, &[0x9F, 5, 3])]
    );
    let o = span.test_command(BROADCAST, radio::test::LEDS, 3, at(now));
    assert_eq!(
        sent(&mut span, o, &mut now),
        vec![radio::send_raw_frame(BROADCAST, &[0x9F, 3])]
    );
    let o = span.send(0x0004, &[0xA1, 0], at(now));
    assert_eq!(o.writes, vec![radio::send_raw_frame(4, &[0xA1, 0])]);
    assert!(o.events.is_empty());
    let o = span.tick(at(now + SEND_REFUSAL_MS));
    assert_eq!(one_result(&o).2, "send: UART_COMMAND sent to node 0x0004");
}

/// A node's slot is its address's low byte, so nodes up to an address past 255 fill every slot:
/// the sweep is 255 windows, not the low byte's.
#[test]
fn a_sweep_to_an_address_past_255_waits_for_every_slot() {
    assert_eq!(radio::sweep_ms(131, 256), radio::sweep_ms(131, 255));
    assert_eq!(radio::sweep_ms(131, 0xFFFF), radio::sweep_ms(131, 255));
    assert_eq!(
        radio::sweep_ms(131, 255),
        (131u64 * 255 * 1000).div_ceil(32768)
    );
    assert_eq!(radio::sweep_ms(131, 0), 0);
    let mut span = ready();
    span.set_sweep(131, 256);
    span.request_status(BROADCAST, at(1000));
    assert_eq!(span.next_deadline(), Some(1000 + radio::sweep_ms(131, 255)));
}

/// The Span answers a SEND_RAW_CMD only to refuse it: BAD_CRC for a frame damaged on the way.
/// A `send` to one node, which nothing else ends, waits `SEND_REFUSAL_MS` for that before the
/// next frame is written, so a refusal ends the send, and not the request after it.
#[test]
fn a_refused_send_fails_the_send_and_not_the_request_after_it() {
    let mut span = ready();
    let o = span.send(0x0004, &[0xA1, 0], at(1000));
    assert_eq!(o.writes, vec![radio::send_raw_frame(4, &[0xA1, 0])]);
    assert!(o.events.is_empty());
    assert_eq!(span.next_deadline(), Some(1000 + SEND_REFUSAL_MS));
    // Not written while the send may yet be refused.
    assert!(span.request_status(0x0001, at(1001)).writes.is_empty());
    let o = span.receive(&unhex(RX_BAD_CRC), at(1010));
    let (request, outcome, _) = one_result(&o);
    assert_eq!((request, outcome), (SpanRequest::Send, SpanOutcome::BadCrc));
    assert_eq!(
        o.writes,
        vec![radio::send_raw_frame(1, &radio::get_status())]
    );
    let o = span.receive(&unhex(RX_STATUS_NODE_1), at(1020));
    let (request, outcome, _) = one_result(&o);
    assert_eq!(
        (request, outcome),
        (SpanRequest::RequestStatus, SpanOutcome::Complete)
    );
}

/// A send no one refuses ends COMPLETE once its window is over, and the next frame goes then.
#[test]
fn a_send_not_refused_ends_complete_at_the_end_of_its_window() {
    let mut span = ready();
    span.send(0x0004, &[0xA1, 0], at(1000));
    span.request_status(0x0001, at(1001));
    assert!(span.tick(at(1000 + SEND_REFUSAL_MS - 1)).is_empty());
    let o = span.tick(at(1000 + SEND_REFUSAL_MS));
    let (request, outcome, text) = one_result(&o);
    assert_eq!(
        (request, outcome),
        (SpanRequest::Send, SpanOutcome::Complete)
    );
    assert_eq!(text, "send: UART_COMMAND sent to node 0x0004");
    assert_eq!(
        o.writes,
        vec![radio::send_raw_frame(1, &radio::get_status())]
    );
}

#[test]
fn arguments_a_node_or_the_span_does_not_take_are_not_sent() {
    let mut span = ready();
    let check = |out: SpanOutput, request: SpanRequest, why: &str| {
        assert!(out.writes.is_empty());
        let (r, outcome, text) = one_result(&out);
        assert_eq!((r, outcome), (request, SpanOutcome::NotSent));
        assert!(text.contains(why), "{}", text);
    };
    check(
        span.start_recording(BROADCAST, 0, at(1000)),
        SpanRequest::StartRecording,
        "session 0",
    );
    check(
        span.test_command(BROADCAST, 6, 0, at(1000)),
        SpanRequest::TestCommand,
        "test command 6",
    );
    check(
        span.send(BROADCAST, &[0u8; 117], at(1000)),
        SpanRequest::Send,
        "117 byte(s); a Span sends 1 to 116",
    );
    check(
        span.send(BROADCAST, &[], at(1000)),
        SpanRequest::Send,
        "0 byte(s)",
    );
    check(
        span.request_data(0x0000, at(1000)),
        SpanRequest::RequestData,
        "the Span's own address",
    );
    // The longest payload goes: 116 bytes, what both Spans' radio transmit buffers hold, inside
    // the Span's safe LEN.
    let out = span.send(BROADCAST, &[0xA1; 116], at(1000));
    assert_eq!(out.writes[0][2] as usize, 116 + 4);
    assert!(out.writes[0][2] as usize <= radio::SPAN_SAFE_MAX_LEN);
    assert_eq!(radio::MAX_RADIO_PAYLOAD, 116);
    assert_eq!(span.state(), State::Ready);
}

#[test]
fn a_call_not_sent_while_another_is_under_way_ends_in_its_turn() {
    let mut span = ready();
    span.set_sweep(radio::WINDOW_TICKS_NEUROLYNQ, 1);
    let out = span.request_status(BROADCAST, at(1000));
    assert_eq!(out.writes, vec![unhex(TX_GET_STATUS_BROADCAST)]);
    let out = span.test_command(BROADCAST, 6, 0, at(1001));
    assert!(out.is_empty(), "nothing yet: the GET_STATUS is under way");
    span.read_settings(at(1002));
    let out = span.tick(at(1004));
    let r = results(&out);
    assert_eq!(
        r.iter().map(|(q, o, _)| (*q, *o)).collect::<Vec<_>>(),
        vec![
            (SpanRequest::RequestStatus, SpanOutcome::Complete),
            (SpanRequest::TestCommand, SpanOutcome::NotSent),
        ],
        "in the order made"
    );
    assert_eq!(
        r[1].2,
        "test command: not sent; test command 6 is not one a node takes (1 to 5)"
    );
    assert_eq!(
        out.writes,
        vec![unhex(TX_GET_SETTINGS)],
        "then the next call goes"
    );
    // Queued behind that one, and the link lost: still NOT_SENT, not UNFINISHED.
    span.test_command(BROADCAST, 6, 0, at(1005));
    let out = span.link_lost("unplugged", at(1006));
    let r = results(&out);
    assert_eq!(
        r.iter().map(|(q, o, _)| (*q, *o)).collect::<Vec<_>>(),
        vec![
            (SpanRequest::ReadSettings, SpanOutcome::Unfinished),
            (SpanRequest::TestCommand, SpanOutcome::NotSent),
        ]
    );
}

#[test]
fn a_call_before_ready_is_not_sent_and_the_session_goes_on() {
    let mut span = SpanProtocol::new();
    let out = span.request_data(BROADCAST, at(0));
    assert!(out.writes.is_empty());
    let (_, outcome, text) = one_result(&out);
    assert_eq!(outcome, SpanOutcome::NotSent);
    assert_eq!(text, "GET_DATA: not sent; called in state Disconnected");
    let out = span.connect(at(1));
    assert_eq!(out.writes, vec![unhex(TX_GET_VER)]);
}

// --- What comes unasked ------------------------------------------------------------------------

#[test]
fn frames_for_another_address_and_short_frames_are_dropped() {
    let mut span = ready();
    let out = span.receive(
        &rx_data(0x0005, 0x0001, &[am::RSP_STATUS, 0, 0, 0, 0], -20),
        at(1000),
    );
    assert_eq!(
        out.events,
        vec![SpanEvent::Discarded(
            "a radio frame from 0x0001 to 0x0005 dropped: the Span is 0x0000".into()
        )]
    );
    let short = data_response(
        COMPONENT_RADIO_802154,
        PROPERTY_RX_DATA,
        &[0, 0, 0, 1, 0xE9],
    );
    let out = span.receive(&short, at(1001));
    assert!(
        matches!(&out.events[0], SpanEvent::Discarded(d) if d.starts_with("an RX_DATA of 5 byte(s)"))
    );
}

#[test]
fn other_frames_and_the_power_on_notice() {
    let mut span = ready();
    let sync_answer = rx_data(0, 1, &[am::SYNC, 0x01], -30);
    let out = span.receive(&sync_answer, at(1000));
    assert!(
        matches!(&out.events[..], [SpanEvent::RadioFrame(r)] if r.frame.am == am::SYNC && r.frame.data == [1])
    );
    let out = span.receive(&unhex("24 02 03 01 08 00 D5 DC"), at(1001));
    assert_eq!(out.events, vec![SpanEvent::PowerOnReset]);
    let out = span.receive(&[0x00, 0x55], at(1002));
    assert_eq!(
        out.events,
        vec![SpanEvent::Discarded("2 unexpected byte(s) dropped".into())]
    );
    // An ACK with nothing in flight is dropped too.
    let mut ack = vec![b'$', ACK_RESPONSE];
    ack.extend_from_slice(&crc(&ack));
    let out = span.receive(&ack, at(1003));
    assert_eq!(
        out.events,
        vec![SpanEvent::Discarded("4 unexpected byte(s) dropped".into())]
    );
    let _ = BAD_CRC_RESPONSE;
}

#[test]
fn a_lost_link_ends_every_call() {
    let mut span = ready();
    span.request_data(BROADCAST, at(1000));
    span.read_settings(at(1001));
    let out = span.link_lost("unplugged", at(1002));
    let r = results(&out);
    assert_eq!(r.len(), 2);
    assert!(r
        .iter()
        .all(|(_, o, t)| *o == SpanOutcome::Unfinished && t.ends_with("the link was lost")));
    assert_eq!(
        out.events.last(),
        Some(&SpanEvent::StateChanged(State::Disconnected))
    );
    assert!(span.read_settings(at(1003)).is_empty());
    assert!(span.receive(&unhex(RX_ACK), at(1004)).is_empty());
}

// --- Conformance traces ------------------------------------------------------------------------
//
// The cases above through a traced Span (conformance/README.md, "Span traces"), written to
// `conformance/traces/neurolynq/`, which every binding replays.

use crate::common;

use common::trace::TracedSpan;

const T0: u64 = 1_790_960_000_000;

/// A traced Span connected, READY, with the trial's settings; the next free time.
fn traced_ready(name: &str) -> (TracedSpan, u64) {
    let mut span = TracedSpan::new(name);
    span.connect(T0);
    span.receive(&unhex(RX_VER_SPAN_2_1_0), T0 + 5);
    span.receive(&unhex(RX_SETTINGS_TRIAL), T0 + 10);
    assert_eq!(span.state(), State::Ready);
    (span, T0 + 100)
}

#[test]
fn trace_connect() {
    let mut span = TracedSpan::new("span_connect");
    span.query(T0 - 1);
    span.connect(T0);
    span.receive(&unhex(RX_VER_SPAN_2_1_0), T0 + 5);
    // The settings reply split across two reads.
    let settings = unhex(RX_SETTINGS_FACTORY);
    span.receive(&settings[..6], T0 + 9);
    span.receive(&settings[6..], T0 + 10);
    span.query(T0 + 11);
    assert_eq!(span.state(), State::Ready);
    // connect again is not sent.
    span.connect(T0 + 12);
}

#[test]
fn trace_connect_to_a_device_that_is_not_a_span() {
    let mut span = TracedSpan::new("span_connect_not_a_span");
    span.connect(T0);
    span.receive(&data_response(0x01, 0x03, &[56, 9, 0, 0, 0, 9, 0]), T0 + 5);
    span.query(T0 + 6);
    span.read_settings(T0 + 7);
    assert_eq!(span.state(), State::Failed);
}

#[test]
fn trace_connect_unanswered() {
    let mut span = TracedSpan::new("span_connect_unanswered");
    span.connect(T0);
    let mut t = T0;
    for _ in 0..=RETRIES {
        t += REPLY_TIMEOUT_MS;
        span.tick(t);
    }
    assert_eq!(span.state(), State::Failed);
    span.link_lost("unplugged", t + 1);
}

#[test]
fn trace_settings() {
    let (mut span, t) = traced_ready("span_settings");
    let channel_20 = RadioSettings {
        channel: 20,
        group: 0x9BC8,
        address: 0,
        window_ticks: 820,
    };
    span.write_settings(channel_20, t);
    span.receive(&unhex(RX_ACK), t + 10);
    span.receive(&unhex(RX_SETTINGS_CHANNEL_20), t + 20);
    // Back, but read back as channel 20: not applied.
    let channel_19 = RadioSettings {
        channel: 19,
        ..channel_20
    };
    span.write_settings(channel_19, t + 100);
    span.receive(&unhex(RX_ACK), t + 110);
    span.receive(&unhex(RX_SETTINGS_CHANNEL_20), t + 120);
    span.write_settings(
        RadioSettings {
            channel: 10,
            ..channel_19
        },
        t + 200,
    );
    span.read_settings(t + 300);
    span.receive(&unhex(RX_BAD_CRC), t + 310);
    span.receive(&unhex(RX_SETTINGS_TRIAL), t + 320);
    span.query(t + 321);
    span.read_settings(t + 400);
    let mut at = t + 400;
    for _ in 0..=RETRIES {
        at += REPLY_TIMEOUT_MS;
        span.tick(at);
    }
    assert_eq!(span.state(), State::Ready);
}

#[test]
fn trace_spectrum_scan() {
    let (mut span, t) = traced_ready("span_spectrum_scan");
    span.spectrum_scan(t);
    span.receive(&unhex(RX_SPECTRUM), t + 400);
    span.spectrum_scan(t + 500);
    span.receive(&unhex(RX_BAD_CMD), t + 510);
    span.receive(&unhex(RX_BAD_CMD), t + 520);
    span.receive(&unhex(RX_BAD_CMD), t + 530);
    span.receive(&unhex(RX_BAD_CMD), t + 540);
    // A spectrum too short.
    span.spectrum_scan(t + 600);
    let short = data_response(COMPONENT_RADIO_802154, PROPERTY_SPECTRUM_SCAN, &[0xD0; 40]);
    for i in 0..=RETRIES as u64 {
        span.receive(&short, t + 610 + i);
    }
}

#[test]
fn trace_broadcast_poll() {
    let (mut span, t) = traced_ready("span_broadcast_poll");
    span.request_status(BROADCAST, t);
    span.receive(&unhex(RX_STATUS_TWO_NODES), t + 20);
    span.tick(t + 200);
    span.set_sweep(radio::WINDOW_TICKS_NEUROLYNQ, 2, t + 300);
    span.request_data(BROADCAST, t + 400);
    // Queued behind the GET_DATA, and stamped when sent.
    span.sync(BROADCAST, t + 401);
    span.receive(&unhex(RX_STATUS_STREAMING_SPLIT[0]), t + 405);
    span.receive(&unhex(RX_STATUS_STREAMING_SPLIT[1]), t + 406);
    span.tick(t + 408);
    span.tick(t + 416);
    span.request_data(BROADCAST, t + 500);
    span.receive(&unhex(RX_DATA_RANGE_2_SPLIT[0]), t + 502);
    span.receive(&unhex(RX_DATA_RANGE_2_SPLIT[1]), t + 503);
    let mut two = unhex(RX_DATA_RANGE_3);
    two.extend(rx_data(0, 2, &[am::RSP_DATA, 0xA8, 0x02, 72], -20));
    span.receive(&two, t + 505);
    span.tick(t + 508);
}

#[test]
fn trace_node_commands() {
    let (mut span, t) = traced_ready("span_node_commands");
    span.set_sweep(radio::WINDOW_TICKS_NEUROLYNQ, 1, t);
    span.request_data(0x0001, t + 10);
    span.receive(
        &rx_data(0, 2, &[am::RSP_DATA, 0xA8, 0x02, 0xFF], -20),
        t + 15,
    );
    span.receive(&unhex(RX_DATA_RANGE_0), t + 20);
    span.sync(0x0003, t + 30);
    span.tick(t + 30 + REPLY_TIMEOUT_MS);
    let mut now = t + 3000;
    span.start_recording(BROADCAST, 0x0102, now);
    now += 10;
    span.tick(now);
    span.stop_recording(0x0001, now);
    span.receive(&unhex(RX_STATUS_NODE_1), now + 5);
    now += 10;
    span.stop_all(BROADCAST, now);
    now += 10;
    span.tick(now);
    span.test_command(BROADCAST, radio::test::SET_LED, 3, now);
    now += 10;
    span.tick(now);
    span.test_command(0x0001, radio::test::LEDS, 0, now);
    span.receive(&unhex(RX_STATUS_NODE_1), now + 5);
    now += 10;
    span.send(0x0004, &[am::UART_COMMAND, 0], now);
    now += SEND_REFUSAL_MS;
    span.tick(now);
    // Refused by the Span: the send ends BAD_CRC, and the call after it is untouched.
    span.send(0x0004, &[am::UART_COMMAND, 1], now);
    span.receive(&unhex(RX_BAD_CRC), now + 5);
    now += 10;
    span.send(BROADCAST, &[am::UART_COMMAND; 116], now + 1);
    now += 10;
    span.tick(now);
    // Not sent.
    span.start_recording(BROADCAST, 0, now + 1);
    span.test_command(BROADCAST, 6, 0, now + 2);
    span.send(BROADCAST, &[0u8; 125], now + 3);
    span.send(BROADCAST, &[], now + 4);
    span.request_status(0x0000, now + 5);
    // Not sent while a call is under way: it ends in its turn, after that call's result.
    span.request_status(BROADCAST, now + 6);
    span.test_command(BROADCAST, 6, 0, now + 7);
    span.tick(now + 10);
    // Unasked.
    span.receive(
        &rx_data(0x0005, 0x0001, &[am::RSP_STATUS, 0, 0, 0, 0], -20),
        now + 10,
    );
    span.receive(
        &data_response(
            COMPONENT_RADIO_802154,
            PROPERTY_RX_DATA,
            &[0, 0, 0, 1, 0xE9],
        ),
        now + 11,
    );
    span.receive(&rx_data(0, 1, &[am::SYNC, 0x01], -30), now + 12);
    span.receive(&rx_data(0, 1, &[am::RSP_DATA, 0x01], -30), now + 13);
    span.receive(&rx_data(0, 1, &[am::RSP_STATUS, 0x02, 0xFB], -30), now + 14);
    span.receive(
        &rx_data(0, 1, &[am::RSP_STATUS, 0x02, 0xFB, 0x09, 0xC0], -30),
        now + 15,
    );
    span.receive(&unhex("24 02 03 01 08 00 D5 DC"), now + 16);
    span.receive(&[0x00, 0x55], now + 17);
    let mut damaged = unhex(RX_STATUS_NODE_1);
    let n = damaged.len();
    damaged[n - 1] ^= 0xFF;
    span.receive(&damaged, now + 18);
    // A lost link ends what is queued.
    span.request_data(BROADCAST, now + 20);
    span.read_settings(now + 21);
    span.link_lost("unplugged", now + 22);
    span.read_settings(now + 23);
    span.receive(&unhex(RX_ACK), now + 24);
}

#[test]
fn trace_calls_before_ready() {
    let mut span = TracedSpan::new("span_calls_before_ready");
    span.read_settings(T0);
    span.request_data(BROADCAST, T0 + 1);
    span.connect(T0 + 2);
    span.spectrum_scan(T0 + 3);
}
