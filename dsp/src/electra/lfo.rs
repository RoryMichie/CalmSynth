//! Electra X's LFO, as measured (docs/electra.md, section 5.4): its waves read off an LFO into an
//! oscillator's volume.
//!
//! Its speed is 0.0636 Hz times 6919 to the control's power, 0.06 Hz to 440 Hz, as its display
//! shows it; synced, a number of beats' frequency. The sine and triangle swing from -1 to 1, the
//! triangle from its lowest at the start; the saws and the square swing a quarter of pi, 0.785,
//! either way, as measured. Random holds a new value each cycle, and smooth random moves to it in
//! a line. The start is where in the cycle it begins, a whole cycle across the control. The fade
//! raises it from nothing to full in a line over its seconds.
//!
//! The fades play once over the fade's seconds, whatever the speed, from 0 to 1: fade out falls
//! from 1 to 0, fade in rises from 0 to 1, fade in and out rises and falls back in a triangle,
//! and fade step holds 1 and drops to 0. With no fade time each is at once where it ends.

/// The waves, in the order Electra's LfoWave has them (index = round(v * 128)), with what is not
/// made as a sine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Off,
    Sine,
    Triangle,
    SawUp,
    SawDown,
    Square,
    Random,
    SmoothRandom,
    FadeOut,
    FadeIn,
    FadeInOut,
    FadeStep,
}

impl Wave {
    /// Electra's wave of index `index`; those not made are sines.
    pub fn of(index: usize) -> Wave {
        match index {
            0 => Wave::Off,
            2 => Wave::Sine,
            3 => Wave::Triangle,
            4 => Wave::SawUp,
            5 => Wave::SawDown,
            6 => Wave::Square,
            8 => Wave::Random,
            9 => Wave::SmoothRandom,
            13 => Wave::FadeOut,
            14 => Wave::FadeIn,
            15 => Wave::FadeInOut,
            16 => Wave::FadeStep,
            _ => Wave::Sine,
        }
    }

    pub const ALL: [Wave; 12] = [
        Wave::Off,
        Wave::Sine,
        Wave::Triangle,
        Wave::SawUp,
        Wave::SawDown,
        Wave::Square,
        Wave::Random,
        Wave::SmoothRandom,
        Wave::FadeOut,
        Wave::FadeIn,
        Wave::FadeInOut,
        Wave::FadeStep,
    ];
}

/// Electra's speed law: a control from 0 to 1 as hertz.
pub fn hertz(control: f32) -> f32 {
    0.0636 * libm::powf(6919.0, control.clamp(0.0, 1.0))
}

/// The beat multiples Electra's synced speed steps through, as its display shows them.
pub const BEATS: [f32; 14] = [
    1.0 / 32.0,
    1.0 / 16.0,
    1.0 / 8.0,
    1.0 / 4.0,
    1.0 / 2.0,
    3.0 / 4.0,
    1.0,
    3.0 / 2.0,
    2.0,
    3.0,
    4.0,
    6.0,
    8.0,
    16.0,
];

/// Where each of [`BEATS`] begins on the speed control.
pub const BEAT_STARTS: [f32; 14] =
    [0.0, 0.0781, 0.1562, 0.2188, 0.2969, 0.3594, 0.4375, 0.5156, 0.5781, 0.6562, 0.7188, 0.7969, 0.8594, 0.9375];

/// The synced speed's beat multiple at a control.
pub fn beats(control: f32) -> f32 {
    let k = BEAT_STARTS.iter().rposition(|&s| control + 1e-4 >= s).unwrap_or(0);
    BEATS[k]
}

const QUARTER_PI: f32 = core::f32::consts::FRAC_PI_4;

/// One voice's LFO.
#[derive(Clone, Debug)]
pub struct ElectraLfo {
    rate: f64,
    phase: f64,
    seed: u32,
    from: f32,
    to: f32,
    faded: f32,
}

impl ElectraLfo {
    pub fn new(rate: f64, seed: u32) -> Self {
        let mut lfo = Self { rate, phase: 0.0, seed: seed.max(1), from: 0.0, to: 0.0, faded: 0.0 };
        lfo.from = lfo.random();
        lfo.to = lfo.random();
        lfo
    }

    fn random(&mut self) -> f32 {
        // xorshift32
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Begins again at `start` of the cycle (0 to 1), its fade from nothing.
    pub fn restart(&mut self, start: f32) {
        self.phase = f64::from(start.rem_euclid(1.0));
        self.faded = 0.0;
    }

    /// Starts its fade again from nothing, its cycle running on.
    pub fn refade(&mut self) {
        self.faded = 0.0;
    }

    /// The next sample of `wave` at `hertz`, faded in over `fade` seconds.
    pub fn next(&mut self, wave: Wave, hertz: f32, fade: f32) -> f32 {
        let p = self.phase as f32;
        let gain = if fade > 0.0 {
            self.faded = (self.faded + 1.0 / (fade * self.rate as f32)).min(1.0);
            self.faded
        } else {
            1.0
        };
        let y = match wave {
            Wave::Off => 0.0,
            Wave::FadeOut => return 1.0 - gain,
            Wave::FadeIn => return gain,
            Wave::FadeInOut => return 1.0 - (2.0 * gain - 1.0).abs(),
            Wave::FadeStep => return if gain < 1.0 { 1.0 } else { 0.0 },
            Wave::Sine => libm::sinf(core::f32::consts::TAU * p),
            Wave::Triangle => {
                if p < 0.5 {
                    4.0 * p - 1.0
                } else {
                    3.0 - 4.0 * p
                }
            }
            Wave::SawUp => QUARTER_PI * (2.0 * p - 1.0),
            Wave::SawDown => QUARTER_PI * (1.0 - 2.0 * p),
            Wave::Square => {
                if p < 0.5 {
                    QUARTER_PI
                } else {
                    -QUARTER_PI
                }
            }
            Wave::Random => self.from,
            Wave::SmoothRandom => self.from + (self.to - self.from) * p,
        };
        self.phase += f64::from(hertz.max(0.0)) / self.rate;
        if self.phase >= 1.0 {
            self.phase -= self.phase.floor();
            self.from = if wave == Wave::Random { self.random() } else { self.to };
            self.to = self.random();
        }
        y * gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_is_electras_as_it_shows_it() {
        assert!((hertz(0.0) - 0.0636).abs() < 0.002);
        assert!((hertz(0.5) - 5.29).abs() < 0.05);
        assert!((hertz(0.75) - 48.38).abs() < 0.5);
        assert!((hertz(1.0) - 440.12).abs() < 1.0);
        assert_eq!(beats(0.39), 0.75);
        assert_eq!(beats(0.0), 1.0 / 32.0);
        assert_eq!(beats(1.0), 16.0);
    }

    #[test]
    fn the_waves_begin_where_electras_do() {
        let rate = 1000.0;
        let mut lfo = ElectraLfo::new(rate, 1);
        lfo.restart(0.0);
        let sine: Vec<f32> = (0..1000).map(|_| lfo.next(Wave::Sine, 2.0, 0.0)).collect();
        assert!(sine[0].abs() < 1e-3 && (sine[125] - 1.0).abs() < 1e-3 && (sine[375] + 1.0).abs() < 1e-3);
        lfo.restart(0.25);
        assert!((lfo.next(Wave::Sine, 2.0, 0.0) - 1.0).abs() < 1e-3, "a start of a quarter is the top");
        lfo.restart(0.0);
        let tri: Vec<f32> = (0..500).map(|_| lfo.next(Wave::Triangle, 2.0, 0.0)).collect();
        assert!((tri[0] + 1.0).abs() < 1e-3 && (tri[250] - 1.0).abs() < 0.01);
        lfo.restart(0.0);
        let faded: Vec<f32> = (0..1000).map(|_| lfo.next(Wave::Sine, 2.0, 0.5)).collect();
        assert!(faded[125] < 0.3 && (faded[625] - 1.0).abs() < 1e-2);
    }

    #[test]
    fn the_fades_play_once_over_the_fade() {
        let run = |wave: Wave| {
            let mut lfo = ElectraLfo::new(1000.0, 1);
            lfo.restart(0.0);
            (0..1000).map(|_| lfo.next(wave, 2.0, 0.5)).collect::<Vec<f32>>()
        };
        let (out, inn, both, step) = (run(Wave::FadeOut), run(Wave::FadeIn), run(Wave::FadeInOut), run(Wave::FadeStep));
        assert!((out[249] - 0.5).abs() < 0.01 && out[600] == 0.0);
        assert!((inn[249] - 0.5).abs() < 0.01 && inn[600] == 1.0);
        assert!((both[249] - 1.0).abs() < 0.01 && both[124] > 0.45 && both[600] == 0.0);
        assert!(step[400] == 1.0 && step[600] == 0.0);
    }
}
