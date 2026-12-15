//! The files the firmware writes beside a data file (`sd_transfer::COMPANION_KINDS`), as the
//! firmware writes them, for the tests that read them (`tests/logandstream/event_channel.rs`,
//! `tests/logandstream/audio.rs`) and the card that holds them
//! (`tests/logandstream/sd_transfer.rs`).
//!
//! - The event file: the worked example of log-and-stream-common's docs/SHIMMER3_EVENT_CHANNEL.md
//!   §5, which `Test/host/test_event_record.c` pins the firmware's encoder to.
//! - The WAV and the fingerprint file: packed as `Audio/shimmer_audio_file.c` packs them, with the
//!   values its host test `Test/host/test_audio_file.c` uses (docs/SHIMMER3R_AUDIO.md §3).

// --- The event file ------------------------------------------------------------------------------

/// docs/SHIMMER3_EVENT_CHANNEL.md §5: a Shimmer3R on v1.01.025, both inputs on, 2.5 minutes of
/// logging started and stopped by a double press, a marker press, two TTL pulses.
pub const WORKED_EVENT_FILE: &str = "
    53 45 56 54 01 40 10 0A 00 20 12 37 72 35 00 00
    00 00 00 00 00 00 00 00 90 5C E4 6A 03 00 01 00
    01 19 00 00 01 03 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    01 00 00 00 A4 D0 11 37 72 35 00 00 00 01 00 00
    01 00 01 00 71 DD 11 37 72 35 00 00 00 00 00 00
    01 00 02 00 EC F1 11 37 72 35 00 00 00 01 00 00
    01 00 03 00 48 01 12 37 72 35 00 00 00 00 00 00
    02 00 04 00 00 20 12 37 72 35 00 00 FF 00 00 00
    01 00 05 00 33 53 18 37 72 35 00 00 00 01 00 00
    01 00 06 00 3D 6A 18 37 72 35 00 00 00 00 00 00
    01 01 07 00 04 20 21 37 72 35 00 00 01 02 00 00
    01 01 08 00 4C 21 21 37 72 35 00 00 01 00 00 00
    01 01 09 00 10 A0 28 37 72 35 00 00 01 02 00 00
    01 01 0A 00 58 A1 28 37 72 35 00 00 01 00 00 00
    03 00 0B 00 00 20 4E 37 72 35 00 00 FF 00 00 00
    01 00 0C 00 00 20 5D 37 72 35 00 00 00 01 00 00
    01 00 0D 00 14 2E 5D 37 72 35 00 00 00 00 00 00
    01 00 0E 00 66 46 5D 37 72 35 00 00 00 01 00 00
    01 00 0F 00 7B 54 5D 37 72 35 00 00 00 00 00 00
    03 80 10 00 AE 87 5D 37 72 35 00 00 FF 00 00 00";

/// The worked event file's bytes.
pub fn worked_event_file() -> Vec<u8> {
    WORKED_EVENT_FILE
        .split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

// --- The WAV and the fingerprint file ------------------------------------------------------------

/// `ShimAudioFileInfo`, with the values of the firmware host test's `sample()`.
#[derive(Clone)]
pub struct Info {
    pub hw_id: u8,
    pub mode: u8,
    pub open_reason: u8,
    pub file_index: u16,
    pub data_file_ts: u64,
    pub config_time: u32,
    pub fw_id: u16,
    pub fw_major: u16,
    pub fw_minor: u8,
    pub fw_internal: u8,
    pub mac: [u8; 6],
    pub first_sample_ticks: u64,
    pub decimation: u32,
    pub gain: i32,
    pub closed: u8,
    pub fault: u8,
    pub samples: u32,
    pub last_sample_ticks: u64,
    pub silence_samples: u32,
    pub escape_drains: u16,
    pub write_errors: u16,
    pub adf_error_events: u32,
    pub adf_saturation: u32,
    pub adf_overflow: u32,
}

pub fn sample() -> Info {
    Info {
        hw_id: 10,
        mode: 3,
        open_reason: 1,
        file_index: 0x0102,
        data_file_ts: 0x0123_4567_89AB_CDEF,
        config_time: 0x1122_3344,
        fw_id: 3,
        fw_major: 1,
        fw_minor: 1,
        fw_internal: 26,
        mac: [0xCF, 0x9B, 0x9E, 0x36, 0x15, 0xBC],
        first_sample_ticks: 0x0000_3569_D5D3_0000,
        decimation: 24,
        gain: -8,
        closed: 1,
        fault: 4,
        samples: 57_600_000, // an hour
        last_sample_ticks: 0x0000_3569_E1D3_0000,
        silence_samples: 2048,
        escape_drains: 3,
        write_errors: 5,
        adf_error_events: 700,
        adf_saturation: 650,
        adf_overflow: 1,
    }
}

pub fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out[at..at + bytes.len()].copy_from_slice(bytes);
}

/// `packIdentity` and `packSessionSummary`.
pub fn pack_identity(out: &mut [u8], i: &Info) {
    put(out, 44, b"SAUD");
    out[48] = 1;
    out[49] = i.hw_id;
    out[50] = i.mode;
    out[51] = i.open_reason;
    put(out, 52, &i.file_index.to_le_bytes());
    put(out, 56, &i.data_file_ts.to_le_bytes());
    put(out, 64, &i.config_time.to_le_bytes());
    put(out, 68, &i.fw_id.to_le_bytes());
    put(out, 70, &i.fw_major.to_le_bytes());
    out[72] = i.fw_minor;
    out[73] = i.fw_internal;
    put(out, 74, &i.mac);
    put(out, 80, &i.first_sample_ticks.to_le_bytes());
    put(out, 88, &i.decimation.to_le_bytes());
    put(out, 92, &i.gain.to_le_bytes());
    out[96] = i.closed;
    out[97] = i.fault;
    put(out, 116, &i.escape_drains.to_le_bytes());
    put(out, 118, &i.write_errors.to_le_bytes());
    put(out, 120, &i.adf_error_events.to_le_bytes());
    put(out, 124, &i.adf_saturation.to_le_bytes());
    put(out, 128, &i.adf_overflow.to_le_bytes());
}

/// `ShimAudioFile_packHeader`.
pub fn wav_header(i: &Info) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    let data_bytes = i.samples.wrapping_mul(2);
    put(&mut out, 0, b"RIFF");
    put(&mut out, 4, &(512 - 8 + data_bytes).to_le_bytes());
    put(&mut out, 8, b"WAVE");
    put(&mut out, 12, b"fmt ");
    put(&mut out, 16, &16u32.to_le_bytes());
    put(&mut out, 20, &1u16.to_le_bytes());
    put(&mut out, 22, &1u16.to_le_bytes());
    put(&mut out, 24, &16000u32.to_le_bytes());
    put(&mut out, 28, &32000u32.to_le_bytes());
    put(&mut out, 32, &2u16.to_le_bytes());
    put(&mut out, 34, &16u16.to_le_bytes());
    put(&mut out, 36, b"shim");
    put(&mut out, 40, &(504u32 - 36 - 8).to_le_bytes());
    pack_identity(&mut out, i);
    put(&mut out, 100, &i.samples.to_le_bytes());
    put(&mut out, 104, &i.last_sample_ticks.to_le_bytes());
    put(&mut out, 112, &i.silence_samples.to_le_bytes());
    put(&mut out, 504, b"data");
    put(&mut out, 508, &data_bytes.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpHeader`: chunks, last chunk's ticks, records, chunks skipped.
pub fn fp_header(i: &Info, chunks: u32, last_chunk_ticks: u64, records: u32, skipped: u32) -> Vec<u8> {
    let mut out = vec![0u8; 512];
    put(&mut out, 0, b"SAFP");
    for (at, v) in [(4, 1u16), (6, 512), (8, 16000), (10, 256), (12, 16), (14, 4)] {
        put(&mut out, at, &v.to_le_bytes());
    }
    put(&mut out, 16, &80000u32.to_le_bytes());
    put(&mut out, 20, &64000u32.to_le_bytes());
    pack_identity(&mut out, i);
    put(&mut out, 100, &chunks.to_le_bytes());
    put(&mut out, 104, &last_chunk_ticks.to_le_bytes());
    put(&mut out, 112, &records.to_le_bytes());
    put(&mut out, 132, &skipped.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpChunkHeader`.
pub fn chunk_header(chunk: u32, start_ticks: u64, records: u16) -> Vec<u8> {
    let mut out = 0x4843u16.to_le_bytes().to_vec();
    out.extend(records.to_le_bytes());
    out.extend(chunk.to_le_bytes());
    out.extend(start_ticks.to_le_bytes());
    out
}

/// `ShimAudioFile_packFpRecord`.
pub fn record(t1: u16, f1: u8, f2: u8, dt: u8) -> Vec<u8> {
    assert!(t1 <= 0x1FF && dt <= 0x3F);
    let df = (i32::from(f2) - i32::from(f1)) as u32 & 0x3F;
    (u32::from(t1) | u32::from(dt) << 9 | df << 15 | u32::from(f1 & 0x7F) << 21)
        .to_le_bytes()
        .to_vec()
}
