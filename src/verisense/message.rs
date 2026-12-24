//! The Verisense BLE message format and its checksum: a port of the Java `VerisenseMessage`,
//! `CRC16CCITT`, and of how `VerisenseProtocolByteCommunication` builds the messages a host sends.
//! Where the Java is wrong or silent, the Verisense firmware is the reference
//! (verisense-firmware: docs/VERISENSE_COMMUNICATION_PROTOCOL.md, and
//! Includes/ASM_common_source/Data_payload_parse/asm_payload_parse.c and .h).
//!
//! A message is a header byte, the command in its high nibble (`Command`) and the property in its
//! low one (`Property`), then the payload's length (u16, LSB first), then the payload. The host
//! writes each request built here as one write, and passes every notification to a
//! `MessageAssembler`, which joins the messages the device sends whatever notifications they
//! arrive in, and skips bytes no message can start with. Requests and replies are bytes only:
//! which reply answers which request, and when to give up waiting, is the session's. Where the
//! firmware leaves a choice to the host (what a request refuses to build, what is done with a
//! message never finished), the choice is stated where it is made.
//!
//! A data response (logged data, DATA) carries a payload index in its first two bytes and a
//! CRC-16/CCITT of the rest in its last two (`crc_check`); the host answers it with
//! `write_logged_data_ack` or `write_logged_data_nack`. While streaming, the samples come as
//! STREAMING responses (header 0x3A), each a message like any other, its CRC checked as it is
//! joined.

use super::payloads::{TimePayload, PRODUCTION_CONFIG_SIZE};
use super::FirmwareVersion;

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
    /// The host's reply to a data response it took: send the next. The device's to a page of its
    /// algorithm hub's firmware the hub has taken.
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
    /// nibbles that are no command (0x00 and 0x90-0xF0).
    pub fn of_header(header: u8) -> Option<Command> {
        Command::ALL.into_iter().find(|c| c.mask() == header & 0xF0)
    }
}

/// `VerisenseMessage.VERISENSE_PROPERTY`, with the properties the firmware added since
/// (asm_payload_parse.h, CMD_AR_*): the header's low nibble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    /// Status1: the battery measured once a connection, then repeated.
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
    /// CMD_AR_STATUS2: the status with the battery measured afresh. The Java has no Status2.
    Status2,
    /// CMD_AR_CFG_CALIB: the calibration (firmware v2.00.004 on). The Java has none.
    Calibration,
    /// CMD_AR_CHARGE: the firmware's charge gate on boards with one. The Java has none.
    ChargeControl,
}

impl Property {
    pub const ALL: [Property; 14] = [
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
        Property::Status2,
        Property::Calibration,
        Property::ChargeControl,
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
            Property::Status2 => 0x0C,
            Property::Calibration => 0x0D,
            Property::ChargeControl => 0x0E,
        }
    }

    /// The property in a header's low nibble (`VERISENSE_PROPERTY.lookupByMask`, and the
    /// firmware's 0xC-0xE, which the Java does not know); None for 0x0 and 0xF.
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

/// `VerisenseMessage.VERISENSE_DEBUG_MODE`, and the firmware's BLE link reads
/// (asm_payload_parse.h, DEBUG_*): the first payload byte of an FW_DEBUG write, which says what the
/// firmware is to do.
pub mod debug_mode {
    pub const FLASH_LOOKUP_TABLE_READ: u8 = 0x01;
    /// Refused by the firmware (NACK_GENERIC): its handler is disabled.
    pub const FLASH_LOOKUP_TABLE_ERASE: u8 = 0x02;
    pub const RWC_SCHEDULE_READ: u8 = 0x03;
    /// Refused by the firmware (NACK_GENERIC): its handler is disabled.
    pub const ERASE_LONG_TERM_FLASH: u8 = 0x04;
    /// Refused by the firmware (NACK_GENERIC): it has no handler.
    pub const ERASE_SHORT_TERM_FLASH_1: u8 = 0x05;
    /// Refused by the firmware (NACK_GENERIC): it has no handler.
    pub const ERASE_SHORT_TERM_FLASH_2: u8 = 0x06;
    pub const ERASE_OPERATIONAL_CONFIG: u8 = 0x07;
    pub const ERASE_PRODUCTION_CONFIG: u8 = 0x08;
    pub const CLEAR_PENDING_EVENTS: u8 = 0x09;
    /// Erases the logged data.
    pub const ERASE_FLASH_AND_LOOKUP: u8 = 0x0A;
    /// For the firmware's own testing.
    pub const TRANSFER_LOOP: u8 = 0x0B;
    /// Fills the flash from a test lookup table, in firmware built with one.
    pub const LOAD_TEST_LOOKUP_TABLE: u8 = 0x0C;
    /// Lights one status LED.
    pub const LED_TEST: u8 = 0x0D;
    pub const MAX86XXX_LED_TEST: u8 = 0x0E;
    /// Answered by the bank indexes of the payloads whose CRC fails
    /// (`payloads::payload_crc_error_bank_indexes`).
    pub const CHECK_PAYLOADS_FOR_CRC_ERRORS: u8 = 0x0F;
    pub const EVENT_LOG: u8 = 0x10;
    pub const POWER_PROFILER: u8 = 0x11;
    pub const RECORD_BUFFER_DETAILS: u8 = 0x12;
    pub const SYSTEM_RESET: u8 = 0x13;
    pub const IC_POWER_CONSUMPTION_TEST: u8 = 0x14;
    pub const DELETE_ALL_BONDS: u8 = 0x15;
    /// DEBUG_BLE_LINK_PARAMS_READ (firmware v1.04.023 on, BLE only): answered by
    /// `payloads::BleLinkParameters`.
    pub const BLE_LINK_PARAMS_READ: u8 = 0x16;
    /// DEBUG_BLE_LINK_OPTIMIZE: asks for the 2M PHY, a short connection interval and longer data
    /// packets, then answers as `BLE_LINK_PARAMS_READ` does, with what it asked for.
    pub const BLE_LINK_OPTIMIZE: u8 = 0x17;
    /// DEBUG_HUB_FW_UPLOAD: a stage of the algorithm hub's firmware upload (`hub_firmware`).
    pub const HUB_FW_UPLOAD: u8 = 0x18;
    /// DEBUG_RETIRE_FLASH_BLOCK: takes a block of the logged data's flash out of use, for good.
    pub const RETIRE_FLASH_BLOCK: u8 = 0x19;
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
/// checksum (`crate::common::crc`).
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

/// `VerisenseMessage.CRCCheck`: whether a data or stream payload's last two bytes (LSB first)
/// are the CRC-16/CCITT of the bytes before them. False for a payload under two bytes, which
/// cannot hold a CRC, so the host refuses it (`write_logged_data_nack`) as it refuses a CRC that
/// fails; the firmware never sends one (a data response holds its index and its CRC,
/// VERISENSE_COMMUNICATION_PROTOCOL.md 7.4). The Java throws on it, and then neither
/// acknowledges nor refuses it.
pub fn crc_check(payload: &[u8]) -> bool {
    match payload.len().checked_sub(2) {
        Some(n) => crc16_ccitt(&payload[..n]) == u16::from_le_bytes([payload[n], payload[n + 1]]),
        None => false,
    }
}

/// The least a stream message's payload holds: the sensor ID, the three tick bytes and the CRC
/// (recordBuffers.c, streamSensorData: SENSOR_ID_BYTE, END_TIME_TICKS_BYTES, CRC_BYTES).
pub const MIN_STREAM_PAYLOAD: usize = 6;

/// The most a stream message's payload can hold: the firmware builds it in its transmit buffer
/// (ASM_definitions.h, gTxByteBuffer: LTF_SPI_READ_HEADER + BANK_MEMORY_SIZE bytes), less the
/// header and length.
pub const MAX_STREAM_PAYLOAD: usize = 4 + 32768 - 3;

const STREAM: u8 = header(Command::Response, Property::Streaming);

/// Whether a Verisense sends messages with this header (asm_payload_parse.c): a response, ACK,
/// NACK_GENERIC or ACK_NEXT_STAGE for one of its properties; NACK_BAD_HEADER_COMMAND with no
/// property (sendNackBadHeaderCmd); NACK_BAD_HEADER_PROPERTY with whichever property was asked
/// for. READ and WRITE are the host's.
fn sent_by_device(header: u8) -> bool {
    match Command::of_header(header) {
        Some(Command::NackBadHeaderCommand) => header == Command::NackBadHeaderCommand.mask(),
        Some(Command::NackBadHeaderProperty) => true,
        Some(Command::Response | Command::Ack | Command::NackGeneric | Command::AckNextStage) => {
            Property::of_header(header).is_some()
        }
        Some(Command::Read | Command::Write) | None => false,
    }
}

/// Whether a message with this header can have this payload length: a NACK has none
/// (sendNackGeneric and the others write a zero length), and a stream message holds at least its
/// sensor ID, tick bytes and CRC and at most the transmit buffer.
fn length_possible(header: u8, length: usize) -> bool {
    match Command::of_header(header) {
        Some(
            Command::NackBadHeaderCommand | Command::NackBadHeaderProperty | Command::NackGeneric,
        ) => length == 0,
        _ if header == STREAM => (MIN_STREAM_PAYLOAD..=MAX_STREAM_PAYLOAD).contains(&length),
        _ => true,
    }
}

/// What a notification gave (`MessageAssembler::push`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    /// A message, whole.
    Message(Message),
    /// Bytes skipped: they could start no message the device sends, or a stream message they
    /// started failed its CRC.
    Dropped(usize),
}

/// Joins the messages a Verisense sends, as the bytes arrive: in BLE notifications of up to 244
/// bytes, or in whatever pieces a USB serial port gives (VERISENSE_COMMUNICATION_PROTOCOL.md,
/// section 2). The Java listener (`VerisenseProtocolByteCommunication.eventNewBytesReceived`)
/// takes each notification's first byte as a header; this keeps the bytes as one stream instead.
///
/// A message ends when its length has arrived; the firmware's framing has no timeout. A message
/// never finished is kept, its bytes taken as its payload, until the host calls `reset`, which it
/// does when it gives a reply up (its wait ran out, or the link went) and as the link opens: the
/// bytes of a reply it no longer waits for are then dropped, and the next reply starts clean. The Java instead gives a message up when more than two
/// seconds pass between notifications (`VerisenseMessage.isExpired`).
#[derive(Default)]
pub struct MessageAssembler {
    buffer: Vec<u8>,
}

impl MessageAssembler {
    pub fn new() -> Self {
        MessageAssembler::default()
    }

    /// Drops the bytes of a message not yet finished, if any: called when the host gives a reply
    /// up, and as the link opens.
    pub fn reset(&mut self) {
        self.buffer.clear();
    }

    /// One notification, as it arrived. Gives each message the bytes so far complete, and the
    /// bytes skipped before it.
    ///
    /// A message may start anywhere in a notification and end in a later one; a notification may
    /// hold several. The Java instead drops a notification that holds the end of one message and
    /// the start of the next, or bytes before a header, or fewer than three bytes.
    ///
    /// The framing has no sync marker, so a byte is taken to start a message unless it cannot:
    /// its header is no message the device sends, or its length is impossible for that header, or
    /// it starts a stream message whose CRC fails. Then it is skipped, and the next byte tried. The
    /// Java instead keeps a message with an unknown header in progress, unhandled, and drops every
    /// notification after it until two seconds pass without one.
    ///
    /// The firmware's raw outputs, the factory test report and the BLE throughput test's bytes,
    /// are not messages, and are the session's to read.
    pub fn push(&mut self, notification: &[u8]) -> Vec<Received> {
        let mut out = Vec::new();
        self.buffer.extend_from_slice(notification);

        let mut at = 0;
        let mut dropped = 0;
        while at < self.buffer.len() {
            let rest = &self.buffer[at..];
            if !sent_by_device(rest[0]) {
                dropped += 1;
                at += 1;
                continue;
            }
            if rest.len() < 3 {
                break;
            }
            let length = u16::from_le_bytes([rest[1], rest[2]]) as usize;
            if !length_possible(rest[0], length) {
                dropped += 1;
                at += 1;
                continue;
            }
            if rest.len() < 3 + length {
                break;
            }
            let payload = &rest[3..3 + length];
            if rest[0] == STREAM && !crc_check(payload) {
                dropped += 1;
                at += 1;
                continue;
            }
            if dropped > 0 {
                out.push(Received::Dropped(dropped));
                dropped = 0;
            }
            out.push(Received::Message(Message {
                header: rest[0],
                payload: payload.to_vec(),
            }));
            at += 3 + length;
        }
        if dropped > 0 {
            out.push(Received::Dropped(dropped));
        }
        self.buffer.drain(..at);
        out
    }

    /// The message in progress, if its header and length have arrived: its header, the payload
    /// length it gave, and the payload bytes received so far.
    pub fn in_progress(&self) -> Option<(u8, usize, usize)> {
        if self.buffer.len() < 3 {
            return None;
        }
        let length = u16::from_le_bytes([self.buffer[1], self.buffer[2]]) as usize;
        Some((self.buffer[0], length, self.buffer.len() - 3))
    }
}

// The requests a host writes, each as VerisenseProtocolByteCommunication's method of the same name
// writes it; the firmware's own (Status2, pending events, the BLE link) as its protocol gives them.

fn request(command: Command, property: Property, payload: &[u8]) -> Vec<u8> {
    encode(header(command, property), payload)
}

fn debug_request(mode: u8) -> Vec<u8> {
    request(Command::Write, Property::FwDebug, &[mode])
}

pub fn read_status() -> Vec<u8> {
    request(Command::Read, Property::Status, &[])
}

/// The status with the battery measured afresh (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2). The Java
/// has no such request.
pub fn read_status2() -> Vec<u8> {
    request(Command::Read, Property::Status2, &[])
}

/// What the device has news of, to be read first on connecting (VERISENSE_COMMUNICATION_PROTOCOL.md
/// 7.1); answered by `payloads::PendingEvents`. The Java reads the reply but has no request.
pub fn read_pending_events() -> Vec<u8> {
    request(Command::Read, Property::PendingEvents, &[])
}

pub fn start_streaming() -> Vec<u8> {
    request(Command::Write, Property::Streaming, &[STREAMING_START])
}

pub fn stop_streaming() -> Vec<u8> {
    request(Command::Write, Property::Streaming, &[STREAMING_STOP])
}

/// Sets the device's clock to `time_ms`, milliseconds since 1970 on the clock the host means the
/// device to keep (the Java writes the PC's `System.currentTimeMillis()`); the time payload is
/// `TimePayload.setTimeMs`'s. Refused before 1970: the device keeps its minutes in a uint32_t
/// (getRWCBytes, hal_rtc.c), and the Java writes a negative time as one near the end of that
/// count.
pub fn write_time(time_ms: i64) -> Result<Vec<u8>, String> {
    if time_ms < 0 {
        return Err(format!(
            "the device's clock starts at 1970; {} ms is before it",
            time_ms
        ));
    }
    Ok(request(
        Command::Write,
        Property::Time,
        &TimePayload::from_ms(time_ms as f64).bytes(),
    ))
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

/// The fewest bytes of a production configuration the firmware takes, its ID, board and firmware
/// version (asm_payload_parse.c, CMD_OP_WRITE, CMD_AR_CFG_PROD).
pub const PRODUCTION_CONFIG_MIN_WRITE: usize = 11;

/// The fewest bytes of an operational configuration the firmware takes (OP_CONFIG_SIZE_BASIC,
/// ASM_definitions.h; asm_payload_parse.c, CMD_AR_CFG_OPER). It clears the bytes after a shorter
/// one's, up to its own size.
pub const OPERATIONAL_CONFIG_MIN_WRITE: usize = 50;

/// Writes a production configuration (`payloads::ProductionConfig::bytes`). Refused outside 11
/// to 56 bytes, which the firmware answers with NACK_GENERIC; the Java writes any length.
pub fn write_production_config(config: &[u8]) -> Result<Vec<u8>, String> {
    if !(PRODUCTION_CONFIG_MIN_WRITE..=PRODUCTION_CONFIG_SIZE).contains(&config.len()) {
        return Err(format!(
            "the firmware takes a production configuration of {} to {} bytes; this is {}",
            PRODUCTION_CONFIG_MIN_WRITE,
            PRODUCTION_CONFIG_SIZE,
            config.len()
        ));
    }
    Ok(request(Command::Write, Property::ConfigProd, config))
}

pub fn read_production_config() -> Vec<u8> {
    request(Command::Read, Property::ConfigProd, &[])
}

pub fn read_operational_config() -> Vec<u8> {
    request(Command::Read, Property::ConfigOper, &[])
}

/// Writes an operational configuration. Refused under 50 bytes, which the firmware answers with
/// NACK_GENERIC; the Java writes any length.
pub fn write_operational_config(config: &[u8]) -> Result<Vec<u8>, String> {
    if config.len() < OPERATIONAL_CONFIG_MIN_WRITE {
        return Err(format!(
            "the firmware takes an operational configuration of {} bytes or more; this is {}",
            OPERATIONAL_CONFIG_MIN_WRITE,
            config.len()
        ));
    }
    Ok(request(Command::Write, Property::ConfigOper, config))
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

/// The first firmware with the BLE link's debug reads, v1.04.023
/// (VERISENSE_COMMUNICATION_PROTOCOL.md 7.10); firmware answers a debug mode it does not know with
/// NACK_GENERIC (asm_payload_parse.c, CMD_AR_TEST_CMD).
pub const BLE_LINK_MIN_FIRMWARE: FirmwareVersion = FirmwareVersion {
    major: 1,
    minor: 4,
    internal: 23,
};

/// Refuses the BLE link's debug reads unless the firmware is known to have them. `firmware` is
/// the production configuration's, None where it has not been read or is erased; one whose major
/// is 0xFF (erased) is not known either, and 0.0.0, as a zeroed configuration gives, is below the
/// minimum.
fn ble_link_request(mode: u8, firmware: Option<FirmwareVersion>) -> Result<Vec<u8>, String> {
    let known = firmware.filter(|f| f.major != 0xFF);
    let min = BLE_LINK_MIN_FIRMWARE;
    match known {
        Some(f) if f >= min => Ok(debug_request(mode)),
        Some(f) => Err(format!(
            "the BLE link's debug reads need firmware {}.{}.{} or later; this is {}.{}.{}",
            min.major, min.minor, min.internal, f.major, f.minor, f.internal
        )),
        None => Err(format!(
            "the BLE link's debug reads need firmware {}.{}.{} or later; the firmware is not known",
            min.major, min.minor, min.internal
        )),
    }
}

/// The BLE link's parameters (`debug_mode::BLE_LINK_PARAMS_READ`), from firmware v1.04.023 on
/// (`BLE_LINK_MIN_FIRMWARE`). The Java has no such request.
pub fn read_ble_link_parameters(firmware: Option<FirmwareVersion>) -> Result<Vec<u8>, String> {
    ble_link_request(debug_mode::BLE_LINK_PARAMS_READ, firmware)
}

/// Asks the device to speed the BLE link up (`debug_mode::BLE_LINK_OPTIMIZE`), from firmware
/// v1.04.023 on. The Java has no such request.
pub fn write_ble_link_optimisation(firmware: Option<FirmwareVersion>) -> Result<Vec<u8>, String> {
    ble_link_request(debug_mode::BLE_LINK_OPTIMIZE, firmware)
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

/// Reads the calibration blob (CMD_AR_CFG_CALIB, firmware v2.00.004 on,
/// `calibration::FIRMWARE_WITH_BLOB`): answered by one response holding the whole blob, which the
/// link carries in as many notifications as it needs and `MessageAssembler` joins. Earlier firmware
/// NACKs it or lets it go unanswered (verisense-firmware: docs/VERISENSE_CALIBRATION.md, section 7).
pub fn read_calibration() -> Vec<u8> {
    request(Command::Read, Property::Calibration, &[])
}

/// The most blob bytes one write of the calibration carries: the firmware's chunk limit
/// (asm_calibration.c, AsmCalib_ramWrite), which NACKs a longer one.
pub const CALIBRATION_CHUNK: usize = 128;

/// The most a calibration blob can be: the firmware's RAM copy of it (asm_calibration.h,
/// SC_RAM_MAX), past which a chunk is NACKed.
pub const CALIBRATION_MAX_BYTES: usize = 1280;

/// Writes a calibration blob (`calibration::CalibrationBlob::bytes`), as the requests to make one
/// after another, each once the device has ACKed the one before: the blob in `CALIBRATION_CHUNK`s
/// from its start, each request's payload the chunk's offset in the blob (u16, LSB first), then the
/// chunk (asm_payload_parse.c, CMD_OP_WRITE, CMD_AR_CFG_CALIB). The first chunk carries the blob's
/// length field, from which the firmware knows its end; it takes the blob, and saves it, once that
/// many bytes have come, and ACKs every chunk, the last included, or NACKs one it cannot take.
///
/// Refused unsent, where the firmware would take it wrongly or NACK it: a blob that does not read
/// as one (`CalibrationBlob::parse`; a length field that is not its length less 2 would have the
/// firmware end the write early or never); one in a layout other than
/// `calibration::FORMAT_VERSION`, which the firmware takes and ACKs but does not load at its next
/// start, falling back to its defaults (asm_calibration.c, AsmCalib_loadFromStore); or one over
/// `CALIBRATION_MAX_BYTES`. The firmware's version is the session's to check
/// (`calibration::firmware_takes_blob_write`).
pub fn write_calibration(blob: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let parsed = super::calibration::CalibrationBlob::parse(blob)?;
    if parsed.format_version != super::calibration::FORMAT_VERSION {
        return Err(format!(
            "the blob's format version is {}; the firmware loads only version {} at its next \
             start, and would fall back to its default calibration",
            parsed.format_version,
            super::calibration::FORMAT_VERSION
        ));
    }
    if blob.len() > CALIBRATION_MAX_BYTES {
        return Err(format!(
            "the firmware holds a calibration blob of at most {} bytes; this is {}",
            CALIBRATION_MAX_BYTES,
            blob.len()
        ));
    }
    Ok(blob
        .chunks(CALIBRATION_CHUNK)
        .enumerate()
        .map(|(i, chunk)| {
            let mut payload = ((i * CALIBRATION_CHUNK) as u16).to_le_bytes().to_vec();
            payload.extend_from_slice(chunk);
            request(Command::Write, Property::Calibration, &payload)
        })
        .collect())
}

/// Starts the MAX86xxx PPG LED test, which lights the PPG's LEDs for an operator to see, or stops
/// it (`start` false), which turns them off: `debug_mode::MAX86XXX_LED_TEST` and 1 or 0
/// (asm_payload_parse.c, CMD_AR_TEST_CMD). The device ACKs it once the LEDs are set, and NACKs it
/// (NACK_GENERIC) alike when the MAX86xxx does not answer, when the board has none, and when the
/// firmware does not know the test (`ppg_led_test`).
pub fn write_max86xxx_led_test(start: bool) -> Vec<u8> {
    request(
        Command::Write,
        Property::FwDebug,
        &[debug_mode::MAX86XXX_LED_TEST, u8::from(start)],
    )
}

// The debug commands the firmware ACKs, or answers with a reply (asm_payload_parse.c,
// CMD_AR_TEST_CMD, which takes a debug write by its length: 1, 2, 3 or 5 bytes, the mode first).

/// Lights the status LED at `index` and turns the board's others off; 0xFF turns them all off
/// (`debug_mode::LED_TEST`). ACKed; NACKed on a board without status LEDs. The LEDs by index: on
/// the dev board and the GSR+ three, on the Pulse+ from SR68-7 (internal 1) two; on other boards
/// none, though the firmware ACKs it where it has LEDs at all.
pub fn write_led_test(index: u8) -> Vec<u8> {
    request(
        Command::Write,
        Property::FwDebug,
        &[debug_mode::LED_TEST, index],
    )
}

/// Starts the firmware's power-profiler sequence (`debug_mode::POWER_PROFILER`): ACKed, then the
/// device runs it once the link closes (asm_payload_parse.c sets it; main.c runs it on the
/// disconnect).
pub fn write_power_profiler() -> Vec<u8> {
    debug_request(debug_mode::POWER_PROFILER)
}

/// Resets the device (`debug_mode::SYSTEM_RESET`): ACKed at once, and the reset made when the link
/// next closes (AppProcessDisconnect), so the host disconnects to have it.
pub fn write_system_reset() -> Vec<u8> {
    debug_request(debug_mode::SYSTEM_RESET)
}

/// Starts the ICs' power-consumption test (`debug_mode::IC_POWER_CONSUMPTION_TEST`): `loops`
/// rounds of its stages, each `stage_interval_ms` long, both u16 LSB first. ACKed, then the device
/// runs it.
pub fn write_ic_power_consumption_test(loops: u16, stage_interval_ms: u16) -> Vec<u8> {
    let [l0, l1] = loops.to_le_bytes();
    let [s0, s1] = stage_interval_ms.to_le_bytes();
    let payload = [debug_mode::IC_POWER_CONSUMPTION_TEST, l0, l1, s0, s1];
    request(Command::Write, Property::FwDebug, &payload)
}

/// Deletes every BLE bonding the device holds (`debug_mode::DELETE_ALL_BONDS`): ACKed, the bonds
/// deleted once advertising stops; NACKed while a DFU request is pending in the same connection.
/// Every host bonded to it has to pair again.
pub fn write_delete_all_bonds() -> Vec<u8> {
    debug_request(debug_mode::DELETE_ALL_BONDS)
}

/// Erases the flash lookup table (`debug_mode::FLASH_LOOKUP_TABLE_ERASE`). The firmware refuses it
/// (NACK_GENERIC), its handler disabled; were it run, the logged data's index would go.
pub fn write_erase_flash_lookup_table() -> Vec<u8> {
    debug_request(debug_mode::FLASH_LOOKUP_TABLE_ERASE)
}

/// Erases the long-term flash (`debug_mode::ERASE_LONG_TERM_FLASH`). The firmware refuses it
/// (NACK_GENERIC), its handler disabled; were it run, the logged data would go.
/// `write_erase_logged_data` is the erase the firmware runs.
pub fn write_erase_long_term_flash() -> Vec<u8> {
    debug_request(debug_mode::ERASE_LONG_TERM_FLASH)
}

/// Erases the first short-term flash (`debug_mode::ERASE_SHORT_TERM_FLASH_1`). The firmware has no
/// handler for it and refuses it (NACK_GENERIC).
pub fn write_erase_short_term_flash_1() -> Vec<u8> {
    debug_request(debug_mode::ERASE_SHORT_TERM_FLASH_1)
}

/// Erases the second short-term flash (`debug_mode::ERASE_SHORT_TERM_FLASH_2`). The firmware has
/// no handler for it and refuses it (NACK_GENERIC).
pub fn write_erase_short_term_flash_2() -> Vec<u8> {
    debug_request(debug_mode::ERASE_SHORT_TERM_FLASH_2)
}

/// Stops the sensors, **erases all the logged data**, fills the flash from the firmware's test
/// lookup table, and answers with the lookup table as `read_flash_lookup_table` is answered
/// (`payloads::MemoryLookupTable`) (`debug_mode::LOAD_TEST_LOOKUP_TABLE`). Only firmware built
/// with the test table runs it; other firmware refuses it (NACK_GENERIC).
pub fn write_load_test_lookup_table() -> Vec<u8> {
    debug_request(debug_mode::LOAD_TEST_LOOKUP_TABLE)
}

/// Checks every logged payload's CRC (`debug_mode::CHECK_PAYLOADS_FOR_CRC_ERRORS`): answered by an
/// FW_DEBUG response, no ACK first, holding the bank indexes of those that fail
/// (`payloads::payload_crc_error_bank_indexes`), none if every one passes.
pub fn read_payload_crc_errors() -> Vec<u8> {
    debug_request(debug_mode::CHECK_PAYLOADS_FOR_CRC_ERRORS)
}

/// Takes the block of the logged data's flash that holds this bank out of use
/// (`debug_mode::RETIRE_FLASH_BLOCK`, the bank's index u16 LSB first): for a block that writes and
/// erases well but reads back wrongly, which the firmware does not find by itself. **What is
/// logged in the block is erased,** and the block is marked bad on the flash itself, so it stays
/// out of use (databanks.c, AppRetireFlashBlock). NACKed for a bank the flash does not have.
pub fn write_retire_flash_block(bank_index: u16) -> Vec<u8> {
    let [b0, b1] = bank_index.to_le_bytes();
    request(
        Command::Write,
        Property::FwDebug,
        &[debug_mode::RETIRE_FLASH_BLOCK, b0, b1],
    )
}

/// Has the device send dummy data as fast as the link takes it for `duration_ms`
/// (`debug_mode::TRANSFER_LOOP`, u16 LSB first; the firmware runs at most 60000 ms, a longer one
/// cut to that): ACKed, then the bytes, which are no messages.
/// The request alone: `VerisenseSession::run_throughput_test` sends it and counts the bytes.
pub fn write_test_data_transfer_loop(duration_ms: u16) -> Vec<u8> {
    let [d0, d1] = duration_ms.to_le_bytes();
    request(
        Command::Write,
        Property::FwDebug,
        &[debug_mode::TRANSFER_LOOP, d0, d1],
    )
}

/// DFU_MODE, with no payload (asm_payload_parse.c, CMD_AR_DFU_MODE): over BLE the application turns
/// on its DFU service and ACKs; over USB a unit whose bootloader takes USB DFU ACKs and reboots into
/// it ~300 ms later, and one whose bootloader does not NACKs (`dfu::usb_dfu_refused`). The update
/// itself is `dfu`'s.
pub fn write_dfu_mode() -> Vec<u8> {
    request(Command::Write, Property::DfuMode, &[])
}

/// The test modes a factory test report is run with (hal_factoryTest.h, test_mode_id_t): TEST_EXIT
/// stops any test under way, a report being printed included; TEST_REPORT prints the report.
pub const TEST_MODE_EXIT: u8 = 0x00;
pub const TEST_MODE_REPORT: u8 = 0xFE;

/// A test mode's write (asm_payload_parse.c, CMD_AR_TEST_MODE): the mode, then the board's
/// hardware version as the firmware reads it, its major, its minor and its internal (u16, LSB
/// first).
fn test_mode(mode: u8, hardware: super::HardwareVersion, hardware_internal: u16) -> Vec<u8> {
    let [i0, i1] = hardware_internal.to_le_bytes();
    vec![mode, hardware.major, hardware.minor, i0, i1]
}

/// Starts the factory test report (test mode 0xFE, VERISENSE_COMMUNICATION_PROTOCOL.md 7.9) with
/// its suite, `factory_test::FACTORY_TEST_MAIN` to `FACTORY_TEST_LED_STATES` (the firmware's
/// factory_test_t): the device ACKs it, then prints the report as plain text, which
/// `factory_test_run` takes from the link and `factory_test_report` reads. It NACKs it while any
/// sensor is recording or streaming.
///
/// The firmware takes the board's hardware version from this write, for the report and after it
/// (main.c sets the production configuration it holds in RAM from it), so the version to give is
/// the device's own, as its production configuration reports it. Refused unsent: a suite the
/// firmware has none of, for which it would print the banners alone.
pub fn write_factory_test_report(
    hardware: super::HardwareVersion,
    hardware_internal: u16,
    suite: u8,
) -> Result<Vec<u8>, String> {
    if suite > crate::common::factory_test::FACTORY_TEST_LED_STATES {
        return Err(format!(
            "the firmware has factory test suites 0 to {}; this is {}",
            crate::common::factory_test::FACTORY_TEST_LED_STATES,
            suite
        ));
    }
    let mut payload = test_mode(TEST_MODE_REPORT, hardware, hardware_internal);
    payload.push(suite);
    Ok(request(Command::Write, Property::FwTest, &payload))
}

/// Stops the test under way, a factory test report being printed included (test mode 0x00,
/// TEST_EXIT). The firmware acts on it as it is received (isReceivedCommandTestModeStop), since
/// its main loop is blocked while a report runs, and answers nothing. Harmless when no test is
/// running.
pub fn write_test_mode_exit(hardware: super::HardwareVersion, hardware_internal: u16) -> Vec<u8> {
    let payload = test_mode(TEST_MODE_EXIT, hardware, hardware_internal);
    request(Command::Write, Property::FwTest, &payload)
}

/// One of the firmware's single hardware tests (hal_factoryTest.h, test_mode_id_t, which numbers
/// them; hal_factoryTest.c, FactoryTest_runTestsLegacy, which runs them). The firmware's protocol
/// document marks them deprecated for the factory test report, which tests more and says what it
/// found (VERISENSE_COMMUNICATION_PROTOCOL.md 7.8).
///
/// The document lists three more: 0x0A, unused, and 0x0C and 0x0D for the LSM6DSV and the LIS2MDL.
/// The firmware has no code for them and answers each as passed, having tested nothing, so they
/// are not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HardwareTest {
    /// The first short-term flash chip, on the boards with one.
    ShortTermFlash1 = 0x01,
    ShortTermFlash2 = 0x02,
    /// The NAND flash the logged data is kept in. **It erases the flash's first good block**, with
    /// whatever was logged there (hal_nand_flash.c, runNandFlashWriteReadTest), so it is for a
    /// device whose data is already read.
    LongTermFlash = 0x03,
    Eeprom = 0x04,
    /// The LIS2DW12.
    Accel1 = 0x05,
    /// The battery's voltage, in its range.
    BatteryVoltage = 0x06,
    /// Whether USB power is there: fails on a device not plugged in.
    UsbPower = 0x07,
    /// The LSM6DS3.
    GyroAccel2 = 0x08,
    /// The MAX86xxx.
    Ppg = 0x09,
    /// The MAX30002.
    BioZ = 0x0B,
    /// Every one the board has, up to the first that fails; `LongTermFlash` is among them, and
    /// erases what it erases.
    All = 0xFF,
}

impl HardwareTest {
    pub const EVERY: [HardwareTest; 11] = [
        HardwareTest::ShortTermFlash1,
        HardwareTest::ShortTermFlash2,
        HardwareTest::LongTermFlash,
        HardwareTest::Eeprom,
        HardwareTest::Accel1,
        HardwareTest::BatteryVoltage,
        HardwareTest::UsbPower,
        HardwareTest::GyroAccel2,
        HardwareTest::Ppg,
        HardwareTest::BioZ,
        HardwareTest::All,
    ];

    /// The firmware's number for it.
    pub fn id(self) -> u8 {
        self as u8
    }

    /// The test with the firmware's number; None for one the firmware does not run.
    pub fn of_id(id: u8) -> Option<HardwareTest> {
        HardwareTest::EVERY.into_iter().find(|t| t.id() == id)
    }

    /// Its name, as hosts and traces give it.
    pub fn name(self) -> &'static str {
        match self {
            HardwareTest::ShortTermFlash1 => "short_term_flash_1",
            HardwareTest::ShortTermFlash2 => "short_term_flash_2",
            HardwareTest::LongTermFlash => "long_term_flash",
            HardwareTest::Eeprom => "eeprom",
            HardwareTest::Accel1 => "accel1",
            HardwareTest::BatteryVoltage => "battery_voltage",
            HardwareTest::UsbPower => "usb_power",
            HardwareTest::GyroAccel2 => "gyro_accel2",
            HardwareTest::Ppg => "ppg",
            HardwareTest::BioZ => "bioz",
            HardwareTest::All => "all",
        }
    }
}

/// Runs a single hardware test: the device answers once the test is over, with an ACK if it
/// passed and NACK_GENERIC if it failed; the same NACK, at once, while any sensor is recording or
/// streaming. `LongTermFlash` and `All` erase a block of logged data. As the factory test report
/// does, it takes the board's hardware version from this write (`write_factory_test_report`), so
/// the version to give is the device's own.
pub fn write_hardware_test(
    test: HardwareTest,
    hardware: super::HardwareVersion,
    hardware_internal: u16,
) -> Vec<u8> {
    let payload = test_mode(test.id(), hardware, hardware_internal);
    request(Command::Write, Property::FwTest, &payload)
}
