//! Every Airwindows effect, Chris Johnson's, from airwin2rack's library (calmsynth_airwin), each
//! its own kind in the airwindows category with a branch for each of Airwindows Consolidated's
//! categories (Rory, 5 November 2026: the library beside the Rust ports, so that Chris's new
//! effects come with an update of the submodule). Each is [`Library`], made for one effect of the
//! registry, as the ports are each [`super::Airwindows`].
//!
//! Each parameter is an input from 0 to 1, as the plugin's own knob is, resting where a new one
//! of it rests; the plugin's display of it is not shown, as the plugin alone knows what it means.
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
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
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
                Listed { shortname: leak(shortname), stem: leak(stem), inputs }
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
                for (parameter, &input) in effect.parameters.iter().zip(&listed.inputs) {
                    let shown = match parameter.label.as_str() {
                        "" => parameter.display.clone(),
                        label => format!("{} {label}", parameter.display),
                    };
                    let text = format!(
                        "{}'s {} control, from 0 to 1 as its knob turns. A new one has it at {}, which the plugin \
                         shows as {shown}; its description says what it does.",
                        effect.name,
                        parameter.name,
                        trimmed(parameter.default),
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
        for (parameter, &name) in self.effect().parameters.iter().zip(&self.listed().inputs) {
            inputs.push(Input::parameter(name, parameter.default, Combines::Adds).range(0.0, 1.0));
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
        Each::build(numbering.count, || LibraryVoice {
            instance: Instance::new(effect.index, sample_rate),
            count: effect.parameters.len(),
            values: [f32::NAN; MOST_PARAMETERS],
        })
    }
}

struct LibraryVoice {
    instance: Instance,
    count: usize,
    /// What each parameter was last set to, so that it is set again only where it moves.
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
                let value = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
                if value != self.values[i] {
                    self.values[i] = value;
                    self.instance.set(i, value);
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
