//! Keys played on a patch at their times, for as long as the patch sounds: what the command line
//! renders, and what an instance renders to a file.

use std::collections::HashMap;

use calmsynth_engine::{Document, Engine, EngineConfig, Event, MACROS, Planner, Played, Reading, TapVoice, Tapped};

/// A key going down or up, at a time in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timed {
    pub seconds: f64,
    pub played: Played,
}

/// How long to go on after the last thing played.
#[derive(Clone, Copy, Debug)]
pub enum Tail {
    Seconds(f64),
    /// Until half a second below -100 dB, or the most given.
    UntilSilent {
        most: f64,
    },
}

pub struct Rendered {
    pub rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    /// How many samples late the engine is, which have been taken off the start, as a host
    /// compensating for it would.
    pub latency: usize,
    pub readings: Vec<Reading>,
    /// What the taps heard, in the order each trace began.
    pub traces: Vec<Trace>,
}

/// What a tap heard: for a per-voice module, over one note, from the span its voice began to
/// sound in until it stopped; for a global module, over the whole rendering.
pub struct Trace {
    /// Which of the taps asked for.
    pub tap: usize,
    /// The note, for a per-voice module.
    pub voice: Option<TapVoice>,
    /// The sample of the rendering it begins at, the latency taken off as from the sound, so
    /// that it lines up with the sound; before the sound's first sample where that is less than
    /// the latency.
    pub start: i64,
    /// Its first two channels, alike for a port of one channel.
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

/// The number a patch whose notes' random values are seeded by time draws from in a rendering:
/// 0, so that a rendering is the same every time, unless the command line is given another.
static TIME_SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Sets what a rendering's notes seeded by time draw from (`--seed`).
pub fn set_time_seed(seed: u64) {
    TIME_SEED.store(seed, std::sync::atomic::Ordering::Relaxed);
}

/// Whether a rendering goes without the engine's safety limiter, which is on unless the command
/// line says otherwise (`--no-limiter`).
static NO_LIMITER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets whether a rendering goes without the safety limiter (`--no-limiter`): for measuring a
/// patch's own sound, over full scale as it may be, against another synth's that is not limited.
pub fn set_no_limiter(off: bool) {
    NO_LIMITER.store(off, std::sync::atomic::Ordering::Relaxed);
}

/// As [`render`], without the safety limiter whatever the command line says: the patch's own
/// sound, over full scale as it may be, for a fit that must hear how loud it really is.
pub fn render_unlimited(
    document: &Document,
    rate: u32,
    played: &[Timed],
    macros: &[(usize, f32)],
    tail: Tail,
    taps: &[Tapped],
) -> Result<Rendered, String> {
    render_inner(document, rate, played, macros, tail, taps, &[], false)
}

/// Plays `played` on the patch at `rate` samples a second, with each macro given set from the
/// start, macros numbered from 1, listening to each of `taps` throughout.
pub fn render(
    document: &Document,
    rate: u32,
    played: &[Timed],
    macros: &[(usize, f32)],
    tail: Tail,
    taps: &[Tapped],
) -> Result<Rendered, String> {
    render_with_input(document, rate, played, macros, tail, taps, &[])
}

/// As [`render`], with what the host sends in, each channel's samples from the start, in the
/// order of [`HOST_INPUT_CHANNELS`](calmsynth_engine::HOST_INPUT_CHANNELS): the rendering lasts
/// at least as long as the longest, and the tail is counted from its end as from the last note's.
pub fn render_with_input(
    document: &Document,
    rate: u32,
    played: &[Timed],
    macros: &[(usize, f32)],
    tail: Tail,
    taps: &[Tapped],
    input: &[Vec<f32>],
) -> Result<Rendered, String> {
    render_inner(document, rate, played, macros, tail, taps, input, !NO_LIMITER.load(std::sync::atomic::Ordering::Relaxed))
}

#[allow(clippy::too_many_arguments)]
fn render_inner(
    document: &Document,
    rate: u32,
    played: &[Timed],
    macros: &[(usize, f32)],
    tail: Tail,
    taps: &[Tapped],
    input: &[Vec<f32>],
    limited: bool,
) -> Result<Rendered, String> {
    const BLOCK: usize = 512;
    // As the plugin's audio thread has them: a board or a filter dying away is otherwise a
    // hundred times slower (docs/engine/performance.md, section 7).
    let _flushed = calmsynth_dsp::denormals::Flushed::new();
    let mut events: Vec<Event> = Vec::new();
    // Each macro is given as its module gives it out, -1 to 1 where its range says, and set
    // where the host would have it; one from -1 to 1 that is not given is at its middle, where
    // the patch is as designed.
    let bipolar = document.bipolar_macros();
    for &(number, value) in macros {
        if number == 0 || number > MACROS {
            return Err(format!("macros are numbered from 1 to {MACROS}"));
        }
        let host = if bipolar[number - 1] { (value + 1.0) / 2.0 } else { value };
        events.push(Event { at: 0, played: Played::Macro { index: number - 1, value: host.clamp(0.0, 1.0) } });
    }
    for index in (0..MACROS).filter(|&index| bipolar[index]) {
        if !macros.iter().any(|&(number, _)| number == index + 1) {
            events.push(Event { at: 0, played: Played::Macro { index, value: 0.5 } });
        }
    }
    let sample = |seconds: f64| (seconds * f64::from(rate)).round().max(0.0) as usize;
    let mut sorted = played.to_vec();
    sorted.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    events.extend(sorted.iter().map(|t| Event { at: sample(t.seconds), played: t.played }));
    let longest = input.iter().map(Vec::len).max().unwrap_or(0);
    let end = (events.last().map_or(0, |e| e.at) + 1).max(longest);

    let mut engine = Engine::new();
    // Rendered as the plugin plays it, never louder than full scale (docs/engine/safety.md),
    // unless the command line asks for the patch's own sound.
    engine.set_safety(limited);
    engine.set_time_seed(TIME_SEED.load(std::sync::atomic::Ordering::Relaxed));
    let mut planner = Planner::new(EngineConfig::at(f64::from(rate)));
    engine.install(planner.plan(document));
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut readings = Vec::new();
    let mut traces: Vec<Trace> = Vec::new();
    let mut trace_of: HashMap<(usize, Option<u64>), usize> = HashMap::new();
    let mut pending = events.into_iter().peekable();
    let mut block_events = Vec::new();
    let mut quiet = 0usize;
    let limit = match tail {
        Tail::Seconds(s) => end + sample(s),
        Tail::UntilSilent { most } => end + sample(most),
    };
    let quiet_enough = sample(0.5);
    let mut done = 0;
    while done < limit {
        let block = BLOCK.min(limit - done);
        block_events.clear();
        while let Some(event) = pending.next_if(|e| e.at < done + block) {
            block_events.push(Event { at: event.at - done, played: event.played });
        }
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        // What the host sends in over the block, silence past each channel's end.
        let mut sent = [[0.0f32; BLOCK]; calmsynth_engine::HOST_INPUT_CHANNELS];
        for (channel, samples) in input.iter().take(sent.len()).enumerate() {
            let from = samples.len().min(done);
            let to = samples.len().min(done + block);
            sent[channel][..to - from].copy_from_slice(&samples[from..to]);
        }
        let sent: Vec<&[f32]> = sent[..input.len().min(sent.len())].iter().map(|channel| &channel[..block]).collect();
        engine.process_tapped(&block_events, &sent, &mut l[..block], &mut r[..block], taps, &mut |heard| {
            let key = (heard.tap, heard.voice.map(|voice| voice.press));
            let index = *trace_of.entry(key).or_insert_with(|| {
                traces.push(Trace {
                    tap: heard.tap,
                    voice: heard.voice,
                    start: heard.at as i64,
                    left: Vec::new(),
                    right: Vec::new(),
                });
                traces.len() - 1
            });
            traces[index].left.extend_from_slice(heard.left);
            traces[index].right.extend_from_slice(heard.right);
        });
        left.extend_from_slice(&l[..block]);
        right.extend_from_slice(&r[..block]);
        readings.extend(engine.take_readings().0);
        crate::renew_unsound(&mut engine, &mut planner, document);
        done += block;
        if let Tail::UntilSilent { .. } = tail {
            for (l, r) in l[..block].iter().zip(&r[..block]) {
                if l.abs() < 1e-5 && r.abs() < 1e-5 {
                    quiet += 1;
                } else {
                    quiet = 0;
                }
            }
            if done >= end && quiet >= quiet_enough {
                // Keep a little of the silence, so an ending is heard as one, and all of it
                // up to the last event: a phrase that ends in a rest is played to its end.
                let keep = (done - quiet + sample(0.1).min(quiet)).max(end).min(left.len());
                left.truncate(keep);
                right.truncate(keep);
                break;
            }
        }
    }
    // Late as a host would hear it after compensating: from the first sample that is on time.
    let latency = engine.latency();
    left.drain(..latency.min(left.len()));
    right.drain(..latency.min(right.len()));
    for trace in &mut traces {
        trace.start -= latency as i64;
        // Nothing past the end of the sound, where its silence was cut.
        let most = usize::try_from(left.len() as i64 - trace.start).unwrap_or(0);
        trace.left.truncate(most);
        trace.right.truncate(most);
    }
    Ok(Rendered { rate, left, right, latency, readings, traces })
}

/// How long a key is held to be rendered, at most, in seconds.
pub const MOST_HELD: f64 = 600.0;

/// How long a rendering goes on after its key is let go, at most, in seconds, where the patch
/// has not fallen silent before.
pub const MOST_TAIL: f64 = 30.0;

/// One key held for `seconds` and let go, and the patch played until it is silent, or for
/// [`MOST_TAIL`] seconds more, at `tempo` beats a minute.
pub fn held(
    document: &Document,
    rate: u32,
    macros: &[(usize, f32)],
    tempo: f32,
    key: u8,
    velocity: f32,
    seconds: f64,
) -> Result<Rendered, String> {
    if key > 127 {
        return Err("keys are numbered from 0 to 127".into());
    }
    if !(seconds > 0.0 && seconds <= MOST_HELD) {
        return Err(format!("a key is held for more than 0 and at most {MOST_HELD} seconds"));
    }
    if rate == 0 {
        return Err("the patch is played nowhere yet".into());
    }
    let played = [
        Timed { seconds: 0.0, played: Played::Tempo { bpm: tempo } },
        Timed { seconds: 0.0, played: Played::Pressed { key, velocity: velocity.clamp(0.0, 1.0) } },
        Timed { seconds, played: Played::Released { key } },
    ];
    // Macros beyond those there are were never the patch's to hear.
    let macros: Vec<(usize, f32)> =
        macros.iter().copied().filter(|(number, _)| (1..=MACROS).contains(number)).collect();
    render(document, rate, &played, &macros, Tail::UntilSilent { most: MOST_TAIL }, &[])
}

/// As [`held`], written to a WAV file of two channels of 32-bit floats.
pub fn held_to_file(
    document: &Document,
    rate: u32,
    macros: &[(usize, f32)],
    tempo: f32,
    key: u8,
    velocity: f32,
    seconds: f64,
    path: &std::path::Path,
) -> Result<(), String> {
    let rendered = held(document, rate, macros, tempo, key, velocity, seconds)?;
    crate::wav::write(path, rendered.rate, &rendered.left, &rendered.right)
        .map_err(|error| format!("could not write the file: {error}"))
}

/// One key held for `seconds` and let go, as [`held`], given to `each` a block at a time as it
/// is made, for a preview heard while the rest is still being played: until the patch has been
/// silent half a second, or for `most_tail` seconds after the key, the last twentieth of a
/// second of that faded out. `host_macros` are each a macro's number from 1 and where the host
/// has it, from 0 to 1, as a patch file keeps them. The samples the patch is late by are left
/// out. `each` says whether to go on; where it says not, the playing stops there.
pub fn held_streamed(
    document: &Document,
    rate: u32,
    host_macros: &[(usize, f32)],
    tempo: f32,
    key: u8,
    velocity: f32,
    seconds: f64,
    most_tail: f64,
    each: &mut dyn FnMut(&[f32], &[f32]) -> bool,
) -> Result<(), String> {
    const BLOCK: usize = 256;
    if key > 127 {
        return Err("keys are numbered from 0 to 127".into());
    }
    if rate == 0 {
        return Err("the patch is played nowhere yet".into());
    }
    let _flushed = calmsynth_dsp::denormals::Flushed::new();
    let sample = |seconds: f64| (seconds * f64::from(rate)).round().max(0.0) as usize;
    let bipolar = document.bipolar_macros();
    let mut events: Vec<Event> = Vec::new();
    for &(number, value) in host_macros.iter().filter(|(number, _)| (1..=MACROS).contains(number)) {
        events.push(Event { at: 0, played: Played::Macro { index: number - 1, value: value.clamp(0.0, 1.0) } });
    }
    for index in (0..MACROS).filter(|&index| bipolar[index]) {
        if !host_macros.iter().any(|&(number, _)| number == index + 1) {
            events.push(Event { at: 0, played: Played::Macro { index, value: 0.5 } });
        }
    }
    events.push(Event { at: 0, played: Played::Tempo { bpm: tempo } });
    events.push(Event { at: 0, played: Played::Pressed { key, velocity: velocity.clamp(0.0, 1.0) } });
    let end = sample(seconds).max(1);
    events.push(Event { at: end, played: Played::Released { key } });

    let mut engine = Engine::new();
    engine.set_safety(true);
    let mut planner = Planner::new(EngineConfig::at(f64::from(rate)));
    engine.install(planner.plan(document));
    // What the patch is late by is played and left out, so the limit is counted past it.
    let mut late = engine.latency();
    let limit = end + sample(most_tail) + late;
    let fade = sample(0.05).max(1);
    let quiet_enough = sample(0.5);
    let mut quiet = 0usize;
    let mut pending = events.into_iter().peekable();
    let mut block_events = Vec::new();
    let mut done = 0;
    while done < limit {
        let block = BLOCK.min(limit - done);
        block_events.clear();
        while let Some(event) = pending.next_if(|e| e.at < done + block) {
            block_events.push(Event { at: event.at - done, played: event.played });
        }
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        engine.process(&block_events, &mut l[..block], &mut r[..block]);
        let _ = engine.take_readings();
        crate::renew_unsound(&mut engine, &mut planner, document);
        for (at, (l, r)) in l[..block].iter_mut().zip(r[..block].iter_mut()).enumerate() {
            let left = limit - (done + at);
            if left <= fade {
                let gain = left as f32 / fade as f32;
                *l *= gain;
                *r *= gain;
            }
            if l.abs() < 1e-5 && r.abs() < 1e-5 {
                quiet += 1;
            } else {
                quiet = 0;
            }
        }
        done += block;
        let skip = late.min(block);
        late -= skip;
        if skip < block && !each(&l[skip..block], &r[skip..block]) {
            return Ok(());
        }
        if done > end && quiet >= quiet_enough {
            break;
        }
    }
    Ok(())
}
