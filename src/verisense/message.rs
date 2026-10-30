//! The Verisense BLE message format and its checksum: a port of the Java `VerisenseMessage`,
//! `CRC16CCITT`, and of how `VerisenseProtocolByteCommunication` builds the messages a host sends
//! and joins the ones it receives.
//!
//! A message is a header byte, the command in its high nibble (`Command`) and the property in its
//! low one (`Property`), then the payload's length (u16, LSB first), then the payload. The host
//! writes each request built here as one write, and passes every notification to a
//! `MessageAssembler`, which joins a message split across notifications as the Java listener
//! does: a message starts at the start of a notification, and is given up once two seconds pass
//! between its notifications. Requests and replies are bytes only: which reply answers which
//! request, and when to give up waiting, is the session's.
//!
//! A data response (logged data, DATA) carries a payload index in its first two bytes and a
//! CRC-16/CCITT of the rest in its last two (`crc_check`); the host answers it with
//! `write_logged_data_ack` or `write_logged_data_nack`. While streaming, the samples come as
//! STREAMING responses (header 0x3A), each a message like any other.

use super::payloads::TimePayload;

/// `VerisenseMessage.VERISENSE_COMMAND`: the header's high nibble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Read,
    Write,
    Response,
    Ack,
    NackBadHeaderCommand,
    NackBadHeaderProperty,
    NackGeneric,
    /// The host's reply to a data response it took: send the next.
    AckNextStage,
}

impl Command {
    pub const ALL: [Command; 8] = [
        Command::Read,
        Command::Write,
        Command::Response,
        Command::Ack,
        Command::NackBadHeaderCommand,
        Command::NackBadHeaderProperty,
        Command::NackGeneric,
        Command::AckNextStage,
    ];

    pub const fn mask(self) -> u8 {
        match self {
            Command::Read => 0x10,
            Command::Write => 0x20,
            Command::Response => 0x30,
            Command::Ack => 0x40,
            Command::NackBadHeaderCommand => 0x50,
            Command::NackBadHeaderProperty => 0x60,
            Command::NackGeneric => 0x70,
            Command::AckNextStage => 0x80,
        }
    }

    /// The command in a header's high nibble (`VERISENSE_COMMAND.lookupByMask`); None for the
    /// nibbles the Java driver has no command for (0x00 and 0x90-0xF0).
    pub fn of_header(header: u8) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.mask() == header & 0xF0)
    }
}

/// `VerisenseMessage.VERISENSE_PROPERTY`: the header's low nibble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Status,
    /// Logged data.
    Data,
    /// The production configuration.
    ConfigProd,
    /// The operational configuration.
    ConfigOper,
    Time,
    DfuMode,
    PendingEvents,
    FwTest,
    FwDebug,
    Streaming,
    DeviceDisconnect,
}

impl Property {
    pub const ALL: [Property; 11] = [
        Property::Status,
        Property::Data,
        Property::ConfigProd,
        Property::ConfigOper,
        Property::Time,
        Property::DfuMode,
        Property::PendingEvents,
        Property::FwTest,
        Property::FwDebug,
        Property::Streaming,
        Property::DeviceDisconnect,
    ];

    pub const fn mask(self) -> u8 {
        match self {
            Property::Status => 0x01,
            Property::Data => 0x02,
            Property::ConfigProd => 0x03,
            Property::ConfigOper => 0x04,
            Property::Time => 0x05,
            Property::DfuMode => 0x06,
            Property::PendingEvents => 0x07,
            Property::FwTest => 0x08,
            Property::FwDebug => 0x09,
            Property::Streaming => 0x0A,
            Property::DeviceDisconnect => 0x0B,
        }
    }

    /// The property in a header's low nibble (`VERISENSE_PROPERTY.lookupByMask`); None for the
    /// nibbles the Java driver has no property for (0x0 and 0xC-0xF).
    pub fn of_header(header: u8) -> Option<Property> {
        Property::ALL
            .into_iter()
            .find(|p| p.mask() == header & 0x0F)
    }
}

/// The header byte: the command's nibble and the property's (`VERISENSE_PROPERTY.readByte`,
/// `writeByte`, `responseByte`, `ackByte`, `nackByte` and `ackNextStageByte`). A stream message's
/// is `header(Command::Response, Property::Streaming)`, 0x3A.
pub const fn header(command: Command, property: Property) -> u8 {
    command.mask() | property.mask()
}

/// `VerisenseMessage.VERISENSE_DEBUG_MODE`: the first payload byte of an FW_DEBUG write, which
/// says what the firmware is to do.
pub mod debug_mode {
    pub const FLASH_LOOKUP_TABLE_READ: u8 = 0x01;
    pub const RWC_SCHEDULE_READ: u8 = 0x03;
    pub const ERASE_OPERATIONAL_CONFIG: u8 = 0x07;
    pub const ERASE_PRODUCTION_CONFIG: u8 = 0x08;
    pub const CLEAR_PENDING_EVENTS: u8 = 0x09;
    /// Erases the logged data.
    pub const ERASE_FLASH_AND_LOOKUP: u8 = 0x0A;
    /// For the firmware's own testing.
    pub const TRANSFER_LOOP: u8 = 0x0B;
    pub const MAX86XXX_LED_TEST: u8 = 0x0E;
    /// Answered by the bank indexes of the payloads whose CRC fails
    /// (`payloads::payload_crc_error_bank_indexes`).
    pub const CHECK_PAYLOADS_FOR_CRC_ERRORS: u8 = 0x0F;
    pub const EVENT_LOG: u8 = 0x10;
    pub const RECORD_BUFFER_DETAILS: u8 = 0x12;
}

/// `VerisenseMessage.STREAMING_COMMAND`: the payload of a STREAMING write.
pub const STREAMING_START: u8 = 0x01;
pub const STREAMING_STOP: u8 = 0x02;

/// A message to send: `new VerisenseMessage(commandAndProperty, payload).generatePacket()`. The
/// length is the payload's, LSB first; as in the Java, only its low 16 bits are kept.
pub fn encode(header: u8, payload: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(3 + payload.len());
    message.push(header);
    message.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    message.extend_from_slice(payload);
    message
}

/// A message received whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub header: u8,
    pub payload: Vec<u8>,
}

impl Message {
    pub fn command(&self) -> Option<Command> {
        Command::of_header(self.header)
    }

    pub fn property(&self) -> Option<Property> {
        Property::of_header(self.header)
    }

    /// A data response's payload index: its first two bytes, LSB first
    /// (`VerisenseMessage.payloadIndex`). None for any other message, and for a data response
    /// shorter than that (the Java's -1).
    pub fn payload_index(&self) -> Option<u16> {
        if self.header != header(Command::Response, Property::Data) || self.payload.len() < 2 {
            return None;
        }
        Some(u16::from_le_bytes([self.payload[0], self.payload[1]]))
    }
}

/// CRC-16/CCITT over `data`: initial value 0xFFFF, polynomial 0x1021, most significant bit
/// first, no final XOR (`CRC16CCITT.computeCrc`; "123456789" gives 0x29B1). Not the Shimmer UART
/// checksum (`crate::crc`).
pub fn crc16_ccitt(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        for i in 0..8 {
            let bit = (b >> (7 - i)) & 1 == 1;
            let c15 = crc & 0x8000 != 0;
            crc <<= 1;
            if c15 ^ bit {
                crc ^= 0x1021;
            }
        }
    }
    crc
}

/// `VerisenseMessage.CRCCheck`: whether a data payload's last two bytes (LSB first) are the
/// CRC-16/CCITT of the bytes before them. None for a payload under two bytes, on which the Java
/// throws, and which it then neither acknowledges nor refuses.
pub fn crc_check(payload: &[u8]) -> Option<bool> {
    let n = payload.len().checked_sub(2)?;
    Some(crc16_ccitt(&payload[..n]) == u16::from_le_bytes([payload[n], payload[n + 1]]))
}

/// `VerisenseMessage.TIMEOUT_MS.BETWEEN_PACKETS`: once more than this passes between two
/// notifications of a message (`isExpired`), the next notification starts a new message.
pub const BETWEEN_PACKETS_MS: u64 = 2000;

/// What a notification did (`MessageAssembler::push`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    /// It completed a message.
    Complete(Message),
    /// It started or continued a message, which needs more.
    Incomplete,
    /// The Java listener throws on it, and so it is lost; see `MessageAssembler::push`.
    Dropped,
}

struct Partial {
    header: u8,
    expected: usize,
    payload: Vec<u8>,
    last_ms: u64,
}

/// Joins the messages a Verisense sends across BLE notifications, as the Java
/// `VerisenseProtocolByteCommunication` listener (`eventNewBytesReceived`) does with
/// `VerisenseMessage`.
#[derive(Default)]
pub struct MessageAssembler {
    in_progress: Option<Partial>,
}

impl MessageAssembler {
    pub fn new() -> Self {
        MessageAssembler::default()
    }

    /// One notification, as it arrived, and the time on any clock that counts milliseconds.
    ///
    /// With no message in progress, or once the one in progress has expired, the notification
    /// starts a message: its first byte is the header, the next two the length. One shorter than
    /// that, or holding more than its length says, is dropped (the Java's `VerisenseMessage`
    /// constructor throws), and leaves the message in progress, if any, as it was. Otherwise the
    /// notification continues the message in progress; one that would take it past its length is
    /// dropped, and the message goes on waiting for the rest. So a notification never holds the
    /// end of one message and the start of the next, and bytes before a header are not skipped.
    ///
    /// A message completed with a header whose command or property the Java driver does not know
    /// is dropped too, and stays in progress: the Java listener throws as it prints the message
    /// (`generateDebugString`), before handling it or clearing it. Every later notification is then
    /// dropped as well, until two seconds pass without one.
    pub fn push(&mut self, notification: &[u8], now_ms: u64) -> Received {
        let expired = match &self.in_progress {
            None => true,
            Some(p) => now_ms.saturating_sub(p.last_ms) > BETWEEN_PACKETS_MS,
        };
        if expired {
            if notification.len() < 3 {
                return Received::Dropped;
            }
            let expected = u16::from_le_bytes([notification[1], notification[2]]) as usize;
            if notification.len() - 3 > expected {
                return Received::Dropped;
            }
            self.in_progress = Some(Partial {
                header: notification[0],
                expected,
                payload: notification[3..].to_vec(),
                last_ms: now_ms,
            });
        } else if let Some(p) = &mut self.in_progress {
            // appendToDataChuck takes the time before it copies, and so even for a notification
            // it then throws on.
            p.last_ms = now_ms;
            if p.payload.len() + notification.len() > p.expected {
                return Received::Dropped;
            }
            p.payload.extend_from_slice(notification);
        }

        let Some(p) = &self.in_progress else {
            return Received::Incomplete;
        };
        if p.payload.len() < p.expected {
            return Received::Incomplete;
        }
        if Command::of_header(p.header).is_none() || Property::of_header(p.header).is_none() {
            return Received::Dropped;
        }
        let p = self.in_progress.take().expect("checked above");
        Received::Complete(Message {
            header: p.header,
            payload: p.payload,
        })
    }

    /// The message in progress, if any: its header, the payload length it gave, and the payload
    /// bytes received so far.
    pub fn in_progress(&self) -> Option<(u8, usize, usize)> {
        self.in_progress
            .as_ref()
            .map(|p| (p.header, p.expected, p.payload.len()))
    }
}

// The requests a host writes, each as VerisenseProtocolByteCommunication's method of the same name
// writes it.

fn request(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
    encode(header(command, property), payload)
}

fn debug_request(mode: u8) -> Vec<u8> {
    request(Command::Write, Property::FwDebug, &[mode])
}

pub fn read_status() -> Vec<u8> {
    request(Command::Read, Property::Status, &[])
}

pub fn start_streaming() -> Vec<u8> {
    request(Command::Write, Property::Streaming, &[STREAMING_START])
}

pub fn stop_streaming() -> Vec<u8> {
    request(Command::Write, Property::Streaming, &[STREAMING_STOP])
}

/// Sets the device's clock to `time_ms`, milliseconds since 1970 on the clock the host means the
/// device to keep (the Java writes the PC's `System.currentTimeMillis()`); the time payload is
/// `TimePayload.setTimeMs`'s.
pub fn write_time(time_ms: i64) -> Vec<u8> {
    request(
        Command::Write,
        Property::Time,
        &TimePayload::from_ms(time_ms as f64).bytes(),
    )
}

pub fn read_time() -> Vec<u8> {
    request(Command::Read, Property::Time, &[])
}

/// Starts the transfer of the logged data, a data response at a time.
pub fn read_logged_data() -> Vec<u8> {
    request(Command::Read, Property::Data, &[])
}

/// The data response was taken: ACK_NEXT_STAGE, after which the device sends the next.
pub fn write_logged_data_ack() -> Vec<u8> {
    request(Command::AckNextStage, Property::Data, &[])
}

/// The data response failed its CRC check (`crc_check`): NACK_GENERIC.
pub fn write_logged_data_nack() -> Vec<u8> {
    request(Command::NackGeneric, Property::Data, &[])
}

pub fn write_production_config(config: &[u8]) -> Vec<u8> {
    request(Command::Write, Property::ConfigProd, config)
}

pub fn read_production_config() -> Vec<u8> {
    request(Command::Read, Property::ConfigProd, &[])
}

pub fn read_operational_config() -> Vec<u8> {
    request(Command::Read, Property::ConfigOper, &[])
}

pub fn write_operational_config(config: &[u8]) -> Vec<u8> {
    request(Command::Write, Property::ConfigOper, config)
}

/// Asks the device to drop the BLE connection itself.
pub fn write_disconnect_device_side() -> Vec<u8> {
    request(Command::Write, Property::DeviceDisconnect, &[])
}

pub fn read_rwc_schedule() -> Vec<u8> {
    debug_request(debug_mode::RWC_SCHEDULE_READ)
}

pub fn read_flash_lookup_table() -> Vec<u8> {
    debug_request(debug_mode::FLASH_LOOKUP_TABLE_READ)
}

pub fn read_sensor_event_log() -> Vec<u8> {
    debug_request(debug_mode::EVENT_LOG)
}

pub fn read_record_buffer_details() -> Vec<u8> {
    debug_request(debug_mode::RECORD_BUFFER_DETAILS)
}

pub fn write_erase_production_configuration() -> Vec<u8> {
    debug_request(debug_mode::ERASE_PRODUCTION_CONFIG)
}

pub fn write_erase_operational_configuration() -> Vec<u8> {
    debug_request(debug_mode::ERASE_OPERATIONAL_CONFIG)
}

pub fn write_clear_pending_events() -> Vec<u8> {
    debug_request(debug_mode::CLEAR_PENDING_EVENTS)
}

/// Erases the logged data and the flash lookup table (`writeEraseLoggedData`, and
/// `eraseDataTask`, which writes the same).
pub fn write_erase_logged_data() -> Vec<u8> {
    debug_request(debug_mode::ERASE_FLASH_AND_LOOKUP)
}
