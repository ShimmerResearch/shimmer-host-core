//! Choosing a trial's channels: the band surveyed on a Span, the sixteen 802.15.4 channels rated
//! from it, and each Span given the quietest channel it is allowed, as the NeuroLynQ desktop
//! application does when a trial starts.
//!
//! **Not one sweep.** A single SPECTRUM_SCAN mostly reads the noise floor and misses a bursty
//! neighbour that is quiet at the instant it looked. The application re-sends the ordinary READ
//! SPECTRUM_SCAN until it has more than 200 sweeps, and takes the 99th percentile of each
//! frequency, a near-peak (`SpectrumAccumulator`). There is no firmware mode behind it: the Span
//! answers each read alike (shimmerGQ-firmware `SR9_SPAN/main.c:450-465`). 201 sweeps of a real
//! room took nine seconds, and picked a channel 10 dB quieter than the first sweep alone did
//! (`tests/data/neurolynq_channel_survey.txt`).
//!
//! **A channel is rated across its occupied bandwidth.** An 802.15.4 channel is about 2 MHz wide,
//! so a transmitter 1 MHz off its centre is inside it. The rating is the loudest of the centre and
//! the points 1 MHz either side (`ChannelSurveyEntry::occupied_dbm`), and a channel with any of
//! them unmeasured is unrated. A channel whose centre read -83 dBm had -19 dBm 1 MHz below it;
//! rated by its centre, it was chosen, and the trial on it lost 2 to 2.5 % of its packets where a
//! clean channel lost 1 %. `ChannelMetric::Centre` rates by the centre alone, as the application
//! did before.
//!
//! **The ranking.** Quietest first; a channel without a rating after every one with; a tie to 15,
//! 20, 25 or 26, which fall between Wi-Fi channels 1, 6 and 11, then to the lower channel. Ties are
//! common at the Span's 1 dB resolution: a real sweep had seven channels level.
//!
//! The Java the application runs is the reference: ConsensysApi's
//! `managers.spanManager.SpanManager` (`DEFAULT_SPECTRUM_SAMLES_TO_GET`,
//! `performSpectrumAnalyserCalculations`, `internalAssignBestChannelsToSpans`) and
//! `SpectrumAnalyzerResultsDetails` (`getChannelRating`, `isAnyChannelRated`,
//! `sortSpectrumResultsArray`), as on Shimmer-Advance-API's DEV-1047 channel analysis branch at
//! `a8d0f82a`. It takes the percentile of the dBm, where this takes it of the raw readings and
//! then applies the offset; the two differ only in rounding.

use super::radio::{
    channel_centre_mhz, CHANNEL_MAX, CHANNEL_MIN, RSSI_NO_READING, RSSI_OFFSET_DBM,
    SPECTRUM_POINTS, SPECTRUM_START_MHZ,
};
use std::cmp::Ordering;

/// The sweeps the application waits for before it ranks: more than this many, so the survey
/// completes on the 201st (SpanManager.java `DEFAULT_SPECTRUM_SAMLES_TO_GET = 200`).
pub const SURVEY_SAMPLES_TO_GET: u32 = 200;
/// The percentile it takes of each frequency's readings (`getPercentile(99)`).
pub const SURVEY_PERCENTILE: f64 = 99.0;
/// A frequency with readings in fewer than this share of the sweeps has no rating
/// (`MIN_SHARE_OF_SCANS_WITH_A_READING`).
pub const SURVEY_MIN_SHARE_WITH_A_READING: f64 = 0.5;
/// The channels a tie goes to, in this order (`CHANNELS_PREFERRED_ON_A_TIE`).
pub const CHANNELS_PREFERRED_ON_A_TIE: [u8; 4] = [15, 20, 25, 26];

/// What a channel is ranked by; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChannelMetric {
    /// The loudest of the centre and 1 MHz either side (`getChannelRating`).
    #[default]
    Occupied = 0,
    /// The centre frequency alone, as the application rated before.
    Centre = 1,
}

impl ChannelMetric {
    pub fn of_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(ChannelMetric::Occupied),
            1 => Some(ChannelMetric::Centre),
            _ => None,
        }
    }
}

/// The channels a selection may use, and what it ranks them by. The application keeps a list of
/// the channels it may use and skips the rest: a regulatory limit, or a channel kept for something
/// else.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelSelection {
    /// None: every channel, 11 to 26.
    pub allowed: Option<Vec<u8>>,
    pub metric: ChannelMetric,
}

impl ChannelSelection {
    fn allows(&self, channel: u8) -> bool {
        self.allowed.as_ref().is_none_or(|a| a.contains(&channel))
    }
}

/// A spectrum: one reading per MHz from 2400 MHz, as a SPECTRUM_SCAN gives it or as a survey
/// reduces many. A point the Span could not measure has no reading.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    raw: Vec<Option<f64>>,
    dbm: Vec<Option<f64>>,
}

impl Spectrum {
    /// From a SPECTRUM_SCAN reply's payload: its first `SPECTRUM_POINTS` bytes, each a signed RSSI
    /// (`radio::spectrum_dbm`). None if fewer came.
    pub fn from_payload(payload: &[u8]) -> Option<Self> {
        let points = payload.get(..SPECTRUM_POINTS)?;
        let raw: Vec<Option<f64>> = points
            .iter()
            .map(|&b| (b as i8 != RSSI_NO_READING).then(|| f64::from(b as i8)))
            .collect();
        Some(Spectrum::from_raw(raw))
    }

    /// From readings in dBm, None (or NaN) for a point not measured, as a Span session's
    /// `SpanEvent::Spectrum` and the C ABI's SPECTRUM event give them. Refused when there are fewer
    /// than `SPECTRUM_POINTS`: rating the high channels from nothing would be worse.
    pub fn from_dbm(points: &[Option<f64>]) -> Result<Self, String> {
        if points.len() < SPECTRUM_POINTS {
            return Err(format!(
                "spectrum too short: {} points, expected {}",
                points.len(),
                SPECTRUM_POINTS
            ));
        }
        let offset = f64::from(RSSI_OFFSET_DBM);
        let mut raw = Vec::with_capacity(points.len());
        let mut dbm = Vec::with_capacity(points.len());
        for point in points {
            let reading = point
                .filter(|d| !d.is_nan())
                .filter(|d| d - offset != f64::from(RSSI_NO_READING));
            raw.push(reading.map(|d| d - offset));
            dbm.push(reading);
        }
        Ok(Spectrum { raw, dbm })
    }

    /// From `SpanEvent::Spectrum`'s points.
    pub fn from_event(points: &[Option<i16>]) -> Result<Self, String> {
        let dbm: Vec<Option<f64>> = points.iter().map(|p| p.map(f64::from)).collect();
        Spectrum::from_dbm(&dbm)
    }

    /// From raw readings, before the RSSI offset; the dBm are each plus `RSSI_OFFSET_DBM`.
    fn from_raw(raw: Vec<Option<f64>>) -> Self {
        let offset = f64::from(RSSI_OFFSET_DBM);
        let dbm = raw.iter().map(|r| r.map(|r| r + offset)).collect();
        Spectrum { raw, dbm }
    }

    pub fn len(&self) -> usize {
        self.dbm.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dbm.is_empty()
    }

    /// The reading at point `i` in dBm, or None: not measured, or past the end.
    pub fn dbm(&self, i: usize) -> Option<f64> {
        self.dbm.get(i).copied().flatten()
    }

    /// The same before the RSSI offset.
    pub fn raw(&self, i: usize) -> Option<f64> {
        self.raw.get(i).copied().flatten()
    }

    /// Every point in dBm.
    pub fn dbm_points(&self) -> &[Option<f64>] {
        &self.dbm
    }
}

/// A channel's centre frequency in MHz: 2405 + 5 x (channel - 11).
pub fn channel_frequency_mhz(channel: u8) -> u16 {
    channel_centre_mhz(channel)
}

/// The point of a spectrum at a channel's centre frequency: 5 for channel 11, 80 for 26.
pub fn channel_scan_index(channel: u8) -> usize {
    usize::from(channel_frequency_mhz(channel) - SPECTRUM_START_MHZ)
}

/// The percentile as Apache Commons Math's `Percentile` takes it in its default LEGACY estimation,
/// which `DescriptiveStatistics.getPercentile` uses: `pos = p x (n + 1) / 100`; the least value
/// when `pos` is under 1, the greatest when it is `n` or more, and otherwise the values at
/// `floor(pos)` and the one after it (counted from 1) interpolated. NaN for no values, and for a
/// `p` Commons Math refuses: one not above 0 and at most 100, NaN included (`is_percentile`). At
/// the application's 201 sweeps, `pos` is 199.98: one loud sweep among them never reaches the
/// result, and two do.
pub fn percentile_legacy(values: &[f64], p: f64) -> f64 {
    let n = values.len();
    if !is_percentile(p) {
        return f64::NAN;
    }
    match n {
        0 => return f64::NAN,
        1 => return values[0],
        _ => {}
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let pos = p * (n as f64 + 1.0) / 100.0;
    if pos < 1.0 {
        return sorted[0];
    }
    if pos >= n as f64 {
        return sorted[n - 1];
    }
    let floor = pos.floor();
    let lower = sorted[floor as usize - 1];
    let upper = sorted[floor as usize];
    lower + (pos - floor) * (upper - lower)
}

/// Whether `p` is a percentile Commons Math takes: above 0 and at most 100 (`Percentile`'s
/// `setQuantile` refuses any other, NaN included).
pub fn is_percentile(p: f64) -> bool {
    p > 0.0 && p <= 100.0
}

/// Sweeps gathered and reduced as the application does: each frequency's readings kept, a point
/// not measured left out rather than counted as the quietest, and each frequency reduced to its
/// percentile.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumAccumulator {
    samples_to_get: u32,
    percentile: f64,
    per_frequency: Vec<Vec<f64>>,
    sweeps: u32,
}

impl Default for SpectrumAccumulator {
    /// The application's: 200 sweeps and the 99th percentile.
    fn default() -> Self {
        SpectrumAccumulator::new(SURVEY_SAMPLES_TO_GET, SURVEY_PERCENTILE)
    }
}

impl SpectrumAccumulator {
    pub fn new(samples_to_get: u32, percentile: f64) -> Self {
        SpectrumAccumulator {
            samples_to_get,
            percentile,
            per_frequency: Vec::new(),
            sweeps: 0,
        }
    }

    pub fn samples_to_get(&self) -> u32 {
        self.samples_to_get
    }

    pub fn percentile(&self) -> f64 {
        self.percentile
    }

    /// The sweeps added so far.
    pub fn sweeps(&self) -> u32 {
        self.sweeps
    }

    /// Whether there are enough: more than `samples_to_get`, as the application tests it, so on
    /// the 201st sweep by default.
    pub fn is_complete(&self) -> bool {
        self.sweeps > self.samples_to_get
    }

    /// How far along it is, 0 to 1, for a progress bar.
    pub fn progress(&self) -> f64 {
        (f64::from(self.sweeps) / (f64::from(self.samples_to_get) + 1.0)).min(1.0)
    }

    /// One more sweep. Refused if it has a different number of points from those before: a
    /// ragged set would weigh the frequencies present more often more heavily.
    pub fn add(&mut self, sweep: &Spectrum) -> Result<(), String> {
        if self.per_frequency.is_empty() {
            self.per_frequency = vec![Vec::new(); sweep.len()];
        } else if sweep.len() != self.per_frequency.len() {
            return Err(format!(
                "spectrum sweep has {} points, but earlier sweeps had {}",
                sweep.len(),
                self.per_frequency.len()
            ));
        }
        for (i, readings) in self.per_frequency.iter_mut().enumerate() {
            if let Some(raw) = sweep.raw(i) {
                readings.push(raw);
            }
        }
        self.sweeps += 1;
        Ok(())
    }

    /// Each frequency reduced to its percentile, as a spectrum the ranking takes. A frequency with
    /// readings in fewer than half the sweeps has none. It may be taken before `is_complete`: a
    /// partial survey is informative, but it is not what the application ranks on. Refused before
    /// the first sweep.
    pub fn reduce(&self) -> Result<Spectrum, String> {
        if self.sweeps == 0 {
            return Err("no sweeps accumulated".to_string());
        }
        let least = f64::from(self.sweeps) * SURVEY_MIN_SHARE_WITH_A_READING;
        let raw = self
            .per_frequency
            .iter()
            .map(|readings| {
                ((readings.len() as f64) >= least)
                    .then(|| percentile_legacy(readings, self.percentile))
            })
            .collect();
        Ok(Spectrum::from_raw(raw))
    }
}

/// One channel as a spectrum rates it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelSurveyEntry {
    /// 11 to 26.
    pub channel: u8,
    pub frequency_mhz: u16,
    /// Its centre's point in the spectrum.
    pub scan_index: usize,
    /// The centre's reading in dBm, which the application ranked by before; None if not measured.
    pub rssi_dbm: Option<f64>,
    /// The same before the RSSI offset.
    pub rssi_raw: Option<f64>,
    /// The centre and 2 MHz either side, in dBm, lowest frequency first: always five points for
    /// channels 11 to 26. The points 2 MHz out are the next channel's skirt, which the rating
    /// leaves out.
    pub neighbourhood_dbm: Vec<Option<f64>>,
    /// The rating: the loudest of the centre and 1 MHz either side, in dBm; None if any of them
    /// was not measured. The loudest rather than the mean, since one hot carrier anywhere in the
    /// channel is what corrupts a packet.
    pub occupied_dbm: Option<f64>,
}

impl ChannelSurveyEntry {
    /// The value it is ranked by.
    pub fn rating(&self, metric: ChannelMetric) -> Option<f64> {
        match metric {
            ChannelMetric::Occupied => self.occupied_dbm,
            ChannelMetric::Centre => self.rssi_dbm,
        }
    }
}

/// Every channel, 11 to 26 in order, as the spectrum rates it.
pub fn survey_channels(spectrum: &Spectrum) -> Vec<ChannelSurveyEntry> {
    (CHANNEL_MIN..=CHANNEL_MAX)
        .map(|channel| {
            let centre = channel_scan_index(channel);
            let at = |offset: isize| {
                centre
                    .checked_add_signed(offset)
                    .filter(|&i| i < spectrum.len())
                    .map(|i| spectrum.dbm(i))
            };
            let neighbourhood_dbm = (-2..=2).filter_map(at).collect();
            let mut occupied_dbm = spectrum.dbm(centre);
            for offset in [-1, 1] {
                if let Some(point) = at(offset) {
                    occupied_dbm = match (occupied_dbm, point) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        _ => None,
                    };
                }
            }
            ChannelSurveyEntry {
                channel,
                frequency_mhz: channel_frequency_mhz(channel),
                scan_index: centre,
                rssi_dbm: spectrum.dbm(centre),
                rssi_raw: spectrum.raw(centre),
                neighbourhood_dbm,
                occupied_dbm,
            }
        })
        .collect()
}

/// Where a channel goes on a tie: 15, 20, 25 and 26 first, then the rest in order.
fn tie_break_order(channel: u8) -> usize {
    CHANNELS_PREFERRED_ON_A_TIE
        .iter()
        .position(|&c| c == channel)
        .unwrap_or(CHANNELS_PREFERRED_ON_A_TIE.len() + usize::from(channel))
}

/// Quietest first, and a channel without a rating after every one with.
fn compare_ratings(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The channels the selection allows, quietest first.
pub fn rank_channels(spectrum: &Spectrum, selection: &ChannelSelection) -> Vec<ChannelSurveyEntry> {
    let mut ranked: Vec<ChannelSurveyEntry> = survey_channels(spectrum)
        .into_iter()
        .filter(|e| selection.allows(e.channel))
        .collect();
    ranked.sort_by(|a, b| {
        compare_ratings(a.rating(selection.metric), b.rating(selection.metric))
            .then_with(|| tie_break_order(a.channel).cmp(&tie_break_order(b.channel)))
    });
    ranked
}

/// Whether the spectrum rates any channel. It rates none when no real reading came back (the
/// nRF52840 Span sends every point unmeasured when it had to abort a scan), and then the
/// application assigns no channel and says so (SpanManager's spectrum handler: "no real readings
/// came back, so no channel is rated", `mIsSpectrumScanFailed`).
pub fn is_any_channel_rated(spectrum: &Spectrum, metric: ChannelMetric) -> bool {
    survey_channels(spectrum)
        .iter()
        .any(|e| e.rating(metric).is_some())
}

/// The channel a trial would give a single Span: None if the selection allows none, or the
/// spectrum rates none.
pub fn quietest_channel(
    spectrum: &Spectrum,
    selection: &ChannelSelection,
) -> Option<ChannelSurveyEntry> {
    assign_channels(spectrum, 1, selection).pop().flatten()
}

/// A channel for each of `span_count` Spans, in the order they pick: one cursor walks the ranking,
/// so each Span gets a different channel (`internalAssignBestChannelsToSpans`). The ranking holds
/// every allowed channel, the ones without a rating last, so past the rated channels a Span gets
/// an unrated one, as the application's does; its entry has no rating. A Span gets None once the
/// ranking runs out, and every Span does when the spectrum rates no channel.
pub fn assign_channels(
    spectrum: &Spectrum,
    span_count: usize,
    selection: &ChannelSelection,
) -> Vec<Option<ChannelSurveyEntry>> {
    let mut ranked = if is_any_channel_rated(spectrum, selection.metric) {
        rank_channels(spectrum, selection).into_iter()
    } else {
        Vec::new().into_iter()
    };
    (0..span_count).map(|_| ranked.next()).collect()
}
