//! Surge XT's per-voice filter block: filter 1, the waveshaper, and filter 2 in one of Surge's
//! eight configurations, with the filter balance, the feedback, the amp's gain inside the loop,
//! and the scene's pan and width after it, all at twice the host's rate, a sample at a time.
//! Ported from Surge's QuadFilterChain.cpp (ProcessFBQuad, each configuration with and without
//! each filter and the waveshaper) and SurgeVoice.cpp (SetQFB and calc_ctrldata, which work the
//! controls out once a block) (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Surge's voice hands the block two sounds, DL and DR: what its oscillator mixer routes to filter
//! 1 and to filter 2 (in Stereo and Wide, the left and the right). Once a block of 64 samples the
//! voice works out, from its controls:
//!
//! ```text
//! Mix1, Mix2  = min(1, 1 - balance), min(1, 1 + balance)      Serial 1-3, Ring, Wide
//!             = 0.5 - 0.5 balance,  0.5 + 0.5 balance         Dual 1-2, Stereo
//! FB          = feedback;  Drive = the waveshaper's drive as a gain
//! Gain        = the amp's gain (Surge: db(VCA gain + velocity term) times the amp envelope)
//! amp         = volume, times 2/3 in Wide and 4/3 in Stereo
//! pan1        = pan held to -1..1; in Stereo and Wide pan2 = pan1 + width, pan1 -= width
//! OutL, OutR  = amp megapanL(pan1), amp megapanR(pan1);  Out2L, Out2R likewise of pan2
//! megapanL(p) = 1 - 0.75 p - 0.25 p^2, megapanR(p) = 1 + 0.75 p - 0.25 p^2, p held to -2..2
//! ```
//!
//! and each of these moves in a straight line across the block from the last block's value, a
//! 64th each sample, stepped before it is used (and only where the configuration uses it, as
//! Surge steps it); each filter's coefficients are made from its cutoff and resonance and slid
//! as filter_unit.rs says. Then each sample, Serial 2 for one:
//!
//! ```text
//! input = DL + softclip(FB fb)              softclip(x) = x - 4/27 x^3, x held to -1.5..1.5
//! x = filter1(input);  x = shape(0.5 (lpf + x))      the waveshaper, its input smoothed
//! x = input (1 - Mix1) + x Mix1             (where filter 1 or the shaper is on)
//! y = filter2(x + DR)
//! x = x (1 - Mix2) + y Mix2
//! out = x Gain;  fb = out;  left, right = out OutL, out OutR
//! ```
//!
//! Serial 1 is Serial 2 without the feedback. Serial 3 takes its output after filter 1, the shaper,
//! and the gain, and feeds back what filter 2 makes of that and DR, so filter 2 is heard only
//! through the feedback. Dual 1 runs DL + fb through filter 1 and DR + fb through filter 2, mixes
//! them by Mix1 and Mix2 and shapes the mix; Dual 2 shapes filter 1's alone before the mix. Ring
//! multiplies the two balanced mixes, ((1 - Mix1) y + Mix1 x)((1 - Mix2) x + Mix2 y), and shapes the
//! product. Stereo is Dual's two paths each shaped by its own waveshaper (unsmoothed), filter 1's
//! panned by pan1 and filter 2's by pan2, both fed back as their sum. Wide is Serial 2 twice, the
//! left from DL and the right from DR, each with its own filter states, waveshaper, and feedback,
//! sharing their controls, panned as Stereo. Filter 1 and filter 2 off, or the shaper off, leave
//! their stages out as Surge's code does (in Serial 1 to 3 and Wide that takes the balance's
//! first mix with them).
//!
//! Filter 2's cutoff may be an offset from filter 1's (Surge's Filter 2 Offset Mode): its
//! semitones added to filter 1's, here its frequency multiplied by filter 1's over 440 Hz. Its
//! resonance may be filter 1's (Link Resonance).
//!
//! Surge's amp is `0.5 amp_to_linear(volume)`. Its comment says the halfband that brings the scene
//! down has a gain of 2, which the 0.5 undoes; but sst-filters' HalfRateFilter::process_block_D2
//! now ends by halving, so its gain is 1 and the 0.5 is heard: a scene is 6 dB below its volume.
//! Here the 0.5 is kept, and the block brought down by a halfband of gain 1
//! (calmsynth_dsp::oversample). Without it every imported preset was 6 dB louder than Surge's
//! (found by the sweep of every preset, 5 November 2026).
//!
//! Where it differs from Surge: a voice's first block begins
//! its lines at their own values, where Surge's begins them at values it works out as the voice is
//! made, a block of its envelopes earlier. Surge runs four voices at once in SIMD; here one. A
//! sound, a control, or a feedback that is not a number is taken as 0 (the feedback line begun
//! again), against its poisoning the voice.
//!
//! Tested below: each configuration's signal flow with the filters off (Serial 1 the sum, Serial 3's
//! filter 2 heard only through the feedback, Dual's balance, Ring's product, Stereo's and Wide's
//! sides), the feedback's soft clip, the lines across a block, and a filter heard in each place.

use super::BLOCK_OS;
use super::comb::softclip;
use super::filter_types::{FilterUnit, Model};
use super::filter_unit::Controls as UnitControls;
use super::scene_waveshaper::SceneWaveshaper;
use super::waveshapers::Shape;

/// Surge's filter configurations, in its order (`filter_config`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Configuration {
    Serial1,
    Serial2,
    Serial3,
    Dual1,
    Dual2,
    Stereo,
    Ring,
    Wide,
}

impl Configuration {
    pub const ALL: [Configuration; 8] =
        [Self::Serial1, Self::Serial2, Self::Serial3, Self::Dual1, Self::Dual2, Self::Stereo, Self::Ring, Self::Wide];

    /// Surge's names, `fbc_names`.
    pub const NAMES: [&'static str; 8] =
        ["Serial 1", "Serial 2", "Serial 3", "Dual 1", "Dual 2", "Stereo", "Ring", "Wide"];

    /// Whether its waveshaper's input is smoothed by a one-pole, as Surge's is in all but Stereo
    /// and Wide.
    pub fn smooths(self) -> bool {
        !matches!(self, Self::Stereo | Self::Wide)
    }
}

/// What the block is, fixed while it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub configuration: Configuration,
    /// Filter 1 and filter 2, or none for Off.
    pub filters: [Option<Model>; 2],
    pub shape: Shape,
    /// Filter 2's cutoff an offset from filter 1's, Surge's Filter 2 Offset Mode.
    pub offset: bool,
    /// Filter 2 at filter 1's resonance, Surge's Link Resonance.
    pub link_resonance: bool,
}

/// What the block takes once a block: each control in the units the module gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Each filter's cutoff in hertz, left and right: the right is heard only by Wide's right
    /// filters, so with the two the same it is Surge's.
    pub cutoff: [[f32; 2]; 2],
    /// Each filter's resonance, 0 to 1.
    pub resonance: [f32; 2],
    /// The filter balance, -1 to 1.
    pub balance: f32,
    /// The feedback, -4 to 4 (Surge's -100% to 100%, four times that extended).
    pub feedback: f32,
    /// The waveshaper's drive, a gain.
    pub drive: f32,
    /// The amp's gain inside the loop, a multiplier.
    pub gain: f32,
    /// The scene's volume after the loop, a multiplier (Surge's amp_to_linear of its volume).
    pub volume: f32,
    /// The scene's pan and width, -1 to 1.
    pub pan: f32,
    pub width: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            cutoff: [[523.25; 2]; 2],
            resonance: [0.0; 2],
            balance: 0.0,
            feedback: 0.0,
            drive: 1.0,
            gain: 1.0,
            volume: 1.0,
            pan: 0.0,
            width: 0.0,
        }
    }
}

/// The most a control is taken to be, against overflow.
const MOST: f32 = 1.0e6;

fn finite(x: f32, otherwise: f32) -> f32 {
    if x.is_finite() { x.clamp(-MOST, MOST) } else { otherwise }
}

/// Surge's megapanL, valid from -2 to 2 (past 1, inverted).
fn megapan_left(pos: f32) -> f32 {
    let pos = pos.clamp(-2.0, 2.0);
    1.0 - 0.75 * pos - 0.25 * pos * pos
}

/// Surge's megapanR.
fn megapan_right(pos: f32) -> f32 {
    let pos = pos.clamp(-2.0, 2.0);
    1.0 + 0.75 * pos - 0.25 * pos * pos
}

/// A control moved in a line across a block, as SetQFB sets one: from the last block's value, a
/// 64th of the way each step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Line {
    value: f32,
    step: f32,
    target: f32,
    begun: bool,
}

impl Line {
    fn begin(&mut self, target: f32) {
        if !self.begun {
            self.target = target;
            self.begun = true;
        }
        self.value = self.target;
        self.step = (target - self.target) * (1.0 / BLOCK_OS as f32);
        self.target = target;
    }

    #[inline(always)]
    fn advance(&mut self) -> f32 {
        self.value += self.step;
        self.value
    }
}

/// One voice's filter block.
#[derive(Clone, Debug)]
pub struct FilterBlock {
    setup: Setup,
    /// Filter 1 and filter 2; and in Wide the right side's filter 1 and filter 2.
    units: [FilterUnit; 4],
    unit_controls: [UnitControls; 4],
    shaper: SceneWaveshaper,
    gain: Line,
    feedback: Line,
    mix1: Line,
    mix2: Line,
    out_left: Line,
    out_right: Line,
    out2_left: Line,
    out2_right: Line,
    /// What is fed back, left and right (the right only in Wide).
    fb: [f32; 2],
    /// Where in its block the next sample is.
    at: usize,
}

impl FilterBlock {
    /// A block at rest, running at `rate`, twice the host's. Allocates [`FilterBlock::memory`]
    /// bytes, the combs' delay lines.
    pub fn new(setup: Setup, rate: f32) -> Self {
        let wide = setup.configuration == Configuration::Wide;
        let [one, two] = setup.filters;
        let units = [
            FilterUnit::new(one, rate),
            FilterUnit::new(two, rate),
            FilterUnit::new(if wide { one } else { None }, rate),
            FilterUnit::new(if wide { two } else { None }, rate),
        ];
        let controls = UnitControls { hertz: 523.25, resonance: 0.0, extra: 0.0 };
        Self {
            setup,
            units,
            unit_controls: [controls; 4],
            shaper: SceneWaveshaper::new(setup.shape, setup.configuration.smooths()),
            gain: Line::default(),
            feedback: Line::default(),
            mix1: Line::default(),
            mix2: Line::default(),
            out_left: Line::default(),
            out_right: Line::default(),
            out2_left: Line::default(),
            out2_right: Line::default(),
            fb: [0.0; 2],
            at: 0,
        }
    }

    /// Bytes [`FilterBlock::new`] allocates for `setup`.
    pub const fn memory(setup: &Setup) -> usize {
        let sides = if matches!(setup.configuration, Configuration::Wide) { 2 } else { 1 };
        sides * (FilterUnit::memory(setup.filters[0]) + FilterUnit::memory(setup.filters[1]))
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// At rest again, as a new voice's block is, without allocating.
    pub fn reset(&mut self) {
        for unit in &mut self.units {
            unit.reset();
        }
        self.shaper.reset();
        for line in [
            &mut self.gain,
            &mut self.feedback,
            &mut self.mix1,
            &mut self.mix2,
            &mut self.out_left,
            &mut self.out_right,
            &mut self.out2_left,
            &mut self.out2_right,
        ] {
            *line = Line::default();
        }
        self.fb = [0.0; 2];
        self.at = 0;
    }

    /// Whether the next sample begins a block, when [`begin_block`](Self::begin_block) is due.
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// A block's controls, Surge's calc_ctrldata and SetQFB.
    pub fn begin_block(&mut self, c: &Controls) {
        use Configuration::*;
        let configuration = self.setup.configuration;
        let balance = finite(c.balance, 0.0);
        let (mix1, mix2) = match configuration {
            Serial1 | Serial2 | Serial3 | Ring | Wide => ((1.0 - balance).min(1.0), (1.0 + balance).min(1.0)),
            Dual1 | Dual2 | Stereo => (0.5 - 0.5 * balance, 0.5 + 0.5 * balance),
        };
        self.mix1.begin(mix1);
        self.mix2.begin(mix2);
        self.gain.begin(finite(c.gain, 0.0));
        self.feedback.begin(finite(c.feedback, 0.0));
        self.shaper.begin_block(c.drive);

        // Surge's 0.5, which its comment says the halfband's gain of 2 undoes; but sst-filters'
        // halfband now halves as well, so its gain is 1 and the 0.5 is heard.
        let mut amp = 0.5 * finite(c.volume, 0.0);
        if configuration == Wide {
            amp *= 0.666_666_6;
        } else if configuration == Stereo {
            amp *= 1.333_333_3;
        }
        let mut pan1 = finite(c.pan, 0.0).clamp(-1.0, 1.0);
        if matches!(configuration, Stereo | Wide) {
            let width = finite(c.width, 0.0);
            let pan2 = pan1 + width;
            pan1 -= width;
            self.out2_left.begin(amp * megapan_left(pan2));
            self.out2_right.begin(amp * megapan_right(pan2));
        }
        self.out_left.begin(amp * megapan_left(pan1));
        self.out_right.begin(amp * megapan_right(pan1));

        let resonance1 = finite(c.resonance[0], 0.0);
        let resonance2 = if self.setup.link_resonance { resonance1 } else { finite(c.resonance[1], 0.0) };
        for side in 0..2 {
            let hertz1 = c.cutoff[0][side];
            let mut hertz2 = c.cutoff[1][side];
            if self.setup.offset {
                // Surge adds filter 1's semitones to filter 2's.
                hertz2 = hertz2 * hertz1 * (1.0 / 440.0);
            }
            self.unit_controls[2 * side] = UnitControls { hertz: hertz1, resonance: resonance1, extra: 0.0 };
            self.unit_controls[2 * side + 1] = UnitControls { hertz: hertz2, resonance: resonance2, extra: 0.0 };
        }
    }

    #[inline(always)]
    fn filter(&mut self, which: usize, x: f32) -> f32 {
        self.units[which].next(x, self.unit_controls[which])
    }

    #[inline(always)]
    fn write(&mut self, out: f32) -> [f32; 2] {
        let left = self.out_left.advance();
        let right = self.out_right.advance();
        [out * left, out * right]
    }

    #[inline(always)]
    fn write_dual(&mut self, x: f32, y: f32) -> [f32; 2] {
        let left = self.out_left.advance();
        let right = self.out_right.advance();
        let left2 = self.out2_left.advance();
        let right2 = self.out2_right.advance();
        [x * left + y * left2, x * right + y * right2]
    }

    /// The feedback into the loop, `FB` times what is fed back, soft clipped.
    #[inline(always)]
    fn fed_back(&self, side: usize, fb: f32) -> f32 {
        softclip(fb * self.fb[side])
    }

    /// One sample at twice the host's rate of DL and DR, the sounds routed to filter 1 and to
    /// filter 2: the left and right heard. [`begin_block`](Self::begin_block) is due first where
    /// a block begins.
    #[inline]
    pub fn next(&mut self, dl: f32, dr: f32) -> [f32; 2] {
        use Configuration::*;
        let dl = finite(dl, 0.0);
        let dr = finite(dr, 0.0);
        let a = !self.units[0].is_off();
        let b = !self.units[1].is_off();
        let ws = self.setup.shape != Shape::None;
        self.at = (self.at + 1) % BLOCK_OS;
        let heard = match self.setup.configuration {
            configuration @ (Serial1 | Serial2) => {
                let input = if configuration == Serial2 {
                    let fb = self.feedback.advance();
                    dl + self.fed_back(0, fb)
                } else {
                    dl
                };
                let mut x = input;
                let mut y = dr;
                if a {
                    x = self.filter(0, x);
                }
                if ws {
                    x = self.shaper.next_mono(x);
                }
                if a || ws {
                    let mix1 = self.mix1.advance();
                    x = input * (1.0 - mix1) + x * mix1;
                }
                y += x;
                if b {
                    y = self.filter(1, y);
                }
                let mix2 = self.mix2.advance();
                x = x * (1.0 - mix2) + y * mix2;
                let out = x * self.gain.advance();
                if configuration == Serial2 {
                    self.fb[0] = out;
                }
                self.write(out)
            }
            Serial3 => {
                let fb = self.feedback.advance();
                let input = dl + self.fed_back(0, fb);
                let mut x = input;
                let mut y = dr;
                if a {
                    x = self.filter(0, x);
                }
                if ws {
                    x = self.shaper.next_mono(x);
                }
                if a || ws {
                    let mix1 = self.mix1.advance();
                    x = input * (1.0 - mix1) + x * mix1;
                }
                x *= self.gain.advance();
                let heard = self.write(x);
                y += x;
                if b {
                    y = self.filter(1, y);
                }
                // Surge mixes x and y by Mix2 here and uses the mix nowhere; the step is kept.
                self.mix2.advance();
                self.fb[0] = y;
                heard
            }
            configuration @ (Dual1 | Dual2 | Ring) => {
                let fb = self.feedback.advance();
                let fb = self.fed_back(0, fb);
                let mut x = dl + fb;
                let mut y = dr + fb;
                if a {
                    x = self.filter(0, x);
                }
                if configuration == Dual2 && ws {
                    x = self.shaper.next_mono(x);
                }
                if b {
                    y = self.filter(1, y);
                }
                let mix1 = self.mix1.advance();
                let mix2 = self.mix2.advance();
                x = if configuration == Ring {
                    ((1.0 - mix1) * y + x * mix1) * ((1.0 - mix2) * x + y * mix2)
                } else {
                    x * mix1 + y * mix2
                };
                if configuration != Dual2 && ws {
                    x = self.shaper.next_mono(x);
                }
                let out = x * self.gain.advance();
                self.fb[0] = out;
                self.write(out)
            }
            Stereo => {
                let fb = self.feedback.advance();
                let fb = self.fed_back(0, fb);
                let mut x = dl + fb;
                let mut y = dr + fb;
                if a {
                    x = self.filter(0, x);
                }
                if b {
                    y = self.filter(1, y);
                }
                if ws {
                    [x, y] = self.shaper.next([x, y]);
                }
                x *= self.mix1.advance();
                y *= self.mix2.advance();
                let gain = self.gain.advance();
                x *= gain;
                y *= gain;
                self.fb[0] = x + y;
                self.write_dual(x, y)
            }
            Wide => {
                let fb = self.feedback.advance();
                let xin = dl + self.fed_back(0, fb);
                let yin = dr + self.fed_back(1, fb);
                let mut x = xin;
                let mut y = yin;
                if a {
                    x = self.filter(0, x);
                    y = self.filter(2, y);
                }
                if ws {
                    [x, y] = self.shaper.next([x, y]);
                }
                if a || ws {
                    let mix1 = self.mix1.advance();
                    let t = 1.0 - mix1;
                    x = xin * t + x * mix1;
                    y = yin * t + y * mix1;
                }
                if b {
                    let z = self.filter(1, x);
                    let w = self.filter(3, y);
                    let mix2 = self.mix2.advance();
                    let t = 1.0 - mix2;
                    x = x * t + z * mix2;
                    y = y * t + w * mix2;
                }
                let gain = self.gain.advance();
                x *= gain;
                y *= gain;
                self.fb = [x, y];
                self.write_dual(x, y)
            }
        };
        // A loop run away is begun again rather than left to poison the voice.
        if !self.fb.iter().all(|f| f.is_finite()) {
            self.fb = [0.0; 2];
        }
        heard.map(|h| if h.is_finite() { h } else { 0.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::filter_types::fut;

    const RATE: f32 = 96_000.0;

    fn setup(configuration: Configuration) -> Setup {
        Setup { configuration, filters: [None, None], shape: Shape::None, offset: false, link_resonance: false }
    }

    /// Surge's 0.5 on the amp, heard after the loop.
    const HALF: f32 = 0.5;

    /// Runs `n` samples of the two sounds through a block, controls taken once a block.
    fn run(setup: Setup, controls: Controls, n: usize, sound: impl Fn(usize) -> (f32, f32)) -> Vec<[f32; 2]> {
        let mut block = FilterBlock::new(setup, RATE);
        (0..n)
            .map(|k| {
                if block.at_block_start() {
                    block.begin_block(&controls);
                }
                let (dl, dr) = sound(k);
                block.next(dl, dr)
            })
            .collect()
    }

    fn sine(f: f32, k: usize) -> f32 {
        (std::f32::consts::TAU * f * k as f32 / RATE).sin()
    }

    fn noise(k: usize) -> f32 {
        let x = (k as u32).wrapping_mul(2_654_435_761) ^ 0x9e37_79b9;
        (x >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    #[test]
    fn serial_1_with_nothing_on_is_the_sum_of_its_two_sounds() {
        let out =
            run(setup(Configuration::Serial1), Controls::default(), 256, |k| (sine(300.0, k), 0.5 * sine(700.0, k)));
        for (k, [l, r]) in out.iter().enumerate() {
            let want = HALF * (sine(300.0, k) + 0.5 * sine(700.0, k));
            assert!((l - want).abs() < 1e-6 && (r - want).abs() < 1e-6, "{k}: {l} {r} {want}");
        }
    }

    /// Serial 3's filter 2 and DR are heard only through the feedback: without it, neither
    /// changes a sample; with it, they do.
    #[test]
    fn serial_3s_filter_2_is_heard_only_through_the_feedback() {
        let lp = Model::of_surge(fut::LP12, 0, false);
        let hp = Model::of_surge(fut::HP24, 1, false);
        let with = |two, feedback: f32, dr: f32| {
            let setup = Setup { filters: [lp, two], ..setup(Configuration::Serial3) };
            run(setup, Controls { feedback, ..Controls::default() }, 2048, |k| (sine(200.0, k), dr * noise(k)))
        };
        assert_eq!(with(None, 0.0, 0.0), with(hp, 0.0, 1.0));
        assert_ne!(with(None, 0.5, 0.0), with(hp, 0.5, 0.0));
        assert_ne!(with(hp, 0.5, 0.0), with(hp, 0.5, 1.0));
    }

    /// Dual's balance: at -1 only filter 1's path is heard, at 1 only filter 2's, at 0 half each.
    #[test]
    fn duals_balance_moves_between_its_two_paths() {
        for configuration in [Configuration::Dual1, Configuration::Dual2] {
            let at = |balance| {
                run(setup(configuration), Controls { balance, ..Controls::default() }, 128, |k| {
                    (sine(300.0, k), sine(900.0, k))
                })
            };
            for (k, ([l1, _], ([l2, _], [l0, _]))) in
                at(-1.0).iter().zip(at(1.0).iter().zip(at(0.0).iter())).enumerate()
            {
                assert!((l1 - HALF * sine(300.0, k)).abs() < 1e-6);
                assert!((l2 - HALF * sine(900.0, k)).abs() < 1e-6);
                assert!((l0 - HALF * 0.5 * (sine(300.0, k) + sine(900.0, k))).abs() < 1e-6);
            }
        }
    }

    /// Ring at the balance's middle is the product of its two sounds.
    #[test]
    fn ring_is_the_product_of_its_two_paths() {
        let out = run(setup(Configuration::Ring), Controls::default(), 256, |k| (sine(300.0, k), sine(700.0, k)));
        for (k, [l, _]) in out.iter().enumerate() {
            assert!((l - HALF * sine(300.0, k) * sine(700.0, k)).abs() < 1e-6);
        }
        // Steady sounds: their product.
        let out = run(setup(Configuration::Ring), Controls { balance: 0.0, ..Controls::default() }, 8, |_| (0.5, 0.25));
        assert!((out[7][0] - HALF * 0.125).abs() < 1e-7);
    }

    /// Stereo at full width puts filter 1's path left and filter 2's right, louder by 1.5 and
    /// 4/3 and halved by the balance; Wide's two sides are their own, with their own feedback.
    #[test]
    fn stereo_and_wide_keep_their_sides() {
        let controls = Controls { width: 1.0, ..Controls::default() };
        let out = run(setup(Configuration::Stereo), controls, 128, |k| (sine(300.0, k), sine(900.0, k)));
        for (k, [l, r]) in out.iter().enumerate() {
            assert!((l - HALF * sine(300.0, k) * 0.5 * 1.5 * 1.333_333_3).abs() < 1e-5, "{k}");
            assert!((r - HALF * sine(900.0, k) * 0.5 * 1.5 * 1.333_333_3).abs() < 1e-5, "{k}");
        }
        let lp = Model::of_surge(fut::LP24, 0, false);
        let wide = Setup { filters: [lp, lp], ..setup(Configuration::Wide) };
        let out = run(wide, Controls { feedback: 0.8, ..controls }, 4096, |k| (sine(300.0, k), 0.0));
        assert!(out.iter().all(|[_, r]| *r == 0.0));
        assert!(out.iter().any(|[l, _]| l.abs() > 0.1));
    }

    /// Serial 2's feedback: with both filters off and Mix2 1 the loop is x = DL + softclip(FB x).
    #[test]
    fn serial_2_feeds_back_through_the_soft_clip() {
        let out =
            run(setup(Configuration::Serial2), Controls { feedback: 0.9, ..Controls::default() }, 6, |_| (0.4, 0.0));
        let mut fb = 0.0f32;
        for [l, _] in out {
            let want = 0.4 + softclip(0.9 * fb);
            assert_eq!(l, HALF * want);
            fb = want;
        }
    }

    /// The gain moves from one block's to the next in a line, reaching the new on the block's
    /// last sample.
    #[test]
    fn the_gain_moves_in_a_line_across_a_block() {
        let mut block = FilterBlock::new(setup(Configuration::Serial1), RATE);
        block.begin_block(&Controls { gain: 1.0, ..Controls::default() });
        for _ in 0..BLOCK_OS {
            assert_eq!(block.next(0.5, 0.0)[0], HALF * 0.5);
        }
        block.begin_block(&Controls { gain: 2.0, ..Controls::default() });
        for k in 1..=BLOCK_OS {
            let want = HALF * 0.5 * (1.0 + k as f32 / 64.0);
            assert!((block.next(0.5, 0.0)[0] - want).abs() < 1e-5);
        }
    }

    /// A low pass in filter 1's place cuts a high sine in every configuration that hears it.
    #[test]
    fn filter_1_is_heard_in_every_configuration() {
        let lp = Model::of_surge(fut::LP24, 0, false);
        for configuration in Configuration::ALL {
            let block = Setup { filters: [lp, None], ..setup(configuration) };
            let mut controls = Controls { balance: -1.0, width: 0.0, ..Controls::default() };
            controls.cutoff = [[200.0; 2]; 2];
            let energy = |s| {
                run(s, controls, 9600, |k| {
                    (sine(5000.0, k), if configuration == Configuration::Ring { 1.0 } else { 0.0 })
                })[4800..]
                    .iter()
                    .map(|[l, _]| l * l)
                    .sum::<f32>()
            };
            let open = energy(setup(configuration));
            let filtered = energy(block);
            assert!(filtered < 0.01 * open, "{configuration:?}: {filtered} {open}");
        }
    }

    /// The waveshaper is heard: Hard at a large drive clips a quiet sine to the drive's limit.
    #[test]
    fn the_waveshaper_is_heard() {
        let hard = Setup { shape: Shape::Hard, ..setup(Configuration::Dual1) };
        let out = run(hard, Controls { drive: 100.0, balance: -1.0, ..Controls::default() }, 2048, |k| {
            (0.2 * sine(300.0, k), 0.0)
        });
        let peak = out[1024..].iter().map(|[l, _]| l.abs()).fold(0.0f32, f32::max);
        assert!(peak <= HALF + 1e-6 && peak > 0.9 * HALF, "{peak}");
    }

    /// Filter 2 offset: its cutoff is its own semitones added to filter 1's.
    #[test]
    fn filter_2s_cutoff_offsets_from_filter_1s() {
        let lp = Model::of_surge(fut::LP12, 0, false);
        let two = |offset, cutoff2: f32| {
            let s = Setup { filters: [None, lp], offset, ..setup(Configuration::Serial1) };
            let mut c = Controls::default();
            c.cutoff = [[880.0; 2], [cutoff2; 2]];
            run(s, c, 4096, |k| (0.0, noise(k)))
        };
        // 220 Hz offset from 880 Hz is 440 Hz; so is 440 Hz alone.
        let offset = two(true, 220.0);
        let plain = two(false, 440.0);
        let worst = offset.iter().zip(&plain).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-4, "{worst}");
    }

    /// Nothing that is not a number gets through.
    #[test]
    fn what_is_not_a_number_does_not_poison_it() {
        let comb = Model::of_surge(fut::COMB_POS, 1, false);
        let s = Setup { filters: [comb, comb], shape: Shape::Soft, ..setup(Configuration::Wide) };
        let mut block = FilterBlock::new(s, RATE);
        let bad = Controls { feedback: f32::NAN, gain: f32::INFINITY, volume: f32::NAN, ..Controls::default() };
        let good = Controls::default();
        for k in 0..1000 {
            if block.at_block_start() {
                block.begin_block(if k < 200 { &bad } else { &good });
            }
            let y = block.next(if k % 7 == 0 { f32::NAN } else { 0.3 }, 0.1);
            assert!(y.iter().all(|v| v.is_finite()));
        }
    }
}
