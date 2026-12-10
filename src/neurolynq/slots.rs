//! Slot arithmetic for NeuroLynQ's time-slotted replies, and the window measured back from them.
//!
//! A node answers a broadcast `(low byte of its address - 1) x window` after it arrives, and an
//! addressed command at once (shimmerGQ-firmware `SR56_GQ_802154/main.c:2929-2930`,
//! `my_addr = storedConfig[NV_RADIO_MYADDR_L]; responseDelay = radioWindowSize * (my_addr - 1)`;
//! :3155). The Span is address 0 and never answers on the air. The window is in ticks of the
//! 32768 Hz slot clock: 131 (4 ms) as the NeuroLynQ application writes it, 819 (25 ms) as the
//! older ConsensysGQ did. `radio` holds the arithmetic a Span session needs (`slot_index`,
//! `addresses_collide`, `sweep_ms`); this module adds what a host plans and measures with.
//!
//! **A fit is not a measurement until its residual says so.** `infer_window_ms` fits reply
//! offsets against slot index by least squares, and a least-squares fit answers any input. Two
//! nodes one slot apart, 3.998 ms apart on the air, were seen 0 ms, about 1 ms and about 16 ms
//! apart through an FT2232H with its latency timer at 16 ms, the USB frame boundary falling
//! before, between or after them: not one observation near the truth, a fitted window of 5.2 ms
//! and a residual of 5.2 ms. With the latency timer at 1 ms the same polls fit 3.975 ms with a
//! residual of 0.315 ms (`tests/neurolynq_plan.rs` holds both captures).

use super::radio::window_ticks_from_seconds;
pub use super::radio::{addresses_collide, slot_index, window_ms_from_ticks, SLOT_CLOCK_HZ};

/// A window in ticks of the slot clock, from milliseconds, truncated as the Java host converts it
/// (SpanManager.getRadioResponseWindowInTics, `(int)(seconds * SPAN_CLOCK_FREQ)`): 4 ms is 131
/// ticks and 25 ms 819. Past 65535 ticks it saturates, and a negative or NaN window is 0.
pub fn ticks_from_window_ms(window_ms: f64) -> u16 {
    window_ticks_from_seconds(window_ms / 1000.0)
}

/// When a node answers a broadcast, in milliseconds after it: its slot times the window. None for
/// an address whose low byte is 0, which has no slot.
pub fn expected_slot_offset_ms(address: u16, window_ms: f64) -> Option<f64> {
    slot_index(address).map(|i| f64::from(i) * window_ms)
}

/// How long a broadcast's answers from these nodes take: the last occupied slot's start plus one
/// window, in milliseconds; 0 when none of them has a slot. `radio::sweep_ms` is the same span in
/// whole milliseconds from the highest address, as a Span session waits it out.
pub fn sweep_duration_ms(addresses: &[u16], window_ms: f64) -> f64 {
    match addresses.iter().filter_map(|&a| slot_index(a)).max() {
        Some(last) => (f64::from(last) + 1.0) * window_ms,
        None => 0.0,
    }
}

/// One reply measured: the node, and how long after the request it arrived.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotObservation {
    pub address: u16,
    pub offset_ms: f64,
}

/// What `infer_window_ms` measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotFit {
    /// The fitted slope: milliseconds per slot.
    pub window_ms: f64,
    /// The fitted offset of slot 0: the fixed host-to-Span-to-air-and-back delay.
    pub intercept_ms: f64,
    /// How many distinct slots the observations came from.
    pub slots: usize,
    /// The root mean square of the residuals: 0 for a perfect line, and of the order of the
    /// window or more when the timing is too coarse to measure it. Check it before believing
    /// `window_ms`.
    pub residual_ms: f64,
}

/// The window in force, fitted from reply offsets by least squares: `offset = intercept + window x
/// slot`. The intercept takes up the fixed pipeline delay, so replies from two slots at least are
/// needed. An observation whose address has no slot, or whose offset is not finite, is left out.
/// None when fewer than two slots remain. Medians per node make a better input than raw samples
/// when the arrival jitter is heavy-tailed, as USB's is.
pub fn infer_window_ms(observations: &[SlotObservation]) -> Option<SlotFit> {
    let mut n = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut used: Vec<(f64, f64)> = Vec::new();
    let mut slots: Vec<u8> = Vec::new();
    for o in observations {
        let Some(slot) = slot_index(o.address) else {
            continue;
        };
        if !o.offset_ms.is_finite() {
            continue;
        }
        if !slots.contains(&slot) {
            slots.push(slot);
        }
        let x = f64::from(slot);
        used.push((x, o.offset_ms));
        n += 1.0;
        sx += x;
        sy += o.offset_ms;
        sxx += x * x;
        sxy += x * o.offset_ms;
    }
    if slots.len() < 2 {
        return None;
    }
    let denominator = n * sxx - sx * sx;
    if denominator == 0.0 {
        return None;
    }
    let window_ms = (n * sxy - sx * sy) / denominator;
    let intercept_ms = (sy - window_ms * sx) / n;
    let mut squares = 0.0;
    for &(x, y) in &used {
        let residual = y - (intercept_ms + window_ms * x);
        squares += residual * residual;
    }
    Some(SlotFit {
        window_ms,
        intercept_ms,
        slots: slots.len(),
        residual_ms: (squares / used.len() as f64).sqrt(),
    })
}
