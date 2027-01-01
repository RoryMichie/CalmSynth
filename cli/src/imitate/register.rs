//! The register: how a harmonic sound's harmonics change as it is played higher or lower, which
//! one recorded note cannot show, taken from real instruments that sound like it.
//!
//! The table is measured from the NSynth dataset's training notes (Engel et al. 2017, Google,
//! CC BY 4.0): for each of 944 instruments, at one velocity, each harmonic note's first 30
//! harmonics' levels between a quarter and one second in, in dB below the note's power, and how
//! far the instrument falls from then to between 1.5 and 3 seconds. A recording is given the
//! ten instruments whose note at its pitch is most like it, by the levels of its first 16
//! harmonics and its fall, and each harmonic changes, so many semitones away, by the middle of
//! the ten's changes there. Tried on NSynth's validation instruments, none of them in the
//! table, this came 5.0 dB from the real notes' harmonics a few semitones to two octaves up and
//! 5.5 dB down, where keeping a body's shape three quarters came 6.3 and 7.2 dB from them, and
//! keeping each harmonic's level 7.0 and 7.1 (work/imitate nsknn.py). Imitate gives it to
//! struck and plucked sounds only: on real held winds it came further from the notes.

use std::sync::OnceLock;

/// The harmonics the table has.
pub const HARMONICS: usize = 30;
/// The register's frames, every three semitones from three octaves below to three above.
pub const FRAMES: usize = 25;
/// The semitones between frames.
const STEP: i32 = 3;
/// The instruments a recording takes its register from.
const NEAREST: usize = 10;
/// The harmonics a recording is matched by.
const MATCHED: usize = 16;
/// The highest a measured harmonic is, in hertz: NSynth's notes are at 16 kHz.
const HIGHEST: f64 = 7800.0;

static DATA: &[u8] = include_bytes!("../../data/nsynth-register.bin");

struct Instrument {
    decay: f32,
    /// Each note's MIDI pitch and its harmonics' levels in dB below its power, NaN where none.
    notes: Vec<(u8, [f32; HARMONICS])>,
}

struct Table {
    instruments: Vec<Instrument>,
    /// For each MIDI pitch, the instruments with a note there and that note's index.
    at: Vec<Vec<(usize, usize)>>,
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut instruments = Vec::new();
        let mut at = vec![Vec::new(); 128];
        if DATA.get(..4) == Some(b"nsrg".as_slice()) && DATA.len() > 7 && usize::from(DATA[6]) == HARMONICS {
            let count = usize::from(u16::from_le_bytes([DATA[4], DATA[5]]));
            let mut p = 7;
            for i in 0..count {
                let Some(&[decay, notes]) = DATA.get(p..p + 2) else { break };
                p += 2;
                let mut list = Vec::with_capacity(usize::from(notes));
                for _ in 0..notes {
                    let Some(row) = DATA.get(p..p + 1 + HARMONICS) else { break };
                    let mut levels = [f32::NAN; HARMONICS];
                    for (level, &code) in levels.iter_mut().zip(&row[1..]) {
                        if code != 255 {
                            *level = -f32::from(code) / 2.0;
                        }
                    }
                    at[usize::from(row[0]).min(127)].push((i, list.len()));
                    list.push((row[0], levels));
                    p += 1 + HARMONICS;
                }
                instruments.push(Instrument { decay: f32::from(decay as i8), notes: list });
            }
        }
        Table { instruments, at }
    })
}

fn hertz_of(pitch: i32) -> f64 {
    440.0 * 2f64.powf((f64::from(pitch) - 69.0) / 12.0)
}

/// Levels in dB over the power of those known, NaN where unknown.
fn normalised(levels: &[f32; HARMONICS]) -> [f32; HARMONICS] {
    let power: f64 = levels.iter().filter(|l| l.is_finite()).map(|&l| 10f64.powf(f64::from(l) / 10.0)).sum();
    let minus = (10.0 * power.max(1e-20).log10()) as f32;
    levels.map(|l| l - minus)
}

/// What a note is matched by: its first harmonics' levels under its loudest, no deeper than
/// 50 dB, and its fall, each over ten.
fn likeness(levels: &[f32; HARMONICS], decay: f32) -> [f32; MATCHED + 1] {
    let n = normalised(levels);
    let top = n.iter().copied().filter(|l| l.is_finite()).fold(f32::NEG_INFINITY, f32::max);
    let mut out = [0.0; MATCHED + 1];
    for (o, &l) in out.iter_mut().zip(&n) {
        *o = if l.is_finite() { (l.max(top - 50.0) - top) / 10.0 } else { -5.0 };
    }
    out[MATCHED] = decay / 10.0;
    out
}

/// The register of a note at MIDI `pitch` with harmonics 1 to 30 at `levels` (dB, NaN where
/// not measured) that falls `decay` dB from its first second to its fourth: for each frame, each
/// harmonic's change in dB, its power kept. None where the table has nothing near.
pub fn register(levels: &[f64], decay: f64, pitch: f64) -> Option<Vec<[f32; HARMONICS]>> {
    let table = table();
    let p0 = (pitch.round() as i32).clamp(24, 96);
    let root = hertz_of(p0);
    let mut own = [f32::NAN; HARMONICS];
    for (k, o) in own.iter_mut().enumerate() {
        let level = levels.get(k).copied().unwrap_or(f64::NAN);
        if level.is_finite() && (k + 1) as f64 * root < HIGHEST {
            *o = level as f32;
        }
    }
    if own.iter().filter(|l| l.is_finite()).count() < 2 {
        return None;
    }
    let here = &table.at[p0 as usize];
    if here.is_empty() {
        return None;
    }
    let mine = likeness(&own, decay as f32);
    let mut order: Vec<(f32, usize, usize)> = here
        .iter()
        .map(|&(i, n)| {
            let instrument = &table.instruments[i];
            let theirs = likeness(&instrument.notes[n].1, instrument.decay);
            (mine.iter().zip(&theirs).map(|(a, b)| (a - b) * (a - b)).sum(), i, n)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let own_n = normalised(&own);
    let mut frames: Vec<Option<[f32; HARMONICS]>> = vec![None; FRAMES];
    let middle = FRAMES / 2;
    frames[middle] = Some([0.0; HARMONICS]);
    for (f, frame) in frames.iter_mut().enumerate() {
        let semitones = (f as i32 - middle as i32) * STEP;
        let p1 = p0 + semitones;
        if semitones == 0 || !(24..=96).contains(&p1) {
            continue;
        }
        let mut changes: Vec<[f32; HARMONICS]> = Vec::with_capacity(NEAREST);
        let mut known = [0usize; HARMONICS];
        for &(_, i, n) in &order {
            let notes = &table.instruments[i].notes;
            let Some(there) = notes.iter().find(|(p, _)| i32::from(*p) == p1) else { continue };
            let (a, b) = (&notes[n].1, &there.1);
            // Both normalised over the harmonics both have.
            let both = |l: &[f32; HARMONICS], o: &[f32; HARMONICS]| {
                let mut kept = *l;
                for (k, v) in kept.iter_mut().enumerate() {
                    if !o[k].is_finite() {
                        *v = f32::NAN;
                    }
                }
                normalised(&kept)
            };
            let (a, b) = (both(a, b), both(b, a));
            let mut change = [0.0; HARMONICS];
            for k in 0..HARMONICS {
                if a[k].is_finite() && b[k].is_finite() {
                    change[k] = b[k].max(-80.0) - a[k].max(-80.0);
                    known[k] += 1;
                }
            }
            changes.push(change);
            if changes.len() == NEAREST {
                break;
            }
        }
        if changes.is_empty() {
            continue;
        }
        let mut out = [0.0f32; HARMONICS];
        let mut last = 0.0;
        for k in 0..HARMONICS {
            // A harmonic none of them had there takes the one below's.
            if known[k] == 0 {
                out[k] = last;
                continue;
            }
            let mut column: Vec<f32> = changes.iter().map(|c| c[k]).collect();
            column.sort_by(f32::total_cmp);
            let m = column.len();
            let median = if m % 2 == 1 { column[m / 2] } else { 0.5 * (column[m / 2 - 1] + column[m / 2]) };
            out[k] = median.clamp(-40.0, 20.0);
            last = out[k];
        }
        // As loud as it was: the change takes nothing from the note's power.
        let (mut before, mut after) = (0.0f64, 0.0f64);
        for k in 0..HARMONICS {
            if own_n[k].is_finite() {
                before += 10f64.powf(f64::from(own_n[k]) / 10.0);
                after += 10f64.powf(f64::from(own_n[k] + out[k]) / 10.0);
            }
        }
        if before > 0.0 && after > 0.0 {
            let lift = (10.0 * (after / before).log10()) as f32;
            for o in &mut out {
                *o -= lift;
            }
        }
        *frame = Some(out);
    }
    // Keys past the table's reach hold the nearest frame toward the root.
    for f in (0..middle).rev() {
        if frames[f].is_none() {
            frames[f] = frames[f + 1];
        }
    }
    for f in middle + 1..FRAMES {
        if frames[f].is_none() {
            frames[f] = frames[f - 1];
        }
    }
    Some(frames.into_iter().map(|f| f.unwrap_or([0.0; HARMONICS])).collect())
}

/// A note's harmonics' levels for [`register`], from partials at `ratios` to the root with
/// levels through `hold` seconds, `levels[k][j]` partial k's amplitude at frame j: each
/// harmonic's power from a quarter to one second in, in dB, and how far the note falls from
/// then to between 1.5 and 3 seconds, or, where it ends before, as its fall goes on.
pub fn measured(ratios: &[f64], levels: &[Vec<f64>], hold: f64) -> (Vec<f64>, f64) {
    let mut out = vec![f64::NAN; HARMONICS];
    let frames = levels.first().map_or(0, Vec::len);
    if frames < 2 || hold <= 0.0 {
        return (out, 0.0);
    }
    let time = |j: usize| j as f64 * hold / (frames - 1) as f64;
    let (start, end) = if hold >= 1.0 { (0.25, 1.0) } else { (0.25 * hold, hold) };
    let steady: Vec<usize> = (0..frames).filter(|&j| (start..=end).contains(&time(j))).collect();
    let power_over =
        |row: &[f64], js: &[usize]| js.iter().map(|&j| row[j] * row[j]).sum::<f64>() / js.len().max(1) as f64;
    let mut total_steady = 0.0;
    let mut power = vec![0.0; HARMONICS];
    for (k, row) in levels.iter().enumerate() {
        let r = ratios.get(k).copied().unwrap_or(0.0);
        let n = r.round();
        if n < 1.0 || n > HARMONICS as f64 || (r - n).abs() > 0.2 {
            continue;
        }
        let p = power_over(row, &steady);
        power[n as usize - 1] += p;
        total_steady += p;
    }
    for (o, &p) in out.iter_mut().zip(&power) {
        if p > 0.0 {
            *o = 10.0 * p.log10();
        }
    }
    // The fall: from the steady part's middle to 2.25 s, measured where it is held that long,
    // and carried on at its slope where it is not.
    let all_power = |js: &[usize]| levels.iter().map(|row| power_over(row, js)).sum::<f64>();
    let late: Vec<usize> = (0..frames).filter(|&j| (1.5..=3.0).contains(&time(j))).collect();
    let decay = if hold >= 3.0 && !late.is_empty() {
        10.0 * (all_power(&steady) / all_power(&late).max(1e-30)).log10()
    } else {
        let tail: Vec<usize> = (0..frames).filter(|&j| time(j) >= 0.8 * hold).collect();
        let from = 0.5 * (start + end);
        let to = 0.9 * hold;
        if to > from + 0.05 && !tail.is_empty() {
            let fall = 10.0 * (all_power(&steady) / all_power(&tail).max(1e-30)).log10();
            fall / (to - from) * (2.25 - from)
        } else {
            0.0
        }
    };
    let _ = total_steady;
    (out, decay.clamp(-60.0, 120.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_read_whole() {
        let t = table();
        assert_eq!(t.instruments.len(), 944);
        assert!(t.at[60].len() > 500);
    }

    #[test]
    fn a_saw_s_register_is_flat_at_its_root_and_keeps_its_power() {
        let levels: Vec<f64> = (1..=HARMONICS).map(|k| -20.0 * (k as f64).log10()).collect();
        let frames = register(&levels, 3.0, 48.0).expect("a register");
        assert_eq!(frames.len(), FRAMES);
        assert!(frames[FRAMES / 2].iter().all(|&c| c == 0.0));
        let up = &frames[FRAMES / 2 + 4];
        let before: f64 = levels.iter().map(|l| 10f64.powf(l / 10.0)).sum();
        let after: f64 = levels.iter().zip(up).map(|(l, &c)| 10f64.powf((l + f64::from(c)) / 10.0)).sum();
        assert!((10.0 * (after / before).log10()).abs() < 0.5, "power moved {before} -> {after}");
    }
}
