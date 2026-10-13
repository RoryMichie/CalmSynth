//! A VST2 host just large enough to measure Serum: load it, read and set its parameters and its
//! state, and play notes through it offline. The interface is VST2's binary one, written out
//! from its published layout; no SDK is used.

use std::ffi::{c_void, CStr};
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

unsafe extern "C" fn host(_: *mut AEffect, opcode: i32, _: i32, _: isize, ptr: *mut c_void, _: f32) -> isize {
    unsafe {
        match opcode {
            1 => 2400,                                       // version
            7 => &raw mut TIME as isize,                     // time info
            16 => TIME.sample_rate as isize,                 // sample rate
            17 => BLOCK as isize,                            // block size
            23 => 2,                                         // process level: realtime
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
    /// Loads and opens a VST2 plugin at a rate and block size.
    pub fn load(path: &str, rate: f64, block: usize) -> Result<Plugin, String> {
        unsafe {
            TIME.sample_rate = rate;
            BLOCK = block as i32;
            let library = libloading::Library::new(path).map_err(|e| e.to_string())?;
            let main: libloading::Symbol<Main> = library
                .get(b"VSTPluginMain\0")
                .or_else(|_| library.get(b"main\0"))
                .map_err(|e| e.to_string())?;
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
            events.sort_by_key(|e| e.delta_frames);
            if !events.is_empty() {
                let mut list = Events { count: events.len().min(64) as i32, reserved: 0, events: [ptr::null_mut(); 64] };
                for (slot, e) in list.events.iter_mut().zip(events.iter_mut()) {
                    *slot = e;
                }
                self.dispatch(EFF_PROCESS_EVENTS, 0, 0, &mut list as *mut Events as *mut c_void, 0.0);
            }
            unsafe {
                TIME.sample_pos = at as f64;
                TIME.ppq_pos = at as f64 / TIME.sample_rate * TIME.tempo / 60.0;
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
