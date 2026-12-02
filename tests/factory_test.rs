//! The firmware's factory self-test over Bluetooth (DEV-1396): SET_FACTORY_TEST from READY, its
//! ACK, the report the firmware then prints as plain text, collected from its TEST START line to
//! the end of its TEST END line however the bytes arrive, the bytes after that line handed back as
//! replies, and each way a test ends.
//!
//! The Java driver has no factory test over Bluetooth, so the reference is the firmware:
//! log-and-stream-common `Comms/shimmer_bt_uart.c` (ShimBt_processCmd: the ACK, the NACK while
//! sensing, a suite it does not run acknowledged and ignored), `Test/shimmer_test.c`
//! (ShimFactoryTest_run: the banners, the firmware version, the Overall Result line) and each
//! platform's `hal_FactoryTest.c` (hal_run_factory_test: the tests' own lines). Where the firmware
//! leaves the host a choice (how long a suite may take, when silence ends a report, how long to
//! swallow one given up), the library's is in `factory_test`'s constants.
//!
//! The reports are what the firmware prints, a write at a time: a Shimmer3R's (LogAndStream
//! v1.01.016, which the recorded unit runs, on its SR48-8-1 board) and a Shimmer3's (v1.01.003, on
//! SR48-4-2), with values such a unit prints. The device is the recorded unit after its handshake,
//! which leaves checksums on (one byte): its ACK is `FF F4`. `start_factory_test` reads the
//! device's status first; here the device answers at once that it is idle (`start`), unless a test
//! says otherwise, and `factory_test_after_status_read.rs` covers the read itself.

mod common;

use common::*;
use shimmer_host_core::crc::crc;
use shimmer_host_core::factory_test::{
    overall_result, FactoryTestOutcome, FactoryTestReport, FactoryTestVerdict, FACTORY_TEST_ICS,
    FACTORY_TEST_LEDS, FACTORY_TEST_LED_STATES, FACTORY_TEST_LIMIT_MS, FACTORY_TEST_MAIN,
    FACTORY_TEST_QUIET_MS,
};
use shimmer_host_core::model::SHIMMER_3R;
use shimmer_host_core::protocol::{
    Event, Output, State, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, GET_VBATT_COMMAND,
    SET_FACTORY_TEST,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0 of an idle unit: an SD card in, the clock set.
const IDLE: u8 = 0x24;
/// Logging to its SD card, and so sensing.
const LOGGING: u8 = 0x2E;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

/// `[ACK][0x8A][0x71][status]`, with the Shimmer3R's second status byte.
fn status(first: u8) -> Vec<u8> {
    framed(vec![0xFF, 0x8A, 0x71, first, 0x00])
}

/// An idle device's status, as `p`'s hardware sends it: a Shimmer3's one byte, a Shimmer3R's two.
fn idle_status(p: &Traced) -> Vec<u8> {
    if p.model().hardware_version == SHIMMER_3R {
        status(IDLE)
    } else {
        framed(vec![0xFF, 0x8A, 0x71, IDLE])
    }
}

/// Starts the factory test at `at`: `start_factory_test` reads the device's status first, and an
/// idle device answers at once. What the answer produced, which sends SET_FACTORY_TEST.
fn start(p: &mut Traced, suite: u8, at: u64) -> Output {
    let out = p.start_factory_test(suite, at);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    assert_eq!(out.events, [Event::StateChanged(State::FactoryTesting)]);
    p.receive(&idle_status(p), at)
}

/// The banners, `//`, the stars, the word, the stars, `//` (ShimFactoryTest_run).
fn test_start() -> String {
    format!("//{} TEST START {}//\r\n", "*".repeat(28), "*".repeat(36))
}

fn test_end() -> String {
    format!("//{} TEST END {}//\r\n", "*".repeat(29), "*".repeat(37))
}

fn lines(writes: &[&str]) -> Vec<String> {
    writes.iter().map(|w| w.to_string()).collect()
}

/// The Shimmer3R's chip tests, as hal_run_factory_test prints them for the chips and everything
/// suites, up to the microphone's: `sd` and `i2c4` are the SD card's and I2C4's lines.
fn shimmer3r_chips(sd: &str, i2c4: [&str; 2]) -> Vec<String> {
    let mut w = lines(&[
        "Firmware version: v1.01.016\r\n",
        "Date (yyyy-mm-dd): 2026-10-02\r\n",
        "Time (hh:mm:ss): 16:53:21 (UTC)\r\n",
        "\r\n",
        "INFO: Temperature pass range set to 10-40 degC\r\n",
        "\r\n",
        "Shimmer model:\r\n",
        " - S3R_TEST_0003 - PASS: Shimmer3 GSR+",
        " (SR48-8-1)\r\n",
        "\r\n",
        "MCU:\r\n",
        " - Device ID = 1154\r\n",
        " - Revision ID = 8193\r\n",
        " - Unique ID = 0x003A00273433510A34373631\r\n",
        " - S3R_TEST_0007 - PASS: VRef = 3002mV (2920-3080mV)\r\n",
        " - S3R_TEST_0008 - PASS: VCore = 1213mV (900-1800mV)\r\n",
        " - S3R_TEST_0009 - PASS: VBatt pin = 1987mV (1710-2200mV)\r\n",
        " - S3R_TEST_0010 - PASS: Temperature = 27 degC\r\n",
        " - S3R_TEST_0028 - PASS: 32k LSE vs 16M HSE error = -7.2 ppm (limit +/-100.0 ppm, \
         pre-fix caps rev)\r\n",
        " - LSE drive applied at boot: MEDIUMLOW\r\n",
        " - I/O status:\r\n",
        "    - Docked: No\r\n",
        "    - BT connected: Yes\r\n",
        "    - Button pressed: No\r\n",
        "    - USB connected: No\r\n",
        "\r\n",
        "Battery:\r\n",
        " - S3R_TEST_0011 - PASS: VBatt = 4012mV (2980-4750mV)\r\n",
        " - S3R_TEST_0012 - PASS: Charger chip status = ",
        "'Power-Down, or charging is suspended or interrupted'\r\n",
        " - Determined charging status = ",
        "Suspended\r\n",
        "\r\n",
        "SD Card:\r\n",
        " - ",
        "Manufacturer: SanDisk29.72GB, Manufacture Date=2023-04\r\n",
        sd,
        "\r\n",
        "BT Module:\r\n",
        " - MAC ID: ",
        "E747AA7D2F31\r\n",
        " - CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50\r\n",
        " - S3R_TEST_0014 - PASS: Correct BT firmware version\r\n",
        "\r\n",
        "SPI1:\r\n",
        " - S3R_TEST_0015 - PASS: ADS7028\r\n",
        " - S3R_TEST_0016 - PASS: LSM6DSV (26.85 degC)\r\n",
        " - S3R_TEST_0017 - PASS: BMP390 (27.12 degC)\r\n",
        " - S3R_TEST_0018 - ADXL371 test not applicable for this model\r\n",
        "SPI2:\r\n",
        " - S3R_TEST_0019 - LIS3MDL test not applicable for this model\r\n",
        " - S3R_TEST_0020 - PASS: LIS2DW12 (26.50 degC)\r\n",
        "SPI3:\r\n",
        " - S3R_TEST_0021 - ADS1292R test not applicable for this model\r\n",
        "\r\n",
        "I2C1:\r\n",
        " - S3R_TEST_0022 - PASS: LIS2MDL (27.00 degC)\r\n",
        " - S3R_TEST_0023 - PASS: CAT24C16\r\n",
        "I2C4:\r\n",
    ]);
    w.extend(lines(&i2c4));
    w.extend(lines(&[
        "\r\n",
        "Microphone:\r\n",
        " - S3R_TEST_0026 - ",
        "PASS",
        "\r\n",
    ]));
    w
}

/// led_test's lines, on a Shimmer3R.
fn shimmer3r_leds() -> Vec<String> {
    lines(&[
        "LED test (S3R_TEST_0027):\r\n",
        " - All LEDs off\r\n",
        " - Lower Red LED on\r\n",
        " - Lower Green LED on\r\n",
        " - Lower Blue LED on\r\n",
        " - Upper Red LED on\r\n",
        " - Upper Green LED on\r\n",
        " - Upper Blue LED on\r\n",
        " - All LEDs off\r\n",
        " - All LEDs on\r\n",
    ])
}

/// The chips suite on the Shimmer3R, every test passed.
fn shimmer3r_chips_pass() -> Vec<String> {
    let mut w = vec![test_start()];
    w.extend(shimmer3r_chips(
        " - S3R_TEST_0013 - PASS: MCU read/write test\r\n",
        [
            " - S3R_TEST_0024 - PASS: I2C4\r\n",
            " - S3R_TEST_0025 - PASS: GSR signal test\r\n",
        ],
    ));
    w.push("\r\nOverall Result = PASS\r\n".into());
    w.push(test_end());
    w
}

/// Everything on the Shimmer3R, with its SD card failing its read and write (ShimSd_test1 returns
/// sdBadFile, 1) and no test rig on I2C4. The mask is what the firmware sums: S3R_TEST_0013's bit
/// and S3R_TEST_0024's, and the SD test's result shifted by 6, S3R_TEST_0007's bit, although the
/// reference voltage passed.
fn shimmer3r_everything_fail() -> Vec<String> {
    let mut w = vec![test_start()];
    w.extend(shimmer3r_chips(
        " - S3R_TEST_0013 - FAIL: MCU read/write test\r\n",
        [
            " - S3R_TEST_0024 - FAIL: I2C4 - no test rig detected\r\n",
            " - S3R_TEST_0025 - FAIL: GSR - refer to S3R_TEST_0024\r\n",
        ],
    ));
    w.push("\r\n".into());
    w.extend(shimmer3r_leds());
    w.push("\r\nOverall Result = FAIL (0x00801040)\r\n".into());
    w.push(test_end());
    w
}

/// The LEDs suite on the Shimmer3R: no verdict.
fn shimmer3r_leds_report() -> Vec<String> {
    let mut w = vec![test_start(), "Firmware version: v1.01.016\r\n".into()];
    w.extend(shimmer3r_leds());
    w.push(test_end());
    w
}

/// The chips suite on the Shimmer3 (v1.01.003, before the firmware version line), with no SD card
/// in: the Shimmer3's tests set no bit of the mask, so its verdict is PASS whatever its lines say.
fn shimmer3_chips() -> Vec<String> {
    let mut w = vec![test_start()];
    w.extend(lines(&[
        "Shimmer model:\r\n",
        " - PASS: Shimmer3 GSR+",
        " (SR48-4-2)\r\n",
        "\r\n",
        "MCU:\r\n",
        " - Last reset reason = ",
        "Brownout (BOR) (highest priority)",
        "\r\n",
        " - I/O status:\r\n",
        "    - Docked: No\r\n",
        "    - BT connected: Yes\r\n",
        "    - Button pressed: No\r\n",
        "\r\n",
        "SD Card:\r\n",
        " - FAIL: SD Card not detected\r\n",
        "\r\n",
        "BT Module:\r\n",
        " - MAC ID: ",
        "E8EB1B713E36\r\n",
        " - RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc\r\n",
        " - PASS\r\n",
        " - Counts:\r\n",
        "   - BT data-rate test blockages = 0\r\n",
        "   - BT disconnects while streaming = 0\r\n",
        "   - BT RTS Lockups = 0\r\n",
        "   - BT unsolicited reboots = 0\r\n",
        "\r\n",
        "I2C:\r\n",
        " - PASS: CAT24C16\r\n",
        " - LSM303AH detected (self-test not implemented yet)\r\n",
        " - MPU9x50 detected (self-test not implemented yet)\r\n",
        " - BMP280 detected (self-test not implemented yet)\r\n",
        "\r\n",
        "SPI:\r\n",
        "- ADS1292R test not applicable for this model\r\n",
        "\r\nOverall Result = PASS\r\n",
    ]));
    w.push(test_end());
    w
}

fn joined(writes: &[String]) -> String {
    writes.concat()
}

/// The recorded Shimmer3R, READY: the protocol (traced as `name`, or not if empty) and the time.
fn ready(name: &str) -> (Traced, u64) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t)
}

/// The recorded Shimmer3R's handshake, its firmware version reply made `version`'s.
fn shimmer3r_on(version: (u8, u8, u8)) -> Vec<Entry> {
    let mut entries = load_session(SHIMMER3R_SESSION);
    let reply = entries
        .iter_mut()
        .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x2F]))
        .expect("the FW_VERSION reply");
    let (major, minor, internal) = version;
    reply.data = vec![0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
    entries
}

/// Every write in its own read, `gap` ms apart from `t`, the ACK before the first; the events and
/// the time of the last read.
fn deliver(
    p: &mut Traced,
    before: &[u8],
    writes: &[String],
    t: u64,
    gap: u64,
) -> (Vec<Event>, u64) {
    let mut events = Vec::new();
    let mut at = t;
    for (i, w) in writes.iter().enumerate() {
        at = t + i as u64 * gap;
        let bytes = if i == 0 {
            [before, w.as_bytes()].concat()
        } else {
            w.as_bytes().to_vec()
        };
        events.extend(p.receive(&bytes, at).events);
    }
    (events, at)
}

/// The events but the report's parts (`Event::FactoryTestReportText`, C ABI 27), which the tests of
/// the parts check on their own.
fn without_text(events: &[Event]) -> Vec<Event> {
    events
        .iter()
        .filter(|e| !matches!(e, Event::FactoryTestReportText(_)))
        .cloned()
        .collect()
}

/// The one factory test result among the events.
fn result(events: &[Event]) -> FactoryTestReport {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::FactoryTestResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn states(events: &[Event]) -> Vec<State> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::StateChanged(s) => Some(*s),
            _ => None,
        })
        .collect()
}

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

fn report(
    suite: u8,
    outcome: FactoryTestOutcome,
    verdict: FactoryTestVerdict,
    mask: u32,
    text: &str,
) -> FactoryTestReport {
    FactoryTestReport {
        suite,
        outcome,
        verdict,
        failure_mask: mask,
        text: text.into(),
    }
}

// --- The suites and the command -------------------------------------------------------------

/// The firmware's factory_test_t, in order, and the time each may take, past its own length (the
/// LEDs' nine steps of 2 s, the LED states' fifteen of 5 s).
#[test]
fn the_suites_are_the_firmware_s_and_each_has_time_past_its_length() {
    assert_eq!(
        [
            FACTORY_TEST_MAIN,
            FACTORY_TEST_LEDS,
            FACTORY_TEST_ICS,
            FACTORY_TEST_LED_STATES
        ],
        [0, 1, 2, 3]
    );
    assert_eq!(FACTORY_TEST_LIMIT_MS, [90_000, 45_000, 60_000, 120_000]);
    // The LEDs' and the LED states' own lengths, from their steps.
    for (suite, length) in [(1, 9 * 2000), (3, 15 * 5000)] {
        assert!(FACTORY_TEST_LIMIT_MS[suite] > length, "suite {}", suite);
    }
    // Longer than an LED state is held.
    assert_eq!(FACTORY_TEST_QUIET_MS, 10_000);
}

/// Each suite is refused on the status of a device logging to its SD card, which would refuse it
/// (NACK, ShimBt_isCmdBlockedWhileSensing): `start_factory_test` reads the status first and does
/// not send the command, saying why. The result says it was refused, with no report, and the link
/// is READY.
#[test]
fn each_suite_is_refused_on_the_status_of_a_device_logging() {
    let (mut p, t) = ready("factory_test_each_suite_refused_while_logging");
    let out = p.read_status(t + 10);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    p.receive(&status(LOGGING), t + 30);
    assert!(p.sd_logging());

    let mut at = t + 40;
    for suite in 0..=3 {
        let out = p.start_factory_test(suite, at);
        assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
        assert_eq!(out.events, [Event::StateChanged(State::FactoryTesting)]);
        assert_eq!(p.state(), State::FactoryTesting);
        let out = p.receive(&status(LOGGING), at + 20);
        assert!(out.writes.is_empty(), "{:?}", out.writes);
        assert!(matches!(out.events[0], Event::Status(s) if s.sensing));
        assert!(
            matches!(&out.events[1], Event::Discarded(m) if m.contains("SET_FACTORY_TEST not sent"))
        );
        assert_eq!(
            out.events[2..],
            [
                Event::FactoryTestResult(report(
                    suite,
                    FactoryTestOutcome::Refused,
                    FactoryTestVerdict::None,
                    0,
                    ""
                )),
                Event::StateChanged(State::Ready),
            ]
        );
        assert!(!result(&out.events).complete());
        at += 40;
    }
    assert!(!p.writes().iter().any(|w| w[0] == SET_FACTORY_TEST));
}

// --- Complete reports -----------------------------------------------------------------------

/// The chips suite, every test passed: the ACK with its checksum and the report's first write in
/// one read, as BLE delivers them, then a write per read as the firmware sends them (it waits for
/// each to leave). Complete, PASS, mask 0, the report whole; READY again.
#[test]
fn a_chips_suite_that_passes_is_reported_whole_and_complete() {
    let (mut p, t) = ready("factory_test_chips_pass");
    let out = start(&mut p, FACTORY_TEST_ICS, t + 10);
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, 2]]);
    assert_eq!(
        p.next_deadline(),
        Some(t + 10 + DEFAULT_TIMEOUT_MS),
        "the ACK's"
    );

    let writes = shimmer3r_chips_pass();
    let out = p.receive(&[ack(), writes[0].as_bytes().to_vec()].concat(), t + 40);
    assert!(without_text(&out.events).is_empty(), "{:?}", out.events);
    assert_eq!(
        p.next_deadline(),
        Some(t + 40 + FACTORY_TEST_QUIET_MS),
        "started: quiet for 10 s ends it"
    );
    let (events, _) = deliver(&mut p, &[], &writes[1..], t + 140, 100);

    assert_eq!(
        events.last(),
        Some(&Event::StateChanged(State::Ready)),
        "{:?}",
        events
    );
    assert_eq!(without_text(&events).len(), 2, "{:?}", events);
    assert_eq!(
        result(&events),
        report(
            2,
            FactoryTestOutcome::Complete,
            FactoryTestVerdict::Pass,
            0,
            &joined(&writes)
        )
    );
    assert_eq!(p.state(), State::Ready);
}

/// Everything, failing: the verdict FAIL and the mask as the firmware printed it, raw, the
/// reference voltage's bit (0x40) set by the SD test's sum beside the SD card's (0x1000) and
/// I2C4's (0x800000). A few writes per read.
#[test]
fn a_report_that_fails_carries_the_firmware_s_mask_as_printed() {
    let (mut p, t) = ready("factory_test_everything_fail");
    start(&mut p, FACTORY_TEST_MAIN, t + 10);
    let writes = shimmer3r_everything_fail();
    let reads: Vec<String> = writes.chunks(9).map(|c| c.concat()).collect();
    let (events, _) = deliver(&mut p, &ack(), &reads, t + 40, 300);

    let r = result(&events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.verdict, FactoryTestVerdict::Fail);
    assert_eq!(r.failure_mask, 0x0080_1040);
    assert!(r.text.contains(" - S3R_TEST_0007 - PASS: VRef"));
    assert_eq!(r.text, joined(&writes));
    assert_eq!(r.values(), [1.0, 0.0, 0.0, 2.0, 8_392_768.0]);
    assert_eq!(p.state(), State::Ready);
}

/// The LEDs suite prints no Overall Result line: no verdict, mask 0, complete.
#[test]
fn the_leds_suite_prints_no_verdict() {
    let (mut p, t) = ready("factory_test_leds");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let writes = shimmer3r_leds_report();
    // The firmware holds each LED for 2 s.
    let (events, _) = deliver(&mut p, &ack(), &writes, t + 40, 2000);

    assert_eq!(
        result(&events),
        report(
            1,
            FactoryTestOutcome::Complete,
            FactoryTestVerdict::None,
            0,
            &joined(&writes)
        )
    );
    assert_eq!(p.state(), State::Ready);
}

/// The Shimmer3's chips suite: its own lines, no firmware version line on v1.01.003, and PASS
/// although its SD card line failed, since its tests set no bit of the mask.
#[test]
fn a_shimmer3_report_is_read_the_same_way() {
    let mut p = Traced::new("factory_test_shimmer3_chips");
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    let writes = shimmer3_chips();
    let (events, _) = deliver(&mut p, &ack(), &writes, t + 40, 100);

    let r = result(&events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.verdict, FactoryTestVerdict::Pass);
    assert_eq!(r.failure_mask, 0);
    assert!(r.text.contains(" - FAIL: SD Card not detected"));
    assert_eq!(r.text, joined(&writes));
}

/// The report cut anywhere: the ACK apart from its checksum, then 20 bytes a read, and the last
/// read carries the end of the TEST END line and then a status the firmware pushed. The report
/// is the same as whole, and the status is taken as a reply, READY, within the same call.
#[test]
fn a_report_split_anywhere_with_a_status_after_it_in_the_same_read() {
    let (mut p, t) = ready("factory_test_split_with_a_status_after_it");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    let writes = shimmer3r_chips_pass();
    let text = joined(&writes);
    let bytes = [ack(), text.as_bytes().to_vec()].concat();

    let out = p.receive(&bytes[..1], t + 40);
    assert!(out.events.is_empty());
    assert_eq!(
        p.next_deadline(),
        Some(t + 10 + DEFAULT_TIMEOUT_MS),
        "the ACK's checksum still to come"
    );
    let rest = &bytes[1..];
    let cut = rest.len() - 5;
    let mut events = Vec::new();
    let mut at = t + 40;
    for chunk in rest[..cut].chunks(20) {
        at += 10;
        events.extend(p.receive(chunk, at).events);
    }
    assert!(without_text(&events).is_empty(), "{:?}", events);
    let last = [&rest[cut..], &status(IDLE)[..]].concat();
    let out = p.receive(&last, at + 10);

    match &without_text(&out.events)[..] {
        [Event::FactoryTestResult(r), Event::StateChanged(State::Ready), Event::Status(s)] => {
            assert_eq!(r.outcome, FactoryTestOutcome::Complete);
            assert_eq!(r.text, text);
            assert!(s.sd_present && !s.sensing);
        }
        other => panic!("{:?}", other),
    }
}

/// A byte a read, untraced: the same report.
#[test]
fn a_report_a_byte_a_read_is_the_same_as_whole() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    let text = joined(&shimmer3r_chips_pass());
    let bytes = [ack(), text.as_bytes().to_vec()].concat();
    let mut events = Vec::new();
    for (i, b) in bytes.iter().enumerate() {
        events.extend(p.receive(&[*b], t + 40 + i as u64 / 64).events);
    }
    let r = result(&events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.text, text);
    assert_eq!(r.verdict, FactoryTestVerdict::Pass);
}

/// A banner cut across two reads is still seen: the report ends at the TEST END line.
#[test]
fn a_banner_cut_across_reads_is_seen() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let start = test_start();
    let end = test_end();
    p.receive(&[ack(), start.as_bytes()[..35].to_vec()].concat(), t + 40);
    p.receive(&start.as_bytes()[35..], t + 50);
    assert_eq!(
        p.next_deadline(),
        Some(t + 50 + FACTORY_TEST_QUIET_MS),
        "started"
    );
    p.receive(&end.as_bytes()[..40], t + 60);
    let out = p.receive(&end.as_bytes()[40..], t + 70);
    let r = result(&out.events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.text, format!("{}{}", start, end));
}

// --- Bytes that are not the report ----------------------------------------------------------

/// Bytes that are not text (anything but TAB, CR, LF and printable ASCII) are dropped, and so is
/// a line before TEST START: the report runs from its TEST START line. The count is reported.
#[test]
fn bytes_that_are_not_text_and_lines_before_test_start_are_dropped() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let mut bytes = ack();
    bytes.extend_from_slice(b"\tA\x00\x01\x7f\x80B\r\n");
    bytes.extend_from_slice(test_start().as_bytes());
    bytes.extend_from_slice(b"LED test (S3R_TEST_0027):\x00\r\n");
    bytes.extend_from_slice(test_end().as_bytes());
    let out = p.receive(&bytes, t + 40);

    assert_eq!(
        without_text(&out.events)[0],
        Event::Discarded("10 unexpected byte(s) dropped".into()),
        "4 not text before TEST START, its line's 5, and 1 in the report"
    );
    let r = result(&out.events);
    assert_eq!(
        r.text,
        format!(
            "{}LED test (S3R_TEST_0027):\r\n{}",
            test_start(),
            test_end()
        )
    );
}

/// An ACK after the ACK, an earlier command's that crossed this one, is not text: it is not taken
/// into the report.
#[test]
fn a_second_ack_is_not_taken_into_the_report() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    p.receive(&ack(), t + 30);
    let bytes = [ack(), test_start().into_bytes(), test_end().into_bytes()].concat();
    let out = p.receive(&bytes, t + 40);
    let r = result(&out.events);
    assert_eq!(r.text, format!("{}{}", test_start(), test_end()));
    assert!(!r.text.contains('\u{FF}'));
}

/// A line far longer than the firmware writes at once still ends the report at its TEST END.
#[test]
fn a_test_end_at_the_end_of_a_very_long_line_still_ends_the_report() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    p.receive(&[ack(), test_start().into_bytes()].concat(), t + 40);
    p.receive(&[b'y'; 5000], t + 50);
    let out = p.receive(test_end().as_bytes(), t + 60);
    let r = result(&out.events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.text.len(), 82 + 5000 + 82);
}

// --- The ways it ends early -----------------------------------------------------------------

/// No ACK within 2 s: the command did not land. The result says so and the link is READY.
#[test]
fn no_ack_within_2_s_ends_it_unanswered_and_hands_the_link_back() {
    let (mut p, t) = ready("factory_test_unanswered");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    let out = p.tick(t + 10 + DEFAULT_TIMEOUT_MS - 1);
    assert!(out.events.is_empty());
    let out = p.tick(t + 10 + DEFAULT_TIMEOUT_MS);
    assert_eq!(
        out.events,
        [
            Event::FactoryTestResult(report(
                2,
                FactoryTestOutcome::Unanswered,
                FactoryTestVerdict::None,
                0,
                ""
            )),
            Event::StateChanged(State::Ready),
        ]
    );
    assert!(out.writes.is_empty());
}

/// The report runs past its suite's time (the LEDs', 45 s, from the command), never quiet for
/// 10 s: it ends incomplete with what came, and the rest is swallowed, none of it taken for
/// replies, until its TEST END line; the status the firmware pushed after it is taken.
#[test]
fn a_report_past_its_suite_s_time_ends_incomplete_and_the_rest_is_swallowed() {
    let (mut p, t) = ready("factory_test_runs_out_of_time");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let leds = shimmer3r_leds();
    let first = [test_start(), "Firmware version: v1.01.016\r\n".to_string()];
    let (events, _) = deliver(&mut p, &ack(), &first, t + 40, 0);
    assert!(without_text(&events).is_empty());
    // A line every 8 s, as from a slow device.
    let mut events = Vec::new();
    for (i, line) in leds[..5].iter().enumerate() {
        events.extend(
            p.receive(line.as_bytes(), t + 40 + 8000 * (i as u64 + 1))
                .events,
        );
    }
    assert!(without_text(&events).is_empty());
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[1];
    assert_eq!(p.next_deadline(), Some(limit));

    let out = p.tick(limit);
    let mut text = first.concat();
    text.push_str(&leds[..5].concat());
    assert_eq!(
        out.events,
        [Event::FactoryTestResult(report(
            1,
            FactoryTestOutcome::Incomplete,
            FactoryTestVerdict::None,
            0,
            &text
        ))]
    );
    assert_eq!(p.state(), State::FactoryTesting, "the rest is still coming");

    let mut events = Vec::new();
    for (i, line) in leds[5..9].iter().enumerate() {
        events.extend(
            p.receive(line.as_bytes(), t + 48_040 + 8000 * i as u64)
                .events,
        );
    }
    assert!(events.is_empty(), "swallowed: {:?}", events);
    let last = [leds[9].as_bytes(), test_end().as_bytes(), &status(IDLE)].concat();
    let out = p.receive(&last, t + 80_040);
    let drained = leds[5..].concat().len() + test_end().len();
    match &out.events[..] {
        [Event::Discarded(d), Event::StateChanged(State::Ready), Event::Status(_)] => assert_eq!(
            d,
            &format!(
                "{} byte(s) of the factory test's report dropped after its result",
                drained
            )
        ),
        other => panic!("{:?}", other),
    }
}

/// Once the report has started, 10 s of quiet ends it incomplete, and the link, quiet already, is
/// READY at once.
#[test]
fn a_report_that_goes_quiet_ends_incomplete_and_hands_the_link_back() {
    let (mut p, t) = ready("factory_test_goes_quiet");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    let writes = shimmer3r_chips_pass();
    let (_, last) = deliver(&mut p, &ack(), &writes[..29], t + 40, 100);
    assert_eq!(p.next_deadline(), Some(last + FACTORY_TEST_QUIET_MS));
    assert!(p.tick(last + FACTORY_TEST_QUIET_MS - 1).events.is_empty());

    let out = p.tick(last + FACTORY_TEST_QUIET_MS);
    assert_eq!(
        out.events,
        [
            Event::FactoryTestResult(report(
                2,
                FactoryTestOutcome::Incomplete,
                FactoryTestVerdict::None,
                0,
                &writes[..29].concat()
            )),
            Event::StateChanged(State::Ready),
        ]
    );
}

/// Before TEST START, quiet does not end the report: the device may be slow to start it. Only
/// the suite's time does.
#[test]
fn quiet_before_test_start_does_not_end_the_report() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    p.receive(
        &[ack(), b"preamble with no banner\r\n".to_vec()].concat(),
        t + 40,
    );
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[2];
    assert_eq!(p.next_deadline(), Some(limit));
    assert!(p
        .tick(t + 40 + FACTORY_TEST_QUIET_MS + 5000)
        .events
        .is_empty());
    assert_eq!(p.state(), State::FactoryTesting);
}

/// Every read starts the quiet over: lines 9.5 s apart never end it.
#[test]
fn every_read_starts_the_quiet_over() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    p.receive(&[ack(), test_start().into_bytes()].concat(), t + 40);
    let mut at = t + 40;
    for _ in 0..5 {
        at += FACTORY_TEST_QUIET_MS - 500;
        assert!(p.tick(at - 1).events.is_empty());
        assert!(without_text(&p.receive(b"\t-> Idle...\r\n", at).events).is_empty());
    }
    assert_eq!(p.state(), State::FactoryTesting);
    let out = p.tick(at + FACTORY_TEST_QUIET_MS);
    assert_eq!(result(&out.events).outcome, FactoryTestOutcome::Incomplete);
    assert_eq!(p.state(), State::Ready);
}

/// A report given up is swallowed until the link has been quiet for 10 s.
#[test]
fn a_report_given_up_is_swallowed_until_the_link_is_quiet() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    p.receive(&ack(), t + 30);
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[2];
    let out = p.tick(limit);
    assert_eq!(result(&out.events).outcome, FactoryTestOutcome::Incomplete);
    assert_eq!(result(&out.events).text, "");
    // The link has said nothing since the ACK, a minute ago; the quiet counts from the give-up on.
    assert_eq!(p.next_deadline(), Some(limit + FACTORY_TEST_QUIET_MS));
    assert!(p.tick(limit + 1).events.is_empty());

    assert!(p
        .receive(b"still printing\r\n", limit + 1000)
        .events
        .is_empty());
    assert_eq!(
        p.next_deadline(),
        Some(limit + 1000 + FACTORY_TEST_QUIET_MS)
    );
    assert!(p
        .tick(limit + 1000 + FACTORY_TEST_QUIET_MS - 1)
        .events
        .is_empty());
    let out = p.tick(limit + 1000 + FACTORY_TEST_QUIET_MS);
    assert_eq!(
        out.events,
        [
            Event::Discarded(
                "16 byte(s) of the factory test's report dropped after its result".into()
            ),
            Event::StateChanged(State::Ready),
        ]
    );
}

/// A report given up that never goes quiet is swallowed for the suite's time once more, then the
/// link is handed back anyway.
#[test]
fn a_report_given_up_that_never_goes_quiet_is_swallowed_for_its_suite_s_time() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    p.receive(&ack(), t + 30);
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[1];
    p.tick(limit);
    let mut at = limit;
    let mut states_seen = Vec::new();
    while at < limit + FACTORY_TEST_LIMIT_MS[1] + 5000 {
        at += 500;
        if let Some(d) = p.next_deadline().filter(|&d| d <= at) {
            states_seen.extend(states(&p.tick(d).events));
        }
        if p.state() == State::FactoryTesting {
            p.receive(b"chatter\r\n", at);
        }
    }
    assert_eq!(states_seen, [State::Ready]);
    assert_eq!(p.state(), State::Ready);
}

/// The link lost mid-report: the result, with what came, before LINK_LOST.
#[test]
fn a_link_lost_mid_report_ends_it_with_what_came() {
    let (mut p, t) = ready("factory_test_link_lost");
    start(&mut p, FACTORY_TEST_MAIN, t + 10);
    let writes = shimmer3r_everything_fail();
    deliver(&mut p, &ack(), &writes[..12], t + 40, 100);

    let out = p.link_lost("the device went out of range", t + 1500);
    assert_eq!(
        out.events,
        [
            Event::FactoryTestResult(report(
                0,
                FactoryTestOutcome::LinkLost,
                FactoryTestVerdict::None,
                0,
                &writes[..12].concat()
            )),
            Event::LinkLost("the device went out of range".into()),
            Event::StateChanged(State::Disconnected),
        ]
    );
}

/// A link lost while a report given up is swallowed: its result was given, and is not given
/// twice.
#[test]
fn a_link_lost_while_a_report_is_swallowed_gives_no_second_result() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    p.receive(&ack(), t + 30);
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[2];
    p.tick(limit);
    let out = p.link_lost("gone", limit + 100);
    assert_eq!(
        out.events,
        [
            Event::LinkLost("gone".into()),
            Event::StateChanged(State::Disconnected)
        ]
    );
}

// --- While it runs --------------------------------------------------------------------------

/// The state says a factory test runs. A call that needs READY fails the protocol meanwhile, as in
/// any other state; the test ends incomplete first, with what came.
#[test]
fn a_call_while_it_runs_fails_the_protocol_and_ends_the_test_first() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_ICS, t + 10);
    p.receive(&[ack(), test_start().into_bytes()].concat(), t + 40);
    assert_eq!(p.state(), State::FactoryTesting);

    let out = p.start_streaming(t + 50);
    assert!(out.writes.is_empty());
    match &out.events[..] {
        [Event::FactoryTestResult(r), Event::Error(e), Event::StateChanged(State::Failed)] => {
            assert_eq!(r.outcome, FactoryTestOutcome::Incomplete);
            assert_eq!(r.text, test_start());
            assert_eq!(e, "start_streaming() called in state FactoryTesting");
        }
        other => panic!("{:?}", other),
    }
}

/// A second factory test while one runs fails the protocol too.
#[test]
fn a_second_factory_test_while_one_runs_fails_the_protocol() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let out = p.start_factory_test(FACTORY_TEST_MAIN, t + 20);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["start_factory_test() called in state FactoryTesting"]
    );
}

/// While streaming the firmware refuses the test (ShimBt_isCmdBlockedWhileSensing), and the core
/// does not send it: from READY only, as every call that needs READY.
#[test]
fn a_factory_test_while_streaming_fails_the_protocol_and_sends_nothing() {
    let (mut p, t) = ready("");
    p.start_streaming(t + 10);
    p.receive(&ack(), t + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.start_factory_test(FACTORY_TEST_ICS, t + 40);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["start_factory_test() called in state Streaming"]
    );
    assert_eq!(p.state(), State::Failed);
}

/// Bytes before the ACK are not a reply: they are dropped, as before any command's ACK, and the
/// ACK is still found. The firmware sends the ACK before the report (TASK_BT_RESPOND outranks
/// TASK_FACTORY_TEST), so nothing before it is the report's.
#[test]
fn bytes_before_the_ack_are_dropped_and_the_ack_still_found() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let bytes = [
        vec![0x00, 0x00],
        ack(),
        test_start().into_bytes(),
        test_end().into_bytes(),
    ]
    .concat();
    let out = p.receive(&bytes, t + 40);
    assert_eq!(
        out.events[0],
        Event::Discarded("2 unexpected byte(s) dropped".into())
    );
    let r = result(&out.events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    assert_eq!(r.text, format!("{}{}", test_start(), test_end()));
}

/// After a NACK, what follows in the same read (a status the firmware pushed) is taken as a reply,
/// READY.
#[test]
fn a_nack_ends_it_refused_and_what_follows_is_taken_as_a_reply() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_MAIN, t + 10);
    let out = p.receive(&[framed(vec![0xFE]), status(LOGGING)].concat(), t + 30);
    match &out.events[..] {
        [Event::FactoryTestResult(r), Event::StateChanged(State::Ready), Event::Status(s)] => {
            assert_eq!(r.outcome, FactoryTestOutcome::Refused);
            assert!(s.sd_logging && s.sensing);
        }
        other => panic!("{:?}", other),
    }
}

/// The battery and status reads the host asks for meanwhile wait: they go once the link is READY.
#[test]
fn reads_asked_for_while_it_runs_go_once_it_ends() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    p.receive(&[ack(), test_start().into_bytes()].concat(), t + 40);
    let out = p.read_status(t + 50);
    assert!(out.writes.is_empty() && out.events.is_empty());
    let out = p.read_battery(t + 60);
    assert!(out.writes.is_empty() && out.events.is_empty());
    assert_eq!(p.next_deadline(), Some(t + 40 + FACTORY_TEST_QUIET_MS));

    let out = p.receive(test_end().as_bytes(), t + 70);
    assert_eq!(result(&out.events).outcome, FactoryTestOutcome::Complete);
    assert_eq!(p.next_deadline(), Some(t + 70), "the status read is due");
    let out = p.tick(t + 70);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    p.receive(&status(IDLE), t + 90);
    // The battery read, put off a second while the test held the link.
    assert_eq!(p.next_deadline(), Some(t + 1060));
    let out = p.tick(t + 1060);
    assert_eq!(out.writes, [vec![GET_VBATT_COMMAND]]);
}

/// Asked for while the keep-alive status read awaits its reply, the test waits for that reply:
/// the command goes once the link is free, and its ACK time runs from then.
#[test]
fn asked_for_while_a_reply_is_awaited_it_goes_once_the_link_is_free() {
    let (mut p, _) = ready("");
    let quiet = p.next_deadline().unwrap();
    let out = p.tick(quiet);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);

    let out = p.start_factory_test(FACTORY_TEST_ICS, quiet + 10);
    assert!(out.writes.is_empty());
    assert_eq!(out.events, [Event::StateChanged(State::FactoryTesting)]);
    // The keep-alive's answer frees the link for the test's own status read, then its command.
    let out = p.receive(&status(IDLE), quiet + 30);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    let out = p.receive(&status(IDLE), quiet + 50);
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, 2]]);
    assert!(
        matches!(&out.events[..], [Event::Status(_)]),
        "{:?}",
        out.events
    );
    assert_eq!(p.next_deadline(), Some(quiet + 50 + DEFAULT_TIMEOUT_MS));
}

// --- Suites the firmware does not run -------------------------------------------------------

/// A suite above 3: the firmware acknowledges it and prints nothing (FACTORY_TEST_COUNT), so it is
/// refused before anything is sent, failing the protocol as an argument a call does not take does.
#[test]
fn a_suite_the_firmware_does_not_run_fails_the_protocol_and_sends_nothing() {
    let (mut p, t) = ready("factory_test_suite_refused");
    let out = p.start_factory_test(4, t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        [
            "start_factory_test() given suite 4; the firmware runs suites 0 to 3, and prints \
             nothing for another"
        ]
    );
    assert_eq!(p.state(), State::Failed);
}

/// The LED states came with Shimmer3R LogAndStream v1.00.031: before it, suite 3 is acknowledged
/// and nothing printed, so it is refused; from it, it is sent.
#[test]
fn the_led_states_are_refused_on_a_shimmer3r_before_v1_00_031() {
    let mut p = Traced::new("factory_test_led_states_before_v1_00_031");
    let t = handshake_with(&mut p, shimmer3r_on((1, 0, 30)), START_MS);
    let out = p.start_factory_test(FACTORY_TEST_LED_STATES, t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["start_factory_test() given suite 3, which LogAndStream v1.00.030 does not run"]
    );

    let mut p = Traced::untraced();
    let t = handshake_with(&mut p, shimmer3r_on((1, 0, 31)), START_MS);
    let out = start(&mut p, FACTORY_TEST_LED_STATES, t + 10);
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, 3]]);
}

/// The other suites run on any release, and a Shimmer3 runs the LED states.
#[test]
fn the_other_suites_run_on_every_supported_release() {
    for version in [(1, 0, 24), (1, 0, 30)] {
        let mut p = Traced::untraced();
        let t = handshake_with(&mut p, shimmer3r_on(version), START_MS);
        let out = start(&mut p, FACTORY_TEST_ICS, t + 10);
        assert_eq!(out.writes, [vec![SET_FACTORY_TEST, 2]], "{:?}", version);
    }
    let mut p = Traced::untraced();
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let out = start(&mut p, FACTORY_TEST_LED_STATES, t + 10);
    assert_eq!(out.writes, [vec![SET_FACTORY_TEST, 3]]);
}

/// From READY only: before the handshake it fails the protocol and sends nothing.
#[test]
fn a_factory_test_before_the_handshake_fails_the_protocol() {
    let mut p = Traced::untraced();
    p.connect(START_MS);
    let out = p.start_factory_test(FACTORY_TEST_MAIN, START_MS + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        ["start_factory_test() called in state Connecting"]
    );
    assert_eq!(p.state(), State::Failed);
}

// --- The envelope ---------------------------------------------------------------------------

/// The Overall Result line as ShimFactoryTest_run prints it, and as Shimmer3R LogAndStream v1.00.010
/// to v1.00.016 printed it (FAIL with no mask); none where there is no such line.
#[test]
fn the_overall_result_line_is_read_as_the_firmware_prints_it() {
    let pass = "x\r\n\r\nOverall Result = PASS\r\nend\r\n";
    assert_eq!(overall_result(pass), (FactoryTestVerdict::Pass, 0));
    let fail = "\r\nOverall Result = FAIL (0x00801040)\r\n";
    assert_eq!(
        overall_result(fail),
        (FactoryTestVerdict::Fail, 0x0080_1040)
    );
    let all = "\r\nOverall Result = FAIL (0xFFFFFFFF)\r\n";
    assert_eq!(overall_result(all), (FactoryTestVerdict::Fail, u32::MAX));
    let old = "\r\nOverall Result = FAIL\r\n";
    assert_eq!(overall_result(old), (FactoryTestVerdict::Fail, 0));
    assert_eq!(
        overall_result(&joined(&shimmer3r_leds_report())),
        (FactoryTestVerdict::None, 0)
    );
    assert_eq!(overall_result(""), (FactoryTestVerdict::None, 0));
    assert_eq!(
        overall_result("Overall Result is PASS\r\n"),
        (FactoryTestVerdict::None, 0)
    );
}

/// The values the C ABI gives: complete, the outcome, the suite, the verdict and the mask.
#[test]
fn a_result_s_values_are_the_c_abi_s() {
    let r = report(
        3,
        FactoryTestOutcome::LinkLost,
        FactoryTestVerdict::Pass,
        0xFFFF_FFFF,
        "",
    );
    assert_eq!(r.values(), [0.0, 4.0, 3.0, 1.0, 4_294_967_295.0]);
    let r = report(
        0,
        FactoryTestOutcome::Complete,
        FactoryTestVerdict::None,
        0,
        "",
    );
    assert_eq!(r.values(), [1.0, 0.0, 0.0, 0.0, 0.0]);
}

// --- The report as it comes (C ABI 27) ---------------------------------------------------------

/// The report's parts among the events, in order.
fn parts(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::FactoryTestReportText(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

/// The report comes as the core collects it, a FactoryTestReportText for each read that adds to
/// it: the TEST START line whole once it has ended (here cut across two reads), then the bytes as
/// they come, without a line before TEST START or bytes that are not text. Joined in order, the
/// parts are the result's text, and every one comes before the result. Traced.
#[test]
fn the_report_comes_as_it_is_collected_and_its_parts_are_the_result_s_text() {
    let (mut p, t) = ready("factory_test_report_text");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let banner = test_start();
    let mut events = Vec::new();
    let preamble = [
        ack(),
        b"boot noise\r\n\x00".to_vec(),
        banner.as_bytes()[..30].to_vec(),
    ];
    events.extend(p.receive(&preamble.concat(), t + 40).events);
    assert!(parts(&events).is_empty(), "nothing until TEST START's line ends");
    events.extend(p.receive(&banner.as_bytes()[30..], t + 50).events);
    assert_eq!(parts(&events), std::slice::from_ref(&banner), "the TEST START line whole");

    let leds = shimmer3r_leds_report();
    let (more, _) = deliver(&mut p, &[], &leds[1..], t + 60, 10);
    events.extend(more);
    let r = result(&events);
    assert_eq!(r.outcome, FactoryTestOutcome::Complete);
    let got = parts(&events);
    assert_eq!(got.concat(), r.text, "the parts joined are the result's text");
    assert_eq!(got.len(), leds.len(), "one part a read once started");
    let at_result = events
        .iter()
        .position(|e| matches!(e, Event::FactoryTestResult(_)))
        .unwrap();
    assert!(parts(&events[at_result..]).is_empty(), "none after the result");
    assert_eq!(p.state(), State::Ready);
}

/// A report given up gives no part after its result: what is swallowed of it is not the report.
#[test]
fn a_report_given_up_gives_no_part_after_its_result() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    let first = [ack(), test_start().into_bytes()].concat();
    let out = p.receive(&first, t + 40);
    assert_eq!(parts(&out.events), [test_start()]);
    let limit = t + 10 + FACTORY_TEST_LIMIT_MS[1];
    let line = "LED test (S3R_TEST_0027):\r\n";
    p.receive(line.as_bytes(), limit - 1000);
    let out = p.tick(limit);
    assert_eq!(result(&out.events).text, format!("{}{}", test_start(), line));
    let mut events = Vec::new();
    events.extend(p.receive(b"\t-> Idle...\r\n", limit + 100).events);
    events.extend(p.receive(test_end().as_bytes(), limit + 200).events);
    assert!(parts(&events).is_empty(), "{:?}", events);
    assert_eq!(p.state(), State::Ready);
}

/// A host that stops waiting for a test (a Cancel) need do nothing: the core keeps the link
/// FACTORY_TESTING while the device prints, and hands it back READY once the report ends, with no
/// call from the host.
#[test]
fn a_host_that_stops_waiting_needs_to_call_nothing_for_the_link_to_come_back() {
    let (mut p, t) = ready("");
    start(&mut p, FACTORY_TEST_LEDS, t + 10);
    p.receive(&[ack(), test_start().into_bytes()].concat(), t + 40);
    assert_eq!(p.state(), State::FactoryTesting);
    // The host has stopped listening; the device prints on.
    let (events, _) = deliver(&mut p, &[], &shimmer3r_leds_report()[1..], t + 1000, 2000);
    assert_eq!(states(&events), [State::Ready]);
    assert_eq!(result(&events).outcome, FactoryTestOutcome::Complete);
}
