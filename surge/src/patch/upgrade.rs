//! Surge's upgrades of older patches, as it applies them on loading one, each by the revision it
//! answers (SurgeStorage.h's history of revisions says what changed when). In load_xml, after
//! the parameters and the non-parameter settings are read (patch, here):
//!
//! * Before 1: the envelopes' attack shapes move up one (0 to 1, 1 to 2, 2 stays).
//! * Before 2: each LFO's sustain is full where its decay is at its longest, else nothing.
//! * Before 3: Legacy Ladder takes subtype 3 and Comb subtype 1, and the old Comb- (where
//!   S&H now is) becomes Comb, subtype 3.
//! * At 3: that Comb- becomes Comb, its subtype moved up two.
//! * Before 5: a stereo filter configuration pans hard left at full width (its own pans came).
//! * Before 6: the 12 dB filters' resonance is mapped to the new range by
//!   convert_v11_reso_to_v12_2P, the 24 dB ones' by _4P.
//! * Before 8: the low-, high- and band-pass filters take subtype Standard (before 6) or Driven,
//!   the notch subtype 1; a stereo configuration's Pan 2 becomes Width.
//! * Before 9: a routing from a source past Macro 7 moves up one, for the eighth macro (done as
//!   the routings are read, with the rest of their reading, in patch.rs).
//! * Before 10: Character is 0 (Warm).
//! * Before 15: mono voice priority is the legacy one, and the Great Filter Remap (#3006):
//!   OB-Xd 2-pole's subtypes split into its four types, BP 12's into BP 12 and BP 24, Notch 12's
//!   into Notch 12 and 24, Comb's into Comb+ and Comb-.
//! * 15 and before: a polyphony limit of 8 becomes 16.
//! * Before 20: mono envelopes restart from zero and repeated keys take new voices.
//! * 21 and before: the ring modulators' deform is 0 and the scene volumes are active. (Before
//!   21 a routing onto the global volume is dropped, #6424, as the routings are read.)
//! * 22 and before: the envelopes' release deform is 0.
//! * 23 and before: ring modulator deforms past 4 move up two, for the corrected modes 3 and 4.
//! * 25 and before: an extended LFO amplitude a goes to 2a - 1, as extended now reaches -1.
//! * 26 and before: OB-Xd 4-pole 24 dB becomes Broken 24 dB, and BP 12 Clean and Driven their
//!   legacy subtypes (sst-filters' corrected streaming).
//! * 27 and before: the Sine oscillator's odd shapes 1 to 7 move to the TX shapes 28 to 31;
//!   Twist's pitch rises 4.61048 cents (#8049); the Ring Modulator effect's carrier shapes
//!   follow the Sine's, and its shape 28 becomes 33.
//!
//! In load_xml after those (patch.rs): each filter subtype is held within its type's count,
//! and before 16 an MSEG in LFO mode has its endpoints locked. In load_patch (patch.rs, with
//! the wavetables), 30 and before: a sample in a Wavetable oscillator reads its unison count as
//! a play count (that parameter's deform 1), looping at 7 or more; a sample in a Window
//! oscillator is a wavetable. Then each oscillator's handleStreamingMismatches (oscillators):
//!
//! * Audio In, 12 and before: low cut at its bottom and high cut at its top, both deactivated.
//! * FM2, 15 and before: retriggered; 21 and before: feedback deform 0; 23 and before: M1/2
//!   offset not extended.
//! * FM3, 13 and before: M1 and M2 ratios not absolute; 15 and before: retriggered; 21 and
//!   before: M3 frequency not extended, feedback deform 0.
//! * Modern, 29 and before: its three mixes active.
//! * S&H Noise, 12 and before: low cut at its bottom, high cut at its top, sync deactivated;
//!   before 31: sync deform 0 (Economy Mode off).
//! * Sine, 9 and before: shape 0; 10 and before: feedback 0 and FM mode 0; 12 and before: low
//!   and high cuts at their ends and deactivated, and the shapes remapped by the old table;
//!   15 and before: retriggered (and its character filter off, which is not a parameter).
//! * String, 18 and before: exciter level deform one-times oversampling with sinc
//!   interpolation (34), stiffness deform fixed (64), the decays not extended.
//! * Wavetable, 16 and before: morph extended; 25 and before: morph deform 0 (the XT 1.3.4
//!   feature set).
//! * Window, 12 and before: the cuts at their ends and deactivated; 15 and before: retriggered
//!   at one unison voice.
//!
//! And each effect's in use (effects):
//!
//! * Chorus, Reverb 1, Ring Modulator, 15 and before: low and high cut active. Delay, 15 and
//!   before: low and high cut and right time active; 17 and before: feedback deform 1; 18 and
//!   before: feedback not extended; 21 and before: crossfeed and modulation depth not extended.
//! * Distortion, 11 and before: model 0, the EQ gains not extended; 15 and before: the high cuts
//!   active.
//! * EQ, 12 and before: mix 1; 15 and before: the three gains active.
//! * Phaser, 13 and before: 4 stages, width 0; 15 and before: modulation wave 1, rate active;
//!   17 and before: tone 0 and deactivated; before 30: the LFO waves reordered, noise and S&H
//!   (3 and 4) to 5 and 6 with stereo on, square (5) to 4.
//! * Rotary Speaker, 12 and before: rotor rate 0.7, drive 0 and deactivated, waveshape 0,
//!   width 1, mix 1.
//! * Vocoder, 10 and before: 20 bands, the old band range, modulation range and centre 0,
//!   input 0, mix 1.
//! * Waveshaper, before 27: drive and post-boost not extended.
//! * Ensemble, 22 and before: output filter at 6 kHz and deactivated.
//! * Combulator, 17 and before: tone active; 20 and before: offsets 1 and 2 not extended.
//! * Conditioner, 15 and before: bass and treble active; 16 and before: side low cut at -60
//!   and deactivated.
//!
//! Then loadFx (load_fx): an empty slot's parameters are integer 0, and each parameter of a slot
//! in use takes its effect's value type and is held to its range, extended or not (a Delay's
//! input channel, once a float, held to 1; a Chorus rate past 9 held to 9). Airwindows first makes
//! its eleven a percentage each, held to 0 to 1 as floats, then gives each its chosen effect's
//! type with the bits kept. Last (value_types), each scene, global and oscillator parameter's
//! value is given in its own value type, which changes no bit.
//!
//! What these cannot reproduce, as it is Surge's runtime state rather than the patch's: the
//! Sine's character filter, set by revision 15 and before on the oscillator object Surge makes
//! and throws away. Where an upgrade sets a value by the parameter's own range (val_min,
//! val_max), the range is written here as Surge's ctrltype gives it. And what Surge keeps from
//! the patch before where a patch does not say, taken here as a fresh Surge has it (after Init
//! Saw): a deform type the XML does not give (0), as for an effect parameter of an old patch
//! whose effect has since gained deform options (Surge's own Delay times default to tape mode
//! only when chosen afresh); the voice modes of a patch without `<nonparamconfig>`; a scene
//! MSEG's endpoint mode where the patch has no MSEG for it; and the wavetable of a Wavetable or
//! Window oscillator whose patch carries none, or one Surge refuses (Wavetable::built).

use super::{
    OT_AUDIOINPUT, OT_FM2, OT_FM3, OT_MODERN, OT_SHNOISE, OT_SINE, OT_STRING, OT_TWIST, OT_WAVETABLE, OT_WINDOW, Patch,
    Value,
};

/// sst-filters' fut_subcount: the subtypes of each filter type.
pub const FILTER_SUBCOUNT: [i32; 42] = [
    0, 3, 3, 4, 3, 3, 5, 2, 2, 0, 6, 2, 5, 5, 5, 4, 12, 12, 12, 12, 2, 2, 2, 3, 2, 2, 0, 12, 8, 8, 8, 8, 8, 12, 9, 15,
    4, 2, 2, 2, 2, 2,
];

// sst-filters' FilterType numbers, as the upgrades name them.
const LP12: i32 = 1;
const LP24: i32 = 2;
const LPMOOG: i32 = 3;
const HP12: i32 = 4;
const HP24: i32 = 5;
const BP12: i32 = 6;
const NOTCH12: i32 = 7;
const COMB_POS: i32 = 8;
const SNH: i32 = 9;
const OBXD_2POLE: i32 = 11;
const OBXD_4POLE: i32 = 12;
const OBXD_2POLE_HP: i32 = 20;
const OBXD_2POLE_N: i32 = 21;
const OBXD_2POLE_BP: i32 = 22;
const BP24: i32 = 23;
const NOTCH24: i32 = 24;
const COMB_NEG: i32 = 25;

const FC_STEREO: i32 = 5;

fn int(p: &mut super::Param, v: i32) {
    p.value = Value::Int(v);
}

fn float(p: &mut super::Param, v: f32) {
    p.value = Value::Float(v);
}

fn reso_2p(reso: f32) -> f32 {
    let q = 1.0 - 0.99 * (1.0 - (1.0 - reso) * (1.0 - reso)).clamp(0.0, 1.0);
    1.0 - (1.0 - ((1.0 - q) / 1.05)).sqrt()
}

/// load_xml's upgrades, in its order. Surge's constants are written as Surge has them.
#[allow(clippy::excessive_precision)]
pub fn patch(p: &mut Patch) {
    let rev = p.revision;
    let scenes = ["a", "b"];
    let filters = |sc: &str| [format!("{sc}_filter1_"), format!("{sc}_filter2_")];
    if rev < 1 {
        for sc in scenes {
            for e in 1..=2 {
                let a = p.pm(&format!("{sc}_env{e}_attack_shape"));
                int(a, (a.value.i() + 1).clamp(0, 2));
            }
        }
    }
    if rev < 2 {
        for sc in scenes {
            for l in 0..12 {
                let full = p.p(&format!("{sc}_lfo{l}_decay")).value.f() == 5.0;
                float(p.pm(&format!("{sc}_lfo{l}_sustain")), if full { 1.0 } else { 0.0 });
            }
        }
    }
    if rev < 3 {
        for sc in scenes {
            for f in filters(sc) {
                let ty = p.p(&format!("{f}type")).value.i();
                match ty {
                    LPMOOG => int(p.pm(&format!("{f}subtype")), 3),
                    COMB_POS => int(p.pm(&format!("{f}subtype")), 1),
                    SNH => {
                        int(p.pm(&format!("{f}type")), COMB_POS);
                        int(p.pm(&format!("{f}subtype")), 3);
                    }
                    _ => {}
                }
            }
        }
    }
    if rev == 3 {
        for sc in scenes {
            for f in filters(sc) {
                if p.p(&format!("{f}type")).value.i() == SNH {
                    int(p.pm(&format!("{f}type")), COMB_POS);
                    let s = p.pm(&format!("{f}subtype"));
                    int(s, s.value.i() + 2);
                }
            }
        }
    }
    if rev < 5 {
        for sc in scenes {
            if p.p(&format!("{sc}_fb_config")).value.i() == FC_STEREO {
                float(p.pm(&format!("{sc}_pan")), -1.0);
                float(p.pm(&format!("{sc}_pan2")), 1.0);
            }
        }
    }
    if rev < 6 {
        for sc in scenes {
            for f in filters(sc) {
                let ty = p.p(&format!("{f}type")).value.i();
                let r = p.pm(&format!("{f}resonance"));
                if ty == LP12 || ty == HP12 || ty == BP12 {
                    float(r, reso_2p(r.value.f()));
                } else if ty == LP24 || ty == HP24 {
                    float(r, r.value.f() * (0.99 / 1.05));
                }
            }
        }
    }
    if rev < 8 {
        for sc in scenes {
            for f in filters(sc) {
                let ty = p.p(&format!("{f}type")).value.i();
                if [LP12, HP12, BP12, LP24, HP24].contains(&ty) {
                    int(p.pm(&format!("{f}subtype")), if rev < 6 { 0 } else { 1 });
                } else if ty == NOTCH12 {
                    int(p.pm(&format!("{f}subtype")), 1);
                }
            }
            if p.p(&format!("{sc}_fb_config")).value.i() == FC_STEREO {
                let pan1 = p.p(&format!("{sc}_pan")).value.f();
                let pan2 = p.p(&format!("{sc}_pan2")).value.f();
                float(p.pm(&format!("{sc}_pan")), (pan1 + pan2) * 0.5);
                float(p.pm(&format!("{sc}_pan2")), (pan2 - pan1) * 0.5);
            }
        }
    }
    if rev < 10 {
        int(p.pm("character"), 0);
    }
    if rev < 15 {
        for (s, sc) in scenes.iter().enumerate() {
            p.scenes[s].mono_priority = 0;
            for f in filters(sc) {
                let ty = p.p(&format!("{f}type")).value.i();
                let sub = p.p(&format!("{f}subtype")).value.i();
                let set = |p: &mut Patch, t: i32, s: i32| {
                    int(p.pm(&format!("{f}type")), t);
                    int(p.pm(&format!("{f}subtype")), s);
                };
                match ty {
                    OBXD_2POLE => {
                        let t = [OBXD_2POLE, OBXD_2POLE_BP, OBXD_2POLE_HP, OBXD_2POLE_N][sub.rem_euclid(4) as usize];
                        // C's % keeps the sign of a negative subtype, which then matches no case.
                        if sub % 4 >= 0 {
                            set(p, t, if sub < 4 { 0 } else { 1 });
                        } else {
                            int(p.pm(&format!("{f}subtype")), 0);
                        }
                    }
                    BP12 if sub < 3 => set(p, BP12, sub),
                    BP12 if (3..6).contains(&sub) => set(p, BP24, sub - 3),
                    NOTCH12 if sub < 2 => set(p, NOTCH12, sub),
                    NOTCH12 if (2..4).contains(&sub) => set(p, NOTCH24, sub - 2),
                    COMB_POS if sub == 0 || sub == 1 => set(p, COMB_POS, sub),
                    COMB_POS if sub == 2 || sub == 3 => set(p, COMB_NEG, sub - 2),
                    _ => {}
                }
            }
        }
    }
    if rev <= 15 && p.p("polylimit").value.i() == 8 {
        int(p.pm("polylimit"), 16);
    }
    if rev < 20 {
        for s in &mut p.scenes {
            s.mono_envelope = 0;
            s.poly_repeated_key = 0;
        }
    }
    if rev <= 21 {
        for sc in scenes {
            p.pm(&format!("{sc}_level_ring12")).deform_type = 0;
            p.pm(&format!("{sc}_level_ring23")).deform_type = 0;
            p.pm(&format!("{sc}_volume")).deactivated = false;
        }
    }
    if rev <= 22 {
        for sc in scenes {
            p.pm(&format!("{sc}_env1_release")).deform_type = 0;
            p.pm(&format!("{sc}_env2_release")).deform_type = 0;
        }
    }
    if rev <= 23 {
        for sc in scenes {
            for r in ["ring12", "ring23"] {
                let q = p.pm(&format!("{sc}_level_{r}"));
                if q.deform_type > 4 {
                    q.deform_type += 2;
                }
            }
        }
    }
    if rev <= 25 {
        for sc in scenes {
            for l in 0..12 {
                let m = p.pm(&format!("{sc}_lfo{l}_magnitude"));
                if m.extend_range {
                    float(m, m.value.f() * 2.0 - 1.0);
                }
            }
        }
    }
    if rev <= 26 {
        for sc in scenes {
            for f in filters(sc) {
                let ty = p.p(&format!("{f}type")).value.i();
                let s = p.pm(&format!("{f}subtype"));
                let sub = s.value.i();
                // OB-Xd 24 dB to Broken 24 dB; BP 12 Clean to Legacy Clean, Driven to Legacy Driven.
                if (ty == OBXD_4POLE && sub == 3) || (ty == BP12 && sub == 2) {
                    int(s, 4);
                } else if ty == BP12 && sub == 1 {
                    int(s, 3);
                }
            }
        }
    }
    if rev <= 27 {
        for sc in scenes {
            for o in 1..=3 {
                let pre = format!("{sc}_osc{o}_");
                let ty = p.p(&format!("{pre}type")).value.i();
                if ty == OT_SINE {
                    let s = p.pm(&format!("{pre}param0"));
                    let shape = s.value.i();
                    if (1..=7).contains(&shape) && shape % 2 == 1 {
                        int(s, (shape - 1) / 2 + 28);
                    }
                }
                if ty == OT_TWIST {
                    let pitch = p.pm(&format!("{pre}pitch"));
                    let v = pitch.value.f();
                    let v = match (pitch.absolute, pitch.extend_range) {
                        (true, true) => v * 1.000_222_222_222_222_221_66_f32,
                        (true, false) => v * 1.002_666_666_666_666_66_f32,
                        (false, true) => v + 0.003_842_066_666_666_666_6_f32,
                        (false, false) => v + 0.046_104_8_f32,
                    };
                    float(pitch, v);
                }
            }
        }
        for fx in 1..=16 {
            if p.p(&format!("fx{fx}_type")).value.i() == 13 {
                let s = p.pm(&format!("fx{fx}_p0"));
                let mut sh = s.value.i();
                if sh == 28 {
                    sh = 33;
                }
                if sh == 1 || sh == 3 || sh == 5 || sh == 7 {
                    sh = (sh - 1) / 2 + 28;
                }
                int(s, sh);
            }
        }
    }
}

/// Each oscillator's handleStreamingMismatches, by its type.
pub fn oscillators(p: &mut Patch) {
    let rev = p.revision;
    for sc in ["a", "b"] {
        for o in 1..=3 {
            let pre = format!("{sc}_osc{o}_");
            let ty = p.p(&format!("{pre}type")).value.i();
            let q = |i: usize| format!("{pre}param{i}");
            let retrigger = format!("{pre}retrigger");
            // The cuts' ranges are those of ct_freq_audible_deactivatable_hp and _lp: -60 to 70.
            let cuts = |p: &mut Patch, low: usize, high: usize| {
                let l = p.pm(&q(low));
                float(l, -60.0);
                l.deactivated = true;
                let h = p.pm(&q(high));
                float(h, 70.0);
                h.deactivated = true;
            };
            match ty {
                OT_AUDIOINPUT if rev <= 12 => cuts(p, 5, 6),
                OT_FM2 => {
                    if rev <= 15 {
                        int(p.pm(&retrigger), 1);
                    }
                    if rev <= 21 {
                        p.pm(&q(6)).deform_type = 0;
                    }
                    if rev <= 23 {
                        p.pm(&q(4)).extend_range = false;
                    }
                }
                OT_FM3 => {
                    if rev <= 13 {
                        p.pm(&q(1)).absolute = false;
                        p.pm(&q(3)).absolute = false;
                    }
                    if rev <= 15 {
                        int(p.pm(&retrigger), 1);
                    }
                    if rev <= 21 {
                        p.pm(&q(5)).extend_range = false;
                        p.pm(&q(6)).deform_type = 0;
                    }
                }
                OT_MODERN if rev <= 29 => {
                    for i in 0..3 {
                        p.pm(&q(i)).deactivated = false;
                    }
                }
                OT_SHNOISE => {
                    if rev <= 12 {
                        float(p.pm(&q(2)), -60.0);
                        p.pm(&q(2)).deactivated = true;
                        float(p.pm(&q(3)), 70.0);
                        p.pm(&q(4)).deactivated = true;
                    }
                    if rev < 31 {
                        p.pm(&q(4)).deform_type = 0;
                    }
                }
                OT_SINE => {
                    if rev <= 9 {
                        int(p.pm(&q(0)), 0);
                    }
                    if rev <= 10 {
                        float(p.pm(&q(1)), 0.0);
                        int(p.pm(&q(2)), 0);
                    }
                    if rev <= 12 {
                        cuts(p, 3, 4);
                        const REMAP: [i32; 20] = [0, 8, 9, 10, 1, 11, 4, 12, 13, 2, 3, 5, 6, 7, 14, 15, 16, 17, 18, 19];
                        let s = p.pm(&q(0));
                        let shape = s.value.i();
                        int(s, if (0..20).contains(&shape) { REMAP[shape as usize] } else { 0 });
                    }
                    if rev <= 15 {
                        int(p.pm(&retrigger), 1);
                    }
                }
                OT_STRING if rev <= 18 => {
                    p.pm(&q(1)).deform_type = (1 << 1) | (1 << 5);
                    p.pm(&q(6)).deform_type = 1 << 6;
                    p.pm(&q(2)).extend_range = false;
                    p.pm(&q(3)).extend_range = false;
                }
                OT_WAVETABLE => {
                    if rev <= 16 {
                        p.pm(&q(0)).extend_range = true;
                    }
                    if rev <= 25 {
                        p.pm(&q(0)).deform_type = 0;
                    }
                }
                OT_WINDOW => {
                    if rev <= 12 {
                        cuts(p, 3, 4);
                    }
                    if rev <= 15 && p.p(&q(6)).value.i() == 1 {
                        int(p.pm(&retrigger), 1);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Each effect's handleStreamingMismatches, for the slots in use, by type.
#[allow(clippy::excessive_precision)]
pub fn effects(p: &mut Patch) {
    let rev = p.revision;
    for fx in 1..=16 {
        let ty = p.p(&format!("fx{fx}_type")).value.i();
        let q = |i: usize| format!("fx{fx}_p{i}");
        let active = |p: &mut Patch, list: &[usize]| {
            for &i in list {
                p.pm(&q(i)).deactivated = false;
            }
        };
        let unextend = |p: &mut Patch, list: &[usize]| {
            for &i in list {
                p.pm(&q(i)).extend_range = false;
            }
        };
        match ty {
            // Delay
            1 => {
                if rev <= 15 {
                    active(p, &[4, 5, 1]);
                }
                if rev <= 17 {
                    p.pm(&q(2)).deform_type = 1;
                }
                if rev <= 18 {
                    unextend(p, &[2]);
                }
                if rev <= 21 {
                    unextend(p, &[3, 7]);
                }
            }
            // Reverb 1, Chorus, Ring Modulator: their low and high cuts.
            2 if rev <= 15 => active(p, &[5, 8]),
            9 if rev <= 15 => active(p, &[4, 5]),
            13 if rev <= 15 => active(p, &[6, 7]),
            // Phaser
            3 => {
                if rev <= 13 {
                    int(p.pm(&q(8)), 4);
                    float(p.pm(&q(7)), 0.0);
                }
                if rev <= 15 {
                    int(p.pm(&q(10)), 1);
                    active(p, &[3]);
                }
                if rev <= 17 {
                    let t = p.pm(&q(11));
                    float(t, 0.0);
                    t.deactivated = true;
                }
                if rev < 30 {
                    // remapParametersForStreamingVersion(1): through floats and back.
                    let wave = p.p(&q(10)).value;
                    let w = match wave {
                        Value::Int(i) => i as f32,
                        Value::Float(f) => f,
                    };
                    let (w, stereo) = if w == 3.0 || w == 4.0 {
                        (w + 2.0, true)
                    } else if w == 5.0 {
                        (w - 1.0, false)
                    } else {
                        (w, false)
                    };
                    let put = |v: &mut Value, x: f32| {
                        *v = match *v {
                            Value::Int(_) => Value::Int(x.round() as i32),
                            Value::Float(_) => Value::Float(x),
                        }
                    };
                    put(&mut p.pm(&q(10)).value, w);
                    if stereo {
                        put(&mut p.pm(&q(5)).value, 1.0);
                    }
                }
            }
            // Rotary Speaker
            4 if rev <= 12 => {
                float(p.pm(&q(3)), 0.7);
                let d = p.pm(&q(4));
                float(d, 0.0);
                d.deactivated = true;
                int(p.pm(&q(5)), 0);
                float(p.pm(&q(6)), 1.0);
                float(p.pm(&q(7)), 1.0);
            }
            // Distortion
            5 => {
                if rev <= 11 {
                    int(p.pm(&q(11)), 0);
                    unextend(p, &[0, 6]);
                }
                if rev <= 15 {
                    active(p, &[3, 9]);
                }
            }
            // EQ
            6 => {
                if rev <= 12 {
                    float(p.pm(&q(10)), 1.0);
                }
                if rev <= 15 {
                    active(p, &[0, 3, 6]);
                }
            }
            // Conditioner
            8 => {
                if rev <= 15 {
                    active(p, &[0, 1]);
                }
                if rev <= 16 {
                    let w = p.pm(&q(8));
                    float(w, -60.0);
                    w.deactivated = true;
                }
            }
            // Vocoder
            10 if rev <= 10 => {
                int(p.pm(&q(5)), 20);
                float(p.pm(&q(6)), 12.0 * (180.0f32 / 440.0).ln() / 2.0f32.ln());
                float(p.pm(&q(7)), 12.0 * (7500.0f32 / 440.0).ln() / 2.0f32.ln());
                float(p.pm(&q(9)), 0.0);
                float(p.pm(&q(10)), 0.0);
                int(p.pm(&q(8)), 0);
                float(p.pm(&q(11)), 1.0);
            }
            // Ensemble
            20 if rev <= 22 => {
                let f = p.pm(&q(11));
                float(f, 45.232_644_8);
                f.deactivated = true;
            }
            // Combulator
            21 => {
                if rev <= 17 {
                    active(p, &[5]);
                }
                if rev <= 20 {
                    unextend(p, &[2, 3]);
                }
            }
            // Waveshaper
            25 if rev < 27 => unextend(p, &[4, 7]),
            _ => {}
        }
    }
}

/// What Surge's loadFx does to the effects as a patch is loaded: an empty slot's parameters
/// become integer 0; each parameter of a slot in use takes its effect's value type (the value's
/// bits as they are, as Surge's union keeps them) and is held to its range, the extended range
/// where it is extended (ranges.tsv, found from Surge by `surge-host ranges`). An Airwindows
/// slot's parameters are its chosen effect's, by its first parameter.
pub fn load_fx(p: &mut Patch) {
    for fx in 1..=16 {
        let ty = p.p(&format!("fx{fx}_type")).value.i();
        let q = |i: usize| format!("fx{fx}_p{i}");
        if ty == 0 {
            for i in 0..12 {
                int(p.pm(&q(i)), 0);
            }
            continue;
        }
        if ty == 14 {
            // Airwindows makes its eleven parameters percentages to be read (held to 0 to 1 as
            // floats), then on its first block gives each its chosen effect's type, keeping the
            // value's bits: an integral one is left holding a float's bits as an integer.
            let count = (0..).take_while(|&s| super::params::fx_range(14, s, 0).is_some()).count() as i32;
            let sub = p.p(&q(0)).value.i().clamp(0, (count - 1).max(0));
            int(p.pm(&q(0)), sub);
            for i in 1..12 {
                let par = p.pm(&q(i));
                let v = par.value.f().clamp(0.0, 1.0);
                let valtype = super::params::fx_range(14, sub, i).map_or(2, |r| r.valtype);
                par.value = if valtype == 2 { Value::Float(v) } else { Value::Int(v.to_bits() as i32) };
            }
            continue;
        }
        let sub = -1;
        for i in 0..12 {
            let Some(r) = super::params::fx_range(ty, sub, i) else { continue };
            let par = p.pm(&q(i));
            let range = if par.extend_range { r.extended } else { r.plain };
            par.value = if r.valtype == 1 {
                // A boolean is not held to anything.
                Value::Int(par.value.i())
            } else if r.valtype == 2 {
                let mut v = par.value.f();
                if let Some((lo, hi)) = range {
                    if v < lo.f() {
                        v = lo.f();
                    }
                    if v > hi.f() {
                        v = hi.f();
                    }
                }
                Value::Float(v)
            } else {
                let mut v = par.value.i();
                if let Some((lo, hi)) = range {
                    v = v.max(lo.i()).min(hi.i());
                }
                Value::Int(v)
            };
        }
    }
}

/// Each value in its parameter's value type, as Surge's union would read it: a scene or global
/// parameter's from defaults.tsv, an oscillator parameter's from its oscillator type's
/// (ranges.tsv). Nothing changes but which reading is kept: a float of an integer's bits stays
/// those bits.
pub fn value_types(p: &mut Patch) {
    for (i, spec) in super::specs().iter().enumerate() {
        let name = spec.name.as_str();
        let osc_param = name.get(2..5) == Some("osc") && name.contains("_param");
        let valtype = if osc_param {
            let ty = p.p(&format!("{}type", &name[..7])).value.i();
            let k: usize = name[name.len() - 1..].parse().unwrap();
            match super::params::osc_valtype(ty, k) {
                Some(t) => t,
                None => continue,
            }
        } else if name.starts_with("fx") && spec.scene == 0 && name.as_bytes().get(2).is_some_and(u8::is_ascii_digit) {
            continue;
        } else {
            spec.valtype
        };
        let v = &mut p.params[i].value;
        *v = if valtype == 2 { Value::Float(v.f()) } else { Value::Int(v.i()) };
    }
}
