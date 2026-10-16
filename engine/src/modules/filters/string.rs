//! The string: a string after Karplus and Strong, made stiff, rung by the sound put into it. A
//! burst of noise or a short pulse through an envelope plucks or strikes it, a mallet strikes it,
//! and a steady sound or a bow (docs/modules/oscillators/bow.md) bows it. It falls 60 dB in its
//! decay at its fundamental and in its top decay at 4 kHz, and its inharmonicity, B, stretches its
//! partials sharp as a stiff string's are. The loop, its loss, the allpasses for the stiffness and
//! their fit, the places, and the damper are calmsynth_dsp::string; the instrument kit's strings
//! are the same arithmetic. Its voicing is per voice. It holds its voice while it rings on after
//! its key, and a voice let go is stilled, so that its next note begins clean.
//!
//! Tested in testing/tests/effects.rs: plucked at A 440 within half a cent, and its damper, at no
//! point and at the middle, changing no bit before the key is let go; in testing/tests/
//! instrument.rs: struck in the middle and heard a third along, no places as it was to the bit, a
//! unison beating where its detune says, stilled when its voice is taken, and let go after it
//! rings; and the loop itself in dsp/src/string.rs, its fundamental within half a cent from 55 to
//! 2637 Hz and its stiff partials within 2.5 cents of the formula. Measured in
//! render/benches/instrument.rs, a sample a voice: a string without places fed noise 12.6 ns,
//! with both places 24.7, three in unison 34.1, three with both places 42.2; each string more of a
//! unison costs about 11.
//!
//! Open: a place of 0 is no place and 0.001 a place so near the end it is nearly silent, a step a
//! player will meet. The unison is evenly spaced, with no blend or stereo spread such as the
//! oscillators' unisons have. A bow at a point along the string needs the string cut in two at
//! the bow; the bow module bows this string at its end, and the instrument kit's bowed string has
//! the point.

use std::sync::Arc;

use calmsynth_dsp::string::{KarplusStrong, Place};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A string. Its pitch follows the note, in semitones from it; there is no frequency input. Its
/// lowest note is a setting, from 5 to 1000 Hz, as it sets the line it keeps.
///
/// The strike point is where along the string the sound goes in, and the pickup point where it
/// is heard, each from 0 to 1, by a comb (calmsynth_dsp::string::Place), and each at 0, or
/// anything not within the string, no place at all: the string as it was, to the bit. The
/// unison is so many strings for the one note, as a piano has three, the outermost the detune
/// either side of the note, in semitones, and the rest evenly between, added and divided by
/// their number: they beat as a piano's do. The strike point is one for the whole unison, at the
/// note's own pitch.
///
/// The string gives out a second sound, `struck`: what it does where it is struck, the sound put
/// in as the strike point's comb has it, with what comes back to the point from the ends, for a
/// felt mallet that feels the string (docs/modules/oscillators/mallet.md). Connected back to the
/// mallet's string input it closes a cycle, which the patch runs a sample late.
///
/// A damper, where it has one, comes down when the key is let go, as the resonator's does: the
/// string then falls in the damped decay, at every partial where the damper point is 0, no
/// point, and otherwise by how far each partial moves at the point, so that one with a still
/// point there rings on in the decay (calmsynth_dsp::string, the damper). A release the sustain
/// pedal keeps is a key still down. With a damper the string keeps a line half as long again,
/// for the tap past the trip.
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
                        // being within the ten cents a fit is kept over, at most half a cent more
                        // error at a detune of 2.5 cents. One further than that takes the fit
                        // once and fits its own, and is not offered the same fit again, so a wide
                        // unison does not search every sample.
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
