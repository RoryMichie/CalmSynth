//! Live resynthesis: sound coming in, analysed into partials as it comes
//! (calmsynth_dsp::resynthesis::Live) and played as a source of partials, a fixed time late: so
//! everything that works on partials works on sound (docs/engine/partials.md, section 10.13).
//!
//! The analysis is a recording's, step for step, each made as soon as the sound it looks at has
//! come, and what it gives is the same peak for peak; what plays it is the resynthesis's own
//! player (resynthesis.rs), at its own speed, a latency behind the sound. So the two models are
//! the resynthesis's: the sines of the sound and its noise as partials of their own, or every bin
//! a partial, the sound's own wave; and the bands are its four, or octaves.
//!
//! It is late by what the analysis looks ahead at, which the module declares, so the plan holds
//! everything else back to meet it and the host is told: about 0.84 s at 48 kHz for sines in four
//! bands, as which tracks are noise is decided 26 moments after they begin, and 0.24 s for bins.
//! In octaves it is as many windows of the lowest band, whose window is the cycles over 20 Hz.
//!
//! Its pitch moves every partial, as the resynthesis's does: the pitch input in semitones with a
//! key tracking of 0, as unless set, and with one of 1 from the root key by the note, so that per
//! voice each key plays the sound at its own pitch. Time is the sound's: there is no speed and no
//! position, and a spectrum is held still by the lag's hold.
//!
//! Its sound is heard every sample, both sides, where every other input of a chain's member is
//! taken once a frame (`ModuleSpec::partial_listens`). Per voice, it hears while the voice is the
//! key's or held by something else (`Context::live`), and then holds the voice until what it
//! heard has been played; for all voices it always hears. A voice's analysis begins again with
//! its first note.
//!
//! The analysis is done on the audio thread, at the frame a moment's sound has come: each band's
//! three transforms in a frame of their own, the bands' apart by half a hop. In four bands at
//! 48 kHz that is some tenth of a core, for each voice.
//!
//! Tested in testing/tests/additive.rs.

use std::sync::Arc;

use calmsynth_dsp::pitch;
use calmsynth_dsp::resynthesis::{Layout, Live, Settings as Analysing};

use super::resynthesis::{BAND_LAYOUTS, Locking, MODELS, MOST_DENSITY, Made, Player, Playing};
use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Unit, alone};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How the two sides are heard: each its own, or as one.
pub const CHANNELS: &[&str] = &["stereo", "mono"];

/// Sound coming in played as partials.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveResynthesis {
    /// How far below the loudest at each moment a partial is kept, in dB.
    pub floor: f64,
    pub root: u8,
    pub tracking: f64,
    /// Octave bands, of so many cycles, rather than four.
    pub octaves: bool,
    pub cycles: f64,
    /// Partials for each critical band of noise; none for no noise.
    pub noise_density: usize,
    /// How far, in bins, a peak's neighbours may be reassigned from it for it to begin a track.
    pub sine_test: f64,
    /// Every bin a partial, rather than the sines and noise.
    pub bins: bool,
    /// The two sides heard as one, their mean.
    pub mono: bool,
}

impl Default for LiveResynthesis {
    fn default() -> Self {
        Self {
            floor: 80.0,
            root: 60,
            tracking: 0.0,
            octaves: false,
            cycles: 10.0,
            noise_density: 6,
            sine_test: calmsynth_dsp::resynthesis::SINE_TEST,
            bins: false,
            mono: false,
        }
    }
}

impl LiveResynthesis {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const LEVEL: usize = 2;
    pub const NOISE: usize = 3;

    /// What the analysis is made with.
    fn analysing(&self) -> Analysing {
        let layout = if self.octaves { Layout::Octaves { cycles: self.cycles } } else { Layout::Four };
        Analysing { floor: self.floor as f32, layout, sine_test: self.sine_test, bins: self.bins }
    }

    /// What its player is made with.
    fn made(&self, config: &EngineConfig, capacity: usize) -> Made {
        Made {
            capacity,
            noise_density: self.noise_density,
            reference: pitch::tracked(pitch::frequency_of_key(self.root), self.tracking) as f32,
            by_position: false,
            locking: Locking::Gradient,
            attack: 0.0,
            rate: config.sample_rate,
        }
    }
}

impl ModuleSpec for LiveResynthesis {
    fn name(&self) -> &'static str {
        "live resynthesis"
    }

    fn short_name(&self) -> &'static str {
        "live resynthesis"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "model",
                value: SettingValue::Choice { chosen: usize::from(self.bins), options: MODELS },
            },
            Setting {
                category: "",
                name: "channels",
                value: SettingValue::Choice { chosen: usize::from(self.mono), options: CHANNELS },
            },
            Setting { category: "", name: "root key", value: SettingValue::Key { value: self.root } },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
            Setting {
                category: "",
                name: "noise density",
                value: SettingValue::Whole { value: self.noise_density as i64, least: 0, most: MOST_DENSITY as i64 },
            },
            Setting { category: "", name: "floor", value: SettingValue::Number { value: self.floor, unit: "dB" } },
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Choice { chosen: usize::from(self.octaves), options: BAND_LAYOUTS },
            },
            Setting { category: "", name: "cycles", value: SettingValue::Number { value: self.cycles, unit: "" } },
            Setting {
                category: "",
                name: "sine test",
                value: SettingValue::Number { value: self.sine_test, unit: "bins" },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if !self.octaves {
            unused.push("cycles");
        }
        if self.bins {
            unused.extend(["noise density", "sine test"]);
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "model" => changed.bins = change.choice(MODELS)? == 1,
            "channels" => changed.mono = change.choice(CHANNELS)? == 1,
            "root key" => changed.root = change.whole(0, 127)? as u8,
            "key tracking" => changed.tracking = change.number()?.clamp(-2.0, 2.0),
            "noise density" => changed.noise_density = change.whole(0, MOST_DENSITY as i64)? as usize,
            "floor" => changed.floor = change.number()?.abs().clamp(10.0, 100.0),
            "bands" => changed.octaves = change.choice(BAND_LAYOUTS)? == 1,
            "cycles" => changed.cycles = change.number()?.clamp(2.0, 64.0),
            "sine test" => changed.sine_test = change.number()?.clamp(0.01, calmsynth_dsp::resynthesis::NO_SINE_TEST),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, self.tracking) },
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("noise", 1.0, Combines::Multiplies).range(0.0, 4.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        Live::latency(config.sample_rate, &self.analysing())
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_listens(&self) -> Option<usize> {
        Some(Self::AUDIO)
    }

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        let live = Live::new(config.sample_rate, &self.analysing(), self.mono);
        let player = Player::new(live.analysis(), &self.made(config, capacity));
        // Held until what was heard has been played, and the longest window after, as a partial's
        // end is heard through one.
        let tail = live.late() + live.window();
        Some(Box::new(LiveUnit { live, player, hearing: true, global: false, quiet: tail, tail }))
    }

    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        let analysing = self.analysing();
        std::mem::size_of::<LiveUnit>()
            + Live::memory(config.sample_rate, &analysing)
            + Player::memory(&Live::outline(config.sample_rate, &analysing), &self.made(config, capacity))
    }
}

struct LiveUnit {
    live: Live,
    player: Player,
    /// Whether what comes in is heard, as the last frame was told; and whether the chain plays
    /// for all voices.
    hearing: bool,
    global: bool,
    /// Samples since anything was heard, and how many until all of it has been played.
    quiet: usize,
    tail: usize,
}

impl Unit for LiveUnit {
    fn listen(&mut self, left: f32, right: f32) {
        if self.hearing {
            self.live.hear(left, right);
            self.quiet = 0;
        } else {
            // Once the voice is let go and nothing else holds it, what comes in is not heard.
            self.live.hear(0.0, 0.0);
            self.quiet = self.quiet.saturating_add(1);
        }
    }

    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        self.global = context.global;
        self.hearing = context.live || context.global;
        if self.live.advance() {
            // The analysis begun again, its tracks numbered anew: each takes a slot of its own.
            self.player.note_on(false);
        }
        let [hertz, level, noise] =
            [LiveResynthesis::PITCH, LiveResynthesis::LEVEL, LiveResynthesis::NOISE].map(|at| context.values[at]);
        let playing = Playing { at: self.live.position(), attacking: 0.0, speed: 1.0, hertz, level, noise };
        self.player.play(self.live.analysis(), context, out, &playing);
    }

    fn note_on(&mut self, first: bool) {
        // A note a voice carries on changes nothing: the sound goes on coming. A first note finds
        // the render's sines begun again, so every track takes a slot anew; and per voice it is
        // a new sound, heard from its start.
        if first {
            self.player.forget();
            if !self.global {
                self.live.forget();
            }
            self.hearing = true;
            self.quiet = 0;
        }
    }

    fn ended(&mut self) {
        self.player.forget();
        self.live.forget();
        self.quiet = self.tail;
    }

    fn holds(&self) -> bool {
        self.quiet < self.tail
    }
}
