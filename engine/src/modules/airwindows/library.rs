//! Every Airwindows effect, Chris Johnson's, from airwin2rack's library (calmsynth_airwin), each
//! its own kind in the airwindows category with a branch for each of Airwindows Consolidated's
//! categories (Rory, 5 November 2026: the library beside the Rust ports, so that Chris's new
//! effects come with an update of the submodule). Each is [`Library`], made for one effect of the
//! registry, as the ports are each [`super::Airwindows`].
//!
//! Each parameter is an input in what the plugin shows for it (Rory, 10 November 2026: "a lot of
//! airwindows plugins ... whose parameters are all measured from 0 to 1"), worked out once by
//! reading the plugin's display of it at 201 places of its knob from 0 to 1 ([`Scale`]): a choice
//! where it shows words, Distortion's mode Density, Drive, Spiral, Mojo, or Dyno; a number in its
//! unit where it shows one rising or falling in a straight line, an output of -12 to 12 dB; one on
//! a curve read backwards where it only rises or only falls, a cutoff in hertz; a few numbers as
//! steps among them, a type 1 to 4; and from 0 to 1 as its knob turns where it shows just that, or
//! anything else. Before format 11 the patch kept the knob, and its step turns rests and the
//! modulations of them into these (patchfile/src/migrate.rs).
//! Its description is Chris's post about it, word for word, as airwin2rack keeps it (Rory, 5
//! November 2026: his prefaces, verbatim), after its one line where it has no post.
//!
//! An effect is played a sample at a time, its parameters set from their inputs before each where
//! they moved: the C++ cannot be stopped partway through a block, and so it is the same whatever
//! the host's blocks, with no latency. Its random state is its own (calmsynth_airwin), so it is the
//! same however many others play. Not done: forgetting its tail when it is heard again after
//! standing still, as the ports do, as making it anew allocates on the audio thread; and its own
//! memory, which the C++ allocates, is not in [`ModuleSpec::memory`], which counts Rust's.
//!
//! Tested in testing/tests/airwindows.rs and by every test of every kind.

use std::sync::{Arc, OnceLock};

use calmsynth_airwin::{Effect, Instance, effects};

use crate::about::About;
use crate::module::{
    Combines, Each, EngineConfig, Input, Lane, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// The most parameters an effect may have.
pub const MOST_PARAMETERS: usize = 48;

/// One effect of the library, by its place in [`effects`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Library {
    effect: usize,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Airwindows library({})", self.effect().name)
    }
}

/// What the engine makes of an effect, made once: its names and its inputs'.
struct Listed {
    shortname: &'static str,
    /// What a new one in a patch is named before its number: its name, and where that ends in a
    /// number, " fx" after it, as "Air3 fx1" and not "Air31".
    stem: &'static str,
    /// Each parameter's input's name: the plugin's own in lower case, made unique.
    inputs: Vec<&'static str>,
    /// Each parameter's units, as the plugin shows it.
    scales: Vec<Scale>,
    /// Each parameter's lane for the host.
    lanes: Vec<Option<&'static Lane>>,
}

/// How many places of a knob from 0 to 1 its display is read at: every 0.005.
const PLACES: usize = 201;

/// How a parameter's input, in what the plugin shows, is its knob from 0 to 1, and back.
#[derive(Debug, Clone, PartialEq)]
pub enum Scale {
    /// The knob itself, shown as itself or as nothing the engine can read.
    Plain,
    /// A number in `unit`, `at_0` with the knob at 0 and `at_0 + across` at 1, in a straight line.
    Linear { at_0: f32, across: f32, unit: &'static str },
    /// A number in `unit` on a curve that only rises or only falls: shown at each place of
    /// [`PLACES`], read between them in straight lines.
    Curve { shown: Vec<f32>, unit: &'static str },
    /// A few numbers in `unit`, 40 at most, one for each run of the knob, in order: whole steps
    /// the plugin takes, as Echojam's select of 0 to 16 is.
    Steps { values: Vec<f32>, runs: Runs, unit: &'static str },
    /// Words, one for each run of the knob, in order; the input is the option's number from 0.
    Choice { options: &'static [&'static str], runs: Runs },
}

/// The runs of a knob that show one thing each, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Runs {
    /// Halfway between the first place and the last of each run: the knob set for it.
    middles: Vec<f32>,
    /// Halfway between the last place of each run and the first of the next.
    edges: Vec<f32>,
}

impl Runs {
    /// The runs of `shown`, read at each of [`PLACES`]; nothing where one thing is shown in two
    /// runs apart, which is no list of options.
    fn of<T: PartialEq>(shown: &[T]) -> Option<(Vec<&T>, Runs)> {
        let place = |k: usize| k as f32 / (shown.len() - 1) as f32;
        let (mut firsts, mut middles, mut edges) = (Vec::new(), Vec::new(), Vec::new());
        let mut start = 0;
        for k in 1..=shown.len() {
            if k == shown.len() || shown[k] != shown[start] {
                if firsts.contains(&&shown[start]) {
                    return None;
                }
                firsts.push(&shown[start]);
                middles.push((place(start) + place(k - 1)) / 2.0);
                if k < shown.len() {
                    edges.push((place(k - 1) + place(k)) / 2.0);
                }
                start = k;
            }
        }
        Some((firsts, Runs { middles, edges }))
    }

    /// Which run a knob is in.
    fn run(&self, knob: f32) -> usize {
        self.edges.iter().take_while(|&&edge| edge <= knob).count()
    }
}

/// A unit as the engine says it, from the label the plugin gives: "hz" as "Hz", "sec" as
/// "seconds"; a label that is a number, or a word naming the control and not a unit, as nothing.
fn unit_of(label: &str) -> &'static str {
    match label.trim() {
        "hz" | "Hz" | "HZ" => "Hz",
        "khz" | "Khz" | "kHz" | "KHz" => "kHz",
        "sec" | "secs" | "s" => "seconds",
        "ms" => "milliseconds",
        "semi" => "semitones",
        "sa" => "samples",
        "db" | "dB" | "DB" => "dB",
        label if label.parse::<f32>().is_ok() || label.starts_with('/') => "",
        "High" | "Mid" | "Low" | "Wet" | "eq" | "freq" | "dyn" | "Ess" => "",
        label => leak(label.to_string()),
    }
}

impl Scale {
    /// What a parameter is, from its display at each of [`PLACES`] of its knob and its label.
    pub fn read(shown: &[String], label: &str) -> Scale {
        let numbers: Vec<Option<f32>> =
            shown.iter().map(|text| text.trim().parse::<f32>().ok().filter(|x| x.is_finite())).collect();
        if numbers.iter().all(Option::is_none) {
            return match Runs::of(shown) {
                Some((options, runs)) if options.len() > 1 => Scale::Choice {
                    options: Vec::leak(options.into_iter().map(|option| leak(option.trim().to_string())).collect()),
                    runs,
                },
                _ => Scale::Plain,
            };
        }
        let Some(numbers) = numbers.into_iter().collect::<Option<Vec<f32>>>() else {
            return Scale::Plain;
        };
        let unit = unit_of(label);
        let bits: Vec<u32> = numbers.iter().map(|x| x.to_bits()).collect();
        if let Some((values, runs)) = Runs::of(&bits)
            && (2..=40).contains(&values.len())
        {
            return Scale::Steps { values: values.into_iter().map(|&bits| f32::from_bits(bits)).collect(), runs, unit };
        }
        let last = numbers.len() - 1;
        let (at_0, across) = (numbers[0], numbers[last] - numbers[0]);
        if across == 0.0 {
            return Scale::Plain;
        }
        let off = numbers
            .iter()
            .enumerate()
            .map(|(k, &x)| (x - (at_0 + across * k as f32 / last as f32)).abs())
            .fold(0.0, f32::max);
        // A display rounded coarsely, a drive in whole percent, is off a straight line by half
        // its rounding at most.
        let rounding = numbers
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .filter(|&step| step > 0.0)
            .fold(f32::INFINITY, f32::min);
        let rounding = if rounding.is_finite() && numbers.iter().all(|x| x.fract() == 0.0) { rounding } else { 0.0 };
        if off <= (0.002 * across.abs()).max(rounding / 2.0 + 1e-4) + 1e-4 {
            return if at_0.abs() < 1e-4 && (across - 1.0).abs() < 1e-4 && unit.is_empty() {
                Scale::Plain
            } else {
                Scale::Linear { at_0, across, unit }
            };
        }
        let rises = numbers.windows(2).all(|pair| pair[1] >= pair[0]);
        let falls = numbers.windows(2).all(|pair| pair[1] <= pair[0]);
        if rises || falls { Scale::Curve { shown: numbers, unit } } else { Scale::Plain }
    }

    /// The input's value, in what the plugin shows, at a knob from 0 to 1.
    pub fn shown(&self, knob: f32) -> f32 {
        let knob = if knob.is_finite() { knob.clamp(0.0, 1.0) } else { 0.0 };
        match self {
            Scale::Plain => knob,
            Scale::Linear { at_0, across, .. } => at_0 + across * knob,
            Scale::Curve { shown, .. } => {
                let at = knob * (shown.len() - 1) as f32;
                let below = (at.floor() as usize).min(shown.len() - 2);
                let share = at - below as f32;
                shown[below] + (shown[below + 1] - shown[below]) * share
            }
            Scale::Steps { values, runs, .. } => values[runs.run(knob)],
            Scale::Choice { runs, .. } => runs.run(knob) as f32,
        }
    }

    /// The knob from 0 to 1 the input's value, in what the plugin shows, sets: held to the ends,
    /// the nearest of steps or options, and the middle of where a curve stands still at it.
    pub fn knob(&self, value: f32) -> f32 {
        let value = if value.is_finite() { value } else { self.shown(0.0) };
        match self {
            Scale::Plain => value.clamp(0.0, 1.0),
            Scale::Linear { at_0, across, .. } => ((value - at_0) / across).clamp(0.0, 1.0),
            Scale::Curve { shown, .. } => {
                let last = shown.len() - 1;
                let sign = if shown[last] >= shown[0] { 1.0 } else { -1.0 };
                let (value, at) = (sign * value, |k: usize| sign * shown[k]);
                if value <= at(0) {
                    return 0.0;
                }
                if value >= at(last) {
                    return 1.0;
                }
                // The places at it or past it, and at it or before it.
                let first_up = (0..=last).find(|&k| at(k) >= value).expect("below the last");
                let last_down = (0..=last).rev().find(|&k| at(k) <= value).expect("above the first");
                let place = |k: f32| k / last as f32;
                if first_up <= last_down {
                    place((first_up + last_down) as f32 / 2.0)
                } else {
                    let (low, high) = (last_down, first_up);
                    place(low as f32 + (value - at(low)) / (at(high) - at(low)))
                }
            }
            Scale::Steps { values, runs, .. } => {
                let nearest = (0..values.len())
                    .min_by(|&a, &b| (values[a] - value).abs().total_cmp(&(values[b] - value).abs()))
                    .expect("steps");
                runs.middles[nearest]
            }
            Scale::Choice { runs, .. } => runs.middles[(value.round().max(0.0) as usize).min(runs.middles.len() - 1)],
        }
    }

    /// The host's lane for it: the plugin's knob, so a lane draws as the plugin's does and one
    /// drawn before its units were the knob means what it did; none for the knob itself.
    fn lane(&self) -> Option<&'static Lane> {
        if *self == Scale::Plain {
            return None;
        }
        let places = (0..PLACES).map(|k| self.shown(k as f32 / (PLACES - 1) as f32)).collect();
        let stepped = matches!(self, Scale::Steps { .. } | Scale::Choice { .. });
        Some(Box::leak(Box::new(Lane { places, stepped })))
    }

    /// The input for the parameter called `name`, resting where a knob at `default` is, its lane
    /// `lane`.
    fn input(&self, name: &'static str, default: f32, lane: Option<&'static Lane>) -> Input {
        let rest = self.shown(default);
        let plain = Input { lane, ..Input::parameter(name, rest, Combines::Adds) };
        match self {
            Scale::Plain => plain.range(0.0, 1.0),
            Scale::Linear { unit, .. } | Scale::Curve { unit, .. } => {
                let (a, b) = (self.shown(0.0), self.shown(1.0));
                let (lowest, highest) = (a.min(b), a.max(b));
                let reach = (highest - lowest) * 0.1;
                Input { unit, ..plain.range(lowest, highest).depth(-reach, reach) }
            }
            Scale::Steps { values, unit, .. } => {
                let lowest = values.iter().copied().fold(f32::INFINITY, f32::min);
                let highest = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let mut sorted = values.clone();
                sorted.sort_by(f32::total_cmp);
                let gap = sorted.windows(2).map(|pair| pair[1] - pair[0]).fold(f32::INFINITY, f32::min);
                Input { unit, ..plain.range(lowest, highest).depth(0.0, gap).nudged_by(gap).stepping() }
            }
            Scale::Choice { options, .. } => plain.choosing(options),
        }
    }

    /// How it is said in an input's description.
    fn said(&self) -> String {
        let unit = |unit: &str| if unit.is_empty() { String::new() } else { format!(" {unit}") };
        match self {
            Scale::Plain => "from 0 to 1 as its knob turns".into(),
            Scale::Linear { unit: u, .. } | Scale::Curve { unit: u, .. } => {
                let curve = if matches!(self, Scale::Curve { .. }) { ", along the plugin's own curve" } else { "" };
                format!(
                    "from {} to {}{}{curve}, as the plugin shows it",
                    trimmed(self.shown(0.0)),
                    trimmed(self.shown(1.0)),
                    unit(u)
                )
            }
            Scale::Steps { values, unit: u, .. } => format!(
                "one of {}{}, as the plugin shows it",
                values.iter().map(|&value| trimmed(value)).collect::<Vec<_>>().join(", "),
                unit(u)
            ),
            Scale::Choice { options, .. } => format!("a choice of {}", options.join(", ")),
        }
    }
}

/// Each parameter's display at every one of [`PLACES`], and its label, read from one instance.
fn read_scales(effect: &Effect) -> Vec<Scale> {
    let mut instance = Instance::new(effect.index, 48_000.0);
    effect
        .parameters
        .iter()
        .enumerate()
        .map(|(p, parameter)| {
            let shown: Vec<String> = (0..PLACES)
                .map(|k| {
                    instance.set(p, k as f32 / (PLACES - 1) as f32);
                    instance.display(p)
                })
                .collect();
            instance.set(p, parameter.default);
            Scale::read(&shown, &parameter.label)
        })
        .collect()
}

/// The scale of the input called `input` of the library's kind called `kind`, and where a new
/// one's knob is, for the patch file's step to format 11; nothing where there is no such effect
/// or input.
pub fn scale(kind: &str, input: &str) -> Option<(&'static Scale, f32)> {
    let at = listed().iter().position(|listed| listed.shortname == kind)?;
    let parameter = listed()[at].inputs.iter().position(|&name| name == input)?;
    Some((&listed()[at].scales[parameter], effects()[at].parameters[parameter].default))
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Each effect's names, by its place in [`effects`].
fn listed() -> &'static [Listed] {
    static LISTED: OnceLock<Vec<Listed>> = OnceLock::new();
    LISTED.get_or_init(|| {
        effects()
            .iter()
            .map(|effect| {
                assert!(effect.parameters.len() <= MOST_PARAMETERS, "{} has too many parameters", effect.name);
                let shortname = format!("{} (Airwindows)", effect.name);
                let stem = if effect.name.ends_with(|c: char| c.is_ascii_digit()) {
                    format!("{} fx", effect.name)
                } else {
                    effect.name.to_string()
                };
                let mut inputs: Vec<&'static str> = Vec::new();
                for (i, parameter) in effect.parameters.iter().enumerate() {
                    let mut name = parameter.name.to_lowercase();
                    if name.is_empty() || name == "audio" {
                        name = format!("parameter {}", i + 1);
                    }
                    let mut unique = name.clone();
                    let mut n = 2;
                    while inputs.contains(&unique.as_str()) {
                        unique = format!("{name} {n}");
                        n += 1;
                    }
                    inputs.push(leak(unique));
                }
                let scales = read_scales(effect);
                let lanes = scales.iter().map(Scale::lane).collect();
                Listed { shortname: leak(shortname), stem: leak(stem), inputs, scales, lanes }
            })
            .collect()
    })
}

impl Library {
    pub fn new(effect: usize) -> Self {
        Self { effect }
    }

    pub fn effect(&self) -> &'static Effect {
        &effects()[self.effect]
    }

    fn listed(&self) -> &'static Listed {
        &listed()[self.effect]
    }

    /// The input of the sound, then one for each parameter.
    pub const AUDIO: usize = 0;
}

/// A new one of effect `I`, as a kind makes it.
fn make<const I: usize>() -> Arc<dyn ModuleSpec> {
    Arc::new(Library::new(I))
}

/// Each effect's maker, by its place in [`effects`]: room for the library to grow, the first
/// `effects().len()` used.
const MAKERS: [fn() -> Arc<dyn ModuleSpec>; 1024] = {
    let mut makers: [fn() -> Arc<dyn ModuleSpec>; 1024] = [make::<0>; 1024];
    macro_rules! fill {
        ($($n:literal)*) => { $( fill!(@ $n); )* };
        (@ $n:literal) => {
            fill!(@@ $n 0); fill!(@@ $n 1); fill!(@@ $n 2); fill!(@@ $n 3);
            fill!(@@ $n 4); fill!(@@ $n 5); fill!(@@ $n 6); fill!(@@ $n 7);
        };
        (@@ $n:literal $m:literal) => {
            fill!(@@@ $n $m 0); fill!(@@@ $n $m 1); fill!(@@@ $n $m 2); fill!(@@@ $n $m 3);
            fill!(@@@ $n $m 4); fill!(@@@ $n $m 5); fill!(@@@ $n $m 6); fill!(@@@ $n $m 7);
        };
        (@@@ $n:literal $m:literal $k:literal) => {
            makers[$n * 64 + $m * 8 + $k] = make::<{ $n * 64 + $m * 8 + $k }>;
        };
    }
    fill!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
    makers
};

/// Every effect as a kind, by category in alphabetical order, and within one in Chris's order,
/// his first first.
pub fn kinds() -> Vec<crate::kinds::Kind> {
    assert!(effects().len() <= MAKERS.len(), "a maker for every effect");
    let mut order: Vec<&Effect> = effects().iter().collect();
    order.sort_by_key(|effect| (effect.category.to_lowercase(), effect.chris_order, effect.name.to_lowercase()));
    order
        .into_iter()
        .map(|effect| crate::kinds::Kind {
            key: listed()[effect.index].shortname,
            title: effect.name,
            tags: crate::kinds::airwindows_tags(&effect.category.to_lowercase(), false),
            insertable: true,
            make: MAKERS[effect.index],
        })
        .collect()
}

/// The shortname of the effect a patch named `old` by before tags (9 November 2026):
/// "airwindows/", its category, and its name, in lower case, "airwindows/ambience/galactic".
pub fn renamed(old: &str) -> Option<&'static str> {
    let (_, last) = old.strip_prefix("airwindows/")?.rsplit_once('/')?;
    effects()
        .iter()
        .find(|effect| effect.name.eq_ignore_ascii_case(last))
        .map(|effect| listed()[effect.index].shortname)
}

/// What the effect the engine calls `name` is, and each of its parts, for
/// [`about`](crate::about): made once.
pub fn about(name: &str) -> Option<&'static About> {
    static ABOUTS: OnceLock<Vec<About>> = OnceLock::new();
    let abouts = ABOUTS.get_or_init(|| {
        effects()
            .iter()
            .zip(listed())
            .map(|(effect, listed)| {
                let mut inputs = vec![("audio", "The sound it works on, stereo.")];
                for ((parameter, &input), scale) in effect.parameters.iter().zip(&listed.inputs).zip(&listed.scales) {
                    let shown = match parameter.label.as_str() {
                        "" => parameter.display.clone(),
                        label => format!("{} {label}", parameter.display),
                    };
                    let text = format!(
                        "{}'s {} control, {}. A new one has it where the plugin shows {shown}; its description \
                         says what it does.",
                        effect.name,
                        parameter.name,
                        scale.said(),
                    );
                    inputs.push((input, leak(text)));
                }
                About {
                    name: listed.shortname,
                    text: description(effect),
                    inputs: Vec::leak(inputs),
                    outputs: &[("audio", "The sound, through the effect.")],
                    settings: &[],
                }
            })
            .collect()
    });
    abouts.iter().find(|about| about.name == name)
}

/// A number as briefly as it is: "0.5", "1".
fn trimmed(value: f32) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Chris's post, its first line without airwin2rack's heading mark; or where there is none, his
/// one line.
fn description(effect: &Effect) -> &'static str {
    match effect.doc {
        Some(doc) => {
            let doc = doc.trim();
            leak(doc.strip_prefix("# ").unwrap_or(doc).replace("\r\n", "\n"))
        }
        None => effect.what,
    }
}

impl ModuleSpec for Library {
    fn name(&self) -> &'static str {
        self.listed().shortname
    }

    fn short_name(&self) -> &'static str {
        self.listed().stem
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        let listed = self.listed();
        for (((parameter, &name), scale), &lane) in
            self.effect().parameters.iter().zip(&listed.inputs).zip(&listed.scales).zip(&listed.lanes)
        {
            inputs.push(scale.input(name, parameter.default, lane));
        }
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LibraryVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let effect = self.effect();
        let sample_rate = config.sample_rate as f32;
        let scales = &self.listed().scales;
        Each::build(numbering.count, || LibraryVoice {
            instance: Instance::new(effect.index, sample_rate),
            count: effect.parameters.len(),
            scales,
            values: [f32::NAN; MOST_PARAMETERS],
        })
    }
}

struct LibraryVoice {
    instance: Instance,
    count: usize,
    /// Each parameter's, its input to its knob.
    scales: &'static [Scale],
    /// What each parameter's input last heard, so that it is set again only where it moves.
    values: [f32; MOST_PARAMETERS],
}

impl Voice for LibraryVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Library::AUDIO);
        let mut parameters: [&[f32]; MOST_PARAMETERS] = [&[]; MOST_PARAMETERS];
        for (i, parameter) in parameters.iter_mut().enumerate().take(self.count) {
            *parameter = inputs.mono(Library::AUDIO + 1 + i);
        }
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            for i in 0..self.count {
                let value = parameters[i][at];
                if value.to_bits() != self.values[i].to_bits() {
                    self.values[i] = value;
                    self.instance.set(i, self.scales[i].knob(value));
                }
            }
            let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
            let (mut l, mut r) = ([finite(sound[0][at])], [finite(sound[1][at])]);
            let (mut out_l, mut out_r) = ([0.0], [0.0]);
            self.instance.process([&mut l, &mut r], [&mut out_l, &mut out_r]);
            left[at] = finite(out_l[0]);
            right[at] = finite(out_r[0]);
        }
    }
}
