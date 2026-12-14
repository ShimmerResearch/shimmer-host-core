//! A NeuroLynQ node's files' C ABI (ABI 42), called as a C host would: a GQ-format file checked and
//! its node records read in columns, a download planned and each file verified, and the state a
//! download refuses; the codes the header gives are the library's; and every function the header
//! declares for them is the library's.

#[path = "common/node_file.rs"]
mod node_file;

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::ptr;

use node_file::NodeFile;
use shimmer_host_core::ffi::*;
use shimmer_host_core::neurolynq::gq_file::check_gq_file;

fn header() -> String {
    fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap()
}

fn text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string())
    }
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn gq() -> Vec<u8> {
    fs::read(format!(
        "{}/tests/data/neurolynq/gq_sr56_test003_000.bin",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn check(data: &[u8], record_bytes: u32, mac: Option<&str>) -> *mut ShimmerNeuroLynqGqFile {
    let mac = mac.map(c);
    let f = unsafe {
        shimmer_host_core_neurolynq_gq_file_check(
            data.as_ptr(),
            data.len() as u32,
            record_bytes,
            mac.as_ref().map_or(ptr::null(), |m| m.as_ptr()),
        )
    };
    assert!(!f.is_null());
    f
}

/// The file's fields, by key: a number, or NaN for the text field.
fn field(f: *mut ShimmerNeuroLynqGqFile, key: &str) -> Option<f64> {
    (0..shimmer_host_core_neurolynq_gq_file_field_count(f))
        .find(|&i| {
            text(shimmer_host_core_neurolynq_gq_file_field_key(f, i)).as_deref() == Some(key)
        })
        .map(|i| shimmer_host_core_neurolynq_gq_file_field_number(f, i))
}

fn problems(f: *mut ShimmerNeuroLynqGqFile) -> Vec<String> {
    (0..shimmer_host_core_neurolynq_gq_file_problem_count(f))
        .map(|i| text(shimmer_host_core_neurolynq_gq_file_problem(f, i)).unwrap())
        .collect()
}

fn column(f: *mut ShimmerNeuroLynqGqFile, column: i32) -> Option<Vec<f64>> {
    let mut count = 99u32;
    let p = unsafe { shimmer_host_core_neurolynq_gq_file_records(f, column, &mut count) };
    if p.is_null() {
        assert_eq!(count, 0);
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(p, count as usize) }.to_vec())
    }
}

#[test]
fn a_real_gq_file_checks_through_the_c_abi_as_the_library_checks_it() {
    let data = gq();
    let f = check(&data, 13, Some("AABBCCDD0196"));
    assert_eq!(text(shimmer_host_core_neurolynq_gq_file_refusal(f)), None);
    assert_eq!(problems(f), Vec::<String>::new());
    for (key, value) in [
        ("period_ticks", 128.0),
        ("rate_hz", 256.0),
        ("sensors", f64::from(0x4014)),
        ("time_sync", 1.0),
        ("hardware_id", 57.0),
        ("firmware_major", 1.0),
        ("config_time", 1_537_865_364.0),
        ("session_number", 1.0),
        ("initial_timestamp", f64::from(0x06a9_8e70)),
        ("is_node_file", 0.0),
        ("record_bytes", 13.0),
        ("records_per_block", 38.0),
        ("block_bytes", 503.0),
        ("blocks", 2023.0),
        ("records", 76_874.0),
        ("synced_blocks", 10.0),
        ("wraps", 1.0),
        ("first_timestamp", f64::from(0xa9_8ee9)),
        ("min_spacing_ticks", 127.0),
        ("max_spacing_ticks", 132.0),
    ] {
        assert_eq!(field(f, key), Some(value), "{key}");
    }
    // The MAC is the one text field.
    let mac = (0..shimmer_host_core_neurolynq_gq_file_field_count(f))
        .find(|&i| {
            text(shimmer_host_core_neurolynq_gq_file_field_key(f, i)).as_deref() == Some("mac")
        })
        .unwrap();
    assert!(shimmer_host_core_neurolynq_gq_file_field_number(f, mac).is_nan());
    assert_eq!(
        text(shimmer_host_core_neurolynq_gq_file_field_text(f, mac)).as_deref(),
        Some("aabbccdd0196")
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_gq_file_field_text(f, 0)),
        None
    );
    // A GQ's own file has no node records.
    assert_eq!(shimmer_host_core_neurolynq_gq_file_record_count(f), 0);
    assert_eq!(column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP), None);
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };
}

#[test]
fn a_file_without_a_record_size_leaves_its_layout_out_and_says_so() {
    let data = gq();
    let f = check(&data, 0, None);
    assert_eq!(field(f, "record_bytes"), None);
    assert_eq!(field(f, "first_timestamp"), None);
    assert_eq!(field(f, "blocks"), Some(0.0));
    assert_eq!(
        problems(f),
        ["no record size for hardware 57, firmware 9: pass one"]
    );
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };

    let f = check(&data, 13, Some(""));
    assert_eq!(problems(f), Vec::<String>::new());
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };
    let f = check(&data, 13, Some("000666abcdef"));
    assert_eq!(
        problems(f),
        ["the header's MAC is AABBCCDD0196, the device's 000666ABCDEF"]
    );
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };
}

#[test]
fn a_nodes_records_come_out_in_columns() {
    let data = NodeFile::new(68, 2).mask(0b101).sync(true).start(5).build();
    let f = check(&data, 0, None);
    assert_eq!(problems(f), Vec::<String>::new());
    assert_eq!(field(f, "ppg_channels"), Some(2.0));
    assert_eq!(shimmer_host_core_neurolynq_gq_file_record_count(f), 82);
    let records = shimmer_host_core::neurolynq::gq_file::node_records(
        &data,
        &check_gq_file(&data, None, None).unwrap(),
    )
    .unwrap();
    let ts = column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP).unwrap();
    let gsr = column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_GSR).unwrap();
    let hr = column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE).unwrap();
    let green = column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_PPG).unwrap();
    let red = column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_PPG + 1).unwrap();
    assert_eq!(column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_PPG + 2), None);
    assert_eq!(column(f, -1), None);
    for (i, r) in records.iter().enumerate() {
        assert_eq!(ts[i], f64::from(r.timestamp));
        assert_eq!(gsr[i], f64::from(r.gsr));
        assert_eq!(hr[i], f64::from(r.heart_rate.unwrap()));
        assert_eq!(green[i], f64::from(r.ppg[0]));
        assert_eq!(red[i], f64::from(r.ppg[1]));
    }
    assert_eq!(
        (ts[1], gsr[1], green[1], red[1], hr[1]),
        (133.0, 16385.0, 65537.0, 65538.0, 70.0)
    );
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };

    let sr61 = NodeFile::new(61, 1).build();
    let f = check(&sr61, 0, None);
    assert_eq!(shimmer_host_core_neurolynq_gq_file_record_count(f), 102);
    assert!(column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE)
        .unwrap()
        .iter()
        .all(|v| v.is_nan()));
    assert_eq!(column(f, SHIMMER_NEUROLYNQ_GQ_RECORD_PPG), None);
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };
}

#[test]
fn a_file_that_cannot_be_checked_gives_a_handle_that_says_why() {
    let data = NodeFile::new(61, 1).build();
    let f = check(&data[..255], 0, None);
    assert_eq!(
        text(shimmer_host_core_neurolynq_gq_file_refusal(f)).as_deref(),
        Some("GQ file: 255 bytes, shorter than its header")
    );
    assert_eq!(shimmer_host_core_neurolynq_gq_file_field_count(f), 0);
    assert_eq!(shimmer_host_core_neurolynq_gq_file_problem_count(f), 0);
    assert_eq!(
        text(shimmer_host_core_neurolynq_gq_file_field_key(f, 0)),
        None
    );
    assert!(shimmer_host_core_neurolynq_gq_file_field_number(f, 0).is_nan());
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };

    let f = check(&data, 600, None);
    assert!(text(shimmer_host_core_neurolynq_gq_file_refusal(f))
        .unwrap()
        .contains("does not fit"));
    unsafe { shimmer_host_core_neurolynq_gq_file_free(f) };

    assert!(
        unsafe { shimmer_host_core_neurolynq_gq_file_check(ptr::null(), 4, 0, ptr::null()) }
            .is_null()
    );
    let empty =
        unsafe { shimmer_host_core_neurolynq_gq_file_check(ptr::null(), 0, 0, ptr::null()) };
    assert!(text(shimmer_host_core_neurolynq_gq_file_refusal(empty)).is_some());
    unsafe { shimmer_host_core_neurolynq_gq_file_free(empty) };
    // A null handle gives nothing, and freeing it is ignored.
    assert_eq!(
        shimmer_host_core_neurolynq_gq_file_record_count(ptr::null_mut()),
        0
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_gq_file_refusal(ptr::null_mut())),
        None
    );
    unsafe { shimmer_host_core_neurolynq_gq_file_free(ptr::null_mut()) };
}

fn add_session(
    p: *mut ShimmerNeuroLynqNodeBackupPlan,
    handle: u32,
    db: u32,
    trial: &str,
    folder: &str,
) -> i32 {
    let (trial, folder) = (c(trial), c(folder));
    unsafe {
        shimmer_host_core_neurolynq_node_backup_plan_add_session(
            p,
            handle,
            db,
            trial.as_ptr(),
            folder.as_ptr(),
        )
    }
}

fn make(p: *mut ShimmerNeuroLynqNodeBackupPlan, mac: &str) -> i32 {
    let (mac, stamp) = (c(mac), c("2026-09-25_09.30.00"));
    unsafe { shimmer_host_core_neurolynq_node_backup_plan_make(p, mac.as_ptr(), stamp.as_ptr()) }
}

fn verify(
    p: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
    data: &[u8],
    mac: &str,
) -> Option<String> {
    let mac = c(mac);
    text(unsafe {
        shimmer_host_core_neurolynq_node_backup_plan_verify(
            p,
            i,
            data.as_ptr(),
            data.len() as u32,
            mac.as_ptr(),
        )
    })
}

#[test]
fn a_download_is_planned_and_verified_through_the_c_abi() {
    let p = shimmer_host_core_neurolynq_node_backup_plan_new();
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_add_file(p, 0, 1),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        add_session(p, 2, 4, "trial1_1727000000", "Shimmer_ABCD-002"),
        SHIMMER_OK
    );
    assert_eq!(
        add_session(p, 3, 5, "trial1_1727000000", "Shimmer_ABCD-003"),
        SHIMMER_OK
    );
    let file = NodeFile::new(68, 3).build();
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_add_file(p, 0, file.len() as u32),
        SHIMMER_OK
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_add_file(p, 1, 100),
        SHIMMER_OK
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_mac(p)),
        None
    );
    assert_eq!(
        verify(p, 0, &file, "000666abcdef").as_deref(),
        Some("no plan has been made")
    );

    assert_eq!(make(p, "00:06:66:AB:CD:EF"), SHIMMER_OK);
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_refusal(p)),
        None
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_mac(p)).as_deref(),
        Some("000666abcdef")
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_stamp(p)).as_deref(),
        Some("2026-09-25_09.30.00")
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_count(p),
        2
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_bytes(p),
        file.len() as u64 + 100
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_file_path(p, 1)).as_deref(),
        Some("2026-09-25_09.30.00/000666abcdef/data/trial1_1727000000/Shimmer_ABCD-003/001")
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_session(p, 1),
        1
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_handle(p, 1),
        3
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_number(p, 1),
        1
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_size(p, 1),
        100
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_size(p, 2),
        -1
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_file_path(p, 2)),
        None
    );

    // The node's file of session 5, from this device: published.
    assert_eq!(verify(p, 0, &file, "000666ABCDEF"), None);
    let other = NodeFile::new(68, 3).session_number(6).build();
    assert_eq!(
        verify(p, 0, &other, "000666ABCDEF").as_deref(),
        Some("data/trial1_1727000000/Shimmer_ABCD-003/000: the header's session number is 6, the listing's 5")
    );
    assert_eq!(
        verify(p, 7, &file, "000666ABCDEF").as_deref(),
        Some("the plan has no file 7")
    );

    // A session added after discards the plan.
    assert_eq!(add_session(p, 4, 6, "..", "Shimmer_ABCD-004"), SHIMMER_OK);
    assert_eq!(
        shimmer_host_core_neurolynq_node_backup_plan_file_count(p),
        0
    );
    assert_eq!(make(p, "000666abcdef"), SHIMMER_ERROR_REFUSED);
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_refusal(p)).as_deref(),
        Some("the node named a trial folder \"..\", not a folder name")
    );
    unsafe { shimmer_host_core_neurolynq_node_backup_plan_free(p) };

    let p = shimmer_host_core_neurolynq_node_backup_plan_new();
    assert_eq!(make(p, "0006"), SHIMMER_ERROR_REFUSED);
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_backup_plan_refusal(p)).as_deref(),
        Some("\"0006\" is not a MAC a Backup folder can be named by")
    );
    assert_eq!(
        add_session(p, 0x1_0000, 1, "t_1", "s-001"),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe {
            shimmer_host_core_neurolynq_node_backup_plan_add_session(
                p,
                1,
                1,
                ptr::null(),
                ptr::null(),
            )
        },
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_node_backup_plan_make(p, ptr::null(), ptr::null()) },
        SHIMMER_ERROR_ARGUMENT
    );
    unsafe { shimmer_host_core_neurolynq_node_backup_plan_free(p) };
    unsafe { shimmer_host_core_neurolynq_node_backup_plan_free(ptr::null_mut()) };
    assert_eq!(
        make(ptr::null_mut(), "000666abcdef"),
        SHIMMER_ERROR_ARGUMENT
    );
}

#[test]
fn the_state_a_download_refuses_is_the_librarys() {
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_storage_refusal(2, 0x04)),
        None
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_storage_refusal(0, 0)),
        None
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_storage_refusal(3, 1)).as_deref(),
        Some("the node is logging")
    );
    assert_eq!(
        text(shimmer_host_core_neurolynq_node_storage_refusal(5, 0)).as_deref(),
        Some("the node's storage is in state 5")
    );
    assert!(
        text(shimmer_host_core_neurolynq_node_storage_refusal(0, 0x10))
            .unwrap()
            .starts_with("the node has lost")
    );
    // The same text each time, lasting as long as the library.
    assert_eq!(
        shimmer_host_core_neurolynq_node_storage_refusal(3, 0),
        shimmer_host_core_neurolynq_node_storage_refusal(3, 0)
    );
    // A state or flags no INFO gives is refused, never null: null lets the download go.
    for (state, flags) in [(256, 0), (0, 256), (u32::MAX, u32::MAX)] {
        assert_eq!(
            text(shimmer_host_core_neurolynq_node_storage_refusal(
                state, flags
            ))
            .as_deref(),
            Some("not checked: a state or flags over 0xFF is not one a node's INFO gives"),
            "state {state}, flags {flags}"
        );
    }
}

/// A file that could not be checked is never one that may be published: null is that answer
/// alone, and every error has a text of its own.
#[test]
fn a_file_that_could_not_be_checked_is_not_published() {
    let file = NodeFile::new(68, 3).session_number(5).build();
    let mac = c("000666ABCDEF");
    let not_checked = |out: *const std::ffi::c_char| {
        let t = text(out);
        assert!(
            t.as_deref().is_some_and(|t| t.starts_with("not checked: ")),
            "{t:?}"
        );
    };
    unsafe {
        // A null handle.
        not_checked(shimmer_host_core_neurolynq_node_backup_plan_verify(
            ptr::null_mut(),
            0,
            file.as_ptr(),
            file.len() as u32,
            mac.as_ptr(),
        ));
    }
    let p = shimmer_host_core_neurolynq_node_backup_plan_new();
    unsafe {
        // A null pointer with a length.
        not_checked(shimmer_host_core_neurolynq_node_backup_plan_verify(
            p,
            0,
            ptr::null(),
            12,
            mac.as_ptr(),
        ));
        // A null MAC.
        not_checked(shimmer_host_core_neurolynq_node_backup_plan_verify(
            p,
            0,
            file.as_ptr(),
            file.len() as u32,
            ptr::null(),
        ));
        // A MAC that is not UTF-8.
        let bad = [0xFFu8, 0xFE, 0];
        not_checked(shimmer_host_core_neurolynq_node_backup_plan_verify(
            p,
            0,
            file.as_ptr(),
            file.len() as u32,
            bad.as_ptr().cast(),
        ));
        shimmer_host_core_neurolynq_node_backup_plan_free(p);
    }
}

/// Every code the header gives a node's files is the library's.
#[test]
fn the_header_gives_the_gq_record_columns_the_library_uses() {
    let header = header();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {name}"));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    for (name, value) in [
        (
            "SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP",
            SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP,
        ),
        (
            "SHIMMER_NEUROLYNQ_GQ_RECORD_GSR",
            SHIMMER_NEUROLYNQ_GQ_RECORD_GSR,
        ),
        (
            "SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE",
            SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE,
        ),
        (
            "SHIMMER_NEUROLYNQ_GQ_RECORD_PPG",
            SHIMMER_NEUROLYNQ_GQ_RECORD_PPG,
        ),
    ] {
        assert_eq!(defined(name), value, "{name}");
    }
}

/// The header declares the calls `src/ffi/neurolynq/files.rs` exports, and no others of theirs.
#[test]
fn the_header_declares_every_node_file_call() {
    let header = header();
    let source = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ffi/neurolynq/files.rs"),
    )
    .unwrap();
    let names = |text: &str, prefix: &str| -> Vec<String> {
        let mut out: Vec<String> = [
            "neurolynq_gq_file_",
            "neurolynq_node_backup_plan_",
            "neurolynq_node_storage_",
        ]
        .iter()
        .flat_map(|family| {
            let after = format!("{prefix}{family}");
            text.split(after.as_str())
                .skip(1)
                .filter_map(|rest| {
                    rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .next()
                })
                .map(|n| format!("shimmer_host_core_{family}{n}"))
                .collect::<Vec<_>>()
        })
        .collect();
        out.sort();
        out.dedup();
        out
    };
    let declared = names(&header, "shimmer_host_core_");
    let exported = names(&source, "fn shimmer_host_core_");
    assert_eq!(declared, exported);
    assert_eq!(exported.len(), 28);
}
