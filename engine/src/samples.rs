//! Samples a sampler plays: their audio, where they were found, and the hash that says whether a
//! file found again is the one the patch was made with.

use std::fmt;
use std::sync::Arc;

/// A sample's audio, decoded: one channel or two, and the rate it was recorded at. Immutable,
/// and shared between the patch, its saved form, and every voice playing it.
pub struct SampleAudio {
    /// One channel or two, of the same length.
    pub channels: Vec<Vec<f32>>,
    /// Frames a second.
    pub rate: f64,
    /// The key it sounds at as it is, where its file says.
    pub root: Option<u8>,
    /// Its loop, in frames, where its file has one: from its first frame to the frame after its
    /// last.
    pub looped: Option<(usize, usize)>,
    /// [`hash`] of the rest.
    pub hash: u64,
}

impl SampleAudio {
    /// Audio from its channels, the first two kept, and its rate, hashed.
    pub fn new(
        mut channels: Vec<Vec<f32>>,
        rate: f64,
        root: Option<u8>,
        looped: Option<(usize, usize)>,
    ) -> Self {
        channels.truncate(2);
        let frames = channels.iter().map(Vec::len).min().unwrap_or(0);
        for channel in &mut channels {
            channel.truncate(frames);
        }
        let hash = hash(&channels, rate);
        Self {
            channels,
            rate,
            root,
            looped,
            hash,
        }
    }

    /// Frames in each channel.
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// Its length in seconds.
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.rate
    }
}

impl fmt::Debug for SampleAudio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SampleAudio")
            .field("channels", &self.channels.len())
            .field("frames", &self.frames())
            .field("rate", &self.rate)
            .field("root", &self.root)
            .field("looped", &self.looped)
            .field("hash", &format_args!("{:016x}", self.hash))
            .finish()
    }
}

/// The 64-bit FNV-1a hash of a sample's rate, channel count, and every sample's bits: not for
/// security, only to tell one sample from another, which it does whatever format the file was.
pub fn hash(channels: &[Vec<f32>], rate: f64) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    };
    eat(&rate.to_bits().to_le_bytes());
    eat(&(channels.len() as u32).to_le_bytes());
    for channel in channels {
        for sample in channel {
            eat(&sample.to_bits().to_le_bytes());
        }
    }
    hash
}

/// Where a sample was found, for finding it again: the controller by the path relative to its
/// sample folder, then the file at the absolute path, then silence (Rory, 30 September 2026).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SampleReference {
    /// What the player knows it as: its file's name.
    pub name: String,
    /// Its file's absolute path.
    pub absolute: Option<String>,
    /// Its file's path within the controller's sample folder, where it is in it.
    pub relative: Option<String>,
    /// The hash of its audio, as the patch was made with it.
    pub hash: Option<u64>,
}

/// A sample a module plays, for a saved patch to carry: the setting that chooses it, where it
/// was found, its audio where the module has it, and whether the patch is to carry the audio
/// itself.
#[derive(Clone, Debug)]
pub struct CarriedSample {
    pub setting: &'static str,
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
}

/// A sample given to a sampler: its audio, or none where it was not found, where it was found,
/// and whether it is newly chosen, so that the sampler takes the root key and loop from it and
/// plays it whole, or the sample a patch already had, found again or not, whose settings stay as
/// they are.
#[derive(Clone, Debug)]
pub struct SampleChange {
    pub audio: Option<Arc<SampleAudio>>,
    pub reference: SampleReference,
    pub fresh: bool,
}
