//! The algorithm hub's own firmware (the MAX32674C of a Pulse+ from revision 9) sent to it through
//! the Verisense, as `VerisenseSession::upload_hub_firmware` runs it: the image read and checked,
//! and its pages sent, sent again and ended.
//!
//! The firmware is the reference: verisense-firmware `MAX32674C/FlashUpdate/hubFwUpload.c` and
//! `flashUpdater.c`, and VERISENSE_SENSOR_HUB_ALGORITHMS.md 6. The image is Maxim's `.msbl`: a
//! 76-byte header, then pages of 8208 bytes (8 KB encrypted, and 16 bytes of tag). BEGIN carries
//! the header: the Verisense starts the hub's bootloader, gives it the header's keys and **erases
//! the hub's application**, then ACKs, 2 to 3 s later. Each page goes as chunks in order, none of
//! them answered but the page's last, which is once the hub has flashed the page (about 0.7 s):
//! ACK_NEXT_STAGE, or a NACK. A chunk out of its place is NACKed too, and the page starts again
//! at its first byte. END starts the hub's new application and answers with its version.
//!
//! Where the firmware leaves the host the choice:
//! - **An image is checked before anything is sent**: its magic, its length, and the die it is
//!   built for, as BEGIN erases the hub before a page could show that the image is another's.
//! - **A page refused is sent again** from its start, once the device has been quiet for
//!   `PAGE_SETTLE_MS`, as each chunk that was still on its way is refused as well; so is one not
//!   answered within `PAGE_TIMEOUT_MS`. After `PAGE_ATTEMPTS` of one page the upload is given up
//!   and the device told so (ABORT), which leaves the hub with no application.
//! - **Over USB** the upload needs firmware v2.02.001 (`USB_MIN_FIRMWARE`). The chunks are not
//!   answered: over BLE each write's own response paces them, but a serial port takes the page
//!   at once, and firmware before it lost bytes of messages that came back to back, after BEGIN
//!   had erased the hub.

use super::message::{debug_mode, encode, header, Command, Property};
use super::{FirmwareVersion, HardwareVersion, VERISENSE_PULSE_PLUS};

/// The `.msbl` header's bytes, all of which BEGIN carries.
pub const HEADER_BYTES: usize = 0x4C;
/// A page's bytes in the image.
pub const PAGE_BYTES: usize = 8208;
/// The die the hub's image is built for, as its header names it: the MAX32674C is a MAX32670 with
/// Maxim's algorithms.
pub const TARGET: &str = "MAX32670";
/// A page's bytes in one write. Each write is a message of nine bytes more, which one BLE packet
/// carries at any MTU a Verisense link settles on.
pub const CHUNK_BYTES: usize = 64;

/// How long BEGIN waits for its ACK: the hub's bootloader started and its flash erased.
pub const BEGIN_TIMEOUT_MS: u64 = 15_000;
/// How long a page waits for its answer, from when it is handed to the host: 129 writes, each with
/// its response over BLE, then the hub's flash.
pub const PAGE_TIMEOUT_MS: u64 = 30_000;
/// How long the device must be quiet after a page is refused before it is sent again.
pub const PAGE_SETTLE_MS: u64 = 1000;
/// The times a page is sent before the upload is given up.
pub const PAGE_ATTEMPTS: u32 = 5;
/// How long END waits for the hub to start its application and give its version.
pub const END_TIMEOUT_MS: u64 = 8000;

/// The first firmware that takes the upload over USB (DEV-1816). Over BLE any with the hub does.
pub const USB_MIN_FIRMWARE: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 1,
};

const MAGIC: &str = "msbl";
const TARGET_AT: usize = 8;
const TARGET_BYTES: usize = 16;
const PAGES_AT: usize = 0x44;

const BEGIN: u8 = 0;
const PAGE_CHUNK: u8 = 1;
const END: u8 = 2;
const ABORT: u8 = 3;

/// Whether the board has the hub: a Pulse+ from revision 9 (shimmer_boards.c,
/// ShimBrd_isMax32674CSupportedForHwVersion).
pub fn has_hub(hardware: HardwareVersion) -> bool {
    hardware.major == VERISENSE_PULSE_PLUS && hardware.minor >= 9
}

/// A `.msbl` image for the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubImage {
    header: Vec<u8>,
    /// Its pages, one after another.
    pages: Vec<u8>,
}

/// A NUL-padded ASCII field.
fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                '?'
            }
        })
        .collect()
}

impl HubImage {
    /// Reads a `.msbl` file. Refused unless it starts with `msbl`, names the hub's die, has a page
    /// and holds every page its header counts; bytes after them are left out.
    pub fn parse(file: &[u8]) -> Result<HubImage, String> {
        if file.len() < HEADER_BYTES {
            return Err(format!(
                "not a .msbl image: {} bytes, less than its {}-byte header",
                file.len(),
                HEADER_BYTES
            ));
        }
        let magic = ascii(&file[..MAGIC.len()]);
        if magic != MAGIC {
            return Err(format!(
                "not a .msbl image: it starts \"{}\", not \"{}\"",
                magic, MAGIC
            ));
        }
        let target = ascii(&file[TARGET_AT..TARGET_AT + TARGET_BYTES]);
        if target != TARGET {
            return Err(format!(
                "the image is built for \"{}\", not the algorithm hub's \"{}\"",
                target, TARGET
            ));
        }
        let pages = u16::from_le_bytes([file[PAGES_AT], file[PAGES_AT + 1]]) as usize;
        let end = HEADER_BYTES + pages * PAGE_BYTES;
        if pages == 0 || file.len() < end {
            return Err(format!(
                "the image is cut short: its header counts {} pages, {} bytes in all, and it \
                 holds {}",
                pages,
                end,
                file.len()
            ));
        }
        Ok(HubImage {
            header: file[..HEADER_BYTES].to_vec(),
            pages: file[HEADER_BYTES..end].to_vec(),
        })
    }

    /// How many pages it has, 1 or more.
    pub fn page_count(&self) -> u16 {
        (self.pages.len() / PAGE_BYTES) as u16
    }

    pub(crate) fn begin(&self) -> Vec<u8> {
        stage(BEGIN, &self.header)
    }

    /// A page's writes, in order.
    pub(crate) fn page(&self, page: u16) -> Vec<Vec<u8>> {
        let at = page as usize * PAGE_BYTES;
        self.pages[at..at + PAGE_BYTES]
            .chunks(CHUNK_BYTES)
            .enumerate()
            .map(|(i, chunk)| {
                let mut args = page.to_le_bytes().to_vec();
                args.extend_from_slice(&((i * CHUNK_BYTES) as u16).to_le_bytes());
                args.extend_from_slice(chunk);
                stage(PAGE_CHUNK, &args)
            })
            .collect()
    }
}

/// A stage's write: the debug mode, the stage, its arguments.
fn stage(stage: u8, args: &[u8]) -> Vec<u8> {
    let mut payload = vec![debug_mode::HUB_FW_UPLOAD, stage];
    payload.extend_from_slice(args);
    encode(header(Command::Write, Property::FwDebug), &payload)
}

pub(crate) fn end() -> Vec<u8> {
    stage(END, &[])
}

pub(crate) fn abort() -> Vec<u8> {
    stage(ABORT, &[])
}

/// The version END answers with: ASCII, any NULs and spaces at its end left out.
pub(crate) fn version(payload: &[u8]) -> String {
    ascii(payload).trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stage {
    /// BEGIN written; its ACK is awaited.
    Begin,
    /// A page written; its answer is awaited.
    Page,
    /// The page refused: sent again once the device has been quiet for `PAGE_SETTLE_MS`.
    Settling,
    /// END written; the hub's version is awaited.
    End,
    /// Given up, ABORT written; the result held until its ACK, or its wait is over.
    Aborting(String),
}

/// An upload under way.
#[derive(Debug, Clone)]
pub(crate) struct HubUpload {
    pub(crate) image: HubImage,
    pub(crate) stage: Stage,
    /// The page being sent.
    pub(crate) page: u16,
    /// How many times it has been sent.
    pub(crate) attempts: u32,
}

impl HubUpload {
    pub(crate) fn new(image: HubImage) -> Self {
        HubUpload {
            image,
            stage: Stage::Begin,
            page: 0,
            attempts: 0,
        }
    }

    /// The page being sent, in words, counted from 1.
    pub(crate) fn page_of(&self) -> String {
        format!("page {} of {}", self.page + 1, self.image.page_count())
    }
}
