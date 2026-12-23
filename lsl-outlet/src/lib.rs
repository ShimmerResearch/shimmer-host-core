//! One LSL outlet over liblsl, for shimmer-host-core's `lsl-outlet` feature.
//!
//! The stream's rules (channels, names, units, stamps) live in the core; this crate only turns a
//! finished description into an outlet and pushes float32 samples into it. It has no dependency on
//! the core so the core can depend on it, and none on any crate: liblsl's C API is declared here.

use std::ffi::{c_char, c_double, c_float, c_int, c_void, CString};
use std::ptr;
use std::sync::Mutex;

/// liblsl sets up its global state on the first outlet or stream info made, with an unguarded flag: two
/// threads making their first ones together would race on it. Every creation goes through this lock.
static CREATE: Mutex<()> = Mutex::new(());

type StreamInfo = *mut c_void;
type OutletHandle = *mut c_void;
type XmlPtr = *mut c_void;

/// `cft_float32`: every Shimmer channel is a float32, as in Consensys's streams.
const CFT_FLOAT32: c_int = 1;
/// liblsl's `LSL_DEDUCED_TIMESTAMP` (include/lsl/common.h): a sample stamped with it takes the
/// previous sample's time plus one interval of the stream's rate, which replaces what was given.
const LSL_DEDUCED_TIMESTAMP: f64 = -1.0;
/// The fastest stream an outlet is opened for (Hz). liblsl sizes the outlet's 360 s buffer as the rate
/// times 360 and converts that to a 32-bit integer, which overflows from about 6 MHz and is a
/// buffer of gigabytes long before it. No Shimmer or Verisense device streams a thousandth of it.
pub const MAX_RATE_HZ: f64 = 100_000.0;

extern "C" {
    fn lsl_create_streaminfo(
        name: *const c_char,
        stream_type: *const c_char,
        channel_count: c_int,
        nominal_srate: c_double,
        channel_format: c_int,
        source_id: *const c_char,
    ) -> StreamInfo;
    fn lsl_destroy_streaminfo(info: StreamInfo);
    fn lsl_get_desc(info: StreamInfo) -> XmlPtr;
    fn lsl_append_child(e: XmlPtr, name: *const c_char) -> XmlPtr;
    fn lsl_append_child_value(e: XmlPtr, name: *const c_char, value: *const c_char) -> XmlPtr;
    fn lsl_create_outlet(info: StreamInfo, chunk_size: c_int, max_buffered: c_int) -> OutletHandle;
    fn lsl_destroy_outlet(out: OutletHandle);
    fn lsl_push_sample_ftp(
        out: OutletHandle,
        data: *const c_float,
        timestamp: c_double,
        pushthrough: c_int,
    ) -> c_int;
    fn lsl_have_consumers(out: OutletHandle) -> c_int;
    fn lsl_local_clock() -> c_double;
    fn lsl_library_version() -> c_int;
}

/// What an outlet publishes: the core's `common::lsl::StreamDescription`, as plain strings.
#[derive(Clone, Copy, Debug)]
pub struct Description<'a> {
    pub name: &'a str,
    pub stream_type: &'a str,
    pub source_id: &'a str,
    pub nominal_rate: f64,
    /// Each channel's label, unit and type. An empty unit is left out of the metadata, as
    /// Consensys does for channels without one.
    pub channels: &'a [(&'a str, &'a str, &'a str)],
    /// `desc/acquisition`'s fields, in order.
    pub acquisition: &'a [(&'a str, &'a str)],
}

/// Why an outlet could not be opened or a sample not pushed.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No channels, a rate that is not a finite number from 0 to [`MAX_RATE_HZ`], a string with an
    /// interior NUL, a name, type or source id with an apostrophe or a line break, or a name that is blank, a type or source id of only whitespace, an acquisition key that is not an XML element name, or any string with a character XML 1.0 cannot hold.
    Invalid,
    /// liblsl refused the stream info or the outlet.
    Create,
    /// The sample's length is not the stream's channel count.
    Length { expected: usize, got: usize },
    /// liblsl's error code from a push.
    Push(i32),
    /// A timestamp that is not a finite number, or is -1: liblsl reads -1
    /// (`LSL_DEDUCED_TIMESTAMP`) as "this sample follows the last one at the stream's rate" and
    /// replaces it, so it cannot be a time.
    Timestamp,
}

/// A string for liblsl, which writes it into the stream's XML header: a NUL ends a C string, and
/// XML 1.0 has no character below U+0020 other than tab, line feed and carriage return, nor U+FFFE
/// or U+FFFF, so a strict reader would refuse the header that held one.
fn c(s: &str) -> Result<CString, Error> {
    let legal = |ch: char| !matches!(ch, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
    if !s.chars().all(legal) {
        return Err(Error::Invalid);
    }
    CString::new(s).map_err(|_| Error::Invalid)
}

/// An open LSL outlet. Dropping it closes the stream.
pub struct Outlet {
    raw: OutletHandle,
    channels: usize,
}

// An outlet may move to another thread, and be destroyed there. It is not `Sync`: liblsl's push takes
// a sample from the outlet's factory before it takes the send buffer's lock, and that factory is for
// one thread at a time (`sample.h`: "Only one thread may call this function for a given factory
// object"), so two threads sharing `&Outlet` could push at once. A host that shares one serializes.
unsafe impl Send for Outlet {}

impl Outlet {
    /// Opens the stream. The sockets and discovery threads start here.
    pub fn open(d: &Description) -> Result<Outlet, Error> {
        if d.channels.is_empty()
            || d.channels.len() > c_int::MAX as usize
            || !d.nominal_rate.is_finite()
            || !(0.0..=MAX_RATE_HZ).contains(&d.nominal_rate)
        {
            return Err(Error::Invalid);
        }
        // liblsl puts these three in single quotes, unescaped, in the one-line query that finds a stream
        // again (after a drop, or by a property): an apostrophe or a line break makes it invalid.
        if [d.name, d.stream_type, d.source_id]
            .iter()
            .any(|t| t.contains(['\'', '\n', '\r']))
        {
            return Err(Error::Invalid);
        }
        // liblsl's discovery drops a text of only whitespace, so a name of spaces reads as an empty one and
        // the stream is unusable; a type or source id may be empty but not blank.
        let blank = |t: &str| !t.is_empty() && t.trim().is_empty();
        if d.name.trim().is_empty() || blank(d.stream_type) || blank(d.source_id) {
            return Err(Error::Invalid);
        }
        // An acquisition key becomes an XML element name, which liblsl appends without checking: a space or
        // a delimiter in it gives a header no inlet can read. A letter or underscore, then letters, digits,
        // underscores, hyphens or dots.
        let element = |k: &str| {
            let mut chars = k.chars();
            matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        };
        if d.acquisition.iter().any(|(k, _)| !element(k)) {
            return Err(Error::Invalid);
        }
        let (name, ty, source) = (c(d.name)?, c(d.stream_type)?, c(d.source_id)?);
        let _creating = CREATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        unsafe {
            let info = lsl_create_streaminfo(
                name.as_ptr(),
                ty.as_ptr(),
                d.channels.len() as c_int,
                d.nominal_rate,
                CFT_FLOAT32,
                source.as_ptr(),
            );
            if info.is_null() {
                return Err(Error::Create);
            }
            let filled = fill(info, d);
            let raw = if filled.is_ok() {
                // chunk 0: each push goes out on its own; buffer 360 s, liblsl's default.
                lsl_create_outlet(info, 0, 360)
            } else {
                ptr::null_mut()
            };
            // The outlet keeps its own copy of the info.
            lsl_destroy_streaminfo(info);
            filled?;
            if raw.is_null() {
                return Err(Error::Create);
            }
            Ok(Outlet {
                raw,
                channels: d.channels.len(),
            })
        }
    }

    /// Pushes one sample, stamped `timestamp` on liblsl's clock ([`local_clock`]), or `0.0` for
    /// "now". A timestamp that is not finite, or is -1 (liblsl's reserved "deduced" mark), is
    /// [`Error::Timestamp`].
    pub fn push(&self, sample: &[f32], timestamp: f64) -> Result<(), Error> {
        if !timestamp.is_finite() || timestamp == LSL_DEDUCED_TIMESTAMP {
            return Err(Error::Timestamp);
        }
        if sample.len() != self.channels {
            return Err(Error::Length {
                expected: self.channels,
                got: sample.len(),
            });
        }
        match unsafe { lsl_push_sample_ftp(self.raw, sample.as_ptr(), timestamp, 1) } {
            0 => Ok(()),
            e => Err(Error::Push(e)),
        }
    }

    /// Whether any inlet is connected to this stream.
    pub fn has_consumers(&self) -> bool {
        unsafe { lsl_have_consumers(self.raw) != 0 }
    }

    pub fn channel_count(&self) -> usize {
        self.channels
    }
}

impl Drop for Outlet {
    fn drop(&mut self) {
        unsafe { lsl_destroy_outlet(self.raw) }
    }
}

unsafe fn fill(info: StreamInfo, d: &Description) -> Result<(), Error> {
    let desc = lsl_get_desc(info);
    let channels = lsl_append_child(desc, c("channels")?.as_ptr());
    for (label, unit, ty) in d.channels {
        let ch = lsl_append_child(channels, c("channel")?.as_ptr());
        lsl_append_child_value(ch, c("label")?.as_ptr(), c(label)?.as_ptr());
        if !unit.is_empty() {
            lsl_append_child_value(ch, c("unit")?.as_ptr(), c(unit)?.as_ptr());
        }
        if !ty.is_empty() {
            lsl_append_child_value(ch, c("type")?.as_ptr(), c(ty)?.as_ptr());
        }
    }
    if !d.acquisition.is_empty() {
        let acq = lsl_append_child(desc, c("acquisition")?.as_ptr());
        for (k, v) in d.acquisition {
            lsl_append_child_value(acq, c(k)?.as_ptr(), c(v)?.as_ptr());
        }
    }
    Ok(())
}

/// liblsl's clock, in seconds: what a pushed timestamp is on. A host reads it as a sample arrives and
/// gives that as the arrival time to the core's `StreamClock::stamp`, with the sample's device time;
/// the stamp is then on this clock, and is pushed as it is, however long the sample waits.
pub fn local_clock() -> f64 {
    unsafe { lsl_local_clock() }
}

/// liblsl's version, `major * 100 + minor` (1.17 is 117).
pub fn library_version() -> i32 {
    unsafe { lsl_library_version() }
}
