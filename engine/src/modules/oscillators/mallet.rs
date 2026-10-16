//! The mallet: one blow for each note, a short pulse of force to be put into a resonator, a
//! string, or a tube (filters/resonator.rs, string.rs, tube.rs). The blow, round or felt, is
//! calmsynth_dsp::mallet; this module strikes it from the note and its inputs, each read at the
//! sample a blow begins and held for that blow, lets it fall into bounces, and strikes again at a
//! gate. It is per voice, in the oscillators category, as there is none for parts of instruments;
//! its output is mono, the same on both sides. It holds its voice while a blow is pending or being
//! given or a bounce is still to come, so a tapped key bounces on; a voice let go forgets them.
//!
//! The felt blow feels the string it strikes through its "string" input, wired from the string's
//! "struck" output; that connection closes a cycle and is delayed by a sample. The left side is
//! heard. The instrument kit's hammer is the hammer and string as two bodies
//! (calmsynth_dsp::mallet::Blow::next_against); this module uses the felt blow alone.
//!
//! patches/marimba.calmsynth, a mallet into a resonator with modes at 1, 4, and 10, is at
//! 220.00 Hz at A3, its fourth harmonic 12 dB down and its tenth 62; patches/electric
//! piano.calmsynth's hammer has a hardness following the key from 300 Hz to 3000, stiffening 0.6
//! octaves.
//!
//! Tested in dsp/src/mallet.rs: the blow's contact, peak, area, spectrum, and noise, the felt
//! blow's sharper spectrum and its feeling the string, and inputs out of range held finite; in
//! testing/tests/instrument.rs: one blow a note, softer and longer for a softer one
//! (`a_mallet_gives_one_blow_a_note_softer_and_longer_for_a_softer_note`), bounces as a ball's
//! (`a_mallet_let_fall_bounces_as_a_ball_does`), a gate striking and noise making no two blows
//! alike, and a felt hammer fed back from a string at C7 brighter than one with no give, the
//! same as the reference.
//!
//! Open: bounces take one number for both strength and time; Pianoteq has four.

use std::sync::Arc;

use calmsynth_dsp::decibels;
use calmsynth_dsp::mallet::{self, Blow, BlowShape};
use calmsynth_dsp::pitch::exp2;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A mallet: one blow for each note, a pulse as long as the mallet is in touch with what it
/// strikes (calmsynth_dsp::mallet), to be put into a resonator or a string.
///
/// Its hardness is in hertz: the blow is in touch for one over it, and drives what it strikes
/// fully up to about half of it, by half at it, and not at all from twice it. A blow carries
/// the same push however hard, so hardening it brightens what it strikes and leaves the low
/// partials as they were. The note's velocity is in the blow of itself: the softest note is
/// softer than the hardest by the dynamics, in dB, and less hard by the stiffening, in octaves,
/// as felt is that is not pressed far. A share of the blow may be noise. A mallet let fall
/// bounces: the first bounce comes the bounce time after the blow of the hardest note, and
/// sooner after a softer one, and each bounce is weaker and sooner than the last by the
/// bounciness, as a ball's are. A gate opening at its trigger strikes too, at the velocity of
/// the note being played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mallet {
    /// A plain multiplier: a blow of amplitude 1 at a hardness of 1000 Hz peaks at full scale.
    pub amplitude: f32,
    /// In hertz: felt on a low string is about 250 Hz, a hard stick on a bar about 5 kHz.
    pub hardness: f32,
    /// How the blow is given: the round hump, or the felt's law, which feels the string.
    pub blow: BlowShape,
    /// How far the string, where it is struck, moves the felt, from 0, a string that does not
    /// move, to 4.
    pub give: f32,
    /// In dB.
    pub dynamics: f32,
    /// In octaves.
    pub stiffening: f32,
    /// The share of the blow that is noise, held from 0 to 1.
    pub noise: f32,
    /// In seconds; nothing for a mallet that does not bounce.
    pub bounce_time: f32,
    pub bounciness: f32,
}

impl Mallet {
    pub const AMPLITUDE: usize = 0;
    pub const HARDNESS: usize = 1;
    pub const DYNAMICS: usize = 2;
    pub const STIFFENING: usize = 3;
    pub const NOISE: usize = 4;
    pub const BOUNCE_TIME: usize = 5;
    pub const BOUNCINESS: usize = 6;
    pub const TRIGGER: usize = 7;
    pub const STRING: usize = 8;
    pub const GIVE: usize = 9;

    /// The same, striking by the felt's law.
    pub fn felt(self) -> Self {
        Self {
            blow: BlowShape::Felt,
            ..self
        }
    }
}

const BLOWS: [BlowShape; 2] = [BlowShape::Round, BlowShape::Felt];

impl Default for Mallet {
    fn default() -> Self {
        Self {
            amplitude: 1.0,
            hardness: mallet::REFERENCE,
            blow: BlowShape::Round,
            give: 1.0,
            dynamics: 12.0,
            stiffening: 1.0,
            noise: 0.0,
            bounce_time: 0.0,
            bounciness: 0.5,
        }
    }
}

/// The most a bounce keeps of the blow before it.
const MOST_BOUNCINESS: f32 = 0.95;

/// A bounce weaker than this share of its note's blow is not played, nor any after it.
const FAINTEST_BOUNCE: f32 = 0.001;

/// The bounces still to come.
#[derive(Clone, Copy)]
struct Bounces {
    /// Samples until the next.
    countdown: u32,
    /// How long after the last blow the next comes, in samples, and what share of the note's
    /// blow it is.
    gap: f64,
    share: f32,
    /// What each keeps of the one before.
    keeps: f32,
}

struct MalletVoice {
    blow: Blow,
    /// Whether the blow is the felt's, which feels the string.
    felt: bool,
    bounces: Option<Bounces>,
    /// Whether a note has begun and its blow is still to be struck, at the next sample.
    pending: bool,
    trigger: Gate,
    random: u64,
    rate: f32,
}

impl MalletVoice {
    /// Strikes, at sample `at`: a blow of `share` of what the note's velocity makes, 1 for the
    /// note's own and less for a bounce, which is so weaker and duller. A blow begun while another
    /// is being given takes its place.
    fn strike(&mut self, at: usize, inputs: &VoiceInputs<'_>, velocity: f32, share: f32) {
        let heard = |port: usize| {
            let value = inputs.mono(port)[at];
            if value.is_finite() { value } else { 0.0 }
        };
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        let softer = decibels::gain(-heard(Mallet::DYNAMICS).max(0.0) * (1.0 - velocity));
        let duller = heard(Mallet::STIFFENING).max(0.0) * (1.0 - velocity * share);
        let hardness = heard(Mallet::HARDNESS).max(0.0) * exp2(f64::from(-duller)) as f32;
        let length = mallet::contact(hardness, self.rate);
        let peak = heard(Mallet::AMPLITUDE) * softer * share * mallet::height(hardness, self.rate);
        self.blow.begin(length, peak, heard(Mallet::NOISE));
    }

    /// Sets the bounces that follow a note's blow struck at sample `at`: the first after the
    /// bounce time scaled by the velocity, sooner for a softer note as from a lower drop, and
    /// none where that is not longer than the blow.
    fn let_fall(&mut self, at: usize, inputs: &VoiceInputs<'_>, velocity: f32) {
        let time = inputs.mono(Mallet::BOUNCE_TIME)[at];
        let keeps = inputs.mono(Mallet::BOUNCINESS)[at];
        self.bounces = None;
        if !(time > 0.0 && keeps > 0.0 && time.is_finite()) {
            return;
        }
        let keeps = keeps.min(MOST_BOUNCINESS);
        let gap = f64::from(time.min(10.0)) * f64::from(velocity.clamp(0.0, 1.0)) * f64::from(self.rate);
        if gap > f64::from(self.blow.length()) {
            self.bounces = Some(Bounces {
                countdown: gap.round() as u32,
                gap,
                share: keeps,
                keeps,
            });
        }
    }
}

impl ModuleSpec for Mallet {
    fn name(&self) -> &'static str {
        "mallet"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "blow",
            value: SettingValue::Choice {
                chosen: BLOWS.iter().position(|&b| b == self.blow).unwrap_or(0),
                options: options::BLOWS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "blow" => Ok(Arc::new(Self {
                blow: BLOWS[change.choice(options::BLOWS)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let felt = self.blow == BlowShape::Felt;
        vec![
            Input::parameter("amplitude", self.amplitude, Combines::Multiplies),
            Input::parameter("hardness", self.hardness, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(100.0),
            Input::parameter("dynamics", self.dynamics, Combines::Adds)
                .unit("dB")
                .range(0.0, 60.0)
                .depth(0.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("stiffening", self.stiffening, Combines::Adds)
                .unit("octaves")
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("noise", self.noise, Combines::Adds)
                .depth(0.0, 0.25)
                .nudged_by(0.05),
            Input::parameter("bounce time", self.bounce_time, Combines::Adds)
                .unit("seconds")
                .range(0.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("bounciness", self.bounciness, Combines::Adds)
                .depth(0.0, 0.1)
                .nudged_by(0.05),
            Input::gate("trigger", 0.0, Combines::Adds),
            Input::audio("string").used(felt),
            Input::parameter("give", self.give, Combines::Adds)
                .range(0.0, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1)
                .used(felt),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MalletVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            MalletVoice {
                blow: Blow::shaped(self.blow),
                felt: self.blow == BlowShape::Felt,
                bounces: None,
                pending: false,
                trigger: Gate::default(),
                random: seed(number),
                rate: config.sample_rate as f32,
            }
        })
    }
}

impl Voice for MalletVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let trigger = inputs.mono(Mallet::TRIGGER);
        let string = inputs.stereo(Mallet::STRING)[0];
        let give = inputs.mono(Mallet::GIVE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let opened = self.trigger.hear(trigger[at]);
            if self.pending || opened {
                self.pending = false;
                self.strike(at, &inputs, note.velocity, 1.0);
                self.let_fall(at, &inputs, note.velocity);
            } else if let Some(mut bounces) = self.bounces {
                bounces.countdown = bounces.countdown.saturating_sub(1);
                if bounces.countdown == 0 {
                    self.strike(at, &inputs, note.velocity, bounces.share);
                    bounces.gap *= f64::from(bounces.keeps);
                    bounces.share *= bounces.keeps;
                    bounces.countdown = bounces.gap.round() as u32;
                    // The bounces end where one would be too faint to hear, or would come
                    // before the one before it was over.
                    let over = bounces.share < FAINTEST_BOUNCE || bounces.gap <= f64::from(self.blow.length());
                    self.bounces = (!over).then_some(bounces);
                } else {
                    self.bounces = Some(bounces);
                }
            }
            // A draw for each sample of a blow, whether it has noise in it or not, so that the
            // noise input does not move where in its stream the voice is.
            let noise = if self.blow.going() { draw(&mut self.random) as f32 } else { 0.0 };
            left[at] = if self.felt {
                self.blow.next_felt(noise, string[at], give[at])
            } else {
                self.blow.next(noise)
            };
        }
        right.copy_from_slice(left);
    }

    fn note_on(&mut self, _: bool) {
        self.pending = true;
    }

    /// While a blow is being given or a bounce is still to come.
    fn holds(&self) -> bool {
        self.pending || self.blow.going() || self.bounces.is_some()
    }

    fn ended(&mut self) {
        self.blow.reset();
        self.bounces = None;
        self.pending = false;
    }
}
