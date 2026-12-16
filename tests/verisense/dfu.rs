//! A Verisense's firmware update (DEV-1381): the package the library will send (application-only,
//! and nothing else: the brick rule in verisense-firmware's docs/VERISENSE_DFU_AND_PROGRAMMING.md),
//! SLIP and the CRC, Nordic's Secure DFU over USB and over BLE against a bootloader played here,
//! the buttonless entry into the bootloader, and the attempts a host makes.
//!
//! The bootloader below answers as nrf_dfu_req_handler does with receipts off: it keeps the object
//! it is taking until the host executes it, and what it has executed across attempts, so that
//! CREATE always makes an object where the last executed one ends. The init packets are built here
//! field by field, in the layout nrfutil writes; no package from a release is used.
//!
//! The last tests write the DFU traces every binding replays (conformance/README.md): the same
//! bootloader, through an update that records each call and the steps it produced.

use crate::common;

use std::collections::VecDeque;

use common::trace::TracedVerisenseDfu;

use shimmer_host_core::verisense::dfu::*;
use shimmer_host_core::verisense::message::{self, Message};

// -- init packets -------------------------------------------------------------------------------

fn varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn uint(field: u64, v: u64, out: &mut Vec<u8>) {
    varint(field << 3, out);
    varint(v, out);
}

fn bytes(field: u64, b: &[u8], out: &mut Vec<u8>) {
    varint(field << 3 | 2, out);
    varint(b.len() as u64, out);
    out.extend_from_slice(b);
}

#[derive(Clone)]
struct Init {
    signed: bool,
    op_code: u64,
    fw_type: u64,
    sd_req: Vec<u64>,
    packed: bool,
    sd_size: u64,
    bl_size: u64,
    app_size: u64,
}

impl Init {
    /// An application's, as nrfutil packages one: `--sd-req 0x0100`, hardware 52.
    fn application(len: usize) -> Init {
        Init {
            signed: true,
            op_code: 1,
            fw_type: 0,
            sd_req: vec![0x0100],
            packed: true,
            sd_size: 0,
            bl_size: 0,
            app_size: len as u64,
        }
    }

    /// The combined package's first part: S140 7.2.0 and the v2 bootloader.
    fn softdevice_bootloader() -> Init {
        Init {
            fw_type: 3,
            sd_req: vec![0x0100, 0xA9],
            sd_size: 153_140,
            bl_size: 23_860,
            app_size: 0,
            ..Init::application(0)
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut init = Vec::new();
        uint(1, 1, &mut init); // fw_version
        uint(2, 52, &mut init); // hw_version
        if self.packed {
            let mut list = Vec::new();
            for &id in &self.sd_req {
                varint(id, &mut list);
            }
            bytes(3, &list, &mut init);
        } else {
            for &id in &self.sd_req {
                uint(3, id, &mut init);
            }
        }
        uint(4, self.fw_type, &mut init);
        uint(5, self.sd_size, &mut init);
        uint(6, self.bl_size, &mut init);
        uint(7, self.app_size, &mut init);
        let mut hash = Vec::new();
        uint(1, 3, &mut hash); // SHA256
        bytes(2, &[0x5A; 32], &mut hash);
        bytes(8, &hash, &mut init);
        uint(9, 0, &mut init); // is_debug
        let mut validation = Vec::new();
        uint(1, 1, &mut validation);
        bytes(2, &[], &mut validation);
        bytes(10, &validation, &mut init);

        let mut command = Vec::new();
        uint(1, self.op_code, &mut command);
        bytes(2, &init, &mut command);

        let mut packet = Vec::new();
        if self.signed {
            let mut signed = Vec::new();
            bytes(1, &command, &mut signed);
            uint(2, 0, &mut signed); // ECDSA_P256_SHA256
            bytes(3, &[0xA5; 64], &mut signed);
            bytes(2, &signed, &mut packet);
        } else {
            bytes(1, &command, &mut packet);
        }
        packet
    }
}

fn make_image(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 7 + 13) % 256) as u8).collect()
}

// -- the bootloader -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Obj {
    Init,
    Firmware,
}

struct Bootloader {
    ble: bool,
    mtu: u16,
    max_object: usize,
    init_max: usize,
    init: Vec<u8>,
    firmware: Vec<u8>,
    /// What EXECUTE has committed; CREATE starts the next object here.
    executed_len: usize,
    executes: Vec<Obj>,
    created: Vec<usize>,
    /// Each write of an object's bytes, its length.
    writes: Vec<usize>,
    requests: Vec<u8>,
    prn: Option<u16>,
    /// Bytes an interrupted attempt left: whole objects executed, the rest not.
    preloaded: Vec<u8>,
    corrupt_first_objects: u32,
    corrupted: u32,
    corrupt_init: bool,
    selected: Option<Obj>,
    object_start: usize,
    /// Answer this op code with this result and what follows it.
    refuse: Option<(u8, Vec<u8>)>,
    ping_off_by_one: bool,
    silent: bool,
    decoder: slip::Decoder,
}

impl Bootloader {
    fn serial() -> Bootloader {
        Bootloader {
            ble: false,
            // nrf_dfu_serial_usb's SLIP MTU, for its 1024-byte receive buffer.
            mtu: 2051,
            max_object: 4096,
            init_max: 512,
            init: Vec::new(),
            firmware: Vec::new(),
            executed_len: 0,
            executes: Vec::new(),
            created: Vec::new(),
            writes: Vec::new(),
            requests: Vec::new(),
            prn: None,
            preloaded: Vec::new(),
            corrupt_first_objects: 0,
            corrupted: 0,
            corrupt_init: false,
            selected: None,
            object_start: 0,
            refuse: None,
            ping_off_by_one: false,
            silent: false,
            decoder: slip::Decoder::new(),
        }
    }

    fn ble() -> Bootloader {
        Bootloader {
            ble: true,
            ..Bootloader::serial()
        }
    }

    /// A write from the host; what the bootloader sends back, in the pieces it arrives in.
    fn take(&mut self, channel: Channel, data: &[u8]) -> Vec<Vec<u8>> {
        let mut replies = Vec::new();
        match (self.ble, channel) {
            (false, Channel::Serial) => {
                for frame in self.decoder.push(data) {
                    if let Some(r) = self.handle(&frame) {
                        // The reply in two pieces, as a port may give it.
                        let encoded = slip::encode(&r);
                        let mid = (encoded.len() / 2).max(1);
                        replies.push(encoded[..mid].to_vec());
                        replies.push(encoded[mid..].to_vec());
                    }
                }
            }
            (true, Channel::ControlPoint) => {
                if let Some(r) = self.handle(data) {
                    replies.push(r);
                }
            }
            (true, Channel::Packet) => self.object_bytes(data),
            other => panic!("a write to {:?} on this transport", other),
        }
        replies
    }

    fn object_bytes(&mut self, data: &[u8]) {
        self.writes.push(data.len());
        match self.selected {
            Some(Obj::Init) => self.init.extend_from_slice(data),
            _ => self.firmware.extend_from_slice(data),
        }
    }

    fn handle(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        let opcode = frame[0];
        self.requests.push(opcode);
        if self.silent {
            return None;
        }
        if let Some((refused, tail)) = &self.refuse {
            if *refused == opcode {
                let mut r = vec![op::RESPONSE, opcode];
                r.extend_from_slice(tail);
                return Some(r);
            }
        }
        let ok = |payload: &[u8]| {
            let mut r = vec![op::RESPONSE, opcode, 0x01];
            r.extend_from_slice(payload);
            Some(r)
        };
        let u32s = |values: &[u32]| {
            values
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>()
        };
        match opcode {
            op::PING => ok(&[if self.ping_off_by_one {
                frame[1].wrapping_add(1)
            } else {
                frame[1]
            }]),
            op::RECEIPT_NOTIF_SET => {
                self.prn = Some(u16::from_le_bytes([frame[1], frame[2]]));
                ok(&[])
            }
            op::MTU_GET => ok(&self.mtu.to_le_bytes()),
            op::SELECT => {
                if frame[1] == object_type::COMMAND {
                    self.selected = Some(Obj::Init);
                    ok(&u32s(&[
                        self.init_max as u32,
                        self.init.len() as u32,
                        crc32(&self.init),
                    ]))
                } else {
                    self.selected = Some(Obj::Firmware);
                    if !self.preloaded.is_empty() {
                        self.firmware = std::mem::take(&mut self.preloaded);
                        self.executed_len =
                            self.firmware.len() / self.max_object * self.max_object;
                    }
                    ok(&u32s(&[
                        self.max_object as u32,
                        self.firmware.len() as u32,
                        crc32(&self.firmware),
                    ]))
                }
            }
            op::CREATE => {
                let size = u32::from_le_bytes([frame[2], frame[3], frame[4], frame[5]]) as usize;
                self.created.push(size);
                if frame[1] == object_type::COMMAND {
                    self.selected = Some(Obj::Init);
                    self.init.clear();
                    self.object_start = 0;
                } else {
                    self.selected = Some(Obj::Firmware);
                    self.firmware.truncate(self.executed_len);
                    self.object_start = self.executed_len;
                }
                ok(&[])
            }
            op::WRITE => {
                self.object_bytes(&frame[1..]);
                None
            }
            op::CRC_GET => {
                let held = match self.selected {
                    Some(Obj::Init) => self.init.clone(),
                    _ => self.firmware.clone(),
                };
                let mut crc = crc32(&held);
                if self.selected == Some(Obj::Init) && self.corrupt_init {
                    crc ^= 1;
                }
                if self.selected == Some(Obj::Firmware)
                    && self.corrupted < self.corrupt_first_objects
                {
                    self.corrupted += 1;
                    // As if the object's bytes were damaged: the host makes it again.
                    self.firmware.truncate(self.object_start);
                    crc ^= 0xDEAD_BEEF;
                }
                ok(&u32s(&[held.len() as u32, crc]))
            }
            op::EXECUTE => {
                let what = self.selected.unwrap_or(Obj::Init);
                self.executes.push(what);
                if what == Obj::Firmware {
                    self.executed_len = self.firmware.len();
                }
                ok(&[])
            }
            other => Some(vec![op::RESPONSE, other, 0x02]),
        }
    }
}

// -- running it ---------------------------------------------------------------------------------

struct Run {
    steps: Vec<(u64, Step)>,
    outcome: Outcome,
    now: u64,
}

impl Run {
    fn writes(&self) -> Vec<(u64, Channel, Vec<u8>)> {
        self.steps
            .iter()
            .filter_map(|(at, s)| match s {
                Step::Write { channel, bytes, .. } => Some((*at, *channel, bytes.clone())),
                _ => None,
            })
            .collect()
    }

    fn statuses(&self) -> Vec<String> {
        self.steps
            .iter()
            .filter_map(|(_, s)| match s {
                Step::Status(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    fn logs(&self) -> Vec<String> {
        self.steps
            .iter()
            .filter_map(|(_, s)| match s {
                Step::Log(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    fn firmware_progress(&self) -> Vec<usize> {
        self.steps
            .iter()
            .filter_map(|(_, s)| match s {
                Step::Progress {
                    object: Object::Firmware,
                    sent,
                    ..
                } => Some(*sent),
                _ => None,
            })
            .collect()
    }
}

/// What becomes of each write, by its number from 0.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fate {
    Made,
    /// Reported failed; the bootloader never sees it.
    Failed,
    /// The link goes instead.
    Lost,
}

/// What `drive_with` drives: an attempt, or a traced one.
trait Attempt {
    fn start(&mut self, now: u64) -> Vec<Step>;
    fn received(&mut self, bytes: &[u8], now: u64) -> Vec<Step>;
    fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<Step>;
    fn link_lost(&mut self, now: u64) -> Vec<Step>;
    fn tick(&mut self, now: u64) -> Vec<Step>;
    fn next_deadline(&self) -> Option<u64>;
}

impl Attempt for SecureDfu {
    fn start(&mut self, now: u64) -> Vec<Step> {
        SecureDfu::start(self, now)
    }
    fn received(&mut self, bytes: &[u8], now: u64) -> Vec<Step> {
        SecureDfu::received(self, bytes, now)
    }
    fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<Step> {
        SecureDfu::written(self, id, ok, now)
    }
    fn link_lost(&mut self, now: u64) -> Vec<Step> {
        SecureDfu::link_lost(self, now)
    }
    fn tick(&mut self, now: u64) -> Vec<Step> {
        SecureDfu::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        SecureDfu::next_deadline(self)
    }
}

impl Attempt for TracedVerisenseDfu {
    fn start(&mut self, now: u64) -> Vec<Step> {
        TracedVerisenseDfu::start(self, now)
    }
    fn received(&mut self, bytes: &[u8], now: u64) -> Vec<Step> {
        TracedVerisenseDfu::received(self, bytes, now)
    }
    fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<Step> {
        TracedVerisenseDfu::written(self, id, ok, now)
    }
    fn link_lost(&mut self, now: u64) -> Vec<Step> {
        TracedVerisenseDfu::link_lost(self, now)
    }
    fn tick(&mut self, now: u64) -> Vec<Step> {
        TracedVerisenseDfu::tick(self, now)
    }
    fn next_deadline(&self) -> Option<u64> {
        TracedVerisenseDfu::next_deadline(self)
    }
}

fn drive(dfu: &mut impl Attempt, boot: &mut Bootloader) -> Run {
    drive_with(dfu, boot, 0, |_| Fate::Made)
}

/// Runs the attempt to its end, starting at `start_ms`: each write to the bootloader, its replies
/// back before the write is reported made (a response often comes first), and each deadline met.
fn drive_with(
    dfu: &mut impl Attempt,
    boot: &mut Bootloader,
    start_ms: u64,
    mut fate: impl FnMut(usize) -> Fate,
) -> Run {
    let mut now = start_ms;
    let mut pending: VecDeque<Step> = dfu.start(now).into();
    let mut steps = Vec::new();
    let mut write_number = 0;
    for _ in 0..1_000_000 {
        let Some(step) = pending.pop_front() else {
            let at = dfu
                .next_deadline()
                .expect("the attempt waits on nothing, and has not finished");
            assert!(at >= now, "a deadline in the past");
            now = at;
            pending.extend(dfu.tick(now));
            continue;
        };
        steps.push((now, step.clone()));
        match step {
            Step::Write { id, channel, bytes } => {
                let n = write_number;
                write_number += 1;
                match fate(n) {
                    Fate::Made => {
                        for reply in boot.take(channel, &bytes) {
                            pending.extend(dfu.received(&reply, now));
                        }
                        pending.extend(dfu.written(id, true, now));
                    }
                    Fate::Failed => pending.extend(dfu.written(id, false, now)),
                    Fate::Lost => pending.extend(dfu.link_lost(now)),
                }
            }
            Step::Finished(outcome) => {
                assert!(pending.is_empty(), "steps after the attempt finished");
                assert_eq!(dfu.next_deadline(), None);
                return Run {
                    steps,
                    outcome,
                    now,
                };
            }
            _ => {}
        }
    }
    panic!("the attempt never finished");
}

fn serial_dfu(init: &[u8], image: &[u8]) -> SecureDfu {
    SecureDfu::new(Transport::Serial, init, image, 7)
}

const BLE: Transport = Transport::Ble {
    write_size: 244,
    packet_gap_ms: BLE_PACKET_GAP_MS,
};

// -- the package --------------------------------------------------------------------------------

#[test]
fn an_application_only_package_is_read_as_the_bootloader_reads_it() {
    let image = make_image(307_376);
    let init = Init::application(image.len()).encode();
    let p = application_only(&init, &image).unwrap();
    assert_eq!(
        p,
        InitPacket {
            signed: true,
            firmware_version: Some(1),
            hardware_version: Some(52),
            softdevice_required: vec![0x0100],
            firmware_type: FirmwareType::Application,
            softdevice_size: 0,
            bootloader_size: 0,
            application_size: 307_376,
            is_debug: false,
        }
    );
    // nrfutil's init packet for an application is this long.
    assert_eq!(init.len(), 141);
}

#[test]
fn a_package_with_a_bootloader_or_a_softdevice_is_refused_before_anything_is_sent() {
    let image = make_image(1000);
    let cases = [
        (Init::softdevice_bootloader(), "SOFTDEVICE_BOOTLOADER"),
        (
            Init {
                fw_type: 2,
                bl_size: 23_860,
                ..Init::application(0)
            },
            "BOOTLOADER",
        ),
        (
            Init {
                fw_type: 1,
                sd_size: 153_140,
                ..Init::application(0)
            },
            "SOFTDEVICE",
        ),
        // An application's type that carries a bootloader or a SoftDevice all the same.
        (
            Init {
                bl_size: 23_860,
                ..Init::application(1000)
            },
            "APPLICATION",
        ),
        (
            Init {
                sd_size: 153_140,
                ..Init::application(1000)
            },
            "APPLICATION",
        ),
        (
            Init {
                fw_type: 4,
                ..Init::application(1000)
            },
            "EXTERNAL_APPLICATION",
        ),
    ];
    for (init, kind) in cases {
        let init = init.encode();
        let why = application_only(&init, &image).unwrap_err();
        assert!(why.starts_with("refused"), "{}", why);
        assert!(why.contains(kind), "{}", why);
        assert!(why.contains("application-only"), "{}", why);

        for transport in [Transport::Serial, BLE] {
            let mut dfu = SecureDfu::new(transport, &init, &image, 7);
            let steps = dfu.start(0);
            match steps.as_slice() {
                [Step::Finished(o)] => {
                    assert!(!o.complete && !o.transient, "{:?}", o);
                    assert_eq!(o.message, why);
                }
                other => panic!("{:?}", other),
            }
            assert_eq!(dfu.next_deadline(), None);
        }
    }
}

#[test]
fn an_image_that_is_not_the_one_its_init_packet_describes_is_refused() {
    let init = Init::application(1000).encode();
    let why = application_only(&init, &make_image(999)).unwrap_err();
    assert_eq!(
        why,
        "refused: the init packet describes an application of 1000 bytes, and the image is 999"
    );
    assert_eq!(
        application_only(&Init::application(0).encode(), &[]).unwrap_err(),
        "refused: the image is empty"
    );
}

#[test]
fn an_init_packet_that_is_not_one_is_refused() {
    let good = Init::application(10).encode();
    for (bytes, why) in [
        (vec![], "the init packet holds no command"),
        (good[..good.len() - 3].to_vec(), "the init packet ends inside a field"),
        (vec![0x08, 0x80], "the init packet ends inside a number"),
        (vec![0x0B], "the init packet has a field of wire type 3, which it never holds"),
        (
            Init {
                op_code: 2,
                ..Init::application(10)
            }
            .encode(),
            "the init packet's command is op code 2, not INIT",
        ),
        (
            {
                let mut command = Vec::new();
                uint(1, 1, &mut command);
                let mut packet = Vec::new();
                bytes(1, &command, &mut packet);
                packet
            },
            "the init packet's INIT command holds no init",
        ),
    ] {
        assert_eq!(InitPacket::parse(&bytes).unwrap_err(), why);
    }
}

#[test]
fn a_bare_command_and_an_unpacked_softdevice_list_are_read_alike() {
    let signed = InitPacket::parse(&Init::application(10).encode()).unwrap();
    let bare = InitPacket::parse(
        &Init {
            signed: false,
            packed: false,
            sd_req: vec![0x0100, 0xA9],
            ..Init::application(10)
        }
        .encode(),
    )
    .unwrap();
    assert!(signed.signed && !bare.signed);
    assert_eq!(bare.softdevice_required, vec![0x0100, 0xA9]);
    assert_eq!(bare.application_size, signed.application_size);
}

// -- SLIP and the CRC ---------------------------------------------------------------------------

#[test]
fn slip_escapes_end_and_esc_and_ends_each_frame_with_end() {
    assert_eq!(
        slip::encode(&[0x01, slip::END, slip::ESC, 0x02]),
        vec![
            0x01,
            slip::ESC,
            slip::ESC_END,
            slip::ESC,
            slip::ESC_ESC,
            0x02,
            slip::END
        ]
    );
}

#[test]
fn slip_gives_back_any_bytes_it_was_given() {
    let frame: Vec<u8> = (0..512).map(|i| (i % 256) as u8).collect();
    let frames = slip::Decoder::new().push(&slip::encode(&frame));
    assert_eq!(frames, vec![frame]);
}

#[test]
fn slip_joins_a_frame_however_it_is_cut_and_drops_empty_frames() {
    let mut decoder = slip::Decoder::new();
    let encoded = slip::encode(&[0xAA, slip::END, 0xBB]);
    let mut frames = decoder.push(&[slip::END, slip::END]);
    for byte in encoded {
        frames.extend(decoder.push(&[byte]));
    }
    assert_eq!(frames, vec![vec![0xAA, slip::END, 0xBB]]);
}

#[test]
fn the_crc_is_ieee_crc_32() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

#[test]
fn the_crc_continues_from_a_seed() {
    let first = crc32(b"1234");
    assert_eq!(crc32_from(first, b"56789"), 0xCBF4_3926);
}

#[test]
fn the_crc_of_nothing_is_0() {
    assert_eq!(crc32(&[]), 0);
}

// -- finding the unit, and the way in -----------------------------------------------------------

#[test]
fn a_port_picker_finds_the_bootloader_s_usb_port_not_the_application_s() {
    assert_eq!(
        USB_DFU_PORT,
        UsbId {
            vendor: 0x1915,
            product: 0x521F
        }
    );
    assert_eq!(USB_APPLICATION_PORT.vendor, USB_DFU_PORT.vendor);
    assert_ne!(USB_APPLICATION_PORT.product, USB_DFU_PORT.product);
}

#[test]
fn the_dfu_mode_request_is_a_write_of_dfu_mode_with_no_payload() {
    assert_eq!(message::write_dfu_mode(), vec![0x26, 0x00, 0x00]);
}

#[test]
fn only_a_nack_of_dfu_mode_says_the_unit_cannot_update_over_usb() {
    let reply = |header: u8| Message {
        header,
        payload: Vec::new(),
    };
    // NACK_GENERIC of DFU_MODE: the firmware's answer when its bootloader is v2.
    assert!(usb_dfu_refused(&reply(0x76)));
    assert!(usb_dfu_refused(&reply(0x66)));
    // A NACK of another property is not it, nor one that names no property.
    assert!(!usb_dfu_refused(&reply(0x79)));
    assert!(!usb_dfu_refused(&reply(0x50)));
    assert!(!usb_dfu_refused(&reply(0x70)));
    // The ACK: the unit is rebooting into its bootloader.
    assert!(!usb_dfu_refused(&reply(0x46)));
}

#[test]
fn a_bootloader_is_found_by_either_track_s_name() {
    assert_eq!(BOOTLOADER_NAME_PREFIXES, ["Verisense-DFU", "Verisense-BL"]);
    assert!(is_bootloader_name("Verisense-DFU-1A2B"));
    // The fielded units' v2 bootloaders advertise this for good.
    assert!(is_bootloader_name("Verisense-BL-1A2B"));
    assert!(!is_bootloader_name("Verisense-1A2B"));
    assert!(!is_bootloader_name("verisense-dfu-1a2b"));
    assert_eq!(SERVICE_UUID, "0000fe59-0000-1000-8000-00805f9b34fb");
}

#[test]
fn only_a_plain_zip_name_is_a_package_name() {
    assert!(is_safe_archive_name("ASM_IMU_FW_V2.00.013.zip"));
    assert!(is_safe_archive_name("ASM_IMU_FW_V2.00.013.ZIP"));
    for bad in [
        "../../evil.zip",
        "sub/dir.zip",
        "back\\slash.zip",
        "not-a-zip.bin",
        ".zip",
        "a..b.zip",
        "",
    ] {
        assert!(!is_safe_archive_name(bad), "{}", bad);
    }
}

// -- the transfer over USB ----------------------------------------------------------------------

#[test]
fn an_image_is_sent_its_init_packet_first_each_object_checked_then_executed() {
    let image = make_image(4096 * 2 + 500);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    let mut dfu = serial_dfu(&init, &image);
    let run = drive(&mut dfu, &mut boot);

    assert!(run.outcome.complete && !run.outcome.transient, "{:?}", run.outcome);
    assert_eq!(run.outcome.firmware_bytes, image.len());
    assert_eq!(boot.init, init);
    assert_eq!(boot.firmware, image);
    assert_eq!(
        boot.executes,
        vec![Obj::Init, Obj::Firmware, Obj::Firmware, Obj::Firmware]
    );
    assert_eq!(boot.created, vec![init.len(), 4096, 4096, 500]);
    // PING first; no receipts; the MTU, then the objects.
    assert_eq!(
        boot.requests[..4],
        [op::PING, op::RECEIPT_NOTIF_SET, op::MTU_GET, op::SELECT]
    );
    assert_eq!(boot.prn, Some(0));
    // An MTU of 2051 holds 1024 bytes a write, however SLIP escapes them.
    assert_eq!(dfu.write_size(), 1024);
    assert_eq!(boot.writes.iter().max(), Some(&1024));
    assert!(run.writes().iter().all(|(_, c, b)| *c == Channel::Serial && b.len() <= 2051));
    let progress = run.firmware_progress();
    assert_eq!(progress.first(), Some(&0));
    assert_eq!(progress.last(), Some(&image.len()));
    assert!(progress.windows(2).all(|w| w[0] <= w[1]), "{:?}", progress);
    assert_eq!(
        run.statuses(),
        [
            "Transferring init packet...",
            "Transferring firmware image...",
            "Firmware transfer complete."
        ]
    );
}

#[test]
fn an_init_packet_the_bootloader_holds_already_is_executed_not_sent_again() {
    let image = make_image(100);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.init = init.clone();
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.created, vec![100]);
    assert_eq!(boot.executes[0], Obj::Init);
    assert_eq!(boot.firmware, image);
}

#[test]
fn an_interrupted_image_resumes_at_the_object_it_had_reached() {
    let image = make_image(4096 * 3);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    // An object and a half from an attempt that was cut short.
    boot.preloaded = image[..4096 + 2048].to_vec();
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert!(run.outcome.complete);
    // The second object again from its start, then the third; the first never again.
    assert_eq!(boot.created[1..], [4096, 4096]);
    assert_eq!(boot.firmware, image);
    assert!(run
        .statuses()
        .contains(&"Resuming firmware transfer at 4096 bytes...".to_string()));
    assert_eq!(run.firmware_progress()[0], 4096);
}

#[test]
fn an_image_starts_again_where_what_the_bootloader_holds_is_not_its_own() {
    let image = make_image(4096);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.preloaded = make_image(2048).iter().map(|b| b ^ 0xFF).collect();
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.firmware, image);
    assert_eq!(boot.created[1..], [4096]);
    assert!(run.logs().iter().any(|l| l.contains("starting again at 0")));
}

#[test]
fn an_object_whose_crc_fails_is_sent_again() {
    let image = make_image(4096 + 100);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.corrupt_first_objects = 1;
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.created, vec![init.len(), 4096, 4096, 100]);
    assert_eq!(boot.firmware, image);
    // Routine over BLE, so a detail and not news for the person watching.
    assert!(run
        .logs()
        .contains(&"sending the object at 0 again (attempt 2 of 3)".to_string()));
    assert!(!run.statuses().iter().any(|s| s.contains("again")));
}

#[test]
fn an_object_whose_crc_fails_every_time_ends_the_attempt() {
    let image = make_image(4096);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.corrupt_first_objects = 99;
    let mut dfu = serial_dfu(&init, &image).with_object_attempts(2);
    let run = drive(&mut dfu, &mut boot);
    assert!(!run.outcome.complete && !run.outcome.transient);
    assert!(run.outcome.message.starts_with("Object CRC mismatch at 0"), "{}", run.outcome.message);
    assert_eq!(boot.created[1..], [4096, 4096]);
    assert_eq!(run.outcome.firmware_bytes, 0);
}

#[test]
fn the_bootloader_s_refusal_is_named_and_not_worth_another_attempt() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    for (tail, message, result, extended) in [
        (
            vec![0x0B, 0x0C],
            "DFU EXECUTE failed: Signature verification failed",
            0x0B,
            Some(0x0C),
        ),
        (
            vec![0x0B, 0x07],
            "DFU EXECUTE failed: SoftDevice version mismatch",
            0x0B,
            Some(0x07),
        ),
        (vec![0x0B, 0x42], "DFU EXECUTE failed: Extended error 0x42", 0x0B, Some(0x42)),
        (vec![0x08], "DFU EXECUTE failed: Operation not permitted", 0x08, None),
        (vec![0x33], "DFU EXECUTE failed: Unknown result 0x33", 0x33, None),
    ] {
        let mut boot = Bootloader::serial();
        boot.refuse = Some((op::EXECUTE, tail));
        let run = drive(&mut serial_dfu(&init, &image), &mut boot);
        assert_eq!(run.outcome.message, message);
        assert_eq!(run.outcome.result, Some(result));
        assert_eq!(run.outcome.extended_error, extended);
        assert!(!run.outcome.complete && !run.outcome.transient);
    }
}

#[test]
fn a_ping_answered_with_another_id_ends_the_attempt() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.ping_off_by_one = true;
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert_eq!(run.outcome.message, "DFU ping mismatch (sent 7, got 8)");
    assert!(!run.outcome.transient);
    assert_eq!(boot.requests, vec![op::PING]);
}

#[test]
fn a_request_unanswered_ends_the_attempt_after_15_s_worth_another() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.silent = true;
    let mut dfu = serial_dfu(&init, &image);
    let run = drive(&mut dfu, &mut boot);
    assert_eq!(run.outcome.message, "DFU PING timed out after 15000 ms");
    assert!(run.outcome.transient && !run.outcome.complete);
    assert_eq!(run.now, REQUEST_TIMEOUT_MS);

    let mut boot = Bootloader::serial();
    boot.silent = true;
    let run = drive(&mut serial_dfu(&init, &image).with_request_timeout(50), &mut boot);
    assert_eq!(run.outcome.message, "DFU PING timed out after 50 ms");
    assert_eq!(run.now, 50);
}

#[allow(clippy::type_complexity)]
#[test]
fn what_the_bootloader_reports_that_cannot_be_right_ends_the_attempt() {
    let image = make_image(307_376);
    let init = Init::application(image.len()).encode();
    assert_eq!(init.len(), 141);
    let cases: [(&str, fn(&mut Bootloader)); 4] = [
        ("Init packet CRC mismatch (offset 141/141, crc 0x", |b| b.corrupt_init = true),
        ("Init packet too large (141 > 100)", |b| b.init_max = 100),
        ("DFU MTU unusable (4)", |b| b.mtu = 4),
        ("the bootloader gives a data object of 0 bytes", |b| b.max_object = 0),
    ];
    for (message, set) in cases {
        let mut boot = Bootloader::serial();
        set(&mut boot);
        let run = drive(&mut serial_dfu(&init, &image), &mut boot);
        assert!(run.outcome.message.starts_with(message), "{}", run.outcome.message);
        assert!(!run.outcome.complete && !run.outcome.transient);
        assert!(!boot.executes.contains(&Obj::Firmware));
    }
}

#[test]
fn the_whole_image_held_already_is_executed_and_done() {
    let image = make_image(4096 + 10);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.init = init.clone();
    boot.preloaded = image.clone();
    let run = drive(&mut serial_dfu(&init, &image), &mut boot);
    assert!(run.outcome.complete);
    assert!(boot.created.is_empty());
    assert_eq!(boot.executes, vec![Obj::Init, Obj::Firmware]);
    assert_eq!(run.outcome.firmware_bytes, image.len());
}

#[test]
fn a_frame_that_answers_nothing_waiting_is_ignored() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut dfu = serial_dfu(&init, &image);
    let steps = dfu.start(0);
    assert!(matches!(&steps[..], [Step::Write { .. }]));
    // A response to another request, a frame too short, and noise: logged, and still waiting.
    let mut noise = slip::encode(&[op::RESPONSE, op::SELECT, 0x01]);
    noise.extend(slip::encode(&[op::RESPONSE]));
    noise.extend(slip::encode(&[0x13, 0x37]));
    let steps = dfu.received(&noise, 1);
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|s| matches!(s, Step::Log(_))), "{:?}", steps);
    assert_eq!(dfu.next_deadline(), Some(REQUEST_TIMEOUT_MS));
    // The PING's answer is still taken.
    let steps = dfu.received(&slip::encode(&[op::RESPONSE, op::PING, 0x01, 7]), 2);
    assert!(matches!(&steps[..], [Step::Write { bytes, .. }] if bytes[0] == op::RECEIPT_NOTIF_SET));
}

// -- over BLE -----------------------------------------------------------------------------------

#[test]
fn over_ble_requests_go_to_the_control_point_and_the_image_to_the_packet_characteristic() {
    let image = make_image(4096 + 1000);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::ble();
    let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
    let run = drive(&mut dfu, &mut boot);
    assert!(run.outcome.complete, "{:?}", run.outcome);
    assert_eq!(boot.init, init);
    assert_eq!(boot.firmware, image);
    // No PING or MTU over BLE: no receipts, then the objects.
    assert_eq!(boot.requests[..2], [op::RECEIPT_NOTIF_SET, op::SELECT]);
    assert!(!boot.requests.contains(&op::PING) && !boot.requests.contains(&op::MTU_GET));
    assert_eq!(boot.prn, Some(0));
    assert_eq!(boot.created, vec![init.len(), 4096, 1000]);
    assert_eq!(boot.writes.iter().max(), Some(&244));
    let writes = run.writes();
    for (_, channel, bytes) in &writes {
        match channel {
            Channel::ControlPoint => assert!(bytes[0] != op::WRITE),
            Channel::Packet => assert!(bytes.len() <= 244),
            other => panic!("{:?}", other),
        }
    }
    // An object's packet writes are 10 ms apart; the init packet's, and a request after its
    // object's last, are not held.
    let mut object_packets = Vec::new();
    let mut gaps = Vec::new();
    for (at, channel, _) in &writes {
        if *channel == Channel::Packet {
            object_packets.push(*at);
        } else {
            for w in object_packets.windows(2) {
                gaps.push(w[1] - w[0]);
            }
            object_packets.clear();
        }
    }
    assert!(!gaps.is_empty());
    assert!(gaps.iter().all(|g| *g >= BLE_PACKET_GAP_MS), "{:?}", gaps);
    let image_packets = boot.writes.len() - 1;
    assert_eq!(run.now, BLE_PACKET_GAP_MS * (image_packets as u64 - 2));
}

#[test]
fn a_write_that_fails_is_made_again_once_500_ms_later() {
    let image = make_image(100);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::ble();
    let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
    let run = drive_with(&mut dfu, &mut boot, 1000, |n| {
        if n == 0 {
            Fate::Failed
        } else {
            Fate::Made
        }
    });
    assert!(run.outcome.complete, "{:?}", run.outcome);
    let writes = run.writes();
    assert_eq!(writes[0].2, writes[1].2);
    assert_eq!(writes[1].0 - writes[0].0, WRITE_RETRY_DELAY_MS);
    let ids: Vec<u32> = run
        .steps
        .iter()
        .filter_map(|(_, s)| match s {
            Step::Write { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert_ne!(ids[0], ids[1], "the write made again is a write of its own");
    assert_eq!(boot.firmware, image);
}

#[test]
fn a_write_that_fails_twice_ends_the_attempt_worth_another_and_nothing_waits_on_it() {
    let image = make_image(5000);
    let init = Init::application(image.len()).encode();
    // A request's write, and a packet's (the image's first: after RECEIPT_NOTIF_SET, the init
    // packet's SELECT, CREATE, one packet, CRC_GET and EXECUTE, and the image's SELECT and CREATE).
    for (failing, what) in [(0, "RECEIPT_NOTIF_SET"), (8, "data")] {
        let mut boot = Bootloader::ble();
        let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
        let run = drive_with(&mut dfu, &mut boot, 0, |n| {
            if n == failing || n == failing + 1 {
                Fate::Failed
            } else {
                Fate::Made
            }
        });
        assert_eq!(run.outcome.message, format!("the DFU {} write failed twice", what));
        assert!(run.outcome.transient && !run.outcome.complete);
        assert_eq!(dfu.next_deadline(), None);
        assert!(dfu.tick(run.now + 60_000).is_empty());
    }
}

#[test]
fn a_response_may_come_before_its_write_is_reported() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
    let Step::Write { id: first, .. } = dfu.start(0).remove(0) else {
        panic!()
    };
    let steps = dfu.received(&[op::RESPONSE, op::RECEIPT_NOTIF_SET, 0x01], 1);
    let [Step::Status(_), Step::Write { id: second, bytes, .. }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    assert_eq!(bytes[..], [op::SELECT, object_type::COMMAND]);
    // The first write's report, late, changes nothing; nor does its failing, as it was answered.
    assert!(dfu.written(first, true, 2).is_empty());
    assert!(dfu.written(first, false, 3).is_empty());
    assert_eq!(dfu.next_deadline(), Some(1 + REQUEST_TIMEOUT_MS));
    assert!(dfu.written(*second, true, 4).is_empty());
}

#[test]
fn a_lost_link_ends_the_attempt_worth_another_with_what_was_executed() {
    let image = make_image(4096 * 2);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::ble();
    let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
    let mut packets_seen = 0;
    let run = drive_with(&mut dfu, &mut boot, 0, |_| {
        // The 40th write is in the second object: the first's 17 packets and its requests are past.
        packets_seen += 1;
        if packets_seen == 40 {
            Fate::Lost
        } else {
            Fate::Made
        }
    });
    assert_eq!(run.outcome.message, "the link to the bootloader was lost");
    assert!(run.outcome.transient);
    assert_eq!(run.outcome.firmware_bytes, 4096);
}

#[test]
fn a_cancelled_attempt_ends_at_once() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut dfu = SecureDfu::new(BLE, &init, &image, 7);
    dfu.start(0);
    match &dfu.cancel(1)[..] {
        [Step::Finished(o)] => assert!(o.cancelled && !o.complete && !o.transient),
        other => panic!("{:?}", other),
    }
    assert_eq!(dfu.next_deadline(), None);
    assert!(dfu.received(&[op::RESPONSE, op::RECEIPT_NOTIF_SET, 0x01], 2).is_empty());
    assert!(dfu.cancel(3).is_empty());
}

// -- into the bootloader over BLE ---------------------------------------------------------------

fn finished(steps: &[Step]) -> &Outcome {
    match steps {
        [.., Step::Finished(o)] => o,
        other => panic!("not finished: {:?}", other),
    }
}

#[test]
fn the_buttonless_entry_asks_once_and_is_done_on_success_or_when_the_unit_drops_the_link() {
    let mut entry = ButtonlessEntry::new();
    let steps = entry.start(0);
    let [Step::Write { id, channel: Channel::Buttonless, bytes }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    assert_eq!(bytes[..], ENTER_BOOTLOADER);
    assert!(entry.written(*id, true, 5).is_empty());
    let o = finished(&entry.received(&[0x20, 0x01, 0x01], 10)).clone();
    assert!(o.complete && !o.transient, "{:?}", o);
    assert_eq!(entry.next_deadline(), None);

    // A unit that reboots without answering.
    let mut entry = ButtonlessEntry::new();
    entry.start(0);
    let o = finished(&entry.link_lost(10)).clone();
    assert!(o.complete);
    assert_eq!(o.message, "rebooting into its bootloader");
}

#[test]
fn the_buttonless_entry_s_refusal_is_named_and_not_worth_another_attempt() {
    let mut entry = ButtonlessEntry::new();
    entry.start(0);
    assert!(matches!(&entry.received(&[0x20, 0x02, 0x01], 1)[..], [Step::Log(_)]));
    let o = finished(&entry.received(&[0x20, 0x01, 0x04], 2)).clone();
    assert_eq!(o.message, "the unit refused to enter DFU mode: Operation failed");
    assert!(!o.complete && !o.transient);
}

#[test]
fn the_buttonless_entry_gives_up_after_30_s_worth_another() {
    let mut entry = ButtonlessEntry::new();
    entry.start(100);
    assert_eq!(entry.next_deadline(), Some(100 + ENTER_DFU_MODE_TIMEOUT_MS));
    assert!(entry.tick(100 + ENTER_DFU_MODE_TIMEOUT_MS - 1).is_empty());
    let o = finished(&entry.tick(100 + ENTER_DFU_MODE_TIMEOUT_MS)).clone();
    assert_eq!(o.message, "Enter DFU mode timed out after 30000 ms");
    assert!(o.transient && !o.complete);
}

#[test]
fn the_buttonless_entry_makes_a_failed_write_again_once() {
    let mut entry = ButtonlessEntry::new();
    let Step::Write { id, .. } = entry.start(0).remove(0) else {
        panic!()
    };
    assert!(entry.written(id, false, 10).is_empty());
    assert_eq!(entry.next_deadline(), Some(10 + WRITE_RETRY_DELAY_MS));
    // The link going now is not the unit rebooting: nothing was taken.
    let mut lost = ButtonlessEntry::new();
    let Step::Write { id: lost_id, .. } = lost.start(0).remove(0) else {
        panic!()
    };
    lost.written(lost_id, false, 10);
    assert!(finished(&lost.link_lost(20)).transient);

    let steps = entry.tick(10 + WRITE_RETRY_DELAY_MS);
    let [Step::Write { id: again, bytes, .. }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    assert_eq!(bytes[..], ENTER_BOOTLOADER);
    assert_ne!(*again, id);
    let o = finished(&entry.written(*again, false, 600)).clone();
    assert_eq!(o.message, "the DFU mode request's write failed twice");
    assert!(o.transient);
}

// -- attempts -----------------------------------------------------------------------------------

fn outcome(transient: bool) -> Outcome {
    Outcome {
        complete: false,
        cancelled: false,
        transient,
        message: String::new(),
        result: None,
        extended_error: None,
        firmware_bytes: 0,
    }
}

#[test]
fn another_attempt_is_made_only_after_a_failure_worth_one() {
    let mut attempts = DfuAttempts::new(Stage::Transfer, CONNECT_ATTEMPTS);
    assert_eq!(attempts.attempt(), 1);
    let retry = attempts.failed(&outcome(true)).unwrap();
    assert_eq!(
        retry,
        Retry {
            attempt: 2,
            total: 3,
            delay_ms: RETRY_DELAY_MS,
            status: "Reconnecting to bootloader (attempt 2 of 3)...".into(),
        }
    );
    // The bootloader's refusal would be the same again.
    assert_eq!(attempts.failed(&outcome(false)), None);
    let mut done = outcome(true);
    done.complete = true;
    assert_eq!(attempts.failed(&done), None);
    let mut cancelled = outcome(true);
    cancelled.cancelled = true;
    assert_eq!(attempts.failed(&cancelled), None);

    let mut entering = DfuAttempts::new(Stage::EnterDfuMode, 3);
    assert_eq!(
        entering.failed(&outcome(true)).unwrap().status,
        "Connection hiccup - retrying (attempt 2 of 3)..."
    );
}

#[test]
fn attempts_end_after_the_number_given() {
    let mut attempts = DfuAttempts::new(Stage::EnterDfuMode, 3);
    assert_eq!(attempts.failed(&outcome(true)).map(|r| r.attempt), Some(2));
    assert_eq!(attempts.failed(&outcome(true)).map(|r| r.attempt), Some(3));
    assert_eq!(attempts.failed(&outcome(true)), None);
    assert_eq!(attempts.attempt(), 3);
}

#[test]
fn at_least_one_attempt_is_made() {
    let mut attempts = DfuAttempts::new(Stage::Transfer, 0);
    assert_eq!(attempts.total(), 1);
    assert_eq!(attempts.failed(&outcome(true)), None);
}

#[test]
fn the_attempt_label_counts_up_to_the_total() {
    assert_eq!(attempt_label(2, 3), "attempt 2 of 3");
    assert_eq!(attempt_label(3, 3), "attempt 3 of 3");
}

#[test]
fn a_transfer_tried_again_resumes_where_the_bootloader_is() {
    let image = make_image(4096 * 2 + 300);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::ble();
    let mut attempts = DfuAttempts::new(Stage::Transfer, CONNECT_ATTEMPTS);

    // The first attempt loses the link in the second object.
    let mut writes = 0;
    let first = drive_with(&mut SecureDfu::new(BLE, &init, &image, 7), &mut boot, 0, |_| {
        writes += 1;
        if writes == 40 {
            Fate::Lost
        } else {
            Fate::Made
        }
    });
    assert_eq!(first.outcome.firmware_bytes, 4096);
    let retry = attempts.failed(&first.outcome).unwrap();

    let second = drive(&mut SecureDfu::new(BLE, &init, &image, 7), &mut boot);
    assert!(second.outcome.complete);
    assert_eq!(boot.firmware, image);
    // The init packet once, the first object once, the second twice, the third once.
    assert_eq!(boot.created, vec![init.len(), 4096, 4096, 4096, 300]);
    assert!(second
        .logs()
        .contains(&"the init packet is there already; executing it".to_string()));
    assert_eq!(retry.delay_ms, RETRY_DELAY_MS);
}

// -- the traces every binding replays -----------------------------------------------------------

/// A traced attempt over USB with the library's settings, its PING's id 7.
fn traced_serial(t: &mut TracedVerisenseDfu, init: &[u8], image: &[u8]) {
    t.secure(Transport::Serial, init, image, 7, None, None);
}

/// A whole image over USB, its init packet first, each object checked then executed, and the
/// write size from the bootloader's MTU; and over BLE, requests to the control point and the image
/// to the packet characteristic, 10 ms apart.
#[test]
fn a_whole_update_is_traced() {
    let image = make_image(4096 + 500);
    let init = Init::application(image.len()).encode();
    let mut t = TracedVerisenseDfu::new("verisense_dfu_whole");
    traced_serial(&mut t, &init, &image);
    let run = drive(&mut t, &mut Bootloader::serial());
    assert!(run.outcome.complete);
    assert_eq!(t.write_size(), 1024);

    let image = make_image(1200);
    let init = Init::application(image.len()).encode();
    t.secure(BLE, &init, &image, 7, None, None);
    let mut boot = Bootloader::ble();
    let run = drive(&mut t, &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.firmware, image);
}

/// An interrupted image resumed at the object it had reached; an init packet the bootloader holds
/// already, executed and not sent again; and an object whose CRC fails, sent again.
#[test]
fn a_resume_an_init_packet_held_and_an_object_sent_again_are_traced() {
    let image = make_image(4096 * 2 + 100);
    let init = Init::application(image.len()).encode();
    let mut t = TracedVerisenseDfu::new("verisense_dfu_resumed");
    let mut boot = Bootloader::serial();
    boot.preloaded = image[..4096 + 2048].to_vec();
    traced_serial(&mut t, &init, &image);
    let run = drive(&mut t, &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.created[1..], [4096, 100]);

    let image = make_image(100);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.init = init.clone();
    traced_serial(&mut t, &init, &image);
    assert!(drive(&mut t, &mut boot).outcome.complete);
    assert_eq!(boot.created, vec![100]);

    let image = make_image(4096 + 100);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::serial();
    boot.corrupt_first_objects = 1;
    let mut t = TracedVerisenseDfu::new("verisense_dfu_object_sent_again");
    traced_serial(&mut t, &init, &image);
    let run = drive(&mut t, &mut boot);
    assert!(run.outcome.complete);
    assert_eq!(boot.created, vec![init.len(), 4096, 4096, 100]);
    // Every time, with two sendings of an object at most: the attempt ends.
    let mut boot = Bootloader::serial();
    boot.corrupt_first_objects = 99;
    t.secure(Transport::Serial, &init, &image, 7, Some(2), None);
    let run = drive(&mut t, &mut boot);
    assert!(!run.outcome.complete && !run.outcome.transient);
}

/// The bootloader's refusal of EXECUTE, named with its extended error and not worth another
/// attempt; a request unanswered, worth another, after the attempt's own timeout; a package with a
/// SoftDevice and a bootloader refused at the start, nothing sent.
#[test]
fn the_bootloaders_refusal_a_timeout_and_a_package_refused_are_traced() {
    let image = make_image(10);
    let init = Init::application(image.len()).encode();
    let mut t = TracedVerisenseDfu::new("verisense_dfu_refused");
    let mut boot = Bootloader::serial();
    boot.refuse = Some((op::EXECUTE, vec![0x0B, 0x0C]));
    traced_serial(&mut t, &init, &image);
    let run = drive(&mut t, &mut boot);
    assert_eq!(
        run.outcome.message,
        "DFU EXECUTE failed: Signature verification failed"
    );

    let mut boot = Bootloader::serial();
    boot.silent = true;
    t.secure(Transport::Serial, &init, &image, 7, None, Some(50));
    let run = drive(&mut t, &mut boot);
    assert_eq!(run.outcome.message, "DFU PING timed out after 50 ms");
    assert!(run.outcome.transient);

    let mut t = TracedVerisenseDfu::new("verisense_dfu_package_refused");
    let init = Init::softdevice_bootloader().encode();
    traced_serial(&mut t, &init, &make_image(1000));
    let steps = t.start(0);
    assert!(matches!(&steps[..], [Step::Finished(o)] if !o.complete && !o.transient));
    let mut bootloader = Init::application(10);
    bootloader.fw_type = 2;
    bootloader.bl_size = 10;
    bootloader.app_size = 0;
    t.secure(BLE, &bootloader.encode(), &make_image(10), 7, None, None);
    let steps = t.start(0);
    assert!(matches!(&steps[..], [Step::Finished(o)] if !o.complete && !o.transient));
}

/// The link lost in the image's second object over BLE: the attempt ends worth another, with the
/// first object executed; the attempts give another, and it resumes there. A write that fails is
/// made again 500 ms later; a cancel ends an attempt at once.
#[test]
fn a_lost_link_a_failed_write_a_cancel_and_the_attempts_are_traced() {
    let image = make_image(4096 * 2 + 300);
    let init = Init::application(image.len()).encode();
    let mut boot = Bootloader::ble();
    let mut t = TracedVerisenseDfu::new("verisense_dfu_link_lost");
    t.attempts(Stage::Transfer, CONNECT_ATTEMPTS);
    t.secure(BLE, &init, &image, 7, None, None);
    let mut writes = 0;
    let first = drive_with(&mut t, &mut boot, 0, |_| {
        writes += 1;
        if writes == 40 {
            Fate::Lost
        } else {
            Fate::Made
        }
    });
    assert_eq!(first.outcome.firmware_bytes, 4096);
    let retry = t.attempt_failed(&first.outcome).unwrap();
    assert_eq!(retry.attempt, 2);
    t.secure(BLE, &init, &image, 7, None, None);
    let second = drive(&mut t, &mut boot);
    assert!(second.outcome.complete);
    assert_eq!(t.attempt_failed(&second.outcome), None);

    let image = make_image(100);
    let init = Init::application(image.len()).encode();
    t.secure(BLE, &init, &image, 7, None, None);
    let run = drive_with(&mut t, &mut Bootloader::ble(), 1000, |n| {
        if n == 0 {
            Fate::Failed
        } else {
            Fate::Made
        }
    });
    assert!(run.outcome.complete);
    t.secure(BLE, &init, &image, 7, None, None);
    t.start(0);
    t.cancel(1);
    assert_eq!(t.next_deadline(), None);
}

/// The buttonless entry: done on the unit's Success; done when the unit drops the link after the
/// write; its refusal named; its write failed, made again, and failed twice; given up after 30 s.
/// And the attempts at entering DFU mode, each worth another, until the last.
#[test]
fn the_buttonless_entry_and_its_attempts_are_traced() {
    let mut t = TracedVerisenseDfu::new("verisense_dfu_buttonless");
    t.buttonless();
    let steps = t.start(0);
    let [Step::Write { id, .. }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    let id = *id;
    t.written(id, true, 5);
    t.received(&[0x20, 0x02, 0x01], 8);
    t.received(&[0x20, 0x01, 0x01], 10);
    assert_eq!(t.next_deadline(), None);

    t.buttonless();
    t.start(100);
    t.cancel(105);
    t.link_lost(110);

    t.buttonless();
    t.start(200);
    t.received(&[0x20, 0x01, 0x04], 210);

    t.buttonless();
    let steps = t.start(300);
    let [Step::Write { id, .. }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    let id = *id;
    t.written(id, false, 310);
    let steps = t.tick(310 + WRITE_RETRY_DELAY_MS);
    let [Step::Write { id: again, .. }] = &steps[..] else {
        panic!("{:?}", steps)
    };
    let again = *again;
    t.written(again, false, 900);

    t.buttonless();
    t.start(1000);
    t.tick(1000 + ENTER_DFU_MODE_TIMEOUT_MS - 1);
    let o = finished(&t.tick(1000 + ENTER_DFU_MODE_TIMEOUT_MS)).clone();
    assert!(o.transient);

    t.attempts(Stage::EnterDfuMode, 3);
    assert_eq!(t.attempt_failed(&o).map(|r| r.attempt), Some(2));
    assert_eq!(t.attempt_failed(&o).map(|r| r.attempt), Some(3));
    assert_eq!(t.attempt_failed(&o), None);
    t.attempts(Stage::Transfer, 0);
    assert_eq!(t.attempt_failed(&o), None);
}
