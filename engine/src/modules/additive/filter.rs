//! The filter: an analog filter's response read at each partial's frequency, and the partial's
//! level multiplied by it. With x = f / cutoff and Q the resonance, each stage is
//!
//! ```text
//! D = (1 - x^2)^2 + (x / Q)^2
//! low pass:   |H| = 1 / sqrt(D)
//! high pass:  |H| = x^2 / sqrt(D)
//! band pass:  |H| = (x / Q) / sqrt(D)                 1 at the cutoff
//! notch:      |H| = |1 - x^2| / sqrt(D)
//! peak:       |H| = sqrt(((1 - x^2)^2 + (x A / Q)^2) / ((1 - x^2)^2 + (x / (A Q))^2)),  A = 10^(gain / 40)
//! low shelf:  |H| = A |(A - x^2) + i x sqrt(A) / Q| / |(1 - A x^2) + i x sqrt(A) / Q|
//! high shelf: |H| = A |(1 - A x^2) + i x sqrt(A) / Q| / |(A - x^2) + i x sqrt(A) / Q|
//! ```
//!
//! the second-order sections of the cookbook (Robert Bristow-Johnson's) before they are made
//! digital. Stages after the first multiply in more of the same: a low or high pass's further
//! stages are Butterworth's, Q of 1/sqrt 2, each 12 dB an octave steeper, the resonance staying
//! the first's; any other response's is itself again, sharper.
//!
//! What it changes is only how loud each partial is. A filter on sound also shifts the phase of
//! what it passes, which moves no partial's level and is not done here: the waveform differs, the
//! sound in steady state does not. Nothing rings, and nothing self-oscillates: a resonance is a
//! peak in a curve. So it costs the same at every setting, and a cutoff swept fast is exact.

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Signal};
use crate::partials::Partial;
use crate::settings::{Setting, SettingChange, SettingValue};

use super::shaper::{Shape, Shaper};

/// Which response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    Peak,
    LowShelf,
    HighShelf,
}

const RESPONSES: [Response; 7] = [
    Response::LowPass,
    Response::HighPass,
    Response::BandPass,
    Response::Notch,
    Response::Peak,
    Response::LowShelf,
    Response::HighShelf,
];
const RESPONSE_NAMES: &[&str] = &["low pass", "high pass", "band pass", "notch", "peak", "low shelf", "high shelf"];

/// An analog filter's response on the partials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterShape {
    pub response: Response,
    /// How many stages, from 1 to 8.
    pub stages: usize,
}

impl Default for FilterShape {
    fn default() -> Self {
        Self { response: Response::LowPass, stages: 1 }
    }
}

/// The filter module.
pub type PartialFilter = Shaper<FilterShape>;

const SQRT_HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// One stage's response at x = f / cutoff.
#[inline]
fn stage(response: Response, x: f32, q: f32, a: f32) -> f32 {
    let x2 = x * x;
    let near = 1.0 - x2;
    let d = near * near + (x / q) * (x / q);
    match response {
        Response::LowPass => 1.0 / d.sqrt(),
        Response::HighPass => x2 / d.sqrt(),
        Response::BandPass => (x / q) / d.sqrt(),
        Response::Notch => near.abs() / d.sqrt(),
        Response::Peak => {
            let over = near * near + (x * a / q) * (x * a / q);
            let under = near * near + (x / (a * q)) * (x / (a * q));
            (over / under).sqrt()
        }
        Response::LowShelf | Response::HighShelf => {
            let side = x * a.sqrt() / q;
            // |H| = A |(A - x^2) + i side| / |(1 - A x^2) + i side| for the low shelf: A^2, the
            // gain, far below, and 1 far above. The high shelf is the same the other way up.
            let (low, high) = (a - x2, 1.0 - a * x2);
            let (top, bottom) = if response == Response::LowShelf { (low, high) } else { (high, low) };
            a * ((top * top + side * side) / (bottom * bottom + side * side)).sqrt()
        }
    }
}

impl Shape for FilterShape {
    const NAME: &'static str = "filter (additive)";
    const SHORT: &'static str = "filter";
    type State = ();

    fn inputs(&self) -> Vec<Input> {
        let gained = matches!(self.response, Response::Peak | Response::LowShelf | Response::HighShelf);
        vec![
            Input { signal: Signal::Mono, ..Input::frequency("cutoff", 1000.0) }.range(20.0, 20_000.0).pitched(),
            Input::parameter("resonance", SQRT_HALF, Combines::Adds).unit("Q").range(0.1, 40.0).depth(-0.5, 0.5),
            Input::parameter("gain", 0.0, Combines::Adds).unit("dB").range(-48.0, 24.0).depth(-6.0, 6.0).used(gained),
        ]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: RESPONSES.iter().position(|&r| r == self.response).unwrap_or(0),
                    options: RESPONSE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Whole { value: self.stages as i64, least: 1, most: 8 },
            },
        ]
    }

    fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        let mut changed = *self;
        let made = match name {
            "response" => change.choice(RESPONSE_NAMES).map(|chosen| changed.response = RESPONSES[chosen]),
            "stages" => change.whole(1, 8).map(|stages| changed.stages = stages as usize),
            _ => return None,
        };
        Some(made.map(|()| changed))
    }

    fn state(&self, _: &EngineConfig, _capacity: usize) -> Self::State {}

    #[inline]
    fn change(&self, _: &mut (), own: &[f32], _: usize, p: &mut Partial) {
        let (cutoff, q) = (own[0].max(1e-3), own[1].max(1e-3));
        let a = libm::exp2f(own[2] * (std::f32::consts::LOG2_10 / 40.0));
        let x = p.frequency.abs() / cutoff;
        let first = stage(self.response, x, q, a);
        let rest = match self.response {
            Response::LowPass | Response::HighPass => stage(self.response, x, SQRT_HALF, a),
            _ => stage(self.response, x, q, a),
        };
        let mut gain = first;
        for _ in 1..self.stages {
            gain *= rest;
        }
        p.amplitude *= gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_response_is_where_it_should_be_at_the_cutoff_and_far_off() {
        let q = SQRT_HALF;
        let a = 10f32.powf(12.0 / 40.0);
        // A Butterworth low pass is 3 dB down at the cutoff and 12 dB an octave below beyond.
        assert!((stage(Response::LowPass, 1.0, q, 1.0) - SQRT_HALF).abs() < 1e-6);
        assert!((20.0 * stage(Response::LowPass, 16.0, q, 1.0).log10() + 48.2).abs() < 0.1);
        assert!((stage(Response::HighPass, 1.0, q, 1.0) - SQRT_HALF).abs() < 1e-6);
        assert!((stage(Response::BandPass, 1.0, 5.0, 1.0) - 1.0).abs() < 1e-6);
        assert!(stage(Response::Notch, 1.0, 5.0, 1.0) < 1e-6);
        // The peak is its gain at the cutoff, 12 dB, and nothing far off.
        assert!((20.0 * stage(Response::Peak, 1.0, 2.0, a).log10() - 12.0).abs() < 1e-3);
        assert!((stage(Response::Peak, 100.0, 2.0, a) - 1.0).abs() < 1e-3);
        // The low shelf is its gain far below and nothing far above; the high the other way.
        assert!((20.0 * stage(Response::LowShelf, 0.001, q, a).log10() - 12.0).abs() < 1e-2);
        assert!((stage(Response::LowShelf, 1000.0, q, a) - 1.0).abs() < 1e-2);
        assert!((20.0 * stage(Response::HighShelf, 1000.0, q, a).log10() - 12.0).abs() < 1e-2);
        assert!((stage(Response::HighShelf, 0.001, q, a) - 1.0).abs() < 1e-2);
    }
}
