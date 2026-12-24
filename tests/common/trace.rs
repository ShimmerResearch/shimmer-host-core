//! Conformance traces (see conformance/README.md): every call into the protocol, an SD data file's
//! or an SD session's reader, a module update, the dock, a Verisense session or a Verisense's
//! firmware update, and everything it produced, and the factory test reports and the files beside
//! a data file read; recorded by the Rust tests and replayed by every binding.

use std::fmt::Write as _;
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use shimmer_host_core::common::kinematic::Matrix;
use shimmer_host_core::common::record::{Record, Value};
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::if820::{Characteristic, If820Update, Service, Step as UpdateStep};
use shimmer_host_core::logandstream::audio::{AudioFingerprintFile, AudioWavHeader};
use shimmer_host_core::logandstream::calibration::{CalibrationView, CalibrationWarning};
use shimmer_host_core::logandstream::dock::{DockEvent, DockOutput, DockProtocol};
use shimmer_host_core::logandstream::event_channel::{
    self, ButtonLogging, ButtonModeParts, EventFile,
};
use shimmer_host_core::logandstream::factory_test_report::FactoryTestReport;
use shimmer_host_core::logandstream::model::{
    Channel, Format, RewrittenBytes, SHIMMER_3, SHIMMER_3R,
};
use shimmer_host_core::logandstream::names::{self, NameField, NameRecord, Names};
use shimmer_host_core::logandstream::protocol::{Event, LogAndStreamProtocol, Output};
use shimmer_host_core::logandstream::sd_data_file::SdDataFile;
use shimmer_host_core::logandstream::sd_session::{self, SdSession};
use shimmer_host_core::smartdock::{
    SlotAccess, SmartDockEvent, SmartDockOutput, SmartDockProtocol,
};
use shimmer_host_core::verisense::dfu::{
    ButtonlessEntry, Channel as DfuChannel, DfuAttempts, Object as DfuObject, Outcome,
    Retry as DfuRetry, SecureDfu, Stage, Step as DfuStep, Transport,
};
use shimmer_host_core::verisense::factory_test_report::FactoryTestReport as VerisenseFactoryTestReport;
use shimmer_host_core::verisense::fields;
use shimmer_host_core::verisense::message::HardwareTest;
use shimmer_host_core::verisense::session::{
    AttemptEnd, Cause, ConnectRetry, DebugCommand as VDebugCommand, Event as VEvent, Link as VLink,
    Operation as VOperation, OperationEvent as VOperationEvent, Output as VOutput, Query as VQuery,
    Request as VRequest, Retry as VRetry, State as VState, VerisenseSession,
};
use shimmer_host_core::verisense::HardwareVersion;

pub const TRACE_HEADER: &str = "shimmer-host-core-trace\t1";
pub const SD_TRACE_HEADER: &str = "shimmer-host-core-sd-trace\t1";
pub const IF820_TRACE_HEADER: &str = "shimmer-host-core-if820-trace\t1";
pub const DOCK_TRACE_HEADER: &str = "shimmer-host-core-dock-trace\t1";
pub const SD_SESSION_TRACE_HEADER: &str = "shimmer-host-core-sd-session-trace\t1";
pub const FACTORY_REPORT_TRACE_HEADER: &str = "shimmer-host-core-factory-report-trace\t1";
pub const FILE_RECORDS_TRACE_HEADER: &str = "shimmer-host-core-file-records-trace\t1";
pub const BUTTON_MODE_TRACE_HEADER: &str = "shimmer-host-core-button-mode-trace\t1";
pub const VERISENSE_SESSION_TRACE_HEADER: &str = "shimmer-host-core-verisense-session-trace\t1";
pub const VERISENSE_DFU_TRACE_HEADER: &str = "shimmer-host-core-verisense-dfu-trace\t1";
pub const SMART_DOCK_TRACE_HEADER: &str = "shimmer-host-core-smart-dock-trace\t1";

/// The tests keep one clock, the wall clock. The monotonic clock is derived from it with a
/// different origin, so that a trace tells the two apart: a binding that swapped them would
/// fail. At the tests' usual start (1790960000000), the monotonic clock reads 1000.
pub const WALL_MINUS_MONOTONIC: u64 = 1_790_959_999_000;

pub fn time(wall_ms: u64) -> Time {
    Time::new(wall_ms - WALL_MINUS_MONOTONIC, wall_ms)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn state_name(state: State) -> &'static str {
    match state {
        State::Disconnected => "DISCONNECTED",
        State::Connecting => "CONNECTING",
        State::Ready => "READY",
        State::Starting => "STARTING",
        State::Streaming => "STREAMING",
        State::Stopping => "STOPPING",
        State::Failed => "FAILED",
        State::Testing => "TESTING",
        State::Configuring => "CONFIGURING",
        State::FactoryTesting => "FACTORY_TESTING",
        State::Transferring => "TRANSFERRING",
    }
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Calibrated => "CAL",
        Format::Raw => "UNCAL",
    }
}

/// Doubles as the 16 hex digits of their IEEE bits, separated by spaces.
/// A calibration as a trace keeps it: `calibration  <sensor ID>  <range>  <sensor>  <range's
/// label>  <33 values' bits>`, the values as calibration_values gives them.
/// A stream's timeline as the C ABI gives it (`shimmer_host_core_logandstream_timeline_values`, ABI 32): the
/// source (0 not placed, 1 the host's clock, 2 estimated, 3 exact), the first sample's time in ms
/// since 1970, its uncertainty in ms, the wraps added back, the wrap margin in ms, and (ABI 37)
/// the device's clock minus the host's in ms.
pub fn timeline_values(
    state: Option<shimmer_host_core::logandstream::model::TimelineState>,
) -> [f64; 6] {
    match state {
        None => [0.0, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN],
        Some(s) => [
            f64::from(s.source as u8),
            s.first_sample_ms,
            s.uncertainty_ms,
            f64::from(s.recovered_wraps),
            s.wrap_margin_ms,
            s.skew_ms,
        ],
    }
}

pub fn calibration_line(c: &CalibrationView) -> String {
    let mut values = c.in_force.to_vec();
    values.extend(c.defaults);
    values.extend([f64::from(u8::from(c.own)), f64::from(c.source), c.calib_time_ms as f64]);
    format!(
        "calibration\t{}\t{}\t{}\t{}\t{}",
        c.sensor_id,
        c.range,
        c.sensor_key,
        c.range_label,
        bits(&values)
    )
}

pub fn bits(values: &[f64]) -> String {
    let mut text = String::new();
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        let _ = write!(text, "{:016x}", v.to_bits());
    }
    text
}

/// The lines for one call's output: writes, then events, then the next deadline.
pub fn output_lines(out: &Output, p: &LogAndStreamProtocol) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!("write\t{}", hex(w)));
    }
    event_lines(&out.events, p.channels(), &mut lines);
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

/// The lines for an SD data file's call: its events, then the records read so far.
pub fn sd_output_lines(events: &[Event], file: &SdDataFile) -> Vec<String> {
    let mut lines = Vec::new();
    event_lines(events, file.channels(), &mut lines);
    lines.push(format!(
        "records\t{}\t{}",
        file.records(),
        file.dropped_records()
    ));
    lines
}

/// Events, as both kinds of trace write them; INITIALISED is followed by the channel list.
fn event_lines(events: &[Event], channels: &[Channel], lines: &mut Vec<String>) {
    for e in events {
        match e {
            Event::StateChanged(s) => lines.push(format!("event\tstate\t{}", state_name(*s))),
            Event::Initialised(text) => {
                lines.push(format!("event\tinitialised\t{}", text));
                for c in channels {
                    lines.push(format!(
                        "channel\t{}\t{}\t{}",
                        format_name(c.format),
                        c.units,
                        c.name
                    ));
                }
            }
            Event::Sample(s) => {
                lines.push(format!(
                    "event\tsample\t{}\t{}",
                    hex(&s.packet),
                    bits(&s.values)
                ));
            }
            Event::Error(text) => lines.push(format!("event\terror\t{}", text)),
            Event::Discarded(text) => lines.push(format!("event\tdiscarded\t{}", text)),
            Event::LinkLost(text) => lines.push(format!("event\tlinklost\t{}", text)),
            Event::DataRateProgress(rate) => lines.push(format!(
                "event\trateprogress\t{}",
                bits(&rate.values(false))
            )),
            Event::DataRateResult {
                rate,
                complete,
                message,
            } => lines.push(format!(
                "event\trateresult\t{}\t{}",
                bits(&rate.values(*complete)),
                message
            )),
            Event::ConfigurationResult {
                complete,
                sampling_rate,
                message,
            } => lines.push(format!(
                "event\tconfigresult\t{}\t{}",
                bits(&[u8::from(*complete) as f64, *sampling_rate]),
                message
            )),
            Event::Battery(b) => lines.push(format!(
                "event\tbattery\t{}\t{}",
                bits(&b.values()),
                b.summary()
            )),
            Event::Status(st) => lines.push(format!(
                "event\tstatus\t{}\t{}",
                bits(&st.values()),
                st.summary()
            )),
            Event::RealTimeClock(ms) => {
                lines.push(format!("event\tclock\t{}", bits(&[*ms as f64])))
            }
            Event::LoggingResult {
                start,
                complete,
                message,
            } => lines.push(format!(
                "event\tloggingresult\t{}\t{}",
                bits(&[u8::from(*complete) as f64, u8::from(*start) as f64]),
                message
            )),
            Event::FactoryTestResult(r) => lines.push(format!(
                "event\tfactorytest\t{}\t{}",
                bits(&r.values()),
                hex(r.text.as_bytes())
            )),
            Event::FactoryTestReportText(text) => lines.push(format!(
                "event\tfactorytestreporttext\t{}",
                hex(text.as_bytes())
            )),
            Event::CommandResult {
                command,
                complete,
                text,
            } => lines.push(format!(
                "event\tcommandresult\t{}\t{}",
                bits(&[u8::from(*complete) as f64, f64::from(*command)]),
                text
            )),
            Event::SdResult(r) => {
                lines.push(format!("event\tsdresult\t{}\t{}", bits(&r.values()), r.message));
                for e in &r.entries {
                    lines.push(format!("sdentry\t{}\t{}", bits(&e.values()), e.name));
                }
            }
            Event::NamesResult {
                command,
                complete,
                valid,
                message,
            } => lines.push(format!(
                "event\tnamesresult\t{}\t{}",
                bits(&[
                    u8::from(*complete) as f64,
                    f64::from(*command),
                    valid.map_or(-1.0, |v| u8::from(v) as f64)
                ]),
                message
            )),
            Event::SdData { offset, bytes } => lines.push(format!(
                "event\tsddata\t{}\t{}",
                bits(&[*offset as f64]),
                hex(bytes)
            )),
            // The event channel's and audio recording's (C ABI 22).
            Event::EventStreamResult {
                enabled,
                complete,
                message,
            } => lines.push(format!(
                "event\teventstream\t{}\t{}",
                bits(&[u8::from(*complete) as f64, u8::from(*enabled) as f64]),
                message
            )),
            Event::EventRecord(r) => lines.push(format!(
                "event\teventrecord\t{}\t{}",
                bits(&r.values()),
                r.describe()
            )),
            Event::EventChannelStatus(st) => lines.push(format!(
                "event\teventstatus\t{}\t{}",
                bits(&st.values()),
                st.summary()
            )),
            Event::AudioSupport { supported, message } => lines.push(format!(
                "event\taudiosupport\t{}\t{}",
                bits(&[supported.map_or(-1.0, |s| u8::from(s) as f64)]),
                message
            )),
            Event::AudioStatus(st) => lines.push(format!(
                "event\taudiostatus\t{}\t{}",
                bits(&st.values()),
                st.summary()
            )),
        }
    }
}

/// The folders of `conformance/traces`, one for each product family, and one for what more than
/// one family uses.
pub const FAMILIES: [&str; 6] = [
    "common",
    "if820",
    "logandstream",
    "neurolynq",
    "smartdock",
    "verisense",
];

/// The family a trace belongs to, the folder of `conformance/traces` it is in: from its kind (its
/// header's first field), and for a factory test report, from its name too.
pub fn family_of(header: &str, name: &str) -> &'static str {
    match header.split('\t').next().unwrap_or_default() {
        "shimmer-host-core-trace"
        | "shimmer-host-core-dock-trace"
        | "shimmer-host-core-sd-trace"
        | "shimmer-host-core-sd-session-trace"
        | "shimmer-host-core-file-records-trace"
        | "shimmer-host-core-button-mode-trace" => "logandstream",
        "shimmer-host-core-factory-report-trace"
            if name.starts_with("factory_report_verisense") =>
        {
            "verisense"
        }
        "shimmer-host-core-factory-report-trace" => "logandstream",
        "shimmer-host-core-smart-dock-trace" => "smartdock",
        "shimmer-host-core-verisense-session-trace" | "shimmer-host-core-verisense-dfu-trace" => {
            "verisense"
        }
        "shimmer-host-core-if820-trace" => "if820",
        "shimmer-host-core-span-trace" => "neurolynq",
        "shimmer-host-core-reconnect-trace" => "common",
        kind => panic!("{name}: no family for the trace kind {kind:?}"),
    }
}

/// A trace's file in `conformance/traces/<family>/`, which every binding replays.
pub fn trace_path(header: &str, name: &str) -> PathBuf {
    trace_path_in(&format!("traces/{}", family_of(header, name)), name)
}

/// The trace of this name in whichever family's folder holds it.
pub fn find_trace(name: &str) -> PathBuf {
    FAMILIES
        .iter()
        .map(|f| trace_path_in(&format!("traces/{f}"), name))
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("no trace {name} in any family's folder of conformance/traces"))
}

/// Every trace in `conformance/traces`, through the family folders, in the order of their names.
pub fn all_traces() -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let mut traces: Vec<PathBuf> = FAMILIES
        .iter()
        .flat_map(|f| fs::read_dir(root.join(f)).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "trace"))
        .collect();
    traces.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    traces
}

/// A trace's file in `conformance/<dir>`: `traces/<family>`, which every binding replays,
/// `library-traces` for the library's calls the C ABI does not carry yet, or `staged-traces/node`.
pub fn trace_path_in(dir: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("conformance")
        .join(dir)
        .join(format!("{}.trace", name))
}

/// Compares a recorded trace with its file, or with SHIMMER_UPDATE_TRACES set, rewrites the file.
pub fn check_trace(name: &str, lines: &[String]) {
    check_trace_with_header(TRACE_HEADER, name, lines)
}

fn check_trace_with_header(header: &str, name: &str, lines: &[String]) {
    check_file(&trace_path(header, name), header, lines)
}

/// Compares a file of conformance lines (its header, then the lines) with the one committed, or
/// with SHIMMER_UPDATE_TRACES set, rewrites it.
pub fn check_file(path: &Path, header: &str, lines: &[String]) {
    let text = format!("{}\n{}\n", header, lines.join("\n"));
    if std::env::var_os("SHIMMER_UPDATE_TRACES").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        return;
    }
    let committed = fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if committed != text {
        let first = committed
            .lines()
            .zip(text.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(committed.lines().count().min(text.lines().count()));
        panic!(
            "{} is out of date (first difference at line {}); rerun with SHIMMER_UPDATE_TRACES=1 \
             if the change is intended",
            path.display(),
            first + 1
        );
    }
}

/// The protocol, recording every call and its output; checks the trace when dropped (unless the
/// test already failed). Times are wall-clock milliseconds, as in the tests; see `time`.
pub struct Traced {
    p: LogAndStreamProtocol,
    name: String,
    lines: Vec<String>,
}

impl Traced {
    pub fn new(name: &str) -> Self {
        Traced {
            p: LogAndStreamProtocol::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// Not kept as a trace: for runs too big to be worth a file.
    pub fn untraced() -> Self {
        Traced::new("")
    }

    /// Every write so far.
    pub fn writes(&self) -> Vec<Vec<u8>> {
        self.lines
            .iter()
            .filter_map(|l| l.strip_prefix("write	"))
            .map(|h| {
                (0..h.len() / 2)
                    .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
                    .collect()
            })
            .collect()
    }

    fn record(&mut self, call: String, out: Output) -> Output {
        self.lines.push(call);
        let lines = output_lines(&out, &self.p);
        self.lines.extend(lines);
        out
    }

    fn call_line(op: &str, now: Time) -> String {
        format!("call\t{}\t{}\t{}", op, now.monotonic_ms, now.wall_ms)
    }

    pub fn connect(&mut self, t: u64) -> Output {
        let out = self.p.connect(time(t));
        self.record(Self::call_line("connect", time(t)), out)
    }

    pub fn receive(&mut self, data: &[u8], t: u64) -> Output {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", time(t)), hex(data));
        self.record(call, out)
    }

    pub fn tick(&mut self, t: u64) -> Output {
        let out = self.p.tick(time(t));
        self.record(Self::call_line("tick", time(t)), out)
    }

    pub fn start_streaming(&mut self, t: u64) -> Output {
        let out = self.p.start_streaming(time(t));
        self.record(Self::call_line("start", time(t)), out)
    }

    pub fn stop_streaming(&mut self, t: u64) -> Output {
        let out = self.p.stop_streaming(time(t));
        self.record(Self::call_line("stop", time(t)), out)
    }

    pub fn start_data_rate_test(&mut self, duration_ms: u64, t: u64) -> Output {
        let out = self.p.start_data_rate_test(duration_ms, time(t));
        let call = format!("{}\t{}", Self::call_line("ratetest", time(t)), duration_ms);
        self.record(call, out)
    }

    /// The rate travels as its IEEE bits, so that every binding passes the same double.
    pub fn set_sampling_rate(&mut self, rate_hz: f64, t: u64) -> Output {
        let out = self.p.set_sampling_rate(rate_hz, time(t));
        let call = format!(
            "{}\t{:016x}",
            Self::call_line("samplingrate", time(t)),
            rate_hz.to_bits()
        );
        self.record(call, out)
    }

    /// Every line recorded so far.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn configure(&mut self, bytes: &[u8], t: u64) -> Output {
        let out = self.p.configure(bytes, time(t));
        let call = format!("{}\t{}", Self::call_line("configure", time(t)), hex(bytes));
        self.record(call, out)
    }

    /// The settings of a release without configuration memory, as the C ABI's
    /// config_new_from_older_device gives them to edit (C ABI 21), asked as a host asks them: a
    /// query, whose answer the trace keeps before the deadline: `olderconfig  <bytes, or none>`.
    pub fn older_configuration(&mut self, t: u64) -> Option<Vec<u8>> {
        let bytes =
            shimmer_host_core::logandstream::configure::Configuration::of_older(self.p.model())
                .map(|c| c.bytes().to_vec());
        self.lines.push(Self::call_line("olderconfig", time(t)));
        self.lines.push(format!(
            "olderconfig\t{}",
            bytes.as_deref().map_or("none".to_string(), hex)
        ));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        bytes
    }

    /// The link's checksum mode and the frames that failed it (C ABI 21), asked as a host asks
    /// them: `crc  <mode>  <failures>`, a query.
    pub fn crc(&mut self, t: u64) -> (u8, u64) {
        let answer = (self.p.crc_mode(), self.p.crc_failures());
        self.lines.push(Self::call_line("crc", time(t)));
        self.lines.push(format!("crc\t{}\t{}", answer.0, answer.1));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    /// The memory the last read by address read (C ABI 21), asked as a host asks it: `memoryread
    /// <command>  <offset>  <bytes>`, or `memoryread  none`, a query.
    pub fn memory_read_query(&mut self, t: u64) -> Option<(u8, usize, Vec<u8>)> {
        let read = self
            .p
            .memory_read()
            .map(|r| (r.command, r.offset, r.bytes.clone()));
        self.lines.push(Self::call_line("memoryread", time(t)));
        self.lines.push(match &read {
            Some((command, offset, bytes)) => {
                format!("memoryread\t{}\t{}\t{}", command, offset, hex(bytes))
            }
            None => "memoryread\tnone".to_string(),
        });
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        read
    }

    /// The calibration dump as the protocol last read it (C ABI 26), asked as a host asks it:
    /// `calibdump  <bytes>`, or `calibdump  none`, a query.
    pub fn calibration_dump_query(&mut self, t: u64) -> Option<Vec<u8>> {
        let dump = self.p.calibration_dump().map(<[u8]>::to_vec);
        self.lines.push(Self::call_line("calibdump", time(t)));
        self.lines.push(format!(
            "calibdump\t{}",
            dump.as_deref().map_or("none".to_string(), hex)
        ));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        dump
    }

    /// The last inquiry reply and its channel IDs (C ABI 26), asked as a host asks them:
    /// `inquiry  <payload>  <channel IDs>` (the IDs possibly empty), or `inquiry  none`, a query.
    pub fn inquiry_query(&mut self, t: u64) -> Option<(Vec<u8>, Vec<u8>)> {
        let answer = self.p.inquiry_response().map(|bytes| {
            let ids = self.p.inquiry_channel_ids().expect("with the reply");
            (bytes.to_vec(), ids.to_vec())
        });
        self.lines.push(Self::call_line("inquiry", time(t)));
        self.lines.push(match &answer {
            Some((bytes, ids)) => format!("inquiry\t{}\t{}", hex(bytes), hex(ids)),
            None => "inquiry\tnone".to_string(),
        });
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    /// The last status's bytes and whether it was pushed (C ABI 26), asked as a host asks them:
    /// `statusbytes  <bytes>  <1 pushed, 0 a reply>`, or `statusbytes  none`, a query.
    pub fn status_bytes_query(&mut self, t: u64) -> Option<(Vec<u8>, bool)> {
        let answer = self.p.status_bytes().map(|bytes| {
            (
                bytes.to_vec(),
                self.p.status_pushed().expect("with the bytes"),
            )
        });
        self.lines.push(Self::call_line("statusbytes", time(t)));
        self.lines.push(match &answer {
            Some((bytes, pushed)) => format!("statusbytes\t{}\t{}", hex(bytes), u8::from(*pushed)),
            None => "statusbytes\tnone".to_string(),
        });
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    pub fn write_configuration(&mut self, bytes: &[u8], t: u64) -> Output {
        let out = self.p.write_configuration(bytes, time(t));
        let call = format!(
            "{}\t{}",
            Self::call_line("writeconfig", time(t)),
            hex(bytes)
        );
        self.record(call, out)
    }

    pub fn write_calibration_dump(&mut self, bytes: &[u8], t: u64) -> Output {
        let out = self.p.write_calibration_dump(bytes, time(t));
        let call = format!(
            "{}	{}",
            Self::call_line("writecalibdump", time(t)),
            hex(bytes)
        );
        self.record(call, out)
    }

    pub fn write_exg_registers(&mut self, registers: &[u8], t: u64) -> Output {
        let out = self.p.write_exg_registers(registers, time(t));
        let call = format!(
            "{}	{}",
            Self::call_line("writeexg", time(t)),
            hex(registers)
        );
        self.record(call, out)
    }

    pub fn write_calibration(
        &mut self,
        sensor_id: u16,
        range: u8,
        offset: [f64; 3],
        sensitivity: [f64; 3],
        alignment: Matrix,
        t: u64,
    ) -> Output {
        let out =
            self.p
                .write_calibration(sensor_id, range, offset, sensitivity, alignment, time(t));
        let values: Vec<f64> = offset
            .iter()
            .chain(&sensitivity)
            .chain(alignment.iter().flatten())
            .copied()
            .collect();
        let call = format!(
            "{}\t{}\t{}\t{}",
            Self::call_line("writecalibration", time(t)),
            sensor_id,
            range,
            bits(&values)
        );
        self.record(call, out)
    }

    /// The configuration bytes the firmware rewrites on a write (C ABI 34): `start+length/mask`
    /// for each, the mask in hex, or `none`.
    pub fn config_rewritten_bytes(&mut self, t: u64) -> Vec<RewrittenBytes> {
        let ranges = self.p.model().config_rewritten_bytes().to_vec();
        self.lines.push(Self::call_line("rewrittenbytes", time(t)));
        self.lines.push(rewritten_bytes_line(&ranges));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        ranges
    }

    /// What a host shows beside the connected device's configuration (C ABI 34), asked as a host
    /// asks it: a configuration made of the device's (`config_new_from_device`), then `edits`
    /// applied in order, then the query `op` with `key` where it takes one. `edits` is `-` or
    /// comma-separated `name=value`: `sensor:<key>=0|1`, `exgmode=<index, -1 for off>`,
    /// `eventchannel=0|1`, `audio=0|1`, `sampling=<hertz>`, or a setting's key and number. A
    /// query: the call line holds `edits` and `key` (none for the queries that take no key), the
    /// answer line is `<op>` and the fields below, `none` for no text.
    ///
    /// - `sensorunavailable`: the key, the reason.
    /// - `exgmodes`: the mode the chips are in (-1 none), the labels joined by `|` and the
    ///   configuration's bytes after the edits.
    /// - `raterows`: each row as `sensor:hz bits:covers`, space-separated, then the problems
    ///   joined by `|`.
    /// - `settinggate`: the key, the reason.
    pub fn config_view(&mut self, op: &str, edits: &str, key: &str, t: u64) -> String {
        let mut c = shimmer_host_core::logandstream::configure::Configuration::of(self.p.model())
            .expect("a configuration after the handshake");
        if edits != "-" {
            for edit in edits.split(',') {
                let (name, value) = edit.split_once('=').expect("name=value");
                let number = || value.parse::<i64>().expect("a number");
                if let Some(sensor) = name.strip_prefix("sensor:") {
                    c.set_sensor_enabled(sensor, number() != 0).unwrap();
                } else {
                    match name {
                        "exgmode" => {
                            c.set_exg_mode(usize::try_from(number()).ok()).unwrap();
                        }
                        "eventchannel" => c.set_event_channel(number() != 0),
                        "audio" => c.set_audio(number() != 0),
                        "sampling" => c.set_sampling_rate(value.parse().expect("hertz")),
                        _ => c.set(name, number()).unwrap(),
                    }
                }
            }
        }
        let text = |why: Option<String>| why.unwrap_or_else(|| "none".to_string());
        let answer = match op {
            "sensorunavailable" => format!("{}	{}", key, text(c.sensor_unavailable(key))),
            "exgmodes" => {
                let labels: Vec<&str> = c.exg_modes().iter().map(|m| m.1).collect();
                format!(
                    "{}	{}	{}",
                    c.exg_mode().map_or(-1, |i| i as i32),
                    if labels.is_empty() { "none".to_string() } else { labels.join("|") },
                    hex(c.bytes())
                )
            }
            "raterows" => {
                let rows: Vec<String> = c
                    .rate_rows()
                    .iter()
                    .map(|r| format!("{}:{:016x}:{}", r.sensor, r.hz.to_bits(), u8::from(r.covers)))
                    .collect();
                let problems = c.problems();
                format!(
                    "{}	{}",
                    if rows.is_empty() { "none".to_string() } else { rows.join(" ") },
                    if problems.is_empty() { "none".to_string() } else { problems.join("|") }
                )
            }
            "settinggate" => format!("{}	{}", key, text(c.setting_gate(key).map(str::to_string))),
            _ => panic!("no such view: {}", op),
        };
        let mut call = format!("{}	{}", Self::call_line(op, time(t)), edits);
        if matches!(op, "sensorunavailable" | "settinggate") {
            call.push_str(&format!("	{}", key));
        }
        self.lines.push(call);
        self.lines.push(format!("{}	{}", op, answer));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    pub fn read_real_time_clock(&mut self, t: u64) -> Output {
        let out = self.p.read_real_time_clock(time(t));
        self.record(Self::call_line("readclock", time(t)), out)
    }

    pub fn set_real_time_clock_at(&mut self, at_ms: u64, t: u64) -> Output {
        let out = self.p.set_real_time_clock_at(at_ms, time(t));
        let call = format!("{}\t{}", Self::call_line("setclockat", time(t)), at_ms);
        self.record(call, out)
    }

    /// `set_sensor_clock_time`, a call that sends nothing: `sensorclocktime  <1 or 0>` (C ABI 32).
    pub fn set_sensor_clock_time(&mut self, on: bool, t: u64) -> Output {
        self.p.set_sensor_clock_time(on);
        let call = format!(
            "{}\t{}",
            Self::call_line("sensorclocktime", time(t)),
            u8::from(on)
        );
        self.record(call, Output::default())
    }

    /// How the stream's `RealTime` values were placed (C ABI 32), asked as a host asks it: a query
    /// whose answer is `timeline  <values>`, the six values of `timeline_values`.
    pub fn timeline(
        &mut self,
        t: u64,
    ) -> Option<shimmer_host_core::logandstream::model::TimelineState> {
        let state = self.p.model().timeline_state();
        self.lines.push(Self::call_line("timeline", time(t)));
        self.lines
            .push(format!("timeline\t{}", bits(&timeline_values(state))));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        state
    }

    /// `set_auto_clock`, a call that sends nothing: `autoclock  <1 or 0>`.
    pub fn set_auto_clock(&mut self, on: bool, t: u64) -> Output {
        self.p.set_auto_clock(on);
        let call = format!(
            "{}\t{}",
            Self::call_line("autoclock", time(t)),
            u8::from(on)
        );
        self.record(call, Output::default())
    }

    /// `set_log_start_nack`, which sends nothing. It has no C ABI call, so no trace line: only for
    /// a run that keeps no trace.
    pub fn set_log_start_nack(&mut self, on: bool) {
        assert!(self.name.is_empty(), "set_log_start_nack has no trace op: use Traced::untraced");
        self.p.set_log_start_nack(on);
    }

    /// `set_keep_alive`, a call that sends nothing: `keepalive  <1 or 0>`.
    pub fn set_keep_alive(&mut self, on: bool, t: u64) -> Output {
        self.p.set_keep_alive(on);
        let call = format!(
            "{}\t{}",
            Self::call_line("keepalive", time(t)),
            u8::from(on)
        );
        self.record(call, Output::default())
    }

    /// `set_stream_keep_alive`, a call that sends nothing: `streamkeepalive  <1 or 0>`.
    pub fn set_stream_keep_alive(&mut self, on: bool, t: u64) -> Output {
        self.p.set_stream_keep_alive(on);
        let call = format!(
            "{}\t{}",
            Self::call_line("streamkeepalive", time(t)),
            u8::from(on)
        );
        self.record(call, Output::default())
    }

    /// `set_first_stream_quiet`, a call that sends nothing: `firststreamquiet  <1 or 0>`.
    pub fn set_first_stream_quiet(&mut self, on: bool, t: u64) -> Output {
        self.p.set_first_stream_quiet(on);
        let call = format!(
            "{}\t{}",
            Self::call_line("firststreamquiet", time(t)),
            u8::from(on)
        );
        self.record(call, Output::default())
    }

    /// `set_handshake_crc_mode`, a call that sends nothing: `handshakecrc  <0, 1 or 2>`.
    pub fn set_handshake_crc_mode(&mut self, mode: u8, t: u64) -> Output {
        self.p
            .set_handshake_crc_mode(mode)
            .expect("a checksum mode");
        let call = format!("{}	{}", Self::call_line("handshakecrc", time(t)), mode);
        self.record(call, Output::default())
    }

    pub fn inquire(&mut self, t: u64) -> Output {
        let out = self.p.inquire(time(t));
        self.record(Self::call_line("inquire", time(t)), out)
    }

    pub fn read_calibration_dump(&mut self, t: u64) -> Output {
        let out = self.p.read_calibration_dump(time(t));
        self.record(Self::call_line("readcalibdump", time(t)), out)
    }

    pub fn set_real_time_clock(&mut self, t: u64) -> Output {
        let out = self.p.set_real_time_clock(time(t));
        self.record(Self::call_line("setclock", time(t)), out)
    }

    pub fn start_logging(&mut self, t: u64) -> Output {
        let out = self.p.start_logging(time(t));
        self.record(Self::call_line("startlogging", time(t)), out)
    }

    pub fn stop_logging(&mut self, t: u64) -> Output {
        let out = self.p.stop_logging(time(t));
        self.record(Self::call_line("stoplogging", time(t)), out)
    }

    pub fn start_factory_test(&mut self, suite: u8, t: u64) -> Output {
        let out = self.p.start_factory_test(suite, time(t));
        let call = format!("{}\t{}", Self::call_line("factorytest", time(t)), suite);
        self.record(call, out)
    }

    pub fn start_streaming_and_logging(&mut self, t: u64) -> Output {
        let out = self.p.start_streaming_and_logging(time(t));
        self.record(Self::call_line("startstreamingandlogging", time(t)), out)
    }

    pub fn stop_streaming_and_logging(&mut self, t: u64) -> Output {
        let out = self.p.stop_streaming_and_logging(time(t));
        self.record(Self::call_line("stopstreamingandlogging", time(t)), out)
    }

    pub fn sd_free_space(&mut self, t: u64) -> Output {
        let out = self.p.sd_free_space(time(t));
        self.record(Self::call_line("sdfreespace", time(t)), out)
    }

    pub fn sd_list_directory(&mut self, path: &str, start: u16, t: u64) -> Output {
        let out = self.p.sd_list_directory(path, start, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("sdlist", time(t)), start, path);
        self.record(call, out)
    }

    pub fn sd_file_info(&mut self, path: &str, t: u64) -> Output {
        let out = self.p.sd_file_info(path, time(t));
        let call = format!("{}\t{}", Self::call_line("sdinfo", time(t)), path);
        self.record(call, out)
    }

    pub fn sd_delete(&mut self, path: &str, t: u64) -> Output {
        let out = self.p.sd_delete(path, time(t));
        let call = format!("{}\t{}", Self::call_line("sddelete", time(t)), path);
        self.record(call, out)
    }

    pub fn sd_download(&mut self, path: &str, offset: u64, t: u64) -> Output {
        let out = self.p.sd_download(path, offset, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("sddownload", time(t)), offset, path);
        self.record(call, out)
    }

    pub fn sd_abort(&mut self, t: u64) -> Output {
        let out = self.p.sd_abort(time(t));
        self.record(Self::call_line("sdabort", time(t)), out)
    }

    /// Where a downloaded file goes for Consensys, asked as a host asks it: a query, whose answer
    /// the trace keeps before the deadline.
    pub fn sd_backup_path(&mut self, card_path: &str, stamp: &str, t: u64) -> String {
        let mac = self.p.model().mac_address();
        // None (a path that would leave the host's folder) is an empty line, as every binding
        // gives it.
        let path = shimmer_host_core::logandstream::sd_transfer::backup_path(
            card_path,
            mac.as_deref(),
            stamp,
        )
        .unwrap_or_default();
        self.lines.push(format!(
            "{}\t{}\t{}",
            Self::call_line("sdbackuppath", time(t)),
            stamp,
            card_path
        ));
        self.lines.push(format!("sdbackuppath\t{}", path));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        path
    }

    pub fn read_names(&mut self, t: u64) -> Output {
        let out = self.p.read_names(time(t));
        self.record(Self::call_line("readnames", time(t)), out)
    }

    pub fn write_names(&mut self, names: &Names, t: u64) -> Output {
        let out = self.p.write_names(names, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}\t{}",
            Self::call_line("writenames", time(t)),
            names.bt_classic,
            names.ble,
            names.usb_product,
            names.usb_manufacturer
        );
        self.record(call, out)
    }

    pub fn restore_stock_names(&mut self, t: u64) -> Output {
        let out = self.p.restore_stock_names(time(t));
        self.record(Self::call_line("restorestocknames", time(t)), out)
    }

    pub fn set_reboot_on_disconnect(&mut self, arm: bool, t: u64) -> Output {
        let out = self.p.set_reboot_on_disconnect(arm, time(t));
        let call = format!("{}\t{}", Self::call_line("rebootondisconnect", time(t)), u8::from(arm));
        self.record(call, out)
    }

    /// The name record last read, asked as a host asks it: a query, whose answer the trace keeps
    /// before the deadline.
    pub fn names(&mut self, t: u64) -> Option<NameRecord> {
        let record = self.p.names().cloned();
        self.lines.push(Self::call_line("names", time(t)));
        self.lines.push(match &record {
            None => "names\tnone".to_string(),
            Some(r) => format!(
                "names\t{}\t{}\t{}\t{}\t{}",
                u8::from(r.valid),
                r.names.bt_classic,
                r.names.ble,
                r.names.usb_product,
                r.names.usb_manufacturer
            ),
        });
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        record
    }

    /// What the library says of `text` as the name `field` on this device: its limit, why not (or
    /// none), the name it makes, and the stock name; a query.
    pub fn name_check(&mut self, field: NameField, text: &str, t: u64) -> (usize, Option<String>, String, String) {
        let hw = self.p.model().hardware_version;
        let hardware = (hw == SHIMMER_3 || hw == SHIMMER_3R).then_some(hw);
        let mac = self.p.model().mac_address();
        let answer = (
            names::name_limit(field, hardware),
            names::name_problem(field, text, hardware),
            names::advertised_name(field, text, mac.as_deref(), hardware),
            names::stock_names(hw).get(field).to_string(),
        );
        self.lines.push(format!(
            "{}\t{}\t{}",
            Self::call_line("namecheck", time(t)),
            field as u8,
            text
        ));
        self.lines.push(format!(
            "namecheck\t{}\t{}\t{}\t{}",
            answer.0,
            answer.1.as_deref().unwrap_or("none"),
            answer.2,
            answer.3
        ));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    pub fn probe_event_channel(&mut self, t: u64) -> Output {
        let out = self.p.probe_event_channel(time(t));
        self.record(Self::call_line("probeevents", time(t)), out)
    }

    pub fn set_event_stream(&mut self, enabled: bool, t: u64) -> Output {
        let out = self.p.set_event_stream(enabled, time(t));
        let call = format!(
            "{}\t{}",
            Self::call_line("eventstream", time(t)),
            u8::from(enabled)
        );
        self.record(call, out)
    }

    pub fn read_event_channel_status(&mut self, t: u64) -> Output {
        let out = self.p.read_event_channel_status(time(t));
        self.record(Self::call_line("readeventstatus", time(t)), out)
    }

    /// Whether the device has said its firmware has the event channel (C ABI 22), asked as a host
    /// asks it: `eventchannel  <1, 0, or -1 for not known yet>`, a query.
    pub fn event_channel_query(&mut self, t: u64) -> Option<bool> {
        let answer = self.p.event_channel();
        self.lines.push(Self::call_line("eventchannel", time(t)));
        self.lines
            .push(format!("eventchannel\t{}", answer.map_or(-1, i32::from)));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    /// Whether the device has said its firmware records audio (C ABI 22), asked as a host asks
    /// it: `audio  <1, 0, or -1 for not known yet>`, a query.
    pub fn audio_query(&mut self, t: u64) -> Option<bool> {
        let answer = self.p.audio();
        self.lines.push(Self::call_line("audio", time(t)));
        self.lines
            .push(format!("audio\t{}", answer.map_or(-1, i32::from)));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    /// The firmware's own checks made on configuration bytes for the connected device (C ABI 22),
    /// as a host makes them: a configuration of these bytes for the device's hardware, firmware
    /// and expansion board (`config_new` of what `device` gives), then
    /// `config_apply_firmware_rules`. A query: `firmwarerules  <bytes changed>  <the bytes
    /// after>`, or `firmwarerules  none` where the bytes make no configuration.
    pub fn firmware_rules(&mut self, bytes: &[u8], t: u64) -> Option<(usize, Vec<u8>)> {
        let m = self.p.model();
        let answer = shimmer_host_core::logandstream::configure::Configuration::for_device(
            m.hardware_version,
            m.firmware_version,
            m.expansion_board,
            bytes,
        )
        .map(|mut c| {
            let changed = c.apply_firmware_rules(self.p.model()).len();
            (changed, c.into_bytes())
        });
        self.lines.push(format!(
            "{}\t{}",
            Self::call_line("firmwarerules", time(t)),
            hex(bytes)
        ));
        self.lines.push(match &answer {
            Some((changed, after)) => format!("firmwarerules\t{}\t{}", changed, hex(after)),
            None => "firmwarerules\tnone".to_string(),
        });
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        answer
    }

    pub fn probe_audio(&mut self, t: u64) -> Output {
        let out = self.p.probe_audio(time(t));
        self.record(Self::call_line("probeaudio", time(t)), out)
    }

    pub fn read_audio_status(&mut self, t: u64) -> Output {
        let out = self.p.read_audio_status(time(t));
        self.record(Self::call_line("readaudiostatus", time(t)), out)
    }

    pub fn read_bluetooth_module_version(&mut self, t: u64) -> Output {
        let out = self.p.read_bluetooth_module_version(time(t));
        self.record(Self::call_line("readbtversion", time(t)), out)
    }

    pub fn toggle_led(&mut self, t: u64) -> Output {
        let out = self.p.toggle_led(time(t));
        self.record(Self::call_line("toggleled", time(t)), out)
    }

    pub fn update_sd_log_config(&mut self, t: u64) -> Output {
        let out = self.p.update_sd_log_config(time(t));
        self.record(Self::call_line("updatesdlogconfig", time(t)), out)
    }

    /// The MAC address, asked as a host asks it; the trace keeps the answer ("none" for none)
    /// before the deadline.
    /// Why this device's Bluetooth module may not be updated, as the C ABI's if820_unsupported says.
    pub fn if820_unsupported(&mut self, t: u64) -> Option<String> {
        let m = self.p.model();
        let known = m.hardware_version == SHIMMER_3 || m.hardware_version == SHIMMER_3R;
        let why = shimmer_host_core::if820::unsupported(
            known.then_some(m.hardware_version),
            known.then_some(m.firmware_identifier),
            known.then_some(m.firmware_version),
        );
        self.lines.push(Self::call_line("if820unsupported", time(t)));
        self.lines
            .push(format!("if820unsupported\t{}", why.as_deref().unwrap_or("none")));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        why
    }

    pub fn mac_address(&mut self, t: u64) -> Option<String> {
        let mac = self.p.model().mac_address();
        self.lines.push(Self::call_line("macaddress", time(t)));
        self.lines
            .push(format!("macaddress\t{}", mac.as_deref().unwrap_or("none")));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        mac
    }

    /// The calibrations (C ABI 13), asked as a host asks them; the trace keeps the answer, a line
    /// per calibration (none before the handshake), before the deadline.
    pub fn calibrations(&mut self, t: u64) -> Vec<CalibrationView> {
        let views = if self.p.model().channels().is_empty() {
            Vec::new()
        } else {
            self.p.model().calibration_views()
        };
        self.lines.push(Self::call_line("calibrations", time(t)));
        self.lines.extend(views.iter().map(calibration_line));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        views
    }

    /// What to tell a person about the device's calibrations (C ABI 30), asked as a host asks it;
    /// the trace keeps the answer, a line per warning (none before the handshake), before the
    /// deadline.
    pub fn calibration_warnings(&mut self, t: u64) -> Vec<CalibrationWarning> {
        let warnings = self.p.model().calibration_warnings();
        self.lines.push(Self::call_line("calibrationwarnings", time(t)));
        self.lines.extend(warnings.iter().map(|w| calibration_warning_line(*w)));
        let lines = output_lines(&Output::default(), &self.p);
        self.lines.extend(lines);
        warnings
    }

    pub fn read_battery(&mut self, t: u64) -> Output {
        let out = self.p.read_battery(time(t));
        self.record(Self::call_line("readbattery", time(t)), out)
    }

    pub fn update_calibration_dump(&mut self, t: u64) -> Output {
        let out = self.p.update_calibration_dump(time(t));
        self.record(Self::call_line("updatecalibdump", time(t)), out)
    }

    pub fn read_configuration(&mut self, t: u64) -> Output {
        let out = self.p.read_configuration(time(t));
        self.record(Self::call_line("readconfig", time(t)), out)
    }

    /// `runsettings`: the rate as its bits, the sensors as hex (`-` for none), the GSR range and
    /// the internal expansion power as decimals (-1 for none).
    pub fn write_running_settings(
        &mut self,
        rate_hz: f64,
        sensors: Option<[u8; 3]>,
        gsr_range: Option<u8>,
        internal_exp_power: Option<bool>,
        t: u64,
    ) -> Output {
        let out = self
            .p
            .write_running_settings(rate_hz, sensors, gsr_range, internal_exp_power, time(t));
        let call = format!(
            "{}\t{:016x}\t{}\t{}\t{}",
            Self::call_line("runsettings", time(t)),
            rate_hz.to_bits(),
            sensors.map_or("-".to_string(), |s| hex(&s)),
            gsr_range.map_or(-1, i32::from),
            internal_exp_power.map_or(-1, i32::from),
        );
        self.record(call, out)
    }

    pub fn read_configuration_memory(&mut self, offset: usize, length: usize, t: u64) -> Output {
        let out = self.p.read_configuration_memory(offset, length, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("readinfomem", time(t)), offset, length);
        self.record(call, out)
    }

    pub fn write_configuration_memory(&mut self, offset: usize, bytes: &[u8], t: u64) -> Output {
        let out = self.p.write_configuration_memory(offset, bytes, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("writeinfomem", time(t)), offset, hex(bytes));
        self.record(call, out)
    }

    pub fn read_expansion_board_memory(&mut self, offset: usize, length: usize, t: u64) -> Output {
        let out = self.p.read_expansion_board_memory(offset, length, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("readcardmem", time(t)), offset, length);
        self.record(call, out)
    }

    pub fn write_expansion_board_memory(&mut self, offset: usize, bytes: &[u8], t: u64) -> Output {
        let out = self.p.write_expansion_board_memory(offset, bytes, time(t));
        let call = format!("{}\t{}\t{}", Self::call_line("writecardmem", time(t)), offset, hex(bytes));
        self.record(call, out)
    }

    pub fn write_expansion_board(&mut self, board: [u8; 3], t: u64) -> Output {
        let out = self.p.write_expansion_board(board, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}",
            Self::call_line("writeboard", time(t)),
            board[0],
            board[1],
            board[2]
        );
        self.record(call, out)
    }

    pub fn set_crc_mode(&mut self, mode: u8, t: u64) -> Output {
        let out = self.p.set_crc_mode(mode, time(t));
        let call = format!("{}\t{}", Self::call_line("crcmode", time(t)), mode);
        self.record(call, out)
    }

    pub fn read_status(&mut self, t: u64) -> Output {
        let out = self.p.read_status(time(t));
        self.record(Self::call_line("readstatus", time(t)), out)
    }

    pub fn link_lost(&mut self, reason: &str, t: u64) -> Output {
        let out = self.p.link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("linklost", time(t)), reason);
        self.record(call, out)
    }

    /// On the tests' clock (wall-clock milliseconds), for their assertions.
    pub fn next_deadline(&self) -> Option<u64> {
        self.p.next_deadline().map(|d| d + WALL_MINUS_MONOTONIC)
    }
}

impl Deref for Traced {
    type Target = LogAndStreamProtocol;
    fn deref(&self) -> &LogAndStreamProtocol {
        &self.p
    }
}

impl Drop for Traced {
    fn drop(&mut self) {
        if !std::thread::panicking() && !self.name.is_empty() {
            check_trace(&self.name, &self.lines);
        }
    }
}

/// An SD data file's reader, recording every call and what it produced; checks the trace when
/// dropped (unless the test already failed).
pub struct TracedSdDataFile {
    file: SdDataFile,
    name: String,
    lines: Vec<String>,
}

impl TracedSdDataFile {
    pub fn new(name: &str) -> Self {
        TracedSdDataFile {
            file: SdDataFile::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    pub fn receive(&mut self, data: &[u8]) -> Vec<Event> {
        let events = self.file.receive(data);
        self.lines.push(format!("call\treceive\t{}", hex(data)));
        self.lines.extend(sd_output_lines(&events, &self.file));
        events
    }

    pub fn finish(&mut self) -> Vec<Event> {
        let events = self.file.finish();
        self.lines.push("call\tfinish".to_string());
        self.lines.extend(sd_output_lines(&events, &self.file));
        events
    }

    /// What to tell a person about the file header's calibrations (C ABI 30): a line per warning,
    /// none before the header is read.
    pub fn calibration_warnings(&mut self) -> Vec<CalibrationWarning> {
        let warnings = self.file.model().calibration_warnings();
        self.lines.push("call\tcalibrationwarnings".to_string());
        self.lines.extend(warnings.iter().map(|w| calibration_warning_line(*w)));
        warnings
    }
}

/// A calibration warning as a trace writes it: `calibrationwarning  <key>  <message>`.
pub fn calibration_warning_line(w: CalibrationWarning) -> String {
    format!("calibrationwarning\t{}\t{}", w.key(), w.message())
}

/// The bytes the firmware rewrites as a trace writes them: `rewrittenbytes  <start+length/mask
/// ...>`, the mask in hex, or `none`.
pub fn rewritten_bytes_line(ranges: &[RewrittenBytes]) -> String {
    let text: Vec<String> = ranges
        .iter()
        .map(|r| format!("{}+{}/{:02x}", r.start, r.length, r.mask))
        .collect();
    format!(
        "rewrittenbytes\t{}",
        if text.is_empty() { "none".into() } else { text.join(" ") }
    )
}

impl Deref for TracedSdDataFile {
    type Target = SdDataFile;
    fn deref(&self) -> &SdDataFile {
        &self.file
    }
}

impl Drop for TracedSdDataFile {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_trace_with_header(SD_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// An SD session's reader, recording every call and what it produced; checks the trace when
/// dropped (unless the test already failed).
pub struct TracedSdSession {
    session: SdSession,
    name: String,
    lines: Vec<String>,
}

impl TracedSdSession {
    pub fn new(name: &str) -> Self {
        TracedSdSession {
            session: SdSession::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// `session_files` of these names, as `sd_session_choose_files` takes them: what it chose, or
    /// why not.
    pub fn choose_files(&mut self, names: &[&str]) -> Result<Vec<String>, String> {
        let chosen = sd_session::session_files(names)
            .map(|files| files.iter().map(|f| f.to_string()).collect::<Vec<_>>());
        let mut call = "call\tchoosefiles".to_string();
        for n in names {
            call.push('\t');
            call.push_str(n);
        }
        self.lines.push(call);
        self.lines.push(match &chosen {
            Ok(files) => ["files".to_string(), files.join("\t")].join("\t"),
            Err(why) => format!("refused\t{}", why),
        });
        chosen
    }

    fn record(&mut self, call: String, events: Vec<Event>) -> Vec<Event> {
        self.lines.push(call);
        let mut lines = Vec::new();
        event_lines(&events, self.session.channels(), &mut lines);
        lines.push(format!(
            "records\t{}\t{}",
            self.session.records(),
            self.session.dropped_records()
        ));
        self.lines.extend(lines);
        events
    }

    pub fn start_file(&mut self, name: &str) -> Vec<Event> {
        let events = self.session.start_file(name);
        self.record(format!("call\tstartfile\t{}", name), events)
    }

    pub fn receive(&mut self, data: &[u8]) -> Vec<Event> {
        let events = self.session.receive(data);
        self.record(format!("call\treceive\t{}", hex(data)), events)
    }

    pub fn finish_file(&mut self) -> Vec<Event> {
        let events = self.session.finish_file();
        self.record("call\tfinishfile".to_string(), events)
    }

    pub fn finish(&mut self) -> Vec<Event> {
        let events = self.session.finish();
        self.record("call\tfinish".to_string(), events)
    }
}

impl Deref for TracedSdSession {
    type Target = SdSession;
    fn deref(&self) -> &SdSession {
        &self.session
    }
}

impl Drop for TracedSdSession {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_trace_with_header(SD_SESSION_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// Factory test reports read, recording each text and what it read; checks the trace when dropped
/// (unless the test already failed).
pub struct TracedFactoryReports {
    name: String,
    lines: Vec<String>,
}

impl TracedFactoryReports {
    pub fn new(name: &str) -> Self {
        TracedFactoryReports {
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// `FactoryTestReport::parse`, recorded as `factory_test_report_parse` gives it: each record's
    /// fields, then each failed bit.
    pub fn parse(&mut self, text: &str) -> FactoryTestReport {
        let report = FactoryTestReport::parse(text);
        self.lines
            .push(format!("call\tparse\t{}", hex(text.as_bytes())));
        let records =
            std::iter::once(report.fields()).chain(report.tests.iter().map(|t| t.fields()));
        for (i, fields) in records.enumerate() {
            self.lines.push(format!("record\t{}", i));
            for (key, value) in fields {
                self.lines.push(match value {
                    Value::Number(n) => format!("number\t{}\t{}", key, bits(&[n])),
                    Value::Text(t) => format!("text\t{}\t{}", key, hex(t.as_bytes())),
                });
            }
        }
        for (number, test) in &report.failed {
            self.lines.push(format!(
                "failed\t{}\t{}",
                number,
                test.map_or("none", |t| t.name())
            ));
        }
        report
    }

    /// `verisense::factory_test_report::FactoryTestReport::parse`, recorded as
    /// `verisense_factory_test_report_parse` gives it: `call verisenseparse`, then as `parse`.
    pub fn parse_verisense(&mut self, text: &str) -> VerisenseFactoryTestReport {
        let report = VerisenseFactoryTestReport::parse(text);
        self.lines
            .push(format!("call\tverisenseparse\t{}", hex(text.as_bytes())));
        let records =
            std::iter::once(report.fields()).chain(report.tests.iter().map(|t| t.fields()));
        for (i, fields) in records.enumerate() {
            self.lines.push(format!("record\t{}", i));
            for (key, value) in fields {
                self.lines.push(match value {
                    Value::Number(n) => format!("number\t{}\t{}", key, bits(&[n])),
                    Value::Text(t) => format!("text\t{}\t{}", key, hex(t.as_bytes())),
                });
            }
        }
        for (number, test) in report.failed() {
            self.lines.push(format!(
                "failed\t{}\t{}",
                number,
                test.map_or("none", |t| t.name())
            ));
        }
        report
    }
}

impl Drop for TracedFactoryReports {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_trace_with_header(FACTORY_REPORT_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// The files written beside a data file read, recording each file's bytes and what it read;
/// checks the trace when dropped (unless the test already failed).
pub struct TracedFileRecords {
    name: String,
    lines: Vec<String>,
}

impl TracedFileRecords {
    pub fn new(name: &str) -> Self {
        TracedFileRecords {
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// What a parse gave, as `file_records_refusal` and the `file_records_field_` calls give it:
    /// why not, or each record's fields.
    fn record(&mut self, call: String, read: Result<Vec<Record>, String>) {
        self.lines.push(call);
        match read {
            Err(why) => self.lines.push(format!("refused\t{}", why)),
            Ok(records) => {
                for (i, fields) in records.iter().enumerate() {
                    self.lines.push(format!("record\t{}", i));
                    for (key, value) in fields {
                        self.lines.push(match value {
                            Value::Number(n) => format!("number\t{}\t{}", key, bits(&[*n])),
                            Value::Text(t) => format!("text\t{}\t{}", key, hex(t.as_bytes())),
                        });
                    }
                }
            }
        }
    }

    /// `EventFile::parse`, recorded as `event_file_parse` gives it.
    pub fn event_file(&mut self, bytes: &[u8]) -> Result<EventFile, String> {
        let file = EventFile::parse(bytes);
        let fields = file.as_ref().map(|f| f.fields()).map_err(String::clone);
        self.record(format!("call\teventfile\t{}", hex(bytes)), fields);
        file
    }

    /// An audio WAV's header, recorded as `audio_wav_header_parse` gives it: of these bytes and,
    /// where `file_length` is not 0, the whole file's length.
    pub fn audio_wav_header(
        &mut self,
        bytes: &[u8],
        file_length: u64,
    ) -> Result<AudioWavHeader, String> {
        let header = if file_length == 0 {
            AudioWavHeader::parse(bytes)
        } else {
            AudioWavHeader::parse_of_length(bytes, file_length)
        };
        let fields = header
            .as_ref()
            .map(|h| vec![h.fields()])
            .map_err(String::clone);
        self.record(
            format!("call\taudiowav\t{}\t{}", file_length, hex(bytes)),
            fields,
        );
        header
    }

    /// `AudioFingerprintFile::parse`, recorded as `audio_fingerprint_file_parse` gives it.
    pub fn audio_fingerprint_file(&mut self, bytes: &[u8]) -> Result<AudioFingerprintFile, String> {
        let file = AudioFingerprintFile::parse(bytes);
        let fields = file.as_ref().map(|f| f.fields()).map_err(String::clone);
        self.record(format!("call\taudiofingerprint\t{}", hex(bytes)), fields);
        file
    }
}

impl Drop for TracedFileRecords {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_trace_with_header(FILE_RECORDS_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// What a press does to logging, as a button mode trace gives it: its `SHIMMER_BUTTON_LOGGING_*`,
/// in the order `BUTTON_LOGGING_OPTIONS` offers them.
pub fn button_logging_code(logging: ButtonLogging) -> u8 {
    match logging {
        ButtonLogging::AsBefore => 0,
        ButtonLogging::None => 1,
        ButtonLogging::SinglePress => 2,
        ButtonLogging::DoublePress => 3,
    }
}

/// The button mode in two parts (`event_channel::split_button_mode` and its kin), recording each
/// call and what it gave; checks the trace when dropped (unless the test already failed).
pub struct TracedButtonMode {
    name: String,
    lines: Vec<String>,
}

impl TracedButtonMode {
    pub fn new(name: &str) -> Self {
        TracedButtonMode {
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// `split_button_mode`, as `button_mode_records_presses` and `button_mode_logging` give it.
    pub fn split(&mut self, raw: u8) -> ButtonModeParts {
        let parts = event_channel::split_button_mode(raw);
        self.lines.push(format!("call\tsplit\t{}", raw));
        self.lines.push(format!(
            "split\t{}\t{}",
            u8::from(parts.records_presses),
            button_logging_code(parts.logging)
        ));
        parts
    }

    /// `join_button_mode`: the mode, or `none` where the firmware has none for the two.
    pub fn join(&mut self, parts: ButtonModeParts) -> Option<u8> {
        let mode = event_channel::join_button_mode(parts);
        self.lines.push(format!(
            "call\tjoin\t{}\t{}",
            u8::from(parts.records_presses),
            button_logging_code(parts.logging)
        ));
        self.lines.push(match mode {
            Some(mode) => format!("join\t{}", mode),
            None => "join\tnone".to_string(),
        });
        mode
    }

    /// `can_record_presses_with`.
    pub fn can_record(&mut self, logging: ButtonLogging) -> bool {
        let can = event_channel::can_record_presses_with(logging);
        self.lines
            .push(format!("call\tcanrecord\t{}", button_logging_code(logging)));
        self.lines.push(format!("canrecord\t{}", u8::from(can)));
        can
    }

    /// `with_press_recording`, with byte 217 bit 5.
    pub fn with_recording(&mut self, raw: u8, user_button_enable: bool) -> u8 {
        let byte = event_channel::with_press_recording(raw, user_button_enable);
        self.lines.push(format!(
            "call\twithrecording\t{}\t{}",
            raw,
            u8::from(user_button_enable)
        ));
        self.lines.push(format!("withrecording\t{}", byte));
        byte
    }

    /// `BUTTON_LOGGING_OPTIONS`, each choice's code and label.
    pub fn options(&mut self) {
        self.lines.push("call\toptions".to_string());
        for (logging, label) in event_channel::BUTTON_LOGGING_OPTIONS {
            self.lines.push(format!(
                "option\t{}\t{}",
                button_logging_code(*logging),
                label
            ));
        }
    }
}

impl Drop for TracedButtonMode {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_trace_with_header(BUTTON_MODE_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// The Bluetooth module's update, recording every call and the steps it produced, then its
/// deadline; checks the trace when dropped (unless the test already failed). Untraced if `name` is
/// empty. Times are monotonic milliseconds.
pub struct TracedIf820Update {
    update: If820Update,
    name: String,
    lines: Vec<String>,
}

impl TracedIf820Update {
    pub fn new(name: &str, image: &[u8], first_chunk: Option<usize>) -> Self {
        TracedIf820Update {
            update: If820Update::new(image, first_chunk).unwrap(),
            name: name.to_string(),
            lines: vec![format!("new\t{}\t{}", hex(image), first_chunk.unwrap_or(0))],
        }
    }

    fn record(&mut self, call: String, steps: Vec<UpdateStep>) -> Vec<UpdateStep> {
        self.lines.push(call);
        for step in &steps {
            self.lines.push(if820_step_line(step));
        }
        let deadline = self.update.deadline().map_or("none".to_string(), |d| d.to_string());
        self.lines.push(format!("deadline\t{}", deadline));
        steps
    }

    pub fn start(&mut self, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.start(now);
        self.record(format!("call\tstart\t{}", now), steps)
    }

    pub fn opened(&mut self, attempt: u32, service: Service, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.opened(attempt, service, now);
        let secure = u8::from(service == Service::Secure);
        self.record(format!("call\topened\t{}\t{}\t{}", attempt, secure, now), steps)
    }

    pub fn open_failed(&mut self, attempt: u32, why: &str, transient: bool, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.open_failed(attempt, why, transient, now);
        let call = format!("call\topenfailed\t{}\t{}\t{}\t{}", attempt, u8::from(transient), now, why);
        self.record(call, steps)
    }

    pub fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.written(id, ok, now);
        self.record(format!("call\twritten\t{}\t{}\t{}", id, u8::from(ok), now), steps)
    }

    pub fn status(&mut self, status: u8, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.status(status, now);
        self.record(format!("call\tstatus\t{}\t{}", status, now), steps)
    }

    pub fn link_lost(&mut self, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.link_lost(now);
        self.record(format!("call\tlinklost\t{}", now), steps)
    }

    pub fn cancel(&mut self, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.cancel(now);
        self.record(format!("call\tcancel\t{}", now), steps)
    }

    pub fn due(&mut self, now: u64) -> Vec<UpdateStep> {
        let steps = self.update.due(now);
        self.record(format!("call\ttick\t{}", now), steps)
    }
}

impl Deref for TracedIf820Update {
    type Target = If820Update;
    fn deref(&self) -> &If820Update {
        &self.update
    }
}

impl Drop for TracedIf820Update {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            check_trace_with_header(IF820_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// A step, as a trace line.
pub fn if820_step_line(step: &UpdateStep) -> String {
    match step {
        UpdateStep::Open { attempt } => format!("step\topen\t{}", attempt),
        UpdateStep::Reconnect { attempt } => format!("step\treconnect\t{}", attempt),
        UpdateStep::Drop => "step\tdrop".to_string(),
        UpdateStep::Write { id, to, bytes } => {
            let data = u8::from(*to == Characteristic::Data);
            format!("step\twrite\t{}\t{}\t{}", id, data, hex(bytes))
        }
        UpdateStep::Progress { sent, total } => format!("step\tprogress\t{}\t{}", sent, total),
        UpdateStep::Status(text) => format!("step\tstatus\t{}", text),
        UpdateStep::Finished(r) => {
            let service = match r.service {
                None => -1,
                Some(Service::Plain) => 0,
                Some(Service::Secure) => 1,
            };
            format!(
                "step\tfinished\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                u8::from(r.complete),
                u8::from(r.cancelled),
                u8::from(r.transient),
                r.status.map_or(-1, i32::from),
                r.bytes,
                r.crc32,
                r.chunk,
                service,
                r.duration_ms,
                r.message
            )
        }
    }
}

/// The dock protocol, recording every call and its output; checks the trace when dropped (unless
/// the test already failed). Untraced if `name` is empty. Times are wall-clock milliseconds, as in
/// the tests; see `time`.
pub struct TracedDock {
    p: DockProtocol,
    name: String,
    lines: Vec<String>,
}

impl TracedDock {
    pub fn new(name: &str) -> Self {
        TracedDock {
            p: DockProtocol::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    fn record(&mut self, call: String, out: DockOutput) -> DockOutput {
        self.lines.push(call);
        let lines = dock_output_lines(&out, &self.p);
        self.lines.extend(lines);
        out
    }

    /// A query's answer, then the deadline, as a call with no output.
    fn answer(&mut self, call: String, answer: Vec<String>) {
        self.lines.push(call);
        self.lines.extend(answer);
        let lines = dock_output_lines(&DockOutput::default(), &self.p);
        self.lines.extend(lines);
    }

    fn call_line(op: &str, t: u64) -> String {
        let now = time(t);
        format!("call\t{}\t{}\t{}", op, now.monotonic_ms, now.wall_ms)
    }

    pub fn connect(&mut self, t: u64) -> DockOutput {
        let out = self.p.connect(time(t));
        self.record(Self::call_line("connect", t), out)
    }

    pub fn receive(&mut self, data: &[u8], t: u64) -> DockOutput {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", t), hex(data));
        self.record(call, out)
    }

    pub fn tick(&mut self, t: u64) -> DockOutput {
        let out = self.p.tick(time(t));
        self.record(Self::call_line("tick", t), out)
    }

    pub fn link_lost(&mut self, reason: &str, t: u64) -> DockOutput {
        let out = self.p.link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("linklost", t), reason);
        self.record(call, out)
    }

    pub fn read_battery(&mut self, t: u64) -> DockOutput {
        let out = self.p.read_battery(time(t));
        self.record(Self::call_line("readbattery", t), out)
    }

    pub fn read_real_time_clock(&mut self, t: u64) -> DockOutput {
        let out = self.p.read_real_time_clock(time(t));
        self.record(Self::call_line("readclock", t), out)
    }

    pub fn set_real_time_clock(&mut self, t: u64) -> DockOutput {
        let out = self.p.set_real_time_clock(time(t));
        self.record(Self::call_line("setclock", t), out)
    }

    pub fn read_configuration(&mut self, t: u64) -> DockOutput {
        let out = self.p.read_configuration(time(t));
        self.record(Self::call_line("readconfig", t), out)
    }

    /// Whether a configuration write sets the clock first (C ABI 31): it sends nothing, so only
    /// the deadline follows.
    pub fn set_clock_with_configuration(&mut self, on: bool, t: u64) {
        self.p.set_clock_with_configuration(on);
        let call = format!("{}\t{}", Self::call_line("clockwithconfig", t), u8::from(on));
        self.record(call, DockOutput::default());
    }

    pub fn write_configuration(&mut self, bytes: &[u8], t: u64) -> DockOutput {
        let out = self.p.write_configuration(bytes, time(t));
        let call = format!("{}\t{}", Self::call_line("writeconfig", t), hex(bytes));
        self.record(call, out)
    }

    pub fn read_expansion_board_memory(
        &mut self,
        offset: u16,
        length: usize,
        t: u64,
    ) -> DockOutput {
        let out = self.p.read_expansion_board_memory(offset, length, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("readmemory", t),
            offset,
            length
        );
        self.record(call, out)
    }

    pub fn write_expansion_board_memory(
        &mut self,
        offset: u16,
        bytes: &[u8],
        t: u64,
    ) -> DockOutput {
        let out = self.p.write_expansion_board_memory(offset, bytes, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("writememory", t),
            offset,
            hex(bytes)
        );
        self.record(call, out)
    }

    pub fn read_bluetooth_module_version(&mut self, t: u64) -> DockOutput {
        let out = self.p.read_bluetooth_module_version(time(t));
        self.record(Self::call_line("readbtversion", t), out)
    }

    pub fn start_factory_test(&mut self, suite: u8, t: u64) -> DockOutput {
        let out = self.p.start_factory_test(suite, time(t));
        let call = format!("{}\t{}", Self::call_line("factorytest", t), suite);
        self.record(call, out)
    }

    pub fn read_clock_set_time(&mut self, t: u64) -> DockOutput {
        let out = self.p.read_clock_set_time(time(t));
        self.record(Self::call_line("readclocksettime", t), out)
    }

    pub fn write_expansion_board_id(&mut self, offset: u8, bytes: &[u8], t: u64) -> DockOutput {
        let out = self.p.write_expansion_board_id(offset, bytes, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("writeboardid", t),
            offset,
            hex(bytes)
        );
        self.record(call, out)
    }

    pub fn write_expansion_board(&mut self, board: [u8; 3], t: u64) -> DockOutput {
        let out = self.p.write_expansion_board(board, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}",
            Self::call_line("writeboard", t),
            board[0],
            board[1],
            board[2]
        );
        self.record(call, out)
    }

    pub fn enter_bootloader(&mut self, seconds: u8, t: u64) -> DockOutput {
        let out = self.p.enter_bootloader(seconds, time(t));
        let call = format!("{}\t{}", Self::call_line("enterbootloader", t), seconds);
        self.record(call, out)
    }

    /// The time the device's clock was last set to, as dock_clock_set_time gives it (C ABI 21):
    /// `clocksettime  <its bits as a double, or none>`.
    pub fn clock_set_time(&mut self, t: u64) -> Option<i64> {
        let ms = self.p.clock_set_time();
        let answer = vec![format!(
            "clocksettime\t{}",
            ms.map_or("none".to_string(), |ms| bits(&[ms as f64]))
        )];
        self.answer(Self::call_line("clocksettime", t), answer);
        ms
    }

    /// What a host reads of the device once it is identified, as the C ABI's dock_mac_address,
    /// dock_device and dock_configuration give it: `identity  <MAC, or none>  <the eight
    /// SHIMMER_DEVICE_ items, or none>`, then `configuration  <bytes, or none>`.
    pub fn identity(&mut self, t: u64) {
        let m = self.p.model();
        let mac = self.p.mac_address().unwrap_or("none").to_string();
        let device = if m.config.is_empty() {
            "none".to_string()
        } else {
            let (major, minor, internal) = m.firmware_version;
            let [id, revision, special] = m.expansion_board;
            let items = [
                u16::from(m.hardware_version),
                m.firmware_identifier,
                major,
                u16::from(minor),
                u16::from(internal),
                u16::from(id),
                u16::from(revision),
                u16::from(special),
            ];
            let items: Vec<String> = items.iter().map(u16::to_string).collect();
            items.join("\t")
        };
        let config = if m.config.is_empty() {
            "none".to_string()
        } else {
            hex(&m.config)
        };
        let answer = vec![
            format!("identity\t{}\t{}", mac, device),
            format!("configuration\t{}", config),
        ];
        self.answer(Self::call_line("identity", t), answer);
    }

    /// The docked device's calibrations (C ABI 36), as dock_calibration_count and the rest give
    /// them: a `calibration` line each, as a protocol trace's, none before the configuration is
    /// read.
    pub fn calibrations(&mut self, t: u64) -> Vec<CalibrationView> {
        let views = if self.p.model().config.is_empty() {
            Vec::new()
        } else {
            self.p.model().calibration_views()
        };
        let answer = views.iter().map(calibration_line).collect();
        self.answer(Self::call_line("calibrations", t), answer);
        views
    }

    /// What to tell a person about them (C ABI 36): a `calibrationwarning` line each.
    pub fn calibration_warnings(&mut self, t: u64) -> Vec<CalibrationWarning> {
        let warnings = self.p.model().calibration_warnings();
        let answer = warnings.iter().map(|w| calibration_warning_line(*w)).collect();
        self.answer(Self::call_line("calibrationwarnings", t), answer);
        warnings
    }

    /// The configuration bytes the firmware rewrites (C ABI 36): `rewrittenbytes`, as a protocol
    /// trace's.
    pub fn config_rewritten_bytes(&mut self, t: u64) -> Vec<RewrittenBytes> {
        let ranges = self.p.model().config_rewritten_bytes().to_vec();
        let answer = vec![rewritten_bytes_line(&ranges)];
        self.answer(Self::call_line("rewrittenbytes", t), answer);
        ranges
    }

    /// The unit's calibrations given to its configuration by the host (C ABI 49), as a host gives
    /// them: a configuration made of the docked device's (`config_new_from_dock`), the card's
    /// calibration file given (`config_apply_calibration_dump`; `-` gives no bytes), then `edits`
    /// in order. `edits` is `-` or comma-separated: a setting's key and number (`config_set`), or
    /// `calibration:<sensor ID>:<range>:<time ms>=<15 values joined by ;>`, a calibration typed
    /// for a range (`config_set_calibration_for_range`: offset, sensitivity, alignment by rows).
    /// A query: the answer is `hostcalibrations  <records taken>  <bytes>  <dump, or none>`, the
    /// configuration's bytes after the edits and `config_calibration_dump`, hex.
    pub fn host_calibrations(&mut self, dump: &[u8], edits: &str, t: u64) -> (usize, Vec<u8>, Option<Vec<u8>>) {
        let mut c = shimmer_host_core::logandstream::configure::Configuration::of(self.p.model())
            .expect("a configuration once it is read");
        let taken = c.apply_calibration_dump(dump);
        if edits != "-" {
            for edit in edits.split(',') {
                let (name, value) = edit.split_once('=').expect("name=value");
                if let Some(at) = name.strip_prefix("calibration:") {
                    let f: Vec<&str> = at.split(':').collect();
                    let v: Vec<f64> = value.split(';').map(|v| v.parse().expect("a value")).collect();
                    assert_eq!((f.len(), v.len()), (3, 15), "{}", edit);
                    let alignment = [[v[6], v[7], v[8]], [v[9], v[10], v[11]], [v[12], v[13], v[14]]];
                    c.set_calibration_for_range(
                        f[0].parse().expect("a sensor ID"),
                        f[1].parse().expect("a range"),
                        [v[0], v[1], v[2]],
                        [v[3], v[4], v[5]],
                        alignment,
                        f[2].parse().expect("a time"),
                    )
                    .unwrap();
                } else {
                    c.set(name, value.parse().expect("a number")).unwrap();
                }
            }
        }
        let back = c.calibration_dump().map(|d| d.bytes());
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("hostcalibrations", t),
            if dump.is_empty() { "-".to_string() } else { hex(dump) },
            edits
        );
        let answer = vec![format!(
            "hostcalibrations\t{}\t{}\t{}",
            taken,
            hex(c.bytes()),
            back.as_deref().map_or_else(|| "none".to_string(), hex)
        )];
        self.answer(call, answer);
        (taken, c.bytes().to_vec(), back)
    }

    fn known_hardware(&self) -> Option<u8> {
        let hw = self.p.model().hardware_version;
        (hw == SHIMMER_3 || hw == SHIMMER_3R).then_some(hw)
    }

    /// Why this firmware has no name record, as dock_names_unsupported says:
    /// `namesunsupported  <why, or none>`.
    pub fn names_unsupported(&mut self, t: u64) -> Option<String> {
        let m = self.p.model();
        let why = self.known_hardware().and_then(|_| {
            names::unsupported(
                m.hardware_version,
                m.firmware_version,
                &m.firmware_version_text(),
            )
        });
        let answer = vec![format!(
            "namesunsupported\t{}",
            why.as_deref().unwrap_or("none")
        )];
        self.answer(Self::call_line("namesunsupported", t), answer);
        why
    }

    /// A record read as dock_read_names reads it: `names  <1 or 0>  <the four names>  <why it is
    /// not valid, or none>`.
    pub fn read_names(&mut self, record: &[u8], t: u64) -> NameRecord {
        let r = names::parse_record(record);
        let n = &r.names;
        let answer = vec![format!(
            "names\t{}\t{}\t{}\t{}\t{}\t{}",
            u8::from(r.valid),
            n.bt_classic,
            n.ble,
            n.usb_product,
            n.usb_manufacturer,
            r.problem.as_deref().unwrap_or("none")
        )];
        let call = format!("{}\t{}", Self::call_line("readnames", t), hex(record));
        self.answer(call, answer);
        r
    }

    /// The record dock_build_names builds of four names for this device: `record  <bytes, or
    /// none>`.
    pub fn build_names(&mut self, names: &Names, t: u64) -> Option<Vec<u8>> {
        let record = self.known_hardware().and_then(|hw| {
            let taken = NameField::ALL
                .iter()
                .all(|&f| names::name_problem(f, names.get(f), Some(hw)).is_none());
            names::build_record(names, names::platform_of(hw))
                .ok()
                .filter(|_| taken)
        });
        let answer = vec![format!(
            "record\t{}",
            record.as_deref().map_or("none".to_string(), hex)
        )];
        let call = format!(
            "{}\t{}\t{}\t{}\t{}",
            Self::call_line("buildnames", t),
            names.bt_classic,
            names.ble,
            names.usb_product,
            names.usb_manufacturer
        );
        self.answer(call, answer);
        record
    }

    /// One name's limit, problem, preview and stock name on the docked device, as the
    /// dock_name_ calls give them: `namecheck  <limit>  <problem, or none>  <preview>  <stock
    /// name>`.
    pub fn name_check(&mut self, field: NameField, text: &str, t: u64) {
        let hw = self.known_hardware();
        let limit = names::name_limit(field, hw);
        let problem = names::name_problem(field, text, hw);
        let preview = names::advertised_name(field, text, self.p.mac_address(), hw);
        let stock = names::stock_names(self.p.model().hardware_version);
        let answer = vec![format!(
            "namecheck\t{}\t{}\t{}\t{}",
            limit,
            problem.as_deref().unwrap_or("none"),
            preview,
            stock.get(field)
        )];
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("namecheck", t),
            field as u32,
            text
        );
        self.answer(call, answer);
    }
}

impl Deref for TracedDock {
    type Target = DockProtocol;
    fn deref(&self) -> &DockProtocol {
        &self.p
    }
}

impl Drop for TracedDock {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            check_trace_with_header(DOCK_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// The lines for one dock call's output: writes, then events, then the next deadline.
pub fn dock_output_lines(out: &DockOutput, p: &DockProtocol) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!("write\t{}", hex(w)));
    }
    for e in &out.events {
        lines.push(match e {
            DockEvent::StateChanged(s) => format!("event\tstate\t{}", state_name(*s)),
            DockEvent::Initialised(text) => format!("event\tinitialised\t{}", text),
            DockEvent::Error(text) => format!("event\terror\t{}", text),
            DockEvent::Discarded(text) => format!("event\tdiscarded\t{}", text),
            DockEvent::LinkLost(text) => format!("event\tlinklost\t{}", text),
            DockEvent::Battery(b) => {
                format!("event\tbattery\t{}\t{}", bits(&b.values()), b.summary())
            }
            DockEvent::RealTimeClock(ms) => format!("event\tclock\t{}", bits(&[*ms as f64])),
            DockEvent::ExpansionBoardMemory { offset, bytes } => format!(
                "event\tmemory\t{}\t{}",
                bits(&[f64::from(*offset)]),
                hex(bytes)
            ),
            DockEvent::RequestResult {
                request,
                outcome,
                text,
            } => format!(
                "event\tdockresult\t{}\t{}",
                bits(&[*request as i32 as f64, *outcome as i32 as f64]),
                text
            ),
            DockEvent::FactoryTestResult(r) => format!(
                "event\tfactorytest\t{}\t{}",
                bits(&r.values()),
                hex(r.text.as_bytes())
            ),
        });
    }
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

/// A multi-slot dock's command port, and the dock protocol on its Shimmer's UART, recording every
/// call into either and its output; checks the trace when dropped (unless the test already
/// failed). Untraced if `name` is empty. Times are wall-clock milliseconds, as in the tests; see
/// `time`. The `uart_` calls are the Shimmer's UART's: `uart_connect` hands it to a new dock
/// protocol, as a host does once a slot select has ended complete.
pub struct TracedSmartDock {
    p: SmartDockProtocol,
    uart: Option<DockProtocol>,
    name: String,
    lines: Vec<String>,
}

impl TracedSmartDock {
    pub fn new(name: &str) -> Self {
        TracedSmartDock {
            p: SmartDockProtocol::new(),
            uart: None,
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    fn record(&mut self, call: String, out: SmartDockOutput) -> SmartDockOutput {
        self.lines.push(call);
        let lines = smart_dock_output_lines(&out, &self.p);
        self.lines.extend(lines);
        out
    }

    fn record_uart(&mut self, call: String, out: DockOutput) -> DockOutput {
        self.lines.push(call);
        let uart = self.uart.as_ref().expect("the Shimmer's UART connected");
        let lines = dock_output_lines(&out, uart);
        self.lines.extend(lines);
        out
    }

    fn call_line(op: &str, t: u64) -> String {
        let now = time(t);
        format!("call\t{}\t{}\t{}", op, now.monotonic_ms, now.wall_ms)
    }

    pub fn connect(&mut self, t: u64) -> SmartDockOutput {
        let out = self.p.connect(time(t));
        self.record(Self::call_line("connect", t), out)
    }

    pub fn receive(&mut self, data: &[u8], t: u64) -> SmartDockOutput {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", t), hex(data));
        self.record(call, out)
    }

    pub fn tick(&mut self, t: u64) -> SmartDockOutput {
        let out = self.p.tick(time(t));
        self.record(Self::call_line("tick", t), out)
    }

    pub fn link_lost(&mut self, reason: &str, t: u64) -> SmartDockOutput {
        let out = self.p.link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("linklost", t), reason);
        self.record(call, out)
    }

    pub fn read_occupancy(&mut self, t: u64) -> SmartDockOutput {
        let out = self.p.read_occupancy(time(t));
        self.record(Self::call_line("readoccupancy", t), out)
    }

    pub fn read_active_slot(&mut self, t: u64) -> SmartDockOutput {
        let out = self.p.read_active_slot(time(t));
        self.record(Self::call_line("readactiveslot", t), out)
    }

    pub fn select_slot(&mut self, slot: u8, access: SlotAccess, t: u64) -> SmartDockOutput {
        let out = self.p.select_slot(slot, access, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("selectslot", t),
            slot,
            access as i32
        );
        self.record(call, out)
    }

    pub fn disconnect_all_slots(&mut self, t: u64) -> SmartDockOutput {
        let out = self.p.disconnect_all_slots(time(t));
        self.record(Self::call_line("disconnectall", t), out)
    }

    /// What a host reads of the base, as the C ABI's smartdock_base and smartdock_slot_count
    /// give it: `base  <the five SHIMMER_DEVICE_ items, or none>  <slot count>`.
    pub fn base(&mut self, t: u64) {
        let version = match self.p.version() {
            Some(v) => [
                v.hardware,
                v.firmware_identifier,
                v.major,
                v.minor,
                v.internal,
            ]
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join("\t"),
            None => "none".to_string(),
        };
        self.lines.push(Self::call_line("base", t));
        self.lines
            .push(format!("base\t{}\t{}", version, self.p.slot_count()));
        let lines = smart_dock_output_lines(&SmartDockOutput::default(), &self.p);
        self.lines.extend(lines);
    }

    /// The Shimmer's UART handed to a new dock protocol, and connected.
    pub fn uart_connect(&mut self, t: u64) -> DockOutput {
        let uart = self.uart.insert(DockProtocol::new());
        let out = uart.connect(time(t));
        self.record_uart(Self::call_line("uartconnect", t), out)
    }

    pub fn uart_receive(&mut self, data: &[u8], t: u64) -> DockOutput {
        let out = self.uart_mut().receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("uartreceive", t), hex(data));
        self.record_uart(call, out)
    }

    pub fn uart_tick(&mut self, t: u64) -> DockOutput {
        let out = self.uart_mut().tick(time(t));
        self.record_uart(Self::call_line("uarttick", t), out)
    }

    pub fn uart_link_lost(&mut self, reason: &str, t: u64) -> DockOutput {
        let out = self.uart_mut().link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("uartlinklost", t), reason);
        self.record_uart(call, out)
    }

    fn uart_mut(&mut self) -> &mut DockProtocol {
        self.uart.as_mut().expect("the Shimmer's UART connected")
    }

    /// The dock protocol on the Shimmer's UART, once `uart_connect` has made one.
    pub fn uart(&self) -> Option<&DockProtocol> {
        self.uart.as_ref()
    }
}

impl Deref for TracedSmartDock {
    type Target = SmartDockProtocol;
    fn deref(&self) -> &SmartDockProtocol {
        &self.p
    }
}

impl Drop for TracedSmartDock {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            check_trace_with_header(SMART_DOCK_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

/// The lines for one base call's output: writes, then events, then the next deadline.
pub fn smart_dock_output_lines(out: &SmartDockOutput, p: &SmartDockProtocol) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!("write\t{}", hex(w)));
    }
    for e in &out.events {
        lines.push(match e {
            SmartDockEvent::StateChanged(s) => format!("event\tstate\t{}", state_name(*s)),
            SmartDockEvent::Initialised(text) => format!("event\tinitialised\t{}", text),
            SmartDockEvent::Error(text) => format!("event\terror\t{}", text),
            SmartDockEvent::Discarded(text) => format!("event\tdiscarded\t{}", text),
            SmartDockEvent::LinkLost(text) => format!("event\tlinklost\t{}", text),
            SmartDockEvent::Occupancy(slots) => {
                let values: Vec<f64> = slots.iter().map(|&h| f64::from(u8::from(h))).collect();
                format!("event\toccupancy\t{}", bits(&values))
            }
            SmartDockEvent::ActiveSlot(active) => {
                let values = match active {
                    Some(a) => [f64::from(a.slot), f64::from(a.access as i32)],
                    None => [0.0, -1.0],
                };
                format!("event\tactiveslot\t{}", bits(&values))
            }
            SmartDockEvent::Restarted => "event\trestarted".to_string(),
            SmartDockEvent::RequestResult {
                request,
                outcome,
                text,
            } => format!(
                "event\tbaseresult\t{}\t{}",
                bits(&[*request as i32 as f64, *outcome as i32 as f64]),
                text
            ),
        });
    }
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

// --- Verisense (ABI 20) ------------------------------------------------------------------------------

/// A Verisense session's state, as a trace names it: the protocol's states' names.
pub fn verisense_state_name(state: VState) -> &'static str {
    match state {
        VState::Disconnected => "DISCONNECTED",
        VState::Bootstrapping => "CONNECTING",
        VState::Ready => "READY",
        VState::Streaming => "STREAMING",
        VState::Syncing => "TRANSFERRING",
        VState::Failed => "FAILED",
    }
}

/// A session's ERROR cause, as a trace names it.
pub fn verisense_cause_name(cause: Cause) -> &'static str {
    match cause {
        Cause::Timeout => "timeout",
        Cause::LinkLost => "linklost",
        Cause::UnexpectedReply => "unexpectedreply",
        Cause::Refused => "refused",
    }
}

/// A record of named fields, as the traces and the Verisense vectors write one: text as the C ABI
/// gives it, a NUL a space.
pub fn record_lines(record: &[(&'static str, Value)]) -> Vec<String> {
    record
        .iter()
        .map(|(key, value)| match value {
            Value::Number(n) => format!("number\t{}\t{}", key, bits(&[*n])),
            Value::Text(t) => format!("text\t{}\t{}", key, t.replace('\0', " ")),
        })
        .collect()
}

/// A Verisense session's output, as trace lines: each write (1 with response), each event, then the
/// deadline.
pub fn verisense_output_lines(out: &VOutput, s: &VerisenseSession) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!(
            "write\t{}\t{}",
            u8::from(w.with_response),
            hex(&w.bytes)
        ));
    }
    for e in &out.events {
        match e {
            VEvent::State(state) => {
                lines.push(format!("event\tstate\t{}", verisense_state_name(*state)))
            }
            VEvent::Ready {
                production,
                operational,
            } => {
                lines.push("event\tready".to_string());
                let record = production
                    .as_ref()
                    .map_or_else(Vec::new, fields::production);
                lines.push(format!("production\t{}", record.len()));
                lines.extend(record_lines(&record));
                lines.push(match operational {
                    Some(bytes) => format!("operational\t{}", hex(bytes)),
                    None => "operational\tnone".to_string(),
                });
            }
            VEvent::Result {
                request,
                complete,
                message,
            } => {
                let request = match request {
                    VRequest::StartStreaming => "start_streaming",
                    VRequest::StopStreaming => "stop_streaming",
                    VRequest::WriteOperationalConfig => "write_operational_config",
                };
                lines.push(format!(
                    "event\tresult\t{}\t{}\t{}",
                    request,
                    u8::from(*complete),
                    message
                ));
            }
            VEvent::StreamPayload(payload) => {
                lines.push(format!("event\tstream\t{}", hex(payload)))
            }
            VEvent::SyncPayload { index, payload } => {
                lines.push(format!("event\tsyncdata\t{}\t{}", index, hex(payload)))
            }
            VEvent::SyncResult {
                complete,
                payloads,
                message,
            } => lines.push(format!(
                "event\tsyncresult\t{}\t{}\t{}",
                u8::from(*complete),
                payloads,
                message
            )),
            VEvent::Discarded(what) => lines.push(format!("event\tdiscarded\t{}", what)),
            VEvent::Error { cause, message } => lines.push(format!(
                "event\terror\t{}\t{}",
                verisense_cause_name(*cause),
                message
            )),
        }
    }
    for e in &out.operations {
        match e {
            VOperationEvent::Calibration { bytes, blob } => {
                let blocks = blob
                    .as_ref()
                    .map_or("none".to_string(), |b| b.blocks.len().to_string());
                lines.push(format!("event\tcalibration\t{}\t{}", blocks, hex(bytes)));
            }
            VOperationEvent::PpgLedTestFailed {
                failure,
                hardware_ppg_support,
            } => {
                let support = match hardware_ppg_support {
                    Some(true) => "1",
                    Some(false) => "0",
                    None => "unknown",
                };
                lines.push(format!(
                    "event\tppgledtestfailed\t{}\t{}",
                    failure.name(),
                    support
                ));
            }
            VOperationEvent::DebugReply { command, payload } => {
                lines.push(format!("event\tdebugreply\t{}\t{}", command.name(), hex(payload)));
            }
            // The report's text as its UTF-8 bytes, in hex: it holds tabs and line ends.
            VOperationEvent::FactoryTestReportText(text) => {
                lines.push(format!("event	factorytestreporttext	{}", hex(text.as_bytes())));
            }
            VOperationEvent::FactoryTestReport { outcome, text } => lines.push(format!(
                "event	factorytestreport	{}	{}",
                *outcome as u8,
                hex(text.as_bytes())
            )),
            VOperationEvent::PayloadCrcErrors { bank_indexes } => {
                let list: Vec<String> = bank_indexes.iter().map(u16::to_string).collect();
                lines.push(format!("event\tpayloadcrcerrors\t{}\t{}", list.len(), list.join(",")));
            }
            VOperationEvent::Throughput(t) => lines.push(format!(
                "event\tthroughput\t{}",
                bits(&[
                    t.bytes as f64,
                    f64::from(t.chunks),
                    t.elapsed_ms as f64,
                    t.bytes_per_second()
                ])
            )),
            VOperationEvent::HubFirmwareProgress { page, pages } => {
                lines.push(format!("event\thubfirmwareprogress\t{}\t{}", page, pages))
            }
            VOperationEvent::HubFirmwareVersion(version) => {
                lines.push(format!("event\thubfirmwareversion\t{}", version))
            }
            VOperationEvent::Result {
                operation,
                complete,
                message,
            } => {
                // A hardware test by its number, as the C ABI gives it.
                let test;
                let operation = match operation {
                    VOperation::ReadCalibration => "read_calibration",
                    VOperation::WriteCalibration => "write_calibration",
                    VOperation::StartPpgLedTest => "start_ppg_led_test",
                    VOperation::StopPpgLedTest => "stop_ppg_led_test",
                    VOperation::Debug(command) => command.name(),
                    VOperation::FactoryTestReport => "factory_test_report",
                    VOperation::WriteProductionConfig => "write_production_config",
                    VOperation::HardwareTest(t) => {
                        test = format!("hardware_test_{}", t.id());
                        &test
                    }
                    VOperation::EnterDfuMode => "enter_dfu_mode",
                    VOperation::ThroughputTest => "throughput_test",
                    VOperation::UploadHubFirmware => "upload_hub_firmware",
                };
                lines.push(format!(
                    "event\toperation\t{}\t{}\t{}",
                    operation,
                    u8::from(*complete),
                    message
                ));
            }
        }
    }
    for q in &out.queries {
        let payload = q.payload.as_deref().map_or("none".to_string(), hex);
        lines.push(format!(
            "event\tquery\t{}\t{}\t{}\t{}",
            q.query.name(),
            u8::from(q.complete),
            payload,
            q.message
        ));
    }
    let deadline = s
        .next_deadline()
        .map_or("none".to_string(), |d| d.to_string());
    lines.push(format!("deadline\t{}", deadline));
    lines
}

fn link_code(link: VLink) -> u8 {
    match link {
        VLink::Ble => 0,
        VLink::Usb => 1,
    }
}

/// A Verisense on one link, recording every call into it and into its connection's retries, and
/// what each produced; checks the trace when dropped (unless the test already failed). Untraced
/// if `name` is empty. Times are monotonic milliseconds.
pub struct TracedVerisenseSession {
    session: VerisenseSession,
    retry: Option<ConnectRetry>,
    name: String,
    /// The directory under `conformance/` the trace goes in.
    dir: &'static str,
    lines: Vec<String>,
}

impl TracedVerisenseSession {
    pub fn new(name: &str) -> Self {
        TracedVerisenseSession {
            session: VerisenseSession::new(),
            retry: None,
            name: name.to_string(),
            dir: "traces",
            lines: Vec::new(),
        }
    }

    /// A trace of calls the C ABI does not carry yet, in `conformance/library-traces/`, which no
    /// binding replays.
    pub fn library_only(name: &str) -> Self {
        let mut s = Self::new(name);
        s.dir = "library-traces";
        s
    }

    /// `query`: `call query` with the query's name, and for the clock set, the time it sets.
    pub fn query(&mut self, query: VQuery, now: u64) -> VOutput {
        let out = self.session.query(query, now);
        let call = match query {
            VQuery::SetTime(time_ms) => {
                format!("call\tquery\t{}\t{}\t{}", now, query.name(), time_ms)
            }
            _ => format!("call\tquery\t{}\t{}", now, query.name()),
        };
        self.record(call, out)
    }

    fn record(&mut self, call: String, out: VOutput) -> VOutput {
        self.lines.push(call);
        self.lines
            .extend(verisense_output_lines(&out, &self.session));
        out
    }

    pub fn connect(&mut self, now: u64) -> VOutput {
        let out = self.session.connect(now);
        self.record(format!("call\tconnect\t{}", now), out)
    }

    pub fn receive(&mut self, bytes: &[u8], now: u64) -> VOutput {
        let out = self.session.receive(bytes, now);
        self.record(format!("call\treceive\t{}\t{}", now, hex(bytes)), out)
    }

    pub fn tick(&mut self, now: u64) -> VOutput {
        let out = self.session.tick(now);
        self.record(format!("call\ttick\t{}", now), out)
    }

    pub fn link_lost(&mut self, now: u64) -> VOutput {
        let out = self.session.link_lost(now);
        self.record(format!("call\tlinklost\t{}", now), out)
    }

    pub fn start_streaming(&mut self, now: u64) -> VOutput {
        let out = self.session.start_streaming(now);
        self.record(format!("call\tstart\t{}", now), out)
    }

    pub fn stop_streaming(&mut self, now: u64) -> VOutput {
        let out = self.session.stop_streaming(now);
        self.record(format!("call\tstop\t{}", now), out)
    }

    pub fn write_operational_config(&mut self, config: &[u8], now: u64) -> VOutput {
        let out = self.session.write_operational_config(config, now);
        self.record(format!("call\twriteconfig\t{}\t{}", now, hex(config)), out)
    }

    pub fn sync(&mut self, now: u64) -> VOutput {
        let out = self.session.sync(now);
        self.record(format!("call\tsync\t{}", now), out)
    }

    pub fn read_calibration(&mut self, now: u64) -> VOutput {
        let out = self.session.read_calibration(now);
        self.record(format!("call\treadcalibration\t{}", now), out)
    }

    pub fn write_calibration(&mut self, blob: &[u8], now: u64) -> VOutput {
        let out = self.session.write_calibration(blob, now);
        self.record(format!("call\twritecalibration\t{}\t{}", now, hex(blob)), out)
    }

    /// `debug_command`: its request's bytes stand for the command.
    pub fn debug_command(&mut self, command: VDebugCommand, now: u64) -> VOutput {
        let out = self.session.debug_command(command, now);
        let request = hex(&command.request());
        self.record(format!("call\tdebugcommand\t{}\t{}", now, request), out)
    }

    pub fn max86xxx_led_test(&mut self, start: bool, now: u64) -> VOutput {
        let out = self.session.max86xxx_led_test(start, now);
        self.record(format!("call\tppgledtest\t{}\t{}", now, u8::from(start)), out)
    }

    /// `run_factory_test_report`: `call factorytestreport` with the board's hardware version
    /// (major, minor, internal), the suite and the quiet period.
    pub fn run_factory_test_report(
        &mut self,
        hardware: HardwareVersion,
        hardware_internal: u16,
        suite: u8,
        quiet_ms: u64,
        now: u64,
    ) -> VOutput {
        let out = self
            .session
            .run_factory_test_report(hardware, hardware_internal, suite, quiet_ms, now);
        let call = format!(
            "call\tfactorytestreport\t{}\t{}\t{}\t{}\t{}\t{}",
            now, hardware.major, hardware.minor, hardware_internal, suite, quiet_ms
        );
        self.record(call, out)
    }

    pub fn stop_factory_test_report(&mut self, now: u64) -> VOutput {
        let out = self.session.stop_factory_test_report(now);
        self.record(format!("call\tstopfactorytestreport\t{}", now), out)
    }

    pub fn write_production_config(&mut self, config: &[u8], now: u64) -> VOutput {
        let out = self.session.write_production_config(config, now);
        let call = format!("call\twriteproductionconfig\t{}\t{}", now, hex(config));
        self.record(call, out)
    }

    /// `run_hardware_test`: `call hardwaretest` with the test's number, then the board's hardware
    /// version (major, minor, internal).
    pub fn run_hardware_test(
        &mut self,
        test: HardwareTest,
        hardware: HardwareVersion,
        hardware_internal: u16,
        now: u64,
    ) -> VOutput {
        let out = self
            .session
            .run_hardware_test(test, hardware, hardware_internal, now);
        let call = format!(
            "call\thardwaretest\t{}\t{}\t{}\t{}\t{}",
            now,
            test.id(),
            hardware.major,
            hardware.minor,
            hardware_internal
        );
        self.record(call, out)
    }

    /// `enter_dfu_mode`: the link as the C ABI codes it, 0 BLE and 1 USB.
    pub fn enter_dfu_mode(&mut self, link: VLink, now: u64) -> VOutput {
        let out = self.session.enter_dfu_mode(link, now);
        let call = format!("call\tenterdfumode\t{}\t{}", now, link_code(link));
        self.record(call, out)
    }

    pub fn run_throughput_test(&mut self, duration_ms: u16, now: u64) -> VOutput {
        let out = self.session.run_throughput_test(duration_ms, now);
        let call = format!("call\tthroughputtest\t{}\t{}", now, duration_ms);
        self.record(call, out)
    }

    pub fn upload_hub_firmware(&mut self, image: &[u8], link: VLink, now: u64) -> VOutput {
        let out = self.session.upload_hub_firmware(image, link, now);
        let call = format!(
            "call\tuploadhubfirmware\t{}\t{}\t{}",
            now,
            link_code(link),
            hex(image)
        );
        self.record(call, out)
    }

    /// A session of its own for the next attempt, the last one's dropped: `call new`.
    pub fn new_session(&mut self) {
        self.session = VerisenseSession::new();
        self.lines.push("call\tnew".to_string());
    }

    /// A connection's retries, made afresh: `ConnectRetry::new`.
    pub fn retry(&mut self, retries: u32) {
        self.retry = Some(ConnectRetry::new(retries));
        self.lines.push(format!("call\tretry\t{}", retries));
    }

    pub fn retry_begin(&mut self) {
        self.retry.as_mut().expect("a retry").begin();
        self.lines.push("call\tretrybegin".to_string());
    }

    pub fn retry_cancel(&mut self) {
        self.retry.as_mut().expect("a retry").cancel();
        self.lines.push("call\tretrycancel".to_string());
    }

    /// `ConnectRetry::failed`: the cause's name, or `other`.
    pub fn retry_failed(&mut self, end: AttemptEnd) -> VRetry {
        let retry = self.retry.as_mut().expect("a retry").failed(end);
        let cause = match end {
            AttemptEnd::Failed(cause) => verisense_cause_name(cause),
            AttemptEnd::Other => "other",
        };
        self.lines.push(format!("call\tretryfailed\t{}", cause));
        self.lines.push(match &retry {
            VRetry::Again { retry, reason, .. } => format!("again\t{}\t{}", retry, reason),
            VRetry::Cancelled => "cancelled".to_string(),
            VRetry::GiveUp => "giveup".to_string(),
        });
        retry
    }
}

impl Deref for TracedVerisenseSession {
    type Target = VerisenseSession;
    fn deref(&self) -> &VerisenseSession {
        &self.session
    }
}

impl Drop for TracedVerisenseSession {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            let path = match self.dir {
                "traces" => trace_path(VERISENSE_SESSION_TRACE_HEADER, &self.name),
                dir => trace_path_in(dir, &self.name),
            };
            check_file(&path, VERISENSE_SESSION_TRACE_HEADER, &self.lines);
        }
    }
}

/// A DFU step, as a trace line.
pub fn verisense_dfu_step_line(step: &DfuStep) -> String {
    match step {
        DfuStep::Write { id, channel, bytes } => {
            let channel = match channel {
                DfuChannel::Serial => "serial",
                DfuChannel::ControlPoint => "controlpoint",
                DfuChannel::Packet => "packet",
                DfuChannel::Buttonless => "buttonless",
            };
            format!("step\twrite\t{}\t{}\t{}", id, channel, hex(bytes))
        }
        DfuStep::Progress {
            object,
            sent,
            total,
        } => {
            let object = match object {
                DfuObject::Init => "init",
                DfuObject::Firmware => "firmware",
            };
            format!("step\tprogress\t{}\t{}\t{}", object, sent, total)
        }
        DfuStep::Status(text) => format!("step\tstatus\t{}", text),
        DfuStep::Log(text) => format!("step\tlog\t{}", text),
        DfuStep::Finished(o) => format!(
            "step\tfinished\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            u8::from(o.complete),
            u8::from(o.cancelled),
            u8::from(o.transient),
            o.result.map_or(-1, i32::from),
            o.extended_error.map_or(-1, i32::from),
            o.firmware_bytes,
            o.message
        ),
    }
}

/// What a DFU handle runs.
enum Machine {
    Secure(SecureDfu),
    Buttonless(ButtonlessEntry),
}

/// A Verisense's firmware update, recording every call into its attempt (or buttonless entry) and
/// into its attempts, and what each produced; checks the trace when dropped (unless the test
/// already failed). Untraced if `name` is empty. Times are monotonic milliseconds.
pub struct TracedVerisenseDfu {
    machine: Option<Machine>,
    attempts: Option<DfuAttempts>,
    name: String,
    lines: Vec<String>,
}

impl TracedVerisenseDfu {
    pub fn new(name: &str) -> Self {
        TracedVerisenseDfu {
            machine: None,
            attempts: None,
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// An attempt, as `SecureDfu::new` makes it, `with_object_attempts` and `with_request_timeout`
    /// where given.
    pub fn secure(
        &mut self,
        transport: Transport,
        init: &[u8],
        image: &[u8],
        ping_id: u8,
        object_attempts: Option<u32>,
        request_timeout_ms: Option<u64>,
    ) {
        let mut dfu = SecureDfu::new(transport, init, image, ping_id);
        if let Some(n) = object_attempts {
            dfu = dfu.with_object_attempts(n);
        }
        if let Some(ms) = request_timeout_ms {
            dfu = dfu.with_request_timeout(ms);
        }
        self.machine = Some(Machine::Secure(dfu));
        let (kind, write_size, gap) = match transport {
            Transport::Serial => ("serial", 0, 0),
            Transport::Ble {
                write_size,
                packet_gap_ms,
            } => ("ble", write_size, packet_gap_ms),
        };
        self.lines.push(format!(
            "call\tsecure\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            kind,
            write_size,
            gap,
            ping_id,
            object_attempts.unwrap_or(0),
            request_timeout_ms.unwrap_or(0),
            hex(init),
            hex(image)
        ));
    }

    /// A buttonless entry, as `ButtonlessEntry::new` makes it.
    pub fn buttonless(&mut self) {
        self.machine = Some(Machine::Buttonless(ButtonlessEntry::new()));
        self.lines.push("call\tbuttonless".to_string());
    }

    pub fn next_deadline(&self) -> Option<u64> {
        match self.machine.as_ref().expect("a DFU") {
            Machine::Secure(d) => d.next_deadline(),
            Machine::Buttonless(e) => e.next_deadline(),
        }
    }

    fn record(&mut self, call: String, steps: Vec<DfuStep>) -> Vec<DfuStep> {
        self.lines.push(call);
        self.lines.extend(steps.iter().map(verisense_dfu_step_line));
        let deadline = self
            .next_deadline()
            .map_or("none".to_string(), |d| d.to_string());
        self.lines.push(format!("deadline\t{}", deadline));
        steps
    }

    fn run(
        &mut self,
        call: String,
        secure: impl FnOnce(&mut SecureDfu) -> Vec<DfuStep>,
        buttonless: impl FnOnce(&mut ButtonlessEntry) -> Vec<DfuStep>,
    ) -> Vec<DfuStep> {
        let steps = match self.machine.as_mut().expect("a DFU") {
            Machine::Secure(d) => secure(d),
            Machine::Buttonless(e) => buttonless(e),
        };
        self.record(call, steps)
    }

    pub fn start(&mut self, now: u64) -> Vec<DfuStep> {
        self.run(
            format!("call\tstart\t{}", now),
            |d| d.start(now),
            |e| e.start(now),
        )
    }

    pub fn received(&mut self, bytes: &[u8], now: u64) -> Vec<DfuStep> {
        let call = format!("call\treceived\t{}\t{}", now, hex(bytes));
        self.run(call, |d| d.received(bytes, now), |e| e.received(bytes, now))
    }

    pub fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<DfuStep> {
        let call = format!("call\twritten\t{}\t{}\t{}", id, u8::from(ok), now);
        self.run(call, |d| d.written(id, ok, now), |e| e.written(id, ok, now))
    }

    pub fn link_lost(&mut self, now: u64) -> Vec<DfuStep> {
        self.run(
            format!("call\tlinklost\t{}", now),
            |d| d.link_lost(now),
            |e| e.link_lost(now),
        )
    }

    /// A buttonless entry has no cancel: nothing.
    pub fn cancel(&mut self, now: u64) -> Vec<DfuStep> {
        self.run(
            format!("call\tcancel\t{}", now),
            |d| d.cancel(now),
            |_| Vec::new(),
        )
    }

    pub fn tick(&mut self, now: u64) -> Vec<DfuStep> {
        self.run(
            format!("call\ttick\t{}", now),
            |d| d.tick(now),
            |e| e.tick(now),
        )
    }

    /// `SecureDfu::write_size`, a query: `writesize <bytes>` (0 for a buttonless entry).
    pub fn write_size(&mut self) -> usize {
        let size = match self.machine.as_ref().expect("a DFU") {
            Machine::Secure(d) => d.write_size(),
            Machine::Buttonless(_) => 0,
        };
        self.lines.push("call\twritesize".to_string());
        self.lines.push(format!("writesize\t{}", size));
        size
    }

    fn attempt_line(&mut self) {
        let a = self.attempts.as_ref().expect("attempts");
        self.lines
            .push(format!("attempt\t{}\t{}", a.attempt(), a.total()));
    }

    /// A run of attempts, as `DfuAttempts::new` makes it: `attempt <attempt> <total>`.
    pub fn attempts(&mut self, stage: Stage, total: u32) {
        self.attempts = Some(DfuAttempts::new(stage, total));
        let stage = match stage {
            Stage::EnterDfuMode => "enterdfumode",
            Stage::Transfer => "transfer",
        };
        self.lines
            .push(format!("call\tattempts\t{}\t{}", stage, total));
        self.attempt_line();
    }

    /// `DfuAttempts::failed` with the outcome's flags: `retry <attempt> <delay> <status>` or
    /// `retry none`, then the attempt being made.
    pub fn attempt_failed(&mut self, outcome: &Outcome) -> Option<DfuRetry> {
        let retry = self.attempts.as_mut().expect("attempts").failed(outcome);
        self.lines.push(format!(
            "call\tattemptfailed\t{}\t{}\t{}",
            u8::from(outcome.complete),
            u8::from(outcome.cancelled),
            u8::from(outcome.transient)
        ));
        self.lines.push(match &retry {
            Some(r) => format!("retry\t{}\t{}\t{}", r.attempt, r.delay_ms, r.status),
            None => "retry\tnone".to_string(),
        });
        self.attempt_line();
        retry
    }
}

impl Drop for TracedVerisenseDfu {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            check_trace_with_header(VERISENSE_DFU_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

// --- Reconnect traces (C ABI 33) ----------------------------------------------------------------

pub const RECONNECT_TRACE_HEADER: &str = "shimmer-host-core-reconnect-trace\t1";

use shimmer_host_core::common::reconnect::{ReconnectAction, ReconnectPolicy, Reconnector};
use shimmer_host_core::logandstream::stream_resume::{
    plan_stream_resume, ActivityAtDrop, StatusAfter, StreamResumeAction,
};

/// A reconnect's action as a trace writes it.
pub fn reconnect_action_line(a: &ReconnectAction) -> String {
    use shimmer_host_core::common::reconnect::{AbandonReason, ReconnectAction, ReconnectOutcome};
    match *a {
        ReconnectAction::StartAttempt { attempt } => format!("action\tstart\t{}", attempt),
        ReconnectAction::AbandonAttempt { attempt, reason } => format!(
            "action\tabandon\t{}\t{}",
            attempt,
            match reason {
                AbandonReason::Timeout => "timeout",
                AbandonReason::Cancelled => "cancelled",
            }
        ),
        ReconnectAction::AttemptFailed { attempt, timed_out, next_delay_ms } => format!(
            "action\tfailed\t{}\t{}\t{}",
            attempt,
            u8::from(timed_out),
            next_delay_ms.map_or("none".to_string(), |ms| ms.to_string())
        ),
        ReconnectAction::CloseLateLink { attempt } => format!("action\tcloselate\t{}", attempt),
        ReconnectAction::Finished(outcome) => format!(
            "action\tfinished\t{}",
            match outcome {
                ReconnectOutcome::Connected => "connected",
                ReconnectOutcome::Cancelled => "cancelled",
                ReconnectOutcome::GaveUp => "gaveup",
            }
        ),
    }
}

/// A reconnect, recording every call and the actions it gave, then its deadline; and stream-resume
/// plans. Checks the trace when dropped (unless the test already failed). The second line is the
/// policy: `new  <initial>  <retry>  <factor>  <max delay>  <try timeout>  <settle>  <max tries or
/// -1>  <max duration or -1>  <now>`, every time in monotonic milliseconds.
pub struct TracedReconnector {
    r: Reconnector,
    name: String,
    lines: Vec<String>,
}

impl TracedReconnector {
    pub fn new(name: &str, policy: ReconnectPolicy, now: u64) -> Self {
        let line = format!(
            "new\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            policy.initial_delay_ms,
            policy.retry_delay_ms,
            policy.backoff_factor,
            policy.max_delay_ms,
            policy.attempt_timeout_ms,
            policy.settle_ms,
            policy.max_attempts.map_or(-1, i64::from),
            policy.max_duration_ms.map_or(-1, |d| d as i64),
            now
        );
        TracedReconnector {
            r: Reconnector::new(policy, now),
            name: name.to_string(),
            lines: vec![line],
        }
    }

    fn record(
        &mut self,
        call: String,
        actions: Vec<ReconnectAction>,
    ) -> Vec<ReconnectAction> {
        self.lines.push(call);
        self.lines.extend(actions.iter().map(reconnect_action_line));
        let deadline = self.r.next_deadline().map_or("none".to_string(), |d| d.to_string());
        self.lines.push(format!("deadline\t{}", deadline));
        actions
    }

    pub fn tick(&mut self, now: u64) -> Vec<ReconnectAction> {
        let actions = self.r.tick(now);
        self.record(format!("call\ttick\t{}", now), actions)
    }

    pub fn succeeded(&mut self, attempt: u32, now: u64) -> Vec<ReconnectAction> {
        let actions = self.r.attempt_succeeded(attempt, now);
        self.record(format!("call\tsucceeded\t{}\t{}", attempt, now), actions)
    }

    pub fn failed(&mut self, attempt: u32, now: u64) -> Vec<ReconnectAction> {
        let actions = self.r.attempt_failed(attempt, now);
        self.record(format!("call\tfailed\t{}\t{}", attempt, now), actions)
    }

    pub fn cancel(&mut self) -> Vec<ReconnectAction> {
        let actions = self.r.cancel();
        self.record("call\tcancel".to_string(), actions)
    }

    /// `plan_stream_resume`: before, whether streaming and logging; after, each Some(bool) or None
    /// (both None: no status). Written `call  resume  <s>  <l>  <s after>  <l after>`, each after
    /// 1, 0 or -1, then `resume  <none|start|startandlog>`.
    pub fn resume(
        &mut self,
        streaming: bool,
        sd_logging: bool,
        after: Option<(Option<bool>, Option<bool>)>,
    ) -> shimmer_host_core::logandstream::stream_resume::StreamResumeAction {
        let code = |v: Option<bool>| v.map_or(-1, i32::from);
        let (sa, la) = after.unwrap_or((None, None));
        let action = plan_stream_resume(
            ActivityAtDrop { streaming, sd_logging },
            after.map(|(streaming, sd_logging)| StatusAfter { streaming, sd_logging }),
        );
        self.lines.push(format!(
            "call\tresume\t{}\t{}\t{}\t{}",
            u8::from(streaming),
            u8::from(sd_logging),
            code(sa),
            code(la)
        ));
        self.lines.push(format!(
            "resume\t{}",
            match action {
                StreamResumeAction::None => "none",
                StreamResumeAction::StartStreaming => "start",
                StreamResumeAction::StartStreamingAndLogging => "startandlog",
            }
        ));
        action
    }
}

impl Deref for TracedReconnector {
    type Target = Reconnector;
    fn deref(&self) -> &Reconnector {
        &self.r
    }
}

impl Drop for TracedReconnector {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            check_trace_with_header(RECONNECT_TRACE_HEADER, &self.name, &self.lines);
        }
    }
}

// --- The NeuroLynQ Span (ABI 41) ---------------------------------------------------------------

pub const SPAN_TRACE_HEADER: &str = "shimmer-host-core-span-trace\t1";

use shimmer_host_core::neurolynq::radio::RadioSettings;
use shimmer_host_core::neurolynq::span::{Received, SpanEvent, SpanOutput, SpanProtocol};

/// A Span, recording every call and its output (conformance/README.md, "Span traces"); checks the
/// trace in `conformance/traces/neurolynq/` when dropped (unless the test already failed). Times are
/// wall-clock milliseconds, as in the tests; see `time`.
pub struct TracedSpan {
    p: SpanProtocol,
    name: String,
    lines: Vec<String>,
}

/// A radio event's values, as `neurolynq_span_event_values` gives them: the frame's seven, then its
/// own.
fn span_frame_values(r: &Received) -> Vec<f64> {
    let f = &r.frame;
    vec![
        f64::from(f.destination),
        f64::from(f.source),
        f64::from(f.am),
        f64::from(f.rssi_raw),
        f64::from(f.rssi_dbm()),
        r.at.monotonic_ms as f64,
        r.at.wall_ms as f64,
    ]
}

/// The lines for one Span call's output: writes, then events, then the next deadline.
pub fn span_output_lines(out: &SpanOutput, p: &SpanProtocol) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!("write\t{}", hex(w)));
    }
    for e in &out.events {
        lines.push(match e {
            SpanEvent::StateChanged(s) => format!("event\tstate\t{}", state_name(*s)),
            SpanEvent::Initialised(text) => format!("event\tinitialised\t{}", text),
            SpanEvent::Error(text) => format!("event\terror\t{}", text),
            SpanEvent::Discarded(text) => format!("event\tdiscarded\t{}", text),
            SpanEvent::LinkLost(text) => format!("event\tlinklost\t{}", text),
            SpanEvent::Settings(s) => format!(
                "event\tspansettings\t{}",
                bits(&[
                    f64::from(s.channel),
                    f64::from(s.group),
                    f64::from(s.address),
                    f64::from(s.window_ticks)
                ])
            ),
            SpanEvent::Spectrum(points) => {
                let values: Vec<f64> = points
                    .iter()
                    .map(|p| p.map_or(f64::NAN, f64::from))
                    .collect();
                format!("event\tspectrum\t{}", bits(&values))
            }
            SpanEvent::NodeData { received, data } => {
                let mut v = span_frame_values(received);
                v.extend([
                    f64::from(data.gsr_range),
                    f64::from(data.gsr_adc),
                    data.heart_rate.map_or(-1.0, f64::from),
                ]);
                format!(
                    "event\tnodedata\t{}\t{}",
                    bits(&v),
                    hex(&received.frame.data)
                )
            }
            SpanEvent::NodeStatus { received, status } => {
                let mut v = span_frame_values(received);
                v.extend([
                    f64::from(status.status),
                    f64::from(status.battery_adc),
                    f64::from(status.charger),
                    status.used_kib.map_or(-1.0, f64::from),
                ]);
                format!(
                    "event\tnodestatus\t{}\t{}",
                    bits(&v),
                    hex(&received.frame.data)
                )
            }
            SpanEvent::RadioFrame(received) => format!(
                "event\tradioframe\t{}\t{}",
                bits(&span_frame_values(received)),
                hex(&received.frame.data)
            ),
            SpanEvent::PowerOnReset => "event\tpoweronreset".to_string(),
            SpanEvent::RequestResult {
                request,
                outcome,
                text,
            } => format!(
                "event\tspanresult\t{}\t{}",
                bits(&[*request as i32 as f64, *outcome as i32 as f64]),
                text
            ),
        });
    }
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

impl TracedSpan {
    pub fn new(name: &str) -> Self {
        TracedSpan {
            p: SpanProtocol::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    fn record(&mut self, call: String, out: SpanOutput) -> SpanOutput {
        self.lines.push(call);
        let lines = span_output_lines(&out, &self.p);
        self.lines.extend(lines);
        out
    }

    fn call_line(op: &str, t: u64) -> String {
        let now = time(t);
        format!("call\t{}\t{}\t{}", op, now.monotonic_ms, now.wall_ms)
    }

    pub fn connect(&mut self, t: u64) -> SpanOutput {
        let out = self.p.connect(time(t));
        self.record(Self::call_line("connect", t), out)
    }

    pub fn receive(&mut self, data: &[u8], t: u64) -> SpanOutput {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", t), hex(data));
        self.record(call, out)
    }

    pub fn tick(&mut self, t: u64) -> SpanOutput {
        let out = self.p.tick(time(t));
        self.record(Self::call_line("tick", t), out)
    }

    pub fn link_lost(&mut self, reason: &str, t: u64) -> SpanOutput {
        let out = self.p.link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("linklost", t), reason);
        self.record(call, out)
    }

    pub fn read_settings(&mut self, t: u64) -> SpanOutput {
        let out = self.p.read_settings(time(t));
        self.record(Self::call_line("readsettings", t), out)
    }

    pub fn write_settings(&mut self, s: RadioSettings, t: u64) -> SpanOutput {
        let out = self.p.write_settings(s, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}\t{}",
            Self::call_line("writesettings", t),
            s.channel,
            s.group,
            s.address,
            s.window_ticks
        );
        self.record(call, out)
    }

    pub fn spectrum_scan(&mut self, t: u64) -> SpanOutput {
        let out = self.p.spectrum_scan(time(t));
        self.record(Self::call_line("spectrumscan", t), out)
    }

    pub fn send(&mut self, destination: u16, payload: &[u8], t: u64) -> SpanOutput {
        let out = self.p.send(destination, payload, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("send", t),
            destination,
            hex(payload)
        );
        self.record(call, out)
    }

    fn to(&mut self, op: &str, destination: u16, t: u64, out: SpanOutput) -> SpanOutput {
        let call = format!("{}\t{}", Self::call_line(op, t), destination);
        self.record(call, out)
    }

    pub fn request_data(&mut self, destination: u16, t: u64) -> SpanOutput {
        let out = self.p.request_data(destination, time(t));
        self.to("requestdata", destination, t, out)
    }

    pub fn request_status(&mut self, destination: u16, t: u64) -> SpanOutput {
        let out = self.p.request_status(destination, time(t));
        self.to("requeststatus", destination, t, out)
    }

    pub fn start_recording(&mut self, destination: u16, session: u16, t: u64) -> SpanOutput {
        let out = self.p.start_recording(destination, session, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("startrecording", t),
            destination,
            session
        );
        self.record(call, out)
    }

    pub fn stop_recording(&mut self, destination: u16, t: u64) -> SpanOutput {
        let out = self.p.stop_recording(destination, time(t));
        self.to("stoprecording", destination, t, out)
    }

    pub fn stop_all(&mut self, destination: u16, t: u64) -> SpanOutput {
        let out = self.p.stop_all(destination, time(t));
        self.to("stopall", destination, t, out)
    }

    pub fn test_command(&mut self, destination: u16, sub: u8, led: u8, t: u64) -> SpanOutput {
        let out = self.p.test_command(destination, sub, led, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}",
            Self::call_line("testcommand", t),
            destination,
            sub,
            led
        );
        self.record(call, out)
    }

    pub fn sync(&mut self, destination: u16, t: u64) -> SpanOutput {
        let out = self.p.sync(destination, time(t));
        self.to("sync", destination, t, out)
    }

    /// `set_sweep`, which sends nothing: its lines are the deadline alone.
    pub fn set_sweep(&mut self, window_ticks: u16, highest_address: u16, t: u64) {
        self.p.set_sweep(window_ticks, highest_address);
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("sweep", t),
            window_ticks,
            highest_address
        );
        self.record(call, SpanOutput::default());
    }

    /// What a host reads of the Span, as the C ABI's neurolynq_span_version and
    /// neurolynq_span_settings give it:
    /// `span  <the five SHIMMER_DEVICE_ items, or none>  <the four settings, or none>`.
    pub fn query(&mut self, t: u64) {
        let version = match self.p.version() {
            Some(v) => [
                u32::from(v.hardware),
                u32::from(v.firmware_id),
                u32::from(v.major),
                u32::from(v.minor),
                u32::from(v.internal),
            ]
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("\t"),
            None => "none".to_string(),
        };
        let settings = match self.p.settings() {
            Some(s) => format!(
                "{}\t{}\t{}\t{}",
                s.channel, s.group, s.address, s.window_ticks
            ),
            None => "none".to_string(),
        };
        self.lines.push(Self::call_line("span", t));
        self.lines.push(format!("span\t{}\t{}", version, settings));
        let lines = span_output_lines(&SpanOutput::default(), &self.p);
        self.lines.extend(lines);
    }
}

impl Deref for TracedSpan {
    type Target = SpanProtocol;
    fn deref(&self) -> &SpanProtocol {
        &self.p
    }
}

impl Drop for TracedSpan {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            let path = trace_path(SPAN_TRACE_HEADER, &self.name);
            check_file(&path, SPAN_TRACE_HEADER, &self.lines);
        }
    }
}

// --- A NeuroLynQ node over its own link (ABI 42) ------------------------------------------------

pub const NODE_TRACE_HEADER: &str = "shimmer-host-core-node-trace\t1";

use shimmer_host_core::neurolynq::node::{NodeEvent, NodeOutput, NodeProtocol};

/// The lines for one node call's output: writes, then events, then the next deadline.
pub fn node_output_lines(out: &NodeOutput, p: &NodeProtocol) -> Vec<String> {
    let mut lines = Vec::new();
    for w in &out.writes {
        lines.push(format!("write\t{}", hex(w)));
    }
    for e in &out.events {
        lines.push(match e {
            NodeEvent::StateChanged(s) => format!("event\tstate\t{}", state_name(*s)),
            NodeEvent::Initialised(text) => format!("event\tinitialised\t{}", text),
            NodeEvent::Error(text) => format!("event\terror\t{}", text),
            NodeEvent::Discarded(text) => format!("event\tdiscarded\t{}", text),
            NodeEvent::LinkLost(text) => format!("event\tlinklost\t{}", text),
            NodeEvent::Battery(b) => {
                format!("event\tbattery\t{}\t{}", bits(&b.values()), b.summary())
            }
            NodeEvent::RealTimeClock(ms) => {
                format!("event\tclock\t{}", bits(&[*ms as f64]))
            }
            NodeEvent::InfoMem { offset, bytes } => format!(
                "event\tnodeinfomem\t{}\t{}",
                bits(&[f64::from(*offset)]),
                hex(bytes)
            ),
            NodeEvent::RadioSettings { settings, stored } => format!(
                "event\tnoderadiosettings\t{}",
                bits(&[
                    f64::from(settings.channel),
                    f64::from(settings.group),
                    f64::from(settings.address),
                    f64::from(settings.window_ticks),
                    if *stored { 1.0 } else { 0.0 },
                ])
            ),
            NodeEvent::PowerOnReset => "event\tpoweronreset".to_string(),
            NodeEvent::RequestResult {
                request,
                outcome,
                text,
            } => format!(
                "event\tnoderesult\t{}\t{}",
                bits(&[*request as i32 as f64, *outcome as i32 as f64]),
                text
            ),
            NodeEvent::StorageInfo(i) => format!(
                "event\tnodestorageinfo\t{}",
                bits(&[
                    f64::from(i.layout_version),
                    f64::from(i.state),
                    f64::from(i.flags),
                    f64::from(i.part),
                    f64::from(i.page_bytes),
                    f64::from(i.pages_per_block),
                    f64::from(i.blocks),
                    f64::from(i.bad_blocks),
                    f64::from(i.capacity_kib),
                    f64::from(i.used_kib),
                    f64::from(i.sessions),
                    f64::from(i.max_sessions),
                    f64::from(i.generation),
                    f64::from(i.format_percent),
                    f64::from(i.read_frame_max),
                    f64::from(i.read_max),
                    f64::from(i.dropped_records),
                    f64::from(i.nand_errors),
                ])
            ),
            NodeEvent::StorageSession(x) => format!(
                "event\tnodestoragesession\t{}\t{}/{}",
                bits(&[
                    f64::from(x.total),
                    f64::from(x.index),
                    f64::from(x.handle),
                    f64::from(x.state),
                    f64::from(x.flags),
                    f64::from(x.db_session),
                    f64::from(x.folder),
                    f64::from(x.file_count),
                    f64::from(x.total_bytes),
                ]),
                x.trial_folder,
                x.session_folder
            ),
            NodeEvent::StorageFiles { handle, files } => {
                let mut v = vec![f64::from(*handle)];
                for f in files {
                    v.push(f64::from(f.file));
                    v.push(f64::from(f.size));
                }
                format!("event\tnodestoragefiles\t{}", bits(&v))
            }
            NodeEvent::StorageWindow {
                handle,
                file,
                offset,
                data,
                end,
                complete,
                crc_mismatch,
                duplicates,
                past_gap,
                bad_frames,
            } => {
                let flag = |b: bool| if b { 1.0 } else { 0.0 };
                let mut v = vec![
                    f64::from(*handle),
                    f64::from(*file),
                    f64::from(*offset),
                    flag(*complete),
                    flag(*crc_mismatch),
                    f64::from(*duplicates),
                    f64::from(*past_gap),
                    f64::from(*bad_frames),
                ];
                match end {
                    Some(e) => v.extend([
                        1.0,
                        f64::from(e.bytes_sent),
                        f64::from(e.file_size),
                        f64::from(e.crc32),
                        f64::from(e.status),
                    ]),
                    None => v.extend([0.0, -1.0, -1.0, -1.0, -1.0]),
                }
                format!("event\tnodestoragewindow\t{}\t{}", bits(&v), hex(data))
            }
            NodeEvent::StorageProgress {
                handle,
                file,
                file_bytes,
                file_size,
                bytes,
                total,
            } => format!(
                "event\tnodestorageprogress\t{}",
                bits(&[
                    f64::from(*handle),
                    f64::from(*file),
                    f64::from(*file_bytes),
                    f64::from(*file_size),
                    *bytes as f64,
                    *total as f64,
                ])
            ),
            NodeEvent::StoragePlan {
                stamp,
                mac,
                files,
                bytes,
            } => format!(
                "event\tnodestorageplan\t{}\t{}/{}",
                bits(&[*files as f64, *bytes as f64]),
                stamp,
                mac
            ),
            NodeEvent::StorageData { handle, file, data } => format!(
                "event\tnodestoragedata\t{}\t{}",
                bits(&[f64::from(*handle), f64::from(*file)]),
                hex(data)
            ),
            NodeEvent::StorageFile {
                index,
                handle,
                file,
                path,
                data,
            } => format!(
                "event\tnodestoragefile\t{}\t{}\t{}",
                bits(&[
                    *index as f64,
                    f64::from(*handle),
                    f64::from(*file),
                    data.len() as f64,
                ]),
                path,
                hex(data)
            ),
        });
    }
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

/// A node, recording every call and its output (conformance/README.md, "Node traces"); checks the
/// trace in `conformance/staged-traces/node/` when dropped (unless the test already failed).
/// Times are wall-clock milliseconds, as in the tests; see `time`.
pub struct TracedNode {
    p: NodeProtocol,
    name: String,
    lines: Vec<String>,
}

impl TracedNode {
    pub fn new(name: &str) -> Self {
        TracedNode {
            p: NodeProtocol::new(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    fn record(&mut self, call: String, out: NodeOutput) -> NodeOutput {
        self.lines.push(call);
        let lines = node_output_lines(&out, &self.p);
        self.lines.extend(lines);
        out
    }

    fn call_line(op: &str, t: u64) -> String {
        let now = time(t);
        format!("call\t{}\t{}\t{}", op, now.monotonic_ms, now.wall_ms)
    }

    fn plain(&mut self, op: &str, t: u64, f: impl FnOnce(&mut NodeProtocol, Time) -> NodeOutput) {
        let out = f(&mut self.p, time(t));
        self.record(Self::call_line(op, t), out);
    }

    pub fn connect(&mut self, t: u64) {
        self.plain("connect", t, |p, now| p.connect(now));
    }

    pub fn receive(&mut self, data: &[u8], t: u64) {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", t), hex(data));
        self.record(call, out);
    }

    pub fn tick(&mut self, t: u64) {
        self.plain("tick", t, |p, now| p.tick(now));
    }

    /// `receive`, giving back what it produced.
    pub fn receive_out(&mut self, data: &[u8], t: u64) -> NodeOutput {
        let out = self.p.receive(data, time(t));
        let call = format!("{}\t{}", Self::call_line("receive", t), hex(data));
        self.record(call, out)
    }

    /// `tick`, giving back what it produced.
    pub fn tick_out(&mut self, t: u64) -> NodeOutput {
        let out = self.p.tick(time(t));
        self.record(Self::call_line("tick", t), out)
    }

    /// A call with its arguments after the op, giving back what it produced.
    fn with_args(
        &mut self,
        op: &str,
        args: &[String],
        t: u64,
        f: impl FnOnce(&mut NodeProtocol, Time) -> NodeOutput,
    ) -> NodeOutput {
        let out = f(&mut self.p, time(t));
        let mut call = Self::call_line(op, t);
        for a in args {
            call.push('\t');
            call.push_str(a);
        }
        self.record(call, out)
    }

    pub fn read_storage_info(&mut self, t: u64) -> NodeOutput {
        self.with_args("readstorageinfo", &[], t, |p, now| p.read_storage_info(now))
    }

    pub fn read_storage_session(&mut self, index: u16, t: u64) -> NodeOutput {
        self.with_args("readstoragesession", &[index.to_string()], t, |p, now| {
            p.read_storage_session(index, now)
        })
    }

    pub fn read_storage_files(&mut self, handle: u16, t: u64) -> NodeOutput {
        self.with_args("readstoragefiles", &[handle.to_string()], t, |p, now| {
            p.read_storage_files(handle, now)
        })
    }

    pub fn list_storage(&mut self, t: u64) -> NodeOutput {
        self.with_args("liststorage", &[], t, |p, now| p.list_storage(now))
    }

    pub fn read_storage_window(
        &mut self,
        handle: u16,
        file: u16,
        offset: u32,
        length: u32,
        t: u64,
    ) -> NodeOutput {
        let args = [handle, file].map(|v| v.to_string());
        let args = [args[0].clone(), args[1].clone(), offset.to_string(), length.to_string()];
        self.with_args("readstoragewindow", &args, t, |p, now| {
            p.read_storage_window(handle, file, offset, length, now)
        })
    }

    pub fn read_storage_file(&mut self, handle: u16, file: u16, size: u32, t: u64) -> NodeOutput {
        let args = [handle.to_string(), file.to_string(), size.to_string()];
        self.with_args("readstoragefile", &args, t, |p, now| {
            p.read_storage_file(handle, file, size, now)
        })
    }

    pub fn download_storage(&mut self, stamp: &str, t: u64) -> NodeOutput {
        self.with_args("downloadstorage", &[stamp.to_string()], t, |p, now| {
            p.download_storage(stamp, now)
        })
    }

    pub fn erase_storage(&mut self, scope: u8, handle: u16, t: u64) -> NodeOutput {
        let args = [scope.to_string(), handle.to_string()];
        self.with_args("erasestorage", &args, t, |p, now| {
            p.erase_storage(scope, handle, now)
        })
    }

    pub fn format_storage(&mut self, mode: u8, t: u64) -> NodeOutput {
        self.with_args("formatstorage", &[mode.to_string()], t, |p, now| {
            p.format_storage(mode, now)
        })
    }

    pub fn link_lost(&mut self, reason: &str, t: u64) {
        let out = self.p.link_lost(reason, time(t));
        let call = format!("{}\t{}", Self::call_line("linklost", t), reason);
        self.record(call, out);
    }

    pub fn read_battery(&mut self, t: u64) {
        self.plain("readbattery", t, |p, now| p.read_battery(now));
    }

    pub fn read_real_time_clock(&mut self, t: u64) {
        self.plain("readclock", t, |p, now| p.read_real_time_clock(now));
    }

    pub fn set_real_time_clock(&mut self, t: u64) {
        self.plain("setclock", t, |p, now| p.set_real_time_clock(now));
    }

    pub fn read_clock_set_time(&mut self, t: u64) {
        self.plain("readclocksettime", t, |p, now| p.read_clock_set_time(now));
    }

    pub fn read_infomem(&mut self, offset: u16, length: u16, t: u64) {
        let out = self.p.read_infomem(offset, length, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("readinfomem", t),
            offset,
            length
        );
        self.record(call, out);
    }

    pub fn write_infomem(&mut self, offset: u16, bytes: &[u8], t: u64) {
        let out = self.p.write_infomem(offset, bytes, time(t));
        let call = format!(
            "{}\t{}\t{}",
            Self::call_line("writeinfomem", t),
            offset,
            hex(bytes)
        );
        self.record(call, out);
    }

    pub fn read_radio_settings(&mut self, t: u64) {
        self.plain("readradiosettings", t, |p, now| p.read_radio_settings(now));
    }

    pub fn read_live_radio_settings(&mut self, t: u64) {
        self.plain("readliveradiosettings", t, |p, now| {
            p.read_live_radio_settings(now)
        });
    }

    pub fn write_radio_settings(&mut self, s: RadioSettings, t: u64) {
        let out = self.p.write_radio_settings(s, time(t));
        let call = format!(
            "{}\t{}\t{}\t{}\t{}",
            Self::call_line("writeradiosettings", t),
            s.channel,
            s.group,
            s.address,
            s.window_ticks
        );
        self.record(call, out);
    }

    pub fn set_led(&mut self, state: u8, t: u64) {
        let out = self.p.set_led(state, time(t));
        let call = format!("{}\t{}", Self::call_line("setled", t), state);
        self.record(call, out);
    }

    pub fn enter_bootloader(&mut self, seconds: u8, t: u64) {
        let out = self.p.enter_bootloader(seconds, time(t));
        let call = format!("{}\t{}", Self::call_line("enterbootloader", t), seconds);
        self.record(call, out);
    }

    /// What a host reads of the node, as the C ABI's node_ queries give it: `node  <kind>  <the
    /// five SHIMMER_DEVICE_ items>  <mac>  <the three board items>  <the four stored settings>
    /// <clock set time>`, each "none" before it is known.
    pub fn query(&mut self, t: u64) {
        let join = |v: Vec<String>| v.join("\t");
        let kind = self
            .p
            .kind()
            .map_or("none".to_string(), |k| (k as i32).to_string());
        let version = match self.p.version() {
            Some(v) => join(vec![
                v.hardware.to_string(),
                v.firmware_id.to_string(),
                v.major.to_string(),
                v.minor.to_string(),
                v.internal.to_string(),
            ]),
            None => "none".to_string(),
        };
        let mac = self.p.mac().unwrap_or("none").to_string();
        let board = self.p.board().map_or("none".to_string(), |b| {
            join(b.iter().map(u8::to_string).collect())
        });
        let settings = self.p.stored_settings().map_or("none".to_string(), |s| {
            join(vec![
                s.channel.to_string(),
                s.group.to_string(),
                s.address.to_string(),
                s.window_ticks.to_string(),
            ])
        });
        let clock = self
            .p
            .clock_set_time()
            .map_or("none".to_string(), |ms| ms.to_string());
        self.lines.push(Self::call_line("node", t));
        self.lines.push(format!(
            "node\t{}\t{}\t{}\t{}\t{}\t{}",
            kind, version, mac, board, settings, clock
        ));
        let lines = node_output_lines(&NodeOutput::default(), &self.p);
        self.lines.extend(lines);
    }
}

impl Deref for TracedNode {
    type Target = NodeProtocol;
    fn deref(&self) -> &NodeProtocol {
        &self.p
    }
}

impl Drop for TracedNode {
    fn drop(&mut self) {
        if !self.name.is_empty() && !std::thread::panicking() {
            let path = trace_path_in("staged-traces/node", &self.name);
            check_file(&path, NODE_TRACE_HEADER, &self.lines);
        }
    }
}
