//! A Shimmer3R's configuration (InfoMem) and calibration dump, read in the handshake and written
//! with `write_configuration`, against a device scripted as LogAndStream_Shimmer3R v1.01.016
//! composes its replies. The Java driver is the reference. The handshake reads the 384
//! configuration bytes in three 128-byte pages from address 0 (ShimmerBluetooth.readConfigBytes),
//! then the calibration dump 128 bytes at a time, as long as its first two bytes say
//! (readCalibrationDump and its RSP_CALIB_DUMP_COMMAND handler); a configuration write sends the
//! 128-byte chunks that changed, each acknowledged before the next, then reads it all back.
//!
//! The device holds a configuration and a calibration RAM, the dump at its start, and answers
//! every read from them, with one checksum byte from the handshake's SET_CRC on. Its replies come
//! whole, as over BLE, or cut into reads of a few bytes, as over a serial link; a 0xFF inside a
//! reply is data, not an ACK, however it is cut.
//!
//! One case is ignored until the library does as the Java does: a dump whose length is beyond the
//! Java's 4096-byte ceiling is read no further than its first page
//! (`a_calibration_dump_longer_than_the_java_drivers_ceiling_is_read_no_further_than_its_first_page`).
//!
//! Covered elsewhere: writing the calibration dump and applying it again (SET_CALIB_DUMP,
//! UPD_CALIB_DUMP; `session_calibration_writes.rs`) and regenerating the SD configuration file
//! (UPD_SDLOG_CFG; `command_results.rs`), and reads and writes at an address the host chooses
//! (`memory_by_address.rs`).

use crate::common;

use std::collections::VecDeque;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::kinematic::RADIO_DUMP;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::model::{
    SENSOR_LIS2DW12_ACCEL_WR, SENSOR_LIS2MDL_MAG, SENSOR_LSM6DSV_ACCEL_LN, SENSOR_LSM6DSV_GYRO,
};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, SET_CRC_COMMAND, SET_INFOMEM_COMMAND, START_STREAMING_COMMAND,
    STOP_STREAMING_COMMAND,
};

const START_MS: u64 = 1790960000000;
const ACK: u8 = 0xFF;
const GET_INFOMEM: u8 = 0x8E;
const GET_CALIB_DUMP: u8 = 0x9A;
/// The firmware's calibration RAM, which holds the dump from its start.
const CALIBRATION_RAM: usize = 1024;
/// The channels it streams: low-noise accel, gyro and battery.
const CHANNELS: [u8; 7] = [0x00, 0x01, 0x02, 0x0A, 0x0B, 0x0C, 0x03];
/// The MAC address it writes into its configuration (bytes 224-229).
const MAC: [u8; 6] = [0x11, 0x12, 0x13, 0x14, 0x15, 0x16];

/// `msg`, then `crc_bytes` of its checksum, low byte first, as the firmware appends it.
fn with_crc(msg: &[u8], crc_bytes: usize) -> Vec<u8> {
    [msg, &crc(msg)[..crc_bytes]].concat()
}

/// `bytes` cut into reads of `size`; with 0, one read.
fn cut(bytes: &[u8], size: usize) -> Vec<Vec<u8>> {
    if size == 0 {
        return vec![bytes.to_vec()];
    }
    bytes.chunks(size).map(<[u8]>::to_vec).collect()
}

/// What the firmware makes of a configuration it has stored.
type Stores = fn(&mut [u8]);

/// Stores the configuration as written.
fn as_written(_: &mut [u8]) {}

/// Writes its own MAC address over bytes 224-229 and sets its configuration-file flag (byte 230,
/// bit 0), both of which the firmware owns.
fn with_its_mac_and_flag(config: &mut [u8]) {
    config[224..230].copy_from_slice(&MAC);
    config[230] |= 0x01;
}

/// Stores a byte the firmware owns no part of otherwise: the first sensors byte, cleared.
fn with_byte_3_cleared(config: &mut [u8]) {
    config[3] = 0;
}

/// A Shimmer3R GSR+ (SR48-8-1) on LogAndStream v1.01.016, as its firmware composes each reply:
/// whole, its ACK included, checksummed in the mode in force (SET_CRC's own ACK in the new one).
struct Shimmer3R {
    config: Vec<u8>,
    calibration: Vec<u8>,
    crc: usize,
    /// The size of each read the host gets; 0 for one read per reply.
    read: usize,
    stores: Stores,
    /// Everything written to it, in order.
    written: Vec<Vec<u8>>,
}

impl Shimmer3R {
    /// Holding `config`, and `dump` at the start of its calibration RAM.
    fn new(config: Vec<u8>, dump: &[u8]) -> Self {
        let mut calibration = vec![0u8; CALIBRATION_RAM];
        calibration[..dump.len()].copy_from_slice(dump);
        Shimmer3R {
            config,
            calibration,
            crc: 0,
            read: 0,
            stores: as_written,
            written: Vec::new(),
        }
    }

    fn compose(&self, msg: &[u8]) -> Vec<u8> {
        with_crc(msg, self.crc)
    }

    /// What it sends in answer to a write.
    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.written.push(w.to_vec());
        // Memory commands: [command, length, address LSB, address MSB].
        let length = w.get(1).copied().unwrap_or(0) as usize;
        let at = w.get(2).copied().unwrap_or(0) as usize
            | (w.get(3).copied().unwrap_or(0) as usize) << 8;
        let msg = match w[0] {
            0x3F => vec![ACK, 0x25, 10],
            0x2E => vec![ACK, 0x2F, 3, 0, 1, 0, 1, 16],
            0x66 => vec![ACK, 0x65, 3, 48, 8, 1],
            SET_CRC_COMMAND => {
                self.crc = w[1] as usize;
                vec![ACK]
            }
            // The handshake's log-start NACK opt-in: released firmware has SET_FEATURE but not feature 4.
            0xB7 => vec![0xFE],
            GET_INFOMEM => [
                &[ACK, 0x8D, length as u8][..],
                &self.config[at..at + length],
            ]
            .concat(),
            SET_INFOMEM_COMMAND => {
                self.config[at..at + length].copy_from_slice(&w[4..4 + length]);
                (self.stores)(&mut self.config);
                vec![ACK]
            }
            // A BMP390's coefficients; zeros, which the library leaves unapplied.
            0xA7 => [&[ACK, 0xA6, 22, 2][..], &[0u8; 21][..]].concat(),
            GET_CALIB_DUMP => {
                let mut bytes = self.calibration.get(at..).unwrap_or(&[]).to_vec();
                bytes.resize(length, 0);
                [&[ACK, 0x99, length as u8, w[2], w[3]][..], &bytes[..]].concat()
            }
            0x95 => vec![ACK, 0x8A, 0x94, 0x30, 0x0B, 0x40],
            0x72 => vec![ACK, 0x8A, 0x71, 0x24, 0x00],
            // INQUIRY: the rate divider, config bytes 6-9 and 130-132, then the channels.
            0x01 => {
                let c = &self.config;
                [
                    &[ACK, 0x02, c[0], c[1]][..],
                    &c[6..10],
                    &c[130..133],
                    &[CHANNELS.len() as u8, 1][..],
                    &CHANNELS[..],
                ]
                .concat()
            }
            0x8F => vec![ACK], // SET_RWC
            START_STREAMING_COMMAND | STOP_STREAMING_COMMAND => vec![ACK],
            _ => panic!("not scripted: {}", hex(w)),
        };
        self.compose(&msg)
    }

    /// The commands written to it with this opcode.
    fn sent(&self, opcode: u8) -> Vec<Vec<u8>> {
        self.written
            .iter()
            .filter(|w| w[0] == opcode)
            .cloned()
            .collect()
    }
}

/// Each read passed to the protocol in turn, at `t`: what they produced, together.
fn receive(p: &mut Traced, reads: Vec<Vec<u8>>, t: u64) -> Output {
    let mut out = Output::default();
    for r in reads {
        let o = p.receive(&r, t);
        out.writes.extend(o.writes);
        out.events.extend(o.events);
    }
    out
}

/// Runs the protocol against `device` from `out`: each write answered 10 ms after it, in the
/// device's reads, and each deadline ticked, until `done` holds with nothing left to answer.
/// Every event; none may be an error.
fn run(
    p: &mut Traced,
    device: &mut Shimmer3R,
    out: Output,
    t: &mut u64,
    done: impl Fn(&Traced) -> bool,
) -> Vec<Event> {
    let mut events = out.events;
    let mut pending: VecDeque<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (*t + 10, w)).collect();
    let give_up = *t + 30_000;
    while (!done(p) || !pending.is_empty()) && p.state() != State::Failed {
        assert!(*t < give_up, "stalled in {:?}", p.state());
        let deadline = p.next_deadline();
        let out = match pending.front() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.pop_front().unwrap();
                *t = (*t).max(when);
                let reply = device.answer(&w);
                receive(p, cut(&reply, device.read), *t)
            }
            _ => {
                *t = (*t).max(deadline.expect("a deadline"));
                p.tick(*t)
            }
        };
        pending.extend(out.writes.into_iter().map(|w| (*t + 10, w)));
        events.extend(out.events);
    }
    let errors: Vec<&Event> = events
        .iter()
        .filter(|e| matches!(e, Event::Error(_)))
        .collect();
    assert!(errors.is_empty(), "{:?}", errors);
    events
}

fn ready(p: &Traced) -> bool {
    p.state() == State::Ready
}

/// Connects to `device` and runs the handshake to READY: every event.
fn connect(p: &mut Traced, device: &mut Shimmer3R, t: &mut u64) -> Vec<Event> {
    let out = p.connect(*t);
    run(p, device, out, t, ready)
}

/// The one configuration result among `events`: complete, and its message.
fn result(events: &[Event]) -> (bool, String) {
    let results: Vec<(bool, String)> = events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete, message, ..
            } => Some((*complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

/// A configuration at 51.2 Hz (rate divider 640) with every other byte 0: no calibration in it,
/// no derived sensors, every range 0.
fn plain_config() -> Vec<u8> {
    let mut c = vec![0u8; 384];
    c[..2].copy_from_slice(&640u16.to_le_bytes());
    c
}

/// Every byte its own offset, mod 256: no two pages alike, and 0xFF at 255.
fn pattern_config() -> Vec<u8> {
    (0..384).map(|i| i as u8).collect()
}

/// `image` as the library sends it: each ExG chip's CONFIG2 (bytes 11 and 21) with VREF_4V, bit
/// 4, clear, the 2.42 V reference (DEV-1692). The pattern's byte 21, 0x15, has it set.
fn sent_as(image: &[u8]) -> Vec<u8> {
    let mut written = image.to_vec();
    written[11] &= !0x10;
    written[21] &= !0x10;
    written
}

/// A calibration record's bytes (CalibDetailsKinematic): offsets and sensitivities as big-endian
/// i16, then the alignment matrix, each entry in hundredths, as an i8.
fn kinematic(offset: [i16; 3], sensitivity: [i16; 3]) -> Vec<u8> {
    let alignment: [i8; 9] = [-100, 0, 0, 0, 100, 0, 0, 0, -100];
    offset
        .iter()
        .chain(&sensitivity)
        .flat_map(|v| v.to_be_bytes())
        .chain(alignment.iter().map(|&a| a as u8))
        .collect()
}

/// A calibration dump as the firmware holds it (ShimmerDevice.calibByteDumpParse): its length,
/// not counting those two bytes; the device's version (hardware, firmware ID and major version,
/// each two bytes, LSB first, then minor and internal); then each record: the sensor ID (two
/// bytes, LSB first), the range, the length, when it was calibrated (8 bytes), the calibration.
fn dump(records: &[(u16, u8, Vec<u8>)]) -> Vec<u8> {
    let mut d = vec![0, 0, 10, 0, 3, 0, 1, 0, 1, 16];
    for (sensor, range, calibration) in records {
        d.extend(sensor.to_le_bytes());
        d.extend([*range, calibration.len() as u8]);
        d.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        d.extend_from_slice(calibration);
    }
    let length = (d.len() - 2) as u16;
    d[..2].copy_from_slice(&length.to_le_bytes());
    d
}

/// Eight records for sensors a Shimmer3R has, each with its own offsets: 274 bytes.
fn eight_records() -> Vec<(u16, u8, Vec<u8>)> {
    [
        (SENSOR_LSM6DSV_ACCEL_LN, 0),
        (SENSOR_LSM6DSV_ACCEL_LN, 1),
        (SENSOR_LSM6DSV_ACCEL_LN, 2),
        (SENSOR_LSM6DSV_ACCEL_LN, 3),
        (SENSOR_LSM6DSV_GYRO, 0),
        (SENSOR_LSM6DSV_GYRO, 1),
        (SENSOR_LIS2MDL_MAG, 0),
        (SENSOR_LIS2DW12_ACCEL_WR, 0),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(sensor, range))| {
        let n = 10 * (i as i16 + 1);
        (
            sensor,
            range,
            kinematic([n + 1, -(n + 2), n + 3], [1600; 3]),
        )
    })
    .collect()
}

/// The offsets each record gave, now the device's.
fn assert_applied(p: &Traced, records: &[(u16, u8, Vec<u8>)], case: &str) {
    for (sensor, range, calibration) in records {
        let c = p.model().calibration(*sensor, *range).unwrap();
        let offset: Vec<f64> = calibration[..6]
            .chunks(2)
            .map(|b| f64::from(i16::from_be_bytes([b[0], b[1]])))
            .collect();
        assert_eq!(
            c.source, RADIO_DUMP,
            "{}: sensor {} range {}",
            case, sensor, range
        );
        assert_eq!(
            c.current_offset.map(Vec::from),
            Some(offset),
            "{}: sensor {} range {}",
            case,
            sensor,
            range
        );
    }
}

/// GET_CALIB_DUMP for `length` bytes at `address`.
fn dump_read(length: u8, address: u16) -> Vec<u8> {
    [&[GET_CALIB_DUMP, length][..], &address.to_le_bytes()[..]].concat()
}

/// Read sizes: whole replies, BLE notifications of 20 bytes, and 3 bytes at a time.
const READS: [usize; 3] = [0, 20, 3];

// --- The configuration, read ---------------------------------------------------------------

#[test]
fn the_handshake_reads_the_whole_configuration_in_three_pages_however_the_reads_cut_it() {
    for read in [0, 20, 3, 1] {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(pattern_config(), &dump(&[]));
        device.read = read;
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);

        assert_eq!(
            device.sent(GET_INFOMEM),
            [
                [GET_INFOMEM, 0x80, 0x00, 0x00],
                [GET_INFOMEM, 0x80, 0x80, 0x00],
                [GET_INFOMEM, 0x80, 0x00, 0x01],
            ],
            "reads of {}",
            read
        );
        assert_eq!(p.model().config, pattern_config(), "reads of {}", read);
    }
}

#[test]
fn derived_sensor_bit_29_turns_the_gyro_on_the_fly_calibration_on_and_a_write_turns_it_off() {
    // Bit 29 of the derived sensors is bit 5 of byte 118.
    let mut on = plain_config();
    on[118] = 0x20;
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(on.clone(), &dump(&[]));
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);
    assert!(p.model().gyro_on_the_fly_enabled());

    // Written without it, the device runs without it.
    let out = p.write_configuration(&plain_config(), t + 10);
    let events = run(&mut p, &mut device, out, &mut t, ready);
    assert!(result(&events).0);
    assert!(!p.model().gyro_on_the_fly_enabled());

    // And written with it again, with it.
    let out = p.write_configuration(&on, t + 10);
    let events = run(&mut p, &mut device, out, &mut t, ready);
    assert!(result(&events).0);
    assert!(p.model().gyro_on_the_fly_enabled());
}

// --- The calibration dump --------------------------------------------------------------------

#[test]
fn the_calibration_dump_is_read_in_128_byte_pages_as_long_as_its_first_two_bytes_say() {
    let records = eight_records();
    let d = dump(&records);
    assert_eq!(d.len(), 274);
    for read in READS {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(plain_config(), &d);
        device.read = read;
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);

        // 128 bytes from 0 first, which carry the length; then the rest, 128 bytes at a time.
        assert_eq!(
            device.sent(GET_CALIB_DUMP),
            [dump_read(128, 0), dump_read(128, 128), dump_read(18, 256)],
            "reads of {}",
            read
        );
        assert_applied(&p, &records, &format!("reads of {}", read));
    }
}

#[test]
fn a_calibration_dump_that_fits_in_its_first_page_is_read_once() {
    let records = &eight_records()[..2];
    let d = dump(records);
    assert_eq!(d.len(), 76);
    for read in READS {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(plain_config(), &d);
        device.read = read;
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);

        assert_eq!(device.sent(GET_CALIB_DUMP), [dump_read(128, 0)]);
        assert_applied(&p, records, &format!("reads of {}", read));
        // A record not in the dump keeps its default.
        let accel_16g = p.model().calibration(SENSOR_LSM6DSV_ACCEL_LN, 3).unwrap();
        assert_eq!(accel_16g.current_offset, None);
    }
}

#[test]
fn a_page_whose_first_byte_equals_its_length_is_read_whole() {
    // Four records, 142 bytes: the second page is 14 bytes from 128, and its first byte, the low
    // byte of the fourth record's X sensitivity, is 14 as well. The reply's own length byte, not
    // its first data byte, says how long it is.
    let mut records = eight_records()[..3].to_vec();
    records.push((
        SENSOR_LIS2MDL_MAG,
        0,
        kinematic([-120, 300, 5], [0x060E, 667, 667]),
    ));
    let d = dump(&records);
    assert_eq!((d.len(), d[128]), (142, 14));
    for read in [0, 20] {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(plain_config(), &d);
        device.read = read;
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);

        assert_eq!(
            device.sent(GET_CALIB_DUMP),
            [dump_read(128, 0), dump_read(14, 128)]
        );
        assert_applied(&p, &records, &format!("reads of {}", read));
        let mag = p.model().calibration(SENSOR_LIS2MDL_MAG, 0).unwrap();
        assert_eq!(mag.current_sensitivity.unwrap()[0][0], 1550.0);
    }
}

#[test]
fn a_calibration_dump_giving_its_length_as_zero_is_read_once_and_nothing_applied() {
    // A calibration RAM never written reads as zeros: a dump of no length, which the Java driver
    // reads once (its length, plus the two length bytes, is within the first page) and leaves
    // unapplied (calibByteDumpParse ignores all zeros). The handshake carries on.
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(plain_config(), &[]);
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);

    assert_eq!(device.sent(GET_CALIB_DUMP), [dump_read(128, 0)]);
    let accel = p.model().calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(accel.current_offset, None, "the defaults");
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_calibration_dump_longer_than_the_java_drivers_ceiling_is_read_no_further_than_its_first_page()
{
    // A dump whose length reads 0xFFFF, as an erased calibration RAM's would. The Java driver
    // asks for the rest with readMem(GET_CALIB_DUMP_COMMAND, 128, 65409, MAX_CALIB_DUMP_MAX),
    // which reads nothing when the size is beyond the 4096-byte ceiling
    // (ShimmerBluetooth.readMem: size > maxMemAddress - address + 1; ShimmerDevice
    // MAX_CALIB_DUMP_MAX = 4096). The first page's read never reaches the dump's end, so nothing
    // is applied, and the handshake carries on.
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(plain_config(), &[0xFF, 0xFF]);
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);

    let reads = device.sent(GET_CALIB_DUMP);
    assert_eq!(reads.len(), 1, "GET_CALIB_DUMP sent {} times", reads.len());
    assert_eq!(reads[0], dump_read(128, 0));
    let accel = p.model().calibration(SENSOR_LSM6DSV_ACCEL_LN, 0).unwrap();
    assert_eq!(accel.current_offset, None, "the defaults");
    assert_eq!(p.state(), State::Ready);
}

// --- The configuration, written ------------------------------------------------------------

#[test]
fn a_whole_configuration_goes_in_three_chunks_each_acknowledged_then_is_read_back() {
    for read in READS {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(plain_config(), &dump(&[]));
        device.read = read;
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);
        device.written.clear();
        let image = pattern_config();

        let out = p.write_configuration(&image, t + 10);
        let events = run(&mut p, &mut device, out, &mut t, ready);

        // [0x8C][length][address LSB][address MSB][bytes], from address 0; each chunk only once
        // the one before is acknowledged, and the read-back after the last. The ExG reference
        // goes as 2.42 V, whatever the image holds.
        assert_eq!(image[21] & 0x10, 0x10, "the image holds 4.033 V on chip 2");
        let image = sent_as(&image);
        let chunk = |at: usize| {
            [
                &[SET_INFOMEM_COMMAND, 0x80, at as u8, (at >> 8) as u8][..],
                &image[at..at + 128],
            ]
            .concat()
        };
        assert_eq!(
            device.sent(SET_INFOMEM_COMMAND),
            [chunk(0), chunk(128), chunk(256)],
            "reads of {}",
            read
        );
        let order: Vec<u8> = device.written.iter().map(|w| w[0]).collect();
        assert_eq!(
            order[..6],
            [0x8C, 0x8C, 0x8C, GET_INFOMEM, GET_INFOMEM, GET_INFOMEM]
        );
        assert_eq!(
            result(&events),
            (
                true,
                "configuration: 3 configuration chunk(s) written and read back".to_string()
            )
        );
        assert_eq!(device.config, image);
        assert_eq!(p.model().config, image, "read back");
    }
}

#[test]
fn the_mac_address_and_configuration_file_flag_the_firmware_owns_are_not_reported_as_changes() {
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(plain_config(), &dump(&[]));
    device.stores = with_its_mac_and_flag;
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);
    let image = pattern_config();

    let out = p.write_configuration(&image, t + 10);
    let events = run(&mut p, &mut device, out, &mut t, ready);

    let (complete, message) = result(&events);
    assert!(complete);
    assert_eq!(
        message,
        "configuration: 3 configuration chunk(s) written and read back"
    );
    assert_eq!(p.model().config[224..230], MAC, "what the device holds");
    assert_ne!(p.model().config, image);
}

#[test]
fn a_byte_the_device_stored_other_than_written_is_reported() {
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(plain_config(), &dump(&[]));
    device.stores = with_byte_3_cleared;
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);

    let out = p.write_configuration(&pattern_config(), t + 10);
    let events = run(&mut p, &mut device, out, &mut t, ready);

    let (complete, message) = result(&events);
    assert!(complete, "written, and read back");
    assert!(
        message.ends_with("; the device stored 1 byte(s) other than written"),
        "{}",
        message
    );
    assert_eq!(p.model().config[3], 0, "written 3");
}

#[test]
fn a_configuration_write_while_streaming_puts_nothing_on_the_wire() {
    // A write is taken only from READY. While streaming, the call is refused, as any call made in
    // the wrong state is, and nothing is sent: the firmware refuses a configuration while it is
    // sensing. The stream goes on (DEV-1694).
    for set_the_rate in [false, true] {
        let mut p = Traced::untraced();
        let mut device = Shimmer3R::new(plain_config(), &dump(&[]));
        let mut t = START_MS;
        connect(&mut p, &mut device, &mut t);
        let out = p.start_streaming(t + 10);
        run(&mut p, &mut device, out, &mut t, |p| {
            p.state() == State::Streaming
        });
        device.written.clear();

        let out = if set_the_rate {
            p.set_sampling_rate(256.0, t + 10)
        } else {
            p.write_configuration(&pattern_config(), t + 10)
        };

        let call = if set_the_rate { "set_sampling_rate" } else { "write_configuration" };
        assert_refused_in_state(&out, call, State::Streaming);
        assert_eq!(p.state(), State::Streaming);
        assert_eq!(device.config, plain_config());
    }
}

#[test]
fn a_configuration_write_once_streaming_has_stopped_goes_ahead() {
    let mut p = Traced::untraced();
    let mut device = Shimmer3R::new(plain_config(), &dump(&[]));
    let mut t = START_MS;
    connect(&mut p, &mut device, &mut t);
    let out = p.start_streaming(t + 10);
    run(&mut p, &mut device, out, &mut t, |p| {
        p.state() == State::Streaming
    });
    let out = p.stop_streaming(t + 10);
    run(&mut p, &mut device, out, &mut t, ready);

    let out = p.write_configuration(&pattern_config(), t + 10);
    let events = run(&mut p, &mut device, out, &mut t, ready);

    assert!(result(&events).0);
    assert_eq!(p.model().config, sent_as(&pattern_config()));
}
