//! Every Airwindows effect, Chris Johnson's (airwindows.com, MIT), as airwin2rack's registry has
//! them (Paul Walker's Airwindows Consolidated, MIT; the submodule airwin/airwin2rack), built from
//! their C++ by build.rs (Rory, 5 November 2026: the library, so that Chris's new effects come with
//! an update of the submodule, beside the Rust ports of Surge's, which stay).
//!
//! [`effects`] lists them, each with its category, its one line, Chris's post about it, and its
//! parameters; an [`Instance`] plays one. Each instance has a random state of its own for the
//! effect's rand() (cpp/rand.h), so it sounds the same whatever else is made or played.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/docs.rs"));

unsafe extern "C" {
    fn calmsynth_airwin_count() -> i32;
    fn calmsynth_airwin_name(index: i32) -> *const c_char;
    fn calmsynth_airwin_category(index: i32) -> *const c_char;
    fn calmsynth_airwin_what(index: i32) -> *const c_char;
    fn calmsynth_airwin_chris_order(index: i32) -> i32;
    fn calmsynth_airwin_parameters(index: i32) -> i32;
    fn calmsynth_airwin_new(index: i32, sample_rate: f32, seed: u32) -> *mut c_void;
    fn calmsynth_airwin_free(instance: *mut c_void);
    fn calmsynth_airwin_get(instance: *mut c_void, parameter: i32) -> f32;
    fn calmsynth_airwin_set(instance: *mut c_void, parameter: i32, value: f32);
    fn calmsynth_airwin_parameter_name(instance: *mut c_void, parameter: i32, text: *mut c_char, size: i32);
    fn calmsynth_airwin_parameter_display(instance: *mut c_void, parameter: i32, text: *mut c_char, size: i32);
    fn calmsynth_airwin_parameter_label(instance: *mut c_void, parameter: i32, text: *mut c_char, size: i32);
    fn calmsynth_airwin_process(
        instance: *mut c_void,
        in_left: *mut f32,
        in_right: *mut f32,
        out_left: *mut f32,
        out_right: *mut f32,
        frames: i32,
    );
}

/// The seed every instance's rand() starts from, so that one sounds the same each time it is made.
pub const SEED: u32 = 1;

/// An effect, as the registry lists it.
#[derive(Debug)]
pub struct Effect {
    /// Its place in the registry, which [`Instance::new`] takes.
    pub index: usize,
    /// Chris's name for it: "Density".
    pub name: &'static str,
    /// Its category in Airwindows Consolidated: "Saturation".
    pub category: &'static str,
    /// What it is, in Chris's one line.
    pub what: &'static str,
    /// Chris's post about it, as airwin2rack keeps it, where there is one.
    pub doc: Option<&'static str>,
    /// Its place in its category in Chris's own order, lowest first.
    pub chris_order: i32,
    pub parameters: Vec<ParameterInfo>,
}

/// A parameter of an effect, as a new instance has it.
#[derive(Debug)]
pub struct ParameterInfo {
    /// The effect's own name for it: "Density", "Dry/Wet".
    pub name: &'static str,
    /// Where a new instance has it, from 0 to 1.
    pub default: f32,
    /// What the effect displays for it there, and the unit it labels that with.
    pub display: String,
    pub label: String,
}

fn text(read: impl Fn(*mut c_char, i32)) -> String {
    let mut buffer = [0 as c_char; 256];
    read(buffer.as_mut_ptr(), buffer.len() as i32);
    // SAFETY: the shim always ends what it writes within the buffer.
    unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().trim().to_string()
}

fn leak(text: &CStr) -> &'static str {
    // The registry's strings live as long as the program; copied once, so that a mistaken read
    // past one cannot be made through Rust.
    Box::leak(text.to_string_lossy().into_owned().into_boxed_str())
}

/// Every effect, in the registry's order (by name). Made once: each effect is made once to read
/// its parameters, and let go.
pub fn effects() -> &'static [Effect] {
    static EFFECTS: OnceLock<Vec<Effect>> = OnceLock::new();
    EFFECTS.get_or_init(|| {
        // SAFETY: the registry is complete once the program has started, and every index below
        // its count is an effect; the strings it gives are ended and live for the program.
        let count = unsafe { calmsynth_airwin_count() };
        (0..count)
            .map(|i| unsafe {
                let name = leak(CStr::from_ptr(calmsynth_airwin_name(i)));
                let instance = Instance::new(i as usize, 48_000.0);
                let parameters = (0..calmsynth_airwin_parameters(i))
                    .map(|p| ParameterInfo {
                        name: Box::leak(instance.name(p as usize).into_boxed_str()),
                        default: instance.get(p as usize),
                        display: instance.display(p as usize),
                        label: instance.label(p as usize),
                    })
                    .collect();
                Effect {
                    index: i as usize,
                    name,
                    category: leak(CStr::from_ptr(calmsynth_airwin_category(i))),
                    what: leak(CStr::from_ptr(calmsynth_airwin_what(i))),
                    doc: DOCS.iter().find(|&&(n, _)| n == name).map(|&(_, doc)| doc),
                    chris_order: calmsynth_airwin_chris_order(i),
                    parameters,
                }
            })
            .collect()
    })
}

/// One effect, playing.
pub struct Instance {
    raw: *mut c_void,
}

// SAFETY: an instance is its own state, touched only through `&mut self` or by reading its
// parameters through `&self`, which the effects do not change as they are read.
unsafe impl Send for Instance {}

impl Instance {
    /// A new one of effect `index` of [`effects`] at `sample_rate`. Allocates.
    pub fn new(index: usize, sample_rate: f32) -> Self {
        // SAFETY: the index is checked against the registry's count.
        let count = unsafe { calmsynth_airwin_count() } as usize;
        assert!(index < count, "no Airwindows effect {index}");
        Self { raw: unsafe { calmsynth_airwin_new(index as i32, sample_rate, SEED) } }
    }

    pub fn get(&self, parameter: usize) -> f32 {
        // SAFETY: an effect reads a parameter past its own as nothing, by its switch's default.
        unsafe { calmsynth_airwin_get(self.raw, parameter as i32) }
    }

    pub fn set(&mut self, parameter: usize, value: f32) {
        unsafe { calmsynth_airwin_set(self.raw, parameter as i32, value) }
    }

    /// The effect's name for a parameter.
    pub fn name(&self, parameter: usize) -> String {
        text(|buffer, size| unsafe { calmsynth_airwin_parameter_name(self.raw, parameter as i32, buffer, size) })
    }

    /// What the effect displays for a parameter as it is now.
    pub fn display(&self, parameter: usize) -> String {
        text(|buffer, size| unsafe { calmsynth_airwin_parameter_display(self.raw, parameter as i32, buffer, size) })
    }

    /// The unit the effect labels a parameter's display with, as "dB"; often nothing.
    pub fn label(&self, parameter: usize) -> String {
        text(|buffer, size| unsafe { calmsynth_airwin_parameter_label(self.raw, parameter as i32, buffer, size) })
    }

    /// The sound through the effect, `input` to `output`, as many samples as the shortest of
    /// them. Allocates nothing.
    pub fn process(&mut self, input: [&mut [f32]; 2], output: [&mut [f32]; 2]) {
        let frames = input[0].len().min(input[1].len()).min(output[0].len()).min(output[1].len());
        let [in_left, in_right] = input;
        let [out_left, out_right] = output;
        // SAFETY: each buffer holds `frames` samples, and the inputs are not the outputs.
        unsafe {
            calmsynth_airwin_process(
                self.raw,
                in_left.as_mut_ptr(),
                in_right.as_mut_ptr(),
                out_left.as_mut_ptr(),
                out_right.as_mut_ptr(),
                frames as i32,
            )
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { calmsynth_airwin_free(self.raw) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_is_listed_with_its_parameters_and_most_with_chris_s_post() {
        let all = effects();
        assert!(all.len() > 500, "{}", all.len());
        let density = all.iter().find(|e| e.name == "Density").unwrap();
        assert_eq!(density.category, "Distortion");
        assert_eq!(density.parameters.len(), 4);
        assert!(density.doc.unwrap().contains("Swiss Army Knife"));
        let documented = all.iter().filter(|e| e.doc.is_some()).count();
        assert!(documented * 100 >= all.len() * 95, "{documented} of {}", all.len());
    }

    #[test]
    fn an_instance_is_the_same_each_time_it_is_made_and_played() {
        let play = || {
            let index = effects().iter().find(|e| e.name == "TapeDust").unwrap().index;
            let mut instance = Instance::new(index, 48_000.0);
            instance.set(0, 0.7);
            let mut out = Vec::new();
            for n in 0..2000 {
                let x = (n as f32 * 0.05).sin() * 0.5;
                let (mut l, mut r, mut ol, mut or) = ([x], [x], [0.0], [0.0]);
                instance.process([&mut l, &mut r], [&mut ol, &mut or]);
                out.push((ol[0], or[0]));
            }
            out
        };
        let first = play();
        // Another made and played between, which would move a shared rand().
        let _ = play();
        assert_eq!(first, play());
        assert!(first.iter().any(|&(l, _)| l != 0.0));
    }
}
