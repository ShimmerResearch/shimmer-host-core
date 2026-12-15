//! The NeuroLynQ 802.15.4 radio's bytes: the `$` component that carries it (RADIO_802154), the
//! over-the-air commands a Span sends to the nodes (the SR7 command set) and the replies they send
//! back, and the slot arithmetic that times those replies. Pure functions over bytes, with no state:
//! `span::SpanProtocol` uses them, and a host may too.
//!
//! The firmware is the authority for what is on the air and on the Span's UART, so each constant
//! cites it: `shimmerGQ-firmware` at `d0acdfe`, the Span in `SR9_SPAN/` and the ShimmerGQ node in
//! `SR56_GQ_802154/`. The Java Span driver the NeuroLynQ desktop application runs is the reference
//! for what a host does with them (`com.shimmerresearch.managers.spanManager`: `SpanComms`,
//! `CommsProtocolWiredSpan`, `SpanManager`; the driver's `shimmerGq.AmCommandDetails`). Where the
//! two disagree, the item says so. The nRF52840 Span and the Verisense NeuroLynQ node speak the
//! same bytes (`verisense-firmware` `SR9_SPAN_NRF52840/`, `ASM_NeuroLynQ/`).
//!
//! **The radio frame.** Every over-the-air payload starts with its AM id (`am`), then the command's
//! arguments. The Span sends one with SEND_RAW_CMD, which it answers on the UART only to refuse it,
//! and hands each frame it receives to the host as RX_DATA: the destination and source addresses,
//! big-endian, the payload, and the CC2420's RSSI byte (`RxFrame`).
//!
//! **Slots.** A node answers an addressed command at once. It answers a broadcast in its slot:
//! `(low byte of its address - 1) x window` after the broadcast arrives, the window in ticks of
//! the 32768 Hz slot clock (`slot_index`, `sweep_ms`).

use crate::common::frame::{request_frame, WRITE};

// --- The `$` component -------------------------------------------------------------------------

/// The 802.15.4 radio's `$` component (SR9_SPAN/shimmer_span.h:93 `UART_COMP_RADIO_802154`).
pub const COMPONENT_RADIO_802154: u8 = 0x09;
/// The radio settings, read and written: seven bytes, `RadioSettings` (shimmer_span.h:128).
pub const PROPERTY_SETTINGS: u8 = 0x00;
/// A ShimmerGQ node in its dock sends a radio frame itself (SR56_GQ_802154/main.c:2697
/// `UART_PROP_RADIO_802154_SEND_DATA`). A Span does not take it.
pub const PROPERTY_SEND_DATA: u8 = 0x01;
/// The Span transmits a radio frame: a WRITE of the destination address, big-endian, and the
/// payload (shimmer_span.h:129; main.c:367-375). Never answered on the UART: the firmware clears
/// `uart_respond` for it.
pub const PROPERTY_SEND_RAW_CMD: u8 = 0x05;
/// A radio frame the Span received, sent unasked as a DATA_RESPONSE (shimmer_span.h:130;
/// `SR7RadioCb`, main.c:234-256).
pub const PROPERTY_RX_DATA: u8 = 0x06;
/// The Span measures the RSSI across the band: 86 bytes (shimmer_span.h:131; main.c:450-465).
pub const PROPERTY_SPECTRUM_SCAN: u8 = 0x07;
/// The main processor's power-on-reset notice, which a Span sends once when it starts
/// (shimmer_span.h:104 `UART_PROP_POR`; main.c:173, :466-473).
pub const PROPERTY_POR: u8 = 0x08;

/// The settings' length (shimmer_span.h:127 `UART_PROP_RADIO_802154_SETTINGS_LENGTH`).
pub const SETTINGS_LENGTH: usize = 7;
/// The spectrum scan's points, one per MHz from `SPECTRUM_START_MHZ` (main.c:455
/// `SR7_NUM_CHANNEL+2` as the length; SpanComms.processSpectrumAnalyserResponse keeps the first 86).
pub const SPECTRUM_POINTS: usize = 86;
/// The frequency of the spectrum scan's first point.
pub const SPECTRUM_START_MHZ: u16 = 2400;

/// The longest LEN a host may send a Span. Its receive state machine (`uartCb`, main.c:178-232)
/// takes LEN as it comes and stores that many bytes into a buffer of 138 before any CRC check can
/// refuse the frame, so a longer LEN overruns it. A SEND_RAW_CMD's LEN is its radio payload plus
/// four (the component, the property and the address); `MAX_RADIO_PAYLOAD` keeps it shorter still.
pub const SPAN_SAFE_MAX_LEN: usize = 0x80;
/// The longest radio payload a SEND_RAW_CMD may carry: 116 bytes, what the radio transmit buffer
/// holds on both Spans. The MSP430 Span copies the payload into `pTxBuffer[BASIC_RF_MAX_PAYLOAD_SIZE]`
/// (main.c:70, :369-371), 127 less 11 bytes of frame overhead (SR7/sr7.h:57-58), with no check of
/// its own, so a longer one overruns it; the nRF52840 Span answers a longer one BAD_ARG
/// (span_protocol.h:83 `SPAN_RADIO_PAYLOAD_MAX`, span_protocol.c:253).
pub const MAX_RADIO_PAYLOAD: usize = 116;

/// The `$` frame that sends `payload` over the air to `destination` (SEND_RAW_CMD).
pub fn send_raw_frame(destination: u16, payload: &[u8]) -> Vec<u8> {
    let mut data = destination.to_be_bytes().to_vec();
    data.extend_from_slice(payload);
    request_frame(WRITE, COMPONENT_RADIO_802154, PROPERTY_SEND_RAW_CMD, &data)
}

// --- Identity ----------------------------------------------------------------------------------

/// The hardware byte a Span answers READ VER with (SR9_SPAN/shimmer_span.h:48 `DEVICE_VER`). The
/// nRF52840 Span answers the same.
pub const SPAN_HARDWARE: u8 = 7;
/// The firmware identifier a Span answers (shimmer_span.h:49 `FW_IDENTIFIER`).
pub const SPAN_FIRMWARE_ID: u16 = 11;

/// What a Span answered READ VER with: seven bytes, the hardware, then the firmware identifier and
/// major version LSB first, then the minor and internal versions (main.c:436-449).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanVersion {
    pub hardware: u8,
    pub firmware_id: u16,
    pub major: u16,
    pub minor: u8,
    pub internal: u8,
}

impl SpanVersion {
    /// The version in a READ VER reply's payload, or None if it is shorter than seven bytes.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let b = payload.get(..7)?;
        Some(SpanVersion {
            hardware: b[0],
            firmware_id: u16::from_le_bytes([b[1], b[2]]),
            major: u16::from_le_bytes([b[3], b[4]]),
            minor: b[5],
            internal: b[6],
        })
    }

    /// Whether it is a Span's: hardware `SPAN_HARDWARE` running firmware `SPAN_FIRMWARE_ID`.
    pub fn is_span(&self) -> bool {
        self.hardware == SPAN_HARDWARE && self.firmware_id == SPAN_FIRMWARE_ID
    }

    /// `major.minor.internal`.
    pub fn text(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.internal)
    }
}

// --- Settings ----------------------------------------------------------------------------------

/// The lowest and highest 2.4 GHz 802.15.4 channels (IEEE 802.15.4 §10.1.2.2; Span.java:351-353
/// keeps a channel between them).
pub const CHANNEL_MIN: u8 = 11;
pub const CHANNEL_MAX: u8 = 26;
/// The Span's own address (AmCommandDetails.ADDRESS_SPAN).
pub const SPAN_ADDRESS: u16 = 0x0000;
/// Every node's address (AmCommandDetails.ADDRESS_BROADCAST, TinyOS's TOS_BCAST_ADDR).
pub const BROADCAST: u16 = 0xFFFF;
/// The group id a Span is given by default (Span.java:84 `DEFAULT_SPAN_RADIO_GROUP_ID`).
pub const DEFAULT_GROUP: u16 = 0x0022;

/// The slot clock: a window is counted in its ticks (main.c:2930 `radioWindowSize`, a Timer A
/// count on the 32768 Hz crystal).
pub const SLOT_CLOCK_HZ: u32 = 32_768;
/// The window the NeuroLynQ application uses: 4 ms (SpanManager.java:79
/// `DEFAULT_RADIO_INTERVAL_NEUROLYNQ = 0.004`), as `(0.004 x 32768)` truncated.
pub const WINDOW_TICKS_NEUROLYNQ: u16 = 131;
/// The window Consensys uses with ShimmerGQ: 25 ms (SpanManager.java:77
/// `DEFAULT_RADIO_INTERVAL_CONSENSYSGQ = 0.025`), as `(0.025 x 32768)` truncated.
pub const WINDOW_TICKS_CONSENSYS_GQ: u16 = 819;
/// The most nodes one Span polls: one 4 ms window each in a 200 ms poll (SpanManager.java:1588,
/// `1 / 5 Hz / 0.004 s`).
pub const MAX_NODES_PER_SPAN: u16 = 50;

/// A radio's settings, as the Span and a node hold them: the channel, the group (the 802.15.4
/// PAN id), its own address, and the window its slot is counted in (shimmer_span.h:128; main.c:
/// 339-360). On the wire, seven bytes with the words big-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadioSettings {
    pub channel: u8,
    pub group: u16,
    pub address: u16,
    pub window_ticks: u16,
}

impl RadioSettings {
    /// The settings in a SETTINGS payload, or None if it is shorter than seven bytes. A longer one
    /// is cut to seven, as CommsProtocolWiredSpan.processRadioSettingsResponse does.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let b = payload.get(..SETTINGS_LENGTH)?;
        Some(RadioSettings {
            channel: b[0],
            group: u16::from_be_bytes([b[1], b[2]]),
            address: u16::from_be_bytes([b[3], b[4]]),
            window_ticks: u16::from_be_bytes([b[5], b[6]]),
        })
    }

    /// The seven bytes a SETTINGS write sends.
    pub fn bytes(&self) -> [u8; SETTINGS_LENGTH] {
        let [g0, g1] = self.group.to_be_bytes();
        let [a0, a1] = self.address.to_be_bytes();
        let [w0, w1] = self.window_ticks.to_be_bytes();
        [self.channel, g0, g1, a0, a1, w0, w1]
    }

    /// The window in milliseconds.
    pub fn window_ms(&self) -> f64 {
        window_ms_from_ticks(self.window_ticks)
    }

    /// What a message calls them.
    pub fn text(&self) -> String {
        format!(
            "channel {}, group 0x{:04X}, address 0x{:04X}, window {} ticks ({:.3} ms)",
            self.channel,
            self.group,
            self.address,
            self.window_ticks,
            self.window_ms()
        )
    }
}

/// Whether `channel` is a 2.4 GHz 802.15.4 channel.
pub fn is_valid_channel(channel: u8) -> bool {
    (CHANNEL_MIN..=CHANNEL_MAX).contains(&channel)
}

/// A channel's centre frequency in MHz: 2405 + 5 x (channel - 11) (IEEE 802.15.4 §10.1.2.2).
pub fn channel_centre_mhz(channel: u8) -> u16 {
    2405 + 5 * (channel as u16).saturating_sub(CHANNEL_MIN as u16)
}

// --- Slots -------------------------------------------------------------------------------------

/// A window in milliseconds, from ticks of the slot clock.
pub fn window_ms_from_ticks(ticks: u16) -> f64 {
    ticks as f64 * 1000.0 / SLOT_CLOCK_HZ as f64
}

/// A window in ticks of the slot clock, from seconds, truncated as the Java host converts it
/// (SpanManager.getRadioResponseWindowInTics, `(int)(seconds * SPAN_CLOCK_FREQ)`).
pub fn window_ticks_from_seconds(seconds: f64) -> u16 {
    (seconds * SLOT_CLOCK_HZ as f64) as u16
}

/// The slot a node answers a broadcast in: the low byte of its address, less one (GQ main.c:
/// 2929-2930, `my_addr = storedConfig[NV_RADIO_MYADDR_L]; responseDelay = radioWindowSize *
/// (my_addr - 1)`). Only the low byte counts, so 0x0101 shares slot 0 with 0x0001. A low byte of 0,
/// the Span's, has no slot: None.
pub fn slot_index(address: u16) -> Option<u8> {
    match (address & 0xFF) as u8 {
        0 => None,
        low => Some(low - 1),
    }
}

/// Whether two nodes would answer a broadcast in the same slot, or either has no slot.
pub fn addresses_collide(a: u16, b: u16) -> bool {
    match (slot_index(a), slot_index(b)) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    }
}

/// How long a broadcast's answers take: the last slot's start plus one window, for nodes up to
/// `highest_address`, in whole milliseconds rounded up. The Java host waits `window x highest
/// device id` after each broadcast before it sends anything else (SpanComms.processInstruction,
/// delayForShimmerResponse), which is the same time. A slot is an address's low byte, so nodes up
/// to an address past 255 may fill all 255 slots, and the sweep waits for every one.
pub fn sweep_ms(window_ticks: u16, highest_address: u16) -> u64 {
    let slots = u64::from(highest_address.min(255));
    (window_ticks as u64 * slots * 1000).div_ceil(SLOT_CLOCK_HZ as u64)
}

// --- The over-the-air commands -----------------------------------------------------------------

/// The AM ids: byte 0 of every radio payload (SR56_GQ_802154/shimmer_btsd.h:89-96;
/// AmCommandDetails.AM_TYPE_MSG).
pub mod am {
    /// Asks a node for its latest reading: `GET_DATA, 0` (main.c:2945-2947 takes only that).
    pub const GET_DATA: u8 = 0x9A;
    /// A node's reading (`NodeData`).
    pub const RSP_DATA: u8 = 0x9B;
    /// Asks a node for its status: `GET_STATUS, 0`.
    pub const GET_STATUS: u8 = 0x9C;
    /// A node's status (`NodeStatus`).
    pub const RSP_STATUS: u8 = 0x9D;
    /// Starts or stops a node's recording (`start_stop`).
    pub const STARTSTOP: u8 = 0x9E;
    /// A node's test command (`test`).
    pub const TEST_COMMAND: u8 = 0x9F;
    /// The host's time, for a node recording with time sync on (`sync`); also the AM of its answer.
    pub const SYNC: u8 = 0xA0;
    /// Reserved for `$` commands over the air; the node's handler is empty (main.c:3116-3123).
    pub const UART_COMMAND: u8 = 0xA1;

    /// What a message calls an AM id.
    pub fn name(id: u8) -> Option<&'static str> {
        Some(match id {
            GET_DATA => "GET_DATA",
            RSP_DATA => "RSP_DATA",
            GET_STATUS => "GET_STATUS",
            RSP_STATUS => "RSP_STATUS",
            STARTSTOP => "STARTSTOP",
            TEST_COMMAND => "TEST_COMMAND",
            SYNC => "SYNC",
            UART_COMMAND => "UART_COMMAND",
            _ => return None,
        })
    }
}

/// What a message calls an AM id: its name, or its value in hex.
pub fn am_text(id: u8) -> String {
    am::name(id).map_or_else(|| format!("AM 0x{:02X}", id), str::to_string)
}

/// STARTSTOP's first argument (main.c:2991-3051).
pub const STOP_RECORDING: u8 = 0x00;
pub const START_RECORDING: u8 = 0x01;
/// Stops a node's sensing, recording and streaming together.
pub const STOP_ALL: u8 = 0x02;

/// TEST_COMMAND's argument (shimmer_btsd.h:100-107 `FW_TEST_COMMANDS`; AmCommandDetails
/// `FW_TEST_COMMAND`).
pub mod test {
    /// Starts the SD card and LED test (a node out of its dock only).
    pub const SD_AND_LED_START: u8 = 1;
    pub const SD_STOP: u8 = 2;
    pub const LEDS: u8 = 3;
    /// Resets the heart rate algorithm, while sensing.
    pub const HR_RESET: u8 = 4;
    /// Sets the red LED from the byte after it: bit 0 its state, and bit 1 with bit 0 forces it on
    /// and sets RSP_STATUS bit 7 (main.c:3080-3085, :3133-3134). SpanComms.java:697 sends 3 or 0.
    pub const SET_LED: u8 = 5;
}

/// A radio payload: the AM id, then its arguments.
pub fn command(am: u8, args: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(1 + args.len());
    payload.push(am);
    payload.extend_from_slice(args);
    payload
}

/// `GET_DATA, 0` or `GET_STATUS, 0` (SpanComms SPAN_INSTRUCTION; main.c:2945-2947 answers GET_DATA
/// only with exactly that).
pub fn get_data() -> Vec<u8> {
    command(am::GET_DATA, &[0])
}

pub fn get_status() -> Vec<u8> {
    command(am::GET_STATUS, &[0])
}

/// STARTSTOP to start recording session `session`: `START_RECORDING`, then the session,
/// big-endian (SpanComms.startSdLoggingAll; main.c:3005-3008). A node takes session 0 as no
/// session and starts nothing, so a caller should not send it.
pub fn start_recording(session: u16) -> Vec<u8> {
    let [hi, lo] = session.to_be_bytes();
    command(am::STARTSTOP, &[START_RECORDING, hi, lo])
}

/// STARTSTOP with one argument: `STOP_RECORDING` or `STOP_ALL`.
pub fn stop(argument: u8) -> Vec<u8> {
    command(am::STARTSTOP, &[argument])
}

/// TEST_COMMAND: the sub-command, and for `test::SET_LED` the LED byte after it.
pub fn test_command(sub: u8, led: u8) -> Vec<u8> {
    if sub == test::SET_LED {
        command(am::TEST_COMMAND, &[sub, led])
    } else {
        command(am::TEST_COMMAND, &[sub])
    }
}

/// The host's time as SYNC carries it: ticks of 32768 Hz since 1970, from milliseconds as the Java
/// host converts them (SpanComms.java:275, `(long)(System.currentTimeMillis() * 32.768)`, a
/// double product truncated).
pub fn sync_ticks(wall_ms: u64) -> u64 {
    (wall_ms as f64 * 32.768) as u64
}

/// SYNC: the host's time in ticks, eight bytes big-endian (SpanComms.java:274-278; the node reads
/// it so, main.c:3090-3096).
pub fn sync(wall_ms: u64) -> Vec<u8> {
    command(am::SYNC, &sync_ticks(wall_ms).to_be_bytes())
}

// --- What the Span receives --------------------------------------------------------------------

/// The CC2420's RSSI byte is signed, and dBm is it plus this (AmCommandDetails.java:30, citing the
/// CC2420 datasheet §23). The Span's firmware carries -38 as `RSSI_OFFSET`
/// (SR9_SPAN/include/hal/hal_cc2420.h:126), but only for its energy-detect scale, never on the wire.
pub const RSSI_OFFSET_DBM: i16 = -45;
/// The raw RSSI the nRF52840 Span sends for a point of a spectrum scan it could not measure
/// (verisense-firmware `SR9_SPAN_NRF52840/span_radio.c:322, :387-393` at `a544feb`, `INT8_MIN`).
/// The Java host knows no such value and would show it as -173 dBm.
pub const RSSI_NO_READING: i8 = -128;

/// dBm from a raw RSSI byte.
pub fn rssi_dbm(raw: i8) -> i16 {
    raw as i16 + RSSI_OFFSET_DBM
}

/// A radio frame the Span received (RX_DATA): its payload is the destination and source
/// addresses, big-endian, the radio payload (AM id first), and the RSSI byte (main.c:234-256; LEN
/// is the radio payload's length plus seven).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RxFrame {
    pub destination: u16,
    pub source: u16,
    pub am: u8,
    /// The radio payload after its AM id.
    pub data: Vec<u8>,
    pub rssi_raw: i8,
}

impl RxFrame {
    /// The frame in an RX_DATA payload, or None if it is shorter than six bytes: two addresses, an
    /// AM id and the RSSI. CommsProtocolWiredSpan.processRadioPacket drops four bytes or fewer;
    /// five would throw there (its data length would be -1), so a frame with no AM id is dropped
    /// here too.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        if payload.len() < 6 {
            return None;
        }
        let rssi = payload[payload.len() - 1];
        Some(RxFrame {
            destination: u16::from_be_bytes([payload[0], payload[1]]),
            source: u16::from_be_bytes([payload[2], payload[3]]),
            am: payload[4],
            data: payload[5..payload.len() - 1].to_vec(),
            rssi_raw: rssi as i8,
        })
    }

    /// The RX_DATA payload this frame arrives in.
    pub fn payload(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(6 + self.data.len());
        p.extend_from_slice(&self.destination.to_be_bytes());
        p.extend_from_slice(&self.source.to_be_bytes());
        p.push(self.am);
        p.extend_from_slice(&self.data);
        p.push(self.rssi_raw as u8);
        p
    }

    pub fn rssi_dbm(&self) -> i16 {
        rssi_dbm(self.rssi_raw)
    }

    /// The radio payload, AM id first.
    pub fn radio_payload(&self) -> Vec<u8> {
        command(self.am, &self.data)
    }
}

/// A node's reading (RSP_DATA): the GSR word, little-endian, its top two bits the range and the
/// rest the ADC count, then the heart rate, 0xFF for none (main.c:2964-2975). A node in its dock
/// would answer with the single byte 1 (main.c:2948-2953), which holds no reading; but the whole
/// handler sits under `if (!docked)` (main.c:2941) in this firmware, so a docked node answers
/// nothing at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeData {
    pub gsr_range: u8,
    pub gsr_adc: u16,
    pub heart_rate: Option<u8>,
}

impl NodeData {
    /// The reading in RSP_DATA's data (after the AM id), or None for one with no reading.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let b = data.get(..3)?;
        let word = u16::from_le_bytes([b[0], b[1]]);
        Some(NodeData {
            gsr_range: (word >> 14) as u8,
            gsr_adc: word & 0x3FFF,
            heart_rate: (b[2] != 0xFF).then_some(b[2]),
        })
    }
}

/// RSP_STATUS's status bits (main.c:3128-3140).
pub mod status {
    pub const DOCKED: u8 = 0x01;
    pub const SENSING: u8 = 0x02;
    pub const RESERVED: u8 = 0x04;
    pub const LOGGING: u8 = 0x08;
    pub const STREAMING: u8 = 0x10;
    pub const TEST_SD: u8 = 0x20;
    pub const FILE_BAD: u8 = 0x40;
    /// The red LED forced on (`test::SET_LED` with bits 0 and 1).
    pub const LED_RED_FORCED: u8 = 0x80;
}

/// A node's status (RSP_STATUS): the status bits, the battery's ADC count (little-endian), the
/// charger's byte, and four more bytes, little-endian (main.c:3128-3143): the KiB the node's
/// sessions hold. The GQ fills them with `GetFreeKB(0)`, which is free space by name only: it
/// returns the card's total sectors less its free ones, in KiB (main.c:1188-1238), and the Java
/// host stores it as the used space (ShimmerGQ_802154.parseStatusResponse, `setDriveUsedSpaceKB`).
/// The GQ sends its FatFs error code here instead when its card is bad. A Verisense NeuroLynQ node
/// sends its store's used KiB, counted in whole erase blocks, so it climbs in steps while it logs.
/// A node's oldest firmware sends no such bytes: None.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeStatus {
    pub status: u8,
    pub battery_adc: u16,
    pub charger: u8,
    pub used_kib: Option<u32>,
}

impl NodeStatus {
    /// The status in RSP_STATUS's data (after the AM id), or None if shorter than four bytes. The
    /// Java host takes the last four only when eight came (parseStatusResponse), as here.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let b = data.get(..4)?;
        Some(NodeStatus {
            status: b[0],
            battery_adc: u16::from_le_bytes([b[1], b[2]]),
            charger: b[3],
            used_kib: data
                .get(4..8)
                .map(|k| u32::from_le_bytes([k[0], k[1], k[2], k[3]])),
        })
    }

    pub fn is(&self, bit: u8) -> bool {
        self.status & bit != 0
    }
}

/// The spectrum scan's points in dBm, from its reply: the first `SPECTRUM_POINTS` bytes, as
/// SpanComms.processSpectrumAnalyserResponse keeps them, or None if fewer came. A point the
/// nRF52840 Span could not measure (`RSSI_NO_READING`) is None.
pub fn spectrum_dbm(payload: &[u8]) -> Option<Vec<Option<i16>>> {
    let points = payload.get(..SPECTRUM_POINTS)?;
    Some(
        points
            .iter()
            .map(|&b| (b as i8 != RSSI_NO_READING).then(|| rssi_dbm(b as i8)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_follow_the_low_byte() {
        assert_eq!(slot_index(0x0000), None);
        assert_eq!(slot_index(0x0001), Some(0));
        assert_eq!(slot_index(0x0101), Some(0));
        assert_eq!(slot_index(0x0032), Some(49));
        assert!(addresses_collide(0x0001, 0x0101));
        assert!(addresses_collide(0x0000, 0x0002));
        assert!(!addresses_collide(0x0001, 0x0002));
        assert_eq!(sweep_ms(WINDOW_TICKS_NEUROLYNQ, 50), 200);
        assert_eq!(sweep_ms(WINDOW_TICKS_NEUROLYNQ, 0), 0);
        assert_eq!(window_ticks_from_seconds(0.004), WINDOW_TICKS_NEUROLYNQ);
        assert_eq!(window_ticks_from_seconds(0.025), WINDOW_TICKS_CONSENSYS_GQ);
    }

    #[test]
    fn channels() {
        assert_eq!(channel_centre_mhz(11), 2405);
        assert_eq!(channel_centre_mhz(26), 2480);
        assert!(is_valid_channel(19) && !is_valid_channel(10) && !is_valid_channel(27));
    }

    #[test]
    fn sync_is_the_java_double_product() {
        // 2026-09-18T12:00:00Z
        let ms = 1_789_732_800_000u64;
        assert_eq!(sync_ticks(ms), (ms as f64 * 32.768) as u64);
        let payload = sync(ms);
        assert_eq!(payload[0], am::SYNC);
        assert_eq!(
            u64::from_be_bytes(payload[1..9].try_into().unwrap()),
            sync_ticks(ms)
        );
    }
}
