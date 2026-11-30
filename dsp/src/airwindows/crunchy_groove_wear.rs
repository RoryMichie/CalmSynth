//! Crunchy Groove Wear, Airwindows' brighter, edgier Groove Wear, ported from Surge's copy
//! (libs/airwindows/src/CrunchyGrooveWear.h, CrunchyGrooveWear.cpp, CrunchyGrooveWearProc.cpp;
//! MIT, Chris Johnson).
//!
//! It is Groove Wear (groove_wear.rs, where the struct that runs both is, with how it works)
//! without the halving of each stage's wet: each of its four stages of slew averaging, when fully
//! engaged, replaces the sound rather than being blended half and half with it, which gives it an
//! edge where Groove Wear darkens. Its parameters are from 0 to 1, as the plugin's percent, and it
//! has no dither.
//!
//! Tested in groove_wear.rs (a low tone passes for both, and a high one is softened by Groove Wear alone) and here
//! (it is not Groove Wear), and with every Airwindows kind in testing/tests/airwindows.rs.

use super::groove_wear::GrooveWear;
use super::{Info, Parameter};

pub const INFO: Info = Info {
    key: "crunchy groove wear",
    name: "Crunchy Groove Wear",
    title: "Crunchy Groove Wear",
    category: "airwindows/lo-fi",
    order: 150,
    about: "Airwindows' Crunchy Groove Wear, ported directly from Surge XT. It's the worn record groove of Groove Wear with an edge. Its softening stages replace the sound rather than blending with it, so the highs are dulled with a gritty, distorted bite.",
    parameters: &[
        Parameter::plain(
            "amount",
            0.064,
            "How worn the groove is, which sets how much the highs are softened, from 0 to 1.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How many of the four stages of wear are in the output, added one after another, from 0 (dry) to 1 (all four).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(GrooveWear::new(true)),
    memory: |_| size_of::<GrooveWear>(),
};

#[cfg(test)]
mod tests {
    use super::super::Effect;
    use super::*;

    #[test]
    fn it_is_not_groove_wear() {
        let mut crunchy = GrooveWear::new(true);
        let mut plain = GrooveWear::new(false);
        crunchy.begin();
        plain.begin();
        let mut apart = 0.0f32;
        for t in 0..4800 {
            let x = libm::sinf(t as f32 * 0.9) * 0.5;
            apart = apart.max((crunchy.sample(x, x)[0] - plain.sample(x, x)[0]).abs());
        }
        assert!(apart > 0.01, "{apart}");
    }
}
