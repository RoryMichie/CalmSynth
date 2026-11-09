//! A wavetable oscillator's table is made and changed by the protocol's commands, read back for
//! an editor, made from the patch itself played, and made from a file cut into periods.

use calmsynth_editing::{Surroundings, edit, edit_with, patch_message, read_table, saw_patch};
use calmsynth_engine::{Document, ModuleId};
use calmsynth_protocol::{Command, ResampleNormalize, SecondTable, TableAbout, TableEdit, TableReading};

/// The saw patch with its oscillator replaced by a wavetable oscillator, and that module.
fn patch() -> (Document, ModuleId) {
    let mut document = saw_patch();
    let oscillator = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "oscillators/basic waves")
        .expect("the saw patch's oscillator")
        .id;
    let made = edit(&mut document, Command::Replace { module: oscillator, module_kind: "wavetable".into() })
        .unwrap()
        .expect("the wavetable oscillator");
    (document, made)
}

fn change(document: &mut Document, module: ModuleId, edit_asked: TableEdit) -> Result<(), String> {
    edit(document, Command::EditTable { module: module.number(), edit: edit_asked }).map(drop)
}

fn harmonics(first: u32, last: u32, formula: &str, phase: Option<&str>) -> TableEdit {
    TableEdit::Formula {
        about: TableAbout::Harmonics,
        first,
        last,
        formula: formula.into(),
        phase: phase.map(str::to_string),
        with: None,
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
    change(&mut document, module, harmonics(2, 2, "if(h % 2 == 1, 0.25 / h, 0)", Some("0.25"))).unwrap();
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
            with: None,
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
fn a_formula_reads_a_second_table_another_modules_or_a_files() {
    // A second oscillator, its table a square of two frames: a square, then nothing.
    let (mut document, module) = patch();
    let other = edit(&mut document, Command::Duplicate { module: module.number() }).unwrap().expect("the copy");
    change(&mut document, other, harmonics(1, 2, "if(h % 2 == 1 and frame == 1, 1 / h, 0)", Some("0"))).unwrap();
    change(&mut document, module, harmonics(1, 1, "1 / h", Some("0"))).unwrap();

    // The saw masked by it, over two frames: the odd harmonics in the first, none in the last.
    let masked = |with| TableEdit::Formula {
        about: TableAbout::Harmonics,
        first: 1,
        last: 2,
        formula: "if(a2 > 0.001, amp(h, 1), 0)".into(),
        phase: None,
        with: Some(with),
    };
    change(&mut document, module, masked(SecondTable::Module { module: other.number() })).unwrap();
    let first = read(&document, module, 1);
    assert_eq!((first.frames[0].highest, first.frames[0].odd), (999, 1.0));
    assert_eq!(first.frames[1].harmonics, 0);

    // The same from a file of the second table, as the oscillator reads one.
    let path = std::env::temp_dir().join(format!("calmsynth-second-table-{}.wav", std::process::id()));
    let (table, _) = calmsynth_editing::table_of(&document, other).unwrap();
    let bytes = calmsynth_wavetables::wav::to_wav(&calmsynth_wavetables::Table::from_wavetable(&table));
    std::fs::write(&path, bytes).unwrap();
    let (mut again, module) = patch();
    change(&mut again, module, harmonics(1, 1, "1 / h", Some("0"))).unwrap();
    change(&mut again, module, masked(SecondTable::File { path: path.to_string_lossy().into_owned() })).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(read(&again, module, 1).frames, first.frames);

    // A module with no table, or none at all, is refused in words.
    let none = TableEdit::Formula {
        about: TableAbout::Harmonics,
        first: 1,
        last: 1,
        formula: "a2".into(),
        phase: None,
        with: None,
    };
    assert_eq!(
        change(&mut document, module, none),
        Err("the formula reads a second table, and none was chosen".into())
    );
}

#[test]
fn frames_are_set_sorted_copied_moved_resized_and_brought_to_full_scale() {
    let (mut document, module) = patch();
    // Three frames, of harmonic 3, 1, and 2 alone.
    for edit_asked in [
        TableEdit::Resize { frames: 3 },
        harmonics(1, 3, "if(h == mod(frame + 1, 3) + 1, 0.5, 0)", None),
        TableEdit::Sort { first: 1, last: 3, key: "brightness".into(), descending: false },
        TableEdit::Duplicate { frame: 3 },
        TableEdit::Move { from: 4, to: 1 },
        TableEdit::Harmonic { frame: 2, harmonic: 7, amplitude: 0.25, phase: 0.5 },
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
        "there is no q in a harmonics formula; it has h, r, a, p, frame, frames, z, a2, p2, and the numbers pi, tau, and e"
    );
    assert_eq!(
        refused(harmonics(1, 1, "1 / h", Some("sin("))),
        "in the phase formula, the formula ends where a value is wanted"
    );
    assert_eq!(refused(harmonics(0, 1, "1", None)), "frames are numbered from 1");
    assert_eq!(refused(harmonics(1, 1, "1 / (h - 1)", None)), "the formula is not a number at harmonic 1, in frame 1");
    assert_eq!(
        refused(TableEdit::Harmonic { frame: 2, harmonic: 1, amplitude: 1.0, phase: 0.0 }),
        "the table has 1 frame"
    );
    assert_eq!(
        refused(TableEdit::Harmonic { frame: 1, harmonic: 1025, amplitude: 1.0, phase: 0.0 }),
        "harmonics are numbered from 1 to 1024"
    );
    assert_eq!(refused(TableEdit::Resize { frames: 0 }), "a table keeps at least one frame");
    assert_eq!(refused(TableEdit::Remove { first: 1, last: 1 }), "a table keeps at least one frame");
    assert_eq!(refused(TableEdit::Undo), "a table's changes are undone on an instance in a host");
    assert_eq!(calmsynth_patchfile::save(&document, None), before);
    // A module with no table, and no module.
    let output = document.output();
    assert_eq!(
        change(&mut document, output, TableEdit::Normalize { each: false }).unwrap_err(),
        "that module has no wavetable"
    );
    assert_eq!(read_table(&document, ModuleId::from_number(999), None, 0).unwrap_err(), "there is no such module");
    assert_eq!(read_table(&document, module, Some(2), 0).unwrap_err(), "the table has 1 frame");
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
    assert_eq!(change(&mut document, module, rename("  ")).unwrap_err(), "a name has something in it");
    assert_eq!(read(&document, module, 1).name, "vowel a");
    assert!(!calmsynth_editing::is_slow(&rename("x")));
}

/// The amplitudes of every frame of the patch resampled into 8 frames, as Serum does, after so
/// long a pre-roll.
fn resampled_after(document: &Document, module: ModuleId, pre_roll: Option<f64>) -> Vec<Vec<f32>> {
    resampled_seeded(document, module, pre_roll, Some(1))
}

/// The same, played with so the time seed, or one drawn from the clock where none is given.
fn resampled_seeded(document: &Document, module: ModuleId, pre_roll: Option<f64>, seed: Option<u64>) -> Vec<Vec<f32>> {
    let mut played = document.clone();
    edit_with(
        &mut played,
        Command::EditTable {
            module: module.number(),
            edit: TableEdit::Resample {
                length: 2.0,
                tempo_sync: true,
                frames: 8,
                velocity: 0.8,
                pre_roll,
                normalize: ResampleNormalize::EachFrame,
                seed,
            },
        },
        &Surroundings::default(),
    )
    .unwrap();
    (1..=8).map(|frame| read(&played, module, frame).frame.unwrap().amplitudes).collect()
}

#[test]
fn a_pre_roll_meets_what_runs_freely_where_it_has_got_to() {
    use calmsynth_engine::modules::Chorus;
    let (plain, module) = patch();
    // Nothing in the saw patch runs while no key is down, so a pre-roll changes nothing.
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
    let chorus = chorused.add(Chorus { rate: 3.0, delay: 1.1, depth: 1.0, mix: 0.5, copies: 7, rate_spread: 1.0 });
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
            edit(&mut document, Command::SetSetting { module: module.number(), setting: setting.into(), value })
                .unwrap();
        }
        document
    };
    let (by_note, by_time) = (scattered(0), scattered(1));
    assert_eq!(resampled_after(&by_note, module, Some(0.37)), resampled_after(&by_note, module, None));
    assert_ne!(resampled_after(&by_time, module, Some(0.37)), resampled_after(&by_time, module, None));
}

/// Serum draws a unison's random phases afresh at every resample, so that a table resampled
/// over and over is not multiplied, pass after pass, by the same sum of copies at each harmonic,
/// which sank a square's third harmonic 38 dB in five passes. A new oscillator draws by time, and
/// each resample plays with a time seed of its own: drawn from the clock, or as given, so that a
/// seed given draws the same again. By note, a voice's series starts where it did, whatever the
/// seed.
#[test]
fn each_resample_draws_its_own_random_phases() {
    use calmsynth_protocol::SettingChange;
    let (plain, module) = patch();
    let random = |by_time: bool| {
        let mut document = plain.clone();
        for (setting, value) in [
            ("unison", SettingChange::Whole { value: 5 }),
            ("random phase", SettingChange::Number { value: 1.0 }),
            ("random seed", SettingChange::Choice { chosen: u32::from(by_time) }),
        ] {
            edit(&mut document, Command::SetSetting { module: module.number(), setting: setting.into(), value })
                .unwrap();
        }
        document
    };
    // As made, the oscillator draws by time.
    let mut made = plain.clone();
    edit(
        &mut made,
        Command::SetSetting {
            module: module.number(),
            setting: "unison".into(),
            value: SettingChange::Whole { value: 5 },
        },
    )
    .unwrap();
    edit(
        &mut made,
        Command::SetSetting {
            module: module.number(),
            setting: "random phase".into(),
            value: SettingChange::Number { value: 1.0 },
        },
    )
    .unwrap();
    let by_time = random(true);
    assert_eq!(resampled_seeded(&made, module, None, Some(5)), resampled_seeded(&by_time, module, None, Some(5)));
    assert_ne!(resampled_seeded(&made, module, None, None), resampled_seeded(&made, module, None, None));
    assert_eq!(resampled_seeded(&made, module, None, Some(5)), resampled_seeded(&made, module, None, Some(5)));
    assert_ne!(resampled_seeded(&made, module, None, Some(5)), resampled_seeded(&made, module, None, Some(6)));
    let by_note = random(false);
    assert_eq!(resampled_seeded(&by_note, module, None, Some(5)), resampled_seeded(&by_note, module, None, Some(6)));
    assert_eq!(resampled_seeded(&by_note, module, None, None), resampled_seeded(&by_note, module, None, None));
}

/// A resample asked for without saying how it is brought to full scale brings the whole table
/// to a peak of 1, keeping its frames' levels against one another, as Serum's resampled tables
/// keep theirs.
#[test]
fn a_resample_keeps_its_frames_levels_unless_asked() {
    let asked: TableEdit = serde_json::from_str(r#"{"kind":"resample","length":2,"frames":8,"velocity":0.8}"#).unwrap();
    assert!(matches!(asked, TableEdit::Resample { normalize: ResampleNormalize::Table, seed: None, .. }), "{asked:?}");
}

/// Resampled over 2 minims, as Serum resamples a bar, what is synced to the tempo goes once
/// through a bar: a sine of a bar at 120 on the voices' level is a cycle across the table, so
/// the frames are loudest a quarter and three quarters of the way and silent at the middle.
/// Unsynced, it runs in seconds, 11.7 of them, and is nothing of the kind.
#[test]
fn a_resample_in_minims_is_so_much_of_the_tempo() {
    use calmsynth_engine::modules::{Oscillator, SummedVoices};
    let (mut document, module) = patch();
    let voice_sum = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "summed voices")
        .expect("the voice sum")
        .id;
    let voice_sum = ModuleId::from_number(voice_sum);
    let bar = document.add(Oscillator::hertz(0.5));
    document.connect(bar.port(0), voice_sum.port(SummedVoices::AMPLITUDE)).unwrap();
    let peaks = |document: &Document, normalize| {
        let mut played = document.clone();
        change(
            &mut played,
            module,
            TableEdit::Resample {
                length: 2.0,
                tempo_sync: true,
                frames: 256,
                velocity: 0.8,
                pre_roll: None,
                normalize,
                seed: None,
            },
        )
        .unwrap();
        read(&played, module, 1).frames.iter().map(|frame| frame.peak).collect::<Vec<f32>>()
    };
    let mut synced = document.clone();
    synced.set_tempo_synced(bar, true).unwrap();
    let heard = peaks(&synced, ResampleNormalize::Table);
    for (frame, expected) in [(0, 0.0), (64, 1.0), (128, 0.0), (192, 1.0), (255, 0.0)] {
        assert!(close(heard[frame], expected, 0.03), "frame {}: {}", frame + 1, heard[frame]);
    }
    let unsynced = peaks(&document, ResampleNormalize::Table);
    assert!(unsynced[128] > 0.3, "{}", unsynced[128]);
    // Each frame to its own peak, as a resample is to begin with: the quiet frames as loud as
    // the loud.
    let each = peaks(&synced, ResampleNormalize::EachFrame);
    for frame in [32, 64, 100, 160, 220] {
        assert!(close(each[frame], 1.0, 2e-3), "frame {}: {}", frame + 1, each[frame]);
    }
}

#[test]
fn a_patch_that_is_only_its_table_resamples_to_its_table() {
    let (mut document, module) = patch();
    // One frame: a sine, its octave as a cosine at half the level, and a fifth harmonic.
    change(&mut document, module, TableEdit::Resize { frames: 1 }).unwrap();
    change(
        &mut document,
        module,
        harmonics(1, 1, "if(h == 1, 0.5, if(h == 2, 0.25, if(h == 5, 0.125, 0)))", Some("if(h == 2, 0.25, 0)")),
    )
    .unwrap();
    let resample = |length, tempo_sync, frames, normalize| TableEdit::Resample {
        length,
        tempo_sync,
        frames,
        velocity: 0.8,
        pre_roll: None,
        normalize,
        seed: None,
    };
    // At F0, Serum's bar, each frame to its peak; at the key whose 8 periods last nearest a tenth
    // of a second, 80 Hz, D sharp 2, the whole table to its peak; and left at the patch's level.
    // Whatever the host's rate, as the rate is the key's.
    let (each, whole, off) = (ResampleNormalize::EachFrame, ResampleNormalize::Table, ResampleNormalize::Off);
    for (asked, sample_rate) in [
        (resample(2.0, true, 8, each), 48_000.0),
        (resample(0.1, false, 8, whole), 44_100.0),
        (resample(2.0, true, 8, off), 96_000.0),
    ] {
        let normalized = !matches!(asked, TableEdit::Resample { normalize: ResampleNormalize::Off, .. });
        let mut played = document.clone();
        edit_with(
            &mut played,
            Command::EditTable { module: module.number(), edit: asked.clone() },
            &Surroundings { sample_rate, ..Surroundings::default() },
        )
        .unwrap();
        let table = read(&played, module, 1);
        assert_eq!((table.name.as_str(), table.frames.len()), ("resampled", 8));
        for frame in 1..=8 {
            let heard = read(&played, module, frame).frame.unwrap();
            // Every frame has the table and nothing else, to 100 dB: a period is a frame, read
            // where the samples are.
            let (near, floor) = (1e-5, 1e-5);
            let first = heard.amplitudes[0];
            assert!(
                close(heard.amplitudes[1] / first, 0.5, near),
                "{asked:?}, frame {frame}: {:?} at {:?}",
                &heard.amplitudes[..heard.amplitudes.len().min(8)],
                &heard.phases[..heard.phases.len().min(8)]
            );
            assert!(close(heard.amplitudes[4] / first, 0.25, near));
            for (index, amplitude) in heard.amplitudes.iter().enumerate() {
                assert!(
                    [0, 1, 4].contains(&index) || *amplitude < first * floor,
                    "{asked:?}, frame {frame}, harmonic {}: {amplitude}",
                    index + 1
                );
            }
            let turned = |phase: f32| if phase > 0.5 { phase - 1.0 } else { phase };
            assert!(close(turned(heard.phases[0]), 0.0, near), "{}", heard.phases[0]);
            assert!(close(turned(heard.phases[1]), 0.25, near), "{}", heard.phases[1]);
            assert!(close(turned(heard.phases[4]), 0.0, near), "{}", heard.phases[4]);
            // Brought to full scale, or left at the patch's: the voice sum's quarter of the
            // table's own peak.
            let peak = table.frames[frame as usize - 1].peak;
            if normalized {
                assert!(close(peak, 1.0, 2e-3), "{peak}");
            } else {
                assert!(peak > 0.1 && peak < 0.3, "{peak}");
            }
        }
    }
    // The 256 frames a player asks for.
    change(&mut document, module, resample(2.0, true, 256, each)).unwrap();
    assert_eq!(read(&document, module, 256).frames.len(), 256);
    // A patch that plays nothing leaves the table as it was.
    let voice_sum = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .iter()
        .find(|module| module.kind == "summed voices")
        .expect("the voice sum")
        .id;
    edit(&mut document, Command::SetRest { module: voice_sum, port: 1, value: 0.0 }).unwrap();
    for normalize in [each, whole, off] {
        assert_eq!(
            change(&mut document, module, resample(2.0, true, 8, normalize)).unwrap_err(),
            "the patch played nothing, so the table is as it was"
        );
    }
    assert_eq!(read(&document, module, 1).frames.len(), 256);
    assert_eq!(
        change(&mut document, module, resample(0.0, true, 8, each)).unwrap_err(),
        "a resample lasts more than 0 minims"
    );
    // 256 periods of the highest key whose rate is at most 768 kHz, F sharp 4, to 256 of the
    // lowest, C -1.
    assert_eq!(
        change(&mut document, module, resample(0.5, false, 256, each)).unwrap_err(),
        "a resample of 256 frames lasts from 0.692 to 31.3 seconds"
    );
    assert!(calmsynth_editing::is_slow(&resample(2.0, true, 8, each)));
    assert!(!calmsynth_editing::is_slow(&TableEdit::Normalize { each: false }));
}

#[test]
fn a_table_saved_to_a_file_is_cut_back_into_its_frames() {
    let (mut document, module) = patch();
    change(&mut document, module, TableEdit::Resize { frames: 6 }).unwrap();
    change(&mut document, module, harmonics(1, 6, "if(h == frame, 0.5, if(h == 9, 0.25, 0))", None)).unwrap();
    let path = std::env::temp_dir().join(format!("calmsynth-table-{}.wav", std::process::id()));
    let path_text = path.to_string_lossy().into_owned();
    calmsynth_editing::save_table(&document, module, &path_text).unwrap();
    let before: Vec<_> = (1..=6).map(|frame| read(&document, module, frame).frame.unwrap()).collect();

    // With its pitch said: a frame is 2048 samples of the file's 44100 a second.
    let slice = |hertz| TableEdit::Slice { path: path_text.clone(), hertz, frames: 256 };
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
        TableEdit::Slice { path: path_text.clone(), hertz: Some(44_100.0 / 2048.0), frames: 3 },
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
    assert!(change(&mut sliced, sliced_module, slice(None)).unwrap_err().starts_with("could not read the file"));
}

/// `table history` reads what a resample of a known unison records: two copies 5 cents either
/// way, both in the left channel, read as 5 cents; a still saw as none; and a second pass,
/// which multiplies each harmonic by the unison's sum again, leaves the mean spectrum lumpier
/// than the first, whose saw had no lumps.
#[test]
fn a_tables_history_reads_its_unison_and_passes() {
    use calmsynth_protocol::SettingChange;
    use calmsynth_wavetables::history::history;
    let (mut document, module) = patch();
    for (setting, value) in
        [("unison", SettingChange::Whole { value: 2 }), ("random phase", SettingChange::Number { value: 1.0 })]
    {
        edit(&mut document, Command::SetSetting { module: module.number(), setting: setting.into(), value }).unwrap();
    }
    let inputs = patch_message(&document, None, 0, 0)
        .patch
        .modules
        .into_iter()
        .find(|made| made.id == module.number())
        .unwrap()
        .inputs;
    for (input, value) in [("detune", 0.05), ("spread", 0.0)] {
        let port = inputs.iter().position(|port| port.name == input).unwrap() as u32;
        edit(&mut document, Command::SetRest { module: module.number(), port, value }).unwrap();
    }
    change(&mut document, module, harmonics(1, 1, "2 / (pi * h)", Some("0"))).unwrap();
    let measured = |document: &Document| {
        let count = read(document, module, 1).frames.len() as u32;
        let frames: Vec<Vec<(f64, f64)>> = (9..=count)
            .map(|frame| {
                let read = read(document, module, frame).frame.unwrap();
                read.amplitudes.iter().zip(&read.phases).map(|(&a, &p)| (f64::from(a), f64::from(p))).collect()
            })
            .collect();
        history(&frames)
    };
    let pass = |document: &mut Document, seed| {
        change(
            document,
            module,
            TableEdit::Resample {
                length: 2.0,
                tempo_sync: true,
                frames: 64,
                velocity: 0.8,
                pre_roll: None,
                normalize: ResampleNormalize::Table,
                seed: Some(seed),
            },
        )
        .unwrap();
    };
    pass(&mut document, 3);
    let first = measured(&document);
    assert!((first.detune - 5.0).abs() < 0.3, "{first:?}");
    assert!(first.lumpiness < 0.3, "{first:?}");
    // Played again as it is, one copy, with no ramp: the table's frames turned through once more
    // by the same detune, and lumped.
    pass(&mut document, 4);
    let second = measured(&document);
    assert!(second.lumpiness > first.lumpiness + 0.4, "{} then {}", first.lumpiness, second.lumpiness);
}
