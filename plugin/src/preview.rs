//! Previewing a file before it is opened (Rory, 1 December 2026: "an autopreview in import and
//! open-preset browser windows"; "we just cancel the computation if you change presets"): the
//! controller names a patch file, a Serum or Surge XT preset, or DX7 sysex as the cursor comes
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
    path: String,
    voice: u32,
    key: u8,
    tempo: f32,
    preview: u32,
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
        self.set_gain(gain);
        let preview = self.newest.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        *self.asked.lock().expect("never poisoned") =
            Some(Asked { path: path.to_owned(), voice, key: key.min(127), tempo, preview });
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
            match made {
                Ok(Ok(())) => {}
                Ok(Err(error)) => crate::log(&format!("no preview of {}: {error}", asked.path)),
                Err(_) => crate::log(&format!("no preview of {}: it could not be read or played", asked.path)),
            }
            self.made.store(asked.preview, Ordering::Relaxed);
        }
    }

    fn make(&self, asked: &Asked) -> Result<(), String> {
        let rate = self.rate.load(Ordering::Relaxed);
        if rate == 0 {
            return Ok(());
        }
        let (document, macros) = read(Path::new(&asked.path), asked.voice, asked.preview)?;
        if !self.current(asked.preview) {
            return Ok(());
        }
        calmsynth_render::notes::held_streamed(
            &document,
            rate,
            &macros,
            asked.tempo,
            asked.key,
            VELOCITY,
            HELD,
            MOST_TAIL,
            &mut |left, right| self.send(asked.preview, left, right),
        )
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
