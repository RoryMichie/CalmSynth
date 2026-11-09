//! How a recording's resynthesis tracks live: their lengths, the energy in each length, and how
//! often a track ends where another begins beside it a moment later, a break. Run as
//! `cargo run --release -p calmsynth-dsp --example resynthesis_tracks -- <file.wav> [cycles]`,
//! four bands without cycles, octaves of so many cycles with.

use calmsynth_dsp::files::read_wav_sample;
use calmsynth_dsp::resynthesis::{Analysis, Layout, Settings};

fn main() {
    let path = std::env::args().nth(1).expect("a WAV file");
    let layout =
        std::env::args().nth(2).map_or(Layout::Four, |c| Layout::Octaves { cycles: c.parse().expect("cycles") });
    let sample = read_wav_sample(&std::fs::read(&path).expect("the file")).expect("a WAV");
    let channels: Vec<&[f32]> = sample.channels.iter().map(Vec::as_slice).collect();
    let started = std::time::Instant::now();
    let analysis = Analysis::of(&channels, sample.rate, &Settings { floor: 80.0, layout, ..Settings::default() });
    println!(
        "{:?}: {} bands, {} tracks, {} onsets, {:.1} MB, analysed in {:.2} s",
        layout,
        analysis.bands.len(),
        analysis.tracks,
        analysis.onsets.len(),
        analysis.memory() as f64 / 1e6,
        started.elapsed().as_secs_f64()
    );
    // Partials sounding at once, every 5 ms: each band's peaks at the moment nearest.
    let mut counts: Vec<usize> = (0..(analysis.seconds / 0.005) as usize)
        .map(|step| {
            let t = step as f64 * 0.005;
            analysis.bands.iter().map(|band| band.at((t / band.hop).round() as isize).len()).sum()
        })
        .collect();
    counts.sort_unstable();
    let quantile = |q: f64| counts.get(((counts.len() - 1) as f64 * q) as usize).copied().unwrap_or(0);
    println!(
        "partials at once: median {}, 95th percentile {}, most {}; above 1024 {:.1} percent of the time",
        quantile(0.5),
        quantile(0.95),
        counts.last().copied().unwrap_or(0),
        100.0 * counts.iter().filter(|&&c| c > 1024).count() as f64 / counts.len().max(1) as f64
    );
    // Power a second in the tracks, a^2 / 2 a peak over its band's hop, and in the noise.
    let tracks_power: f64 = analysis
        .bands
        .iter()
        .map(|band| band.amplitude.iter().map(|&a| 0.5 * f64::from(a).powi(2)).sum::<f64>() * band.hop)
        .sum::<f64>()
        / analysis.seconds;
    let noise_power: f64 =
        analysis.noise.iter().flat_map(|step| step.iter()).map(|p| 0.5 * f64::from(p[0] + p[1])).sum::<f64>()
            * calmsynth_dsp::resynthesis::NOISE_STEP
            / analysis.seconds;
    println!(
        "power: tracks {:.1} percent, noise {:.1} percent",
        100.0 * tracks_power / (tracks_power + noise_power),
        100.0 * noise_power / (tracks_power + noise_power)
    );
    let n = analysis.tracks as usize;
    let (mut first, mut last) = (vec![(0usize, usize::MAX); n], vec![0usize; n]);
    let (mut f_first, mut f_last, mut energy) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f64; n]);
    for (b, band) in analysis.bands.iter().enumerate() {
        // Energy by time, a moment's peaks counted for the hop they stand for.
        for k in 0..band.moments() {
            let moment = band.at(k as isize);
            for i in 0..moment.len() {
                let t = moment.track[i] as usize;
                if first[t].1 == usize::MAX {
                    first[t] = (b, k);
                    f_first[t] = moment.frequency[i];
                }
                last[t] = k;
                f_last[t] = moment.frequency[i];
                energy[t] += f64::from(moment.amplitude[i]).powi(2) * band.hop;
            }
        }
    }
    let total: f64 = energy.iter().sum();
    let seconds_of = |t: usize| (last[t] - first[t].1 + 1) as f64 * analysis.bands[first[t].0].hop;
    for (low, high) in [(0.0, 0.01), (0.01, 0.05), (0.05, 0.25), (0.25, f64::INFINITY)] {
        let (count, e) =
            (0..n).filter(|&t| (low..high).contains(&seconds_of(t))).fold((0, 0.0), |(c, e), t| (c + 1, e + energy[t]));
        println!(
            "tracks lasting {:.0} to {} ms: {count}, {:.1} percent of the energy",
            low * 1000.0,
            if high.is_finite() { format!("{:.0}", high * 1000.0) } else { "more".into() },
            100.0 * e / total
        );
    }
    // Breaks: a track ending at a moment, and another of its band beginning at the next within 3 percent.
    let mut starting = std::collections::HashMap::<(usize, usize), Vec<usize>>::new();
    for t in 0..n {
        starting.entry(first[t]).or_default().push(t);
    }
    let (mut breaks, mut broken) = (0usize, 0.0f64);
    for t in 0..n {
        if let Some(next) = starting.get(&(first[t].0, last[t] + 1)) {
            if next.iter().any(|&u| (f_first[u] / f_last[t] - 1.0).abs() < 0.03) {
                breaks += 1;
                broken += energy[t];
            }
        }
    }
    println!(
        "breaks: {breaks}, {:.1} percent of the tracks, their energy {:.1} percent",
        100.0 * breaks as f64 / n as f64,
        100.0 * broken / total
    );
}
