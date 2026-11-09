//! Changes to a wavetable oscillator's table, and reading one for an editor: the protocol's
//! table commands carried out with calmsynth-wavetables, on the table the module has.
//!
//! The protocol numbers frames and harmonics from 1, as a formula does and a player counts.

use std::sync::Arc;

use calmsynth_dsp::files::MOST_FRAMES;
use calmsynth_dsp::pitch::frequency_of_key;
use calmsynth_dsp::wavetable::{FRAME, MOST_HARMONICS, Wavetable};
use calmsynth_engine::settings::{SettingChange, SettingValue, TableReads};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, MACROS, ModuleId, Planner, Played, SYNC_TEMPO};
use calmsynth_protocol::{self as protocol, TableAbout, TableEdit};
use calmsynth_wavetables::sound::{every_period, find_period, frames_from_sound, frames_in_order};
use calmsynth_wavetables::{About, Formula, SILENT, Table};

/// Where a patch is played, for what an edit must play it to make: resampling.
#[derive(Clone, Debug, PartialEq)]
pub struct Surroundings {
    /// Samples a second.
    pub sample_rate: f64,
    /// Every macro not at 0, numbered from 1, and where it is.
    pub macros: Vec<(usize, f32)>,
    /// The host's tempo, in beats a minute, which modules with tempo sync follow.
    pub tempo: f32,
}

impl Default for Surroundings {
    /// 48 kHz, with every macro at 0, at 120 beats a minute: a patch in a file.
    fn default() -> Self {
        Self { sample_rate: 48_000.0, macros: Vec::new(), tempo: SYNC_TEMPO as f32 }
    }
}

/// The table a module plays, and what it is called; or why it has none.
pub fn table_of(document: &Document, module: ModuleId) -> Result<(Arc<Wavetable>, String), String> {
    let spec = document.module(module).ok_or_else(|| calmsynth_engine::EditError::NoSuchModule.to_string())?;
    let table = spec.tables().into_iter().next().map(|(_, table)| table).ok_or("that module has no wavetable")?;
    let name = spec
        .settings()
        .into_iter()
        .find_map(|setting| match setting.value {
            SettingValue::Table { name } => Some(name),
            _ => None,
        })
        .unwrap_or_else(|| "wavetable".to_string());
    Ok((table, name))
}

/// Gives a module a table, called `name`.
pub fn set_table(document: &mut Document, module: ModuleId, table: Arc<Wavetable>, name: String) -> Result<(), String> {
    super::change_setting(document, module, "table", &SettingChange::Table(table, name)).map(drop)
}

/// Whether an edit takes long enough that a plugin does it away from its lock: one that plays
/// the patch, or reads a file.
pub fn is_slow(edit: &TableEdit) -> bool {
    matches!(
        edit,
        TableEdit::Resample { .. }
            | TableEdit::Slice { .. }
            | TableEdit::Import { .. }
            | TableEdit::Formula { with: Some(protocol::SecondTable::File { .. }), .. }
    )
}

/// The second table a formula reads: another module's, as it is now, or a WAV file's, read as a
/// wavetable oscillator reads one.
fn second_table(document: &Document, second: &protocol::SecondTable) -> Result<Table, String> {
    match second {
        protocol::SecondTable::Module { module } => {
            let (table, _) =
                table_of(document, ModuleId::from_number(*module)).map_err(|why| format!("the second table: {why}"))?;
            Ok(Table::from_wavetable(&table))
        }
        protocol::SecondTable::File { path } => {
            let bytes = std::fs::read(path).map_err(|error| format!("could not read the second table: {error}"))?;
            let table =
                Wavetable::from_file_bytes(&bytes, None).map_err(|error| format!("the second table: {error}"))?;
            Ok(Table::from_wavetable(&table))
        }
    }
}

/// A frame's or a harmonic's place from its number, which counts from 1.
fn place(number: u32, what: &str) -> Result<usize, String> {
    number.checked_sub(1).map(|place| place as usize).ok_or_else(|| format!("{what} are numbered from 1"))
}

/// The table an edit makes of the one the module has, and its name; nothing is changed. Undo
/// is not done here: it is the plugin's, which keeps what the table was.
pub fn made_table(
    document: &Document,
    module: ModuleId,
    edit: &TableEdit,
    surroundings: &Surroundings,
) -> Result<(Arc<Wavetable>, String), String> {
    let (current, name) = table_of(document, module)?;
    // A name alone: the table itself is the one the module has, not a copy read from it.
    if let TableEdit::Rename { name } = edit {
        let name = name.trim();
        if name.is_empty() {
            return Err("a name has something in it".into());
        }
        return Ok((current, name.to_string()));
    }
    let words = |error: calmsynth_wavetables::TableError| error.0;
    let read = |text: &str, about| Formula::parse(text, about).map_err(|error| error.0);
    let mut table = Table::from_wavetable(&current);
    let mut name = name;
    match edit {
        TableEdit::Formula { about, first, last, formula, phase, with } => {
            let (first, last) = (place(*first, "frames")?, place(*last, "frames")?);
            let second = with.as_ref().map(|with| second_table(document, with)).transpose()?;
            match about {
                TableAbout::Wave => {
                    if phase.is_some() {
                        return Err("a wave formula has no phase formula beside it".into());
                    }
                    table
                        .wave_formula_with(first, last, &read(formula, About::Wave)?, second.as_ref())
                        .map_err(words)?;
                }
                TableAbout::Harmonics => {
                    let amplitude = read(formula, About::Harmonics)?;
                    let phase = phase
                        .as_deref()
                        .map(|phase| {
                            read(phase, About::Harmonics).map_err(|error| format!("in the phase formula, {error}"))
                        })
                        .transpose()?;
                    table
                        .harmonic_formula_with(first, last, &amplitude, phase.as_ref(), second.as_ref())
                        .map_err(words)?;
                }
            }
        }
        TableEdit::Harmonic { frame, harmonic, amplitude, phase } => {
            let frame = place(*frame, "frames")?;
            if frame >= table.frames() {
                return Err(has_frames(&table));
            }
            if !(1..=MOST_HARMONICS as u32).contains(harmonic) {
                return Err(format!("harmonics are numbered from 1 to {MOST_HARMONICS}"));
            }
            if !amplitude.is_finite() || !phase.is_finite() {
                return Err("an amplitude and a phase are numbers".into());
            }
            table.set_harmonic(frame, *harmonic as usize, *amplitude, *phase);
        }
        TableEdit::Sort { first, last, key, descending } => table
            .sort(place(*first, "frames")?, place(*last, "frames")?, &read(key, About::Frame)?, *descending)
            .map_err(words)?,
        TableEdit::Duplicate { frame } => table.duplicate(place(*frame, "frames")?).map_err(words)?,
        TableEdit::Remove { first, last } => {
            table.remove(place(*first, "frames")?, place(*last, "frames")?).map_err(words)?
        }
        TableEdit::Move { from, to } => {
            table.move_frame(place(*from, "frames")?, place(*to, "frames")?).map_err(words)?
        }
        TableEdit::Resize { frames } => table.resize(*frames as usize).map_err(words)?,
        TableEdit::Normalize { each } => table.normalize(*each).map_err(words)?,
        TableEdit::Flatten { first, last, slope, amount, width } => {
            table.flatten(place(*first, "frames")?, place(*last, "frames")?, *slope, *amount, *width).map_err(words)?
        }
        TableEdit::Resample { length, tempo_sync, frames, velocity, pre_roll, normalize, seed } => {
            let length = if *tempo_sync { Length::Minims(*length) } else { Length::Seconds(*length) };
            let resample = Resample {
                length,
                frames: *frames,
                velocity: *velocity,
                pre_roll: pre_roll.unwrap_or(0.0),
                normalize: *normalize,
                seed: seed.unwrap_or_else(clock_seed),
            };
            table = resampled(document, surroundings, &resample)?;
            name = "resampled".to_string();
        }
        TableEdit::Slice { path, hertz, frames } => {
            table = sliced(path, *hertz, *frames)?;
            name = std::path::Path::new(path)
                .file_stem()
                .map_or_else(|| "wavetable".to_string(), |stem| stem.to_string_lossy().into_owned());
        }
        TableEdit::Import { path, slicing, frames, hertz, window } => {
            let reads = document.module(module).map_or(TableReads::Wave, |spec| spec.table_reads());
            table = imported(path, *slicing, *hertz, *frames, *window, reads)?;
            name = std::path::Path::new(path)
                .file_stem()
                .map_or_else(|| "wavetable".to_string(), |stem| stem.to_string_lossy().into_owned());
        }
        TableEdit::Rename { .. } => unreachable!("a name alone was given back above"),
        TableEdit::Undo => {
            return Err("a table's changes are undone on an instance in a host".into());
        }
    }
    Ok((Arc::new(table.to_wavetable()), name))
}

/// Carries out a table edit on the module's table.
pub(crate) fn edit(
    document: &mut Document,
    module: ModuleId,
    edit: &TableEdit,
    surroundings: &Surroundings,
) -> Result<(), String> {
    let (table, name) = made_table(document, module, edit, surroundings)?;
    set_table(document, module, table, name)
}

fn has_frames(table: &Table) -> String {
    format!("the table has {} frame{}", table.frames(), if table.frames() == 1 { "" } else { "s" })
}

fn frame_count(frames: u32) -> Result<usize, String> {
    if frames == 0 || frames as usize > MOST_FRAMES {
        return Err(format!("a table has from 1 to {MOST_FRAMES} frames"));
    }
    Ok(frames as usize)
}

/// How long a patch is played to be resampled, at most, in seconds.
const MOST_SECONDS: f64 = 60.0;

/// A time seed from the clock, never 0 (which draws as an engine given none does).
fn clock_seed() -> u64 {
    let nanos =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() as u64);
    nanos.max(1)
}

/// The patch played, one key held, for so many samples of its left channel, as Serum's
/// resampling takes it. It runs `pre_roll` samples in silence first, which are left out. The
/// engine draws what is random by time from `time_seed`, as a new instance draws from the clock.
fn played(
    document: &Document,
    surroundings: &Surroundings,
    key: u8,
    velocity: f32,
    samples: usize,
    pre_roll: usize,
    time_seed: u64,
) -> Vec<f32> {
    const BLOCK: usize = 512;
    let mut engine = Engine::new();
    engine.set_time_seed(time_seed);
    engine.install(Planner::new(EngineConfig::at(surroundings.sample_rate)).plan(document));
    let mut events: Vec<Event> = surroundings
        .macros
        .iter()
        .filter(|(number, _)| (1..=MACROS).contains(number))
        .map(|&(number, value)| Event {
            at: 0,
            played: Played::Macro { index: number - 1, value: value.clamp(0.0, 1.0) },
        })
        .collect();
    events.push(Event { at: 0, played: Played::Tempo { bpm: surroundings.tempo } });
    let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
    // The silence first, the macros and tempo set at its start, so that the key goes down on
    // its sample.
    let mut rolled = 0;
    while rolled < pre_roll {
        let block = BLOCK.min(pre_roll - rolled);
        engine.process(if rolled == 0 { &events[..] } else { &[] }, &mut left[..block], &mut right[..block]);
        drop(engine.take_readings());
        rolled += block;
    }
    if pre_roll > 0 {
        events.clear();
    }
    events.push(Event { at: 0, played: Played::Pressed { key, velocity: velocity.clamp(0.0, 1.0) } });
    // What the patch is late by is played and left out, as a host that makes up for it does.
    let latency = engine.latency();
    let total = samples + latency;
    let mut sound = Vec::with_capacity(total);
    while sound.len() < total {
        let block = BLOCK.min(total - sound.len());
        let first = sound.is_empty();
        engine.process(if first { &events[..] } else { &[] }, &mut left[..block], &mut right[..block]);
        // What the patch's probes say is for nobody here.
        drop(engine.take_readings());
        sound.extend_from_slice(&left[..block]);
    }
    sound.drain(..latency);
    sound
}

/// How long a resample plays the patch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    /// So many seconds, which choose the key: the one whose periods, a frame each, last
    /// nearest.
    Seconds(f64),
    /// So many minims, at F0, the tempo set so that they last as long as its periods do: 2 is a
    /// bar of 4/4, as Serum resamples.
    Minims(f64),
}

/// A resample as asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resample {
    pub length: Length,
    pub frames: u32,
    pub velocity: f32,
    /// Seconds of the patch running in silence before its key goes down.
    pub pre_roll: f64,
    /// How the table is brought to full scale: each frame to its own peak, the whole by one
    /// gain, or not at all.
    pub normalize: protocol::ResampleNormalize,
    /// The engine's time seed, so that what draws by time draws afresh each resample.
    pub seed: u64,
}

/// Serum's key: F0, played at 2048 times its frequency, 44701 Hz, near every host's rate.
const SERUM_KEY: u8 = 17;

/// The highest rate a resample plays at, which says the shortest a resample of so many frames
/// can be: past it, a reverb's or a delay's memory, made for the rate, grows past reason.
const MOST_RATE: f64 = 768_000.0;

/// The key a resample plays, the rate it plays at, a period being a frame, and the tempo.
fn resample_at(resample: &Resample, frames: usize, host_tempo: f32) -> Result<(u8, f64, f32), String> {
    let periods = frames as f64;
    let rate_of = |key: u8| FRAME as f64 * frequency_of_key(key);
    match resample.length {
        Length::Minims(minims) => {
            if !(minims > 0.0 && minims.is_finite()) {
                return Err("a resample lasts more than 0 minims".into());
            }
            let seconds = periods / frequency_of_key(SERUM_KEY);
            // Two beats a minim.
            let bpm = 60.0 * 2.0 * minims / seconds;
            Ok((SERUM_KEY, rate_of(SERUM_KEY), bpm as f32))
        }
        Length::Seconds(seconds) => {
            let longest = periods / frequency_of_key(0);
            let highest = (0..=127u8).rev().find(|&key| rate_of(key) <= MOST_RATE).unwrap_or(0);
            let shortest = periods / frequency_of_key(highest);
            if !(seconds >= shortest * 0.97 && seconds <= longest * 1.03) {
                return Err(format!(
                    "a resample of {frames} frame{} lasts from {} to {} seconds",
                    if frames == 1 { "" } else { "s" },
                    figure(shortest),
                    figure(longest)
                ));
            }
            // The key whose periods last nearest, by its pitch: f = frames / seconds.
            let pitch = 69.0 + 12.0 * libm::log2(periods / seconds / 440.0);
            let key = libm::round(pitch).clamp(0.0, f64::from(highest)) as u8;
            Ok((key, rate_of(key), host_tempo))
        }
    }
}

/// A number to three figures, for saying.
fn figure(value: f64) -> String {
    let places = (2 - libm::floor(libm::log10(value.abs().max(1e-9))) as i32).max(0) as usize;
    format!("{value:.places$}")
}

/// Plays the patch as Serum resamples it: one key held, at a rate where its period is exactly a
/// frame, frame after frame a period each, from the left channel, nothing done between.
fn resampled(document: &Document, surroundings: &Surroundings, resample: &Resample) -> Result<Table, String> {
    let frames = frame_count(resample.frames)?;
    if !(0.0..=MOST_SECONDS).contains(&resample.pre_roll) {
        return Err(format!("a pre-roll is from 0 to {MOST_SECONDS} seconds"));
    }
    let (key, rate, tempo) = resample_at(resample, frames, surroundings.tempo)?;
    let at = Surroundings { sample_rate: rate, macros: surroundings.macros.clone(), tempo };
    let pre_roll = (resample.pre_roll * rate).round() as usize;
    let sound = played(document, &at, key, resample.velocity, frames * FRAME, pre_roll, resample.seed);
    let mut table = Table::from_spectra(frames_in_order(&sound, frames));
    let silent = (0..table.frames()).all(|frame| table.measure(frame).peak <= SILENT);
    if silent {
        return Err("the patch played nothing, so the table is as it was".into());
    }
    let each = match resample.normalize {
        protocol::ResampleNormalize::Off => return Ok(table),
        protocol::ResampleNormalize::Table => false,
        protocol::ResampleNormalize::EachFrame => true,
    };
    table.normalize(each).map_err(|_| "the patch played nothing, so the table is as it was".to_string())?;
    Ok(table)
}

/// The lowest and highest pitches a period is looked for at, in hertz.
const PITCHES: (f64, f64) = (15.0, 2000.0);

fn sliced(path: &str, hertz: Option<f64>, frames: u32) -> Result<Table, String> {
    let most = frame_count(frames)?;
    let (sound, rate) = mono(path)?;
    let period = period_of(&sound, rate, hertz)?;
    let starts = every_period(sound.len() as f64, period, most);
    Ok(Table::from_spectra(frames_from_sound(&sound, period, &starts)))
}

/// A WAV file's sound, the mean of its channels, and its rate.
fn mono(path: &str) -> Result<(Vec<f32>, f64), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("could not read the file: {error}"))?;
    let wav = calmsynth_dsp::files::read_wav_sample(&bytes).map_err(|error| error.to_string())?;
    let length = wav.channels.first().map_or(0, Vec::len);
    let sound = (0..length)
        .map(|n| wav.channels.iter().map(|channel| channel[n]).sum::<f32>() / wav.channels.len() as f32)
        .collect();
    Ok((sound, wav.rate))
}

/// A sound's period in samples: from `hertz`, or found between [`PITCHES`].
fn period_of(sound: &[f32], rate: f64, hertz: Option<f64>) -> Result<f64, String> {
    let period = match hertz {
        Some(hertz) if hertz > 0.0 && hertz.is_finite() => rate / hertz,
        Some(_) => return Err("a frequency is above 0".into()),
        None => find_period(sound, rate, PITCHES.0, PITCHES.1)
            .ok_or("no period was found in the sound; say its frequency in hertz")?,
    };
    if period < 2.0 {
        return Err("that frequency is above half the file's rate".into());
    }
    if (sound.len() as f64) < period {
        return Err("the sound is shorter than one period".into());
    }
    Ok(period)
}

/// A recording made into a filter table's or a shaper table's table, as `Import` asks: sliced by
/// time, a frame to every 2048 samples, harmonic h at h rate / 2048; by pitch, as `Slice`; or as
/// spectral envelopes at the same places as time's. A filter table's is brought so that its
/// loudest harmonic is 1, 0 dB, so the loudest place in the recording passes as it is; a shaper
/// table's so that its highest peak is 1.
fn imported(
    path: &str,
    slicing: protocol::Slicing,
    hertz: Option<f64>,
    frames: u32,
    window: u32,
    reads: TableReads,
) -> Result<Table, String> {
    use calmsynth_wavetables::sound::{envelopes, slice_centres, voicings};
    let most = frame_count(frames)?;
    match (reads, slicing) {
        (TableReads::Wave, _) => {
            return Err(
                "import is a filter table's or a shaper table's; cut a recording into frames for an oscillator".into(),
            );
        }
        (TableReads::Curve, protocol::Slicing::Envelope | protocol::Slicing::TrueEnvelope) => {
            return Err("envelopes are a filter table's; slice a shaper table's by time or by pitch".into());
        }
        _ => {}
    }
    let (sound, rate) = mono(path)?;
    if sound.is_empty() {
        return Err("the file has no sound in it".into());
    }
    let window = (window as usize).clamp(256, 2 * FRAME);
    // The slices and where each is centred, for its voicing.
    let (mut spectra, centres) = match slicing {
        protocol::Slicing::Time | protocol::Slicing::Pitch => {
            let period =
                if slicing == protocol::Slicing::Time { FRAME as f64 } else { period_of(&sound, rate, hertz)? };
            let starts = every_period(sound.len() as f64, period, most);
            let centres = starts.iter().map(|start| (start + period / 2.0) as usize).collect::<Vec<_>>();
            (frames_from_sound(&sound, period, &starts), centres)
        }
        protocol::Slicing::Envelope | protocol::Slicing::TrueEnvelope => {
            // As many slices as asked, overlapping where the sound is short: more than about four
            // to a window follow nothing faster, but cost nothing to play.
            let upper = slicing == protocol::Slicing::TrueEnvelope;
            (envelopes(&sound, rate, most, upper, window), slice_centres(sound.len(), most, window))
        }
    };
    if reads == TableReads::Response {
        let loudest = spectra
            .iter()
            .flat_map(|spectrum| spectrum[1..LAST + 1].iter().map(|bin| bin.abs()))
            .fold(0.0f32, f32::max);
        if loudest <= 0.0 {
            return Err("the file is silent".into());
        }
        let scale = (FRAME / 2) as f32 / loudest;
        for bin in spectra.iter_mut().flatten() {
            *bin = bin.scale(scale);
        }
        // Each frame's voicing in its DC, which a response does not use: the filter table gives
        // it out as its voiced output, to crossfade a pitched carrier to noise on consonants.
        for (spectrum, voiced) in spectra.iter_mut().zip(voicings(&sound, rate, &centres, window)) {
            spectrum[0] = calmsynth_dsp::fft::Complex::new(voiced as f32 * FRAME as f32, 0.0);
        }
        return Ok(Table::from_spectra(spectra));
    }
    let mut table = Table::from_spectra(spectra);
    table.normalize(false).map_err(|error| error.0)?;
    Ok(table)
}

/// What follows an import from `path` on a filter or shaper table (`Command::AfterImport`):
/// with `line_up`, a filter table's cutoff harmonic set to 1 and its cutoff to where harmonic 1
/// was in the file, rate / 2048 sliced by time or as envelopes, the pitch sliced by pitch, so
/// every gain falls at the frequency it was recorded at; with `play_through`, an MSEG beside it,
/// a straight line from 0 to 1 over the file's length played once a note, its key tracking off,
/// modulating the position from 0 to 1, so a note plays the file through at the speed it was
/// recorded; for all voices where the module is, as after the voice sum. The MSEG's mode set to
/// loop goes round the file again and again.
pub(crate) fn after_import(
    document: &mut Document,
    module: ModuleId,
    path: &str,
    slicing: protocol::Slicing,
    hertz: Option<f64>,
    line_up: bool,
    play_through: bool,
) -> Result<(), String> {
    use calmsynth_engine::modules::{Mseg, MsegMode, MsegPoint, MsegRange, Retrigger};
    let words = |error: calmsynth_engine::EditError| error.to_string();
    let (sound, rate) = mono(path)?;
    let spec = document.module(module).ok_or_else(|| words(calmsynth_engine::EditError::NoSuchModule))?;
    let inputs = spec.inputs();
    let port = |name: &str| inputs.iter().position(|input| input.name == name);
    let (reference, cutoff, position) = (port("cutoff harmonic"), port("cutoff"), port("position"));
    if line_up {
        let (Some(reference), Some(cutoff)) = (reference, cutoff) else {
            return Err("only a filter table's frequencies are lined up".into());
        };
        let first = match slicing {
            protocol::Slicing::Pitch => rate / period_of(&sound, rate, hertz)?,
            protocol::Slicing::Time | protocol::Slicing::Envelope | protocol::Slicing::TrueEnvelope => {
                rate / FRAME as f64
            }
        };
        document.set_rest(module.port(reference), 1.0).map_err(words)?;
        document.set_rest(module.port(cutoff), first as f32).map_err(words)?;
    }
    if play_through {
        let Some(position) = position else {
            return Err("that module has no position to play through".into());
        };
        let seconds = sound.len() as f64 / rate;
        let ramp = Mseg {
            points: Arc::from(vec![MsegPoint::new(0.0, seconds as f32), MsegPoint::new(1.0, 0.0)]),
            mode: MsegMode::Oneshot,
            tracking: false,
            retrigger: Retrigger::EveryNote,
            speed: 1.0,
            range: MsegRange::Unipolar,
            smoothing: calmsynth_dsp::oscillator::Smoothing::None,
            release: None,
        };
        // As the module plays: per voice, an MSEG per voice, each note its own way through; for
        // all voices, as after the voice sum, one MSEG for all voices, begun by every note, as a
        // per-voice one there would add its voices' positions together.
        let per_voice = document.per_voice().contains(&module);
        let made = document.add(ramp);
        document.set_flow(made, document.flow(module)).map_err(words)?;
        let voicing = if per_voice { calmsynth_engine::Voicing::PerVoice } else { calmsynth_engine::Voicing::Global };
        document.set_voicing(made, voicing).map_err(words)?;
        document
            .modulate_side(made.port(0), module.port(position), calmsynth_engine::Side::Both, 0.0, 1.0)
            .map_err(words)?;
    }
    Ok(())
}

/// Reads the module's table for an editor: every frame's measures, and the harmonics of
/// `frame`, from 1, where one is named. `undo` is how many changes can be undone, which whoever
/// keeps them knows.
pub fn read_table(
    document: &Document,
    module: ModuleId,
    frame: Option<u32>,
    undo: u32,
) -> Result<protocol::TableReading, String> {
    let (current, name) = table_of(document, module)?;
    let table = Table::from_wavetable(&current);
    let spec = document.module(module).ok_or_else(|| calmsynth_engine::EditError::NoSuchModule.to_string())?;
    let reads_as = match spec.table_reads() {
        TableReads::Wave => protocol::TableReads::Wave,
        TableReads::Response => protocol::TableReads::Response,
        TableReads::Curve => protocol::TableReads::Curve,
    };
    // A response's places are against the cutoff harmonic where it rests.
    let reference = (reads_as == protocol::TableReads::Response).then(|| {
        spec.inputs()
            .iter()
            .position(|input| input.name == "cutoff harmonic")
            .map_or(24.0, |port| document.rest_set(module.port(port)).unwrap_or(spec.inputs()[port].rest))
    });
    let said = match reads_as {
        protocol::TableReads::Wave => Vec::new(),
        protocol::TableReads::Response => {
            let reference = f64::from(reference.unwrap_or(24.0));
            (0..table.frames()).map(|frame| response_words(&table, frame, reference)).collect()
        }
        protocol::TableReads::Curve => (0..table.frames()).map(|frame| curve_words(&table, frame)).collect(),
    };
    let frames = (0..table.frames())
        .map(|frame| {
            let measure = table.measure(frame);
            protocol::FrameMeasure {
                peak: measure.peak as f32,
                rms: measure.rms as f32,
                dc: measure.dc as f32,
                brightness: measure.brightness as f32,
                harmonics: measure.harmonics as u32,
                highest: measure.highest as u32,
                odd: measure.odd as f32,
            }
        })
        .collect();
    let frame = frame
        .map(|number| {
            let frame = place(number, "frames")?;
            if frame >= table.frames() {
                return Err(has_frames(&table));
            }
            let mut harmonics: Vec<(f32, f32)> = (1..=MOST_HARMONICS)
                .map(|harmonic| {
                    let (amplitude, phase) = table.harmonic(frame, harmonic);
                    // Below a millionth of full scale it is read as nothing: what a wave leaves
                    // in harmonics it has not, by the rounding of its transform.
                    if amplitude < SILENT {
                        return (0.0, 0.0);
                    }
                    // To a hundred-thousandth of a cycle, so that a sine is at 0 and not just
                    // short of a whole turn.
                    let phase = libm::round(phase * 1e5) / 1e5;
                    (amplitude as f32, (phase - libm::floor(phase)) as f32)
                })
                .collect();
            while harmonics.last().is_some_and(|&(amplitude, _)| amplitude == 0.0) {
                harmonics.pop();
            }
            Ok(protocol::FrameReading {
                frame: number,
                amplitudes: harmonics.iter().map(|&(amplitude, _)| amplitude).collect(),
                phases: harmonics.iter().map(|&(_, phase)| phase).collect(),
                points: if reads_as == protocol::TableReads::Curve { curve_points(&table, frame) } else { Vec::new() },
            })
        })
        .transpose()?;
    Ok(protocol::TableReading { name, frames, undo, frame, reads_as, reference, said })
}

/// Writes the module's table to a WAV file as Serum writes one.
pub fn save_table(document: &Document, module: ModuleId, path: &str) -> Result<(), String> {
    let (table, _) = table_of(document, module)?;
    let bytes = calmsynth_wavetables::wav::to_wav(&Table::from_wavetable(&table));
    std::fs::write(path, bytes).map_err(|error| format!("could not write the file: {error}"))
}

/// The highest harmonic a response is read to, as the filter table reads it
/// (calmsynth_dsp::filter_table::LAST).
const LAST: usize = MOST_HARMONICS - 1;

/// A frame read as a filter response, in words, `reference` the harmonic at the cutoff: what
/// kind of filter it is, its level at the cutoff, and its peak, slope, width, or notch as the
/// kind has one. Levels in dB to a tenth, places as times the cutoff to two figures.
///
/// ```text
/// flat         the peak and the dip within 1 dB
/// comb         four or more peaks, each 6 dB over the lowest within half an octave on each
///              side and no more than 60 dB under the loudest, below which is rounding
/// band pass    the peak 9 dB over both ends, rising 6 dB an octave below the cutoff and
///              falling 6 above, so a resonant low or high pass is not one
/// low pass     the bottom 12 dB over 8 times the cutoff; slope from 2 to 4 times the cutoff
/// high pass    8 times the cutoff 12 dB over the bottom; slope from a half to a quarter
/// notch        both ends 9 dB over the dip
/// shaped       none of those: the bottom, the cutoff, and the top
/// ```
///
/// A peak is said only where it is 1 dB over the pass band and away from the cutoff, whose
/// level is said already.
pub fn response_words(table: &Table, frame: usize, reference: f64) -> String {
    // To the 1023rd: the 1024th can only be a cosine, and is nothing in a table drawn in sines.
    let levels: Vec<f64> =
        (0..=LAST).map(|h| if h == 0 { 0.0 } else { 20.0 * table.harmonic(frame, h).0.max(1e-6).log10() }).collect();
    if levels[1..].iter().all(|&l| l <= -119.0) {
        return "silent".into();
    }
    let db = |h: f64| {
        let h = h.clamp(1.0, LAST as f64);
        let below = (h as usize).min(LAST - 1);
        let t = h - below as f64;
        levels[below] + (levels[below + 1] - levels[below]) * t
    };
    let reference = reference.clamp(1.0, LAST as f64);
    let decibels = |level: f64| format!("{:+.1} dB", level).replace("+0.0", "0.0").replace("-0.0", "0.0");
    let times = |h: f64| format!("{} times", figures(h / reference, 2));
    let (mut peak_h, mut trough_h) = (1, 1);
    for h in 1..=LAST {
        if levels[h] > levels[peak_h] {
            peak_h = h;
        }
        if levels[h] < levels[trough_h] {
            trough_h = h;
        }
    }
    let (peak, trough) = (levels[peak_h], levels[trough_h]);
    let at_cutoff = format!("{} at the cutoff", decibels(db(reference)));
    let (bottom, top) = (levels[1], db(reference * 8.0));
    // Peaks standing 6 dB over the lowest within half an octave on each side.
    let lowest = |from: usize, to: usize| levels[from.max(1)..=to.min(LAST)].iter().copied().fold(f64::MAX, f64::min);
    let peaks = (2..LAST)
        .filter(|&h| levels[h] >= levels[h - 1] && levels[h] > levels[h + 1] && levels[h] >= peak - 60.0)
        .filter(|&h| {
            let (from, to) = (((h as f64) / 1.414) as usize, ((h as f64) * 1.414) as usize);
            levels[h] - lowest(from, h) >= 6.0 && levels[h] - lowest(h, to) >= 6.0
        })
        .count();
    let peak_words = |over: f64| {
        let at_cutoff = (peak_h as f64 / reference - 1.0).abs() < 0.05;
        if peak > over + 1.0 && !at_cutoff {
            format!(", peak {} at {}", decibels(peak), times(peak_h as f64))
        } else {
            String::new()
        }
    };
    let rises_below = reference / 4.0 < 1.0 || db(reference / 2.0) - db(reference / 4.0) > 6.0;
    let falls_above = reference * 4.0 > LAST as f64 || db(reference * 2.0) - db(reference * 4.0) > 6.0;
    if peak - trough < 1.0 {
        format!("flat, {}", decibels(peak))
    } else if peaks >= 4 {
        format!("comb, {peaks} peaks, {:.1} dB from peaks to dips", peak - trough.max(peak - 60.0))
    } else if peak - bottom.max(top) > 9.0 && rises_below && falls_above {
        // The points 3 dB down either side of the peak, between harmonics in a straight line.
        let edge = |step: isize| {
            let mut h = peak_h as isize;
            while (1..=LAST as isize).contains(&(h + step)) {
                let next = (h + step) as usize;
                if levels[next] <= peak - 3.0 {
                    let t = (peak - 3.0 - levels[h as usize]) / (levels[next] - levels[h as usize]);
                    return Some(h as f64 + step as f64 * t);
                }
                h += step;
            }
            None
        };
        let width = match (edge(-1), edge(1)) {
            (Some(low), Some(high)) => format!(", {} octaves wide", figures((high / low).log2(), 2)),
            _ => String::new(),
        };
        format!("band pass, peak {} at {}{width}", decibels(peak), times(peak_h as f64))
    } else if bottom - top > 12.0 {
        let slope = (reference * 4.0 <= LAST as f64).then(|| db(reference * 2.0) - db(reference * 4.0));
        let slope = slope.filter(|&s| s > 1.0).map_or(String::new(), |s| format!(", falls {:.0} dB an octave", s));
        format!("low pass, {at_cutoff}{}{slope}", peak_words(bottom))
    } else if top - bottom > 12.0 {
        let slope = (reference / 4.0 >= 1.0).then(|| db(reference / 2.0) - db(reference / 4.0));
        let slope = slope.filter(|&s| s > 1.0).map_or(String::new(), |s| format!(", rises {:.0} dB an octave", s));
        format!("high pass, {at_cutoff}{}{slope}", peak_words(top))
    } else if bottom.min(top) - trough > 9.0 {
        format!("notch, {} at {}", decibels(trough), times(trough_h as f64))
    } else {
        format!("shaped, {} at the bottom, {at_cutoff}, {} at the top", decibels(bottom), decibels(levels[LAST]))
    }
}

/// A frame's curve, input from -1 to 1 to output, at every sample and the end at 1, as the
/// shaper table reads it (dsp/src/shaper_table.rs).
fn curve_of(table: &Table, frame: usize) -> Vec<f64> {
    let samples = table.samples(frame);
    let mut points: Vec<f64> = samples.iter().map(|&s| f64::from(s)).collect();
    points.push(2.0 * points[FRAME - 1] - points[FRAME - 2]);
    points
}

/// The curve at `u`, from -1 to 1, between its points in a straight line.
fn curve_at(points: &[f64], u: f64) -> f64 {
    let place = ((u + 1.0) / 2.0 * FRAME as f64).clamp(0.0, FRAME as f64);
    let j = (place as usize).min(FRAME - 1);
    points[j] + (points[j + 1] - points[j]) * (place - j as f64)
}

/// A frame's curve at inputs from -1 to 1 in steps of an eighth.
pub fn curve_points(table: &Table, frame: usize) -> Vec<f32> {
    let points = curve_of(table, frame);
    // To four places, so the rounding of the transform does not read as a tiny number.
    (0..=16).map(|k| ((curve_at(&points, -1.0 + f64::from(k) / 8.0) * 1e4).round() / 1e4) as f32).collect()
}

/// A frame read as a curve, in words: clean or turned over where it is a straight line; else
/// whether it is the same both ways, its slope at the middle, its peak, how often it folds back,
/// and which harmonics a sine of full scale comes out with, within 40 dB of the loudest.
pub fn curve_words(table: &Table, frame: usize) -> String {
    let points = curve_of(table, frame);
    let peak = points.iter().fold(0.0f64, |most, p| most.max(p.abs()));
    if peak < 1e-6 {
        return "silent".into();
    }
    let input = |j: usize| -1.0 + 2.0 * j as f64 / FRAME as f64;
    let off = |sign: f64| points.iter().enumerate().fold(0.0f64, |most, (j, p)| most.max((p - sign * input(j)).abs()));
    if off(1.0) < 0.005 {
        return "clean, the sound as it is".into();
    }
    if off(-1.0) < 0.005 {
        return "the sound turned over".into();
    }
    let lopsided =
        (0..=FRAME / 2).any(|j| (curve_at(&points, input(j)) + curve_at(&points, -input(j))).abs() > 0.01 * peak);
    let slope = (curve_at(&points, 1.0 / 64.0) - curve_at(&points, -1.0 / 64.0)) * 32.0;
    // Where it turns back: the way it goes changing, over steps of 16 samples.
    let mut folds = 0;
    let mut going = 0.0f64;
    for j in (16..=FRAME).step_by(16) {
        let step = points[j] - points[j - 16];
        if step.abs() > 1e-4 {
            if going != 0.0 && step.signum() != going {
                folds += 1;
            }
            going = step.signum();
        }
    }
    let sine: Vec<f32> =
        (0..FRAME).map(|n| curve_at(&points, (std::f64::consts::TAU * n as f64 / FRAME as f64).sin()) as f32).collect();
    let spectrum = calmsynth_dsp::fft::forward_real(&sine);
    let amplitudes: Vec<f64> = spectrum.iter().map(|bin| f64::from(bin.abs()) * 2.0 / FRAME as f64).collect();
    let loudest = amplitudes[1..].iter().copied().fold(0.0, f64::max);
    let heard: Vec<usize> = (2..amplitudes.len()).filter(|&h| amplitudes[h] >= loudest * 0.01).collect();
    let harmonics = match heard.last() {
        None => "no harmonics within 40 dB".to_string(),
        Some(&highest) => {
            let odd = heard.iter().any(|h| h % 2 == 1);
            let even = heard.iter().any(|h| h % 2 == 0);
            let which = match (odd, even) {
                (true, false) => "odd harmonics",
                (false, true) => "even harmonics",
                _ => "odd and even harmonics",
            };
            format!("{which} to the {} within 40 dB", ordinal(highest))
        }
    };
    let mut words = vec![
        if lopsided { "lopsided" } else { "symmetric" }.to_string(),
        format!("slope {} at the middle", figures(slope, 2)),
        format!("peak {}", figures(peak, 3)),
    ];
    match folds {
        0 => {}
        1 => words.push("folds back once".into()),
        n => words.push(format!("folds back {n} times")),
    }
    words.push(harmonics);
    words.join(", ")
}

/// A number to so many figures that count.
fn figures(value: f64, figures: i32) -> String {
    if value == 0.0 || !value.is_finite() {
        return "0".into();
    }
    let decimals = (figures - 1 - value.abs().log10().floor() as i32).clamp(0, 6) as usize;
    let text = format!("{value:.decimals$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// 1st, 2nd, 3rd, 4th, 11th, 21st.
fn ordinal(n: usize) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}
