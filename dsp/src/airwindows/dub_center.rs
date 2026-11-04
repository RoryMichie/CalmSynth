//! Dub Center, Airwindows' bass and sub-octave generator in mono, ported from Surge's copy
//! (libs/airwindows/src/DubCenter.h, DubCenter.cpp, DubCenterProc.cpp; MIT, Chris Johnson).
//!
//! Dub Sub ([`super::dub_sub`]) with its bass made once from both channels: each channel's treble
//! is split off and ground as Dub Sub grinds it, but the bass of the two is averaged, and the one
//! bass and sub-octave voice made from it goes into both channels alike, keeping the low end in
//! the centre. Its gate on silence, which chokes the bumps' ringing, listens to both channels
//! together.
//!
//! ```text
//! bass = (bass left + bass right) / 2
//! left = treble left driveoutput + voices(bass)
//! right = treble right driveoutput + voices(bass)
//! ```
//!
//! The grind, bass, and sub outputs are -1 to 1 (the plugin shows them as -100 to 100%): at 0.5
//! a voice is silent, and below it inverted. All its parameters are the plugin's 0 to 1.
//!
//! Its randomness is C's `rand()`, called three times a sample (the blend of the bumps, and each
//! channel's dither), here drawn from a generator of its own as Dub Sub's is, for the same reason:
//! Surge seeds `rand()` from the clock and shares it, so no port can follow it sample for sample;
//! it was checked against Surge by its spectrograms, and by its difference from Surge being no
//! more than Surge's from itself between runs. Its `noisesource` hiss, a static counter shared by
//! every Dub Center in a process in the plugin, is each one's own here.
//!
//! Tested here (fully dry it is the sound, and its bass is the same in both channels) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::dub_sub::{Bass, DEFAULTS, Rand, Settings, Turn, crossover, dither, grind, hiss, randy, sub_octave};
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "dub center",
    name: "Dub Center",
    title: "Dub Center",
    category: "airwindows/filter",
    order: 421,
    about: "Airwindows' Dub Center, as Surge XT carries it: Dub Sub's bass synthesiser with one bass made from both channels, a ground-up treble in each and a resonant, saturating bass bump and sub-octave in the middle, so that the low end stays centred and solid. For mono-compatible dub and electronic low end from a stereo source.",
    parameters: &[
        Parameter::plain(
            "treble grind",
            0.75,
            "How hard the treble above the crossover is driven into its clip, from 0 to 1.",
        ),
        Parameter::plain(
            "grind output",
            0.5,
            "The level of the treble, from 0, inverted at full level, through 0.5, silent, to 1, full level.",
        ),
        Parameter::plain("crossover", 0.5, "Where the treble and bass split, from 0, low, to 1, higher."),
        Parameter::plain("bass drive", 0.5, "How hard the bass drives its resonant bump, from 0 to 1."),
        Parameter::plain("bass voicing", 0.5, "The pitch the bass bump rings at, from 0, lowest, to 1, highest."),
        Parameter::plain(
            "bass output",
            0.5,
            "The level of the bass voice, from 0, inverted at full level, through 0.5, silent, to 1, full level.",
        ),
        Parameter::plain("sub drive", 0.25, "How hard the sub-octave drives its bump, from 0 to 1."),
        Parameter::plain("sub voicing", 0.25, "The pitch the sub bump rings at, from 0, lowest, to 1, highest."),
        Parameter::plain(
            "sub output",
            0.75,
            "The level of the sub-octave voice, from 0, inverted at full level, through 0.5, silent, to 1, full level.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the effect is heard against the sound, from 0, dry, to 1, all effect.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(DubCenter::new(rate)),
    memory: |_| size_of::<DubCenter>(),
};

/// The plugin's state, in its names.
pub struct DubCenter {
    sample_rate: f64,
    params: [f32; 10],
    /// Each channel's `iirDriveSampleA` to `F`.
    iir_drive_sample: [[f64; 6]; 2],
    flip: bool,
    bflip: i32,
    bass: Bass,
    osc_gate: f64,
    fp_n_shape: [f64; 2],
    noisesource: [i32; 2],
    rand: Rand,
    settings: Settings,
}

impl DubCenter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            params: DEFAULTS,
            iir_drive_sample: [[0.0; 6]; 2],
            flip: false,
            bflip: 0,
            bass: Bass::new(),
            osc_gate: 1.0,
            fp_n_shape: [0.0; 2],
            noisesource: [0, 850010],
            rand: Rand::new(),
            settings: Settings::default(),
        }
    }
}

impl Effect for DubCenter {
    fn set(&mut self, index: usize, value: f32) {
        if let Some(p) = self.params.get_mut(index) {
            *p = value;
        }
    }

    fn begin(&mut self) {
        self.settings = Settings::new(self.params, self.sample_rate);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let s = self.settings;
        let mut x = [f64::from(left), f64::from(right)];
        for c in 0..2 {
            x[c] = hiss(&mut self.noisesource[c], x[c]);
        }
        let dry = x;

        self.osc_gate += ((x[0] + x[1]) * 5.0).abs();
        self.osc_gate -= 0.001;
        if self.osc_gate > 1.0 {
            self.osc_gate = 1.0;
        }
        if self.osc_gate < 0.0 {
            self.osc_gate = 0.0;
        }
        let mut clamp = 1.0 - self.osc_gate;
        clamp *= 0.00001;

        let which = if self.flip { [0, 2, 4] } else { [1, 3, 5] };
        let mut ata = [0.0; 2];
        for c in 0..2 {
            (x[c], ata[c]) = crossover(&mut self.iir_drive_sample[c], which, s.iir_amount, x[c]);
        }
        for c in 0..2 {
            x[c] = grind(x[c], s.driveone);
        }

        let ata = (ata[0] + ata[1]) / 2.0;
        sub_octave(ata, &mut self.bass.was_negative, &mut self.bass.sub_octave);
        let (randy, invrandy) = randy(&mut self.rand);
        let turn = Turn { bflip: self.bflip as usize, randy, invrandy, clamp };
        let (head_bump, sub_bump) = self.bass.voices(ata, turn, &s);

        for c in 0..2 {
            x[c] *= s.driveoutput;
        }
        for c in 0..2 {
            x[c] += (head_bump + self.bass.last_head_bump) * s.bass_out_gain;
            x[c] += (sub_bump + self.bass.last_sub_bump) * s.sub_out_gain;
        }
        self.bass.last_head_bump = head_bump;
        self.bass.last_sub_bump = sub_bump;

        if s.wet != 1.0 {
            for c in 0..2 {
                x[c] = (x[c] * s.wet) + (dry[c] * s.dry);
            }
        }
        self.flip = !self.flip;
        self.bflip += 1;
        if self.bflip < 1 || self.bflip > 3 {
            self.bflip = 1;
        }
        for c in 0..2 {
            x[c] = dither(x[c], &mut self.rand, &mut self.fp_n_shape[c]);
        }
        [x[0] as f32, x[1] as f32]
    }

    fn clear(&mut self) {
        let params = self.params;
        *self = Self::new(self.sample_rate);
        self.params = params;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut DubCenter, input: impl Fn(usize) -> [f32; 2], n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let [l, r] = input(t);
                effect.sample(l, r)
            })
            .collect()
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        let mut dub = DubCenter::new(48_000.0);
        dub.set(9, 0.0);
        let input = |t: usize| [libm::sinf(t as f32 * 0.03) * 0.5, libm::sinf(t as f32 * 0.05) * 0.25];
        for (t, s) in run(&mut dub, input, 4800).iter().enumerate() {
            let x = input(t);
            for c in 0..2 {
                assert!((s[c] - x[c]).abs() <= 1e-6, "{t} {} {}", s[c], x[c]);
            }
        }
    }

    #[test]
    fn its_bass_is_the_same_in_both_channels() {
        // The treble silent (grind output at 0.5) and all effect: what is left is the one bass and
        // sub voice, the same in both channels though only the left has sound, to the dither.
        let mut dub = DubCenter::new(48_000.0);
        dub.set(1, 0.5);
        dub.set(5, 1.0);
        dub.set(8, 1.0);
        dub.set(9, 1.0);
        let tone = |t: usize| [libm::sinf(t as f32 * 55.0 * std::f32::consts::TAU / 48_000.0) * 0.5, 0.0];
        let out = run(&mut dub, tone, 48_000);
        let level = (out[24_000..].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / 24_000.0).sqrt();
        assert!(level > 1e-3, "{level}");
        for s in &out[24_000..] {
            assert!((s[0] - s[1]).abs() <= s[0].abs() * 1e-6 + 1e-9, "{} {}", s[0], s[1]);
        }
    }
}
