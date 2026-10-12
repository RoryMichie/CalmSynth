//! Effects with no line of their own to keep, or one per note: a plucked string, a phaser, stereo
//! width, a distortion, and a bit crusher.

use std::sync::Arc;

use calmsynth_dsp::crossover::{Section, warped};
use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{self, Shaper};
use calmsynth_dsp::string::{KarplusStrong, Place};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

#[inline(always)]
fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = mix.clamp(0.0, 1.0);
    dry * (1.0 - m) + wet * m
}

// ── The string ──

/// A string after Karplus and Strong, made stiff (calmsynth_dsp::string), rung by the sound put
/// into it: a burst of noise or a short pulse through an envelope plucks or strikes it; a steady
/// sound bows it. Its pitch follows the note, in semitones from it; it falls 60 dB in its decay,
/// in seconds, at its fundamental, and in its top decay at 4 kHz; and its inharmonicity, B,
/// stretches its partials sharp as a stiff string's are. Its lowest note is a setting, as it
/// sets the line it keeps.
///
/// The places and the unison (docs/modules/filters/string.md, sections 3.3 and 3.4): the strike
/// point is
/// where along the string the sound goes in, and the pickup point where it is heard, each from
/// 0 to 1, by a comb (calmsynth_dsp::string::Place), and each at 0 no place at all, the string
/// as it was. The unison is so many strings for the one note, as a piano has three, the
/// outermost the detune either side of the note, in semitones, and the rest evenly between,
/// added and divided by their number: they beat as a piano's do. And the string holds its
/// voice while it rings on after its key, until it is 90 dB under full scale and for no longer
/// than one and a half of its decay; a voice let go is stilled, so that its next note does not
/// begin with the last one's ringing.
///
/// The string gives out a second sound, `struck`: what it does where it is struck, the sound put
/// in as the strike point's comb has it, with what comes back to the point from the ends, for a
/// felt mallet that feels the string (the mallet's documentation). Connected back to the
/// mallet's string input it closes a cycle, which the patch runs a sample late.
///
/// A damper, where it has one, comes down when the key is let go, as the resonator's does: the
/// string then falls in the damped decay, at every partial where the damper point is 0, no
/// point, and otherwise by how far each partial moves at the point, so that one with a still
/// point there rings on in the decay (calmsynth_dsp::string, the damper). A release the sustain
/// pedal keeps is a key still down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringResonator {
    pub pitch: f32,
    pub decay: f32,
    pub top_decay: f32,
    pub inharmonicity: f32,
    /// The lowest note it can play, in hertz.
    pub lowest: f32,
    /// Where it is struck and where it is heard, from 0 to 1 along it; 0 for nowhere.
    pub strike: f32,
    pub pickup: f32,
    /// How many strings sound for the one note, from 1 to [`MOST_STRINGS`].
    pub unison: usize,
    /// How far the outermost of them are from the note, in semitones.
    pub detune: f32,
    /// Whether a damper comes down when the key is let go; how long it then rings, in seconds;
    /// and where along it the damper presses, from 0 to 1, 0 for no point.
    pub damper: bool,
    pub damped_decay: f32,
    pub damper_point: f32,
}

/// The most strings to a note.
pub const MOST_STRINGS: usize = 8;

/// Below this amplitude a string no longer holds its voice: 90 dB under full scale.
const STRING_HELD_ABOVE: f32 = 3.2e-5;

impl StringResonator {
    pub const STRUCK: usize = 1;
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const DECAY: usize = 2;
    pub const TOP_DECAY: usize = 3;
    pub const INHARMONICITY: usize = 4;
    pub const STRIKE_POINT: usize = 5;
    pub const PICKUP_POINT: usize = 6;
    pub const DETUNE: usize = 7;
    pub const DAMPED_DECAY: usize = 8;
    pub const DAMPER_POINT: usize = 9;

    /// The same, with a damper that falls when the key is let go.
    pub fn damped(self, seconds: f32, point: f32) -> Self {
        Self {
            damper: true,
            damped_decay: seconds,
            damper_point: point,
            ..self
        }
    }

    /// The samples each string's line keeps: longer with a damper, for its taps.
    fn line(&self, rate: f32) -> usize {
        if self.damper {
            KarplusStrong::longest_damped(self.lowest, rate)
        } else {
            KarplusStrong::longest(self.lowest, rate)
        }
    }
}

impl Default for StringResonator {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            decay: 2.0,
            top_decay: 0.5,
            inharmonicity: 0.0,
            lowest: 20.0,
            strike: 0.0,
            pickup: 0.0,
            unison: 1,
            detune: 0.03,
            damper: false,
            damped_decay: 0.2,
            damper_point: 0.0,
        }
    }
}

struct StringVoice {
    /// For each channel, the strings of its unison, where they are struck and heard, and the
    /// strike point again for what the string does there.
    strings: [Box<[KarplusStrong]>; 2],
    struck: [Place; 2],
    picked: [Place; 2],
    felt: [Place; 2],
    /// Each string's pitch over the note's, and the detune they were worked out from, to the
    /// bit.
    ratios: Box<[f32]>,
    detune_was: u32,
    /// Whether the right strings are the left, having heard the same in every bit since they
    /// were last still; while they are, only the left are run, and their sound copied.
    alike: bool,
    /// For each channel, how many samples since it was last loud enough to hear; and within
    /// how many the string is taken to ring still, two periods of its lowest note, as a wave
    /// passes through nothing twice a period.
    quiet_for: [u32; 2],
    rings_within: u32,
    /// Samples since the key was let go, and the decay last heard, in seconds.
    released: u32,
    rings: f32,
    rate: f32,
    damper: bool,
}

impl ModuleSpec for StringResonator {
    fn name(&self) -> &'static str {
        "string"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "lowest",
                value: SettingValue::Number {
                    value: f64::from(self.lowest),
                    unit: "Hz",
                },
            },
            Setting {
                category: "",
                name: "unison",
                value: SettingValue::Whole {
                    value: self.unison as i64,
                    least: 1,
                    most: MOST_STRINGS as i64,
                },
            },
            Setting {
                category: "",
                name: "damper",
                value: SettingValue::Switch(self.damper),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "lowest" => match change.number()? {
                hertz if (5.0..=1000.0).contains(&hertz) => Ok(Arc::new(Self {
                    lowest: hertz as f32,
                    ..*self
                })),
                _ => Err(EditError::OutOfRange),
            },
            "unison" => Ok(Arc::new(Self {
                unison: change.whole(1, MOST_STRINGS as i64)? as usize,
                ..*self
            })),
            "damper" => Ok(Arc::new(Self {
                damper: change.switch()?,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let place = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .depth(0.0, 0.1)
                .nudged_by(0.01)
        };
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0),
            Input::parameter("decay", self.decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("top decay", self.top_decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.5)
                .nudged_by(0.05),
            Input::parameter("inharmonicity", self.inharmonicity, Combines::Adds)
                .range(0.0, 0.1)
                .depth(0.0, 0.001)
                .nudged_by(0.0001),
            place("strike point", self.strike),
            place("pickup point", self.pickup),
            Input::parameter("detune", self.detune, Combines::Adds)
                .unit("semitones")
                .range(0.0, 1.0)
                .depth(0.0, 0.05)
                .nudged_by(0.01)
                .used(self.unison > 1),
            Input::parameter("damped decay", self.damped_decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.1)
                .nudged_by(0.01)
                .used(self.damper),
            place("damper point", self.damper_point).used(self.damper),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::audio("struck")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let rate = config.sample_rate as f32;
        let line = calmsynth_dsp::line::Line::storage_len(self.line(rate)) * size_of::<f32>();
        let strings = 2 * self.unison * (size_of::<KarplusStrong>() + line);
        let places = 6 * Place::storage_len(self.lowest, rate) * size_of::<f32>();
        let ratios = self.unison * size_of::<f32>();
        Each::<StringVoice>::memory(voices) + voices * (strings + places + ratios)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let line = self.line(rate);
        let strings = || {
            (0..self.unison)
                .map(|_| KarplusStrong::with_line(self.lowest, rate, line))
                .collect::<Vec<_>>()
                .into_boxed_slice()
        };
        let place = || Place::new(self.lowest, rate);
        Each::build(numbering.count, || StringVoice {
            strings: [strings(), strings()],
            struck: [place(), place()],
            picked: [place(), place()],
            felt: [place(), place()],
            ratios: vec![1.0; self.unison].into_boxed_slice(),
            detune_was: u32::MAX,
            alike: true,
            quiet_for: [u32::MAX; 2],
            rings_within: (2.0 * rate / self.lowest.max(1.0)).ceil() as u32,
            released: 0,
            rings: 0.0,
            rate,
            damper: self.damper,
        })
    }
}

impl Voice for StringVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StringResonator::AUDIO);
        // The pitch arrives in hertz, the map having taken it from semitones.
        let pitch = inputs.stereo(StringResonator::PITCH);
        let decay = inputs.mono(StringResonator::DECAY);
        let top = inputs.mono(StringResonator::TOP_DECAY);
        let inharmonicity = inputs.mono(StringResonator::INHARMONICITY);
        let strike = inputs.mono(StringResonator::STRIKE_POINT);
        let pickup = inputs.mono(StringResonator::PICKUP_POINT);
        let detune = inputs.mono(StringResonator::DETUNE);
        let damped = inputs.mono(StringResonator::DAMPED_DECAY);
        let damper_point = inputs.mono(StringResonator::DAMPER_POINT);
        let span = inputs.span();
        // The damper is down with the key up; with no point it is the loss retuned to the
        // damped decay, which is never longer than the decay, and with one a comb on the loss.
        let down = self.damper && !note.gate;
        let pointed = down && damper_point.iter().any(|&place| Place::is_one(place));
        self.released = if note.gate { 0 } else { self.released.saturating_add(span as u32) };
        if let Some(&decay) = decay.last() {
            self.rings = if decay.is_finite() { decay.clamp(0.001, 1000.0) } else { 1000.0 };
        }
        // The two sides alike, as a mono pluck makes them, the left is run and copied; the
        // first time they differ, the right takes up the left's state and goes its own way.
        let alike = crate::modules::same(sound[0], sound[1]) && crate::modules::same(pitch[0], pitch[1]);
        if self.alike && !alike {
            let [left, right] = &mut self.strings;
            for (left, right) in left.iter().zip(right.iter_mut()) {
                right.copy_from(left);
            }
            let [left, right] = &mut self.struck;
            right.copy_from(left);
            let [left, right] = &mut self.picked;
            right.copy_from(left);
            let [left, right] = &mut self.felt;
            right.copy_from(left);
            self.quiet_for[1] = self.quiet_for[0];
            self.alike = false;
        }
        let channels = if self.alike { 1 } else { 2 };
        let copies = self.ratios.len();
        // One string with no places, the string as it was, goes by a loop with nothing else in
        // it, which the compiler keeps in its registers; it gives what the loop below would.
        let plain = copies == 1
            && !pointed
            && !strike.iter().chain(pickup).any(|&place| Place::is_one(place));
        // The decay and top decay as the loss hears them: the damped decay with the damper
        // down and no point.
        let damping = |at: usize| -> (f32, f32) {
            if down && !Place::is_one(damper_point[at]) {
                let damped = damped[at].min(decay[at]);
                (damped, top[at].min(damped))
            } else {
                (decay[at], top[at])
            }
        };
        let [heard, felt_out] = outputs.stereo_pair(0, StringResonator::STRUCK);
        for (channel, (heard, felt_out)) in heard.into_iter().zip(felt_out).enumerate().take(channels) {
            let strings = &mut self.strings[channel];
            let (struck, picked, felt) = (&mut self.struck[channel], &mut self.picked[channel], &mut self.felt[channel]);
            if plain {
                struck.none();
                picked.none();
                felt.none();
                let string = &mut strings[0];
                for (at, (out, at_strike)) in heard.iter_mut().zip(felt_out.iter_mut()).enumerate() {
                    let (decay, top) = damping(at);
                    let x = sound[channel][at];
                    *out = string.next(x, pitch[channel][at], decay, top, inharmonicity[at]);
                    *at_strike = x + *out;
                }
            } else {
                for (at, (out, at_strike)) in heard.iter_mut().zip(felt_out.iter_mut()).enumerate() {
                    if copies > 1 && detune[at].to_bits() != self.detune_was {
                        // The outermost the detune either side of the note, the rest evenly
                        // between.
                        self.detune_was = detune[at].to_bits();
                        let detune = if detune[at].is_finite() { f64::from(detune[at]) } else { 0.0 };
                        for (copy, ratio) in self.ratios.iter_mut().enumerate() {
                            let along = 2.0 * copy as f64 / (copies - 1) as f64 - 1.0;
                            *ratio = calmsynth_dsp::pitch::exp2(along * detune / 12.0) as f32;
                        }
                    }
                    let hertz = pitch[channel][at];
                    let x = struck.next(sound[channel][at], strike[at], hertz, self.rate);
                    let (decay, top) = damping(at);
                    let stiffness = inharmonicity[at];
                    let point = if down { damper_point[at] } else { 0.0 };
                    let ring = |string: &mut KarplusStrong, hertz: f32| {
                        if Place::is_one(point) {
                            string.next_damped(x, hertz, decay, top, stiffness, damped[at], point)
                        } else {
                            string.next(x, hertz, decay, top, stiffness)
                        }
                    };
                    let rung = if copies == 1 {
                        ring(&mut strings[0], hertz)
                    } else {
                        // The strings of the unison read in turn and then run side by side
                        // (KarplusStrong::rest_many), which is what one after another gives, to
                        // the bit, in a third of the time.
                        let damper = Place::is_one(point).then_some((damped[at], point));
                        let mut read = [0.0f32; MOST_STRINGS];
                        let (first, others) = strings.split_first_mut().expect("a unison has a string");
                        read[0] = first.read_tuned(hertz * self.ratios[0], decay, top, stiffness, damper);
                        // The first string fits its allpasses and the rest take its fit up,
                        // being within the ten cents a fit is kept over.
                        for (read, (string, &ratio)) in read[1..].iter_mut().zip(others.iter_mut().zip(&self.ratios[1..])) {
                            string.adopt_fit(first);
                            *read = string.read_tuned(hertz * ratio, decay, top, stiffness, damper);
                        }
                        KarplusStrong::rest_many(strings, x, &mut read[..copies]);
                        let mut sum = 0.0;
                        for &heard in &read[..copies] {
                            sum += heard;
                        }
                        sum / copies as f32
                    };
                    *out = picked.next(rung, pickup[at], hertz, self.rate);
                    // What the string does where it is struck: the sound put in, as the strike
                    // point's comb has it, and what comes back there from the ends.
                    *at_strike = x + felt.next(rung, strike[at], hertz, self.rate);
                }
            }
            // How long since it was last loud enough to hear, for whether it still rings: a
            // count of samples, so that it is the same however the samples are cut into spans,
            // and found from the end of the span, which while it rings is at once.
            let quiet = &mut self.quiet_for[channel];
            *quiet = match heard.iter().rposition(|out| out.abs() >= STRING_HELD_ABOVE) {
                Some(last) => (heard.len() - 1 - last) as u32,
                None => quiet.saturating_add(heard.len() as u32),
            };
        }
        if self.alike {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
            let [left, right] = outputs.stereo(StringResonator::STRUCK);
            right.copy_from_slice(left);
        }
    }

    /// While it rings on after its key is let go: until it is 90 dB under full scale, and for no
    /// longer than one and a half of its decay, in which it falls 90 dB of itself, so that a
    /// sound that never stops going into it does not hold the voice for good.
    fn holds(&self) -> bool {
        let longest = 1.5 * f64::from(self.rings) * f64::from(self.rate);
        let quiet = if self.alike { self.quiet_for[0] } else { self.quiet_for[0].min(self.quiet_for[1]) };
        f64::from(self.released) < longest && quiet < self.rings_within
    }

    fn ended(&mut self) {
        for channel in &mut self.strings {
            for string in channel.iter_mut() {
                string.clear();
            }
        }
        for place in self.struck.iter_mut().chain(&mut self.picked).chain(&mut self.felt) {
            place.clear();
        }
        self.quiet_for = [u32::MAX; 2];
        self.alike = true;
    }
}

// ── The phaser ──

/// A phaser: the sound through so many first-order allpasses, 2 to 12, a setting, whose
/// frequency sweeps from low to high and back in equal steps of octaves at the rate, fed back by
/// the feedback, from -0.95 to 0.95, and mixed with the sound; at a mix of a half, the notches
/// are deepest. The right channel's sweep is a quarter of a cycle behind the left's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phaser {
    pub rate: f32,
    pub low: f32,
    pub high: f32,
    pub feedback: f32,
    pub mix: f32,
    pub stages: usize,
}

impl Phaser {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const LOW: usize = 2;
    pub const HIGH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
    const MOST_STAGES: usize = 12;
}

impl Default for Phaser {
    fn default() -> Self {
        Self {
            rate: 0.3,
            low: 200.0,
            high: 3000.0,
            feedback: 0.4,
            mix: 0.5,
            stages: 4,
        }
    }
}

struct PhaserVoice {
    /// Each stage's integrator, a channel each; and each channel's last output, fed back.
    states: [[f32; Phaser::MOST_STAGES]; 2],
    back: [f32; 2],
    stages: usize,
    phase: f64,
    period: f64,
}

impl ModuleSpec for Phaser {
    fn name(&self) -> &'static str {
        "phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "stages",
            value: SettingValue::Whole {
                value: self.stages as i64,
                least: 2,
                most: Self::MOST_STAGES as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "stages" => Ok(Arc::new(Self {
                stages: change.whole(2, Self::MOST_STAGES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let hertz = |name, rest| {
            Input::parameter(name, rest, Combines::Multiplies).unit("Hz")
        };
        vec![
            Input::audio("audio"),
            hertz("rate", self.rate),
            hertz("low", self.low).nudged_by(10.0),
            hertz("high", self.high).nudged_by(100.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PhaserVoice {
            states: [[0.0; Phaser::MOST_STAGES]; 2],
            back: [0.0; 2],
            stages: self.stages,
            phase: 0.0,
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for PhaserVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Phaser::AUDIO);
        let [rate, low, high, feedback, mix] =
            [Phaser::RATE, Phaser::LOW, Phaser::HIGH, Phaser::FEEDBACK, Phaser::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let period = self.period as f32;
        for at in 0..sound[0].len() {
            let (lo, hi) = (low[at].max(1.0), high[at].max(1.0));
            let back = feedback[at].clamp(-0.95, 0.95);
            let mut out = [0.0; 2];
            for channel in 0..2 {
                let swing = 0.5
                    + 0.5
                        * libm::sin(std::f64::consts::TAU * (self.phase - 0.25 * channel as f64))
                            as f32;
                let hertz = lo * libm::powf(hi / lo, swing);
                let g = warped(hertz, period);
                let a = g / (1.0 + g);
                let x = sound[channel][at];
                let mut s = x + back * self.back[channel];
                for state in &mut self.states[channel][..self.stages] {
                    // A first-order allpass: twice the one-pole low pass less what went in.
                    let v = (s - *state) * a;
                    let lowpassed = v + *state;
                    *state = lowpassed + v;
                    s = 2.0 * lowpassed - s;
                }
                self.back[channel] = s;
                out[channel] = mixed(x, s, mix[at]);
            }
            left[at] = out[0];
            right[at] = out[1];
            self.phase += f64::from(rate[at]) * self.period;
            self.phase -= self.phase.floor();
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.states = [[0.0; Phaser::MOST_STAGES]; 2];
        self.back = [0.0; 2];
    }
}

// ── Width ──

/// Stereo width by mid and side: the side, half the difference of the two channels, is scaled by
/// the width, 0 for mono, 1 as it was, 2 twice as wide; and below the mono-below frequency, by a
/// Butterworth high pass of 12 dB an octave on the side, the bass is made mono. A mono-below of
/// nothing leaves the side whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub width: f32,
    pub mono_below: f32,
}

impl Width {
    pub const AUDIO: usize = 0;
    pub const WIDTH: usize = 1;
    pub const MONO_BELOW: usize = 2;
}

struct WidthVoice {
    section: Section,
    period: f32,
}

impl ModuleSpec for Width {
    fn name(&self) -> &'static str {
        "width"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("mono below", self.mono_below, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 100.0)
                .nudged_by(10.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<WidthVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || WidthVoice {
            section: Section::default(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for WidthVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Width::AUDIO);
        let width = inputs.mono(Width::WIDTH);
        let below = inputs.mono(Width::MONO_BELOW);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            let (mid, mut side) = (0.5 * (l[at] + r[at]), 0.5 * (l[at] - r[at]));
            if below[at] > 0.0 {
                side = self.section.high_pass(side, warped(below[at], self.period));
            }
            side *= width[at];
            left[at] = mid + side;
            right[at] = mid - side;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.section = Section::default();
    }
}

// ── Mid and side ──

/// Mid and side as routing: the split turns left and right into mid and side, each a sound of one
/// channel, so that what is put between it and the join works on the mid or the side alone; the
/// join turns them back.
///
/// ```text
/// mid = (left + right) / 2,  side = (left - right) / 2
/// left = mid + side,         right = mid - side
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideSplit;

impl MidSideSplit {
    pub const AUDIO: usize = 0;
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideSplitVoice;

impl ModuleSpec for MidSideSplit {
    fn name(&self) -> &'static str {
        "mid side split"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("mid", -1.0, 1.0).sound(),
            Output::mono("side", -1.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidSideSplitVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideSplitVoice)
    }
}

impl Voice for MidSideSplitVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(MidSideSplit::AUDIO);
        let [mid, side] = outputs.mono_pair(MidSideSplit::MID, MidSideSplit::SIDE);
        for at in 0..l.len() {
            mid[at] = 0.5 * (l[at] + r[at]);
            side[at] = 0.5 * (l[at] - r[at]);
        }
    }
}

/// The other end of [`MidSideSplit`]: a mid and a side, each a sound of one channel, turned back
/// into left and right. A mid alone is heard in the middle; a side alone is a sound whose middle
/// is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideJoin;

impl MidSideJoin {
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideJoinVoice;

impl ModuleSpec for MidSideJoin {
    fn name(&self) -> &'static str {
        "mid side join"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::mono_audio("mid"), Input::mono_audio("side")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidSideJoinVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideJoinVoice)
    }
}

impl Voice for MidSideJoinVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let mid = inputs.mono(MidSideJoin::MID);
        let side = inputs.mono(MidSideJoin::SIDE);
        let [left, right] = outputs.stereo(0);
        for at in 0..mid.len() {
            left[at] = mid[at] + side[at];
            right[at] = mid[at] - side[at];
        }
    }
}

// ── The DC blocker ──

/// A DC blocker (Rory, 5 October 2026): a one-pole high pass, y[n] = x[n] - x[n-1] + R y[n-1],
/// R = exp(-2 pi f / rate), whose frequency is 3 dB down. It takes out a constant offset, which
/// is no sound but takes headroom, steps at a note's ends, and moves what a compressor or a
/// shaper does. First order, so a step dies away with no overshoot, in 1 / (2 pi f) seconds, 32
/// ms at 5 Hz, where 30 Hz loses 0.15 dB. Its state is kept in double precision, R being within
/// a thousandth of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DcBlocker {
    pub frequency: f32,
}

impl DcBlocker {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
}

struct DcBlockerVoice {
    /// The last input and output of each side.
    last_in: [f64; 2],
    last_out: [f64; 2],
    period: f64,
}

impl ModuleSpec for DcBlocker {
    fn name(&self) -> &'static str {
        "DC blocker"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .range(0.5, 40.0)
                .nudged_by(1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DcBlockerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DcBlockerVoice {
            last_in: [0.0; 2],
            last_out: [0.0; 2],
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for DcBlockerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DcBlocker::AUDIO);
        let frequency = inputs.mono(DcBlocker::FREQUENCY);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let f = f64::from(frequency[at]);
            let f = if f.is_finite() { f.max(0.0) } else { 0.0 };
            let r = libm::exp(-std::f64::consts::TAU * f * self.period);
            for side in 0..2 {
                let x = f64::from(sound[side][at]);
                let x = if x.is_finite() { x } else { 0.0 };
                let y = x - self.last_in[side] + r * self.last_out[side];
                self.last_in[side] = x;
                self.last_out[side] = y;
                let out = if side == 0 { &mut left[at] } else { &mut right[at] };
                *out = y as f32;
            }
        }
    }

    fn ended(&mut self) {
        self.last_in = [0.0; 2];
        self.last_out = [0.0; 2];
    }
}

// ── The phase inverter ──

/// Which sides a phase inverter turns over, in the order its setting lists them.
const INVERTED_SIDES: &[&str] = &["both", "left", "right"];

/// A phase inverter (Rory, 5 October 2026): the sound times -1, on both sides, the left, or the
/// right. Added to the sound it came from it cancels; on one side alone it is a stereo sound
/// whose middle is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseInverter {
    /// Whether each side, the left and the right, is turned over.
    pub inverted: [bool; 2],
}

impl PhaseInverter {
    pub const AUDIO: usize = 0;
}

struct PhaseInverterVoice {
    signs: [f32; 2],
}

impl ModuleSpec for PhaseInverter {
    fn name(&self) -> &'static str {
        "phase inverter"
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = match self.inverted {
            [true, false] => 1,
            [false, true] => 2,
            _ => 0,
        };
        vec![Setting {
            category: "",
            name: "sides",
            value: SettingValue::Choice {
                chosen,
                options: INVERTED_SIDES,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "sides" => Ok(Arc::new(PhaseInverter {
                inverted: match change.choice(INVERTED_SIDES)? {
                    1 => [true, false],
                    2 => [false, true],
                    _ => [true, true],
                },
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PhaseInverterVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let signs = self.inverted.map(|turned| if turned { -1.0 } else { 1.0 });
        Each::build(numbering.count, || PhaseInverterVoice { signs })
    }
}

impl Voice for PhaseInverterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(PhaseInverter::AUDIO);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            left[at] = self.signs[0] * l[at];
            right[at] = self.signs[1] * r[at];
        }
    }
}

// ── Distortion ──

/// A waveshaper: the sound times its drive, an input in dB that what is connected adds to and
/// that the module is given as a gain (Rory, 2 October 2026), through a shape, soft (tanh), hard (held at 1),
/// fold (sin, folding back past 1), or lopsided (tanh moved by the bias, for even harmonics),
/// antialiased by its antiderivative, and mixed with the sound. A shape makes harmonics far above
/// half the rate, which fold back as tones that are no harmonic of anything, so it is oversampled,
/// 4 times to begin with (Rory, 30 September 2026: an algorithm that leans on oversampling may
/// have its own), a setting from none to 8 times; the sound is mixed in at the higher rate too,
/// so that dry and wet pass the same filters. It is late by a few samples, not declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    pub shape: shaper::Shape,
    /// Where the drive rests, in dB.
    pub drive: f32,
    pub bias: f32,
    pub mix: f32,
    pub oversampling: Factor,
    /// Serum's shapes' drive, inside the shape, from 0 to 1 (dsp/src/shaper.rs).
    pub amount: f32,
}

const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

impl Distortion {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const MIX: usize = 3;
    pub const AMOUNT: usize = 4;
}

const SHAPES: [shaper::Shape; 16] = [
    shaper::Shape::Soft,
    shaper::Shape::Hard,
    shaper::Shape::Fold,
    shaper::Shape::Lopsided,
    shaper::Shape::Tube,
    shaper::Shape::SoftKnee,
    shaper::Shape::Diode,
    shaper::Shape::DiodeSine,
    shaper::Shape::LinearFold,
    shaper::Shape::SineFold,
    shaper::Shape::ZeroSquare,
    shaper::Shape::Asymmetric,
    shaper::Shape::Rectify,
    shaper::Shape::SineShaper,
    shaper::Shape::StompBox,
    shaper::Shape::Tape,
];

/// Whether a shape takes the amount, as Serum's do.
fn takes_amount(shape: shaper::Shape) -> bool {
    !matches!(shape, shaper::Shape::Soft | shaper::Shape::Hard | shaper::Shape::Fold | shaper::Shape::Lopsided | shaper::Shape::Pickup)
}

struct DistortionVoice {
    shape: shaper::Shape,
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
}

impl ModuleSpec for Distortion {
    fn name(&self) -> &'static str {
        "distortion"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES.iter().position(|&s| s == self.shape).unwrap_or(0),
                    options: options::DISTORTIONS,
                },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                    options: options::OVERSAMPLING,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = SHAPES[change.choice(options::DISTORTIONS)?],
            "oversampling" => {
                changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?]
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::decibels("drive", self.drive).range(-24.0, 36.0),
            Input::parameter("bias", self.bias, Combines::Adds)
                .range(-1.0, 1.0)
                .used(self.shape == shaper::Shape::Lopsided),
            Input::parameter("mix", self.mix, Combines::Adds),
            Input::parameter("amount", self.amount, Combines::Adds).used(takes_amount(self.shape)),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DistortionVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortionVoice {
            shape: self.shape,
            factor: self.oversampling,
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
        })
    }
}

impl Voice for DistortionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Distortion::AUDIO);
        let [drive, bias, mix, amount] = [Distortion::DRIVE, Distortion::BIAS, Distortion::MIX, Distortion::AMOUNT]
            .map(|port| inputs.mono(port));
        // Serum's shapes take their amount where the others take the bias.
        let bias = if takes_amount(self.shape) { amount } else { bias };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let (drive, bias, mix, shape) = (drive[at], bias[at], mix[at], self.shape);
                *out = oversampler.run(self.factor, sound[channel][at], |x| {
                    mixed(x, shaper.next(shape, x * drive, bias), mix)
                });
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shaper::new(); 2];
        self.oversamplers = [Oversampler::new(); 2];
    }
}

// ── The bit crusher ──

/// Fewer bits: each sample rounded to the nearest of 2^bits steps from -1 to 1, the bits an input
/// that need not be whole, so it may sweep; mixed with the sound. For a lower rate, sample and
/// hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crusher {
    pub bits: f32,
    pub mix: f32,
}

impl Crusher {
    pub const AUDIO: usize = 0;
    pub const BITS: usize = 1;
    pub const MIX: usize = 2;
}

struct CrusherVoice;

impl ModuleSpec for Crusher {
    fn name(&self) -> &'static str {
        "bit crusher"
    }

    fn short_name(&self) -> &'static str {
        "crush"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("bits", self.bits, Combines::Adds)
                .range(1.0, 16.0)
                .depth(-2.0, 2.0)
                .nudged_by(1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CrusherVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || CrusherVoice)
    }
}

impl Voice for CrusherVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Crusher::AUDIO);
        let bits = inputs.mono(Crusher::BITS);
        let mix = inputs.mono(Crusher::MIX);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                // Half the number of steps: a step is 1 over it.
                let half = libm::exp2f(bits[at].clamp(1.0, 24.0) - 1.0);
                let crushed = (x * half).round() / half;
                *out = mixed(x, crushed, mix[at]);
            }
        }
    }
}
