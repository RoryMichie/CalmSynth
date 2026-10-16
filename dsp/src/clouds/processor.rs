//! Clouds' granular processor (clouds/dsp/granular_processor.cc): the recording, the four
//! modes, the feedback, the diffuser, the pitch shifter, the filters, and the reverb.

use super::buffer::AudioBuffer;
use super::fx::{Diffuser, PitchShifter, Reverb};
use super::granular::GranularPlayer;
use super::looping::LoopingPlayer;
use super::pvoc::PhaseVocoder;
use super::util::{Random, SRC_FILTER, Svf, interpolate, semitones_to_ratio, soft_convert, soft_limit, tables};
use super::wsola::{Correlator, WsolaPlayer};
use super::{FloatFrame, LARGE, MAX_BLOCK, Mode, Parameters, SMALL};

const DOWNSAMPLING: usize = 2;
const FILTER: usize = SRC_FILTER.len();

/// Clouds' sample-rate converter by 2, down or up, through its 45-point filter.
struct Converter {
    history: [FloatFrame; 2 * FILTER],
    history_ptr: i32,
    up: bool,
}

impl Converter {
    fn new(up: bool) -> Self {
        Self { history: [FloatFrame::default(); 2 * FILTER], history_ptr: FILTER as i32 - 1, up }
    }

    fn process(&mut self, input: &[FloatFrame], output: &mut [FloatFrame]) {
        let scale = if self.up { DOWNSAMPLING as f32 } else { 1.0 };
        let consumed = if self.up { 1 } else { DOWNSAMPLING };
        let produced = if self.up { DOWNSAMPLING } else { 1 };
        let (mut i_at, mut o_at) = (0, 0);
        while i_at < input.len() {
            for _ in 0..consumed {
                let p = self.history_ptr as usize;
                self.history[p] = input[i_at];
                self.history[p + FILTER] = input[i_at];
                i_at += 1;
                self.history_ptr -= 1;
                if self.history_ptr < 0 {
                    self.history_ptr += FILTER as i32;
                }
            }
            for i in 0..produced {
                let (mut l, mut r) = (0.0f32, 0.0f32);
                let mut x = self.history_ptr as usize + 1;
                let mut j = i;
                while j < FILTER {
                    let h = SRC_FILTER[j];
                    l += self.history[x].l * h;
                    r += self.history[x].r * h;
                    x += 1;
                    j += produced;
                }
                output[o_at] = FloatFrame { l: l * scale, r: r * scale };
                o_at += 1;
            }
        }
    }
}

/// Clouds' processor.
pub(crate) struct Processor {
    pub mode: Mode,
    previous_mode: Option<Mode>,
    channels: usize,
    low_fidelity: bool,
    reset_buffers: bool,
    freeze_lp: f32,
    dry_wet: f32,
    pub parameters: Parameters,
    buffers: [AudioBuffer; 2],
    correlator: Correlator,
    player: GranularPlayer,
    ws_player: WsolaPlayer,
    looper: LoopingPlayer,
    phase_vocoder: PhaseVocoder,
    diffuser: Diffuser,
    reverb: Reverb,
    pitch_shifter: PitchShifter,
    fb_filter: [Svf; 2],
    hp_filter: [Svf; 2],
    lp_filter: [Svf; 2],
    input: [FloatFrame; MAX_BLOCK],
    input_downsampled: [FloatFrame; MAX_BLOCK / DOWNSAMPLING],
    output_downsampled: [FloatFrame; MAX_BLOCK / DOWNSAMPLING],
    output: [FloatFrame; MAX_BLOCK],
    feedback: [FloatFrame; MAX_BLOCK],
    src_down: Converter,
    src_up: Converter,
    random: Random,
}

impl Processor {
    pub fn new(seed: u32) -> Self {
        let mut p = Self {
            mode: Mode::Granular,
            previous_mode: None,
            channels: 2,
            low_fidelity: false,
            reset_buffers: true,
            freeze_lp: 0.0,
            dry_wet: 0.0,
            parameters: Parameters::default(),
            // The first channel takes the large memory in mono, the second the small one.
            buffers: [AudioBuffer::new(LARGE / 2, LARGE), AudioBuffer::new(SMALL / 2, SMALL)],
            correlator: Correlator::new(),
            player: GranularPlayer::new(),
            ws_player: WsolaPlayer::new(),
            looper: LoopingPlayer::new(),
            phase_vocoder: PhaseVocoder::new(),
            diffuser: Diffuser::new(),
            reverb: Reverb::new(),
            pitch_shifter: PitchShifter::new(),
            fb_filter: [Svf::default(); 2],
            hp_filter: [Svf::default(); 2],
            lp_filter: [Svf::default(); 2],
            input: [FloatFrame::default(); MAX_BLOCK],
            input_downsampled: [FloatFrame::default(); MAX_BLOCK / DOWNSAMPLING],
            output_downsampled: [FloatFrame::default(); MAX_BLOCK / DOWNSAMPLING],
            output: [FloatFrame::default(); MAX_BLOCK],
            feedback: [FloatFrame::default(); MAX_BLOCK],
            src_down: Converter::new(false),
            src_up: Converter::new(true),
            random: Random(seed | 1),
        };
        p.reset_filters();
        p
    }

    /// Bytes it allocates.
    pub const fn memory() -> usize {
        AudioBuffer::memory(LARGE / 2, LARGE)
            + AudioBuffer::memory(SMALL / 2, SMALL)
            + PhaseVocoder::memory()
            + super::fx::Engine::memory(Diffuser::SIZE)
            + super::fx::Engine::memory(Reverb::SIZE)
            + super::fx::Engine::memory(PitchShifter::SIZE)
    }

    fn reset_filters(&mut self) {
        for i in 0..2 {
            self.fb_filter[i].init();
            self.lp_filter[i].init();
            self.hp_filter[i].init();
        }
    }

    /// Clouds' quality, 0 to 3: mono with the first bit, 16 kHz and 8 bits with the second.
    pub fn set_quality(&mut self, quality: u32) {
        let channels = if quality & 1 != 0 { 1 } else { 2 };
        let low_fidelity = quality >> 1 != 0;
        self.reset_buffers = self.reset_buffers || channels != self.channels || low_fidelity != self.low_fidelity;
        self.channels = channels;
        self.low_fidelity = low_fidelity;
    }

    fn mu_law(&self) -> bool {
        self.low_fidelity
    }

    fn sample_rate(&self) -> f32 {
        32000.0 / if self.low_fidelity { DOWNSAMPLING as f32 } else { 1.0 }
    }

    pub fn prepare(&mut self) {
        let changed = self.previous_mode != Some(self.mode);
        let benign = self.previous_mode.is_some_and(|m| m != Mode::Spectral) && self.mode != Mode::Spectral;
        if !self.reset_buffers && changed && benign {
            self.reset_filters();
            self.pitch_shifter.clear();
            self.previous_mode = Some(self.mode);
        }
        if (changed && !benign) || self.reset_buffers {
            self.parameters.freeze = false;
        }
        if self.reset_buffers || (changed && !benign) {
            // In mono the first channel has the large memory, and the effects the small; in
            // stereo each channel has the small memory's size, and the effects what is left of
            // the large.
            let sizes = if self.channels == 1 { [LARGE, 0] } else { [SMALL, SMALL] };
            self.diffuser.init();
            self.reverb.init();
            self.correlator.init();
            self.pitch_shifter.init();
            if self.mode == Mode::Spectral {
                self.phase_vocoder.init(self.channels);
            } else {
                let mu_law = self.mu_law();
                for i in 0..self.channels {
                    self.buffers[i].init(sizes[i], mu_law);
                }
                let grains =
                    ((if self.channels == 1 { 40 } else { 32 }) * if self.low_fidelity { 23 } else { 16 }) >> 4;
                self.player.init(self.channels, grains);
                self.ws_player.init(self.channels);
                self.looper.init(self.channels);
            }
            self.reset_buffers = false;
            self.previous_mode = Some(self.mode);
        }
        if self.mode == Mode::Spectral {
            self.phase_vocoder.buffer(&self.parameters, &mut self.random);
        } else if self.mode == Mode::Stretch {
            let buffers = &self.buffers[..self.channels];
            self.ws_player.load_correlator(buffers, &mut self.correlator);
            self.correlator.evaluate_some_candidates();
        }
    }

    fn process_granular(&mut self, low: bool, size: usize) {
        let (input, output) = if low {
            (&mut self.input_downsampled[..size], &mut self.output_downsampled[..size])
        } else {
            (&mut self.input[..size], &mut self.output[..size])
        };
        let p = &mut self.parameters;
        if self.mode != Mode::Spectral {
            let mut samples = [0.0f32; 2 * MAX_BLOCK];
            for (i, frame) in input.iter().enumerate() {
                samples[2 * i] = frame.l;
                samples[2 * i + 1] = frame.r;
            }
            for i in 0..self.channels {
                self.buffers[i].write_fade(&samples[i..], 2, size, !p.freeze);
            }
        }
        let mut out = [0.0f32; 2 * MAX_BLOCK];
        let buffers = &self.buffers[..self.channels];
        match self.mode {
            Mode::Granular => {
                p.granular.use_deterministic_seed = p.density < 0.5;
                p.granular.overlap = if p.density >= 0.53 {
                    (p.density - 0.53) * 2.12
                } else if p.density <= 0.47 {
                    (0.47 - p.density) * 2.12
                } else {
                    0.0
                };
                p.granular.window_shape = if p.texture < 0.75 { p.texture * 1.333 } else { 1.0 };
                self.player.play(buffers, p, &mut self.random, &mut out, size);
            }
            Mode::Stretch => self.ws_player.play(buffers, &mut self.correlator, p, &mut out, size),
            Mode::LoopingDelay => self.looper.play(buffers, p, &mut out, size),
            Mode::Spectral => {
                p.spectral.quantization = p.texture;
                p.spectral.refresh_rate = 0.01 + 0.99 * p.density;
                let warp = p.size - 0.5;
                p.spectral.warp = 4.0 * warp * warp * warp + 0.5;
                let mut randomization = p.density - 0.5;
                randomization *= randomization * 4.2;
                randomization -= 0.05;
                p.spectral.phase_randomization = randomization.clamp(0.0, 1.0);
                let mut samples = [0.0f32; 2 * MAX_BLOCK];
                for (i, frame) in input.iter().enumerate() {
                    samples[2 * i] = frame.l;
                    samples[2 * i + 1] = frame.r;
                }
                self.phase_vocoder.process(&samples, &mut out, size);
                if self.channels == 1 {
                    for i in 0..size {
                        out[2 * i + 1] = out[2 * i];
                    }
                }
            }
        }
        for (i, frame) in output.iter_mut().enumerate() {
            *frame = FloatFrame { l: out[2 * i], r: out[2 * i + 1] };
        }
    }

    /// One block of 16-bit stereo frames into as many out.
    pub fn process(&mut self, input: &[[i16; 2]], output: &mut [[i16; 2]]) {
        let size = input.len();
        if self.reset_buffers || self.previous_mode != Some(self.mode) {
            output.fill([0, 0]);
            return;
        }
        for (frame, x) in self.input.iter_mut().zip(input) {
            *frame = FloatFrame { l: f32::from(x[0]) / 32768.0, r: f32::from(x[1]) / 32768.0 };
        }
        if self.channels == 1 {
            for frame in &mut self.input[..size] {
                let m = (frame.l + frame.r) * 0.5;
                *frame = FloatFrame { l: m, r: m };
            }
        }
        // Feedback, high passed against a build-up at the very lowest.
        let p = self.parameters;
        self.freeze_lp += 0.0005 * (if p.freeze { 1.0 } else { 0.0 } - self.freeze_lp);
        let feedback = p.feedback;
        let cutoff = (20.0 + 100.0 * feedback * feedback) / self.sample_rate();
        self.fb_filter[0].set_f_q(cutoff, 1.0);
        let first = self.fb_filter[0];
        self.fb_filter[1].set(&first);
        for frame in &mut self.feedback[..size] {
            frame.l = self.fb_filter[0].high_pass(frame.l);
            frame.r = self.fb_filter[1].high_pass(frame.r);
        }
        let fb_gain = feedback * (1.0 - self.freeze_lp);
        for (x, fb) in self.input[..size].iter_mut().zip(&self.feedback[..size]) {
            x.l += fb_gain * (soft_limit(fb_gain * 1.4 * fb.l + x.l) - x.l);
            x.r += fb_gain * (soft_limit(fb_gain * 1.4 * fb.r + x.r) - x.r);
        }
        if self.low_fidelity {
            let downsampled = size / DOWNSAMPLING;
            let input = self.input;
            self.src_down.process(&input[..size], &mut self.input_downsampled[..downsampled]);
            self.process_granular(true, downsampled);
            let out = self.output_downsampled;
            self.src_up.process(&out[..downsampled], &mut self.output[..size]);
        } else {
            self.process_granular(false, size);
        }
        let p = self.parameters;
        // Diffusion and pitch shifting.
        if self.mode != Mode::Spectral {
            let texture = p.texture;
            self.diffuser.amount = if self.mode == Mode::Granular {
                if texture > 0.75 { (texture - 0.75) * 4.0 } else { 0.0 }
            } else {
                p.density
            };
            self.diffuser.process(&mut self.output[..size]);
        }
        if self.mode == Mode::LoopingDelay && (!p.freeze || self.looper.synchronized()) {
            self.pitch_shifter.ratio = semitones_to_ratio(p.pitch);
            self.pitch_shifter.set_size(p.size);
            self.pitch_shifter.process(&mut self.output[..size]);
        }
        // Filters.
        if self.mode == Mode::LoopingDelay || self.mode == Mode::Stretch {
            let cutoff = p.texture;
            let lp_cutoff =
                (0.5 * semitones_to_ratio(if cutoff < 0.5 { cutoff - 0.5 } else { 0.0 } * 216.0)).clamp(0.0, 0.499);
            let hp_cutoff =
                (0.25 * semitones_to_ratio(if cutoff < 0.5 { -0.5 } else { cutoff - 1.0 } * 216.0)).clamp(0.0, 0.499);
            let lpq = 1.0 + 3.0 * (1.0 - feedback) * (0.5 - lp_cutoff);
            self.lp_filter[0].set_f_q(lp_cutoff, lpq);
            let lp = self.lp_filter[0];
            self.lp_filter[1].set(&lp);
            self.hp_filter[0].set_f_q(hp_cutoff, 1.0);
            let hp = self.hp_filter[0];
            self.hp_filter[1].set(&hp);
            for frame in &mut self.output[..size] {
                frame.l = self.lp_filter[0].low_pass(frame.l);
                frame.r = self.lp_filter[1].low_pass(frame.r);
            }
            for frame in &mut self.output[..size] {
                frame.l = self.hp_filter[0].high_pass(frame.l);
                frame.r = self.hp_filter[1].high_pass(frame.r);
            }
        }
        // What is fed back; the reverb is not.
        self.feedback[..size].copy_from_slice(&self.output[..size]);
        let mut reverb_amount = p.reverb * 0.95;
        reverb_amount += feedback * (2.0 - feedback) * self.freeze_lp;
        let reverb_amount = reverb_amount.clamp(0.0, 1.0);
        self.reverb.amount = reverb_amount * 0.54;
        self.reverb.diffusion = 0.7;
        self.reverb.time = 0.35 + 0.63 * reverb_amount;
        self.reverb.input_gain = 0.2;
        self.reverb.lp = 0.6 + 0.37 * feedback;
        self.reverb.process(&mut self.output[..size]);
        let post_gain = 1.2;
        let t = tables();
        let step = (p.dry_wet - self.dry_wet) / size as f32;
        let mut dry_wet = self.dry_wet;
        for i in 0..size {
            dry_wet += step;
            let fade_in = interpolate(&t.xfade_in, dry_wet, 16.0);
            let fade_out = interpolate(&t.xfade_out, dry_wet, 16.0);
            let mut l = f32::from(input[i][0]) / 32768.0 * fade_out;
            let mut r = f32::from(input[i][1]) / 32768.0 * fade_out;
            l += self.output[i].l * post_gain * fade_in;
            r += self.output[i].r * post_gain * fade_in;
            output[i] = [soft_convert(l), soft_convert(r)];
        }
        self.dry_wet = dry_wet;
    }
}
