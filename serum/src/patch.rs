//! A Serum preset read into what it means: its parameters in the current Serum's numbering and
//! scale, its mod slots, its LFOs' shapes, and its tables, as serum-notes/serum-preset.md says.

use crate::params;

/// What a preset holds, as the Serum that reads it now would have it.
pub struct Patch {
    /// The version of Serum that saved it, over ten (0.1631 for Serum 1.363).
    pub version: f32,
    pub name: String,
    pub author: String,
    pub description: String,
    pub macro_names: [String; 4],
    /// The noise plays its sample once from the note, not round and round (section 2.11).
    pub noise_one_shot: bool,
    /// The sub goes straight to the master volume, past the filter and the effects: its Direct
    /// Out (section 2.11).
    pub sub_direct: bool,
    /// The noise follows the key, an octave up from C5 playing twice as fast (section 2.11).
    pub noise_keytrack: bool,
    /// The filter's cutoff follows the key, the knob's cutoff at key 32 and doubling each octave
    /// up (section 2.11).
    pub filter_keytrack: bool,
    /// One voice at a time (section 2.11).
    pub mono: bool,
    /// Always: a mono note glides from the last even after a gap (section 2.11).
    pub glide_always: bool,
    /// The reverb is in its Plate mode, not its Hall (section 2.11).
    pub reverb_plate: bool,
    /// Each oscillator's unison range: at full detune the outermost copies are 48 times it in
    /// semitones from the note (section 2.10). 0 where the preset does not hold it.
    pub unison_range: [f32; 2],
    /// Each oscillator's unison mode: linear, super, exp, inv, random (section 2.11).
    pub unison_mode: [usize; 2],
    /// Each effect's place in the rack, by the effects' numbers: distortion, flanger, phaser,
    /// chorus, delay, compressor, reverb, EQ, filter, hyper (section 2.7).
    pub effect_order: [u32; 10],
    /// Each effect switched off by its record's own flag (serum-notes/serum-preset.md, section
    /// 2.7), which Serum honours whatever its enable says.
    pub effect_off: [bool; 10],
    /// Every host parameter, normalised 0 to 1, rescaled to the current lists.
    pub params: Vec<f32>,
    /// The mod slots in use, in order.
    pub mods: Vec<ModSlot>,
    pub lfos: Vec<Lfo>,
    /// Osc A's and Osc B's remap curves, Serum's ninth and tenth shapes (section 2.9).
    pub remaps: [Lfo; 2],
    /// The tables of Osc A, Osc B, and the noise, by path under Serum Presets\Tables or Noises;
    /// empty where the preset carries its own.
    pub tables: [String; 3],
    /// The curves Serum draws for Velo and Note# as sources, each the value at MIDI velocity or
    /// key 0 to 127 (section 2.12); none where it is the straight line, k / 127.
    pub velocity_curve: Option<Vec<f32>>,
    pub note_curve: Option<Vec<f32>>,
}

/// Where the Velo and Note# sources' curves are: 128 floats each (section 2.12).
pub const VELOCITY_CURVE: usize = 16_928;
pub const NOTE_CURVE: usize = 17_440;

/// A source's curve, 128 values, where the state holds it and it is not Serum's straight line,
/// k / 127 (its last value the one before it, 126 / 127, in the init patch).
fn source_curve(state: &[u8], at: usize) -> Option<Vec<f32>> {
    let values: Vec<f32> = (0..128).map(|k| f32_at(state, at + 4 * k)).collect::<Option<_>>()?;
    if values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let straight = (0..127).all(|k| (values[k] - k as f32 / 127.0).abs() < 1e-4);
    (!straight).then_some(values)
}

/// One slot of the mod matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct ModSlot {
    /// From 0, slots 1 to 32.
    pub slot: usize,
    pub source: u16,
    pub aux: u16,
    /// The host parameter moved.
    pub destination: u16,
    /// -1 to 1.
    pub amount: f32,
    /// 0 to 1, a multiplier on the whole.
    pub output: f32,
    pub bipolar: bool,
    pub aux_mode: AuxMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AuxMode {
    Multiply,
    Inverted,
    Bypass,
}

/// The sources, in the current numbering (serum-notes/serum-preset.md, section 2.2).
pub const SOURCES: [&str; 34] = [
    "none",
    "Mod Wheel",
    "Env 1",
    "Env 2",
    "Env 3",
    "LFO 1",
    "LFO 2",
    "LFO 3",
    "LFO 4",
    "LFO 5",
    "LFO 6",
    "LFO 7",
    "LFO 8",
    "Velo",
    "Note#",
    "Aftertouch",
    "Poly Aftertch",
    "Chaos1",
    "Chaos2",
    "(unnamed 19)",
    "NoteOn Rand1",
    "NoteOn Rand2",
    "NoteOn Alt.",
    "NoteOn Alt.2",
    "Macro 1",
    "Macro 2",
    "Macro 3",
    "Macro 4",
    "Pitch Bend",
    "MPE X (Pan)",
    "MPE Y (Timbre)",
    "MPE Z (Press.)",
    "Rel. Velo",
    "Fixed",
];

/// What a preset carries of its own beside the state: its tables and noise, and its tuning.
pub struct Embedded {
    /// Osc A's and Osc B's tables where the preset carries them: frames of 2,048 samples, one
    /// after another. A table named by path and not carried is under Serum Presets\Tables.
    pub tables: [Option<Vec<f32>>; 2],
    pub noise: Option<Noise>,
    /// An AnaMark .tun file, as text.
    pub tuning: Option<String>,
}

/// A noise sample the preset carries.
pub struct Noise {
    /// Each channel's samples, one after another in the preset.
    pub channels: Vec<Vec<f32>>,
    /// A place in the sample, in frames, at 21,812; not yet known what (its start?).
    pub mark: u32,
}

/// Reads the second stream of a chunk by the sizes the state gives for each part: Osc A's table
/// at 18,792 and Osc B's at 18,796, in bytes; the tuning, its bytes at 21,472; then the noise,
/// its frames, channels, and bytes at 21,820, 21,824, and 21,828 (serum-notes/serum-preset.md,
/// section 2.8).
pub fn embedded(state: &[u8], data: &[u8]) -> Result<Embedded, String> {
    let size = |at: usize| u32_at(state, at).unwrap_or(0) as usize;
    let floats = |b: &[u8]| b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<f32>>();
    let mut at = 0;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let part = data.get(at..at + n).ok_or("the tables run past the chunk's end")?;
        at += n;
        Ok(part)
    };
    let mut tables = [None, None];
    for (t, place) in tables.iter_mut().zip([18_792, 18_796]) {
        let n = size(place);
        if n > 0 {
            *t = Some(floats(take(n)?));
        }
    }
    // The tuning comes before the noise: in all 821 of Rory's presets that carry one, its size
    // at 21,472 is what the stream holds beside the tables and the noise.
    let mut tuning = None;
    if state.len() >= 21_832 && size(21_472) > 0 {
        let text = take(size(21_472))?;
        tuning = text.starts_with(b";").then(|| String::from_utf8_lossy(text).into_owned());
    }
    let mut noise = None;
    if state.len() >= 21_832 && size(21_828) > 0 {
        let (frames, channels, bytes) = (size(21_820), size(21_824).max(1), size(21_828));
        let all = floats(take(bytes)?);
        let frames = frames.min(all.len() / channels);
        noise = Some(Noise {
            channels: (0..channels).map(|c| all[c * frames..(c + 1) * frames].to_vec()).collect(),
            mark: size(21_812) as u32,
        });
    }
    Ok(Embedded { tables, noise, tuning })
}

/// Serum's filter types, by index (serum-notes/serum-preset.md, section 3).
pub const FILTER_TYPES: [&str; 96] = [
    "MG Low 6",
    "MG Low 12",
    "MG Low 18",
    "MG Low 24",
    "Low 6",
    "Low 12",
    "Low 18",
    "Low 24",
    "High 6",
    "High 12",
    "High 18",
    "High 24",
    "Band 12",
    "Band 24",
    "Peak 12",
    "Peak 24",
    "Notch 12",
    "Notch 24",
    "LH 6",
    "LH 12",
    "LB 12",
    "LP 12",
    "LN 12",
    "HB 12",
    "HP 12",
    "HN 12",
    "BP 12",
    "BN 12",
    "PP 12",
    "PN 12",
    "NN 12",
    "L/B/H 12",
    "L/B/H 24",
    "L/P/H 12",
    "L/P/H 24",
    "L/N/H 12",
    "L/N/H 24",
    "B/P/N 12",
    "B/P/N 24",
    "Cmb +",
    "Cmb -",
    "Cmb L6+",
    "Cmb L6-",
    "Cmb H6+",
    "Cmb H6-",
    "Cmb HL6+",
    "Cmb HL6-",
    "Flg +",
    "Flg -",
    "Flg L6+",
    "Flg L6-",
    "Flg H6+",
    "Flg H6-",
    "Flg HL6+",
    "Flg HL6-",
    "Phs 12+",
    "Phs 12-",
    "Phs 24+",
    "Phs 24-",
    "Phs 36+",
    "Phs 36-",
    "Phs 48+",
    "Phs 48-",
    "Phs 48L6+",
    "Phs 48L6-",
    "Phs 48H6+",
    "Phs 48H6-",
    "Phs 48HL6+",
    "Phs 48HL6-",
    "FPhs 12HL6+",
    "FPhs 12HL6-",
    "Low EQ 6",
    "Low EQ 12",
    "Band EQ 12",
    "High EQ 6",
    "High EQ 12",
    "Ring Mod",
    "Ring Modx2",
    "SampHold",
    "SampHold-",
    "Combs",
    "Allpasses",
    "Reverb",
    "French LP",
    "German LP",
    "Add Bass",
    "Formant-I",
    "Formant-II",
    "Formant-III",
    "Bandreject",
    "Dist.Comb 1 LP",
    "Dist.Comb 1 BP",
    "Dist.Comb 2 LP",
    "Dist.Comb 2 BP",
    "Scream LP",
    "Scream BP",
];

/// A point of an LFO's shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// 0 to 1 across the cycle.
    pub x: f64,
    /// 0 to 1, the LFO's value.
    pub value: f64,
    /// How the segment from this point bends: 0.5 straight (section 2.5).
    pub curve: f64,
}

pub struct Lfo {
    /// The shape, the last point at x = 1.
    pub points: Vec<Point>,
    /// The mode's flags, as bytes 1 to 5 of the full state's record (section 2.4.1).
    pub flags: LfoFlags,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LfoFlags {
    /// The rate is in hertz, not a length of the tempo's.
    pub free: bool,
    /// Dotted: the cycle three quarters as long (a bar becomes a dotted half; a quarter measured
    /// unchanged, not yet known why).
    pub dotted: bool,
    /// A third shorter, as a triplet.
    pub triplet: bool,
    /// Starts again at each note, where false runs on the host's clock.
    pub retrigger: bool,
    /// Plays once and holds its end: an envelope.
    pub envelope: bool,
}

/// The size of the oldest state block, and of each later one.
const OLDEST: usize = 20_704;

fn f32_at(state: &[u8], at: usize) -> Option<f32> {
    state.get(at..at + 4).map(|b| f32::from_le_bytes(b.try_into().unwrap()))
}

fn u32_at(state: &[u8], at: usize) -> Option<u32> {
    state.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn f64_at(state: &[u8], at: usize) -> f64 {
    f64::from_le_bytes(state[at..at + 8].try_into().unwrap())
}

fn text_at(state: &[u8], at: usize, len: usize) -> String {
    let Some(raw) = state.get(at..at + len) else { return String::new() };
    let end = raw.iter().position(|&b| b == 0).unwrap_or(len);
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

/// Where host parameter i is stored, and the oldest version that stores it, below which it is
/// its init value (section 2.6).
fn param_place(i: usize) -> Option<(usize, f32)> {
    let late = |i: usize| 19_168 + 4 * (i - 228);
    match i {
        0..=226 => Some((13_408 + 4 * i, 0.0)),
        227 => Some((13_408 + 4 * i, 0.134)),
        // Mod slots 17 to 32, in every block that holds their records.
        228..=259 => Some((late(i), 0.134)),
        // LFOs 5 to 8: rates and smoothing.
        260..=267 => Some((late(i), 0.149)),
        // The compressor's mix and bands, and the effects filter's pan.
        268..=272 => Some((late(i), 0.1511)),
        // Every LFO's rise and delay, and the effects' levels.
        273..=298 => Some((late(i), 0.1601)),
        _ => None,
    }
}

/// The length less one of the lists that grew, by version (section 2.6).
fn list_span(i: usize, version: f32) -> Option<f32> {
    match i {
        44 | 142 => Some(if version < 0.142 {
            88.0
        } else if version < 0.155 {
            89.0
        } else {
            95.0
        }),
        99 => Some(if version < 0.155 {
            12.0
        } else if version < 0.157 {
            13.0
        } else {
            15.0
        }),
        _ => None,
    }
}

/// The current span of those lists.
fn current_span(i: usize) -> f32 {
    if i == 99 { 15.0 } else { 95.0 }
}

/// Renumbers an older preset's source to the current numbering, by the version that saved it
/// (section 2.3).
fn renumber(source: u32, version: f32) -> u16 {
    let s = source as u16;
    if version >= 0.155 {
        return s;
    }
    if version >= 0.148 {
        // No MPE sources yet: they read as Fixed.
        return if (29..=32).contains(&s) { 33 } else { s };
    }
    if version >= 0.1395 {
        // No LFO 5 to 8.
        return match s {
            0..=8 => s,
            9..=24 => s + 4,
            _ => 33,
        };
    }
    if version >= 0.136 {
        // No LFO 5 to 8, NoteOn Alt., or Alt.2.
        return match s {
            0..=8 => s,
            9..=17 => s + 4,
            18..=21 => s + 6,
            22 => 28,
            _ => 33,
        };
    }
    // No LFO 5 to 8, Poly Aftertch, NoteOn Alt., or Alt.2.
    match s {
        0..=8 => s,
        9..=11 => s + 4,
        12..=16 => s + 5,
        17..=20 => s + 7,
        21 => 28,
        _ => 33,
    }
}

/// The full state's LFO blocks: 11,560 bytes each from 34,016.
const FULL_LFOS: usize = 34_016;
const FULL_LFO: usize = 11_560;

/// LFO n, from the full state's block where the state is whole, as a host is given it, and
/// otherwise from a saved preset's compact groups: LFOs 1 to 4 at 640, LFOs 5 to 8 at 21,848,
/// which only a block of 28,232 bytes holds (section 2.4). An LFO a preset does not hold is
/// Serum's own triangle.
fn read_lfo(state: &[u8], n: usize) -> Lfo {
    // Serum's straight curve in its own triangle is 0.5 less a single precision step, as a double.
    let straight = f64::from(f32::from_bits(0.5f32.to_bits() - 1));
    let triangle = || Lfo {
        points: [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]
            .iter()
            .map(|&(x, value)| Point { x, value, curve: straight })
            .collect(),
        flags: LfoFlags::default(),
    };
    let flag = |at: usize| state[at] != 0;
    // The remap curves, shapes 8 to 11, follow the LFOs in a whole state, and in an older preset
    // are a compact group of their own at 7,024.
    let whole = if n < 8 { 8 } else { 12 };
    let (curves, xs, ys, count, flags) = if state.len() >= FULL_LFOS + whole * FULL_LFO {
        let b = FULL_LFOS + FULL_LFO * n;
        let count = u32_at(state, b + 11_528).unwrap() as usize;
        let r = b + 11_520;
        let flags = LfoFlags {
            free: flag(r + 1),
            dotted: flag(r + 2),
            triplet: flag(r + 3),
            retrigger: flag(r + 4),
            envelope: flag(r + 5),
        };
        (b, b + 3_840, b + 7_680, count, flags)
    } else {
        let group = if n < 4 {
            640
        } else if n < 8 {
            21_848
        } else {
            7_024
        };
        if state.len() < group + 6_384 {
            return triangle();
        }
        let k = n % 4;
        let trailer = group + 6_240;
        let o = group + 520 * k;
        let f = |at: usize| flag(trailer + at + k);
        let flags = LfoFlags { free: f(24), dotted: f(28), triplet: f(32), retrigger: f(36), envelope: f(40) };
        (o, o + 2_080, o + 4_160, state[trailer + k] as usize, flags)
    };
    let most = if curves >= FULL_LFOS { 479 } else { 64 };
    if !(1..=most).contains(&count) {
        return triangle();
    }
    let points = (0..=count)
        .map(|p| Point {
            curve: f64_at(state, curves + 8 * p),
            x: f64_at(state, xs + 8 * p),
            value: 1.0 - f64_at(state, ys + 8 * p),
        })
        .collect();
    Lfo { points, flags }
}

/// LFO n's rate, smoothing, delay, and rise, as kept with its shape, where the preset holds one.
fn lfo_settings(state: &[u8], n: usize) -> Option<[f32; 4]> {
    if state.len() >= FULL_LFOS + 8 * FULL_LFO {
        let b = FULL_LFOS + FULL_LFO * n + 11_540;
        return Some(std::array::from_fn(|k| f32_at(state, b + 4 * k).unwrap()));
    }
    let group = if n < 4 { 640 } else { 21_848 };
    if state.len() < group + 6_384 {
        return None;
    }
    let t = group + 6_240 + 4 * (n % 4);
    Some([f32_at(state, t + 4)?, f32_at(state, t + 96)?, f32_at(state, t + 112)?, f32_at(state, t + 128)?])
}

impl Patch {
    pub fn read(state: &[u8]) -> Result<Patch, String> {
        if state.len() < OLDEST {
            return Err(format!("a state block of {} bytes, shorter than any Serum's", state.len()));
        }
        let version = f32_at(state, 18_836).unwrap_or(0.0);
        let mut values = Vec::with_capacity(params::COUNT);
        for (i, &(_, init)) in params::PARAMS.iter().enumerate() {
            let stored = match param_place(i) {
                Some((at, since)) if version >= since => f32_at(state, at),
                _ => None,
            };
            let mut v = stored.unwrap_or(init);
            if let Some(span) = list_span(i, version) {
                v = (v * span).round() / current_span(i);
            }
            values.push(v);
        }
        let mut mods = Vec::new();
        for slot in 0..32 {
            let at = if slot < 16 { 40 * slot } else { 20_704 + 40 * (slot - 16) };
            if state.len() < at + 40 {
                continue;
            }
            let word = |k: usize| u32_at(state, at + 4 * k).unwrap();
            let tag = word(8);
            // Two bytes that vary, the slot's number, 0xff.
            if tag >> 24 != 0xff || (tag >> 16) & 0xff != slot as u32 {
                continue;
            }
            let source = renumber(word(5) & 0xffff, version);
            let destination = (word(6) >> 16) as u16;
            // A destination the preset's version did not have is none: it had parameters to 226
            // before 0.134, to 227 before 0.149, and every one since.
            let last = if version < 0.134 {
                226
            } else if version < 0.149 {
                227
            } else {
                params::COUNT - 1
            };
            let had = destination as usize <= last;
            if source == 0 || source > 33 || !had {
                continue;
            }
            mods.push(ModSlot {
                slot,
                source,
                aux: renumber(word(5) >> 16, version),
                destination,
                amount: f32::from_bits(word(1)),
                output: f32::from_bits(word(2)),
                bipolar: word(3) & 0xff == 1,
                aux_mode: match word(7) & 0xff {
                    1 => AuxMode::Inverted,
                    2 => AuxMode::Bypass,
                    _ => AuxMode::Multiply,
                },
            });
        }
        let lfos = (0..8).map(|n| read_lfo(state, n)).collect();
        let remaps = [read_lfo(state, 8), read_lfo(state, 9)];
        // An LFO's rate, smoothing, delay, and rise are kept with its shape too, and Serum takes
        // them from there, or from its init patch where the preset holds no shape for the LFO.
        for n in 0..8 {
            let (rate, smooth) = if n < 4 { (61 + n, 223 + n) } else { (256 + n, 260 + n) };
            let held = lfo_settings(state, n);
            for (k, i) in [rate, smooth, 281 + n, 273 + n].into_iter().enumerate() {
                values[i] = held.map_or(params::PARAMS[i].1, |h| h[k]);
            }
        }
        // The block of the voice's flags moved as Serum grew (section 2.11): mono, Always 8
        // bytes on, then the noise's one-shot 20 bytes on and its key tracking 24, the filter's key tracking 36, and
        // the unison ranges 40 and 44.
        let flags = if state.len() <= 20_704 {
            14_344
        } else if version < 0.1485 {
            19_320
        } else if version < 0.1595 {
            19_372
        } else if version < 0.1625 {
            19_540
        } else {
            19_544
        };
        // The reverb's mode, 76 bytes past the flags' block where it began and fixed once the
        // block moved again (section 2.11); a preset older than the block has the Hall.
        let plate = if state.len() <= 20_704 {
            None
        } else if version < 0.1485 {
            Some(19_396)
        } else if version < 0.1595 {
            Some(19_448)
        } else {
            Some(19_616)
        };
        Ok(Patch {
            version,
            name: text_at(state, 18_802, 46),
            author: text_at(state, 18_848, 48),
            description: text_at(state, 18_896, 136),
            macro_names: std::array::from_fn(|m| text_at(state, 19_040 + 32 * m, 32)),
            effect_order: std::array::from_fn(|k| u32_at(state, 15_328 + 4 * k).unwrap_or(((k + 1) % 10) as u32)),
            effect_off: std::array::from_fn(|k| state.get(14_710 + 68 * k).is_some_and(|&b| b != 0)),
            unison_range: [f32_at(state, flags + 40).unwrap_or(0.0), f32_at(state, flags + 44).unwrap_or(0.0)],
            unison_mode: [flags - 8, flags - 4]
                .map(|at| (f32_at(state, at).unwrap_or(0.0).clamp(0.0, 1.0) * 4.0).round() as usize),
            mono: f32_at(state, flags).is_some_and(|v| v >= 0.5),
            glide_always: f32_at(state, flags + 8).is_some_and(|v| v >= 0.5),
            reverb_plate: plate.and_then(|at| f32_at(state, at)).is_some_and(|v| v >= 0.5),
            noise_one_shot: f32_at(state, flags + 20).is_some_and(|v| v >= 0.5),
            sub_direct: flags.checked_sub(20).and_then(|at| f32_at(state, at)).is_some_and(|v| v >= 0.5),
            noise_keytrack: f32_at(state, flags + 24).is_some_and(|v| v >= 0.5),
            filter_keytrack: f32_at(state, flags + 36).is_some_and(|v| v >= 0.5),
            params: values,
            mods,
            lfos,
            remaps,
            tables: [text_at(state, 15_368, 512), text_at(state, 15_880, 512), text_at(state, 16_392, 512)],
            velocity_curve: source_curve(state, VELOCITY_CURVE),
            note_curve: source_curve(state, NOTE_CURVE),
        })
    }

    /// A parameter by its Serum name.
    pub fn param(&self, name: &str) -> f32 {
        let i = params::PARAMS.iter().position(|p| p.0 == name).unwrap_or_else(|| panic!("no parameter {name}"));
        self.params[i]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(len: usize, version: f32) -> Vec<u8> {
        let mut b = vec![0u8; len];
        b[18_836..18_840].copy_from_slice(&version.to_le_bytes());
        b
    }

    fn put_f32(b: &mut [u8], at: usize, v: f32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn put_u32(b: &mut [u8], at: usize, v: u32) {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn older_sources_are_renumbered() {
        // The macros, 24 to 27 now, were 17 to 20 to 0.135, 18 to 21 to 0.139, 20 to 23 to 0.147.
        assert_eq!(renumber(17, 0.09), 24);
        assert_eq!(renumber(9, 0.09), 13);
        assert_eq!(renumber(12, 0.134), 17);
        assert_eq!(renumber(21, 0.09), 28);
        assert_eq!(renumber(18, 0.138), 24);
        assert_eq!(renumber(12, 0.138), 16);
        assert_eq!(renumber(22, 0.138), 28);
        assert_eq!(renumber(20, 0.145), 24);
        assert_eq!(renumber(12, 0.145), 16);
        assert_eq!(renumber(19, 0.1631), 19);
    }

    #[test]
    fn a_filter_saved_over_a_shorter_list_is_rescaled() {
        let mut b = block(28_232, 0.1511);
        put_f32(&mut b, 13_408 + 4 * 44, 80.0 / 89.0);
        put_f32(&mut b, 13_408 + 4 * 99, 3.0 / 12.0);
        let p = Patch::read(&b).unwrap();
        assert!((p.params[44] - 80.0 / 95.0).abs() < 1e-6);
        assert!((p.params[99] - 3.0 / 15.0).abs() < 1e-6);
        let mut b = block(28_232, 0.1631);
        put_f32(&mut b, 13_408 + 4 * 44, 80.0 / 95.0);
        assert!((Patch::read(&b).unwrap().params[44] - 80.0 / 95.0).abs() < 1e-6);
    }

    #[test]
    fn a_parameter_newer_than_the_preset_is_its_init_value() {
        let mut b = block(28_232, 0.1561);
        put_f32(&mut b, 19_168 + 4 * (289 - 228), 0.9);
        let p = Patch::read(&b).unwrap();
        assert_eq!(p.params[289], params::PARAMS[289].1);
    }

    #[test]
    fn the_filter_s_key_tracking_is_read_where_its_version_keeps_it() {
        for (version, flags) in [(0.1511, 19_372), (0.1631, 19_544)] {
            let mut b = block(28_232, version);
            assert!(!Patch::read(&b).unwrap().filter_keytrack);
            put_f32(&mut b, flags + 36, 1.0);
            assert!(Patch::read(&b).unwrap().filter_keytrack, "at {version}");
        }
    }

    #[test]
    fn the_reverb_s_mode_is_read_where_its_version_keeps_it() {
        for (version, at) in [(0.1431, 19_396), (0.1511, 19_448), (0.1621, 19_616), (0.1631, 19_616)] {
            let mut b = block(28_232, version);
            assert!(!Patch::read(&b).unwrap().reverb_plate);
            put_f32(&mut b, at, 1.0);
            assert!(Patch::read(&b).unwrap().reverb_plate, "at {version}");
        }
    }

    #[test]
    fn velo_and_note_curves_are_read_where_they_are_not_straight() {
        let mut b = block(28_232, 0.1631);
        for at in [VELOCITY_CURVE, NOTE_CURVE] {
            for k in 0..128 {
                put_f32(&mut b, at + 4 * k, k.min(126) as f32 / 127.0);
            }
        }
        let p = Patch::read(&b).unwrap();
        assert_eq!((p.velocity_curve.clone(), p.note_curve.clone()), (None, None));
        // Preset A's: nothing to key 24, then a steep rise to key 47, then slowly to the top.
        for k in 0..128 {
            let v = if k <= 24 {
                0.0
            } else if k <= 47 {
                0.035 * (k - 24) as f32
            } else {
                0.805 + 0.0024 * (k - 47) as f32
            };
            put_f32(&mut b, NOTE_CURVE + 4 * k, v);
        }
        let p = Patch::read(&b).unwrap();
        assert_eq!(p.velocity_curve, None);
        let curve = p.note_curve.unwrap();
        assert_eq!((curve.len(), curve[24], curve[30]), (128, 0.0, 0.035 * 6.0));
    }

    #[test]
    fn a_mod_slot_reads_its_parts() {
        let mut b = block(28_232, 0.1631);
        let at = 40 * 2;
        put_f32(&mut b, at + 4, -0.5);
        put_f32(&mut b, at + 8, 0.75);
        put_u32(&mut b, at + 12, 1);
        put_u32(&mut b, at + 20, 24 | 25 << 16);
        put_u32(&mut b, at + 24, 45 << 16 | 47);
        put_u32(&mut b, at + 28, 1);
        put_u32(&mut b, at + 32, 0xff02_8080);
        let p = Patch::read(&b).unwrap();
        assert_eq!(
            p.mods,
            vec![ModSlot {
                slot: 2,
                source: 24,
                aux: 25,
                destination: 45,
                amount: -0.5,
                output: 0.75,
                bipolar: true,
                aux_mode: AuxMode::Inverted,
            }]
        );
    }

    #[test]
    fn an_lfo_has_one_point_more_than_its_segments() {
        let mut b = block(28_232, 0.1631);
        let o = 640 + 520;
        for (p, (x, y)) in [(0.0, 1.0), (0.5, 0.0), (1.0, 1.0)].iter().enumerate() {
            b[o + 2_080 + 8 * p..o + 2_088 + 8 * p].copy_from_slice(&f64::to_le_bytes(*x));
            b[o + 4_160 + 8 * p..o + 4_168 + 8 * p].copy_from_slice(&f64::to_le_bytes(*y));
            b[o + 8 * p..o + 8 + 8 * p].copy_from_slice(&f64::to_le_bytes(0.5));
        }
        b[640 + 6_240 + 1] = 2;
        b[640 + 6_240 + 36 + 1] = 1;
        let lfo = &Patch::read(&b).unwrap().lfos[1];
        assert_eq!(
            lfo.points.iter().map(|p| (p.x, p.value)).collect::<Vec<_>>(),
            vec![(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]
        );
        assert!(lfo.flags.retrigger);
    }
}
