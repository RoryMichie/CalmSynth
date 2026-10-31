//! Wavetables from the command line: a wavetable oscillator's table read in words, and made and
//! changed by formulas, by sorting, from a WAV file cut into periods, and from the patch itself
//! played and cut up.

use std::path::PathBuf;

use calmsynth_protocol::{Command, FrameMeasure, SecondTable, TableAbout, TableEdit, TableReading};
use clap::Subcommand;

use crate::session::Session;
use crate::show;

/// How a resampled table is brought to full scale.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Normalizing {
    EachFrame,
    Table,
    Off,
}

/// How an imported recording is cut into frames.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum Slicing {
    Time,
    Pitch,
    Envelope,
    TrueEnvelope,
}

#[derive(Subcommand)]
pub enum TableArg {
    /// Says what the table is: a line for each frame, or one frame and its harmonics.
    Show {
        module: String,
        /// One frame, from 1, with its harmonics.
        frame: Option<u32>,
        /// How many of the frame's harmonics to list in order, after the loudest; all for
        /// every one that sounds.
        #[arg(long)]
        harmonics: Option<String>,
        /// The pitch the frame is played at, in hertz, to say each harmonic's frequency by.
        #[arg(long)]
        hertz: Option<f64>,
    },
    /// Reads how a table was made from how its harmonics move across its frames: a unison's
    /// equivalent detune, coherence by band, odd share, lumpiness (roughly how many passes of a
    /// resample), the slope by octave, and steps; of a module's table, or a table's file.
    History {
        /// The module whose table is read; leave it out with --file.
        module: Option<String>,
        /// A table's file, .wav or .wt, read in place of a module's.
        #[arg(long, conflicts_with = "module")]
        file: Option<PathBuf>,
        /// Which frames: a range, or all; by default all but the first 8 of a table of 64 or
        /// more, which hold a resample's onset.
        #[arg(long)]
        frames: Option<String>,
        /// A table's file, .wav or .wt, whose wobble to measure this one's against: by default
        /// all but its first 8 frames if it has 64 or more, whatever --frames says of this one.
        #[arg(long)]
        against: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Makes frames from a formula of the wave: each sample from x, its place in the cycle from
    /// 0 to 1. "sin(tau * x)" is a sine; w is the wave as it is, and frame, frames, and z say
    /// which frame. `calmsynth help table` has the rest.
    Wave {
        module: String,
        /// The formula; it may begin with a minus.
        #[arg(allow_hyphen_values = true)]
        formula: String,
        /// Which frames: one, as 3; a range, as 1-16; or all, which is the default. Frames past
        /// the table's end are made.
        #[arg(long)]
        frames: Option<String>,
        /// A second table for the formula to read with wave2(x) and w2: another module's, by
        /// its name, or a WAV file's.
        #[arg(long)]
        with: Option<String>,
    },
    /// Makes frames from a formula of the harmonics: each one's amplitude from h, its number.
    /// "1 / h" is a saw; a is its amplitude as it is and p its phase, and amp(h) and phase(h)
    /// read any other.
    Harmonics {
        module: String,
        /// The amplitude's formula; it may begin with a minus.
        #[arg(allow_hyphen_values = true)]
        formula: String,
        /// A formula for each harmonic's phase, in cycles, 0 a sine and 0.25 a cosine; the
        /// phases stay as they are without one.
        #[arg(long, allow_hyphen_values = true)]
        phase: Option<String>,
        /// Which frames: one, a range, or all, which is the default.
        #[arg(long)]
        frames: Option<String>,
        /// A second table for the formulas to read with amp2(h), phase2(h), a2, and p2: another
        /// module's, by its name, or a WAV file's.
        #[arg(long)]
        with: Option<String>,
    },
    /// Sets one harmonic of one frame: its amplitude, where 1 is full scale, and its phase in
    /// cycles.
    #[command(allow_negative_numbers = true)]
    Harmonic {
        module: String,
        frame: u32,
        harmonic: u32,
        amplitude: f64,
        #[arg(default_value_t = 0.0)]
        phase: f64,
    },
    /// Puts frames in the order of a formula about each: brightness, peak, rms, crest,
    /// harmonics, highest, odd, dc, frame, or amp(h), the least first.
    Sort {
        module: String,
        /// The formula; it may begin with a minus, as -frame, which turns the frames round.
        #[arg(allow_hyphen_values = true)]
        key: String,
        /// The greatest first.
        #[arg(long)]
        descending: bool,
        /// Which frames: a range, or all, which is the default.
        #[arg(long)]
        frames: Option<String>,
    },
    /// Puts a copy of a frame after it.
    Duplicate { module: String, frame: u32 },
    /// Takes a frame away, or the frames from one to another.
    Remove { module: String, first: u32, last: Option<u32> },
    /// Moves a frame to another place among the frames.
    Move { module: String, from: u32, to: u32 },
    /// Makes the table so many frames, read from it at as many places evenly spaced.
    Resize { module: String, frames: u32 },
    /// Brings the table's highest peak to 1.
    Normalize {
        module: String,
        /// Every frame's own peak to 1.
        #[arg(long)]
        each: bool,
    },
    /// Brings frames toward a slope, taking out a tilt that crept in, as by resampling over and
    /// over, and keeping what is finer than the width: each harmonic is measured against the
    /// slope over the width about it and moved the amount of the way; each frame keeps its power.
    Flatten {
        module: String,
        /// The slope, in dB an octave: -6 a saw's, 0 every harmonic alike, -12 a triangle's.
        #[arg(long, default_value_t = -6.0, allow_hyphen_values = true)]
        slope: f64,
        /// How far each harmonic is moved toward it in dB, from 0 to 1.
        #[arg(long, default_value_t = 1.0)]
        amount: f64,
        /// The octaves each harmonic is measured over; detail finer than this is kept.
        #[arg(long, default_value_t = 0.5)]
        width: f64,
        /// Which frames: a range, or all, which is the default.
        #[arg(long)]
        frames: Option<String>,
    },
    /// Plays the patch as Serum resamples it, and makes the table from what it plays: one key
    /// held at a rate where its period is a frame, frame after frame a period each, from the left
    /// channel, the whole table brought to a peak of 1. What draws by time (a wavetable's random
    /// phases) draws afresh from a seed each resample, which is said.
    Resample {
        module: String,
        /// How long it is played, in minims of the tempo, the key F0 and the tempo set so that
        /// they last as long as its periods do: 2, a bar, is Serum's. The default.
        #[arg(long, conflicts_with = "seconds")]
        minims: Option<f64>,
        /// How long it is played, in seconds, at the host's tempo: the key is the one whose
        /// periods last nearest, so the length is within 3 percent of what is asked.
        #[arg(long)]
        seconds: Option<f64>,
        #[arg(long, default_value_t = 256)]
        frames: u32,
        /// How the table is brought to full scale: the whole table by one gain, the frames'
        /// levels kept, as Serum's are; each frame to its own peak; or off, at the patch's own
        /// level.
        #[arg(long, value_enum, default_value_t = Normalizing::Table)]
        normalize: Normalizing,
        #[arg(long, default_value_t = 0.8)]
        velocity: f32,
        /// Seconds the patch runs in silence before the key goes down, so that what runs freely,
        /// such as a chorus after the voice sum, is met where it has got to: a length, such as
        /// 3.5, or a range, such as 2-8, for a length drawn at random within it, which is said.
        #[arg(long)]
        pre_roll: Option<String>,
        /// Draws the pre-roll and the patch's random phases from this number, so that a resample
        /// draws the same again; drawn from the clock where not given.
        #[arg(long)]
        seed: Option<u64>,
    },
    /// Makes the table from a WAV file cut into periods, a frame to each.
    Slice {
        module: String,
        file: PathBuf,
        /// The sound's pitch in hertz; found from the sound if not given.
        #[arg(long)]
        hertz: Option<f64>,
        /// The most frames; a sound of more periods gives this many, evenly spaced.
        #[arg(long, default_value_t = 256)]
        frames: u32,
    },
    /// Makes a filter table's or a shaper table's table from a WAV file: sliced by time, 2048
    /// samples a frame; by pitch, a period a frame; or as spectral envelopes, the vowels without
    /// the pitch, a filter table's alone. A filter table's is brought to 0 dB at its loudest.
    Import {
        module: String,
        file: PathBuf,
        #[arg(long, value_enum, default_value_t = Slicing::Time)]
        slicing: Slicing,
        /// The most frames, evenly spaced through the file.
        #[arg(long, default_value_t = 256)]
        frames: u32,
        /// For slicing by pitch, the sound's pitch in hertz; found if not given.
        #[arg(long)]
        hertz: Option<f64>,
        /// For envelopes, the window each slice is read through, in samples, from 256 to 4096:
        /// shorter follows consonants sooner, longer resolves a low voice's harmonics.
        #[arg(long, default_value_t = 1024)]
        window: u32,
        /// A filter table's cutoff harmonic set to 1 and cutoff to where harmonic 1 was, so the
        /// gains fall where they were recorded.
        #[arg(long)]
        line_up: bool,
        /// An MSEG rising from 0 to 1 over the file's length, once a note, on the position.
        #[arg(long)]
        play_through: bool,
    },
    /// Calls the table something else: what the patch shows it as, and what a file saved from
    /// the controller's editor is first named.
    Rename { module: String, name: String },
    /// Writes the table to a WAV file, as Serum writes one.
    Save { module: String, file: PathBuf },
    /// Puts the table back as it was before its last change; on a live instance.
    Undo { module: String },
}

impl TableArg {
    /// The module whose table it is about, by name; empty for a file's history.
    pub fn module(&self) -> &str {
        match self {
            Self::History { module, .. } => module.as_deref().unwrap_or(""),
            Self::Show { module, .. }
            | Self::Wave { module, .. }
            | Self::Harmonics { module, .. }
            | Self::Harmonic { module, .. }
            | Self::Sort { module, .. }
            | Self::Duplicate { module, .. }
            | Self::Remove { module, .. }
            | Self::Move { module, .. }
            | Self::Resize { module, .. }
            | Self::Normalize { module, .. }
            | Self::Flatten { module, .. }
            | Self::Resample { module, .. }
            | Self::Slice { module, .. }
            | Self::Import { module, .. }
            | Self::Rename { module, .. }
            | Self::Save { module, .. }
            | Self::Undo { module } => module,
        }
    }

    /// The file it reads, found from `root` where the path is relative.
    pub fn rooted(mut self, root: &std::path::Path) -> Self {
        if let Self::Import { file, .. } | Self::Slice { file, .. } = &mut self {
            *file = root.join(&*file);
        }
        self
    }

    /// Whether it changes the table.
    pub fn edits(&self) -> bool {
        !matches!(self, Self::Show { .. } | Self::Save { .. })
    }
}

/// A number to four figures that count.
fn short(value: f64) -> String {
    if value == 0.0 || !value.is_finite() {
        return show::number(value);
    }
    let decimals = (3 - value.abs().log10().floor() as i32).clamp(0, 12);
    let scale = 10f64.powi(decimals);
    show::number((value * scale).round() / scale)
}

fn plural(count: u32, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}

/// What a frame measures, in words.
fn measures(measure: &FrameMeasure) -> String {
    if measure.peak == 0.0 {
        return "silent".into();
    }
    let crest = 20.0 * (f64::from(measure.peak) / f64::from(measure.rms)).log10();
    let mut text = format!(
        "peak {}, RMS {}, crest {} dB, brightness {}, {}, highest {}, odd share {}",
        short(measure.peak.into()),
        short(measure.rms.into()),
        short(crest),
        short(measure.brightness.into()),
        plural(measure.harmonics, "harmonic"),
        measure.highest,
        short(measure.odd.into()),
    );
    if measure.dc.abs() >= 1e-4 {
        text += &format!(", DC {}", short(measure.dc.into()));
    }
    text
}

/// The table in a line, and a line for each frame.
pub fn table_lines(module: &str, table: &TableReading) -> Vec<String> {
    let mut lines =
        vec![format!("table \"{}\" of \"{module}\": {}", table.name, plural(table.frames.len() as u32, "frame"))];
    lines.extend(
        // A filter table's or a shaper table's frame in words first, as the editor says it.
        table.frames.iter().enumerate().map(|(frame, measure)| match table.said.get(frame) {
            Some(said) => format!("frame {}: {said}; {}", frame + 1, measures(measure)),
            None => format!("frame {}: {}", frame + 1, measures(measure)),
        }),
    );
    lines
}

/// One frame: its measures, its loudest harmonics, and so many of its harmonics in order.
fn frame_lines(module: &str, table: &TableReading, listed: Option<usize>, hertz: Option<f64>) -> Vec<String> {
    let Some(frame) = &table.frame else {
        return Vec::new();
    };
    let number = frame.frame as usize;
    let mut lines = vec![format!(
        "frame {number} of {} in table \"{}\" of \"{module}\": {}",
        table.frames.len(),
        table.name,
        table.frames.get(number - 1).map_or_else(String::new, measures)
    )];
    let said = |harmonic: usize| -> String {
        let amplitude = f64::from(frame.amplitudes[harmonic - 1]);
        let phase = f64::from(frame.phases[harmonic - 1]);
        let mut text = match hertz {
            Some(hertz) => format!("{harmonic} ({} Hz) at {}", short(hertz * harmonic as f64), short(amplitude)),
            None => format!("{harmonic} at {}", short(amplitude)),
        };
        // To a thousandth of a cycle, a third of a degree: finer is the rounding of a transform.
        let phase = (phase * 1000.0).round() / 1000.0;
        if phase != 0.0 && phase != 1.0 && amplitude != 0.0 {
            text += &format!(" phase {}", show::number(phase));
        }
        text
    };
    let mut sounding: Vec<usize> =
        (1..=frame.amplitudes.len()).filter(|&harmonic| frame.amplitudes[harmonic - 1] > 0.0).collect();
    if sounding.is_empty() {
        return lines;
    }
    sounding.sort_by(|&a, &b| frame.amplitudes[b - 1].total_cmp(&frame.amplitudes[a - 1]));
    let loudest: Vec<String> = sounding.iter().take(16).map(|&harmonic| said(harmonic)).collect();
    lines.push(format!("frame {number} harmonics, loudest first: {}", loudest.join("; ")));
    if let Some(listed) = listed {
        let in_order: Vec<String> = (1..=frame.amplitudes.len().min(listed)).map(said).collect();
        lines.push(format!("frame {number} harmonics in order: {}", in_order.join("; ")));
    }
    lines
}

/// Frames as written: one, as 3; a range, as 1-16; or all, which is also what nothing means.
fn frames(text: Option<&str>, count: u32) -> Result<(u32, u32), String> {
    let text = text.map(str::trim).unwrap_or("all");
    if text.eq_ignore_ascii_case("all") {
        return Ok((1, count));
    }
    let number = |text: &str| text.trim().parse::<u32>().map_err(|_| format!("\"{text}\" is not a frame's number"));
    match text.split_once('-') {
        Some((first, last)) => Ok((number(first)?, number(last)?)),
        None => number(text).map(|frame| (frame, frame)),
    }
}

/// Reads a table, or one frame of it, and says it.
pub fn show(
    session: &mut dyn Session,
    module: &str,
    frame: Option<u32>,
    harmonics: Option<&str>,
    hertz: Option<f64>,
) -> Result<(), String> {
    let patch = session.patch();
    let found = show::find_module(&patch, module)?;
    let table = session.read_table(found.id, frame)?;
    let listed = match harmonics.map(str::trim) {
        None => None,
        Some(all) if all.eq_ignore_ascii_case("all") => Some(usize::MAX),
        Some(count) => {
            Some(count.parse::<usize>().map_err(|_| format!("\"{count}\" is not a count of harmonics, or all"))?)
        }
    };
    let lines = if frame.is_some() {
        frame_lines(&found.name, &table, listed, hertz)
    } else {
        table_lines(&found.name, &table)
    };
    for line in lines {
        println!("{line}");
    }
    Ok(())
}

/// Says what a table records of how it was made (`table history`): of a module's table, read
/// frame by frame, or of a table's file.
pub fn history(
    session: Option<&mut dyn Session>,
    module: Option<&str>,
    file: Option<&std::path::Path>,
    range: Option<&str>,
    against: Option<&std::path::Path>,
    json: bool,
) -> Result<(), String> {
    let (title, frames): (String, Vec<Vec<(f64, f64)>>) = match (file, module, session) {
        (Some(file), _, _) => (format!("{}", file.display()), file_frames(file)?),
        (None, Some(module), Some(session)) => {
            let patch = session.patch();
            let found = show::find_module(&patch, module)?;
            let table = session.read_table(found.id, None)?;
            let mut frames = Vec::with_capacity(table.frames.len());
            for frame in 1..=table.frames.len() as u32 {
                let read = session.read_table(found.id, Some(frame))?.frame.ok_or("a frame was not read")?;
                frames.push(
                    read.amplitudes.iter().zip(&read.phases).map(|(&a, &p)| (f64::from(a), f64::from(p))).collect(),
                );
            }
            (format!("table \"{}\" of \"{}\"", table.name, found.name), frames)
        }
        _ => return Err("say a module, or a table's file with --file".into()),
    };
    let count = frames.len() as u32;
    let (first, last) = match range {
        Some(text) => self::frames(Some(text), count)?,
        None if count >= 64 => (9, count),
        None => (1, count),
    };
    if first == 0 || first > last || last > count {
        return Err(format!("the table has {} frame{}", count, if count == 1 { "" } else { "s" }));
    }
    let measured = calmsynth_wavetables::history::history(&frames[first as usize - 1..last as usize]);
    let distance = match against {
        Some(other) => {
            let theirs = file_frames(other)?;
            let skip = if theirs.len() >= 64 { 8 } else { 0 };
            let theirs = calmsynth_wavetables::history::history(&theirs[skip..]);
            Some((other, measured.wobble_distance(&theirs)))
        }
        None => None,
    };
    if json {
        let number = |v: f64| if v.is_finite() { serde_json::json!(v) } else { serde_json::Value::Null };
        let value = serde_json::json!({
            "frames": [first, last],
            "detune_cents": number(measured.detune),
            "centre_cents": number(measured.centre),
            "coherence": calmsynth_wavetables::history::COHERENCE_BANDS.iter().zip(&measured.coherence)
                .map(|(&band, &c)| serde_json::json!({"harmonics": [band, 2 * band - 1], "coherence": number(c)}))
                .collect::<Vec<_>>(),
            "brightness": number(measured.brightness),
            "odd_share": number(measured.odd),
            "fundamental_db": number(measured.fundamental),
            "lumpiness_db": number(measured.lumpiness),
            "passes": measured.passes(),
            "octaves_db": measured.octaves.iter().map(|&v| number(v)).collect::<Vec<_>>(),
            "slope_db_an_octave": number(measured.slope),
            "steps": measured.steps.map(|(m, times)| serde_json::json!({"frames": m, "times_the_mean": times})),
            "wobble": calmsynth_wavetables::history::WOBBLE_BANDS.iter().zip(&measured.wobble)
                .map(|(&band, w)| serde_json::json!({
                    "harmonics": [band, 2 * band - 1],
                    "depth_db": number(w.depth),
                    "step_db": number(w.step),
                    "phase_step_radians": number(w.phase),
                    "rate_cycles_per_256_frames": number(w.rate),
                    "neighbours": number(w.neighbours),
                }))
                .collect::<Vec<_>>(),
            "against": distance.map(|(other, d)| serde_json::json!({"file": other.display().to_string(), "wobble_distance": number(d)})),
        });
        println!("{}", serde_json::to_string_pretty(&value).map_err(|error| error.to_string())?);
        return Ok(());
    }
    for line in history_lines(&title, first, last, &measured) {
        println!("{line}");
    }
    if let Some((other, d)) = distance {
        println!("{}", against_line(other, d));
    }
    Ok(())
}

/// A table's file read as its frames' harmonics, amplitude and phase in cycles.
fn file_frames(file: &std::path::Path) -> Result<Vec<Vec<(f64, f64)>>, String> {
    let bytes = std::fs::read(file).map_err(|error| format!("could not read {}: {error}", file.display()))?;
    let table = calmsynth_dsp::wavetable::Wavetable::from_file_bytes(&bytes, None)
        .map_err(|error| format!("{} is not a table: {error}", file.display()))?;
    let table = calmsynth_wavetables::Table::from_wavetable(&table);
    Ok((0..table.frames())
        .map(|frame| (1..=calmsynth_dsp::wavetable::MOST_HARMONICS).map(|h| table.harmonic(frame, h)).collect())
        .collect())
}

/// What `table history --against` says of the distance between two tables' wobbles.
pub fn against_line(other: &std::path::Path, distance: f64) -> String {
    if !distance.is_finite() {
        return format!("wobble against {}: nothing to compare, as neither moves", other.display());
    }
    format!(
        "wobble distance from {}: {distance:.2} (0 the same; resampled growls of one pack stood 0.4 to 0.9 apart, a unison-made table 1.4 to 1.8 from them)",
        other.display()
    )
}

/// The neighbours' correlation in words.
fn neighbours_in_words(correlation: f64) -> &'static str {
    if correlation >= 0.5 {
        "broad shapes sliding through the spectrum, as a chorus or comb makes"
    } else if correlation <= 0.2 {
        "harmonics flickering alone, as a unison makes"
    } else {
        "harmonics partly moving together"
    }
}

/// What `table history` says, a line to a measure.
pub fn history_lines(title: &str, first: u32, last: u32, h: &calmsynth_wavetables::history::History) -> Vec<String> {
    let figure = |v: f64, places: usize| if v.is_finite() { format!("{v:.places$}") } else { "nothing".into() };
    let mut lines = vec![format!("{title}, frames {first} to {last}:")];
    lines.push(format!(
        "equivalent detune {} cents, centred at {} cents: as 8 copies spaced evenly at one level, the outermost {} cents out",
        figure(h.detune, 1),
        figure(h.centre, 1),
        figure(h.outermost(8), 1)
    ));
    lines.push(format!(
        "coherence from frame to frame: {}",
        calmsynth_wavetables::history::COHERENCE_BANDS
            .iter()
            .zip(&h.coherence)
            .map(|(&band, &c)| format!("harmonics {band} to {} {}", 2 * band - 1, figure(c, 2)))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(format!(
        "brightness {} harmonics, odd share {}, fundamental {} dB of the frame",
        figure(h.brightness, 0),
        figure(h.odd, 2),
        figure(h.fundamental, 0)
    ));
    lines.push(format!(
        "lumpiness {} dB, as a saw resampled about {} time{} with fresh phases",
        figure(h.lumpiness, 1),
        h.passes(),
        if h.passes() == 1 { "" } else { "s" }
    ));
    lines.push(format!(
        "octave bands from the fundamental: {} dB; {} dB an octave",
        h.octaves.iter().filter(|v| v.is_finite()).map(|&v| figure(v, 0)).collect::<Vec<_>>().join(", "),
        figure(h.slope, 1)
    ));
    lines.push(match h.steps {
        Some((frames, times)) => {
            format!("steps every {frames} frames, the change there {} times the mean", figure(times, 1))
        }
        None => "no steps".into(),
    });
    let bands = calmsynth_wavetables::history::WOBBLE_BANDS;
    lines.push(format!(
        "wobble, each harmonic's level across the frames: {} dB deep",
        bands
            .iter()
            .zip(&h.wobble)
            .map(|(&band, w)| format!("harmonics {band} to {} {}", 2 * band - 1, figure(w.depth, 1)))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    if let Some(top) = h.wobble.last() {
        let band = bands[bands.len() - 1];
        lines.push(format!(
            "harmonics {band} to {} from frame to frame: the level {} dB, the phase {} radians, the wobble {} cycles per 256 frames",
            2 * band - 1,
            figure(top.step, 1),
            figure(top.phase, 2),
            figure(top.rate, 0)
        ));
    }
    // Said of harmonics 32 to 63, where a chorus's notches and a unison's flicker part most.
    let said = bands.iter().position(|&band| band == 32).expect("a band from 32");
    let correlation = h.wobble[said].neighbours;
    let by_band = bands
        .iter()
        .zip(&h.wobble)
        .skip(1)
        .map(|(&band, w)| format!("harmonics {band} to {} {}", 2 * band - 1, figure(w.neighbours, 2)))
        .collect::<Vec<_>>()
        .join(", ");
    lines.push(if correlation.is_finite() {
        format!(
            "neighbouring harmonics' wobbles at 32 to 63 correlate {}: {}; by band, {by_band}",
            figure(correlation, 2),
            neighbours_in_words(correlation)
        )
    } else {
        format!("neighbouring harmonics' wobbles: nothing moves at 32 to 63; by band, {by_band}")
    });
    lines
}

/// Carries out a change to a table, and says the table after it in a line.
pub fn edit(session: &mut dyn Session, what: TableArg) -> Result<(), String> {
    let patch = session.patch();
    let find = |name: &str| show::find_module(&patch, name).map(|module| (module.id, module.name.clone()));
    let count = |session: &mut dyn Session, id: u32| -> Result<u32, String> {
        Ok(session.read_table(id, None)?.frames.len() as u32)
    };
    // A second table: a WAV file where one is there by that name, and otherwise a module.
    let second = |with: Option<String>| -> Result<Option<SecondTable>, String> {
        let Some(with) = with else { return Ok(None) };
        if std::path::Path::new(&with).is_file() {
            return Ok(Some(SecondTable::File { path: with }));
        }
        Ok(Some(SecondTable::Module { module: find(&with)?.0 }))
    };
    let ((id, name), edit) = match what {
        TableArg::Wave { module, formula, frames: range, with } => {
            let found = find(&module)?;
            let (first, last) = frames(range.as_deref(), count(session, found.0)?)?;
            let with = second(with)?;
            (found, TableEdit::Formula { about: TableAbout::Wave, first, last, formula, phase: None, with })
        }
        TableArg::Harmonics { module, formula, phase, frames: range, with } => {
            let found = find(&module)?;
            let (first, last) = frames(range.as_deref(), count(session, found.0)?)?;
            let with = second(with)?;
            (found, TableEdit::Formula { about: TableAbout::Harmonics, first, last, formula, phase, with })
        }
        TableArg::Harmonic { module, frame, harmonic, amplitude, phase } => {
            (find(&module)?, TableEdit::Harmonic { frame, harmonic, amplitude, phase })
        }
        TableArg::Sort { module, key, descending, frames: range } => {
            let found = find(&module)?;
            let (first, last) = frames(range.as_deref(), count(session, found.0)?)?;
            (found, TableEdit::Sort { first, last, key, descending })
        }
        TableArg::Duplicate { module, frame } => (find(&module)?, TableEdit::Duplicate { frame }),
        TableArg::Remove { module, first, last } => {
            (find(&module)?, TableEdit::Remove { first, last: last.unwrap_or(first) })
        }
        TableArg::Move { module, from, to } => (find(&module)?, TableEdit::Move { from, to }),
        TableArg::Resize { module, frames } => (find(&module)?, TableEdit::Resize { frames }),
        TableArg::Normalize { module, each } => (find(&module)?, TableEdit::Normalize { each }),
        TableArg::Flatten { module, slope, amount, width, frames: range } => {
            let found = find(&module)?;
            let (first, last) = frames(range.as_deref(), count(session, found.0)?)?;
            (found, TableEdit::Flatten { first, last, slope, amount, width })
        }
        TableArg::Resample { module, minims, seconds, frames, normalize, velocity, pre_roll, seed } => {
            let seed = seed.unwrap_or_else(clock_seed);
            if !crate::app::quiet() {
                println!("seed: {seed}");
            }
            let pre_roll = pre_roll.as_deref().map(|text| pre_roll_of(text, seed)).transpose()?;
            if let Some(seconds) = pre_roll {
                if !crate::app::quiet() {
                    println!("pre-roll: {seconds:.3} seconds");
                }
            }
            let (length, tempo_sync) = match seconds {
                Some(seconds) => (seconds, false),
                None => (minims.unwrap_or(2.0), true),
            };
            (
                find(&module)?,
                TableEdit::Resample {
                    length,
                    tempo_sync,
                    frames,
                    velocity,
                    pre_roll,
                    normalize: match normalize {
                        Normalizing::EachFrame => calmsynth_protocol::ResampleNormalize::EachFrame,
                        Normalizing::Table => calmsynth_protocol::ResampleNormalize::Table,
                        Normalizing::Off => calmsynth_protocol::ResampleNormalize::Off,
                    },
                    seed: Some(seed),
                },
            )
        }
        TableArg::Slice { module, file, hertz, frames } => {
            (find(&module)?, TableEdit::Slice { path: crate::absolute(&file), hertz, frames })
        }
        TableArg::Import { module, file, slicing, frames, hertz, window, line_up, play_through } => {
            let found = find(&module)?;
            let path = crate::absolute(&file);
            let slicing = match slicing {
                Slicing::Time => calmsynth_protocol::Slicing::Time,
                Slicing::Pitch => calmsynth_protocol::Slicing::Pitch,
                Slicing::Envelope => calmsynth_protocol::Slicing::Envelope,
                Slicing::TrueEnvelope => calmsynth_protocol::Slicing::TrueEnvelope,
            };
            session.apply(Command::EditTable {
                module: found.0,
                edit: TableEdit::Import { path: path.clone(), slicing, frames, hertz, window },
            })?;
            if line_up || play_through {
                session.apply(Command::AfterImport { module: found.0, path, slicing, hertz, line_up, play_through })?;
            }
            return say_now(session, found.0, &found.1);
        }
        TableArg::Rename { module, name } => (find(&module)?, TableEdit::Rename { name }),
        TableArg::Undo { module } => (find(&module)?, TableEdit::Undo),
        TableArg::Show { .. } | TableArg::Save { .. } | TableArg::History { .. } => {
            unreachable!("only changes come here")
        }
    };
    session.apply(Command::EditTable { module: id, edit })?;
    say_now(session, id, &name)
}

/// Says a module's table as it now is, in a line.
pub fn say_now(session: &mut dyn Session, id: u32, name: &str) -> Result<(), String> {
    if crate::app::quiet() {
        return Ok(());
    }
    let after = session.read_table(id, None)?;
    println!("now: table \"{}\" of \"{name}\": {}", after.name, plural(after.frames.len() as u32, "frame"));
    Ok(())
}

/// Writes a module's table to a WAV file.
pub fn save(session: &mut dyn Session, module: &str, file: &std::path::Path) -> Result<(), String> {
    let patch = session.patch();
    let found = show::find_module(&patch, module)?;
    session.apply(Command::SaveTable { module: found.id, path: crate::absolute(file) })?;
    println!("Saved {}.", file.display());
    Ok(())
}

/// A seed from the clock, for a resample given none.
fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |since| since.as_nanos() as u64 % 1_000_000_000_000)
        .max(1)
}

/// A pre-roll in seconds: a length, or a range "a-b" drawn from uniformly, from the seed.
fn pre_roll_of(text: &str, seed: u64) -> Result<f64, String> {
    let number = |part: &str| {
        part.trim().parse::<f64>().ok().filter(|seconds| seconds.is_finite() && *seconds >= 0.0).ok_or_else(|| {
            format!("a pre-roll is seconds, such as 3.5, or a range of them, such as 2-8, not \"{text}\"")
        })
    };
    let Some((low, high)) = text.split_once('-') else {
        return number(text);
    };
    let (low, high) = (number(low)?, number(high)?);
    if high < low {
        return Err(format!("a pre-roll's range goes up, not \"{text}\""));
    }
    // SplitMix64, one step: the seed's bits mixed, so that seeds next to each other draw far
    // apart; the top 53 bits are the share of the way through the range.
    let mut z = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let share = (z >> 11) as f64 / (1u64 << 53) as f64;
    Ok(low + share * (high - low))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pre_roll_is_a_length_or_a_range_drawn_from() {
        assert_eq!(pre_roll_of("3.5", 1), Ok(3.5));
        let drawn = pre_roll_of("2-8", 7).unwrap();
        assert!((2.0..8.0).contains(&drawn), "{drawn}");
        assert_eq!(pre_roll_of("2-8", 7), Ok(drawn), "a seed draws the same again");
        assert_ne!(pre_roll_of("2-8", 8), Ok(drawn));
        assert_eq!(pre_roll_of("0.25-0.25", 1), Ok(0.25));
        assert!(pre_roll_of("8-2", 1).is_err());
        assert!(pre_roll_of("soon", 1).is_err());
    }

    #[test]
    fn frames_are_written_as_one_a_range_or_all() {
        assert_eq!(frames(None, 256), Ok((1, 256)));
        assert_eq!(frames(Some("all"), 4), Ok((1, 4)));
        assert_eq!(frames(Some("3"), 4), Ok((3, 3)));
        assert_eq!(frames(Some("1-16"), 4), Ok((1, 16)));
        assert!(frames(Some("some"), 4).is_err());
    }

    #[test]
    fn numbers_are_said_to_four_figures() {
        assert_eq!(short(1.0), "1");
        assert_eq!(short(0.333_333), "0.3333");
        assert_eq!(short(1234.567), "1235");
        assert_eq!(short(0.000_123_456), "0.0001235");
        assert_eq!(short(-0.5), "-0.5");
        assert_eq!(short(0.0), "0");
    }

    #[test]
    fn a_frame_is_said_by_its_loudest_harmonics_and_in_order() {
        let measure =
            FrameMeasure { peak: 1.0, rms: 0.5, dc: 0.0, brightness: 1.5, harmonics: 2, highest: 3, odd: 1.0 };
        let silent = FrameMeasure { peak: 0.0, rms: 0.0, dc: 0.0, brightness: 0.0, harmonics: 0, highest: 0, odd: 0.0 };
        let table = TableReading {
            name: "Mine".into(),
            frames: vec![measure, silent],
            undo: 0,
            frame: Some(calmsynth_protocol::FrameReading {
                frame: 1,
                amplitudes: vec![0.25, 0.0, 1.0],
                phases: vec![0.0, 0.0, 0.25],
                points: Vec::new(),
            }),
            reads_as: calmsynth_protocol::TableReads::Wave,
            reference: None,
            said: Vec::new(),
        };
        assert_eq!(
            table_lines("WT1", &table),
            [
                "table \"Mine\" of \"WT1\": 2 frames",
                "frame 1: peak 1, RMS 0.5, crest 6.021 dB, brightness 1.5, 2 harmonics, highest 3, odd share 1",
                "frame 2: silent",
            ]
        );
        assert_eq!(
            frame_lines("WT1", &table, Some(2), Some(100.0)),
            [
                "frame 1 of 2 in table \"Mine\" of \"WT1\": peak 1, RMS 0.5, crest 6.021 dB, brightness 1.5, 2 harmonics, highest 3, odd share 1",
                "frame 1 harmonics, loudest first: 3 (300 Hz) at 1 phase 0.25; 1 (100 Hz) at 0.25",
                "frame 1 harmonics in order: 1 (100 Hz) at 0.25; 2 (200 Hz) at 0",
            ]
        );
    }

    #[test]
    fn the_neighbours_are_worded_by_how_far_they_move_together() {
        assert!(neighbours_in_words(0.7).starts_with("broad shapes sliding"));
        assert!(neighbours_in_words(0.05).starts_with("harmonics flickering alone"));
        assert!(neighbours_in_words(0.35).starts_with("harmonics partly"));
        // A still saw: no wobble, and nothing to correlate.
        let frames: Vec<Vec<(f64, f64)>> =
            (0..64).map(|_| (1..=256).map(|h| (1.0 / h as f64, 0.0)).collect()).collect();
        let lines = history_lines("still", 1, 64, &calmsynth_wavetables::history::history(&frames));
        assert!(lines.iter().any(|line| line.contains("nothing moves at 32 to 63")), "{lines:?}");
        assert!(
            lines.iter().any(|line| line.contains("the level 0.0 dB, the phase 0.00 radians, the wobble nothing")),
            "{lines:?}"
        );
        assert!(against_line(std::path::Path::new("a.wav"), f64::NAN).contains("nothing to compare"));
    }
}
