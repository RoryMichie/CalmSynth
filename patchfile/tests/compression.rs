//! How much compression saves, and that a table saved before it still loads.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::Document;
use calmsynth_engine::modules::WavetableOscillator;
use calmsynth_patchfile::{load, save};

fn with_table(table: Wavetable) -> Document {
    let mut document = Document::new();
    document.add(WavetableOscillator::ratio(Arc::new(table), 1.0));
    document
}

#[test]
fn a_table_saved_before_compression_still_loads_and_a_damaged_one_is_refused() {
    let document = with_table(Wavetable::from_harmonics(4, |_, h| 1.0 / h as f32));
    let mut saved = save(&document, None);
    let table = Wavetable::from_harmonics(4, |_, h| 1.0 / h as f32);
    saved.tables[0].data = BASE64.encode(table.to_saved());
    let old = load(&saved).unwrap();
    assert_eq!(save(&old, None), save(&document, None));

    let mut damaged = save(&document, None);
    let mut bytes = BASE64.decode(&damaged.tables[0].data).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    damaged.tables[0].data = BASE64.encode(bytes);
    assert!(load(&damaged).is_err());
}

/// The sizes, for the record: `cargo test -p calmsynth-patchfile --release -- --ignored
/// --nocapture`, with Surge's repository beside this one for its tables.
#[test]
#[ignore]
fn sizes() {
    let report = |what: &str, table: Wavetable| {
        let raw = table.to_saved().len();
        let saved = save(&with_table(table), None);
        let stored = saved.tables[0].data.len();
        println!("{what}: {raw} bytes kept, {stored} saved, {:.1}%", 100.0 * stored as f64 / raw as f64);
    };
    let frames = 64;
    report(
        "the plugin's starting table",
        Wavetable::from_harmonics(frames, |frame, harmonic| {
            let along = frame as f32 / (frames - 1) as f32;
            let saw = 1.0 / harmonic as f32;
            let square = if harmonic % 2 == 1 { 1.0 / harmonic as f32 } else { 0.0 };
            (1.0 - along) * saw + along * square
        }),
    );
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../surge/resources/data/wavetables");
    let mut files: Vec<_> = walk(&data);
    files.sort();
    for path in files.iter().step_by(files.len().max(1) / 6 + 1) {
        if let Ok(table) = Wavetable::from_file_bytes(&std::fs::read(path).unwrap(), Some(2048)) {
            report(&path.file_name().unwrap().to_string_lossy(), table);
        }
    }
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() { walk(&path) } else { vec![path] }
        })
        .collect()
}
