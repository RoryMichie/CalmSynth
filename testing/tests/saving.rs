//! A patch saved as a file and loaded again: the same file, and the same sound to the bit.

use std::sync::Arc;

use calmsynth_engine::{EngineConfig, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load_with, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::{TestOnlyDelay, assert_same_bits, patches};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// The synthesizer's kinds of module, and the tests' own delay.
fn blank(kind: &str) -> Option<Arc<dyn ModuleSpec>> {
    match kind {
        "test-only delay" => Some(Arc::new(TestOnlyDelay { samples: 0 })),
        _ => calmsynth_patchfile::blank(kind),
    }
}

proptest! {
    #[test]
    fn any_patch_saved_and_loaded_is_the_same_file_and_the_same_sound(
        patch in patches::patch(),
        played in patches::playing(400),
    ) {
        // A loaded patch numbers its modules afresh, so a rest set names another module there.
        let played: Vec<_> = played
            .into_iter()
            .filter(|event| !matches!(event.played, Played::Rest { .. }))
            .collect();
        let saved = save(&patch, Some("Bass"));
        let loaded = load_with(&from_text(&to_text(&saved)).unwrap(), blank).unwrap();
        prop_assert_eq!(&save(&loaded, Some("Bass")), &saved);
        assert_same_bits(
            &render(&loaded, CONFIG, &[400], &played).both(),
            &render(&patch, CONFIG, &[400], &played).both(),
        );
    }
}
