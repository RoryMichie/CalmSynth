//! A Serum preset read into what it means: its parameters in the current Serum's numbering and
//! scale, its mod slots, its LFOs' shapes, and its tables, as reference/serum-preset.md says.

use crate::params;

/// What a preset holds, as the Serum that reads it now would have it.
pub struct Patch {
    /// The version of Serum that saved it, over ten (0.1631 for Serum 1.363).
    pub version: f32,
    pub name: String,
    pub author: String,
    pub description: String,
    pub macro_names: [String; 4],
    /// Every host parameter, normalised 0 to 1, rescaled to the current lists.
    pub params: Vec<f32>,
    /// The mod slots in use, in order.
    pub mods: Vec<ModSlot>,
    pub lfos: Vec<Lfo>,
    /// The tables of Osc A, Osc B, and the noise, by path under Serum Presets\Tables or Noises;
    /// empty where the preset carries its own.
    pub tables: [String; 3],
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

/// The sources, in the current numbering (reference/serum-preset.md, section 2.2).
pub const SOURCES: [&str; 34] = [
    "none", "Mod Wheel", "Env 1", "Env 2", "Env 3", "LFO 1", "LFO 2", "LFO 3", "LFO 4", "LFO 5",
    "LFO 6", "LFO 7", "LFO 8", "Velo", "Note#", "Aftertouch", "Poly Aftertch", "Chaos1", "Chaos2",
    "(unnamed 19)", "NoteOn Rand1", "NoteOn Rand2", "NoteOn Alt.", "NoteOn Alt.2", "Macro 1",
    "Macro 2", "Macro 3", "Macro 4", "Pitch Bend", "MPE X (Pan)", "MPE Y (Timbre)",
    "MPE Z (Press.)", "Rel. Velo", "Fixed",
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
    /// Starts again at each note, where false runs on the host's clock.
    pub retrigger: bool,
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
        44 | 142 => Some(if version < 0.142 { 88.0 } else if version < 0.155 { 89.0 } else { 95.0 }),
        99 => Some(if version < 0.155 { 12.0 } else if version < 0.157 { 13.0 } else { 15.0 }),
        _ => None,
    }
}

/// The current span of those lists.
fn current_span(i: usize) -> f32 {
    if i == 99 { 15.0 } else { 95.0 }
}

/// Renumbers an older preset's source to the current numbering (section 2.3).
fn renumber(source: u32, block: usize) -> u16 {
    let s = source as u16;
    if block > OLDEST {
        if block >= 28_232 {
            return s;
        }
        // 21,524 to 21,808 bytes: no LFO 5 to 8.
        return match s {
            0..=8 => s,
            9..=24 => s + 4,
            _ => 33,
        };
    }
    match s {
        0..=8 => s,
        9..=11 => s + 4,
        12..=16 => s + 5,
        17..=20 => s + 7,
        21 => 28,
        _ => 33,
    }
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
            // 0x80, 0x80 or 0xff, the slot's number, 0xff.
            if tag >> 24 != 0xff || tag & 0xff != 0x80 || (tag >> 16) & 0xff != slot as u32 {
                continue;
            }
            let source = renumber(word(5) & 0xffff, state.len());
            let destination = (word(6) >> 16) as u16;
            if source == 0 || source > 33 || destination as usize >= params::COUNT {
                continue;
            }
            mods.push(ModSlot {
                slot,
                source,
                aux: renumber(word(5) >> 16, state.len()),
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
        let mut lfos = Vec::new();
        for n in 0..8 {
            let group = if n < 4 { 640 } else { 7_024 };
            let k = n % 4;
            let trailer = group + 6_240;
            let mut count = state[trailer + k] as usize;
            if !(2..=64).contains(&count) {
                count = 2;
            }
            let points = (0..=count)
                .map(|p| Point {
                    curve: f64_at(state, group + 520 * k + 8 * p),
                    x: f64_at(state, group + 2_080 + 520 * k + 8 * p),
                    value: 1.0 - f64_at(state, group + 4_160 + 520 * k + 8 * p),
                })
                .collect();
            lfos.push(Lfo { points, retrigger: state[trailer + 36 + k] != 0 });
        }
        Ok(Patch {
            version,
            name: text_at(state, 18_802, 46),
            author: text_at(state, 18_848, 48),
            description: text_at(state, 18_896, 136),
            macro_names: std::array::from_fn(|m| text_at(state, 19_040 + 32 * m, 32)),
            params: values,
            mods,
            lfos,
            tables: [text_at(state, 15_368, 512), text_at(state, 15_880, 512), text_at(state, 16_392, 512)],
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
        // The oldest blocks' macros 17 to 20 are 24 to 27 now; the middle blocks' 20 to 23 are.
        assert_eq!(renumber(17, 20_704), 24);
        assert_eq!(renumber(9, 20_704), 13);
        assert_eq!(renumber(12, 20_704), 17);
        assert_eq!(renumber(21, 20_704), 28);
        assert_eq!(renumber(20, 21_528), 24);
        assert_eq!(renumber(12, 21_528), 16);
        assert_eq!(renumber(19, 28_232), 19);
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
        assert_eq!(lfo.points.iter().map(|p| (p.x, p.value)).collect::<Vec<_>>(), vec![(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)]);
        assert!(lfo.retrigger);
    }
}
