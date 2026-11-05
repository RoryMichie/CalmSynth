//! Surge XT's Resonator, ported from Surge's ResonatorEffect.cpp (GPL-3.0-or-later; CREDITS.md,
//! section 1): three resonant filters in parallel, a low, a middle, and a high band, each with its
//! own frequency, resonance, and gain, the sound first bent by an asymmetric waveshaper (Surge's
//! note: it mimics the Polymoog's power supply, which worked only on the positive rail).
//!
//! It runs at twice the host's rate, raised and lowered by Surge's half-rate filter of order 12,
//! steep (fx.rs). Each band is one of Surge's standard filters (filter.rs), chosen by the mode:
//!
//! ```text
//! mode                filter                         rescomp
//! low pass            LP 12 dB, driven               0.75
//! band pass           BP 12 dB, driven (legacy)      0.9
//! band pass + notch   BP 12 dB, driven (legacy)      0.9    band 2 subtracted
//! high pass           HP 12 dB, driven               0.75
//! ```
//!
//! Once a block of 32 (at the host's rate) each band's coefficients are made from its cutoff and
//! its resonance times the mode's rescomp (which keeps it from oscillating by itself), then slid
//! across the block as Surge's filters are. Each sample at the twice rate:
//!
//! ```text
//! x   = asym(x)                       Surge's wst_asym table: shafted tanh(x + 0.5) - its value at 0.5
//! mix = 0
//! for each band i:  mix = soft(mix +- band_i(x) * gain_i)     soft clipped after each band
//! ```
//!
//! The cutoffs (in semitones), resonances, and band gains each pass through Surge's lag (a one-pole
//! of 0.004), stepped every other sample at the twice rate, so 32 times a block; Surge begins each
//! lag at 0 (its `init` instantizes the lags before they have been given anything), so a resonator
//! glides up to its settings over its first few milliseconds, as Surge's does. After lowering, the
//! output gain (dB) and the mix move in Surge's lines with its smoothed targets.
//!
//! Each band's frequency is held, modulation and all, to its own range, as Surge holds it: 60 to
//! 300 Hz, 300 to 1,500 Hz, and 1,500 to 7,500 Hz, or 60 Hz to 7.5 kHz for every band where that
//! frequency's range is extended. Each resonance is held to 0 to 1, or taken as it comes where
//! extended (for safety alone held to 10 either way); each band gain, Surge's amplitude cubed,
//! only stops at 0 (and for safety at 64), as Surge's `amp_to_linear` does. Something not a number
//! is the default.
//!
//! Where it differs from Surge: nothing but rounding; Surge's tables of the waveshapers are drawn
//! here from the same formulas.
//!
//! Tested below: a band rings at its frequency, the band pass + notch mode's middle band is turned
//! over, and the output gain is in dB.

use super::super::common::Lag;
use super::super::db_to_linear;
use super::super::filter::{BP12_LEGACY_DRIVEN, DRIVEN, Design, Lane, Maker, Standard, StandardFilter};
use super::super::fx::{BLOCK, BlockLine, HalfRate, amp_to_linear, soft_lookup};

/// The modes, Surge's.
pub const MODES: &[&str] = &["low pass", "band pass", "band pass + notch", "high pass"];

/// What keeps each mode's resonance from oscillating, Surge's rescomp.
const RESCOMP: [f32; 4] = [0.75, 0.9, 0.9, 0.75];

/// The lowest and highest frequency of every band, Surge's extended range, in semitones from
/// 440 Hz: 60 Hz to 7,500 Hz.
pub const LOWEST: f32 = -34.4936;
pub const HIGHEST: f32 = 49.09578;
/// Each band's own range where not extended, in semitones from 440 Hz: 60 to 300 Hz, 300 to
/// 1,500 Hz, 1,500 to 7,500 Hz, Surge's `ct_freq_reson_band1` to 3.
pub const BANDS: [(f32, f32); 3] = [(LOWEST, -6.6305), (-6.6305, 21.232_65), (21.232_65, HIGHEST)];

/// Which of each band's controls reach past their plain ranges: Surge's extended range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extended {
    /// The frequency reaches from 60 Hz to 7.5 kHz, rather than its band's own range.
    pub frequency: [bool; 3],
    /// The resonance is taken past 0 to 1.
    pub resonance: [bool; 3],
}

impl Default for Extended {
    /// Everything extended, as this resonator had it before it heeded Surge's flags.
    fn default() -> Self {
        Self { frequency: [true; 3], resonance: [true; 3] }
    }
}

/// Surge's `lookup_waveshape(wst_asym, x)`: shafted tanh, `(e^x - e^(-1.2 x)) / (e^x + e^-x)`, of
/// x + 0.5 less its value at 0.5, from its table at 32nds read in a line, and 1 or -1 beyond.
#[inline]
pub fn asym_lookup(x: f32) -> f32 {
    let x = x * 32.0 + 512.0;
    if x.is_nan() {
        return 0.0;
    }
    if x > 1e6 {
        return 1.0;
    }
    if x < -1e6 {
        return -1.0;
    }
    let e = x as i32;
    let a = x - e as f32;
    if e > 0x3fd {
        return 1.0;
    }
    if e < 1 {
        return -1.0;
    }
    (1.0 - a) * asym_entry(e) + a * asym_entry(e + 1)
}

fn asym_entry(i: i32) -> f32 {
    let shafted = |x: f64| (libm::exp(x) - libm::exp(-x * 1.2)) / (libm::exp(x) + libm::exp(-x));
    let x = (f64::from(i & 0x3ff) - 512.0) / 32.0;
    (shafted(x + 0.5) - shafted(0.5)) as f32
}

/// The resonator's controls at a block's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Each band's frequency in hertz, held to its band's range (60 Hz to 7.5 kHz extended).
    pub frequency: [f32; 3],
    /// Each band's resonance, 0 to 1 (beyond is passed on where extended).
    pub resonance: [f32; 3],
    /// Each band's gain as a multiplier, Surge's amplitude cubed; below 0 is 0.
    pub band_gain: [f32; 3],
    /// The output gain in dB.
    pub gain: f32,
    /// The mix, held from -1 to 1 as Surge's.
    pub mix: f32,
}

impl Settings {
    fn finite(self) -> Self {
        let f = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            frequency: self.frequency.map(|x| f(x, 440.0)),
            resonance: self.resonance.map(|x| f(x, 0.0).clamp(-10.0, 10.0)),
            band_gain: self.band_gain.map(|x| f(x, 0.0).clamp(0.0, 64.0)),
            gain: f(self.gain, 0.0).clamp(-96.0, 96.0),
            mix: f(self.mix, 1.0),
        }
    }
}

/// Surge XT's Resonator, both sides.
#[derive(Clone, Debug)]
pub struct Resonator {
    mode: usize,
    extended: Extended,
    filter: StandardFilter,
    rate_os: f32,
    half_in: HalfRate,
    half_out: HalfRate,
    makers: [[Maker; 2]; 3],
    lanes: [[Lane; 2]; 3],
    cutoff: [Lag; 3],
    resonance: [Lag; 3],
    band_gain: [Lag; 3],
    gain: BlockLine,
    mix: BlockLine,
    /// Samples into the block.
    at: usize,
}

impl Resonator {
    /// A resonator in `mode` (an index of [`MODES`]), its bands' ranges `extended` or not, at the
    /// host's `rate`.
    pub fn new(mode: usize, extended: Extended, rate: f64) -> Self {
        let mode = mode.min(MODES.len() - 1);
        let filter = match mode {
            0 => StandardFilter::new(Standard::Lp12, DRIVEN),
            3 => StandardFilter::new(Standard::Hp12, DRIVEN),
            _ => StandardFilter::new(Standard::Bp12, BP12_LEGACY_DRIVEN),
        };
        let lag = || {
            let mut lag = Lag::new(0.004);
            lag.instantize();
            lag
        };
        let mut gain = BlockLine::default();
        gain.set_target_instant(1.0);
        let mut mix = BlockLine::default();
        mix.set_target_instant(1.0);
        Self {
            mode,
            extended,
            filter,
            rate_os: (2.0 * rate) as f32,
            half_in: HalfRate::new(6, true),
            half_out: HalfRate::new(6, true),
            makers: [[Maker::default(); 2]; 3],
            lanes: [[Lane::default(); 2]; 3],
            cutoff: [lag(); 3],
            resonance: [lag(); 3],
            band_gain: [lag(); 3],
            gain,
            mix,
            at: 0,
        }
    }

    /// As new, without allocating.
    pub fn clear(&mut self) {
        *self = Self::new(self.mode, self.extended, f64::from(self.rate_os) / 2.0);
    }

    /// Whether the next sample begins a block, when the settings are taken.
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    fn begin_block(&mut self, settings: &Settings) {
        let s = settings.finite();
        for i in 0..3 {
            let (lowest, highest) = if self.extended.frequency[i] { (LOWEST, HIGHEST) } else { BANDS[i] };
            let semitones = super::super::filter::semitones_of(s.frequency[i]).clamp(lowest, highest);
            self.cutoff[i].set(semitones);
            let resonance = if self.extended.resonance[i] { s.resonance[i] } else { s.resonance[i].clamp(0.0, 1.0) };
            self.resonance[i].set(resonance);
            self.band_gain[i].set(s.band_gain[i]);
        }
        for e in 0..3 {
            for c in 0..2 {
                let (maker, lane) = (&mut self.makers[e][c], &mut self.lanes[e][c]);
                maker.c = lane.c;
                self.filter.make(maker, self.cutoff[e].v, self.resonance[e].v * RESCOMP[self.mode], self.rate_os);
                lane.c = maker.c;
                lane.dc = maker.dc;
            }
        }
        self.gain.set_target_smoothed(db_to_linear(s.gain));
        self.mix.set_target_smoothed(s.mix.clamp(-1.0, 1.0));
    }

    /// One sample of both sides; `settings` is read only where a block begins.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if self.at == 0 {
            self.begin_block(settings);
        }
        let (high_l, high_r) = self.half_in.up(x[0], x[1]);
        let mut out = [[0.0f32; 2]; 2];
        for s in 0..2 {
            let input = [asym_lookup(high_l[s]), asym_lookup(high_r[s])];
            let mut bands = [[0.0f32; 3]; 2];
            for c in 0..2 {
                for e in 0..3 {
                    bands[c][e] = self.filter.process(&mut self.lanes[e][c], &mut [], input[c], self.rate_os);
                }
            }
            let mut mixed = [0.0f32; 2];
            for i in 0..3 {
                for c in 0..2 {
                    if self.mode == 2 && i == 1 {
                        mixed[c] -= bands[c][i] * self.band_gain[i].v;
                    } else {
                        mixed[c] += bands[c][i] * self.band_gain[i].v;
                    }
                    mixed[c] = soft_lookup(mixed[c]);
                }
                // Surge's lags step at the host's rate's blocks, so every other sample here.
                if s == 0 {
                    self.cutoff[i].process();
                    self.resonance[i].process();
                    self.band_gain[i].process();
                }
            }
            out[0][s] = mixed[0];
            out[1][s] = mixed[1];
        }
        let (l, r) = self.half_out.down(out[0], out[1]);
        let k = self.at;
        let g = self.gain.at(k);
        let wet = [l * g, r * g];
        let y = [self.mix.fade(k, x[0], wet[0]), self.mix.fade(k, x[1], wet[1])];
        self.at = (self.at + 1) % BLOCK;
        y
    }
}

/// Surge's amplitude parameter (0 to 1) as the band gain it sets, for the importer.
pub fn band_gain_of(amplitude: f32) -> f32 {
    amp_to_linear(amplitude)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn settings(mode_band: usize, hz: f32) -> Settings {
        let mut band_gain = [0.0; 3];
        band_gain[mode_band] = 0.5;
        Settings { frequency: [150.0, 700.0, hz], resonance: [0.75; 3], band_gain, gain: 0.0, mix: 1.0 }
    }

    /// The level of a quiet sine at `hertz` through it, over the second half of a second.
    fn level(mode: usize, s: &Settings, hertz: f64) -> f64 {
        let mut r = Resonator::new(mode, Extended::default(), RATE);
        let n = 48_000;
        let mut sum = 0.0;
        for k in 0..n {
            let x = 0.05 * (2.0 * std::f64::consts::PI * hertz * k as f64 / RATE).sin() as f32;
            let [y, _] = r.next([x, x], s);
            if k >= n / 2 {
                sum += f64::from(y) * f64::from(y);
            }
        }
        (sum / (n / 2) as f64).sqrt()
    }

    #[test]
    fn a_band_rings_at_its_frequency() {
        let s = settings(2, 3_000.0);
        let at = level(1, &s, 3_000.0);
        let off = level(1, &s, 1_000.0);
        assert!(at > 3.0 * off, "{at} {off}");
    }

    /// In band pass + notch, the middle band is subtracted: with the low and middle bands at the
    /// same frequency and gain they cancel.
    #[test]
    fn the_notch_mode_turns_the_middle_band_over() {
        let s = Settings {
            frequency: [300.0, 300.0, 3_500.0],
            resonance: [0.5; 3],
            band_gain: [0.5, 0.5, 0.0],
            gain: 0.0,
            mix: 1.0,
        };
        let plain = level(1, &s, 300.0);
        let notched = level(2, &s, 300.0);
        assert!(notched < 0.05 * plain, "{notched} {plain}");
    }

    #[test]
    fn the_gain_is_in_decibels() {
        let mut s = settings(1, 3_000.0);
        let unity = level(1, &s, 700.0);
        s.gain = -6.0;
        let less = level(1, &s, 700.0);
        assert!((20.0 * (less / unity).log10() + 6.0).abs() < 0.3, "{unity} {less}");
    }

    #[test]
    fn the_asym_table_is_shafted_tanh() {
        assert!(asym_lookup(0.0).abs() < 1e-6);
        let shafted = |x: f64| (x.exp() - (-x * 1.2).exp()) / (x.exp() + (-x).exp());
        for x in [-1.0f64, 0.3, 2.0] {
            let expected = shafted(x + 0.5) - shafted(0.5);
            assert!((f64::from(asym_lookup(x as f32)) - expected).abs() < 2e-3, "{x}");
        }
    }
}
