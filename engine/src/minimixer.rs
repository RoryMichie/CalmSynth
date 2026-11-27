//! The minimixer (Rory, 25 October 2026): a small mixer every module that makes or works on
//! sound has, under the category "minimixer" among its inputs, so that the gain modules a patch
//! once put before and after a module to trim it are part of the module instead. docs/engine/
//! minimixer.md says what it is and why; this file is its ports and its arithmetic.
//!
//! Before the module, on its first input for sound: an input amplitude and dB, and a pan where
//! the input has two channels. After it, on its first output for sound: the dry, the sound as it
//! came in before the input's gain, with an amplitude and dB, resting at nothing; the wet, the
//! module's own sound, with an amplitude and dB; auto gain, which keeps the wet as loud as the
//! sound coming in; and an output amplitude, dB, and pan. A module with only an output for sound
//! (an oscillator) has only the output's; one with only an input, only the input's.
//!
//! A minimixer at rest costs nothing: the planner plays the module as it ever did. One in use is
//! played as two bodies of its module (docs/engine/planning.md, section 1), the input's before
//! it and the rest after, joined to it by hidden connections as a module of two halves is; the
//! dry goes from the one to the other beside the module, so the planner pads it to arrive with
//! the module's latency, as it pads any connection, and dry and wet never comb.
//!
//! Every gain at rest is exactly 1 and the dry exactly 0, so a minimixer in use and at rest gives
//! the module's sound to the bit.

use std::collections::HashMap;
use std::sync::OnceLock;

use calmsynth_dsp::superfilter::Makeup;

use crate::module::{
    Combines, Each, EngineConfig, Half, HalfPorts, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// The category the minimixer's inputs are shown under; each name begins with it, so it is
/// spoken without it there.
pub const CATEGORY: &str = "minimixer";

/// The categories in the player's list whose kinds have no minimixer: those that neither make nor
/// work on sound. Every other category's kinds have one, so a category new to the list has one
/// unless it is named here (Rory, 7 November 2026: the filter wheel and the Airwindows effects,
/// in categories that came after the list of those that had one, had none). Additive has none
/// yet: its kinds are played within a chain of partials (engine/src/partials.rs), which plays no
/// member's minimixer. The render, which makes sound, would have the output's part alone, as its
/// ports of partials are not sound to a minimixer ([`Shape::of`]).
const UNMIXED_CATEGORIES: &[&str] =
    &["modulators", "gates", "transforms", "DSP code", "notes", "flows", "debugging", "additive"];

/// Kinds in the other categories that have none: the MSEG, a modulator first; and those whose
/// sound is more than one, whose first output or input is not the whole of it: the band splitter,
/// the mid side split and join, the dry wet, which is a mixer already, and the sample
/// interleaver, whose two inputs are heard alike. And Surge XT's scene parts, which the Surge
/// import places as Surge has them and which were in a category of their own until 5 November
/// 2026: the noise, filter block, low cut, hard clip, and combinator.
const UNMIXED: &[&str] = &[
    "MSEG",
    "band splitter",
    "mid side split",
    "mid side join",
    "dry wet",
    "sample interleaver",
    "noise (Surge XT)",
    "filter block (Surge XT)",
    "low cut (Surge XT)",
    "hard clip (Surge XT)",
    "combinator (Surge XT)",
];

/// Auto gain's options, by its values from 0: off; measured, the wet's loudness metered and
/// matched to the dry's; static, the input's gain undone and, for a shaper, its curve's loudness
/// at its drive, worked out rather than measured (docs/engine/minimixer.md, section 3).
pub const AUTO_GAINS: &[&str] = &["off", "measured", "static"];

/// What auto gain does, by the option its input chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoGain {
    Off,
    Measured,
    Static,
}

impl AutoGain {
    /// The option a value chooses: the nearest, so that a patch saved when auto gain was on at
    /// 0.5 and above is measured as it was.
    #[inline(always)]
    pub fn of(value: f32) -> Self {
        if !(value >= 0.5) {
            Self::Off
        } else if value < 1.5 {
            Self::Measured
        } else {
            Self::Static
        }
    }
}

/// The kinds that work out their own static auto gain from their curve: the shapers. Where the
/// minimixer is in use, the module hears the input's gain and gives its makeup by hidden
/// connections ([`Shape::reckons`]).
const RECKONING: &[&str] = &["distortion", "shaper table", "pickup", "bit crusher"];

/// What a minimixer input does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    InputAmplitude,
    InputDb,
    InputPan,
    DryAmplitude,
    DryDb,
    WetAmplitude,
    WetDb,
    AutoGain,
    OutputAmplitude,
    OutputDb,
    OutputPan,
}

impl Role {
    /// Whether the input is in the body before the module, rather than the one after.
    const fn before(self) -> bool {
        matches!(self, Self::InputAmplitude | Self::InputDb | Self::InputPan)
    }

    fn input(self) -> Input {
        let amplitude =
            |name, rest| Input::parameter(name, rest, Combines::Multiplies).range(0.0, 2.0).in_category(CATEGORY);
        let decibels =
            |name| Input::decibels(name, 0.0).unit("").range(-60.0, 24.0).depth(-6.0, 6.0).in_category(CATEGORY);
        let pan = |name| {
            Input::stereo_parameter(name, 0.0, Combines::Adds).range(-1.0, 1.0).depth(-0.5, 0.5).in_category(CATEGORY)
        };
        let input = match self {
            Self::InputAmplitude => amplitude("minimixer input amplitude", 1.0),
            Self::InputDb => decibels("minimixer input dB"),
            Self::InputPan => pan("minimixer input pan"),
            // Resting at nothing, so what is connected adds: an envelope there brings the dry in.
            Self::DryAmplitude => Input::parameter("minimixer dry amplitude", 0.0, Combines::Adds)
                .range(0.0, 2.0)
                .depth(0.0, 1.0)
                .in_category(CATEGORY),
            Self::DryDb => decibels("minimixer dry dB"),
            Self::WetAmplitude => amplitude("minimixer wet amplitude", 1.0),
            Self::WetDb => decibels("minimixer wet dB"),
            Self::AutoGain => {
                Input::parameter("minimixer auto gain", 0.0, Combines::Adds).choosing(AUTO_GAINS).in_category(CATEGORY)
            }
            Self::OutputAmplitude => amplitude("minimixer output amplitude", 1.0),
            Self::OutputDb => decibels("minimixer output dB"),
            Self::OutputPan => pan("minimixer output pan"),
        };
        Input { half: if self.before() { Half::MixerIn } else { Half::MixerOut }, ..input }
    }
}

/// A module's minimixer: where its sound comes in and goes out, and which inputs it has, from
/// the module's own index `first` on.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The module's first input for sound, by its own index, and its channels.
    pub input: Option<(usize, Signal)>,
    /// The module's first output for sound, and its channels.
    pub output: Option<(usize, Signal)>,
    /// The index of the minimixer's first input, after the module's own.
    pub first: usize,
    /// The minimixer's inputs, in order from `first`.
    pub roles: Vec<Role>,
    /// Whether the module works out its own static auto gain, a shaper with an input and an
    /// output for sound: its body then hears the input's gain and gives its makeup, by hidden
    /// connections after its own ports (`module::body_ports`).
    pub reckons: bool,
}

impl Shape {
    /// The minimixer of a module of kind `name` with these inputs and outputs of its own, where
    /// the kind has one.
    pub fn of(name: &str, own_inputs: &[Input], own_outputs: &[Output]) -> Option<Self> {
        let takes_sound = mixed(name)?;
        // A port of partials is a list of sines, not sound to be gained or panned.
        let input = own_inputs
            .iter()
            .position(|input| input.audio && input.signal != Signal::Partials)
            .filter(|_| takes_sound)
            .map(|at| (at, own_inputs[at].signal));
        let output = own_outputs
            .iter()
            .position(|output| output.audio && output.signal != Signal::Partials)
            .map(|at| (at, own_outputs[at].signal));
        let stereo = |port: Option<(usize, Signal)>| port.is_some_and(|(_, signal)| signal == Signal::Stereo);
        let mut roles = Vec::new();
        if input.is_some() {
            roles.extend([Role::InputAmplitude, Role::InputDb]);
            if stereo(input) {
                roles.push(Role::InputPan);
            }
        }
        if input.is_some() && output.is_some() {
            roles.extend([Role::DryAmplitude, Role::DryDb, Role::WetAmplitude, Role::WetDb, Role::AutoGain]);
        }
        if output.is_some() {
            roles.extend([Role::OutputAmplitude, Role::OutputDb]);
            if stereo(output) {
                roles.push(Role::OutputPan);
            }
        }
        let reckons = RECKONING.contains(&name) && input.is_some() && output.is_some();
        (!roles.is_empty()).then_some(Self { input, output, first: own_inputs.len(), roles, reckons })
    }

    /// The minimixer's inputs, as the module lists them after its own.
    pub fn inputs(&self) -> impl Iterator<Item = Input> + '_ {
        self.roles.iter().map(|role| role.input())
    }

    /// The module's own index for the input of `role`, where it has one.
    pub fn port(&self, role: Role) -> Option<usize> {
        self.roles.iter().position(|&r| r == role).map(|at| self.first + at)
    }

    /// The role of the module's input `port`, where it is the minimixer's.
    pub fn role(&self, port: usize) -> Option<Role> {
        port.checked_sub(self.first).and_then(|at| self.roles.get(at)).copied()
    }

    /// Whether there is a body after the module: wherever it has an output for sound.
    pub fn after(&self) -> bool {
        self.output.is_some()
    }

    /// Whether there is a body before the module: wherever it has an input for sound.
    pub fn before(&self) -> bool {
        self.input.is_some()
    }

    /// Whether the dry goes from the body before to the body after.
    pub fn dry(&self) -> bool {
        self.before() && self.after()
    }

    /// The ports of the body `half` (`Half::MixerIn` or `Half::MixerOut`), laid out as
    /// [`HalfPorts`] has a body: before, the sound coming in (the module's own first input for
    /// sound, taken from it), then its gains; giving the sound gained, into the module, the
    /// sound as it came, the dry, and where there is a dry the input's gain, for static auto
    /// gain, by hidden connections. After: the module's sound, the dry, the input's gain, and
    /// where the module reckons its own, its makeup, by hidden connections, then its inputs;
    /// giving the module's first output for sound in its place.
    pub fn ports(&self, half: Half) -> HalfPorts {
        let mut ports =
            HalfPorts { inputs: Vec::new(), outputs: Vec::new(), input_index: Vec::new(), output_index: Vec::new() };
        let own = |ports: &mut HalfPorts, before: bool| {
            for (at, role) in self.roles.iter().enumerate() {
                if role.before() == before {
                    ports.inputs.push(role.input());
                    ports.input_index.push(Some(self.first + at));
                }
            }
        };
        match half {
            Half::MixerIn => {
                let (port, signal) = self.input.expect("a body before only where there is an input for sound");
                ports.inputs.push(Input { signal, ..Input::audio("audio") });
                ports.input_index.push(Some(port));
                own(&mut ports, true);
                for name in ["gained", "dry"] {
                    ports.outputs.push(Output { signal, ..Output::audio(name) });
                    ports.output_index.push(None);
                }
                if self.dry() {
                    ports.outputs.push(Output::mono("input gain", f32::NEG_INFINITY, f32::INFINITY));
                    ports.output_index.push(None);
                }
            }
            Half::MixerOut => {
                let (port, signal) = self.output.expect("a body after only where there is an output for sound");
                ports.inputs.push(Input { signal, ..Input::audio("wet") });
                ports.input_index.push(None);
                if self.dry() {
                    ports.inputs.push(Input { signal, ..Input::audio("dry") });
                    ports.input_index.push(None);
                    ports.inputs.push(Input::parameter("input gain", 0.0, Combines::Adds));
                    ports.input_index.push(None);
                }
                if self.reckons {
                    ports.inputs.push(Input::parameter("makeup", 0.0, Combines::Adds));
                    ports.input_index.push(None);
                }
                own(&mut ports, false);
                ports.outputs.push(Output { signal, ..Output::audio("audio") });
                ports.output_index.push(Some(port));
            }
            Half::Voice | Half::Whole => unreachable!("a module's own half is laid out by half_ports"),
        }
        ports
    }

    /// The spec a body of the minimixer is built from.
    pub fn spec(&self, half: Half) -> std::sync::Arc<dyn ModuleSpec> {
        let ports = self.ports(half);
        // Where the body has the input of `role`, by the module's index for it; none where the
        // module's minimixer has no such input, which must not be taken for a hidden port's.
        let place = |role| {
            let port = self.port(role)?;
            ports.input_index.iter().position(|&index| index == Some(port))
        };
        match half {
            Half::MixerIn => std::sync::Arc::new(Before {
                channels: ports.inputs[0].signal.channels(),
                amplitude: place(Role::InputAmplitude).expect("an input amplitude"),
                db: place(Role::InputDb).expect("an input dB"),
                pan: place(Role::InputPan),
                ports,
            }),
            _ => std::sync::Arc::new(After {
                channels: ports.inputs[0].signal.channels(),
                dry: self.dry().then_some(1),
                input_gain: self.dry().then_some(2),
                reckoned: self.reckons.then_some(3),
                dry_amplitude: place(Role::DryAmplitude),
                dry_db: place(Role::DryDb),
                wet_amplitude: place(Role::WetAmplitude),
                wet_db: place(Role::WetDb),
                auto_gain: place(Role::AutoGain),
                amplitude: place(Role::OutputAmplitude).expect("an output amplitude"),
                db: place(Role::OutputDb).expect("an output dB"),
                pan: place(Role::OutputPan),
                ports,
            }),
        }
    }
}

/// Kinds that make sound rather than work on it, whose inputs for sound are a way back into
/// them or a modulation (the wavetable oscillator's copy FM, a mallet's or a bow's string, a
/// breath's back, the object-based kit's objects), so their minimixer is its output's alone:
/// the oscillators and the kits, but for the sample and hold, which holds the sound it is given.
const MAKERS: &[&str] = &["oscillators", "kits"];
/// The physical category's makers, which excite what rings and take no sound: the rest of it
/// rings with the sound put in, as a filter does.
const PHYSICAL_MAKERS: &[&str] = &["bow", "breath", "mallet"];
const MAKER_THAT_TAKES_SOUND: &str = "sample and hold";

/// Whether modules of kind `name` have a minimixer, and whether it has an input's part.
fn mixed(name: &str) -> Option<bool> {
    static MIXED_KINDS: OnceLock<HashMap<&'static str, bool>> = OnceLock::new();
    let kinds = MIXED_KINDS.get_or_init(|| {
        crate::kinds::kinds()
            .iter()
            .filter(|kind| !UNMIXED_CATEGORIES.contains(&kind.function()) && !UNMIXED.contains(&kind.key))
            .map(|kind| {
                let maker = MAKERS.contains(&kind.function()) || PHYSICAL_MAKERS.contains(&kind.key);
                (kind.key, !maker || kind.key == MAKER_THAT_TAKES_SOUND)
            })
            .collect()
    });
    kinds.get(name).copied()
}

/// Whether modules of kind `name` make sound rather than work on it: an oscillator, a kit, or one
/// of the physical category's exciters, whose input for sound is a way back into it.
pub fn makes_sound(name: &str) -> bool {
    crate::kinds::by_name(name).is_some_and(|kind| {
        (MAKERS.contains(&kind.function()) || PHYSICAL_MAKERS.contains(&kind.key))
            && kind.key != MAKER_THAT_TAKES_SOUND
    })
}

/// Whether modules of kind `name` have a minimixer.
pub fn mixed_kind(name: &str) -> bool {
    mixed(name).is_some()
}

/// The side's share of a balance at `pan`, as the pan module has it (modules/mixing/pan.rs): the
/// left turned down as it moves right, the right as it moves left; exactly 1 at 0.
#[inline(always)]
fn balance(channel: usize, channels: usize, pan: f32) -> f32 {
    match (channels, channel) {
        (2, 0) => 1.0 - pan.clamp(0.0, 1.0),
        (2, _) => 1.0 + pan.clamp(-1.0, 0.0),
        _ => 1.0,
    }
}

/// The body before a module: the sound coming in, gained and panned, into the module; and as it
/// came, the dry.
#[derive(Debug)]
struct Before {
    ports: HalfPorts,
    channels: usize,
    amplitude: usize,
    db: usize,
    pan: Option<usize>,
}

impl ModuleSpec for Before {
    fn name(&self) -> &'static str {
        "minimixer input"
    }

    fn own_inputs(&self) -> Vec<Input> {
        self.ports.inputs.clone()
    }

    fn outputs(&self) -> Vec<Output> {
        self.ports.outputs.clone()
    }

    fn pure(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<BeforeVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voice = BeforeVoice { channels: self.channels, amplitude: self.amplitude, db: self.db, pan: self.pan };
        Each::build(numbering.count, || voice)
    }
}

#[derive(Clone, Copy)]
struct BeforeVoice {
    channels: usize,
    amplitude: usize,
    db: usize,
    pan: Option<usize>,
}

impl Voice for BeforeVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (amplitude, db) = (inputs.mono(self.amplitude), inputs.mono(self.db));
        for channel in 0..self.channels {
            let heard = inputs.channel(0, channel);
            // gained = sound * amplitude * gain of the dB * the side's share of the pan
            let made = outputs.channel(0, channel);
            match self.pan {
                Some(pan) => {
                    let pan = inputs.channel(pan, channel);
                    for (k, sample) in made.iter_mut().enumerate() {
                        *sample = heard[k] * amplitude[k] * db[k] * balance(channel, self.channels, pan[k]);
                    }
                }
                None => {
                    for (k, sample) in made.iter_mut().enumerate() {
                        *sample = heard[k] * amplitude[k] * db[k];
                    }
                }
            }
            if outputs.heard(1) {
                outputs.channel(1, channel).copy_from_slice(heard);
            }
        }
        // The input's gain, for static auto gain: what the sound is driven by, the pan aside.
        if outputs.ports() > 2 && outputs.heard(2) {
            for (k, sample) in outputs.mono(2).iter_mut().enumerate() {
                *sample = amplitude[k] * db[k];
            }
        }
    }
}

/// What a mono input hears where the body has it, and otherwise `otherwise`.
fn or<'a>(inputs: &VoiceInputs<'a>, port: Option<usize>, otherwise: &'a [f32]) -> &'a [f32] {
    port.map_or(otherwise, |port| inputs.mono(port))
}

/// The body after a module: the module's sound, kept as loud as the dry where auto gain is on,
/// and the dry, each gained; together gained and panned, given in the module's output's place.
#[derive(Debug)]
struct After {
    ports: HalfPorts,
    channels: usize,
    dry: Option<usize>,
    /// The input's gain, from the body before, and the makeup a module that reckons its own
    /// gives, for static auto gain.
    input_gain: Option<usize>,
    reckoned: Option<usize>,
    dry_amplitude: Option<usize>,
    dry_db: Option<usize>,
    wet_amplitude: Option<usize>,
    wet_db: Option<usize>,
    auto_gain: Option<usize>,
    amplitude: usize,
    db: usize,
    pan: Option<usize>,
}

impl ModuleSpec for After {
    fn name(&self) -> &'static str {
        "minimixer output"
    }

    fn own_inputs(&self) -> Vec<Input> {
        self.ports.inputs.clone()
    }

    fn outputs(&self) -> Vec<Output> {
        self.ports.outputs.clone()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<AfterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let period = (1.0 / config.sample_rate) as f32;
        let voice = AfterVoice {
            channels: self.channels,
            dry: self.dry,
            input_gain: self.input_gain,
            reckoned: self.reckoned,
            dry_amplitude: self.dry_amplitude,
            dry_db: self.dry_db,
            wet_amplitude: self.wet_amplitude,
            wet_db: self.wet_db,
            auto_gain: self.auto_gain,
            amplitude: self.amplitude,
            db: self.db,
            pan: self.pan,
            period,
            makeup: Makeup::new(period),
            matching: false,
        };
        Each::build(numbering.count, || voice)
    }
}

#[derive(Clone, Copy)]
struct AfterVoice {
    channels: usize,
    dry: Option<usize>,
    input_gain: Option<usize>,
    reckoned: Option<usize>,
    dry_amplitude: Option<usize>,
    dry_db: Option<usize>,
    wet_amplitude: Option<usize>,
    wet_db: Option<usize>,
    auto_gain: Option<usize>,
    amplitude: usize,
    db: usize,
    pan: Option<usize>,
    period: f32,
    makeup: Makeup,
    /// Whether auto gain was on at the sample before: turned on, it starts measuring afresh.
    matching: bool,
}

impl Voice for AfterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let side = |port: usize, channel: usize| inputs.channel(port, channel.min(self.channels - 1));
        let ones = [1.0f32; crate::CHUNK];
        let zeros = [0.0f32; crate::CHUNK];
        let (one, nothing) = (&ones[..span], &zeros[..span]);
        let wet_amplitude = or(&inputs, self.wet_amplitude, one);
        let wet_db = or(&inputs, self.wet_db, one);
        let dry_amplitude = or(&inputs, self.dry_amplitude, nothing);
        let dry_db = or(&inputs, self.dry_db, one);
        let auto_gain = or(&inputs, self.auto_gain, nothing);
        let (amplitude, db) = (inputs.mono(self.amplitude), inputs.mono(self.db));
        let wet = [side(0, 0), side(0, 1)];
        let dry = self.dry.map(|port| [side(port, 0), side(port, 1)]);
        let input_gain = or(&inputs, self.input_gain, one);
        let reckoned = self.reckoned.map(|port| inputs.mono(port));
        // Auto gain's gain at each sample: measured, the dry's loudness over the wet's, as the
        // superfilter's makeup measures them; static, the module's own makeup where it reckons
        // one, and otherwise the input's gain undone; exactly 1 while it is off.
        let mut matched = [1.0f32; crate::CHUNK];
        if let Some(dry) = dry {
            for k in 0..span {
                let mode = AutoGain::of(auto_gain[k]);
                let measuring = mode == AutoGain::Measured;
                if measuring && !self.matching {
                    self.makeup = Makeup::new(self.period);
                }
                self.matching = measuring;
                matched[k] = match mode {
                    AutoGain::Off => 1.0,
                    AutoGain::Measured => {
                        let pair = |sides: [&[f32]; 2]| {
                            if self.channels == 2 { [sides[0][k], sides[1][k]] } else { [sides[0][k], 0.0] }
                        };
                        self.makeup.next(pair(dry), pair(wet))
                    }
                    AutoGain::Static => match reckoned {
                        Some(reckoned) => reckoned[k],
                        None => undone(input_gain[k]),
                    },
                };
            }
        }
        for channel in 0..self.channels {
            let pan = self.pan.map(|pan| inputs.channel(pan, channel));
            let made = outputs.channel(0, channel);
            for (k, sample) in made.iter_mut().enumerate() {
                // mixed = wet * auto gain * wet amplitude * wet gain + dry * dry amplitude * dry gain,
                // the dry left out where it is exactly nothing, so that a dry at rest is the wet
                // to the bit whatever the dry holds.
                let mut mixed = wet[channel][k] * matched[k] * wet_amplitude[k] * wet_db[k];
                if let Some(dry) = dry {
                    let level = dry_amplitude[k] * dry_db[k];
                    if level != 0.0 {
                        mixed += dry[channel][k] * level;
                    }
                }
                let share = pan.map_or(1.0, |pan| balance(channel, self.channels, pan[k]));
                *sample = mixed * amplitude[k] * db[k] * share;
            }
        }
    }

    fn ended(&mut self) {
        self.makeup = Makeup::new(self.period);
        self.matching = false;
    }
}

/// The level of the sine static auto gain matches a shaper's sound to: half of full scale, -6 dB
/// at its peak, about where a synthesizer's oscillator sits.
pub const REFERENCE: f64 = 0.5;

/// How many points of the reference sine's cycle a shaper's makeup is worked out from.
const POINTS: usize = 64;

/// The most static auto gain turns a sound up or down: 24 dB, as measured auto gain's makeup.
const MOST: f32 = 15.848_932;

/// Static auto gain where the module reckons none of its own: the input's gain undone, held
/// within 24 dB; a gain of nothing, or one that is no number, is turned up the most, or left.
#[inline(always)]
pub fn undone(input_gain: f32) -> f32 {
    let gain = input_gain.abs();
    if gain.is_nan() { 1.0 } else { (1.0 / gain).clamp(1.0 / MOST, MOST) }
}

/// A shaper's static makeup: how far its sound must be turned to bring a reference sine, driven
/// by `input_gain` into it, back to the sine's own level, where `out(y)` is what the module
/// makes of a sample `y` on each side,
///
/// ```text
/// x(t)   = REFERENCE sin(2 pi t),   t at the middles of POINTS equal steps of a cycle
/// w_c(t) = out(input_gain x(t))_c - its mean over the cycle      (an offset is not heard)
/// makeup = rms(x) / sqrt((ms(w_left) + ms(w_right)) / 2)
/// ```
///
/// held within 24 dB. Plain RMS, where measured auto gain weighs the highs as a loudness meter
/// does: a shaper's harmonics count here only as loud as they are.
pub fn static_makeup(input_gain: f32, out: impl Fn(f64) -> [f64; 2]) -> f32 {
    let gain = f64::from(input_gain);
    let mut sums = [0.0f64; 2];
    let mut squares = [0.0f64; 2];
    for point in 0..POINTS {
        let t = (point as f64 + 0.5) / POINTS as f64;
        let made = out(gain * REFERENCE * (std::f64::consts::TAU * t).sin());
        for side in 0..2 {
            sums[side] += made[side];
            squares[side] += made[side] * made[side];
        }
    }
    let n = POINTS as f64;
    let power = (0..2).map(|side| (squares[side] / n - (sums[side] / n).powi(2)).max(0.0)).sum::<f64>() / 2.0;
    let makeup = (REFERENCE / std::f64::consts::SQRT_2) / power.sqrt();
    if makeup.is_nan() { 1.0 } else { (makeup as f32).clamp(1.0 / MOST, MOST) }
}

/// A shaper's static makeup as it plays: worked out again only where what it is worked out from
/// has moved, a gain by more than 0.1 dB or anything else by more than 0.005, and followed over
/// 2 ms, so that a drive swept by an LFO is worked out a few hundred times a second and does not
/// step. Sample by sample, so the same in any blocks.
#[derive(Clone, Copy, Debug)]
pub struct Reckoned {
    /// What it was last worked out from: gains, and everything else.
    from: Option<([f32; 2], [f32; 6])>,
    target: f32,
    now: f32,
    follow: f32,
}

impl Reckoned {
    pub fn new(sample_rate: f64) -> Self {
        Self { from: None, target: 1.0, now: 1.0, follow: (1.0 - (-1.0 / (0.002 * sample_rate)).exp()) as f32 }
    }

    /// The makeup at this sample, from these gains and other parameters, `reckon` working it out
    /// where they have moved.
    #[inline]
    pub fn next(&mut self, gains: [f32; 2], others: [f32; 6], reckon: impl FnOnce() -> f32) -> f32 {
        // 0.1 dB: 10^(0.1 / 20) - 1.
        const GAIN: f32 = 0.011_579_5;
        const OTHER: f32 = 0.005;
        let moved = self.from.is_none_or(|(was_gains, was_others)| {
            gains.iter().zip(&was_gains).any(|(now, was)| !((now - was).abs() <= GAIN * was.abs()))
                || others.iter().zip(&was_others).any(|(now, was)| !((now - was).abs() <= OTHER))
        });
        if moved {
            let first = self.from.is_none();
            self.from = Some((gains, others));
            self.target = reckon();
            if first {
                self.now = self.target;
            }
        }
        self.now += (self.target - self.now) * self.follow;
        self.now
    }

    /// The input's gain a shaper's body hears, where its minimixer is in use and it has the hidden
    /// ports: the input after its `own` inputs, its makeup the output after its one for sound.
    /// Known by the output, which nothing else adds; a body laid out with the minimixer's inputs
    /// among its own, as some tests lay a module, has no more outputs than its own.
    pub fn input_gain<'a>(inputs: &VoiceInputs<'a>, outputs: &VoiceOutputs<'_>, own: usize) -> Option<&'a [f32]> {
        (outputs.ports() > 1 && inputs.ports() > own).then(|| inputs.mono(own))
    }

    /// Forgets what it was worked out from, as a voice let go does.
    pub fn reset(&mut self) {
        self.from = None;
    }
}
