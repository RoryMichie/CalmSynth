//! The wavetable editor's readings of a filter table's frames as responses and a shaper table's
//! as curves (editing/src/tables.rs, `response_words` and `curve_words`).

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_editing::read_table;
use calmsynth_engine::modules::{FilterTable, ShaperTable};
use calmsynth_engine::{Document, ModuleId};
use calmsynth_protocol::{TableReading, TableReads};

fn read(patch: &Document, module: ModuleId) -> TableReading {
    read_table(patch, module, Some(1), 0).unwrap()
}

#[test]
fn a_filter_tables_frames_are_read_as_responses() {
    let mut patch = Document::new();
    let filter = patch.add(FilterTable::default());
    let reading = read(&patch, filter);
    assert_eq!((reading.reads_as, reading.reference), (TableReads::Response, Some(24.0)));
    assert_eq!(reading.said[0], "low pass, -6.0 dB at the cutoff, falls 24 dB an octave");
    assert_eq!(reading.said[3], "low pass, +7.1 dB at the cutoff, peak +8.1 dB at 0.88 times, falls 27 dB an octave");
    assert_eq!(reading.said[6], "band pass, peak 0.0 dB at 1 times, 0.23 octaves wide");
    assert_eq!(reading.said[15], "high pass, -6.0 dB at the cutoff, rises 24 dB an octave");
    assert!(reading.frame.unwrap().points.is_empty());
    // At another cutoff harmonic, the places are against it.
    patch.set_rest(filter.port(FilterTable::REFERENCE), 12.0).unwrap();
    assert_eq!(read(&patch, filter).reference, Some(12.0));
}

#[test]
fn a_comb_a_notch_and_a_flat_frame_are_said_so() {
    let mut patch = Document::new();
    let table = Wavetable::from_harmonics(3, |frame, h| {
        let r = h as f32 / 24.0;
        match frame {
            // Teeth at every multiple of 8, 20 dB deep.
            0 => 0.1 + 0.9 * (std::f32::consts::PI * h as f32 / 8.0).cos().powi(2),
            // A notch at the cutoff: one less a narrow band pass.
            1 => {
                let band = (r / 4.0).powi(2) / ((1.0 - r * r).powi(2) + (r / 4.0).powi(2));
                (1.0 - band).max(0.001)
            }
            _ => 0.5,
        }
    });
    let filter = patch.add(FilterTable::new(Arc::new(table), "shapes".into()));
    let said = read(&patch, filter).said;
    assert!(said[0].starts_with("comb, "), "{}", said[0]);
    assert!(said[1].starts_with("notch, ") && said[1].ends_with("at 1 times"), "{}", said[1]);
    assert_eq!(said[2], "flat, -6.0 dB");
}

#[test]
fn a_shaper_tables_frames_are_read_as_curves() {
    let mut patch = Document::new();
    let shaper = patch.add(ShaperTable::default());
    let reading = read(&patch, shaper);
    assert_eq!((reading.reads_as, reading.reference), (TableReads::Curve, None));
    assert_eq!(reading.said[0], "clean, the sound as it is");
    assert_eq!(reading.said[3], "symmetric, slope 3 at the middle, peak 1, odd harmonics to the 9th within 40 dB");
    assert_eq!(
        reading.said[12],
        "symmetric, slope 2.4 at the middle, peak 1, folds back 2 times, odd harmonics to the 5th within 40 dB"
    );
    // The first frame's curve, a straight line, at every eighth from -1 to 1.
    let points = reading.frame.unwrap().points;
    assert_eq!(points.len(), 17);
    for (k, point) in points.iter().enumerate() {
        assert_eq!(*point, -1.0 + k as f32 / 8.0, "{k}");
    }
}

#[test]
fn a_lopsided_curve_is_said_so() {
    let mut patch = Document::new();
    let frames = vec![(0..2048).map(|j| (-1.0 + 2.0 * j as f32 / 2048.0 + 0.3).tanh()).collect::<Vec<f32>>()];
    let mut shaper = ShaperTable::new(Arc::new(Wavetable::from_frames(&frames)), "tube".into());
    shaper.mix = 1.0;
    let module = patch.add(shaper);
    let said = &read(&patch, module).said[0];
    assert!(said.starts_with("lopsided, ") && said.contains("odd and even harmonics"), "{said}");
}
