//! Reading a recording of any of the usual kinds: WAV, AIFF, FLAC, MP3 (and MP1 and MP2), Ogg
//! Vorbis, Opus (in Ogg, WebM, or Matroska), AAC and ALAC (in MP4 and M4A, or AAC on its own),
//! and CAF. Symphonia (pure Rust) decodes every one of them, the Opus decoder being
//! symphonia-opus, so the command line needs nothing of the system's.
//!
//! What comes back is every channel at the file's own rate, as 32-bit floats from -1 to 1. A file
//! of more than one track gives its first track of sound. A packet that will not decode is left out
//! and counted, as a player skips it, so a file damaged in its middle still reads; one that
//! decodes nothing at all is refused.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// A decoded recording: its rate, and each channel's samples.
pub struct Decoded {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
    /// Packets that would not decode and were left out.
    pub skipped: usize,
}

/// The extensions read, for messages and for the controller's file dialog.
pub const EXTENSIONS: [&str; 14] =
    ["wav", "wave", "aif", "aiff", "aifc", "flac", "mp3", "mp2", "ogg", "oga", "opus", "webm", "m4a", "caf"];

fn codecs() -> &'static CodecRegistry {
    static REGISTRY: std::sync::OnceLock<CodecRegistry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
        registry
    })
}

/// Reads a recording from a file of any kind Symphonia knows.
pub fn read(path: &Path) -> Result<Decoded, String> {
    let shown = path.display();
    let file = File::open(path).map_err(|error| format!("could not open {shown}: {error}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
        .map_err(|error| {
            format!("could not read {shown} as a recording ({error}); the kinds read are {}", EXTENSIONS.join(", "))
        })?;
    let track = format
        .default_track(TrackType::Audio)
        .or_else(|| format.tracks().iter().find(|t| matches!(t.codec_params, Some(CodecParameters::Audio(_)))))
        .ok_or_else(|| format!("{shown} has no sound in it"))?;
    let id = track.id;
    let Some(CodecParameters::Audio(params)) = track.codec_params.clone() else {
        return Err(format!("{shown}: its sound is in a form that cannot be read"));
    };
    let mut decoder = codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|error| format!("{shown}: its sound is coded in a way that cannot be read ({error})"))?;
    let mut rate = params.sample_rate.unwrap_or(0);
    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut interleaved: Vec<f32> = Vec::new();
    let mut skipped = 0usize;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(error) => {
                if channels.is_empty() {
                    return Err(format!("could not read {shown}: {error}"));
                }
                break;
            }
        };
        if packet.track_id != id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => {
                skipped += 1;
                continue;
            }
            Err(error) => return Err(format!("could not decode {shown}: {error}")),
        };
        let count = buffer.spec().channels().count().max(1);
        if rate == 0 {
            rate = buffer.spec().rate();
        }
        if channels.is_empty() {
            channels = vec![Vec::new(); count];
        }
        buffer.copy_to_vec_interleaved(&mut interleaved);
        for frame in interleaved.chunks_exact(count) {
            for (channel, &sample) in channels.iter_mut().zip(frame) {
                channel.push(if sample.is_finite() { sample } else { 0.0 });
            }
        }
    }
    if channels.is_empty() || channels[0].is_empty() {
        return Err(format!("{shown} decoded to no sound at all"));
    }
    if rate == 0 {
        return Err(format!("{shown} does not say its sample rate"));
    }
    Ok(Decoded { rate, channels, skipped })
}

/// Reads a WAV file with hound, as the command line always has.
fn read_wav(path: &Path) -> Result<Decoded, String> {
    let reader = hound::WavReader::open(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => {
            reader.into_samples::<f32>().collect::<Result<_, _>>().map_err(|error| error.to_string())?
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .into_samples::<i32>()
                .map(|s| s.map(|s| s as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(|error| error.to_string())?
        }
    };
    let count = usize::from(spec.channels.max(1));
    let channels = (0..count).map(|c| samples.iter().skip(c).step_by(count).copied().collect()).collect();
    Ok(Decoded { rate: spec.sample_rate, channels, skipped: 0 })
}

/// Reads a recording of any kind: a WAV file as hound reads it, where hound can, and anything
/// else, or a WAV file hound will not take (ADPCM, or an extensible header it refuses), with
/// Symphonia.
pub fn recording(path: &Path) -> Result<Decoded, String> {
    let wav = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    if wav {
        if let Ok(decoded) = read_wav(path) {
            return Ok(decoded);
        }
    }
    read(path)
}

/// A recording's sample rate, read without decoding it where the file is a WAV file.
pub fn rate(path: &Path) -> Option<u32> {
    if let Ok(reader) = hound::WavReader::open(path) {
        return Some(reader.spec().sample_rate);
    }
    read(path).ok().map(|decoded| decoded.rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_reads_the_same_through_hound_and_symphonia() {
        let folder = std::env::temp_dir().join(format!("calmsynth-decode-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("tone.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 22_050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for n in 0..2205 {
            let s = (0.5 * (std::f64::consts::TAU * 441.0 * n as f64 / 22_050.0).sin() * 32767.0) as i16;
            writer.write_sample(s).unwrap();
            writer.write_sample(-s).unwrap();
        }
        writer.finalize().unwrap();
        let a = recording(&path).unwrap();
        let b = read(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((a.rate, b.rate), (22_050, 22_050));
        assert_eq!((a.channels.len(), b.channels.len()), (2, 2));
        assert_eq!(a.channels[0].len(), 2205);
        assert_eq!(b.channels[0].len(), 2205);
        for c in 0..2 {
            for (x, y) in a.channels[c].iter().zip(&b.channels[c]) {
                assert!((x - y).abs() < 1e-4);
            }
        }
        assert!((a.channels[0][50] + a.channels[1][50]).abs() < 1e-4);
    }

    #[test]
    fn what_is_not_a_recording_is_refused() {
        let folder = std::env::temp_dir().join(format!("calmsynth-decode-bad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("notes.mp3");
        std::fs::write(&path, b"not audio at all").unwrap();
        let result = recording(&path);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(result.is_err());
    }
}
