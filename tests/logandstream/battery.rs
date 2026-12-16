//! Reading the battery: GET_VBATT in the handshake and every minute after, as the Java driver's
//! readBattery and its battery timer do, and when the host asks (`read_battery`). Its reply is
//! always in-stream, `[ACK][0x8A][0x94][adc LSB][adc MSB][charger status][checksum]`, and while
//! streaming it comes among the data packets. Every reply is reported as an `Event::Battery`. A
//! Shimmer3R's packets often carry no battery voltage, so this is the only way it reports
//! Batt_Percentage.

use crate::common;

use common::*;
use shimmer_host_core::common::battery::BatteryStatus;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::DeviceModel;
use shimmer_host_core::logandstream::protocol::{
    Event, Output, BATTERY_READ_PERIOD_MS, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND,
    GET_VBATT_COMMAND, STATUS_READ_PERIOD_MS,
};

const START_MS: u64 = 1790960000000;
/// The recorded Shimmer3R's packets: 23 bytes, with checksums on (one byte).
const PACKET_SIZE: usize = 23;
const ACK: [u8; 2] = [0xFF, 0xF4];

/// What the Java driver's ShimmerBattStatusDetails makes of each ADC value (run on them; the
/// percentage's bits): below 3.0 V the voltage is clamped to 3.2 V; between 3.0 and 3.2 V the fit
/// overshoots and is clamped to 100; above 4.5 V the percentage is unknown (-1).
const JAVA: [(u16, i64); 20] = [
    (0, 4586666713730252800),
    (1000, 4586666713730252800),
    (2000, 4586666713730252800),
    (2100, 4636737291354636288),
    (2200, 0),
    (2300, 0),
    (2400, 0),
    (2450, 0),
    (2500, 4619705906473861120),
    (2550, 4628738816066289664),
    (2600, 4631953251980722176),
    (2650, 4634217350395469824),
    (2700, 4635095904143278080),
    (2750, 4635734936761696256),
    (2800, 4636207791501033472),
    (2864, 4636737291354636288),
    (2900, 4636737291354636288),
    (3100, -4616189618054758400),
    (3600, -4616189618054758400),
    (4095, -4616189618054758400),
];

/// 2700 counts: 3.93 V, 76.67 % to the Java driver.
const ADC_2700_PERCENT_BITS: u64 = 4635095904143278080;

/// A Shimmer3R, READY: the protocol and the time.
fn ready(trace: &str) -> (Traced, u64) {
    let mut p = if trace.is_empty() {
        Traced::untraced()
    } else {
        Traced::new(trace)
    };
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

/// READY, then streaming from `t0 + 20`.
fn streaming(trace: &str) -> (Traced, u64) {
    let (mut p, t0) = ready(trace);
    p.start_streaming(t0);
    p.receive(&ACK, t0 + 20);
    assert_eq!(p.state(), State::Streaming);
    (p, t0)
}

fn with_crc(frame: &[u8]) -> Vec<u8> {
    let mut v = frame.to_vec();
    v.push(crc(frame)[0]);
    v
}

fn battery_reply(adc: u16, charger_status: u8) -> Vec<u8> {
    let a = adc.to_le_bytes();
    with_crc(&[0xFF, 0x8A, 0x94, a[0], a[1], charger_status])
}

fn packet(fill: u8) -> Vec<u8> {
    let mut p = vec![0x00];
    p.extend(std::iter::repeat_n(fill, PACKET_SIZE));
    with_crc(&p)
}

fn samples(out: &Output) -> usize {
    out.events
        .iter()
        .filter(|e| matches!(e, Event::Sample(_)))
        .count()
}

fn others(out: &Output) -> Vec<&Event> {
    out.events
        .iter()
        .filter(|e| !matches!(e, Event::Sample(_)))
        .collect()
}

/// The battery events among `out`'s.
fn batteries(out: &Output) -> Vec<BatteryStatus> {
    out.events
        .iter()
        .filter_map(|e| match e {
            Event::Battery(b) => Some(*b),
            _ => None,
        })
        .collect()
}

/// 2700 counts with the charger suspended, as `battery_reply(2700, 0xC0)` reports it.
fn assert_2700_suspended(b: &BatteryStatus) {
    assert_eq!(b.adc, 2700);
    assert_eq!(b.percent.to_bits(), ADC_2700_PERCENT_BITS);
    assert_eq!(b.charger_status, 0xC0);
    assert_eq!(b.summary(), "3.93 V, 76.7 %, charging suspended");
}

#[test]
fn the_reply_converts_as_the_java_driver_does() {
    for (adc, bits) in JAVA {
        let mut m = DeviceModel::new();
        m.apply_battery_status(adc);
        assert_eq!(
            m.battery_percentage().to_bits(),
            bits as u64,
            "ADC {}: {}",
            adc,
            m.battery_percentage()
        );
        let a = adc.to_le_bytes();
        let b = BatteryStatus::from_reply(&[a[0], a[1], 0x40]);
        assert_eq!(b.percent.to_bits(), bits as u64, "the event's, ADC {}", adc);
    }
}

#[test]
fn the_charger_status_reads_as_the_java_driver_reads_it() {
    let text = |adc: u16, charger: u8| {
        let a = adc.to_le_bytes();
        BatteryStatus::from_reply(&[a[0], a[1], charger]).charging_text()
    };
    assert_eq!(text(2700, 0xC0), "charging suspended");
    assert_eq!(text(2700, 0x40), "fully charged");
    assert_eq!(text(2700, 0x80), "charging");
    assert_eq!(text(2700, 0x00), "bad battery");
    assert_eq!(text(2700, 0xFF), "unknown");
    assert_eq!(text(2700, 0x12), "error");
    assert_eq!(text(3600, 0x40), "checking", "above 4.5 V");
}

#[test]
fn the_handshake_reads_the_battery() {
    // The recording's own reply: 2864 counts, 4.17 V, fully charged.
    let (p, _) = ready("");
    assert_eq!(p.model().battery_percentage(), 100.0);
}

/// Leaves a READY link idle until `until`, answering the status reads that keep it awake
/// (tests/logandstream/status.rs) as the recorded Shimmer3R would.
fn idle_until(p: &mut Traced, until: u64) {
    while let Some(d) = p.next_deadline().filter(|&d| d < until) {
        assert_eq!(p.tick(d).writes, vec![vec![GET_STATUS_COMMAND]]);
        let out = p.receive(&with_crc(&[0xFF, 0x8A, 0x71, 0x24, 0x00]), d + 20);
        assert!(
            matches!(out.events[..], [Event::Status(_)]),
            "{:?}",
            out.events
        );
    }
}

#[test]
fn the_battery_is_read_again_every_minute_while_ready() {
    let (mut p, t0) = ready("battery_read_while_ready");
    let due = t0 + BATTERY_READ_PERIOD_MS;
    idle_until(&mut p, due);
    assert_eq!(p.next_deadline(), Some(due));
    assert!(p.tick(due - 1).is_empty());

    let out = p.tick(due);
    assert_eq!(out.writes, vec![vec![GET_VBATT_COMMAND]]);
    let out = p.receive(&battery_reply(2700, 0xC0), due + 90);

    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_2700_suspended(&batteries(&out)[0]);
    assert_eq!(
        p.model().battery_percentage().to_bits(),
        ADC_2700_PERCENT_BITS
    );
    assert_eq!(p.state(), State::Ready);
    assert_eq!(p.next_deadline(), Some(due + 90 + STATUS_READ_PERIOD_MS));
}

#[test]
fn while_streaming_the_reply_comes_among_the_packets() {
    let (mut p, t0) = streaming("battery_read_while_streaming");
    let due = t0 + BATTERY_READ_PERIOD_MS;
    assert_eq!(samples(&p.receive(&packet(0x11), due - 10)), 1);

    let out = p.tick(due);
    assert_eq!(out.writes, vec![vec![GET_VBATT_COMMAND]]);

    // A packet, then the reply cut part-way, as notifications may cut it; then the next packet.
    let reply = battery_reply(2700, 0xC0);
    let out = p.receive(&[packet(0x22), reply[..3].to_vec()].concat(), due + 40);
    assert_eq!((samples(&out), others(&out)), (1, vec![]));
    let out = p.receive(&reply[3..], due + 45);
    assert_eq!(out.events.len(), 1, "{:?}", out.events);
    assert_2700_suspended(&batteries(&out)[0]);
    let out = p.receive(&packet(0x33), due + 50);
    assert_eq!((samples(&out), others(&out)), (1, vec![]));
    assert_eq!(p.next_deadline(), Some(due + BATTERY_READ_PERIOD_MS));

    p.stop_streaming(due + 100);
    p.receive(&ACK, due + 120);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_reply_that_never_comes_is_given_up_without_an_error() {
    let (mut p, t0) = streaming("battery_read_while_streaming_unanswered");
    let due = t0 + BATTERY_READ_PERIOD_MS;
    assert_eq!(p.tick(due).writes, vec![vec![GET_VBATT_COMMAND]]);
    assert_eq!(p.next_deadline(), Some(due + DEFAULT_TIMEOUT_MS));

    let out = p.tick(due + DEFAULT_TIMEOUT_MS);

    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "no reply to GET_VBATT within 2000 ms while streaming; carrying on".into()
        )]
    );
    assert_eq!(p.state(), State::Streaming);
    assert_eq!(p.next_deadline(), Some(due + BATTERY_READ_PERIOD_MS));
    p.stop_streaming(due + 2100);
    p.receive(&ACK, due + 2120);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn the_host_can_read_the_battery_while_ready() {
    let (mut p, t0) = ready("battery_read_on_demand_while_ready");
    let asked = t0 + 1000;

    let out = p.read_battery(asked);
    assert_eq!(out.writes, vec![vec![GET_VBATT_COMMAND]]);
    // Asked again before the reply: not sent twice.
    assert!(p.read_battery(asked + 10).is_empty());

    let out = p.receive(&battery_reply(2700, 0xC0), asked + 60);
    assert_2700_suspended(&batteries(&out)[0]);
    assert_eq!(p.state(), State::Ready);
    // The minute's read counts from this one.
    idle_until(&mut p, asked + BATTERY_READ_PERIOD_MS);
    assert_eq!(p.next_deadline(), Some(asked + BATTERY_READ_PERIOD_MS));
}

#[test]
fn the_host_can_read_the_battery_while_streaming() {
    let (mut p, t0) = streaming("battery_read_on_demand_while_streaming");
    let asked = t0 + 1000;

    let out = p.read_battery(asked);
    assert_eq!(out.writes, vec![vec![GET_VBATT_COMMAND]]);
    assert!(p.read_battery(asked + 5).is_empty(), "not sent twice");
    assert_eq!(p.next_deadline(), Some(asked + DEFAULT_TIMEOUT_MS));

    let reply = battery_reply(2700, 0xC0);
    let out = p.receive(&[packet(0x11), reply, packet(0x22)].concat(), asked + 40);
    assert_eq!(samples(&out), 2);
    assert_eq!(others(&out).len(), 1, "{:?}", out.events);
    assert_2700_suspended(&batteries(&out)[0]);
    assert_eq!(p.next_deadline(), Some(asked + BATTERY_READ_PERIOD_MS));

    p.stop_streaming(asked + 100);
    p.receive(&ACK, asked + 120);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_read_before_the_device_is_connected_is_ignored() {
    let mut p = Traced::untraced();
    let out = p.read_battery(START_MS);
    assert!(out.writes.is_empty());
    assert_eq!(
        out.events,
        vec![Event::Discarded(
            "read_battery() called in state Disconnected; ignored".into()
        )]
    );
}
