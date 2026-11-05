//! Importing DX7 voices onto the DX7 flow (flows/dx7.calmflow): docs/cli/import-dx7.md. A voice
//! becomes the steps that insert the flow and set its numbers to the voice's, each one of the
//! command line's own edits, with a report of what was made and what was left as it was.

use calmsynth_serum::import::Step;

use crate::{Voice, at, op};

/// The DX7 flow, as flows/dx7.py makes it; the import writes it where the patch can find it.
pub const FLOW: &str = include_str!("../../flows/dx7.calmflow");

/// The kit and the LFO within the flow.
pub const KIT: &str = "dx7 kit";
pub const LFO: &str = "dx7 lfo";

/// What an import makes: its steps, the batch lines that do the same, and the report.
pub struct Made {
    pub steps: Vec<Step>,
    pub batch: Vec<String>,
    pub report: Vec<String>,
}

const CURVES: [&str; 4] = ["-LIN", "-EXP", "+EXP", "+LIN"];
const WAVES: [&str; 6] = ["triangle", "saw down", "saw up", "square", "sine", "sample and hold"];

/// The steps that make a patch of `voice` on the saw patch: the patch named for the voice, its
/// saw taken away, the DX7 flow inserted from `flow_file`, and every number of the voice set.
pub fn import(voice: &Voice, flow_file: &str) -> Made {
    let mut steps = Vec::new();
    let name = voice.name();
    steps.push(Step::Name(if name.is_empty() { "DX7 voice".into() } else { name.clone() }));
    steps.push(Step::Remove("waves1".into()));
    steps.push(Step::InsertFlow { file: flow_file.into() });
    let set = |steps: &mut Vec<Step>, module: &str, input: String, value: f64| {
        steps.push(Step::Set { module: module.into(), input, value });
    };
    // A choice control, by its option's number from 1.
    let choose = |steps: &mut Vec<Step>, label: String, option: u8| {
        steps.push(Step::Set {
            module: format!("dx7 {label}"),
            input: "choice".into(),
            value: f64::from(option) + 1.0,
        });
    };
    for n in 1..=6 {
        let o = voice.operator(n);
        let p = |part: &str| format!("operator {n} {part}");
        choose(&mut steps, p("oscillator mode"), o[op::MODE]);
        set(&mut steps, KIT, p("frequency coarse"), f64::from(o[op::COARSE]));
        set(&mut steps, KIT, p("frequency fine"), f64::from(o[op::FINE]));
        set(&mut steps, KIT, p("detune"), f64::from(o[op::DETUNE]) - 7.0);
        for i in 0..4 {
            set(&mut steps, KIT, p(&format!("EG rate {}", i + 1)), f64::from(o[op::RATE + i]));
        }
        for i in 0..4 {
            set(&mut steps, KIT, p(&format!("EG level {}", i + 1)), f64::from(o[op::LEVEL + i]));
        }
        set(&mut steps, KIT, p("break point"), f64::from(o[op::BREAK_POINT]));
        choose(&mut steps, p("left curve"), o[op::LEFT_CURVE]);
        choose(&mut steps, p("right curve"), o[op::RIGHT_CURVE]);
        set(&mut steps, KIT, p("left depth"), f64::from(o[op::LEFT_DEPTH]));
        set(&mut steps, KIT, p("right depth"), f64::from(o[op::RIGHT_DEPTH]));
        set(&mut steps, KIT, p("rate scaling"), f64::from(o[op::RATE_SCALING]));
        set(&mut steps, KIT, p("output level"), f64::from(o[op::OUTPUT_LEVEL]));
        set(&mut steps, KIT, p("velocity sensitivity"), f64::from(o[op::VELOCITY_SENSITIVITY]));
        set(&mut steps, KIT, p("amplitude modulation sensitivity"), f64::from(o[op::AMPLITUDE_SENSITIVITY]));
    }
    let d = &voice.data;
    set(&mut steps, KIT, "algorithm".into(), f64::from(d[at::ALGORITHM]) + 1.0);
    set(&mut steps, KIT, "feedback".into(), f64::from(d[at::FEEDBACK]));
    choose(&mut steps, "oscillator key sync".into(), d[at::KEY_SYNC]);
    set(&mut steps, KIT, "pitch".into(), f64::from(d[at::TRANSPOSE]) - 24.0);
    for i in 0..4 {
        set(&mut steps, KIT, format!("pitch EG rate {}", i + 1), f64::from(d[at::PITCH_RATE + i]));
        set(&mut steps, KIT, format!("pitch EG level {}", i + 1), f64::from(d[at::PITCH_LEVEL + i]));
    }
    choose(&mut steps, "LFO wave".into(), d[at::LFO_WAVE]);
    set(&mut steps, LFO, "speed".into(), f64::from(d[at::LFO_SPEED]));
    set(&mut steps, LFO, "delay".into(), f64::from(d[at::LFO_DELAY]));
    set(&mut steps, KIT, "LFO pitch modulation depth".into(), f64::from(d[at::LFO_PITCH_DEPTH]));
    set(&mut steps, KIT, "LFO amplitude modulation depth".into(), f64::from(d[at::LFO_AMPLITUDE_DEPTH]));
    choose(&mut steps, "LFO key sync".into(), d[at::LFO_SYNC]);
    set(&mut steps, KIT, "LFO pitch modulation sensitivity".into(), f64::from(d[at::PITCH_SENSITIVITY]));

    let carriers: Vec<String> = (1..=6).filter(|&n| carrier(d[at::ALGORITHM], n)).map(|n| n.to_string()).collect();
    let mut report = vec![format!(
        "{}: algorithm {}, carriers {}, feedback {}, LFO {} at speed {}.",
        if name.is_empty() { "The voice" } else { &name },
        d[at::ALGORITHM] + 1,
        carriers.join(", "),
        d[at::FEEDBACK],
        WAVES[usize::from(d[at::LFO_WAVE]).min(5)],
        d[at::LFO_SPEED],
    )];
    let curves: Vec<String> = (1..=6)
        .filter(|&n| voice.operator(n)[op::LEFT_DEPTH] > 0 || voice.operator(n)[op::RIGHT_DEPTH] > 0)
        .map(|n| {
            let o = voice.operator(n);
            format!(
                "operator {n} {} {} left, {} {} right",
                CURVES[usize::from(o[op::LEFT_CURVE])],
                o[op::LEFT_DEPTH],
                CURVES[usize::from(o[op::RIGHT_CURVE])],
                o[op::RIGHT_DEPTH]
            )
        })
        .collect();
    if !curves.is_empty() {
        report.push(format!("Keyboard level scaling: {}.", curves.join("; ")));
    }
    report.push("Left as the flow has them: the modulation wheel and aftertouch, which are the DX7's function settings and not in a voice.".into());
    let batch = steps.iter().map(Step::line).collect();
    Made { steps, batch, report }
}

/// Whether operator `n` is a carrier in algorithm `algorithm`, from 0, as the kit routes it.
fn carrier(algorithm: u8, n: usize) -> bool {
    calmsynth_engine::modules::dx7::algorithm(usize::from(algorithm) + 1).carriers & (1 << (n - 1)) != 0
}

/// A voice's file name within a bank's folder: its number and its name, with what a file name
/// cannot hold taken out.
pub fn file_name(number: usize, voice: &Voice) -> String {
    let name: String = voice
        .name()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || " -_.,+()".contains(c) { c } else { ' ' })
        .collect();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() { format!("{number:02}.calmsynth") } else { format!("{number:02} {name}.calmsynth") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_carriers_are_the_dx7s() {
        // Algorithm 1: 1 and 3; 5: 1, 3, 5; 32: all six.
        let carriers = |a: u8| (1..=6).filter(|&n| carrier(a, n)).collect::<Vec<_>>();
        assert_eq!(carriers(0), vec![1, 3]);
        assert_eq!(carriers(4), vec![1, 3, 5]);
        assert_eq!(carriers(18), vec![1, 4, 5]);
        assert_eq!(carriers(31), vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_voice_sets_every_number_and_choice() {
        let made = import(&Voice::init(), "dx7.calmflow");
        // Name, remove, insert, then 6 operators of 21 and the voice's 19.
        assert_eq!(made.steps.len(), 3 + 6 * 21 + 19);
        assert_eq!(made.batch[2], "insert-flow \"dx7.calmflow\"");
        assert!(made.batch.contains(&"set \"dx7 kit\" \"operator 1 output level\" -- 99".to_string()));
        assert!(made.batch.contains(&"set \"dx7 operator 3 left curve\" \"choice\" -- 1".to_string()));
        assert!(made.batch.contains(&"set \"dx7 kit\" \"pitch\" -- 0".to_string()));
    }

    #[test]
    fn every_step_names_a_module_and_input_of_the_flow() {
        let saved = calmsynth_patchfile::from_text(FLOW).unwrap();
        let flow = calmsynth_patchfile::load(&saved).unwrap();
        let made = import(&Voice::init(), "dx7.calmflow");
        for step in &made.steps {
            if let Step::Set { module, input, .. } = step {
                let (id, _) = flow
                    .modules()
                    .find(|(id, _)| flow.name(*id) == Some(module.as_str()))
                    .unwrap_or_else(|| panic!("no module {module}"));
                let spec = flow.module(id).unwrap();
                assert!(spec.inputs().iter().any(|i| i.name == input), "{module} has no input {input}");
            }
        }
    }

    #[test]
    fn a_file_name_keeps_what_a_file_name_can_hold() {
        let mut voice = Voice::init();
        voice.data[at::NAME..].copy_from_slice(b"E.PIANO 1/");
        assert_eq!(file_name(11, &voice), "11 E.PIANO 1.calmsynth");
    }
}
