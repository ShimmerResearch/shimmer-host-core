//! A Verisense session's operations (`src/verisense/session.rs`): the calibration blob read and
//! written over the link, and the MAX86xxx PPG LED test with its verdict; with their requests'
//! bytes (`message`) and the verdict's rules (`ppg_led_test`).
//!
//! The sensor is scripted after the firmware's handlers (asm_payload_parse.c, asm_calibration.c):
//! the calibration read answered with one response holding the whole blob; each chunk of a write
//! put at its offset, the blob taken once its length field's bytes have come, and every chunk
//! ACKed; the LED test ACKed on a board with a MAX86xxx that answers, and NACKed (NACK_GENERIC)
//! on one whose MAX86xxx does not, and on a board without one; and the other debug commands as
//! the firmware's debug dispatch takes them by their length, each ACKed, answered or NACKed as it
//! does.
//!
//! The last tests write the operations' traces (conformance/README.md), to
//! `conformance/library-traces/`: the C ABI does not carry these calls yet, so no binding replays
//! them.

mod common;

use std::collections::HashSet;

use common::trace::TracedVerisenseSession;

use shimmer_logandstream::verisense::calibration::{
    CalibrationBlob, CalibrationBlock, LSM6DSV_ACCEL,
};
use shimmer_logandstream::verisense::message::{
    self, encode, header, Command, Property, CALIBRATION_CHUNK, CALIBRATION_MAX_BYTES,
};
use shimmer_logandstream::verisense::payloads::{
    MemoryLookupTable, ProductionConfig, ProductionConfigExtension,
};
use shimmer_logandstream::verisense::ppg_led_test::{
    classify_refusal, failure_message, hardware_ppg_support, PpgLedTestFailure,
};
use shimmer_logandstream::verisense::session::*;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const START: u64 = 1000;

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

/// The driver's default operational configuration.
fn operational() -> Vec<u8> {
    let hex = "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The blob a second-generation Pulse+ seeds: 14 blocks, 1020 bytes, 8 chunks.
fn seeded() -> Vec<u8> {
    CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3))
        .bytes()
        .unwrap()
}

/// The seeded blob with the LSM6DSV accel's first range calibrated.
fn calibrated() -> Vec<u8> {
    let mut blob = CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3));
    let b = blob
        .blocks
        .iter_mut()
        .find(|b| b.sensor_id == LSM6DSV_ACCEL && b.range == 0)
        .unwrap();
    let mut imu = b.imu().unwrap();
    imu.bias = [12.5, -3.0, 7.25];
    imu.sensitivity = [1680.0, 1665.5, 1670.25];
    *b = CalibrationBlock {
        time_s: 1_762_000_000,
        quality: 3,
        ..CalibrationBlock::new(LSM6DSV_ACCEL, 0, &imu)
    };
    blob.bytes().unwrap()
}

/// A Verisense, scripted after the firmware's handlers.
struct Sensor {
    production: Vec<u8>,
    /// The calibration blob it holds, and its RAM copy, which a write's chunks are put into.
    calibration: Vec<u8>,
    ram: Vec<u8>,
    /// The bytes the write under way is to end at, and those come so far.
    expected: usize,
    received: usize,
    /// The board has a MAX86xxx (doesHwSupportPpg), and it answers (max86xxx_ledTest).
    ppg_fitted: bool,
    ppg_answers: bool,
    /// Requests (by header) never answered.
    silent: HashSet<u8>,
    /// The write's chunk, by its place from 0, that is NACKed.
    refuse_chunk: Option<usize>,
    chunks: usize,
    /// Each answer cut into pieces of this many bytes.
    piece: Option<usize>,
    writes: Vec<Write>,
    /// The board has status LEDs; a DFU request is pending; the firmware is built with the test
    /// lookup table; the payloads whose CRC fails, by bank index; a reset is armed for the next
    /// disconnect; the logged data was erased.
    leds: bool,
    dfu_pending: bool,
    test_table: bool,
    crc_failures: Vec<u16>,
    reset_armed: bool,
    erased: bool,
}

impl Sensor {
    fn new(hardware: HardwareVersion) -> Self {
        let production = ProductionConfig::new("2F31", "E1234567", hardware, fw(2, 1, 3))
            .bytes()
            .unwrap();
        let calibration = seeded();
        Sensor {
            production,
            ram: calibration.clone(),
            calibration,
            expected: 0,
            received: 0,
            ppg_fitted: true,
            ppg_answers: true,
            silent: HashSet::new(),
            refuse_chunk: None,
            chunks: 0,
            piece: None,
            writes: Vec::new(),
            leds: true,
            dfu_pending: false,
            test_table: false,
            crc_failures: Vec::new(),
            reset_armed: false,
            erased: false,
        }
    }

    /// A debug write (CMD_AR_TEST_CMD), by its payload's length then its mode.
    fn debug(&mut self, payload: &[u8]) -> Vec<u8> {
        let ack = Self::message(Command::Ack, Property::FwDebug, &[]);
        let nack = Self::message(Command::NackGeneric, Property::FwDebug, &[]);
        let response = |p: &[u8]| Self::message(Command::Response, Property::FwDebug, p);
        match (payload.len(), payload[0]) {
            (1, 0x11) | (5, 0x14) => ack,
            (1, 0x13) => {
                self.reset_armed = true;
                ack
            }
            (1, 0x15) if self.dfu_pending => nack,
            (1, 0x15) => ack,
            (1, 0x0C) if self.test_table => {
                self.erased = true;
                // The tail and head, then two banks.
                response(&[0x00, 0x00, 0x02, 0x00, 0x01, 0x00, 0x00, 0x01, 0x01, 0x00])
            }
            (1, 0x0F) => {
                let bytes: Vec<u8> = self
                    .crc_failures
                    .iter()
                    .flat_map(|i| i.to_le_bytes())
                    .collect();
                response(&bytes)
            }
            (2, 0x0D) if self.leds => ack,
            (2, 0x0E) if self.ppg_fitted && self.ppg_answers => ack,
            _ => nack,
        }
    }

    fn message(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
        encode(header(command, property), payload)
    }

    /// A chunk of a calibration write (AsmCalib_ramWrite): put at its offset; from offset 0 or 1,
    /// a fresh write ending at the length field's bytes plus 2.
    fn write_chunk(&mut self, payload: &[u8]) -> Vec<u8> {
        let place = self.chunks;
        self.chunks += 1;
        let offset = u16::from_le_bytes([payload[0], payload[1]]) as usize;
        let chunk = &payload[2..];
        if self.refuse_chunk == Some(place) || chunk.len() > 128 || offset + chunk.len() > 1280 {
            return Self::message(Command::NackGeneric, Property::Calibration, &[]);
        }
        if self.ram.len() < offset + chunk.len() {
            self.ram.resize(offset + chunk.len(), 0);
        }
        self.ram[offset..offset + chunk.len()].copy_from_slice(chunk);
        if offset < 2 {
            self.expected = u16::from_le_bytes([self.ram[0], self.ram[1]]) as usize + 2;
            self.received = chunk.len();
        } else {
            self.received += chunk.len();
        }
        if self.received >= self.expected {
            self.calibration = self.ram[..self.expected].to_vec();
            self.received = 0;
        }
        Self::message(Command::Ack, Property::Calibration, &[])
    }

    fn answer(&mut self, w: &Write) -> Vec<Vec<u8>> {
        self.writes.push(w.clone());
        let h = w.bytes[0];
        if self.silent.contains(&h) {
            return Vec::new();
        }
        let whole = match h {
            0x13 => Self::message(
                Command::Response,
                Property::ConfigProd,
                &self.production.clone(),
            ),
            0x14 => Self::message(Command::Response, Property::ConfigOper, &operational()),
            0x1D => Self::message(
                Command::Response,
                Property::Calibration,
                &self.calibration.clone(),
            ),
            0x2D => {
                let payload = w.bytes[3..].to_vec();
                self.write_chunk(&payload)
            }
            0x29 => {
                let payload = w.bytes[3..].to_vec();
                self.debug(&payload)
            }
            _ => return Vec::new(),
        };
        match self.piece {
            None => vec![whole],
            Some(n) => whole.chunks(n).map(<[u8]>::to_vec).collect(),
        }
    }
}

/// Every write, event and operation event of a run, and when it ended.
#[derive(Default)]
struct Run {
    writes: Vec<Write>,
    events: Vec<Event>,
    operations: Vec<OperationEvent>,
    end: u64,
}

trait Link {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output;
    fn tick(&mut self, now: u64) -> Output;
    fn next_deadline(&self) -> Option<u64>;
}

impl Link for VerisenseSession {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        VerisenseSession::receive(self, bytes, now)
    }
    fn tick(&mut self, now: u64) -> Output {
        VerisenseSession::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        VerisenseSession::next_deadline(self)
    }
}

impl Link for TracedVerisenseSession {
    fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        TracedVerisenseSession::receive(self, bytes, now)
    }
    fn tick(&mut self, now: u64) -> Output {
        TracedVerisenseSession::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        VerisenseSession::next_deadline(self)
    }
}

/// Runs the session against the sensor from `out` until `done` holds and nothing is left to
/// answer: each write answered 20 ms after it, each deadline ticked.
fn run(
    s: &mut impl Link,
    sensor: &mut Sensor,
    out: Output,
    start: u64,
    done: impl Fn(&Run) -> bool,
) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        operations: out.operations,
        end: start,
    };
    let mut pending: Vec<(u64, Write)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !done(&all) {
        assert!(
            t < start + 120_000,
            "the run did not finish: {:?}",
            all.operations
        );
        let deadline = s.next_deadline();
        let o = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = t.max(when);
                let mut o = Output::default();
                for (i, chunk) in sensor.answer(&w).into_iter().enumerate() {
                    let r = s.receive(&chunk, t + i as u64);
                    o.writes.extend(r.writes);
                    o.events.extend(r.events);
                    o.operations.extend(r.operations);
                }
                o
            }
            _ => match deadline {
                Some(d) => {
                    t = t.max(d);
                    s.tick(t)
                }
                None => break,
            },
        };
        pending.extend(o.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(o.writes);
        all.events.extend(o.events);
        all.operations.extend(o.operations);
    }
    all.end = t;
    all
}

fn is_ready(r: &Run) -> bool {
    r.events.iter().any(|e| matches!(e, Event::Ready { .. }))
}

fn has_result(r: &Run) -> bool {
    r.operations
        .iter()
        .any(|e| matches!(e, OperationEvent::Result { .. }))
}

/// The run's one operation result.
fn result(operations: &[OperationEvent]) -> (Operation, bool, String) {
    let r: Vec<_> = operations
        .iter()
        .filter_map(|e| match e {
            OperationEvent::Result {
                operation,
                complete,
                message,
            } => Some((*operation, *complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(r.len(), 1, "one result: {:?}", operations);
    r[0].clone()
}

/// The LED test's failure, if it gave one.
fn led_failure(operations: &[OperationEvent]) -> Option<(PpgLedTestFailure, Option<bool>)> {
    operations.iter().find_map(|e| match e {
        OperationEvent::PpgLedTestFailed {
            failure,
            hardware_ppg_support,
        } => Some((*failure, *hardware_ppg_support)),
        _ => None,
    })
}

fn ready_on(s: &mut impl Link, sensor: &mut Sensor, out: Output) -> u64 {
    let r = run(s, sensor, out, START, is_ready);
    assert!(is_ready(&r), "{:?}", r.events);
    r.end
}

fn ready(sensor: &mut Sensor) -> (VerisenseSession, u64) {
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let t = ready_on(&mut s, sensor, out);
    (s, t)
}

fn calibration_writes(sensor: &Sensor) -> Vec<Vec<u8>> {
    sensor
        .writes
        .iter()
        .filter(|w| w.bytes[0] == 0x2D)
        .map(|w| w.bytes.clone())
        .collect()
}

// --- The requests --------------------------------------------------------------------------------

/// The read: READ of CMD_AR_CFG_CALIB, no payload.
#[test]
fn the_calibration_read_is_its_header_alone() {
    assert_eq!(message::read_calibration(), [0x1D, 0x00, 0x00]);
}

/// The write: the blob in 128-byte chunks from its start, each WRITE of CMD_AR_CFG_CALIB with the
/// chunk's offset (LSB first) before it; the last one shorter.
#[test]
fn the_calibration_write_is_chunked_with_each_chunks_offset() {
    let blob = seeded();
    assert_eq!(blob.len(), 1020);
    let chunks = message::write_calibration(&blob).unwrap();
    assert_eq!(chunks.len(), 8);
    for (i, c) in chunks.iter().enumerate() {
        let offset = i * CALIBRATION_CHUNK;
        let n = CALIBRATION_CHUNK.min(blob.len() - offset);
        assert_eq!(c[0], 0x2D);
        assert_eq!(
            u16::from_le_bytes([c[1], c[2]]) as usize,
            n + 2,
            "chunk {}'s length",
            i
        );
        assert_eq!(
            u16::from_le_bytes([c[3], c[4]]) as usize,
            offset,
            "chunk {}'s offset",
            i
        );
        assert_eq!(&c[5..], &blob[offset..offset + n]);
    }
    assert_eq!(chunks[7].len(), 5 + 1020 - 7 * 128);
    assert_eq!(&chunks[1][..5], [0x2D, 0x82, 0x00, 0x80, 0x00]);
}

/// A blob of 128 bytes or less is one chunk at offset 0.
#[test]
fn a_short_blob_is_one_chunk() {
    let blob = CalibrationBlob {
        blocks: Vec::new(),
        ..CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3))
    };
    let bytes = blob.bytes().unwrap();
    let chunks = message::write_calibration(&bytes).unwrap();
    assert_eq!(chunks, [[&[0x2D, 14, 0, 0, 0][..], &bytes].concat()]);
}

/// Refused unsent: bytes that are not a blob (its length field wrong, or short), and a blob larger
/// than the firmware's RAM copy.
#[test]
fn a_blob_the_firmware_would_take_wrongly_is_refused_unsent() {
    let mut blob = seeded();
    blob[0] ^= 0x01;
    assert!(message::write_calibration(&blob)
        .unwrap_err()
        .contains("length field"));
    assert!(message::write_calibration(&[0; 4])
        .unwrap_err()
        .contains("at least 12 bytes"));

    let mut big = CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3));
    let extra = big.blocks[0].clone();
    big.blocks.extend(vec![extra; 4]);
    let bytes = big.bytes().unwrap();
    assert_eq!(bytes.len(), 1308);
    assert!(bytes.len() > CALIBRATION_MAX_BYTES);
    let why = message::write_calibration(&bytes).unwrap_err();
    assert_eq!(
        why,
        "the firmware holds a calibration blob of at most 1280 bytes; this is 1308"
    );
}

/// Refused unsent: a blob in a layout other than the one the firmware loads. The firmware would
/// take it and ACK every chunk, then fall back to its defaults at its next start.
#[test]
fn a_blob_in_another_format_is_refused_unsent() {
    let other = CalibrationBlob {
        format_version: 1,
        ..CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3))
    };
    let bytes = other.bytes().unwrap();
    let why = message::write_calibration(&bytes).unwrap_err();
    assert!(
        why.contains("format version is 1") && why.contains("only version 2"),
        "{}",
        why
    );
}

/// Refused unsent unless the device reports v2.00.006 or later: before it a chunk overran the
/// firmware's receive buffer. Firmware not known (a production configuration erased) is refused
/// too; v2.00.006 is written.
#[test]
fn a_calibration_write_needs_firmware_v2_00_006() {
    for (production, says) in [
        (
            ProductionConfig::new("2F31", "E1234567", hw(68, 9), fw(2, 0, 5))
                .bytes()
                .unwrap(),
            "the device reports v2.00.005",
        ),
        (vec![0xFF; 56], "the device's firmware version is not known"),
    ] {
        let mut sensor = Sensor::new(hw(68, 9));
        sensor.production = production;
        let mut s = VerisenseSession::new();
        let out = s.connect(START);
        let r = run(&mut s, &mut sensor, out, START, is_ready);
        let out = s.write_calibration(&calibrated(), r.end + 10);
        assert!(out.writes.is_empty());
        let (_, complete, why) = result(&out.operations);
        assert!(
            !complete && why.starts_with("not sent: ") && why.contains(says),
            "{}",
            why
        );
        assert!(why.contains("before v2.00.006"), "{}", why);
        assert_eq!(s.next_deadline(), None);
        assert!(calibration_writes(&sensor).is_empty());
    }

    let mut sensor = Sensor::new(hw(68, 9));
    sensor.production = ProductionConfig::new("2F31", "E1234567", hw(68, 9), fw(2, 0, 6))
        .bytes()
        .unwrap();
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_calibration(&calibrated(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert!(result(&r.operations).1);
    assert_eq!(sensor.calibration, calibrated());
}

/// The LED test: WRITE of FW_DEBUG, MAX86XXX_LED_TEST then 1 to start or 0 to stop.
#[test]
fn the_led_test_is_a_debug_write_of_its_mode_and_start() {
    assert_eq!(
        message::write_max86xxx_led_test(true),
        [0x29, 0x02, 0x00, 0x0E, 0x01]
    );
    assert_eq!(
        message::write_max86xxx_led_test(false),
        [0x29, 0x02, 0x00, 0x0E, 0x00]
    );
}

// --- The LED test's verdict ------------------------------------------------------------------------

fn production_of(hardware: HardwareVersion) -> ProductionConfig {
    ProductionConfig::new("2F31", "E1234567", hardware, fw(2, 1, 3))
}

/// The firmware's rule for a MAX86xxx: the PPG board, the dev board and the Pulse+ have one; the
/// IMU and the GSR+ (whose PPG is analog) do not; an SR68-8 by its internal version's bit 1.
#[test]
fn which_boards_have_a_max86xxx() {
    let support = |major, minor| hardware_ppg_support(Some(&production_of(hw(major, minor))));
    assert_eq!(support(68, 9), Some(true));
    assert_eq!(support(68, 1), Some(true));
    assert_eq!(support(63, 1), Some(true));
    assert_eq!(support(64, 1), Some(true));
    assert_eq!(support(61, 5), Some(false));
    assert_eq!(support(61, 1), Some(false));
    assert_eq!(support(62, 1), Some(false));

    let mut sr68_8 = production_of(hw(68, 8));
    let extension = |hardware_internal| ProductionConfigExtension {
        hardware_internal,
        passkey_id: None,
        passkey: None,
        advertising_name_prefix: None,
    };
    sr68_8.extension = Some(extension(0x02));
    assert_eq!(hardware_ppg_support(Some(&sr68_8)), Some(false));
    sr68_8.extension = Some(extension(0x00));
    assert_eq!(hardware_ppg_support(Some(&sr68_8)), Some(true));
    sr68_8.extension = None;
    assert_eq!(hardware_ppg_support(Some(&sr68_8)), None);
    assert_eq!(hardware_ppg_support(None), None);
}

/// A NACK on a board without a MAX86xxx is not supported; on one with it, a PPG fault, its words
/// saying the LEDs are not known to be dead; on one not known, inconclusive: the firmware refuses
/// alike for all three.
#[test]
fn a_refusal_is_classified_by_the_board() {
    assert_eq!(
        classify_refusal(Some(false)),
        PpgLedTestFailure::NotSupported
    );
    assert_eq!(classify_refusal(Some(true)), PpgLedTestFailure::PpgComms);
    assert_eq!(classify_refusal(None), PpgLedTestFailure::Unknown);

    let known = failure_message(PpgLedTestFailure::PpgComms, "");
    assert!(known.contains("PPG bus fault") && known.contains("not known to be dead"));
    let not_supported = failure_message(PpgLedTestFailure::NotSupported, "");
    assert!(not_supported.contains("no MAX86xxx") && not_supported.contains("not a fault"));
    let quiet = failure_message(PpgLedTestFailure::NoResponse, "no reply within 3000 ms");
    assert!(quiet.contains("no reply within 3000 ms") && quiet.contains("not a verdict"));
    let unknown = failure_message(PpgLedTestFailure::Unknown, "the device refused it");
    assert!(unknown.contains("inconclusive") && !unknown.contains("bus fault"));
    assert_eq!(PpgLedTestFailure::NoResponse.name(), "no-response");
}

// --- The calibration through the session -------------------------------------------------------------

/// The read: one response, the blob's bytes and the blob they read as.
#[test]
fn the_calibration_is_read_whole() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    let out = s.read_calibration(t + 10);
    assert_eq!(
        out.writes,
        [Write {
            bytes: vec![0x1D, 0, 0],
            with_response: false
        }]
    );
    assert_eq!(
        s.next_deadline(),
        Some(t + 10 + CALIBRATION_READ_TIMEOUT_MS)
    );
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    let expected = OperationEvent::Calibration {
        bytes: seeded(),
        blob: Some(CalibrationBlob::seed(hw(68, 9), fw(2, 1, 3))),
    };
    assert_eq!(r.operations[0], expected);
    assert_eq!(
        result(&r.operations),
        (
            Operation::ReadCalibration,
            true,
            "the calibration read: 1020 bytes, 14 blocks".into()
        )
    );
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None);
}

/// The blob in 20-byte notifications, joined into the one response.
#[test]
fn the_calibration_is_read_in_pieces() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.calibration = calibrated();
    let (mut s, t) = ready(&mut sensor);
    sensor.piece = Some(20);
    let out = s.read_calibration(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    let OperationEvent::Calibration { bytes, blob } = &r.operations[0] else {
        panic!("{:?}", r.operations)
    };
    assert_eq!(bytes, &calibrated());
    let imu = blob.as_ref().unwrap().imu(LSM6DSV_ACCEL, 0).unwrap();
    assert_eq!(imu.bias, [12.5, -3.0, 7.25]);
    assert!(result(&r.operations).1);
}

/// Refused (firmware without the blob), unanswered, and a reply that is not a blob: each not
/// complete, the session READY.
#[test]
fn a_calibration_read_refused_unanswered_or_not_a_blob_is_not_complete() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let nack = encode(header(Command::NackGeneric, Property::Calibration), &[]);
    let out = s.receive(&nack, t + 20);
    let (_, complete, why) = result(&out.operations);
    assert!(
        !complete && why.contains("refused") && why.contains("v2.00.004"),
        "{}",
        why
    );

    s.read_calibration(t + 100);
    assert!(s
        .tick(t + 100 + CALIBRATION_READ_TIMEOUT_MS - 1)
        .operations
        .is_empty());
    let out = s.tick(t + 100 + CALIBRATION_READ_TIMEOUT_MS);
    assert!(result(&out.operations)
        .2
        .starts_with("no reply to the calibration's read within 8000 ms"));

    s.read_calibration(t + 10_000);
    let reply = encode(
        header(Command::Response, Property::Calibration),
        &[0x05, 0x00, 0x02],
    );
    let out = s.receive(&reply, t + 10_020);
    assert_eq!(
        out.operations[0],
        OperationEvent::Calibration {
            bytes: vec![0x05, 0x00, 0x02],
            blob: None
        }
    );
    let (_, complete, why) = result(&out.operations);
    assert!(
        !complete && why.starts_with("the calibration could not be read"),
        "{}",
        why
    );
    assert_eq!(s.state(), State::Ready);
}

/// A message of another property while the read waits is discarded, and the read goes on.
#[test]
fn another_message_does_not_end_the_read() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let other = encode(header(Command::Ack, Property::ConfigOper), &[]);
    let out = s.receive(&other, t + 10);
    assert!(out.operations.is_empty());
    assert!(matches!(out.events[..], [Event::Discarded(_)]));
    let reply = encode(header(Command::Response, Property::Calibration), &seeded());
    assert!(result(&s.receive(&reply, t + 20).operations).1);
}

/// The write: each chunk once the one before is ACKed; the device holds the blob written.
#[test]
fn the_calibration_is_written_a_chunk_at_a_time() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_calibration(&calibrated(), t + 10);
    assert_eq!(out.writes.len(), 1, "one chunk at a time");
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(
        calibration_writes(&sensor),
        message::write_calibration(&calibrated()).unwrap()
    );
    assert_eq!(sensor.calibration, calibrated());
    assert_eq!(
        result(&r.operations),
        (
            Operation::WriteCalibration,
            true,
            "the calibration written: 1020 bytes in 8 chunks".into()
        )
    );

    // And read back as written.
    let out = s.read_calibration(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert!(
        matches!(&r.operations[0], OperationEvent::Calibration { bytes, .. } if bytes == &calibrated())
    );
}

/// A chunk refused ends the write, the chunks after it not sent; one unanswered ends it at its
/// deadline; a blob not sent writes nothing.
#[test]
fn a_calibration_write_refused_unanswered_or_not_sent_ends_it() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.refuse_chunk = Some(2);
    let (mut s, t) = ready(&mut sensor);
    let out = s.write_calibration(&calibrated(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(calibration_writes(&sensor).len(), 3);
    let (_, complete, why) = result(&r.operations);
    assert!(
        !complete && why.starts_with("the device refused chunk 3 of 8"),
        "{}",
        why
    );
    assert_eq!(sensor.calibration, seeded(), "the blob is not taken");

    sensor.silent.insert(0x2D);
    let t = r.end + 10;
    let out = s.write_calibration(&calibrated(), t);
    let r = run(&mut s, &mut sensor, out, t, has_result);
    assert_eq!(r.end, t + REQUEST_TIMEOUT_MS);
    assert!(result(&r.operations)
        .2
        .starts_with("no ACK to chunk 1 of 8 within 3000 ms"));

    let mut not_a_blob = calibrated();
    not_a_blob.pop();
    let out = s.write_calibration(&not_a_blob, r.end + 10);
    assert!(out.writes.is_empty());
    let (_, complete, why) = result(&out.operations);
    assert!(!complete && why.starts_with("not sent: "), "{}", why);
    assert_eq!(s.next_deadline(), None);
}

/// The operations are from READY only, one request at a time: a call out of place fails the
/// session, as the others' do.
#[test]
fn the_operations_are_from_ready_only() {
    let mut s = VerisenseSession::new();
    let out = s.read_calibration(START);
    assert!(out.writes.is_empty());
    let why = "read_calibration() called in state Disconnected".to_string();
    assert!(out.events.contains(&Event::Error {
        cause: Cause::Refused,
        message: why
    }));

    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let out = s.max86xxx_led_test(true, t + 5);
    assert!(out.writes.is_empty());
    assert_eq!(s.state(), State::Failed);
}

// --- The LED test through the session --------------------------------------------------------------

/// Started and stopped, each on its ACK.
#[test]
fn the_led_test_passes_on_its_ack() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    assert_eq!(out.writes[0].bytes, [0x29, 0x02, 0x00, 0x0E, 0x01]);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(led_failure(&r.operations), None);
    assert_eq!(
        result(&r.operations),
        (
            Operation::StartPpgLedTest,
            true,
            "the PPG LED test started: its LEDs lit".into()
        )
    );
    let out = s.max86xxx_led_test(false, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert_eq!(result(&r.operations).0, Operation::StopPpgLedTest);
    assert!(result(&r.operations).1);
}

/// A NACK on a Pulse+ whose MAX86xxx does not answer: a PPG fault, the board known to have one.
#[test]
fn a_refusal_on_a_board_with_a_max86xxx_is_a_ppg_fault() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.ppg_answers = false;
    let (mut s, t) = ready(&mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(
        led_failure(&r.operations),
        Some((PpgLedTestFailure::PpgComms, Some(true)))
    );
    let (operation, complete, why) = result(&r.operations);
    assert_eq!((operation, complete), (Operation::StartPpgLedTest, false));
    assert!(
        why.contains("PPG bus fault") && !why.contains("the board is not known"),
        "{}",
        why
    );
}

/// NACK_BAD_HEADER_PROPERTY and NACK_GENERIC on the debug property are each the LED test's
/// refusal. A NACK on another property answers another request, so it gives no verdict and the
/// test still waits. NACK_BAD_HEADER_COMMAND is sent with no property (asm_payload_parse.c,
/// sendNackBadHeaderCmd), so one with the debug property is not the device's, and is dropped.
#[test]
fn a_nack_on_the_debug_property_is_the_led_tests_refusal_and_one_elsewhere_is_not() {
    for command in [Command::NackBadHeaderProperty, Command::NackGeneric] {
        let mut sensor = Sensor::new(hw(68, 9));
        let (mut s, t) = ready(&mut sensor);
        s.max86xxx_led_test(true, t + 10);

        let other = encode(header(command, Property::Calibration), &[]);
        let out = s.receive(&other, t + 20);
        assert!(out.operations.is_empty(), "{:?}: {:?}", command, out.operations);
        assert_eq!(s.next_deadline(), Some(t + 10 + REQUEST_TIMEOUT_MS), "{:?}", command);

        let nack = encode(header(command, Property::FwDebug), &[]);
        let out = s.receive(&nack, t + 30);
        assert_eq!(
            led_failure(&out.operations),
            Some((PpgLedTestFailure::PpgComms, Some(true))),
            "{:?}",
            command
        );
        assert_eq!(result(&out.operations).0, Operation::StartPpgLedTest, "{:?}", command);
    }

    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.max86xxx_led_test(true, t + 10);
    let not_sent = encode(header(Command::NackBadHeaderCommand, Property::FwDebug), &[]);
    let out = s.receive(&not_sent, t + 20);
    assert!(out.operations.is_empty(), "{:?}", out.operations);
    assert_eq!(s.next_deadline(), Some(t + 10 + REQUEST_TIMEOUT_MS));
}

/// A NACK on an IMU board, which has no MAX86xxx: not supported.
#[test]
fn a_refusal_on_a_board_without_a_max86xxx_is_not_supported() {
    let mut sensor = Sensor::new(hw(61, 5));
    sensor.ppg_fitted = false;
    let (mut s, t) = ready(&mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(
        led_failure(&r.operations),
        Some((PpgLedTestFailure::NotSupported, Some(false)))
    );
    assert!(!result(&r.operations).1);
}

/// A NACK on a unit whose production configuration is erased: inconclusive, the board not known,
/// and not called a PPG fault.
#[test]
fn a_refusal_on_a_board_not_known_is_inconclusive_saying_so() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.production = vec![0xFF; 56];
    sensor.ppg_fitted = false;
    let mut s = VerisenseSession::new();
    let out = s.connect(START);
    let r = run(&mut s, &mut sensor, out, START, is_ready);
    let out = s.max86xxx_led_test(true, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert_eq!(
        led_failure(&r.operations),
        Some((PpgLedTestFailure::Unknown, None))
    );
    let why = result(&r.operations).2;
    assert!(why.contains("inconclusive") && why.contains("the board is not known"));
    assert!(!why.contains("bus fault"));
}

/// No reply: no response, at the request's deadline; the link lost: unknown, and DISCONNECTED.
#[test]
fn an_led_test_unanswered_or_cut_by_the_link_gives_no_verdict() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.silent.insert(0x29);
    let (mut s, t) = ready(&mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(r.end, t + 10 + REQUEST_TIMEOUT_MS);
    assert_eq!(
        led_failure(&r.operations),
        Some((PpgLedTestFailure::NoResponse, Some(true)))
    );
    assert!(result(&r.operations).2.contains("no reply within 3000 ms"));

    s.max86xxx_led_test(false, r.end + 10);
    let out = s.link_lost(r.end + 20);
    assert_eq!(
        led_failure(&out.operations),
        Some((PpgLedTestFailure::Unknown, Some(true)))
    );
    let (operation, complete, why) = result(&out.operations);
    assert_eq!((operation, complete), (Operation::StopPpgLedTest, false));
    assert!(why.contains("the link was lost"), "{}", why);
    assert_eq!(out.events, [Event::State(State::Disconnected)]);
}

/// The link lost mid-read and mid-write: each not complete, and DISCONNECTED.
#[test]
fn the_calibration_operations_end_when_the_link_is_lost() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let out = s.link_lost(t + 10);
    assert_eq!(
        result(&out.operations),
        (
            Operation::ReadCalibration,
            false,
            "the link was lost".into()
        )
    );

    let (mut s, t) = ready(&mut sensor);
    s.write_calibration(&calibrated(), t);
    let out = s.link_lost(t + 10);
    let (operation, complete, why) = result(&out.operations);
    assert_eq!((operation, complete), (Operation::WriteCalibration, false));
    assert!(why.starts_with("the link was lost; the device may hold a part-written blob"));
    assert_eq!(s.state(), State::Disconnected);
}

// --- The traces -------------------------------------------------------------------------------------

fn traced_ready(name: &str, sensor: &mut Sensor) -> (TracedVerisenseSession, u64) {
    let mut s = TracedVerisenseSession::library_only(name);
    let out = s.connect(START);
    let t = ready_on(&mut s, sensor, out);
    (s, t)
}

/// The calibration read whole (as over USB), in 244-byte notifications (as over BLE), refused, and
/// unanswered.
#[test]
fn the_calibration_read_is_traced() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = traced_ready("verisense_session_calibration_read", &mut sensor);
    let out = s.read_calibration(t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert!(result(&r.operations).1);
    sensor.piece = Some(244);
    sensor.calibration = calibrated();
    let out = s.read_calibration(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert!(result(&r.operations).1);
    s.read_calibration(r.end + 10);
    let nack = encode(header(Command::NackGeneric, Property::Calibration), &[]);
    let out = s.receive(&nack, r.end + 30);
    assert!(!result(&out.operations).1);
    sensor.silent.insert(0x1D);
    let out = s.read_calibration(r.end + 50);
    let r = run(&mut s, &mut sensor, out, r.end + 50, has_result);
    assert!(!result(&r.operations).1);
}

/// The calibration written in chunks and read back; a chunk refused; a blob not sent.
#[test]
fn the_calibration_write_is_traced() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = traced_ready("verisense_session_calibration_written", &mut sensor);
    let out = s.write_calibration(&calibrated(), t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert!(result(&r.operations).1);
    let out = s.read_calibration(r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert!(
        matches!(&r.operations[0], OperationEvent::Calibration { bytes, .. } if bytes == &calibrated())
    );
    sensor.chunks = 0;
    sensor.refuse_chunk = Some(1);
    let out = s.write_calibration(&seeded(), r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert!(!result(&r.operations).1);
    let out = s.write_calibration(&seeded()[..100], r.end + 10);
    assert!(out.writes.is_empty());
}

/// The LED test started and stopped on a Pulse+; refused there with its MAX86xxx not answering
/// (a PPG fault); and unanswered.
#[test]
fn the_led_test_is_traced() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = traced_ready("verisense_session_ppg_led_test", &mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    let out = s.max86xxx_led_test(false, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert!(result(&r.operations).1);
    sensor.ppg_answers = false;
    let out = s.max86xxx_led_test(true, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert_eq!(
        led_failure(&r.operations).unwrap().0,
        PpgLedTestFailure::PpgComms
    );
    sensor.silent.insert(0x29);
    let out = s.max86xxx_led_test(true, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert_eq!(
        led_failure(&r.operations).unwrap().0,
        PpgLedTestFailure::NoResponse
    );
}

/// The LED test refused on an IMU board (not supported), and on a unit never provisioned
/// (inconclusive, the board not known).
#[test]
fn the_led_test_refused_by_the_board_is_traced() {
    let mut sensor = Sensor::new(hw(61, 5));
    sensor.ppg_fitted = false;
    let (mut s, t) = traced_ready("verisense_session_ppg_led_test_by_board", &mut sensor);
    let out = s.max86xxx_led_test(true, t + 10);
    let r = run(&mut s, &mut sensor, out, t + 10, has_result);
    assert_eq!(
        led_failure(&r.operations).unwrap().0,
        PpgLedTestFailure::NotSupported
    );

    s.new_session();
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.production = vec![0xFF; 56];
    sensor.ppg_fitted = false;
    let t = r.end + 1000;
    let out = s.connect(t);
    let r = run(&mut s, &mut sensor, out, t, is_ready);
    let out = s.max86xxx_led_test(true, r.end + 10);
    let r = run(&mut s, &mut sensor, out, r.end + 10, has_result);
    assert_eq!(
        led_failure(&r.operations),
        Some((PpgLedTestFailure::Unknown, None))
    );
}

/// The link lost mid-read, mid-write (after its first chunk's ACK) and mid-test.
#[test]
fn the_operations_cut_by_the_link_are_traced() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = traced_ready("verisense_session_operations_link_lost", &mut sensor);
    s.read_calibration(t + 10);
    s.link_lost(t + 20);
    let ready_again = |s: &mut TracedVerisenseSession, sensor: &mut Sensor, t: u64| {
        s.new_session();
        let out = s.connect(t);
        run(s, sensor, out, t, is_ready).end
    };
    let t = ready_again(&mut s, &mut sensor, t + 1000);
    s.write_calibration(&calibrated(), t + 10);
    s.receive(
        &encode(header(Command::Ack, Property::Calibration), &[]),
        t + 30,
    );
    s.link_lost(t + 40);
    let t = ready_again(&mut s, &mut sensor, t + 1000);
    s.max86xxx_led_test(true, t + 10);
    let out = s.link_lost(t + 20);
    assert_eq!(
        led_failure(&out.operations).unwrap().0,
        PpgLedTestFailure::Unknown
    );
}

// --- The debug commands ----------------------------------------------------------------------------

/// Each request: a debug write of its mode, then its arguments (u16s LSB first).
#[test]
fn each_debug_commands_request() {
    assert_eq!(message::write_led_test(1), [0x29, 0x02, 0x00, 0x0D, 0x01]);
    assert_eq!(
        message::write_led_test(0xFF),
        [0x29, 0x02, 0x00, 0x0D, 0xFF]
    );
    assert_eq!(message::write_power_profiler(), [0x29, 0x01, 0x00, 0x11]);
    assert_eq!(message::write_system_reset(), [0x29, 0x01, 0x00, 0x13]);
    assert_eq!(
        message::write_ic_power_consumption_test(0x0102, 500),
        [0x29, 0x05, 0x00, 0x14, 0x02, 0x01, 0xF4, 0x01]
    );
    assert_eq!(message::write_delete_all_bonds(), [0x29, 0x01, 0x00, 0x15]);
    assert_eq!(
        message::write_erase_flash_lookup_table(),
        [0x29, 0x01, 0x00, 0x02]
    );
    assert_eq!(
        message::write_erase_long_term_flash(),
        [0x29, 0x01, 0x00, 0x04]
    );
    assert_eq!(
        message::write_erase_short_term_flash_1(),
        [0x29, 0x01, 0x00, 0x05]
    );
    assert_eq!(
        message::write_erase_short_term_flash_2(),
        [0x29, 0x01, 0x00, 0x06]
    );
    assert_eq!(
        message::write_load_test_lookup_table(),
        [0x29, 0x01, 0x00, 0x0C]
    );
    assert_eq!(message::read_payload_crc_errors(), [0x29, 0x01, 0x00, 0x0F]);
    assert_eq!(
        message::write_test_data_transfer_loop(10_000),
        [0x29, 0x03, 0x00, 0x0B, 0x10, 0x27]
    );
    assert_eq!(
        DebugCommand::IcPowerConsumptionTest {
            loops: 3,
            stage_interval_ms: 250
        }
        .request(),
        message::write_ic_power_consumption_test(3, 250)
    );
    assert!(DebugCommand::CheckPayloadCrcErrors.is_answered());
    assert!(DebugCommand::LoadTestLookupTable.is_answered());
    assert!(!DebugCommand::SystemReset.is_answered());
}

/// Runs a debug command on a READY session to its result.
fn debug(s: &mut impl DebugLink, sensor: &mut Sensor, command: DebugCommand, t: u64) -> Run {
    let out = s.debug(command, t);
    run(s, sensor, out, t, has_result)
}

trait DebugLink: Link {
    fn debug(&mut self, command: DebugCommand, now: u64) -> Output;
}

impl DebugLink for VerisenseSession {
    fn debug(&mut self, command: DebugCommand, now: u64) -> Output {
        self.debug_command(command, now)
    }
}

impl DebugLink for TracedVerisenseSession {
    fn debug(&mut self, command: DebugCommand, now: u64) -> Output {
        self.debug_command(command, now)
    }
}

/// The commands the device ACKs: each complete on its ACK, saying what it did.
#[test]
fn the_acked_debug_commands_are_complete_on_their_ack() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, mut t) = ready(&mut sensor);
    for command in [
        DebugCommand::LedTest(0),
        DebugCommand::LedTest(0xFF),
        DebugCommand::PowerProfiler,
        DebugCommand::IcPowerConsumptionTest {
            loops: 2,
            stage_interval_ms: 1000,
        },
        DebugCommand::DeleteAllBonds,
        DebugCommand::SystemReset,
    ] {
        let r = debug(&mut s, &mut sensor, command, t + 10);
        assert_eq!(sensor.writes.last().unwrap().bytes, command.request());
        let (operation, complete, _) = result(&r.operations);
        assert_eq!(
            (operation, complete),
            (Operation::Debug(command), true),
            "{:?}",
            command
        );
        assert_eq!(s.state(), State::Ready);
        t = r.end;
    }
    assert!(sensor.reset_armed);
}

/// The system reset is complete on its ACK, the reset made when the link closes: the link lost
/// after it ends nothing.
#[test]
fn the_system_reset_ends_on_its_ack() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    let r = debug(&mut s, &mut sensor, DebugCommand::SystemReset, t + 10);
    assert_eq!(
        result(&r.operations).2,
        "the device resets when the link next closes"
    );
    let out = s.link_lost(r.end + 10);
    assert!(out.operations.is_empty());
    assert_eq!(out.events, [Event::State(State::Disconnected)]);
}

/// Refused: the LED test on a board without status LEDs, the bonds' deletion with a DFU request
/// pending, each flash erase the firmware does not run, and the test lookup table on firmware
/// without it; each saying why.
#[test]
fn a_refused_debug_command_says_why() {
    let mut sensor = Sensor::new(hw(61, 5));
    sensor.leds = false;
    sensor.dfu_pending = true;
    let (mut s, mut t) = ready(&mut sensor);
    let cases = [
        (DebugCommand::LedTest(0), "the board has no status LEDs"),
        (
            DebugCommand::DeleteAllBonds,
            "a DFU request is pending in this connection",
        ),
        (
            DebugCommand::EraseFlashLookupTable,
            "the firmware does not run it",
        ),
        (
            DebugCommand::EraseLongTermFlash,
            "the firmware does not run it",
        ),
        (
            DebugCommand::EraseShortTermFlash1,
            "the firmware does not run it",
        ),
        (
            DebugCommand::EraseShortTermFlash2,
            "the firmware does not run it",
        ),
        (
            DebugCommand::LoadTestLookupTable,
            "firmware built without the test lookup table",
        ),
    ];
    for (command, why) in cases {
        let r = debug(&mut s, &mut sensor, command, t + 10);
        let (_, complete, message) = result(&r.operations);
        assert!(!complete, "{:?}", command);
        assert_eq!(message, format!("the device refused it ({})", why));
        t = r.end;
    }
    assert!(!sensor.erased);
}

/// The payload CRC check: its reply's bank indexes, and none where every payload passes; a reply
/// that is not whole indexes not complete.
#[test]
fn the_payload_crc_check_gives_the_failing_banks() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.crc_failures = vec![3, 0x0102];
    let (mut s, t) = ready(&mut sensor);
    let r = debug(
        &mut s,
        &mut sensor,
        DebugCommand::CheckPayloadCrcErrors,
        t + 10,
    );
    assert_eq!(
        r.operations[1],
        OperationEvent::PayloadCrcErrors {
            bank_indexes: vec![3, 0x0102]
        }
    );
    assert_eq!(result(&r.operations).2, "2 payloads fail their CRC");

    // The firmware lists no more than PAYLOAD_CRC_CHECK_MOST: a full list says there may be more.
    sensor.crc_failures = vec![1, 2, 3, 4];
    let r = debug(
        &mut s,
        &mut sensor,
        DebugCommand::CheckPayloadCrcErrors,
        r.end + 10,
    );
    assert_eq!(
        result(&r.operations).2,
        "at least 4 payloads fail their CRC: the firmware lists no more than 4"
    );

    sensor.crc_failures.clear();
    let r = debug(
        &mut s,
        &mut sensor,
        DebugCommand::CheckPayloadCrcErrors,
        r.end + 10,
    );
    assert_eq!(
        r.operations[1],
        OperationEvent::PayloadCrcErrors {
            bank_indexes: vec![]
        }
    );

    s.debug_command(DebugCommand::CheckPayloadCrcErrors, r.end + 10);
    let odd = encode(header(Command::Response, Property::FwDebug), &[1, 2, 3]);
    let out = s.receive(&odd, r.end + 30);
    let (_, complete, why) = result(&out.operations);
    assert!(
        !complete && why.starts_with("the reply could not be read"),
        "{}",
        why
    );
}

/// The test lookup table loaded: the logged data erased, the table given as the device sent it.
#[test]
fn the_test_lookup_table_is_given_as_its_reply() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.test_table = true;
    let (mut s, t) = ready(&mut sensor);
    let r = debug(
        &mut s,
        &mut sensor,
        DebugCommand::LoadTestLookupTable,
        t + 10,
    );
    let OperationEvent::DebugReply { command, payload } = &r.operations[0] else {
        panic!("{:?}", r.operations)
    };
    assert_eq!(*command, DebugCommand::LoadTestLookupTable);
    let table = MemoryLookupTable::parse(payload).unwrap();
    assert_eq!(table.tail_and_head, Some((0, 2)));
    assert_eq!(table.banks.len(), 2);
    assert!(result(&r.operations).1);
    assert!(sensor.erased);
}

/// An ACK to an answered command is not its reply: the command waits on, and ends at its
/// deadline without one. An ACKed command unanswered ends at its deadline too; one cut by the
/// link ends not complete.
#[test]
fn a_debug_command_unanswered_or_cut_by_the_link_is_not_complete() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.debug_command(DebugCommand::CheckPayloadCrcErrors, t);
    let ack = encode(header(Command::Ack, Property::FwDebug), &[]);
    let out = s.receive(&ack, t + 10);
    assert!(out.operations.is_empty());
    let out = s.tick(t + REQUEST_TIMEOUT_MS);
    assert_eq!(result(&out.operations).2, "no reply within 3000 ms");

    s.debug_command(DebugCommand::PowerProfiler, t + 4000);
    let out = s.tick(t + 4000 + REQUEST_TIMEOUT_MS);
    assert_eq!(result(&out.operations).2, "no ACK within 3000 ms");

    s.debug_command(DebugCommand::DeleteAllBonds, t + 8000);
    let out = s.link_lost(t + 8010);
    assert_eq!(
        result(&out.operations),
        (
            Operation::Debug(DebugCommand::DeleteAllBonds),
            false,
            "the link was lost".into()
        )
    );
}

/// The debug commands: each ACKed one, the payload CRC check with two failing banks, the test
/// lookup table loaded, refusals (a flash erase, the LEDs on a board without them), one
/// unanswered, and the system reset with the link closed after it.
#[test]
fn the_debug_commands_are_traced() {
    let mut sensor = Sensor::new(hw(68, 9));
    sensor.crc_failures = vec![3, 0x0102];
    sensor.test_table = true;
    let (mut s, t) = traced_ready("verisense_session_debug_commands", &mut sensor);
    let mut t = t;
    for command in [
        DebugCommand::LedTest(1),
        DebugCommand::LedTest(0xFF),
        DebugCommand::PowerProfiler,
        DebugCommand::IcPowerConsumptionTest {
            loops: 2,
            stage_interval_ms: 1000,
        },
        DebugCommand::DeleteAllBonds,
        DebugCommand::CheckPayloadCrcErrors,
        DebugCommand::LoadTestLookupTable,
        DebugCommand::EraseLongTermFlash,
    ] {
        t = debug(&mut s, &mut sensor, command, t + 10).end;
    }
    sensor.leds = false;
    t = debug(&mut s, &mut sensor, DebugCommand::LedTest(0), t + 10).end;
    sensor.silent.insert(0x29);
    t = debug(&mut s, &mut sensor, DebugCommand::PowerProfiler, t + 10).end;
    sensor.silent.clear();
    let r = debug(&mut s, &mut sensor, DebugCommand::SystemReset, t + 10);
    assert!(result(&r.operations).1);
    s.link_lost(r.end + 10);
}

// A reply cut short is given up with its wait, or with the link: its bytes are not taken as the
// start of the next reply.

#[test]
fn a_read_cut_short_then_timed_out_does_not_spoil_the_next_read() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let reply = encode(header(Command::Response, Property::Calibration), &seeded());
    s.receive(&reply[..200], t + 20);
    let out = s.tick(t + CALIBRATION_READ_TIMEOUT_MS);
    assert!(!result(&out.operations).1);
    let at = t + CALIBRATION_READ_TIMEOUT_MS + 1000;
    let out = s.read_calibration(at);
    let r = run(&mut s, &mut sensor, out, at, has_result);
    let read = r.operations.iter().find_map(|e| match e {
        OperationEvent::Calibration { bytes, blob } => Some((bytes.clone(), blob.is_some())),
        _ => None,
    });
    assert_eq!(read, Some((seeded(), true)));
    assert!(result(&r.operations).1);
}

#[test]
fn a_read_cut_short_by_the_link_does_not_spoil_the_next_connection() {
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.read_calibration(t);
    let reply = encode(header(Command::Response, Property::Calibration), &seeded());
    s.receive(&reply[..200], t + 20);
    s.link_lost(t + 30);
    let out = s.connect(t + 1000);
    let r = run(&mut s, &mut sensor, out, t + 1000, is_ready);
    assert!(is_ready(&r));
    assert_eq!(s.state(), State::Ready);
}

#[test]
fn a_lookup_table_reply_of_its_header_alone_does_not_spoil_the_next_command() {
    // A test build answers with the header and its length, and no table: the command is not
    // complete, and what it left is not taken as the start of the next reply.
    let mut sensor = Sensor::new(hw(68, 9));
    let (mut s, t) = ready(&mut sensor);
    s.debug_command(DebugCommand::LoadTestLookupTable, t);
    s.receive(&[0x39, 0x0C, 0x00], t + 20);
    let out = s.tick(t + REQUEST_TIMEOUT_MS);
    assert!(!result(&out.operations).1);
    let at = t + REQUEST_TIMEOUT_MS + 1000;
    let out = s.max86xxx_led_test(true, at);
    let r = run(&mut s, &mut sensor, out, at, has_result);
    assert_eq!(led_failure(&r.operations), None);
    assert!(result(&r.operations).1);
}
