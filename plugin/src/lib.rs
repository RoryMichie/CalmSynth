//! The plugin: the engine, as a CLAP instrument a host loads.
//!
//! It starts from one patch, made here, with four of its macros shown to the host as parameters,
//! and a controller connected over its socket may change it; nothing is saved yet.
//!
//! Three threads touch it. The host's main thread initializes it; the audio thread processes; and
//! the link, a thread of the plugin's own, talks to the controller. The patch and its planner,
//! the editing side, are behind a lock that the main thread and the link take and the audio
//! thread never does; new plans reach the audio thread through a lock-free queue, and old ones go
//! back through another to be dropped off it.

use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use calmsynth_engine::{Engine, EngineConfig, Event, Handover, MACROS, Planner, Played};
use nih_plug::prelude::*;

mod editing;
mod link;
mod patch;

use editing::Editing;
use link::Shared;

/// How many plans may wait to reach the audio thread, and to come back from it.
const PLANS_IN_FLIGHT: usize = 64;

/// The macros the host sees, each from 0 to 1.
#[derive(Params)]
struct Macros {
    #[id = "macro1"]
    frame: FloatParam,
    #[id = "macro2"]
    detune: FloatParam,
    #[id = "macro3"]
    warp: FloatParam,
    #[id = "macro4"]
    spectral: FloatParam,
}

impl Macros {
    fn new() -> Self {
        let knob = |name: &str, default: f32| {
            FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_step_size(0.001)
        };
        Self {
            frame: knob("Frame", 0.5),
            detune: knob("Detune", 0.3),
            warp: knob("Warp", 0.5),
            spectral: knob("Spectral warp", 1.0),
        }
    }

    /// Each parameter's value, in the order of the macros they set.
    fn values(&self) -> [f32; 4] {
        [
            self.frame.value(),
            self.detune.value(),
            self.warp.value(),
            self.spectral.value(),
        ]
    }
}

pub struct CalmSynth {
    macros: Arc<Macros>,
    engine: Engine,
    /// What was played in the block being made, gathered before it is made. Its room is made
    /// when the plugin is, and it never grows on the audio thread.
    played: Vec<Event>,
    /// What each macro was last set to, so that only changes are sent.
    sent: [f32; MACROS],
    /// New plans from the editing side, and old ones back to it.
    plans: Option<rtrb::Consumer<Box<Handover>>>,
    finished: Option<rtrb::Producer<Box<Handover>>>,
    shared: Arc<Shared>,
    link: Option<std::thread::JoinHandle<()>>,
}

/// How many events a block can carry; any beyond are dropped.
const MOST_EVENTS: usize = 1024;

impl Default for CalmSynth {
    fn default() -> Self {
        Self {
            macros: Arc::new(Macros::new()),
            engine: Engine::new(),
            played: Vec::with_capacity(MOST_EVENTS),
            sent: [f32::NAN; MACROS],
            plans: None,
            finished: None,
            shared: Arc::new(Shared {
                editing: Mutex::new(None),
                stopping: AtomicBool::new(false),
                instance: instance_name(),
            }),
            link: None,
        }
    }
}

impl Drop for CalmSynth {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Relaxed);
        if let Some(link) = self.link.take() {
            let _ = link.join();
        }
    }
}

/// A name for this instance that no other running at the same time will have.
fn instance_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64);
    let place = &nanos as *const u64 as u64;
    format!("{:016x}", nanos ^ place.rotate_left(32))
}

impl Plugin for CalmSynth {
    const NAME: &'static str = "CalmSynth";
    const VENDOR: &'static str = "CalmComputers";
    const URL: &'static str = "https://rmichie.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.macros.clone()
    }

    /// Builds the patch for the host's rate, off the audio thread.
    fn initialize(
        &mut self,
        _layout: &AudioIOLayout,
        buffer: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        let config = EngineConfig {
            sample_rate: f64::from(buffer.sample_rate),
        };
        log(&format!(
            "initialized at {} Hz, blocks of up to {} samples",
            buffer.sample_rate, buffer.max_buffer_size
        ));
        let mut editing = self.shared.editing.lock().expect("never poisoned");
        // The patch outlives a change of rate; the planner and the plans in flight do not.
        let (document, revision) = match editing.take() {
            Some(before) => (before.document, before.revision + 1),
            None => (patch::patch(), 0),
        };
        let mut planner = Planner::new(config);
        let mut engine = Engine::new();
        engine.install(planner.plan(&document));
        context.set_latency_samples(engine.latency() as u32);
        let (to_audio, plans) = rtrb::RingBuffer::new(PLANS_IN_FLIGHT);
        let (finished, returned) = rtrb::RingBuffer::new(PLANS_IN_FLIGHT);
        *editing = Some(Editing {
            document,
            planner,
            revision,
            to_audio,
            returned,
        });
        drop(editing);
        self.engine = engine;
        self.plans = Some(plans);
        self.finished = Some(finished);
        self.sent = [f32::NAN; MACROS];
        if self.link.is_none() {
            let shared = Arc::clone(&self.shared);
            if let Some(path) = calmsynth_protocol::socket_path() {
                self.link = std::thread::Builder::new()
                    .name("CalmSynth link".into())
                    .spawn(move || link::run(shared, path))
                    .ok();
            }
        }
        true
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let _flushed = FlushDenormals::new();
        // Plans the editing side has made, taken up in order; what each replaces goes back.
        if let (Some(plans), Some(finished)) = (self.plans.as_mut(), self.finished.as_mut()) {
            while let Ok(plan) = plans.pop() {
                if let Some(before) = self.engine.install(plan) {
                    if let Err(rtrb::PushError::Full(before)) = finished.push(before) {
                        // Only if the editing side has stopped emptying the queue; kept rather
                        // than freed here.
                        std::mem::forget(before);
                    }
                }
            }
        }
        self.played.clear();
        // The macros first, at the block's start, where they have changed.
        for (index, value) in self.macros.values().into_iter().enumerate() {
            if value.to_bits() != self.sent[index].to_bits() {
                self.sent[index] = value;
                self.played.push(Event {
                    at: 0,
                    played: Played::Macro { index, value },
                });
            }
        }
        let block = buffer.samples();
        while let Some(event) = context.next_event() {
            let played = match event {
                NoteEvent::NoteOn { note, velocity, .. } => Played::Pressed {
                    key: note,
                    velocity,
                },
                NoteEvent::NoteOff { note, .. } => Played::Released { key: note },
                _ => continue,
            };
            let at = (event.timing() as usize).min(block.saturating_sub(1));
            if self.played.len() < MOST_EVENTS {
                self.played.push(Event { at, played });
            }
        }
        let channels = buffer.as_slice();
        let (left, rest) = channels.split_at_mut(1);
        let (left, right) = (&mut *left[0], &mut *rest[0]);
        self.engine.process(&self.played, left, right);
        // A sample that is not a number, or infinite, is silence, for the host's sake.
        for sample in left.iter_mut().chain(right.iter_mut()) {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for CalmSynth {
    const CLAP_ID: &'static str = "com.calmcomputers.calmsynth";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A screen-reader-first modular synthesizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

nih_export_clap!(CalmSynth);

/// Appends a line to CalmSynth's log, in the user's local application data. Never called on the
/// audio thread.
pub(crate) fn log(line: &str) {
    use std::io::Write;
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let folder = std::path::Path::new(&base).join("CalmSynth");
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("log.txt"))
    {
        let _ = writeln!(file, "{seconds} {line}");
    }
}

/// While it lives, numbers too small to be normal are taken as nothing, so that a sound dying
/// away cannot slow the processor down; what was set before is put back when it goes.
struct FlushDenormals {
    #[cfg(target_arch = "x86_64")]
    before: u32,
}

impl FlushDenormals {
    fn new() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            // Flush to zero is bit 15 of the control register, denormals are zero bit 6.
            #[allow(deprecated)]
            // SAFETY: reading and setting the SSE control register touches nothing else.
            let before = unsafe { std::arch::x86_64::_mm_getcsr() };
            #[allow(deprecated)]
            // SAFETY: as above; only the two flush bits are added.
            unsafe {
                std::arch::x86_64::_mm_setcsr(before | 0x8040)
            };
            Self { before }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Drop for FlushDenormals {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        #[allow(deprecated)]
        // SAFETY: puts back what was read in `new`.
        unsafe {
            std::arch::x86_64::_mm_setcsr(self.before)
        };
    }
}
