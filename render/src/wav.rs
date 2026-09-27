//! Writing samples to a WAV file.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Writes two channels of 32-bit floating-point samples.
pub fn write(path: &Path, sample_rate: u32, left: &[f32], right: &[f32]) -> io::Result<()> {
    const FLOAT: u16 = 3;
    const CHANNELS: u16 = 2;
    const BYTES_PER_SAMPLE: u16 = 4;
    const BYTES_PER_FRAME: u16 = CHANNELS * BYTES_PER_SAMPLE;
    assert_eq!(left.len(), right.len(), "the two channels are of a length");
    let data = u32::try_from(left.len() * usize::from(BYTES_PER_FRAME))
        .map_err(|_| io::Error::other("too many samples for a WAV file"))?;

    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&FLOAT.to_le_bytes())?;
    file.write_all(&CHANNELS.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&(sample_rate * u32::from(BYTES_PER_FRAME)).to_le_bytes())?;
    file.write_all(&BYTES_PER_FRAME.to_le_bytes())?;
    file.write_all(&(BYTES_PER_SAMPLE * 8).to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data.to_le_bytes())?;
    for (left, right) in left.iter().zip(right) {
        file.write_all(&left.to_le_bytes())?;
        file.write_all(&right.to_le_bytes())?;
    }
    file.flush()
}
