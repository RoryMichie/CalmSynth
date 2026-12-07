//! Reading wavetables from the files other synthesizers keep them in: WAV files as Serum and
//! Surge write them, and Surge's own .wt files.
//!
//! What is read follows Surge XT's reader (src/common/WAVFileSupport.cpp and
//! SurgeStorage::load_wt_wt, read 29 September 2026), which reads Serum's files too. Only bytes
//! are read here; opening files is for whoever calls.
//!
//! # WAV
//!
//! A frame's length is taken from the file's metadata, in the order Surge takes it:
//!
//! * a `clm ` chunk, as Serum writes it, text beginning `<!>` and the frame's length, as in
//!   `<!>2048 10000000 wavetable (www.xferrecords.com)`;
//! * `cue ` points at regular spacing, the spacing;
//! * a `srge` or `srgo` chunk, as Surge writes it, a version and the length, each 32 bits;
//! * a `smpl` chunk's first loop, its length, or 2048 where it has none;
//!
//! and a `uhWT` chunk, as u-he's Hive writes it, stands for 2048 as a `clm ` does. With none of
//! them, the length is what the caller says or, if it says nothing, 2048 wherever the file is a
//! whole number of those, as Serum takes a plain WAV. The length must be a power of two from 2
//! to 4096.
//!
//! A file that cannot be cut so, the length found being no such power of two or more than the
//! file holds, is read as a single cycle, one frame: its `smpl` chunk's first loop where it has
//! one, and all of it where it has none. So the single cycles of the Adventure Kid collection
//! read, 600 samples under a loop, and a plain WAV of 337. A cycle may be of any length from 2
//! to 65536 samples ([`LONGEST_CYCLE`]); it has no pitch, so the file's rate is not read. Samples may be 16, 24, or 32-bit whole numbers, or 32 or 64-bit floats, in any number
//! of channels, of which the first is read, as Surge does; Surge itself reads only 16-bit whole
//! numbers and 32-bit floats.
//!
//! # .wt
//!
//! Twelve bytes, `vawt`, the samples to a frame in 32 bits, the frames in 16, and flags in 16,
//! all little-endian, and then the frames, as 16-bit whole numbers where flag 4 is set and as
//! 32-bit floats where it is not. Surge scales its 16-bit samples by 1/16384, not 1/32768, unless
//! flag 8 is set too. Flag 1 marks a sample to be played as one, not a wavetable, which is not
//! read. A file shorter than its header says is taken as silence for the rest, as Surge takes it.

use std::fmt;

use crate::fft::{Complex, forward_real};
use crate::wavetable::{BINS, FRAME, Wavetable};

/// The most frames a wavetable read from a file may have.
pub const MOST_FRAMES: usize = 1024;

/// The most samples a file read as a single cycle may have.
pub const LONGEST_CYCLE: usize = 65536;

/// Why a file could not be read as a wavetable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// It is not a WAV or .wt file at all.
    NotAWavetable,
    /// It ends in the middle of something it says is there.
    Truncated,
    /// Its samples are in a format not read here, with the WAV format code and bits a sample.
    UnreadableFormat { format: u16, bits: u16 },
    /// It has no samples.
    Empty,
    /// Its frames are of a length that is not a power of two from 2 to 4096, and it is too long
    /// or too short to be a single cycle.
    FrameLength(usize),
    /// It has more frames than [`MOST_FRAMES`].
    TooManyFrames(usize),
    /// It is a sample to be played as one, which Surge marks in its .wt files.
    OneShot,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAWavetable => write!(f, "this is not a WAV or .wt file"),
            Self::Truncated => write!(f, "the file ends sooner than it says it does"),
            Self::UnreadableFormat { format, bits } => {
                write!(f, "its samples are {bits}-bit, in WAV format {format}, which is not read")
            }
            Self::Empty => write!(f, "the file has no samples"),
            Self::FrameLength(length) => {
                write!(
                    f,
                    "its frames are {length} samples, where a power of two from 2 to 4096 is wanted, \
                     or a single cycle of 2 to {LONGEST_CYCLE}"
                )
            }
            Self::TooManyFrames(frames) => {
                write!(f, "it has {frames} frames, more than {MOST_FRAMES}")
            }
            Self::OneShot => write!(f, "it is a sample to be played once, not a wavetable"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Little-endian reading of bytes, bounds checked.
struct Bytes<'a> {
    bytes: &'a [u8],
}

impl Bytes<'_> {
    fn take<const N: usize>(&self, at: usize) -> Result<[u8; N], LoadError> {
        self.bytes.get(at..at + N).and_then(|slice| slice.try_into().ok()).ok_or(LoadError::Truncated)
    }

    fn u16(&self, at: usize) -> Result<u16, LoadError> {
        self.take(at).map(u16::from_le_bytes)
    }

    fn u32(&self, at: usize) -> Result<u32, LoadError> {
        self.take(at).map(u32::from_le_bytes)
    }
}

impl Wavetable {
    /// Reads a wavetable from the bytes of a WAV or .wt file, whichever they are. See the
    /// module's documentation for `frame_if_absent`.
    pub fn from_file_bytes(bytes: &[u8], frame_if_absent: Option<usize>) -> Result<Self, LoadError> {
        match bytes.get(..4) {
            Some(b"RIFF") => Self::from_wav(bytes, frame_if_absent),
            Some(b"vawt") => Self::from_wt(bytes),
            _ => Err(LoadError::NotAWavetable),
        }
    }

    /// Reads a wavetable from the bytes of a WAV file.
    pub fn from_wav(bytes: &[u8], frame_if_absent: Option<usize>) -> Result<Self, LoadError> {
        let read = Bytes { bytes };
        if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err(LoadError::NotAWavetable);
        }
        let mut format = None;
        let mut data = None;
        let (mut clm, mut cue, mut srge, mut smpl) = (None, None, None, None);
        let mut looped = None;
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let id: [u8; 4] = read.take(at)?;
            let size = read.u32(at + 4)? as usize;
            let body = at + 8;
            // A chunk that says it runs past the file is taken as far as the file goes, as many
            // writers get the size of the last chunk wrong.
            let end = (body + size).min(bytes.len());
            let chunk = &bytes[body..end];
            match &id {
                b"fmt " => {
                    let chunk = Bytes { bytes: chunk };
                    let mut code = chunk.u16(0)?;
                    let channels = chunk.u16(2)?;
                    let bits = chunk.u16(14)?;
                    if code == 0xFFFE {
                        // WAVE_FORMAT_EXTENSIBLE: the format is the first two bytes of its GUID.
                        code = chunk.u16(24)?;
                    }
                    format = Some((code, channels.max(1), bits));
                }
                b"data" => data = Some(chunk),
                b"clm " => {
                    let text = chunk.get(3..).unwrap_or(&[]);
                    let digits: Vec<u8> = text.iter().copied().take_while(u8::is_ascii_digit).collect();
                    clm = std::str::from_utf8(&digits).ok().and_then(|digits| digits.parse().ok());
                }
                b"uhWT" => clm = Some(2048),
                b"srge" | b"srgo" => {
                    if chunk.len() >= 8 {
                        srge = Some(Bytes { bytes: chunk }.u32(4)? as usize);
                    }
                }
                b"cue " => cue = regular_cues(chunk),
                b"smpl" => {
                    smpl = loop_length(chunk);
                    looped = first_loop(chunk);
                }
                _ => {}
            }
            // Chunks are padded to an even length.
            at = body + size + (size & 1);
        }
        let (code, channels, bits) = format.ok_or(LoadError::NotAWavetable)?;
        let data = data.ok_or(LoadError::Empty)?;
        let samples = decode(data, code, channels, bits)?;
        if samples.is_empty() {
            return Err(LoadError::Empty);
        }
        let length = clm.or(cue).or(srge).or(smpl).or(frame_if_absent).unwrap_or(FRAME);
        if check_length(length).is_ok() && samples.len() >= length {
            return Self::from_run(&samples, length);
        }
        // Not frames, so a single cycle: the loop where there is one inside the file.
        let cycle = match looped {
            Some((start, end)) if end <= samples.len() => &samples[start..end],
            _ => &samples[..],
        };
        Self::from_cycle(cycle)
    }

    /// A wavetable of one frame from one cycle of a wave, of any length from 2 to
    /// [`LONGEST_CYCLE`] samples. The cycle is brought to [`FRAME`] through its spectrum, as
    /// [`Self::from_run`] brings a frame, which is the wave through its samples that has no
    /// harmonics above half their number; of a longer cycle than [`FRAME`], the harmonics above
    /// [`FRAME`]'s half are left out. The table keeps no source length, the cycle's not being a
    /// power of two.
    pub fn from_cycle(cycle: &[f32]) -> Result<Self, LoadError> {
        let length = cycle.len();
        if !(2..=LONGEST_CYCLE).contains(&length) {
            return Err(if length == 0 { LoadError::Empty } else { LoadError::FrameLength(length) });
        }
        // The turns of a circle of `length` steps; harmonic h at sample j is turn h j mod length.
        let turns: Vec<(f64, f64)> = (0..length)
            .map(|step| {
                let angle = std::f64::consts::TAU * step as f64 / length as f64;
                (libm::cos(angle), libm::sin(angle))
            })
            .collect();
        let scale = FRAME as f64 / length as f64;
        let top = (length / 2).min(BINS - 1);
        let mut ours = vec![Complex::ZERO; BINS];
        for (harmonic, bin) in ours.iter_mut().enumerate().take(top + 1) {
            let (mut re, mut im, mut turn) = (0.0f64, 0.0f64, 0usize);
            for &sample in cycle {
                let (cos, sin) = turns[turn];
                re += f64::from(sample) * cos;
                im -= f64::from(sample) * sin;
                turn += harmonic;
                if turn >= length {
                    turn -= length;
                }
            }
            // A harmonic at half of either length has only its cosine, counted once, where
            // every other is counted twice: half as much from the cycle's own half, and twice
            // as much into ours.
            let cycles_half = 2 * harmonic == length;
            let our_half = harmonic == BINS - 1;
            *bin = match (cycles_half, our_half) {
                (true, false) => Complex::new((re * scale / 2.0) as f32, 0.0),
                (false, true) => Complex::new((re * scale * 2.0) as f32, 0.0),
                _ => Complex::new((re * scale) as f32, (im * scale) as f32),
            };
        }
        Ok(Self::from_spectra(&[ours]))
    }

    /// Reads a wavetable from the bytes of a Surge .wt file.
    pub fn from_wt(bytes: &[u8]) -> Result<Self, LoadError> {
        let read = Bytes { bytes };
        if bytes.get(..4) != Some(b"vawt") {
            return Err(LoadError::NotAWavetable);
        }
        let length = read.u32(4)? as usize;
        let frames = read.u16(8)? as usize;
        let flags = read.u16(10)?;
        if flags & 1 != 0 {
            return Err(LoadError::OneShot);
        }
        check_length(length)?;
        if frames == 0 {
            return Err(LoadError::Empty);
        }
        if frames > MOST_FRAMES {
            return Err(LoadError::TooManyFrames(frames));
        }
        let count = length * frames;
        let body = &bytes[12..];
        let samples: Vec<f32> = if flags & 4 != 0 {
            let scale = if flags & 8 != 0 { 1.0 / 32768.0 } else { 1.0 / 16384.0 };
            (0..count)
                .map(|n| {
                    body.get(2 * n..2 * n + 2).map_or(0.0, |s| f32::from(i16::from_le_bytes([s[0], s[1]])) * scale)
                })
                .collect()
        } else {
            (0..count)
                .map(|n| {
                    body.get(4 * n..4 * n + 4).map_or(0.0, |s| {
                        let value = f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
                        if value.is_finite() { value } else { 0.0 }
                    })
                })
                .collect()
        };
        Self::from_run(&samples, length)
    }

    /// A wavetable from a run of samples cut into frames of `length`, which must be a power of
    /// two from 2 to 4096; samples after the last whole frame are left out. A frame of another
    /// length than [`FRAME`] is brought to it through its spectrum, which for one cycle of a wave
    /// is exact: a shorter frame has no harmonics above its own half, and of a longer one the
    /// harmonics above [`FRAME`]'s half are left out.
    pub fn from_run(samples: &[f32], length: usize) -> Result<Self, LoadError> {
        check_length(length)?;
        let frames = samples.len() / length;
        if frames == 0 {
            return Err(LoadError::Empty);
        }
        if frames > MOST_FRAMES {
            return Err(LoadError::TooManyFrames(frames));
        }
        let spectra: Vec<Vec<Complex>> = samples
            .chunks_exact(length)
            .map(|frame| {
                let spectrum = forward_real(frame);
                let mut ours = vec![Complex::ZERO; BINS];
                // Our frames' spectra are those of 2048 samples: a harmonic of amplitude a is
                // 1024 a, where in a frame of n it is n a / 2.
                let scale = FRAME as f32 / length as f32;
                let top = (length / 2).min(BINS - 1);
                for (harmonic, bin) in spectrum.iter().enumerate().take(top + 1) {
                    ours[harmonic] = if harmonic == length / 2 && length < FRAME {
                        // A shorter frame's own half-way bin is a cosine counted once, not
                        // twice: n a, not n a / 2.
                        Complex::new(bin.re * scale / 2.0, 0.0)
                    } else {
                        bin.scale(scale)
                    };
                }
                ours
            })
            .collect();
        Ok(Self::from_spectra(&spectra).with_source_frame(length))
    }
}

fn check_length(length: usize) -> Result<(), LoadError> {
    if length.is_power_of_two() && (2..=4096).contains(&length) { Ok(()) } else { Err(LoadError::FrameLength(length)) }
}

/// The spacing of a `cue ` chunk's points, where they are evenly spaced. Each point is 24 bytes,
/// the last four its place in samples.
fn regular_cues(chunk: &[u8]) -> Option<usize> {
    let read = Bytes { bytes: chunk };
    let declared = read.u32(0).ok()? as usize;
    let count = declared.min(chunk.len().saturating_sub(4) / 24);
    let starts: Vec<u32> = (0..count).filter_map(|n| read.u32(4 + 24 * n + 20).ok()).collect();
    let spacing = starts.get(1)?.checked_sub(starts[0])?;
    starts.windows(2).all(|pair| pair[1].checked_sub(pair[0]) == Some(spacing)).then_some(spacing as usize)
}

/// The length of a `smpl` chunk's first loop: 36 bytes of header, the loop count at byte 28, and
/// each loop 24 bytes, its start and end at bytes 8 and 12. With no loops, 2048, as Surge takes
/// it.
fn loop_length(chunk: &[u8]) -> Option<usize> {
    let read = Bytes { bytes: chunk };
    let loops = read.u32(28).ok()?;
    if loops == 0 {
        return Some(2048);
    }
    let start = read.u32(36 + 8).ok()?;
    let end = read.u32(36 + 12).ok()?;
    let length = end.checked_sub(start)? as usize + 1;
    Some(if length == 1 { 2048 } else { length })
}

/// A `smpl` chunk's first loop, from its first sample to the sample after its last, where it has
/// one that is not empty.
fn first_loop(chunk: &[u8]) -> Option<(usize, usize)> {
    let read = Bytes { bytes: chunk };
    if read.u32(28).ok()? == 0 {
        return None;
    }
    let start = read.u32(36 + 8).ok()? as usize;
    let end = read.u32(36 + 12).ok()? as usize + 1;
    (start + 1 < end).then_some((start, end))
}

/// The first channel of a WAV's samples, as floats.
fn decode(data: &[u8], code: u16, channels: u16, bits: u16) -> Result<Vec<f32>, LoadError> {
    decode_channel(data, code, channels, bits, 0)
}

/// A sample read from a WAV file, to be played as one: its first two channels, its rate, and
/// what its `smpl` chunk says of it.
#[derive(Clone, Debug, PartialEq)]
pub struct WavSample {
    /// One channel or two, of the same length.
    pub channels: Vec<Vec<f32>>,
    /// Frames a second.
    pub rate: f64,
    /// The key it sounds at when played as it is, as MIDI numbers keys.
    pub root: Option<u8>,
    /// Its first loop, from its first frame to the frame after its last.
    pub looped: Option<(usize, usize)>,
}

/// Reads a sample from the bytes of a WAV file, in any of the formats a wavetable may be in.
/// Channels after the second are left out. A `smpl` chunk gives the root, its MIDI unity note at
/// byte 12, and the loop, its first loop's start and end at bytes 44 and 48, the end inclusive.
pub fn read_wav_sample(bytes: &[u8]) -> Result<WavSample, LoadError> {
    let read = Bytes { bytes };
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(LoadError::NotAWavetable);
    }
    let (mut format, mut data, mut smpl) = (None, None, None);
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let id: [u8; 4] = read.take(at)?;
        let size = read.u32(at + 4)? as usize;
        let body = at + 8;
        let chunk = &bytes[body..(body + size).min(bytes.len())];
        match &id {
            b"fmt " => {
                let chunk = Bytes { bytes: chunk };
                let mut code = chunk.u16(0)?;
                let channels = chunk.u16(2)?;
                let rate = chunk.u32(4)?;
                let bits = chunk.u16(14)?;
                if code == 0xFFFE {
                    code = chunk.u16(24)?;
                }
                format = Some((code, channels.max(1), rate, bits));
            }
            b"data" => data = Some(chunk),
            b"smpl" => smpl = Some(chunk),
            _ => {}
        }
        at = body + size + (size & 1);
    }
    let (code, channels, rate, bits) = format.ok_or(LoadError::NotAWavetable)?;
    let data = data.ok_or(LoadError::Empty)?;
    let read_channels = (0..channels.min(2))
        .map(|channel| decode_channel(data, code, channels, bits, channel))
        .collect::<Result<Vec<_>, _>>()?;
    let frames = read_channels[0].len();
    if frames == 0 || rate == 0 {
        return Err(LoadError::Empty);
    }
    let smpl = smpl.map(|chunk| Bytes { bytes: chunk });
    let root = smpl
        .as_ref()
        .and_then(|chunk| chunk.u32(12).ok())
        .and_then(|key| u8::try_from(key).ok())
        .filter(|&key| key < 128);
    let looped = smpl.as_ref().and_then(|chunk| {
        let loops = chunk.u32(28).ok()?;
        if loops == 0 {
            return None;
        }
        let start = chunk.u32(36 + 8).ok()? as usize;
        let end = chunk.u32(36 + 12).ok()? as usize + 1;
        (start < end && end <= frames).then_some((start, end))
    });
    Ok(WavSample { channels: read_channels, rate: f64::from(rate), root, looped })
}

/// One channel of a WAV's samples, as floats.
fn decode_channel(data: &[u8], code: u16, channels: u16, bits: u16, channel: u16) -> Result<Vec<f32>, LoadError> {
    let width = usize::from(bits / 8);
    let stride = width * usize::from(channels);
    let unreadable = || LoadError::UnreadableFormat { format: code, bits };
    if width == 0 || bits % 8 != 0 {
        return Err(unreadable());
    }
    let skip = width * usize::from(channel);
    let frames = data.chunks_exact(stride).map(|frame| &frame[skip..skip + width]);
    let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
    Ok(match (code, bits) {
        (1, 16) => frames.map(|s| f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0).collect(),
        (1, 24) => frames.map(|s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_608.0).collect(),
        (1, 32) => frames.map(|s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0).collect(),
        (3, 32) => frames.map(|s| finite(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))).collect(),
        (3, 64) => frames
            .map(|s| {
                let bytes: [u8; 8] = s.try_into().expect("eight bytes");
                finite(f64::from_le_bytes(bytes) as f32)
            })
            .collect(),
        _ => return Err(unreadable()),
    })
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::fft::RealInverse;
    use crate::oscillator::phase_of_cycles;
    use crate::wavetable::{FRAME_BITS, MOST_HARMONICS, Wave};

    /// A WAV file of 32-bit floats or 16-bit whole numbers, one channel, with the chunks given
    /// before its data.
    fn wav(samples: &[f32], float: bool, chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WAVE".to_vec();
        let (code, bits): (u16, u16) = if float { (3, 32) } else { (1, 16) };
        let mut fmt = Vec::new();
        fmt.extend(code.to_le_bytes());
        fmt.extend(1u16.to_le_bytes());
        fmt.extend(48_000u32.to_le_bytes());
        fmt.extend((48_000 * u32::from(bits / 8)).to_le_bytes());
        fmt.extend((bits / 8).to_le_bytes());
        fmt.extend(bits.to_le_bytes());
        let mut put = |id: &[u8; 4], chunk: &[u8]| {
            body.extend(id);
            body.extend((chunk.len() as u32).to_le_bytes());
            body.extend(chunk);
            if chunk.len() % 2 == 1 {
                body.push(0);
            }
        };
        put(b"fmt ", &fmt);
        for (id, chunk) in chunks {
            put(id, chunk);
        }
        let data: Vec<u8> = if float {
            samples.iter().flat_map(|x| x.to_le_bytes()).collect()
        } else {
            samples.iter().flat_map(|x| ((x * 32767.0).round() as i16).to_le_bytes()).collect()
        };
        put(b"data", &data);
        let mut file = b"RIFF".to_vec();
        file.extend((body.len() as u32).to_le_bytes());
        file.extend(body);
        file
    }

    /// A `smpl` chunk with a root key and one loop, its end inclusive.
    fn smpl(root: u32, start: u32, end: u32) -> Vec<u8> {
        let mut chunk = vec![0u8; 36 + 24];
        chunk[12..16].copy_from_slice(&root.to_le_bytes());
        chunk[28..32].copy_from_slice(&1u32.to_le_bytes());
        chunk[44..48].copy_from_slice(&start.to_le_bytes());
        chunk[48..52].copy_from_slice(&end.to_le_bytes());
        chunk
    }

    #[test]
    fn a_sample_is_read_with_its_rate_root_and_loop() {
        let samples: Vec<f32> = (0..1000).map(|n| n as f32 / 1000.0).collect();
        let file = wav(&samples, true, &[(b"smpl", smpl(60, 100, 899))]);
        let read = read_wav_sample(&file).unwrap();
        assert_eq!(read.channels, vec![samples]);
        assert_eq!(read.rate, 48_000.0);
        assert_eq!(read.root, Some(60));
        assert_eq!(read.looped, Some((100, 900)));
    }

    #[test]
    fn a_sample_without_a_smpl_chunk_has_no_root_or_loop() {
        let file = wav(&[0.5; 10], false, &[]);
        let read = read_wav_sample(&file).unwrap();
        assert_eq!(read.root, None);
        assert_eq!(read.looped, None);
        assert!((read.channels[0][3] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_sample_keeps_two_channels_of_more() {
        // Three channels of 16 bits, each frame 1/4, -1/4, and 1/2.
        let mut fmt = Vec::new();
        fmt.extend(1u16.to_le_bytes());
        fmt.extend(3u16.to_le_bytes());
        fmt.extend(44_100u32.to_le_bytes());
        fmt.extend((44_100 * 6u32).to_le_bytes());
        fmt.extend(6u16.to_le_bytes());
        fmt.extend(16u16.to_le_bytes());
        let frame: Vec<u8> = [8192i16, -8192, 16384].iter().flat_map(|s| s.to_le_bytes()).collect();
        let data = frame.repeat(4);
        let mut body = b"WAVE".to_vec();
        for (id, chunk) in [(b"fmt ", fmt), (b"data", data)] {
            body.extend(id);
            body.extend((chunk.len() as u32).to_le_bytes());
            body.extend(chunk);
        }
        let mut file = b"RIFF".to_vec();
        file.extend((body.len() as u32).to_le_bytes());
        file.extend(body);
        let read = read_wav_sample(&file).unwrap();
        assert_eq!(read.rate, 44_100.0);
        assert_eq!(read.channels, vec![vec![0.25; 4], vec![-0.25; 4]]);
    }

    /// Frames of so many samples, frame f a sine at harmonic f + 1 of amplitude a half.
    fn sines(frames: usize, length: usize) -> Vec<f32> {
        (0..frames * length)
            .map(|n| {
                let (frame, t) = (n / length, (n % length) as f64 / length as f64);
                (0.5 * libm::sin(TAU * (frame + 1) as f64 * t)) as f32
            })
            .collect()
    }

    /// What a table plays at `position` and a share `u` of the cycle.
    fn played(table: &Wavetable, position: f32, u: f64) -> f32 {
        let mut spectrum = vec![Complex::ZERO; BINS];
        table.spectrum_at(position, MOST_HARMONICS, &mut spectrum);
        let mut wave = Wave::new();
        let mut scratch = vec![0.0; Wave::SCRATCH];
        wave.build(&spectrum, &RealInverse::new(FRAME_BITS), &mut scratch);
        wave.read(phase_of_cycles(u))
    }

    fn check_sines(table: &Wavetable, frames: usize, tolerance: f32) {
        assert_eq!(table.frames(), frames);
        for frame in 0..frames {
            let position = frame as f32 / (frames - 1).max(1) as f32;
            for n in 0..40 {
                let u = n as f64 / 40.0 + 0.003;
                let expected = (0.5 * libm::sin(TAU * (frame + 1) as f64 * u)) as f32;
                let got = played(table, position, u);
                assert!((got - expected).abs() < tolerance, "frame {frame} at {u}: {got} and {expected}");
            }
        }
    }

    #[test]
    fn a_plain_wav_is_frames_of_2048() {
        let file = wav(&sines(3, 2048), true, &[]);
        let table = Wavetable::from_file_bytes(&file, None).unwrap();
        check_sines(&table, 3, 1e-5);
    }

    #[test]
    fn a_serum_clm_chunk_gives_the_frame_length() {
        // Serum's chunk says 2048 whatever; here it says 256, as others' may.
        let clm = b"<!>256 10000000 wavetable (www.xferrecords.com)".to_vec();
        let file = wav(&sines(4, 256), true, &[(b"clm ", clm)]);
        let table = Wavetable::from_wav(&file, None).unwrap();
        check_sines(&table, 4, 1e-5);
    }

    #[test]
    fn a_surge_srge_chunk_gives_the_frame_length() {
        let mut srge = 1u32.to_le_bytes().to_vec();
        srge.extend(512u32.to_le_bytes());
        let file = wav(&sines(2, 512), false, &[(b"srge", srge)]);
        let table = Wavetable::from_wav(&file, None).unwrap();
        check_sines(&table, 2, 1e-4);
    }

    #[test]
    fn evenly_spaced_cues_give_the_frame_length() {
        let mut cue = 3u32.to_le_bytes().to_vec();
        for n in 0..3u32 {
            let mut point = [0u8; 24];
            point[20..24].copy_from_slice(&(n * 1024).to_le_bytes());
            cue.extend(point);
        }
        let file = wav(&sines(3, 1024), true, &[(b"cue ", cue)]);
        let table = Wavetable::from_wav(&file, None).unwrap();
        check_sines(&table, 3, 1e-5);
    }

    /// One cycle of so many samples: harmonic 1 at 0.5, harmonic 3 at 0.25 a tenth of a cycle
    /// on, and 0.1 under them.
    fn cycle(length: usize) -> Vec<f32> {
        (0..length).map(|n| cycle_at(n as f64 / length as f64)).collect()
    }

    fn cycle_at(u: f64) -> f32 {
        (0.1 + 0.5 * libm::sin(TAU * u) + 0.25 * libm::sin(TAU * (3.0 * u + 0.1))) as f32
    }

    fn check_cycle(table: &Wavetable, tolerance: f32) {
        assert_eq!(table.frames(), 1);
        for n in 0..40 {
            let u = n as f64 / 40.0 + 0.003;
            let got = played(table, 0.0, u);
            assert!((got - cycle_at(u)).abs() < tolerance, "at {u}: {got} and {}", cycle_at(u));
        }
    }

    #[test]
    fn a_plain_wav_shorter_than_a_frame_is_a_single_cycle() {
        for length in [337, 600, 1024, 7] {
            let table = Wavetable::from_file_bytes(&wav(&cycle(length), true, &[]), None).unwrap();
            check_cycle(&table, 2e-5);
            assert_eq!(table.source_frame(), None);
        }
    }

    #[test]
    fn a_loop_not_a_power_of_two_is_a_single_cycle() {
        // As the Adventure Kid cycles are: 600 samples of 16 bits under a loop of them all.
        let file = wav(&cycle(600), false, &[(b"smpl", smpl(60, 0, 599))]);
        check_cycle(&Wavetable::from_wav(&file, None).unwrap(), 1e-4);
        // The loop is the cycle, whatever is about it.
        let mut samples = vec![0.9; 50];
        samples.extend(cycle(675));
        samples.extend([-0.9; 30]);
        let file = wav(&samples, true, &[(b"smpl", smpl(60, 50, 724))]);
        check_cycle(&Wavetable::from_wav(&file, None).unwrap(), 2e-5);
        // A `smpl` chunk without a loop: all of the file.
        let mut no_loop = smpl(60, 0, 0);
        no_loop[28..32].copy_from_slice(&0u32.to_le_bytes());
        let file = wav(&cycle(600), true, &[(b"smpl", no_loop)]);
        check_cycle(&Wavetable::from_wav(&file, None).unwrap(), 2e-5);
    }

    #[test]
    fn a_cycle_longer_than_a_frame_keeps_what_a_frame_holds() {
        check_cycle(&Wavetable::from_cycle(&cycle(3000)).unwrap(), 2e-5);
        // The 1024th harmonic of a longer cycle, a cosine, comes through at its level.
        let samples: Vec<f32> = (0..4096).map(|n| (0.5 * libm::cos(TAU * 1024.0 * n as f64 / 4096.0)) as f32).collect();
        let table = Wavetable::from_cycle(&samples).unwrap();
        assert!((played(&table, 0.0, 0.0) - 0.5).abs() < 1e-4);
        // An even cycle's own half-way harmonic too.
        let samples: Vec<f32> = (0..600).map(|n| if n % 2 == 0 { 0.5 } else { -0.5 }).collect();
        let table = Wavetable::from_cycle(&samples).unwrap();
        assert!((played(&table, 0.0, 0.0) - 0.5).abs() < 1e-4);
        // Between our samples, where the read is a cubic's and a little under.
        assert!((played(&table, 0.0, 1.0 / 600.0) + 0.5).abs() < 0.02);
    }

    #[test]
    fn frames_not_a_power_of_two_in_a_file_too_long_for_a_cycle_are_refused() {
        let mut srge = 1u32.to_le_bytes().to_vec();
        srge.extend(600u32.to_le_bytes());
        let file = wav(&vec![0.25; LONGEST_CYCLE + 1], true, &[(b"srge", srge)]);
        assert_eq!(Wavetable::from_wav(&file, None).err(), Some(LoadError::FrameLength(LONGEST_CYCLE + 1)));
    }

    /// A Surge .wt file of so many frames of `length`, as floats, or as 16-bit whole numbers
    /// scaled by 16384 or 32768.
    fn wt(samples: &[f32], length: u32, int16: Option<bool>) -> Vec<u8> {
        let frames = samples.len() as u32 / length;
        let mut file = b"vawt".to_vec();
        file.extend(length.to_le_bytes());
        file.extend((frames as u16).to_le_bytes());
        let flags: u16 = match int16 {
            None => 0,
            Some(false) => 4,
            Some(true) => 4 | 8,
        };
        file.extend(flags.to_le_bytes());
        for &x in samples {
            match int16 {
                None => file.extend(x.to_le_bytes()),
                Some(full) => {
                    let scale = if full { 32768.0 } else { 16384.0 };
                    file.extend(((x * scale).round() as i16).to_le_bytes());
                }
            }
        }
        file
    }

    #[test]
    fn a_surge_wt_file_reads_in_each_of_its_formats() {
        for int16 in [None, Some(false), Some(true)] {
            let file = wt(&sines(3, 1024), 1024, int16);
            let table = Wavetable::from_file_bytes(&file, None).unwrap();
            check_sines(&table, 3, 2e-4);
        }
    }

    #[test]
    fn a_wt_file_short_of_its_frames_is_silence_for_the_rest() {
        let mut file = wt(&sines(2, 256), 256, None);
        file.truncate(12 + 256 * 4);
        let table = Wavetable::from_wt(&file).unwrap();
        assert_eq!(table.frames(), 2);
        assert!(played(&table, 1.0, 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_one_shot_is_refused() {
        let mut file = wt(&sines(1, 256), 256, None);
        file[10] = 1;
        assert_eq!(Wavetable::from_wt(&file).err(), Some(LoadError::OneShot));
    }

    #[test]
    fn nonsense_is_refused_without_a_panic() {
        for bytes in [&b""[..], b"RIFF", b"RIFF\x04\x00\x00\x00WAVE", b"vawt\x00\x08\x00\x00", b"hello, world"] {
            assert!(Wavetable::from_file_bytes(bytes, None).is_err());
        }
    }

    /// Every wavetable Surge ships, its own and others' it carries, where its source has been
    /// cloned beside this repository.
    #[test]
    fn every_wavetable_surge_ships_reads() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../surge/resources/data");
        if !data.exists() {
            eprintln!("Surge's wavetables are not at {}; skipped.", data.display());
            return;
        }
        let mut pending = vec![data.join("wavetables"), data.join("wavetables_3rdparty")];
        let (mut read, mut refused) = (0, Vec::new());
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if !["wav", "wt"].contains(&extension.to_ascii_lowercase().as_str()) {
                    continue;
                }
                let bytes = std::fs::read(&path).unwrap();
                match Wavetable::from_file_bytes(&bytes, None) {
                    Ok(table) => {
                        assert!(table.frames() >= 1);
                        read += 1;
                    }
                    Err(error) => refused.push(format!("{}: {error}", path.display())),
                }
            }
        }
        eprintln!("Read {read} of Surge's wavetables; refused {}.", refused.len());
        for refusal in &refused {
            eprintln!("  {refusal}");
        }
        // Surge's own reader refuses its one-shot samples as wavetables too; everything else must
        // read.
        assert!(
            refused.iter().all(|refusal| refusal.ends_with(&LoadError::OneShot.to_string())),
            "refused more than one-shots"
        );
        assert!(read > 900, "only {read} read");
    }
}
