//! The minimixer (engine/src/minimixer.rs): at rest it is the module to the bit, played or not;
//! moved, the engine plays it as the reference does, in any blocks, per voice and for all; the
//! dry lines up with a late module; auto gain holds a driven distortion near the level of what
//! drives it; a rest set on a minimixer not yet played glides as any rest does; its rests and
//! connections follow it when a setting renumbers the module's own inputs; and a bypass passes
//! it by with the module.

use std::sync::Arc;

use calmsynth_engine::gestures;
use calmsynth_engine::minimixer::Role;
use calmsynth_engine::modules::{
    Distortion, DistortionShape, Filter, FilterTable, Multiband, NoteSignals, Oscillator, Oversampling, SummedVoices,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleId, ModuleSpec, Planner, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

/// The module's own index for its minimixer's input of `role`.
fn port(patch: &Document, module: ModuleId, role: Role) -> usize {
    patch.module(module).unwrap().minimixer().unwrap().port(role).expect("the module has the input")
}

fn set(patch: &mut Document, module: ModuleId, role: Role, value: f32) {
    let port = port(patch, module, role);
    patch.set_rest(module.port(port), value).unwrap();
}

/// A saw for all voices into `module`, into the output.
fn through(module: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(220.0));
    let module = patch.add(module);
    let output = patch.output();
    patch.connect(saw.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

/// A saw for every voice into `module`, into the voice sum, into the output.
fn voiced(module: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let saw = patch.add(Oscillator::ratio(1.0));
    let module = patch.add(module);
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(note.port(NoteSignals::PITCH), saw.port(Oscillator::PITCH)).unwrap();
    patch.connect(saw.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn linear_filter_table() -> Arc<dyn ModuleSpec> {
    FilterTable::default().with_setting("phase mode", &SettingChange::Choice(1)).unwrap()
}

fn driven() -> Distortion {
    Distortion {
        shape: DistortionShape::Soft,
        drive: 24.0,
        bias: 0.0,
        mix: 1.0,
        oversampling: Oversampling::Four,
        amount: 0.5,
    }
}

#[test]
fn a_minimixer_at_rest_is_the_module_to_the_bit_whether_or_not_it_is_played() {
    let played = [pressed(0, 60), pressed(300, 64)];
    let cases: Vec<(Document, ModuleId)> = vec![
        through(Filter::low_pass(1200.0)),
        through(driven()),
        voiced(Filter::low_pass(800.0)),
        {
            let mut patch = Document::new();
            let saw = patch.add(Oscillator::hertz(220.0));
            let table = patch.add_named(linear_filter_table(), "table1".into());
            let output = patch.output();
            patch.connect(saw.port(0), table.port(0)).unwrap();
            patch.connect(table.port(0), output.port(0)).unwrap();
            (patch, table)
        },
        // An oscillator has the output's alone.
        {
            let mut patch = Document::new();
            let saw = patch.add(Oscillator::hertz(220.0));
            let output = patch.output();
            patch.connect(saw.port(0), output.port(0)).unwrap();
            (patch, saw)
        },
    ];
    for (patch, module) in cases {
        assert!(patch.minimixer_in_use(module).is_none());
        let plain = render(&patch, CONFIG, &[2000], &played);
        let mut mixed = patch.clone();
        assert!(mixed.play_minimixer(module));
        assert!(mixed.minimixer_in_use(module).is_some());
        let heard = render(&mixed, CONFIG, &[2000], &played);
        assert_eq!(heard.latency, plain.latency);
        assert_same_bits(&heard.both(), &plain.both());
        // Set where it starts, it is still at rest.
        let mut set_back = patch.clone();
        set(&mut set_back, module, Role::OutputDb, 0.0);
        assert!(set_back.minimixer_in_use(module).is_none());
    }
}

/// Every input of the minimixer moved, and its output amplitude modulated by an LFO.
fn moved(patch: &mut Document, module: ModuleId) {
    set(patch, module, Role::InputAmplitude, 0.7);
    set(patch, module, Role::InputDb, 6.0);
    set(patch, module, Role::InputPan, 0.3);
    set(patch, module, Role::DryAmplitude, 0.5);
    set(patch, module, Role::DryDb, -6.0);
    set(patch, module, Role::WetAmplitude, 0.8);
    set(patch, module, Role::WetDb, 1.0);
    set(patch, module, Role::AutoGain, 1.0);
    set(patch, module, Role::OutputAmplitude, 0.9);
    set(patch, module, Role::OutputDb, -2.0);
    set(patch, module, Role::OutputPan, -0.4);
    let lfo = patch.add(Oscillator::hertz(3.0));
    let amplitude = port(patch, module, Role::OutputAmplitude);
    gestures::connect(patch, lfo.port(0), module.port(amplitude)).unwrap();
}

#[test]
fn the_engine_plays_a_minimixer_as_the_reference_does() {
    let played = [pressed(0, 60), pressed(200, 67), pressed(900, 72)];
    for (mut patch, module) in [through(Filter::low_pass(1200.0)), through(driven()), voiced(Filter::low_pass(900.0))] {
        moved(&mut patch, module);
        assert!(patch.minimixer_in_use(module).is_some());
        let whole = render(&patch, CONFIG, &[1500], &played).both();
        let cut = render(&patch, CONFIG, &[1, 31, 64, 7, 97, 300, 1000], &played).both();
        assert_same_bits(&cut, &whole);
        let [left, right] = render_one_sample_at_a_time(&patch, CONFIG, 1500, &played);
        assert_same_bits(&[left, right].concat(), &whole);
        // Not silent, and not the module as it was.
        let mut plain = patch.clone();
        for role in patch.module(module).unwrap().minimixer().unwrap().roles {
            let port = port(&patch, module, role);
            let rest = patch.module(module).unwrap().inputs()[port].rest;
            plain.set_rest(module.port(port), rest).unwrap();
        }
        assert!(whole.iter().any(|&sample| sample != 0.0));
        assert_ne!(render(&plain, CONFIG, &[1500], &played).both(), whole);
    }
}

#[test]
fn the_dry_lines_up_with_a_late_module() {
    // The dry alone, upside down, against the saw straight: the planner pads the straight to
    // arrive as late as the module, and the dry is padded the same, so they cancel.
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(220.0));
    let table = patch.add_named(linear_filter_table(), "table1".into());
    let output = patch.output();
    patch.connect(saw.port(0), table.port(0)).unwrap();
    patch.connect(table.port(0), output.port(0)).unwrap();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    set(&mut patch, table, Role::WetAmplitude, 0.0);
    set(&mut patch, table, Role::DryAmplitude, 1.0);
    set(&mut patch, table, Role::OutputAmplitude, -1.0);
    let rendered = render(&patch, CONFIG, &[3000, 1, 999], &[]);
    assert!(rendered.latency > 0);
    assert!(rendered.both().iter().all(|&sample| sample == 0.0));
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn auto_gain_keeps_a_driven_distortion_near_the_level_of_what_drives_it() {
    let (patch, distortion) = through(driven());
    let saw = render(
        &{
            let mut alone = Document::new();
            let saw = alone.add(Oscillator::hertz(220.0));
            let output = alone.output();
            alone.connect(saw.port(0), output.port(0)).unwrap();
            alone
        },
        CONFIG,
        &[24_000],
        &[],
    )
    .left;
    let loud = render(&patch, CONFIG, &[24_000], &[]).left;
    let mut matched = patch.clone();
    set(&mut matched, distortion, Role::AutoGain, 1.0);
    let held = render(&matched, CONFIG, &[24_000], &[]).left;
    let db = |samples: &[f32]| 20.0 * rms(&samples[12_000..]).log10();
    let (saw, loud, held) = (db(&saw), db(&loud), db(&held));
    // Measured: the sine at -3.0 dB, driven at -0.2, held at -3.2.
    assert!(loud - saw > 2.0, "driven {loud} against {saw}");
    assert!((held - saw).abs() < 1.0, "held {held} against {saw}");
}

#[test]
fn a_rest_set_on_a_minimixer_not_yet_played_glides_as_any_rest_does() {
    // As the plugin does it: the minimixer played from now on by a new plan, with its rests where
    // they were, and then the rest set while playing, heard moving there.
    let (mut patch, filter) = through(Filter::low_pass(1200.0));
    let output_db = port(&patch, filter, Role::OutputDb);
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0; 1000], vec![0.0; 1000]);
    engine.process(&[], &mut left[..100], &mut right[..100]);
    assert!(!engine.set_rest(filter.port(output_db), -12.0), "not in the plan before it is played");
    assert!(patch.play_minimixer(filter));
    engine.install(planner.plan(&patch));
    assert!(engine.set_rest(filter.port(output_db), -12.0));
    patch.set_rest(filter.port(output_db), -12.0).unwrap();
    engine.process(&[], &mut left[100..1000], &mut right[100..1000]);

    let (mut straight, filter) = through(Filter::low_pass(1200.0));
    straight.play_minimixer(filter);
    let played = [Event { at: 100, played: Played::Rest { input: filter.port(output_db), value: -12.0 } }];
    assert_same_bits(&left, &render(&straight, CONFIG, &[1000], &played).left);
}

#[test]
fn a_setting_that_renumbers_the_modules_own_inputs_carries_the_minimixer() {
    let (mut patch, multiband) = through(Multiband::three());
    set(&mut patch, multiband, Role::OutputDb, -9.0);
    let lfo = patch.add(Oscillator::hertz(2.0));
    let pan = port(&patch, multiband, Role::OutputPan);
    patch.connect(lfo.port(0), multiband.port(pan)).unwrap();
    let five = patch.module(multiband).unwrap().with_setting("bands", &SettingChange::Whole(5)).unwrap();
    let own = five.own_inputs().len();
    patch.replace(multiband, five).unwrap();
    let output_db = port(&patch, multiband, Role::OutputDb);
    let pan = port(&patch, multiband, Role::OutputPan);
    assert!(output_db >= own && pan >= own);
    assert_eq!(patch.rest(multiband.port(output_db)), Some(-9.0));
    assert!(patch.connections().any(|(_, c)| c.from.module == lfo && c.to == multiband.port(pan)));
    // And back to two, fewer of its own.
    let two = patch.module(multiband).unwrap().with_setting("bands", &SettingChange::Whole(2)).unwrap();
    patch.replace(multiband, two).unwrap();
    assert_eq!(patch.rest(multiband.port(port(&patch, multiband, Role::OutputDb))), Some(-9.0));
}

#[test]
fn a_bypass_passes_the_minimixer_by_with_its_module() {
    let (mut patch, filter) = through(Filter::low_pass(300.0));
    set(&mut patch, filter, Role::OutputDb, -20.0);
    patch.set_bypassed(filter, true).unwrap();
    let mut saw = Document::new();
    let oscillator = saw.add(Oscillator::hertz(220.0));
    let output = saw.output();
    saw.connect(oscillator.port(0), output.port(0)).unwrap();
    assert_same_bits(&render(&patch, CONFIG, &[2000], &[]).both(), &render(&saw, CONFIG, &[2000], &[]).both());
}

#[test]
fn what_makes_sound_has_the_outputs_part_alone_though_it_takes_sound_in() {
    // The wavetable oscillator's copy FM is an input for sound, and a way of modulating it, not a
    // sound it works on; the sample and hold's is.
    use calmsynth_engine::kinds::kinds;
    let made = |key: &str| (kinds().iter().find(|kind| kind.key == key).unwrap().make)();
    let wavetable = made("wavetable");
    assert!(wavetable.own_inputs().iter().any(|input| input.audio));
    let shape = wavetable.minimixer().unwrap();
    assert_eq!(shape.input, None);
    assert_eq!(shape.roles, [Role::OutputAmplitude, Role::OutputDb, Role::OutputPan]);
    for key in ["mallet", "breath", "bow"] {
        assert_eq!(made(key).minimixer().unwrap().input, None, "{key}");
    }
    assert!(made("sample and hold").minimixer().unwrap().dry());
}
