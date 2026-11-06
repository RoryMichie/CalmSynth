//! The granulator: grains of the sound going through it, read from a buffer of its last seconds,
//! the memory, and mixed with the sound. Each grain begins the position back in the buffer, and
//! further by the position spread, its pitch moved in semitones, and further by the pitch spread,
//! quantized as crate::modules::granular says, the pitch input never quantized; while the freeze is open nothing
//! more is taken in, so the grains play what the buffer held. It shares its grain engine and grain
//! inputs with the granular oscillator, which reads a sample instead (crate::modules::granular,
//! over calmsynth_dsp::grains).
//!
//! It is global when made, as the reverb and echo are, so a patch does not quietly keep a buffer
//! for every voice. It is not late. Its random draws are each voice's own seeded stream, so it is
//! the same whatever the host's blocks.
//!
//! Grains read the buffer by the Catmull-Rom cubic at a delay in double precision
//! (calmsynth_dsp::line::Line::read_far). The cubic is not band-limited, so a grain pitched up
//! aliases, as the pitch shifter does. At most the grain limit sound at once; a grain begun when
//! the cloud is full is not played, rather than stealing the oldest, which would cut a grain off
//! mid-window, a click at every birth. The cloud is kept at the sound's level, grains from
//! unrelated places adding in power.
//!
//! A frozen, even cloud is a pitch of its own: with the regularity at 1, every grain is the same
//! stretch begun a fixed time after the last, so the sound repeats at the density whatever the
//! key, and may carry a constant offset, which a DC blocker after it takes out.
//!
//! The granular oscillator's cloud costs about 26 ns a grain a sample, nearly all of it its sinc
//! reading; the granulator's cubic is cheaper, and is not measured alone.
//!
//! Tested in testing/tests/granular.rs: at no mix it is the sound; it moves the pitch an octave;
//! frozen it plays on within 3 dB of a sine's level two seconds after the sound has gone, and is
//! silent unfrozen; the same in any blocks with freeze and pitch moved. dsp/src/grains.rs holds the
//! window, the grain limit, and the births.
//!
//! Open: a grain output for logic to follow; feedback into the buffer; pitch-synchronous grains,
//! which would need marks found in live sound.

use std::sync::Arc;

use calmsynth_dsp::grains::{self, Births, Cloud, Grain, MOST_GRAINS};
use calmsynth_dsp::line::Line;
use calmsynth_dsp::pitch;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::modules::granular::*;
use crate::modules::random::seed;
use crate::settings::{Setting, SettingChange, SettingValue};

/// A granulator. The mix is held from 0, the sound, to 1, the grains alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Granulator {
    /// Seconds of sound the buffer keeps, from 1 to [`Granulator::MOST_MEMORY`].
    pub memory: f64,
    /// The most grains that sound at once: 64, 128, or 256.
    pub most_grains: usize,
    /// What the pitch spread is quantized to.
    pub quantize: Quantize,
    pub position: f32,
    pub pitch: f32,
    pub freeze: f32,
    pub mix: f32,
    pub rests: GrainRests,
}

impl Granulator {
    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const PITCH: usize = 2;
    pub const FREEZE: usize = 3;
    pub const MIX: usize = 4;
    pub const DENSITY: usize = 5;
    pub const LENGTH: usize = 6;
    pub const REGULARITY: usize = 7;
    pub const TAPER: usize = 8;
    pub const POSITION_SPREAD: usize = 9;
    pub const PITCH_SPREAD: usize = 10;
    pub const PAN_SPREAD: usize = 11;
    pub const REVERSE: usize = 12;
    pub const MOST_MEMORY: f64 = 30.0;
}

impl Default for Granulator {
    fn default() -> Self {
        Self {
            memory: 8.0,
            most_grains: MOST_GRAINS,
            quantize: Quantize::default(),
            position: 0.1,
            pitch: 0.0,
            freeze: 0.0,
            mix: 0.5,
            rests: GrainRests::default(),
        }
    }
}

/// Samples the granulator's buffer keeps.
fn buffer_samples(memory: f64, config: &EngineConfig) -> usize {
    (memory * config.sample_rate).ceil() as usize + 8
}

impl ModuleSpec for Granulator {
    fn name(&self) -> &'static str {
        "effects/granulator"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "memory",
                value: SettingValue::Number { value: self.memory, unit: "seconds" },
            },
            grain_limit(self.most_grains),
        ]
        .into_iter()
        .chain(self.quantize.settings())
        .collect()
    }

    fn unused_settings_resting(&self, rests: &[f32]) -> Vec<&'static str> {
        self.quantize.unreached(rests.get(Self::PITCH_SPREAD).copied().unwrap_or(self.rests.pitch_spread))
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if let Some(quantize) = self.quantize.with_setting(name, change) {
            changed.quantize = quantize?;
            return Ok(Arc::new(changed));
        }
        match name {
            "memory" => match change.number()? {
                seconds if (1.0..=Self::MOST_MEMORY).contains(&seconds) => changed.memory = seconds,
                _ => return Err(EditError::OutOfRange),
            },
            "grain limit" => changed.most_grains = grain_limit_chosen(change)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::audio("audio"),
            Input::parameter("position", self.position, Combines::Adds)
                .unit("seconds")
                .range(0.0, self.memory as f32)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("pitch", self.pitch, Combines::Adds).unit("semitones").depth(-1.0, 1.0).nudged_by(1.0),
            Input::gate("freeze", self.freeze, Combines::Adds),
            Input::parameter("mix", self.mix, Combines::Adds),
        ];
        inputs.extend(grain_inputs(&self.rests, true));
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let line = Line::storage_len(buffer_samples(self.memory, config)) * size_of::<f32>();
        Each::<GranulatorVoice>::memory(voices) + voices * 2 * line + cloud_memory(self.most_grains, voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let samples = buffer_samples(self.memory, config);
        let mut voice = 0;
        Each::build(numbering.count, || GranulatorVoice {
            random: {
                voice += 1;
                seed(numbering.number(voice - 1))
            },
            lines: [Line::new(samples), Line::new(samples)],
            sample_rate: config.sample_rate,
            cloud: Cloud::new(self.most_grains),
            births: Births::default(),
            quantize: self.quantize,
            freeze: Gate::default(),
            written: 0,
        })
    }
}

struct GranulatorVoice {
    lines: [Line; 2],
    sample_rate: f64,
    cloud: Cloud,
    births: Births,
    quantize: Quantize,
    freeze: Gate,
    /// Samples taken into the buffer, the newest being the one before this.
    written: u64,
    random: u64,
}

/// Samples a grain keeps from the buffer's ends: the cubic's reach and one more.
const MARGIN: f64 = 3.0;

impl Voice for GranulatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type G = Granulator;
        let sound = inputs.stereo(G::AUDIO);
        let [position, pitch_in, freeze, mix, density, length, regularity, taper] =
            [G::POSITION, G::PITCH, G::FREEZE, G::MIX, G::DENSITY, G::LENGTH, G::REGULARITY, G::TAPER]
                .map(|port| inputs.mono(port));
        let [spread, pitch_spread, pan_spread, reverse] =
            [G::POSITION_SPREAD, G::PITCH_SPREAD, G::PAN_SPREAD, G::REVERSE].map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let kept = f64::from(self.lines[0].longest());
        for n in 0..left.len() {
            let (x, y) = (sound[0][n], sound[1][n]);
            self.freeze.hear(freeze[n]);
            let frozen = self.freeze.open;
            if !frozen {
                // A sample that is not finite is taken in as nothing.
                self.lines[0].push(if x.is_finite() { x } else { 0.0 });
                self.lines[1].push(if y.is_finite() { y } else { 0.0 });
                self.written += 1;
            }
            // Where the newest sample is, counting from the first ever taken.
            let newest = self.written as f64 - 1.0;
            let density = number(density[n], 20.0).max(0.01);
            let random = &mut self.random;
            if self.written > 0
                && self.births.tick(density, number(regularity[n], 0.0), self.sample_rate, || uniform(random))
            {
                let d = drawn(random, spread[n], pitch_spread[n], pan_spread[n], reverse[n], &self.quantize);
                let speed = pitch::exp2((number(pitch_in[n], 0.0) + d.semitones) / 12.0);
                let seconds = number(length[n], 0.1).max(0.0);
                // A grain is at most half the buffer long.
                let samples = (seconds * self.sample_rate).min(kept / 2.0);
                let span = speed * samples;
                // How far back it may begin. It reads from `back` behind the newest as it begins,
                // forward `span` over `samples` while the buffer moves on one a sample, or the
                // same stretch backwards from its far end; it must neither reach what has not come
                // yet nor what the buffer has let go.
                let (nearest, furthest) = if d.backwards || frozen {
                    let furthest = if frozen { kept } else { kept - samples };
                    (span, furthest)
                } else {
                    ((span - samples).max(0.0), kept - (samples - span).max(0.0))
                };
                let (nearest, furthest) = (nearest + MARGIN, furthest - MARGIN);
                // Not before the first sample ever taken, either.
                let furthest = furthest.min(newest - span);
                let back = (number(position[n], 0.1) + d.later) * self.sample_rate;
                let back = back.min(furthest).max(nearest);
                let start = newest - back;
                let overlap = (density * seconds).min(self.cloud.most() as f64);
                let taper = number(taper[n], 1.0).clamp(0.0, 1.0);
                let gain = grains::cloud_gain(overlap, taper) as f32;
                let pan = grains::balance(d.pan);
                self.cloud.add(Grain {
                    position: if d.backwards { start + span } else { start },
                    step: if d.backwards { -speed } else { speed },
                    length: samples,
                    age: 0.0,
                    taper,
                    gains: [gain * pan[0], gain * pan[1]],
                });
            }
            let lines = &self.lines;
            let [l, r] = self.cloud.next(|at, _| {
                let delay = newest - at;
                [lines[0].read_far(delay), lines[1].read_far(delay)]
            });
            let wet = number(mix[n], 0.5).clamp(0.0, 1.0) as f32;
            left[n] = x + wet * (l - x);
            right[n] = y + wet * (r - y);
        }
    }

    fn ended(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.cloud.clear();
        self.written = 0;
        self.births.restart();
    }
}
