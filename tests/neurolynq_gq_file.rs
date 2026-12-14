//! The GQ-format file a NeuroLynQ node writes (`neurolynq::gq_file`): checked against a real
//! ShimmerGQ's file, against node files the node firmware's own writer produced, and against node
//! files built here from the storage spec's §3.
//!
//! `tests/data/neurolynq/gq_sr56_test003_000.bin` is `test003` from NeuroLynQ's own test resources
//! (the Java Advance API's `BinaryFiles/GQ/test003`): a ShimmerGQ (SR56, firmware 1.1.0) session of
//! five minutes at 256 Hz, as the product imported it. It is what a node's file must be
//! byte-compatible with, so it is the one input here nobody wrote to suit the checker. The
//! `node_*.bin` files and their `.csv` records are verisense-firmware's golden files
//! (`Tools/tests/nlq/golden/`, from `gen_gq_golden.c` at `a544feb`): computed by the firmware's
//! header code and GQ writer, not captured.

#[path = "common/node_file.rs"]
mod node_file;

use std::fs;

use node_file::NodeFile;
use shimmer_host_core::neurolynq::gq_file::{
    check_gq_file, gq_block_layout, node_records, GqBlockLayout, GqDaughterCard, GqFileHeader,
    GqFirmwareVersion, NodeRecord, DERIVED_ECG_TO_HR, FW_ID, HEADER_BYTES, HW_ID_GQ_802154_NR,
};

fn data(name: &str) -> Vec<u8> {
    fs::read(format!(
        "{}/tests/data/neurolynq/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    ))
    .unwrap()
}

fn gq() -> Vec<u8> {
    data("gq_sr56_test003_000.bin")
}

// --- A real GQ file -----------------------------------------------------------------------------

#[test]
fn a_real_gq_file_has_the_header_the_product_wrote() {
    let h = GqFileHeader::parse(&gq()).unwrap();
    assert_eq!(h.period_ticks, 128);
    assert_eq!(h.rate_hz, 256.0);
    assert_eq!(h.sensors, 0x00_4014);
    assert_eq!(h.gsr_range, 4);
    assert_eq!(h.ppg_mask, 0xFF);
    assert!(h.time_sync);
    assert_eq!(h.mac, "aabbccdd0196");
    assert_eq!(h.hardware_id, HW_ID_GQ_802154_NR);
    assert_eq!(h.firmware_id, FW_ID);
    assert_eq!(
        h.firmware_version,
        GqFirmwareVersion {
            major: 1,
            minor: 1,
            internal: 0
        }
    );
    assert_eq!(h.derived_channels, DERIVED_ECG_TO_HR);
    // The trial folder is named for the same number.
    assert_eq!(h.config_time, 1_537_865_364);
    assert_eq!(
        h.daughter_card,
        GqDaughterCard {
            id: 57,
            revision: 2,
            special: 0
        }
    );
    assert_eq!(h.session_number, 1);
    assert_eq!(h.initial_timestamp, 0x06a9_8e70);
    assert!(!h.is_node_file());
    assert_eq!(h.node_record_bytes(), None);
}

#[test]
fn a_real_gq_file_checks_clean_at_13_byte_records() {
    let c = check_gq_file(&gq(), Some(13), Some("AABBCCDD0196")).unwrap();
    assert_eq!(c.problems, Vec::<String>::new());
    assert_eq!(
        c.layout,
        Some(GqBlockLayout {
            record_bytes: 13,
            sync_bytes: 9,
            records_per_block: 38,
            block_bytes: 503,
        })
    );
    assert_eq!(c.blocks, 2023);
    assert_eq!(c.records, 76_874);
    assert_eq!(c.synced_blocks, 10);
    assert_eq!(c.wraps, 1);
    assert_eq!(c.first_timestamp, Some(0xa9_8ee9));
    // A GQ stamps its file 121 ticks before the first record (storage spec §3.1).
    assert_eq!(
        u64::from(c.first_timestamp.unwrap()) - c.header.initial_timestamp % 0x100_0000,
        121
    );
    assert_eq!(
        (c.min_spacing_ticks, c.max_spacing_ticks),
        (Some(127), Some(132))
    );
}

#[test]
fn a_real_gq_file_needs_the_record_size_its_header_does_not_give() {
    let c = check_gq_file(&gq(), None, None).unwrap();
    assert_eq!(c.layout, None);
    assert_eq!(
        c.problems,
        ["no record size for hardware 57, firmware 9: pass one"]
    );
}

#[test]
fn a_real_gq_file_cut_mid_block_or_from_another_device_is_refused() {
    let file = gq();
    let cut = check_gq_file(&file[..file.len() - 100], Some(13), None).unwrap();
    assert_eq!(cut.problems, ["403 bytes past the last whole block of 503"]);
    let other = check_gq_file(&file, Some(13), Some("000666abcdef")).unwrap();
    assert_eq!(
        other.problems,
        ["the header's MAC is AABBCCDD0196, the device's 000666ABCDEF"]
    );
}

#[test]
fn a_real_gq_file_has_no_node_records() {
    let file = gq();
    let c = check_gq_file(&file, Some(13), None).unwrap();
    assert!(node_records(&file, &c).is_err());
}

// --- Node files built from the spec -------------------------------------------------------------

#[test]
fn node_files_are_cut_into_blocks_as_the_spec_says() {
    // hw, mask, sync: S, N, block (storage spec §3.3)
    let cases: [(u8, u8, bool, usize, usize, usize); 6] = [
        (61, 0, true, 5, 100, 509),
        (68, 0b001, true, 9, 55, 504),
        (68, 0b011, true, 12, 41, 501),
        (68, 0b111, true, 15, 33, 504),
        (61, 0, false, 5, 102, 510),
        (68, 0b101, false, 12, 42, 504),
    ];
    for (hw, mask, sync, s, n, block) in cases {
        let file = NodeFile::new(hw, 3).mask(mask).sync(sync).build();
        let c = check_gq_file(&file, None, Some("000666abcdef")).unwrap();
        let case = format!("SR{} mask {} sync {}", hw, mask, sync);
        assert_eq!(c.problems, Vec::<String>::new(), "{}", case);
        assert_eq!(c.header.node_record_bytes(), Some(s), "{}", case);
        assert_eq!(
            c.layout,
            Some(GqBlockLayout {
                record_bytes: s,
                sync_bytes: if sync { 9 } else { 0 },
                records_per_block: n,
                block_bytes: block,
            }),
            "{}",
            case
        );
        assert_eq!(c.records, 3 * n, "{}", case);
        assert_eq!(c.synced_blocks, usize::from(sync), "{}", case);
    }
}

#[test]
fn a_node_record_decodes_as_it_is_stored() {
    let file = NodeFile::new(68, 2).mask(0b101).sync(true).start(5).build();
    let c = check_gq_file(&file, None, None).unwrap();
    let records = node_records(&file, &c).unwrap();
    assert_eq!(records.len(), 2 * 41);
    assert_eq!(
        records[1],
        NodeRecord {
            timestamp: 5 + 128,
            gsr: 0x4001,
            ppg: vec![0x01_0001, 0x01_0002],
            heart_rate: Some(70),
        }
    );
    let sr61 = NodeFile::new(61, 1).build();
    let c = check_gq_file(&sr61, None, None).unwrap();
    assert_eq!(
        node_records(&sr61, &c).unwrap()[0],
        NodeRecord {
            timestamp: 1000,
            gsr: 0x4000,
            ppg: vec![],
            heart_rate: None,
        }
    );
}

#[test]
fn a_wrap_is_counted_and_passed() {
    let c = check_gq_file(&NodeFile::new(61, 2).start(0xff_ffc0).build(), None, None).unwrap();
    assert_eq!(c.problems, Vec::<String>::new());
    assert_eq!(c.wraps, 1);
}

#[test]
fn a_timestamp_that_steps_back_or_repeats_is_refused() {
    let back = NodeFile::new(61, 2)
        .spacing(|i| if i == 150 { -3 } else { 128 })
        .build();
    assert_eq!(
        check_gq_file(&back, None, None).unwrap().problems,
        ["record 151: 16777213 ticks after the one before - a step back"]
    );
    let same = NodeFile::new(61, 2)
        .spacing(|i| if i == 7 { 0 } else { 128 })
        .build();
    assert_eq!(
        check_gq_file(&same, None, None).unwrap().problems,
        ["record 8: the same timestamp as the one before"]
    );
}

/// A file whose every record is wrong names the first ten, and counts the rest in one line, so
/// that a large corrupt file does not make millions of strings.
#[test]
fn a_file_of_bad_records_names_the_first_ten_and_counts_the_rest() {
    let frozen = NodeFile::new(61, 3).spacing(|_| 0).build();
    let c = check_gq_file(&frozen, None, None).unwrap();
    assert_eq!(c.problems.len(), 11, "{:?}", c.problems);
    assert_eq!(
        c.problems[0],
        "record 1: the same timestamp as the one before"
    );
    assert_eq!(
        c.problems[9],
        "record 10: the same timestamp as the one before"
    );
    assert_eq!(
        c.problems[10],
        "and 295 more records the same or a step back"
    );
}

#[test]
fn a_node_header_that_contradicts_itself_is_refused() {
    let no_mask = NodeFile::new(68, 1).mask(0).build();
    assert!(check_gq_file(&no_mask, None, None)
        .unwrap()
        .problems
        .contains(&"PPG mask 0x0 on an SR68".to_string()));
    let mut sr61 = NodeFile::new(61, 1).build();
    sr61[15] = 0x01;
    sr61[41] = 0x80;
    assert_eq!(
        check_gq_file(&sr61, None, None).unwrap().problems,
        [
            "byte 15 is 0x1 on an SR61",
            "the heart-rate bit is set on an SR61"
        ]
    );
    let mut stranger = NodeFile::new(68, 1).build();
    stranger[5] = 0x00; // PPG undeclared
    assert_eq!(
        check_gq_file(&stranger, None, None).unwrap().problems[0],
        "sensors 0x4004 on an SR68, not 0x14004"
    );
}

#[test]
fn a_header_with_no_block_after_it_is_refused() {
    assert_eq!(
        check_gq_file(&NodeFile::new(61, 0).build(), None, None)
            .unwrap()
            .problems,
        ["no complete block"]
    );
}

#[test]
fn a_file_shorter_than_its_header_or_a_record_too_small_or_large_cannot_be_checked() {
    let file = NodeFile::new(61, 1).build();
    assert_eq!(
        check_gq_file(&file[..255], None, None).unwrap_err(),
        "GQ file: 255 bytes, shorter than its header"
    );
    assert_eq!(
        check_gq_file(&file, Some(3), None).unwrap_err(),
        "GQ file: a record of 3 bytes cannot hold a timestamp and a sample"
    );
    assert!(gq_block_layout(513, false).is_err());
    assert!(gq_block_layout(504, true).is_err());
    assert_eq!(gq_block_layout(503, true).unwrap().block_bytes, 512);
}

#[test]
fn a_sync_field_whose_sign_is_not_0_or_1_and_a_late_first_record_are_refused() {
    let mut file = NodeFile::new(61, 2).sync(true).build();
    // Block 1's sync field carries a SYNC; give it a sign of 2.
    file[HEADER_BYTES + 509] = 2;
    assert_eq!(
        check_gq_file(&file, None, None).unwrap().problems,
        ["block 1: a sync field whose sign byte is 2"]
    );
    let mut late = NodeFile::new(61, 1).build();
    // An initial timestamp a second before the first record, at 1000: 32768 ticks earlier, across
    // the 24-bit wrap.
    late[252..256].copy_from_slice(&(0x100_0000u32 + 1000 - 32_768).to_le_bytes());
    assert_eq!(
        check_gq_file(&late, None, None).unwrap().problems,
        ["the first record is 32768 ticks after the header's initial timestamp"]
    );
}

#[test]
fn a_sample_period_the_node_never_writes_is_refused() {
    let mut file = NodeFile::new(61, 1).build();
    file[0] = 31;
    file[1] = 0;
    assert!(check_gq_file(&file, None, None)
        .unwrap()
        .problems
        .contains(&"a sample period of 31 ticks".to_string()));
}

// --- The firmware's golden node files -----------------------------------------------------------

struct Golden {
    name: &'static str,
    hw: u16,
    mask: u8,
    sync: bool,
    records: usize,
    per_block: usize,
    bytes: usize,
}

const GOLDEN: [Golden; 4] = [
    Golden {
        name: "node_sr61_gsr",
        hw: 61,
        mask: 0xFF,
        sync: false,
        records: 306,
        per_block: 102,
        bytes: 5,
    },
    Golden {
        name: "node_sr68_green_sync",
        hw: 68,
        mask: 0x01,
        sync: true,
        records: 165,
        per_block: 55,
        bytes: 9,
    },
    Golden {
        name: "node_sr68_ir_red",
        hw: 68,
        mask: 0x06,
        sync: false,
        records: 126,
        per_block: 42,
        bytes: 12,
    },
    Golden {
        name: "node_sr68_all",
        hw: 68,
        mask: 0x07,
        sync: false,
        records: 102,
        per_block: 34,
        bytes: 15,
    },
];

/// One row of a golden file's CSV.
struct Row {
    index: usize,
    timestamp: u32,
    gsr: u16,
    ppg: [u32; 3],
    heart_rate: u8,
    block_sync: String,
}

fn rows(name: &str) -> Vec<Row> {
    let text = String::from_utf8(data(&format!("{}.csv", name))).unwrap();
    let mut lines = text.lines().filter(|l| !l.is_empty());
    let head: Vec<&str> = lines.next().unwrap().split(',').collect();
    let col = |key: &str| head.iter().position(|h| *h == key).unwrap();
    let (index, ts, gsr, green, ir, red, hr, sync) = (
        col("index"),
        col("timestamp_24"),
        col("gsr_word"),
        col("ppg_green"),
        col("ppg_ir"),
        col("ppg_red"),
        col("heart_rate"),
        col("block_sync"),
    );
    lines
        .map(|line| {
            let c: Vec<&str> = line.split(',').collect();
            Row {
                index: c[index].parse().unwrap(),
                timestamp: c[ts].parse().unwrap(),
                gsr: c[gsr].parse().unwrap(),
                ppg: [
                    c[green].parse().unwrap(),
                    c[ir].parse().unwrap(),
                    c[red].parse().unwrap(),
                ],
                heart_rate: c[hr].parse().unwrap(),
                block_sync: c.get(sync).unwrap_or(&"").to_string(),
            }
        })
        .collect()
}

#[test]
fn a_golden_file_has_the_header_the_firmware_builds() {
    for g in &GOLDEN {
        let h = GqFileHeader::parse(&data(&format!("{}.bin", g.name))).unwrap();
        assert_eq!(h.period_ticks, 128, "{}", g.name);
        assert_eq!(h.rate_hz, 256.0, "{}", g.name);
        assert_eq!(h.gsr_range, 4, "{}", g.name);
        assert_eq!(h.ppg_mask, g.mask, "{}", g.name);
        assert_eq!(h.time_sync, g.sync, "{}", g.name);
        assert_eq!(h.mac, "000666abcdef", "{}", g.name);
        assert_eq!(h.hardware_id, g.hw, "{}", g.name);
        assert_eq!(h.firmware_id, FW_ID, "{}", g.name);
        assert_eq!(
            h.firmware_version,
            GqFirmwareVersion {
                major: 2,
                minor: 1,
                internal: 1
            },
            "{}",
            g.name
        );
        assert_eq!(h.config_time, 1_727_000_000, "{}", g.name);
        assert_eq!(h.session_number, 7, "{}", g.name);
        assert_eq!(h.initial_timestamp, 0xff_fe00, "{}", g.name);
        assert!(h.is_node_file(), "{}", g.name);
    }
}

#[test]
fn a_golden_file_checks_clean() {
    for g in &GOLDEN {
        let c = check_gq_file(
            &data(&format!("{}.bin", g.name)),
            None,
            Some("000666ABCDEF"),
        )
        .unwrap();
        assert_eq!(c.problems, Vec::<String>::new(), "{}", g.name);
        let layout = c.layout.unwrap();
        assert_eq!(layout.record_bytes, g.bytes, "{}", g.name);
        assert_eq!(layout.records_per_block, g.per_block, "{}", g.name);
        // Three whole blocks, one 24-bit wrap.
        assert_eq!(c.blocks, 3, "{}", g.name);
        assert_eq!(c.records, g.records, "{}", g.name);
        assert_eq!(c.synced_blocks, usize::from(g.sync), "{}", g.name);
        assert_eq!(c.wraps, 1, "{}", g.name);
        // Record 4 lands on the wrap at 0, which the host would drop, so the firmware stamps it 1:
        // a tick late after record 3, a tick early before record 5.
        assert_eq!(
            (c.min_spacing_ticks, c.max_spacing_ticks),
            (Some(127), Some(129)),
            "{}",
            g.name
        );
    }
}

#[test]
fn a_golden_file_decodes_to_every_record_its_csv_lists() {
    for g in &GOLDEN {
        let bytes = data(&format!("{}.bin", g.name));
        let expected = rows(g.name);
        let records = node_records(&bytes, &check_gq_file(&bytes, None, None).unwrap()).unwrap();
        assert_eq!(records.len(), expected.len(), "{}", g.name);
        let channels: Vec<usize> = (0..3)
            .filter(|bit| g.hw == 68 && g.mask & (1 << bit) != 0)
            .collect();
        for (i, (r, e)) in records.iter().zip(&expected).enumerate() {
            assert_eq!(r.timestamp, e.timestamp, "{} record {}", g.name, i);
            assert_eq!(r.gsr, e.gsr, "{} record {}", g.name, i);
            let ppg: Vec<u32> = channels.iter().map(|&ch| e.ppg[ch]).collect();
            assert_eq!(r.ppg, ppg, "{} record {}", g.name, i);
            let hr = (g.hw == 68).then_some(e.heart_rate);
            assert_eq!(r.heart_rate, hr, "{} record {}", g.name, i);
        }
    }
}

#[test]
fn a_golden_file_carries_its_sync_fields_where_its_csv_says() {
    let mut seen = 0;
    for g in &GOLDEN {
        let bytes = data(&format!("{}.bin", g.name));
        let layout = check_gq_file(&bytes, None, None).unwrap().layout.unwrap();
        for e in rows(g.name).iter().filter(|r| !r.block_sync.is_empty()) {
            let block = HEADER_BYTES + (e.index / g.per_block) * layout.block_bytes;
            let field: String = bytes[block..block + 9]
                .iter()
                .map(|b| format!("{:02X}", b))
                .collect();
            assert_eq!(
                field, e.block_sync,
                "{} block at record {}",
                g.name, e.index
            );
            seen += 1;
        }
    }
    assert!(seen > 0);
}
