//! A table written as a WAV file other synthesizers read: one channel of 32-bit floats, frame
//! after frame, each [`FRAME`] samples, with the `clm ` chunk Serum writes to say so.

use calmsynth_dsp::wavetable::FRAME;

use crate::Table;

/// The rate the file says it is at. A wavetable has none of its own; this is what Serum writes.
const RATE: u32 = 44_100;

/// The bytes of the file.
pub fn to_wav(table: &Table) -> Vec<u8> {
    let clm = format!("<!>{FRAME} 10000000 wavetable (calmsynth)");
    let mut clm = clm.into_bytes();
    if clm.len() % 2 == 1 {
        clm.push(b' ');
    }
    let data = table.frames() * FRAME * 4;
    let mut bytes = Vec::with_capacity(12 + 24 + 8 + clm.len() + 8 + data);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&((4 + 24 + 8 + clm.len() + 8 + data) as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    // Floats, one channel, the rate, bytes a second, bytes a sample of every channel, bits.
    bytes.extend_from_slice(&3u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(b"clm ");
    bytes.extend_from_slice(&(clm.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&clm);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data as u32).to_le_bytes());
    for frame in 0..table.frames() {
        for sample in table.samples(frame) {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use calmsynth_dsp::wavetable::Wavetable;

    use super::*;
    use crate::formula::{About, Formula};

    #[test]
    fn a_table_written_reads_back_as_it_was() {
        let mut table = Table::silent(1);
        let amplitude = Formula::parse("if(h <= 12, frame / (4 * h), 0)", About::Harmonics).unwrap();
        let phase = Formula::parse("h / 16", About::Harmonics).unwrap();
        table.harmonic_formula(0, 2, &amplitude, Some(&phase)).unwrap();
        let read = Table::from_wavetable(&Wavetable::from_file_bytes(&to_wav(&table), None).unwrap());
        assert_eq!(read.frames(), 3);
        for frame in 0..3 {
            for harmonic in 1..=16 {
                let (a, p) = table.harmonic(frame, harmonic);
                let (b, q) = read.harmonic(frame, harmonic);
                assert!((a - b).abs() < 1e-5, "frame {frame} harmonic {harmonic}: {a} and {b}");
                assert!(a < 1e-6 || (p - q).abs() < 1e-4);
            }
        }
    }
}
