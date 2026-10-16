//! Renders one voice of a sysex file through a classic FM kit under the DX7's laws, its inputs
//! resting at the voice's numbers, for measuring the kit against Dexed:
//! `cargo run --release -p calmsynth-dx7 --example kit_render -- <file.syx> <voice> <key> <velocity> <held seconds> <seconds> <out.wav>`.
//! KIT_GRIT=1 plays it with the Mark I's grit.

use calmsynth_dx7::{Voice, at, op, read};
use calmsynth_engine::modules::FmKit;
use calmsynth_engine::modules::dx7::Dx7Lfo;
use calmsynth_engine::{Document, EngineConfig, Event, Played};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = std::fs::read(&args[0]).expect("reading the file");
    let voices = read(&file).expect("reading the sysex").voices;
    let voice: &Voice = &voices[args[1].parse::<usize>().unwrap() - 1];
    let key: u8 = args[2].parse().unwrap();
    let velocity: f32 = args[3].parse::<f32>().unwrap() / 127.0;
    let rate = 48_000.0;
    let held = (args[4].parse::<f64>().unwrap() * rate) as usize;
    let length = (args[5].parse::<f64>().unwrap() * rate) as usize;
    let mut patch = Document::new();
    let grit = std::env::var("KIT_GRIT").is_ok_and(|v| v == "1");
    let kit = patch.add(FmKit { grit, ..FmKit::dx7() });
    let output = patch.output();
    patch.connect(kit.port(FmKit::AUDIO), output.port(0)).unwrap();
    let mut set = |port: Option<usize>, value: f32| {
        patch.set_rest(kit.port(port.expect("a port")), value).unwrap();
    };
    for n in 1..=6 {
        let o = voice.operator(n);
        let k = n - 1;
        let part = |name: &str| FmKit::dx7_operator_port(k, name);
        for i in 0..4 {
            set(part(&format!("EG rate {}", i + 1)), f32::from(o[op::RATE + i]));
            set(part(&format!("EG level {}", i + 1)), f32::from(o[op::LEVEL + i]));
        }
        set(part("break point"), f32::from(o[op::BREAK_POINT]));
        set(part("left depth"), f32::from(o[op::LEFT_DEPTH]));
        set(part("right depth"), f32::from(o[op::RIGHT_DEPTH]));
        set(part("left curve"), f32::from(o[op::LEFT_CURVE]));
        set(part("right curve"), f32::from(o[op::RIGHT_CURVE]));
        set(part("rate scaling"), f32::from(o[op::RATE_SCALING]));
        set(part("amplitude modulation sensitivity"), f32::from(o[op::AMPLITUDE_SENSITIVITY]));
        set(part("velocity sensitivity"), f32::from(o[op::VELOCITY_SENSITIVITY]));
        set(part("output level"), f32::from(o[op::OUTPUT_LEVEL]));
        set(part("oscillator mode"), f32::from(o[op::MODE]));
        set(part("frequency coarse"), f32::from(o[op::COARSE]));
        set(part("frequency fine"), f32::from(o[op::FINE]));
        set(part("detune"), f32::from(o[op::DETUNE]) - 7.0);
    }
    let d = &voice.data;
    let v = FmKit::dx7_voice_port;
    for i in 0..4 {
        set(v(&format!("pitch EG rate {}", i + 1)), f32::from(d[at::PITCH_RATE + i]));
        set(v(&format!("pitch EG level {}", i + 1)), f32::from(d[at::PITCH_LEVEL + i]));
    }
    set(v("algorithm"), f32::from(d[at::ALGORITHM]) + 1.0);
    set(v("feedback"), f32::from(d[at::FEEDBACK]));
    set(v("oscillator key sync"), f32::from(d[at::KEY_SYNC]));
    set(v("LFO pitch modulation depth"), f32::from(d[at::LFO_PITCH_DEPTH]));
    set(v("LFO amplitude modulation depth"), f32::from(d[at::LFO_AMPLITUDE_DEPTH]));
    set(v("LFO pitch modulation sensitivity"), f32::from(d[at::PITCH_SENSITIVITY]));
    set(Some(FmKit::PITCH), f32::from(d[at::TRANSPOSE]) - 24.0);
    let lfo = patch.add(Dx7Lfo);
    for (port, place) in [
        (Dx7Lfo::SPEED, at::LFO_SPEED),
        (Dx7Lfo::DELAY, at::LFO_DELAY),
        (Dx7Lfo::KEY_SYNC, at::LFO_SYNC),
        (Dx7Lfo::WAVE, at::LFO_WAVE),
    ] {
        patch.set_rest(lfo.port(port), f32::from(d[place])).unwrap();
    }
    patch.connect(lfo.port(Dx7Lfo::OUT), kit.port(v("LFO").unwrap())).unwrap();
    patch.connect(lfo.port(Dx7Lfo::FADE), kit.port(v("LFO fade").unwrap())).unwrap();
    let played = [
        Event { at: 0, played: Played::Pressed { key, velocity } },
        Event { at: held, played: Played::Released { key } },
    ];
    let config = EngineConfig { sample_rate: rate };
    let rendered = calmsynth_render::render(&patch, config, &[length], &played);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&args[6], spec).unwrap();
    for s in &rendered.left {
        writer.write_sample(*s / 8.0).unwrap();
    }
    writer.finalize().unwrap();
    println!("{}: {}", voice.name(), args[6]);
}
