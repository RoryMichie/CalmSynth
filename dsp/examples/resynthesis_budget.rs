//! Where a recording's power goes in its analysis, by critical band: the recording's own, the
//! tracks', and the noise's, each a mean over the recording. Run as
//! `cargo run --release -p calmsynth-dsp --example resynthesis_budget -- <file.wav> [sine test]`.

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_dsp::files::read_wav_sample;
use calmsynth_dsp::resynthesis::{Analysis, NOISE_BANDS, NOISE_STEP, Settings, noise_edges};

fn main() {
    let path = std::env::args().nth(1).expect("a WAV file");
    let sine_test = std::env::args().nth(2).map_or(calmsynth_dsp::resynthesis::SINE_TEST, |t| t.parse().expect("bins"));
    let sample = read_wav_sample(&std::fs::read(&path).expect("the file")).expect("a WAV");
    let rate = sample.rate;
    let left = &sample.channels[0];
    let right = sample.channels.get(1).unwrap_or(left);
    let analysis = Analysis::of(&[left, right], rate, &Settings { sine_test, ..Settings::default() });
    let band_of = |f: f32| {
        (0..NOISE_BANDS).find(|&b| {
            let (l, h) = noise_edges(b);
            f >= l && f < h
        })
    };

    // The recording's power by band, left side, through a 4096-point Hann transform.
    const N: usize = 4096;
    let fft = ComplexFft::new(N.trailing_zeros(), Direction::Forward);
    let window: Vec<f32> =
        (0..N).map(|j| (0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / N as f64).cos()) as f32).collect();
    let mut data = vec![Complex::ZERO; N];
    let mut was = [0.0f64; NOISE_BANDS];
    let frames = (left.len() - N) / N;
    for k in 0..frames {
        for j in 0..N {
            data[j] = Complex::new(left[k * N + j] * window[j], 0.0);
        }
        fft.run(&mut data);
        for bin in 1..N / 2 {
            if let Some(b) = band_of((bin as f64 * rate / N as f64) as f32) {
                let x = data[bin];
                was[b] += f64::from(x.re * x.re + x.im * x.im) * 16.0 / (3.0 * (N * N) as f64) / frames as f64;
            }
        }
    }
    // The tracks': each peak a^2 / 2 for its band's hop, its left side by its pan.
    let mut tracks = [0.0f64; NOISE_BANDS];
    for band in &analysis.bands {
        for i in 0..band.track.len() {
            if let Some(b) = band_of(band.frequency[i]) {
                let left = band.amplitude[i] * (1.0 - band.pan[i].clamp(0.0, 1.0));
                tracks[b] += 0.5 * f64::from(left).powi(2) * band.hop / analysis.seconds;
            }
        }
    }
    let mut noise = [0.0f64; NOISE_BANDS];
    for step in &analysis.noise {
        for b in 0..NOISE_BANDS {
            noise[b] += f64::from(step[b][0]) * NOISE_STEP / analysis.seconds;
        }
    }
    let db = |x: f64| 10.0 * (x + 1e-20).log10();
    for b in (0..NOISE_BANDS).step_by(3) {
        let (low, _) = noise_edges(b);
        println!(
            "{:>6.0} Hz: recording {:>6.1} dB; tracks {:>6.1}, noise {:>6.1}, together {:>+5.1} dB from the recording",
            low,
            db(was[b]),
            db(tracks[b]),
            db(noise[b]),
            db(tracks[b] + noise[b]) - db(was[b])
        );
    }
}
