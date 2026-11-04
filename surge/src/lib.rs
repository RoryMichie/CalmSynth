//! Surge XT, read and measured: a Surge patch read into what Surge holds once it has loaded it,
//! with its upgrades of older revisions (patch), a CLAP host that plays Surge XT offline (clap),
//! and the little about its preset files that both need (fxp_chunk, chunk_xml); and the import,
//! which makes a CalmSynth patch of one (import).

pub mod clap;
pub mod import;
pub mod patch;

/// The chunk of a Surge .fxp preset: the bytes after its 60-byte FXP header ('CcnK', a size
/// Surge leaves 0, 'FPCh', version 1, plugin id 'cjs3', plugin version 1, one program, a 28-byte
/// name, and the chunk's size, big-endian), which begin with Surge's own 'sub3' header. None if
/// the file is no such preset.
pub fn fxp_chunk(file: &[u8]) -> Option<&[u8]> {
    if file.len() < 64 || &file[0..4] != b"CcnK" || &file[8..12] != b"FPCh" || &file[60..64] != b"sub3" {
        return None;
    }
    let size = u32::from_be_bytes(file[56..60].try_into().ok()?) as usize;
    Some(&file[60..(60 + size).min(file.len())])
}

/// The patch XML within a Surge state or preset chunk: after the 'sub3' tag, a little-endian
/// XML size, and six wavetable sizes (scene A and B, oscillators 1 to 3), 32 bytes in all.
pub fn chunk_xml(chunk: &[u8]) -> Option<&str> {
    if chunk.len() < 32 || &chunk[0..4] != b"sub3" {
        return None;
    }
    let size = u32::from_le_bytes(chunk[4..8].try_into().ok()?) as usize;
    std::str::from_utf8(chunk.get(32..32 + size)?).ok()
}
