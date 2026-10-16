//! The DX7's laws (engine/src/modules/kits/dx7.rs) held to Dexed's msfa engine, from which they are
//! ported: each law worked over a grid of its arguments, or an envelope, the pitch envelope, or
//! the LFO run for thousands of blocks, and the values folded into a checksum, which must be the
//! one Dexed's own code gives over the same grid. The checksums were made by compiling Dexed's
//! source (master, October 2026) with a harness that runs these grids at 48 kHz.

use calmsynth_engine::modules::dx7::{
    self, AMPLITUDE_SENSITIVITY, Dx7Lfo, Envelope, Lfo, PITCH_SENSITIVITY, PitchEnvelope,
};

const RATE: f64 = 48_000.0;

/// The harness's checksum: each value times its place from 1, added, wrapping.
#[derive(Default)]
struct Sum {
    hash: u64,
    count: u64,
}

impl Sum {
    fn add(&mut self, value: i64) {
        self.count += 1;
        self.hash = self.hash.wrapping_add((value as u64).wrapping_mul(self.count));
    }
}

#[test]
fn velocity_rate_and_level_scaling_are_dexeds() {
    let mut velocity = Sum::default();
    for v in 0..128 {
        for k in 0..8 {
            velocity.add(dx7::scale_velocity(v, k).into());
        }
    }
    assert_eq!(velocity.hash, 18446744073648450976);
    let mut rate = Sum::default();
    for key in 0..128 {
        for k in 0..8 {
            rate.add(dx7::scale_rate(key, k).into());
        }
    }
    assert_eq!(rate.hash, 4557815);
    let mut level = Sum::default();
    for key in 0..128 {
        for bp in [0, 20, 39, 60, 99] {
            for ld in [0, 50, 99] {
                for rd in [0, 50, 99] {
                    for lc in 0..4 {
                        for rc in 0..4 {
                            level.add(dx7::scale_level(key, bp, ld, rd, lc, rc).into());
                        }
                    }
                }
            }
        }
    }
    assert_eq!(level.hash, 10482576);
    let mut out = Sum::default();
    for o in 0..100 {
        out.add(dx7::scale_output_level(o).into());
    }
    assert_eq!(out.hash, 473562);
}

#[test]
fn frequencies_by_ratio_fixed_and_detune_are_dexeds() {
    let mut sum = Sum::default();
    for key in (0..128).step_by(3) {
        for mode in 0..2 {
            for coarse in 0..32 {
                for fine in (0..100).step_by(7) {
                    for detune in 0..15 {
                        let value = if mode == 0 {
                            let logfreq = 50_857_777 + ((1 << 24) / 12) * key;
                            let octaves = f64::from(logfreq) / f64::from(1 << 24);
                            let detuned = (f64::from(logfreq)
                                + dx7::detune_octaves(octaves, detune - 7) * f64::from(1 << 24))
                                as i32;
                            detuned + dx7::ratio_octaves(coarse, fine)
                        } else {
                            dx7::fixed_octaves(coarse, fine, detune - 7)
                        };
                        sum.add(value.into());
                    }
                }
            }
        }
    }
    assert_eq!(sum.hash, 14783296509698421929);
}

#[test]
fn the_lfo_sine_is_msfas_table() {
    let mut sum = Sum::default();
    for phase in (0..(1 << 24)).step_by(4099) {
        sum.add(dx7::sine(phase).into());
    }
    assert_eq!(sum.hash, 18446699341272664380);
}

#[test]
fn envelopes_step_as_dexeds_do() {
    // Rates, levels, the output level, the rate scaling, and the blocks before and after the key
    // is let go: a plain one; an attack to level 0, which takes a twentieth of its held time; a
    // decay to the same level, held; the fastest; a slow one holding level 4 at 99; one at the
    // highest output level.
    let cases: [([i32; 4], [i32; 4], i32, i32, usize, usize, u64); 6] = [
        ([50, 40, 30, 20], [99, 80, 60, 0], 3168, 0, 400, 400, 53679694470412),
        ([30, 99, 60, 50], [0, 99, 50, 0], 2000, 3, 600, 300, 3480825310674),
        ([99, 40, 70, 60], [99, 99, 99, 0], 3168, 0, 500, 500, 39507163153050),
        ([99, 99, 99, 99], [99, 0, 0, 0], 3000, 7, 100, 100, 21806186520),
        ([20, 10, 5, 30], [60, 99, 30, 99], 2500, 0, 3000, 500, 896219576973602),
        ([75, 80, 85, 90], [99, 70, 70, 0], 4064, 2, 300, 300, 9032559157614),
    ];
    for (rates, levels, outlevel, scaling, down, up, expected) in cases {
        let mut envelope = Envelope::new(RATE);
        envelope.start(rates, levels, outlevel, scaling);
        let mut sum = Sum::default();
        for block in 0..down + up {
            if block == down {
                envelope.key(false);
            }
            sum.add(envelope.step().into());
        }
        assert_eq!(sum.hash, expected, "{rates:?} {levels:?}");
    }
}

#[test]
fn the_pitch_envelope_steps_as_dexeds_does() {
    let cases: [([i32; 4], [i32; 4], usize, usize, u64); 2] = [
        ([50, 50, 50, 50], [99, 50, 0, 50], 300, 300, 1162350000000),
        ([99, 20, 99, 10], [0, 99, 50, 75], 400, 800, 18446699944023176116),
    ];
    for (rates, levels, down, up, expected) in cases {
        let mut envelope = PitchEnvelope::new(RATE);
        envelope.start(rates, levels);
        let mut sum = Sum::default();
        for block in 0..down + up {
            if block == down {
                envelope.key(false);
            }
            sum.add(envelope.step().into());
        }
        assert_eq!(sum.hash, expected, "{rates:?} {levels:?}");
    }
}

#[test]
fn the_lfo_steps_as_dexeds_does() {
    // Every wave at speeds 0, 35, 70, 99, delays 0, 1, 50, 98, 99, synced and not, for 3000
    // blocks from a key.
    let expected: [u64; 6] = [
        275797097082266586,
        277640751467738306,
        273220076533602206,
        274662863568670256,
        274932676195351201,
        279908448402902576,
    ];
    for (wave, expected) in expected.into_iter().enumerate() {
        let mut sum = Sum::default();
        for speed in [0, 35, 70, 99] {
            for delay in [0, 1, 50, 98, 99] {
                for sync in [false, true] {
                    let mut lfo = Lfo::new(RATE);
                    lfo.set(speed, delay, sync, wave as i32);
                    lfo.key();
                    for _ in 0..3000 {
                        sum.add(lfo.step().into());
                        sum.add(lfo.step_delay().into());
                    }
                }
            }
        }
        assert_eq!(sum.hash, expected, "wave {wave}");
    }
}

#[test]
fn pitch_and_amplitude_modulation_are_dexeds() {
    let lfos = [0, 1 << 22, 1 << 23, 12_345_678, 1 << 24];
    let delays = [0, 1 << 20, 1 << 24];
    let mut pitch = Sum::default();
    for lfo in lfos {
        for delay in delays {
            for depth in (0..100).step_by(11) {
                for sensitivity in 0..8 {
                    for controllers in (0..128).step_by(31) {
                        let value = dx7::pitch_modulation(
                            lfo,
                            delay,
                            dx7::depth(depth),
                            PITCH_SENSITIVITY[sensitivity],
                            controllers,
                        );
                        pitch.add(value.into());
                    }
                }
            }
        }
    }
    assert_eq!(pitch.hash, 19722148897159);
    let mut amplitude = Sum::default();
    for lfo in lfos {
        for delay in delays {
            for depth in (0..100).step_by(11) {
                for controllers in (0..128).step_by(31) {
                    for bias in (0..128).step_by(42) {
                        let modulation = dx7::amplitude_modulation(lfo, delay, dx7::depth(depth), controllers, bias);
                        amplitude.add(modulation.into());
                        for sensitivity in &AMPLITUDE_SENSITIVITY[1..] {
                            amplitude.add(dx7::modulated_level(200_000_000, modulation, *sensitivity).into());
                        }
                    }
                }
            }
        }
    }
    assert_eq!(amplitude.hash, 9485839196944498);
}

#[test]
fn every_algorithm_routes_as_the_dx7s_diagrams() {
    // Operators from 0 for operator 1. Algorithm 1: 2 into 1, 6 into 5 into 4 into 3, 6 fed back
    // from itself; carriers 1 and 3.
    let one = dx7::algorithm(1);
    assert_eq!(one.carriers, 0b000101);
    assert_eq!(one.into, [0, 1 << 0, 0, 1 << 2, 1 << 3, 1 << 4]);
    assert_eq!((one.fed_back, one.fed_from, one.quieter), (5, 5, 0));
    // Algorithm 4: 6 fed back from 4, a third quieter.
    let four = dx7::algorithm(4);
    assert_eq!((four.fed_back, four.fed_from, four.quieter), (5, 3, 2));
    // Algorithm 19: 6 into both 5 and 4; 3 into 2 into 1.
    let nineteen = dx7::algorithm(19);
    assert_eq!(nineteen.into[5], (1 << 4) | (1 << 3));
    assert_eq!(nineteen.carriers, 0b011001);
    // Algorithm 22: 6 into 5, 4, and 3. Algorithm 32: every operator a carrier, 6 fed back.
    assert_eq!(dx7::algorithm(22).into[5], (1 << 4) | (1 << 3) | (1 << 2));
    let last = dx7::algorithm(32);
    assert_eq!((last.carriers, last.into, last.quieter), (0b111111, [0; 6], 2));
    // Every algorithm feeds only downwards, and has at least one carrier.
    for number in 1..=32 {
        let a = dx7::algorithm(number);
        assert!(a.carriers != 0, "{number}");
        for k in 0..6 {
            assert_eq!(u32::from(a.into[k]) >> k, 0, "algorithm {number} operator {}", k + 1);
            assert!(a.carriers & (1 << k) == 0 || a.into[k] == 0, "algorithm {number}");
        }
    }
}

#[test]
fn feedback_halves_by_its_number_and_quieter_in_three_algorithms() {
    // msfa's (y0 + y1) >> (8 - feedback + 1): 7 is a quarter of the two outputs, each step down
    // half as much; algorithms 4, 6, and 32 two halvings more, as the Mark I core has them.
    let one = dx7::algorithm(1);
    assert_eq!(dx7::feedback_scale(7, &one), 0.25);
    assert_eq!(dx7::feedback_scale(6, &one), 0.125);
    assert_eq!(dx7::feedback_scale(0, &one), 0.0);
    assert_eq!(dx7::feedback_scale(6, &dx7::algorithm(32)), 1.0 / 32.0);
}

// The kit under the DX7's laws.

use calmsynth_engine::modules::FmKit;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig { sample_rate: RATE };

/// A voice of my own making that reaches most of the laws: algorithm 5, its three pairs with
/// feedback, velocity sensitivity, level scaling of every curve, rate scaling, detune, a ratio
/// below 1 and a fine one, a pitch envelope, and a delayed sine LFO on pitch and amplitude. As
/// the single voice dump holds it, operator 6 first.
const LAW_TEST: [u8; 155] = [
    99, 60, 40, 70, 99, 85, 50, 0, 39, 0, 0, 0, 0, 0, 0, 3, 75, 0, 0, 50, 7, 80, 40, 30, 60, 99, 90, 60, 0, 39, 0, 0,
    0, 0, 2, 0, 0, 70, 0, 2, 37, 12, 95, 29, 20, 50, 99, 95, 0, 0, 39, 0, 0, 0, 0, 0, 0, 6, 84, 0, 1, 0, 7, 95, 20, 20,
    50, 99, 95, 0, 0, 60, 30, 20, 3, 0, 0, 0, 2, 97, 0, 1, 0, 4, 95, 50, 35, 78, 99, 75, 0, 0, 48, 0, 40, 0, 1, 3, 0,
    7, 62, 0, 14, 0, 7, 96, 25, 25, 67, 99, 75, 0, 0, 39, 0, 0, 0, 0, 3, 1, 2, 99, 0, 1, 0, 10, 90, 60, 50, 60, 54, 50,
    50, 50, 4, 6, 1, 40, 30, 20, 25, 1, 4, 4, 24, 76, 65, 87, 32, 84, 69, 83, 84, 32, 32,
];

/// A kit under the DX7's laws, its inputs resting at a voice's numbers, alone into the output.
fn dx7_patch(voice: &[u8; 155]) -> (Document, ModuleId) {
    dx7_patch_with(voice, false)
}

/// The same, with the Mark I's grit or without.
fn dx7_patch_with(voice: &[u8; 155], grit: bool) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let kit = patch.add(FmKit { grit, ..FmKit::dx7() });
    let output = patch.output();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    let parts = [
        "EG rate 1",
        "EG rate 2",
        "EG rate 3",
        "EG rate 4",
        "EG level 1",
        "EG level 2",
        "EG level 3",
        "EG level 4",
        "break point",
        "left depth",
        "right depth",
        "left curve",
        "right curve",
        "rate scaling",
        "amplitude modulation sensitivity",
        "velocity sensitivity",
        "output level",
        "oscillator mode",
        "frequency coarse",
        "frequency fine",
        "detune",
    ];
    for k in 0..6 {
        let data = &voice[(5 - k) * 21..(6 - k) * 21];
        for (place, name) in parts.iter().enumerate() {
            let value = f32::from(data[place]) - if *name == "detune" { 7.0 } else { 0.0 };
            patch.set_rest(kit.port(FmKit::dx7_operator_port(k, name).unwrap()), value).unwrap();
        }
    }
    let names = [
        "pitch EG rate 1",
        "pitch EG rate 2",
        "pitch EG rate 3",
        "pitch EG rate 4",
        "pitch EG level 1",
        "pitch EG level 2",
        "pitch EG level 3",
        "pitch EG level 4",
        "algorithm",
        "feedback",
        "oscillator key sync",
        "",
        "",
        "LFO pitch modulation depth",
        "LFO amplitude modulation depth",
        "",
        "",
        "LFO pitch modulation sensitivity",
    ];
    for (place, name) in names.iter().enumerate().filter(|(_, name)| !name.is_empty()) {
        let value = f32::from(voice[126 + place]) + if *name == "algorithm" { 1.0 } else { 0.0 };
        patch.set_rest(kit.port(FmKit::dx7_voice_port(name).unwrap()), value).unwrap();
    }
    patch.set_rest(kit.port(FmKit::PITCH), f32::from(voice[144]) - 24.0).unwrap();
    // The LFO, one for every voice, its wave and fade into the kit.
    let lfo = patch.add(Dx7Lfo);
    for (port, place) in [(Dx7Lfo::SPEED, 137), (Dx7Lfo::DELAY, 138), (Dx7Lfo::KEY_SYNC, 141), (Dx7Lfo::WAVE, 142)] {
        patch.set_rest(lfo.port(port), f32::from(voice[place])).unwrap();
    }
    patch.connect(lfo.port(Dx7Lfo::OUT), kit.port(FmKit::dx7_voice_port("LFO").unwrap())).unwrap();
    patch.connect(lfo.port(Dx7Lfo::FADE), kit.port(FmKit::dx7_voice_port("LFO fade").unwrap())).unwrap();
    (patch, kit)
}

fn note(key: u8, velocity: u8, held: usize) -> [Event; 2] {
    [
        Event { at: 0, played: Played::Pressed { key, velocity: f32::from(velocity) / 127.0 } },
        Event { at: held, played: Played::Released { key } },
    ]
}

/// The level of each 2400 samples, in dB, as Dexed would give it: an eighth of the kit's.
fn levels(samples: &[f32]) -> Vec<f64> {
    samples
        .chunks(2400)
        .map(|chunk| {
            let mean = chunk.iter().map(|&s| f64::from(s / 8.0).powi(2)).sum::<f64>() / chunk.len() as f64;
            10.0 * mean.max(1e-18).log10()
        })
        .collect()
}

#[test]
fn a_voice_plays_as_dexed_plays_it_to_a_tenth_of_a_decibel() {
    // Dexed's msfa engine with its Mark I core, compiled and played at 48 kHz: a second, the key
    // let go at half of it, each 2400 samples' level in dB. The kit is an eighth louder, its
    // carrier at full being 1 where Dexed's is 0.125.
    let dexed: [(u8, u8, [f64; 20]); 3] = [
        (
            60,
            100,
            [
                -22.95, -22.71, -22.39, -22.14, -22.00, -21.80, -21.89, -21.94, -22.05, -21.99, -22.66, -25.20, -29.04,
                -32.80, -36.27, -39.56, -42.73, -45.89, -49.18, -52.36,
            ],
        ),
        (
            84,
            40,
            [
                -23.78, -25.42, -28.93, -35.24, -36.27, -30.46, -27.66, -26.59, -26.76, -28.31, -32.77, -36.13, -39.43,
                -42.67, -45.95, -49.18, -52.43, -55.66, -58.89, -62.15,
            ],
        ),
        (
            36,
            127,
            [
                -16.59, -17.34, -18.11, -19.06, -19.82, -20.07, -20.59, -20.77, -20.84, -20.87, -22.42, -25.66, -27.94,
                -31.40, -34.56, -37.76, -41.47, -44.58, -48.11, -50.98,
            ],
        ),
    ];
    for grit in [false, true] {
        let (patch, _) = dx7_patch_with(&LAW_TEST, grit);
        for (key, velocity, expected) in dexed {
            let played = render(&patch, CONFIG, &[48_000], &note(key, velocity, 24_000)).left;
            for (window, (got, want)) in levels(&played).iter().zip(expected).enumerate() {
                assert!(
                    (got - want).abs() < 0.1,
                    "grit {grit}, key {key}, window {window}: {got:.2} dB for Dexed's {want:.2}"
                );
            }
        }
    }
}

/// The initial voice: operator 1 alone, a sine, at its top.
fn initial_voice() -> [u8; 155] {
    let mut init = [0u8; 155];
    init[..126].copy_from_slice(&[[99, 99, 99, 99, 99, 99, 99, 0, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 7]; 6].concat());
    init[5 * 21 + 16] = 99;
    init[126..134].copy_from_slice(&[99, 99, 99, 99, 50, 50, 50, 50]);
    init[136] = 1;
    init[144] = 24;
    init
}

#[test]
fn the_mark_i_sine_is_dexeds() {
    // Dexed's EngineMkI's mkiSin, compiled, over phases right round the 32 bits and
    // attenuations past silence: each value as an unsigned 32-bit number times its place from 1,
    // added, wrapping, in 32 bits.
    let (mut sum, mut place) = (0u32, 1u32);
    let mut phase = -(1i64 << 31);
    while phase < 1i64 << 31 {
        for attenuation in (0..16_384 + 200).step_by(37) {
            let y = dx7::mark_sine(phase as i32, attenuation as u16);
            sum = sum.wrapping_add((y as u32).wrapping_mul(place));
            place += 1;
        }
        phase += 104_729 * 7;
    }
    assert_eq!((sum, place - 1), (1_806_516_224, 2_630_691));
    assert_eq!(
        [dx7::mark_sine(0, 0), dx7::mark_sine(1 << 22, 0), dx7::mark_sine(3 << 22, 0), dx7::mark_sine(1 << 22, 1024)],
        [49_152, 67_059_712, -67_067_904, 33_529_856]
    );
}

#[test]
fn dexeds_output_is_sixteen_bits() {
    assert_eq!(dx7::dexed_output(0), 0.0);
    // A carrier at the top of its envelope at output level 99 is an eighth.
    assert_eq!(dx7::dexed_output(1 << 25), 0.125);
    // Steps of 2^13 in 2^24ths, held to the 16 bits, and far below them the top, as Dexed's is.
    assert_eq!(dx7::dexed_output(1 << 13), 1.0 / 32_768.0);
    assert_eq!(dx7::dexed_output((1 << 13) - 1), 0.0);
    assert_eq!(dx7::dexed_output(i32::MAX), 32_767.0 / 32_768.0);
    assert_eq!(dx7::dexed_output(i32::MIN), 1.0);
}

#[test]
fn grit_is_dexeds_sixteen_bits_and_a_floor_far_down() {
    let (clean, _) = dx7_patch_with(&initial_voice(), false);
    let (gritty, _) = dx7_patch_with(&initial_voice(), true);
    let played = note(60, 100, 9600);
    let clean = render(&clean, CONFIG, &[9600], &played).left;
    let gritty = render(&gritty, CONFIG, &[9600], &played).left;
    // Every sample a whole number of Dexed's 16-bit steps, eight times as loud.
    assert!(gritty.iter().all(|&s| (s / 8.0 * 32_768.0).fract() == 0.0));
    // What the grit adds to the sine, after its first block's attack, a floor 60 to 90 dB down.
    let power = |x: &[f32]| x.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    let difference: Vec<f32> = clean[64..].iter().zip(&gritty[64..]).map(|(c, g)| g - c).collect();
    let floor = 10.0 * (power(&difference) / power(&clean[64..])).log10();
    assert!((-90.0..-60.0).contains(&floor), "{floor:.1} dB");
}

#[test]
fn the_initial_voice_is_a_sine_at_full_scale() {
    let mut init = [0u8; 155];
    init[..126].copy_from_slice(&[[99, 99, 99, 99, 99, 99, 99, 0, 39, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 7]; 6].concat());
    init[5 * 21 + 16] = 99;
    init[126..134].copy_from_slice(&[99, 99, 99, 99, 50, 50, 50, 50]);
    init[136] = 1;
    init[144] = 24;
    let (patch, _) = dx7_patch(&init);
    let played = render(&patch, CONFIG, &[4800], &note(69, 100, 4800)).left;
    let peak = played[64..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((peak - 1.0).abs() < 1e-3, "{peak}");
    // 440 Hz: a crossing upward every 109.09 samples.
    let ups: Vec<usize> = (65..played.len()).filter(|&i| played[i - 1] < 0.0 && played[i] >= 0.0).collect();
    let period = (ups[ups.len() - 1] - ups[0]) as f64 / (ups.len() - 1) as f64;
    assert!((period - 48_000.0 / 440.0).abs() < 0.05, "{period}");
}

#[test]
fn an_output_level_step_is_three_quarters_of_a_decibel() {
    let mut init = LAW_TEST;
    // Operator 1 alone, held at level 1 for the length of the note.
    for k in 1..6 {
        init[(5 - k) * 21 + 16] = 0;
    }
    init[134] = 31;
    init[143] = 0;
    init[5 * 21..5 * 21 + 8].copy_from_slice(&[99, 99, 99, 99, 99, 99, 99, 0]);
    // No velocity sensitivity, and no amplitude modulation sensitivity, whose law takes a
    // little of the level even with nothing modulating it.
    init[5 * 21 + 14] = 0;
    init[5 * 21 + 15] = 0;
    let level = |out: u8| {
        let mut voice = init;
        voice[5 * 21 + 16] = out;
        let (patch, _) = dx7_patch(&voice);
        levels(&render(&patch, CONFIG, &[9600], &note(60, 100, 9600)).left[2400..4800])[0]
    };
    let drop = level(99) - level(80);
    assert!((drop - 19.0 * 0.75).abs() < 0.05, "{drop}");
}

#[test]
fn a_dx7_kit_is_the_same_in_any_blocks_and_ends_its_voices() {
    for grit in [false, true] {
        a_dx7_kit_is_the_same_in_any_blocks_and_ends_its_voices_with(grit);
    }
}

fn a_dx7_kit_is_the_same_in_any_blocks_and_ends_its_voices_with(grit: bool) {
    let (patch, _) = dx7_patch_with(&LAW_TEST, grit);
    let played = [
        Event { at: 0, played: Played::Pressed { key: 48, velocity: 0.7 } },
        Event { at: 700, played: Played::Pressed { key: 64, velocity: 0.4 } },
        Event { at: 3000, played: Played::Released { key: 48 } },
        Event { at: 3100, played: Played::Pressed { key: 71, velocity: 1.0 } },
        Event { at: 5000, played: Played::Released { key: 64 } },
        Event { at: 5000, played: Played::Released { key: 71 } },
    ];
    let whole = render(&patch, CONFIG, &[144_000], &played).both();
    let pattern = [1, 31, 32, 33, 700, 4003, 63, 64, 65];
    let mut blocks: Vec<usize> = pattern.iter().copied().cycle().take(9 * 9).collect();
    blocks.push(144_000 - blocks.iter().sum::<usize>());
    let cut = render(&patch, CONFIG, &blocks, &played).both();
    assert_same_bits(&whole, &cut);
    // Every envelope ends at level 4, 0, within two seconds of the last release, and the voices
    // are let go: silence to the bit.
    let last = whole.iter().rposition(|&s| s != 0.0).unwrap_or(0);
    assert!(
        whole[whole.len() - 2000..].iter().all(|&s| s == 0.0),
        "last sound at {last} of {}: {}",
        whole.len(),
        whole[last]
    );
}
