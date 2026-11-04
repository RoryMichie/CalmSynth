//! Plaits' voice (dsp/voice.h, voice.cc, envelope.h, fx/low_pass_gate.h, as Surge's fork has them):
//! the trigger, the decay envelope that the internal modulations follow, the low pass gate and its
//! vactrol-like envelope, and the post-processing of each output (a limiter where the engine asks
//! for one, then the gate, then 16 bits, negated, as Plaits' DAC takes them).
//!
//! Surge's fork takes out the trigger's 1 ms delay, which Plaits has for sequencers whose CV lags
//! their gate; this does the same. A voice holds only the engine it is set to (mod.rs says why);
//! its index is the engine's place in Plaits' list, 0 to 15.

use super::engines::make_engine;
use super::stmlib::{
    Approx, HysteresisQuantizer, Interpolator, Limiter, Mode, Svf, clip16, constrain, semitones_to_ratio, to_i32,
};
use super::{
    BLOCK_SIZE, Engine, EngineParameters, MAX_BLOCK_SIZE, PostProcessing, SAMPLE_RATE, Trigger, note_to_frequency,
};

/// How many engines Surge's Twist offers.
pub const NUM_ENGINES: usize = 16;

/// Each engine's post-processing as Voice::Init registers it: whether it envelopes itself, and
/// its two gains.
pub const POST_PROCESSING: [PostProcessing; NUM_ENGINES] = {
    const fn pp(already_enveloped: bool, out_gain: f32, aux_gain: f32) -> PostProcessing {
        PostProcessing { out_gain, aux_gain, already_enveloped }
    }
    [
        pp(false, 0.8, 0.8),
        pp(false, 0.7, 0.6),
        pp(false, 0.6, 0.6),
        pp(false, 0.7, 0.6),
        pp(false, 0.8, 0.8),
        pp(false, 0.6, 0.6),
        pp(false, 0.8, 0.8),
        pp(false, -0.7, 0.8),
        pp(false, -3.0, 1.0),
        pp(false, -1.0, -1.0),
        pp(false, -2.0, 1.0),
        pp(true, -1.0, 0.8),
        pp(true, -1.0, 0.8),
        pp(true, 0.8, 0.8),
        pp(true, 0.8, 0.8),
        pp(true, 0.8, 0.8),
    ]
};

/// Plaits' Patch: the knobs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch {
    pub note: f32,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    pub frequency_modulation_amount: f32,
    pub timbre_modulation_amount: f32,
    pub morph_modulation_amount: f32,
    pub engine: i32,
    pub decay: f32,
    pub lpg_colour: f32,
}

/// Plaits' Modulations: the CV inputs, and whether each is patched.
#[derive(Clone, Copy, Debug, Default)]
pub struct Modulations {
    pub engine: f32,
    pub note: f32,
    pub frequency: f32,
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    pub trigger: f32,
    pub level: f32,
    pub frequency_patched: bool,
    pub timbre_patched: bool,
    pub morph_patched: bool,
    pub trigger_patched: bool,
    pub level_patched: bool,
}

/// Plaits' LPGEnvelope.
#[derive(Clone, Copy, Debug, Default)]
pub struct LpgEnvelope {
    vactrol_state: f32,
    gain: f32,
    frequency: f32,
    hf_bleed: f32,
    ramp_up: bool,
}

impl LpgEnvelope {
    pub fn init(&mut self) {
        self.vactrol_state = 0.0;
        self.gain = 1.0;
        self.frequency = 0.5;
        self.hf_bleed = 0.0;
    }

    pub fn trigger(&mut self) {
        self.ramp_up = true;
    }

    pub fn process_ping(&mut self, attack: f32, short_decay: f32, decay_tail: f32, hf: f32) {
        if self.ramp_up {
            self.vactrol_state += attack;
            if self.vactrol_state >= 1.0 {
                self.vactrol_state = 1.0;
                self.ramp_up = false;
            }
        }
        let level = if self.ramp_up { self.vactrol_state } else { 0.0 };
        self.process_lp(level, short_decay, decay_tail, hf);
    }

    pub fn process_lp(&mut self, level: f32, short_decay: f32, decay_tail: f32, hf: f32) {
        let error = level - self.vactrol_state;
        let s2 = self.vactrol_state * self.vactrol_state;
        let s4 = s2 * s2;
        let tail = 1.0 - self.vactrol_state;
        let tail_2 = tail * tail;
        let coefficient = if error > 0.0 { 0.6 } else { short_decay + (1.0 - s4) * decay_tail };
        self.vactrol_state += coefficient * error;
        self.gain = self.vactrol_state;
        self.frequency = 0.003 + 0.3 * s4 + hf * 0.04;
        self.hf_bleed = (tail_2 + (1.0 - tail_2) * hf) * hf * hf;
    }
}

/// Plaits' DecayEnvelope.
#[derive(Clone, Copy, Debug, Default)]
pub struct DecayEnvelope {
    value: f32,
}

impl DecayEnvelope {
    pub fn trigger(&mut self) {
        self.value = 1.0;
    }

    pub fn process(&mut self, decay: f32) {
        self.value *= 1.0 - decay;
    }

    pub fn value(&self) -> f32 {
        self.value
    }
}

/// Plaits' LowPassGate.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowPassGate {
    previous_gain: f32,
    filter: Svf,
}

impl LowPassGate {
    pub fn init(&mut self) {
        self.previous_gain = 0.0;
        self.filter.init();
    }

    /// The gate over `in_out`, in place.
    pub fn process(&mut self, gain: f32, frequency: f32, hf_bleed: f32, in_out: &mut [f32]) {
        let mut gm = Interpolator::new(self.previous_gain, gain, in_out.len());
        self.filter.set_f_q(Approx::Dirty, frequency, 0.4);
        for x in in_out.iter_mut() {
            let s = *x * gm.next();
            let lp = self.filter.process(Mode::LowPass, s);
            *x = lp + (s - lp) * hf_bleed;
        }
        self.previous_gain = gm.value;
    }

    /// The gate from `input` to 16-bit `out`.
    pub fn process_to(&mut self, gain: f32, frequency: f32, hf_bleed: f32, input: &[f32], out: &mut [i16]) {
        let mut gm = Interpolator::new(self.previous_gain, gain, input.len());
        self.filter.set_f_q(Approx::Dirty, frequency, 0.4);
        for (x, o) in input.iter().zip(out.iter_mut()) {
            let s = *x * gm.next();
            let lp = self.filter.process(Mode::LowPass, s);
            *o = clip16(1i32.wrapping_add(to_i32(lp + (s - lp) * hf_bleed))) as i16;
        }
        self.previous_gain = gm.value;
    }
}

/// Plaits' ChannelPostProcessor.
#[derive(Clone, Copy, Debug, Default)]
struct ChannelPostProcessor {
    limiter: Limiter,
    lpg: LowPassGate,
}

impl ChannelPostProcessor {
    fn init(&mut self) {
        self.lpg.init();
        self.reset();
    }

    fn reset(&mut self) {
        self.limiter.init();
    }

    #[allow(clippy::too_many_arguments)]
    fn process(
        &mut self,
        gain: f32,
        bypass_lpg: bool,
        lpg_gain: f32,
        lpg_frequency: f32,
        lpg_hf_bleed: f32,
        input: &mut [f32],
        out: &mut [i16],
    ) {
        if gain < 0.0 {
            self.limiter.process(-gain, input);
        }
        let post_gain = (if gain < 0.0 { 1.0 } else { gain }) * -32767.0;
        if !bypass_lpg {
            self.lpg.process_to(post_gain * lpg_gain, lpg_frequency, lpg_hf_bleed, input, out);
        } else {
            for (x, o) in input.iter().zip(out.iter_mut()) {
                *o = clip16(1i32.wrapping_add(to_i32(*x * post_gain))) as i16;
            }
        }
    }
}

/// Plaits' Voice, holding one engine.
pub struct Voice {
    engine: Box<dyn Engine>,
    engine_quantizer: HysteresisQuantizer,
    previous_engine_index: i32,
    engine_cv: f32,
    previous_note: f32,
    trigger_state: bool,
    decay_envelope: DecayEnvelope,
    lpg_envelope: LpgEnvelope,
    out_post_processor: ChannelPostProcessor,
    aux_post_processor: ChannelPostProcessor,
    out_buffer: [f32; MAX_BLOCK_SIZE],
    aux_buffer: [f32; MAX_BLOCK_SIZE],
    index: usize,
}

impl Voice {
    /// A voice of engine `index` (0 to 15), with `seed` for its random stream.
    pub fn new(index: usize, seed: u32) -> Self {
        let index = index.min(NUM_ENGINES - 1);
        let mut voice = Self {
            engine: make_engine(index, seed),
            engine_quantizer: HysteresisQuantizer::default(),
            previous_engine_index: -1,
            engine_cv: 0.0,
            previous_note: 0.0,
            trigger_state: false,
            decay_envelope: DecayEnvelope::default(),
            lpg_envelope: LpgEnvelope::default(),
            out_post_processor: ChannelPostProcessor::default(),
            aux_post_processor: ChannelPostProcessor::default(),
            out_buffer: [0.0; MAX_BLOCK_SIZE],
            aux_buffer: [0.0; MAX_BLOCK_SIZE],
            index,
        };
        voice.init();
        voice
    }

    /// The bytes the engine of `index` allocates beyond the voice itself.
    pub fn engine_memory(index: usize) -> usize {
        super::engines::engine_memory(index.min(NUM_ENGINES - 1))
    }

    /// Voice::Init: everything back to where Plaits starts, the engine made afresh.
    pub fn init(&mut self) {
        self.engine.init();
        self.engine_quantizer.init();
        self.previous_engine_index = -1;
        self.engine_cv = 0.0;
        self.out_post_processor.init();
        self.aux_post_processor.init();
        self.decay_envelope = DecayEnvelope::default();
        self.lpg_envelope.init();
        self.trigger_state = false;
        self.previous_note = 0.0;
    }

    fn apply_modulations(
        base_value: f32,
        modulation_amount: f32,
        use_external: bool,
        external: f32,
        use_internal_envelope: bool,
        envelope: f32,
        default_internal: f32,
        minimum: f32,
        maximum: f32,
    ) -> f32 {
        let mut amount = modulation_amount;
        amount *= (amount.abs() - 0.05).max(0.05);
        amount *= 1.05;
        let modulation = if use_external {
            external
        } else if use_internal_envelope {
            envelope
        } else {
            default_internal
        };
        constrain(base_value + amount * modulation, minimum, maximum)
    }

    /// Voice::Render: `out` and `aux` as Plaits' DAC takes them, `out.len()` samples, at most 24.
    pub fn render(&mut self, patch: &Patch, modulations: &Modulations, out: &mut [i16], aux: &mut [i16]) {
        let size = out.len().min(aux.len()).min(MAX_BLOCK_SIZE);
        let trigger_value = modulations.trigger;
        let previous_trigger_state = self.trigger_state;
        if !previous_trigger_state {
            if trigger_value > 0.3 {
                self.trigger_state = true;
                if !modulations.level_patched {
                    self.lpg_envelope.trigger();
                }
                self.decay_envelope.trigger();
                self.engine_cv = modulations.engine;
            }
        } else if trigger_value < 0.1 {
            self.trigger_state = false;
        }
        if !modulations.trigger_patched {
            self.engine_cv = modulations.engine;
        }

        // Every engine but the one made is out of reach, so the quantizer is asked as Plaits
        // asks it but its answer is held to the voice's own engine.
        let _ = self.engine_quantizer.process(patch.engine, self.engine_cv, NUM_ENGINES as i32, 0.25);
        let engine_index = self.index as i32;
        if engine_index != self.previous_engine_index {
            self.engine.reset();
            self.out_post_processor.reset();
            self.previous_engine_index = engine_index;
        }
        let pp = POST_PROCESSING[self.index];

        let rising_edge = self.trigger_state && !previous_trigger_state;
        let note = (modulations.note + self.previous_note) * 0.5;
        self.previous_note = modulations.note;

        let trigger = if modulations.trigger_patched {
            if rising_edge { Trigger::RisingEdge } else { Trigger::Low }
        } else {
            Trigger::Unpatched
        };

        let short_decay = (200.0 * BLOCK_SIZE as f32) / SAMPLE_RATE * semitones_to_ratio(-96.0 * patch.decay);
        self.decay_envelope.process(short_decay * 2.0);

        let compressed_level = (1.3 * modulations.level / (0.3 + modulations.level.abs())).max(0.0);
        let accent = if modulations.level_patched { compressed_level } else { 0.8 };
        let use_internal_envelope = modulations.trigger_patched;

        let harmonics = constrain(patch.harmonics + modulations.harmonics, 0.0, 1.0);

        let mut internal_envelope_amplitude = 1.0;
        if self.index == 7 {
            internal_envelope_amplitude = constrain(2.0 - harmonics * 6.0, 0.0, 1.0);
            self.engine.set_prosody_amount(if !modulations.trigger_patched || modulations.frequency_patched {
                0.0
            } else {
                patch.frequency_modulation_amount
            });
            self.engine.set_speed(if !modulations.trigger_patched || modulations.morph_patched {
                0.0
            } else {
                patch.morph_modulation_amount
            });
        }

        let decay = self.decay_envelope.value();
        let p_note = Self::apply_modulations(
            patch.note + note,
            patch.frequency_modulation_amount,
            modulations.frequency_patched,
            modulations.frequency,
            use_internal_envelope,
            internal_envelope_amplitude * decay * decay * 48.0,
            1.0,
            -119.0,
            120.0,
        );
        let timbre = Self::apply_modulations(
            patch.timbre,
            patch.timbre_modulation_amount,
            modulations.timbre_patched,
            modulations.timbre,
            use_internal_envelope,
            decay,
            0.0,
            0.0,
            1.0,
        );
        let morph = Self::apply_modulations(
            patch.morph,
            patch.morph_modulation_amount,
            modulations.morph_patched,
            modulations.morph,
            use_internal_envelope,
            internal_envelope_amplitude * decay,
            0.0,
            0.0,
            1.0,
        );
        let p = EngineParameters { trigger, note: p_note, timbre, morph, harmonics, accent };

        let mut already_enveloped = pp.already_enveloped;
        let (ob, ab) = (&mut self.out_buffer[..size], &mut self.aux_buffer[..size]);
        self.engine.render(&p, ob, ab, &mut already_enveloped);

        let lpg_bypass = already_enveloped || (!modulations.level_patched && !modulations.trigger_patched);

        if !lpg_bypass {
            let hf = patch.lpg_colour;
            let decay_tail = (20.0 * BLOCK_SIZE as f32) / SAMPLE_RATE
                * semitones_to_ratio(-72.0 * patch.decay + 12.0 * hf)
                - short_decay;
            if modulations.level_patched {
                self.lpg_envelope.process_lp(compressed_level, short_decay, decay_tail, hf);
            } else {
                let attack = note_to_frequency(p.note) * BLOCK_SIZE as f32 * 2.0;
                self.lpg_envelope.process_ping(attack, short_decay, decay_tail, hf);
            }
        }

        let env = self.lpg_envelope;
        self.out_post_processor.process(
            pp.out_gain,
            lpg_bypass,
            env.gain,
            env.frequency,
            env.hf_bleed,
            &mut self.out_buffer[..size],
            &mut out[..size],
        );
        self.aux_post_processor.process(
            pp.aux_gain,
            lpg_bypass,
            env.gain,
            env.frequency,
            env.hf_bleed,
            &mut self.aux_buffer[..size],
            &mut aux[..size],
        );
    }
}
