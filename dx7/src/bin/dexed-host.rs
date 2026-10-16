//! Hosts Dexed's VST2 to measure the DX7 import against it:
//! `dexed-host <file.syx> <voice> <key> <velocity> <held seconds> <seconds> <out.wav>` hands Dexed
//! the voice as a single voice dump and plays one note, at 48 kHz, writing the left channel. Any
//! more arguments are more notes, each "start,key,velocity,length" in seconds, played with it.
//! DEXED_DLL names the plugin, C:\admin\plugins\Dexed.dll if not given.

use calmsynth_serum::vst::Plugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 7 {
        eprintln!("dexed-host <file.syx> <voice> <key> <velocity> <held seconds> <seconds> <out.wav>");
        std::process::exit(2);
    }
    let file = std::fs::read(&args[0]).expect("reading the sysex");
    let voices = calmsynth_dx7::read(&file).expect("reading the voices").voices;
    let voice = &voices[args[1].parse::<usize>().unwrap() - 1];
    let key: u8 = args[2].parse().unwrap();
    let velocity: u8 = args[3].parse().unwrap();
    let rate = 48_000.0;
    let held = (args[4].parse::<f64>().unwrap() * rate) as usize;
    let length = (args[5].parse::<f64>().unwrap() * rate) as usize;
    let dll = std::env::var("DEXED_DLL").unwrap_or_else(|_| r"C:\admin\plugins\Dexed.dll".to_string());
    let plugin = Plugin::load(&dll, rate, 64).unwrap_or_else(|e| panic!("loading {dll}: {e}"));
    plugin.send_sysex(&voice.single_dump(), 64);
    // A little silence for the voice to be taken in.
    let [_, _] = plugin.render(&[], 4800, 64);
    let mut notes = vec![(0, key, velocity, held)];
    for more in &args[7..] {
        let parts: Vec<f64> = more.split(',').map(|p| p.trim().parse().expect("start,key,velocity,length")).collect();
        notes.push(((parts[0] * rate) as usize, parts[1] as u8, parts[2] as u8, (parts[3] * rate) as usize));
    }
    let [left, _] = plugin.render(&notes, length, 64);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&args[6], spec).unwrap();
    for s in &left {
        writer.write_sample(*s).unwrap();
    }
    writer.finalize().unwrap();
    println!("{}: {}", voice.name(), args[6]);
}
