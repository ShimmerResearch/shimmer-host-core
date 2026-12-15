//! A Verisense NeuroLynQ node's storage component (`neurolynq::storage`), byte for byte.
//!
//! The field values are the ones verisense-firmware's own codec test uses
//! (`Tools/tests/gq_dock/test_gq_dock_storage.c`, `test_info` and `test_session`), so these vectors
//! and that test pin the same bytes to the same places from the two sides of the link. A READ's
//! burst is built here as the firmware's burst engine sends it (`gq_dock_storage.c`
//! `GqDockBurst_step`): a file's bytes in frames of 245, each at its offset in the file, then the
//! END with the count and CRC-32 of what was sent.

use shimmer_host_core::common::crc::crc;
use shimmer_host_core::neurolynq::storage::{
    crc32_update, erase_args, files_args, format_args, read_args, request_frame, session_args,
    ReadArgs, ReadWindow, StorageFileEntry, StorageFiles, StorageInfo, StorageReadEnd,
    StorageReadFrame, StorageSession, COMPONENT_STORAGE, END_ABORTED, END_BYTES, END_EOF,
    END_NAND_ERR, END_OK, ERASE_UP_TO, FORMAT_FULL, INFO_BYTES, PROPERTY_ERASE, PROPERTY_FILES,
    PROPERTY_FORMAT, PROPERTY_INFO, READ_DATA_MAX, READ_MAX, READ_WINDOW_BYTES, STATE_READY,
};

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

// --- INFO ---------------------------------------------------------------------------------------

const INFO: &str = "01 02 04 01 00 10 40 00 00 08 34 12 00 f8 07 00 45 23 01 00 \
                    02 00 67 00 cd ab 39 f5 00 00 00 01 02 01 04 03";

fn info() -> StorageInfo {
    StorageInfo {
        layout_version: 1,
        state: STATE_READY,
        flags: 0x04,
        part: 1,
        page_bytes: 4096,
        pages_per_block: 64,
        blocks: 2048,
        bad_blocks: 0x1234,
        capacity_kib: 0x0007_f800,
        used_kib: 0x0001_2345,
        sessions: 2,
        max_sessions: 103,
        generation: 0xabcd,
        format_percent: 57,
        read_frame_max: 245,
        read_max: 0x0100_0000,
        dropped_records: 0x0102,
        nand_errors: 0x0304,
    }
}

#[test]
fn info_is_36_bytes_laid_out_as_the_firmware_lays_it_out() {
    let bytes = hex(INFO);
    assert_eq!(bytes.len(), INFO_BYTES);
    assert_eq!(StorageInfo::parse(&bytes).unwrap(), info());
    assert_eq!(info().to_bytes(), bytes);
}

#[test]
fn info_refuses_a_short_answer_rather_than_reading_past_it() {
    let bytes = hex(INFO);
    assert_eq!(
        StorageInfo::parse(&bytes[..35]).unwrap_err(),
        "STORAGE INFO: 35 bytes, need 36"
    );
}

// --- SESSION ------------------------------------------------------------------------------------

fn session() -> StorageSession {
    StorageSession {
        total: 2,
        index: 1,
        handle: 8,
        state: 3,
        flags: 0x31,
        db_session: 0x0506,
        folder: 12,
        file_count: 4,
        total_bytes: 0x0102_0304,
        trial_folder: "trial1_1727000000".into(),
        session_folder: "Shimmer_ABCD-012".into(),
    }
}

#[test]
fn session_is_18_fixed_bytes_and_two_counted_names() {
    let bytes = session().to_bytes();
    assert_eq!(bytes.len(), 53);
    assert_eq!(
        bytes[..18],
        hex("02 00 01 00 08 00 03 31 06 05 0c 00 04 00 04 03 02 01")[..]
    );
    assert_eq!(bytes[18], 17);
    assert_eq!(bytes[36], 16);
    assert_eq!(&bytes[37..], b"Shimmer_ABCD-012");
    assert_eq!(StorageSession::parse(&bytes).unwrap(), session());
}

#[test]
fn session_refuses_a_name_that_runs_past_the_answer() {
    let bytes = session().to_bytes();
    for cut in [52, 30, 19] {
        let why = StorageSession::parse(&bytes[..cut]).unwrap_err();
        assert!(why.starts_with("STORAGE SESSION: "), "{}", why);
    }
}

// --- FILES --------------------------------------------------------------------------------------

#[test]
fn files_is_handle_total_first_n_then_n_file_and_size() {
    let files = StorageFiles {
        handle: 7,
        total: 4,
        first: 1,
        files: vec![
            StorageFileEntry { file: 1, size: 245 },
            StorageFileEntry { file: 2, size: 1 },
            StorageFileEntry {
                file: 3,
                size: 70_000,
            },
        ],
    };
    let bytes = files.to_bytes();
    assert_eq!(
        bytes,
        hex("07 00 04 01 03  01 00 f5 00 00 00  02 00 01 00 00 00  03 00 70 11 01 00")
    );
    assert_eq!(StorageFiles::parse(&bytes).unwrap(), files);
    assert_eq!(
        StorageFiles::parse(&bytes[..22]).unwrap_err(),
        "STORAGE FILES: 22 bytes, need 23"
    );
}

// --- READ's burst -------------------------------------------------------------------------------

#[test]
fn a_data_frame_is_handle_file_offset_and_its_bytes() {
    let frame = StorageReadFrame {
        handle: 3,
        file: 0,
        offset: 4080,
        data: hex("de ad be ef"),
    };
    let bytes = frame.to_bytes().unwrap();
    assert_eq!(bytes, hex("03 00 00 00 f0 0f 00 00 de ad be ef"));
    assert_eq!(StorageReadFrame::parse(&bytes).unwrap(), frame);
    assert!(StorageReadFrame::parse(&bytes[..7]).is_err());
}

#[test]
fn a_data_frame_carries_at_most_245_bytes_as_len_is_a_byte() {
    let at = |n: usize| StorageReadFrame {
        handle: 1,
        file: 0,
        offset: 0,
        data: vec![0; n],
    };
    assert_eq!(at(READ_DATA_MAX).to_bytes().unwrap().len(), 253);
    assert_eq!(
        at(246).to_bytes().unwrap_err(),
        "STORAGE READ frame: 246 bytes, at most 245"
    );
}

#[test]
fn end_is_21_bytes() {
    let end = StorageReadEnd {
        handle: 3,
        file: 0,
        req_offset: 4000,
        bytes_sent: 10_000,
        file_size: 70_000,
        crc32: 0xcbf4_3926,
        status: 1,
    };
    let bytes = end.to_bytes();
    assert_eq!(
        bytes,
        hex("03 00 00 00 a0 0f 00 00 10 27 00 00 70 11 01 00 26 39 f4 cb 01")
    );
    assert_eq!(bytes.len(), END_BYTES);
    assert_eq!(StorageReadEnd::parse(&bytes).unwrap(), end);
    assert_eq!(
        StorageReadEnd::parse(&bytes[..20]).unwrap_err(),
        "STORAGE END: 20 bytes, need 21"
    );
}

#[test]
fn the_end_crc_is_crc32_ieee_as_zlib_continues_it() {
    // The check value of CRC-32/IEEE, and the same computed in two pieces.
    assert_eq!(crc32_update(0, b"123456789"), 0xcbf4_3926);
    assert_eq!(
        crc32_update(crc32_update(0, b"1234"), b"56789"),
        0xcbf4_3926
    );
    assert_eq!(crc32_update(0, b""), 0);
}

// --- Request arguments --------------------------------------------------------------------------

#[test]
fn session_takes_an_index() {
    assert_eq!(session_args(0x0102), hex("02 01"));
}

#[test]
fn files_takes_handle_first_and_max() {
    assert_eq!(files_args(7, 40, 40), hex("07 00 28 28"));
}

#[test]
fn read_takes_handle_file_offset_and_length() {
    let bytes = read_args(0xfffe, 2, 0x0001_2345, 0x0100_0000);
    assert_eq!(bytes, hex("fe ff 02 00 45 23 01 00 00 00 00 01"));
    assert_eq!(
        ReadArgs::parse(&bytes).unwrap(),
        ReadArgs {
            handle: 0xfffe,
            file: 2,
            offset: 0x0001_2345,
            length: 0x0100_0000,
        }
    );
    assert!(ReadArgs::parse(&bytes[..11]).is_err());
}

#[test]
fn erase_and_format_carry_the_words_the_node_insists_on() {
    assert_eq!(erase_args(ERASE_UP_TO, 0x0203), hex("01 03 02 45 52 41 53"));
    assert_eq!(format_args(FORMAT_FULL), hex("01 46 52 4d 54"));
}

#[test]
fn a_request_is_a_read_and_erase_and_format_are_writes() {
    let framed = |command: u8, property: u8, args: &[u8]| {
        let mut f = vec![
            b'$',
            command,
            (2 + args.len()) as u8,
            COMPONENT_STORAGE,
            property,
        ];
        f.extend_from_slice(args);
        let check = crc(&f);
        f.extend_from_slice(&check);
        f
    };
    assert_eq!(request_frame(PROPERTY_INFO, &[]), framed(0x03, 0x00, &[]));
    assert_eq!(
        request_frame(PROPERTY_INFO, &[])[..5],
        hex("24 03 02 0c 00")[..]
    );
    let files = files_args(7, 0, 40);
    assert_eq!(
        request_frame(PROPERTY_FILES, &files),
        framed(0x03, 0x02, &files)
    );
    let erase = erase_args(0, 3);
    assert_eq!(
        request_frame(PROPERTY_ERASE, &erase),
        framed(0x01, 0x05, &erase)
    );
    let format = format_args(0);
    assert_eq!(
        request_frame(PROPERTY_FORMAT, &format),
        framed(0x01, 0x06, &format)
    );
}

#[test]
fn a_window_is_512_kib_unless_a_host_asks_otherwise_and_never_more_than_a_read_takes() {
    assert_eq!(READ_WINDOW_BYTES, 524_288);
    const { assert!(READ_WINDOW_BYTES <= READ_MAX) };
}

// --- A READ's window ----------------------------------------------------------------------------

/// A file of `n` bytes, each its own.
fn file(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 + i / 251) as u8).collect()
}

/// A burst as the firmware sends one for READ (handle 3, file 0, `offset`, `length`) of `file`:
/// its data frames, then its END.
fn burst(file: &[u8], offset: u32, length: u32) -> (Vec<StorageReadFrame>, StorageReadEnd) {
    let start = offset as usize;
    let eof = length as usize > file.len() - start;
    let stop = if eof {
        file.len()
    } else {
        start + length as usize
    };
    let frames: Vec<StorageReadFrame> = file[start..stop]
        .chunks(READ_DATA_MAX)
        .enumerate()
        .map(|(i, chunk)| StorageReadFrame {
            handle: 3,
            file: 0,
            offset: offset + (i * READ_DATA_MAX) as u32,
            data: chunk.to_vec(),
        })
        .collect();
    let end = StorageReadEnd {
        handle: 3,
        file: 0,
        req_offset: offset,
        bytes_sent: (stop - start) as u32,
        file_size: file.len() as u32,
        crc32: crc32_update(0, &file[start..stop]),
        status: if eof { END_EOF } else { END_OK },
    };
    (frames, end)
}

fn run(w: &mut ReadWindow, frames: &[StorageReadFrame], end: Option<&StorageReadEnd>) {
    for f in frames {
        assert!(w.take_frame(f));
    }
    if let Some(end) = end {
        assert!(w.take_end(end));
    }
}

#[test]
fn a_window_checks_its_bytes_end_to_end() {
    let file = file(70_000);
    let mut w = ReadWindow::new(3, 0, 1234, 10_000);
    assert_eq!(w.args(), read_args(3, 0, 1234, 10_000));
    let (frames, end) = burst(&file, 1234, 10_000);
    run(&mut w, &frames, Some(&end));
    assert!(w.complete());
    assert!(!w.crc_mismatch());
    assert_eq!(w.data(), &file[1234..11_234]);
    assert_eq!(w.next_offset(), 11_234);
    assert_eq!(w.end().unwrap().bytes_sent, 10_000);
    assert_eq!(w.end().unwrap().file_size, 70_000);
}

#[test]
fn a_window_past_the_end_of_the_file_is_complete_with_eof() {
    let file = file(1000);
    let mut w = ReadWindow::new(3, 0, 500, READ_WINDOW_BYTES);
    let (frames, end) = burst(&file, 500, READ_WINDOW_BYTES);
    run(&mut w, &frames, Some(&end));
    assert_eq!(end.status, END_EOF);
    assert!(w.complete());
    assert_eq!(w.data(), &file[500..]);
}

#[test]
fn a_window_reports_a_gap_as_it_saw_it() {
    let file = file(70_000);
    let (mut frames, end) = burst(&file, 0, 10_000);
    let dropped = frames.remove(5);
    let mut w = ReadWindow::new(3, 0, 0, 10_000);
    run(&mut w, &frames, Some(&end));
    assert!(!w.complete());
    assert!(!w.crc_mismatch());
    assert_eq!(w.data(), &file[..dropped.offset as usize]);
    assert_eq!(w.next_offset(), u64::from(dropped.offset));
    assert_eq!(w.past_gap() as usize, frames.len() - 5);
    assert_eq!(w.end().unwrap().bytes_sent, 10_000);
}

#[test]
fn a_window_keeps_one_copy_of_a_frame_sent_twice() {
    let file = file(70_000);
    let (frames, end) = burst(&file, 0, 70_000);
    let mut w = ReadWindow::new(3, 0, 0, 70_000);
    for f in &frames {
        assert!(w.take_frame(f));
        assert!(w.take_frame(f));
    }
    assert!(w.take_end(&end));
    assert!(w.complete());
    assert_eq!(w.data(), &file[..]);
    assert_eq!(w.duplicates() as usize, frames.len());
}

#[test]
fn a_window_keeps_only_what_is_new_of_a_frame_that_overlaps_what_it_holds() {
    let file = file(1000);
    let mut w = ReadWindow::new(3, 0, 0, 600);
    let frame = |offset: usize, n: usize| StorageReadFrame {
        handle: 3,
        file: 0,
        offset: offset as u32,
        data: file[offset..offset + n].to_vec(),
    };
    assert!(w.take_frame(&frame(0, 245)));
    assert!(w.take_frame(&frame(100, 245)));
    // Past the window's end, the rest is not kept.
    assert!(w.take_frame(&frame(345, 400)));
    assert_eq!(w.data(), &file[..600]);
    assert_eq!(w.duplicates(), 0);
}

#[test]
fn a_window_keeps_what_came_when_the_end_is_lost() {
    let file = file(70_000);
    let (frames, _) = burst(&file, 0, 10_000);
    let mut w = ReadWindow::new(3, 0, 0, 10_000);
    run(&mut w, &frames, None);
    assert!(w.end().is_none());
    assert!(!w.complete());
    // Every byte came, each under its own CRC: the window is whole without it.
    assert_eq!(w.data(), &file[..10_000]);
}

#[test]
fn a_window_whose_end_crc_is_not_what_arrived_is_a_mismatch() {
    let file = file(70_000);
    let (frames, mut end) = burst(&file, 0, 10_000);
    end.crc32 ^= 1;
    let mut w = ReadWindow::new(3, 0, 0, 10_000);
    run(&mut w, &frames, Some(&end));
    assert!(w.crc_mismatch());
    assert!(!w.complete());
}

#[test]
fn a_window_ignores_an_earlier_reads_frames_and_end() {
    let file = file(70_000);
    let (old_frames, old_end) = burst(&file, 0, 10_000);
    let mut w = ReadWindow::new(3, 0, 4900, 10_000);
    // The burst given up on ends ABORTED, for offset 0, inside the new window.
    let aborted = StorageReadEnd {
        status: END_ABORTED,
        ..old_end
    };
    assert!(!w.take_end(&aborted));
    // Another session's or file's frames, and frames past the window, are not the window's.
    let other = StorageReadFrame {
        handle: 4,
        ..old_frames[20].clone()
    };
    assert!(!w.take_frame(&other));
    let other_file = StorageReadFrame {
        file: 1,
        ..old_frames[20].clone()
    };
    assert!(!w.take_frame(&other_file));
    let past = StorageReadFrame {
        handle: 3,
        file: 0,
        offset: 14_900,
        data: vec![0; 10],
    };
    assert!(!w.take_frame(&past));
    let (frames, end) = burst(&file, 4900, 10_000);
    run(&mut w, &frames, Some(&end));
    assert!(w.complete());
    assert_eq!(w.data(), &file[4900..14_900]);
}

#[test]
fn a_window_that_ended_on_a_bad_page_is_not_complete() {
    let file = file(70_000);
    let (frames, end) = burst(&file, 0, 10_000);
    let mut w = ReadWindow::new(3, 0, 0, 10_000);
    let kept = &frames[..16];
    let sent = kept.iter().map(|f| f.data.len()).sum::<usize>();
    let bad = StorageReadEnd {
        bytes_sent: sent as u32,
        crc32: crc32_update(0, &file[..sent]),
        status: END_NAND_ERR,
        ..end
    };
    run(&mut w, kept, Some(&bad));
    assert!(!w.crc_mismatch());
    assert!(!w.complete());
    assert_eq!(w.data(), &file[..sent]);
}

#[test]
fn a_window_counts_a_frame_whose_crc_failed() {
    let mut w = ReadWindow::new(3, 0, 0, 10);
    w.take_damaged();
    w.take_damaged();
    assert_eq!(w.bad_frames(), 2);
    assert!(w.data().is_empty());
}
