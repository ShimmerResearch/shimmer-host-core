//! A Shimmer3 on an older LogAndStream release, scripted after the firmware: what each command
//! is answered with, on the releases that answer it. A release answers only the commands it has
//! (the Java driver's gates, and the firmware's tags where the driver is silent), and ignores the
//! others, as the firmware's command handler does with an opcode it does not know: so a host that
//! sends one waits for a reply that never comes. Configuration memory is answered only at the
//! addresses the release uses: 0x1800 on, before v0.5.16, and 0 on after.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::protocol::Output;

use super::Traced;

/// A release, as major, minor, internal.
pub type Release = (u16, u8, u8);

/// How long the scripted device takes to answer.
pub const REPLY_MS: u64 = 5;

/// Where a release's configuration memory starts (ConfigByteLayoutShimmer3).
pub fn config_start(release: Release) -> usize {
    if release >= (0, 5, 16) {
        0
    } else {
        0x1800
    }
}

/// A 21-byte calibration record: offsets and sensitivities big-endian, then the alignment.
pub fn calibration_record(offset: i16, sensitivity: i16, alignment: [i8; 9]) -> Vec<u8> {
    let mut r = Vec::new();
    for _ in 0..3 {
        r.extend_from_slice(&offset.to_be_bytes());
    }
    for _ in 0..3 {
        r.extend_from_slice(&sensitivity.to_be_bytes());
    }
    r.extend(alignment.iter().map(|&a| a as u8));
    r
}

pub struct OlderShimmer3 {
    pub release: Release,
    /// GET_DAUGHTER_CARD_ID's three bytes.
    pub board: [u8; 3],
    /// The 384 configuration bytes, as GET_INFOMEM serves them.
    pub config: Vec<u8>,
    /// GET_ALL_CALIBRATION's 84 bytes: the low-noise accel's, gyro's, mag's and wide-range
    /// accel's records.
    pub all_calibration: Vec<u8>,
    /// The BMP180's 22 coefficient bytes.
    pub bmp180: Vec<u8>,
    /// Each ExG chip's ten registers.
    pub exg: [[u8; 10]; 2],
    /// The status byte.
    pub status: u8,
    /// GET_VBATT's three bytes.
    pub battery: [u8; 3],
    /// The inquiry reply's settings: the sampling divider, then the four config setup bytes.
    pub divider: u16,
    pub setup: [u8; 4],
    /// The channel IDs the inquiry lists.
    pub channels: Vec<u8>,
    /// The calibration dump, as GET_CALIB_DUMP serves it.
    pub calib_dump: Vec<u8>,
    /// Every command written to it, in order.
    pub requests: Vec<Vec<u8>>,
    /// The checksum bytes it appends, once SET_CRC turned them on.
    pub crc_bytes: usize,
    /// A setting command it refuses (NACK), as the firmware refuses a command it will not take.
    pub refuse: Option<u8>,
    /// A command it does not answer at all, as firmware that does not have it.
    pub ignore: Option<u8>,
}

/// The channels a Shimmer3 lists for the enabled-sensor bits, in the firmware's order: the
/// low-noise accel, the battery, the wide-range accel, the mag, the gyro and GSR, the sensors
/// these tests turn on.
pub fn channels_for(sensors: [u8; 3]) -> Vec<u8> {
    let bits = u32::from_le_bytes([sensors[0], sensors[1], sensors[2], 0]);
    let groups: [(u32, &[u8]); 6] = [
        (0x80, &[0x00, 0x01, 0x02]),
        (0x2000, &[0x03]),
        (0x1000, &[0x04, 0x05, 0x06]),
        (0x20, &[0x07, 0x08, 0x09]),
        (0x40, &[0x0A, 0x0B, 0x0C]),
        (0x04, &[0x1C]),
    ];
    groups
        .iter()
        .filter(|(bit, _)| bits & bit != 0)
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect()
}

impl OlderShimmer3 {
    /// A Shimmer3 on `release`, with a GSR+ board of the earlier IMU's generation (SR48-2-0), GSR
    /// and the low-noise accel on at 51.2 Hz, and its own calibration.
    pub fn new(release: Release) -> Self {
        let mut config = vec![0u8; 384];
        config[0..2].copy_from_slice(&640u16.to_le_bytes());
        config[3] = 0x84; // the low-noise accel and GSR
        config[224..230].copy_from_slice(&[0x00, 0x06, 0x66, 0x01, 0x3E, 0x36]);
        let mut all_calibration = Vec::new();
        all_calibration.extend(calibration_record(
            2040,
            82,
            [0, -100, 0, -100, 0, 0, 0, 0, -100],
        ));
        all_calibration.extend(calibration_record(
            10,
            6550,
            [0, -100, 0, -100, 0, 0, 0, 0, -100],
        ));
        all_calibration.extend(calibration_record(
            5,
            1090,
            [-100, 0, 0, 0, 100, 0, 0, 0, -100],
        ));
        all_calibration.extend(calibration_record(
            3,
            1620,
            [-100, 0, 0, 0, 100, 0, 0, 0, -100],
        ));
        let mut exg = [[0u8; 10]; 2];
        exg[0] = [0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03];
        exg[1] = [0x02, 0xA0, 0x10, 0x40, 0x47, 0x00, 0x00, 0x00, 0x02, 0x01];
        OlderShimmer3 {
            release,
            board: [48, 2, 0],
            config,
            all_calibration,
            bmp180: (1..=22).collect(),
            exg,
            status: 0x24, // RTC set, SD card in
            battery: [0x2E, 0x0A, 0xC0],
            divider: 640,
            setup: [0x00, 0x00, 0x01, 0x00],
            channels: vec![0x00, 0x01, 0x02, 0x1C],
            calib_dump: vec![0x0A, 0x00, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
            requests: Vec::new(),
            crc_bytes: 0,
            refuse: None,
            ignore: None,
        }
    }

    fn at_least(&self, release: Release) -> bool {
        self.release >= release
    }

    /// Its version code: ShimmerVerObject's ladder, for a Shimmer3 on LogAndStream.
    fn code(&self) -> i32 {
        [
            ((0, 16, 6), 9),
            ((0, 13, 7), 8),
            ((0, 6, 5), 7),
            ((0, 5, 4), 6),
            ((0, 3, 0), 5),
            ((0, 2, 0), 4),
            ((0, 1, 0), 3),
        ]
        .iter()
        .find(|(first, _)| self.release >= *first)
        .map_or(-1, |&(_, code)| code)
    }

    /// The inquiry reply's payload.
    pub fn inquiry(&self) -> Vec<u8> {
        let mut p = self.divider.to_le_bytes().to_vec();
        p.extend_from_slice(&self.setup);
        p.push(self.channels.len() as u8);
        p.push(1); // buffer size
        p.extend_from_slice(&self.channels);
        p
    }

    /// A reply framed as the firmware sends it: its checksum, once turned on.
    fn framed(&self, frame: Vec<u8>) -> Vec<u8> {
        let check = crc(&frame);
        [&frame[..], &check[..self.crc_bytes]].concat()
    }

    /// A setting command (ShimmerBluetooth's single-setting writes): the setting taken, where the
    /// firmware keeps it (the divider, a config setup byte's bits, a chip's registers, or the
    /// sensors, which change the channels the inquiry lists). False for another command.
    fn take_setting(&mut self, w: &[u8]) -> bool {
        let mut bits = |index: usize, shift: u32, mask: u8| {
            let m = mask << shift;
            self.setup[index] = (self.setup[index] & !m) | ((w[1] & mask) << shift);
        };
        match w[0] {
            0x05 => self.divider = u16::from_le_bytes([w[1], w[2]]),
            0x09 => bits(0, 2, 0x03),
            0x46 => bits(0, 0, 0x01),
            0x43 => bits(0, 1, 0x01),
            0x40 => bits(0, 4, 0x0F),
            0x4C => bits(1, 0, 0xFF),
            0x49 => bits(2, 0, 0x03),
            0x3A => bits(2, 2, 0x07),
            0x37 => bits(2, 5, 0x07),
            0x5E => bits(3, 0, 0x01),
            0x21 => bits(3, 1, 0x07),
            0x52 => bits(3, 4, 0x03),
            0x61 => self.exg[w[1] as usize].copy_from_slice(&w[4..14]),
            0x08 => self.channels = channels_for([w[1], w[2], w[3]]),
            _ => return false,
        }
        true
    }

    /// What it answers a command with; nothing for a command its release does not have.
    pub fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        self.requests.push(w.to_vec());
        if self.refuse == Some(w[0]) {
            return self.framed(vec![0xFE]);
        }
        if self.ignore == Some(w[0]) {
            return Vec::new();
        }
        if self.take_setting(w) {
            return self.framed(vec![0xFF]);
        }
        let (major, minor, internal) = self.release;
        let reply = |code: u8, payload: &[u8]| [&[0xFF, code][..], payload].concat();
        let frame = match w[0] {
            0x3F => reply(0x25, &[3]),
            0x2E => {
                let [lo, hi] = major.to_le_bytes();
                reply(0x2F, &[3, 0, lo, hi, minor, internal])
            }
            0x66 if self.code() >= 5 => reply(0x65, &[&[3][..], &self.board].concat()),
            0x8E if self.at_least((0, 5, 4)) => {
                let (size, address) = (w[1] as usize, w[2] as usize | (w[3] as usize) << 8);
                let start = config_start(self.release);
                if address < start || address + size > start + self.config.len() {
                    return Vec::new();
                }
                let at = address - start;
                let data = self.config[at..at + size].to_vec();
                reply(0x8D, &[&[size as u8][..], &data].concat())
            }
            0x8C if self.at_least((0, 5, 4)) => {
                let (size, address) = (w[1] as usize, w[2] as usize | (w[3] as usize) << 8);
                let start = config_start(self.release);
                if address < start || address + size > start + self.config.len() {
                    return Vec::new();
                }
                let at = address - start;
                self.config[at..at + size].copy_from_slice(&w[4..4 + size]);
                vec![0xFF]
            }
            0xA7 if self.code() >= 9 => {
                let payload = [&[23, 0][..], &self.bmp180].concat();
                reply(0xA6, &payload)
            }
            0x2C => reply(0x2D, &self.all_calibration),
            0x59 => reply(0x58, &self.bmp180),
            0xA0 => reply(0x9F, &[&self.bmp180[..], &[23, 24]].concat()),
            0x63 => {
                let chip = w[1] as usize;
                reply(0x62, &[&[10][..], &self.exg[chip]].concat())
            }
            0x9A if self.at_least((0, 6, 7)) => {
                let (size, address) = (w[1] as usize, w[2] as usize | (w[3] as usize) << 8);
                let end = (address + size).min(self.calib_dump.len());
                let data = self.calib_dump[address.min(end)..end].to_vec();
                reply(0x99, &[&[data.len() as u8, w[2], w[3]][..], &data].concat())
            }
            0x72 if self.at_least((0, 5, 2)) => reply(0x8A, &[0x71, self.status]),
            0x95 if self.at_least((0, 5, 9)) => reply(0x8A, &[&[0x94][..], &self.battery].concat()),
            0x01 => reply(0x02, &self.inquiry()),
            0x8B if self.code() >= 8 => {
                self.crc_bytes = w[1] as usize;
                vec![0xFF]
            }
            0x8F | 0x07 | 0x20 | 0x06 => vec![0xFF],
            _ => return Vec::new(),
        };
        self.framed(frame)
    }
}

/// Delivers each write's answer `REPLY_MS` later, ticking whenever a deadline comes first, until
/// `done` holds or nothing is left to do; returns the time then.
pub fn run_until(
    p: &mut Traced,
    dev: &mut OlderShimmer3,
    first: Output,
    mut now: u64,
    done: impl Fn(&Traced) -> bool,
) -> u64 {
    let mut pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>> = BinaryHeap::new();
    let mut order = 0;
    let mut answer = |out: Output, now: u64, pending: &mut BinaryHeap<_>| {
        for w in out.writes {
            let reply = dev.answer(&w);
            if !reply.is_empty() {
                order += 1;
                pending.push(Reverse((now + REPLY_MS, order, reply)));
            }
        }
    };
    answer(first, now, &mut pending);
    while !done(p) && p.state() != State::Failed {
        let next = pending.peek().map(|Reverse((t, _, _))| *t);
        let out = match (next, p.next_deadline()) {
            (Some(t), d) if d.is_none_or(|d| t <= d) => {
                let Reverse((when, _, data)) = pending.pop().unwrap();
                now = now.max(when);
                p.receive(&data, now)
            }
            (_, Some(d)) => {
                now = d;
                p.tick(now)
            }
            _ => break,
        };
        answer(out, now, &mut pending);
    }
    now
}

/// Connects at `start` and runs the handshake against the device until READY, or the protocol
/// fails; returns the time then.
pub fn handshake_older(p: &mut Traced, dev: &mut OlderShimmer3, start: u64) -> u64 {
    let out = p.connect(start);
    run_until(p, dev, out, start, |p| p.state() == State::Ready)
}

/// Runs a call made from READY against the device until the link is READY again with nothing
/// awaited; returns the time then.
pub fn settle(p: &mut Traced, dev: &mut OlderShimmer3, out: Output, now: u64) -> u64 {
    run_until(p, dev, out, now, |p| {
        p.state() == State::Ready && p.next_deadline().is_none_or(|d| d > now + 3000)
    })
}
