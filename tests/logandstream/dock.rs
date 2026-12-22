//! The dock protocol (`dock`): a Shimmer3R over its USB-C port, or a Shimmer3 in its dock, through
//! the frames, requests and errors of the Java driver's `com.shimmerresearch.comms.wiredProtocol`.
//! Every frame the library writes is the one the driver writes for the same call, and every reply
//! is read as the driver reads it (`CommsProtocolWiredShimmerViaDock`); each frame's bytes below
//! are the driver's own, CRC included. Where the driver is silent or wrong, the reference is the
//! firmware (log-and-stream-common `Comms/shimmer_dock_usart.c`, `docs/SHIMMER3_DOCK_PROTOCOL.md`),
//! and each test says so.
//!
//! The device is scripted after the firmware's handlers (ShimDock_rxCallback, ShimDock_processCmd,
//! ShimDock_sendRsp): it checks each request's length and CRC, answers a READ with a
//! DATA_RESPONSE, a WRITE with an ACK, and either with BAD_CMD, BAD_ARG or BAD_CRC as the firmware
//! does, holding the recorded units' identity and configuration.

use crate::common;

use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::factory_test::{FactoryTestOutcome, FactoryTestVerdict};
use shimmer_host_core::common::frame::{
    request_frame, DockOutcome, ACK_RESPONSE, BAD_ARG_RESPONSE, BAD_CMD_RESPONSE, BAD_CRC_RESPONSE,
    COMPONENT_BAT, COMPONENT_DAUGHTER_CARD, COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE,
    PROPERTY_BAT_VALUE, PROPERTY_CALIB_DUMP, PROPERTY_CARD_ID, PROPERTY_CURR_LOCAL_TIME,
    PROPERTY_ENTER_BOOTLOADER, PROPERTY_INFOMEM, PROPERTY_MAC, PROPERTY_RTC_CFG_TIME, PROPERTY_VER,
    READ, REPLY_TIMEOUT_MS, WRITE,
};
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::dock::{
    DockEvent, DockOutput, DockProtocol, DockRequest, CALIBRATION_DUMP_READS,
    CALIBRATION_RAM_NEWER, CALIBRATION_RAM_SIZE, COMPONENT_RADIO_BLUETOOTH, COMPONENT_TEST,
    EXPANSION_BOARD_MEMORY_SIZE, PROPERTY_BT_FW_VER, PROPERTY_CARD_MEM,
};
use shimmer_host_core::logandstream::factory_test::{FactoryTestReport, FACTORY_TEST_LIMIT_MS};
use shimmer_host_core::logandstream::model::{SHIMMER_3, SHIMMER_3R};
use shimmer_host_core::logandstream::names::{self, NameField, Names};

const START_MS: u64 = 1790960000000;

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

/// A frame as the firmware sends one (ShimDock_sendRsp): a DATA_RESPONSE with its payload.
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

/// An ACK or an error: `$`, the code, and the CRC over those two.
fn short_reply(code: u8) -> Vec<u8> {
    let mut frame = vec![b'$', code];
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

/// A recorded unit's identity, configuration and calibration dump, as its Bluetooth handshake read
/// them.
struct Unit {
    hardware: u8,
    firmware: (u16, u8, u8),
    board: [u8; 3],
    config: Vec<u8>,
    calibration_dump: Vec<u8>,
}

fn recorded(session: &str) -> Unit {
    let mut p = Traced::untraced();
    handshake(&mut p, session, START_MS);
    let m = p.model();
    Unit {
        hardware: m.hardware_version,
        firmware: m.firmware_version,
        board: m.expansion_board,
        config: m.config.clone(),
        calibration_dump: p
            .calibration_dump()
            .expect("the handshake read it")
            .to_vec(),
    }
}

/// The calibration image in RAM as the firmware's CALIB_DUMP gives it (log-and-stream-common
/// DEV-1826, `docs/SHIMMER3_DOCK_PROTOCOL.md` §4.5): SHIMMER_CALIB_RAM_MAX bytes, the flag that
/// says undocking writes them over the card's file, and the count of changes since boot.
struct CalibrationRam {
    image: Vec<u8>,
    flags: u8,
    count: u8,
    /// The offsets of page reads before which a calibration written over Bluetooth lands, each
    /// once: the image changes, the count moves and the flag is set (ShimBt_updateCalibDumpFile
    /// while docked).
    written_before: Vec<usize>,
    /// On a USB-C cable, in no dock or base: a Bluetooth write goes to the card's file at once and
    /// leaves the flag clear (§4.5, "Only in a dock or a Base").
    on_usb_c: bool,
}

impl CalibrationRam {
    fn of(dump: &[u8]) -> Self {
        let mut image = dump.to_vec();
        image.resize(CALIBRATION_RAM_SIZE, 0);
        CalibrationRam {
            image,
            flags: 0,
            count: 7,
            written_before: Vec::new(),
            on_usb_c: false,
        }
    }

    /// A calibration written over Bluetooth: the first record's first byte of payload changes, as
    /// a sensor's offset would. The flag is set while docked, and not on USB-C.
    fn written_over_bluetooth(&mut self) {
        self.image[22] = self.image[22].wrapping_add(1);
        self.count = self.count.wrapping_add(1);
        if !self.on_usb_c {
            self.flags |= CALIBRATION_RAM_NEWER;
        }
    }
}

/// The device on the other end of the cable, as the firmware's handlers answer each request.
struct Device {
    mac: Vec<u8>,
    /// READ VER's payload: `[hardware][identifier LSB][MSB][major LSB][MSB][minor][internal]`.
    version: Vec<u8>,
    config: Vec<u8>,
    card_id: Vec<u8>,
    /// The EEPROM past the identity page, by host offset.
    eeprom: Vec<u8>,
    battery: Vec<u8>,
    clock: [u8; 8],
    clock_set: Option<Vec<u8>>,
    /// The ticks the clock was last set to, as READ RTC_CFG_TIME answers (ShimRtc_getRwcConfigTime).
    clock_set_time: [u8; 8],
    /// The seconds of the last bootloader entry acknowledged.
    bootloader: Option<u8>,
    bt_version: Vec<u8>,
    /// The factory test's report, printed after its ACK.
    report: Vec<u8>,
    /// Requests that start so get no reply, an error code, or a reply whose last byte is flipped.
    silent: Vec<Vec<u8>>,
    errors: Vec<(Vec<u8>, u8)>,
    damaged: Vec<Vec<u8>>,
    /// Bytes the firmware changes after a configuration write (ShimConfig_checkAndCorrectConfig).
    corrects: Vec<(usize, u8)>,
    /// Where the replies are cut (each piece's size, repeated); whole if 0.
    cut: usize,
    /// Identity page writes acknowledged but not made, as when the EEPROM write fails.
    card_id_kept: bool,
    /// The calibration image in RAM; None for firmware before DEV-1826, which answers CALIB_DUMP
    /// with BAD_CMD as it does any property it lacks.
    calibration: Option<CalibrationRam>,
    /// Every frame received.
    requests: Vec<Vec<u8>>,
}

impl Device {
    fn of(unit: &Unit) -> Self {
        let (major, minor, internal) = unit.firmware;
        let mut card_id = vec![0xFF; 16];
        card_id[..3].copy_from_slice(&unit.board);
        Device {
            mac: unhex("E7 47 AA 7D 2F 31"),
            version: vec![
                unit.hardware,
                0x03,
                0x00,
                (major & 0xFF) as u8,
                (major >> 8) as u8,
                minor,
                internal,
            ],
            config: unit.config.clone(),
            card_id,
            eeprom: (0..EXPANSION_BOARD_MEMORY_SIZE)
                .map(|i| (i * 7) as u8)
                .collect(),
            battery: vec![0x00, 0x0A, 0x40],
            clock: (1790960000000_i64 * 32768 / 1000).to_le_bytes(),
            clock_set: None,
            clock_set_time: (1790950000000_i64 * 32768 / 1000).to_le_bytes(),
            bootloader: None,
            bt_version:
                b"CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50"
                    .to_vec(),
            report: Vec::new(),
            silent: Vec::new(),
            errors: Vec::new(),
            damaged: Vec::new(),
            corrects: Vec::new(),
            cut: 0,
            card_id_kept: false,
            calibration: Some(CalibrationRam::of(&unit.calibration_dump)),
            requests: Vec::new(),
        }
    }

    fn shimmer3r() -> Self {
        Device::of(&recorded(SHIMMER3R_SESSION))
    }

    fn shimmer3() -> Self {
        Device::of(&recorded(SHIMMER3_SESSION))
    }

    fn matching(list: &[Vec<u8>], frame: &[u8]) -> bool {
        list.iter().any(|prefix| frame.starts_with(prefix))
    }

    /// The reply to one request frame, as the firmware gives it.
    fn answer(&mut self, frame: &[u8]) -> Vec<u8> {
        self.requests.push(frame.to_vec());
        if Self::matching(&self.silent, frame) {
            return Vec::new();
        }
        if let Some((_, code)) = self.errors.iter().find(|(p, _)| frame.starts_with(p)) {
            return short_reply(*code);
        }
        let mut reply = self.handle(frame);
        if Self::matching(&self.damaged, frame) {
            let last = reply.len() - 1;
            reply[last] ^= 0xFF;
        }
        reply
    }

    fn handle(&mut self, frame: &[u8]) -> Vec<u8> {
        assert_eq!(frame[0], b'$');
        let command = frame[1];
        if command != WRITE && command != READ {
            return short_reply(BAD_CMD_RESPONSE);
        }
        let length = frame[2] as usize;
        if length == 0 || length > 133 {
            return short_reply(BAD_ARG_RESPONSE);
        }
        assert_eq!(frame.len(), length + 5, "one frame per write");
        if crc(&frame[..length + 3])[..] != frame[length + 3..] {
            return short_reply(BAD_CRC_RESPONSE);
        }
        let (component, property, data) = (frame[3], frame[4], &frame[5..length + 3]);
        let offset16 = |d: &[u8]| u16::from_le_bytes([d[1], d[2]]) as usize;
        let reply = |payload: &[u8]| data_response(component, property, payload);
        let fixed = |payload: &[u8]| {
            if length == 2 {
                data_response(component, property, payload)
            } else {
                short_reply(BAD_ARG_RESPONSE)
            }
        };
        match (command, component, property) {
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => fixed(&self.mac),
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => fixed(&self.version),
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_CURR_LOCAL_TIME) => fixed(&self.clock),
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => fixed(&self.clock_set_time),
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                let (n, at) = (data[0] as usize, offset16(data));
                if n > 128 || at > 0x1FF || n + at > 0x200 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                let mut infomem = self.config.clone();
                infomem.resize(0x200, 0xFF);
                reply(&infomem[at..at + n])
            }
            (READ, COMPONENT_BAT, PROPERTY_BAT_VALUE) => fixed(&self.battery),
            (READ, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                let (n, at) = (data[0] as usize, data[1] as usize);
                if n > 16 || at > 15 || n + at > 16 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                reply(&self.card_id[at..at + n])
            }
            (READ, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM) => {
                let (n, at) = (data[0] as usize, offset16(data));
                if n > 128 || at > 2031 || n + at > 2032 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                reply(&self.eeprom[at..at + n])
            }
            (READ, COMPONENT_RADIO_BLUETOOTH, PROPERTY_BT_FW_VER) => {
                let version = self.bt_version.clone();
                fixed(&version)
            }
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) if length == 10 => {
                self.clock_set = Some(data.to_vec());
                short_reply(ACK_RESPONSE)
            }
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                let (n, at) = (data[0] as usize, offset16(data));
                if n > 128 || at > 383 || n + at > 384 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                self.config[at..at + n].copy_from_slice(&data[3..3 + n]);
                for &(i, b) in &self.corrects {
                    self.config[i] = b;
                }
                short_reply(ACK_RESPONSE)
            }
            (WRITE, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM) => {
                let (n, at) = (data[0] as usize, offset16(data));
                if n == 0 || n > 128 || at + n > 2032 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                self.eeprom[at..at + n].copy_from_slice(&data[3..3 + n]);
                short_reply(ACK_RESPONSE)
            }
            (WRITE, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                // Up to 16 bytes at an offset below 16; the firmware does not check the sum.
                let (n, at) = (data[0] as usize, data[1] as usize);
                if n > 16 || at >= 16 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                if !self.card_id_kept {
                    self.card_id[at..at + n].copy_from_slice(&data[2..2 + n]);
                }
                short_reply(ACK_RESPONSE)
            }
            // A Shimmer3R's only (#if defined(SHIMMER3R)); the length is not checked.
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER)
                if self.version[0] == SHIMMER_3R =>
            {
                self.bootloader = Some(data[0]);
                short_reply(ACK_RESPONSE)
            }
            // DEV-1826: LEN 5, the bounds of ShimCalib_ramRead; the flags and the count lead.
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP) if self.calibration.is_some() => {
                if length != 5 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                let (n, at) = (data[0] as usize, offset16(data));
                if n > 128 || at > CALIBRATION_RAM_SIZE - 1 || n + at > CALIBRATION_RAM_SIZE {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                let ram = self.calibration.as_mut().unwrap();
                if n > 0 {
                    if let Some(i) = ram.written_before.iter().position(|&o| o == at) {
                        ram.written_before.remove(i);
                        ram.written_over_bluetooth();
                    }
                }
                let mut payload = vec![ram.flags, ram.count];
                payload.extend_from_slice(&ram.image[at..at + n]);
                reply(&payload)
            }
            // DEV-1826: LEN 3, and only 0, which clears the flag.
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP)
                if self.calibration.is_some() =>
            {
                if length != 3 || data[0] != 0 {
                    return short_reply(BAD_ARG_RESPONSE);
                }
                self.calibration.as_mut().unwrap().flags = 0;
                short_reply(ACK_RESPONSE)
            }
            (WRITE, COMPONENT_TEST, suite) if suite < 4 => {
                let mut out = short_reply(ACK_RESPONSE);
                out.extend_from_slice(&self.report);
                out
            }
            (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                short_reply(BAD_ARG_RESPONSE)
            }
            _ => short_reply(BAD_CMD_RESPONSE),
        }
    }
}

/// What `run` drives: the protocol, or the protocol recording a trace.
trait Driven {
    fn take(&mut self, data: &[u8], now: u64) -> DockOutput;
    fn tick_at(&mut self, now: u64) -> DockOutput;
    fn due(&self) -> Option<u64>;
}

impl Driven for DockProtocol {
    fn take(&mut self, data: &[u8], now: u64) -> DockOutput {
        self.receive(data, time(now))
    }
    fn tick_at(&mut self, now: u64) -> DockOutput {
        self.tick(time(now))
    }
    fn due(&self) -> Option<u64> {
        self.next_deadline()
    }
}

impl Driven for TracedDock {
    fn take(&mut self, data: &[u8], now: u64) -> DockOutput {
        self.receive(data, now)
    }
    fn tick_at(&mut self, now: u64) -> DockOutput {
        self.tick(now)
    }
    fn due(&self) -> Option<u64> {
        self.next_deadline()
    }
}

/// Runs the protocol against the device from `out` on: each write answered at once, cut as the
/// device cuts its replies, and each deadline ticked, until nothing is pending. Every event, in
/// order; `now` ends at the last call's time.
fn run(p: &mut impl Driven, dev: &mut Device, out: DockOutput, now: &mut u64) -> Vec<DockEvent> {
    let mut events = out.events;
    let mut writes: Vec<Vec<u8>> = out.writes;
    loop {
        if let Some(w) = (!writes.is_empty()).then(|| writes.remove(0)) {
            let reply = dev.answer(&w);
            let size = if dev.cut == 0 {
                reply.len().max(1)
            } else {
                dev.cut
            };
            for piece in reply.chunks(size) {
                let out = p.take(piece, *now);
                events.extend(out.events);
                writes.extend(out.writes);
            }
            continue;
        }
        let Some(deadline) = p.due() else {
            return events;
        };
        *now = (*now).max(deadline + WALL_MINUS_MONOTONIC);
        let out = p.tick_at(*now);
        events.extend(out.events);
        writes.extend(out.writes);
    }
}

/// Connected to the device, READY.
fn connected(dev: &mut Device) -> (DockProtocol, u64, Vec<DockEvent>) {
    let mut p = DockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, dev, out, &mut now);
    assert_eq!(p.state(), State::Ready, "{:?}", events);
    dev.requests.clear();
    (p, now, events)
}

fn results(events: &[DockEvent]) -> Vec<(DockRequest, DockOutcome, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::RequestResult {
                request,
                outcome,
                text,
            } => Some((*request, *outcome, text.clone())),
            _ => None,
        })
        .collect()
}

fn one_result(events: &[DockEvent]) -> (DockRequest, DockOutcome, String) {
    let all = results(events);
    assert_eq!(all.len(), 1, "{:?}", events);
    all[0].clone()
}

fn errors(events: &[DockEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::Error(why) => Some(why.clone()),
            _ => None,
        })
        .collect()
}

// --- Frames ----------------------------------------------------------------------------------

/// A Java driver call, the command, component, property and payload it sends, and its frame.
type FrameCase<'a> = (&'a str, u8, u8, u8, &'a [u8], &'a str);

#[test]
fn every_request_is_framed_as_the_java_driver_frames_it() {
    // `$`, READ or WRITE, the length of the component, property and payload, the component, the
    // property, the payload, the CRC LSB first: each as AbstractCommsProtocolWired.assembleTxPacket
    // writes it for these CommsProtocolWiredShimmerViaDock calls.
    let cases: &[FrameCase] = &[
        ("readMacId", READ, 0x01, 0x02, &[], "24 03 02 01 02 FB EF"),
        (
            "readHwFwVersion",
            READ,
            0x01,
            0x03,
            &[],
            "24 03 02 01 03 CA DC",
        ),
        (
            "readBattStatus",
            READ,
            0x02,
            0x02,
            &[],
            "24 03 02 02 02 AB B6",
        ),
        (
            "readCurrentTime",
            READ,
            0x01,
            0x05,
            &[],
            "24 03 02 01 05 6C 76",
        ),
        (
            "readRealWorldClockConfigTime",
            READ,
            0x01,
            0x04,
            &[],
            "24 03 02 01 04 5D 45",
        ),
        (
            "readInfoMem(0x0102, 0x80)",
            READ,
            0x01,
            0x06,
            &[0x80, 0x02, 0x01],
            "24 03 05 01 06 80 02 01 51 11",
        ),
        (
            "readDaughterCardID",
            READ,
            0x03,
            0x02,
            &[0x10, 0x00],
            "24 03 04 03 02 10 00 F9 D4",
        ),
        (
            "readDaughterCardMemory(1936, 80)",
            READ,
            0x03,
            0x03,
            &[0x50, 0x90, 0x07],
            "24 03 05 03 03 50 90 07 4C 92",
        ),
        (
            "readBtFwVersion",
            READ,
            0x0A,
            0x03,
            &[],
            "24 03 02 0A 03 3B 2C",
        ),
        (
            "writeInfoMem(0x10, AA BB)",
            WRITE,
            0x01,
            0x06,
            &[0x02, 0x10, 0x00, 0xAA, 0xBB],
            "24 01 07 01 06 02 10 00 AA BB FE 70",
        ),
        (
            "writeDaughterCardMemory(1936, DE AD BE EF)",
            WRITE,
            0x03,
            0x03,
            &[0x04, 0x90, 0x07, 0xDE, 0xAD, 0xBE, 0xEF],
            "24 01 09 03 03 04 90 07 DE AD BE EF F0 EB",
        ),
        (
            "writeRealWorldClock(1000000)",
            WRITE,
            0x01,
            0x04,
            &[0x00, 0x00, 0xF4, 0x01, 0, 0, 0, 0],
            "24 01 0A 01 04 00 00 F4 01 00 00 00 00 63 84",
        ),
        // The length counts the component, the property and the payload (3), whatever the
        // property: GSR RANGE, which the firmware does not answer, set to 2.
        (
            "GSR RANGE 2",
            WRITE,
            0x05,
            0x03,
            &[0x02],
            "24 01 03 05 03 02 7F 12",
        ),
        (
            "readMainTest(IC_TEST)",
            WRITE,
            0x0B,
            0x02,
            &[],
            "24 01 02 0B 02 B9 6C",
        ),
    ];
    for &(call, command, component, property, payload, java) in cases {
        let frame = request_frame(command, component, property, payload);
        assert_eq!(frame, unhex(java), "{}", call);
        assert_eq!(frame[0], b'$', "{}", call);
    }
}

#[test]
fn the_calls_write_the_frames_the_java_driver_writes() {
    let mut dev = Device::shimmer3r();
    let mut p = DockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    run(&mut p, &mut dev, out, &mut now);
    // Identifying the device: readMacId, readHwFwVersion, readDaughterCardID, then the
    // configuration as BasicDock.internalReadInfoMemByUart reads it, 128 at a time from 0.
    let connect = [
        "24 03 02 01 02 FB EF",
        "24 03 02 01 03 CA DC",
        "24 03 04 03 02 10 00 F9 D4",
        "24 03 05 01 06 80 00 00 12 67",
        "24 03 05 01 06 80 80 00 8A 7C",
        "24 03 05 01 06 80 00 01 33 77",
    ];
    assert_eq!(dev.requests, connect.map(unhex));
    dev.requests.clear();

    let mut events = Vec::new();
    for call in 0..6 {
        let t = time(now);
        let out = match call {
            0 => p.read_battery(t),
            1 => p.read_real_time_clock(t),
            2 => p.set_real_time_clock(t),
            3 => p.read_expansion_board_memory(1936, 80, t),
            4 => p.write_expansion_board_memory(1936, &unhex("DE AD BE EF"), t),
            _ => p.read_bluetooth_module_version(t),
        };
        events.extend(run(&mut p, &mut dev, out, &mut now));
    }
    let calls = [
        "24 03 02 02 02 AB B6",
        "24 03 02 01 05 6C 76",
        // writeRealWorldClock(1790960000000), the wall clock when it was sent.
        "24 01 0A 01 04 00 00 C0 F0 5F 35 00 00 53 28",
        "24 03 05 03 03 50 90 07 4C 92",
        "24 01 09 03 03 04 90 07 DE AD BE EF F0 EB",
        "24 03 02 0A 03 3B 2C",
    ];
    assert_eq!(dev.requests, calls.map(unhex));
    assert!(results(&events)
        .iter()
        .all(|(_, outcome, _)| *outcome == DockOutcome::Complete));
}

#[test]
fn an_acknowledgement_is_four_bytes_with_the_crc_of_its_first_two() {
    // The firmware's ACK, as the Java driver's TEST_ACK spells it: `$`, 0xFF, and the CRC over
    // those two bytes, D9 B2. A WRITE ends with it.
    assert_eq!(short_reply(ACK_RESPONSE), unhex("24 FF D9 B2"));
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.set_real_time_clock(time(now));
    assert_eq!(out.writes.len(), 1);
    let done = p.receive(&unhex("24 FF D9 B2"), time(now));
    assert!(done.writes.is_empty());
    let (request, outcome, _) = one_result(&done.events);
    assert_eq!(
        (request, outcome),
        (DockRequest::SetRealTimeClock, DockOutcome::Complete)
    );
    // The same with its checksum zeroed is no ACK: the request ends at once, its reply damaged.
    let out = p.set_real_time_clock(time(now));
    assert_eq!(out.writes.len(), 1);
    let done = p.receive(&unhex("24 FF 00 00"), time(now));
    let (_, outcome, text) = one_result(&done.events);
    assert_eq!(outcome, DockOutcome::DamagedReply, "{}", text);
}

#[test]
fn each_error_reply_ends_the_request_with_its_meaning() {
    // AbstractCommsProtocolWired.processUnexpectedResponse: 0xFC BAD_CMD (7010), 0xFD BAD_ARG
    // (7011), 0xFE BAD_CRC (7012), whatever the request, at once, the link kept.
    let cases = [
        ("24 FC BA 82", DockOutcome::BadCommand, "BAD_CMD"),
        ("24 FD 9B 92", DockOutcome::BadArgument, "BAD_ARG"),
        ("24 FE F8 A2", DockOutcome::BadCrc, "BAD_CRC"),
    ];
    for (reply, meaning, name) in cases {
        let code = unhex(reply)[1];
        assert_eq!(DockOutcome::of_error_reply(code), Some(meaning));
        assert_eq!(short_reply(code), unhex(reply));
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        for read in [true, false] {
            let out = if read {
                p.read_battery(time(now))
            } else {
                p.set_real_time_clock(time(now))
            };
            assert_eq!(out.writes.len(), 1);
            let done = p.receive(&unhex(reply), time(now + 5));
            let (_, outcome, text) = one_result(&done.events);
            assert_eq!(outcome, meaning, "{}", text);
            assert!(text.contains(name), "{}", text);
            assert_eq!(p.state(), State::Ready);
        }
    }
    assert_eq!(DockOutcome::of_error_reply(ACK_RESPONSE), None);
    assert_eq!(DockOutcome::of_error_reply(DATA_RESPONSE), None);
    // The device's own: a request whose CRC it finds bad is answered BAD_CRC, one it does not
    // know BAD_CMD, a known one with the wrong length BAD_ARG.
    let mut dev = Device::shimmer3r();
    let mut bad_crc = request_frame(READ, COMPONENT_BAT, PROPERTY_BAT_VALUE, &[]);
    bad_crc[5] ^= 0x01;
    assert_eq!(dev.answer(&bad_crc), unhex("24 FE F8 A2"));
    let unknown = request_frame(WRITE, 0x05, 0x03, &[0x02]);
    assert_eq!(dev.answer(&unknown), unhex("24 FC BA 82"));
    let long_mac = request_frame(READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC, &[0x00]);
    assert_eq!(dev.answer(&long_mac), unhex("24 FD 9B 92"));
}

#[test]
fn a_reply_whose_crc_fails_ends_the_request_at_once() {
    // As the Java driver: parseSinglePacket finds the CRC bad (7006, "Bad CRC on received
    // packet"), and waitForResponse throws it rather than waiting out its 500 ms. Nothing is
    // ticked here: the result comes with the bytes.
    for (call, prefix) in [
        ("read_battery", "24 03 02 02 02"),
        ("read_configuration", "24 03 05 01 06 80 80"),
        ("read_bluetooth_module_version", "24 03 02 0A 03"),
    ] {
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        dev.damaged.push(unhex(prefix));
        let out = match call {
            "read_battery" => p.read_battery(time(now)),
            "read_configuration" => p.read_configuration(time(now)),
            _ => p.read_bluetooth_module_version(time(now)),
        };
        let mut events = out.events;
        let mut writes = out.writes;
        while let Some(w) = writes.pop() {
            let reply = dev.answer(&w);
            let out = p.receive(&reply, time(now));
            events.extend(out.events);
            writes.extend(out.writes);
        }
        let (_, outcome, text) = one_result(&events);
        assert_eq!(outcome, DockOutcome::DamagedReply, "{}: {}", call, text);
        assert!(p.next_deadline().is_none(), "{}", call);
        // The link is kept: the next request is answered.
        dev.damaged.clear();
        let mut t = now;
        let out = p.read_battery(time(t));
        let events = run(&mut p, &mut dev, out, &mut t);
        assert_eq!(one_result(&events).1, DockOutcome::Complete, "{}", call);
    }
    // A valid reply after a damaged frame in the same bytes is taken: the damaged frame was not
    // the reply, as the Java driver's list holds the response by the time it looks.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.read_battery(time(now));
    let mut bytes = short_reply(ACK_RESPONSE);
    bytes[3] ^= 0xFF;
    bytes.extend(dev.answer(&out.writes[0]));
    let done = p.receive(&bytes, time(now));
    assert_eq!(one_result(&done.events).1, DockOutcome::Complete);
}

#[test]
fn a_reply_is_read_however_the_reads_cut_it() {
    // The port delivers bytes as it likes: one at a time, a few, or two frames in one read. The
    // whole session reads the same.
    let whole = {
        let mut dev = Device::shimmer3r();
        let (mut p, mut now, connect) = connected(&mut dev);
        let out = p.read_bluetooth_module_version(time(now));
        let mut events = connect;
        events.extend(run(&mut p, &mut dev, out, &mut now));
        events
    };
    for cut in [1, 2, 3, 7, 64] {
        let mut dev = Device::shimmer3r();
        dev.cut = cut;
        let mut p = DockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let mut events = run(&mut p, &mut dev, out, &mut now);
        let out = p.read_bluetooth_module_version(time(now));
        events.extend(run(&mut p, &mut dev, out, &mut now));
        assert_eq!(events, whole, "cut {}", cut);
    }
    // An ACK in the same read as a READ's reply, before it, is not its reply: dropped, and the
    // reply taken. Two ACKs in one read: the first ends the WRITE, the second is dropped.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.read_battery(time(now));
    let mut bytes = short_reply(ACK_RESPONSE);
    bytes.extend(dev.answer(&out.writes[0]));
    let done = p.receive(&bytes, time(now));
    assert_eq!(one_result(&done.events).1, DockOutcome::Complete);
    assert!(done
        .events
        .contains(&DockEvent::Discarded("4 unexpected byte(s) dropped".into())));
    let out = p.set_real_time_clock(time(now));
    assert_eq!(out.writes.len(), 1);
    let mut bytes = short_reply(ACK_RESPONSE);
    bytes.extend(short_reply(ACK_RESPONSE));
    let done = p.receive(&bytes, time(now));
    assert_eq!(one_result(&done.events).1, DockOutcome::Complete);
    assert!(done
        .events
        .contains(&DockEvent::Discarded("4 unexpected byte(s) dropped".into())));
}

#[test]
fn bytes_that_start_no_frame_are_dropped_and_the_reply_after_them_read() {
    // Junk before the `$`; a `$` and a command byte that is none (0x7A); a `$` repeated; a
    // DATA_RESPONSE whose length cannot hold a component and property, or is longer than the
    // firmware's buffer gives: each is dropped a byte at a time, as processRxBuf drops them, until
    // the reply.
    for junk in [
        "11 22",
        "24 7A",
        "24",
        "24 24 24",
        "24 02 00",
        "24 02 01 11",
        "24 02 FA 01",
    ] {
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        let out = p.read_battery(time(now));
        let mut bytes = unhex(junk);
        bytes.extend(dev.answer(&out.writes[0]));
        let done = p.receive(&bytes, time(now));
        let (_, outcome, text) = one_result(&done.events);
        assert_eq!(outcome, DockOutcome::Complete, "{}: {}", junk, text);
        let dropped = format!("{} unexpected byte(s) dropped", unhex(junk).len());
        assert!(
            done.events.contains(&DockEvent::Discarded(dropped)),
            "{}",
            junk
        );
    }
    // Bytes with no request awaiting them are dropped too.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let done = p.receive(&data_response(1, 2, &dev.mac.clone()), time(now));
    assert_eq!(
        done.events,
        vec![DockEvent::Discarded("13 unexpected byte(s) dropped".into())]
    );
}

#[test]
fn a_data_reply_is_its_length_and_five_bytes_its_payload_from_the_sixth() {
    // UartRxPacketObject: the length byte counts the component, the property and the payload, so
    // a MAC reply's length is 8, its frame 13 bytes, its payload the 6 from byte 5. The frame is
    // the Java driver's own, CRC 82 FE.
    let frame = unhex("24 02 08 01 02 00 06 66 66 80 01 82 FE");
    assert_eq!(data_response(1, 2, &unhex("00 06 66 66 80 01")), frame);
    let mut p = DockProtocol::new();
    let out = p.connect(time(START_MS));
    assert_eq!(out.writes, vec![unhex("24 03 02 01 02 FB EF")]);
    let out = p.receive(&frame, time(START_MS + 10));
    assert_eq!(p.mac_address(), Some("000666668001"));
    assert_eq!(out.writes, vec![unhex("24 03 02 01 03 CA DC")]);
}

// --- Identifying the device --------------------------------------------------------------------

#[test]
fn connecting_identifies_the_device_and_reads_its_configuration() {
    for (session, hardware, text) in [
        (SHIMMER3R_SESSION, SHIMMER_3R, "Shimmer3R"),
        (SHIMMER3_SESSION, SHIMMER_3, "Shimmer3 "),
    ] {
        let unit = recorded(session);
        let mut dev = Device::of(&unit);
        let mut p = DockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        assert_eq!(out.events, vec![DockEvent::StateChanged(State::Connecting)]);
        let events = run(&mut p, &mut dev, out, &mut now);
        // The order the Java dock reads them in: MAC, versions, expansion board, configuration.
        let asked: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
        assert_eq!(
            asked,
            vec![
                (READ, 0x01, 0x02),
                (READ, 0x01, 0x03),
                (READ, 0x03, 0x02),
                (READ, 0x01, 0x06),
                (READ, 0x01, 0x06),
                (READ, 0x01, 0x06),
            ]
        );
        let offsets: Vec<u16> = dev.requests[3..]
            .iter()
            .map(|r| u16::from_le_bytes([r[6], r[7]]))
            .collect();
        assert_eq!(offsets, vec![0, 128, 256]);
        assert_eq!(p.state(), State::Ready);
        let m = p.model();
        assert_eq!(m.hardware_version, hardware);
        assert_eq!(m.firmware_version, unit.firmware);
        assert_eq!(m.expansion_board, unit.board);
        assert_eq!(m.config, unit.config);
        assert_eq!(p.mac_address(), Some("E747AA7D2F31"));
        let Some(DockEvent::Initialised(name)) = events
            .iter()
            .find(|e| matches!(e, DockEvent::Initialised(_)))
        else {
            panic!("{:?}", events);
        };
        assert!(name.starts_with(text), "{}", name);
        assert!(name.contains(&m.firmware_version_text()), "{}", name);
        assert!(name.ends_with("MAC E747AA7D2F31"), "{}", name);
        assert_eq!(events.last(), Some(&DockEvent::Initialised(name.clone())));
        assert!(p.next_deadline().is_none());
    }
}

#[test]
fn the_mac_is_twelve_upper_case_hex_digits_of_its_first_six_bytes() {
    // CommsProtocolWiredShimmerViaDock.readMacId: the first six bytes, in the order sent, through
    // UtilShimmer.bytesToHexString, upper case; fewer than six is the driver's
    // SHIMMERUART_COMM_ERR_MESSAGE_CONTENTS.
    for (mac, text) in [
        ("DE AD BE EF CA FE", "DEADBEEFCAFE"),
        ("0A 0B 0C 1D 2E FF 77", "0A0B0C1D2EFF"),
        ("00 06 66 66 80 01", "000666668001"),
    ] {
        let mut dev = Device::shimmer3r();
        dev.mac = unhex(mac);
        let (p, _, _) = connected(&mut dev);
        assert_eq!(p.mac_address(), Some(text));
    }
    let mut dev = Device::shimmer3r();
    dev.mac = unhex("00 06");
    let mut p = DockProtocol::new();
    let mut now = START_MS;
    let out = p.connect(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Failed);
    assert_eq!(dev.requests.len(), 2, "asked twice");
    let why = errors(&events);
    assert!(
        why[0].contains("READ MAIN_PROCESSOR MAC") && why[0].contains("2 byte(s); it holds 6"),
        "{:?}",
        why
    );
}

#[test]
fn the_mac_read_is_sent_twice_before_the_connection_fails() {
    // AbstractDock.readMacId asks READ_MAC_RETRY_ATTEMPTS (2) times, whatever the failure.
    let mac = request_frame(READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC, &[]);
    for refuse in [None, Some(BAD_ARG_RESPONSE)] {
        let mut dev = Device::shimmer3r();
        match refuse {
            Some(code) => dev.errors.push((mac.clone(), code)),
            None => dev.silent.push(mac.clone()),
        }
        let mut p = DockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(dev.requests, vec![mac.clone(), mac.clone()]);
        assert_eq!(p.state(), State::Failed);
        assert_eq!(errors(&events).len(), 1, "{:?}", events);
        let elapsed = now - START_MS;
        assert_eq!(
            elapsed,
            if refuse.is_some() {
                0
            } else {
                2 * REPLY_TIMEOUT_MS
            }
        );
    }
    // One failure, then an answer: connected.
    let mut dev = Device::shimmer3r();
    let mut p = DockProtocol::new();
    let _ = p.connect(time(START_MS));
    let out = p.tick(time(START_MS + REPLY_TIMEOUT_MS));
    assert_eq!(out.writes, vec![mac.clone()]);
    assert!(matches!(&out.events[..], [DockEvent::Discarded(why)] if why.contains("asking again")));
    let mut now = START_MS + REPLY_TIMEOUT_MS;
    run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn the_version_is_read_as_the_java_driver_reads_it() {
    // ShimmerVerObject.parseVersionByteArray: 7 bytes, the hardware version in one; 8 bytes, in
    // two. Fewer than 7 is the driver's SHIMMERUART_COMM_ERR_MESSAGE_CONTENTS; more than 8 it
    // leaves unparsed, which the library refuses as well.
    let mut dev = Device::shimmer3r();
    dev.version = unhex("0A 00 03 00 01 00 01 10");
    let (p, _, _) = connected(&mut dev);
    assert_eq!(p.model().hardware_version, SHIMMER_3R);
    assert_eq!(p.model().firmware_identifier, 3);
    assert_eq!(p.model().firmware_version, (1, 1, 16));
    let mut dev = Device::shimmer3();
    dev.version = unhex("03 03 00 01 00 01 03");
    let (p, _, _) = connected(&mut dev);
    assert_eq!(p.model().hardware_version, SHIMMER_3);
    assert_eq!(p.model().firmware_version, (1, 1, 3));
    for version in ["0A 03 00 01 00 01", "0A 03 00 01 00 01 10 00 00"] {
        let mut dev = Device::shimmer3r();
        dev.version = unhex(version);
        let mut p = DockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(p.state(), State::Failed, "{}", version);
        assert!(
            errors(&events)[0].contains("READ MAIN_PROCESSOR VER"),
            "{:?}",
            events
        );
        assert_eq!(dev.requests.len(), 2, "nothing after the version");
    }
}

#[test]
fn a_device_the_library_does_not_support_fails_the_connection() {
    // Only LogAndStream, on a Shimmer3 from v1.01.003 or any Shimmer3R, as over Bluetooth: so the
    // clock can be set over the dock on every device connected (ShimmerVerObject
    // .isSupportedRtcConfigViaUart is true for both), and the configuration is always at offset 0.
    for (version, why) in [
        ("03 01 00 00 00 06 00", "is not LogAndStream"),
        ("03 02 00 00 00 08 44", "is not LogAndStream"),
        ("03 03 00 00 00 10 0B", "older than LogAndStream v1.01.003"),
        ("05 05 00 00 00 05 00", "hardware version 5"),
    ] {
        let mut dev = Device::shimmer3();
        dev.version = unhex(version);
        let mut p = DockProtocol::new();
        let mut now = START_MS;
        let out = p.connect(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(p.state(), State::Failed, "{}", version);
        assert!(errors(&events)[0].contains(why), "{:?}", events);
        assert_eq!(dev.requests.len(), 2, "nothing after the version");
    }
}

#[test]
fn the_configuration_is_the_one_the_bluetooth_handshake_reads() {
    // The same bytes, so the same configuration to edit, setting for setting.
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let mut bt = Traced::untraced();
        handshake(&mut bt, session, START_MS);
        let mut dev = Device::of(&recorded(session));
        let (p, _, _) = connected(&mut dev);
        assert_eq!(p.model().config, bt.model().config);
        assert_eq!(p.model().mac_address(), bt.model().mac_address());
        let dock = Configuration::of(p.model()).expect("a configuration");
        let over_bt = Configuration::of(bt.model()).expect("a configuration");
        assert_eq!(dock.bytes(), over_bt.bytes());
        assert_eq!(dock.sampling_rate(), over_bt.sampling_rate());
        assert_eq!(dock.sensors(), over_bt.sensors());
        for setting in dock.settings() {
            if setting.text {
                assert_eq!(dock.get_text(setting.key), over_bt.get_text(setting.key));
            } else if over_bt.settings().iter().any(|s| s.key == setting.key) {
                assert_eq!(
                    dock.get(setting.key),
                    over_bt.get(setting.key),
                    "{}",
                    setting.key
                );
            }
        }
    }
}

#[test]
fn a_call_before_the_device_is_identified_fails_the_protocol_and_sends_nothing() {
    let mut p = DockProtocol::new();
    let out = p.read_configuration(time(START_MS));
    assert!(out.writes.is_empty());
    assert_eq!(
        out.events,
        vec![
            DockEvent::Error("read_configuration() called in state Disconnected".into()),
            DockEvent::StateChanged(State::Failed),
        ]
    );
    let mut p = DockProtocol::new();
    p.connect(time(START_MS));
    let out = p.read_battery(time(START_MS));
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        vec!["read_battery() called in state Connecting"]
    );
    assert_eq!(p.state(), State::Failed);
    // And a second connect.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.connect(time(now));
    assert!(out.writes.is_empty());
    assert_eq!(errors(&out.events), vec!["connect() called in state Ready"]);
}

// --- The battery and the clock -------------------------------------------------------------

#[test]
fn the_battery_is_read_as_the_java_driver_reads_it() {
    // readBattStatus: [adc LSB][adc MSB][charger status] through ShimmerBattStatusDetails, which
    // gives 2560, 3.7284102564102564 V and "Fully charged" for 00 0A 40.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_battery(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let [DockEvent::Battery(battery), DockEvent::RequestResult {
        request,
        outcome,
        text,
    }] = &events[..]
    else {
        panic!("{:?}", events);
    };
    assert_eq!(battery.adc, 2560);
    assert_eq!(battery.volts, 3.7284102564102564);
    assert_eq!(battery.charger_status, 0x40);
    assert_eq!(battery.charging_text(), "fully charged");
    assert!(battery.percent > 0.0 && battery.percent <= 100.0);
    assert_eq!(
        (*request, *outcome),
        (DockRequest::ReadBattery, DockOutcome::Complete)
    );
    assert_eq!(text, &battery.summary());
    // Fewer than three bytes: the driver's SHIMMERUART_COMM_ERR_MESSAGE_CONTENTS.
    dev.battery = unhex("00 0A");
    let out = p.read_battery(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let (_, outcome, text) = one_result(&events);
    assert_eq!(outcome, DockOutcome::MalformedReply);
    assert!(text.contains("2 byte(s); it holds 3"), "{}", text);
    assert!(!events.iter().any(|e| matches!(e, DockEvent::Battery(_))));
}

#[test]
fn the_clock_is_read_and_set_as_the_java_driver_converts_it() {
    // writeRealWorldClock: the milliseconds times 32.768, truncated, 8 bytes LSB first
    // (UtilShimmer.convertMilliSecondsToShimmerRtcDataBytesLSB); readCurrentTime back the other
    // way. At 1790960000000 ms: 00 00 C0 F0 5F 35 00 00, and 1000000 ms: 00 00 F4 01 00 00 00 00.
    for dev in [Device::shimmer3r(), Device::shimmer3()] {
        let mut dev = dev;
        let (mut p, mut now, _) = connected(&mut dev);
        let out = p.read_real_time_clock(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(events[0], DockEvent::RealTimeClock(1790960000000));
        assert_eq!(one_result(&events).1, DockOutcome::Complete);

        let out = p.set_real_time_clock(time(1790960000000));
        assert_eq!(
            out.writes,
            vec![unhex("24 01 0A 01 04 00 00 C0 F0 5F 35 00 00 53 28")]
        );
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(dev.clock_set, Some(unhex("00 00 C0 F0 5F 35 00 00")));
        assert_eq!(one_result(&events).1, DockOutcome::Complete);
        let out = p.set_real_time_clock(Time::new(time(now).monotonic_ms, 1_000_000));
        assert_eq!(
            out.writes,
            vec![unhex("24 01 0A 01 04 00 00 F4 01 00 00 00 00 63 84")]
        );
        run(&mut p, &mut dev, out, &mut now);

        // Stamped when it is sent, not when it is called: behind a read, it goes when the
        // read's reply comes.
        let out = p.read_battery(time(now));
        let read = out.writes[0].clone();
        assert!(p.set_real_time_clock(time(now)).writes.is_empty());
        let out = p.receive(&dev.answer(&read), time(now + 40));
        assert_eq!(out.writes.len(), 1);
        let ticks = ((now + 40) as f64 * 32.768) as i64;
        assert_eq!(out.writes[0][5..13], ticks.to_le_bytes());
    }
}

#[test]
fn calls_go_one_at_a_time_in_the_order_made() {
    // A clock set and a configuration write made together go in that order, each frame after the
    // one before it is answered; their results come in the same order. The write sets the clock
    // itself first, as Consensys does (`set_clock_with_configuration`, on by default).
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let mut bytes = p.model().config.clone();
    bytes[3] ^= 0x01;
    let first = p.set_real_time_clock(time(now));
    assert_eq!(first.writes.len(), 1);
    let second = p.write_configuration(&bytes, time(now));
    assert!(second.writes.is_empty());
    let third = p.read_battery(time(now));
    assert!(third.writes.is_empty());
    let events = run(&mut p, &mut dev, first, &mut now);
    let kinds: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
    assert_eq!(
        kinds,
        vec![
            (WRITE, 0x01, 0x04),
            (WRITE, 0x01, 0x04),
            (WRITE, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x02, 0x02),
        ]
    );
    let order: Vec<DockRequest> = results(&events).iter().map(|r| r.0).collect();
    assert_eq!(
        order,
        vec![
            DockRequest::SetRealTimeClock,
            DockRequest::WriteConfiguration,
            DockRequest::ReadBattery
        ]
    );
}

#[test]
fn a_request_unanswered_ends_after_500_ms_and_the_next_goes() {
    // SERIAL_PORT_TIMEOUT: the driver's 7005, "COM port timeout". The link is kept.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let battery = request_frame(READ, COMPONENT_BAT, PROPERTY_BAT_VALUE, &[]);
    dev.silent.push(battery.clone());
    let out = p.read_battery(time(now));
    assert_eq!(out.writes, vec![battery]);
    assert!(p.read_real_time_clock(time(now)).writes.is_empty());
    assert_eq!(
        p.next_deadline(),
        Some(time(now + REPLY_TIMEOUT_MS).monotonic_ms)
    );
    assert!(p.tick(time(now + REPLY_TIMEOUT_MS - 1)).is_empty());
    let out = p.tick(time(now + REPLY_TIMEOUT_MS));
    let (request, outcome, text) = one_result(&out.events);
    assert_eq!(
        (request, outcome),
        (DockRequest::ReadBattery, DockOutcome::Unanswered)
    );
    assert_eq!(
        text,
        "battery read: no reply to READ BAT VALUE within 500 ms"
    );
    assert_eq!(out.writes, vec![unhex("24 03 02 01 05 6C 76")]);
    // A late reply to the first, arriving while the second is awaited, is not the second's.
    let late = data_response(COMPONENT_BAT, PROPERTY_BAT_VALUE, &dev.battery.clone());
    let dropped = p.receive(&late, time(now + REPLY_TIMEOUT_MS + 5));
    assert_eq!(
        dropped.events,
        vec![DockEvent::Discarded("10 unexpected byte(s) dropped".into())]
    );
    let mut t = now + REPLY_TIMEOUT_MS + 5;
    let clock_read = DockOutput {
        writes: out.writes,
        ..Default::default()
    };
    let events = run(&mut p, &mut dev, clock_read, &mut t);
    assert_eq!(events[0], DockEvent::RealTimeClock(1790960000000));
    // A write left unanswered does not take the next write's ACK: it has ended before that one
    // is sent.
    dev.silent.push(unhex("24 01 0A 01 04"));
    let out = p.set_real_time_clock(time(t));
    p.write_expansion_board_memory(0, &[1, 2, 3], time(t));
    let events = run(&mut p, &mut dev, out, &mut t);
    let outcomes: Vec<DockOutcome> = results(&events).iter().map(|r| r.1).collect();
    assert_eq!(
        outcomes,
        vec![DockOutcome::Unanswered, DockOutcome::Complete]
    );
    assert_eq!(dev.eeprom[..3], [1, 2, 3]);
}

// --- The configuration -----------------------------------------------------------------------

#[test]
fn the_configuration_is_read_in_three_chunks_of_128_from_offset_0() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    // The device's configuration changed since it was read (written by another host, say).
    dev.config = (0..384).map(|i| (i % 251) as u8).collect();
    let out = p.read_configuration(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        dev.requests,
        vec![
            unhex("24 03 05 01 06 80 00 00 12 67"),
            unhex("24 03 05 01 06 80 80 00 8A 7C"),
            unhex("24 03 05 01 06 80 00 01 33 77"),
        ]
    );
    assert_eq!(p.model().config, dev.config);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::ReadConfiguration,
            DockOutcome::Complete,
            "384 bytes read".to_string()
        )
    );
    // A chunk of another length than asked: the driver takes it as it comes (BasicDock copies
    // it in); the firmware always sends the length asked, so the library refuses it, and keeps
    // what it held.
    let held = p.model().config.clone();
    let mut out = p.read_configuration(time(now));
    for _ in 0..2 {
        out = p.receive(&dev.answer(&out.writes[0]), time(now));
    }
    assert_eq!(out.writes, vec![unhex("24 03 05 01 06 80 00 01 33 77")]);
    let short = data_response(COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM, &[0; 100]);
    let events = p.receive(&short, time(now)).events;
    let (_, outcome, text) = one_result(&events);
    assert_eq!(outcome, DockOutcome::MalformedReply);
    assert!(text.contains("READ MAIN_PROCESSOR INFOMEM@256"), "{}", text);
    assert_eq!(p.model().config, held);
}

/// `image` as the library writes it: each ExG chip's CONFIG2 (bytes 11 and 21) with VREF_4V, bit
/// 4, clear, the 2.42 V reference (DEV-1692).
fn as_written(image: &[u8]) -> Vec<u8> {
    let mut written = image.to_vec();
    written[11] &= !0x10;
    written[21] &= !0x10;
    written
}

#[test]
fn a_configuration_write_sends_each_changed_chunk_then_reads_it_back() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    // The chunks alone; the clock that goes first by default is below.
    p.set_clock_with_configuration(false);
    let held = p.model().config.clone();

    // Every chunk changed: three WRITEs at 0, 128 and 256, [length][offset LSB][MSB][bytes],
    // each acknowledged before the next, then the three READs. The pattern's byte 21, chip 2's
    // CONFIG2 (0x93), holds the 4.033 V ExG reference: it goes as 2.42 V (0x83).
    let pattern: Vec<u8> = (0..384).map(|i| ((i * 7) & 0xFF) as u8).collect();
    let written = as_written(&pattern);
    assert_eq!((pattern[21], written[21]), (0x93, 0x83));
    let out = p.write_configuration(&pattern, time(now));
    assert_eq!(out.writes.len(), 1);
    let events = run(&mut p, &mut dev, out, &mut now);
    let writes: Vec<&Vec<u8>> = dev.requests.iter().filter(|r| r[1] == WRITE).collect();
    assert_eq!(writes.len(), 3);
    for (i, w) in writes.iter().enumerate() {
        let at = i * 128;
        let mut payload = vec![0x80, (at & 0xFF) as u8, (at >> 8) as u8];
        payload.extend_from_slice(&written[at..at + 128]);
        assert_eq!(**w, request_frame(WRITE, 0x01, 0x06, &payload));
        assert_eq!(w[2], 0x85);
    }
    assert_eq!(dev.requests.iter().filter(|r| r[1] == READ).count(), 3);
    assert_eq!(dev.config, written);
    assert_eq!(p.model().config, written);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteConfiguration,
            DockOutcome::Complete,
            "3 of 3 configuration chunk(s) written and read back".to_string()
        )
    );

    // One byte changed in the second chunk: that chunk alone.
    dev.requests.clear();
    let mut one = pattern.clone();
    one[200] ^= 0xFF;
    let out = p.write_configuration(&one, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let writes: Vec<&Vec<u8>> = dev.requests.iter().filter(|r| r[1] == WRITE).collect();
    assert_eq!(writes.len(), 1);
    assert_eq!(writes[0][5..8], [0x80, 0x80, 0x00]);
    assert_eq!(
        one_result(&events).2,
        "1 of 1 configuration chunk(s) written and read back"
    );

    // Nothing changed: nothing sent.
    dev.requests.clear();
    let out = p.write_configuration(&one, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert!(dev.requests.is_empty());
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteConfiguration,
            DockOutcome::Complete,
            "already the device's; nothing written".to_string()
        )
    );
    let _ = held;
}

#[test]
fn a_configuration_edited_by_name_is_written_over_the_cable() {
    // The library's configuration editor on the bytes the dock read, written back.
    let mut dev = Device::shimmer3();
    let (mut p, mut now, _) = connected(&mut dev);
    let mut c = Configuration::of(p.model()).expect("a configuration");
    c.set_sampling_rate(256.0);
    c.set_text("device_name", "DockDev").unwrap();
    let out = p.write_configuration(c.bytes(), time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::Complete);
    let again = Configuration::of(p.model()).unwrap();
    assert_eq!(again.sampling_rate(), 256.0);
    assert_eq!(again.get_text("device_name").as_deref(), Some("DockDev"));
}

#[test]
fn a_configuration_of_another_length_fails_the_protocol() {
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.write_configuration(&[0; 100], time(now));
    assert!(out.writes.is_empty());
    assert_eq!(
        errors(&out.events),
        vec!["write_configuration() given 100 bytes; the device's configuration is 384"]
    );
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn bytes_the_firmware_owns_are_not_counted_as_stored_otherwise() {
    // The firmware puts its module's MAC in bytes 224-229 and clears its configuration file's flag
    // (byte 230, bit 0): no byte stored otherwise. A sensor byte it changes is one.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let mut bytes = p.model().config.clone();
    for b in &mut bytes[224..231] {
        *b = 0xFF;
    }
    bytes[3] ^= 0x10;
    dev.corrects = (224..230).map(|i| (i, 0x11 + i as u8)).collect();
    dev.corrects.push((230, 0xFE));
    p.set_clock_with_configuration(false);
    let out = p.write_configuration(&bytes, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        one_result(&events).2,
        "2 of 2 configuration chunk(s) written and read back"
    );
    dev.corrects.push((3, bytes[3] ^ 0x03));
    let mut again = p.model().config.clone();
    again[3] ^= 0x01;
    let out = p.write_configuration(&again, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteConfiguration,
            DockOutcome::Complete,
            "1 of 1 configuration chunk(s) written and read back; the device stored 1 byte(s) other \
             than written"
                .to_string()
        )
    );
}

#[test]
fn a_chunk_refused_ends_the_writes_and_the_configuration_is_read_back() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let pattern = as_written(&(0..384).map(|i| ((i * 3) & 0xFF) as u8).collect::<Vec<u8>>());
    dev.errors
        .push((unhex("24 01 85 01 06 80 80 00"), BAD_ARG_RESPONSE));
    p.set_clock_with_configuration(false);
    let out = p.write_configuration(&pattern, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let kinds: Vec<(u8, u8)> = dev.requests.iter().map(|r| (r[1], r[6])).collect();
    // The chunk at 0 written, the one at 128 refused, the one at 256 not sent; then the reads.
    assert_eq!(
        kinds,
        vec![
            (WRITE, 0x00),
            (WRITE, 0x80),
            (READ, 0x00),
            (READ, 0x80),
            (READ, 0x00)
        ]
    );
    let (_, outcome, text) = one_result(&events);
    assert_eq!(outcome, DockOutcome::BadArgument);
    assert!(
        text.starts_with(
            "configuration write: WRITE MAIN_PROCESSOR INFOMEM@128: refused (BAD_ARG)"
        ),
        "{}",
        text
    );
    assert!(
        text.ends_with("1 of 3 configuration chunk(s) written and read back"),
        "{}",
        text
    );
    assert_eq!(p.model().config, dev.config);
    assert_eq!(p.model().config[..128], pattern[..128]);
}

// --- The expansion board's memory ------------------------------------------------------------

#[test]
fn expansion_board_memory_is_read_and_written_in_chunks_of_128() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    // The name record, 80 bytes at host offset 1936: one READ.
    let out = p.read_expansion_board_memory(1936, 80, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.requests, vec![unhex("24 03 05 03 03 50 90 07 4C 92")]);
    assert_eq!(
        events[0],
        DockEvent::ExpansionBoardMemory {
            offset: 1936,
            bytes: dev.eeprom[1936..2016].to_vec()
        }
    );
    assert_eq!(one_result(&events).2, "80 byte(s) read at offset 1936");

    // 300 bytes from 0: 128, 128 and 44.
    dev.requests.clear();
    let out = p.read_expansion_board_memory(0, 300, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let asked: Vec<(u8, u16)> = dev
        .requests
        .iter()
        .map(|r| (r[5], u16::from_le_bytes([r[6], r[7]])))
        .collect();
    assert_eq!(asked, vec![(128, 0), (128, 128), (44, 256)]);
    assert_eq!(dev.requests[0], unhex("24 03 05 03 03 80 00 00 D4 9F"));
    assert!(events.contains(&DockEvent::ExpansionBoardMemory {
        offset: 0,
        bytes: dev.eeprom[..300].to_vec()
    }));

    // 200 bytes written at 1800: 128 then 72, each acknowledged before the next.
    dev.requests.clear();
    let data: Vec<u8> = (0..200).map(|i| 255 - i as u8).collect();
    let out = p.write_expansion_board_memory(1800, &data, time(now));
    assert_eq!(out.writes.len(), 1);
    let events = run(&mut p, &mut dev, out, &mut now);
    let written: Vec<(u8, u16)> = dev
        .requests
        .iter()
        .map(|r| (r[5], u16::from_le_bytes([r[6], r[7]])))
        .collect();
    assert_eq!(written, vec![(128, 1800), (72, 1928)]);
    assert_eq!(dev.eeprom[1800..2000], data[..]);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteExpansionBoardMemory,
            DockOutcome::Complete,
            "200 byte(s) written at offset 1800".to_string()
        )
    );
    // A reply of another length than asked is refused.
    dev.errors.clear();
    let short = data_response(COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM, &[1, 2]);
    let out = p.read_expansion_board_memory(10, 4, time(now));
    let done = p.receive(&short, time(now));
    assert!(!out.writes.is_empty());
    assert_eq!(one_result(&done.events).1, DockOutcome::MalformedReply);
}

#[test]
fn memory_outside_the_eeprom_fails_the_protocol_and_sends_nothing() {
    // Host offsets 0 to 2031 (the EEPROM's 16 to 2047), at least one byte, as the firmware's
    // ShimEeprom_writeDaughterCardMem and its READ check them.
    for (offset, length, write) in [
        (0, 0, false),
        (2000, 64, false),
        (2032, 1, false),
        (0, 0, true),
        (2000, 64, true),
        (65535, 1, true),
    ] {
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        let out = if write {
            p.write_expansion_board_memory(offset, &vec![0; length], time(now))
        } else {
            p.read_expansion_board_memory(offset, length, time(now))
        };
        assert!(out.writes.is_empty());
        assert_eq!(p.state(), State::Failed);
        assert!(errors(&out.events)[0].contains("the expansion board memory is offsets 0 to 2031"));
    }
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_expansion_board_memory(2031, 1, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::Complete);
}

// --- The Bluetooth module's version ----------------------------------------------------------

#[test]
fn the_bluetooth_module_version_is_the_text_the_module_gave() {
    // readBtFwVersion keeps the text whole (BluetoothModuleVersionDetails
    // .parseBtModuleVerBytes): a Shimmer3's RN4678 banner, a Shimmer3R's IF820 line, one no table
    // knows, and NULs from a fixed buffer, which the driver keeps. Naming the module is display.
    let mut padded = b"RN4678 V1.23".to_vec();
    padded.resize(40, 0);
    let padded_text = format!("RN4678 V1.23{}", "\0".repeat(28));
    let cases: Vec<(Vec<u8>, String)> = vec![
        (
            b"RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc".to_vec(),
            "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc".into(),
        ),
        (
            b"CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0000, hardware=0x00".to_vec(),
            "CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0000, hardware=0x00".into(),
        ),
        (
            b"IF820 V9.9 (c)Someone".to_vec(),
            "IF820 V9.9 (c)Someone".into(),
        ),
        (padded, padded_text),
    ];
    for (reply, text) in cases {
        let mut dev = Device::shimmer3r();
        dev.bt_version = reply;
        let (mut p, mut now, _) = connected(&mut dev);
        let out = p.read_bluetooth_module_version(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(dev.requests, vec![unhex("24 03 02 0A 03 3B 2C")]);
        assert_eq!(
            one_result(&events),
            (
                DockRequest::ReadBluetoothModuleVersion,
                DockOutcome::Complete,
                text
            )
        );
    }
}

#[test]
fn an_empty_bluetooth_module_version_is_an_empty_text_not_a_failure() {
    // The firmware sends what it read from its module, nothing if it has not read it since it
    // started (a docked unit's radio may have been off since). The driver throws
    // SHIMMERUART_COMM_ERR_MESSAGE_CONTENTS; the library, as over Bluetooth, gives an empty text.
    let mut dev = Device::shimmer3r();
    dev.bt_version = Vec::new();
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_bluetooth_module_version(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::ReadBluetoothModuleVersion,
            DockOutcome::Complete,
            String::new()
        )
    );
}

// --- The link --------------------------------------------------------------------------------

#[test]
fn a_lost_link_ends_every_call_not_yet_ended() {
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.read_battery(time(now));
    assert_eq!(out.writes.len(), 1);
    p.read_real_time_clock(time(now));
    p.start_factory_test(1, time(now));
    let out = p.link_lost("the port closed", time(now + 10));
    let results = results(&out.events);
    assert_eq!(
        results,
        vec![
            (
                DockRequest::ReadBattery,
                DockOutcome::Unfinished,
                "battery read: not finished; the link was lost".to_string()
            ),
            (
                DockRequest::ReadRealTimeClock,
                DockOutcome::Unfinished,
                "clock read: not finished; the link was lost".to_string()
            ),
        ]
    );
    let Some(DockEvent::FactoryTestResult(test)) = out
        .events
        .iter()
        .find(|e| matches!(e, DockEvent::FactoryTestResult(_)))
    else {
        panic!("{:?}", out.events);
    };
    assert_eq!(
        (test.suite, test.outcome),
        (1, FactoryTestOutcome::LinkLost)
    );
    assert_eq!(
        out.events[out.events.len() - 2..],
        [
            DockEvent::LinkLost("the port closed".into()),
            DockEvent::StateChanged(State::Disconnected)
        ]
    );
    // Once: after it, nothing is reported, sent or taken.
    assert!(p.link_lost("again", time(now + 20)).is_empty());
    assert!(p
        .receive(&short_reply(ACK_RESPONSE), time(now + 20))
        .is_empty());
    assert!(p.tick(time(now + 5000)).is_empty());
    assert!(p.read_battery(time(now + 20)).is_empty());
    assert!(p.next_deadline().is_none());
    assert_eq!(
        errors(&p.connect(time(now + 30)).events),
        vec!["this link was lost; use a new DockProtocol for a new connection"]
    );
}

// --- The factory test --------------------------------------------------------------------------

/// The banners, as ShimFactoryTest_run prints them.
fn test_start() -> String {
    format!("//{} TEST START {}//\r\n", "*".repeat(28), "*".repeat(36))
}

fn test_end() -> String {
    format!("//{} TEST END {}//\r\n", "*".repeat(29), "*".repeat(37))
}

/// A docked Shimmer3's chips suite as its firmware prints it to the dock, whose ExG chips it does
/// not test from there (shimmer3-firmware `hal_FactoryTest.c`, SPI_test).
fn docked_report() -> String {
    [
        test_start().as_str(),
        "Firmware version: v1.01.003\r\n",
        "\r\n",
        "SPI:\r\n",
        "- FAIL: ADS1292R test will not work from dock\r\n",
        "I2C:\r\n",
        " - PASS: LSM303AHTR\r\n",
        " - PASS: BMP280\r\n",
        "\r\n",
        "Overall Result = PASS\r\n",
        test_end().as_str(),
    ]
    .concat()
}

fn factory_results(events: &[DockEvent]) -> Vec<FactoryTestReport> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::FactoryTestResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn each_suite_is_sent_as_the_java_driver_sends_it() {
    // readMainTest: a WRITE to the TEST component, the suite as its property, no payload. MAIN_TEST,
    // LED_TEST and IC_TEST as the driver writes them; the LED states (3), which its table lacks,
    // the same way.
    let java = [
        "24 01 02 0B 00 DB 0A",
        "24 01 02 0B 01 EA 39",
        "24 01 02 0B 02 B9 6C",
    ];
    for suite in 0..4u8 {
        let mut dev = Device::shimmer3r();
        dev.report = docked_report().into_bytes();
        let (mut p, mut now, _) = connected(&mut dev);
        let out = p.start_factory_test(suite, time(now));
        let expected = java
            .get(suite as usize)
            .map(|j| unhex(j))
            .unwrap_or_else(|| request_frame(WRITE, COMPONENT_TEST, 3, &[]));
        assert_eq!(out.writes, vec![expected], "suite {}", suite);
        assert_eq!(
            out.events,
            vec![DockEvent::StateChanged(State::FactoryTesting)]
        );
        let events = run(&mut p, &mut dev, out, &mut now);
        let reports = factory_results(&events);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].suite, suite);
        assert!(reports[0].complete());
        assert_eq!(p.state(), State::Ready);
    }
}

#[test]
fn the_report_after_the_acknowledgement_is_the_result_however_the_reads_cut_it() {
    // The ACK, then the report as plain text on the same link (the firmware prints it to the dock
    // UART, or to a Shimmer3R's USB port when that is plugged in). In one read with the ACK, or a
    // few bytes at a time: the same report, from its TEST START line to the end of its TEST END
    // line.
    let report = docked_report();
    let mut whole = None;
    for cut in [0, 1, 4, 7, 50] {
        let mut dev = Device::shimmer3();
        dev.report = report.clone().into_bytes();
        dev.cut = cut;
        let (mut p, mut now, _) = connected(&mut dev);
        let out = p.start_factory_test(2, time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        let reports = factory_results(&events);
        assert_eq!(reports.len(), 1, "cut {}: {:?}", cut, events);
        let r = &reports[0];
        assert_eq!(r.outcome, FactoryTestOutcome::Complete);
        assert_eq!(r.verdict, FactoryTestVerdict::Pass);
        assert_eq!(r.text, report);
        assert_eq!(events.last(), Some(&DockEvent::StateChanged(State::Ready)));
        assert!(
            !events.iter().any(|e| matches!(e, DockEvent::Discarded(_))),
            "{:?}",
            events
        );
        match &whole {
            None => whole = Some(events),
            Some(w) => assert_eq!(&events, w, "cut {}", cut),
        }
    }
    // The ACK alone, then the report in a later read.
    let mut dev = Device::shimmer3();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(2, time(now));
    let acked = p.receive(&short_reply(ACK_RESPONSE), time(now + 3));
    assert!(acked.is_empty());
    assert_eq!(p.state(), State::FactoryTesting);
    let done = p.receive(report.as_bytes(), time(now + 900));
    assert_eq!(factory_results(&done.events)[0].text, report);
}

#[test]
fn an_error_reply_ends_it_refused_and_the_next_call_goes() {
    // BAD_CMD, as the firmware answers a suite it does not run; the link is READY again at once.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    dev.errors.push((unhex("24 01 02 0B"), BAD_CMD_RESPONSE));
    let out = p.start_factory_test(1, time(now));
    let _ = p.read_battery(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let reports = factory_results(&events);
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].outcome, FactoryTestOutcome::Refused);
    assert!(reports[0].text.is_empty());
    assert!(events
        .iter()
        .any(|e| matches!(e, DockEvent::Discarded(why) if why.contains("BAD_CMD"))));
    assert_eq!(one_result(&events).0, DockRequest::ReadBattery);
    assert_eq!(dev.requests.len(), 2);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_suite_the_firmware_does_not_run_fails_the_protocol_and_sends_nothing() {
    // The firmware answers BAD_CMD for a suite at or past its FACTORY_TEST_COUNT, so the library
    // refuses it before sending, as over Bluetooth: any suite past 3, and the LED states on a
    // Shimmer3R before LogAndStream v1.00.031.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let out = p.start_factory_test(4, time(now));
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
    assert!(errors(&out.events)[0].contains("given suite 4"));
    let mut dev = Device::shimmer3r();
    dev.version = unhex("0A 03 00 01 00 00 1E");
    let (mut p, now, _) = connected(&mut dev);
    let out = p.start_factory_test(3, time(now));
    assert!(out.writes.is_empty());
    assert!(
        errors(&out.events)[0].contains("LogAndStream v1.00.030 does not run"),
        "{:?}",
        out.events
    );
}

#[test]
fn calls_made_while_it_runs_wait_for_its_end() {
    // The firmware's main loop is blocked while the suite runs: a call made meanwhile is sent once
    // the report has ended, in the same output as the result.
    let report = docked_report();
    let (head, tail) = report.split_at(report.find("I2C").unwrap());
    let mut dev = Device::shimmer3();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(2, time(now));
    let mut first = short_reply(ACK_RESPONSE);
    first.extend_from_slice(head.as_bytes());
    assert!(p.receive(&first, time(now + 5)).is_empty());
    let asked = p.read_battery(time(now + 6));
    assert!(asked.is_empty());
    assert_eq!(p.state(), State::FactoryTesting);
    let done = p.receive(tail.as_bytes(), time(now + 3000));
    assert_eq!(
        factory_results(&done.events)[0].outcome,
        FactoryTestOutcome::Complete
    );
    assert_eq!(done.writes, vec![unhex("24 03 02 02 02 AB B6")]);
    assert_eq!(
        done.events.last(),
        Some(&DockEvent::StateChanged(State::Ready))
    );
}

#[test]
fn the_report_is_kept_from_the_frame_reader_and_what_follows_it_is_read_as_frames() {
    // A `$` in the report is text, not a frame; the bytes after the TEST END line are frames again
    // (here a stray ACK, which nothing awaits), and the next request is answered.
    let report = docked_report().replace("I2C:", "I2C ($24):");
    let mut dev = Device::shimmer3();
    dev.report = report.clone().into_bytes();
    dev.report.extend(short_reply(ACK_RESPONSE));
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.start_factory_test(2, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(factory_results(&events)[0].text, report);
    assert!(events.contains(&DockEvent::Discarded("4 unexpected byte(s) dropped".into())));
    let out = p.read_battery(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::Complete);
}

#[test]
fn a_report_past_its_suite_s_time_ends_incomplete_and_calls_wait_for_the_rest() {
    // The firmware cannot be stopped: past the suite's time the result is given, incomplete, and
    // the rest of the report swallowed until its TEST END line, with calls held meanwhile.
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(1, time(now));
    let mut first = short_reply(ACK_RESPONSE);
    first.extend_from_slice(test_start().as_bytes());
    let _ = p.receive(&first, time(now + 5));
    let mut t = now + 5;
    let mut given = Vec::new();
    while given.is_empty() {
        let due = p.next_deadline().unwrap() + WALL_MINUS_MONOTONIC;
        if due <= t + 5000 {
            given = factory_results(&p.tick(time(due)).events);
            t = due;
        } else {
            t += 5000;
            let _ = p.receive(b"LED step\r\n", time(t));
        }
    }
    assert_eq!(given[0].outcome, FactoryTestOutcome::Incomplete);
    assert_eq!(t - now, FACTORY_TEST_LIMIT_MS[1]);
    assert_eq!(p.state(), State::FactoryTesting);
    assert!(p.read_battery(time(t + 1)).writes.is_empty());
    assert!(p.receive(b"LED step\r\n", time(t + 2000)).writes.is_empty());
    let done = p.receive(test_end().as_bytes(), time(t + 4000));
    assert!(factory_results(&done.events).is_empty(), "given once");
    assert_eq!(done.writes, vec![unhex("24 03 02 02 02 AB B6")]);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn a_lost_link_ends_it_with_what_came() {
    let mut dev = Device::shimmer3();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(0, time(now));
    let mut first = short_reply(ACK_RESPONSE);
    first.extend_from_slice(test_start().as_bytes());
    first.extend_from_slice(b"Firmware version: v1.01.003\r\n");
    let _ = p.receive(&first, time(now + 5));
    let out = p.link_lost("unplugged", time(now + 50));
    let reports = factory_results(&out.events);
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].outcome, FactoryTestOutcome::LinkLost);
    assert_eq!(
        reports[0].text,
        format!("{}Firmware version: v1.01.003\r\n", test_start())
    );
    assert_eq!(p.state(), State::Disconnected);
}

#[test]
fn bytes_before_the_acknowledgement_are_not_the_report() {
    // Before the ACK, what is not a frame is dropped as before any reply: text, a `$` and a byte
    // that is no command, a `$` repeated. The ACK behind them is found, and the report after it.
    let report = docked_report();
    let mut dev = Device::shimmer3();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(2, time(now));
    let mut bytes = b"//*** TEST".to_vec();
    bytes.extend(unhex("24 55 00 00 24"));
    bytes.extend(short_reply(ACK_RESPONSE));
    bytes.extend_from_slice(report.as_bytes());
    let done = p.receive(&bytes, time(now + 5));
    let reports = factory_results(&done.events);
    assert_eq!(reports[0].outcome, FactoryTestOutcome::Complete);
    assert_eq!(reports[0].text, report);
    assert!(done.events.contains(&DockEvent::Discarded(
        "15 unexpected byte(s) dropped".into()
    )));
}

#[test]
fn an_acknowledgement_unanswered_or_damaged_ends_it_unanswered() {
    // No ACK within 500 ms, as for any request; or an ACK whose CRC fails, which ends a request at
    // once as the Java driver's waitForResponse does. The report the firmware may then print is
    // dropped as bytes that start no frame.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    dev.silent.push(unhex("24 01 02 0B"));
    let out = p.start_factory_test(2, time(now));
    let start = now;
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        factory_results(&events)[0].outcome,
        FactoryTestOutcome::Unanswered
    );
    assert_eq!(now - start, REPLY_TIMEOUT_MS);
    assert_eq!(p.state(), State::Ready);

    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    let _ = p.start_factory_test(2, time(now));
    let mut bytes = unhex("24 FF D9 4D");
    bytes.extend_from_slice(docked_report().as_bytes());
    let done = p.receive(&bytes, time(now + 5));
    let reports = factory_results(&done.events);
    assert_eq!(reports[0].outcome, FactoryTestOutcome::Unanswered);
    assert!(done
        .events
        .iter()
        .any(|e| matches!(e, DockEvent::Discarded(why) if why.contains("its reply's CRC failed"))));
    assert_eq!(p.state(), State::Ready);
}

// --- The docked device's calibrations, their warnings, the bytes its firmware rewrites (C ABI 36)
//
// The dock reads no calibration dump, so its calibrations are what the configuration's blocks hold
// for the ranges in use, over each sensor's defaults: the same model a Bluetooth handshake fills,
// without the dump.

/// The recorded Shimmer3's configuration with this low-noise accel record (offset and sensitivity
/// on every axis, the Kionix alignment) in its low-noise accel block, bytes 34-54.
fn shimmer3_with_ln_accel(offset: i16, sensitivity: i16) -> Device {
    let mut unit = recorded(SHIMMER3_SESSION);
    let mut block = [0u8; 21];
    for axis in 0..3 {
        block[2 * axis..2 * axis + 2].copy_from_slice(&offset.to_be_bytes());
        block[6 + 2 * axis..8 + 2 * axis].copy_from_slice(&sensitivity.to_be_bytes());
    }
    for (i, a) in [0i8, -100, 0, -100, 0, 0, 0, 0, -100].iter().enumerate() {
        block[12 + i] = *a as u8;
    }
    unit.config[34..55].copy_from_slice(&block);
    Device::of(&unit)
}

#[test]
fn the_docked_devices_calibrations_are_the_bluetooth_models_without_the_dump() {
    use shimmer_host_core::common::kinematic::INFOMEM;
    for session in [SHIMMER3R_SESSION, SHIMMER3_SESSION] {
        let mut dev = Device::of(&recorded(session));
        let p = DockProtocol::new();
        assert!(p.model().config.is_empty(), "nothing before the connection");
        assert!(p.model().config_rewritten_bytes().is_empty());
        assert!(p.model().calibration_warnings().is_empty());
        let (p, _, _) = connected(&mut dev);
        let mut bt = Traced::untraced();
        handshake(&mut bt, session, START_MS);
        let dock = p.model().calibration_views();
        let over_bt = bt.model().calibration_views();
        assert!(!dock.is_empty(), "{}", session);
        // Every sensor and range, named and labelled alike, with the same defaults.
        let shape = |v: &[shimmer_host_core::logandstream::calibration::CalibrationView]| {
            v.iter()
                .map(|c| {
                    (
                        c.sensor_id,
                        c.range,
                        c.sensor_key,
                        c.range_label.clone(),
                        c.defaults,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(shape(&dock), shape(&over_bt), "{}", session);
        // What the configuration's blocks hold, for the ranges in use, and the defaults elsewhere.
        let from_config: Vec<_> = dock.iter().filter(|c| c.source == INFOMEM).collect();
        assert!(!from_config.is_empty(), "{}", session);
        for c in &dock {
            if c.source != INFOMEM {
                assert!(!c.own, "{} {}", c.sensor_id, c.range);
                assert_eq!(c.in_force, c.defaults, "{} {}", c.sensor_id, c.range);
            }
        }
        // The firmware's bytes, for the device's layout.
        let ranges: Vec<(usize, usize, u8)> = p
            .model()
            .config_rewritten_bytes()
            .iter()
            .map(|r| (r.start, r.length, r.mask))
            .collect();
        assert_eq!(ranges, vec![(224, 6, 0xFF), (230, 1, 0x01)], "{}", session);
    }
}

#[test]
fn the_docked_devices_warnings_are_the_bluetooth_handshakes() {
    // The recorded Shimmer3 (3E36), set up before the pre-2025 default was replaced, holds it in its
    // configuration's low-noise accel block as in its calibration dump, so the dock warns of it as
    // a connection does; the Shimmer3R has no such sensor.
    use shimmer_host_core::logandstream::calibration::CalibrationWarning;
    for (session, warnings) in [
        (SHIMMER3R_SESSION, vec![]),
        (
            SHIMMER3_SESSION,
            vec![CalibrationWarning::StaleLnAccelDefault],
        ),
    ] {
        let (p, _, _) = connected(&mut Device::of(&recorded(session)));
        let mut bt = Traced::untraced();
        handshake(&mut bt, session, START_MS);
        assert_eq!(p.model().calibration_warnings(), warnings, "{}", session);
        assert_eq!(bt.model().calibration_warnings(), warnings, "{}", session);
    }
    // The same unit recalibrated (the defaults since 2025): no warning.
    let (p, _, _) = connected(&mut shimmer3_with_ln_accel(2047, 83));
    assert_eq!(p.model().calibration_warnings(), vec![]);
}

#[test]
fn a_docked_shimmer3_with_the_pre_2025_ln_accel_default_is_warned_of() {
    use shimmer_host_core::common::kinematic::INFOMEM;
    use shimmer_host_core::logandstream::calibration::CalibrationWarning;
    use shimmer_host_core::logandstream::model::SENSOR_ANALOG_ACCEL;
    let (p, _, _) = connected(&mut shimmer3_with_ln_accel(2253, 92));
    assert_eq!(
        p.model().calibration_warnings(),
        vec![CalibrationWarning::StaleLnAccelDefault]
    );
    let ln = p
        .model()
        .calibration_views()
        .into_iter()
        .find(|c| c.sensor_id == SENSOR_ANALOG_ACCEL)
        .expect("a Shimmer3's low-noise accel");
    // The record stays in force: only the warning is new.
    assert!(ln.own);
    assert_eq!(ln.source, INFOMEM);
    assert_eq!(&ln.in_force[..6], &[2253.0, 2253.0, 2253.0, 92.0, 92.0, 92.0]);
}

// --- Conformance traces ------------------------------------------------------------------------
//
// The cases above, recorded through `TracedDock` as dock traces (conformance/README.md), which the
// C ABI, the WebAssembly module and every binding replay, and the Capture apps' recorded sensor
// answers from.

/// Connected through a traced protocol, READY.
fn traced(name: &str, dev: &mut Device) -> (TracedDock, u64) {
    let mut p = TracedDock::new(name);
    let mut now = START_MS;
    let out = p.connect(now);
    run(&mut p, dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
    dev.requests.clear();
    (p, now)
}

/// Every DOCK_RESULT's outcome, in order.
fn outcomes(events: &[DockEvent]) -> Vec<DockOutcome> {
    results(events).iter().map(|r| r.1).collect()
}

/// A Shimmer3R's chips suite, as its firmware prints it to the USB-C port.
fn shimmer3r_chips_report() -> String {
    [
        test_start().as_str(),
        "Firmware version: v1.01.016\r\n",
        "\r\n",
        "I2C:\r\n",
        " - S3R_TEST_0016 - PASS: LSM6DSV (26.85 degC)\r\n",
        " - S3R_TEST_0017 - PASS: BMP390 (27.12 degC)\r\n",
        " - S3R_TEST_0023 - PASS: CAT24C16\r\n",
        "\r\n",
        "Overall Result = PASS\r\n",
        test_end().as_str(),
    ]
    .concat()
}

/// The name record as the device holds it: these names, stamped with the platform.
fn name_record(names: &Names, hardware: u8) -> Vec<u8> {
    names::build_record(names, names::platform_of(hardware)).unwrap()
}

fn acme() -> Names {
    Names {
        bt_classic: "Acme".into(),
        ble: "AcmeBLE".into(),
        usb_product: "Acme".into(),
        usb_manufacturer: "Acme Health Ltd.".into(),
    }
}

#[test]
fn a_shimmer3r_identified_over_its_usb_c_port_is_traced() {
    // Nothing is known before the connection; then the MAC, the versions, the board and the
    // configuration, and the name record its firmware has.
    let mut dev = Device::shimmer3r();
    let mut p = TracedDock::new("dock_connect_shimmer3r");
    let mut now = START_MS;
    p.identity(now);
    assert_eq!(p.names_unsupported(now), None);
    let out = p.connect(now);
    run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
    p.identity(now);
    assert_eq!(p.names_unsupported(now), None);
}

#[test]
fn a_docked_shimmer3_identified_is_traced() {
    // The recorded Shimmer3 is on LogAndStream v1.01.003, before the name record.
    let mut dev = Device::shimmer3();
    let (mut p, now) = traced("dock_connect_shimmer3", &mut dev);
    p.identity(now);
    let why = p
        .names_unsupported(now)
        .expect("no name record before v1.01.004");
    assert!(why.contains("came with LogAndStream v1.01.004"), "{}", why);
}

#[test]
fn a_shimmer3rs_calibrations_over_its_usb_c_port_are_traced() {
    // None before the configuration is read; then the configuration's blocks over the defaults, no
    // warning, and the bytes the firmware rewrites.
    let mut dev = Device::shimmer3r();
    let mut p = TracedDock::new("dock_calibrations_shimmer3r");
    let mut now = START_MS;
    assert!(p.calibrations(now).is_empty());
    assert!(p.calibration_warnings(now).is_empty());
    assert!(p.config_rewritten_bytes(now).is_empty());
    let out = p.connect(now);
    run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
    assert!(!p.calibrations(now).is_empty());
    assert!(p.calibration_warnings(now).is_empty());
    assert_eq!(p.config_rewritten_bytes(now).len(), 2);
}

#[test]
fn a_docked_shimmer3_with_the_pre_2025_ln_accel_default_is_traced() {
    // The recorded Shimmer3's own configuration, which holds the pre-2025 default.
    let mut dev = Device::shimmer3();
    let (mut p, now) = traced("dock_calibration_warning_stale_ln_accel_default", &mut dev);
    assert!(!p.calibrations(now).is_empty());
    assert_eq!(p.calibration_warnings(now).len(), 1);
    assert_eq!(p.config_rewritten_bytes(now).len(), 2);
}

#[test]
fn the_mac_asked_again_after_a_timeout_is_traced() {
    let mut dev = Device::shimmer3r();
    let mut p = TracedDock::new("dock_mac_asked_again");
    let _ = p.connect(START_MS);
    let mut now = START_MS + REPLY_TIMEOUT_MS;
    let out = p.tick(now);
    assert_eq!(out.writes.len(), 1, "asked again");
    run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
}

#[test]
fn the_mac_unanswered_twice_fails_the_connection_traced() {
    let mut dev = Device::shimmer3r();
    dev.silent.push(request_frame(
        READ,
        COMPONENT_MAIN_PROCESSOR,
        PROPERTY_MAC,
        &[],
    ));
    let mut p = TracedDock::new("dock_mac_unanswered");
    let mut now = START_MS;
    let out = p.connect(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Failed);
    assert_eq!(errors(&events).len(), 1);
    p.identity(now);
}

#[test]
fn a_firmware_the_library_does_not_support_is_traced() {
    let mut dev = Device::shimmer3();
    dev.version = unhex("03 03 00 00 00 10 0B");
    let mut p = TracedDock::new("dock_unsupported_firmware");
    let mut now = START_MS;
    let out = p.connect(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert!(errors(&events)[0].contains("older than LogAndStream v1.01.003"));
}

#[test]
fn the_battery_and_the_clock_are_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_battery_and_clock", &mut dev);
    let mut events = Vec::new();
    for call in 0..4 {
        let out = match call {
            0 => p.read_battery(now),
            1 => p.read_real_time_clock(now),
            2 => p.set_real_time_clock(now),
            _ => p.read_real_time_clock(now),
        };
        events.extend(run(&mut p, &mut dev, out, &mut now));
        now += 250;
    }
    // A clock set behind a read goes, stamped, when the read's reply comes.
    let out = p.read_battery(now);
    assert!(p.set_real_time_clock(now).writes.is_empty());
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 6]);
}

#[test]
fn the_configuration_read_and_written_by_its_changed_chunks_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_configuration_written", &mut dev);
    let mut events = Vec::new();
    // Changed on the device since it was read: read again.
    dev.config[200] ^= 0x01;
    let out = p.read_configuration(now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    // One byte in the second chunk: that chunk alone, then read back.
    let mut one = p.model().config.clone();
    one[150] ^= 0x10;
    let out = p.write_configuration(&one, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    // Nothing changed: nothing written.
    let out = p.write_configuration(&one, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    // Edited by name, as a host does with the dock's configuration.
    let mut c = Configuration::of(p.model()).unwrap();
    c.set_sampling_rate(256.0);
    c.set_text("device_name", "DockDev").unwrap();
    let out = p.write_configuration(c.bytes(), now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    // A byte the firmware corrects is counted as stored otherwise.
    dev.corrects.push((3, 0x5A));
    let mut corrected = p.model().config.clone();
    corrected[3] ^= 0x01;
    let out = p.write_configuration(&corrected, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 5]);
    assert!(results(&events)[4].2.ends_with("other than written"));
    p.identity(now);
}

#[test]
fn a_configuration_chunk_refused_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_configuration_chunk_refused", &mut dev);
    let pattern: Vec<u8> = (0..384).map(|i| ((i * 3) & 0xFF) as u8).collect();
    dev.errors
        .push((unhex("24 01 85 01 06 80 80 00"), BAD_ARG_RESPONSE));
    let out = p.write_configuration(&pattern, now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::BadArgument]);
}

// --- The clock set before a configuration write (C ABI 31) ---------------------------------------
//
// Consensys writes a docked device's configuration as BasicDock.CallableWriteConfig does: the clock
// from the PC's time first (writeRealWorldClockFromPcTime, WRITE RTC_CFG_TIME), then the
// configuration; a clock write that fails throws, so the configuration is never written. Within
// the library's dock range every device supports it (ShimmerVerObject.isSupportedRtcConfigViaUart).

/// The RTC_CFG_TIME write's frame start: WRITE, 10 bytes (component, property and the 8 ticks),
/// MAIN_PROCESSOR, RTC_CFG_TIME.
const RTC_CFG_TIME_WRITE: &str = "24 01 0a 01 04";

#[test]
fn a_configuration_write_sets_the_clock_first_as_consensys_does() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    assert!(p.clock_with_configuration(), "on by default");
    let mut bytes = p.model().config.clone();
    bytes[150] ^= 0x10;
    let out = p.write_configuration(&bytes, time(now));
    // The clock goes first, stamped when sent: the milliseconds times 32.768, 8 bytes LSB first.
    assert_eq!(out.writes.len(), 1);
    assert!(out.writes[0].starts_with(&unhex(RTC_CFG_TIME_WRITE)));
    let ticks = (now as f64 * 32.768) as i64;
    assert_eq!(out.writes[0][5..13], ticks.to_le_bytes());
    let events = run(&mut p, &mut dev, out, &mut now);
    let kinds: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
    assert_eq!(
        kinds,
        vec![
            (WRITE, 0x01, 0x04),
            (WRITE, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
        ]
    );
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteConfiguration,
            DockOutcome::Complete,
            "the clock set to the wall clock, then 1 of 1 configuration chunk(s) written and read \
             back"
                .to_string()
        )
    );
    assert_eq!(p.model().config, bytes);
}

#[test]
fn the_clock_is_set_even_when_no_chunk_changed() {
    // Consensys writes the clock whatever the configuration holds.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let held = p.model().config.clone();
    let out = p.write_configuration(&held, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let kinds: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
    assert_eq!(kinds, vec![(WRITE, 0x01, 0x04)]);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteConfiguration,
            DockOutcome::Complete,
            "the clock set to the wall clock, then already the device's; nothing written"
                .to_string()
        )
    );
}

#[test]
fn a_clock_refused_leaves_the_configuration_unwritten() {
    // No chunk is sent once the clock fails, as Consensys does not write the configuration then;
    // what the device holds is still read back, as after a chunk refused.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let held = p.model().config.clone();
    dev.errors.push((unhex(RTC_CFG_TIME_WRITE), BAD_ARG_RESPONSE));
    let mut bytes = held.clone();
    bytes[150] ^= 0x10;
    let out = p.write_configuration(&bytes, time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let kinds: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
    assert_eq!(
        kinds,
        vec![
            (WRITE, 0x01, 0x04),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
        ]
    );
    let (request, outcome, text) = one_result(&events);
    assert_eq!(request, DockRequest::WriteConfiguration);
    assert_eq!(outcome, DockOutcome::BadArgument);
    assert!(
        text.ends_with("the clock not set, so 0 of 1 configuration chunk(s) written and read back"),
        "{}",
        text
    );
    assert_eq!(p.model().config, held);
}

#[test]
fn the_setting_is_taken_when_the_write_is_called() {
    // A write queued with the setting on sets the clock even if the setting is turned off before
    // its turn comes; one called after leaves the clock alone.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let mut first = p.model().config.clone();
    first[150] ^= 0x10;
    let mut second = first.clone();
    second[20] ^= 0x01;
    let out = p.read_battery(time(now));
    assert!(p.write_configuration(&first, time(now)).writes.is_empty());
    p.set_clock_with_configuration(false);
    assert!(!p.clock_with_configuration());
    assert!(p.write_configuration(&second, time(now)).writes.is_empty());
    let events = run(&mut p, &mut dev, out, &mut now);
    let kinds: Vec<(u8, u8, u8)> = dev.requests.iter().map(|r| (r[1], r[3], r[4])).collect();
    assert_eq!(
        kinds,
        vec![
            (READ, 0x02, 0x02),
            (WRITE, 0x01, 0x04),
            (WRITE, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (WRITE, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
            (READ, 0x01, 0x06),
        ]
    );
    let texts: Vec<String> = results(&events).into_iter().map(|r| r.2).collect();
    assert!(texts[1].starts_with("the clock set to the wall clock, then 1 of 1"), "{:?}", texts);
    assert!(texts[2].starts_with("1 of 1"), "{:?}", texts);
}

#[test]
fn a_clock_refused_before_a_configuration_write_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_configuration_clock_refused", &mut dev);
    dev.errors.push((unhex(RTC_CFG_TIME_WRITE), BAD_ARG_RESPONSE));
    let mut bytes = p.model().config.clone();
    bytes[150] ^= 0x10;
    let out = p.write_configuration(&bytes, now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::BadArgument]);
}

#[test]
fn a_configuration_write_with_the_clock_off_then_on_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_configuration_clock_off_then_on", &mut dev);
    let mut events = Vec::new();
    p.set_clock_with_configuration(false, now);
    let mut bytes = p.model().config.clone();
    bytes[150] ^= 0x10;
    let out = p.write_configuration(&bytes, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    p.set_clock_with_configuration(true, now);
    bytes[150] ^= 0x10;
    let out = p.write_configuration(&bytes, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 2]);
}

#[test]
fn expansion_board_memory_read_and_written_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_expansion_board_memory", &mut dev);
    let mut events = Vec::new();
    let out = p.read_expansion_board_memory(0, 300, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    let data: Vec<u8> = (0..200).map(|i| 255 - i as u8).collect();
    let out = p.write_expansion_board_memory(1800, &data, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    let out = p.read_expansion_board_memory(2031, 1, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 3]);
}

#[test]
fn the_bluetooth_module_version_read_is_traced() {
    // The IF820's line, then none: a module the firmware has not asked since it started.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_bt_version_read", &mut dev);
    let out = p.read_bluetooth_module_version(now);
    let mut events = run(&mut p, &mut dev, out, &mut now);
    dev.bt_version = Vec::new();
    let out = p.read_bluetooth_module_version(now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    let texts: Vec<String> = results(&events).into_iter().map(|r| r.2).collect();
    assert!(texts[0].starts_with("CYW20820") && texts[1].is_empty());
}

#[test]
fn each_error_reply_is_traced() {
    // BAD_CMD to a battery read, BAD_ARG to a clock set, BAD_CRC to a version read; the link kept.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_refused", &mut dev);
    dev.errors.push((unhex("24 03 02 02 02"), BAD_CMD_RESPONSE));
    dev.errors.push((unhex("24 01 0A 01 04"), BAD_ARG_RESPONSE));
    dev.errors.push((unhex("24 03 02 0A 03"), BAD_CRC_RESPONSE));
    let mut events = Vec::new();
    for call in 0..3 {
        let out = match call {
            0 => p.read_battery(now),
            1 => p.set_real_time_clock(now),
            _ => p.read_bluetooth_module_version(now),
        };
        events.extend(run(&mut p, &mut dev, out, &mut now));
    }
    dev.errors.clear();
    let out = p.read_battery(now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(
        outcomes(&events),
        vec![
            DockOutcome::BadCommand,
            DockOutcome::BadArgument,
            DockOutcome::BadCrc,
            DockOutcome::Complete
        ]
    );
}

#[test]
fn a_request_unanswered_is_traced() {
    // The battery read times out at 500 ms, the clock read queued behind it goes, and the battery's
    // late reply is dropped.
    let mut dev = Device::shimmer3r();
    let (mut p, now) = traced("dock_unanswered", &mut dev);
    let battery = request_frame(READ, COMPONENT_BAT, PROPERTY_BAT_VALUE, &[]);
    dev.silent.push(battery);
    let _ = p.read_battery(now);
    let _ = p.read_real_time_clock(now);
    let t = now + REPLY_TIMEOUT_MS;
    let out = p.tick(t);
    let mut events = out.events.clone();
    let late = data_response(COMPONENT_BAT, PROPERTY_BAT_VALUE, &dev.battery.clone());
    events.extend(p.receive(&late, t + 5).events);
    let mut t = t + 5;
    let rest = DockOutput {
        writes: out.writes,
        ..Default::default()
    };
    events.extend(run(&mut p, &mut dev, rest, &mut t));
    assert_eq!(
        outcomes(&events),
        vec![DockOutcome::Unanswered, DockOutcome::Complete]
    );
}

#[test]
fn a_damaged_reply_is_traced() {
    // A reply whose CRC fails ends the read at once; a damaged frame before the reply in the same
    // bytes is dropped, and the reply taken.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_reply_damaged", &mut dev);
    dev.damaged.push(unhex("24 03 02 02 02"));
    let out = p.read_battery(now);
    let mut events = run(&mut p, &mut dev, out, &mut now);
    dev.damaged.clear();
    let out = p.read_battery(now);
    let mut bytes = short_reply(ACK_RESPONSE);
    bytes[3] ^= 0xFF;
    bytes.extend(dev.answer(&out.writes[0]));
    events.extend(p.receive(&bytes, now + 3).events);
    assert_eq!(
        outcomes(&events),
        vec![DockOutcome::DamagedReply, DockOutcome::Complete]
    );
}

#[test]
fn a_malformed_reply_is_traced() {
    // A battery of two bytes, and memory of another length than asked.
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_reply_malformed", &mut dev);
    dev.battery = unhex("00 0A");
    let out = p.read_battery(now);
    let mut events = run(&mut p, &mut dev, out, &mut now);
    let _ = p.read_expansion_board_memory(10, 4, now);
    let short = data_response(COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM, &[1, 2]);
    events.extend(p.receive(&short, now + 3).events);
    assert_eq!(
        outcomes(&events),
        vec![DockOutcome::MalformedReply, DockOutcome::MalformedReply]
    );
}

#[test]
fn a_lost_link_is_traced() {
    // Two reads waiting and a factory test behind them end with the link; after it, nothing.
    let mut dev = Device::shimmer3r();
    let (mut p, now) = traced("dock_link_lost", &mut dev);
    let _ = p.read_battery(now);
    let _ = p.read_real_time_clock(now);
    let _ = p.start_factory_test(1, now);
    let out = p.link_lost("the port closed", now + 10);
    assert_eq!(
        outcomes(&out.events),
        vec![DockOutcome::Unfinished, DockOutcome::Unfinished]
    );
    assert!(p.read_battery(now + 20).is_empty());
    assert!(p.receive(&short_reply(ACK_RESPONSE), now + 20).is_empty());
    assert!(p.tick(now + 5000).is_empty());
    assert_eq!(p.connect(now + 30).events.len(), 1);
}

#[test]
fn the_factory_test_report_is_traced() {
    // A docked Shimmer3's chips suite, with a battery read made while it runs, sent at its end.
    let report = docked_report();
    let (head, tail) = report.split_at(report.find("I2C").unwrap());
    let mut dev = Device::shimmer3();
    let (mut p, now) = traced("dock_factory_test", &mut dev);
    let _ = p.start_factory_test(2, now);
    let mut first = short_reply(ACK_RESPONSE);
    first.extend_from_slice(head.as_bytes());
    let _ = p.receive(&first, now + 5);
    assert!(p.read_battery(now + 6).is_empty());
    let done = p.receive(tail.as_bytes(), now + 3000);
    assert_eq!(
        factory_results(&done.events)[0].verdict,
        FactoryTestVerdict::Pass
    );
    let mut t = now + 3000;
    let events = run(&mut p, &mut dev, done, &mut t);
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete]);
}

#[test]
fn a_factory_test_refused_or_unanswered_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_factory_test_refused_and_unanswered", &mut dev);
    dev.errors.push((unhex("24 01 02 0B"), BAD_CMD_RESPONSE));
    let out = p.start_factory_test(1, now);
    let mut events = run(&mut p, &mut dev, out, &mut now);
    dev.errors.clear();
    dev.silent.push(unhex("24 01 02 0B"));
    let out = p.start_factory_test(2, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    let reports = factory_results(&events);
    assert_eq!(
        reports.iter().map(|r| r.outcome).collect::<Vec<_>>(),
        vec![FactoryTestOutcome::Refused, FactoryTestOutcome::Unanswered]
    );
}

#[test]
fn replies_cut_anywhere_are_traced() {
    // Every reply a byte at a time: the connection, the battery, the module's version and the name
    // record; then the factory test's ACK and report in 7-byte reads.
    let mut dev = Device::shimmer3r();
    dev.cut = 1;
    dev.report = shimmer3r_chips_report().into_bytes();
    let mut p = TracedDock::new("dock_replies_cut");
    let mut now = START_MS;
    let out = p.connect(now);
    let mut events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.state(), State::Ready);
    for call in 0..3 {
        let out = match call {
            0 => p.read_battery(now),
            1 => p.read_bluetooth_module_version(now),
            _ => p.read_expansion_board_memory(1936, 80, now),
        };
        events.extend(run(&mut p, &mut dev, out, &mut now));
    }
    dev.cut = 7;
    let out = p.start_factory_test(2, now);
    events.extend(run(&mut p, &mut dev, out, &mut now));
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 3]);
    assert!(factory_results(&events)[0].complete());
}

#[test]
fn a_call_before_the_device_is_identified_is_traced() {
    let mut p = TracedDock::new("dock_call_before_ready");
    let out = p.read_battery(START_MS);
    assert_eq!(p.state(), State::Failed);
    assert!(out.writes.is_empty());
}

#[test]
fn memory_outside_the_eeprom_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, now) = traced("dock_memory_out_of_range", &mut dev);
    let out = p.read_expansion_board_memory(2000, 64, now);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn a_suite_the_firmware_does_not_run_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, now) = traced("dock_suite_not_run", &mut dev);
    let out = p.start_factory_test(4, now);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn a_configuration_of_another_length_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, now) = traced("dock_configuration_wrong_length", &mut dev);
    let out = p.write_configuration(&[0; 100], now);
    assert!(out.writes.is_empty());
    assert_eq!(p.state(), State::Failed);
}

#[test]
fn the_names_over_the_dock_are_traced() {
    // The record read from the expansion board's memory, each name checked as typed, a record
    // built and written there, and read back; a name the device would not take builds none; a
    // blank record is not valid.
    let mut dev = Device::shimmer3r();
    let stock = names::stock_names(SHIMMER_3R);
    dev.eeprom[1936..2016].copy_from_slice(&name_record(&stock, SHIMMER_3R));
    let (mut p, mut now) = traced("dock_names", &mut dev);
    assert_eq!(p.names_unsupported(now), None);
    let read = |p: &mut TracedDock, dev: &mut Device, now: &mut u64| {
        let out = p.read_expansion_board_memory(1936, 80, *now);
        let events = run(p, dev, out, now);
        match &events[0] {
            DockEvent::ExpansionBoardMemory { bytes, .. } => bytes.clone(),
            other => panic!("{:?}", other),
        }
    };
    let record = read(&mut p, &mut dev, &mut now);
    assert!(p.read_names(&record, now).valid);
    let typed = acme();
    for field in NameField::ALL {
        p.name_check(field, typed.get(field), now);
    }
    p.name_check(NameField::BtClassic, "A,B", now);
    let built = p.build_names(&typed, now).expect("a record");
    let out = p.write_expansion_board_memory(1936, &built, now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete]);
    let back = read(&mut p, &mut dev, &mut now);
    assert_eq!(back, built);
    assert_eq!(p.read_names(&back, now).names, typed);
    let mut refused = acme();
    refused.ble = "AcmeBLEtoolong".into();
    assert_eq!(p.build_names(&refused, now), None);
    assert!(!p.read_names(&[0xFF; 80], now).valid);
}

#[test]
fn what_each_capture_app_does_over_usb_is_traced() {
    // The recorded sensor's USB connection answers from this trace (bindings/CAPTURE.md), in the
    // order every app's check drives it: connect; the battery; the clock read, set and read back;
    // the Bluetooth module; a configuration edited (pressure on, the gyro's range) and written;
    // the names read, the Acme names written and read back, the stock names restored and read
    // back; the chips suite; and the port closed.
    let mut dev = Device::shimmer3r();
    let stock = names::stock_names(SHIMMER_3R);
    dev.eeprom[1936..2016].copy_from_slice(&name_record(&stock, SHIMMER_3R));
    dev.report = shimmer3r_chips_report().into_bytes();
    let (mut p, mut now) = traced("dock_capture_view", &mut dev);
    let mut events = Vec::new();
    let mut step = |p: &mut TracedDock, dev: &mut Device, out: DockOutput, now: &mut u64| {
        events.extend(run(p, dev, out, now));
        *now += 100;
    };
    let out = p.read_battery(now);
    step(&mut p, &mut dev, out, &mut now);
    let out = p.read_real_time_clock(now);
    step(&mut p, &mut dev, out, &mut now);
    let out = p.set_real_time_clock(now);
    step(&mut p, &mut dev, out, &mut now);
    let out = p.read_real_time_clock(now);
    step(&mut p, &mut dev, out, &mut now);
    let out = p.read_bluetooth_module_version(now);
    step(&mut p, &mut dev, out, &mut now);
    let mut c = Configuration::of(p.model()).unwrap();
    c.set_sensor_enabled("pressure", true).unwrap();
    c.set("gyro_range", 2).unwrap();
    let out = p.write_configuration(c.bytes(), now);
    step(&mut p, &mut dev, out, &mut now);
    for names in [Some(acme()), Some(stock), None] {
        let out = p.read_expansion_board_memory(1936, 80, now);
        step(&mut p, &mut dev, out, &mut now);
        if let Some(names) = names {
            let record = name_record(&names, SHIMMER_3R);
            let out = p.write_expansion_board_memory(1936, &record, now);
            step(&mut p, &mut dev, out, &mut now);
        }
    }
    let out = p.start_factory_test(2, now);
    step(&mut p, &mut dev, out, &mut now);
    let out = p.link_lost("the port was closed", now);
    step(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete; 11]);
    assert!(factory_results(&events)[0].complete());
}

// --- The clock set time, the board's identity, the bootloader ------------------------------------

/// readRealWorldClockConfigTime's frame, and its 8 bytes converted as the clock's are: the time the
/// clock was last set to, kept for `clock_set_time` and given in the result.
#[test]
fn the_clock_set_time_is_read_as_the_java_driver_reads_it() {
    for dev in [Device::shimmer3r(), Device::shimmer3()] {
        let mut dev = dev;
        let (mut p, mut now, _) = connected(&mut dev);
        assert_eq!(p.clock_set_time(), None);
        let out = p.read_clock_set_time(time(now));
        assert_eq!(out.writes, vec![unhex("24 03 02 01 04 5D 45")]);
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(
            one_result(&events),
            (
                DockRequest::ReadClockSetTime,
                DockOutcome::Complete,
                "1790950000000 ms since 1970".to_string()
            )
        );
        assert_eq!(p.clock_set_time(), Some(1790950000000));
        assert!(
            !events.iter().any(|e| matches!(e, DockEvent::RealTimeClock(_))),
            "not the clock itself: {:?}",
            events
        );
    }
}

/// A short reply is malformed, as the Java driver's MESSAGE_CONTENTS error has it.
#[test]
fn a_clock_set_time_shorter_than_8_bytes_is_malformed() {
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);
    p.read_clock_set_time(time(now));
    let reply = data_response(COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME, &[1, 2, 3]);
    let out = p.receive(&reply, time(now + 5));
    let (request, outcome, _) = one_result(&out.events);
    assert_eq!(request, DockRequest::ReadClockSetTime);
    assert_eq!(outcome, DockOutcome::MalformedReply);
    assert_eq!(p.clock_set_time(), None);
}

/// writeDaughterCardId's frame, `[length][offset][bytes]`, then the identity page read back as
/// `connect` reads it, and the board it names taken into the model.
#[test]
fn the_expansion_board_identity_is_written_then_read_back() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    // A GSR+ board, SR48-9-2.
    let out = p.write_expansion_board_id(0, &[0x30, 0x09, 0x02], time(now));
    assert_eq!(out.writes, vec![unhex("24 01 07 03 02 03 00 30 09 02 30 1C")]);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        dev.requests,
        vec![
            unhex("24 01 07 03 02 03 00 30 09 02 30 1C"),
            unhex("24 03 04 03 02 10 00 F9 D4"),
        ]
    );
    assert_eq!(dev.card_id[..3], [0x30, 0x09, 0x02]);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteExpansionBoardId,
            DockOutcome::Complete,
            "3 byte(s) written at offset 0; the board reads back as SR48-9.2".to_string()
        )
    );
    assert_eq!(p.model().expansion_board, [0x30, 0x09, 0x02]);
}

/// Refused (BAD_ARG): the result says so, and nothing is read back.
#[test]
fn an_identity_write_refused_reads_nothing_back() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let board = p.model().expansion_board;
    dev.errors.push((unhex("24 01 07 03 02"), BAD_ARG_RESPONSE));
    let out = p.write_expansion_board_id(0, &[0x30, 0x09, 0x02], time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.requests.len(), 1);
    let (request, outcome, text) = one_result(&events);
    assert_eq!(request, DockRequest::WriteExpansionBoardId);
    assert_eq!(outcome, DockOutcome::BadArgument);
    assert!(text.starts_with("expansion board identity write: WRITE DAUGHTER_CARD CARD_ID@0: refused (BAD_ARG)"), "{}", text);
    assert_eq!(p.model().expansion_board, board);
}

/// The page is 16 bytes: a range past it, which the firmware would write into the memory after
/// it, or of no bytes, fails the protocol and is not sent.
#[test]
fn an_identity_write_outside_the_page_fails_and_sends_nothing() {
    for (offset, bytes, why) in [
        (14u8, vec![1, 2, 3], "write_expansion_board_id() given 3 byte(s) at offset 14; the identity page is offsets 0 to 15"),
        (0, vec![], "write_expansion_board_id() given 0 byte(s) at offset 0; the identity page is offsets 0 to 15"),
    ] {
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        let out = p.write_expansion_board_id(offset, &bytes, time(now));
        assert!(out.writes.is_empty());
        assert_eq!(errors(&out.events), [why.to_string()]);
        assert_eq!(p.state(), State::Failed);
    }
}

/// The board programmed as Consensys's factory build programs it (DockManager.writeExpansionBoardId,
/// then CommsProtocolWiredShimmerViaDock.writeDaughterCardId): the whole 16-byte page at offset 0,
/// `[id, revision, special revision, 0xFF × 13]` (ExpansionBoardDetails.generateExpBrdIdArray),
/// then read back and taken into the model.
#[test]
fn a_board_is_programmed_as_consensys_programs_it() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let mut page = vec![47, 8, 1];
    page.extend_from_slice(&[0xFF; 13]);
    let mut payload = vec![16, 0];
    payload.extend_from_slice(&page);
    let write = request_frame(WRITE, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID, &payload);
    let out = p.write_expansion_board([47, 8, 1], time(now));
    assert_eq!(out.writes, vec![write.clone()]);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.requests, vec![write, unhex("24 03 04 03 02 10 00 F9 D4")]);
    assert_eq!(dev.card_id, page);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteExpansionBoardId,
            DockOutcome::Complete,
            "16 byte(s) written at offset 0; the board reads back as SR47-8.1".to_string()
        )
    );
    assert_eq!(p.model().expansion_board, [47, 8, 1]);
}

/// A write acknowledged but not made (the EEPROM write failed): the read-back says so, its outcome
/// is not Complete, and the model holds what the device holds.
#[test]
fn an_identity_write_that_does_not_read_back_is_not_complete() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let board = p.model().expansion_board;
    dev.card_id_kept = true;
    let out = p.write_expansion_board([47, 8, 1], time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.requests.len(), 2);
    assert_eq!(
        one_result(&events),
        (
            DockRequest::WriteExpansionBoardId,
            DockOutcome::MalformedReply,
            format!(
                "expansion board identity write: did not read back: wrote SR47-8-1, read SR{}-{}-{}",
                board[0], board[1], board[2]
            )
        )
    );
    assert_eq!(p.model().expansion_board, board);
    // So does a write of bytes at an offset, which names no board.
    let out = p.write_expansion_board_id(1, &[9, 9], time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        one_result(&events).2,
        "expansion board identity write: did not read back: 2 byte(s) written at offset 1 read \
         back as others"
    );
}

/// Traced: the board programmed and read back; a write that does not read back
/// (MALFORMED_REPLY); and an ID of 0 refused unsent (BAD_ARG).
#[test]
fn the_board_programmed_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_expansion_board_written", &mut dev);
    let out = p.write_expansion_board([47, 8, 1], now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::Complete);
    dev.card_id_kept = true;
    let out = p.write_expansion_board([48, 8, 3], now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::MalformedReply);
    let out = p.write_expansion_board([0, 0, 0], now);
    assert!(out.writes.is_empty());
    assert_eq!(one_result(&out.events).1, DockOutcome::BadArgument);
    p.identity(now);
    assert_eq!(p.model().expansion_board, [47, 8, 1]);
}

/// An ID of 0 or 255, the "no board" patterns, is refused at once with BAD_ARG's outcome, and
/// nothing is sent.
#[test]
fn a_no_board_id_is_refused_and_nothing_is_sent() {
    for board in [[0, 0, 0], [255, 1, 0]] {
        let mut dev = Device::shimmer3r();
        let (mut p, now, _) = connected(&mut dev);
        let out = p.write_expansion_board(board, time(now));
        assert!(out.writes.is_empty());
        assert_eq!(
            one_result(&out.events),
            (
                DockRequest::WriteExpansionBoardId,
                DockOutcome::BadArgument,
                format!(
                    "expansion board identity write: not sent; SR board id must be an integer \
                     1..254 (got {}); 0 and 255 mean \"no board\".",
                    board[0]
                )
            )
        );
        assert_eq!(p.state(), State::Ready);
    }
}

/// writeJumpToBootloaderMode's frame, the seconds as its one byte; 0 cancels.
#[test]
fn a_shimmer3r_is_sent_into_its_bootloader_as_the_java_driver_sends_it() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.enter_bootloader(10, time(now));
    assert_eq!(out.writes, vec![unhex("24 01 03 01 09 0A 7C A0")]);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.bootloader, Some(10));
    assert_eq!(
        one_result(&events),
        (
            DockRequest::EnterBootloader,
            DockOutcome::Complete,
            "armed; the device reboots into its bootloader in 10 s".to_string()
        )
    );
    let out = p.enter_bootloader(0, time(now));
    assert_eq!(out.writes, vec![unhex("24 01 03 01 09 00 36 01")]);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(dev.bootloader, Some(0));
    assert_eq!(
        one_result(&events).2,
        "cancelled; the device stays in its application"
    );
}

/// Only a Shimmer3R from LogAndStream v1.00.027 has it; a Shimmer3, and an earlier Shimmer3R,
/// answer BAD_CMD, so it is not sent and the result says so with that outcome.
#[test]
fn the_bootloader_entry_is_not_sent_where_the_firmware_has_none() {
    let mut dev = Device::shimmer3();
    let (mut p, _, _) = connected(&mut dev);
    let out = p.enter_bootloader(10, time(START_MS + 1000));
    assert!(out.writes.is_empty());
    assert_eq!(
        one_result(&out.events),
        (
            DockRequest::EnterBootloader,
            DockOutcome::BadCommand,
            "bootloader entry: not sent; a Shimmer3 has no bootloader entry over the dock"
                .to_string()
        )
    );
    assert_eq!(p.state(), State::Ready);

    for (version, sent) in [((1, 0, 26), false), ((1, 0, 27), true)] {
        let mut unit = recorded(SHIMMER3R_SESSION);
        unit.firmware = version;
        let mut dev = Device::of(&unit);
        let (mut p, now, _) = connected(&mut dev);
        let out = p.enter_bootloader(10, time(now));
        assert_eq!(out.writes.len(), usize::from(sent), "{:?}", version);
        if !sent {
            assert_eq!(
                one_result(&out.events).2,
                "bootloader entry: not sent; LogAndStream v1.00.026 has no bootloader entry over \
                 the dock; it came with v1.00.027"
            );
        }
    }
}

/// Traced: the clock set time read and kept, the board's identity written and read back (the
/// device then names the new board), and the bootloader armed and cancelled on a Shimmer3R.
#[test]
fn the_clock_set_time_the_board_identity_and_the_bootloader_are_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced(
        "dock_clock_set_time_board_identity_and_bootloader",
        &mut dev,
    );
    assert_eq!(p.clock_set_time(now), None);
    let out = p.read_clock_set_time(now);
    run(&mut p, &mut dev, out, &mut now);
    assert_eq!(p.clock_set_time(now), Some(1790950000000));
    let out = p.write_expansion_board_id(0, &[0x30, 0x09, 0x02], now);
    run(&mut p, &mut dev, out, &mut now);
    p.identity(now);
    assert_eq!(p.model().expansion_board, [0x30, 0x09, 0x02]);
    for seconds in [10, 0] {
        let out = p.enter_bootloader(seconds, now);
        run(&mut p, &mut dev, out, &mut now);
        assert_eq!(dev.bootloader, Some(seconds));
    }
}

/// Traced: a Shimmer3 is not sent the bootloader entry, and its result says so with BAD_CMD.
#[test]
fn the_bootloader_entry_refused_on_a_shimmer3_is_traced() {
    let mut dev = Device::shimmer3();
    let (mut p, now) = traced("dock_bootloader_entry_refused_on_a_shimmer3", &mut dev);
    let out = p.enter_bootloader(10, now);
    assert!(out.writes.is_empty());
    assert_eq!(one_result(&out.events).1, DockOutcome::BadCommand);
    assert_eq!(p.state(), State::Ready);
}

// --- The calibration image in RAM (C ABI 48, DEV-1827) ----------------------------------------
//
// log-and-stream-common's UART_PROP_CALIB_DUMP (DEV-1826): the flag that says undocking writes the
// image in RAM over the card's calibration file, the count of changes to the image, the image in
// pages, and the clear. The Java driver has no such property, so the reference is the firmware:
// `Comms/shimmer_dock_usart.c` and `docs/SHIMMER3_DOCK_PROTOCOL.md` §4.5, whose frames, CRCs
// included, are the ones below. No unit has run it yet: the device is scripted after the handler.

/// Every CALIBRATION_DUMP: the flags, the count and the bytes.
fn calibration_dumps(events: &[DockEvent]) -> Vec<(u8, u8, Vec<u8>)> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::CalibrationDump {
                flags,
                count,
                bytes,
            } => Some((*flags, *count, bytes.clone())),
            _ => None,
        })
        .collect()
}

/// The offset and length of every CALIB_DUMP read the device received, in order.
fn calibration_reads(dev: &Device) -> Vec<(usize, usize)> {
    dev.requests
        .iter()
        .filter(|f| f[1] == READ && f[3] == COMPONENT_MAIN_PROCESSOR && f[4] == PROPERTY_CALIB_DUMP)
        .map(|f| (u16::from_le_bytes([f[6], f[7]]) as usize, f[5] as usize))
        .collect()
}

/// The pages of an image of `length` bytes, as the library asks for them: 128 from offset 0, then
/// the rest.
fn pages(length: usize) -> Vec<(usize, usize)> {
    let mut pages = vec![(0, 128)];
    pages.extend(
        (128..length)
            .step_by(128)
            .map(|at| (at, 128.min(length - at))),
    );
    pages
}

fn discarded(events: &[DockEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            DockEvent::Discarded(why) => Some(why.clone()),
            _ => None,
        })
        .collect()
}

const FLAG_CLEAR_7: &str =
    "the flag is clear: undocking loads the card's calibration file (change count 7)";

/// The frames §4.5 gives: the library writes the documented requests, and reads the documented
/// replies, the flag clear with count 7 and set with count 9, the clear's ACK, and older
/// firmware's BAD_CMD.
#[test]
fn the_calibration_requests_and_replies_are_the_documented_frames() {
    let mut dev = Device::shimmer3r();
    let (mut p, now, _) = connected(&mut dev);

    let out = p.read_calibration_flags(time(now));
    assert_eq!(out.writes, vec![unhex("24 03 05 01 0D 00 00 00 57 42")]);
    let out = p.receive(&unhex("24 02 04 01 0D 00 07 01 26"), time(now + 5));
    assert_eq!(calibration_dumps(&out.events), vec![(0, 7, Vec::new())]);
    assert_eq!(
        one_result(&out.events),
        (
            DockRequest::ReadCalibrationFlags,
            DockOutcome::Complete,
            FLAG_CLEAR_7.to_string()
        )
    );

    p.read_calibration_flags(time(now + 10));
    let out = p.receive(&unhex("24 02 04 01 0D 01 09 3E 32"), time(now + 15));
    assert_eq!(calibration_dumps(&out.events), vec![(1, 9, Vec::new())]);
    assert_eq!(
        one_result(&out.events).2,
        "the flag is set: undocking writes the calibration image in RAM over the card's \
         calibration file (change count 9)"
    );

    let out = p.read_calibration_dump(time(now + 20));
    assert_eq!(out.writes, vec![unhex("24 03 05 01 0D 80 00 00 0D 79")]);
    // A fresh image (ShimCalib_init): its length, 8, is the version header alone.
    let mut page = unhex("00 07  08 00  0A 00 03 00 01 00 01 20");
    page.resize(2 + 128, 0);
    let out = p.receive(
        &data_response(COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP, &page),
        time(now + 25),
    );
    assert!(out.writes.is_empty(), "one page holds it: {:?}", out.writes);
    assert_eq!(
        calibration_dumps(&out.events),
        vec![(0, 7, page[2..12].to_vec())]
    );
    assert_eq!(
        one_result(&out.events).2,
        format!(
            "10 byte(s) of the calibration image in RAM read; {}",
            FLAG_CLEAR_7
        )
    );

    let out = p.clear_calibration_flag(time(now + 30));
    assert_eq!(out.writes, vec![unhex("24 01 03 01 0D 00 F2 CD")]);
    let out = p.receive(&unhex("24 FF D9 B2"), time(now + 35));
    assert_eq!(
        one_result(&out.events),
        (
            DockRequest::ClearCalibrationFlag,
            DockOutcome::Complete,
            "cleared: at undock the unit loads the card's calibration file".to_string()
        )
    );

    p.read_calibration_flags(time(now + 40));
    let out = p.receive(&unhex("24 FC BA 82"), time(now + 45));
    let (request, outcome, text) = one_result(&out.events);
    assert_eq!(
        (request, outcome),
        (DockRequest::ReadCalibrationFlags, DockOutcome::BadCommand)
    );
    assert!(text.contains("not supported"), "{}", text);
    assert!(errors(&out.events).is_empty());
    assert_eq!(p.state(), State::Ready);
}

/// The image is read in pages of 128 from offset 0 for as long as its first two bytes say, and
/// given whole, as the card's file holds it: each recorded unit's own dump, and an image that
/// fills the unit's 1024 bytes, whose last page ends at the firmware's bound.
#[test]
fn the_calibration_image_is_read_in_pages_for_as_long_as_its_length_says() {
    let mut full = vec![0x5A; CALIBRATION_RAM_SIZE];
    full[..2].copy_from_slice(&(CALIBRATION_RAM_SIZE as u16 - 2).to_le_bytes());
    for (unit, image) in [
        (recorded(SHIMMER3R_SESSION), None),
        (recorded(SHIMMER3_SESSION), None),
        (recorded(SHIMMER3R_SESSION), Some(full)),
    ] {
        let mut dev = Device::of(&unit);
        if let Some(image) = &image {
            dev.calibration = Some(CalibrationRam::of(image));
        }
        let dump = image.unwrap_or_else(|| unit.calibration_dump.clone());
        assert!(dump.len() > 128, "more than one page: {}", dump.len());
        let (mut p, mut now, _) = connected(&mut dev);
        let out = p.read_calibration_dump(time(now));
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(calibration_reads(&dev), pages(dump.len()));
        assert_eq!(calibration_dumps(&events), vec![(0, 7, dump.clone())]);
        assert_eq!(
            one_result(&events),
            (
                DockRequest::ReadCalibrationDump,
                DockOutcome::Complete,
                format!(
                    "{} byte(s) of the calibration image in RAM read; {}",
                    dump.len(),
                    FLAG_CLEAR_7
                )
            )
        );
    }
}

/// A calibration written over Bluetooth between two pages moves the count: the image is read
/// again from offset 0, and the result is the image after the write, the flag set.
#[test]
fn an_image_written_over_bluetooth_between_its_pages_is_read_again() {
    let mut dev = Device::shimmer3r();
    let length = recorded(SHIMMER3R_SESSION).calibration_dump.len();
    dev.calibration.as_mut().unwrap().written_before = vec![256];
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_calibration_dump(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let mut asked = pages(length)[..3].to_vec();
    asked.extend(pages(length));
    assert_eq!(calibration_reads(&dev), asked);
    assert_eq!(
        discarded(&events),
        vec![
            "the calibration image changed while it was read (its change count went from 7 to 8 \
             at offset 256); reading it again"
                .to_string()
        ]
    );
    let ram = dev.calibration.as_ref().unwrap();
    assert_eq!(
        calibration_dumps(&events),
        vec![(CALIBRATION_RAM_NEWER, 8, ram.image[..length].to_vec())]
    );
    let (request, outcome, text) = one_result(&events);
    assert_eq!(
        (request, outcome),
        (DockRequest::ReadCalibrationDump, DockOutcome::Complete)
    );
    assert!(text.contains("the flag is set"), "{}", text);
}

/// On USB-C a Bluetooth write leaves the flag clear, and only the count shows it: the image is
/// still read again from offset 0, and the result has the image after the write, the flag clear.
#[test]
fn an_image_written_over_bluetooth_on_usb_c_is_read_again_though_the_flag_stays_clear() {
    let mut dev = Device::shimmer3r();
    let length = recorded(SHIMMER3R_SESSION).calibration_dump.len();
    let ram = dev.calibration.as_mut().unwrap();
    ram.on_usb_c = true;
    ram.written_before = vec![256];
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_calibration_dump(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    let mut asked = pages(length)[..3].to_vec();
    asked.extend(pages(length));
    assert_eq!(calibration_reads(&dev), asked);
    assert_eq!(discarded(&events).len(), 1);
    let ram = dev.calibration.as_ref().unwrap();
    assert_eq!(
        calibration_dumps(&events),
        vec![(0, 8, ram.image[..length].to_vec())]
    );
    let (_, outcome, text) = one_result(&events);
    assert_eq!(outcome, DockOutcome::Complete);
    // It says what undocking does, and not that the file the host reads is up to date.
    assert!(
        text.ends_with(
            "the flag is clear: undocking loads the card's calibration file (change count 8)"
        ),
        "{}",
        text
    );
}

/// An image that changes during every read is given up after `CALIBRATION_DUMP_READS` reads:
/// CHANGED_DURING_READ, and no image.
#[test]
fn an_image_that_changes_during_every_read_ends_changed_during_read() {
    let mut dev = Device::shimmer3r();
    dev.calibration.as_mut().unwrap().written_before = vec![128; CALIBRATION_DUMP_READS as usize];
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_calibration_dump(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        calibration_reads(&dev),
        [(0, 128), (128, 128)].repeat(CALIBRATION_DUMP_READS as usize)
    );
    assert_eq!(
        discarded(&events).len(),
        CALIBRATION_DUMP_READS as usize - 1
    );
    assert!(calibration_dumps(&events).is_empty());
    assert_eq!(
        one_result(&events),
        (
            DockRequest::ReadCalibrationDump,
            DockOutcome::ChangedDuringRead,
            "calibration dump read: the image changed while it was read, each of 3 times (its \
             change count moved between its pages)"
                .to_string()
        )
    );
    assert_eq!(p.state(), State::Ready);
}

/// A length past the unit's 1024 bytes, as an erased image's 0xFFFF reads, cannot be read: the
/// read ends MALFORMED_REPLY after its first page. A reply of another length than asked is
/// malformed too.
#[test]
fn a_calibration_reply_that_cannot_hold_the_image_is_malformed() {
    let mut dev = Device::shimmer3r();
    dev.calibration.as_mut().unwrap().image[..2].copy_from_slice(&[0xFF, 0xFF]);
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_calibration_dump(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(calibration_reads(&dev), vec![(0, 128)]);
    assert!(calibration_dumps(&events).is_empty());
    assert_eq!(
        one_result(&events),
        (
            DockRequest::ReadCalibrationDump,
            DockOutcome::MalformedReply,
            "calibration dump read: the reply to READ MAIN_PROCESSOR CALIB_DUMP 128@0: the \
             image's length reads 65537 byte(s), more than the 1024 the unit holds"
                .to_string()
        )
    );

    p.read_calibration_flags(time(now));
    let out = p.receive(
        &data_response(COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP, &[0x01]),
        time(now + 5),
    );
    let (_, outcome, text) = one_result(&out.events);
    assert_eq!(outcome, DockOutcome::MalformedReply);
    assert!(
        text.ends_with("1 byte(s); the flags, the change count and 0 byte(s) were asked for"),
        "{}",
        text
    );
    assert!(calibration_dumps(&out.events).is_empty());
}

/// Firmware before DEV-1826 answers each with BAD_CMD: not supported, said so, and nothing else
/// changes. The protocol stays READY and the next call goes.
#[test]
fn firmware_without_the_property_is_not_supported_rather_than_failed() {
    for dev in [Device::shimmer3r(), Device::shimmer3()] {
        let mut dev = dev;
        dev.calibration = None;
        let (mut p, mut now, _) = connected(&mut dev);
        let mut out = p.read_calibration_flags(time(now));
        let more = p.read_calibration_dump(time(now));
        out.events.extend(more.events);
        let more = p.clear_calibration_flag(time(now));
        out.events.extend(more.events);
        let more = p.read_battery(time(now));
        out.events.extend(more.events);
        let events = run(&mut p, &mut dev, out, &mut now);
        let all = results(&events);
        let what = [
            (DockRequest::ReadCalibrationFlags, "calibration flags read"),
            (DockRequest::ReadCalibrationDump, "calibration dump read"),
            (DockRequest::ClearCalibrationFlag, "calibration flag clear"),
        ];
        for (i, (request, what)) in what.into_iter().enumerate() {
            assert_eq!(
                all[i],
                (
                    request,
                    DockOutcome::BadCommand,
                    format!(
                        "{}: not supported; this firmware answers BAD_CMD, so it cannot say \
                         whether undocking will write its calibration over the card's file",
                        what
                    )
                )
            );
        }
        assert_eq!(all[3].1, DockOutcome::Complete, "the battery after them");
        assert!(errors(&events).is_empty());
        assert!(calibration_dumps(&events).is_empty());
        assert_eq!(p.state(), State::Ready);
    }
}

/// The flag set by a calibration written over Bluetooth, read, then cleared: the flags read
/// again say clear, the count where it was. The SET is the one byte 0, LEN 3.
#[test]
fn the_flag_cleared_reads_clear_with_the_count_unchanged() {
    let mut dev = Device::shimmer3();
    dev.calibration.as_mut().unwrap().written_over_bluetooth();
    let (mut p, mut now, _) = connected(&mut dev);
    let out = p.read_calibration_flags(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(
        calibration_dumps(&events),
        vec![(CALIBRATION_RAM_NEWER, 8, Vec::new())]
    );
    let out = p.clear_calibration_flag(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(one_result(&events).1, DockOutcome::Complete);
    assert_eq!(dev.calibration.as_ref().unwrap().flags, 0);
    let out = p.read_calibration_flags(time(now));
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(calibration_dumps(&events), vec![(0, 8, Vec::new())]);
}

/// A docked Shimmer3R's flow, as `bindings/HOST.md` gives it: the flags (clear), the image read
/// with a calibration written over Bluetooth landing between its pages, the flags (set), the
/// clear, and the flags again.
#[test]
fn a_shimmer3rs_calibration_image_read_and_its_flag_cleared_are_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_calibration_dump_shimmer3r", &mut dev);
    let out = p.read_calibration_flags(now);
    run(&mut p, &mut dev, out, &mut now);
    dev.calibration.as_mut().unwrap().written_before = vec![256];
    let out = p.read_calibration_dump(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(discarded(&events).len(), 1);
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete]);
    let out = p.read_calibration_flags(now);
    run(&mut p, &mut dev, out, &mut now);
    let out = p.clear_calibration_flag(now);
    run(&mut p, &mut dev, out, &mut now);
    let out = p.read_calibration_flags(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(calibration_dumps(&events), vec![(0, 8, Vec::new())]);
}

/// A docked Shimmer3's: the flags, the image and the clear.
#[test]
fn a_docked_shimmer3s_calibration_image_is_traced() {
    let mut dev = Device::shimmer3();
    let (mut p, mut now) = traced("dock_calibration_dump_shimmer3", &mut dev);
    for call in [
        TracedDock::read_calibration_flags,
        TracedDock::read_calibration_dump,
        TracedDock::clear_calibration_flag,
    ] {
        let out = call(&mut p, now);
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(outcomes(&events), vec![DockOutcome::Complete]);
    }
}

/// Firmware before DEV-1826: each answered BAD_CMD, not supported, and a battery read after them.
#[test]
fn the_calibration_requests_not_supported_are_traced() {
    let mut dev = Device::shimmer3();
    dev.calibration = None;
    let (mut p, mut now) = traced("dock_calibration_dump_not_supported", &mut dev);
    for call in [
        TracedDock::read_calibration_flags,
        TracedDock::read_calibration_dump,
        TracedDock::clear_calibration_flag,
    ] {
        let out = call(&mut p, now);
        let events = run(&mut p, &mut dev, out, &mut now);
        assert_eq!(outcomes(&events), vec![DockOutcome::BadCommand]);
    }
    let out = p.read_battery(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::Complete]);
}

/// An image that changes during each of its three reads, then one whose length reads past the
/// unit's RAM.
#[test]
fn a_calibration_image_changing_or_too_long_is_traced() {
    let mut dev = Device::shimmer3r();
    let (mut p, mut now) = traced("dock_calibration_dump_changed_or_too_long", &mut dev);
    dev.calibration.as_mut().unwrap().written_before = vec![128; CALIBRATION_DUMP_READS as usize];
    let out = p.read_calibration_dump(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::ChangedDuringRead]);
    dev.calibration.as_mut().unwrap().image[..2].copy_from_slice(&[0xFF, 0xFF]);
    let out = p.read_calibration_dump(now);
    let events = run(&mut p, &mut dev, out, &mut now);
    assert_eq!(outcomes(&events), vec![DockOutcome::MalformedReply]);
}
