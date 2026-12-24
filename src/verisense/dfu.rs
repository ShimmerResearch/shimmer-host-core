//! A Verisense's firmware update (DFU): Nordic's Secure DFU, as the Verisense bootloader answers it
//! over USB (SLIP-framed, bootloader v3 only) and over BLE (its control point and packet
//! characteristics, both bootloaders). No I/O and no clock, as everywhere in the crate: each
//! machine here takes what the link reports and the time, and gives back the writes to make, in
//! order, one at a time.
//!
//! The rule everything here starts from is the firmware's own (verisense-firmware,
//! docs/VERISENSE_DFU_AND_PROGRAMMING.md, "Rules that prevent bricks"): fielded units pin their
//! bootloader at 0xF8000, the bootloader does not check the address an image was linked for, and
//! a bootloader linked for the other track's address that fits the region is copied there all the
//! same, bricking the unit for good. So the library sends **application-only packages and nothing
//! else** (`application_only`): a package whose init packet carries a SoftDevice or a bootloader
//! is refused before anything is sent, as the bench's DFU tools refuse it. The combined SoftDevice,
//! bootloader and application package exists for one job, the migration of units still on
//! SoftDevice S140 6.0.0, and stays with the tools made for it. A failed or interrupted
//! application update is safe: the bootloader keeps the old image until the new one is whole, or
//! stays in DFU mode to be updated again.
//!
//! The way in:
//! - **Over USB** (bootloader v3): the application's `message::write_dfu_mode()` over its USB port.
//!   A v3 unit ACKs and reboots ~300 ms later; the port goes, and the bootloader's comes up as
//!   `USB_DFU_PORT`, where `SecureDfu` runs with `Transport::Serial`. A unit on bootloader v2 NACKs
//!   (`usb_dfu_refused`), and the update goes over BLE instead. Its status says which ahead of time
//!   (`payloads::StatusPayload::usb_dfu_bootloader`).
//! - **Over BLE** (either bootloader): `message::write_dfu_mode()` turns on the application's DFU
//!   service; `ButtonlessEntry` then asks it to reboot into the bootloader, which advertises as
//!   `Verisense-DFU-XXXX` (v3) or `Verisense-BL-XXXX` (v2) (`is_bootloader_name`), where
//!   `SecureDfu` runs with `Transport::Ble`.
//!
//! One `SecureDfu` is one attempt. A link that fails it (lost, stalled, a write refused twice)
//! leaves the bootloader in place, and the next attempt goes on from what it still holds: `DfuAttempts`
//! says whether to make one, and when.

use super::message::{Command, Message, Property};

/// The DFU service, as the application and the bootloader both offer it.
pub const SERVICE_UUID: &str = "0000fe59-0000-1000-8000-00805f9b34fb";
/// The bootloader's control point: requests written with response, responses notified.
pub const CONTROL_POINT_UUID: &str = "8ec90001-f315-4f60-9fb8-838830daea50";
/// The bootloader's packet characteristic: an object's bytes, written without response.
pub const PACKET_UUID: &str = "8ec90002-f315-4f60-9fb8-838830daea50";
/// The application's buttonless DFU characteristic (without bonds): `ButtonlessEntry`.
pub const BUTTONLESS_UUID: &str = "8ec90003-f315-4f60-9fb8-838830daea50";

/// What a bootloader advertises, a MAC suffix after it: v3 `Verisense-DFU-XXXX` (its USB product
/// string too), v2 `Verisense-BL-XXXX`, which the fielded units keep for good. A host looking for
/// a unit in its bootloader matches both, and an application (`Verisense-...` otherwise) neither.
pub const BOOTLOADER_NAME_PREFIXES: [&str; 2] = ["Verisense-DFU", "Verisense-BL"];

/// Whether this advertised name is a Verisense bootloader's.
pub fn is_bootloader_name(name: &str) -> bool {
    BOOTLOADER_NAME_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// A USB device's vendor and product IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbId {
    pub vendor: u16,
    pub product: u16,
}

/// The v3 bootloader's USB CDC port in DFU mode. Not the application's (`USB_APPLICATION_PORT`),
/// so that a port picker filtering on these finds the bootloader only.
pub const USB_DFU_PORT: UsbId = UsbId {
    vendor: 0x1915,
    product: 0x521F,
};
/// The application's USB CDC port, where `message::write_dfu_mode()` is written.
pub const USB_APPLICATION_PORT: UsbId = UsbId {
    vendor: 0x1915,
    product: 0x520F,
};
/// How long to give the host's USB stack to enumerate the bootloader's port after DFU_MODE's ACK
/// (the unit reboots ~300 ms after it).
pub const USB_REENUMERATION_DELAY_MS: u64 = 2000;

/// Whether this reply to `message::write_dfu_mode()` over USB means the unit cannot take its
/// update there: a NACK of DFU_MODE, which the firmware sends when its bootloader is v2 (BLE only;
/// rebooting into it would leave the unit off the bus until its inactivity timeout). The update
/// goes over BLE instead. A NACK of any other property is not this, nor is a
/// NACK_BAD_HEADER_COMMAND, which names no property.
pub fn usb_dfu_refused(reply: &Message) -> bool {
    matches!(
        reply.command(),
        Some(Command::NackGeneric | Command::NackBadHeaderProperty)
    ) && reply.property() == Some(Property::DfuMode)
}

/// Whether `name` is a firmware package a host may open by that name: a plain `.zip` file name,
/// with no path in it (no `/`, no `\`, no `..`), so that a list of packages cannot point a host
/// outside the folder it keeps them in.
pub fn is_safe_archive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.len() > ".zip".len()
        && lower.ends_with(".zip")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
}

/// The DFU inactivity timeout of both bootloaders: idle this long in DFU mode, a bootloader
/// reboots into the application it has.
pub const BOOTLOADER_INACTIVITY_TIMEOUT_MS: u64 = 120_000;

// ---------------------------------------------------------------------------------------------
// The package

/// The firmware an init packet describes (dfu-cc.proto's `FwType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareType {
    Application,
    SoftDevice,
    Bootloader,
    SoftDeviceBootloader,
    ExternalApplication,
    Other(u64),
}

impl FirmwareType {
    fn of(value: u64) -> FirmwareType {
        match value {
            0 => FirmwareType::Application,
            1 => FirmwareType::SoftDevice,
            2 => FirmwareType::Bootloader,
            3 => FirmwareType::SoftDeviceBootloader,
            4 => FirmwareType::ExternalApplication,
            other => FirmwareType::Other(other),
        }
    }

    pub fn name(&self) -> String {
        match self {
            FirmwareType::Application => "APPLICATION".into(),
            FirmwareType::SoftDevice => "SOFTDEVICE".into(),
            FirmwareType::Bootloader => "BOOTLOADER".into(),
            FirmwareType::SoftDeviceBootloader => "SOFTDEVICE_BOOTLOADER".into(),
            FirmwareType::ExternalApplication => "EXTERNAL_APPLICATION".into(),
            FirmwareType::Other(v) => format!("type {}", v),
        }
    }
}

/// What an init packet (a package's `.dat`) says of the image beside it: the fields of its init
/// command that decide what the bootloader would do with it. The bootloader checks the rest (the
/// signature, the hash, the versions); a host does not need to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitPacket {
    /// A signed command (every package a release builds), or a bare one.
    pub signed: bool,
    pub firmware_version: Option<u32>,
    pub hardware_version: Option<u32>,
    /// The SoftDevice IDs the image runs on (0x0100 for S140 7.2.0).
    pub softdevice_required: Vec<u32>,
    /// APPLICATION where the field is absent, as the bootloader takes it.
    pub firmware_type: FirmwareType,
    pub softdevice_size: u32,
    pub bootloader_size: u32,
    pub application_size: u32,
    pub is_debug: bool,
}

/// The protobuf wire format, as far as an init packet needs it.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut value: u64 = 0;
        for shift in (0..64).step_by(7) {
            let byte = *self
                .bytes
                .get(self.at)
                .ok_or("the init packet ends inside a number")?;
            self.at += 1;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err("the init packet has a number longer than 64 bits".into())
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .filter(|end| *end <= self.bytes.len())
            .ok_or("the init packet ends inside a field")?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    /// The next field's number and value; None at the end.
    fn field(&mut self) -> Result<Option<(u64, Field<'a>)>, String> {
        if self.at == self.bytes.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let number = key >> 3;
        let field = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => {
                self.take(8)?;
                Field::Fixed
            }
            2 => {
                let n = self.varint()?;
                let n = usize::try_from(n).map_err(|_| "the init packet has a field too long")?;
                Field::Bytes(self.take(n)?)
            }
            5 => {
                self.take(4)?;
                Field::Fixed
            }
            other => {
                return Err(format!(
                    "the init packet has a field of wire type {}, which it never holds",
                    other
                ))
            }
        };
        Ok(Some((number, field)))
    }
}

fn as_u32(value: u64, what: &str) -> Result<u32, String> {
    u32::try_from(value).map_err(|_| format!("the init packet's {} does not fit 32 bits", what))
}

impl InitPacket {
    /// Reads a package's init packet: a `Packet` holding a `SignedCommand` (or a bare `Command`)
    /// whose op code is INIT. Refused if it is not one.
    pub fn parse(bytes: &[u8]) -> Result<InitPacket, String> {
        let mut command = None;
        let mut signed = false;
        let mut packet = Reader::new(bytes);
        while let Some((number, field)) = packet.field()? {
            match (number, field) {
                (1, Field::Bytes(b)) if command.is_none() => command = Some(b),
                (2, Field::Bytes(b)) => {
                    let mut signed_command = Reader::new(b);
                    while let Some((n, f)) = signed_command.field()? {
                        if let (1, Field::Bytes(c)) = (n, f) {
                            command = Some(c);
                            signed = true;
                        }
                    }
                }
                _ => {}
            }
        }
        let command = command.ok_or("the init packet holds no command")?;
        let mut op_code = None;
        let mut init = None;
        let mut reader = Reader::new(command);
        while let Some((number, field)) = reader.field()? {
            match (number, field) {
                (1, Field::Varint(v)) => op_code = Some(v),
                (2, Field::Bytes(b)) => init = Some(b),
                _ => {}
            }
        }
        if op_code != Some(1) {
            return Err(match op_code {
                Some(v) => format!("the init packet's command is op code {}, not INIT", v),
                None => "the init packet's command has no op code".into(),
            });
        }
        let init = init.ok_or("the init packet's INIT command holds no init")?;
        let mut p = InitPacket {
            signed,
            firmware_version: None,
            hardware_version: None,
            softdevice_required: Vec::new(),
            firmware_type: FirmwareType::Application,
            softdevice_size: 0,
            bootloader_size: 0,
            application_size: 0,
            is_debug: false,
        };
        let mut reader = Reader::new(init);
        while let Some((number, field)) = reader.field()? {
            match (number, field) {
                (1, Field::Varint(v)) => p.firmware_version = Some(as_u32(v, "fw_version")?),
                (2, Field::Varint(v)) => p.hardware_version = Some(as_u32(v, "hw_version")?),
                (3, Field::Varint(v)) => p.softdevice_required.push(as_u32(v, "sd_req")?),
                (3, Field::Bytes(b)) => {
                    let mut packed = Reader::new(b);
                    while packed.at < b.len() {
                        p.softdevice_required
                            .push(as_u32(packed.varint()?, "sd_req")?);
                    }
                }
                (4, Field::Varint(v)) => p.firmware_type = FirmwareType::of(v),
                (5, Field::Varint(v)) => p.softdevice_size = as_u32(v, "sd_size")?,
                (6, Field::Varint(v)) => p.bootloader_size = as_u32(v, "bl_size")?,
                (7, Field::Varint(v)) => p.application_size = as_u32(v, "app_size")?,
                (9, Field::Varint(v)) => p.is_debug = v != 0,
                _ => {}
            }
        }
        Ok(p)
    }
}

/// The package's init packet, if it is one the library sends: an application and nothing else,
/// whose size is the image's. Refused, saying why, if its type is not APPLICATION or it carries a
/// SoftDevice or a bootloader (the brick rule, in this module's doc), or if the image beside it
/// is not the one it describes. Every `SecureDfu` checks its package this way before sending
/// anything; a host checks it here before it asks the unit into DFU mode.
pub fn application_only(init: &[u8], image: &[u8]) -> Result<InitPacket, String> {
    let p = InitPacket::parse(init)?;
    if p.firmware_type != FirmwareType::Application
        || p.softdevice_size != 0
        || p.bootloader_size != 0
    {
        return Err(format!(
            "refused: the package is {} (SoftDevice {} bytes, bootloader {} bytes), and only \
             application-only packages are sent. A bootloader in an update can brick a fielded \
             unit; the combined package is for migrating units on S140 6.0.0, with its own tools",
            p.firmware_type.name(),
            p.softdevice_size,
            p.bootloader_size
        ));
    }
    if image.is_empty() {
        return Err("refused: the image is empty".into());
    }
    if p.application_size as usize != image.len() {
        return Err(format!(
            "refused: the init packet describes an application of {} bytes, and the image is {}",
            p.application_size,
            image.len()
        ));
    }
    Ok(p)
}

// ---------------------------------------------------------------------------------------------
// SLIP and the CRC

/// SLIP (RFC 1055), which frames the serial DFU's requests and responses.
pub mod slip {
    pub const END: u8 = 0xC0;
    pub const ESC: u8 = 0xDB;
    pub const ESC_END: u8 = 0xDC;
    pub const ESC_ESC: u8 = 0xDD;

    /// One frame, END and ESC escaped, an END after it and none before (as Nordic's encoder).
    pub fn encode(frame: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(frame.len() + 2);
        for &byte in frame {
            match byte {
                END => out.extend_from_slice(&[ESC, ESC_END]),
                ESC => out.extend_from_slice(&[ESC, ESC_ESC]),
                other => out.push(other),
            }
        }
        out.push(END);
        out
    }

    /// Joins frames from bytes in whatever pieces they arrive. Empty frames (ENDs back to back)
    /// are dropped, as Nordic's decoder drops them. An ESC before anything but ESC_END or ESC_ESC
    /// leaves the byte as it is, so that a corrupt frame fails its response's checks rather than
    /// losing its place.
    #[derive(Debug, Default)]
    pub struct Decoder {
        frame: Vec<u8>,
        escaped: bool,
    }

    impl Decoder {
        pub fn new() -> Self {
            Decoder::default()
        }

        /// Every frame these bytes complete.
        pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
            let mut frames = Vec::new();
            for &byte in bytes {
                if self.escaped {
                    self.escaped = false;
                    self.frame.push(match byte {
                        ESC_END => END,
                        ESC_ESC => ESC,
                        other => other,
                    });
                } else if byte == ESC {
                    self.escaped = true;
                } else if byte == END {
                    if !self.frame.is_empty() {
                        frames.push(std::mem::take(&mut self.frame));
                    }
                } else {
                    self.frame.push(byte);
                }
            }
            frames
        }

        pub fn reset(&mut self) {
            self.frame.clear();
            self.escaped = false;
        }
    }
}

/// CRC-32 (IEEE 802.3, as zlib), which the bootloader reports of what it has taken.
pub fn crc32(data: &[u8]) -> u32 {
    crc32_from(0, data)
}

/// `crc32` continued: `crc32_from(crc32(a), b)` is `crc32` of `a` then `b`.
pub fn crc32_from(seed: u32, data: &[u8]) -> u32 {
    let mut c = !seed;
    for &byte in data {
        c ^= u32::from(byte);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

// ---------------------------------------------------------------------------------------------
// Secure DFU

/// The requests' op codes: the control point's over BLE, a frame's first byte over USB.
pub mod op {
    pub const CREATE: u8 = 0x01;
    pub const RECEIPT_NOTIF_SET: u8 = 0x02;
    pub const CRC_GET: u8 = 0x03;
    pub const EXECUTE: u8 = 0x04;
    pub const SELECT: u8 = 0x06;
    /// Serial only.
    pub const MTU_GET: u8 = 0x07;
    /// Serial only: an object's bytes (over BLE they go to the packet characteristic).
    pub const WRITE: u8 = 0x08;
    pub const PING: u8 = 0x09;
    /// A response's first byte, then the op code it answers and its result.
    pub const RESPONSE: u8 = 0x60;

    pub fn name(op: u8) -> String {
        match op {
            CREATE => "CREATE".into(),
            RECEIPT_NOTIF_SET => "RECEIPT_NOTIF_SET".into(),
            CRC_GET => "CRC_GET".into(),
            EXECUTE => "EXECUTE".into(),
            SELECT => "SELECT".into(),
            MTU_GET => "MTU_GET".into(),
            WRITE => "WRITE".into(),
            PING => "PING".into(),
            other => format!("0x{:02x}", other),
        }
    }
}

/// The objects a transfer creates: the init packet (a command object) and the image's data.
pub mod object_type {
    pub const COMMAND: u8 = 0x01;
    pub const DATA: u8 = 0x02;
}

/// A response's result code (nrf_dfu_result_t), by name.
pub fn result_name(result: u8) -> Option<&'static str> {
    Some(match result {
        0x00 => "Invalid opcode",
        0x01 => "Success",
        0x02 => "Opcode not supported",
        0x03 => "Invalid parameter",
        0x04 => "Insufficient resources",
        0x05 => "Invalid object",
        0x07 => "Unsupported object type",
        0x08 => "Operation not permitted",
        0x0A => "Operation failed",
        0x0B => "Extended error",
        _ => return None,
    })
}

/// The extended error that follows result 0x0B (nrf_dfu_ext_error_code_t), by name.
pub fn extended_error_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x00 => "No error",
        0x01 => "Invalid error code",
        0x02 => "Wrong command format",
        0x03 => "Unknown command",
        0x04 => "Init command invalid",
        0x05 => "Firmware version too low",
        0x06 => "Hardware version mismatch",
        0x07 => "SoftDevice version mismatch",
        0x08 => "Signature missing",
        0x09 => "Wrong hash type",
        0x0A => "Hash calculation failed",
        0x0B => "Wrong signature type",
        0x0C => "Signature verification failed",
        0x0D => "Insufficient space",
        _ => return None,
    })
}

/// How long a request may go unanswered, or a write unreported. The EXECUTE of the last object
/// covers the bootloader's check of the signature and can take seconds.
pub const REQUEST_TIMEOUT_MS: u64 = 15_000;
/// How often an object is sent before its CRC's failing ends the attempt.
pub const OBJECT_ATTEMPTS: u32 = 3;
/// How long after a write fails it is made again, once.
pub const WRITE_RETRY_DELAY_MS: u64 = 500;
/// The gap a BLE host leaves between the packet writes of an object, so as not to outrun the
/// unit: written without response, a packet sent too soon can be lost, its object's CRC then
/// fails, and the object is sent again. 0 sends them as fast as the link takes them.
pub const BLE_PACKET_GAP_MS: u64 = 10;

/// The link a `SecureDfu` runs over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// The v3 bootloader's USB port (`USB_DFU_PORT`): SLIP frames on one byte stream; a PING
    /// first, and the write size from the bootloader's MTU.
    Serial,
    /// The bootloader's DFU service over BLE: requests to the control point, an object's bytes
    /// to the packet characteristic, `write_size` at a time (the ATT MTU less 3), `packet_gap_ms`
    /// apart.
    Ble {
        write_size: usize,
        packet_gap_ms: u64,
    },
}

/// Where a write goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The serial port.
    Serial,
    /// The control point, with response.
    ControlPoint,
    /// The packet characteristic, without response.
    Packet,
    /// The application's buttonless DFU characteristic, with response.
    Buttonless,
}

/// What a transfer is sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Init,
    Firmware,
}

/// How an attempt ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Done: the bootloader executed the image's last object (it is now checking and activating
    /// it, and drops the link), or, for `ButtonlessEntry`, the unit is rebooting into its
    /// bootloader.
    pub complete: bool,
    /// The host stopped it.
    pub cancelled: bool,
    /// Worth another attempt: the link's trouble (lost, stalled, a write that failed twice), not
    /// the bootloader's refusal or a package it cannot take.
    pub transient: bool,
    pub message: String,
    /// The bootloader's result code, when it refused a request.
    pub result: Option<u8>,
    /// Its extended error, when the result was 0x0B.
    pub extended_error: Option<u8>,
    /// The image's bytes the bootloader has executed.
    pub firmware_bytes: usize,
}

/// What the link is to do, or to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Make this write and report it with `written(id, ...)`. One at a time: the next comes only
    /// once this one is reported, or its response has arrived.
    Write {
        id: u32,
        channel: Channel,
        bytes: Vec<u8>,
    },
    /// `sent` of `total` bytes of this object are written.
    Progress {
        object: Object,
        sent: usize,
        total: usize,
    },
    /// What a person watching is told.
    Status(String),
    /// Protocol detail: an object sent again, a frame ignored. Not for the person watching; an
    /// object sent again is routine over BLE.
    Log(String),
    Finished(Outcome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ping,
    Prn,
    Mtu,
    SelectInit,
    CreateInit,
    WriteInit,
    CrcInit,
    ExecuteInit,
    SelectData,
    /// The whole image was there already: its last object executed.
    ExecuteWhole,
    Create,
    WriteObject,
    CrcObject,
    ExecuteObject,
}

#[derive(Debug, Clone)]
struct InFlight {
    id: u32,
    channel: Channel,
    bytes: Vec<u8>,
    /// The op code whose response is awaited; None for an object's bytes.
    op: Option<u8>,
    written: bool,
    retried: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Running,
    Done,
}

/// One attempt at sending an application image (its init packet, then its data) to a Verisense
/// bootloader. Its package must be application-only (`application_only`); `start` ends it
/// otherwise, before anything is sent.
///
/// An attempt asks the bootloader what it holds first (SELECT): the init packet is sent only if it is
/// not there already, and the image resumes at the object it had reached, if what the bootloader holds
/// is this image's start (its CRC says so); if not, the object it was taking is sent again from its
/// start. A Verisense's keeps an executed init packet, in its flash, but how far the image was only
/// until the link ends (`nrf_dfu_settings_reinit()`, with `NRF_DFU_SAVE_PROGRESS_IN_FLASH` 0): after a
/// lost link the image starts again. Each object is checked by its CRC before it is executed, and sent
/// again if that fails, up to `OBJECT_ATTEMPTS` times.
#[derive(Debug)]
pub struct SecureDfu {
    transport: Transport,
    init: Vec<u8>,
    image: Vec<u8>,
    object_attempts: u32,
    request_timeout_ms: u64,
    state: State,
    phase: Phase,
    next_id: u32,
    in_flight: Option<InFlight>,
    /// A failed write to make again at this time.
    retry_at: Option<u64>,
    /// The next packet write is held until this time (`Transport::Ble`'s gap).
    hold_until: Option<u64>,
    deadline: Option<u64>,
    decoder: slip::Decoder,
    write_size: usize,
    ping_id: u8,
    max_object: usize,
    /// The object being sent: where it starts in the image, how long it is, how much is written,
    /// and which sending of it this is.
    object_start: usize,
    object_len: usize,
    object_written: usize,
    object_attempt: u32,
    executed: usize,
    init_written: usize,
}

impl SecureDfu {
    /// An attempt with this package's init packet and image. `ping_id` is the PING's id over USB
    /// (any byte; a host may pass a random one so that a stale reply cannot match it).
    pub fn new(transport: Transport, init: &[u8], image: &[u8], ping_id: u8) -> SecureDfu {
        SecureDfu {
            transport,
            init: init.to_vec(),
            image: image.to_vec(),
            object_attempts: OBJECT_ATTEMPTS,
            request_timeout_ms: REQUEST_TIMEOUT_MS,
            state: State::Idle,
            phase: Phase::Ping,
            next_id: 1,
            in_flight: None,
            retry_at: None,
            hold_until: None,
            deadline: None,
            decoder: slip::Decoder::new(),
            write_size: match transport {
                Transport::Serial => 0,
                Transport::Ble { write_size, .. } => write_size,
            },
            ping_id,
            max_object: 0,
            object_start: 0,
            object_len: 0,
            object_written: 0,
            object_attempt: 0,
            executed: 0,
            init_written: 0,
        }
    }

    /// How often an object is sent before its CRC's failing ends the attempt (at least once).
    pub fn with_object_attempts(mut self, attempts: u32) -> Self {
        self.object_attempts = attempts.max(1);
        self
    }

    /// How long a request may go unanswered (at least 1 ms).
    pub fn with_request_timeout(mut self, ms: u64) -> Self {
        self.request_timeout_ms = ms.max(1);
        self
    }

    /// The most bytes in one write of an object's data: over BLE the transport's; over USB,
    /// once the bootloader has given its MTU, what a WRITE frame of that MTU holds however SLIP
    /// escapes it (nrfutil's `(mtu - 1) / 2 - 1`: 1024 for 2051). 0 before.
    pub fn write_size(&self) -> usize {
        self.write_size
    }

    /// When to `tick` next, on the monotonic clock; None for no deadline.
    pub fn next_deadline(&self) -> Option<u64> {
        if self.state != State::Running {
            return None;
        }
        [self.deadline, self.retry_at, self.hold_until]
            .into_iter()
            .flatten()
            .min()
    }

    /// Starts the attempt; the link is open (the port, or the bootloader's control point with its
    /// notifications on). A package that is not application-only finishes it here.
    pub fn start(&mut self, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Idle {
            return out;
        }
        self.state = State::Running;
        if let Err(why) = application_only(&self.init, &self.image) {
            self.finish(&mut out, false, false, why);
            return out;
        }
        if let Transport::Ble { write_size: 0, .. } = self.transport {
            self.finish(&mut out, false, false, "a BLE write size of 0 bytes".into());
            return out;
        }
        self.decoder.reset();
        match self.transport {
            Transport::Serial => {
                self.phase = Phase::Ping;
                self.request(&mut out, now_ms, op::PING, &[self.ping_id]);
            }
            Transport::Ble { .. } => self.prn(&mut out, now_ms),
        }
        out
    }

    /// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one control point
    /// notification.
    pub fn received(&mut self, bytes: &[u8], now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Running {
            return out;
        }
        let frames = match self.transport {
            Transport::Serial => self.decoder.push(bytes),
            Transport::Ble { .. } => vec![bytes.to_vec()],
        };
        for frame in frames {
            if self.state != State::Running {
                break;
            }
            self.on_frame(&mut out, &frame, now_ms);
        }
        out
    }

    /// The write `id` was made (`ok`), or failed. A failed write is made again once,
    /// `WRITE_RETRY_DELAY_MS` later; a second failure ends the attempt, worth another.
    pub fn written(&mut self, id: u32, ok: bool, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Running {
            return out;
        }
        let Some(flight) = self.in_flight.as_mut().filter(|f| f.id == id) else {
            return out;
        };
        if !ok {
            if flight.retried {
                let what = flight.op.map(op::name).unwrap_or_else(|| "data".into());
                self.finish(
                    &mut out,
                    false,
                    true,
                    format!("the DFU {} write failed twice", what),
                );
            } else {
                self.retry_at = Some(now_ms + WRITE_RETRY_DELAY_MS);
                self.deadline = None;
                out.push(Step::Log(format!(
                    "a write failed; making it again in {} ms",
                    WRITE_RETRY_DELAY_MS
                )));
            }
            return out;
        }
        flight.written = true;
        if flight.op.is_none() {
            self.in_flight = None;
            self.deadline = None;
            self.data_written(&mut out, now_ms);
        }
        out
    }

    /// The link went (the port closed, the device disconnected): the attempt ends, worth another.
    pub fn link_lost(&mut self, now_ms: u64) -> Vec<Step> {
        let _ = now_ms;
        let mut out = Vec::new();
        if self.state == State::Running {
            self.finish(&mut out, false, true, "the link to the bootloader was lost".into());
        }
        out
    }

    /// Stops the attempt. The bootloader keeps what it has executed, and returns to the unit's
    /// application after its inactivity timeout if nothing more comes.
    pub fn cancel(&mut self, now_ms: u64) -> Vec<Step> {
        let _ = now_ms;
        let mut out = Vec::new();
        if self.state == State::Running {
            self.state = State::Done;
            self.in_flight = None;
            out.push(Step::Finished(Outcome {
                complete: false,
                cancelled: true,
                transient: false,
                message: "cancelled".into(),
                result: None,
                extended_error: None,
                firmware_bytes: self.executed,
            }));
        }
        out
    }

    /// The deadline has come.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Running {
            return out;
        }
        if self.retry_at.is_some_and(|at| now_ms >= at) {
            self.retry_at = None;
            let id = self.next_id;
            self.next_id += 1;
            if let Some(flight) = self.in_flight.as_mut() {
                flight.id = id;
                flight.retried = true;
                flight.written = false;
                out.push(Step::Write {
                    id,
                    channel: flight.channel,
                    bytes: flight.bytes.clone(),
                });
                self.deadline = Some(now_ms + self.request_timeout_ms);
            }
            return out;
        }
        if self.hold_until.is_some_and(|at| now_ms >= at) {
            self.hold_until = None;
            self.write_object_slice(&mut out, now_ms);
            return out;
        }
        if self.deadline.is_some_and(|at| now_ms >= at) {
            let what = match &self.in_flight {
                Some(InFlight { op: Some(op), .. }) => op::name(*op),
                _ => "data write".into(),
            };
            self.finish(
                &mut out,
                false,
                true,
                format!(
                    "DFU {} timed out after {} ms",
                    what, self.request_timeout_ms
                ),
            );
        }
        out
    }

    // -- the protocol's steps -------------------------------------------------------------------

    fn prn(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        // No receipts: each object's CRC is asked for before it is executed.
        self.phase = Phase::Prn;
        self.request(out, now_ms, op::RECEIPT_NOTIF_SET, &[0, 0]);
    }

    fn select_init(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        out.push(Step::Status("Transferring init packet...".into()));
        self.phase = Phase::SelectInit;
        self.request(out, now_ms, op::SELECT, &[object_type::COMMAND]);
    }

    fn on_response(&mut self, out: &mut Vec<Step>, payload: &[u8], now_ms: u64) {
        match self.phase {
            Phase::Ping => {
                if payload.first() != Some(&self.ping_id) {
                    let got = payload
                        .first()
                        .map(|b| b.to_string())
                        .unwrap_or_else(|| "nothing".into());
                    self.finish(
                        out,
                        false,
                        false,
                        format!("DFU ping mismatch (sent {}, got {})", self.ping_id, got),
                    );
                    return;
                }
                self.prn(out, now_ms);
            }
            Phase::Prn => match self.transport {
                Transport::Serial => {
                    self.phase = Phase::Mtu;
                    self.request(out, now_ms, op::MTU_GET, &[]);
                }
                Transport::Ble { .. } => self.select_init(out, now_ms),
            },
            Phase::Mtu => {
                if payload.len() < 2 {
                    self.finish(out, false, false, "DFU MTU response too short".into());
                    return;
                }
                let mtu = usize::from(u16::from_le_bytes([payload[0], payload[1]]));
                self.write_size = (mtu.saturating_sub(1) / 2).saturating_sub(1);
                if self.write_size < 1 {
                    self.finish(out, false, false, format!("DFU MTU unusable ({})", mtu));
                    return;
                }
                out.push(Step::Log(format!(
                    "serial DFU ready: mtu={} write size={}",
                    mtu, self.write_size
                )));
                self.select_init(out, now_ms);
            }
            Phase::SelectInit => {
                let Some((max, offset, crc)) = self.select_reply(out, payload) else {
                    return;
                };
                if offset == self.init.len() && crc == crc32(&self.init) {
                    out.push(Step::Log(
                        "the init packet is there already; executing it".into(),
                    ));
                    self.phase = Phase::ExecuteInit;
                    self.request(out, now_ms, op::EXECUTE, &[]);
                    return;
                }
                if self.init.len() > max {
                    let why = format!("Init packet too large ({} > {})", self.init.len(), max);
                    self.finish(out, false, false, why);
                    return;
                }
                self.phase = Phase::CreateInit;
                let mut params = vec![object_type::COMMAND];
                params.extend_from_slice(&(self.init.len() as u32).to_le_bytes());
                self.request(out, now_ms, op::CREATE, &params);
            }
            Phase::CreateInit => {
                self.phase = Phase::WriteInit;
                self.init_written = 0;
                self.write_init_slice(out, now_ms);
            }
            Phase::CrcInit => {
                let Some((offset, crc)) = self.crc_reply(out, payload) else {
                    return;
                };
                if offset != self.init.len() || crc != crc32(&self.init) {
                    let why = format!(
                        "Init packet CRC mismatch (offset {}/{}, crc 0x{:x})",
                        offset,
                        self.init.len(),
                        crc
                    );
                    self.finish(out, false, false, why);
                    return;
                }
                self.phase = Phase::ExecuteInit;
                self.request(out, now_ms, op::EXECUTE, &[]);
            }
            Phase::ExecuteInit => {
                self.phase = Phase::SelectData;
                self.request(out, now_ms, op::SELECT, &[object_type::DATA]);
            }
            Phase::SelectData => {
                let Some((max, offset, crc)) = self.select_reply(out, payload) else {
                    return;
                };
                if max == 0 {
                    let why = "the bootloader gives a data object of 0 bytes".into();
                    self.finish(out, false, false, why);
                    return;
                }
                self.max_object = max;
                self.begin_firmware(out, offset, crc, now_ms);
            }
            Phase::ExecuteWhole => {
                self.executed = self.image.len();
                out.push(Step::Status("Firmware transfer complete.".into()));
                self.finish(out, true, false, "the image is sent".into());
            }
            Phase::Create => {
                self.phase = Phase::WriteObject;
                self.object_written = 0;
                self.write_object_slice(out, now_ms);
            }
            Phase::CrcObject => {
                let Some((offset, crc)) = self.crc_reply(out, payload) else {
                    return;
                };
                let end = self.object_start + self.object_len;
                if offset == end && crc == crc32(&self.image[..end]) {
                    self.phase = Phase::ExecuteObject;
                    self.request(out, now_ms, op::EXECUTE, &[]);
                    return;
                }
                if self.object_attempt >= self.object_attempts {
                    let why = format!(
                        "Object CRC mismatch at {} (device offset {}, crc 0x{:x})",
                        self.object_start, offset, crc
                    );
                    self.finish(out, false, false, why);
                    return;
                }
                self.object_attempt += 1;
                out.push(Step::Log(format!(
                    "sending the object at {} again (attempt {} of {})",
                    self.object_start, self.object_attempt, self.object_attempts
                )));
                self.create_object(out, now_ms);
            }
            Phase::ExecuteObject => {
                self.executed = self.object_start + self.object_len;
                if self.executed >= self.image.len() {
                    out.push(Step::Status("Firmware transfer complete.".into()));
                    self.finish(out, true, false, "the image is sent".into());
                    return;
                }
                self.object_start = self.executed;
                self.object_attempt = 1;
                self.create_object(out, now_ms);
            }
            Phase::WriteInit | Phase::WriteObject => {}
        }
    }

    /// Where to start the image, from what the bootloader says it holds (`offset` bytes, of
    /// this CRC). Only the object it has not executed can be sent again: CREATE makes an object
    /// where the bootloader's last executed one ends.
    fn begin_firmware(&mut self, out: &mut Vec<Step>, offset: usize, crc: u32, now_ms: u64) {
        let len = self.image.len();
        let max = self.max_object;
        let mut start = 0;
        if offset > 0 && offset <= len {
            let prefix_matches = crc32(&self.image[..offset]) == crc;
            if prefix_matches && offset == len {
                out.push(Step::Log(
                    "the image is there already; executing its last object".into(),
                ));
                self.phase = Phase::ExecuteWhole;
                self.request(out, now_ms, op::EXECUTE, &[]);
                return;
            }
            if prefix_matches {
                start = offset - offset % max;
            } else {
                let remainder = offset % max;
                start = offset
                    - if remainder != 0 {
                        remainder
                    } else {
                        max.min(offset)
                    };
                out.push(Step::Log(format!(
                    "what the bootloader holds is not this image's at {}; starting again at {}",
                    offset, start
                )));
            }
            if start > 0 {
                out.push(Step::Status(format!(
                    "Resuming firmware transfer at {} bytes...",
                    start
                )));
            }
        }
        self.executed = start;
        out.push(Step::Status("Transferring firmware image...".into()));
        out.push(Step::Progress {
            object: Object::Firmware,
            sent: start,
            total: len,
        });
        self.object_start = start;
        self.object_attempt = 1;
        self.create_object(out, now_ms);
    }

    fn create_object(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        self.object_len = self.max_object.min(self.image.len() - self.object_start);
        self.phase = Phase::Create;
        let mut params = vec![object_type::DATA];
        params.extend_from_slice(&(self.object_len as u32).to_le_bytes());
        self.request(out, now_ms, op::CREATE, &params);
    }

    fn write_init_slice(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        let from = self.init_written;
        let to = (from + self.write_size).min(self.init.len());
        let slice = self.init[from..to].to_vec();
        self.data(out, now_ms, &slice);
    }

    fn write_object_slice(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        let from = self.object_start + self.object_written;
        let to = (from + self.write_size).min(self.object_start + self.object_len);
        let slice = self.image[from..to].to_vec();
        self.data(out, now_ms, &slice);
    }

    /// A data write was made: its progress, then the next, or the object's CRC.
    fn data_written(&mut self, out: &mut Vec<Step>, now_ms: u64) {
        match self.phase {
            Phase::WriteInit => {
                self.init_written = (self.init_written + self.write_size).min(self.init.len());
                out.push(Step::Progress {
                    object: Object::Init,
                    sent: self.init_written,
                    total: self.init.len(),
                });
                if self.init_written < self.init.len() {
                    self.write_init_slice(out, now_ms);
                } else {
                    self.phase = Phase::CrcInit;
                    self.request(out, now_ms, op::CRC_GET, &[]);
                }
            }
            Phase::WriteObject => {
                self.object_written = (self.object_written + self.write_size).min(self.object_len);
                out.push(Step::Progress {
                    object: Object::Firmware,
                    sent: self.object_start + self.object_written,
                    total: self.image.len(),
                });
                if self.object_written < self.object_len {
                    match self.transport {
                        Transport::Ble {
                            packet_gap_ms: gap, ..
                        } if gap > 0 => self.hold_until = Some(now_ms + gap),
                        _ => self.write_object_slice(out, now_ms),
                    }
                } else {
                    self.phase = Phase::CrcObject;
                    self.request(out, now_ms, op::CRC_GET, &[]);
                }
            }
            _ => {}
        }
    }

    // -- framing ---------------------------------------------------------------------------------

    fn request(&mut self, out: &mut Vec<Step>, now_ms: u64, opcode: u8, params: &[u8]) {
        let mut frame = Vec::with_capacity(1 + params.len());
        frame.push(opcode);
        frame.extend_from_slice(params);
        let (channel, bytes) = match self.transport {
            Transport::Serial => (Channel::Serial, slip::encode(&frame)),
            Transport::Ble { .. } => (Channel::ControlPoint, frame),
        };
        self.emit(out, now_ms, channel, bytes, Some(opcode));
    }

    fn data(&mut self, out: &mut Vec<Step>, now_ms: u64, slice: &[u8]) {
        let (channel, bytes) = match self.transport {
            Transport::Serial => {
                let mut frame = Vec::with_capacity(1 + slice.len());
                frame.push(op::WRITE);
                frame.extend_from_slice(slice);
                (Channel::Serial, slip::encode(&frame))
            }
            Transport::Ble { .. } => (Channel::Packet, slice.to_vec()),
        };
        self.emit(out, now_ms, channel, bytes, None);
    }

    fn emit(
        &mut self,
        out: &mut Vec<Step>,
        now_ms: u64,
        channel: Channel,
        bytes: Vec<u8>,
        op: Option<u8>,
    ) {
        let id = self.next_id;
        self.next_id += 1;
        self.in_flight = Some(InFlight {
            id,
            channel,
            bytes: bytes.clone(),
            op,
            written: false,
            retried: false,
        });
        self.retry_at = None;
        self.deadline = Some(now_ms + self.request_timeout_ms);
        out.push(Step::Write { id, channel, bytes });
    }

    fn on_frame(&mut self, out: &mut Vec<Step>, frame: &[u8], now_ms: u64) {
        let awaited = match &self.in_flight {
            Some(InFlight { op: Some(op), .. }) => *op,
            _ => {
                out.push(Step::Log(format!(
                    "a DFU frame of {} bytes, with no request waiting for it",
                    frame.len()
                )));
                return;
            }
        };
        if frame.len() < 3 || frame[0] != op::RESPONSE || frame[1] != awaited {
            let head: Vec<String> = frame.iter().take(4).map(|b| format!("0x{:02x}", b)).collect();
            out.push(Step::Log(format!(
                "a DFU frame [{}...] ignored while waiting for {}",
                head.join(", "),
                op::name(awaited)
            )));
            return;
        }
        self.in_flight = None;
        self.retry_at = None;
        self.deadline = None;
        let result = frame[2];
        if result == 0x01 {
            self.on_response(out, &frame[3..], now_ms);
            return;
        }
        let extended = (result == 0x0B).then(|| frame.get(3).copied()).flatten();
        let message = match extended {
            Some(code) => extended_error_name(code)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Extended error 0x{:x}", code)),
            None => result_name(result)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Unknown result 0x{:x}", result)),
        };
        self.state = State::Done;
        out.push(Step::Finished(Outcome {
            complete: false,
            cancelled: false,
            transient: false,
            message: format!("DFU {} failed: {}", op::name(awaited), message),
            result: Some(result),
            extended_error: extended,
            firmware_bytes: self.executed,
        }));
    }

    fn select_reply(&mut self, out: &mut Vec<Step>, p: &[u8]) -> Option<(usize, usize, u32)> {
        if p.len() < 12 {
            self.finish(out, false, false, "DFU select response too short".into());
            return None;
        }
        Some((u32le(p, 0) as usize, u32le(p, 4) as usize, u32le(p, 8)))
    }

    fn crc_reply(&mut self, out: &mut Vec<Step>, p: &[u8]) -> Option<(usize, u32)> {
        if p.len() < 8 {
            self.finish(out, false, false, "DFU CRC response too short".into());
            return None;
        }
        Some((u32le(p, 0) as usize, u32le(p, 4)))
    }

    fn finish(&mut self, out: &mut Vec<Step>, complete: bool, transient: bool, message: String) {
        self.state = State::Done;
        self.in_flight = None;
        self.retry_at = None;
        self.hold_until = None;
        self.deadline = None;
        out.push(Step::Finished(Outcome {
            complete,
            cancelled: false,
            transient,
            message,
            result: None,
            extended_error: None,
            firmware_bytes: self.executed,
        }));
    }
}

fn u32le(p: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]])
}

// ---------------------------------------------------------------------------------------------
// Into the bootloader over BLE

/// How long the buttonless entry may take: the write, and its answer or the unit's going.
pub const ENTER_DFU_MODE_TIMEOUT_MS: u64 = 30_000;

/// The buttonless characteristic's request to reboot into the bootloader.
pub const ENTER_BOOTLOADER: [u8; 1] = [0x01];
/// A buttonless response's first byte, then the request's op code and its result.
pub const BUTTONLESS_RESPONSE: u8 = 0x20;

/// A buttonless response's result code (ble_dfu.h, DFU_RSP_*), by name.
pub fn buttonless_result_name(result: u8) -> Option<&'static str> {
    Some(match result {
        0x01 => "Success",
        0x02 => "Op code not supported",
        0x04 => "Operation failed",
        0x05 => "Advertising name invalid",
        0x06 => "Busy",
        0x07 => "Not bonded",
        _ => return None,
    })
}

/// Asks a unit's application, over BLE, to reboot into its bootloader: ENTER_BOOTLOADER written
/// to its buttonless DFU characteristic (`BUTTONLESS_UUID`, there once the application's DFU
/// service is on: `message::write_dfu_mode()`), with its indications on. Done when the unit
/// answers Success, or when it drops the link after the write, as it does to reboot. The host then
/// looks for its bootloader by name (`is_bootloader_name`) and runs `SecureDfu` over BLE.
#[derive(Debug)]
pub struct ButtonlessEntry {
    state: State,
    in_flight: Option<InFlight>,
    sent: bool,
    retry_at: Option<u64>,
    deadline: Option<u64>,
    next_id: u32,
}

impl Default for ButtonlessEntry {
    fn default() -> Self {
        ButtonlessEntry::new()
    }
}

impl ButtonlessEntry {
    pub fn new() -> Self {
        ButtonlessEntry {
            state: State::Idle,
            in_flight: None,
            sent: false,
            retry_at: None,
            deadline: None,
            next_id: 1,
        }
    }

    pub fn next_deadline(&self) -> Option<u64> {
        if self.state != State::Running {
            return None;
        }
        [self.deadline, self.retry_at].into_iter().flatten().min()
    }

    /// The characteristic is found and its indications are on.
    pub fn start(&mut self, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Idle {
            return out;
        }
        self.state = State::Running;
        self.deadline = Some(now_ms + ENTER_DFU_MODE_TIMEOUT_MS);
        self.write(&mut out);
        out
    }

    pub fn written(&mut self, id: u32, ok: bool, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Running {
            return out;
        }
        let Some(flight) = self.in_flight.as_mut().filter(|f| f.id == id) else {
            return out;
        };
        if ok {
            flight.written = true;
            return out;
        }
        // It did not go.
        self.sent = false;
        if flight.retried {
            self.end(&mut out, false, true, "the DFU mode request's write failed twice".into());
        } else {
            flight.retried = true;
            self.retry_at = Some(now_ms + WRITE_RETRY_DELAY_MS);
        }
        out
    }

    /// An indication from the buttonless characteristic.
    pub fn received(&mut self, bytes: &[u8], now_ms: u64) -> Vec<Step> {
        let _ = now_ms;
        let mut out = Vec::new();
        if self.state != State::Running || self.in_flight.is_none() {
            return out;
        }
        if bytes.len() < 3 || bytes[0] != BUTTONLESS_RESPONSE || bytes[1] != ENTER_BOOTLOADER[0] {
            out.push(Step::Log(format!(
                "a buttonless indication of {} bytes ignored",
                bytes.len()
            )));
            return out;
        }
        if bytes[2] == 0x01 {
            self.end(&mut out, true, false, "rebooting into its bootloader".into());
        } else {
            let name = buttonless_result_name(bytes[2])
                .map(str::to_string)
                .unwrap_or_else(|| format!("result 0x{:x}", bytes[2]));
            self.end(
                &mut out,
                false,
                false,
                format!("the unit refused to enter DFU mode: {}", name),
            );
        }
        out
    }

    /// The link went. With the request made (and not reported failed), that is the unit rebooting:
    /// done, whether or not its answer came first. With none made, the attempt ends, worth another.
    pub fn link_lost(&mut self, now_ms: u64) -> Vec<Step> {
        let _ = now_ms;
        let mut out = Vec::new();
        if self.state == State::Running {
            if self.sent {
                self.end(&mut out, true, false, "rebooting into its bootloader".into());
            } else {
                self.end(
                    &mut out,
                    false,
                    true,
                    "the link was lost before the DFU mode request was made".into(),
                );
            }
        }
        out
    }

    pub fn tick(&mut self, now_ms: u64) -> Vec<Step> {
        let mut out = Vec::new();
        if self.state != State::Running {
            return out;
        }
        if self.retry_at.is_some_and(|at| now_ms >= at) {
            self.retry_at = None;
            self.write(&mut out);
            if let Some(flight) = self.in_flight.as_mut() {
                flight.retried = true;
            }
            return out;
        }
        if self.deadline.is_some_and(|at| now_ms >= at) {
            self.end(
                &mut out,
                false,
                true,
                format!(
                    "Enter DFU mode timed out after {} ms",
                    ENTER_DFU_MODE_TIMEOUT_MS
                ),
            );
        }
        out
    }

    fn write(&mut self, out: &mut Vec<Step>) {
        let id = self.next_id;
        self.next_id += 1;
        self.sent = true;
        self.in_flight = Some(InFlight {
            id,
            channel: Channel::Buttonless,
            bytes: ENTER_BOOTLOADER.to_vec(),
            op: Some(ENTER_BOOTLOADER[0]),
            written: false,
            retried: false,
        });
        out.push(Step::Write {
            id,
            channel: Channel::Buttonless,
            bytes: ENTER_BOOTLOADER.to_vec(),
        });
    }

    fn end(&mut self, out: &mut Vec<Step>, complete: bool, transient: bool, message: String) {
        self.state = State::Done;
        self.in_flight = None;
        self.retry_at = None;
        self.deadline = None;
        out.push(Step::Finished(Outcome {
            complete,
            cancelled: false,
            transient,
            message,
            result: None,
            extended_error: None,
            firmware_bytes: 0,
        }));
    }
}

// ---------------------------------------------------------------------------------------------
// Attempts

/// Attempts, the first included, at entering DFU mode or at a transfer, before a host gives up.
pub const CONNECT_ATTEMPTS: u32 = 3;
/// How long between them, for the unit to finish rebooting or the link to settle.
pub const RETRY_DELAY_MS: u64 = 2000;

/// What a run of attempts is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// `ButtonlessEntry`. Before another attempt the host drops the link altogether and connects
    /// again, so that it starts from a clean one.
    EnterDfuMode,
    /// `SecureDfu`. Another attempt connects to the bootloader again, and goes on from what it still
    /// holds.
    Transfer,
}

/// Another attempt to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retry {
    /// The attempt about to be made: 2 after the first failed.
    pub attempt: u32,
    pub total: u32,
    pub delay_ms: u64,
    /// What a person watching is told.
    pub status: String,
}

/// "attempt 2 of 3".
pub fn attempt_label(attempt: u32, total: u32) -> String {
    format!("attempt {} of {}", attempt, total)
}

/// Whether to make another attempt, after one ends: only when it was worth one (`transient`), and
/// only `total` times in all. A bootloader's refusal, or a package it cannot take, is never tried
/// again: it would answer the same.
#[derive(Debug, Clone)]
pub struct DfuAttempts {
    stage: Stage,
    total: u32,
    made: u32,
}

impl DfuAttempts {
    /// `total` attempts, the first included; at least 1.
    pub fn new(stage: Stage, total: u32) -> DfuAttempts {
        DfuAttempts {
            stage,
            total: total.max(1),
            made: 1,
        }
    }

    pub fn total(&self) -> u32 {
        self.total
    }

    /// The attempt being made: 1 at first.
    pub fn attempt(&self) -> u32 {
        self.made
    }

    /// The attempt just made ended so. Another to make, or None.
    pub fn failed(&mut self, outcome: &Outcome) -> Option<Retry> {
        if outcome.complete || outcome.cancelled || !outcome.transient || self.made >= self.total
        {
            return None;
        }
        self.made += 1;
        let label = attempt_label(self.made, self.total);
        Some(Retry {
            attempt: self.made,
            total: self.total,
            delay_ms: RETRY_DELAY_MS,
            status: match self.stage {
                Stage::EnterDfuMode => format!("Connection hiccup - retrying ({})...", label),
                Stage::Transfer => format!("Reconnecting to bootloader ({})...", label),
            },
        })
    }
}
