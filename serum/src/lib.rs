//! Serum 1 presets: the .fxp wrapper and the state block inside it.

pub mod displays;
pub mod import;
pub mod params;
pub mod patch;
pub mod vst;

/// The size of Serum 1's state block, unpacked, in every preset.
pub const STATE_SIZE: usize = 28232;

/// A Serum preset: its program name and its chunk unpacked.
pub struct Preset {
    pub name: String,
    pub chunk: Chunk,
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
    let raw = file.get(28..56).unwrap_or_default();
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).into_owned()
}

/// A Serum chunk, what the plugin is handed: the state block as one zlib stream, a second
/// stream, and the first stream's packed length, 32 bits little-endian. Serum ignores a chunk
/// not so made, and plays its init patch. The second stream is what the state's sizes say: Osc
/// A's table and Osc B's where they are the preset's own, a noise sample of its own, and the
/// tuning, an AnaMark .tun file, if any (patch::Embedded).
pub struct Chunk {
    pub state: Vec<u8>,
    pub data: Vec<u8>,
}

/// Unpacks one zlib stream at the start of `packed`, and says how many bytes it took.
fn inflate(packed: &[u8]) -> Result<(Vec<u8>, usize), String> {
    use std::io::Read;
    let mut z = flate2::bufread::ZlibDecoder::new(packed);
    let mut out = Vec::new();
    z.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok((out, packed.len() - z.get_ref().len()))
}

/// Unpacks a Serum chunk.
pub fn unpack(chunk: &[u8]) -> Result<Chunk, String> {
    let (state, used) = inflate(chunk)?;
    let rest = &chunk[used..];
    let data = if rest.len() > 4 { inflate(&rest[..rest.len() - 4])?.0 } else { Vec::new() };
    Ok(Chunk { state, data })
}

fn deflate(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}

/// Packs a chunk as Serum makes one.
pub fn pack(chunk: &Chunk) -> Vec<u8> {
    let mut out = deflate(&chunk.state);
    let length = out.len() as u32;
    if !chunk.data.is_empty() {
        out.extend_from_slice(&deflate(&chunk.data));
    }
    out.extend_from_slice(&length.to_le_bytes());
    out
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
    Ok(Preset { name: fxp_name(file), chunk: unpack(fxp_chunk(file)?)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_fxp_wrapped_reads_back() {
        let chunk = Chunk { state: vec![7u8; STATE_SIZE], data: b"[Scale Begin]".to_vec() };
        let file = fxp_wrap("808 - Boom", &pack(&chunk));
        assert_eq!(u32::from_be_bytes(file[4..8].try_into().unwrap()) as usize, file.len());
        let p = read_fxp(&file).unwrap();
        assert_eq!(p.name, "808 - Boom");
        assert_eq!(p.chunk.state, chunk.state);
        assert_eq!(p.chunk.data, chunk.data);
        let packed = pack(&chunk);
        let first = u32::from_le_bytes(packed[packed.len() - 4..].try_into().unwrap()) as usize;
        assert_eq!(inflate(&packed[..first]).unwrap().0, chunk.state);
    }
}
