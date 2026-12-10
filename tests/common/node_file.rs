//! A NeuroLynQ node's file as verisense-firmware's storage spec lays it out
//! (`docs/VERISENSE_NEUROLYNQ_STORAGE.md` §3.1-3.3), built from the spec rather than taken from a
//! node: what the GQ-file check and the backup plan are tested against, beside the firmware's own
//! golden files and a real GQ's file.
//!
//! Whole blocks only, as a node writes them. Every record carries a GSR word of range 1 counting
//! up, PPG counts of `{channel + 1, 0, record}`, and a heart rate of 70; block 1's sync field,
//! where there is one, carries a SYNC.
#![allow(dead_code)]

use shimmer_host_core::neurolynq::gq_file::gq_block_layout;

/// What a node's file holds.
#[derive(Clone)]
pub struct NodeFile {
    /// The board: an SR61 logs GSR, an SR68 GSR, PPG and the heart rate.
    pub hw: u8,
    /// An SR68's PPG channels: bit 0 green, 1 IR, 2 red.
    pub mask: u8,
    /// Header byte 16 bit 2: blocks carry sync fields.
    pub sync: bool,
    pub blocks: usize,
    /// The first record's since-boot tick, and the header's initial timestamp.
    pub start: u32,
    /// Ticks a sample, header bytes 0-1.
    pub period: u16,
    /// Ticks from record `i` to the next; None for `period`.
    pub spacing: Option<fn(usize) -> i64>,
    /// Twelve hex digits.
    pub mac: &'static str,
    /// Header bytes 52-55.
    pub config_time: u32,
    /// Header bytes 249-250.
    pub session_number: u16,
}

impl NodeFile {
    /// An SR61's or SR68's file of `blocks` blocks: green alone on an SR68, no sync fields,
    /// starting at tick 1000, 256 Hz, MAC 000666abcdef, configured at 1727000000, session 5.
    pub fn new(hw: u8, blocks: usize) -> Self {
        NodeFile {
            hw,
            mask: 0x01,
            sync: false,
            blocks,
            start: 1000,
            period: 128,
            spacing: None,
            mac: "000666abcdef",
            config_time: 1_727_000_000,
            session_number: 5,
        }
    }

    pub fn mask(mut self, mask: u8) -> Self {
        self.mask = mask;
        self
    }

    pub fn sync(mut self, sync: bool) -> Self {
        self.sync = sync;
        self
    }

    pub fn start(mut self, start: u32) -> Self {
        self.start = start;
        self
    }

    pub fn spacing(mut self, spacing: fn(usize) -> i64) -> Self {
        self.spacing = Some(spacing);
        self
    }

    pub fn mac(mut self, mac: &'static str) -> Self {
        self.mac = mac;
        self
    }

    pub fn config_time(mut self, config_time: u32) -> Self {
        self.config_time = config_time;
        self
    }

    pub fn session_number(mut self, session_number: u16) -> Self {
        self.session_number = session_number;
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let sr68 = self.hw == 68;
        let mut h = vec![0xFFu8; 256];
        h[0..3].copy_from_slice(&[(self.period & 0xFF) as u8, (self.period >> 8) as u8, 0]);
        h[3..6].copy_from_slice(if sr68 {
            &[0x04, 0x40, 0x01]
        } else {
            &[0x04, 0x00, 0x00]
        });
        // Byte 11: GSR range 4, auto.
        h[6..15].copy_from_slice(&[0, 0, 0, 0, 0, 0x08, 0, 0, 0]);
        h[15] = if sr68 { self.mask } else { 0xFF };
        h[16..24].copy_from_slice(&[if self.sync { 0x04 } else { 0x00 }, 0, 0, 0, 0, 0, 0, 0]);
        for (i, b) in h[24..30].iter_mut().enumerate() {
            *b = u8::from_str_radix(&self.mac[2 * i..2 * i + 2], 16).unwrap();
        }
        h[30..40].copy_from_slice(&[0x00, self.hw, 0, 0, 0x00, 0x09, 0x00, 0x01, 0, 0]);
        h[40..43].copy_from_slice(if sr68 {
            &[0x00, 0x80, 0x00]
        } else {
            &[0x00, 0x00, 0x00]
        });
        h[44..52].copy_from_slice(&0x10_0000i64.to_be_bytes());
        h[52..56].copy_from_slice(&self.config_time.to_be_bytes());
        h[214..217].copy_from_slice(&[self.hw, 1, 0]);
        h[249..251].copy_from_slice(&self.session_number.to_be_bytes());
        h[251] = 0;
        h[252..256].copy_from_slice(&self.start.to_le_bytes());

        let channels = if sr68 {
            (self.mask & 0x07).count_ones() as usize
        } else {
            0
        };
        let s = 5 + 3 * channels + usize::from(sr68);
        let layout = gq_block_layout(s, self.sync).unwrap();
        let mut body = vec![0u8; self.blocks * layout.block_bytes];
        let mut ts = i64::from(self.start);
        let mut n = 0usize;
        for k in 0..self.blocks {
            let mut at = k * layout.block_bytes;
            if layout.sync_bytes > 0 {
                body[at..at + 9].fill(0xFF);
                if k == 1 {
                    body[at..at + 9].copy_from_slice(&[1, 0x34, 0x12, 0, 0, 0, 0, 0, 0]);
                }
                at += 9;
            }
            for _ in 0..layout.records_per_block {
                body[at..at + 3].copy_from_slice(&(ts as u32).to_le_bytes()[..3]);
                // GSR range 1.
                body[at + 3..at + 5]
                    .copy_from_slice(&[(n & 0xFF) as u8, (((n >> 8) & 0x0F) as u8) | 0x40]);
                for c in 0..channels {
                    body[at + 5 + 3 * c..at + 8 + 3 * c].copy_from_slice(&[
                        c as u8 + 1,
                        0,
                        (n & 0xFF) as u8,
                    ]);
                }
                if sr68 {
                    body[at + 5 + 3 * channels] = 70;
                }
                let step = self.spacing.map_or(i64::from(self.period), |f| f(n));
                ts = (ts + step).rem_euclid(0x100_0000);
                n += 1;
                at += s;
            }
        }
        h.extend_from_slice(&body);
        h
    }
}
