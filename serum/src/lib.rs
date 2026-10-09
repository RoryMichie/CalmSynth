//! Serum 1 presets: the .fxp wrapper and the state block inside it.

use std::io::Read;

pub mod vst;

/// The size of Serum 1's state block, unpacked, in every preset.
pub const STATE_SIZE: usize = 28232;

/// A Serum preset: its program name and its state, the zlib stream unpacked.
pub struct Preset {
    pub name: String,
    pub state: Vec<u8>,
}

/// The chunk of an .fxp holding an opaque program ("FPCh"): what the plugin is handed.
pub fn fxp_chunk(file: &[u8]) -> Result<&[u8], String> {
    if file.len() < 60 || &file[0..4] != b"CcnK" {
        return Err("not an fxp file".into());
    }
    if &file[8..12] != b"FPCh" {
        return Err("not an fxp holding an opaque program".into());
    }
    if &file[16..20] != b"XfsX" {
        return Err("not a Serum preset".into());
    }
    let size = u32::from_be_bytes(file[56..60].try_into().unwrap()) as usize;
    file.get(60..60 + size).ok_or_else(|| "the fxp's chunk runs past its end".into())
}

/// The program name held in an .fxp's header.
pub fn fxp_name(file: &[u8]) -> String {
    let raw = &file[28..56];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

/// Unpacks a Serum chunk, the zlib stream it is.
pub fn unpack(chunk: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(chunk).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Wraps a chunk in an .fxp, as Serum saves one.
pub fn fxp_wrap(name: &str, chunk: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(60 + chunk.len());
    f.extend_from_slice(b"CcnK");
    f.extend_from_slice(&((60 + chunk.len()) as u32).to_be_bytes());
    f.extend_from_slice(b"FPCh");
    f.extend_from_slice(&1u32.to_be_bytes());
    f.extend_from_slice(b"XfsX");
    f.extend_from_slice(&1u32.to_be_bytes());
    f.extend_from_slice(&1u32.to_be_bytes());
    let mut n = [0u8; 28];
    for (d, s) in n.iter_mut().zip(name.bytes().take(27)) {
        *d = s;
    }
    f.extend_from_slice(&n);
    f.extend_from_slice(&(chunk.len() as u32).to_be_bytes());
    f.extend_from_slice(chunk);
    f
}

pub fn read_fxp(file: &[u8]) -> Result<Preset, String> {
    let state = unpack(fxp_chunk(file)?)?;
    Ok(Preset { name: fxp_name(file), state })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn an_fxp_wrapped_reads_back() {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&[7u8; STATE_SIZE]).unwrap();
        let file = fxp_wrap("808 - Boom", &z.finish().unwrap());
        assert_eq!(u32::from_be_bytes(file[4..8].try_into().unwrap()) as usize, file.len());
        let p = read_fxp(&file).unwrap();
        assert_eq!(p.name, "808 - Boom");
        assert_eq!(p.state, vec![7u8; STATE_SIZE]);
    }
}
