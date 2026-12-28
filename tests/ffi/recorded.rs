//! The recorded sensor's C ABI (ABI 25), called as a C host would: every action drained after each
//! call, each SEND reported sent, a write made while a reply was on its way answered by reporting
//! that reply sent; the codes the header gives are the library's; and every function the header
//! declares for it is the library's.

use std::ffi::{CStr, CString};
use std::fs;

use shimmer_host_core::ffi::*;

fn header() -> String {
    fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap()
}

/// A trace by its name, from whichever family's folder of `conformance/traces` holds it.
fn trace(name: &str) -> CString {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let path = fs::read_dir(&root)
        .unwrap()
        .map(|family| family.unwrap().path().join(format!("{name}.trace")))
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("no trace {name} in conformance/traces"));
    CString::new(fs::read_to_string(path).unwrap()).unwrap()
}

/// What a host does with every action: the bytes sent, each reported sent; the losses.
#[derive(Default, Debug)]
struct Drained {
    sent: Vec<u8>,
    lost: Vec<String>,
    kinds: Vec<i32>,
    statuses: Vec<i32>,
}

fn drain(r: *mut ShimmerRecordedSensor) -> Drained {
    let mut d = Drained::default();
    loop {
        let kind = shimmer_host_core_recorded_next_action(r);
        if kind == SHIMMER_RECORDED_ACTION_NONE {
            return d;
        }
        d.kinds.push(kind);
        match kind {
            SHIMMER_RECORDED_ACTION_SEND => {
                let mut len = 0u32;
                let p = unsafe { shimmer_host_core_recorded_action_bytes(r, &mut len) };
                d.sent.extend_from_slice(unsafe { std::slice::from_raw_parts(p, len as usize) });
                assert!(shimmer_host_core_recorded_action_after_ms(r) >= 2);
                assert_eq!(shimmer_host_core_recorded_sent(r, shimmer_host_core_recorded_action_id(r)), SHIMMER_OK);
            }
            SHIMMER_RECORDED_ACTION_LOST | SHIMMER_RECORDED_ACTION_DROP_AFTER => {
                let t = shimmer_host_core_recorded_action_text(r);
                d.lost.push(unsafe { CStr::from_ptr(t) }.to_string_lossy().into_owned());
            }
            SHIMMER_RECORDED_ACTION_UPDATE_STATUS => d.statuses.push(shimmer_host_core_recorded_action_status(r)),
            _ => {}
        }
    }
}

fn write(r: *mut ShimmerRecordedSensor, bytes: &[u8]) -> Drained {
    assert_eq!(unsafe { shimmer_host_core_recorded_write(r, bytes.as_ptr(), bytes.len() as u32, 1000) }, SHIMMER_OK);
    drain(r)
}

#[test]
fn a_host_drives_the_recorded_sensor_through_the_abi() {
    let r = shimmer_host_core_recorded_new();
    assert_eq!(shimmer_host_core_recorded_answers(r), 0);
    let session = trace("shimmer3r_session");
    assert_eq!(unsafe { shimmer_host_core_recorded_add_trace(r, session.as_ptr()) }, SHIMMER_OK);
    let not_a_trace = CString::new("hello").unwrap();
    assert_eq!(unsafe { shimmer_host_core_recorded_add_trace(r, not_a_trace.as_ptr()) }, SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_recorded_answers(r), SHIMMER_RECORDED_LOGANDSTREAM);

    // No link yet: refused.
    assert_eq!(unsafe { shimmer_host_core_recorded_write(r, [0x3F].as_ptr(), 1, 0) }, SHIMMER_ERROR_REFUSED);
    assert_eq!(shimmer_host_core_recorded_open(r, 0), SHIMMER_OK);
    assert_eq!(shimmer_host_core_recorded_is_open(r), 1);
    assert_eq!(write(r, &[0x3F]).sent, vec![0xFF, 0x25, 0x0A]);
    assert_eq!(write(r, &[0x8B, 0x02]).sent, vec![0xFF, 0xF4, 0x65]);

    // The hooks.
    let hold = unsafe { shimmer_host_core_recorded_hold(r, [0x72].as_ptr(), 1) };
    assert!(hold > 0);
    assert!(write(r, &[0x72]).sent.is_empty());
    assert_eq!(shimmer_host_core_recorded_held(r, hold), 1);
    assert_eq!(shimmer_host_core_recorded_release(r, hold, 1000), SHIMMER_OK);
    let status = drain(r).sent;
    assert_eq!(&status[..3], &[0xFF, 0x8A, 0x71]);
    let nack = [0xFE];
    assert_eq!(
        unsafe { shimmer_host_core_recorded_fail_next(r, [0x92].as_ptr(), 1, nack.as_ptr(), 1) },
        SHIMMER_OK
    );
    assert_eq!(write(r, &[0x92]).sent.len(), 3, "a NACK and a two-byte checksum");
    let push = [0x8A, 0x71, 0x25, 0x00];
    assert_eq!(unsafe { shimmer_host_core_recorded_push(r, push.as_ptr(), 4, 1000) }, SHIMMER_OK);
    assert_eq!(drain(r).sent.len(), 6);

    // Dropped, with a reason.
    let reason = CString::new("out of range").unwrap();
    assert_eq!(unsafe { shimmer_host_core_recorded_drop(r, reason.as_ptr()) }, SHIMMER_OK);
    let d = drain(r);
    assert_eq!(d.kinds, vec![SHIMMER_RECORDED_ACTION_CANCEL, SHIMMER_RECORDED_ACTION_LOST]);
    assert_eq!(d.lost, vec!["out of range".to_string()]);
    assert_eq!(shimmer_host_core_recorded_is_open(r), 0);
    unsafe { shimmer_host_core_recorded_free(r) };
}

/// The next action, which must be a SEND: its id, delay and bytes.
fn next_send(r: *mut ShimmerRecordedSensor) -> (u32, u64, Vec<u8>) {
    assert_eq!(shimmer_host_core_recorded_next_action(r), SHIMMER_RECORDED_ACTION_SEND);
    let mut len = 0u32;
    let p = unsafe { shimmer_host_core_recorded_action_bytes(r, &mut len) };
    let bytes = unsafe { std::slice::from_raw_parts(p, len as usize) }.to_vec();
    (shimmer_host_core_recorded_action_id(r), shimmer_host_core_recorded_action_after_ms(r), bytes)
}

#[test]
fn a_write_made_while_a_reply_is_on_its_way_is_answered_by_reporting_that_reply_sent() {
    let r = shimmer_host_core_recorded_new();
    let session = trace("shimmer3r_session");
    assert_eq!(unsafe { shimmer_host_core_recorded_add_trace(r, session.as_ptr()) }, SHIMMER_OK);
    assert_eq!(shimmer_host_core_recorded_open(r, 0), SHIMMER_OK);
    assert_eq!(unsafe { shimmer_host_core_recorded_write(r, [0x3F].as_ptr(), 1, 1000) }, SHIMMER_OK);
    let (id, after_ms, bytes) = next_send(r);
    assert_eq!((after_ms, bytes), (31, vec![0xFF, 0x25, 0x0A]));
    assert_eq!(shimmer_host_core_recorded_next_action(r), SHIMMER_RECORDED_ACTION_NONE);
    // GET_FW_VERSION before GET_SHIMMER_VERSION's reply is delivered: nothing yet.
    assert_eq!(unsafe { shimmer_host_core_recorded_write(r, [0x2E].as_ptr(), 1, 1001) }, SHIMMER_OK);
    assert_eq!(shimmer_host_core_recorded_next_action(r), SHIMMER_RECORDED_ACTION_NONE);
    // Its answer comes from reporting that reply sent.
    assert_eq!(shimmer_host_core_recorded_sent(r, id), SHIMMER_OK);
    let (_, after_ms, bytes) = next_send(r);
    assert_eq!((after_ms, bytes[..2].to_vec()), (18, vec![0xFF, 0x2F]));
    assert_eq!(shimmer_host_core_recorded_next_action(r), SHIMMER_RECORDED_ACTION_NONE);
    unsafe { shimmer_host_core_recorded_free(r) };
}

#[test]
fn the_update_channel_through_the_abi() {
    let r = shimmer_host_core_recorded_new();
    let session = trace("shimmer3r_session");
    unsafe { shimmer_host_core_recorded_add_trace(r, session.as_ptr()) };
    assert_eq!(shimmer_host_core_recorded_set_option(r, SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY, 1), SHIMMER_OK);
    assert_eq!(shimmer_host_core_recorded_set_option(r, 99, 1), SHIMMER_ERROR_ARGUMENT);
    shimmer_host_core_recorded_open(r, 0);
    assert_eq!(shimmer_host_core_recorded_update_open(r, 0), SHIMMER_OK);
    assert_eq!(drain(r).kinds, vec![SHIMMER_RECORDED_ACTION_UPDATE_OPENED]);
    let verify = [3, 0, 0, 0, 0];
    unsafe { shimmer_host_core_recorded_update_write(r, 0, verify.as_ptr(), 5, 0) };
    let d = drain(r);
    assert_eq!(d.kinds, vec![SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN, SHIMMER_RECORDED_ACTION_UPDATE_STATUS]);
    assert_eq!(d.statuses, vec![3]);
    assert_eq!(shimmer_host_core_recorded_update_close(r), SHIMMER_OK);
    unsafe { shimmer_host_core_recorded_free(r) };
}

/// Every code the header gives the recorded sensor is the library's.
#[test]
fn the_header_gives_the_recorded_sensor_codes_the_library_uses() {
    let header = header();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {name}"));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    let codes = [
        (
            "SHIMMER_RECORDED_LOGANDSTREAM",
            SHIMMER_RECORDED_LOGANDSTREAM,
        ),
        ("SHIMMER_RECORDED_DOCK", SHIMMER_RECORDED_DOCK),
        ("SHIMMER_RECORDED_SMARTDOCK", SHIMMER_RECORDED_SMARTDOCK),
        ("SHIMMER_RECORDED_VERISENSE", SHIMMER_RECORDED_VERISENSE),
        ("SHIMMER_RECORDED_ACTION_NONE", SHIMMER_RECORDED_ACTION_NONE),
        ("SHIMMER_RECORDED_ACTION_SEND", SHIMMER_RECORDED_ACTION_SEND),
        (
            "SHIMMER_RECORDED_ACTION_CANCEL",
            SHIMMER_RECORDED_ACTION_CANCEL,
        ),
        ("SHIMMER_RECORDED_ACTION_LOST", SHIMMER_RECORDED_ACTION_LOST),
        (
            "SHIMMER_RECORDED_ACTION_DROP_AFTER",
            SHIMMER_RECORDED_ACTION_DROP_AFTER,
        ),
        (
            "SHIMMER_RECORDED_ACTION_UPDATE_OPENED",
            SHIMMER_RECORDED_ACTION_UPDATE_OPENED,
        ),
        (
            "SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN",
            SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN,
        ),
        (
            "SHIMMER_RECORDED_ACTION_UPDATE_STATUS",
            SHIMMER_RECORDED_ACTION_UPDATE_STATUS,
        ),
        (
            "SHIMMER_RECORDED_MIN_REPLY_MS",
            SHIMMER_RECORDED_MIN_REPLY_MS,
        ),
        (
            "SHIMMER_RECORDED_UPDATE_STALL_ABOVE",
            SHIMMER_RECORDED_UPDATE_STALL_ABOVE,
        ),
        (
            "SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS",
            SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS,
        ),
        (
            "SHIMMER_RECORDED_UPDATE_LATE_RESTART",
            SHIMMER_RECORDED_UPDATE_LATE_RESTART,
        ),
        (
            "SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY",
            SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY,
        ),
    ];
    for (name, value) in codes {
        assert_eq!(defined(name), value, "{name}");
    }
    assert_eq!(defined("SHIMMER_HOST_CORE_ABI_VERSION") as u32, ABI_VERSION);
}

/// The header declares the recorded sensor's calls the library exports, and no others: each name
/// the header declares is one in `src/ffi/recorded.rs`, and each exported there is declared.
#[test]
fn the_header_declares_every_recorded_sensor_call() {
    let header = header();
    let source = fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ffi/recorded.rs")).unwrap();
    let names = |text: &str, after: &str| -> Vec<String> {
        let mut out: Vec<String> = text
            .split(after)
            .skip(1)
            .filter_map(|rest| rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).next())
            .map(|n| format!("shimmer_host_core_recorded_{n}"))
            .collect();
        out.sort();
        out.dedup();
        out
    };
    let declared = names(&header, "shimmer_host_core_recorded_");
    let exported = names(&source, "fn shimmer_host_core_recorded_");
    assert_eq!(declared, exported);
    assert_eq!(exported.len(), 27);
}

/// the header declares the LSL stream's calls the library exports, and no others.
#[test]
fn the_header_declares_every_lsl_call() {
    let header = header();
    // The clock, the description's accessors and the outlet are common; the describe call is the
    // LogAndStream family's.
    let source = ["src/ffi/common/lsl.rs", "src/ffi/logandstream/lsl.rs"]
        .iter()
        .map(|f| {
            fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap()
        })
        .collect::<String>();
    let names = |text: &str, after: &str| -> Vec<String> {
        let mut out: Vec<String> = text
            .split(after)
            .skip(1)
            .filter_map(|rest| {
                rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
            })
            .filter(|n| {
                n.starts_with("stream_") || n.starts_with("lsl_") || *n == "logandstream_stream_describe"
            })
            .map(|n| format!("shimmer_host_core_{n}"))
            .collect();
        out.sort();
        out.dedup();
        out
    };
    let declared = names(&header, "shimmer_host_core_");
    let exported = names(&source, "fn shimmer_host_core_");
    assert!(!exported.is_empty());
    assert_eq!(declared, exported);
}
