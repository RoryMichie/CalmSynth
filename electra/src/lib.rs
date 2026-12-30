//! Tone2 Electra X presets: the .fxp wrapper and the chunk inside it (docs/electra.md).

pub mod import;
pub mod names;

pub use names::NAMES;

/// How many parameters Electra X has: 24 globals and four layers of 300.
pub const PARAMS: usize = 1224;
/// The parameters before the first layer's.
pub const GLOBALS: usize = 24;
/// How many parameters each layer has.
pub const LAYER: usize = 300;
/// The oscillators: three a layer.
pub const OSCILLATORS: usize = 12;
/// The samples of each oscillator's own wave.
pub const WAVE: usize = 2048;
/// Where in the chunk the parameters begin.
const PARAMS_AT: usize = 737;
/// Electra's FXP plugin id.
pub const ID: &[u8; 4] = b"T2DI";

/// An oscillator's sample, where a preset carries one longer than its wave: its frames, the
/// loop's start and end in frames, and its rate.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub frames: Vec<i16>,
    pub loop_start: usize,
    pub loop_end: usize,
    pub rate: u32,
}

/// An Electra X preset as written: its name, its parameters from 0 to 1 in Electra's order,
/// each oscillator's wave, and the samples some carry.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub params: Vec<f32>,
    pub waves: Vec<Vec<i16>>,
    pub rates: Vec<u32>,
    pub samples: Vec<Option<Sample>>,
}

/// Whether a file is an Electra X preset: an .fxp of an opaque program by plugin `T2DI`.
pub fn is_electra_preset(file: &[u8]) -> bool {
    file.len() >= 60 && &file[0..4] == b"CcnK" && &file[8..12] == b"FPCh" && &file[16..20] == ID
}

fn u32_le(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| "the preset ends early".into())
}

impl Preset {
    /// Reads an .fxp, or a bare chunk as Electra saves its state.
    pub fn read(file: &[u8]) -> Result<Preset, String> {
        let chunk = if file.len() >= 4 && &file[0..4] == b"CcnK" {
            if !is_electra_preset(file) {
                return Err("not an Electra X preset".into());
            }
            let size = u32::from_be_bytes(file[56..60].try_into().unwrap()) as usize;
            file.get(60..60 + size).ok_or("the fxp's chunk runs past its end")?
        } else {
            file
        };
        Self::read_chunk(chunk)
    }

    /// Reads Electra's chunk.
    pub fn read_chunk(chunk: &[u8]) -> Result<Preset, String> {
        let params_end = PARAMS_AT + 4 * PARAMS;
        if chunk.len() < params_end {
            return Err("the preset is too short to hold Electra's parameters".into());
        }
        let raw = &chunk[1..PARAMS_AT];
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len()).min(64);
        let name = String::from_utf8_lossy(&raw[..end]).trim().to_string();
        let params = chunk[PARAMS_AT..params_end].chunks_exact(4).map(|b| f32::from_be_bytes(b.try_into().unwrap())).collect();
        let waves_end = params_end + OSCILLATORS * WAVE * 2;
        let waves = match chunk.get(params_end..waves_end) {
            Some(b) => b.chunks_exact(WAVE * 2).map(|w| w.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect()).collect(),
            None => vec![vec![0; WAVE]; OSCILLATORS],
        };
        // Each oscillator's record: its sample's length, loop start and end, its rate, and 16
        // bytes unused; then the samples in turn.
        let mut rates = vec![44_100; OSCILLATORS];
        let mut samples = vec![None; OSCILLATORS];
        if chunk.len() >= waves_end + 32 * OSCILLATORS {
            let mut at = waves_end + 32 * OSCILLATORS;
            for o in 0..OSCILLATORS {
                let record = waves_end + 32 * o;
                let length = u32_le(chunk, record)? as usize;
                rates[o] = u32_le(chunk, record + 12)?;
                if length > 0 {
                    let bytes = chunk.get(at..at + 2 * length).ok_or("a sample runs past the preset's end")?;
                    samples[o] = Some(Sample {
                        frames: bytes.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect(),
                        loop_start: (u32_le(chunk, record + 4)? as usize).min(length),
                        loop_end: (u32_le(chunk, record + 8)? as usize).min(length),
                        rate: rates[o],
                    });
                    at += 2 * length;
                }
            }
        }
        Ok(Preset { name, params, waves, rates, samples })
    }

    /// A parameter by its name ("Cutoff1"), or none.
    pub fn param(&self, name: &str) -> Option<f32> {
        NAMES.iter().position(|&n| n == name).map(|i| self.params[i])
    }

    /// Layer `layer`'s (0 to 3) parameter by its place in the first layer's (24 to 323).
    pub fn layer(&self, layer: usize, first: usize) -> f32 {
        self.params[first + LAYER * layer]
    }

    /// Layer `layer`'s (0 to 3) parameter by its name in the first layer ("Cutoff1"), 0 for a name
    /// that is not one.
    pub fn layer_named(&self, layer: usize, name: &str) -> f32 {
        NAMES[GLOBALS..GLOBALS + LAYER].iter().position(|&n| n == name).map_or(0.0, |i| self.layer(layer, GLOBALS + i))
    }

    /// A global parameter by its name, 0 for a name that is not one.
    pub fn global(&self, name: &str) -> f32 {
        NAMES[..GLOBALS].iter().position(|&n| n == name).map_or(0.0, |i| self.params[i])
    }

    /// Whether layer `layer` (0 to 3) is on.
    pub fn layer_on(&self, layer: usize) -> bool {
        self.params[11 + layer] >= 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preset as Electra writes one: header, name, the parameters, the waves and records,
    /// and a sample for oscillator 2.
    fn made() -> Vec<u8> {
        let mut chunk = vec![0u8; PARAMS_AT];
        chunk[0] = 1;
        chunk[1..9].copy_from_slice(b"Test Pad");
        for i in 0..PARAMS {
            chunk.extend_from_slice(&(i as f32 / PARAMS as f32).to_be_bytes());
        }
        for o in 0..OSCILLATORS {
            for s in 0..WAVE {
                chunk.extend_from_slice(&((o * 100 + s) as i16).to_le_bytes());
            }
        }
        for o in 0..OSCILLATORS {
            let length: u32 = if o == 2 { 5 } else { 0 };
            for v in [length, 1, 4, 44_100] {
                chunk.extend_from_slice(&v.to_le_bytes());
            }
            chunk.extend_from_slice(&[0xcd; 16]);
        }
        for s in [10i16, -20, 30, -40, 50] {
            chunk.extend_from_slice(&s.to_le_bytes());
        }
        let mut file = b"CcnK".to_vec();
        file.extend_from_slice(&0u32.to_be_bytes());
        file.extend_from_slice(b"FPCh");
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(ID);
        file.extend_from_slice(&1u32.to_be_bytes());
        file.extend_from_slice(&(PARAMS as u32).to_be_bytes());
        file.extend_from_slice(&[0; 28]);
        file.extend_from_slice(&(chunk.len() as u32).to_be_bytes());
        file.extend_from_slice(&chunk);
        file
    }

    #[test]
    fn a_preset_reads_as_written() {
        let file = made();
        assert!(is_electra_preset(&file));
        let p = Preset::read(&file).unwrap();
        assert_eq!(p.name, "Test Pad");
        assert_eq!(p.params.len(), PARAMS);
        assert_eq!(p.params[612], 612.0 / PARAMS as f32);
        assert_eq!(p.param("Cutoff1"), Some(97.0 / PARAMS as f32));
        assert_eq!(p.layer(2, 97), p.params[697]);
        assert_eq!(p.waves[3][7], 307);
        assert_eq!(p.rates, vec![44_100; OSCILLATORS]);
        assert_eq!(p.samples[2], Some(Sample { frames: vec![10, -20, 30, -40, 50], loop_start: 1, loop_end: 4, rate: 44_100 }));
        assert!(p.samples.iter().enumerate().all(|(o, s)| s.is_some() == (o == 2)));
    }

    #[test]
    fn what_is_not_an_electra_preset_is_refused() {
        let mut file = made();
        file[16..20].copy_from_slice(b"XfsX");
        assert!(!is_electra_preset(&file));
        assert!(Preset::read(&file).is_err());
        assert!(Preset::read(&made()[..800]).is_err());
    }

    #[test]
    fn the_names_are_electras_in_four_layers() {
        assert_eq!(NAMES.len(), PARAMS);
        assert_eq!(NAMES[0], "Volume");
        for layer in 0..4 {
            assert_eq!(NAMES[GLOBALS + LAYER * layer], "Oct1");
        }
        assert_eq!(NAMES[97], "Cutoff1");
    }
}
