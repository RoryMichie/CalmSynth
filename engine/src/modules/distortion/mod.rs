//! Distortion: the distortion, the bit crusher, and the pickup. The distortion and the pickup are
//! the one shaper (calmsynth_dsp::shaper), antialiased by its antiderivative and oversampled by
//! the module, which is theirs to do as their algorithm leans on it; the engine runs at the
//! host's rate.

use calmsynth_dsp::oversample::Factor;

mod bit_crusher;
mod distortion;
mod pickup;

/// The oversampling factors, in the order the setting lists them.
const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

pub use bit_crusher::Crusher;
pub use distortion::Distortion;
pub use pickup::Pickup;
