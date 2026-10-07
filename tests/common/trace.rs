//! Conformance traces (see conformance/README.md): every call into the protocol and everything it
//! produced, recorded by the Rust tests and replayed by every binding.

use std::fmt::Write as _;
use std::fs;
use std::ops::Deref;
use std::path::PathBuf;

use shimmer_logandstream::model::Format;
use shimmer_logandstream::protocol::{Event, LogAndStreamProtocol, Output, State, Time};

pub const TRACE_HEADER: &str = "shimmer-logandstream-trace\t1";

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
    }
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Calibrated => "CAL",
        Format::Raw => "UNCAL",
    }
}

/// Doubles as the 16 hex digits of their IEEE bits, separated by spaces.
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
    for e in &out.events {
        match e {
            Event::StateChanged(s) => lines.push(format!("event\tstate\t{}", state_name(*s))),
            Event::Initialised(text) => {
                lines.push(format!("event\tinitialised\t{}", text));
                for c in p.channels() {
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
        }
    }
    lines.push(match p.next_deadline() {
        Some(d) => format!("deadline\t{}", d),
        None => "deadline\tnone".to_string(),
    });
    lines
}

pub fn trace_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("conformance")
        .join("traces")
        .join(format!("{}.trace", name))
}

/// Compares a recorded trace with its file, or with SHIMMER_UPDATE_TRACES set, rewrites the file.
pub fn check_trace(name: &str, lines: &[String]) {
    let text = format!("{}\n{}\n", TRACE_HEADER, lines.join("\n"));
    let path = trace_path(name);
    if std::env::var_os("SHIMMER_UPDATE_TRACES").is_some() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        return;
    }
    let committed = fs::read_to_string(&path)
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
