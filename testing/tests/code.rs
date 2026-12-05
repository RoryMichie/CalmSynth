//! The code module (engine/src/modules/logic/code.rs): a new one compiled as it is added, code
//! typed and refused in its own words, a one-pole low pass and an oscillator by `sr` heard as
//! their equations to the bit, variables renamed leaving the code kept and silent until it is
//! fixed, variables made inputs or outputs or not carrying their connections and rests, saved and
//! loaded, and oversampled as the oversampler is; and units: a pitch in semitones read in hz
//! following the keys, a level in dB read as a gain, units refused in their own words and each
//! conversion listed in the setting, and an output's range declared.

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_engine::gestures::Insert;
use calmsynth_engine::modules::{CodeModule, Oscillator, Pan, Shape};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, End, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_protocol as protocol;
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn set(document: &mut Document, module: ModuleId, setting: &str, value: protocol::SettingChange) -> Result<(), String> {
    calmsynth_editing::edit(
        document,
        protocol::Command::SetSetting { module: module.number(), setting: setting.into(), value },
    )
    .map(|_| ())
}

fn code(document: &mut Document, module: ModuleId, text: &str) -> Result<(), String> {
    set(document, module, "code", protocol::SettingChange::Code { text: text.into(), library: Vec::new() })
}

fn choose(document: &mut Document, module: ModuleId, setting: &str, chosen: u32) {
    set(document, module, setting, protocol::SettingChange::Choice { chosen }).unwrap();
}

fn whole(document: &mut Document, module: ModuleId, setting: &str, value: i64) {
    set(document, module, setting, protocol::SettingChange::Whole { value }).unwrap();
}

/// A code module added as the controller adds one: x in, y out, y = x.
fn add_code(document: &mut Document) -> ModuleId {
    calmsynth_editing::edit(
        document,
        protocol::Command::Insert { place: protocol::Place::Free, module_kind: "code".into(), flow: None },
    )
    .unwrap()
    .expect("an insert makes a module")
}

/// What `from` gives out over `samples`, heard at the output.
fn heard(document: &Document, from: End, samples: usize) -> Vec<f32> {
    let mut document = document.clone();
    let output = document.output();
    document.connect(from, output.port(0)).unwrap();
    render(&document, CONFIG, &[samples], &[]).left
}

/// The code's setting: its text, and why it does not compile, where it does not.
fn code_setting(document: &Document, module: ModuleId) -> (String, Option<String>) {
    let setting = document.module(module).unwrap().settings().into_iter().find(|s| s.name == "code").unwrap();
    match setting.value {
        SettingValue::Code { text, problem, .. } => (text, problem),
        _ => panic!("the code is code"),
    }
}

#[test]
fn a_new_code_module_is_compiled_and_gives_its_input_out() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    assert_eq!(code_setting(&document, module), ("y = x".into(), None));
    document.set_rest(module.port(0), 0.25).unwrap();
    assert!(heard(&document, module.port(0), 64).iter().all(|&s| s == 0.25));
}

#[test]
fn code_that_does_not_compile_is_refused_with_its_line_and_the_code_kept() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    document.set_rest(module.port(0), 0.25).unwrap();
    code(&mut document, module, "# twice\ny = x * 2").unwrap();
    assert_eq!(heard(&document, module.port(0), 16)[15], 0.5);
    assert_eq!(
        code(&mut document, module, "y = x\ny = z"),
        Err("line 2: there is no z: nothing is declared or assigned by that name".into())
    );
    assert_eq!(code_setting(&document, module).0, "# twice\ny = x * 2");
    assert_eq!(heard(&document, module.port(0), 16)[15], 0.5);
}

#[test]
fn a_one_pole_of_a_square_is_its_equation_to_the_bit() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(100.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    code(&mut document, module, "y = y + 0.1 * (x - y)").unwrap();
    let x = heard(&document, square.port(0), 2000);
    let mut y = 0.0f32;
    let expected: Vec<f32> = x
        .iter()
        .map(|&x| {
            y = y + 0.1 * (x - y);
            y
        })
        .collect();
    assert_same_bits(&heard(&document, module.port(0), 2000), &expected);
}

#[test]
fn sr_is_the_sample_rate() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    // y a phase, turning at 1 kHz; x left as it is, unread.
    choose(&mut document, module, "variable 2 type", 3);
    code(&mut document, module, "y = y + 1000 / sr").unwrap();
    let out = heard(&document, module.port(0), 96);
    // 48 samples a cycle, wrapping.
    let mut phase = 0.0f32;
    for &sample in &out {
        let turned = phase + 1000.0 / 48_000.0;
        phase = turned - turned.floor();
        assert_eq!(sample, phase);
    }
    // A cycle is 48 samples: it wraps after the 48th.
    assert!(out[48] < out[47] && out[47] > 0.99);
}

#[test]
fn a_variable_renamed_leaves_the_code_kept_and_silent_until_it_is_fixed() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    document.set_rest(module.port(0), 0.25).unwrap();
    set(&mut document, module, "variable 1 name", protocol::SettingChange::Text { text: "input".into() }).unwrap();
    let (text, problem) = code_setting(&document, module);
    assert_eq!(text, "y = x");
    assert_eq!(problem.as_deref(), Some("line 1: there is no x: nothing is declared or assigned by that name"));
    assert!(heard(&document, module.port(0), 16).iter().all(|&s| s == 0.0));
    // The port is renamed with it, and keeps its rest.
    assert_eq!(document.module(module).unwrap().inputs()[0].name, "input");
    code(&mut document, module, "y = input").unwrap();
    assert_eq!(code_setting(&document, module).1, None);
    assert_eq!(heard(&document, module.port(0), 16)[15], 0.25);
}

#[test]
fn a_variable_made_an_input_or_an_output_carries_its_connections_and_rests() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    let output = document.output();
    // x and v4 inputs, y and v3 outputs.
    whole(&mut document, module, "variables", 4);
    choose(&mut document, module, "variable 3 kind", 2);
    choose(&mut document, module, "variable 4 kind", 0);
    code(&mut document, module, "y = x; v3 = v4").unwrap();
    document.set_rest(module.port(0), 0.3).unwrap();
    document.set_rest(module.port(1), 0.7).unwrap();
    document.connect(module.port(1), output.port(0)).unwrap();
    // y made a state: v3 is now the first output, and its connection goes with it.
    choose(&mut document, module, "variable 2 kind", 1);
    let from: Vec<u32> =
        document.connections().filter(|(_, c)| c.to.module == output).map(|(_, c)| c.from.port as u32).collect();
    assert_eq!(from, [0]);
    assert_eq!(render(&document, CONFIG, &[16], &[]).left[15], 0.7);
    // x made a state and an input again: v4 keeps its rest throughout, and x has its own back.
    choose(&mut document, module, "variable 1 kind", 1);
    assert_eq!(document.rest(module.port(0)), Some(0.7));
    choose(&mut document, module, "variable 1 kind", 0);
    assert_eq!((document.rest(module.port(0)), document.rest(module.port(1))), (Some(0.3), Some(0.7)));
    // An output connected and taken away cuts its connection.
    choose(&mut document, module, "variable 3 kind", 1);
    assert!(document.connections().all(|(_, c)| c.from.module != module));
}

#[test]
fn saved_and_loaded_it_plays_the_same_and_keeps_what_does_not_compile() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(220.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    whole(&mut document, module, "variables", 3);
    choose(&mut document, module, "variable 3 type", 2);
    whole(&mut document, module, "variable 3 history", 100);
    code(&mut document, module, "v3 = x\ny = 0.5 * (x + v3[n - 37.5])").unwrap();
    let before = heard(&document, module.port(0), 1000);
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&document, None)).unwrap();
    let module_loaded = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    assert_same_bits(&heard(&loaded, module_loaded.port(0), 1000), &before);
    // Broken by a rename, it loads broken, saying why.
    set(&mut document, module, "variable 3 name", protocol::SettingChange::Text { text: "d".into() }).unwrap();
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&document, None)).unwrap();
    let module_loaded = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    let problem = code_setting(&document, module).1;
    assert!(problem.is_some());
    assert_eq!(code_setting(&loaded, module_loaded).1, problem);
}

/// Whether each of a module's inputs is for sound, the inspector's reset left out.
fn for_sound(document: &Document, module: ModuleId) -> Vec<bool> {
    let inputs = document.module(module).unwrap().inputs();
    inputs[..inputs.len() - 1].iter().map(|input| input.audio).collect()
}

#[test]
fn it_is_inserted_into_a_path_of_sound_by_its_x_and_bypassed_passes_it() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(220.0).shaped(Shape::Square));
    let output = document.output();
    document.connect(square.port(0), output.port(0)).unwrap();
    let played = render(&document, CONFIG, &[480], &[]).left;
    let spec = std::sync::Arc::new(CodeModule::default());
    let module = calmsynth_engine::gestures::insert(&mut document, Insert::Before(output.port(0)), spec).unwrap();
    let joined: Vec<(ModuleId, ModuleId)> = document.connections().map(|(_, c)| (c.from.module, c.to.module)).collect();
    assert_eq!(joined.len(), 2, "{joined:?}");
    assert!(joined.contains(&(square, module)) && joined.contains(&(module, output)), "{joined:?}");
    code(&mut document, module, "y = 0.5 * x").unwrap();
    let halved = render(&document, CONFIG, &[480], &[]).left;
    assert!(halved.iter().zip(&played).all(|(h, p)| *h == 0.5 * p));
    document.set_bypassed(module, true).unwrap();
    assert_same_bits(&render(&document, CONFIG, &[480], &[]).left, &played);
}

#[test]
fn an_input_takes_sound_where_it_says_and_a_patch_from_before_has_its_first_that_may() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    // A cutoff in hz first, then x and a drive: a variable added does not take sound.
    whole(&mut document, module, "variables", 4);
    for k in [2, 3, 4] {
        choose(&mut document, module, &format!("variable {k} kind"), if k == 2 { 2 } else { 0 });
    }
    choose(&mut document, module, "variable 1 unit", 1);
    assert_eq!(for_sound(&document, module), [false, false, false]);
    // As a file of format 13 says it: with nothing of taking sound.
    let mut saved = calmsynth_patchfile::save(&document, None);
    saved.calmsynth = 13;
    for each in &mut saved.modules {
        each.settings.retain(|name, _| !name.ends_with(" takes sound"));
    }
    let loaded = calmsynth_patchfile::load(&saved).unwrap();
    let module = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    assert_eq!(for_sound(&loaded, module), [false, true, false]);
}

#[test]
fn a_ccm_file_s_first_input_that_may_takes_sound_unless_it_says() {
    let built = |text: &str| calmsynth_patchfile::ccm::build(&calmsynth_patchfile::ccm::parse(text).unwrap()).unwrap();
    let takes = |text: &str| {
        let inputs = built(text).spec.inputs();
        inputs[..inputs.len() - 1].iter().map(|input| input.audio).collect::<Vec<_>>()
    };
    let plain = "#! calmsynth code 1\n#! input f: hz\n#! input x\n#! input q\n#! output y\ny = x\n";
    assert_eq!(takes(plain), [false, true, false]);
    let said = plain.replace("input x", "input x: takes sound off").replace("input q", "input q: takes sound on");
    assert_eq!(takes(&said), [false, false, true]);
    for text in [plain, &said] {
        let written = calmsynth_patchfile::ccm::write(&*built(text).spec, |_| None).unwrap();
        assert_eq!(takes(&written), takes(text), "{written}");
        assert_eq!(written.contains("takes sound"), text.contains("takes sound"), "{written}");
    }
}

#[test]
fn oversampled_it_is_the_oversampler() {
    let mut document = Document::new();
    let sine = document.add(Oscillator::hertz(3700.0));
    let module = add_code(&mut document);
    document.connect(sine.port(0), module.port(0)).unwrap();
    code(&mut document, module, "y = tanh(3 * x)").unwrap();
    choose(&mut document, module, "oversampling", 2);
    let x = heard(&document, sine.port(0), 1000);
    let mut oversampler = Oversampler::new();
    let expected: Vec<f32> = x.iter().map(|&x| oversampler.run(Factor::Four, x, |s| libm::tanhf(3.0 * s))).collect();
    assert_same_bits(&heard(&document, module.port(0), 1000), &expected);
}

fn number(document: &mut Document, module: ModuleId, setting: &str, value: f64) {
    set(document, module, setting, protocol::SettingChange::Number { value }).unwrap();
}

#[test]
fn a_pitch_in_semitones_read_in_hz_follows_the_keys() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    // x read in hz, come in semitones, its rest 0: the note itself.
    choose(&mut document, module, "variable 1 unit", 1);
    choose(&mut document, module, "variable 1 given in", 1);
    // A frequency over the sample rate is a plain number: the cycles in a sample, 440 / 48000.
    code(&mut document, module, "y = x / sr * 48").unwrap();
    document.set_voicing(module, Voicing::PerVoice).unwrap();
    let output = document.output();
    document.connect(module.port(0), output.port(0)).unwrap();
    let played = |document: &Document, key: u8| {
        render(document, CONFIG, &[64], &[Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } }]).left[63]
    };
    assert!((played(&document, 69) - 0.44).abs() < 1e-5, "{}", played(&document, 69));
    assert!((played(&document, 81) - 0.88).abs() < 1e-5, "{}", played(&document, 81));
    // With no key tracking, from the A at 440 Hz whatever is played: 12 semitones up, 880.
    number(&mut document, module, "variable 1 key tracking", 0.0);
    document.set_rest(module.port(0), 12.0).unwrap();
    assert!((played(&document, 60) - 0.88).abs() < 1e-5, "{}", played(&document, 60));
}

#[test]
fn a_level_in_db_read_as_a_gain_and_each_conversion_is_listed() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    whole(&mut document, module, "variables", 4);
    // v3 a gain come in dB; v4 an input in dB, met by a gain.
    choose(&mut document, module, "variable 3 kind", 0);
    choose(&mut document, module, "variable 3 unit", 5);
    choose(&mut document, module, "variable 3 given in", 1);
    choose(&mut document, module, "variable 4 kind", 0);
    choose(&mut document, module, "variable 4 unit", 4);
    code(&mut document, module, "y = x * v3 * v4").unwrap();
    let conversions =
        match document.module(module).unwrap().settings().into_iter().find(|s| s.name == "code").unwrap().value {
            SettingValue::Code { conversions, .. } => conversions,
            _ => unreachable!(),
        };
    assert_eq!(conversions, ["line 1: v4, in db, taken as its gain"]);
    document.set_rest(module.port(0), 1.0).unwrap();
    document.set_rest(module.port(1), -6.0).unwrap();
    document.set_rest(module.port(2), 6.0).unwrap();
    // -6 dB by the input and 6 dB by the code: 1, to within the rounding of each.
    let heard = heard(&document, module.port(0), 16)[15];
    assert!((heard - 1.0).abs() < 1e-5, "{heard}");
}

#[test]
fn units_are_refused_in_their_own_words_and_an_output_declares_its_range() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    choose(&mut document, module, "variable 1 unit", 1);
    assert_eq!(
        code(&mut document, module, "y = sin(tau * x)"),
        Err("line 1: sin takes a plain number, and tau * x is in radians per second; tau * f * t, or tau * f / sr a sample, is an angle".into())
    );
    assert_eq!(code(&mut document, module, "y = sin(tau * x / sr)"), Ok(()));
    choose(&mut document, module, "variable 2 range", 1);
    let output = &document.module(module).unwrap().outputs()[0];
    assert_eq!((output.lowest, output.highest), (0.0, 1.0));
    // A unit changed under the code breaks it, saying why, until it is put right.
    choose(&mut document, module, "variable 1 unit", 2);
    assert_eq!(
        code_setting(&document, module).1.as_deref(),
        Some("line 1: sin takes a plain number, and tau * x / sr is in seconds squared")
    );
}

/// The latest of each reading of a code module's watch, by what it reads: its left numbers.
fn watched(rendered: &calmsynth_render::Rendered) -> std::collections::HashMap<&'static str, Vec<f32>> {
    let mut latest = std::collections::HashMap::new();
    for reading in &rendered.readings {
        let report = &reading.report;
        latest.insert(report.reads, report.left[..report.values].to_vec());
    }
    latest
}

#[test]
fn the_inspector_watches_a_square_and_forgets_it_when_reset() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    // x left as it is; y a square of 1 kHz, watched; v3 a phase.
    whole(&mut document, module, "variables", 3);
    choose(&mut document, module, "variable 3 type", 3);
    set(&mut document, module, "variable 2 watch", protocol::SettingChange::Switch { on: true }).unwrap();
    code(&mut document, module, "v3 = v3 + 1000 / sr\ny = if(v3 < 0.5, 1, -1)").unwrap();
    let output = document.output();
    document.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&document, CONFIG, &[48_000], &[]);
    let latest = watched(&rendered);
    assert_eq!(latest["watch 2 range"], [-1.0, 1.0]);
    assert!(latest["watch 2 mean"][0].abs() < 0.01, "{:?}", latest["watch 2 mean"]);
    assert_eq!(latest["watch 2 rms"], [1.0]);
    assert_eq!(latest["watch 2 peak"], [1.0]);
    let frequency = latest["watch 2 crossings"][1];
    assert!((frequency - 1000.0).abs() < 5.0, "{frequency}");
    // Inside its range, and every value a number.
    assert_eq!(latest["watch 2 faults"], [0.0, 0.0]);
    assert_eq!(latest["watch 2 small"], [0.0, 0.0]);
    // The reset set anew halfway: what is told after is of the last half second alone.
    let reset = module.port(1);
    let rendered = render(
        &document,
        CONFIG,
        &[48_000],
        &[Event { at: 24_000, played: Played::Rest { input: reset, value: 64.0 + 2.0 } }],
    );
    let seconds = watched(&rendered)["watch 2 time"][0];
    assert!(seconds < 0.51, "{seconds}");
    // Without the reset, the whole second.
    assert!(latest["watch 2 time"][0] > 0.9);
}

#[test]
fn an_array_begins_as_its_values_say_and_filters_as_written() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(300.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    // h the coefficients, line a delay of its own, at where it is.
    whole(&mut document, module, "variables", 5);
    choose(&mut document, module, "variable 3 type", 5);
    whole(&mut document, module, "variable 3 length", 3);
    set(&mut document, module, "variable 3 values", protocol::SettingChange::Text { text: "0.5, 0.25, 0.25".into() })
        .unwrap();
    choose(&mut document, module, "variable 4 type", 5);
    whole(&mut document, module, "variable 4 length", 3);
    code(&mut document, module, "v5 = v5 + 1; v4[v5] = x\ny = 0\nfor k in 0..3\n  y += v3[k] * v4[v5 - k]\nend")
        .unwrap();
    let x = heard(&document, square.port(0), 500);
    let at = |k: usize, back: usize| if k >= back { x[k - back] } else { 0.0 };
    let expected: Vec<f32> = (0..x.len()).map(|k| 0.0 + 0.5 * at(k, 0) + 0.25 * at(k, 1) + 0.25 * at(k, 2)).collect();
    assert_same_bits(&heard(&document, module.port(0), 500), &expected);
    // Values that are not numbers say so.
    set(&mut document, module, "variable 3 values", protocol::SettingChange::Text { text: "0.5, half".into() })
        .unwrap();
    assert_eq!(code_setting(&document, module).1.as_deref(), Some("v3's values: \"half\" is not a number"));
}

#[test]
fn channels_together_hear_both_sides_at_once() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(300.0).shaped(Shape::Square));
    let pan = document.add(Pan { pan: -1.0 });
    let module = add_code(&mut document);
    document.connect(square.port(0), pan.port(Pan::AUDIO)).unwrap();
    document.connect(pan.port(0), module.port(0)).unwrap();
    choose(&mut document, module, "channels", 1);
    assert!(code_setting(&document, module).1.is_some(), "y = x is two channels now");
    // The sides crossed over: what came in on the left goes out on the right.
    code(&mut document, module, "y.left = x.right\ny.right = x.left").unwrap();
    let output = document.output();
    document.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&document, CONFIG, &[256], &[]);
    assert!(rendered.left.iter().all(|&s| s == 0.0));
    assert!(rendered.right.iter().any(|&s| s != 0.0));
}

fn spectrum(document: &mut Document, module: ModuleId, text: &str) -> Result<(), String> {
    set(document, module, "spectrum", protocol::SettingChange::Code { text: text.into(), library: Vec::new() })
}

#[test]
fn a_spectrum_gives_the_sound_back_as_it_came_a_window_and_a_hop_late_and_says_so() {
    let mut document = Document::new();
    let saw = document.add(Oscillator::hertz(220.0).shaped(Shape::Saw));
    let module = add_code(&mut document);
    document.connect(saw.port(0), module.port(0)).unwrap();
    // 1024 samples a window.
    choose(&mut document, module, "window", 2);
    spectrum(&mut document, module, "mag = mag").unwrap();
    // A window and a hop: 1024 and 256.
    let late = 1280;
    assert_eq!(document.module(module).unwrap().latency(&CONFIG), late);
    let x = heard(&document, saw.port(0), 8000);
    let y = heard(&document, module.port(0), 8000);
    // Heard alone, the oscillator is not late: so y is x a window and a hop on.
    for k in 3000..8000 {
        assert!((y[k] - x[k - late]).abs() < 1e-3, "at {k}: {} and {}", y[k], x[k - late]);
    }
}

#[test]
fn a_spectrum_that_keeps_what_is_below_a_frequency_is_a_steep_low_pass() {
    let mut document = Document::new();
    let low = document.add(Oscillator::hertz(300.0));
    let high = document.add(Oscillator::hertz(6000.0));
    let module = add_code(&mut document);
    document.connect(low.port(0), module.port(0)).unwrap();
    document.connect(high.port(0), module.port(0)).unwrap();
    spectrum(&mut document, module, "mag = if(f < 2000, mag, 0)").unwrap();
    let alone = heard(&document, low.port(0), 12_000);
    let y = heard(&document, module.port(0), 12_000);
    let late = 2048 + 512;
    let error: f32 = (6000..12_000).map(|k| (y[k] - alone[k - late]).powi(2)).sum::<f32>() / 6000.0;
    assert!(error.sqrt() < 0.01, "{}", error.sqrt());
}

#[test]
fn a_spectrum_is_refused_in_its_own_words_and_its_names_are_its_own() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    assert_eq!(
        spectrum(&mut document, module, "mag = f"),
        Err("spectrum, line 1: mag is a plain number, and f is in hz".into())
    );
    // A bin's memory of the window before, in an array of the spectrum's own: a freeze.
    whole(&mut document, module, "variables", 3);
    choose(&mut document, module, "variable 3 type", 5);
    whole(&mut document, module, "variable 3 length", 1025);
    assert_eq!(spectrum(&mut document, module, "v3[bin] = if(v3[bin] > 0, v3[bin], mag)\nmag = v3[bin]"), Ok(()));
    set(&mut document, module, "variable 3 name", protocol::SettingChange::Text { text: "mag".into() }).unwrap();
    assert_eq!(
        code_setting(&document, module).1.as_deref(),
        Some("spectrum: mag is a name of the spectrum's own; give the variable another")
    );
}

/// A spectral chorus: every bin's frequency moved a little, up and down, by a slow wave of its
/// own, the phase each bin is moved by kept in an array from window to window. It compiles as
/// written for the player, and gives a sound about as loud as the one that came in, but not it.
#[test]
fn a_spectral_chorus_moves_every_bin_its_own_way() {
    let mut document = Document::new();
    let saw = document.add(Oscillator::hertz(220.0).shaped(Shape::Saw));
    let module = add_code(&mut document);
    document.connect(saw.port(0), module.port(0)).unwrap();
    // depth and rate, inputs in hz; t, a state; turned, an array of a place for each bin.
    whole(&mut document, module, "variables", 5);
    let name = |document: &mut Document, k: usize, name: &str| {
        set(document, module, &format!("variable {k} name"), protocol::SettingChange::Text { text: name.into() })
            .unwrap();
    };
    name(&mut document, 3, "depth");
    name(&mut document, 4, "rate");
    name(&mut document, 5, "turned");
    for k in [3, 4] {
        choose(&mut document, module, &format!("variable {k} kind"), 0);
        choose(&mut document, module, &format!("variable {k} unit"), 1);
    }
    choose(&mut document, module, "variable 5 type", 5);
    whole(&mut document, module, "variable 5 length", 1025);
    whole(&mut document, module, "variables", 6);
    name(&mut document, 6, "t");
    document.set_rest(module.port(1), 3.0).unwrap();
    document.set_rest(module.port(2), 0.3).unwrap();
    let chorus = "# t counts windows: a 1025th of one a bin\n\
                  t = t + 1 / 1025\n\
                  seed = frac(sin(bin * 12.9898) * 43758.5453)\n\
                  # each bin's own wave, of up to depth hz\n\
                  moved = depth * sin(tau * (rate * t * 512 / sr + seed))\n\
                  # the cycles it turns by in a hop of 512, kept\n\
                  turned[bin] = frac(turned[bin] + moved * 512 / sr)\n\
                  phase = phase + tau * turned[bin]";
    spectrum(&mut document, module, chorus).unwrap();
    let x = heard(&document, saw.port(0), 24_000);
    let y = heard(&document, module.port(0), 24_000);
    let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
    let late = 2048 + 512;
    let (x, y) = (&x[8000 - late..24_000 - late], &y[8000..]);
    // Some 2 dB quieter: a sine is heard in three or four neighbouring bins, and each moved its
    // own way, they partly cancel as the windows are added up.
    assert!((rms(y) / rms(x) - 1.0).abs() < 0.3, "{} and {}", rms(y), rms(x));
    let apart: Vec<f32> = x.iter().zip(y).map(|(a, b)| a - b).collect();
    assert!(rms(&apart) > 0.05 * rms(x), "{}", rms(&apart));
}

#[test]
fn a_spectrum_knows_which_channel_it_is_of() {
    let mut document = Document::new();
    let saw = document.add(Oscillator::hertz(220.0).shaped(Shape::Saw));
    let module = add_code(&mut document);
    document.connect(saw.port(0), module.port(0)).unwrap();
    // The left kept, the right silenced.
    spectrum(&mut document, module, "mag = mag * (1 - channel)").unwrap();
    let output = document.output();
    document.connect(module.port(0), output.port(0)).unwrap();
    let rendered = render(&document, CONFIG, &[12_000], &[]);
    assert!(rendered.left[6000..].iter().any(|&s| s.abs() > 0.1));
    assert!(rendered.right[6000..].iter().all(|&s| s.abs() < 1e-4));
}

#[test]
fn rand_is_noise_the_same_every_time_from_its_seed() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    code(&mut document, module, "y = rand * 0.5").unwrap();
    let first = heard(&document, module.port(0), 4800);
    assert!(first.iter().all(|s| s.abs() <= 0.5) && first.iter().any(|&s| s > 0.2) && first.iter().any(|&s| s < -0.2));
    let mean = first.iter().sum::<f32>() / first.len() as f32;
    assert!(mean.abs() < 0.03, "{mean}");
    assert_same_bits(&heard(&document, module.port(0), 4800), &first);
    whole(&mut document, module, "seed", 2);
    assert_ne!(heard(&document, module.port(0), 4800), first);
}

#[test]
fn a_spectrum_on_bands_runs_once_a_band_and_does_it_to_every_bin_within() {
    let mut document = Document::new();
    let saw = document.add(Oscillator::hertz(220.0).shaped(Shape::Saw));
    let module = add_code(&mut document);
    document.connect(saw.port(0), module.port(0)).unwrap();
    choose(&mut document, module, "sections", 1);
    // Every band halved, by their names a band's.
    spectrum(&mut document, module, "mag = mag * 0.5 + band * 0 + f * 0 / sr").unwrap();
    let x = heard(&document, saw.port(0), 12_000);
    let y = heard(&document, module.port(0), 12_000);
    let late = 2048 + 512;
    for k in 6000..12_000 {
        assert!((y[k] - 0.5 * x[k - late]).abs() < 1e-3, "at {k}: {} and {}", y[k], x[k - late]);
    }
    // A band's number is band, not bin; and so many to an octave, ten octaves of them.
    assert_eq!(
        spectrum(&mut document, module, "mag = mag * bin"),
        Err("spectrum, line 1: there is no bin: nothing is declared or assigned by that name".into())
    );
    choose(&mut document, module, "bands per octave", 0);
    whole(&mut document, module, "variables", 3);
    choose(&mut document, module, "variable 3 type", 5);
    whole(&mut document, module, "variable 3 length", 10);
    assert_eq!(spectrum(&mut document, module, "v3[band] = mag; mag = mags[band]"), Ok(()));
}

#[test]
fn a_type_that_acts_as_it_is_assigned_is_set_saved_and_loaded() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    document.set_rest(module.port(0), 0.4).unwrap();
    // y folded within -0.5 to 0.5: 1.2 comes back to -0.2.
    choose(&mut document, module, "variable 2 type", 8);
    number(&mut document, module, "variable 2 low", -0.5);
    number(&mut document, module, "variable 2 high", 0.5);
    code(&mut document, module, "y = x * 3").unwrap();
    assert_eq!(code_setting(&document, module).1, None);
    let folded = heard(&document, module.port(0), 16)[15];
    assert!((folded + 0.2).abs() < 1e-6, "{folded}");
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&document, None)).unwrap();
    let module_loaded = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    assert_eq!(heard(&loaded, module_loaded.port(0), 16)[15], folded);
    // Slewed at 4800 a second, it climbs 0.1 a sample towards 1.2.
    choose(&mut document, module, "variable 2 type", 11);
    number(&mut document, module, "variable 2 rise", 4800.0);
    let slewed = heard(&document, module.port(0), 16);
    assert!((slewed[2] - 0.3).abs() < 1e-6 && (slewed[15] - 1.2).abs() < 1e-6, "{slewed:?}");
    // A smoothed release left alone follows its time, saved and loaded.
    choose(&mut document, module, "variable 2 type", 4);
    number(&mut document, module, "variable 2 time", 0.5);
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&document, None)).unwrap();
    let module_loaded = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    let mut loaded = loaded;
    number(&mut loaded, module_loaded, "variable 2 time", 0.25);
    let release = loaded.module(module_loaded).unwrap().settings().into_iter().find(|s| s.name == "variable 2 release");
    assert!(matches!(release.unwrap().value, SettingValue::Number { value, .. } if value == 0.25));
}

#[test]
fn a_trigger_counts_a_square_and_noise_plays_from_its_seed() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(1000.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    // x a trigger, rising past 0.5: a thousand a second, ten in 10 ms.
    choose(&mut document, module, "variable 1 type", 16);
    code(&mut document, module, "y += x").unwrap();
    assert_eq!(code_setting(&document, module).1, None);
    let counted = heard(&document, module.port(0), 480)[479];
    assert!((9.0..=10.0).contains(&counted), "{counted}");
    // y pink noise: read only, the same every time.
    choose(&mut document, module, "variable 2 type", 17);
    choose(&mut document, module, "variable 2 distribution", 2);
    assert_eq!(
        code(&mut document, module, "y = x").unwrap_err(),
        "line 1: y is noise, drawn afresh each sample, and is read only"
    );
    code(&mut document, module, "z = x").unwrap();
    let noise = heard(&document, module.port(0), 4800);
    assert!(noise.iter().any(|&v| v != 0.0));
    assert_same_bits(&heard(&document, module.port(0), 4800), &noise);
}

#[test]
fn a_measured_value_is_the_rms_of_a_square() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(1000.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    // y the RMS of the last 480 samples, ten cycles: a square's is its height.
    choose(&mut document, module, "variable 2 type", 18);
    choose(&mut document, module, "variable 2 statistic", 1);
    whole(&mut document, module, "variable 2 length", 480);
    assert_eq!(code_setting(&document, module).1, None);
    let rms = heard(&document, module.port(0), 2000)[1999];
    let peak = heard(&document, square.port(0), 2000).iter().fold(0.0f32, |a, &b| a.max(b.abs()));
    assert!((rms - peak).abs() < 0.02 * peak, "{rms} for {peak}");
}

#[test]
fn an_array_of_rows_and_columns_of_phases_is_set_and_read_between_its_places() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    whole(&mut document, module, "variables", 3);
    // v3 an array of 2 rows of 2 columns, its places phases, read between them by a line.
    choose(&mut document, module, "variable 3 type", 5);
    whole(&mut document, module, "variable 3 length", 2);
    whole(&mut document, module, "variable 3 columns", 2);
    choose(&mut document, module, "variable 3 elements", 1);
    set(
        &mut document,
        module,
        "variable 3 values",
        protocol::SettingChange::Text { text: "0, 0.5, 0.25, 0.75".into() },
    )
    .unwrap();
    code(&mut document, module, "v3[1, 1] = 1.5\ny = v3[0.5, 0.5]").unwrap();
    assert_eq!(code_setting(&document, module).1, None);
    // 1.5 as a phase is 0.5: the four are 0, 0.5, 0.25, and 0.5, and half way among them 0.3125.
    let read = heard(&document, module.port(0), 4)[3];
    assert!((read - 0.3125).abs() < 1e-6, "{read}");
}

#[test]
fn a_complex_state_rings_as_a_resonator() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    whole(&mut document, module, "variables", 3);
    // v3 complex, struck once by x's first sample and ringing at a 48th of the rate, 1 kHz.
    choose(&mut document, module, "variable 3 type", 19);
    document.set_rest(module.port(0), 1.0).unwrap();
    code(&mut document, module, "v3 = v3 * polar(0.999, tau * 1000 / sr) + x * (x[n-1] == 0)\ny = v3.re").unwrap_err();
    choose(&mut document, module, "variable 1 type", 1);
    whole(&mut document, module, "variable 1 history", 1);
    code(&mut document, module, "v3 = v3 * polar(0.999, tau * 1000 / sr) + x * (x[n-1] == 0)\ny = v3.re").unwrap();
    let rung = heard(&document, module.port(0), 96);
    // Twice round in 96 samples, falling 0.999 a sample: cos of its turn times its decay.
    for (k, &got) in rung.iter().enumerate() {
        let expected = 0.999f32.powi(k as i32) * (std::f32::consts::TAU * k as f32 / 48.0).cos();
        assert!((got - expected).abs() < 1e-4, "sample {k}: {got} for {expected}");
    }
}

fn code_using(document: &mut Document, module: ModuleId, text: &str, files: &[(&str, &str)]) -> Result<(), String> {
    let library = files.iter().map(|(name, text)| protocol::CodeFile { name: (*name).into(), text: (*text).into() });
    set(document, module, "code", protocol::SettingChange::Code { text: text.into(), library: library.collect() })
}

fn library_of(document: &Document, module: ModuleId) -> Vec<(String, String)> {
    let setting = document.module(module).unwrap().settings().into_iter().find(|s| s.name == "library").unwrap();
    match setting.value {
        SettingValue::Text { text } => calmsynth_engine::modules::library_from(&text),
        _ => panic!("the library is text"),
    }
}

#[test]
fn a_library_sent_with_code_is_kept_saved_and_loaded_and_what_is_not_used_let_go() {
    let mut document = Document::new();
    let module = add_code(&mut document);
    document.set_rest(module.port(0), 0.5).unwrap();
    let files = [
        ("twice", "#! use add\nfn twice(v)\n return add(v, v)\nend"),
        ("add", "fn add(a, b)\n return a + b\nend"),
        ("spare", ""),
    ];
    code_using(&mut document, module, "#! use twice\ny = twice(x)", &files).unwrap();
    let names: Vec<String> = library_of(&document, module).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["twice", "add"]);
    assert_eq!(heard(&document, module.port(0), 4)[3], 1.0);
    // Saved and loaded, it plays from the copy it keeps, and code sent again without the files
    // still finds them there.
    let mut loaded = calmsynth_patchfile::load(&calmsynth_patchfile::save(&document, None)).unwrap();
    let module_loaded = loaded.modules().find(|(_, spec)| spec.name() == "DSP code").unwrap().0;
    assert_eq!(heard(&loaded, module_loaded.port(0), 4)[3], 1.0);
    code(&mut loaded, module_loaded, "#! use twice\ny = twice(twice(x))").unwrap();
    assert_eq!(heard(&loaded, module_loaded.port(0), 4)[3], 2.0);
    // Used no more, they are let go; and a file the module has not is said.
    code(&mut loaded, module_loaded, "y = x").unwrap();
    assert!(library_of(&loaded, module_loaded).is_empty());
    assert_eq!(
        code(&mut loaded, module_loaded, "#! use twice\ny = twice(x)").unwrap_err(),
        "line 1: twice is used, and the module's library has no file of that name"
    );
}

#[test]
fn a_code_module_saved_as_a_ccm_file_and_loaded_is_the_same_and_its_wiring_follows_its_names() {
    let mut document = Document::new();
    let square = document.add(Oscillator::hertz(220.0).shaped(Shape::Square));
    let module = add_code(&mut document);
    document.connect(square.port(0), module.port(0)).unwrap();
    whole(&mut document, module, "variables", 5);
    // x in, y out; cutoff an input in hz resting at 900; an array of phases; a measured output.
    set(&mut document, module, "variable 3 name", protocol::SettingChange::Text { text: "cutoff".into() }).unwrap();
    choose(&mut document, module, "variable 3 kind", 0);
    choose(&mut document, module, "variable 3 unit", 1);
    document.set_rest(module.port(1), 900.0).unwrap();
    set(&mut document, module, "variable 4 name", protocol::SettingChange::Text { text: "bank".into() }).unwrap();
    choose(&mut document, module, "variable 4 type", 5);
    whole(&mut document, module, "variable 4 length", 4);
    choose(&mut document, module, "variable 4 elements", 1);
    set(&mut document, module, "variable 4 values", protocol::SettingChange::Text { text: "0.1, 0.2".into() }).unwrap();
    set(&mut document, module, "variable 5 name", protocol::SettingChange::Text { text: "level".into() }).unwrap();
    choose(&mut document, module, "variable 5 kind", 2);
    choose(&mut document, module, "variable 5 type", 18);
    choose(&mut document, module, "variable 5 statistic", 1);
    choose(&mut document, module, "oversampling", 1);
    code(&mut document, module, "bank[0] = bank[0] + cutoff / sr\ny = x * sin(tau * bank[0])\nlevel = y").unwrap();
    let text = calmsynth_editing::code_file(&document, module).unwrap();
    assert_eq!(
        text,
        "#! calmsynth code 1\n#! oversampling 2 times\n#! input x\n#! output y\n#! input cutoff: hz, rest 900\n\
         #! state bank: array, length 4, elements phase, values 0.1, 0.2\n\
         #! output level: measured, statistic rms\n\
         bank[0] = bank[0] + cutoff / sr\ny = x * sin(tau * bank[0])\nlevel = y\n"
    );
    let before = heard(&document, module.port(0), 2000);
    // Loaded into a new module whose variables are in another order: x is its second input.
    let mut other = Document::new();
    let square = other.add(Oscillator::hertz(220.0).shaped(Shape::Square));
    let fresh = add_code(&mut other);
    other.connect(square.port(0), fresh.port(0)).unwrap();
    let reordered = text.replace(
        "#! input x\n#! output y\n#! input cutoff: hz, rest 900\n",
        "#! input cutoff: hz, rest 900\n#! output y\n#! input x\n",
    );
    let path = std::env::temp_dir().join("calmsynth-reordered.ccm");
    std::fs::write(&path, &reordered).unwrap();
    calmsynth_editing::edit(
        &mut other,
        protocol::Command::LoadCode {
            module: fresh.number(),
            path: path.to_string_lossy().into(),
            library: Vec::new(),
        },
    )
    .unwrap();
    // The square goes to x, wherever it is now, and cutoff rests where the file says.
    let into: Vec<usize> = other.connections().filter(|(_, c)| c.to.module == fresh).map(|(_, c)| c.to.port).collect();
    assert_eq!(into, [1]);
    assert_eq!(other.rest(fresh.port(0)), Some(900.0));
    assert_same_bits(&heard(&other, fresh.port(0), 2000), &before);
    assert_eq!(calmsynth_editing::code_file(&other, fresh).unwrap(), reordered);
}

#[test]
fn what_is_wrong_with_a_ccm_file_is_said_by_its_line() {
    let refused = |text: &str| {
        calmsynth_patchfile::ccm::parse(text)
            .and_then(|ccm| calmsynth_patchfile::ccm::build(&ccm).map(drop))
            .unwrap_err()
    };
    assert_eq!(refused("#! calmsynth code 2"), "line 1: this is a file of version 2, newer than this CalmSynth reads");
    assert_eq!(
        refused("y = x\n#! wobble 3"),
        "line 2: \"#! wobble 3\" is not a variable, a setting of the module, spectrum, or use"
    );
    assert_eq!(
        refused("#! input x: spicy"),
        "line 1: \"spicy\" is not a type, a unit, rest, or a variable's setting and a value"
    );
    assert_eq!(refused("#! state s: rest 3"), "line 1: s is not an input, and rests nowhere");
    assert_eq!(refused("#! input x: time soon"), "line 1: time: \"soon\" is not a number");
    assert_eq!(
        refused("#! oversampling 3 times"),
        "line 1: oversampling: \"3 times\" is not one of none, 2 times, 4 times, 8 times"
    );
    // The spectrum follows its line, and #! use stays with the code it is in.
    let ccm = calmsynth_patchfile::ccm::parse("#! use a\ny = x\n#! spectrum\n#! use b\nmag = mag").unwrap();
    assert_eq!((ccm.code.as_str(), ccm.spectrum.as_str()), ("#! use a\ny = x", "#! use b\nmag = mag"));
}

#[test]
fn a_library_file_is_found_beside_the_code_then_in_the_library_and_never_above() {
    let top = std::env::temp_dir().join("calmsynth-library-places");
    let beside = top.join("patches");
    let library = top.join("library");
    std::fs::create_dir_all(beside.join("filters")).unwrap();
    std::fs::create_dir_all(&library).unwrap();
    // Above both: never looked in (Rory, 4 November 2026).
    std::fs::write(top.join("above.ccm"), "fn above()\n return 0\nend").unwrap();
    // In both: the one beside the code is taken.
    std::fs::write(beside.join("near.ccm"), "#! use shared\nfn near()\n return one()\nend").unwrap();
    std::fs::write(library.join("near.ccm"), "fn near()\n return 0\nend").unwrap();
    // In the library alone, used by a file found beside the code.
    std::fs::write(library.join("shared.ccm"), "fn one()\n return 1\nend").unwrap();
    // Through a folder of the place it is in.
    std::fs::write(beside.join("filters").join("ladder.ccm"), "fn ladder()\n return 2\nend").unwrap();
    let found =
        calmsynth_patchfile::read_library("#! use near, filters/ladder, above", &[beside.as_path(), library.as_path()]);
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["near", "shared", "filters/ladder"]);
    assert!(found[0].1.contains("one()"));
    // A library file is not found from a folder below it.
    let below = calmsynth_patchfile::read_library("#! use above", &[beside.as_path()]);
    assert!(below.is_empty());
    std::fs::remove_dir_all(&top).unwrap();
}
