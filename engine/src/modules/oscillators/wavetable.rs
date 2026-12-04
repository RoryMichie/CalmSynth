//! The wavetable oscillator: a table of frames, each one cycle of 2048 samples, played as Vital
//! plays one, the frame input choosing where in the table. It has Vital's unison of up to 16
//! copies, with Serum's laws for their levels, pitches, and spreads beside Vital's; Vital's phase
//! and spectral warps and Serum's phase warps; a choice of how the wave between two frames is
//! made; a sync input, and a phase output to feed another's; and its copies as an output, for
//! another's copy FM. A new one plays a table of one sine, named "sine", to be written on in the
//! wavetable editor (docs/controller/wavetable-editor.md); docs/files/wavetables.md says how
//! tables are made, read, and saved. Its short name is "WT".
//!
//! Following the keyboard it is a sound, per voice; inserted free, a 2 Hz LFO for all voices,
//! global. A table is built once (calmsynth_dsp::wavetable::Wavetable) and shared by every module
//! that plays it. Each voice plays a wave it builds from the table, as Vital does
//! ([`Wavetables::look_again`]), or, at audio rate, reads the table's mipmaps
//! (calmsynth_dsp::wavetable::Mipmaps). The warps are calmsynth_dsp::warp and
//! calmsynth_dsp::spectral. Vital's code, as read, is reference/vital-oscillator.md; Serum's
//! unison serum-notes/serum-unison.md, and its warps serum-notes/serum-warps.md.
//!
//! Where it parts from Vital: a wave is built on a grid of samples counted from the note, from the
//! inputs at that sample, where Vital takes the pitch at the end of whatever block the host gave;
//! no wave is built where nothing it is built from has changed, so a held note on a still frame
//! costs its reading alone; between frames is a line bin by bin, or the interpolation chosen,
//! where Vital rounds to the nearest frame and leaves the fade to hide the steps; the Fourier
//! transform is our own (calmsynth_dsp::fft), as the usual crates choose their arithmetic by the
//! processor and do not promise the same bits on every machine; one wave serves every copy, built
//! for the sharpest, so none folds back, where Vital builds for the middle; the detune is the
//! outermost copies' distance in semitones, where Vital's is a range in cents times its control
//! squared; the arithmetic is double precision, so quantize at small amounts steps more finely;
//! and it runs at the host's rate unless its oversampling says otherwise, where Vital runs at
//! twice it and so leaves an octave for the sidebands of phase modulation and warps.
//!
//! Oversampled, 2, 4, or 8 times (Rory, 11 November 2026: "important for phase distortion and
//! other similar things"), the whole oscillator runs at that many times the rate and its sound is
//! brought down by the halfbands ([`super::oversampled`], which says how each input is raised: the
//! phase and the copy FM by the halfbands, the sync along a line, the rest held). A wave is still
//! built with nothing above half the rate the oscillator is built under, so all of the higher
//! rate above that is room for the sidebands a warp, a remap, a phase modulation, a copy FM, a
//! sync, or a frame moved at audio rate makes: at 2 times a sideband folds into what is heard
//! only from above one and a half times the rate, at 4 from above three and a half. The rebuild
//! time is the same time, and the random phases the same phases. Within a flow oversampled as
//! much or more it does nothing of its own (`EngineConfig::beyond`). A new one has none: played
//! plainly there is nothing for it to remove, and it costs the oscillator as many times over.
//!
//! Measured at 48 kHz, what folds back against what belongs. A sine at 2500 Hz bent by the bend
//! warp at full, whose harmonics fall 12 dB an octave: -31.1 dB with none, -46.1 at 2 times, -58.9
//! at 4, -71.1 at 8, 12 dB a doubling as its harmonics fall. A sine at 3000 Hz, its phase moved a
//! cycle and a half either way by a sine at 2110 Hz, below 20 kHz: -26.6 dB with none, -110.0 at
//! 2 times, where the sidebands have all ended within the room there is. A raw hard sync, a jump,
//! whose harmonics fall 6 dB an octave, gains 6 to 8 dB a doubling below 2 kHz, less than its
//! smoothing gives alone (24 dB); smoothed and oversampled, each doubling takes 24 dB more. A
//! sideband within 480 Hz of half the host's rate is in the last halfband's transition, and folds
//! to as near below it, at any factor.
//!
//! The crossfade is the interpolation a new one has because Serum and Vital play a table so, and
//! a table resampled over and over through its own oscillator takes its sound from it: crossfading
//! frames whose harmonics' phases differ hollows those harmonics, which loses a resampled table
//! about a dB at the top each pass as Serum's does, and which a chain in the resample (a
//! compressor, a clipper) is there to make up.
//!
//! Tested in testing/tests/wavetable.rs: the sine, folding, the frames under every interpolation
//! and the fade between waves, the unison under every law and spread mode, random phases and
//! seeds, the warps and spectral warps, quality and rebuild time, the audio-rate crossfade and
//! step, sync and its smoothing, the phase output, copy FM, the warp and frame spreads, the remap,
//! the plain loop against the whole one, to the bit, and the oversampling (what folds back from a
//! warp and from a phase modulation, a plain wave's level, the phase output, the sync's moment,
//! the copies), each in any blocks and as the reference has it where it moves; the tables, mipmaps, and warps themselves in dsp/src/wavetable.rs,
//! warp.rs, and spectral.rs; and in the random patches, with every warp, the audio-rate
//! crossfade, and rebuild times from 0.2 to 20 ms.
//!
//! Open: Vital's shepard tone; a level and pan inside the oscillator; more frames than a table is
//! given, as Vital renders 257 from keyframes; a sample-late sound as a sync smoothing, for a sync
//! fed by a gate that must land exactly; spectral or sweep interpolation at audio rate, which,
//! not being linear in the share, is no mix of copies, so a short rebuild time is the way to them,
//! at its cost; and a table's mipmaps let go once nothing plays it at audio rate. Left in cost,
//! largest first: the phase warps, worked a lane at a time in doubles; a wave built and faded to
//! at every look while the frame or a spectral warp moves; and every lane's step worked out again
//! each sample the detune or pitch moves.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, RealInverse};
use calmsynth_dsp::mseg::Bend;
use calmsynth_dsp::oscillator::CYCLE;
use calmsynth_dsp::oscillator::{Phase, offset_of, phase_of_cycles, sin_of_phase, step_of};
use calmsynth_dsp::oversample::Factor;
use calmsynth_dsp::pitch;
use calmsynth_dsp::spectral::{SpectralScratch, SpectralWarp, warped_spectrum};
use calmsynth_dsp::warp::{PhaseWarp, Warp, remap};
use calmsynth_dsp::wavetable::{BINS, FRAME_BITS, Interpolation, MOST_HARMONICS, Mipmaps, Wave, Wavetable};

use super::mseg::{MsegPoint, PointSet, PointShape, curve_of};
use super::oversampled::{Lowered, Oversampled, Port, Raised};
use super::unison::{SPREAD_MODES_IN_ORDER, SpreadMode, places};
use crate::document::EditError;
use crate::modules::random::{draw, seed};
use crate::modules::{Retrigger, same};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How the wave between two frames is made, in the order the interpolation setting lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameInterpolation {
    /// The two frames crossfaded.
    Crossfade,
    /// The two frames crossfaded sample by sample, read from the table's mipmaps, so that the
    /// frame can move as fast as the sound. No spectral warp, as the mipmaps hold the table as it
    /// is. A crossfade is linear in the spectrum and the inverse transform is linear, so the wave
    /// between two frames is the mix of the two frames' waves at one count of harmonics, and
    /// the mix can be made at every sample. A frame swung by a sine at f between a frame and
    /// silence makes sidebands at f either side of each harmonic, a quarter of it, with nothing
    /// folded back. The audio-rate wall (docs/engine/performance.md) costs about 1.25 times the
    /// unison wall it is made from.
    AudioRateCrossfade,
    /// The nearer frame, faded to over the rebuild time, as any new wave is.
    SmoothedStep,
    /// The nearer frame, played at once, with no fade: a new wave is looked at the sample the
    /// nearest frame changes, and it clicks where the frames differ, as it should.
    InstantStep,
    /// Each harmonic's size and phase moved apart, so none dips between the frames
    /// (calmsynth_dsp::wavetable::Interpolation::Spectral). On a hypergrowl's table the crossfade
    /// measured about 1 dB duller above 3 kHz than this, for a tenth less of a ten-copy
    /// oscillator's cost.
    Spectral,
    /// Each harmonic crossfaded over its own stretch, by its octave, as the sweep input says
    /// (calmsynth_dsp::wavetable::Interpolation::Sweep).
    Sweep,
    /// The nearest frame sample by sample, read from the table's mipmaps as the audio-rate
    /// crossfade reads them, so that each unison copy may play a frame of its own.
    AudioRateStep,
}

const FRAME_INTERPOLATIONS_IN_ORDER: [FrameInterpolation; 7] = [
    FrameInterpolation::Crossfade,
    FrameInterpolation::AudioRateCrossfade,
    FrameInterpolation::SmoothedStep,
    FrameInterpolation::InstantStep,
    FrameInterpolation::Spectral,
    FrameInterpolation::Sweep,
    FrameInterpolation::AudioRateStep,
];

impl FrameInterpolation {
    fn steps(self) -> bool {
        matches!(self, Self::SmoothedStep | Self::InstantStep | Self::AudioRateStep)
    }

    /// What the table is asked for, with the sweep's amount.
    fn of_table(self, sweep: f32) -> Interpolation {
        match self {
            Self::Crossfade | Self::AudioRateCrossfade => Interpolation::Crossfade,
            Self::SmoothedStep | Self::InstantStep | Self::AudioRateStep => Interpolation::Step,
            Self::Spectral => Interpolation::Spectral,
            Self::Sweep => Interpolation::Sweep(sweep),
        }
    }
}

/// What the sync input does when what is connected to it rises through 0, in the order the sync
/// setting lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMode {
    /// Nothing: the sync input is not used.
    Off,
    /// Every copy goes back to where it started with the note, its random phase kept, so a reset
    /// unison stays as thick as its start; all reset together, so their beating stops.
    Hard,
    /// Every copy turns round and plays its wave backwards, until the next.
    Reverse,
    /// As hard, but only when the oscillator's own cycle is within the window of its end.
    Window,
}

const SYNC_MODES_IN_ORDER: [SyncMode; 4] = [SyncMode::Off, SyncMode::Hard, SyncMode::Reverse, SyncMode::Window];

/// How the jump a reset makes in the wave is smoothed, in the order the sync smoothing setting
/// lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncSmoothing {
    /// By polyBLEP for its jump and polyBLAMP for the bend in its slope, on the samples either
    /// side of it. The bend is smoothed as well as the jump because a band-limited wave is
    /// smooth, so its slope changes at a reset nearly as much as its value: the jump alone takes
    /// only 3.6 dB off what folds below 2 kHz. A saw at 2700 Hz hard-synced to 1010 Hz, its
    /// power between its harmonics, raw and smoothed: below 2 kHz 5.6e-5 and 2.0e-7, 24 dB less;
    /// below 12 kHz 3.9e-4 and 4.7e-6; over everything 1.8e-3 and 4.1e-4. Reverse sync folds
    /// little even raw, 1.6e-7 below 2 kHz, and 1.0e-7 smoothed.
    Smooth,
    /// Not at all: every reset folds back as a plain jump does.
    None,
}

const SYNC_SMOOTHINGS_IN_ORDER: [SyncSmoothing; 2] = [SyncSmoothing::Smooth, SyncSmoothing::None];

/// The oversampling factors, in the order the setting lists them.
const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

/// The quality setting's "aliased": every harmonic the table has, whatever the pitch.
pub const ALIASED: u32 = u32::MAX;

/// The phase warps, in the order the warp setting lists them.
const PHASE_WARPS_IN_ORDER: [PhaseWarp; 20] = [
    PhaseWarp::None,
    PhaseWarp::Sync,
    PhaseWarp::Formant,
    PhaseWarp::Quantize,
    PhaseWarp::Bend,
    PhaseWarp::Squeeze,
    PhaseWarp::PulseWidth,
    PhaseWarp::HalfCurves,
    PhaseWarp::Midpoint,
    PhaseWarp::Mirror,
    PhaseWarp::FrontPulse,
    PhaseWarp::Steps,
    PhaseWarp::Flip,
    PhaseWarp::SyncAtStart,
    PhaseWarp::SyncTapered,
    PhaseWarp::SyncWindowed,
    PhaseWarp::Remap(1),
    PhaseWarp::Remap(2),
    PhaseWarp::Remap(3),
    PhaseWarp::Remap(4),
];

/// The remap's curve, as an MSEG's points: each start a place in the cycle from 0 to 1, each
/// length a share of the curve's width, as the lengths are added up and the whole made one
/// cycle; the last point's length is not used, the curve split and its points removed as a
/// oneshot MSEG's are. Its points are shown while a remap is the warp, and kept whatever it is.
pub(crate) const REMAP_POINTS: PointSet = PointSet {
    prefix: "remap point",
    shape: PointShape {
        start_range: (0.0, 1.0),
        start_depth: (0.0, 0.25),
        start_nudge: 0.05,
        length_unit: "",
        length_depth: (0.0, 0.1),
        length_nudge: 0.05,
    },
};

/// The most points a remap curve takes.
pub const MOST_REMAP_POINTS: usize = 256;

/// The places a remap's curve is worked out at, the last at 1. A point moved every sample works
/// the curve out every sample, a thousand evaluations a voice: a remap point is not for moving
/// at audio rate.
const REMAP_TABLE: usize = 1025;

/// The spectral warps, in the order the spectral warp setting lists them.
const SPECTRAL_WARPS_IN_ORDER: [SpectralWarp; 11] = [
    SpectralWarp::None,
    SpectralWarp::Vocode,
    SpectralWarp::FormantScale,
    SpectralWarp::HarmonicStretch,
    SpectralWarp::InharmonicStretch,
    SpectralWarp::Smear,
    SpectralWarp::RandomAmplitudes,
    SpectralWarp::LowPass,
    SpectralWarp::HighPass,
    SpectralWarp::PhaseDisperse,
    SpectralWarp::Skew,
];
use crate::module::{
    CHUNK, Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Signal, Voices,
    Voicing, steady,
};

/// An oscillator that plays a wavetable, for sound and for modulating alike. Its output swings
/// from -1 to 1 as far as the table does.
///
/// Its parameters are its pitch, in semitones, and its phase, in cycles, as the
/// [`Oscillator`](super::Oscillator)'s are, with two channels each; and the frame, where in the
/// table it plays, from 0 at the first frame to 1 at the last, with one.
///
/// It plays each voice from a wave it builds for that voice, as Vital does: the table's spectrum
/// where the frame is, warped, with the harmonics that would pass half the sample rate left out,
/// made into one cycle by the inverse Fourier transform ([`Wavetables::look_again`]). The
/// audio-rate crossfade and step build nothing, and read the table's mipmaps instead.
///
/// # Unison
///
/// It plays up to 16 copies of its wave at once, detuned from one another and spread across the
/// two channels, by Vital's formulas (reference/vital-oscillator.md, section 5) or Serum's. The
/// copies go in pairs, each a lane on the left and a lane on the right, the one flat and the
/// other sharp, alternating pair by pair; with an odd number, the first pair is the copy in the
/// middle, at no detune, in both channels, its two lanes given the same starting phase. A lane
/// on the left follows the left channel of the pitch and phase, and one on the right the right.
/// [`Wavetables::keep_up`] places them in pitch and sets their levels and spread.
///
/// # Warps
///
/// The phase of every copy may be warped before its wave is read, by one of Vital's or Serum's
/// phase warps, which [`PhaseWarp`] describes: the warp is a setting, and its amount and its own
/// phase offset are inputs. Sync and formant play the wave faster than the phase goes, so the
/// wave is built with fewer harmonics for them. Vital's FM and RM warps are not here, as the
/// patch has them already: a modulation into the phase is FM, and a multiplying connection RM.
///
/// Its spectrum may be warped too, by one of Vital's spectral morphs, which [`SpectralWarp`]
/// describes: a setting, with its amount an input. A spectral warp is done when a wave is built,
/// with the amount at that sample, and the fade to the next wave smooths its changes; a change of
/// amount, or for vocode of pitch, is a reason to build a wave again. Choosing a warp or a
/// spectral warp sets its amount's rest to the mode's neutral amount, where it leaves the phase
/// or spectrum as it is.
#[derive(Clone, Debug)]
pub struct WavetableOscillator {
    pub table: Arc<Wavetable>,
    /// What the table is called, as the player knows it: a file's name, or a built-in table's.
    pub table_name: String,
    /// Where the pitch rests, in semitones: from the note played with a key tracking of 1, and
    /// from 440 Hz with one of 0.
    pub pitch: f32,
    /// How far the pitch follows the keyboard, from 0 to 1.
    pub tracking: f64,
    /// Where the frequency rests, in hertz, for a key tracking of 0, when the pitch is not used.
    pub frequency: f32,
    /// When the wave goes back to its start; free running, it carries on from where it was.
    pub retrigger: Retrigger,
    /// Where the frame rests, from 0 to 1.
    pub frame: f32,
    /// How many copies play, from 1 to [`MOST_COPIES`].
    pub unison: usize,
    /// Where the detune rests: how far, in semitones, the outermost copies are from the note.
    pub detune: f32,
    /// How the copies between are spaced out towards the outermost: 0 evenly, and more bunches
    /// them towards the middle. Vital's is 1.5.
    pub detune_power: f64,
    /// Where the blend rests, from 0, the middle pair alone, to 1, the rest alone.
    pub blend: f32,
    /// Where the spread rests, from 0, both channels the same, to 1, each copy on its own side.
    pub spread: f32,
    /// How the copies are placed between the channels: each on its own side, or spaced.
    pub spread_mode: SpreadMode,
    /// How the blend sets the copies' levels: Vital's, the power kept whatever the blend, or,
    /// where true, Serum's ([`serum_gains`]), with Serum's pan ([`serum_pan`]) and its sides
    /// ([`sharp_left`]).
    pub serum_blend: bool,
    /// How the copies are placed in pitch: 0 by the detune curve, Vital's; 1 to 4 as Serum's
    /// super, exp, inv, and random modes ([`serum_lanes`]), named for what they do: towards the
    /// middle, towards the edges, scattered. Any of Serum's also takes Serum's sides.
    pub detune_law: usize,
    /// Where the warp and frame spreads move the copies: by their places in pitch, or, where
    /// true, as Serum's Uni Warp and Uni WTPos do (the weights in [`WavetableOscillator::build`]).
    pub serum_spread: bool,
    /// How much of a cycle each lane's phase is drawn from at a note's start, from 0, none, to
    /// 1, a whole cycle. Only where the wave goes back to its start with a note.
    pub random_phase: f32,
    /// Where the random phases are drawn from: each voice's own series, note after note, or,
    /// where true, the sample the note begins at and the engine's time seed, so that a pre-roll
    /// or another seed (each resample draws one) changes them, as Serum draws a unison's phases
    /// afresh at every note and every resample.
    ///
    /// By note, every resample of a patch draws the same phases, so a table resampled over and
    /// over is multiplied pass after pass by the same sum of copies at each harmonic: a square of
    /// 8 copies 0.04 semitones out under a falling 2-bar ramp, resampled five times, had its
    /// fundamental 20 dB up and its third harmonic 8 dB down against the fifth to fifteenth. By
    /// time, over four sets of seeds, the fundamental wandered from 3 to 19 dB down by the fifth
    /// pass and the third from 12 down to 5 up, with no direction shared but the fundamental's
    /// fall, which a random sum's mean in dB being below its mean power gives every low harmonic.
    pub seed_by_time: bool,
    /// The player's seed, from 0 to 1,000,000, XORed into each voice's series turned 32 bits,
    /// so that one patch may draw other phases than another; 0 draws as there were before
    /// seeds.
    pub seed: u32,
    /// Which phase warp.
    pub warp: PhaseWarp,
    /// Where the warp's amount rests, from 0 to 1.
    pub warp_amount: f32,
    /// Which spectral warp.
    pub spectral: SpectralWarp,
    /// Where the spectral warp's amount rests, from 0 to 1.
    pub spectral_amount: f32,
    /// How finely the harmonics a wave keeps follow the pitch: in so many steps an octave, the
    /// count rounded down to the step below, or exactly with 0. A wave is built again whenever
    /// the count changes, so a pitch, detune, or sync that moves all the time builds one at every
    /// look where the count is exact, and only at a step with steps. The cost is treble: with
    /// 8 steps an octave, the highest harmonic kept may be as low as 2^(-1/8) of the limit, 22
    /// kHz in place of 24 at 48 kHz. [`ALIASED`] keeps every harmonic, and folds back.
    pub steps_an_octave: u32,
    /// How the wave between two frames is made.
    pub interpolation: FrameInterpolation,
    /// How long a wave is played before the next is looked at, and how long the fade to it
    /// takes, in milliseconds, more than 0; a time shorter than a sample is a sample. In the
    /// audio-rate crossfade it is only how quickly the level of the mipmaps follows the pitch.
    pub rebuild_milliseconds: f64,
    /// Where the sweep rests, from -1 to 1: how far apart the harmonics go over between frames,
    /// the low first above 0 and the high first below.
    pub sweep: f32,
    /// What a rise through 0 at the sync input does.
    pub sync: SyncMode,
    /// How a reset's jump is smoothed.
    pub sync_smoothing: SyncSmoothing,
    /// Where the sync window rests, from 0, never, to 1, always: how near the end of its own
    /// cycle the oscillator must be for a rise at the sync input to send it back.
    pub sync_window: f32,
    /// The remap's curve, which the remap warps read the phase through.
    pub remap: Arc<[MsegPoint]>,
    /// How many times the rate it is built under the whole oscillator runs at, its sound brought
    /// back down by the halfbands ([`super::oversampled`]): room for the sidebands of warps and
    /// phase modulation to fall in and be taken out, where at one they fold back.
    pub oversampling: Factor,
}

/// The steps an octave the quality setting offers, in its order, 0 for exact.
const QUALITIES_IN_ORDER: [u32; 5] = [0, 16, 8, 4, ALIASED];

/// The most steps an octave, and so the most counts, [`MOST_HARMONICS`] being 2^10, that a
/// voice's wave may be built with.
const MOST_STEPS: usize = 16 * 10 + 1;

/// The most copies a wavetable oscillator plays at once.
pub const MOST_COPIES: usize = 16;

/// How many lanes of unison are worked side by side. [`MOST_COPIES`] is a whole number of them,
/// so a group never runs past the lanes a voice keeps. Each copy costs about 3.3 ns a sample.
/// AVX2 (x86-64-v3) would give 5 to 10 percent more with the same bits, and is not asked for, so
/// that processors without it still run it.
const GROUP: usize = 8;

impl WavetableOscillator {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The frequency, used instead of the pitch with a key tracking of 0.
    pub const FREQUENCY: usize = 1;
    /// The ratio and the linear pitch (engine/src/tuned.rs).
    pub const RATIO: usize = 2;
    pub const LINEAR: usize = 3;
    /// The phase.
    pub const PHASE: usize = 4;
    /// Where in the table it plays.
    pub const FRAME: usize = 5;
    /// How far the outermost copies are detuned, in semitones.
    pub const DETUNE: usize = 6;
    /// How much of the middle pair against the rest.
    pub const BLEND: usize = 7;
    /// How far the copies are spread between the channels.
    pub const SPREAD: usize = 8;
    /// How far the phase is warped.
    pub const WARP: usize = 9;
    /// Where the warp sits in the cycle, in cycles.
    pub const WARP_PHASE: usize = 10;
    /// How far the spectrum is warped.
    pub const SPECTRAL: usize = 11;
    /// How far apart the harmonics go over between frames, for the sweep.
    pub const SWEEP: usize = 12;
    /// What sends the wave back, rising through 0.
    pub const SYNC: usize = 13;
    /// How near its cycle's end the wave must be to be sent back, in the window mode.
    pub const SYNC_WINDOW: usize = 14;
    /// Another's copies, each moving the phase of this one's copy of the same rank, depth times
    /// what arrives in cycles, beside the phase input's offset: so copy i of this one hears copy
    /// i mod n of a source of n copies. One source copy moves every copy alike, which with a
    /// depth of 1 is the phase input fed the source's sound, to the bit; equal counts pair each
    /// copy with the one of the same place, the flattest with the flattest. That is Serum's FM
    /// from the other oscillator with unison, measured from the sidebands of sines
    /// (docs/cli/import.md, section 2): each detuned copy carries sidebands of its own, where
    /// every copy heard by the summed copies would carry every pair's. Heard as it comes, never
    /// through a modulation; an oscillator's copies into its own copy FM close a cycle, a sample
    /// late, and it runs a sample at a time.
    pub const COPY_FM: usize = 15;
    /// How far, in cycles, a copy's phase moves for a copy at 1.
    pub const COPY_FM_DEPTH: usize = 16;
    /// How far the copies' warp amounts are spread from the warp, -1 to 1.
    pub const WARP_SPREAD: usize = 17;
    /// How far the copies' frames are spread from the frame, -1 to 1.
    pub const FRAME_SPREAD: usize = 18;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 19;
    /// The remap curve's first point's start; each point has three inputs, its start, length,
    /// and halfway.
    pub const REMAP_FIRST: usize = 20;

    /// The sound.
    pub const AUDIO_OUT: usize = 0;
    /// Where the note is in its cycle, from -0.5 to 0.5, rising through 0 at each cycle's start:
    /// the note's own phase, without the detune, with the phase input's offset, and not delayed.
    /// Fed into another's sync input it hard-syncs it.
    pub const PHASE_OUT: usize = 1;
    /// Each copy's wave alone, as read and warped, before its level and pan, at unit amplitude:
    /// the copy of rank r mod the count in channel r, ranked from the flattest up, so that it is
    /// always [`MOST_COPIES`] channels. It joins only a copy FM input (docs/engine/planning.md,
    /// section 5.1), and is worked out only where something hears it.
    pub const COPIES_OUT: usize = 2;
    /// What the copies are as a signal, the copies output's and the copy FM input's.
    pub const COPIES: Signal = Signal::Many(MOST_COPIES);

    /// Where the copy FM depth rests, in cycles.
    pub const COPY_FM_DEPTH_REST: f32 = 0.25;

    /// The rebuild time a new oscillator has, in milliseconds: 3, which follows a frame moved at
    /// up to about 67 Hz cleanly (200 / T), for about twice the cost of 7.
    ///
    /// A frame or spectral warp that moves is heard as its value at each look joined by straight
    /// lines a look late: sampled at R = 1 / T and passed through a first-order hold, whose
    /// response is sinc^2(f / R), sinc(x) = sin(pi x) / (pi x). A movement below R / 2 comes
    /// through at sinc^2(f / R) of its depth, with faint images at k R +- f; one above R / 2 folds
    /// back to |f - k R|, the nearest. At 3 ms R is 333.3 Hz, and a 200 Hz movement is heard as a
    /// wobble at 133.3 Hz; at 1 ms it keeps 0.875 of its depth. About R / 5 comes through
    /// cleanly. A shorter time builds more waves, about 6.7 microseconds a voice each, 7 to 17
    /// with a spectral warp.
    pub const REBUILD_MILLISECONDS: f64 = 3.0;
    /// The rebuild time an oscillator saved before 3 was the default had, which it keeps.
    pub const OLD_REBUILD_MILLISECONDS: f64 = 7.0;

    /// A wavetable at a multiple of the note's frequency, which starts its wave with the note and
    /// rests at its first frame.
    pub fn ratio(table: Arc<Wavetable>, ratio: f64) -> Self {
        Self {
            pitch: pitch::semitones_between(1.0, ratio) as f32,
            tracking: 1.0,
            retrigger: Retrigger::EveryNote,
            ..Self::alone(table)
        }
    }

    /// A wavetable at a fixed frequency, which notes do not disturb.
    pub fn hertz(table: Arc<Wavetable>, frequency: f64) -> Self {
        Self {
            pitch: 0.0,
            tracking: 0.0,
            frequency: frequency as f32,
            retrigger: Retrigger::Never,
            ..Self::alone(table)
        }
    }

    /// One copy, at the first frame, at 440 Hz, going back to its start with every note; and,
    /// for when there are more copies, Vital's detune curve and blend, a detune of a fifth of a
    /// semitone, a full spread, and no random phase.
    fn alone(table: Arc<Wavetable>) -> Self {
        Self {
            table,
            table_name: "wavetable".into(),
            pitch: 0.0,
            tracking: 0.0,
            frequency: 440.0,
            retrigger: Retrigger::EveryNote,
            frame: 0.0,
            unison: 1,
            detune: 0.2,
            detune_power: 1.5,
            blend: 0.8,
            spread: 1.0,
            spread_mode: SpreadMode::Sides,
            serum_blend: false,
            detune_law: 0,
            serum_spread: false,
            random_phase: 0.0,
            seed_by_time: false,
            seed: 0,
            warp: PhaseWarp::None,
            warp_amount: 0.0,
            spectral: SpectralWarp::None,
            spectral_amount: 0.0,
            steps_an_octave: 8,
            interpolation: FrameInterpolation::Crossfade,
            rebuild_milliseconds: Self::REBUILD_MILLISECONDS,
            sweep: 0.5,
            sync: SyncMode::Off,
            sync_smoothing: SyncSmoothing::Smooth,
            sync_window: 0.5,
            remap: Arc::from(vec![MsegPoint::new(0.0, 1.0), MsegPoint::new(1.0, 0.0)]),
            oversampling: Factor::One,
        }
    }

    /// The same oscillator with a spectral warp, at the amount where it leaves the spectrum as
    /// it is.
    pub fn spectrally(self, spectral: SpectralWarp) -> Self {
        Self { spectral, spectral_amount: spectral.neutral(), ..self }
    }

    /// The same oscillator with a phase warp, at the amount where it leaves the phase as it is.
    pub fn warped(self, warp: PhaseWarp) -> Self {
        Self { warp, warp_amount: warp.neutral(), ..self }
    }

    /// The same oscillator with so many copies.
    pub fn copies(self, unison: usize) -> Self {
        Self { unison, ..self }
    }

    fn pairs(&self) -> usize {
        self.unison.clamp(1, MOST_COPIES).div_ceil(2)
    }

    /// The rebuild time in samples, at least one; as long as there are, past them.
    fn every(&self, config: &EngineConfig) -> u32 {
        ((self.rebuild_milliseconds * config.sample_rate / 1000.0).round() as u32).max(1)
    }

    /// Whether a remap is the warp.
    fn remapping(&self) -> bool {
        matches!(self.warp, PhaseWarp::Remap(_))
    }

    fn audio_rate(&self) -> bool {
        matches!(self.interpolation, FrameInterpolation::AudioRateCrossfade | FrameInterpolation::AudioRateStep)
    }

    /// How many times the rate of `config` it runs at, what is left of its oversampling where a
    /// flow already oversamples, and the config it is built with there.
    fn raised(&self, config: &EngineConfig) -> (Factor, EngineConfig) {
        let own = config.beyond(self.oversampling);
        (own, EngineConfig { sample_rate: config.sample_rate * own.times() as f64, ..*config })
    }

    /// How many inputs it has: those before the remap's points, and three a point.
    fn input_count(&self) -> usize {
        Self::REMAP_FIRST + 3 * self.remap.len()
    }

    /// How input `port` reaches the higher rate, oversampled, and its channels: the phase and the
    /// copy FM, of which only the copies there are are heard, by the halfbands; the sync along a
    /// line; and the rest held.
    fn raised_input(&self, port: usize) -> Port<Raised> {
        match port {
            Self::PHASE => Port::all(2, Raised::Halfbands),
            Self::COPY_FM => {
                Port { channels: MOST_COPIES, worked: self.unison.clamp(1, MOST_COPIES), how: Raised::Halfbands }
            }
            Self::SYNC => Port::all(1, Raised::Line),
            Self::PITCH | Self::FREQUENCY | Self::RATIO | Self::LINEAR => Port::all(2, Raised::Held),
            _ => Port::all(1, Raised::Held),
        }
    }

    /// How output `port` comes back: the sound by the halfbands, and the copies, which repeat
    /// past their count; the phase as it is at each of the host's samples.
    fn lowered_output(&self, port: usize) -> Port<Lowered> {
        match port {
            Self::AUDIO_OUT => Port::all(2, Lowered::Halfbands),
            Self::PHASE_OUT => Port::all(2, Lowered::First),
            _ => Port { channels: MOST_COPIES, worked: self.unison.clamp(1, MOST_COPIES), how: Lowered::Halfbands },
        }
    }
}

/// What a wave was built from: where in the table, to the bit, how many harmonics, the spectral
/// warp's amount, to the bit, for vocode, the pitch, and for the sweep, its amount, to the bit.
type Built = (u32, usize, u32, u64, u32);

struct WaveVoice {
    /// The phase of each lane: pair by pair, left then right.
    phases: [Phase; MOST_COPIES],
    /// Each lane's step, and the pitch of each channel and the detune it was worked out from.
    steps: [Phase; MOST_COPIES],
    hertz_was: [u32; 2],
    /// Each lane's ratio to the voice's pitch, the greatest of them, and the detune they are for.
    ratios: [f64; MOST_COPIES],
    sharpest: f64,
    detune_was: u32,
    /// The gains of the middle pair and the rest, and the blend they are for.
    gains: (f32, f32),
    /// The same gains lane by lane, and nothing for the lanes beyond the copies; spaced, each
    /// times how much of the lane stays on its own side.
    lane_gains: [f32; MOST_COPIES],
    /// Spaced, how much of each lane crosses to the other side, gain and all; and whether any
    /// does.
    lane_crossing: [f32; MOST_COPIES],
    crossing: bool,
    blend_was: u32,
    /// How much of each channel stays and how much of the other joins it, and the spread.
    spreading: (f32, f32),
    spread_was: u32,
    /// Drawn from for the phases at a note's start.
    random: u64,
    /// Where `random` began: the voice's number, spread.
    seeded: u64,
    /// The warp at the amount it was last worked out for, and that amount; and each lane's, the
    /// amount spread, the spread they were worked out for, and the fastest of them, which the
    /// wave is built for as for the sharpest copy.
    warp: Warp,
    warp_was: u32,
    warps: [Warp; MOST_COPIES],
    warp_spread_was: u32,
    warp_speed: f64,
    /// The wave being faded to, or played, and the one before it.
    waves: [Wave; 2],
    /// For the audio-rate crossfade, the level of the mipmaps faded to, or played, and the one
    /// before it, in place of the waves.
    levels: [usize; 2],
    /// Which of the two is being faded to.
    current: usize,
    built: Option<Built>,
    /// Samples until the next wave is looked at: at 0, it is looked at before the next sample.
    until: u32,
    /// Samples of the fade done; at the length of a fade or beyond, there is none.
    faded: u32,
    /// The note's own phase in each channel, undetuned, and its step: what the phase output
    /// gives, and what the sync window is measured by.
    note_phases: [Phase; 2],
    note_steps: [Phase; 2],
    /// Where each lane started with its note, to which a hard reset sends it back.
    starts: [Phase; MOST_COPIES],
    /// The sync input at the last sample.
    sync_was: f32,
    /// Whether the reverse sync has the wave going backwards, its steps turned round.
    backward: bool,
    /// The reset due at the next sample, if there is one.
    due: Option<Due>,
}

/// A reset by the sync, due between one sample and the next.
#[derive(Clone, Copy)]
struct Due {
    /// How far between the two samples it falls.
    share: f32,
    /// Whether it turns the wave round, rather than sending it back to its start.
    reverse: bool,
    /// The jump it makes in each channel, and how far it bends each channel's slope a sample.
    sizes: [f32; 2],
    bends: [f32; 2],
}

/// The middle pair's and the rest's levels as Serum sets them, read from its code and copied from
/// the running plugin (serum-notes/serum-unison.md): with w the blend squared, the middle
/// 0.95795 (0.99785 - 0.55366 w) and the rest 0.95795 (0.04437 + 1.2841 w - 0.73764 w^2), two
/// copies 0.67817 each whatever the blend, and the whole 0.5 10^(-n / 80), a quarter of a dB less
/// for each copy. The middle is the middle copy where there is an odd number, which is not panned
/// (its two lanes are divided by the pan's sum below), and the inner pair where even.
///
/// So Serum keeps no power: its unison grows louder with the blend. On one wavetable at a detune
/// of 0.3, 2 to 9 copies come within 0.0 to 0.5 dB of Serum's level at spreads of 0, a half, and
/// full and blends of 0 and full; an imported unison of two to seven copies is within 0.1 LU of
/// Serum's at every blend measured (docs/cli/import.md).
fn serum_gains(copies: usize, blend: f32) -> (f32, f32) {
    if copies <= 1 {
        return (1.0, 0.0);
    }
    let whole = 0.5 * 10f32.powf(-(copies as f32) / 80.0);
    if copies == 2 {
        return (0.678_17 * whole, 0.0);
    }
    let w = blend.clamp(0.0, 1.0) * blend.clamp(0.0, 1.0);
    let middle = 0.957_95 * (0.997_85 - 0.553_66 * w);
    let rest = 0.957_95 * (0.044_37 + 1.284_1 * w - 0.737_64 * w * w);
    (middle * whole, rest * whole)
}

/// Serum's pan of a copy to the right by s, what stays in its side and what crosses: (1 + s)
/// (1 + 0.26109 s) and (1 - s) (1 - 0.26109 s), not of equal power: at none a copy is whole in
/// both channels, and at full 2.52 times in one. It is used with the spread mode sides.
fn serum_pan(spread: f32) -> (f32, f32) {
    const BEND: f32 = 0.261_09;
    let s = spread.clamp(0.0, 1.0);
    ((1.0 + s) * (1.0 + BEND * s), (1.0 - s) * (1.0 - BEND * s))
}

struct Wavetables {
    table: Arc<Wavetable>,
    copies: usize,
    pairs: usize,
    /// Each lane's copy's rank in pitch, the flattest 0; and the first lane of each rank.
    ranks: [u8; MOST_COPIES],
    of_rank: [u8; MOST_COPIES],
    /// How far each lane's warp amount and frame move for a spread of 1, held to 0..1 after: by
    /// place or by Serum's law, as [`WavetableOscillator::build`] makes them. With either spread
    /// at 0 the oscillator is the same bits as without them.
    warp_weights: [f32; MOST_COPIES],
    frame_weights: [f32; MOST_COPIES],
    /// The remap: its parts, 0 where the warp is not a remap; its points; each voice's curve
    /// worked out at [`REMAP_TABLE`] places; and the points' values it was worked out from.
    remap_parts: u8,
    remap: Arc<[MsegPoint]>,
    remap_tables: Box<[f32]>,
    remap_seen: Box<[f32]>,
    /// Each lane's wave over the span, before its level and pan, for the copies output.
    copy_waves: Box<[[f32; CHUNK]]>,
    /// Each pair's share of the way out, bent by the curve.
    outward: [f64; MOST_COPIES / 2],
    /// Whether the copies are spaced, and each pair's place, as a share of the spread.
    spaced: bool,
    places: [f32; MOST_COPIES / 2],
    /// The blend sets the levels as Serum's does.
    serum_blend: bool,
    /// Each lane's share of the way out, signed, where a law places the lanes one by one.
    lanes_out: Option<[f64; MOST_COPIES]>,
    /// Whether the copies take their sides as Serum's do, the outermost pair's sharp copy on the
    /// left and each pair inward the other way; otherwise from the middle out, the innermost
    /// pair's flat copy on the left ([`sharp_left`]).
    from_outside: bool,
    random_phase: f32,
    seed_by_time: bool,
    warping: PhaseWarp,
    spectral: SpectralWarp,
    /// The table's mipmaps, read in place of built waves by the audio-rate crossfade.
    mipmaps: Option<Arc<Mipmaps>>,
    /// What a spectral warp works in.
    warping_room: SpectralScratch,
    voices: Vec<WaveVoice>,
    inverse: RealInverse,
    spectrum: Box<[Complex]>,
    scratch: Box<[f32]>,
    /// One over the sample rate it runs at.
    period: f64,
    /// How many times the rate it is built under it runs at: a wave is built for half the rate
    /// it is built under, so a lane's step is taken this many times as great.
    oversampled: f64,
    every: u32,
    retrigger: Retrigger,
    /// Which input gives the frequency: the pitch, or the frequency itself.
    by: usize,
    /// Which of the patch's voices these are.
    numbering: Numbering,
    /// The counts of harmonics a wave may be built with, rising, of which the first `counts`
    /// are used; none, for exactly as many as the pitch allows.
    steps: [u16; MOST_STEPS],
    counts: usize,
    /// Whether every harmonic is kept, whatever the pitch.
    aliased: bool,
    interpolation: FrameInterpolation,
    sync: SyncMode,
    smoothing: SyncSmoothing,
}

impl ModuleSpec for WavetableOscillator {
    fn name(&self) -> &'static str {
        "wavetable"
    }

    fn short_name(&self) -> &'static str {
        "WT"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self { tracking: 0.0, frequency: 2.0, retrigger: Retrigger::Never, ..self.clone() }))
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |chosen, options| SettingValue::Choice { chosen, options };
        let mut settings = vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: choice(self.retrigger.oscillator_choice(), options::OSCILLATOR_RETRIGGERS),
            },
            Setting {
                category: "unison",
                name: "unison",
                value: SettingValue::Whole { value: self.unison as i64, least: 1, most: MOST_COPIES as i64 },
            },
            Setting {
                category: "unison",
                name: "detune curve",
                value: SettingValue::Number { value: self.detune_power, unit: "" },
            },
            Setting {
                category: "unison",
                name: "random phase",
                value: SettingValue::Number { value: f64::from(self.random_phase), unit: "" },
            },
            Setting {
                category: "unison",
                name: "random seed",
                value: choice(usize::from(self.seed_by_time), options::RANDOM_SEEDS),
            },
            Setting {
                category: "unison",
                name: "seed",
                value: SettingValue::Number { value: f64::from(self.seed), unit: "" },
            },
            Setting {
                category: "unison",
                name: "spread mode",
                value: choice(
                    SPREAD_MODES_IN_ORDER.iter().position(|&mode| mode == self.spread_mode).unwrap_or(0),
                    options::SPREAD_MODES,
                ),
            },
            Setting {
                category: "unison",
                name: "blend law",
                value: choice(usize::from(self.serum_blend), options::BLEND_LAWS),
            },
            Setting { category: "unison", name: "detune law", value: choice(self.detune_law, options::DETUNE_LAWS) },
            Setting {
                category: "unison",
                name: "spread law",
                value: choice(usize::from(self.serum_spread), options::SPREAD_LAWS),
            },
            Setting {
                category: "warp",
                name: "warp mode",
                value: choice(
                    PHASE_WARPS_IN_ORDER.iter().position(|&warp| warp == self.warp).unwrap_or(0),
                    options::PHASE_WARPS,
                ),
            },
            Setting {
                category: "warp",
                name: "remap points",
                value: SettingValue::Whole {
                    value: self.remap.len() as i64,
                    least: super::mseg::FEWEST_POINTS as i64,
                    most: MOST_REMAP_POINTS as i64,
                },
            },
            Setting {
                category: "spectral warp",
                name: "spectral warp mode",
                value: choice(
                    SPECTRAL_WARPS_IN_ORDER.iter().position(|&warp| warp == self.spectral).unwrap_or(0),
                    options::SPECTRAL_WARPS,
                ),
            },
            Setting {
                category: "",
                name: "quality",
                value: choice(
                    QUALITIES_IN_ORDER.iter().position(|&steps| steps == self.steps_an_octave).unwrap_or(0),
                    options::QUALITIES,
                ),
            },
            Setting {
                category: "",
                name: "interpolation",
                value: choice(
                    FRAME_INTERPOLATIONS_IN_ORDER.iter().position(|&how| how == self.interpolation).unwrap_or(0),
                    options::FRAME_INTERPOLATIONS,
                ),
            },
            Setting {
                category: "",
                name: "rebuild time",
                value: SettingValue::Number { value: self.rebuild_milliseconds, unit: "milliseconds" },
            },
            Setting {
                category: "",
                name: "sync",
                value: choice(
                    SYNC_MODES_IN_ORDER.iter().position(|&mode| mode == self.sync).unwrap_or(0),
                    options::SYNC_MODES,
                ),
            },
        ];
        settings.push(Setting {
            category: "",
            name: "oversampling",
            value: choice(
                FACTORS.iter().position(|&factor| factor == self.oversampling).unwrap_or(0),
                options::OVERSAMPLING,
            ),
        });
        if self.sync != SyncMode::Off {
            settings.push(Setting {
                category: "",
                name: "sync smoothing",
                value: choice(
                    SYNC_SMOOTHINGS_IN_ORDER
                        .iter()
                        .position(|&smoothing| smoothing == self.sync_smoothing)
                        .unwrap_or(0),
                    options::SMOOTHINGS,
                ),
            });
        }
        // The remap curve's points are offered while a remap is the warp; kept, and settable,
        // whatever the warp, so that a saved patch loads in any order.
        if self.remapping() {
            settings.extend(REMAP_POINTS.settings(&self.remap));
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger = Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            "unison" => changed.unison = change.whole(1, MOST_COPIES as i64)? as usize,
            "detune curve" => changed.detune_power = change.number()?,
            "random phase" => {
                let amount = change.number()?;
                if !(0.0..=1.0).contains(&amount) {
                    return Err(EditError::OutOfRange);
                }
                changed.random_phase = amount as f32;
            }
            "random seed" => changed.seed_by_time = change.choice(options::RANDOM_SEEDS)? == 1,
            "seed" => {
                changed.seed = match change.number()? {
                    seed if (0.0..=options::MOST_SEED).contains(&seed) && seed.fract() == 0.0 => seed as u32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            "spread mode" => {
                changed.spread_mode = SPREAD_MODES_IN_ORDER[change.choice(options::SPREAD_MODES)?];
            }
            "blend law" => changed.serum_blend = change.choice(options::BLEND_LAWS)? == 1,
            "detune law" => changed.detune_law = change.choice(options::DETUNE_LAWS)?,
            "spread law" => changed.serum_spread = change.choice(options::SPREAD_LAWS)? == 1,
            "warp mode" => {
                changed = changed.warped(PHASE_WARPS_IN_ORDER[change.choice(options::PHASE_WARPS)?]);
            }
            "spectral warp mode" => {
                changed = changed.spectrally(SPECTRAL_WARPS_IN_ORDER[change.choice(options::SPECTRAL_WARPS)?]);
            }
            "quality" => {
                changed.steps_an_octave = QUALITIES_IN_ORDER[change.choice(options::QUALITIES)?];
            }
            "interpolation" => {
                changed.interpolation = FRAME_INTERPOLATIONS_IN_ORDER[change.choice(options::FRAME_INTERPOLATIONS)?];
            }
            "rebuild time" => {
                let milliseconds = change.number()?;
                if !(milliseconds.is_finite() && milliseconds > 0.0) {
                    return Err(EditError::OutOfRange);
                }
                changed.rebuild_milliseconds = milliseconds;
            }
            "sync" => changed.sync = SYNC_MODES_IN_ORDER[change.choice(options::SYNC_MODES)?],
            "oversampling" => changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?],
            "sync smoothing" => {
                changed.sync_smoothing = SYNC_SMOOTHINGS_IN_ORDER[change.choice(options::SMOOTHINGS)?];
            }
            "remap points" => {
                let count = change.whole(super::mseg::FEWEST_POINTS as i64, MOST_REMAP_POINTS as i64)? as usize;
                // A new point starts where the last one does, as an MSEG's does.
                let mut points = self.remap.to_vec();
                points.truncate(count);
                while points.len() < count {
                    let last = points.last().expect("a remap curve has two points or more");
                    points.push(MsegPoint::new(last.start, last.length));
                }
                changed.remap = Arc::from(points);
            }
            _ => {
                let mut points = self.remap.to_vec();
                REMAP_POINTS.set(&mut points, name, change)?;
                changed.remap = Arc::from(points);
            }
        }
        Ok(Arc::new(changed))
    }

    /// A newly chosen warp or spectral warp forgets its amount's rest, so the mode's neutral
    /// amount is heard, as when the module is new; a rest the patch kept would hold it where the
    /// last mode had it, which a patch saved and loaded between the two always does.
    fn forgets_rests(&self, name: &str, change: &crate::settings::SettingChange) -> Vec<usize> {
        match name {
            "warp mode"
                if change
                    .choice(options::PHASE_WARPS)
                    .is_ok_and(|chosen| PHASE_WARPS_IN_ORDER[chosen] != self.warp) =>
            {
                vec![Self::WARP]
            }
            "spectral warp mode"
                if change
                    .choice(options::SPECTRAL_WARPS)
                    .is_ok_and(|chosen| SPECTRAL_WARPS_IN_ORDER[chosen] != self.spectral) =>
            {
                vec![Self::SPECTRAL]
            }
            _ => Vec::new(),
        }
    }

    /// The remap curve's points split or removed, as an MSEG's are.
    fn reshaped(
        &self,
        change: crate::settings::Reshape,
        rests: &[f32],
    ) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let first = WavetableOscillator::REMAP_FIRST;
        let points = PointSet::resting(&self.remap, rests, first);
        let count = points.len();
        let next = |k: usize| (k + 1 < count).then_some(k + 1);
        let (points, after) = PointSet::reshape(points, change, &next, MOST_REMAP_POINTS)?;
        // The inputs before the points stay; a point's three go with their point.
        let mut moved: Vec<Option<usize>> = (0..first).map(Some).collect();
        for to in after {
            moved.extend((0..3).map(|part| to.map(|to| first + 3 * to + part)));
        }
        Ok((Arc::new(Self { remap: Arc::from(points), ..self.clone() }), moved))
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if self.unison == 1 {
            unused.extend(["detune curve", "spread mode", "blend law", "detune law", "spread law"]);
        } else if self.unison == 2 || self.detune_law != 0 {
            // The curve spaces the copies between the outermost two, by Vital's law alone.
            unused.push("detune curve");
        }
        // The seeds draw only the random phases.
        if self.random_phase == 0.0 {
            unused.extend(["random seed", "seed"]);
        }
        if !self.remapping() {
            unused.push("remap points");
        }
        if self.audio_rate() {
            unused.push("spectral warp mode");
        }
        unused
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking).used(self.tracking != 0.0),
            Input::frequency("frequency", self.frequency).used(self.tracking == 0.0),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, self.tracking != 0.0),
            Input::stereo_parameter("phase", 0.0, Combines::Adds).unit("cycles"),
            Input::parameter("frame", self.frame, Combines::Adds),
            Input::parameter("detune", self.detune, Combines::Adds)
                .unit("semitones")
                .range(0.0, 12.0)
                .in_category("unison")
                .used(self.unison > 1),
            Input::parameter("blend", self.blend, Combines::Adds).in_category("unison").used(self.unison > 2),
            Input::parameter("spread", self.spread, Combines::Adds).in_category("unison").used(self.unison > 1),
            Input::parameter("warp", self.warp_amount, Combines::Adds)
                .in_category("warp")
                .used(self.warp != PhaseWarp::None),
            Input::parameter("warp phase", 0.0, Combines::Adds).in_category("warp").used(self.warp != PhaseWarp::None),
            Input::parameter("spectral warp", self.spectral_amount, Combines::Adds)
                .in_category("spectral warp")
                .used(!self.audio_rate() && self.spectral != SpectralWarp::None),
            Input::parameter("sweep", self.sweep, Combines::Adds)
                .range(-1.0, 1.0)
                .used(self.interpolation == FrameInterpolation::Sweep),
            Input { straight: true, ..Input::parameter("sync", 0.0, Combines::Adds) }.used(self.sync != SyncMode::Off),
            Input::parameter("sync window", self.sync_window, Combines::Adds)
                .range(0.0, 1.0)
                .used(self.sync == SyncMode::Window),
            Input { straight: true, signal: Signal::Many(MOST_COPIES), ..Input::audio("copy FM") }.in_category("FM"),
            Input::parameter("copy FM depth", Self::COPY_FM_DEPTH_REST, Combines::Adds)
                .unit("cycles")
                .in_category("FM"),
            Input::parameter("warp spread", 0.0, Combines::Adds)
                .range(-1.0, 1.0)
                .in_category("warp")
                .used(self.warp != PhaseWarp::None && self.unison > 1),
            Input::parameter("frame spread", 0.0, Combines::Adds)
                .range(-1.0, 1.0)
                .in_category("unison")
                .used(self.audio_rate() && self.unison > 1),
            self.retrigger.input(),
        ]
        .into_iter()
        .chain(REMAP_POINTS.inputs(&self.remap, self.remapping()))
        .collect()
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio"),
            Output::stereo("phase", -0.5, 0.5).sound(),
            Output { signal: Signal::Many(MOST_COPIES), ..Output::audio("copies") },
        ]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking == 0.0 { Voicing::Global } else { Voicing::PerVoice }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let oversampled = if self.raised(config).0 == Factor::One {
            0
        } else {
            let ins: Vec<_> = (0..self.input_count()).map(|port| self.raised_input(port)).collect();
            let outs: Vec<_> = (0..3).map(|port| self.lowered_output(port)).collect();
            debug_assert!(
                self.own_inputs().iter().map(|input| input.signal.channels()).eq(ins.iter().map(|port| port.channels))
                    && self.outputs().iter().map(|out| out.signal.channels()).eq(outs.iter().map(|port| port.channels)),
                "the oversampled ports are the oscillator's"
            );
            Oversampled::memory(&ins, &outs, voices)
        };
        oversampled
            + size_of::<Wavetables>()
            + if self.remapping() { voices * (REMAP_TABLE + 3 * self.remap.len()) * size_of::<f32>() } else { 0 }
            + MOST_COPIES * CHUNK * size_of::<f32>()
            + voices * (size_of::<WaveVoice>() + 2 * Wave::MEMORY)
            + BINS * size_of::<Complex>()
            + SpectralScratch::MEMORY
            + Wave::SCRATCH * size_of::<f32>()
            + RealInverse::memory(FRAME_BITS)
            // Shared with every other module that plays the table this way, and counted by each.
            + if self.audio_rate() {
                Mipmaps::memory(self.table.frames())
            } else {
                0
            }
            + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        // Oversampled, everything is counted at the rate it runs at.
        let (own, config) = self.raised(config);
        let config = &config;
        let every = self.every(config);
        let copies = self.unison.clamp(1, MOST_COPIES);
        let pairs = self.pairs();
        let bump = if copies % 2 == 0 { 1.0 } else { 0.0 };
        let power = self.detune_power;
        // Vital's detune curve: pair p is t = (2p + bump) / (copies - 1) of the way out, bent to
        // (e^(power t) - 1) / (e^power - 1), so that a power of 0 spaces the copies' pitches
        // evenly and more bunches them towards the middle.
        let outward = std::array::from_fn(|pair| {
            let t = (2.0 * pair as f64 + bump) / (copies.max(2) - 1) as f64;
            if power.abs() < 0.005 { t } else { libm::expm1(power * t) / libm::expm1(power) }
        });
        // Nothing is ever the NaN with every bit set, so every cache starts stale.
        const STALE: u32 = u32::MAX;
        let mut voices_made = Vec::with_capacity(voices);
        voices_made.extend((0..voices).map(|voice| WaveVoice {
            phases: [0; MOST_COPIES],
            steps: [0; MOST_COPIES],
            hertz_was: [STALE; 2],
            ratios: [1.0; MOST_COPIES],
            sharpest: 1.0,
            detune_was: STALE,
            gains: (1.0, 0.0),
            lane_gains: [0.0; MOST_COPIES],
            lane_crossing: [0.0; MOST_COPIES],
            crossing: false,
            blend_was: STALE,
            spreading: (1.0, 0.0),
            spread_was: STALE,
            random: seed(numbering.seed(voice) ^ ((self.seed as usize) << 32)),
            seeded: seed(numbering.seed(voice) ^ ((self.seed as usize) << 32)),
            warp: Warp::new(self.warp, self.warp_amount),
            warps: [Warp::new(self.warp, self.warp_amount); MOST_COPIES],
            warp_spread_was: STALE,
            warp_speed: 1.0,
            warp_was: STALE,
            waves: [Wave::new(), Wave::new()],
            levels: [0; 2],
            current: 0,
            built: None,
            until: 0,
            faded: every,
            note_phases: [0; 2],
            note_steps: [0; 2],
            starts: [0; MOST_COPIES],
            sync_was: 0.0,
            backward: false,
            due: None,
        }));
        // floor(2^(k / n)) for k from 0 to 10 n, by our own exp2 so that every machine has the
        // same steps; 2^10 is exact, so the last is all the harmonics there are.
        let mut steps = [0u16; MOST_STEPS];
        let n = if self.steps_an_octave == ALIASED { 0 } else { self.steps_an_octave.min(16) as usize };
        let counts = if n == 0 { 0 } else { 10 * n + 1 };
        for (k, step) in steps.iter_mut().take(counts).enumerate() {
            *step = pitch::semitones_from(1.0, 12.0 * k as f64 / n as f64).floor() as u16;
        }
        // Each lane's place in pitch, signed: its copy's rank among the copies, the flattest
        // first, an odd number's middle copy one copy in its two lanes, ties by lane. Fixed here,
        // as every law places the lanes in the same order at any detune.
        let lanes_out = serum_lanes(self.detune_law, copies);
        let from_outside = self.serum_blend || self.detune_law != 0;
        let place = |lane: usize| match &lanes_out {
            Some(out) => out[lane],
            None => {
                let pair = lane / 2;
                let sharp = (lane % 2 == 0) == sharp_left(pair, pairs, from_outside);
                if sharp { outward[pair] } else { -outward[pair] }
            }
        };
        // In an array, as a module's build takes only the memory it declares.
        let mut lanes = [0usize; MOST_COPIES];
        let mut count = 0;
        for lane in (0..2 * pairs).filter(|&lane| !(copies % 2 == 1 && lane == 1)) {
            lanes[count] = lane;
            count += 1;
        }
        let ranked = &mut lanes[..count];
        ranked.sort_unstable_by(|&a, &b| place(a).total_cmp(&place(b)).then(a.cmp(&b)));
        let mut ranks = [0u8; MOST_COPIES];
        for (rank, &lane) in ranked.iter().enumerate() {
            ranks[lane] = rank as u8;
        }
        if copies % 2 == 1 {
            ranks[1] = ranks[0];
        }
        // How far each lane moves for a spread of 1: by its place, the outermost 1 either way, so
        // that the spread follows the pitch; or by its copy's rank as Serum's helpers have it
        // (serum-notes/serum-warps.md, section 4), the flattest unmoved and the rest by halves
        // either side, 2^-ceil(r / 2) for the warp and 2^-ceil((r + 1) / 2) for the frame, down
        // for an odd rank: Serum's Uni Warp and Uni WTPos, the spread 2u - 1 of their knob u.
        // Serum spreads each copy's knob and maps it by the mode's law; here the amount is
        // spread, which is the same for a law that is a line.
        let serum_weight = |rank: u8, later: f64| -> f32 {
            if rank == 0 {
                return 0.0;
            }
            let size = 0.5f64.powf(((f64::from(rank) + later) / 2.0).ceil());
            (if rank % 2 == 1 { -size } else { size }) as f32
        };
        let warp_weights: [f32; MOST_COPIES] =
            std::array::from_fn(|lane| match (self.serum_spread, lane < 2 * pairs) {
                (_, false) => 0.0,
                (true, true) => serum_weight(ranks[lane], 0.0),
                (false, true) => place(lane) as f32,
            });
        let frame_weights: [f32; MOST_COPIES] =
            std::array::from_fn(|lane| match (self.serum_spread, lane < 2 * pairs) {
                (_, false) => 0.0,
                (true, true) => serum_weight(ranks[lane], 1.0),
                (false, true) => place(lane) as f32,
            });
        let mut of_rank = [0u8; MOST_COPIES];
        for (rank, &lane) in ranked.iter().enumerate() {
            of_rank[rank] = lane as u8;
        }
        let module = Box::new(Wavetables {
            table: Arc::clone(&self.table),
            copies,
            pairs,
            ranks,
            of_rank,
            warp_weights,
            frame_weights,
            remap_parts: match self.warp {
                PhaseWarp::Remap(n) => n,
                _ => 0,
            },
            remap: Arc::clone(&self.remap),
            remap_tables: vec![0.0; if self.remapping() { voices * REMAP_TABLE } else { 0 }].into_boxed_slice(),
            // Nothing is the NaN with every bit set, so every voice works its curve out at first.
            remap_seen: vec![
                f32::from_bits(u32::MAX);
                if self.remapping() { voices * 3 * self.remap.len() } else { 0 }
            ]
            .into_boxed_slice(),
            copy_waves: vec![[0.0; CHUNK]; MOST_COPIES].into_boxed_slice(),
            outward,
            spaced: self.spread_mode.spaces(copies),
            serum_blend: self.serum_blend,
            lanes_out,
            from_outside,
            places: places(copies),
            random_phase: self.random_phase,
            seed_by_time: self.seed_by_time,
            warping: self.warp,
            // The mipmaps are made from the table as it is, so no spectral warp can be read.
            spectral: if self.audio_rate() { SpectralWarp::None } else { self.spectral },
            // Made here, off the audio thread, the first time the table is played this way.
            mipmaps: self.audio_rate().then(|| Arc::clone(self.table.mipmaps())),
            warping_room: SpectralScratch::new(),
            voices: voices_made,
            inverse: RealInverse::new(FRAME_BITS),
            spectrum: vec![Complex::ZERO; BINS].into_boxed_slice(),
            scratch: vec![0.0; Wave::SCRATCH].into_boxed_slice(),
            period: 1.0 / config.sample_rate,
            oversampled: own.times() as f64,
            every,
            retrigger: self.retrigger,
            numbering,
            by: if self.tracking == 0.0 { WavetableOscillator::FREQUENCY } else { WavetableOscillator::PITCH },
            steps,
            counts,
            aliased: self.steps_an_octave == ALIASED,
            interpolation: self.interpolation,
            sync: self.sync,
            smoothing: self.sync_smoothing,
        });
        let module: Box<dyn Module> = if own == Factor::One {
            module
        } else {
            Oversampled::wrap(
                module,
                own,
                (0..self.input_count()).map(|port| self.raised_input(port)).collect(),
                (0..3).map(|port| self.lowered_output(port)).collect(),
                voices,
            )
        };
        self.retrigger.wrap(module, WavetableOscillator::TRIGGER, numbering)
    }
}

/// Brings a voice's steps up to date with the pitch it hears in each channel, or at once where its
/// ratios are `stale`. Each step is converted to a phase one lane at a time: the processor
/// converts a double in one instruction, and converting eight side by side exactly is slower.
#[inline(always)]
fn keep_steps(playing: &mut WaveVoice, hertz: [f32; 2], stale: bool, pairs: usize, period: f64) {
    for side in 0..2 {
        if stale || hertz[side].to_bits() != playing.hertz_was[side] {
            playing.hertz_was[side] = hertz[side].to_bits();
            let step = f64::from(hertz[side]) * period;
            // Going backwards for the reverse sync, every step is turned round.
            let step = if playing.backward { -step } else { step };
            playing.note_steps[side] = step_of(step);
            for pair in 0..pairs {
                let lane = 2 * pair + side;
                playing.steps[lane] = step_of(step * playing.ratios[lane]);
            }
        }
    }
}

/// sin(pi x / 2) and cos(pi x / 2), for x from 0 to 1, by the oscillator's sine.
fn quarter_turn(x: f32) -> (f32, f32) {
    let x = f64::from(x);
    (sin_of_phase(phase_of_cycles(x / 4.0)), sin_of_phase(phase_of_cycles((1.0 - x) / 4.0)))
}

impl Wavetables {
    /// How far into the rebuild time a voice looks again at its wave, after its note's first:
    /// spread evenly over the patch's voices, by the patch's number for the voice. 32 notes of
    /// three oscillators struck at once make a worst block of 32 percent of the budget so, and
    /// 90 without.
    fn stagger(&self, voice: usize) -> u32 {
        let number = self.numbering.number(voice) as u64;
        (number * u64::from(self.every) / self.numbering.patch as u64) as u32
    }

    /// Builds the voice's wave again if what it would be built from has changed: `position` in
    /// the table, `fastest`, the greatest step of any lane in cycles a sample, the spectral warp's
    /// `amount`, and, for vocode, `hertz`, the voice's pitch. The first wave a voice has since its
    /// note is played at once; any after, faded to linearly over the rebuild time.
    ///
    /// A wave keeps every harmonic the fastest lane can play below half the sample rate the
    /// oscillator is built under, which oversampled is not the rate it runs at: `fastest` is in
    /// cycles a sample of the first, so that the rate above is left to sidebands. That is
    /// floor(0.5 / fastest), 1024 at most, rounded down to the quality's steps; `fastest` is the
    /// pitch of the higher channel over the rate, times the sharpest copy's ratio and the warp's
    /// speed ([`WavetableOscillator::steps_an_octave`] has what the steps cost and save).
    fn look_again(&mut self, voice: usize, position: f32, fastest: f64, amount: f32, hertz: f64, sweep: f32) {
        let harmonics = if self.aliased {
            MOST_HARMONICS
        } else if fastest > 0.0 {
            (0.5 / fastest).min(MOST_HARMONICS as f64) as usize
        } else {
            MOST_HARMONICS
        };
        // The audio-rate crossfade builds nothing: a look chooses the level of the mipmaps, in
        // their own eighth-octave steps, and fades to a new one as to a new wave.
        if let Some(mipmaps) = &self.mipmaps {
            let level = mipmaps.level_for(harmonics);
            let playing = &mut self.voices[voice];
            if playing.built.is_some_and(|built| built.1 == level) {
                return;
            }
            playing.faded = if playing.built.is_some() { 0 } else { self.every };
            playing.built = Some((0, level, 0, 0, 0));
            playing.current = 1 - playing.current;
            playing.levels[playing.current] = level;
            return;
        }
        let steps = &self.steps[..self.counts];
        let harmonics = match steps.partition_point(|&step| usize::from(step) <= harmonics) {
            _ if steps.is_empty() => harmonics,
            0 => 0,
            below => usize::from(steps[below - 1]),
        };
        let position = self.placed(position);
        // No test catches leaving vocode's pitch out of what a wave is built from: it matters
        // only where the pitch moves too little to change the count of harmonics, and then the
        // stale wave differs in one harmonic's level by under a hundredth.
        let hertz = if self.spectral == SpectralWarp::Vocode { hertz } else { 0.0 };
        let sweep = if self.interpolation == FrameInterpolation::Sweep { sweep.clamp(-1.0, 1.0) } else { 0.0 };
        let built = (position.to_bits(), harmonics, amount.to_bits(), hertz.to_bits(), sweep.to_bits());
        let playing = &mut self.voices[voice];
        if playing.built == Some(built) {
            return;
        }
        // An instant step goes to its new frame with no fade.
        let cut =
            self.interpolation == FrameInterpolation::InstantStep && playing.built.is_some_and(|was| was.0 != built.0);
        playing.faded = if playing.built.is_some() && !cut { 0 } else { self.every };
        playing.built = Some(built);
        playing.current = 1 - playing.current;
        warped_spectrum(
            &self.table,
            position,
            harmonics,
            self.spectral,
            amount,
            hertz,
            self.interpolation.of_table(sweep),
            &mut self.spectrum,
            &mut self.warping_room,
        );
        playing.waves[playing.current].build(&self.spectrum, &self.inverse, &mut self.scratch);
    }

    /// Where in the table a wave is built for `position`: within it, and at the nearest frame
    /// where the interpolation steps.
    fn placed(&self, position: f32) -> f32 {
        let position = position.clamp(0.0, 1.0);
        let last = self.table.frames() - 1;
        if self.interpolation.steps() && last > 0 { (position * last as f32).round() / last as f32 } else { position }
    }

    /// Brings a voice's ratios, steps, gains, and spreading up to date with the detune, pitch,
    /// blend, and spread it hears, working out again only what has changed.
    #[allow(clippy::too_many_arguments)]
    fn keep_up(
        &mut self,
        voice: usize,
        detune: f32,
        hertz: [f32; 2],
        blend: f32,
        spread: f32,
        warp: f32,
        warp_spread: f32,
    ) {
        let (pairs, period) = (self.pairs, self.period);
        let playing = &mut self.voices[voice];
        if warp.to_bits() != playing.warp_was || warp_spread.to_bits() != playing.warp_spread_was {
            playing.warp_was = warp.to_bits();
            playing.warp_spread_was = warp_spread.to_bits();
            playing.warp = Warp::new(self.warping, warp);
            // Each lane's amount, its spread held to 0..1, as Serum holds each copy's knob.
            let mut fastest = playing.warp.speed();
            for lane in 0..2 * pairs {
                let weight = self.warp_weights[lane];
                playing.warps[lane] = if weight == 0.0 || warp_spread == 0.0 {
                    playing.warp
                } else {
                    Warp::new(self.warping, (warp + warp_spread * weight).clamp(0.0, 1.0))
                };
                fastest = fastest.max(playing.warps[lane].speed());
            }
            playing.warp_speed = fastest;
        }
        let mut steps_stale = false;
        if detune.to_bits() != playing.detune_was {
            playing.detune_was = detune.to_bits();
            // As pitch::semitones_from(1.0, ...) for each pair, all pairs at once.
            let ups = pitch::exp2_many(&std::array::from_fn::<f64, { MOST_COPIES / 2 }, _>(|pair| {
                self.outward[pair] * f64::from(detune) / 12.0
            }));
            let mut sharper = [1.0f64; MOST_COPIES / 2];
            if let Some(out) = &self.lanes_out {
                // Lane by lane, each its own way out.
                let ratios = pitch::exp2_many(&std::array::from_fn::<f64, MOST_COPIES, _>(|lane| {
                    out[lane] * f64::from(detune) / 12.0
                }));
                for pair in 0..pairs {
                    playing.ratios[2 * pair] = ratios[2 * pair];
                    playing.ratios[2 * pair + 1] = ratios[2 * pair + 1];
                    sharper[pair] = ratios[2 * pair].max(ratios[2 * pair + 1]);
                }
            }
            for pair in (0..pairs).filter(|_| self.lanes_out.is_none()) {
                let up = 1.0 * ups[pair];
                // Pair by pair, one side flat and the other sharp, and then the other way.
                let (left, right) =
                    if sharp_left(pair, pairs, self.from_outside) { (up, 1.0 / up) } else { (1.0 / up, up) };
                playing.ratios[2 * pair] = left;
                playing.ratios[2 * pair + 1] = right;
                sharper[pair] = left.max(right);
            }
            // The greatest by halves, where one after another made a chain of sixteen that each
            // waited on the last; a maximum is the same whichever order it is taken in.
            let mut width = MOST_COPIES / 2;
            while width > 1 {
                width /= 2;
                for k in 0..width {
                    sharper[k] = sharper[k].max(sharper[k + width]);
                }
            }
            playing.sharpest = sharper[0];
            steps_stale = true;
        }
        keep_steps(playing, hertz, steps_stale, pairs, period);
        let blend_changed = blend.to_bits() != playing.blend_was;
        if blend_changed {
            playing.blend_was = blend.to_bits();
            // Vital's levels, more than two copies: from the blend b, the middle pair at g c and
            // the rest at g d, c = 1 - 0.6 b, d = 0.6 (1 - (1 - b)^2), g = 1 / sqrt(c^2 + d^2
            // (P - 1)), so that their power is the same at every blend.
            playing.gains = if self.serum_blend {
                serum_gains(self.copies, blend)
            } else if self.copies <= 2 {
                (1.0, 0.0)
            } else {
                let b = blend.clamp(0.0, 1.0);
                let middle = 1.0 - 0.6 * b;
                let rest = 0.6 * (1.0 - (1.0 - b) * (1.0 - b));
                let rest_pairs = (pairs - 1) as f32;
                let gain = 1.0 / (middle * middle + rest * rest * rest_pairs).sqrt();
                (gain * middle, gain * rest)
            };
            let (middle, rest) = playing.gains;
            playing.lane_gains = std::array::from_fn(|lane| match lane {
                0 | 1 => middle,
                _ if lane < 2 * pairs => rest,
                _ => 0.0,
            });
        }
        let spread_changed = spread.to_bits() != playing.spread_was;
        if spread_changed {
            playing.spread_was = spread.to_bits();
            // Sides: with x = (1 + spread) / 2, each channel is itself times sin(pi x / 2) and
            // the other times cos(pi x / 2), so 1 leaves them as they are, exactly where cos(pi /
            // 2) in floating point is not quite nothing, and 0 makes both the same. Spaced, each
            // pair is spread by its own place below, and the sides are left be.
            if !self.spaced && self.serum_blend {
                playing.spreading = serum_pan(spread);
            } else if !self.spaced {
                let x = 0.5 + 0.5 * spread.clamp(0.0, 1.0);
                playing.spreading = if x >= 1.0 { (1.0, 0.0) } else { quarter_turn(x) };
            }
        }
        // Serum's middle copy, where there is an odd number, and a lone copy are not panned: their
        // two lanes, one wave, are whole in each channel at their level.
        if self.serum_blend && !self.spaced && self.copies % 2 == 1 && (blend_changed || spread_changed) {
            let (stay, cross) = playing.spreading;
            let middle = playing.gains.0 / (stay + cross);
            playing.lane_gains[0] = middle;
            playing.lane_gains[1] = middle;
        }
        // Spaced, a pair at place w of the spread s (super::unison::places) is spread as the
        // sides are by s w: its lanes panned by equal power to -s w and s w, which is the same.
        // So at no spread the two modes agree to within rounding, a copy between the sides need
        // not choose one channel of a stereo pitch or phase, and the detune curve bunches pitches,
        // not places. It costs one more multiply and add a lane a sample, only where some lane
        // crosses.
        if self.spaced && (blend_changed || spread_changed) {
            let s = if spread.is_finite() { spread.clamp(0.0, 1.0) } else { 1.0 };
            playing.crossing = false;
            for pair in 0..pairs {
                let x = 0.5 + 0.5 * s * self.places[pair];
                let (stay, cross) = if x >= 1.0 { (1.0, 0.0) } else { quarter_turn(x) };
                let gain = if pair == 0 { playing.gains.0 } else { playing.gains.1 };
                for lane in [2 * pair, 2 * pair + 1] {
                    playing.lane_gains[lane] = gain * stay;
                    playing.lane_crossing[lane] = gain * cross;
                }
                playing.crossing |= cross != 0.0;
            }
        }
    }
}

impl Wavetables {
    /// Works voice `voice`'s remap curve out again where its points' values at sample `n`
    /// differ from those it was worked out from: at once when a point is set, so that the
    /// same samples come whatever the host's blocks.
    fn keep_remap(&mut self, voice: usize, inputs: &Inputs<'_>, n: usize) {
        let values = 3 * self.remap.len();
        let seen = &mut self.remap_seen[voice * values..(voice + 1) * values];
        let mut changed = false;
        for (i, was) in seen.iter_mut().enumerate() {
            let value = inputs.mono(WavetableOscillator::REMAP_FIRST + i, voice)[n];
            if value.to_bits() != was.to_bits() {
                *was = value;
                changed = true;
            }
        }
        if changed {
            let table = &mut self.remap_tables[voice * REMAP_TABLE..(voice + 1) * REMAP_TABLE];
            remap_curve(&self.remap, seen, table);
        }
    }
}

/// The remap curve at evenly spaced places from 0 to 1 of its width: the points' segments as an
/// MSEG draws them, each start a level and each length a share, the lengths of all but the last
/// point made the whole width; `values` each point's start, length, and halfway in turn. With no
/// width it is the straight line.
fn remap_curve(points: &[MsegPoint], values: &[f32], table: &mut [f32]) {
    let count = points.len();
    let start = |k: usize| values[3 * k];
    let length = |k: usize| f64::from(values[3 * k + 1].max(0.0));
    let width: f64 = (0..count - 1).map(length).sum();
    let last = (table.len() - 1) as f64;
    if !(width > 0.0) {
        for (i, out) in table.iter_mut().enumerate() {
            *out = (i as f64 / last) as f32;
        }
        return;
    }
    let (mut k, mut before) = (0, 0.0);
    let mut curve = curve_of(&points[0], Bend::new(f64::from(values[2])));
    for (i, out) in table.iter_mut().enumerate() {
        let at = i as f64 / last * width;
        while k + 2 < count && before + length(k) <= at {
            before += length(k);
            k += 1;
            curve = curve_of(&points[k], Bend::new(f64::from(values[3 * k + 2])));
        }
        let span = length(k);
        let along = if span > 0.0 { ((at - before) / span).clamp(0.0, 1.0) } else { 1.0 };
        let (a, b) = (start(k), start(k + 1));
        *out = a + curve.at(along) as f32 * (b - a);
    }
}

impl Module for Wavetables {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, outputs: Outputs<'_>) {
        // Made four times, so that an oscillator not synced runs none of the sync's work, and
        // each way of reading is its own loop.
        match (self.sync != SyncMode::Off, self.mipmaps.is_some()) {
            (false, false) => self.play::<false, false>(voices, inputs, outputs),
            (true, false) => self.play::<true, false>(voices, inputs, outputs),
            (false, true) => self.play::<false, true>(voices, inputs, outputs),
            (true, true) => self.play::<true, true>(voices, inputs, outputs),
        }
    }

    /// By time, the phases are drawn from the voice's own number, the sample the note begins
    /// at, and the engine's time seed, mixed, so that the same note at another moment, or in an
    /// engine given another seed, draws others; a time seed of 0 adds nothing, so a rendering
    /// given none draws as before there were time seeds. By note, from the voice's series, which
    /// goes on from note to note.
    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        if self.seed_by_time {
            let playing = &mut self.voices[voice];
            let session = if time_seed == 0 { 0 } else { seed(time_seed as usize).rotate_left(17) };
            let mixed = playing.seeded ^ seed(now as usize) ^ session;
            // Xorshift never leaves 0, so 0 is taken as the voice's own seed.
            playing.random = if mixed == 0 { playing.seeded } else { mixed };
        }
        self.note_on(voice, first);
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.voices[voice].until = 0;
        if self.retrigger.restarts(first) {
            self.restart(voice);
        }
    }

    /// Back to the start of the wave, its phases drawn again, and its wave built afresh at once.
    /// Each lane's phase is drawn uniformly within half the random phase of a cycle either way,
    /// the middle copy's once for both its lanes, from the voice's seeded stream
    /// (crate::modules::random), so the draws are the same whatever the host's blocks.
    fn restart(&mut self, voice: usize) {
        let (lanes, amount) = (2 * self.pairs, self.random_phase);
        let odd = self.copies % 2 == 1;
        let playing = &mut self.voices[voice];
        playing.until = 0;
        playing.built = None;
        playing.note_phases = [0; 2];
        playing.sync_was = 0.0;
        playing.due = None;
        if playing.backward {
            playing.backward = false;
            playing.steps = playing.steps.map(Phase::wrapping_neg);
            playing.note_steps = playing.note_steps.map(Phase::wrapping_neg);
        }
        for lane in 0..lanes {
            playing.phases[lane] =
                if amount == 0.0 { 0 } else { phase_of_cycles(draw(&mut playing.random) * 0.5 * f64::from(amount)) };
        }
        // The copy in the middle is the same in both channels.
        if odd {
            playing.phases[0] = playing.phases[1];
        }
        playing.starts = playing.phases;
    }
}

/// What a voice's lanes are read from at a sample.
#[derive(Clone, Copy)]
enum Source<'a> {
    /// Its built wave, faded to from the one before by the share given.
    Built { now: &'a Wave, before: &'a Wave, fade: Option<f32> },
    /// The table's mipmaps, `share` of the way from frame `below` to `above`, at level `now`,
    /// faded to from level `before` by the share given. A read works its cubic from four samples
    /// each time, where a built wave keeps its coefficients: keeping them for the 32 levels
    /// shorter than a frame would take a frame's mipmaps from 314 KB to 489 and help only notes
    /// above about 190 Hz, as lower ones read the full-length levels.
    Mipmapped {
        mipmaps: &'a Mipmaps,
        below: usize,
        above: usize,
        share: f32,
        now: usize,
        before: usize,
        fade: Option<f32>,
    },
}

impl Source<'_> {
    #[inline(always)]
    fn read(&self, at: Phase) -> f32 {
        match *self {
            Self::Built { now, before, fade } => {
                let sample = now.read(at);
                match fade {
                    Some(share) => {
                        let was = before.read(at);
                        was + (sample - was) * share
                    }
                    None => sample,
                }
            }
            Self::Mipmapped { mipmaps, below, above, share, now, before, fade } => {
                let sample = mipmaps.read(below, above, share, now, at);
                match fade {
                    Some(faded) => {
                        let was = mipmaps.read(below, above, share, before, at);
                        was + (sample - was) * faded
                    }
                    None => sample,
                }
            }
        }
    }

    /// As [`Source::read`], but from the mipmaps at a frame of its own, `share` of the way from
    /// `below` to `above`: a lane's frame spread. A built wave is one frame for every lane, so the
    /// frame spread is heard only from the mipmaps, read a lane at a time rather than eight.
    #[inline(always)]
    fn read_framed(&self, at: Phase, (below, above, share): (usize, usize, f32)) -> f32 {
        match *self {
            Self::Built { .. } => self.read(at),
            Self::Mipmapped { mipmaps, now, before, fade, .. } => {
                let sample = mipmaps.read(below, above, share, now, at);
                match fade {
                    Some(faded) => {
                        let was = mipmaps.read(below, above, share, before, at);
                        was + (sample - was) * faded
                    }
                    None => sample,
                }
            }
        }
    }

    /// Each of `N` phases as [`Source::read`] reads it.
    #[inline(always)]
    fn read_many<const N: usize>(&self, at: &[Phase; N]) -> [f32; N] {
        let (mut samples, was, fade) = match *self {
            Self::Built { now, before, fade } => (now.read_many(at), fade.map(|_| before.read_many(at)), fade),
            Self::Mipmapped { mipmaps, below, above, share, now, before, fade } => (
                mipmaps.read_many(below, above, share, now, at),
                fade.map(|_| mipmaps.read_many(below, above, share, before, at)),
                fade,
            ),
        };
        if let (Some(was), Some(share)) = (was, fade) {
            for k in 0..N {
                samples[k] = was[k] + (samples[k] - was[k]) * share;
            }
        }
        samples
    }
}

impl Wavetables {
    /// What [`Module::process`] does, `SYNCING` where the sync is on, and `MIPMAPPED` for the
    /// audio-rate crossfade, which reads the table's mipmaps in place of a built wave.
    #[inline(always)]
    fn play<const SYNCING: bool, const MIPMAPPED: bool>(
        &mut self,
        voices: &Voices<'_>,
        inputs: Inputs<'_>,
        mut outputs: Outputs<'_>,
    ) {
        let syncing = SYNCING;
        let instant = self.interpolation == FrameInterpolation::InstantStep;
        let stepping = self.interpolation == FrameInterpolation::AudioRateStep;
        let copies_heard = outputs.heard(WavetableOscillator::COPIES_OUT);
        let (ranks, of_rank, copies) = (self.ranks, self.of_rank, self.copies);
        let frame_weights = self.frame_weights;
        let phase_heard = outputs.heard(WavetableOscillator::PHASE_OUT);
        // One copy, no warp or remap, and its copies not heard: what the plain loop plays.
        let plain = copies == 1 && self.warping == PhaseWarp::None && self.remap_parts == 0 && !copies_heard;
        for &voice in voices.sounding() {
            let pitch = inputs.stereo(self.by, voice);
            let phase = inputs.stereo(WavetableOscillator::PHASE, voice);
            let frame = inputs.mono(WavetableOscillator::FRAME, voice);
            let detune = inputs.mono(WavetableOscillator::DETUNE, voice);
            let blend = inputs.mono(WavetableOscillator::BLEND, voice);
            let spread = inputs.mono(WavetableOscillator::SPREAD, voice);
            let warp = inputs.mono(WavetableOscillator::WARP, voice);
            let warp_phase = inputs.mono(WavetableOscillator::WARP_PHASE, voice);
            let spectral = inputs.mono(WavetableOscillator::SPECTRAL, voice);
            let sweep = inputs.mono(WavetableOscillator::SWEEP, voice);
            let sync = inputs.mono(WavetableOscillator::SYNC, voice);
            let window = inputs.mono(WavetableOscillator::SYNC_WINDOW, voice);
            let copy_fm: [&[f32]; MOST_COPIES] =
                std::array::from_fn(|c| inputs.channel(WavetableOscillator::COPY_FM, c, voice));
            let fm_depth = inputs.mono(WavetableOscillator::COPY_FM_DEPTH, voice);
            let warp_spread = inputs.mono(WavetableOscillator::WARP_SPREAD, voice);
            let frame_spread = inputs.mono(WavetableOscillator::FRAME_SPREAD, voice);
            // A frame for each lane only where the mipmaps are read and the spread is not 0.
            let framing = MIPMAPPED && copies > 1 && steady(frame_spread) != Some(0.0);
            // Nothing is added where every copy that arrives holds 0, as with nothing connected;
            // a lane hears only the channels of the ranks there are, below the count of copies.
            let fm = copy_fm[..copies].iter().any(|c| steady(c) != Some(0.0));
            let mut ports = outputs.voice(voice);
            let [[left, right], [phase_left, phase_right]] =
                ports.stereo_pair(WavetableOscillator::AUDIO_OUT, WavetableOscillator::PHASE_OUT);
            // One copy whose two channels hear alike and are in step is made once and copied.
            let alike = self.copies == 1
                && same(pitch[0], pitch[1])
                && same(phase[0], phase[1])
                && self.voices[voice].phases[0] == self.voices[voice].phases[1];
            let lanes = if alike { 1 } else { 2 * self.pairs };
            let span = left.len();
            if !SYNCING && !MIPMAPPED && plain && !fm {
                let phases_out = phase_heard.then_some([phase_left, phase_right]);
                self.play_plain(voice, &inputs, [left, right], phases_out, alike);
                continue;
            }
            for n in 0..span {
                // Each lane's phase moved by the copy of its rank that arrives, times the depth.
                let fm_offsets: [Phase; MOST_COPIES] = if fm {
                    std::array::from_fn(|lane| offset_of(fm_depth[n] * copy_fm[usize::from(ranks[lane])][n]))
                } else {
                    [0; MOST_COPIES]
                };
                let hertz = [pitch[0][n], pitch[1][n]];
                self.keep_up(voice, detune[n], hertz, blend[n], spread[n], warp[n], warp_spread[n]);
                if self.remap_parts > 0 {
                    self.keep_remap(voice, &inputs, n);
                }
                // An instant step looks again at once when the nearest frame changes.
                if instant
                    && let Some(built) = self.voices[voice].built
                    && built.0 != self.placed(frame[n]).to_bits()
                {
                    self.voices[voice].until = 0;
                }
                if self.voices[voice].until == 0 {
                    let first = self.voices[voice].built.is_none();
                    let playing = &self.voices[voice];
                    let pitch_hertz = f64::from(hertz[0]).abs().max(f64::from(hertz[1]).abs());
                    let fastest = pitch_hertz * self.period * self.oversampled * playing.sharpest * playing.warp_speed;
                    self.look_again(voice, frame[n], fastest, spectral[n], pitch_hertz, sweep[n]);
                    // After a note's first wave, each voice looks again at a different point of
                    // the rebuild time, by its number, so that a chord struck at once does not build
                    // all its waves in the same block for as long as it is held.
                    self.voices[voice].until = if first { self.every - self.stagger(voice) } else { self.every };
                }
                let every = self.every;
                let playing = &mut self.voices[voice];
                playing.until -= 1;
                let fade = (playing.faded < every).then(|| {
                    playing.faded += 1;
                    playing.faded as f32 / every as f32
                });
                let source = match &self.mipmaps {
                    Some(mipmaps) if MIPMAPPED => {
                        let last = mipmaps.frames() - 1;
                        let along = frame[n].clamp(0.0, 1.0) * last as f32;
                        // The step takes the nearest frame whole, as the instant step does.
                        let along = if stepping { along.round() } else { along };
                        let below = (along as usize).min(last);
                        Source::Mipmapped {
                            mipmaps,
                            below,
                            above: (below + 1).min(last),
                            share: along - below as f32,
                            now: playing.levels[playing.current],
                            before: playing.levels[1 - playing.current],
                            fade,
                        }
                    }
                    _ => Source::Built {
                        now: &playing.waves[playing.current],
                        before: &playing.waves[1 - playing.current],
                        fade,
                    },
                };
                // Each lane's frame, the frame spread by its weight, as the frame is placed.
                let lane_frames: Option<[(usize, usize, f32); MOST_COPIES]> = match &source {
                    Source::Mipmapped { mipmaps, .. } if framing => {
                        let last = mipmaps.frames() - 1;
                        Some(std::array::from_fn(|lane| {
                            let at = (frame[n] + frame_spread[n] * frame_weights[lane]).clamp(0.0, 1.0);
                            let along = at * last as f32;
                            let along = if stepping { along.round() } else { along };
                            let below = (along as usize).min(last);
                            (below, (below + 1).min(last), along - below as f32)
                        }))
                    }
                    _ => None,
                };
                let offsets = [offset_of(phase[0][n]), offset_of(phase[1][n])];
                let warp_offset = offset_of(warp_phase[n]);
                // A lane's sample at a phase, as the reading below makes it, but for the copy FM,
                // which the sync's smoothing leaves out of the jumps it estimates.
                let parts = self.remap_parts;
                let remap_table: &[f32] =
                    if parts > 0 { &self.remap_tables[voice * REMAP_TABLE..(voice + 1) * REMAP_TABLE] } else { &[] };
                let lane_at = |at: Phase, lane: usize| {
                    let at = at.wrapping_add(offsets[lane % 2]);
                    let at = if parts > 0 {
                        remap(remap_table, parts, playing.warps[lane].amount(), at, warp_offset)
                    } else {
                        at
                    };
                    let (at, loud) = playing.warps[lane].apply(at, warp_offset);
                    let sample = match &lane_frames {
                        Some(frames) => source.read_framed(at, frames[lane]),
                        None => source.read(at),
                    };
                    sample * loud
                };
                // A lane's slope at a phase, per sample at `step`, by the difference across a
                // 65536th of a cycle.
                let slope_at = |at: Phase, lane: usize, step: Phase| {
                    const ACROSS: Phase = 1 << 48;
                    let rise = lane_at(at.wrapping_add(ACROSS), lane) - lane_at(at.wrapping_sub(ACROSS), lane);
                    (f64::from(rise) * (step as i64 as f64) / (2.0 * ACROSS as f64)) as f32
                };
                let smoothing = self.smoothing != SyncSmoothing::None;
                // The sync. A rise through 0 between the last sample and this one, a share f of
                // the way, resets the wave the same share of the way between this sample and the
                // next: a sample after the rise, so that this sample, the one before the reset,
                // is still to be made and can be smoothed with the one after it. The jump the
                // reset makes in each channel, and how far it bends the slope, are worked out
                // now, for both; the phases are moved at the next sample, to where they would be
                // had they been reset between. The sound is not late, but the resets are: after
                // the first, a hard-synced wave depends only on when they fall, so this sounds as
                // delaying the whole by a sample would; at 48 kHz they land 21 microseconds late.
                let mut before_reset = None;
                let mut after_reset = None;
                if syncing {
                    // A step times `by`, as a step, either way round.
                    let scaled = |step: Phase, by: f64| ((step as i64 as f64) * by) as i64 as Phase;
                    if let Some(due) = playing.due.take() {
                        let after = 1.0 - f64::from(due.share);
                        if due.reverse {
                            // Turned round at the reset: back by twice as far as it came since.
                            for lane in 0..lanes {
                                let step = playing.steps[lane];
                                playing.phases[lane] =
                                    playing.phases[lane].wrapping_sub(scaled(step, after).wrapping_mul(2));
                                playing.steps[lane] = step.wrapping_neg();
                            }
                            for side in 0..2 {
                                let step = playing.note_steps[side];
                                playing.note_phases[side] =
                                    playing.note_phases[side].wrapping_sub(scaled(step, after).wrapping_mul(2));
                                playing.note_steps[side] = step.wrapping_neg();
                            }
                            playing.backward = !playing.backward;
                        } else {
                            for lane in 0..lanes {
                                playing.phases[lane] =
                                    playing.starts[lane].wrapping_add(scaled(playing.steps[lane], after));
                            }
                            for side in 0..2 {
                                playing.note_phases[side] = scaled(playing.note_steps[side], after);
                            }
                        }
                        after_reset = Some(due);
                    }
                    let (was, is) = (playing.sync_was, sync[n]);
                    playing.sync_was = is;
                    if was <= 0.0 && is > 0.0 {
                        let share = f64::from(was) / f64::from(was - is);
                        let resets = match self.sync {
                            SyncMode::Off => false,
                            SyncMode::Hard | SyncMode::Reverse => true,
                            SyncMode::Window => {
                                let then = playing.note_phases[0].wrapping_add(scaled(playing.note_steps[0], share));
                                then as f64 / CYCLE >= 1.0 - f64::from(window[n])
                            }
                        };
                        if resets {
                            let reverse = self.sync == SyncMode::Reverse;
                            let (mut sizes, mut bends) = ([0.0f32; 2], [0.0f32; 2]);
                            for lane in (0..lanes).take_while(|_| smoothing) {
                                let (step, start) = (playing.steps[lane], playing.starts[lane]);
                                let then = playing.phases[lane].wrapping_add(scaled(step, share));
                                let side = lane % 2;
                                let (gain, across) = (playing.lane_gains[lane], playing.lane_crossing[lane]);
                                // The wave does not jump at a reverse, but its slope turns over.
                                let (size, bend) = if reverse {
                                    (0.0, -2.0 * slope_at(then, lane, step))
                                } else {
                                    (
                                        lane_at(start, lane) - lane_at(then, lane),
                                        slope_at(start, lane, step) - slope_at(then, lane, step),
                                    )
                                };
                                sizes[side] += gain * size;
                                bends[side] += gain * bend;
                                if playing.crossing {
                                    sizes[1 - side] += across * size;
                                    bends[1 - side] += across * bend;
                                }
                            }
                            if alike {
                                sizes[1] = sizes[0];
                                bends[1] = bends[0];
                            }
                            let due = Due { share: share as f32, reverse, sizes, bends };
                            playing.due = Some(due);
                            before_reset = Some(due);
                        }
                    }
                }
                let mut sides = [0.0f32; 2];
                if lanes >= 4 {
                    // Eight lanes at a time, side by side, the last group filled out with lanes
                    // at no gain. Each lane's sample is what the loop below makes it; they are
                    // summed lane by lane across the groups, then each side's in order.
                    let warping = self.warping != PhaseWarp::None;
                    let mut sums = [0.0f32; GROUP];
                    // Spaced, what of each lane crosses to the other side.
                    let mut crossed = [0.0f32; GROUP];
                    let crossing = playing.crossing;
                    for start in (0..lanes).step_by(GROUP) {
                        let mut at: [Phase; GROUP] = std::array::from_fn(|k| {
                            playing.phases[start + k].wrapping_add(offsets[k % 2]).wrapping_add(fm_offsets[start + k])
                        });
                        let mut loud = [1.0f32; GROUP];
                        if warping {
                            for k in 0..GROUP {
                                if parts > 0 {
                                    at[k] = remap(
                                        remap_table,
                                        parts,
                                        playing.warps[start + k].amount(),
                                        at[k],
                                        warp_offset,
                                    );
                                }
                                (at[k], loud[k]) = playing.warps[start + k].apply(at[k], warp_offset);
                            }
                        }
                        let samples = match &lane_frames {
                            Some(frames) => std::array::from_fn(|k| source.read_framed(at[k], frames[start + k])),
                            None => source.read_many(&at),
                        };
                        if copies_heard {
                            for k in 0..GROUP.min(lanes - start) {
                                self.copy_waves[start + k][n] = samples[k] * loud[k];
                            }
                        }
                        let gains = &playing.lane_gains[start..start + GROUP];
                        for k in 0..GROUP {
                            sums[k] += gains[k] * (samples[k] * loud[k]);
                        }
                        if crossing {
                            let across = &playing.lane_crossing[start..start + GROUP];
                            for k in 0..GROUP {
                                crossed[k] += across[k] * (samples[k] * loud[k]);
                            }
                        }
                        let (phases, steps) =
                            (&mut playing.phases[start..start + GROUP], &playing.steps[start..start + GROUP]);
                        for k in 0..GROUP {
                            phases[k] = phases[k].wrapping_add(steps[k]);
                        }
                    }
                    for (k, &sum) in sums.iter().enumerate() {
                        sides[k % 2] += sum;
                    }
                    if crossing {
                        for (k, &sum) in crossed.iter().enumerate() {
                            sides[1 - k % 2] += sum;
                        }
                    }
                }
                // One copy or two, which are never spaced.
                for lane in (0..lanes).take_while(|_| lanes < 4) {
                    let sample = lane_at(playing.phases[lane].wrapping_add(fm_offsets[lane]), lane);
                    if copies_heard {
                        self.copy_waves[lane][n] = sample;
                    }
                    sides[lane % 2] += playing.lane_gains[lane] * sample;
                    playing.phases[lane] = playing.phases[lane].wrapping_add(playing.steps[lane]);
                }
                if alike {
                    sides[1] = sides[0];
                    playing.phases[1] = playing.phases[0];
                }
                for (side, out) in [&mut phase_left[n], &mut phase_right[n]].into_iter().enumerate() {
                    let at = playing.note_phases[side].wrapping_add(offsets[side]);
                    *out = (at as i64 >> 32) as i32 as f32 * (1.0 / 4_294_967_296.0);
                    playing.note_phases[side] = playing.note_phases[side].wrapping_add(playing.note_steps[side]);
                }
                let (stay, cross) = playing.spreading;
                let spreading = |[l, r]: [f32; 2]| {
                    if cross == 0.0 && stay == 1.0 { [l, r] } else { [l * stay + r * cross, r * stay + l * cross] }
                };
                let mut made = spreading(sides);
                // For a reset a share f of the way from one sample to the next: polyBLEP for its
                // jump of J, J (1 - f)^2 / 2 added to the sample before and J f^2 / 2 taken from
                // the one after; and polyBLAMP for its bend of the slope by D a sample,
                // D (1 - x)^3 / 6 added to each, x samples from the reset, f before and 1 - f
                // after.
                if let Some(due) = before_reset {
                    let (sizes, bends) = (spreading(due.sizes), spreading(due.bends));
                    let g = 1.0 - due.share;
                    for side in 0..2 {
                        made[side] += 0.5 * sizes[side] * g * g + bends[side] * g * g * g / 6.0;
                    }
                }
                if let Some(due) = after_reset {
                    let (sizes, bends) = (spreading(due.sizes), spreading(due.bends));
                    let f = due.share;
                    for side in 0..2 {
                        made[side] += -0.5 * sizes[side] * f * f + bends[side] * f * f * f / 6.0;
                    }
                }
                [left[n], right[n]] = made;
            }
            if copies_heard {
                for rank in 0..MOST_COPIES {
                    let lane = usize::from(of_rank[rank % copies]);
                    ports
                        .channel(WavetableOscillator::COPIES_OUT, rank)
                        .copy_from_slice(&self.copy_waves[lane][..span]);
                }
            }
        }
    }
}

impl Wavetables {
    /// The plain case of [`Wavetables::play`]: one copy read from its built wave, with no sync,
    /// warp, remap, or copy FM, and its copies not heard. The same samples as that loop, to the
    /// bit, with what it asks every sample asked once a span of what stands still in it: the
    /// detune, blend, spread, and warps brought up to date once, the pitch only where it moves,
    /// the nearest frame looked for once where the frame stands still, and the phase output
    /// written only where it is heard. Nine such oscillators in each of sixteen voices take 9.9
    /// percent of a block so, and 21.8 by the whole loop: about 14 ns a sample each in place of
    /// 30.
    fn play_plain(
        &mut self,
        voice: usize,
        inputs: &Inputs<'_>,
        [left, right]: [&mut [f32]; 2],
        phases_out: Option<[&mut [f32]; 2]>,
        alike: bool,
    ) {
        let pitch = inputs.stereo(self.by, voice);
        let phase = inputs.stereo(WavetableOscillator::PHASE, voice);
        let frame = inputs.mono(WavetableOscillator::FRAME, voice);
        let detune = inputs.mono(WavetableOscillator::DETUNE, voice);
        let blend = inputs.mono(WavetableOscillator::BLEND, voice);
        let spread = inputs.mono(WavetableOscillator::SPREAD, voice);
        let warp = inputs.mono(WavetableOscillator::WARP, voice);
        let warp_spread = inputs.mono(WavetableOscillator::WARP_SPREAD, voice);
        let spectral = inputs.mono(WavetableOscillator::SPECTRAL, voice);
        let sweep = inputs.mono(WavetableOscillator::SWEEP, voice);
        let still = [detune, blend, spread, warp, warp_spread].iter().all(|input| steady(input).is_some());
        let pitch_still = steady(pitch[0]).is_some() && steady(pitch[1]).is_some();
        let phase_still = steady(phase[0]).is_some() && steady(phase[1]).is_some();
        let frame_still = steady(frame).is_some();
        let instant = self.interpolation == FrameInterpolation::InstantStep;
        let (pairs, period, every) = (self.pairs, self.period, self.every);
        let lanes = if alike { 1 } else { 2 * pairs };
        let mut offsets = [offset_of(phase[0][0]), offset_of(phase[1][0])];
        if still {
            let hertz = [pitch[0][0], pitch[1][0]];
            self.keep_up(voice, detune[0], hertz, blend[0], spread[0], warp[0], warp_spread[0]);
        }
        let mut phases_out = phases_out;
        for n in 0..left.len() {
            let hertz = [pitch[0][n], pitch[1][n]];
            if !still {
                self.keep_up(voice, detune[n], hertz, blend[n], spread[n], warp[n], warp_spread[n]);
            } else if !pitch_still {
                keep_steps(&mut self.voices[voice], hertz, false, pairs, period);
            }
            // An instant step looks again at once when the nearest frame changes; a frame that
            // stands still is found again only by the look it makes.
            if instant
                && (n == 0 || !frame_still)
                && let Some(built) = self.voices[voice].built
                && built.0 != self.placed(frame[n]).to_bits()
            {
                self.voices[voice].until = 0;
            }
            if self.voices[voice].until == 0 {
                let first = self.voices[voice].built.is_none();
                let playing = &self.voices[voice];
                let pitch_hertz = f64::from(hertz[0]).abs().max(f64::from(hertz[1]).abs());
                let fastest = pitch_hertz * period * self.oversampled * playing.sharpest * playing.warp_speed;
                self.look_again(voice, frame[n], fastest, spectral[n], pitch_hertz, sweep[n]);
                self.voices[voice].until = if first { every - self.stagger(voice) } else { every };
            }
            let playing = &mut self.voices[voice];
            playing.until -= 1;
            let fade = (playing.faded < every).then(|| {
                playing.faded += 1;
                playing.faded as f32 / every as f32
            });
            if !phase_still {
                offsets = [offset_of(phase[0][n]), offset_of(phase[1][n])];
            }
            let (now, before) = (&playing.waves[playing.current], &playing.waves[1 - playing.current]);
            let mut sides = [0.0f32; 2];
            for lane in 0..lanes {
                let at = playing.phases[lane].wrapping_add(offsets[lane % 2]);
                let mut sample = now.read(at);
                if let Some(share) = fade {
                    let was = before.read(at);
                    sample = was + (sample - was) * share;
                }
                sides[lane % 2] += playing.lane_gains[lane] * sample;
                playing.phases[lane] = playing.phases[lane].wrapping_add(playing.steps[lane]);
            }
            if alike {
                sides[1] = sides[0];
                playing.phases[1] = playing.phases[0];
            }
            for side in 0..2 {
                if let Some(outs) = &mut phases_out {
                    let at = playing.note_phases[side].wrapping_add(offsets[side]);
                    outs[side][n] = (at as i64 >> 32) as i32 as f32 * (1.0 / 4_294_967_296.0);
                }
                playing.note_phases[side] = playing.note_phases[side].wrapping_add(playing.note_steps[side]);
            }
            let (stay, cross) = playing.spreading;
            [left[n], right[n]] = if cross == 0.0 && stay == 1.0 {
                sides
            } else {
                [sides[0] * stay + sides[1] * cross, sides[1] * stay + sides[0] * cross]
            };
        }
    }
}

/// Serum's random unison: each lane's place out, from -1 to 1 of the detune, for 2 to 16 copies,
/// measured from the copies of a sine apart in Serum's spectrum. The same at every note and
/// every render, but different for each number of copies. Lanes go left then right, pair by
/// pair; the first pair is the middle, and for an even number it is the pair Serum's blend treats
/// as the middle.
const SERUM_RANDOM: [&[f64]; 15] = [
    &[0.7305, -0.2620],
    &[0.0000, 0.0000, 0.5430, -0.2620],
    &[-0.7305, 0.5430, 0.6485, -0.2620],
    &[0.0000, 0.0000, -0.7305, -0.2620, 0.1210, 0.6485],
    &[0.6485, -0.5430, -0.7305, -0.2620, 0.0120, 0.1210],
    &[0.0000, 0.0000, -0.7305, -0.5430, 0.1210, -0.2620, 0.3515, 0.0120],
    &[-0.6485, 0.1210, -0.7305, -0.5430, 0.0120, -0.2620, 0.4880, 0.3515],
    &[0.0000, 0.0000, -0.7305, -0.5430, -0.6485, -0.2620, 0.0350, 0.0120, 0.3515, 0.4880],
    &[0.0120, -0.1210, -0.7305, -0.5430, -0.6485, -0.2620, 0.2190, 0.0350, 0.4880, 0.3515],
    &[0.0000, 0.0000, -0.7305, -0.5430, -0.6485, -0.2620, 0.0350, -0.1210, 0.1445, 0.2190, 0.3515, 0.4880],
    &[-0.0115, 0.3515, -0.7305, -0.5430, -0.6485, -0.2620, 0.1210, -0.1210, 0.2190, 0.0350, 0.4880, 0.1445],
    &[
        0.0000, 0.0000, -0.7305, -0.5430, -0.6485, -0.2620, -0.0115, -0.1210, 0.0350, 0.1210, 0.1445, 0.2190, 0.3635,
        0.4880,
    ],
    &[
        0.4880, -0.3515, -0.7305, -0.5430, -0.6485, -0.2620, -0.0115, -0.1210, 0.1210, 0.0350, 0.2190, 0.1445, 0.8280,
        0.3635,
    ],
    &[
        0.0000, 0.0000, -0.7305, -0.5430, -0.6485, -0.3515, -0.0115, -0.2620, 0.0350, -0.1210, 0.1445, 0.1210, 0.3635,
        0.2190, 0.7930, 0.8280,
    ],
    &[
        -0.4885, 0.0350, -0.7305, -0.5430, -0.6485, -0.3515, -0.0115, -0.2620, 0.1210, -0.1210, 0.2190, 0.1445, 0.8280,
        0.3635, 0.9845, 0.7930,
    ],
];

/// Whether pair `pair` of `pairs` has its sharp copy on the left: Serum's way, counted from the
/// outermost pair, which has, or from the middle, where the innermost pair has its flat copy
/// there (a middle copy of an odd number is pair 0, and the same either way). Serum's was
/// measured on its renders of a wavetable of one harmonic, its spread full and its pan hard left,
/// in each of its four detune modes at 2 to 8 copies: its copies go in pairs panned hard to
/// alternate sides, as Vital's do, and with two copies the sharp copy is on the left.
fn sharp_left(pair: usize, pairs: usize, from_outside: bool) -> bool {
    if from_outside { (pairs - 1 - pair) % 2 == 0 } else { pair % 2 == 1 }
}

/// Each lane's share of the way out for Serum's laws, or none for Vital's curve: super places a
/// pair t of the way out at tan(t) / tan(1), exp at t^2, inv at sin(pi t / 2), each measured from
/// the copies of a sine apart in Serum's spectrum at full detune, within half a cent; Serum's
/// linear is t, Vital's curve at a power of 0. Random is by [`SERUM_RANDOM`]. Every law imported
/// comes within 0.02 to 0.24 dB heard of Serum at 4, 7, and 16 copies.
fn serum_lanes(law: usize, copies: usize) -> Option<[f64; MOST_COPIES]> {
    if law == 0 || copies < 2 {
        return None;
    }
    let mut out = [0.0; MOST_COPIES];
    if law == 4 {
        let row = SERUM_RANDOM[copies - 2];
        out[..row.len()].copy_from_slice(row);
        return Some(out);
    }
    let bump = if copies % 2 == 0 { 1.0 } else { 0.0 };
    for pair in 0..copies.div_ceil(2) {
        let t = (2.0 * pair as f64 + bump) / (copies - 1) as f64;
        let bent = match law {
            1 => t.tan() / 1f64.tan(),
            2 => t * t,
            _ => (std::f64::consts::FRAC_PI_2 * t).sin(),
        };
        // Serum's sides, from the outermost pair in.
        let (left, right) = if sharp_left(pair, copies.div_ceil(2), true) { (bent, -bent) } else { (-bent, bent) };
        out[2 * pair] = left;
        out[2 * pair + 1] = right;
    }
    Some(out)
}
