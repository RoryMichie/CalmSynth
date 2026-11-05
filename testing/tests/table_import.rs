//! Importing a recording into a filter table or a shaper table (editing/src/tables.rs,
//! `imported` and `after_import`): sliced by time, a filter table's brought to 0 dB at its
//! loudest; lined up so its gains fall where they were recorded; played through by an MSEG over
//! the file's length; envelopes a filter table's alone, and none of it an oscillator's.

use calmsynth_dsp::fft::forward_real;
use calmsynth_editing::{edit, read_table};
use calmsynth_engine::modules::{FilterTable, Mseg, ShaperTable};
use calmsynth_engine::{Document, End, ModuleId, Voicing};
use calmsynth_protocol::{Command, Slicing, TableEdit};
use calmsynth_wavetables::Table;

/// A recording written as a WAV at 44.1 kHz, 2048 samples a frame: eight frames of a sine at
/// `harmonic` at `level`, harmonic * 21.5 Hz. Its path.
fn recording(name: &str, harmonic: f32, level: f32) -> String {
    let frame: Vec<f32> =
        (0..2048).map(|n| level * (std::f32::consts::TAU * harmonic * n as f32 / 2048.0).sin()).collect();
    let table = Table::from_spectra(vec![forward_real(&frame); 8]);
    let path = std::env::temp_dir().join(format!("calmsynth-import-{name}-{}.wav", std::process::id()));
    std::fs::write(&path, calmsynth_wavetables::wav::to_wav(&table)).unwrap();
    path.to_string_lossy().into_owned()
}

fn import(document: &mut Document, module: ModuleId, path: &str, slicing: Slicing) -> Result<(), String> {
    let edit_asked = TableEdit::Import { path: path.into(), slicing, frames: 8, hertz: None, window: 2048 };
    edit(document, Command::EditTable { module: module.number(), edit: edit_asked }).map(drop)
}

#[test]
fn a_filter_table_sliced_by_time_is_brought_to_0_db_and_lined_up() {
    let path = recording("time", 10.0, 0.25);
    let mut document = Document::new();
    let filter = document.add(FilterTable::default());
    import(&mut document, filter, &path, Slicing::Time).unwrap();
    let table = read_table(&document, filter, Some(1), 0).unwrap();
    assert_eq!(table.frames.len(), 8);
    assert!(table.name.starts_with("calmsynth-import-time"));
    // The sine at a quarter of full scale is the loudest there is: 0 dB.
    let frame = table.frame.unwrap();
    assert!((frame.amplitudes[9] - 1.0).abs() < 1e-3, "{}", frame.amplitudes[9]);
    let command = |line_up, play_through| Command::AfterImport {
        module: filter.number(),
        path: path.clone(),
        slicing: Slicing::Time,
        hertz: None,
        line_up,
        play_through,
    };
    edit(&mut document, command(true, false)).unwrap();
    assert_eq!(document.rest(filter.port(FilterTable::REFERENCE)), Some(1.0));
    let first = document.rest(filter.port(FilterTable::CUTOFF)).unwrap();
    assert!((first - 44_100.0 / 2048.0).abs() < 1e-3, "{first}");
    assert!(!document.modules().any(|(_, spec)| spec.name() == "oscillators/mseg"), "no MSEG without play through");

    // Played through: an MSEG rising over the file's 0.371 seconds, modulating the position.
    edit(&mut document, command(false, true)).unwrap();
    let (ramp, spec) = document.modules().find(|(_, spec)| spec.name() == "oscillators/mseg").expect("an MSEG");
    let length = document.rest(ramp.port(Mseg::length(0))).unwrap_or(spec.inputs()[Mseg::length(0)].rest);
    assert!((length - 8.0 * 2048.0 / 44_100.0).abs() < 1e-4, "{length}");
    let position = End { module: filter, port: FilterTable::POSITION };
    let modulations: Vec<_> = document.connections().filter(|(_, c)| c.to == position).collect();
    assert_eq!(modulations.len(), 1, "one modulation into the position");
    // The filter table alone is for all voices, so its MSEG is too.
    assert_eq!(document.voicing(ramp), Some(Voicing::Global));
}

#[test]
fn a_per_voice_filter_tables_mseg_is_per_voice() {
    let path = recording("voices", 10.0, 0.25);
    let mut document = calmsynth_editing::saw_patch();
    let saw = document.modules().find(|(_, spec)| spec.name() == "oscillators/basic waves").unwrap().0;
    let between = document.connections().find(|(_, c)| c.from.module == saw).unwrap().0;
    let filter = calmsynth_engine::gestures::insert(
        &mut document,
        calmsynth_engine::gestures::Insert::Between(between),
        std::sync::Arc::new(FilterTable::default()),
    )
    .unwrap();
    assert!(document.per_voice().contains(&filter));
    import(&mut document, filter, &path, Slicing::Time).unwrap();
    let command = Command::AfterImport {
        module: filter.number(),
        path,
        slicing: Slicing::Time,
        hertz: None,
        line_up: false,
        play_through: true,
    };
    edit(&mut document, command).unwrap();
    let ramp = document.modules().find(|(_, spec)| spec.name() == "oscillators/mseg").unwrap().0;
    assert_eq!(document.voicing(ramp), Some(Voicing::PerVoice));
}

#[test]
fn envelopes_are_a_filter_tables_alone_and_import_not_an_oscillators() {
    let path = recording("refused", 100.0, 0.5);
    let mut document = Document::new();
    let shaper = document.add(ShaperTable::default());
    assert_eq!(
        import(&mut document, shaper, &path, Slicing::Envelope).unwrap_err(),
        "envelopes are a filter table's; slice a shaper table's by time or by pitch"
    );
    let oscillator =
        document.add(calmsynth_engine::modules::WavetableOscillator::ratio(calmsynth_testing::test_table(), 1.0));
    assert!(import(&mut document, oscillator, &path, Slicing::Time).unwrap_err().starts_with("import is a filter"));
    // A filter table's envelopes: a frame to every 2048 samples, the sine's place, 2.15 kHz,
    // loudest. (A sine near nothing would merge with its mirror below 0 Hz under the smoothing.)
    let filter = document.add(FilterTable::default());
    import(&mut document, filter, &path, Slicing::Envelope).unwrap();
    let table = read_table(&document, filter, Some(4), 0).unwrap();
    assert_eq!(table.frames.len(), 8);
    let amplitudes = table.frame.unwrap().amplitudes;
    let loudest = amplitudes.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0 + 1;
    assert!((90..=110).contains(&loudest), "{loudest}");
}

#[test]
fn a_shaper_tables_import_is_brought_to_a_peak_of_1() {
    let path = recording("shaper", 10.0, 0.25);
    let mut document = Document::new();
    let shaper = document.add(ShaperTable::default());
    import(&mut document, shaper, &path, Slicing::Time).unwrap();
    let table = read_table(&document, shaper, Some(1), 0).unwrap();
    assert!(table.frames.iter().all(|frame| (frame.peak - 1.0).abs() < 1e-3));
    // Lining up is a filter table's.
    let command = Command::AfterImport {
        module: shaper.number(),
        path,
        slicing: Slicing::Time,
        hertz: None,
        line_up: true,
        play_through: false,
    };
    assert_eq!(edit(&mut document, command).unwrap_err(), "only a filter table's frequencies are lined up");
}

#[test]
fn each_frame_of_an_import_carries_its_voicing() {
    // Half a second of a sung vowel at 150 Hz, then half a second of noise, at 48 kHz.
    let mut seed = 7u32;
    let sound: Vec<f32> = (0..48_000)
        .map(|n| {
            if n < 24_000 {
                let t = n as f32 / 48_000.0;
                (1..20).map(|h| (std::f32::consts::TAU * 150.0 * h as f32 * t).sin() / h as f32).sum::<f32>() * 0.2
            } else {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32 - 0.5) * 0.5
            }
        })
        .collect();
    let path = std::env::temp_dir().join(format!("calmsynth-import-voicing-{}.wav", std::process::id()));
    std::fs::write(&path, wav_of(&sound)).unwrap();
    let mut document = Document::new();
    let filter = document.add(FilterTable::default());
    let edit_asked = TableEdit::Import {
        path: path.to_string_lossy().into_owned(),
        slicing: Slicing::TrueEnvelope,
        frames: 16,
        hertz: None,
        window: 2048,
    };
    edit(&mut document, Command::EditTable { module: filter.number(), edit: edit_asked }).unwrap();
    let frames = read_table(&document, filter, None, 0).unwrap().frames;
    assert_eq!(frames.len(), 16);
    // The vowel's frames voiced, the noise's not; the frame across the join between.
    assert!(frames[..6].iter().all(|f| f.dc > 0.8), "{:?}", frames.iter().map(|f| f.dc).collect::<Vec<_>>());
    assert!(frames[10..].iter().all(|f| f.dc < 0.3), "{:?}", frames.iter().map(|f| f.dc).collect::<Vec<_>>());
}

/// A mono 16-bit WAV at 48 kHz.
fn wav_of(sound: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = sound.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend(96_000u32.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes
}
