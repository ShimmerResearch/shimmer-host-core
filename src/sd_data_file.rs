//! An SD data file, as the LogAndStream firmware writes it to its card (the firmware's
//! `SDCard/shimmer_sd_data_file.c`; the format is in log-and-stream-common,
//! docs/SHIMMER3_SD_CARD_FORMAT.md): a header, then the samples as fixed-size records. A port of
//! the Java ShimmerSDLog, which Consensys imports with; the tests require its results.
//!
//! The host passes the file's bytes in, in order and in any chunks, and the reader returns events,
//! as the protocol does: INITIALISED once the header is read (the device and its channels are
//! known from then on), a SAMPLE per record, DISCARDED for what is dropped, and ERROR for a file
//! this core does not read. Nothing here does I/O. One reader serves one file: each file of a
//! session (`000`, `001`, ...) carries its own header and clocks.
//!
//! The header is 256 bytes from a Shimmer3 and 384 from a Shimmer3R; its hardware version, in the
//! first 256, says which. A record is a Bluetooth data packet without its header byte and
//! checksum. When the trial uses SD sync, the records come in blocks of up to 512 bytes, each led
//! by the node's 9-byte sync offset.

use crate::model::{Channel, DeviceModel};
use crate::protocol::Event;

/// SD_WRITE_BUF_SIZE: the records are written in blocks no larger than this.
const SD_BLOCK_BYTES: usize = 512;
/// A block's sync offset, when the trial uses SD sync.
const SD_SYNC_OFFSET_BYTES: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Header,
    Records,
    Failed,
}

pub struct SdDataFile {
    model: DeviceModel,
    stage: Stage,
    rx: Vec<u8>,
    /// With sync: whole records per block, and how many of the current block have been read.
    records_per_block: usize,
    in_block: usize,
    records: u64,
    dropped_records: u64,
}

impl Default for SdDataFile {
    fn default() -> Self {
        Self::new()
    }
}

impl SdDataFile {
    pub fn new() -> Self {
        SdDataFile {
            model: DeviceModel::new(),
            stage: Stage::Header,
            rx: Vec::new(),
            records_per_block: 0,
            in_block: 0,
            records: 0,
            dropped_records: 0,
        }
    }

    /// The device as the header describes it; complete from INITIALISED on.
    pub fn model(&self) -> &DeviceModel {
        &self.model
    }

    /// The channels of every sample, in the order of `Sample::values`; known from INITIALISED on.
    pub fn channels(&self) -> &[Channel] {
        self.model.channels()
    }

    /// Records read, including those dropped.
    pub fn records(&self) -> u64 {
        self.records
    }

    /// Records dropped because the firmware never stamped them.
    pub fn dropped_records(&self) -> u64 {
        self.dropped_records
    }

    /// The file's bytes, in order.
    pub fn receive(&mut self, data: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        if self.stage == Stage::Failed {
            return events;
        }
        self.rx.extend_from_slice(data);
        if self.stage == Stage::Header && !self.read_header(&mut events) {
            return events;
        }
        let mut at = 0;
        loop {
            let offset_bytes = if self.model.sd_sync() && self.in_block == 0 {
                SD_SYNC_OFFSET_BYTES
            } else {
                0
            };
            let end = at + offset_bytes + self.model.packet_size;
            if end > self.rx.len() {
                break;
            }
            let offset = (offset_bytes > 0).then(|| &self.rx[at..at + offset_bytes]);
            let record = &self.rx[at + offset_bytes..end];
            self.records += 1;
            match self.model.decode_sd_record(record, offset) {
                Some(sample) => events.push(Event::Sample(sample)),
                None => {
                    self.dropped_records += 1;
                    events.push(Event::Discarded(format!(
                        "record {} dropped: the firmware never stamped it (timestamp 0)",
                        self.records
                    )));
                }
            }
            if self.model.sd_sync() {
                self.in_block = (self.in_block + 1) % self.records_per_block;
            }
            at = end;
        }
        self.rx.drain(..at);
        events
    }

    /// The end of the file: reports what was left over.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        match self.stage {
            Stage::Failed => {}
            Stage::Header => events.push(Event::Error(format!(
                "the file ends inside its header, after {} byte(s)",
                self.rx.len()
            ))),
            Stage::Records if !self.rx.is_empty() => events.push(Event::Discarded(format!(
                "{} byte(s) at the end of the file are not a whole record",
                self.rx.len()
            ))),
            Stage::Records => {}
        }
        self.rx.clear();
        events
    }

    /// Reads the header once it has all arrived; false until then, or if the file is not one
    /// this core reads.
    fn read_header(&mut self, events: &mut Vec<Event>) -> bool {
        // The hardware version (bytes 30-31) says how long the header is.
        if self.rx.len() < 32 {
            return false;
        }
        let size = if self.rx[30] == 0 {
            DeviceModel::sd_header_size(self.rx[31])
        } else {
            256
        };
        if self.rx.len() < size {
            return false;
        }
        let header: Vec<u8> = self.rx.drain(..size).collect();
        if let Err(why) = self.model.apply_sd_header(&header) {
            self.stage = Stage::Failed;
            self.rx.clear();
            events.push(Event::Error(why));
            return false;
        }
        let record = self.model.packet_size;
        if self.model.sd_sync() {
            self.records_per_block = (SD_BLOCK_BYTES - SD_SYNC_OFFSET_BYTES) / record;
        }
        self.stage = Stage::Records;
        let m = &self.model;
        events.push(Event::Initialised(format!(
            "{}, {}, {} Hz, SD data file, records of {} bytes{}",
            m.hardware_text(),
            m.firmware_version_text(),
            m.sampling_rate,
            record,
            if m.sd_sync() { ", SD sync" } else { "" }
        )));
        true
    }
}
