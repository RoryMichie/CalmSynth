//! Yamaha DX7 voices from sysex: a single voice (VCED, 155 parameters) or a bank of 32 (VMEM, 128
//! bytes each, packed), as the DX7 sends them and as .syx files hold them. reference/dx7-sysex.md
//! has the formats. The unpacking follows Dexed's (github.com/asb2m10/dexed,
//! source/core/Cartridge.cpp, GPL-3.0-or-later).

pub mod import;

/// How many parameters a voice has, as the single voice dump sends them: 21 for each of the six
/// operators, operator 6 first, then 19 for the voice and 10 letters of its name.
pub const VOICE_SIZE: usize = 155;

/// How many bytes a voice packed into a bank takes.
pub const PACKED_SIZE: usize = 128;

/// How many voices a bank holds, and how many bytes.
pub const BANK_VOICES: usize = 32;
pub const BANK_SIZE: usize = BANK_VOICES * PACKED_SIZE;

/// The highest each of an operator's 21 parameters takes, in the order the voice holds them.
const OPERATOR_MOST: [u8; 21] = [99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 3, 3, 7, 3, 7, 99, 1, 31, 99, 14];

/// The highest each of the voice's own 19 parameters takes, from the pitch envelope to transpose.
const VOICE_MOST: [u8; 19] = [99, 99, 99, 99, 99, 99, 99, 99, 31, 7, 1, 99, 99, 99, 99, 1, 5, 7, 48];

/// One DX7 voice: its 155 parameters as the single voice dump has them, each within its range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub data: [u8; VOICE_SIZE],
}

/// Where each of an operator's parameters is among its 21.
pub mod op {
    pub const RATE: usize = 0;
    pub const LEVEL: usize = 4;
    pub const BREAK_POINT: usize = 8;
    pub const LEFT_DEPTH: usize = 9;
    pub const RIGHT_DEPTH: usize = 10;
    pub const LEFT_CURVE: usize = 11;
    pub const RIGHT_CURVE: usize = 12;
    pub const RATE_SCALING: usize = 13;
    pub const AMPLITUDE_SENSITIVITY: usize = 14;
    pub const VELOCITY_SENSITIVITY: usize = 15;
    pub const OUTPUT_LEVEL: usize = 16;
    pub const MODE: usize = 17;
    pub const COARSE: usize = 18;
    pub const FINE: usize = 19;
    pub const DETUNE: usize = 20;
}

/// Where each of the voice's own parameters is among the 155.
pub mod at {
    pub const PITCH_RATE: usize = 126;
    pub const PITCH_LEVEL: usize = 130;
    pub const ALGORITHM: usize = 134;
    pub const FEEDBACK: usize = 135;
    pub const KEY_SYNC: usize = 136;
    pub const LFO_SPEED: usize = 137;
    pub const LFO_DELAY: usize = 138;
    pub const LFO_PITCH_DEPTH: usize = 139;
    pub const LFO_AMPLITUDE_DEPTH: usize = 140;
    pub const LFO_SYNC: usize = 141;
    pub const LFO_WAVE: usize = 142;
    pub const PITCH_SENSITIVITY: usize = 143;
    pub const TRANSPOSE: usize = 144;
    pub const NAME: usize = 145;
}

impl Voice {
    /// The DX7's initial voice, INIT VOICE: operator 1 alone at full, a sine at the note.
    pub fn init() -> Self {
        let mut data = [0u8; VOICE_SIZE];
        for place in 0..6 {
            let o = &mut data[place * 21..place * 21 + 21];
            o[..7].fill(99);
            o[op::BREAK_POINT] = 39;
            o[op::COARSE] = 1;
            o[op::DETUNE] = 7;
        }
        data[5 * 21 + op::OUTPUT_LEVEL] = 99;
        data[at::PITCH_RATE..at::PITCH_RATE + 4].fill(99);
        data[at::PITCH_LEVEL..at::PITCH_LEVEL + 4].fill(50);
        data[at::KEY_SYNC] = 1;
        data[at::LFO_SPEED] = 35;
        data[at::LFO_SYNC] = 1;
        data[at::PITCH_SENSITIVITY] = 3;
        data[at::TRANSPOSE] = 24;
        data[at::NAME..].copy_from_slice(b"INIT VOICE");
        Self { data }
    }

    /// The voice's name, its ten letters with the spaces after them taken off.
    pub fn name(&self) -> String {
        let letters: String =
            self.data[at::NAME..].iter().map(|&b| if (32..127).contains(&b) { b as char } else { ' ' }).collect();
        letters.trim_end().to_string()
    }

    /// Operator `n`'s 21 parameters, `n` from 1 to 6.
    pub fn operator(&self, n: usize) -> &[u8] {
        let place = 6 - n;
        &self.data[place * 21..place * 21 + 21]
    }

    pub fn operator_mut(&mut self, n: usize) -> &mut [u8] {
        let place = 6 - n;
        &mut self.data[place * 21..place * 21 + 21]
    }

    /// From 155 parameters, each held to its range; and what was held, by its place.
    pub fn from_unpacked(raw: &[u8]) -> (Self, Vec<usize>) {
        let mut data = [0u8; VOICE_SIZE];
        let mut held = Vec::new();
        for (place, slot) in data.iter_mut().enumerate() {
            let value = raw.get(place).copied().unwrap_or(0) & 0x7f;
            let most = if place < 126 {
                OPERATOR_MOST[place % 21]
            } else if place < at::NAME {
                VOICE_MOST[place - 126]
            } else {
                127
            };
            if value > most {
                held.push(place);
            }
            *slot = value.min(most);
        }
        (Self { data }, held)
    }

    /// From one voice of a bank, packed as the DX7 packs it; and the places held to their range.
    pub fn from_packed(bulk: &[u8]) -> (Self, Vec<usize>) {
        let byte = |i: usize| bulk.get(i).copied().unwrap_or(0) & 0x7f;
        let mut raw = [0u8; VOICE_SIZE];
        for place in 0..6 {
            let (p, u) = (place * 17, place * 21);
            raw[u..u + 11].copy_from_slice(&bulk[p..p + 11]);
            let curves = byte(p + 11);
            raw[u + op::LEFT_CURVE] = curves & 3;
            raw[u + op::RIGHT_CURVE] = (curves >> 2) & 3;
            let detune_rs = byte(p + 12);
            raw[u + op::RATE_SCALING] = detune_rs & 7;
            raw[u + op::DETUNE] = (detune_rs >> 3) & 0x0f;
            let kvs_ams = byte(p + 13);
            raw[u + op::AMPLITUDE_SENSITIVITY] = kvs_ams & 3;
            raw[u + op::VELOCITY_SENSITIVITY] = (kvs_ams >> 2) & 7;
            raw[u + op::OUTPUT_LEVEL] = byte(p + 14);
            let coarse_mode = byte(p + 15);
            raw[u + op::MODE] = coarse_mode & 1;
            raw[u + op::COARSE] = (coarse_mode >> 1) & 0x1f;
            raw[u + op::FINE] = byte(p + 16);
        }
        raw[126..134].copy_from_slice(&bulk[102..110]);
        raw[at::ALGORITHM] = byte(110) & 0x1f;
        let sync_feedback = byte(111);
        raw[at::FEEDBACK] = sync_feedback & 7;
        raw[at::KEY_SYNC] = (sync_feedback >> 3) & 1;
        raw[at::LFO_SPEED..at::LFO_SPEED + 4].copy_from_slice(&bulk[112..116]);
        let lfo = byte(116);
        raw[at::LFO_SYNC] = lfo & 1;
        raw[at::LFO_WAVE] = (lfo >> 1) & 7;
        raw[at::PITCH_SENSITIVITY] = (lfo >> 4) & 7;
        raw[at::TRANSPOSE] = byte(117);
        raw[at::NAME..].copy_from_slice(&bulk[118..128]);
        Self::from_unpacked(&raw)
    }

    /// Packed as a bank holds it.
    pub fn packed(&self) -> [u8; PACKED_SIZE] {
        let d = &self.data;
        let mut bulk = [0u8; PACKED_SIZE];
        for place in 0..6 {
            let (p, u) = (place * 17, place * 21);
            bulk[p..p + 11].copy_from_slice(&d[u..u + 11]);
            bulk[p + 11] = (d[u + op::LEFT_CURVE] & 3) | ((d[u + op::RIGHT_CURVE] & 3) << 2);
            bulk[p + 12] = (d[u + op::RATE_SCALING] & 7) | ((d[u + op::DETUNE] & 0x0f) << 3);
            bulk[p + 13] = (d[u + op::AMPLITUDE_SENSITIVITY] & 3) | ((d[u + op::VELOCITY_SENSITIVITY] & 7) << 2);
            bulk[p + 14] = d[u + op::OUTPUT_LEVEL];
            bulk[p + 15] = (d[u + op::MODE] & 1) | ((d[u + op::COARSE] & 0x1f) << 1);
            bulk[p + 16] = d[u + op::FINE];
        }
        bulk[102..110].copy_from_slice(&d[126..134]);
        bulk[110] = d[at::ALGORITHM] & 0x1f;
        bulk[111] = (d[at::FEEDBACK] & 7) | ((d[at::KEY_SYNC] & 1) << 3);
        bulk[112..116].copy_from_slice(&d[at::LFO_SPEED..at::LFO_SPEED + 4]);
        bulk[116] = (d[at::LFO_SYNC] & 1) | ((d[at::LFO_WAVE] & 7) << 1) | ((d[at::PITCH_SENSITIVITY] & 7) << 4);
        bulk[117] = d[at::TRANSPOSE];
        bulk[118..128].copy_from_slice(&d[at::NAME..]);
        bulk
    }

    /// The single voice dump, on MIDI channel 1.
    pub fn single_dump(&self) -> Vec<u8> {
        let mut dump = vec![0xf0, 0x43, 0x00, 0x00, 0x01, 0x1b];
        dump.extend_from_slice(&self.data);
        dump.push(checksum(&self.data));
        dump.push(0xf7);
        dump
    }
}

/// The DX7's checksum: what makes the data's sum a whole number of 128s.
pub fn checksum(data: &[u8]) -> u8 {
    (data.iter().fold(0u8, |sum, &b| sum.wrapping_add(b)).wrapping_neg()) & 0x7f
}

/// A bank of voices as the DX7 dumps it, on MIDI channel 1: 32 of them, the init voice where
/// fewer are given.
pub fn bank_dump(voices: &[Voice]) -> Vec<u8> {
    let mut data = Vec::with_capacity(BANK_SIZE);
    for k in 0..BANK_VOICES {
        data.extend_from_slice(&voices.get(k).cloned().unwrap_or_else(Voice::init).packed());
    }
    let mut dump = vec![0xf0, 0x43, 0x00, 0x09, 0x20, 0x00];
    dump.extend_from_slice(&data);
    dump.push(checksum(&data));
    dump.push(0xf7);
    dump
}

/// What a file of sysex held: its voices in order, and what was said of it.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub voices: Vec<Voice>,
    pub notes: Vec<String>,
}

const PLACES: [&str; 21] = [
    "EG rate 1",
    "EG rate 2",
    "EG rate 3",
    "EG rate 4",
    "EG level 1",
    "EG level 2",
    "EG level 3",
    "EG level 4",
    "break point",
    "left depth",
    "right depth",
    "left curve",
    "right curve",
    "rate scaling",
    "amplitude modulation sensitivity",
    "velocity sensitivity",
    "output level",
    "oscillator mode",
    "frequency coarse",
    "frequency fine",
    "detune",
];

const VOICE_PLACES: [&str; 19] = [
    "pitch EG rate 1",
    "pitch EG rate 2",
    "pitch EG rate 3",
    "pitch EG rate 4",
    "pitch EG level 1",
    "pitch EG level 2",
    "pitch EG level 3",
    "pitch EG level 4",
    "algorithm",
    "feedback",
    "oscillator key sync",
    "LFO speed",
    "LFO delay",
    "LFO pitch modulation depth",
    "LFO amplitude modulation depth",
    "LFO key sync",
    "LFO wave",
    "LFO pitch modulation sensitivity",
    "transpose",
];

/// The parameter at a place among the 155, as the DX7 names it.
pub fn place_name(place: usize) -> String {
    if place < 126 {
        format!("operator {} {}", 6 - place / 21, PLACES[place % 21])
    } else if place < at::NAME {
        VOICE_PLACES[place - 126].to_string()
    } else {
        "name".to_string()
    }
}

/// Every voice in a file: the single voice dumps and bank dumps among its sysex messages, in
/// their order; or, where it holds no sysex, a bank of 4096 bytes or one voice of 155 or 128 as
/// they are. What was held to its range, a checksum that disagrees, and messages that are not
/// voices are said.
pub fn read(file: &[u8]) -> Result<Read, String> {
    let mut read = Read::default();
    let add = |read: &mut Read, voice: Voice, held: Vec<usize>, number: usize| {
        if !held.is_empty() {
            let names: Vec<String> = held.iter().map(|&p| place_name(p)).collect();
            read.notes.push(format!("Voice {number}, {}: {} held to the DX7's range.", voice.name(), names.join(", ")));
        }
        read.voices.push(voice);
    };
    if file.first() != Some(&0xf0) {
        match file.len() {
            BANK_SIZE => {
                for k in 0..BANK_VOICES {
                    let (voice, held) = Voice::from_packed(&file[k * PACKED_SIZE..(k + 1) * PACKED_SIZE]);
                    add(&mut read, voice, held, k + 1);
                }
            }
            VOICE_SIZE | 156 => {
                let (voice, held) = Voice::from_unpacked(&file[..VOICE_SIZE]);
                add(&mut read, voice, held, 1);
            }
            PACKED_SIZE => {
                let (voice, held) = Voice::from_packed(file);
                add(&mut read, voice, held, 1);
            }
            size => {
                return Err(format!(
                    "this is not DX7 sysex: it does not begin with F0, and its {size} bytes are neither a bank of 4096 nor a voice of 155"
                ));
            }
        }
        return Ok(read);
    }
    let mut at = 0;
    let mut messages = 0;
    while at < file.len() {
        if file[at] != 0xf0 {
            at += 1;
            continue;
        }
        let end = file[at..].iter().position(|&b| b == 0xf7).map(|e| at + e);
        let Some(end) = end else {
            read.notes.push(format!("A message at byte {at} has no end; it is left out."));
            break;
        };
        let message = &file[at..=end];
        messages += 1;
        let yamaha = message.len() > 6 && message[1] == 0x43 && message[2] & 0xf0 == 0;
        let format = message.get(3).copied();
        if yamaha && format == Some(0x00) && message.len() >= 6 + VOICE_SIZE + 2 {
            let data = &message[6..6 + VOICE_SIZE];
            if checksum(data) != message[6 + VOICE_SIZE] {
                read.notes.push(format!("Message {messages}, a single voice, has a checksum that disagrees with its data; it is read all the same."));
            }
            let (voice, held) = Voice::from_unpacked(data);
            let number = read.voices.len() + 1;
            add(&mut read, voice, held, number);
        } else if yamaha && format == Some(0x09) && message.len() >= 6 + BANK_SIZE + 2 {
            let data = &message[6..6 + BANK_SIZE];
            if checksum(data) != message[6 + BANK_SIZE] {
                read.notes.push(format!(
                    "Message {messages}, a bank, has a checksum that disagrees with its data; it is read all the same."
                ));
            }
            for k in 0..BANK_VOICES {
                let (voice, held) = Voice::from_packed(&data[k * PACKED_SIZE..(k + 1) * PACKED_SIZE]);
                let number = read.voices.len() + 1;
                add(&mut read, voice, held, number);
            }
        } else {
            read.notes.push(format!(
                "Message {messages}, of {} bytes, is not a DX7 voice or bank; it is left out.",
                message.len()
            ));
        }
        at = end + 1;
    }
    if read.voices.is_empty() {
        return Err("there is no DX7 voice or bank in this file".into());
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A voice with every parameter somewhere other than the initial voice's, in range.
    fn varied() -> Voice {
        let mut data = [0u8; VOICE_SIZE];
        for (place, slot) in data.iter_mut().enumerate() {
            let most = if place < 126 {
                OPERATOR_MOST[place % 21]
            } else if place < at::NAME {
                VOICE_MOST[place - 126]
            } else {
                b'Z' - b'A'
            };
            *slot = ((place * 37 + 11) % (usize::from(most) + 1)) as u8 + if place >= at::NAME { b'A' } else { 0 };
        }
        Voice { data }
    }

    #[test]
    fn a_voice_packed_and_unpacked_is_itself() {
        for voice in [Voice::init(), varied()] {
            let (back, held) = Voice::from_packed(&voice.packed());
            assert_eq!(back, voice);
            assert!(held.is_empty());
        }
    }

    #[test]
    fn a_bank_dump_reads_as_its_32_voices() {
        let mut voices: Vec<Voice> = (0..32).map(|_| varied()).collect();
        voices[3] = Voice::init();
        let dump = bank_dump(&voices);
        assert_eq!(dump.len(), 4104);
        assert_eq!(&dump[..6], &[0xf0, 0x43, 0x00, 0x09, 0x20, 0x00]);
        let read = read(&dump).unwrap();
        assert_eq!(read.voices, voices);
        assert!(read.notes.is_empty(), "{:?}", read.notes);
        assert_eq!(read.voices[3].name(), "INIT VOICE");
        // The same data with no sysex around it.
        assert_eq!(super::read(&dump[6..6 + BANK_SIZE]).unwrap().voices, voices);
    }

    #[test]
    fn a_single_voice_dump_reads_as_its_voice() {
        let voice = varied();
        let dump = voice.single_dump();
        assert_eq!(dump.len(), 163);
        assert_eq!(read(&dump).unwrap().voices, vec![voice.clone()]);
        // Two in a file, with a message that is not a voice between them.
        let mut file = dump.clone();
        file.extend_from_slice(&[0xf0, 0x43, 0x10, 0x01, 0x02, 0x03, 0xf7]);
        file.extend_from_slice(&Voice::init().single_dump());
        let both = read(&file).unwrap();
        assert_eq!(both.voices, vec![voice, Voice::init()]);
        assert_eq!(both.notes, vec!["Message 2, of 7 bytes, is not a DX7 voice or bank; it is left out.".to_string()]);
    }

    #[test]
    fn a_checksum_that_disagrees_and_a_value_out_of_range_are_said() {
        let mut dump = Voice::init().single_dump();
        // Operator 1's output level, 99, made 120; the checksum left as it was.
        dump[6 + 5 * 21 + op::OUTPUT_LEVEL] = 120;
        let read = read(&dump).unwrap();
        assert_eq!(read.voices[0].operator(1)[op::OUTPUT_LEVEL], 99);
        assert_eq!(
            read.notes,
            vec![
                "Message 1, a single voice, has a checksum that disagrees with its data; it is read all the same."
                    .to_string(),
                "Voice 1, INIT VOICE: operator 1 output level held to the DX7's range.".to_string(),
            ]
        );
    }

    #[test]
    fn the_checksum_makes_the_sum_whole_128s() {
        let data = varied().data;
        let sum: u32 = data.iter().map(|&b| u32::from(b)).sum::<u32>() + u32::from(checksum(&data));
        assert_eq!(sum % 128, 0);
    }

    #[test]
    fn a_file_with_no_voice_is_refused() {
        assert!(read(&[0xf0, 0x7e, 0x00, 0xf7]).is_err());
        assert!(read(&[1, 2, 3]).is_err());
    }
}
