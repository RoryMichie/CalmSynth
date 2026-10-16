//! The supertap: a delay of many taps, as REAPER's ReaDelay is, each tap an echo of its own with
//! its own time, feedback, cross, cuts, level, and pan, heard at an output of its own and, summed,
//! in the module's output beside the dry sound. Or, with the lines set to one tape, the taps are
//! heads on a single tape, as a Space Echo's are: each head's feedback goes back onto the one
//! tape, so every head hears every other's repeats.
//!
//! Where it differs from the echo: its filters shape every echo, the first too, where the echo's
//! are in its loop alone; a tap may play backwards; and one tape makes rhythms that echoes side by
//! side cannot. The name is chosen for typing ahead, as the multi- kinds are many; its short name
//! is the same. It is global when made, as the echo is, since a voice of it keeps two lines a tap.
//!
//! A reversed tap cannot begin a piece until the whole piece has gone in, so without a latency it
//! sounds a piece late. The latency setting, which the host makes up, puts each piece back over
//! the window it came from (`TapState::hear`). It is a setting in seconds so the tempo never moves
//! it, synced or not (docs/engine/tempo.md, section 1).
//!
//! Tested in testing/tests/supertap.rs: times, pans, and the feedback's dB a repeat; the filters
//! on the first echo, a band's middle and edges and a narrow one ringing; a tap's own output the
//! same bits as what it adds; heads on one tape hearing each other's repeats and never gaining; a
//! reversed piece; the latency; the same in any blocks and as the reference, with a latency or
//! without. testing/tests/allocation.rs holds it to its declared memory.
//!
//! Open: a reversed tap's pieces start when the module is built, not on a beat: the latency puts
//! each piece over its own window, but the windows are not on the bar. Anchoring them needs the
//! host's song position (docs/engine/tempo.md, section 4).

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::line::Line;

use super::lines::{LONGEST_KEPT, from_decibels, kept, one_pole, samples, seconds_setting, sine};
use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing, lasting, steady,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The most taps the setting takes: a guard against a slip of the keyboard, as the band
/// splitter's is. Each separate tap keeps two lines of the longest time.
pub const MOST_TAPS: usize = 64;

/// What the taps read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tape {
    /// Each tap a line of its own, fed by the sound and its own feedback: so many echoes side by
    /// side.
    Separate,
    /// One line, which every tap reads as a head reads a tape, and every tap's feedback goes back
    /// onto, so that the repeats of one tap are heard again by every other.
    One,
}

const TAPES: [Tape; 2] = [Tape::Separate, Tape::One];

/// One tap, where its inputs rest, and its two switches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub time: f32,
    /// dB each repeat is below the one before.
    pub feedback: f32,
    pub cross: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    /// dB.
    pub level: f32,
    pub pan: f32,
    /// Whether it is heard in the module's own output, beside its own.
    pub summed: bool,
    /// Whether it plays what it reads backwards, in pieces as long as its time.
    pub reverse: bool,
    /// Whether its filter is a band pass between its low and high cuts, where it is the two cuts.
    pub band: bool,
}

impl Default for Tap {
    fn default() -> Self {
        Self {
            time: 0.25,
            feedback: -6.0,
            cross: 0.0,
            low_cut: 20.0,
            high_cut: 12_000.0,
            level: -6.0,
            pan: 0.0,
            summed: true,
            reverse: false,
            band: false,
        }
    }
}

/// Many echoes of one sound. Each tap reads the sound so many seconds back, through a high cut
/// and a low cut, so that every echo is filtered, the first too, and each repeat once more (for a
/// still cutoff the same as filtering what goes into the line, a linear filter commuting with a
/// delay); each
/// repeat is the feedback's dB under the last, crossed from side to side by the cross; each tap
/// is heard at its level and balanced by its pan, at its own output and, summed, in the module's
/// output beside the dry sound. A tap's output is exactly what it adds to the sum.
#[derive(Clone, Debug, PartialEq)]
pub struct Supertap {
    pub taps: Vec<Tap>,
    pub tape: Tape,
    /// dB of the sound heard in the output beside the taps.
    pub dry: f32,
    pub longest: f64,
    pub saturate: bool,
    /// Seconds the module is late, which the host makes up, so that a reversed tap plays each
    /// piece over the window it came from; 0 for none. A setting, never paced by the tempo.
    pub latency: f64,
}

impl Default for Supertap {
    fn default() -> Self {
        Self {
            taps: vec![
                Tap {
                    time: 0.25,
                    pan: -0.5,
                    ..Tap::default()
                },
                Tap {
                    time: 0.375,
                    pan: 0.5,
                    ..Tap::default()
                },
            ],
            tape: Tape::Separate,
            dry: 0.0,
            longest: 4.0,
            saturate: false,
            latency: 0.0,
        }
    }
}

/// The inputs of each tap, in order after [`Supertap::DRY`].
const PARTS: [&str; 7] = ["time", "feedback", "cross", "low cut", "high cut", "level", "pan"];

impl Supertap {
    pub const AUDIO: usize = 0;
    pub const DRY: usize = 1;

    /// Tap `k`'s input `part`, of [`Supertap::TIME`] to [`Supertap::PAN`], from 0.
    pub const fn input(k: usize, part: usize) -> usize {
        2 + PARTS.len() * k + part
    }

    pub const TIME: usize = 0;
    pub const FEEDBACK: usize = 1;
    pub const CROSS: usize = 2;
    pub const LOW_CUT: usize = 3;
    pub const HIGH_CUT: usize = 4;
    pub const LEVEL: usize = 5;
    pub const PAN: usize = 6;

    /// Tap `k`'s output, from 0; the module's own is 0.
    pub const fn output(k: usize) -> usize {
        1 + k
    }

    fn tap_name(k: usize) -> &'static str {
        lasting(&format!("tap {}", k + 1))
    }

    fn part_name(k: usize, part: &str) -> &'static str {
        lasting(&format!("tap {} {part}", k + 1))
    }

    /// Which tap, from 0, and which of its parts, a name such as "tap 3 reverse" is.
    fn tap_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("tap ")?;
        let (number, part) = rest.split_once(' ')?;
        let k = number.parse::<usize>().ok()?.checked_sub(1)?;
        Some((k, part))
    }

    /// Samples tap `k`'s line keeps, or the one tape's for `k` none: the longest and the latency,
    /// and twice the longest where a tap reading it reverses, as a reversed piece reaches back
    /// twice its time.
    fn kept_samples(&self, k: Option<usize>, config: &EngineConfig) -> usize {
        let reversed = match k {
            Some(k) => self.taps[k].reverse,
            None => self.taps.iter().any(|tap| tap.reverse),
        };
        let longest = if reversed { 2.0 * self.longest } else { self.longest };
        samples(longest, config) + late_by(self.latency, config)
    }

    /// The lines that hold the dry sound back by the latency, a channel each; none without it.
    fn dry_lines(&self, config: &EngineConfig) -> usize {
        if late_by(self.latency, config) > 0 { 2 } else { 0 }
    }

    /// The samples of each line, two a tap where separate, two in all on one tape.
    fn lines<'a>(&'a self, config: &'a EngineConfig) -> impl ExactSizeIterator<Item = usize> + 'a {
        let count = match self.tape {
            Tape::Separate => 2 * self.taps.len(),
            Tape::One => 2,
        };
        (0..count).map(move |line| match self.tape {
            Tape::Separate => self.kept_samples(Some(line / 2), config),
            Tape::One => self.kept_samples(None, config),
        })
    }
}

/// Samples of a latency in seconds; none for 0.
fn late_by(latency: f64, config: &EngineConfig) -> usize {
    (latency * config.sample_rate).round() as usize
}

/// A tap's state: its filters' integrators and its reversed reading's place, a channel each, and
/// its switches. The filters are twice over, the first for what goes back, the second for what is
/// heard where that is read later by a latency.
#[derive(Clone, Copy, Default)]
struct TapState {
    highs: [[f32; 2]; 2],
    lows: [[f32; 2]; 2],
    /// How far through its piece a reversed reading is, from 0 to 1.
    phase: [f64; 2],
    summed: bool,
    reverse: bool,
    band: bool,
    /// Its filter for the span, where its cuts are at rest through it.
    fixed: Option<Shape>,
}

/// A tap's filter for one sample: the cuts' one-pole coefficients, or the band pass's.
#[derive(Clone, Copy)]
enum Shape {
    Cuts { high: f32, low: f32 },
    /// Simper's state-variable filter: its three coefficients and its damping k = 1 / Q, by
    /// which the band output is scaled to a peak of 1.
    Band { a1: f32, a2: f32, a3: f32, k: f32 },
}

impl Shape {
    /// The filter for cuts at `low` and `high` hertz: as two cuts, or as the two-pole band pass
    /// whose -3 dB edges they are. Those edges are at c (sqrt(1 + k^2 / 4) -+ k / 2), k = 1 / Q,
    /// whose product is c^2 and difference c k: so its centre is sqrt(low high) and k the
    /// difference over the centre, Q held to 100, and the cuts are its edges exactly before the
    /// bilinear transform bends them a little towards the top. The edges are taken in either
    /// order.
    ///
    /// Its peak is 1 at any Q, so it never gains, and one tape's guarantee holds. Brought close,
    /// the cuts make a band that rings at its centre, its echoes taking its pitch, as Serum's
    /// delay's do (reference/serum-delay.md, section 4); wide apart, it is the two cuts with no
    /// loss between them, where the cuts lose about 3 dB each at a frequency between two that sit
    /// close.
    #[inline(always)]
    fn new(band: bool, low: f32, high: f32, period: f32) -> Self {
        if !band {
            return Shape::Cuts { high: one_pole(high, period), low: one_pole(low, period) };
        }
        let (a, b) = (low.min(high).max(0.01), low.max(high).max(0.01));
        let centre = (a * b).sqrt();
        let k = ((b - a) / centre).max(0.01);
        let g = warped(centre, period);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Shape::Band { a1, a2, a3: g * a2, k }
    }
}

impl TapState {
    /// What channel `c` of the tap hears of `line` this sample, read before the sample goes in,
    /// `time` seconds back, held to `most` samples, through its high cut and low cut: what is
    /// heard, `late` samples later, and what goes back.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn hear(&mut self, line: &Line, c: usize, time: f32, rate: f32, most: f32, late: f32, shape: Shape) -> [f32; 2] {
        let (heard, back) = if self.reverse {
            // Two readings half a piece apart, each moving back through what was kept as the
            // line moves forward, so twice as fast: a piece of length L read from 0 to 2L back
            // plays the last L samples backwards. Each fades in and out as sin^2, and the two
            // fades add up to 1, so every sample of the sound is heard twice, in two pieces whose
            // fades add to 1; a sample s before a piece ends comes back L - s later. Its feedback
            // is its reversed sound, so its repeats turn forwards and backwards in turn.
            //
            // With a latency D the piece is held to D, and what is heard read D - L further
            // back. In a piece begun at s, at phase p, the heard reading is at s + p L and reads
            // s + L - p L - D; made up by D, it sounds at s - D + p L, playing the window
            // [s - D, s - D + L) backwards over itself, for any L up to D, so a synced time that
            // moves with the tempo stays in place while it fits under the latency. At L = D the
            // heard reading is the one that goes back.
            let length = time * rate;
            let length = if length.is_nan() { 2.0 } else { length.clamp(2.0, most) };
            let length = if late > 0.0 { length.min(late) } else { length };
            let phase = self.phase[c];
            let other = if phase < 0.5 { phase + 0.5 } else { phase - 0.5 };
            let s = sine(0.5 * phase);
            let w = s * s;
            let mut next = phase + 1.0 / length as f64;
            if next >= 1.0 {
                next -= 1.0;
            }
            self.phase[c] = next;
            // Less one, as the line is read before the sample goes in.
            let reading = |further: f32| {
                let at = |phase: f64| line.read(2.0 * phase as f32 * length - 1.0 + further);
                w * at(phase) + (1.0 - w) * at(other)
            };
            let back = reading(0.0);
            (if late > 0.0 { reading(late - length) } else { back }, back)
        } else {
            // Read before the sample goes in, so the shortest echo is two samples, as the echo's.
            // What is heard is read the latency further back; what goes back is not, so the
            // repeats keep their spacing once made up. The heard reading passes a second set of
            // filters, as it reads another signal.
            let delay = (time * rate - 1.0).min(most);
            let back = line.read(delay);
            (if late > 0.0 { line.read(delay + late) } else { back }, back)
        };
        let back = self.filter(0, c, back, shape);
        let heard = if late > 0.0 { self.filter(1, c, heard, shape) } else { back };
        [heard, back]
    }

    /// On filter `f`: the high cut, a one-pole low pass, then the low cut, its complement; or
    /// the band pass, its integrators kept where the cuts' are.
    #[inline(always)]
    fn filter(&mut self, f: usize, c: usize, x: f32, shape: Shape) -> f32 {
        let (high, low) = match shape {
            Shape::Cuts { high, low } => (high, low),
            Shape::Band { a1, a2, a3, k } => {
                let (ic1, ic2) = (self.highs[f][c], self.lows[f][c]);
                let v3 = x - ic2;
                let v1 = a1 * ic1 + a2 * v3;
                let v2 = ic2 + a2 * ic1 + a3 * v3;
                self.highs[f][c] = 2.0 * v1 - ic1;
                self.lows[f][c] = 2.0 * v2 - ic2;
                return k * v1;
            }
        };
        let v = (x - self.highs[f][c]) * high;
        let cut = v + self.highs[f][c];
        self.highs[f][c] = cut + v;
        let v = (cut - self.lows[f][c]) * low;
        let lows = v + self.lows[f][c];
        self.lows[f][c] = lows + v;
        cut - lows
    }
}

struct SupertapVoice {
    tape: Tape,
    lines: Box<[Line]>,
    /// The dry sound held back by the latency, a channel each, or none.
    dry: Box<[Line]>,
    taps: Box<[TapState]>,
    /// Each tap's output, a chunk a channel.
    scratch: Box<[f32]>,
    rate: f32,
    period: f32,
    /// The longest time in samples.
    most: f32,
    /// The latency in samples.
    late: usize,
    saturate: bool,
}

impl ModuleSpec for Supertap {
    fn name(&self) -> &'static str {
        "supertap"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "taps",
                value: SettingValue::Whole {
                    value: self.taps.len() as i64,
                    least: 1,
                    most: MOST_TAPS as i64,
                },
            },
            Setting {
                category: "",
                name: "lines",
                value: SettingValue::Choice {
                    chosen: TAPES.iter().position(|&t| t == self.tape).unwrap_or(0),
                    options: options::TAPES,
                },
            },
            seconds_setting("longest", self.longest),
            Setting {
                category: "",
                name: "saturate",
                value: SettingValue::Switch(self.saturate),
            },
            seconds_setting("latency", self.latency),
        ];
        for (k, tap) in self.taps.iter().enumerate() {
            let category = Self::tap_name(k);
            settings.extend([
                Setting {
                    category,
                    name: Self::part_name(k, "summed"),
                    value: SettingValue::Switch(tap.summed),
                },
                Setting {
                    category,
                    name: Self::part_name(k, "reverse"),
                    value: SettingValue::Switch(tap.reverse),
                },
                Setting {
                    category,
                    name: Self::part_name(k, "filter"),
                    value: SettingValue::Choice {
                        chosen: usize::from(tap.band),
                        options: options::TAP_FILTERS,
                    },
                },
            ]);
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "taps" => {
                let count = change.whole(1, MOST_TAPS as i64)? as usize;
                // A new tap is set as the last, an eighth of a second later and on the other
                // side; one that goes is forgotten.
                changed.taps.truncate(count);
                while changed.taps.len() < count {
                    let last = *changed.taps.last().expect("a supertap has a tap");
                    changed.taps.push(Tap {
                        time: (last.time + 0.125).min(self.longest as f32),
                        pan: -last.pan,
                        ..last
                    });
                }
            }
            "lines" => changed.tape = TAPES[change.choice(options::TAPES)?],
            "longest" => changed.longest = kept(change)?,
            "saturate" => changed.saturate = change.switch()?,
            "latency" => {
                changed.latency = match change.number()? {
                    0.0 => 0.0,
                    seconds if (0.001..=LONGEST_KEPT).contains(&seconds) => seconds,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            _ => {
                let (k, part) = Self::tap_setting(name).ok_or(EditError::NoSuchSetting)?;
                let tap = changed.taps.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                match part {
                    "summed" => tap.summed = change.switch()?,
                    "reverse" => tap.reverse = change.switch()?,
                    "filter" => tap.band = change.choice(options::TAP_FILTERS)? == 1,
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::audio("audio"),
            Input::parameter("dry", self.dry, Combines::Adds)
                .range(-60.0, 12.0)
                .unit("dB")
                .depth(-3.0, 3.0)
                .nudged_by(1.0),
        ];
        for (k, tap) in self.taps.iter().enumerate() {
            let category = Self::tap_name(k);
            let name = |part| Self::part_name(k, part);
            inputs.extend([
                Input::stereo_parameter(name("time"), tap.time, Combines::Adds)
                    .unit("seconds")
                    .depth(0.0, 0.01)
                    .nudged_by(0.01),
                Input::parameter(name("feedback"), tap.feedback, Combines::Adds)
                    .range(-60.0, 0.0)
                    .unit("dB")
                    .depth(-3.0, 3.0)
                    .nudged_by(1.0),
                Input::parameter(name("cross"), tap.cross, Combines::Adds),
                Input::parameter(name("low cut"), tap.low_cut, Combines::Adds)
                    .unit("Hz")
                    .depth(0.0, 200.0)
                    .nudged_by(10.0),
                Input::parameter(name("high cut"), tap.high_cut, Combines::Adds)
                    .unit("Hz")
                    .depth(-2000.0, 0.0)
                    .nudged_by(500.0),
                Input::parameter(name("level"), tap.level, Combines::Adds)
                    .range(-60.0, 12.0)
                    .unit("dB")
                    .depth(-3.0, 3.0)
                    .nudged_by(1.0),
                Input::stereo_parameter(name("pan"), tap.pan, Combines::Adds)
                    .range(-1.0, 1.0)
                    .nudged_by(0.1),
            ]
            .map(|input| input.in_category(category)));
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let mut outputs = vec![Output::audio("audio")];
        outputs.extend(
            (0..self.taps.len()).map(|k| Output::audio(Self::tap_name(k)).in_category(Self::tap_name(k))),
        );
        outputs
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        late_by(self.latency, config)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let n = self.taps.len();
        let each = self.lines(config).map(|s| Line::storage_len(s) * size_of::<f32>()).sum::<usize>()
            + self.lines(config).len() * size_of::<Line>()
            + self.dry_lines(config)
                * (Line::storage_len(late_by(self.latency, config)) * size_of::<f32>() + size_of::<Line>())
            + n * size_of::<TapState>()
            + 2 * n * CHUNK * size_of::<f32>();
        Each::<SupertapVoice>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let n = self.taps.len();
        Each::build(numbering.count, || SupertapVoice {
            tape: self.tape,
            lines: self.lines(config).map(Line::new).collect::<Vec<_>>().into_boxed_slice(),
            dry: (0..self.dry_lines(config))
                .map(|_| Line::new(late_by(self.latency, config)))
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            taps: self
                .taps
                .iter()
                .map(|tap| TapState {
                    summed: tap.summed,
                    reverse: tap.reverse,
                    band: tap.band,
                    ..TapState::default()
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            scratch: vec![0.0; 2 * n * CHUNK].into_boxed_slice(),
            rate: config.sample_rate as f32,
            period: (1.0 / config.sample_rate) as f32,
            most: samples(self.longest, config) as f32,
            late: late_by(self.latency, config),
            saturate: self.saturate,
        })
    }
}

/// The left and right of a balance at `pan` (as the pan module's): moving right turns the left
/// down, and moving left the right.
#[inline(always)]
fn balance(pan: [f32; 2]) -> [f32; 2] {
    [1.0 - pan[0].clamp(0.0, 1.0), 1.0 + pan[1].clamp(-1.0, 0.0)]
}

impl SupertapVoice {
    /// The most a tap's feedback may be, in dB: 0, or +6 saturating.
    fn most_feedback(&self) -> f32 {
        if self.saturate { 6.0 } else { 0.0 }
    }

    /// Each tap a line of its own: tap by tap, each a whole span. Each tap is an echo, and their
    /// impulse responses add: tap i's is its level times a geometric series of ratio g_i at
    /// multiples of d_i.
    fn separate(&mut self, inputs: &VoiceInputs<'_>) {
        let span = inputs.span();
        let sound = inputs.stereo(Supertap::AUDIO);
        let most = self.most_feedback();
        for (k, tap) in self.taps.iter_mut().enumerate() {
            let part = |p| Supertap::input(k, p);
            let time = inputs.stereo(part(Supertap::TIME));
            let feedback = inputs.mono(part(Supertap::FEEDBACK));
            let cross = inputs.mono(part(Supertap::CROSS));
            let low_cut = inputs.mono(part(Supertap::LOW_CUT));
            let high_cut = inputs.mono(part(Supertap::HIGH_CUT));
            let level = inputs.mono(part(Supertap::LEVEL));
            let pan = inputs.stereo(part(Supertap::PAN));
            let lines = &mut self.lines[2 * k..2 * k + 2];
            // What its inputs at rest give, worked out once a span: the same bits.
            let fixed = match (steady(low_cut), steady(high_cut)) {
                (Some(low), Some(high)) => Some(Shape::new(tap.band, low, high, self.period)),
                _ => None,
            };
            let fixed_gain = steady(feedback).map(|feedback| from_decibels(feedback.min(most)));
            let fixed_level = steady(level).map(from_decibels);
            for at in 0..span {
                let shape = fixed.unwrap_or_else(|| Shape::new(tap.band, low_cut[at], high_cut[at], self.period));
                let [heard, wet] = {
                    let [l, r] = [0, 1].map(|c| {
                        tap.hear(&lines[c], c, time[c][at], self.rate, self.most, self.late as f32, shape)
                    });
                    [[l[0], r[0]], [l[1], r[1]]]
                };
                let gain = fixed_gain.unwrap_or_else(|| from_decibels(feedback[at].min(most)));
                let x = cross[at].clamp(0.0, 1.0);
                let crossed = [(1.0 - x) * wet[0] + x * wet[1], (1.0 - x) * wet[1] + x * wet[0]];
                for c in 0..2 {
                    let mut back = gain * crossed[c];
                    if self.saturate {
                        back = back.tanh();
                    }
                    lines[c].push(sound[c][at] + back);
                }
                let level = fixed_level.unwrap_or_else(|| from_decibels(level[at]));
                let sides = balance([pan[0][at], pan[1][at]]);
                for c in 0..2 {
                    self.scratch[(2 * k + c) * CHUNK + at] = heard[c] * level * sides[c];
                }
            }
        }
    }

    /// One tape, every tap a head on it: sample by sample, as every head hears what every other
    /// fed back. For still times and no filtering, what is on the tape and what head i hears are
    ///
    /// ```text
    /// T(z)    = 1 / (1 - sum over i of g_i z^-d_i)
    /// head_i  = a_i z^-d_i T(z)
    /// ```
    ///
    /// so the heads' delays mix in the denominator: with heads at d1 and d2, the tape holds every
    /// sum of them, d1 + d2 and 2 d1 + d2 and so on, a dense rhythm that is not periodic unless
    /// the delays are commensurate. A head that is not summed still feeds the tape, shaping the
    /// rhythm without being heard.
    fn one_tape(&mut self, inputs: &VoiceInputs<'_>) {
        let span = inputs.span();
        let sound = inputs.stereo(Supertap::AUDIO);
        let most = self.most_feedback();
        let n = self.taps.len();
        for (k, tap) in self.taps.iter_mut().enumerate() {
            let part = |p| Supertap::input(k, p);
            tap.fixed = match (inputs.steady(part(Supertap::LOW_CUT)), inputs.steady(part(Supertap::HIGH_CUT))) {
                (Some(low), Some(high)) => Some(Shape::new(tap.band, low, high, self.period)),
                _ => None,
            };
        }
        for at in 0..span {
            // Without saturation, the heads' gains together are held to 1, so that the tape's
            // loop never gains: each filter, the cross, and a reversed reading pass no more than
            // they are given.
            let gain = |k| from_decibels(inputs.mono(Supertap::input(k, Supertap::FEEDBACK))[at].min(most));
            let scale = if self.saturate {
                1.0
            } else {
                let total: f32 = (0..n).map(gain).sum();
                if total > 1.0 { 1.0 / total } else { 1.0 }
            };
            let mut back = [0.0f32; 2];
            for (k, tap) in self.taps.iter_mut().enumerate() {
                let part = |p| Supertap::input(k, p);
                let shape = tap.fixed.unwrap_or_else(|| {
                    Shape::new(
                        tap.band,
                        inputs.mono(part(Supertap::LOW_CUT))[at],
                        inputs.mono(part(Supertap::HIGH_CUT))[at],
                        self.period,
                    )
                });
                let [heard, wet] = {
                    let [l, r] = [0, 1].map(|c| {
                        let time = inputs.channel(part(Supertap::TIME), c)[at];
                        tap.hear(&self.lines[c], c, time, self.rate, self.most, self.late as f32, shape)
                    });
                    [[l[0], r[0]], [l[1], r[1]]]
                };
                let g = gain(k) * scale;
                let x = inputs.mono(part(Supertap::CROSS))[at].clamp(0.0, 1.0);
                back[0] += g * ((1.0 - x) * wet[0] + x * wet[1]);
                back[1] += g * ((1.0 - x) * wet[1] + x * wet[0]);
                let level = from_decibels(inputs.mono(part(Supertap::LEVEL))[at]);
                let sides = balance([0, 1].map(|c| inputs.channel(part(Supertap::PAN), c)[at]));
                for c in 0..2 {
                    self.scratch[(2 * k + c) * CHUNK + at] = heard[c] * level * sides[c];
                }
            }
            for c in 0..2 {
                let b = if self.saturate { back[c].tanh() } else { back[c] };
                self.lines[c].push(sound[c][at] + b);
            }
        }
    }
}

impl Voice for SupertapVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        match self.tape {
            Tape::Separate => self.separate(&inputs),
            Tape::One => self.one_tape(&inputs),
        }
        let span = inputs.span();
        let sound = inputs.stereo(Supertap::AUDIO);
        let dry = inputs.mono(Supertap::DRY);
        // The module's own output: the dry sound at its level, and every summed tap, made from
        // the taps' kept outputs so that a tap's output is the same bits as what it adds.
        let sum = outputs.stereo(0);
        for (c, sum) in sum.into_iter().enumerate() {
            for (at, s) in sum.iter_mut().enumerate() {
                // Held back by the latency, as everything heard is.
                let x = match self.dry.get_mut(c) {
                    Some(line) => {
                        line.push(sound[c][at]);
                        line.read(self.late as f32)
                    }
                    None => sound[c][at],
                };
                *s = x * from_decibels(dry[at]);
            }
            for (k, tap) in self.taps.iter().enumerate() {
                if tap.summed {
                    let heard = &self.scratch[(2 * k + c) * CHUNK..(2 * k + c) * CHUNK + span];
                    for (s, &t) in sum.iter_mut().zip(heard) {
                        *s += t;
                    }
                }
            }
        }
        for k in 0..self.taps.len() {
            if !outputs.heard(Supertap::output(k)) {
                continue;
            }
            for (c, out) in outputs.stereo(Supertap::output(k)).into_iter().enumerate() {
                out.copy_from_slice(&self.scratch[(2 * k + c) * CHUNK..(2 * k + c) * CHUNK + span]);
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        for line in self.lines.iter_mut().chain(self.dry.iter_mut()) {
            line.clear();
        }
        for tap in self.taps.iter_mut() {
            tap.highs = [[0.0; 2]; 2];
            tap.lows = [[0.0; 2]; 2];
            tap.phase = [0.0; 2];
        }
    }
}
