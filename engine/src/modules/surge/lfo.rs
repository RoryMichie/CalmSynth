//! The LFO: Surge XT's LFO, its ten shapes with their deforms, its trigger modes, its own
//! delay, attack, hold, decay, sustain, and release, its step sequencer, and its MSEG. The
//! arithmetic is calmsynth_dsp::surge::lfo and calmsynth_dsp::surge::mseg; here are the module's
//! ports, in natural units where Surge's are not, and how it is played.
//!
//! Surge works its LFOs out once a block of 32 samples, and so does this, counting its blocks from
//! the note as a voice LFO, or from when it began as a scene LFO. Each block's value is given out
//! as Surge's destinations mostly hear it: in a straight line across the block from the last
//! block's value, reaching it on the block's last sample (Surge's lipol, as its filter cutoffs,
//! gains, and levels follow a modulation); or, with block smoothing off, held through the block,
//! as Surge's oscillators take theirs.
//!
//! Voicing is Surge's choice of voice LFO or scene LFO, the "scene LFO" setting: a voice LFO is
//! per voice, made afresh for each note (attacked, and worked out once before the note's first
//! block, as Surge's voice does in its constructor), released with its key; a scene LFO is global,
//! attacked by the first key pressed after silence (or by every key, its retrigger "every note"),
//! released when the last is let go, and runs all the while. Its voicing is fixed by the setting.
//!
//! How each of Surge's parameters maps here (the importer's table):
//!
//! * rate: hertz, 2^(Surge's rate); Surge's rate deactivated is the "rate off" setting. Tempo sync
//!   is the module's (every time and rate input together), where Surge's is per parameter.
//! * phase: Surge's phase parameter as it is, 0 to 1. shuffle: the same parameter as the step
//!   sequencer reads it, `get_extended`: the stored f with its range unextended, 2f - 1 extended;
//!   the input spans -1 to 1, the whole of what both reach, with no switch for the extension.
//! * amplitude: Surge's amplitude as it is, the input spanning -1 to 1, the whole of what Surge's
//!   range extended to bipolar reaches; no switch stands for the extension. deform: as it is.
//!   Surge's rate extension changes only how it is shown, so the rate is 2^(stored value) either
//!   way.
//! * delay, attack, hold, decay, release: seconds, 2^(Surge's value), Surge's minimum (-8) being 0
//!   here; a release at Surge's maximum, "Forever", is the "envelope releases" setting off. Surge's
//!   delay deactivated is the "envelope" setting off. sustain: as it is.
//! * deform type: the deform parameter's `deform_type`; trigger mode its `trigmode`; scene
//!   retrigger the trigger mode's `deform_type` (first note only, every new note).
//! * The step sequencer's 16 values are inputs, its loop start and end settings counted from 1,
//!   each step's trigger bits a setting: both (bit k), filter EG (16 + k), amp EG (32 + k).
//! * The MSEG's segments are inputs, level (v0), duration (cycles), control (cpv), control time
//!   (cpduration), with the last segment's end level (its nv1, heard with the endpoint free);
//!   each segment's type, deform (useDeform, invertDeform), and retriggers are settings, and the
//!   MSEG's edit, loop, and endpoint modes. Loop points are points counted from 1: loop start
//!   point p is Surge's loop_start p - 1, loop end point p its loop_end p - 2; unset is the
//!   first point and the last.
//!
//! The step values and the segments are inputs rather than settings, as CalmSynth's own MSEG's
//! points are, so that a modulator may move one; Surge's cannot, so Surge's sound is the rests.
//! They are read once a block, as Surge reads its storage. A segment is split or removed by the
//! controller's split and remove (`ModuleSpec::reshaped`), as Surge's editor splits a segment at
//! its middle and joins one to the segment before; the "segments" setting adds or drops them at
//! the end.
//!
//! Where it differs from Surge: as calmsynth_dsp::surge::lfo says (the formula shape is silent,
//! the random streams are its own); and Surge's scene LFOs reach scene-level destinations a
//! block late, as Surge works them out after it has applied their modulation, where here there is
//! no such lateness, whatever the destination.
//!
//! Tested in dsp/src/surge/lfo.rs and dsp/src/surge/mseg.rs, and testing/tests/surge.rs (the same
//! whatever the host's blocks, with inputs moved; a voice LFO begins with each note; the step
//! sequencer's triggers; splitting and removing segments).

use std::sync::Arc;

use calmsynth_dsp::surge::BLOCK;
use calmsynth_dsp::surge::common::Lipol;
use calmsynth_dsp::surge::lfo::{Controls, DeformType, FOREVER, Lfo, STEPS, Setup, Shape, StepSequence, TrigMode};
use calmsynth_dsp::surge::mseg::{
    EditMode, EndpointMode, LOOP_POINT_UNSET, LoopMode, MOST_SEGMENTS, Mseg, Segment, SegmentType,
};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, VoiceInputs, Voices,
    Voicing, lasting,
};
use crate::settings::{Reshape, Setting, SettingChange, SettingValue};

const SHAPES: &[&str] =
    &["sine", "triangle", "square", "saw", "noise", "sample and hold", "envelope", "step sequencer", "MSEG", "formula"];
const DEFORM_TYPES: &[&str] = &["type 1", "type 2", "type 3"];
const TRIGGER_MODES: &[&str] = &["freerun", "keytrigger", "random"];
const SCENE_RETRIGGERS: &[&str] = &["first note", "every note"];
const TRIGGERS: &[&str] = &["none", "filter EG", "amp EG", "both"];
const EDIT_MODES: &[&str] = &["envelope", "LFO"];
const LOOP_MODES: &[&str] = &["oneshot", "loop", "gated loop"];
const ENDPOINTS: &[&str] = &["free", "locked"];
const SEGMENT_DEFORMS: &[&str] = &["on", "off", "inverted"];
const SEGMENT_TYPES: &[&str] = &[
    "hold",
    "linear",
    "S-curve",
    "bezier",
    "bump",
    "stairs",
    "smooth stairs",
    "brownian",
    "sine",
    "triangle",
    "sawtooth",
    "square",
    "ratchet 1",
    "ratchet 2",
    "ratchet 3",
    "ratchet 4",
    "ratchet 5",
    "ratchet 6",
    "ratchet 7",
    "ratchet 8",
];

/// Surge XT's LFO.
#[derive(Clone, Debug, PartialEq)]
pub struct SurgeLfo {
    pub setup: Setup,
    /// A scene LFO, global, rather than a voice LFO, per voice.
    pub scene: bool,
    /// A scene LFO attacked by every key, not only the first after silence.
    pub every_note: bool,
    /// Each block's value reached in a straight line across the block, or held through it.
    pub smoothing: bool,
    /// Whether the envelope releases when the key is let go, by the release time; off, Surge's
    /// "Forever".
    pub releases: bool,
    /// The inputs' rests.
    pub controls: Controls,
    pub steps: StepSequence,
    pub mseg: Arc<Mseg>,
}

impl SurgeLfo {
    pub const RATE: usize = 0;
    pub const PHASE: usize = 1;
    pub const SHUFFLE: usize = 2;
    pub const AMPLITUDE: usize = 3;
    pub const DEFORM: usize = 4;
    pub const DELAY: usize = 5;
    pub const ATTACK: usize = 6;
    pub const HOLD: usize = 7;
    pub const DECAY: usize = 8;
    pub const SUSTAIN: usize = 9;
    pub const RELEASE: usize = 10;
    /// Step k's value, from 0.
    pub const fn step(k: usize) -> usize {
        11 + k
    }
    /// The MSEG's last segment's end level, heard with its endpoint free.
    pub const END_LEVEL: usize = 11 + STEPS;
    /// Segment k's level, duration, control, and control time, from 0.
    pub const fn level(k: usize) -> usize {
        Self::END_LEVEL + 1 + 4 * k
    }
    pub const fn duration(k: usize) -> usize {
        Self::level(k) + 1
    }
    pub const fn control(k: usize) -> usize {
        Self::level(k) + 2
    }
    pub const fn control_time(k: usize) -> usize {
        Self::level(k) + 3
    }

    pub const LFO: usize = 0;
    pub const RAW: usize = 1;
    pub const ENVELOPE: usize = 2;
    pub const FILTER_TRIGGER: usize = 3;
    pub const AMP_TRIGGER: usize = 4;

    /// The same LFO with every input resting where `rests` has it, in the order of its inputs.
    fn at(&self, rests: &[f32]) -> Self {
        let rest = |port: usize, otherwise: f32| rests.get(port).copied().unwrap_or(otherwise);
        let c = self.controls;
        let controls = Controls {
            rate: rest(Self::RATE, c.rate),
            phase: rest(Self::PHASE, c.phase),
            shuffle: rest(Self::SHUFFLE, c.shuffle),
            amplitude: rest(Self::AMPLITUDE, c.amplitude),
            deform: rest(Self::DEFORM, c.deform),
            delay: rest(Self::DELAY, c.delay),
            attack: rest(Self::ATTACK, c.attack),
            hold: rest(Self::HOLD, c.hold),
            decay: rest(Self::DECAY, c.decay),
            sustain: rest(Self::SUSTAIN, c.sustain),
            release: rest(Self::RELEASE, c.release),
        };
        let mut steps = self.steps;
        for k in 0..STEPS {
            steps.steps[k] = rest(Self::step(k), steps.steps[k]);
        }
        let mut mseg = (*self.mseg).clone();
        read_mseg(&mut mseg, &|port, otherwise| rest(port, otherwise));
        mseg.rebuild_cache();
        Self { controls, steps, mseg: Arc::new(mseg), ..self.clone() }
    }

    fn uses_steps(&self) -> bool {
        self.setup.shape == Shape::StepSequencer
    }

    fn uses_mseg(&self) -> bool {
        self.setup.shape == Shape::Mseg
    }

    fn trigger_choice(&self, k: usize) -> usize {
        let mask = self.steps.trigmask;
        if mask & (1 << k) != 0 || (mask & (1 << (16 + k)) != 0 && mask & (1 << (32 + k)) != 0) {
            3
        } else if mask & (1 << (16 + k)) != 0 {
            1
        } else if mask & (1 << (32 + k)) != 0 {
            2
        } else {
            0
        }
    }

    fn step_name(k: usize) -> &'static str {
        lasting(&format!("step {}", k + 1))
    }

    fn segment_category(k: usize) -> &'static str {
        lasting(&format!("segment {}", k + 1))
    }

    fn segment_part(k: usize, part: &str) -> &'static str {
        lasting(&format!("segment {} {part}", k + 1))
    }

    /// The step or segment and the part a numbered setting names: "segment 3 type" is 2, "type".
    fn parse<'a>(name: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
        let rest = name.strip_prefix(prefix)?.strip_prefix(' ')?;
        let (number, part) = rest.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, part))
    }

    /// Where each input of this LFO goes in one with segments moved: `segment` gives each old
    /// segment's new place, or none.
    fn moved(&self, segment: impl Fn(usize) -> Option<usize>) -> Vec<Option<usize>> {
        let mut moved: Vec<Option<usize>> = (0..Self::level(0)).map(Some).collect();
        for k in 0..self.mseg.count() {
            let to = segment(k);
            moved.extend([Self::level, Self::duration, Self::control, Self::control_time].map(|port| to.map(port)));
        }
        moved
    }
}

impl Default for SurgeLfo {
    /// Surge's new voice LFO: a 1 Hz sine, keytriggered, its envelope a decay of 1 s to a full
    /// sustain that never releases, its step sequencer empty, and its MSEG Surge's for a voice.
    fn default() -> Self {
        Self {
            setup: Setup::default(),
            scene: false,
            every_note: false,
            smoothing: true,
            releases: false,
            controls: Controls::default(),
            steps: StepSequence::default(),
            mseg: Arc::new(Mseg::init_voice()),
        }
    }
}

/// An MSEG's levels, durations, and controls read from `rest`, a port's value or the otherwise
/// given.
fn read_mseg(mseg: &mut Mseg, rest: &dyn Fn(usize, f32) -> f32) {
    let n = mseg.count();
    for k in 0..n {
        let s = &mut mseg.segments[k];
        s.v0 = rest(SurgeLfo::level(k), s.v0);
        s.duration = rest(SurgeLfo::duration(k), s.duration).max(0.0);
        s.cpv = rest(SurgeLfo::control(k), s.cpv);
        s.cpduration = rest(SurgeLfo::control_time(k), s.cpduration);
    }
    let last = &mut mseg.segments[n - 1];
    if mseg.endpoint == EndpointMode::Free {
        last.nv1 = rest(SurgeLfo::END_LEVEL, last.nv1);
    }
}

fn segment_type_choice(kind: SegmentType) -> usize {
    SegmentType::CHOOSABLE.iter().position(|&k| k == kind).unwrap_or(1)
}

impl ModuleSpec for SurgeLfo {
    fn name(&self) -> &'static str {
        "modulators/surge xt/lfo"
    }

    fn short_name(&self) -> &'static str {
        "LFO"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |name: &'static str, chosen: usize, options: &'static [&'static str]| Setting {
            category: "",
            name,
            value: SettingValue::Choice { chosen, options },
        };
        let switch = |name: &'static str, on: bool| Setting { category: "", name, value: SettingValue::Switch(on) };
        let setup = self.setup;
        let mut settings = vec![
            choice("shape", Shape::ALL.iter().position(|&s| s == setup.shape).unwrap_or(0), SHAPES),
            choice(
                "deform type",
                match setup.deform {
                    DeformType::One => 0,
                    DeformType::Two => 1,
                    DeformType::Three => 2,
                },
                DEFORM_TYPES,
            ),
            choice(
                "trigger mode",
                match setup.trigmode {
                    TrigMode::Freerun => 0,
                    TrigMode::Keytrigger => 1,
                    TrigMode::Random => 2,
                },
                TRIGGER_MODES,
            ),
            switch("unipolar", setup.unipolar),
            switch("rate off", setup.rate_off),
            switch("envelope", !setup.envelope_off),
            switch("envelope releases", self.releases),
            switch("extra outputs scaled", setup.scaled_extras),
            switch("scene LFO", self.scene),
            choice("scene retrigger", usize::from(self.every_note), SCENE_RETRIGGERS),
            switch("block smoothing", self.smoothing),
        ];
        let whole = |name: &'static str, value: i64, least: i64, most: i64| Setting {
            category: "",
            name,
            value: SettingValue::Whole { value, least, most },
        };
        settings.push(whole("step loop start", i64::from(self.steps.loop_start) + 1, 1, STEPS as i64));
        settings.push(whole("step loop end", i64::from(self.steps.loop_end) + 1, 1, STEPS as i64));
        for k in 0..STEPS {
            settings.push(Setting {
                category: "steps",
                name: lasting(&format!("step {} trigger", k + 1)),
                value: SettingValue::Choice { chosen: self.trigger_choice(k), options: TRIGGERS },
            });
        }
        let m = &*self.mseg;
        let n = m.count() as i64;
        settings.push(whole("segments", n, 1, MOST_SEGMENTS as i64));
        settings.push(choice("MSEG edit mode", m.edit as usize, EDIT_MODES));
        settings.push(choice("MSEG loop mode", m.loop_mode as usize - 1, LOOP_MODES));
        settings.push(choice("MSEG endpoint", usize::from(m.endpoint == EndpointMode::Locked), ENDPOINTS));
        let loop_start = if m.loop_start == LOOP_POINT_UNSET { 0 } else { i64::from(m.loop_start) };
        let loop_end = if m.loop_end == LOOP_POINT_UNSET { n - 1 } else { i64::from(m.loop_end) };
        settings.push(whole("MSEG loop start point", loop_start + 1, 1, n + 1));
        settings.push(whole("MSEG loop end point", loop_end + 2, 1, n + 1));
        for (k, s) in m.segments.iter().enumerate() {
            let category = Self::segment_category(k);
            settings.push(Setting {
                category,
                name: Self::segment_part(k, "type"),
                value: SettingValue::Choice { chosen: segment_type_choice(s.kind), options: SEGMENT_TYPES },
            });
            settings.push(Setting {
                category,
                name: Self::segment_part(k, "deform"),
                value: SettingValue::Choice {
                    chosen: if !s.use_deform {
                        1
                    } else if s.invert_deform {
                        2
                    } else {
                        0
                    },
                    options: SEGMENT_DEFORMS,
                },
            });
            settings.push(Setting {
                category,
                name: Self::segment_part(k, "retrigger"),
                value: SettingValue::Choice {
                    chosen: match (s.retrigger_feg, s.retrigger_aeg) {
                        (false, false) => 0,
                        (true, false) => 1,
                        (false, true) => 2,
                        (true, true) => 3,
                    },
                    options: TRIGGERS,
                },
            });
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if !self.scene {
            unused.push("scene retrigger");
        }
        if self.setup.shape.deform_types() < 2 {
            unused.push("deform type");
        }
        if self.setup.envelope_off {
            unused.push("envelope releases");
        }
        if !self.uses_steps() {
            unused.extend(["step loop start", "step loop end"]);
            unused.extend((0..STEPS).map(|k| lasting(&format!("step {} trigger", k + 1))));
        }
        if !self.uses_mseg() {
            unused.extend([
                "segments",
                "MSEG edit mode",
                "MSEG loop mode",
                "MSEG endpoint",
                "MSEG loop start point",
                "MSEG loop end point",
            ]);
            for k in 0..self.mseg.count() {
                unused.extend(["type", "deform", "retrigger"].map(|part| Self::segment_part(k, part)));
            }
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let mut mseg = (*self.mseg).clone();
        let mut mseg_changed = false;
        match name {
            "shape" => changed.setup.shape = Shape::ALL[change.choice(SHAPES)?],
            "deform type" => {
                changed.setup.deform =
                    [DeformType::One, DeformType::Two, DeformType::Three][change.choice(DEFORM_TYPES)?]
            }
            "trigger mode" => {
                changed.setup.trigmode =
                    [TrigMode::Freerun, TrigMode::Keytrigger, TrigMode::Random][change.choice(TRIGGER_MODES)?]
            }
            "unipolar" => changed.setup.unipolar = change.switch()?,
            "rate off" => changed.setup.rate_off = change.switch()?,
            "envelope" => changed.setup.envelope_off = !change.switch()?,
            "envelope releases" => changed.releases = change.switch()?,
            "extra outputs scaled" => changed.setup.scaled_extras = change.switch()?,
            "scene LFO" => changed.scene = change.switch()?,
            "scene retrigger" => changed.every_note = change.choice(SCENE_RETRIGGERS)? == 1,
            "block smoothing" => changed.smoothing = change.switch()?,
            "step loop start" => changed.steps.loop_start = change.whole(1, STEPS as i64)? as i32 - 1,
            "step loop end" => changed.steps.loop_end = change.whole(1, STEPS as i64)? as i32 - 1,
            "segments" => {
                let count = change.whole(1, MOST_SEGMENTS as i64)? as usize;
                mseg = mseg.resized(count);
                mseg_changed = true;
            }
            "MSEG edit mode" => {
                mseg = mseg.with_edit_mode([EditMode::Envelope, EditMode::Lfo][change.choice(EDIT_MODES)?]);
                mseg_changed = true;
            }
            "MSEG loop mode" => {
                mseg.loop_mode = [LoopMode::OneShot, LoopMode::Loop, LoopMode::GatedLoop][change.choice(LOOP_MODES)?];
                mseg_changed = true;
            }
            "MSEG endpoint" => {
                mseg.endpoint = [EndpointMode::Free, EndpointMode::Locked][change.choice(ENDPOINTS)?];
                mseg_changed = true;
            }
            "MSEG loop start point" => {
                let n = mseg.count() as i64;
                mseg.loop_start = change.whole(1, n + 1)? as i32 - 1;
                mseg_changed = true;
            }
            "MSEG loop end point" => {
                let n = mseg.count() as i64;
                mseg.loop_end = change.whole(1, n + 1)? as i32 - 2;
                mseg_changed = true;
            }
            _ => {
                if let Some((k, part)) = Self::parse(name, "step") {
                    if k >= STEPS || part != "trigger" {
                        return Err(EditError::NoSuchSetting);
                    }
                    let bits = (1u64 << k) | (1u64 << (16 + k)) | (1u64 << (32 + k));
                    let mask = changed.steps.trigmask & !bits;
                    changed.steps.trigmask = mask
                        | match change.choice(TRIGGERS)? {
                            1 => 1 << (16 + k),
                            2 => 1 << (32 + k),
                            3 => 1 << k,
                            _ => 0,
                        };
                } else if let Some((k, part)) = Self::parse(name, "segment") {
                    let segment = mseg.segments.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                    match part {
                        "type" => segment.kind = SegmentType::CHOOSABLE[change.choice(SEGMENT_TYPES)?],
                        "deform" => {
                            let chosen = change.choice(SEGMENT_DEFORMS)?;
                            segment.use_deform = chosen != 1;
                            segment.invert_deform = chosen == 2;
                        }
                        "retrigger" => {
                            let chosen = change.choice(TRIGGERS)?;
                            segment.retrigger_feg = chosen & 1 != 0;
                            segment.retrigger_aeg = chosen & 2 != 0;
                        }
                        _ => return Err(EditError::NoSuchSetting),
                    }
                    mseg_changed = true;
                } else {
                    return Err(EditError::NoSuchSetting);
                }
            }
        }
        if mseg_changed {
            mseg.rebuild_cache();
            changed.mseg = Arc::new(mseg);
        }
        Ok(Arc::new(changed))
    }

    /// The edit mode rescales the durations from where they rest in the patch, as Surge's does.
    fn with_setting_moving(
        &self,
        name: &str,
        change: &SettingChange,
        rests: &[f32],
    ) -> Option<Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError>> {
        if name != "MSEG edit mode" {
            return None;
        }
        let resting = self.at(rests);
        Some(resting.with_setting(name, change).map(|changed| (changed, self.moved(Some))))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let mut changed = self.at(rests);
        let mut mseg = (*changed.mseg).clone();
        let n = mseg.count();
        let moved = match change {
            Reshape::Split(k) => {
                if k >= n {
                    return Err(EditError::NoSuchPoint);
                }
                if n >= MOST_SEGMENTS {
                    return Err(EditError::MostPoints);
                }
                mseg.split(k);
                self.moved(|j| Some(if j > k { j + 1 } else { j }))
            }
            Reshape::Remove(k) => {
                if k >= n {
                    return Err(EditError::NoSuchPoint);
                }
                if n <= 1 {
                    return Err(EditError::OutOfRange);
                }
                mseg.remove(k);
                self.moved(|j| (j != k).then(|| if j > k { j - 1 } else { j }))
            }
            Reshape::SplitAcross(_) | Reshape::RemoveAcross(_) => return Err(EditError::NoPoints),
        };
        changed.mseg = Arc::new(mseg);
        Ok((Arc::new(changed), moved))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        let shape = self.setup.shape;
        let waves = !matches!(shape, Shape::Formula);
        let envelope = !self.setup.envelope_off;
        let seconds = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .range(0.0, FOREVER)
                .depth(0.0, 0.5)
                .nudged_by(0.01)
                .used(envelope && waves)
        };
        let stepped = shape == Shape::StepSequencer;
        let phase_used = !stepped || self.setup.rate_off;
        let mut inputs = vec![
            Input::parameter("rate", c.rate, Combines::Multiplies)
                .unit("Hz")
                .range(1.0 / 128.0, 512.0)
                .used(!self.setup.rate_off && shape != Shape::Envelope),
            Input::parameter("phase", c.phase, Combines::Adds)
                .range(0.0, 1.0)
                .used(phase_used && shape != Shape::Envelope),
            Input::parameter("shuffle", c.shuffle, Combines::Adds).range(-1.0, 1.0).used(stepped),
            Input::parameter("amplitude", c.amplitude, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("deform", c.deform, Combines::Adds).range(-1.0, 1.0).used(waves),
            seconds("delay", c.delay),
            seconds("attack", c.attack),
            seconds("hold", c.hold),
            seconds("decay", c.decay),
            Input::parameter("sustain", c.sustain, Combines::Adds).range(0.0, 1.0).used(envelope && waves),
            seconds("release", c.release).used(envelope && waves && self.releases),
        ];
        for k in 0..STEPS {
            inputs.push(
                Input::parameter(Self::step_name(k), self.steps.steps[k], Combines::Adds)
                    .range(-1.0, 1.0)
                    .nudged_by(0.05)
                    .in_category("steps")
                    .used(stepped),
            );
        }
        let m = &*self.mseg;
        let mseg = self.uses_mseg();
        let n = m.count();
        inputs.push(
            Input::parameter("end level", m.segments[n - 1].nv1, Combines::Adds)
                .range(-1.0, 1.0)
                .nudged_by(0.05)
                .used(mseg && m.endpoint == EndpointMode::Free),
        );
        for (k, s) in m.segments.iter().enumerate() {
            let category = Self::segment_category(k);
            inputs.extend([
                Input::parameter(Self::segment_part(k, "level"), s.v0, Combines::Adds)
                    .range(-1.0, 1.0)
                    .nudged_by(0.05)
                    .in_category(category)
                    .used(mseg),
                Input::parameter(Self::segment_part(k, "duration"), s.duration, Combines::Adds)
                    .unit("cycles")
                    .range(0.0, 16.0)
                    .depth(0.0, 0.25)
                    .nudged_by(0.0625)
                    .in_category(category)
                    .used(mseg),
                Input::parameter(Self::segment_part(k, "control"), s.cpv, Combines::Adds)
                    .range(-1.0, 1.0)
                    .nudged_by(0.05)
                    .in_category(category)
                    .used(mseg && s.kind.uses_control_value()),
                Input::parameter(Self::segment_part(k, "control time"), s.cpduration, Combines::Adds)
                    .range(0.0, 1.0)
                    .nudged_by(0.05)
                    .in_category(category)
                    .used(mseg && s.kind.uses_control_time()),
            ]);
        }
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        let low = if self.setup.unipolar { 0.0 } else { -1.0 };
        vec![
            Output::mono("LFO", low, 1.0).sound(),
            Output::mono("raw wave", low, 1.0).sound(),
            Output::mono("envelope", 0.0, 1.0).sound(),
            Output::mono("filter EG trigger", 0.0, 1.0).sound(),
            Output::mono("amp EG trigger", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        if self.scene { Voicing::Global } else { Voicing::PerVoice }
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let n = self.mseg.count();
        size_of::<LfoModule>()
            + voices * size_of::<LfoState>()
            + voices * n * (size_of::<Segment>() + 2 * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup;
        let voices = numbering.count;
        let mut states = Vec::with_capacity(voices);
        for voice in 0..voices {
            states.push(LfoState {
                lfo: Lfo::new(setup, config.sample_rate, 0x5_06E_1F0 + voice as u64),
                mseg: (*self.mseg).clone(),
                steps: self.steps,
                lines: [Lipol::default(); 3],
                held: [0.0; 3],
                triggers: [0.0; 2],
                countdown: 0,
                k: 0,
                pending: false,
                gate_was: false,
            });
        }
        Box::new(LfoModule {
            states,
            scene: self.scene,
            every_note: self.every_note,
            smoothing: self.smoothing,
            releases: self.releases,
            sample_rate: config.sample_rate,
        })
    }
}

/// One voice's LFO, or the scene's.
struct LfoState {
    lfo: Lfo,
    /// Its MSEG and step sequence as the inputs have them, read once a block.
    mseg: Mseg,
    steps: StepSequence,
    /// The LFO, raw wave, and envelope outputs across the block, or held.
    lines: [Lipol; 3],
    held: [f32; 3],
    triggers: [f32; 2],
    /// Samples to the next block, and the sample within the block.
    countdown: usize,
    k: usize,
    /// A note has begun it, to be attacked at the next block.
    pending: bool,
    gate_was: bool,
}

struct LfoModule {
    states: Vec<LfoState>,
    scene: bool,
    every_note: bool,
    smoothing: bool,
    releases: bool,
    sample_rate: f64,
}

impl LfoModule {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type L = SurgeLfo;
        let read = |port: usize| inputs.mono(port)[at];
        Controls {
            rate: read(L::RATE),
            phase: read(L::PHASE),
            shuffle: read(L::SHUFFLE),
            amplitude: read(L::AMPLITUDE),
            deform: read(L::DEFORM),
            delay: read(L::DELAY),
            attack: read(L::ATTACK),
            hold: read(L::HOLD),
            decay: read(L::DECAY),
            sustain: read(L::SUSTAIN),
            release: if self.releases { read(L::RELEASE).min(FOREVER * 0.999_99) } else { FOREVER },
        }
        .finite()
    }
}

/// The step values and MSEG segments as the inputs have them at `at`; the MSEG's cache rebuilt
/// where any moved.
fn read_data(state: &mut LfoState, inputs: &VoiceInputs<'_>, at: usize, shape: Shape) {
    let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
    match shape {
        Shape::StepSequencer => {
            for k in 0..STEPS {
                let v = inputs.mono(SurgeLfo::step(k))[at];
                state.steps.steps[k] = finite(v, 0.0);
            }
        }
        Shape::Mseg => {
            let mut moved = false;
            let mseg = &mut state.mseg;
            let n = mseg.count();
            for k in 0..n {
                let s = &mut mseg.segments[k];
                let read = |port: usize, was: f32| finite(inputs.mono(port)[at], was);
                let (v0, duration, cpv, cpduration) = (
                    read(SurgeLfo::level(k), s.v0),
                    read(SurgeLfo::duration(k), s.duration).max(0.0),
                    read(SurgeLfo::control(k), s.cpv).clamp(-1.0, 1.0),
                    read(SurgeLfo::control_time(k), s.cpduration).clamp(0.0, 1.0),
                );
                if (v0, duration, cpv, cpduration) != (s.v0, s.duration, s.cpv, s.cpduration) {
                    (s.v0, s.duration, s.cpv, s.cpduration) = (v0, duration, cpv, cpduration);
                    moved = true;
                }
            }
            if mseg.endpoint == EndpointMode::Free {
                let end = finite(inputs.mono(SurgeLfo::END_LEVEL)[at], mseg.segments[n - 1].nv1);
                if end != mseg.segments[n - 1].nv1 {
                    mseg.segments[n - 1].nv1 = end;
                    moved = true;
                }
            }
            if moved {
                mseg.rebuild_cache();
            }
        }
        _ => {}
    }
}

impl Module for LfoModule {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (transport, now) = voices.transport();
        let pace = if transport.pace > 0.0 { f64::from(transport.pace) } else { 1.0 };
        let span = inputs.span();
        for &voice in voices.sounding() {
            let note = voices.note(voice);
            let inputs = inputs.voice(voice);
            let mut values = [[0.0f32; CHUNK]; 5];
            for at in 0..span {
                if self.states[voice].countdown == 0 {
                    let c = self.controls(&inputs, at);
                    let scene = self.scene;
                    let seconds = transport.beats_at(now + at as u64, self.sample_rate) * 0.5 / pace;
                    let state = &mut self.states[voice];
                    state.countdown = BLOCK;
                    state.k = 0;
                    let shape = state.lfo.setup().shape;
                    read_data(state, &inputs, at, shape);
                    if state.pending {
                        state.pending = false;
                        if !scene {
                            state.lfo.assign();
                            state.lines = [Lipol::default(); 3];
                        }
                        state.lfo.attack(&c, &state.steps, &state.mseg, seconds);
                        if !scene {
                            // Surge's voice works its LFOs out once as it is made, which its
                            // destinations take at once.
                            let first = state.lfo.process_block(&c, &state.steps, &state.mseg);
                            for (line, value) in state.lines.iter_mut().zip([first.lfo, first.raw, first.envelope]) {
                                line.set_target(value);
                            }
                        }
                        state.gate_was = true;
                    }
                    if state.gate_was && !note.gate {
                        state.lfo.release(&c);
                    }
                    state.gate_was = note.gate;
                    let block = state.lfo.process_block(&c, &state.steps, &state.mseg);
                    let values3 = [block.lfo, block.raw, block.envelope];
                    for (line, value) in state.lines.iter_mut().zip(values3) {
                        line.set_target(value);
                    }
                    state.held = values3;
                    state.triggers =
                        [f32::from(u8::from(block.retrigger_feg)), f32::from(u8::from(block.retrigger_aeg))];
                }
                let state = &mut self.states[voice];
                for o in 0..3 {
                    values[o][at] = if self.smoothing { state.lines[o].at(state.k, BLOCK) } else { state.held[o] };
                }
                values[3][at] = state.triggers[0];
                values[4][at] = state.triggers[1];
                state.k += 1;
                state.countdown -= 1;
            }
            let mut outputs = outputs.voice(voice);
            for (port, samples) in values.iter().enumerate() {
                outputs.mono(port).copy_from_slice(&samples[..span]);
            }
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        if self.scene {
            if first || self.every_note {
                self.states[0].pending = true;
            }
        } else {
            let state = &mut self.states[voice];
            state.pending = true;
            // A voice's blocks are counted from its note.
            state.countdown = 0;
        }
    }

    fn forget(&mut self) {
        for state in &mut self.states {
            state.lfo.assign();
            state.lines = [Lipol::default(); 3];
            state.held = [0.0; 3];
            state.triggers = [0.0; 2];
            state.pending = false;
            state.gate_was = false;
        }
    }
}
