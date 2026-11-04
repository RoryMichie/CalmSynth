//! Airwindows' effects as Surge XT carries them: Chris Johnson's plugins (MIT licence; CREDITS.md,
//! section 7), ported from the copies in Surge's libs/airwindows/src, each a file of its own here,
//! and run as Surge's AirWindowsEffect runs them (src/common/dsp/effects/airwindows/
//! AirWindowsEffect.cpp).
//!
//! Each effect is a struct holding what the plugin's class holds, its state and its parameters A,
//! B, C... from 0 to 1, with the plugin's `processReplacing` split in three ([`Effect`]): what it
//! works out before its loop over the samples (`begin`), one turn of that loop (`sample`), and
//! anything after it (`end`). The plugin takes and gives floats and works in doubles between;
//! so does a port, with its own floating-point dither where the plugin has it, its random state
//! (`fpdL`, `fpdR`) seeded as [`common::seeds`] says.
//!
//! Surge calls an Airwindows effect so ([`Runner`] does the same):
//!
//! ```text
//! every block of 32 samples (BLOCK_SIZE), at the host's rate:
//!     for each of 8 sub-blocks of 4 samples:
//!         for each parameter i:
//!             lag_i.newValue(clamp01(control_i))       one-pole smoother, rate 0.004 * 4
//!             setParameter(i, integral ? 0.005 + 0.99 * choice / most : lag_i.v)
//!             lag_i.process()                          v = v (1 - 0.016) + target 0.016
//!         processReplacing(4 samples)
//! ```
//!
//! so each parameter moves by steps every 4 samples and glides, a one-pole lag with a time
//! constant of 62.5 sub-blocks (250 samples, 5.7 ms at 44.1 kHz). Its lag starts at 0, as Surge's
//! does when the effect is made, so that its parameters glide up from 0 to where they are set in
//! the first few milliseconds; Surge runs an effect from when its patch loads, on silence, so by
//! the time a note is played they are there. An integral parameter (a choice, such as Pocket Verbs' type)
//! is taken at once, as `0.005 + 0.99 * choice / most`, Surge's `get_value_f01` of an integer.
//! Surge flushes any input sample of 2e-15 or less to 0 first for DeRez alone (its #4900);
//! [`Info::flush_denormals`] says which.
//!
//! The effects are listed in [`EFFECTS`], each with what the engine's module for it needs: its
//! names, its branch of the player's list (one for each of Surge's groups), its place in Surge's
//! menu, and its parameters with their rests, the plugin's own defaults.

pub mod common;

// Batch 0.
pub mod galactic;
pub mod mojo;

// Batch 1.
pub mod ad_clip;
pub mod block_party;
pub mod butter_comp;
pub mod compresaturator;
pub mod drum_slam;
pub mod logical;
pub mod one_corner_clip;
pub mod point;
pub mod pop;
pub mod pressure;
pub mod pye_wacket;
pub mod slew;
pub mod slew_two;
pub mod surge;
pub mod vari_mu;

// Batch 2.
pub mod air;
pub mod apicolypse;
pub mod bass_drive;
pub mod bit_glitter;
pub mod capacitor;
pub mod cojones;
pub mod density;
pub mod derez;
pub mod drive;
pub mod focus;
pub mod fracture;
pub mod hard_vacuum;
pub mod iron_oxide;
pub mod loud;
pub mod nc_seventeen;
pub mod single_ended_triode;
pub mod spiral;
pub mod to_tape;
pub mod unbox;

// Batch 3.
pub mod bright_ambience;
pub mod chamber;
pub mod de_bess;
pub mod hombre;
pub mod infinity;
pub mod matrix_verb;
pub mod melt;
pub mod nonlinear_space;
pub mod star_child;
pub mod verbity;

// Batch 4.
pub mod pocket_verbs;

// Batch 5.
pub mod buss_colors;
pub mod chrome_oxide;
pub mod crunchy_groove_wear;
pub mod deck_wrecka;
pub mod dust_bunny;
pub mod groove_wear;
pub mod mack_eq;
pub mod mackity;
pub mod noise;
pub mod power_sag;
pub mod tape_dust;
pub mod to_vinyl;
pub mod voice_of_the_starship;

// Batch 6.
pub mod cabs;
pub mod glitch_shifter;

// Batch 7.
pub mod dub_center;
pub mod dub_sub;
pub mod fire_amp;

// Batch 8.
pub mod pafnuty;
pub mod triple_spread;
pub mod y_filters;
pub mod z_filters;

use crate::surge::common::Lag;

/// The most parameters an effect has: Surge's 12 effect parameters but its type.
pub const MOST_PARAMETERS: usize = 11;
/// Samples Surge hands an Airwindows effect at a time: its block of 32 in 8.
pub const SUB_BLOCK: usize = 4;
/// Samples between Surge's control values: its BLOCK_SIZE.
pub const BLOCK: usize = 32;
/// The rate of Surge's smoother on each parameter, per sub-block.
pub const LAG_RATE: f32 = 0.004 * SUB_BLOCK as f32;

/// One Airwindows plugin, as a port holds it.
pub trait Effect: Send {
    /// The plugin's `setParameter`: parameter `index` (A is 0) set to `value`, from 0 to 1.
    fn set(&mut self, index: usize, value: f32);
    /// What `processReplacing` works out before its loop over the samples.
    fn begin(&mut self);
    /// One turn of its loop: a sample in, a sample out, in each channel.
    fn sample(&mut self, left: f32, right: f32) -> [f32; 2];
    /// What `processReplacing` does after its loop, where it does anything.
    fn end(&mut self) {}
    /// As it was made, its parameters aside, without allocating: what the engine asks of a
    /// module heard again after standing still.
    fn clear(&mut self);
}

/// How a parameter is shown to the player.
#[derive(Clone, Copy, Debug)]
pub enum Unit {
    /// From 0 to 1, as the plugin takes it.
    Plain,
    /// One of a few, an integral parameter in Surge: the options in order, the first being 0.
    Choice(&'static [&'static str]),
    /// In a natural unit the plugin's display shows plainly (dB, Hz, ms): from `lowest` to
    /// `highest`, with `to_plain` taking a value in it to the plugin's 0 to 1 and `from_plain`
    /// back.
    Natural { unit: &'static str, lowest: f32, highest: f32, to_plain: fn(f32) -> f32, from_plain: fn(f32) -> f32 },
}

/// One of an effect's parameters.
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    /// Its name as the engine's input or setting has it: the plugin's own, in lower case.
    pub name: &'static str,
    /// Where it rests, from 0 to 1: the plugin's default, which Surge takes as its own. For a
    /// choice, `choice / most` (rounded down to the option, as Surge's integer is).
    pub rest: f32,
    pub unit: Unit,
    /// What it is, for the player.
    pub about: &'static str,
}

impl Parameter {
    /// A parameter from 0 to 1.
    pub const fn plain(name: &'static str, rest: f32, about: &'static str) -> Self {
        Self { name, rest, unit: Unit::Plain, about }
    }

    /// A choice of `options`, resting at the option `rest`.
    pub const fn choice(
        name: &'static str,
        rest: usize,
        options: &'static [&'static str],
        about: &'static str,
    ) -> Self {
        let most = if options.len() > 1 { options.len() - 1 } else { 1 };
        Self { name, rest: rest as f32 / most as f32, unit: Unit::Choice(options), about }
    }

    /// For a choice, the option it rests at.
    pub fn rest_choice(&self) -> usize {
        match self.unit {
            Unit::Choice(options) => ((self.rest * (options.len() - 1) as f32).round() as usize).min(options.len() - 1),
            _ => 0,
        }
    }

    /// The value Surge hands the plugin for option `chosen` of a choice: its `get_value_f01`.
    pub fn choice_value(options: &[&str], chosen: usize) -> f32 {
        let most = options.len().saturating_sub(1).max(1);
        0.005 + 0.99 * (chosen.min(most) as f32) / most as f32
    }

    /// A value in the player's units taken to the plugin's 0 to 1, held there; anything not a
    /// number is taken as the rest.
    pub fn plain_of(&self, value: f32) -> f32 {
        let plain = match self.unit {
            Unit::Natural { to_plain, .. } => to_plain(value),
            _ => value,
        };
        if plain.is_finite() { plain.clamp(0.0, 1.0) } else { self.rest }
    }
}

/// An effect, listed.
#[derive(Clone, Copy)]
pub struct Info {
    /// What a request names it by, Surge's name in lower case: "pocket verbs".
    pub key: &'static str,
    /// What the engine calls it: Surge's name, but where that would be the name of another kind
    /// or ends in a digit (modules are numbered after the name).
    pub name: &'static str,
    /// What the player's list calls it: Surge's name.
    pub title: &'static str,
    /// Its branch of the player's list: "airwindows/" and Surge's group in lower case, Surge's
    /// "Saturation And More" being "saturation".
    pub category: &'static str,
    /// Its place in Surge's menu within its group (the registry's display order).
    pub order: u32,
    /// What it is, for the player.
    pub about: &'static str,
    pub parameters: &'static [Parameter],
    /// Whether Surge flushes input samples of 2e-15 or less to 0 before it.
    pub flush_denormals: bool,
    /// A new one at the sample rate, as the plugin's constructor makes it.
    pub make: fn(f64) -> Box<dyn Effect>,
    /// The bytes `make` allocates at the sample rate, its box with what it holds.
    pub memory: fn(f64) -> usize,
}

impl std::fmt::Debug for Info {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

/// Surge's groups, as the branches of the player's list, in the order of Surge's menu (which
/// sorts them by name).
pub const GROUPS: &[&str] = &[
    "airwindows/ambience",
    "airwindows/clipping",
    "airwindows/dynamics",
    "airwindows/filter",
    "airwindows/lo-fi",
    "airwindows/noise",
    "airwindows/pitch",
    "airwindows/saturation",
    "airwindows/stereo",
    "airwindows/tape",
];

/// Every effect ported, in no order: [`listed`] has them in the player's.
pub static EFFECTS: &[Info] = &[
    // Batch 0.
    galactic::INFO,
    mojo::INFO,
    // Batch 1.
    logical::INFO,
    compresaturator::INFO,
    pop::INFO,
    drum_slam::INFO,
    point::INFO,
    butter_comp::INFO,
    pressure::INFO,
    ad_clip::INFO,
    block_party::INFO,
    pye_wacket::INFO,
    surge::INFO,
    vari_mu::INFO,
    one_corner_clip::INFO,
    slew::INFO,
    slew_two::INFO,
    // Batch 2.
    to_tape::INFO,
    capacitor::INFO,
    nc_seventeen::INFO,
    drive::INFO,
    derez::INFO,
    iron_oxide::INFO,
    bit_glitter::INFO,
    density::INFO,
    air::INFO,
    apicolypse::INFO,
    bass_drive::INFO,
    cojones::INFO,
    focus::INFO,
    fracture::INFO,
    hard_vacuum::INFO,
    loud::INFO,
    spiral::INFO,
    unbox::INFO,
    single_ended_triode::INFO,
    // Batch 3.
    bright_ambience::INFO,
    matrix_verb::INFO,
    chamber::INFO,
    melt::INFO,
    star_child::INFO,
    infinity::INFO,
    verbity::INFO,
    hombre::INFO,
    de_bess::INFO,
    nonlinear_space::INFO,
    // Batch 4.
    pocket_verbs::INFO,
    // Batch 5.
    to_vinyl::INFO,
    crunchy_groove_wear::INFO,
    groove_wear::INFO,
    deck_wrecka::INFO,
    dust_bunny::INFO,
    noise::INFO,
    voice_of_the_starship::INFO,
    buss_colors::INFO,
    mackity::INFO,
    mack_eq::INFO,
    tape_dust::INFO,
    chrome_oxide::INFO,
    power_sag::INFO,
    // Batch 6.
    glitch_shifter::INFO,
    cabs::INFO,
    // Batch 7.
    fire_amp::INFO,
    dub_sub::INFO,
    dub_center::INFO,
    // Batch 8.
    triple_spread::INFO,
    pafnuty::INFO,
    y_filters::YLOWPASS,
    y_filters::YBANDPASS,
    y_filters::YHIGHPASS,
    y_filters::YNOTCH,
    z_filters::ZLOWPASS,
    z_filters::ZBANDPASS,
    z_filters::ZHIGHPASS,
    z_filters::ZNOTCH,
];

/// The effects in the order of Surge's menu: by group, then by its display order within one.
pub fn listed() -> Vec<&'static Info> {
    let mut all: Vec<&'static Info> = EFFECTS.iter().collect();
    all.sort_by_key(|info| (GROUPS.iter().position(|&g| g == info.category).unwrap_or(GROUPS.len()), info.order));
    all
}

/// An effect run as Surge runs it: its parameters smoothed and handed it every 4 samples, and its
/// block of 32 counted from when it was made, so that it is the same whatever the host's blocks.
pub struct Runner {
    effect: Box<dyn Effect>,
    info: &'static Info,
    lags: [Lag; MOST_PARAMETERS],
    /// The values the parameters are going to, from 0 to 1 (for a choice, Surge's value of it),
    /// taken at the start of each block of 32.
    targets: [f32; MOST_PARAMETERS],
    /// Where it is in Surge's block of 32.
    at: usize,
}

impl Runner {
    /// The effect `info` at `sample_rate`. Allocates what `info.memory` says.
    pub fn new(info: &'static Info, sample_rate: f64) -> Self {
        let mut lags = [Lag::new(LAG_RATE); MOST_PARAMETERS];
        // Surge's AirWindowsEffect sets each lag to 0 when it is made.
        for lag in &mut lags {
            lag.set(0.0);
            lag.instantize();
        }
        Self { effect: (info.make)(sample_rate), info, lags, targets: [0.0; MOST_PARAMETERS], at: 0 }
    }

    /// Whether the next sample starts a block of 32, where [`Runner::next`] reads its values.
    #[inline]
    pub fn wants_values(&self) -> bool {
        self.at == 0
    }

    /// One sample through the effect. `values` are the parameters' values from 0 to 1, a choice's
    /// as [`Parameter::choice_value`] has it; they are read where [`Runner::wants_values`] says,
    /// and may be anything between.
    #[inline]
    pub fn next(&mut self, input: [f32; 2], values: &[f32]) -> [f32; 2] {
        let count = self.info.parameters.len().min(MOST_PARAMETERS);
        if self.at == 0 {
            for (i, target) in self.targets.iter_mut().enumerate().take(count) {
                let value = values.get(i).copied().unwrap_or(0.0);
                *target = if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 };
            }
        }
        if self.at % SUB_BLOCK == 0 {
            for i in 0..count {
                let lag = &mut self.lags[i];
                lag.set(self.targets[i]);
                match self.info.parameters[i].unit {
                    Unit::Choice(_) => self.effect.set(i, self.targets[i]),
                    _ => self.effect.set(i, lag.v),
                }
                lag.process();
            }
            self.effect.begin();
        }
        let mut x = input.map(|s| if s.is_finite() { s } else { 0.0 });
        if self.info.flush_denormals {
            x = x.map(|s| if s.abs() <= 2e-15 { 0.0 } else { s });
        }
        let out = self.effect.sample(x[0], x[1]);
        if self.at % SUB_BLOCK == SUB_BLOCK - 1 {
            self.effect.end();
        }
        self.at = (self.at + 1) % BLOCK;
        out
    }

    /// Its effect as it was made, its parameters' smoothing and its place in the block kept.
    pub fn clear(&mut self) {
        self.effect.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_is_named_once_and_listed_in_a_group() {
        let mut keys: Vec<_> = EFFECTS.iter().map(|info| info.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), EFFECTS.len());
        for info in EFFECTS {
            assert!(GROUPS.contains(&info.category), "{}", info.key);
            assert!(info.parameters.len() <= MOST_PARAMETERS, "{}", info.key);
            assert!(!info.name.ends_with(|c: char| c.is_ascii_digit()), "{}", info.key);
            assert_eq!(info.key, info.title.to_lowercase(), "{}", info.key);
            for parameter in info.parameters {
                assert!((0.0..=1.0).contains(&parameter.rest), "{} {}", info.key, parameter.name);
                if let Unit::Natural { from_plain, to_plain, lowest, highest, .. } = parameter.unit {
                    let natural = from_plain(parameter.rest);
                    assert!((lowest..=highest).contains(&natural), "{} {}", info.key, parameter.name);
                    assert!((to_plain(natural) - parameter.rest).abs() < 1e-5, "{} {}", info.key, parameter.name);
                }
            }
        }
    }

    #[test]
    fn every_effect_is_finite_and_the_same_cleared() {
        for info in EFFECTS {
            let values: Vec<f32> = info
                .parameters
                .iter()
                .map(|p| match p.unit {
                    Unit::Choice(options) => Parameter::choice_value(options, p.rest_choice()),
                    _ => p.rest,
                })
                .collect();
            let run = |runner: &mut Runner| -> Vec<f32> {
                (0..20_000)
                    .flat_map(|t| {
                        let x = 0.5 * libm::sinf(t as f32 * 0.05) * if t < 10_000 { 1.0 } else { 0.0 };
                        runner.next([x, -x], &values)
                    })
                    .collect()
            };
            let mut runner = Runner::new(info, 48_000.0);
            let first = run(&mut runner);
            assert!(first.iter().all(|s| s.is_finite() && s.abs() < 100.0), "{}", info.key);
            runner.clear();
            let mut fresh = Runner::new(info, 48_000.0);
            // Cleared, it is as new but for its parameters, which have glided to where they are.
            for _ in 0..20_000 {
                fresh.next([0.0, 0.0], &values);
            }
            fresh.clear();
            assert_eq!(run(&mut runner), run(&mut fresh), "{}", info.key);
        }
    }

    /// Not a check of its own but a tool for checking a port against Surge: renders the WAV file
    /// AW_IN (Surge's own render with its effect off, say) through the effect AW_KEY, its
    /// parameters AW_VALUES (comma-separated, from 0 to 1, as Surge hands them the plugin; a
    /// choice's as `0.005 + 0.99 * choice / most`; the rest where one is left empty or the list
    /// is not set), into AW_OUT, 32-bit floats; and where AW_AGAINST names a WAV file (Surge's
    /// render with the effect on), prints how far the two are apart.
    ///
    /// First it runs the phases of silence AW_PHASES, so that the effect's state is Surge's when
    /// the note comes. surge-host (docs/cli/surge-host.md) makes the effect at the `--set` that
    /// chooses it, and Surge runs its first block of 32 with every parameter at 0 (the values
    /// from before it was chosen); the host then runs 512 samples after each `--set` and 2048
    /// before the note. So with one more `--set` after the effect's: `32:0,0,0;480:;512:<values
    /// after it>;2048:<values>`. Found by matching Surge's renders to the bit (4 November 2026).
    /// `cargo test --release -p calmsynth-dsp --lib airwindows::tests::render -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn render() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
        let info = EFFECTS.iter().find(|info| info.key == var("AW_KEY")).expect("AW_KEY names an effect");
        let input = crate::files::read_wav_sample(&std::fs::read(var("AW_IN")).unwrap()).unwrap();
        let rest = |p: &Parameter| match p.unit {
            Unit::Choice(options) => Parameter::choice_value(options, p.rest_choice()),
            _ => p.rest,
        };
        let given = std::env::var("AW_VALUES").unwrap_or_default();
        let given: Vec<&str> = given.split(',').map(str::trim).collect();
        let values: Vec<f32> = info
            .parameters
            .iter()
            .enumerate()
            .map(|(i, p)| match given.get(i) {
                Some(value) if !value.is_empty() => value.parse().unwrap(),
                _ => rest(p),
            })
            .collect();
        let left = &input.channels[0];
        let right = input.channels.get(1).unwrap_or(left);
        let mut runner = Runner::new(info, input.rate);
        // Surge's render host runs the effect on silence before the note: each phase of
        // AW_PHASES, "samples:values;samples:values", is so many samples of silence with those
        // values (empty ones the rests).
        for phase in std::env::var("AW_PHASES").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
            let (samples, given) = phase.split_once(':').unwrap();
            let given: Vec<&str> = given.split(',').map(str::trim).collect();
            let phase_values: Vec<f32> = (0..info.parameters.len())
                .map(|i| match given.get(i) {
                    Some(value) if !value.is_empty() => value.parse().unwrap(),
                    _ => rest(&info.parameters[i]),
                })
                .collect();
            for _ in 0..samples.parse::<usize>().unwrap() {
                runner.next([0.0, 0.0], &phase_values);
            }
        }
        let out: Vec<[f32; 2]> = left.iter().zip(right).map(|(&l, &r)| runner.next([l, r], &values)).collect();
        // A WAV of 32-bit floats, two channels.
        let mut bytes = Vec::new();
        let data = (out.len() * 8) as u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&3u16.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&(input.rate as u32).to_le_bytes());
        bytes.extend_from_slice(&(input.rate as u32 * 8).to_le_bytes());
        bytes.extend_from_slice(&8u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        for frame in &out {
            bytes.extend_from_slice(&frame[0].to_le_bytes());
            bytes.extend_from_slice(&frame[1].to_le_bytes());
        }
        std::fs::write(var("AW_OUT"), bytes).unwrap();
        if let Ok(against) = std::env::var("AW_AGAINST") {
            let surge = crate::files::read_wav_sample(&std::fs::read(against).unwrap()).unwrap();
            for (c, theirs) in surge.channels.iter().enumerate().take(2) {
                let n = theirs.len().min(out.len());
                let (mut diff, mut level, mut most) = (0.0f64, 0.0f64, 0.0f64);
                for t in 0..n {
                    let d = f64::from(out[t][c] - theirs[t]);
                    diff += d * d;
                    level += f64::from(theirs[t]).powi(2);
                    most = most.max(d.abs());
                }
                println!(
                    "channel {c}: the difference is {:.1} dB below Surge's level; the largest {most:.3e}",
                    10.0 * (level / diff.max(1e-300)).log10()
                );
            }
        }
    }
}
