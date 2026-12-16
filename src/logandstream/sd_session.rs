//! An SD session: the files one logging session writes to the card, `000`, `001`, ..., read as
//! one recording. The firmware opens a directory for the session when logging starts, and in it a
//! new file every hour of sampling. It builds the header once, from the configuration, when
//! logging starts, and writes it at the head of each file with that file's own initial timestamp
//! (the firmware's `SDCard/shimmer_sd_data_file.c`, ShimSdDataFile_fileInit and
//! ShimSdDataFile_writeToCard; log-and-stream-common, docs/SHIMMER3_SD_CARD_FORMAT.md §1.3 and
//! §4.1). The files are put together as Consensys imports a session (the Java UtilDock and
//! ParserLoggedDataToDatabase): in the order of their numbers, every header matching the first's,
//! and a file holding only its header left out.
//!
//! `session_files` chooses a session's files from the names in its directory, and `SdSession`
//! reads them one after another, as `SdDataFile` reads one: the host passes each file's bytes in,
//! in any chunks, and gets the same events, with INITIALISED once for the session. Nothing here
//! does I/O: which directory to read, and what to do about a file that is refused, are the host's.
//!
//! Each file is read by an `SdDataFile` of its own, so each is placed by its own header: its
//! records' times on its initial timestamp, its real time on its RTC difference (on a Shimmer3R,
//! the initial timestamp's top bytes), and the gyro's on-the-fly offset calibration starts afresh
//! from the header's offset, as the Java's ParserLoggedDataToCSV reads a session. The time runs on
//! across the files, because each header holds the device's clock in full. The records counted
//! and dropped are the session's, summed over its files.

use crate::logandstream::model::{Channel, DeviceModel};
use crate::logandstream::protocol::Event;
use crate::logandstream::sd_data_file::SdDataFile;

/// Chooses a session's data files from the names in its directory, in the order to read them,
/// which is by number: `999` comes before `1000`, which the firmware writes after it. A name with
/// a dot is not a data file and is left out, as UtilDock lists a session; every other name must
/// be a file's number, and no number may be given twice. Err, saying why, for a name that is
/// neither, a number given twice, or no data file at all.
pub fn session_files<'a>(names: &[&'a str]) -> Result<Vec<&'a str>, String> {
    let mut numbered = Vec::new();
    for &name in names.iter().filter(|n| !n.contains('.')) {
        let number = name
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| name.parse::<u64>().ok())
            .flatten()
            .ok_or_else(|| {
                format!(
                    "\"{}\" is not a data file's name: a session's files are named by their numbers, 000, 001, ...",
                    name
                )
            })?;
        numbered.push((number, name));
    }
    if numbered.is_empty() {
        return Err(
            "no data file: a session's files are named by their numbers, 000, 001, ...".into(),
        );
    }
    numbered.sort();
    if let Some(pair) = numbered.windows(2).find(|pair| pair[0].0 == pair[1].0) {
        return Err(format!(
            "file {} is given twice, as \"{}\" and \"{}\"",
            pair[0].0, pair[0].1, pair[1].1
        ));
    }
    Ok(numbered.into_iter().map(|(_, name)| name).collect())
}

/// The header bytes compared between a session's files all fall within its first 33.
const COMPARED_BYTES: usize = 33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// No file is open.
    Between,
    /// The file's header has not all arrived.
    Header,
    /// The file's header matched the first's, and its records are read.
    Records,
    /// The file was refused; the rest of its bytes are ignored.
    Refused,
}

/// What the session's first file says that every later file's header must say too.
struct First {
    head: Vec<u8>,
    sampling_rate: f64,
    channels: Vec<Channel>,
}

pub struct SdSession {
    stage: Stage,
    /// The name of the file open, for what the events say about it.
    name: String,
    /// The first bytes of the file open, which hold the header fields compared.
    head: Vec<u8>,
    /// The reader of the file open, until its header is accepted.
    opening: SdDataFile,
    /// The reader of the last file whose header was accepted, which may be the file open.
    file: SdDataFile,
    first: Option<First>,
    /// Records read, and dropped, in the files finished.
    records: u64,
    dropped_records: u64,
}

impl Default for SdSession {
    fn default() -> Self {
        Self::new()
    }
}

impl SdSession {
    pub fn new() -> Self {
        SdSession {
            stage: Stage::Between,
            name: String::new(),
            head: Vec::new(),
            opening: SdDataFile::new(),
            file: SdDataFile::new(),
            first: None,
            records: 0,
            dropped_records: 0,
        }
    }

    /// The device as the session's headers describe it; complete from INITIALISED on. It is the
    /// last file's whose header was accepted, which carries that file's calibration and clocks.
    pub fn model(&self) -> &DeviceModel {
        self.file.model()
    }

    /// The channels of every sample, in the order of `Sample::values`, the same in every file;
    /// known from INITIALISED on.
    pub fn channels(&self) -> &[Channel] {
        self.file.channels()
    }

    /// Records read in the session's files, including those dropped.
    pub fn records(&self) -> u64 {
        self.records + self.open_file().map_or(0, |f| f.records())
    }

    /// Records dropped because the firmware never stamped them, in all the session's files.
    pub fn dropped_records(&self) -> u64 {
        self.dropped_records + self.open_file().map_or(0, |f| f.dropped_records())
    }

    /// Starts the next file of the session, in the order `session_files` gives; `name` is the
    /// name it was chosen by. A file still open is finished first, and its last events returned.
    pub fn start_file(&mut self, name: &str) -> Vec<Event> {
        let events = self.finish_file();
        self.stage = Stage::Header;
        self.name = name.to_string();
        self.head.clear();
        self.opening = SdDataFile::new();
        events
    }

    /// The open file's bytes, in order. What it says about the file names the file.
    pub fn receive(&mut self, data: &[u8]) -> Vec<Event> {
        match self.stage {
            Stage::Between | Stage::Refused => Vec::new(),
            Stage::Records => {
                let events = self.file.receive(data);
                self.label(events)
            }
            Stage::Header => {
                let wanted = COMPARED_BYTES.saturating_sub(self.head.len());
                self.head.extend_from_slice(&data[..wanted.min(data.len())]);
                let events = self.opening.receive(data);
                self.read_header(events)
            }
        }
    }

    /// The end of the open file: reports what was left over, as `SdDataFile::finish` does. A file
    /// the firmware created and never wrote to, which a session whose power failed just after a
    /// new file was opened ends with, is left out, as one holding only its header is.
    pub fn finish_file(&mut self) -> Vec<Event> {
        let events = match self.stage {
            Stage::Between | Stage::Refused => Vec::new(),
            Stage::Header if self.head.is_empty() => Vec::new(),
            Stage::Header => {
                let events = self.opening.finish();
                self.label(events)
            }
            Stage::Records => {
                let events = self.file.finish();
                self.records += self.file.records();
                self.dropped_records += self.file.dropped_records();
                self.label(events)
            }
        };
        self.stage = Stage::Between;
        events
    }

    /// The end of the session: finishes the open file, then an ERROR if no file held a sample.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut events = self.finish_file();
        if self.records == self.dropped_records {
            events.push(Event::Error(
                "no data: none of the session's files holds a sample".into(),
            ));
        }
        events
    }

    fn open_file(&self) -> Option<&SdDataFile> {
        (self.stage == Stage::Records).then_some(&self.file)
    }

    /// The events of the open file's reader while its header arrives. Once it is read, the
    /// session's first header is kept, and a later one compared with it: if it matches, the
    /// file's records are the session's; if not, the file is refused, and so is a file its reader
    /// refuses.
    fn read_header(&mut self, events: Vec<Event>) -> Vec<Event> {
        match events.first() {
            Some(Event::Initialised(_)) => {}
            Some(Event::Error(_)) => {
                self.stage = Stage::Refused;
                return self.label(events);
            }
            _ => return events,
        }
        let model = self.opening.model();
        let events = match &self.first {
            None => {
                self.first = Some(First {
                    head: self.head.clone(),
                    sampling_rate: model.sampling_rate,
                    channels: model.channels().to_vec(),
                });
                events
            }
            Some(first) => match unlike(first, &self.head, model) {
                Some(why) => {
                    self.stage = Stage::Refused;
                    return vec![Event::Error(format!(
                        "file {} refused: its {}",
                        self.name, why
                    ))];
                }
                // The session was initialised by its first file.
                None => events.into_iter().skip(1).collect(),
            },
        };
        self.file = std::mem::take(&mut self.opening);
        self.stage = Stage::Records;
        self.label(events)
    }

    /// Names the open file in what its reader reports.
    fn label(&self, events: Vec<Event>) -> Vec<Event> {
        events
            .into_iter()
            .map(|e| match e {
                Event::Discarded(m) => Event::Discarded(format!("file {}: {}", self.name, m)),
                Event::Error(m) => Event::Error(format!("file {}: {}", self.name, m)),
                e => e,
            })
            .collect()
    }
}

/// How a later file's header differs from the first's, if it does: the four fields Consensys
/// compares (ParserLoggedDataToDatabase.compareSDHeader), and then the channels, so that every
/// sample of the session has the same columns.
fn unlike(first: &First, head: &[u8], model: &DeviceModel) -> Option<String> {
    let f = &first.head;
    // SDH_MAC_ADDR, bytes 24-29.
    let mac = |h: &[u8]| -> String { h[24..30].iter().map(|b| format!("{:02X}", b)).collect() };
    // SDH_SENSORS0..4, bytes 3-7, as ShimmerSDLog takes them from LogAndStream: without the MPL
    // channels (bit 1 of byte 5, and bytes 6 and 7), which it never logs.
    let sensors = |h: &[u8]| [h[3], h[4], h[5] & !0x02];
    if mac(head) != mac(f) {
        Some(format!(
            "MAC address ({}) is not the first file's ({})",
            mac(head),
            mac(f)
        ))
    } else if model.sampling_rate != first.sampling_rate {
        Some(format!(
            "sampling rate ({} Hz) is not the first file's ({} Hz)",
            model.sampling_rate, first.sampling_rate
        ))
    } else if sensors(head) != sensors(f) {
        Some("enabled sensors (header bytes 3-7) are not the first file's".into())
    } else if head[32] != f[32] {
        // SDH_MYTRIAL_ID.
        Some(format!(
            "trial ID ({}) is not the first file's ({})",
            head[32], f[32]
        ))
    } else if model.channels() != first.channels {
        Some("channels are not the first file's".into())
    } else {
        None
    }
}
