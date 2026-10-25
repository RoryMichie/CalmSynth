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

/// The kinds of module that have a minimixer, by their category in the player's list: what makes
/// or works on sound. Not modulators, logic, notes, flows, debugging, or the core.
const MIXED: &[&str] = &["oscillators", "kits", "filters", "distortion", "effects", "mixing"];

/// Kinds in those categories that have none: the MSEG, a modulator first; and those whose sound
/// is more than one, whose first output or input is not the whole of it: the band splitter, the
/// mid side split and join, and the dry wet, which is a mixer already.
const UNMIXED: &[&str] = &["MSEG", "band splitter", "mid side split", "mid side join", "dry wet"];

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
            Self::AutoGain => Input::parameter("minimixer auto gain", 0.0, Combines::Adds)
                .range(0.0, 1.0)
                .depth(0.0, 1.0)
                .nudged_by(1.0)
                .stepping()
                .in_category(CATEGORY),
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
}

impl Shape {
    /// The minimixer of a module of kind `name` with these inputs and outputs of its own, where
    /// the kind has one.
    pub fn of(name: &str, own_inputs: &[Input], own_outputs: &[Output]) -> Option<Self> {
        let takes_sound = mixed(name)?;
        let input = own_inputs
            .iter()
            .position(|input| input.audio)
            .filter(|_| takes_sound)
            .map(|at| (at, own_inputs[at].signal));
        let output = own_outputs.iter().position(|output| output.audio).map(|at| (at, own_outputs[at].signal));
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
        (!roles.is_empty()).then_some(Self { input, output, first: own_inputs.len(), roles })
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
    /// sound, taken from it), then its gains; giving the sound gained, into the module, and the
    /// sound as it came, the dry, by hidden connections. After: the module's sound and the dry,
    /// by hidden connections, then its inputs; giving the module's first output for sound in
    /// its place.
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
            }
            Half::MixerOut => {
                let (port, signal) = self.output.expect("a body after only where there is an output for sound");
                ports.inputs.push(Input { signal, ..Input::audio("wet") });
                ports.input_index.push(None);
                if self.dry() {
                    ports.inputs.push(Input { signal, ..Input::audio("dry") });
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
const MAKER_THAT_TAKES_SOUND: &str = "sample and hold";

/// Whether modules of kind `name` have a minimixer, and whether it has an input's part.
fn mixed(name: &str) -> Option<bool> {
    static MIXED_KINDS: OnceLock<HashMap<&'static str, bool>> = OnceLock::new();
    let kinds = MIXED_KINDS.get_or_init(|| {
        crate::kinds::kinds()
            .iter()
            .filter(|kind| MIXED.contains(&kind.category) && !UNMIXED.contains(&kind.name))
            .map(|kind| (kind.name, !MAKERS.contains(&kind.category) || kind.name == MAKER_THAT_TAKES_SOUND))
            .collect()
    });
    kinds.get(name).copied()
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
        // Auto gain's gain at each sample: the dry's loudness over the wet's, as the
        // superfilter's makeup measures them; exactly 1 while it is off.
        let mut matched = [1.0f32; crate::CHUNK];
        if let Some(dry) = dry {
            for k in 0..span {
                let on = auto_gain[k] >= 0.5;
                if on && !self.matching {
                    self.makeup = Makeup::new(self.period);
                }
                self.matching = on;
                if on {
                    let pair = |sides: [&[f32]; 2]| {
                        if self.channels == 2 { [sides[0][k], sides[1][k]] } else { [sides[0][k], 0.0] }
                    };
                    matched[k] = self.makeup.next(pair(dry), pair(wet));
                }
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
