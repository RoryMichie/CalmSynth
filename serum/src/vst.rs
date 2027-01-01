//! A VST2 host just large enough to measure Serum: load it, read and set its parameters and its
//! state, and play notes through it offline. The interface is VST2's binary one, written out
//! from its published layout; no SDK is used.

use std::ffi::{CStr, c_void};
use std::ptr;

type Dispatcher = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
type SetParameter = unsafe extern "C" fn(*mut AEffect, i32, f32);
type GetParameter = unsafe extern "C" fn(*mut AEffect, i32) -> f32;
type Process = unsafe extern "C" fn(*mut AEffect, *const *const f32, *const *mut f32, i32);
type HostCallback = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
type Main = unsafe extern "C" fn(HostCallback) -> *mut AEffect;

#[repr(C)]
pub struct AEffect {
    magic: i32,
    dispatcher: Dispatcher,
    process: *const c_void,
    set_parameter: SetParameter,
    get_parameter: GetParameter,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    resvd1: isize,
    resvd2: isize,
    initial_delay: i32,
    real_qualities: i32,
    off_qualities: i32,
    io_ratio: f32,
    object: *mut c_void,
    user: *mut c_void,
    unique_id: i32,
    version: i32,
    process_replacing: Process,
    process_double_replacing: *const c_void,
    future: [u8; 56],
}

const EFF_OPEN: i32 = 0;
const EFF_CLOSE: i32 = 1;
const EFF_GET_PARAM_LABEL: i32 = 6;
const EFF_GET_PARAM_DISPLAY: i32 = 7;
const EFF_GET_PARAM_NAME: i32 = 8;
const EFF_SET_SAMPLE_RATE: i32 = 10;
const EFF_EDIT_OPEN: i32 = 14;
const EFF_EDIT_CLOSE: i32 = 15;
const EFF_EDIT_IDLE: i32 = 19;
const EFF_SET_BLOCK_SIZE: i32 = 11;
const EFF_MAINS_CHANGED: i32 = 12;
const EFF_GET_CHUNK: i32 = 23;
const EFF_SET_CHUNK: i32 = 24;
const EFF_PROCESS_EVENTS: i32 = 25;
const EFF_START_PROCESS: i32 = 71;
const EFF_STOP_PROCESS: i32 = 72;

#[repr(C)]
struct TimeInfo {
    sample_pos: f64,
    sample_rate: f64,
    nano_seconds: f64,
    ppq_pos: f64,
    tempo: f64,
    bar_start_pos: f64,
    cycle_start_pos: f64,
    cycle_end_pos: f64,
    time_sig_numerator: i32,
    time_sig_denominator: i32,
    smpte_offset: i32,
    smpte_frame_rate: i32,
    samples_to_next_clock: i32,
    flags: i32,
}

// The one plugin a process hosts: the callback has no context of its own to find it by.
static mut TIME: TimeInfo = TimeInfo {
    sample_pos: 0.0,
    sample_rate: 44100.0,
    nano_seconds: 0.0,
    ppq_pos: 0.0,
    tempo: 120.0,
    bar_start_pos: 0.0,
    cycle_start_pos: 0.0,
    cycle_end_pos: 0.0,
    time_sig_numerator: 4,
    time_sig_denominator: 4,
    smpte_offset: 0,
    smpte_frame_rate: 0,
    samples_to_next_clock: 0,
    // Transport playing, with tempo, position in quarters, bars, and signature valid.
    flags: 2 | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 13),
};
static mut BLOCK: i32 = 32;
// The song's place, in quarters, at a render's first sample.
static mut START: f64 = 0.0;

unsafe extern "C" fn host(_: *mut AEffect, opcode: i32, _: i32, _: isize, ptr: *mut c_void, _: f32) -> isize {
    unsafe {
        match opcode {
            1 => 2400,                       // version
            7 => &raw mut TIME as isize,     // time info
            16 => TIME.sample_rate as isize, // sample rate
            17 => BLOCK as isize,            // block size
            23 => 2,                         // process level: realtime
            32 | 33 => {
                // vendor, product
                let s = b"CalmSynth\0";
                ptr::copy_nonoverlapping(s.as_ptr(), ptr as *mut u8, s.len());
                1
            }
            37 => {
                // can do
                let what = CStr::from_ptr(ptr as *const i8).to_bytes();
                matches!(what, b"sendVstEvents" | b"sendVstMidiEvent" | b"sendVstTimeInfo") as isize
            }
            _ => 0,
        }
    }
}

#[repr(C)]
struct MidiEvent {
    kind: i32,
    byte_size: i32,
    delta_frames: i32,
    flags: i32,
    note_length: i32,
    note_offset: i32,
    midi: [u8; 4],
    detune: i8,
    note_off_velocity: u8,
    reserved: [u8; 2],
}

#[repr(C)]
struct Events {
    count: i32,
    reserved: isize,
    events: [*mut MidiEvent; 64],
}

pub struct Plugin {
    effect: *mut AEffect,
    _library: libloading::Library,
}

impl Plugin {
    /// Where the song is, in quarters, at a render's first sample: a render that begins before
    /// its notes can put them on a bar line, as a host playing from one does.
    pub fn start_at(&self, quarters: f64) {
        unsafe { START = quarters }
    }

    /// Loads and opens a VST2 plugin at a rate and block size.
    pub fn load(path: &str, rate: f64, block: usize) -> Result<Plugin, String> {
        unsafe {
            TIME.sample_rate = rate;
            BLOCK = block as i32;
            let library = libloading::Library::new(path).map_err(|e| e.to_string())?;
            let main: libloading::Symbol<Main> =
                library.get(b"VSTPluginMain\0").or_else(|_| library.get(b"main\0")).map_err(|e| e.to_string())?;
            let effect = main(host);
            if effect.is_null() || (*effect).magic != i32::from_be_bytes(*b"VstP") {
                return Err("not a VST2 plugin".into());
            }
            let p = Plugin { effect, _library: library };
            p.dispatch(EFF_OPEN, 0, 0, ptr::null_mut(), 0.0);
            p.dispatch(EFF_SET_SAMPLE_RATE, 0, 0, ptr::null_mut(), rate as f32);
            p.dispatch(EFF_SET_BLOCK_SIZE, 0, block as isize, ptr::null_mut(), 0.0);
            p.dispatch(EFF_MAINS_CHANGED, 0, 1, ptr::null_mut(), 0.0);
            p.dispatch(EFF_START_PROCESS, 0, 0, ptr::null_mut(), 0.0);
            Ok(p)
        }
    }

    fn dispatch(&self, op: i32, index: i32, value: isize, p: *mut c_void, opt: f32) -> isize {
        unsafe { ((*self.effect).dispatcher)(self.effect, op, index, value, p, opt) }
    }

    pub fn param_count(&self) -> usize {
        unsafe { (*self.effect).num_params as usize }
    }

    pub fn outputs(&self) -> usize {
        unsafe { (*self.effect).num_outputs as usize }
    }

    fn text(&self, op: i32, index: usize) -> String {
        let mut buf = [0u8; 256];
        self.dispatch(op, index as i32, 0, buf.as_mut_ptr() as *mut c_void, 0.0);
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).trim().to_string()
    }

    pub fn param_name(&self, i: usize) -> String {
        self.text(EFF_GET_PARAM_NAME, i)
    }

    /// The parameter's value as the plugin shows it, with its label.
    pub fn param_display(&self, i: usize) -> String {
        let d = self.text(EFF_GET_PARAM_DISPLAY, i);
        let l = self.text(EFF_GET_PARAM_LABEL, i);
        if l.is_empty() { d } else { format!("{d} {l}") }
    }

    pub fn get(&self, i: usize) -> f32 {
        unsafe { ((*self.effect).get_parameter)(self.effect, i as i32) }
    }

    pub fn set(&self, i: usize, v: f32) {
        unsafe { ((*self.effect).set_parameter)(self.effect, i as i32, v) }
    }

    /// The plugin's state for one program, as it would save it.
    pub fn chunk(&self) -> Vec<u8> {
        let mut data: *mut u8 = ptr::null_mut();
        let size = self.dispatch(EFF_GET_CHUNK, 1, 0, &mut data as *mut *mut u8 as *mut c_void, 0.0);
        if data.is_null() || size <= 0 {
            return Vec::new();
        }
        unsafe { std::slice::from_raw_parts(data, size as usize).to_vec() }
    }

    pub fn set_chunk(&self, chunk: &[u8]) {
        self.dispatch(EFF_SET_CHUNK, 1, chunk.len() as isize, chunk.as_ptr() as *mut c_void, 0.0);
    }

    /// Plays notes, each (start sample, key, velocity, length in samples), for a number of
    /// samples, returning the left and right channels.
    pub fn render(&self, notes: &[(usize, u8, u8, usize)], length: usize, block: usize) -> [Vec<f32>; 2] {
        self.render_with(notes, &[], length, block)
    }

    /// Plays notes as render does, and other MIDI messages, each (sample, bytes), as a pitch bend.
    pub fn render_with(
        &self,
        notes: &[(usize, u8, u8, usize)],
        messages: &[(usize, [u8; 3])],
        length: usize,
        block: usize,
    ) -> [Vec<f32>; 2] {
        let outs = self.outputs().max(2);
        let mut out = [vec![0.0f32; length], vec![0.0f32; length]];
        let mut bufs = vec![vec![0.0f32; block]; outs];
        let inputs = vec![vec![0.0f32; block]; 2];
        let mut at = 0;
        while at < length {
            let n = block.min(length - at);
            let mut events: Vec<MidiEvent> = Vec::new();
            for &(start, key, vel, len) in notes {
                for (t, on) in [(start, true), (start + len, false)] {
                    if t >= at && t < at + n {
                        events.push(MidiEvent {
                            kind: 1,
                            byte_size: size_of::<MidiEvent>() as i32,
                            delta_frames: (t - at) as i32,
                            flags: 1,
                            note_length: 0,
                            note_offset: 0,
                            midi: if on { [0x90, key, vel, 0] } else { [0x80, key, 0, 0] },
                            detune: 0,
                            note_off_velocity: 0,
                            reserved: [0; 2],
                        });
                    }
                }
            }
            for &(t, bytes) in messages {
                if t >= at && t < at + n {
                    events.push(MidiEvent {
                        kind: 1,
                        byte_size: size_of::<MidiEvent>() as i32,
                        delta_frames: (t - at) as i32,
                        flags: 1,
                        note_length: 0,
                        note_offset: 0,
                        midi: [bytes[0], bytes[1], bytes[2], 0],
                        detune: 0,
                        note_off_velocity: 0,
                        reserved: [0; 2],
                    });
                }
            }
            events.sort_by_key(|e| e.delta_frames);
            if !events.is_empty() {
                let mut list =
                    Events { count: events.len().min(64) as i32, reserved: 0, events: [ptr::null_mut(); 64] };
                for (slot, e) in list.events.iter_mut().zip(events.iter_mut()) {
                    *slot = e;
                }
                self.dispatch(EFF_PROCESS_EVENTS, 0, 0, &mut list as *mut Events as *mut c_void, 0.0);
            }
            unsafe {
                TIME.sample_pos = at as f64;
                TIME.ppq_pos = START + at as f64 / TIME.sample_rate * TIME.tempo / 60.0;
            }
            let ins: Vec<*const f32> = inputs.iter().map(|b| b.as_ptr()).collect();
            let outp: Vec<*mut f32> = bufs.iter_mut().map(|b| b.as_mut_ptr()).collect();
            unsafe { ((*self.effect).process_replacing)(self.effect, ins.as_ptr(), outp.as_ptr(), n as i32) };
            for c in 0..2 {
                out[c][at..at + n].copy_from_slice(&bufs[c][..n]);
            }
            at += n;
        }
        out
    }
}

/// A window of the Windows API, made only to hold a plugin's editor and never shown.
#[cfg(windows)]
mod window {
    use std::ffi::c_void;
    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: [i32; 2],
        private: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn CreateDesktopW(name: *const u16, device: *const u16, mode: *const c_void, flags: u32, access: u32, sa: *const c_void) -> *mut c_void;
        fn SetThreadDesktop(desktop: *mut c_void) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
    }
    /// Moves this thread onto a desktop of its own that is never switched to, before it makes
    /// any window: whatever window a plugin's editor makes, even one it shows itself (Electra X
    /// shows a window of its own), is there and not on the player's screen, and cannot take the
    /// focus from the screen reader.
    pub fn unseen_desktop() -> Result<(), String> {
        let name: Vec<u16> = format!("calmsynth-host-{}\0", std::process::id()).encode_utf16().collect();
        // DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS and the rest a
        // thread on it needs: GENERIC_ALL.
        let desktop = unsafe { CreateDesktopW(name.as_ptr(), std::ptr::null(), std::ptr::null(), 0, 0x1000_0000, std::ptr::null()) };
        if desktop.is_null() || unsafe { SetThreadDesktop(desktop) } == 0 {
            return Err("could not make a desktop of its own for the plugin's windows".into());
        }
        Ok(())
    }

    /// A window of the STATIC class with a caption and borders, as an editor expects, but not
    /// WS_VISIBLE: it is never on the screen and never takes the focus.
    pub fn hidden() -> *mut c_void {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let name: Vec<u16> = "CalmSynth host\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        unsafe { CreateWindowExW(0, class.as_ptr(), name.as_ptr(), 0x00CF_0000, 0, 0, 900, 700, null, null, null, null) }
    }
    pub fn destroy(hwnd: *mut c_void) {
        unsafe { DestroyWindow(hwnd) };
    }
    /// Hands on whatever messages are waiting for this thread's windows.
    pub fn pump() {
        let mut msg = Msg { hwnd: std::ptr::null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, pt: [0; 2], private: 0 };
        unsafe {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, 1) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Puts this thread on a desktop of its own, never seen, for every window a plugin makes. Call
/// it first, before a plugin is loaded: Windows lets a thread change desktops only before it has
/// made a window.
#[cfg(windows)]
pub fn unseen_desktop() -> Result<(), String> {
    window::unseen_desktop()
}

impl Plugin {
    /// Opens the plugin's editor in a window that is never shown, for a plugin that does not
    /// play until its editor has been opened (Electra X). Returns the window, to be closed by
    /// `close_editor`.
    #[cfg(windows)]
    pub fn open_editor_hidden(&self) -> *mut c_void {
        let hwnd = window::hidden();
        self.dispatch(EFF_EDIT_OPEN, 0, 0, hwnd, 0.0);
        self.idle(0.5);
        hwnd
    }

    /// Lets the editor run for a while, as a host's idle does: its messages handed on and its
    /// idle called every 10 ms.
    #[cfg(windows)]
    pub fn idle(&self, seconds: f64) {
        let start = std::time::Instant::now();
        while start.elapsed().as_secs_f64() < seconds {
            window::pump();
            self.dispatch(EFF_EDIT_IDLE, 0, 0, ptr::null_mut(), 0.0);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[cfg(windows)]
    pub fn close_editor(&self, hwnd: *mut c_void) {
        self.dispatch(EFF_EDIT_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        window::destroy(hwnd);
    }
}

#[repr(C)]
struct SysexEvent {
    kind: i32,
    byte_size: i32,
    delta_frames: i32,
    flags: i32,
    dump_bytes: i32,
    reserved_1: isize,
    dump: *mut u8,
    reserved_2: isize,
}

impl Plugin {
    /// Hands the plugin a system exclusive message, F0 to F7, as a host passes one from MIDI,
    /// and runs a block so that it is taken: a DX7 voice for Dexed.
    pub fn send_sysex(&self, message: &[u8], block: usize) {
        let mut data = message.to_vec();
        let mut event = SysexEvent {
            kind: 6,
            byte_size: size_of::<SysexEvent>() as i32,
            delta_frames: 0,
            flags: 0,
            dump_bytes: data.len() as i32,
            reserved_1: 0,
            dump: data.as_mut_ptr(),
            reserved_2: 0,
        };
        let mut list = Events { count: 1, reserved: 0, events: [ptr::null_mut(); 64] };
        list.events[0] = &mut event as *mut SysexEvent as *mut MidiEvent;
        self.dispatch(EFF_PROCESS_EVENTS, 0, 0, &mut list as *mut Events as *mut c_void, 0.0);
        let outs = self.outputs().max(2);
        let mut bufs = vec![vec![0.0f32; block]; outs];
        let inputs = vec![vec![0.0f32; block]; 2];
        let ins: Vec<*const f32> = inputs.iter().map(|b| b.as_ptr()).collect();
        let outp: Vec<*mut f32> = bufs.iter_mut().map(|b| b.as_mut_ptr()).collect();
        unsafe { ((*self.effect).process_replacing)(self.effect, ins.as_ptr(), outp.as_ptr(), block as i32) };
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        self.dispatch(EFF_STOP_PROCESS, 0, 0, ptr::null_mut(), 0.0);
        self.dispatch(EFF_MAINS_CHANGED, 0, 0, ptr::null_mut(), 0.0);
        self.dispatch(EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
    }
}
