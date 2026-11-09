//! Airwindows' effects as Surge XT carries them, each its own kind of module (Rory, 4 November
//! 2026), in the airwindows category with a branch for each of Surge's groups. Every one is this
//! module, [`Airwindows`], made for one of calmsynth_dsp::airwindows' effects: the effects differ
//! only in their arithmetic and their parameters, which the dsp side lists, so one module serves
//! them all, as Surge's one AirWindowsEffect does.
//!
//! Each parameter is an input in the plugin's own units, 0 to 1, unless the plugin's display shows
//! a natural unit plainly (dB, Hz, ms), when it is in that unit and the dsp side says how it maps;
//! an integral parameter (Surge's `ct_airwindows_param_integral`, a choice such as Pocket Verbs'
//! type) is a setting. The rests are the plugin's defaults, which Surge takes as its own. They are
//! global and stereo, and not late. calmsynth_dsp::airwindows has how Surge runs them, which a
//! module copies: its parameters smoothed and taken every 4 samples, in blocks of 32 counted from
//! when it was made.
//!
//! Not ported: Surge's own handling around its effects (its silence detection, which stops an
//! effect once its tail has rung out). Where Surge's effect slot leaves an input as the plugin
//! took it, a sample that is not a number is taken as silence here, so it cannot poison the
//! effect's state.
//!
//! Tested in testing/tests/airwindows.rs (every kind the same whatever the host's blocks with its
//! inputs moved, heard, and finite) and in each effect's dsp file.

pub mod library;

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::airwindows::{self, EFFECTS, Info, MOST_PARAMETERS, Parameter, Runner, Unit};

use crate::about::About;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// One Airwindows effect: which of [`EFFECTS`], and the options chosen of its integral
/// parameters (each in its parameter's place; the others' places unused).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Airwindows {
    effect: usize,
    chosen: [usize; MOST_PARAMETERS],
}

impl std::fmt::Debug for Airwindows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Airwindows({}, {:?})", self.info().name, &self.chosen[..self.info().parameters.len()])
    }
}

impl Airwindows {
    /// A new one of effect `effect` of [`EFFECTS`], its choices at their rests.
    pub fn new(effect: usize) -> Self {
        let mut chosen = [0; MOST_PARAMETERS];
        for (place, parameter) in chosen.iter_mut().zip(EFFECTS[effect].parameters) {
            *place = parameter.rest_choice();
        }
        Self { effect, chosen }
    }

    /// The one whose key is `key`.
    pub fn by_key(key: &str) -> Option<Self> {
        EFFECTS.iter().position(|info| info.key == key).map(Self::new)
    }

    pub fn info(&self) -> &'static Info {
        &EFFECTS[self.effect]
    }

    /// The input of the sound, then one for each parameter that is not a choice.
    pub const AUDIO: usize = 0;
}

/// A new one of effect `I` of [`EFFECTS`], as a kind makes it: one function for each effect, as
/// a kind's maker takes nothing.
pub fn make<const I: usize>() -> Arc<dyn ModuleSpec> {
    Arc::new(Airwindows::new(I))
}

/// Each effect's maker, by its place in [`EFFECTS`]: as many as there may be, the first
/// `EFFECTS.len()` of them used.
const MAKERS: [fn() -> Arc<dyn ModuleSpec>; 96] = {
    macro_rules! makers {
        ($($i:literal)*) => { [$(make::<$i>),*] };
    }
    makers!(
        0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
        32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63
        64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95
    )
};

/// Every effect as a kind, in the order of Surge's menu: its groups in order, and within one by
/// its display order.
pub fn kinds() -> Vec<crate::kinds::Kind> {
    assert!(EFFECTS.len() <= MAKERS.len(), "a maker for every effect");
    airwindows::listed()
        .into_iter()
        .map(|info| {
            let place = EFFECTS.iter().position(|other| other.key == info.key).expect("listed from EFFECTS");
            let group = info.category.strip_prefix("airwindows/").unwrap_or(info.category);
            crate::kinds::Kind {
                key: shortnames()[place],
                title: info.title,
                tags: crate::kinds::airwindows_tags(group, true),
                insertable: true,
                make: MAKERS[place],
            }
        })
        .collect()
}

/// Each effect's shortname, by its place in [`EFFECTS`]: Surge's name for it and "(Airwindows
/// port)", "Density (Airwindows port)".
pub fn shortnames() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        EFFECTS.iter().map(|info| &*Box::leak(format!("{} (Airwindows port)", info.title).into_boxed_str())).collect()
    })
}

/// What a new one is named after, by its place in [`EFFECTS`]: its name in lower case, which
/// never ends in a digit, as a new one in a patch is numbered after it.
fn stems() -> &'static [&'static str] {
    static STEMS: OnceLock<Vec<&'static str>> = OnceLock::new();
    STEMS.get_or_init(|| EFFECTS.iter().map(|info| &*Box::leak(info.name.to_lowercase().into_boxed_str())).collect())
}

/// The shortname of the effect a patch or request named `old` by before: its name, as
/// "Density", or its key, "density", from before kinds had shortnames (5 November 2026); or its
/// shortname from before tags, "airwindows ports/saturation/density" (9 November 2026).
pub fn renamed(old: &str) -> Option<&'static str> {
    let last = old.strip_prefix("airwindows ports/").and_then(|path| path.rsplit_once('/')).map(|(_, last)| last);
    EFFECTS
        .iter()
        .position(|info| match last {
            Some(last) => info.name.eq_ignore_ascii_case(last),
            None => info.name == old || info.key == old,
        })
        .map(|place| shortnames()[place])
        .or_else(|| library::renamed(old))
}

/// Each port by its key, and the effect of the library it was ported from, whose post is its
/// description too (Rory, 5 November 2026: Chris's prefaces, verbatim).
const PORTED_FROM: &[(&str, &str)] = &[
    ("ad clip", "ADClip7"),
    ("air", "Air"),
    ("apicolypse", "Apicolypse"),
    ("bass drive", "BassDrive"),
    ("bit glitter", "BitGlitter"),
    ("block party", "BlockParty"),
    ("bright ambience", "BrightAmbience2"),
    ("buss colors", "BussColors4"),
    ("butter comp", "ButterComp2"),
    ("cabs", "Cabs"),
    ("capacitor", "Capacitor"),
    ("chamber", "Chamber"),
    ("chrome oxide", "ChromeOxide"),
    ("cojones", "Cojones"),
    ("compresaturator", "Compresaturator"),
    ("crunchy groove wear", "CrunchyGrooveWear"),
    ("de-bess", "DeBess"),
    ("deck wrecka", "Deckwrecka"),
    ("density", "Density"),
    ("derez", "DeRez2"),
    ("drive", "Drive"),
    ("drum slam", "DrumSlam"),
    ("dub center", "DubCenter"),
    ("dub sub", "DubSub"),
    ("dust bunny", "DustBunny"),
    ("fire amp", "FireAmp"),
    ("focus", "Focus"),
    ("fracture", "Fracture"),
    ("galactic", "Galactic"),
    ("glitch shifter", "GlitchShifter"),
    ("groove wear", "GrooveWear"),
    ("hard vacuum", "HardVacuum"),
    ("hombre", "Hombre"),
    ("infinity", "Infinity"),
    ("iron oxide", "IronOxide5"),
    ("logical", "Logical4"),
    ("loud", "Loud"),
    ("mackeq", "MackEQ"),
    ("mackity", "Mackity"),
    ("matrixverb", "MatrixVerb"),
    ("melt", "Melt"),
    ("mojo", "Mojo"),
    ("nc-17", "NCSeventeen"),
    ("airwindows noise", "Noise"),
    ("nonlinear space", "NonlinearSpace"),
    ("one corner clip", "OneCornerClip"),
    ("pafnuty", "Pafnuty"),
    ("pocket verbs", "PocketVerbs"),
    ("point", "Point"),
    ("pop", "Pop"),
    ("power sag", "PowerSag"),
    ("pressure", "Pressure4"),
    ("pye wacket", "Pyewacket"),
    ("single-ended triode", "SingleEndedTriode"),
    ("slew 1", "Slew"),
    ("slew 2", "Slew2"),
    ("spiral", "Spiral2"),
    ("star child", "StarChild"),
    ("surge", "Surge"),
    ("tape dust", "TapeDust"),
    ("to tape", "ToTape6"),
    ("to vinyl", "ToVinyl4"),
    ("triple spread", "TripleSpread"),
    ("unbox", "UnBox"),
    ("vari-mu", "VariMu"),
    ("verbity", "Verbity"),
    ("voice of the starship", "VoiceOfTheStarship"),
    ("ylowpass", "YLowpass"),
    ("ybandpass", "YBandpass"),
    ("yhighpass", "YHighpass"),
    ("ynotch", "YNotch"),
    ("zlowpass", "ZLowpass2"),
    ("zbandpass", "ZBandpass2"),
    ("zhighpass", "ZHighpass2"),
    ("znotch", "ZNotch2"),
];

/// What a port is: the dsp side's words for it, then Chris Johnson's post about the effect it
/// was ported from, word for word, where the library has one.
fn ported_about(info: &Info) -> &'static str {
    let post = PORTED_FROM
        .iter()
        .find(|&&(key, _)| key == info.key)
        .and_then(|&(_, name)| calmsynth_airwin::effects().iter().find(|effect| effect.name == name))
        .and_then(|effect| effect.doc);
    match post {
        Some(post) => {
            let post = post.trim();
            let post = post.strip_prefix("# ").unwrap_or(post).replace("\r\n", "\n");
            Box::leak(format!("{}\n\nChris Johnson's post about it:\n\n{post}", info.about).into_boxed_str())
        }
        None => info.about,
    }
}

/// What the effect the engine calls `name` is, and each of its parts, for
/// [`about`](crate::about): made from what the dsp side says of it, once.
pub fn about(name: &str) -> Option<&'static About> {
    static ABOUTS: OnceLock<Vec<About>> = OnceLock::new();
    let abouts = ABOUTS.get_or_init(|| {
        EFFECTS
            .iter()
            .zip(shortnames())
            .map(|(info, &shortname)| {
                let mut inputs = vec![("audio", "The sound it works on, stereo.")];
                let mut settings = Vec::new();
                for parameter in info.parameters {
                    match parameter.unit {
                        Unit::Choice(_) => settings.push((parameter.name, parameter.about)),
                        _ => inputs.push((parameter.name, parameter.about)),
                    }
                }
                About {
                    name: shortname,
                    text: ported_about(info),
                    inputs: Vec::leak(inputs),
                    outputs: &[("audio", "The sound, through the effect.")],
                    settings: Vec::leak(settings),
                }
            })
            .collect()
    });
    abouts.iter().find(|about| about.name == name)
}

impl ModuleSpec for Airwindows {
    fn name(&self) -> &'static str {
        shortnames()[self.effect]
    }

    fn short_name(&self) -> &'static str {
        stems()[self.effect]
    }

    fn settings(&self) -> Vec<Setting> {
        self.info()
            .parameters
            .iter()
            .zip(self.chosen)
            .filter_map(|(parameter, chosen)| match parameter.unit {
                Unit::Choice(options) => Some(Setting {
                    category: "",
                    name: parameter.name,
                    value: SettingValue::Choice { chosen: chosen.min(options.len() - 1), options },
                }),
                _ => None,
            })
            .collect()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let place = self
            .info()
            .parameters
            .iter()
            .position(|parameter| parameter.name == name && matches!(parameter.unit, Unit::Choice(_)))
            .ok_or(EditError::NoSuchSetting)?;
        let Unit::Choice(options) = self.info().parameters[place].unit else { unreachable!() };
        let mut changed = *self;
        changed.chosen[place] = change.choice(options)?;
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![Input::audio("audio")];
        for parameter in self.info().parameters {
            match parameter.unit {
                Unit::Choice(_) => {}
                Unit::Plain => {
                    inputs.push(Input::parameter(parameter.name, parameter.rest, Combines::Adds).range(0.0, 1.0));
                }
                Unit::Natural { unit, lowest, highest, from_plain, .. } => inputs.push(
                    Input::parameter(parameter.name, from_plain(parameter.rest), Combines::Adds)
                        .unit(unit)
                        .range(lowest, highest),
                ),
            }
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<AirwindowsVoice>::memory(voices) + voices * (self.info().memory)(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let info = self.info();
        // Each parameter's input, or for a choice Surge's value of the option chosen.
        let mut ports = [None; MOST_PARAMETERS];
        let mut fixed = [0.0; MOST_PARAMETERS];
        let mut port = Airwindows::AUDIO + 1;
        for (i, parameter) in info.parameters.iter().enumerate() {
            match parameter.unit {
                Unit::Choice(options) => fixed[i] = Parameter::choice_value(options, self.chosen[i]),
                _ => {
                    ports[i] = Some(port);
                    port += 1;
                }
            }
        }
        let sample_rate = config.sample_rate;
        Each::build(numbering.count, || AirwindowsVoice {
            runner: Runner::new(info, sample_rate),
            info,
            ports,
            values: fixed,
        })
    }
}

struct AirwindowsVoice {
    runner: Runner,
    info: &'static Info,
    ports: [Option<usize>; MOST_PARAMETERS],
    /// The parameters' values from 0 to 1 at the last block's start; a choice's never change.
    values: [f32; MOST_PARAMETERS],
}

impl Voice for AirwindowsVoice {
    /// Heard again after standing still, it forgets its tail.
    fn ended(&mut self) {
        self.runner.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Airwindows::AUDIO);
        let count = self.info.parameters.len();
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            if self.runner.wants_values() {
                for i in 0..count {
                    if let Some(port) = self.ports[i] {
                        self.values[i] = self.info.parameters[i].plain_of(inputs.mono(port)[at]);
                    }
                }
            }
            let [l, r] = self.runner.next([sound[0][at], sound[1][at]], &self.values[..count]);
            left[at] = l;
            right[at] = r;
        }
    }
}
