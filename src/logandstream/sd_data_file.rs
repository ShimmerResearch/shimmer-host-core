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
//! checksum. Files from every LogAndStream release are read: on a Shimmer3 before v0.5.4 a record's
//! timestamp is 2 bytes, and before v0.6.13 the header records no expansion board
//! (`model::Feature`).
//!
//! A file logged with SD sync (several nodes synchronised while logging, which interleaves an
//! offset with the records) is refused with an ERROR: this library does not support SD sync, and
//! Consensys PRO imports those files.

use crate::logandstream::model::{Channel, DeviceModel};
use crate::logandstream::protocol::Event;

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
        while at + self.model.packet_size <= self.rx.len() {
            let end = at + self.model.packet_size;
            let record = &self.rx[at..end];
            self.records += 1;
            match self.model.decode_sd_record(record) {
                Some(sample) => events.push(Event::Sample(sample)),
                None => {
                    self.dropped_records += 1;
                    events.push(Event::Discarded(format!(
                        "record {} dropped: the firmware never stamped it (timestamp 0)",
                        self.records
                    )));
                }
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
        self.stage = Stage::Records;
        let m = &self.model;
        events.push(Event::Initialised(format!(
            "{}, {}, {} Hz, SD data file, records of {} bytes",
            m.hardware_text(),
            m.firmware_version_text(),
            m.sampling_rate,
            m.packet_size
        )));
        true
    }
}
