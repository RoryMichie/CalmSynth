//! A wavetable oscillator's table is made and changed by the protocol's commands, read back for
//! an editor, made from the patch itself played, and made from a file cut into periods.

use calmsynth_editing::{Surroundings, edit, edit_with, patch_message, read_table, starting_patch};
use calmsynth_engine::{Document, ModuleId};
use calmsynth_protocol::{Command, TableAbout, TableEdit, TableReading};

/// The starting patch with its oscillator replaced by a wavetable oscillator, and that module.
fn patch() -> (Document, ModuleId) {
    let mut document = starting_patch();
    let oscillator = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "VA oscillator")
        .expect("the starting patch's oscillator")
        .id;
    let made = edit(
        &mut document,
        Command::Replace {
            module: oscillator,
            module_kind: "wavetable".into(),
        },
    )
    .unwrap()
    .expect("the wavetable oscillator");
    (document, made)
}

fn change(document: &mut Document, module: ModuleId, edit_asked: TableEdit) -> Result<(), String> {
    edit(
        document,
        Command::EditTable {
            module: module.number(),
            edit: edit_asked,
        },
    )
    .map(drop)
}

fn harmonics(first: u32, last: u32, formula: &str, phase: Option<&str>) -> TableEdit {
    TableEdit::Formula {
        about: TableAbout::Harmonics,
        first,
        last,
        formula: formula.into(),
        phase: phase.map(str::to_string),
    }
}

fn read(document: &Document, module: ModuleId, frame: u32) -> TableReading {
    read_table(document, module, Some(frame), 0).unwrap()
}

fn close(a: f32, b: f32, within: f32) -> bool {
    (a - b).abs() <= within
}

#[test]
fn a_table_is_written_by_formula_and_read_back_for_an_editor() {
    let (mut document, module) = patch();
    // The table a new oscillator has: one frame, a sine.
    let before = read(&document, module, 1);
    assert_eq!((before.name.as_str(), before.frames.len()), ("sine", 1));
    let first = before.frame.clone().unwrap();
    assert_eq!((first.frame, first.amplitudes.len(), first.phases), (1, 1, vec![0.0]));
    assert!(close(first.amplitudes[0], 1.0, 1e-6));
    assert_eq!((before.frames[0].harmonics, before.frames[0].highest), (1, 1));

    // A square in frame 2 alone, at a quarter of the level, as cosines.
    change(
        &mut document,
        module,
        harmonics(2, 2, "if(h % 2 == 1, 0.25 / h, 0)", Some("0.25")),
    )
    .unwrap();
    let after = read(&document, module, 2);
    assert_eq!(after.frames.len(), 2);
    let square = after.frame.unwrap();
    // As far as the last harmonic within a millionth of full scale, every one of them here.
    assert_eq!(square.amplitudes.len(), 1023);
    assert!(close(square.amplitudes[0], 0.25, 1e-6) && square.amplitudes[1] == 0.0);
    assert!(close(square.amplitudes[2], 0.25 / 3.0, 1e-6));
    assert_eq!((square.phases[0], square.phases[1], square.phases[2]), (0.25, 0.0, 0.25));
    assert!(close(after.frames[1].odd, 1.0, 1e-6));
    // The frame before it is as it was.
    let again = read(&document, module, 1);
    assert_eq!((again.frame, again.frames[0]), (before.frame, before.frames[0]));

    // A wave formula past the table's end makes the table longer.
    change(
        &mut document,
        module,
        TableEdit::Formula {
            about: TableAbout::Wave,
            first: 4,
            last: 4,
            formula: "0.5 * sin(tau * x * 3)".into(),
            phase: None,
        },
    )
    .unwrap();
    let grown = read(&document, module, 4);
    assert_eq!(grown.frames.len(), 4);
    assert_eq!(grown.frames[2].peak, 0.0);
    let third = grown.frame.unwrap();
    assert_eq!(third.amplitudes.len(), 3);
    assert!(close(third.amplitudes[2], 0.5, 1e-5) && third.phases[2] == 0.0);
}

#[test]
fn frames_are_set_sorted_copied_moved_resized_and_brought_to_full_scale() {
    let (mut document, module) = patch();
    // Three frames, of harmonic 3, 1, and 2 alone.
    for edit_asked in [
        TableEdit::Resize { frames: 3 },
        harmonics(1, 3, "if(h == mod(frame + 1, 3) + 1, 0.5, 0)", None),
        TableEdit::Sort {
            first: 1,
            last: 3,
            key: "brightness".into(),
            descending: false,
        },
        TableEdit::Duplicate { frame: 3 },
        TableEdit::Move { from: 4, to: 1 },
        TableEdit::Harmonic {
            frame: 2,
            harmonic: 7,
            amplitude: 0.25,
            phase: 0.5,
        },
        TableEdit::Normalize { each: true },
    ] {
        change(&mut document, module, edit_asked).unwrap();
    }
    let table = read(&document, module, 2);
    let highest: Vec<u32> = table.frames.iter().map(|frame| frame.highest).collect();
    assert_eq!(highest, [3, 7, 2, 3]);
    assert!(table.frames.iter().all(|frame| close(frame.peak, 1.0, 1e-4)));
    let second = table.frame.unwrap();
    assert_eq!(second.phases[6], 0.5);
    assert!(close(second.amplitudes[6] / second.amplitudes[0], 0.5, 1e-5));
    change(&mut document, module, TableEdit::Remove { first: 2, last: 4 }).unwrap();
    assert_eq!(read(&document, module, 1).frames.len(), 1);
}

#[test]
fn what_cannot_be_done_is_said_in_words_and_changes_nothing() {
    let (mut document, module) = patch();
    let before = calmsynth_patchfile::save(&document, None);
    let mut refused = |edit_asked| change(&mut document, module, edit_asked).unwrap_err();
    assert_eq!(
        refused(harmonics(1, 1, "1 / q", None)),
        "there is no q in a harmonics formula; it has h, a, p, frame, frames, z, and the numbers pi, tau, and e"
    );
    assert_eq!(
        refused(harmonics(1, 1, "1 / h", Some("sin("))),
        "in the phase formula, the formula ends where a value is wanted"
    );
    assert_eq!(refused(harmonics(0, 1, "1", None)), "frames are numbered from 1");
    assert_eq!(
        refused(harmonics(1, 1, "1 / (h - 1)", None)),
        "the formula is not a number at harmonic 1, in frame 1"
    );
    assert_eq!(
        refused(TableEdit::Harmonic {
            frame: 2,
            harmonic: 1,
            amplitude: 1.0,
            phase: 0.0,
        }),
        "the table has 1 frame"
    );
    assert_eq!(
        refused(TableEdit::Harmonic {
            frame: 1,
            harmonic: 1025,
            amplitude: 1.0,
            phase: 0.0,
        }),
        "harmonics are numbered from 1 to 1024"
    );
    assert_eq!(refused(TableEdit::Resize { frames: 0 }), "a table keeps at least one frame");
    assert_eq!(
        refused(TableEdit::Remove { first: 1, last: 1 }),
        "a table keeps at least one frame"
    );
    assert_eq!(
        refused(TableEdit::Undo),
        "a table's changes are undone on an instance in a host"
    );
    assert_eq!(calmsynth_patchfile::save(&document, None), before);
    // A module with no table, and no module.
    let output = document.output();
    assert_eq!(
        change(&mut document, output, TableEdit::Normalize { each: false }).unwrap_err(),
        "that module has no wavetable"
    );
    assert_eq!(
        read_table(&document, ModuleId::from_number(999), None, 0).unwrap_err(),
        "there is no such module"
    );
    assert_eq!(
        read_table(&document, module, Some(2), 0).unwrap_err(),
        "the table has 1 frame"
    );
}

#[test]
fn a_table_is_renamed_and_is_the_same_table() {
    let (mut document, module) = patch();
    change(&mut document, module, harmonics(1, 1, "1 / h", None)).unwrap();
    let (before, name) = calmsynth_editing::table_of(&document, module).unwrap();
    assert_eq!(name, "sine");
    let rename = |name: &str| TableEdit::Rename { name: name.into() };
    change(&mut document, module, rename("  vowel a ")).unwrap();
    let (after, name) = calmsynth_editing::table_of(&document, module).unwrap();
    // Its name, without the spaces about it; and the very table, not a copy read from it.
    assert_eq!(name, "vowel a");
    assert!(std::sync::Arc::ptr_eq(&before, &after));
    assert_eq!(read(&document, module, 1).name, "vowel a");
    // A patch saved keeps the name.
    let saved = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&document, None));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&saved).unwrap()).unwrap();
    let tables: Vec<String> = patch_message(&loaded, None, 0, 0)
        .patch
        .modules
        .iter()
        .flat_map(|module| &module.settings)
        .filter_map(|setting| match &setting.value {
            calmsynth_protocol::SettingValue::Table { name } => Some(name.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(tables, ["vowel a"]);
    // A name of nothing is refused, and the name stays.
    assert_eq!(
        change(&mut document, module, rename("  ")).unwrap_err(),
        "a name has something in it"
    );
    assert_eq!(read(&document, module, 1).name, "vowel a");
    assert!(!calmsynth_editing::is_slow(&rename("x")));
}

/// The amplitudes of every frame of the patch resampled at C 3 for half a second into 8 frames,
/// after so long a pre-roll.
fn resampled_after(document: &Document, module: ModuleId, pre_roll: Option<f64>) -> Vec<Vec<f32>> {
    let mut played = document.clone();
    edit_with(
        &mut played,
        Command::EditTable {
            module: module.number(),
            edit: TableEdit::Resample {
                key: 48,
                seconds: 0.5,
                frames: 8,
                velocity: 0.8,
                pre_roll,
            },
        },
        &Surroundings {
            sample_rate: 48_000.0,
            macros: Vec::new(),
        },
    )
    .unwrap();
    (1..=8).map(|frame| read(&played, module, frame).frame.unwrap().amplitudes).collect()
}

#[test]
fn a_pre_roll_meets_what_runs_freely_where_it_has_got_to() {
    use calmsynth_engine::modules::Chorus;
    let (plain, module) = patch();
    // Nothing in the starting patch runs while no key is down, so a pre-roll changes nothing.
    let without = resampled_after(&plain, module, None);
    assert_eq!(resampled_after(&plain, module, Some(0.0)), without);
    assert_eq!(resampled_after(&plain, module, Some(0.37)), without);
    // A chorus after the voices swings all the while, so a pre-roll meets it elsewhere.
    let mut chorused = plain.clone();
    let output = chorused.output();
    let (into_output, last) = chorused
        .connections()
        .find(|(_, connection)| connection.to.module == output)
        .map(|(id, connection)| (id, connection.from))
        .unwrap();
    chorused.disconnect(into_output).unwrap();
    let chorus = chorused.add(Chorus {
        rate: 3.0,
        delay: 1.1,
        depth: 1.0,
        mix: 0.5,
        copies: 7,
        rate_spread: 1.0,
    });
    chorused.connect(last, chorus.port(Chorus::AUDIO)).unwrap();
    chorused.connect(chorus.port(0), output.port(0)).unwrap();
    let start = resampled_after(&chorused, module, None);
    assert_eq!(resampled_after(&chorused, module, Some(0.0)), start);
    assert_ne!(resampled_after(&chorused, module, Some(0.37)), start);
    // A unison's random phases by note are the voice's first draws whenever the note comes, so
    // a pre-roll leaves them; by time, they are drawn from when it comes, so it changes them.
    use calmsynth_protocol::SettingChange;
    let scattered = |seed: u32| {
        let mut document = plain.clone();
        for (setting, value) in [
            ("unison", SettingChange::Whole { value: 5 }),
            ("random phase", SettingChange::Number { value: 1.0 }),
            ("random seed", SettingChange::Choice { chosen: seed }),
        ] {
            edit(
                &mut document,
                Command::SetSetting {
                    module: module.number(),
                    setting: setting.into(),
                    value,
                },
            )
            .unwrap();
        }
        document
    };
    let (by_note, by_time) = (scattered(0), scattered(1));
    assert_eq!(resampled_after(&by_note, module, Some(0.37)), resampled_after(&by_note, module, None));
    assert_ne!(resampled_after(&by_time, module, Some(0.37)), resampled_after(&by_time, module, None));
}

#[test]
fn a_patch_that_is_only_its_table_resamples_to_its_table() {
    let (mut document, module) = patch();
    // One frame: a sine, its octave as a cosine at half the level, and a fifth harmonic.
    change(&mut document, module, TableEdit::Resize { frames: 1 }).unwrap();
    change(
        &mut document,
        module,
        harmonics(
            1,
            1,
            "if(h == 1, 0.5, if(h == 2, 0.25, if(h == 5, 0.125, 0)))",
            Some("if(h == 2, 0.25, 0)"),
        ),
    )
    .unwrap();
    let resample = |frames| TableEdit::Resample {
        key: 48,
        seconds: 1.0,
        frames,
        velocity: 0.8,
        pre_roll: None,
    };
    // At two rates, neither a whole number of samples to the period of C 3.
    for sample_rate in [48_000.0, 44_100.0] {
        let mut played = document.clone();
        edit_with(
            &mut played,
            Command::EditTable {
                module: module.number(),
                edit: resample(8),
            },
            &Surroundings {
                sample_rate,
                macros: Vec::new(),
            },
        )
        .unwrap();
        let table = read(&played, module, 1);
        assert_eq!((table.name.as_str(), table.frames.len()), ("resampled", 8));
        for frame in 1..=8 {
            let heard = read(&played, module, frame).frame.unwrap();
            // Every frame has the table and nothing else, to 90 dB: the first too, though the
            // patch, having no envelope, starts with a jump from silence to its octave's cosine.
            let (near, floor) = (1e-4, 3e-5);
            let first = heard.amplitudes[0];
            assert!(
                close(heard.amplitudes[1] / first, 0.5, near),
                "at {sample_rate} Hz, frame {frame}: {:?} at {:?}",
                &heard.amplitudes[..heard.amplitudes.len().min(8)],
                &heard.phases[..heard.phases.len().min(8)]
            );
            assert!(close(heard.amplitudes[4] / first, 0.25, near));
            for (index, amplitude) in heard.amplitudes.iter().enumerate() {
                assert!(
                    [0, 1, 4].contains(&index) || *amplitude < first * floor,
                    "at {sample_rate} Hz, frame {frame}, harmonic {}: {amplitude}",
                    index + 1
                );
            }
            let turned = |phase: f32| if phase > 0.5 { phase - 1.0 } else { phase };
            assert!(close(turned(heard.phases[0]), 0.0, near), "{}", heard.phases[0]);
            assert!(close(turned(heard.phases[1]), 0.25, near), "{}", heard.phases[1]);
            assert!(close(turned(heard.phases[4]), 0.0, near), "{}", heard.phases[4]);
            // Brought to full scale, whatever the patch's level.
            assert!(close(table.frames[frame as usize - 1].peak, 1.0, 2e-3));
        }
    }
    // The 256 frames a player asks for.
    change(&mut document, module, resample(256)).unwrap();
    assert_eq!(read(&document, module, 256).frames.len(), 256);
    // A patch that plays nothing leaves the table as it was.
    let voice_sum = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "summed voices")
        .expect("the voice sum")
        .id;
    edit(
        &mut document,
        Command::SetRest {
            module: voice_sum,
            port: 1,
            value: 0.0,
        },
    )
    .unwrap();
    assert_eq!(
        change(&mut document, module, resample(8)).unwrap_err(),
        "the patch played nothing, so the table is as it was"
    );
    assert_eq!(read(&document, module, 1).frames.len(), 256);
    assert_eq!(
        change(
            &mut document,
            module,
            TableEdit::Resample {
                key: 48,
                seconds: 0.0,
                frames: 8,
                velocity: 0.8,
                pre_roll: None
            }
        )
        .unwrap_err(),
        "a patch is played for more than 0 and at most 60 seconds"
    );
    assert!(calmsynth_editing::is_slow(&resample(8)));
    assert!(!calmsynth_editing::is_slow(&TableEdit::Normalize { each: false }));
}

#[test]
fn a_table_saved_to_a_file_is_cut_back_into_its_frames() {
    let (mut document, module) = patch();
    change(&mut document, module, TableEdit::Resize { frames: 6 }).unwrap();
    change(
        &mut document,
        module,
        harmonics(1, 6, "if(h == frame, 0.5, if(h == 9, 0.25, 0))", None),
    )
    .unwrap();
    let path = std::env::temp_dir().join(format!("calmsynth-table-{}.wav", std::process::id()));
    let path_text = path.to_string_lossy().into_owned();
    calmsynth_editing::save_table(&document, module, &path_text).unwrap();
    let before: Vec<_> = (1..=6).map(|frame| read(&document, module, frame).frame.unwrap()).collect();

    // With its pitch said: a frame is 2048 samples of the file's 44100 a second.
    let slice = |hertz| TableEdit::Slice {
        path: path_text.clone(),
        hertz,
        frames: 256,
    };
    let (mut sliced, sliced_module) = patch();
    change(&mut sliced, sliced_module, slice(Some(44_100.0 / 2048.0))).unwrap();
    let table = read(&sliced, sliced_module, 1);
    assert_eq!(table.frames.len(), 6);
    assert!(table.name.starts_with("calmsynth-table-"));
    for (frame, was) in before.iter().enumerate() {
        let now = read(&sliced, sliced_module, frame as u32 + 1).frame.unwrap();
        assert_eq!(now.amplitudes.len(), was.amplitudes.len());
        for (a, b) in now.amplitudes.iter().zip(&was.amplitudes) {
            assert!(close(*a, *b, 1e-4), "frame {}: {a} and {b}", frame + 1);
        }
    }
    // More periods than frames wanted: so many, evenly spaced.
    change(
        &mut sliced,
        sliced_module,
        TableEdit::Slice {
            path: path_text.clone(),
            hertz: Some(44_100.0 / 2048.0),
            frames: 3,
        },
    )
    .unwrap();
    assert_eq!(read(&sliced, sliced_module, 1).frames.len(), 3);

    // With its pitch found: a file of one frame over and over.
    change(&mut document, module, harmonics(1, 6, "if(h == 2, 0.5, if(h == 3, 0.25, 0))", None)).unwrap();
    calmsynth_editing::save_table(&document, module, &path_text).unwrap();
    change(&mut sliced, sliced_module, slice(None)).unwrap();
    let found = read(&sliced, sliced_module, 2);
    let no_pitch = change(&mut sliced, sliced_module, slice(Some(0.0)));
    let _ = std::fs::remove_file(&path);
    // Harmonics 2 and 3 share the period of 2048 samples and no shorter one.
    assert!((5..=6).contains(&found.frames.len()), "{} frames", found.frames.len());
    let heard = found.frame.unwrap();
    assert!(close(heard.amplitudes[1], 0.5, 1e-2) && close(heard.amplitudes[2], 0.25, 1e-2));
    assert_eq!(no_pitch.unwrap_err(), "a frequency is above 0");
    assert!(
        change(&mut sliced, sliced_module, slice(None))
            .unwrap_err()
            .starts_with("could not read the file")
    );
}
