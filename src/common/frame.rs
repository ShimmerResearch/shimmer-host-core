//! The `$` frame: `$`, a command, a length, a component and a property, a payload, and a
//! CRC-16 over all of it, LSB first (the firmware's "WP uart 3.0": log-and-stream-common
//! `Comms/shimmer_dock_usart.{h,c}`, specified in its `docs/SHIMMER3_DOCK_PROTOCOL.md`).
//! A Shimmer3's or Shimmer3R's dock protocol
//! (`logandstream::dock`) and NeuroLynQ's Span and node speak it: the commands, the replies,
//! the components and properties they share, a request's frame, the frame a reply starts
//! with, and how a request ended.

use crate::common::crc::crc;

/// Every frame starts with `$` (UartPacketDetails.PACKET_HEADER).
pub const PACKET_HEADER: u8 = b'$';
/// The commands (UartPacketDetails.UART_PACKET_CMD): the host's WRITE and READ (the firmware's
/// UART_SET and UART_GET), and the device's replies.
pub const WRITE: u8 = 0x01;
pub const DATA_RESPONSE: u8 = 0x02;
pub const READ: u8 = 0x03;
/// The device does not know the command, the component or the property.
pub const BAD_CMD_RESPONSE: u8 = 0xFC;
/// The device knows the property but not its length or argument.
pub const BAD_ARG_RESPONSE: u8 = 0xFD;
/// The device's check of the request's CRC failed.
pub const BAD_CRC_RESPONSE: u8 = 0xFE;
pub const ACK_RESPONSE: u8 = 0xFF;

/// The components this library addresses (UartPacketDetails.UART_COMPONENT).
pub const COMPONENT_MAIN_PROCESSOR: u8 = 0x01;

pub const COMPONENT_BAT: u8 = 0x02;

pub const COMPONENT_DAUGHTER_CARD: u8 = 0x03;

/// Their properties (UartPacketDetails.UART_COMPONENT_AND_PROPERTY). A property's number means
/// nothing without its component: 0x02 is the main processor's MAC, the battery's value and the
/// expansion board's identity.
pub const PROPERTY_MAC: u8 = 0x02;

/// `[hardware][firmware identifier, 2 bytes][major, 2 bytes][minor][internal]`, LSB first.
pub const PROPERTY_VER: u8 = 0x03;

/// Written, it sets the device's clock (8 bytes of 32768 Hz ticks, LSB first); read, it gives the
/// time the clock was last set. The Java table calls it read-only, but the firmware's WRITE
/// handler implements a clock write for this property alone.
pub const PROPERTY_RTC_CFG_TIME: u8 = 0x04;

/// The device's clock now, 8 bytes of ticks; read only.
pub const PROPERTY_CURR_LOCAL_TIME: u8 = 0x05;

/// The configuration bytes (InfoMem): `[length][offset LSB][offset MSB]`, and the bytes to write.
pub const PROPERTY_INFOMEM: u8 = 0x06;

/// The main processor's reboot into its bootloader (UART_PROP_ENTER_BOOTLOADER): a Shimmer3R's
/// only, from LogAndStream v1.00.027.
pub const PROPERTY_ENTER_BOOTLOADER: u8 = 0x09;

/// The main processor's calibration dump as it is in RAM (UART_PROP_CALIB_DUMP), on a Shimmer3 and
/// a Shimmer3R: read, `[length][offset LSB][offset MSB]`, answered with a flags byte, a change
/// count, then `length` bytes of the image; written, one byte, 0, which clears the flag
/// (log-and-stream-common DEV-1826, `docs/SHIMMER3_DOCK_PROTOCOL.md` §4.5). The Java driver has
/// no such property.
pub const PROPERTY_CALIB_DUMP: u8 = 0x0D;

/// The battery: `[adc LSB][adc MSB][charger status]`.
pub const PROPERTY_BAT_VALUE: u8 = 0x02;

/// The expansion board's identity page, 16 bytes: `[length][offset]`, the offset one byte.
pub const PROPERTY_CARD_ID: u8 = 0x02;

/// How long a request waits for its reply: the Java driver's SERIAL_PORT_TIMEOUT.
pub const REPLY_TIMEOUT_MS: u64 = 500;

/// The longest length a frame carries: the firmware's buffer (UART_DATA_LEN_MAX, 138) less the
/// `$`, the command, the length and the CRC. The Java driver takes any length; a longer one, or
/// one too short to hold a component and a property, is not a frame the firmware sends.
const MAX_LENGTH: u8 = 133;

/// How a request ended; each code is fixed, for the C ABI. The device's three errors are distinct
/// and mean different things (`docs/SHIMMER3_DOCK_PROTOCOL.md` §3): BAD_CRC that the frame was
/// damaged on its way, so asking again may work; BAD_CMD and BAD_ARG that the request itself is
/// one the device does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockOutcome {
    Complete = 0,
    /// BAD_CMD_RESPONSE: the device does not know the component or property, or the command
    /// (ErrorCodesWiredProtocol SHIMMERUART_COMM_ERR_RESPONSE_BAD_CMD).
    BadCommand = 1,
    /// BAD_ARG_RESPONSE: a length or argument out of the property's range
    /// (SHIMMERUART_COMM_ERR_RESPONSE_BAD_ARG).
    BadArgument = 2,
    /// BAD_CRC_RESPONSE: the device received the request damaged
    /// (SHIMMERUART_COMM_ERR_RESPONSE_BAD_CRC).
    BadCrc = 3,
    /// No reply within `REPLY_TIMEOUT_MS` (SHIMMERUART_COMM_ERR_TIMEOUT).
    Unanswered = 4,
    /// A reply came whose own CRC fails (SHIMMERUART_COMM_ERR_CRC): the request ends at once, as
    /// the Java driver's waitForResponse throws, rather than waiting out its time.
    DamagedReply = 5,
    /// A reply that does not hold what its property holds: too short for it
    /// (SHIMMERUART_COMM_ERR_MESSAGE_CONTENTS), a version of other than 7 or 8 bytes, or memory of
    /// another length than asked.
    MalformedReply = 6,
    /// The link was lost, or the protocol failed, first.
    Unfinished = 7,
    /// The memory read changed while it was read, each time it was read: a docked unit's
    /// calibration image, whose change count moved between its pages on every attempt.
    ChangedDuringRead = 8,
}

impl DockOutcome {
    /// What an error reply's command byte means (AbstractCommsProtocolWired
    /// .processUnexpectedResponse); None for a byte that is not one.
    pub fn of_error_reply(command: u8) -> Option<Self> {
        match command {
            BAD_CMD_RESPONSE => Some(DockOutcome::BadCommand),
            BAD_ARG_RESPONSE => Some(DockOutcome::BadArgument),
            BAD_CRC_RESPONSE => Some(DockOutcome::BadCrc),
            _ => None,
        }
    }

    pub(crate) fn text(self) -> &'static str {
        match self {
            DockOutcome::Complete => "complete",
            DockOutcome::BadCommand => {
                "refused (BAD_CMD): the device does not take that component and property"
            }
            DockOutcome::BadArgument => {
                "refused (BAD_ARG): the device takes that property with another length or argument"
            }
            DockOutcome::BadCrc => {
                "refused (BAD_CRC): the device received the request damaged; asking again may work"
            }
            DockOutcome::Unanswered => "unanswered",
            DockOutcome::DamagedReply => "its reply's CRC failed",
            DockOutcome::MalformedReply => "its reply does not hold what the property holds",
            DockOutcome::Unfinished => "not finished",
            DockOutcome::ChangedDuringRead => "it changed while it was read, each time",
        }
    }
}

/// A request as the host sends it: `$`, the command, the length (of the component, the property
/// and the payload), the component, the property, the payload, and the CRC over all of that, LSB
/// first (AbstractCommsProtocolWired.assembleTxPacket).
pub fn request_frame(command: u8, component: u8, property: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![
        PACKET_HEADER,
        command,
        (2 + payload.len()) as u8,
        component,
        property,
    ];
    frame.extend_from_slice(payload);
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

/// A frame the device sent. An ACK or an error has no component, property or payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) command: u8,
    pub(crate) component: u8,
    pub(crate) property: u8,
    pub(crate) payload: Vec<u8>,
}

/// What the bytes at the front of the receive buffer are.
pub(crate) enum Front {
    /// Not enough bytes yet to tell.
    Partial,
    /// The first byte starts no frame: it is dropped, and the next looked at.
    Junk,
    /// A frame whose CRC fails: its first byte is dropped, and the next looked at, as the Java
    /// driver's parseSinglePacket resynchronises.
    Damaged,
    /// A whole frame, this many bytes long.
    Frame(Frame, usize),
}

/// The frame the receive buffer starts with, as AbstractCommsProtocolWired.processRxBuf and
/// UartRxPacketObject cut them: a DATA_RESPONSE (or READ or WRITE) is its length plus five bytes,
/// with its payload the length less two from byte 5; an ACK or an error is four bytes.
pub(crate) fn front(rx: &[u8]) -> Front {
    front_up_to(rx, MAX_LENGTH)
}

/// `front`, for firmware that sends lengths up to `max_length`. A NeuroLynQ node's takes any a byte
/// holds (verisense-firmware `docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md` §2, its buffers sized
/// for a LEN of 255), and a storage READ frame uses all of it: the component, the property, 8 bytes
/// of handle, file and offset, and 245 of data.
pub(crate) fn front_up_to(rx: &[u8], max_length: u8) -> Front {
    let Some(&first) = rx.first() else {
        return Front::Partial;
    };
    if first != PACKET_HEADER {
        return Front::Junk;
    }
    let Some(&command) = rx.get(1) else {
        return Front::Partial;
    };
    let size = match command {
        DATA_RESPONSE | READ | WRITE => {
            let Some(&length) = rx.get(2) else {
                return Front::Partial;
            };
            if !(2..=max_length).contains(&length) {
                return Front::Junk;
            }
            5 + length as usize
        }
        ACK_RESPONSE | BAD_CMD_RESPONSE | BAD_ARG_RESPONSE | BAD_CRC_RESPONSE => 4,
        _ => return Front::Junk,
    };
    if rx.len() < size {
        return Front::Partial;
    }
    if crc(&rx[..size - 2])[..] != rx[size - 2..size] {
        return Front::Damaged;
    }
    let frame = if size == 4 {
        Frame {
            command,
            component: 0,
            property: 0,
            payload: Vec::new(),
        }
    } else {
        Frame {
            command,
            component: rx[3],
            property: rx[4],
            payload: rx[5..size - 2].to_vec(),
        }
    };
    Front::Frame(frame, size)
}
