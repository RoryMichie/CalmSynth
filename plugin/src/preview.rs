//! Previewing a file before it is opened (Rory, 1 December 2026: "an autopreview in import and
//! open-preset browser windows"; "we just cancel the computation if you change presets"): the
//! controller names a patch file, a Serum, Surge XT, or Electra X preset, or DX7 sysex as the cursor comes
//! onto it, and the instance plays one note of it beside its own sound.
//!
//! The file's patch is never played on the audio thread. A thread of the preview's own reads or
//! imports the file, plays one key held and let go as a rendering does
//! (`calmsynth_render::notes::held_streamed`), and puts what it played into a queue as it is
//! made; the audio thread only takes samples from the queue and adds them to the output, so a
//! preview costs a block the same however heavy the file's patch is, and no instance is held up
//! by it. The cost is that the note is a fixed length and not the player's to hold.
//!
//! Each preview has a number. One asked for while another is being made or heard takes its
//! place: the thread making the old one stops at its next block, or, in the middle of an import,
//! which cannot be stopped, once the import is done; and the audio thread passes over every
//! sample that is not the newest preview's, letting what it was sounding die away over a few
//! milliseconds so that nothing clicks.
//!
//! A sample is previewed the same way (Rory, 10 December 2026: "when previewing samples (like in a
//! sampler), we should have a similar preview feature"): the controller, which decodes every
//! format a sampler takes, sends the audio, and the preview's thread brings it to the instance's
//! rate ([`Kernel`]) and puts it into the same queue, played once at its own pitch.
//!
//! Tested here and in testing by way of the renderer; docs/plugin/clap.md, section 9.1.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use calmsynth_engine::Document;

/// How long the key is held, in seconds.
pub const HELD: f64 = 1.5;
/// How long the patch is played after the key at most, in seconds, the end faded.
pub const MOST_TAIL: f64 = 4.0;
/// How hard the key is pressed, from 0 to 1.
pub const VELOCITY: f32 = 100.0 / 127.0;
/// How much of a preview is made before it is heard, in samples, unless all of it is less: a
/// patch slower to play than to hear would otherwise stutter from its first block.
const AHEAD: usize = 2048;

/// One sample of a preview, both channels, and which preview it is of.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    preview: u32,
    left: f32,
    right: f32,
}

/// What the controller asked to hear.
struct Asked {
    what: What,
    preview: u32,
}

enum What {
    /// One key of a file's patch.
    File { path: String, voice: u32, key: u8, tempo: f32 },
    /// A sample, as the protocol's `preview_sample` carries it.
    Sample { rate: f64, channels: u32, data: String },
}

/// The preview as every thread has it.
#[derive(Default)]
pub struct Preview {
    asked: Mutex<Option<Asked>>,
    wake: Condvar,
    /// The newest preview's number; samples of any other are passed over.
    newest: AtomicU32,
    /// The preview last made to its end.
    made: AtomicU32,
    /// How loud, as the bits of an f32.
    gain: AtomicU32,
    /// The rate it is played at: the instance's, 0 until it is activated.
    rate: AtomicU32,
    to_audio: Mutex<Option<rtrb::Producer<Frame>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    stopping: AtomicBool,
}

impl Preview {
    /// A new queue to the audio thread, at activation: the audio thread's end of it.
    pub fn activated(&self, sample_rate: f64) -> Player {
        let rate = sample_rate.round().max(1.0) as u32;
        // A second of sound waits at most; the thread making it waits for room.
        let (to_audio, from) = rtrb::RingBuffer::new(rate as usize);
        *self.to_audio.lock().expect("never poisoned") = Some(to_audio);
        self.rate.store(rate, Ordering::Relaxed);
        Player {
            from,
            playing: self.newest.load(Ordering::Relaxed),
            started: false,
            last: (0.0, 0.0),
            dying: (0.0, 0.0),
            decay: (-1.0 / (0.003 * sample_rate)).exp() as f32,
            gain: f32::from_bits(self.gain.load(Ordering::Relaxed)),
            glide: 1.0 - (-1.0 / (0.01 * sample_rate)).exp() as f32,
        }
    }

    /// Plays a file in place of whatever preview is being made or heard.
    pub fn ask(self: &Arc<Self>, path: &str, voice: u32, key: u8, gain: f32, tempo: f32) {
        self.begin(What::File { path: path.to_owned(), voice, key: key.min(127), tempo }, gain);
    }

    /// Plays a sample, its audio as the protocol carries it, in place of whatever preview is
    /// being made or heard.
    pub fn ask_sample(self: &Arc<Self>, rate: f64, channels: u32, data: &str, gain: f32) {
        self.begin(What::Sample { rate, channels, data: data.to_owned() }, gain);
    }

    fn begin(self: &Arc<Self>, what: What, gain: f32) {
        self.set_gain(gain);
        let preview = self.newest.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        *self.asked.lock().expect("never poisoned") = Some(Asked { what, preview });
        let mut worker = self.worker.lock().expect("never poisoned");
        if worker.is_none() {
            let shared = Arc::clone(self);
            *worker = std::thread::Builder::new().name("CalmSynth preview".into()).spawn(move || shared.work()).ok();
        }
        self.wake.notify_one();
    }

    pub fn set_gain(&self, gain: f32) {
        let gain = if gain.is_finite() { gain.clamp(0.0, 1.0) } else { 0.0 };
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Ends the preview being made or heard.
    pub fn stop(&self) {
        self.asked.lock().expect("never poisoned").take();
        self.newest.fetch_add(1, Ordering::Relaxed);
    }

    /// Stops the preview's thread and waits for it, as the plugin goes.
    pub fn shut(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.stop();
        self.wake.notify_one();
        if let Some(worker) = self.worker.lock().expect("never poisoned").take() {
            let _ = worker.join();
        }
    }

    fn current(&self, preview: u32) -> bool {
        !self.stopping.load(Ordering::Relaxed) && self.newest.load(Ordering::Relaxed) == preview
    }

    /// The preview's thread: makes the newest preview asked for, then waits for another.
    fn work(&self) {
        loop {
            let asked = {
                let mut asked = self.asked.lock().expect("never poisoned");
                loop {
                    if self.stopping.load(Ordering::Relaxed) {
                        return;
                    }
                    match asked.take() {
                        Some(asked) => break asked,
                        None => asked = self.wake.wait(asked).expect("never poisoned"),
                    }
                }
            };
            // A file made wrongly must not take the host down with it.
            let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.make(&asked)));
            let of = match &asked.what {
                What::File { path, .. } => path,
                What::Sample { .. } => "a sample",
            };
            match made {
                Ok(Ok(())) => {}
                Ok(Err(error)) => crate::log(&format!("no preview of {of}: {error}")),
                Err(_) => crate::log(&format!("no preview of {of}: it could not be read or played")),
            }
            self.made.store(asked.preview, Ordering::Relaxed);
        }
    }

    fn make(&self, asked: &Asked) -> Result<(), String> {
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 {
            return Ok(());
        }
        let (path, voice, key, tempo) = match &asked.what {
            What::File { path, voice, key, tempo } => (path, *voice, *key, *tempo),
            What::Sample { rate: from, channels, data } => {
                return self.make_sample(asked.preview, *from, *channels, data, rate);
            }
        };
        let (document, macros) = read(Path::new(path), voice, asked.preview)?;
        if !self.current(asked.preview) {
            return Ok(());
        }
        calmsynth_render::notes::held_streamed(
            &document,
            rate,
            &macros,
            tempo,
            key,
            VELOCITY,
            HELD,
            MOST_TAIL,
            &mut |left, right| self.send(asked.preview, left, right),
        )
    }

    /// A sample brought from its own rate to the instance's, a block at a time, so that it is
    /// heard from its first block however long it is. One channel is heard on both sides.
    fn make_sample(&self, preview: u32, from: f64, channels: u32, data: &str, rate: u32) -> Result<(), String> {
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "the sample's audio is not base64".to_string())?;
        let floats: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let count = channels as usize;
        if count == 0 || floats.is_empty() || floats.len() % count != 0 || !(from > 0.0) || !from.is_finite() {
            return Err("the sample's audio is not whole".into());
        }
        let frames = floats.len() / count;
        let left = &floats[..frames];
        let right = if count > 1 { &floats[frames..2 * frames] } else { left };
        let kernel = Kernel::new(from / f64::from(rate));
        let total = (frames as f64 / kernel.step).ceil() as usize;
        const BLOCK: usize = 512;
        let (mut out_left, mut out_right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        let mut at = 0;
        while at < total {
            let block = BLOCK.min(total - at);
            for i in 0..block {
                let position = (at + i) as f64 * kernel.step;
                out_left[i] = kernel.at(left, position);
                out_right[i] = if count > 1 { kernel.at(right, position) } else { out_left[i] };
            }
            if !self.send(preview, &out_left[..block], &out_right[..block]) {
                return Ok(());
            }
            at += block;
        }
        Ok(())
    }

    /// Puts a block into the queue, waiting for room; false once the preview is no longer the
    /// newest, or the instance has no audio thread.
    fn send(&self, preview: u32, left: &[f32], right: &[f32]) -> bool {
        let mut sent = 0;
        while sent < left.len() {
            if !self.current(preview) {
                return false;
            }
            {
                let mut to_audio = self.to_audio.lock().expect("never poisoned");
                let Some(to_audio) = to_audio.as_mut() else { return false };
                while sent < left.len()
                    && to_audio.push(Frame { preview, left: left[sent], right: right[sent] }).is_ok()
                {
                    sent += 1;
                }
            }
            if sent < left.len() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        true
    }
}

/// What brings a sample from one rate to another: a sinc, the ideal low-pass, under a Blackman
/// window, 32 zero crossings to a side, read from a table with a straight line between its
/// entries. Going down in rate, the sinc is stretched so that it cuts at the new rate's half
/// and nothing folds back. At 44.1 to 48 kHz it is flat to about 20 kHz, and what it lets
/// through above the cut is 58 dB down or more.
struct Kernel {
    /// Frames of the sample to a frame heard.
    step: f64,
    /// Where it cuts, as a part of the sample's own half rate: 1, or less going down.
    cut: f64,
    /// One side of the windowed sinc, `PER` entries to a zero crossing, and one more.
    table: Vec<f32>,
}

/// Zero crossings of the sinc to a side.
const ZEROS: usize = 32;
/// Entries of the table to a zero crossing.
const PER: usize = 256;

impl Kernel {
    fn new(step: f64) -> Self {
        use std::f64::consts::PI;
        let cut = (1.0 / step).min(1.0);
        let table = (0..=ZEROS * PER + 1)
            .map(|i| {
                let x = i as f64 / PER as f64;
                let across = (x / ZEROS as f64).min(1.0);
                let sinc = if i == 0 { 1.0 } else { (PI * x).sin() / (PI * x) };
                let window = 0.42 + 0.5 * (PI * across).cos() + 0.08 * (2.0 * PI * across).cos();
                (sinc * window) as f32
            })
            .collect();
        Self { step, cut, table }
    }

    /// The sample at a place between its frames; past either end it is silence.
    fn at(&self, sample: &[f32], position: f64) -> f32 {
        if self.step == 1.0 {
            return sample.get(position as usize).copied().unwrap_or(0.0);
        }
        let half = ZEROS as f64 / self.cut;
        let first = (position - half).ceil().max(0.0) as usize;
        let last = ((position + half).floor() as usize).min(sample.len().saturating_sub(1));
        let mut sum = 0.0f64;
        for (frame, value) in sample.iter().enumerate().take(last + 1).skip(first) {
            let x = (frame as f64 - position).abs() * self.cut * PER as f64;
            let entry = x as usize;
            if entry >= ZEROS * PER {
                continue;
            }
            let (here, next) = (f64::from(self.table[entry]), f64::from(self.table[entry + 1]));
            sum += f64::from(*value) * (here + (next - here) * (x - entry as f64));
        }
        (sum * self.cut) as f32
    }
}

/// The patch a file holds, and where it has its macros: a patch file's own, or what the import
/// makes of a preset or of DX7 sysex, made in a folder of the preview's own and removed again.
fn read(path: &Path, voice: u32, preview: u32) -> Result<(Document, Vec<(usize, f32)>), String> {
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if extension == "calmsynth" {
        return calmsynth_editing::read_patch_to_play(&path.to_string_lossy());
    }
    let folder = scratch().join(format!("{}-{preview}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|error| format!("could not make {}: {error}", folder.display()))?;
    let made: Result<PathBuf, String> = match extension.as_str() {
        "fxp" => {
            let out = folder.join(format!("preview-{}-{preview}.calmsynth", std::process::id()));
            if calmsynth_cli::is_surge_preset(path) {
                calmsynth_cli::import_surge_quietly(path, &out).map(|_| out)
            } else if calmsynth_cli::is_electra_preset(path) {
                calmsynth_cli::import_electra_quietly(path, &out).map(|_| out)
            } else {
                calmsynth_cli::import_serum_quietly(path, &out).map(|_| out)
            }
        }
        "syx" => calmsynth_cli::import_dx7_quietly(path, voice.max(1) as usize, &folder).map(|(out, _, _)| out),
        _ => Err("not a patch, a preset, or DX7 sysex".into()),
    };
    let read = made.and_then(|out| calmsynth_editing::read_patch_to_play(&out.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&folder);
    read
}

fn scratch() -> PathBuf {
    std::env::temp_dir().join("calmsynth-preview")
}

/// The audio thread's side: takes the newest preview's samples from the queue and adds them to
/// the output.
pub struct Player {
    from: rtrb::Consumer<Frame>,
    /// The preview being heard.
    playing: u32,
    /// Whether enough of it has been made to begin.
    started: bool,
    /// The last sample heard of it, and what is dying away of a preview cut off.
    last: (f32, f32),
    dying: (f32, f32),
    decay: f32,
    gain: f32,
    glide: f32,
}

impl Player {
    /// Adds the preview to a block of the output. Nothing is allocated, locked, or waited for.
    pub fn mix(&mut self, shared: &Preview, left: &mut [f32], right: &mut [f32]) {
        let newest = shared.newest.load(Ordering::Relaxed);
        let target = f32::from_bits(shared.gain.load(Ordering::Relaxed));
        if newest != self.playing {
            self.playing = newest;
            self.started = false;
            self.cut();
        }
        if !self.started {
            while self.from.peek().is_ok_and(|frame| frame.preview != newest) {
                let _ = self.from.pop();
            }
            let waiting = self.from.slots();
            self.started = waiting >= AHEAD || (waiting > 0 && shared.made.load(Ordering::Relaxed) == newest);
        }
        let silent = self.dying.0.abs() < 1e-6 && self.dying.1.abs() < 1e-6;
        if !self.started && silent {
            self.dying = (0.0, 0.0);
            self.gain = target;
            return;
        }
        for (left, right) in left.iter_mut().zip(right.iter_mut()) {
            self.gain += (target - self.gain) * self.glide;
            let mut heard = (0.0, 0.0);
            if self.started {
                loop {
                    match self.from.pop() {
                        Ok(frame) if frame.preview == newest => {
                            heard = (frame.left, frame.right);
                            self.last = heard;
                            break;
                        }
                        Ok(_) => {}
                        // Its end, or more is yet to be made: what was sounding dies away.
                        Err(_) => {
                            self.cut();
                            break;
                        }
                    }
                }
            }
            self.dying.0 *= self.decay;
            self.dying.1 *= self.decay;
            *left += (heard.0 + self.dying.0) * self.gain;
            *right += (heard.1 + self.dying.1) * self.gain;
        }
    }

    fn cut(&mut self) {
        self.dying.0 += self.last.0;
        self.dying.1 += self.last.1;
        self.last = (0.0, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the audio side until `blocks` blocks have gone by, giving what was heard.
    fn heard(player: &mut Player, preview: &Preview, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        for _ in 0..blocks {
            let (mut left, mut right) = ([0.0f32; 256], [0.0f32; 256]);
            player.mix(preview, &mut left, &mut right);
            all.extend_from_slice(&left);
            std::thread::sleep(Duration::from_millis(1));
        }
        all
    }

    fn patch_file(name: &str) -> String {
        let path = std::env::temp_dir().join(format!("calmsynth-preview-test-{}-{name}.calmsynth", std::process::id()));
        let saved = calmsynth_patchfile::save(&calmsynth_editing::default_patch(), None);
        std::fs::write(&path, calmsynth_patchfile::to_text(&saved)).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn a_patch_file_is_heard_at_its_gain_and_a_stop_ends_it() {
        let preview = Arc::new(Preview::default());
        let mut player = preview.activated(48_000.0);
        let file = patch_file("heard");
        preview.ask(&file, 1, 57, 0.5, 120.0);
        let sound = heard(&mut player, &preview, 400);
        let peak = sound.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(peak > 0.01, "the preview was heard: {peak}");

        // At a quarter of the gain it is half as loud again.
        preview.ask(&file, 1, 57, 0.25, 120.0);
        let quieter = heard(&mut player, &preview, 400);
        let quiet_peak = quieter[4800..].iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!((quiet_peak / peak - 0.5).abs() < 0.1, "{quiet_peak} against {peak}");

        // Stopped while it sounds, it dies away within a few milliseconds and stays silent.
        preview.ask(&file, 1, 57, 0.5, 120.0);
        let _ = heard(&mut player, &preview, 100);
        preview.stop();
        let after = heard(&mut player, &preview, 20);
        assert!(after[2400..].iter().all(|s| s.abs() < 1e-4));
        preview.shut();
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn dx7_sysex_is_imported_and_heard_and_its_scratch_removed() {
        let preview = Arc::new(Preview::default());
        let mut player = preview.activated(48_000.0);
        let voices = vec![calmsynth_cli::dx7::Voice::init(); 32];
        let bank = std::env::temp_dir().join(format!("calmsynth-preview-test-{}.syx", std::process::id()));
        std::fs::write(&bank, calmsynth_cli::dx7::bank_dump(&voices)).unwrap();
        preview.ask(&bank.to_string_lossy(), 2, 60, 1.0, 120.0);
        let sound = heard(&mut player, &preview, 1500);
        assert!(sound.iter().any(|s| s.abs() > 0.01), "the voice was heard");
        let number = preview.newest.load(Ordering::Relaxed);
        assert!(!scratch().join(format!("{}-{number}", std::process::id())).exists());
        preview.shut();
        let _ = std::fs::remove_file(bank);
    }

    fn as_data(channels: &[&[f32]]) -> String {
        use base64::Engine as _;
        let bytes: Vec<u8> = channels.iter().flat_map(|c| c.iter().flat_map(|s| s.to_le_bytes())).collect();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn a_sample_is_heard_at_the_instances_rate_and_its_gain() {
        let preview = Arc::new(Preview::default());
        let mut player = preview.activated(48_000.0);
        // Half a second of 1 kHz at 44.1 kHz, on one channel: 24,000 frames heard, on both sides.
        let sine: Vec<f32> =
            (0..22_050).map(|n| (std::f64::consts::TAU * 1000.0 * n as f64 / 44_100.0).sin() as f32).collect();
        preview.ask_sample(44_100.0, 1, &as_data(&[&sine]), 0.5);
        let sound = heard(&mut player, &preview, 400);
        let first = sound.iter().position(|s| *s != 0.0).expect("the sample was heard");
        let last = sound.iter().rposition(|s| s.abs() > 1e-3).unwrap();
        // And then the few milliseconds its last frame takes to die away.
        assert!((24_000..25_000).contains(&(last - first)), "{} frames", last - first);
        // Its middle is the same sine at the new rate, at half the level: counted by its
        // crossings, a thousand a second upwards.
        let middle = &sound[first + 4800..first + 19_200];
        let peak = middle.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.01, "{peak}");
        let crossings = middle.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!(crossings.abs_diff(300) <= 1, "{crossings}");
        // Audio that is not whole is silence.
        preview.ask_sample(44_100.0, 2, &as_data(&[&sine[..3]]), 1.0);
        let none = heard(&mut player, &preview, 50);
        assert!(none[2400..].iter().all(|s| s.abs() < 1e-4));
        preview.shut();
    }

    #[test]
    fn the_kernel_keeps_a_sine_and_cuts_what_would_fold_back() {
        let tone = |hertz: f64, rate: f64, frames: usize| -> Vec<f32> {
            (0..frames).map(|n| (std::f64::consts::TAU * hertz * n as f64 / rate).sin() as f32).collect()
        };
        // Up: 10 kHz from 44.1 to 48 kHz is the same sine, to a thousandth.
        let kernel = Kernel::new(44_100.0 / 48_000.0);
        let sample = tone(10_000.0, 44_100.0, 4410);
        for n in 1000..3000 {
            let ideal = (std::f64::consts::TAU * 10_000.0 * n as f64 / 48_000.0).sin() as f32;
            let made = kernel.at(&sample, n as f64 * kernel.step);
            assert!((made - ideal).abs() < 1e-3, "{n}: {made} against {ideal}");
        }
        // Down: from 96 to 44.1 kHz, 1 kHz is kept and 30 kHz, past the new half rate, is gone.
        let kernel = Kernel::new(96_000.0 / 44_100.0);
        let (kept, gone) = (tone(1000.0, 96_000.0, 9600), tone(30_000.0, 96_000.0, 9600));
        let peak = |sample: &[f32]| {
            (500..3500).map(|n| kernel.at(sample, n as f64 * kernel.step).abs()).fold(0.0f32, f32::max)
        };
        assert!((peak(&kept) - 1.0).abs() < 2e-3, "{}", peak(&kept));
        assert!(peak(&gone) < 2e-3, "{}", peak(&gone));
    }

    #[test]
    fn a_file_that_is_no_patch_is_silence() {
        let preview = Arc::new(Preview::default());
        let mut player = preview.activated(48_000.0);
        let path = std::env::temp_dir().join(format!("calmsynth-preview-test-{}-junk.calmsynth", std::process::id()));
        std::fs::write(&path, "not a patch").unwrap();
        preview.ask(&path.to_string_lossy(), 1, 57, 1.0, 120.0);
        let sound = heard(&mut player, &preview, 100);
        assert!(sound.iter().all(|s| *s == 0.0));
        preview.shut();
        let _ = std::fs::remove_file(path);
    }
}
