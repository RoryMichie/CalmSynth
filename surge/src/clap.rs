//! A CLAP host just large enough to measure Surge XT: load it, read and set its parameters, load
//! its state, and play notes through it offline, all from one thread. The ABI is clap-sys's.
//!
//! The thread that loads the plugin is its main thread and its audio thread both, as nothing
//! here runs at once; the host's own callbacks (restart, process, callback requests) do nothing,
//! and it offers the plugin no extensions. Surge XT (a JUCE plugin wrapped by
//! clap-juce-extensions) asks for log, thread-check, thread-pool, audio-ports(-config),
//! note-ports, timer-support, posix-fd-support, resource-directory, latency, gui, params,
//! track-info, state, note-name, remote-controls, voice-info, context-menu, and preset-load, and
//! works with none of them (Surge XT 1.3.0 installed, and the 1.4.0 nightly of 2 November 2026).
//!
//! What was found of Surge, by experiment (4 November 2026):
//!
//! * State: the state extension's load takes exactly what Surge's getStateInformation gives, its
//!   saveRaw: the 'sub3' header, the patch XML, then any wavetables. That is a .fxp's chunk, the
//!   bytes after its 60-byte FXP header; nothing of JUCE's is wrapped round it either way. The
//!   whole .fxp is refused without a word: load returns true and the patch is unchanged, as
//!   Surge's load_patch reads anything not tagged 'sub3' as bare XML, which then fails to parse.
//!   Bare XML alone is taken, wavetables aside. A loaded patch is only read part way through the
//!   next process call, so a block or two is run before anything is read back.
//! * Parameters: all 775 are 0 to 1 in CLAP, JUCE's normalised values, with a default of 0 given
//!   for every one whatever it is. A stepped parameter reads back at its own point within the
//!   step, 0.005 + 0.99 * step / (steps - 1) (Wavetable, osc type 2 of 0 to 11, is 0.185, not
//!   2 / 11), and value_to_text and text_to_value turn values to and from what Surge shows;
//!   text_to_value reads a number outside the parameter's range as 0 rather than failing.
//!   Values set by events take in that process call; a new oscillator type then puts that
//!   oscillator's other parameters to the type's defaults.
//! * Process: Surge runs in blocks of 32 samples inside any block given it, with events taken at
//!   the start of the 32 they fall in, and its output is not delayed. Two renders of the same
//!   note are not the same sample for sample, though their peaks agree within 0.5 %; why (a
//!   random starting phase, most likely) is not yet traced.

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::*;
use clap_sys::ext::params::{CLAP_EXT_PARAMS, clap_param_info, clap_plugin_params};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use clap_sys::process::clap_process;
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;

/// Where Surge XT's installer puts its CLAP plugin.
pub const SURGE_XT: &str = r"C:\Program Files\Common Files\CLAP\Surge Synth Team\Surge XT.clap";

/// One of the plugin's parameters, as its params extension describes it.
#[derive(Clone, Debug)]
pub struct ParamInfo {
    pub id: u32,
    pub flags: u32,
    pub cookie: *mut c_void,
    pub name: String,
    pub module: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}

/// An event for the plugin, the clap-sys struct whole so that its header may be handed over.
#[derive(Clone, Copy)]
enum Event {
    Note(clap_event_note),
    Param(clap_event_param_value),
}

impl Event {
    fn header(&self) -> &clap_event_header {
        match self {
            Event::Note(e) => &e.header,
            Event::Param(e) => &e.header,
        }
    }
}

// The host's callbacks. The plugin asks for them on its own threads in a live host; here every
// call comes back on the thread that called into it, and none needs doing.
unsafe extern "C" fn host_get_extension(_: *const clap_host, id: *const c_char) -> *const c_void {
    if std::env::var_os("SURGE_HOST_DEBUG").is_some() {
        // Sound: the plugin passes a nul-terminated id, as CLAP requires.
        eprintln!("host extension asked for: {:?}", unsafe { CStr::from_ptr(id) });
    }
    ptr::null()
}
unsafe extern "C" fn host_nothing(_: *const clap_host) {}

unsafe extern "C" fn events_size(list: *const clap_input_events) -> u32 {
    // Sound: ctx is the Vec<Event> that process or flush made the list from, alive for the call.
    unsafe { (*((*list).ctx as *const Vec<Event>)).len() as u32 }
}
unsafe extern "C" fn events_get(list: *const clap_input_events, i: u32) -> *const clap_event_header {
    // Sound: as events_size; an index past the end gives null rather than reading past it.
    unsafe {
        let events = &*((*list).ctx as *const Vec<Event>);
        events.get(i as usize).map_or(ptr::null(), |e| e.header() as *const _)
    }
}
unsafe extern "C" fn events_push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
    true
}

unsafe extern "C" fn read_stream(stream: *const clap_istream, buffer: *mut c_void, size: u64) -> i64 {
    // Sound: ctx is a (bytes, position) pair that load keeps alive through the call, and at most
    // size bytes are written to the plugin's buffer, which it says holds that many.
    unsafe {
        let (data, at) = &mut *((*stream).ctx as *mut (&[u8], usize));
        let n = (size as usize).min(data.len() - *at);
        ptr::copy_nonoverlapping(data.as_ptr().add(*at), buffer as *mut u8, n);
        *at += n;
        n as i64
    }
}
unsafe extern "C" fn write_stream(stream: *const clap_ostream, buffer: *const c_void, size: u64) -> i64 {
    // Sound: ctx is the Vec<u8> save keeps alive, and the plugin's buffer holds size bytes.
    unsafe {
        let out = &mut *((*stream).ctx as *mut Vec<u8>);
        out.extend_from_slice(std::slice::from_raw_parts(buffer as *const u8, size as usize));
        size as i64
    }
}

fn text(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A CLAP plugin, created, activated, and processing.
pub struct Plugin {
    plugin: *const clap_plugin,
    /// The plugin's version, as its descriptor gives it.
    pub version: String,
    entry: *const clap_plugin_entry,
    params: *const clap_plugin_params,
    state: *const clap_plugin_state,
    // The plugin keeps a pointer to the host for its life, so it is boxed to stay put.
    _host: Box<clap_host>,
    _strings: [CString; 4],
    pending: Vec<Event>,
    steady: i64,
    block: usize,
    library: Option<libloading::Library>,
}

impl Plugin {
    /// Loads the plugin file at path and creates the plugin of that name in it (by name, as an
    /// id may change between versions), activated at a rate and largest block, and processing.
    pub fn load(path: &str, name: &str, rate: f64, block: usize) -> Result<Plugin, String> {
        let strings = [c"CalmSynth surge-host", c"CalmComputers", c"https://rmichie.com", c"0.1.0"].map(CString::from);
        let host = Box::new(clap_host {
            clap_version: CLAP_VERSION,
            host_data: ptr::null_mut(),
            name: strings[0].as_ptr(),
            vendor: strings[1].as_ptr(),
            url: strings[2].as_ptr(),
            version: strings[3].as_ptr(),
            get_extension: Some(host_get_extension),
            request_restart: Some(host_nothing),
            request_process: Some(host_nothing),
            request_callback: Some(host_nothing),
        });
        // Sound: the library is a CLAP plugin, whose one export clap_entry is a clap_plugin_entry
        // that lives as long as the library, which the Plugin keeps until it is done with it.
        // Every pointer the plugin returns is checked for null before it is followed, and every
        // function in its tables before it is called.
        unsafe {
            let library = libloading::Library::new(path).map_err(|e| e.to_string())?;
            let entry = *library.get::<*const clap_plugin_entry>(b"clap_entry\0").map_err(|e| e.to_string())?;
            if entry.is_null() {
                return Err("no clap_entry".into());
            }
            let c_path = CString::new(path).unwrap();
            if !((*entry).init.ok_or("no init")?)(c_path.as_ptr()) {
                return Err("the plugin's entry would not init".into());
            }
            let factory = ((*entry).get_factory.ok_or("no get_factory")?)(CLAP_PLUGIN_FACTORY_ID.as_ptr())
                as *const clap_plugin_factory;
            if factory.is_null() {
                return Err("no plugin factory".into());
            }
            let count = ((*factory).get_plugin_count.ok_or("no plugin count")?)(factory);
            let mut id = None;
            let mut version = String::new();
            let mut names = Vec::new();
            for i in 0..count {
                let d = ((*factory).get_plugin_descriptor.ok_or("no descriptors")?)(factory, i);
                if d.is_null() {
                    continue;
                }
                let n = CStr::from_ptr((*d).name).to_string_lossy().into_owned();
                if n == name {
                    id = Some(CStr::from_ptr((*d).id).to_owned());
                    if !(*d).version.is_null() {
                        version = CStr::from_ptr((*d).version).to_string_lossy().into_owned();
                    }
                }
                names.push(n);
            }
            let id = id.ok_or_else(|| format!("no plugin named {name}; there are {names:?}"))?;
            let plugin = ((*factory).create_plugin.ok_or("no create_plugin")?)(factory, &*host, id.as_ptr());
            if plugin.is_null() {
                return Err(format!("{name} would not be created"));
            }
            let mut p = Plugin {
                plugin,
                version,
                entry,
                params: ptr::null(),
                state: ptr::null(),
                _host: host,
                _strings: strings,
                pending: Vec::new(),
                steady: 0,
                block,
                library: Some(library),
            };
            if !((*plugin).init.ok_or("no plugin init")?)(plugin) {
                return Err(format!("{name} would not init"));
            }
            let get_extension = (*plugin).get_extension.ok_or("no get_extension")?;
            p.params = get_extension(plugin, CLAP_EXT_PARAMS.as_ptr()) as *const clap_plugin_params;
            p.state = get_extension(plugin, CLAP_EXT_STATE.as_ptr()) as *const clap_plugin_state;
            if !((*plugin).activate.ok_or("no activate")?)(plugin, rate, 1, block as u32) {
                return Err(format!("{name} would not activate"));
            }
            if !((*plugin).start_processing.ok_or("no start_processing")?)(plugin) {
                return Err(format!("{name} would not start processing"));
            }
            Ok(p)
        }
    }

    /// Every parameter the plugin has.
    pub fn params(&self) -> Vec<ParamInfo> {
        if self.params.is_null() {
            return Vec::new();
        }
        let mut out = Vec::new();
        // Sound: params is the plugin's params extension, checked non-null, and info a
        // clap_param_info of our own for get_info to fill.
        unsafe {
            let (Some(count), Some(get_info)) = ((*self.params).count, (*self.params).get_info) else {
                return out;
            };
            for i in 0..count(self.plugin) {
                let mut info: clap_param_info = std::mem::zeroed();
                if get_info(self.plugin, i, &mut info) {
                    out.push(ParamInfo {
                        id: info.id,
                        flags: info.flags,
                        cookie: info.cookie,
                        name: text(&info.name),
                        module: text(&info.module),
                        min: info.min_value,
                        max: info.max_value,
                        default: info.default_value,
                    });
                }
            }
        }
        out
    }

    /// A parameter's value, in the units of its min and max.
    pub fn get(&self, id: u32) -> Option<f64> {
        let mut v = 0.0;
        // Sound: as params, with v ours for get_value to fill.
        let ok =
            !self.params.is_null() && unsafe { (*self.params).get_value.is_some_and(|f| f(self.plugin, id, &mut v)) };
        ok.then_some(v)
    }

    /// A value of a parameter as the plugin would show it.
    pub fn display(&self, id: u32, value: f64) -> Option<String> {
        let mut buf = [0 as c_char; 256];
        // Sound: as params, with the buffer ours and its size given.
        let ok = !self.params.is_null()
            && unsafe {
                (*self.params)
                    .value_to_text
                    .is_some_and(|f| f(self.plugin, id, value, buf.as_mut_ptr(), buf.len() as u32))
            };
        ok.then(|| text(&buf))
    }

    /// The value of a parameter that the plugin reads a text as, the inverse of display.
    pub fn parse(&self, id: u32, text: &str) -> Option<f64> {
        let text = CString::new(text).ok()?;
        let mut v = 0.0;
        // Sound: as params, with the text nul-terminated and v ours for text_to_value to fill.
        let ok = !self.params.is_null()
            && unsafe { (*self.params).text_to_value.is_some_and(|f| f(self.plugin, id, text.as_ptr(), &mut v)) };
        ok.then_some(v)
    }

    /// Sets a parameter, in the units of its min and max, at the start of the next block.
    pub fn set(&mut self, param: &ParamInfo, value: f64) {
        self.pending.push(Event::Param(clap_event_param_value {
            header: header::<clap_event_param_value>(CLAP_EVENT_PARAM_VALUE, 0),
            param_id: param.id,
            cookie: param.cookie,
            note_id: -1,
            port_index: -1,
            channel: -1,
            key: -1,
            value,
        }));
    }

    /// Loads a state, as the state extension's load takes it; false if the plugin refused it.
    pub fn load_state(&self, data: &[u8]) -> bool {
        if self.state.is_null() {
            return false;
        }
        let mut ctx: (&[u8], usize) = (data, 0);
        let stream = clap_istream { ctx: &mut ctx as *mut _ as *mut c_void, read: Some(read_stream) };
        // Sound: state is the plugin's state extension, checked non-null; stream and its ctx
        // outlive the call, and the plugin keeps neither after it.
        unsafe { (*self.state).load.is_some_and(|f| f(self.plugin, &stream)) }
    }

    /// The plugin's state, as the state extension's save gives it.
    pub fn save_state(&self) -> Option<Vec<u8>> {
        if self.state.is_null() {
            return None;
        }
        let mut out: Vec<u8> = Vec::new();
        let stream = clap_ostream { ctx: &mut out as *mut _ as *mut c_void, write: Some(write_stream) };
        // Sound: as load_state, with out the stream's ctx.
        let ok = unsafe { (*self.state).save.is_some_and(|f| f(self.plugin, &stream)) };
        ok.then_some(out)
    }

    /// Processes one block of n samples, at most the block size given to load, with no input and
    /// the events pending and these besides, returning the left and right channels.
    fn process(&mut self, n: usize, mut events: Vec<Event>) -> [Vec<f32>; 2] {
        events.splice(0..0, self.pending.drain(..));
        events.sort_by_key(|e| e.header().time);
        let mut left = vec![0.0f32; n];
        let mut right = vec![0.0f32; n];
        let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
        let mut output = clap_audio_buffer {
            data32: channels.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: 2,
            latency: 0,
            constant_mask: 0,
        };
        let input = clap_input_events {
            ctx: &mut events as *mut _ as *mut c_void,
            size: Some(events_size),
            get: Some(events_get),
        };
        let out_events = clap_output_events { ctx: ptr::null_mut(), try_push: Some(events_push) };
        let process = clap_process {
            steady_time: self.steady,
            frames_count: n as u32,
            transport: ptr::null(),
            audio_inputs: ptr::null(),
            audio_outputs: &mut output,
            audio_inputs_count: 0,
            audio_outputs_count: 1,
            in_events: &input,
            out_events: &out_events,
        };
        // Sound: every buffer and list process points to is ours and outlives the call, the two
        // channels hold n samples each, and n is within the largest block the plugin was
        // activated for.
        unsafe {
            if let Some(f) = (*self.plugin).process {
                f(self.plugin, &process);
            }
        }
        self.steady += n as i64;
        [left, right]
    }

    /// Runs the plugin on silence for a number of samples, so that what was set or loaded takes.
    pub fn idle(&mut self, length: usize) {
        self.render(&[], length);
    }

    /// Plays notes, each (start sample, key, velocity 0 to 127, length in samples), for a number
    /// of samples, returning the left and right channels.
    pub fn render(&mut self, notes: &[(usize, u8, u8, usize)], length: usize) -> [Vec<f32>; 2] {
        let mut out = [Vec::with_capacity(length), Vec::with_capacity(length)];
        let mut at = 0;
        while at < length {
            let n = self.block.min(length - at);
            let mut events = Vec::new();
            for &(start, key, velocity, held) in notes {
                for (t, on) in [(start, true), (start + held, false)] {
                    if t >= at && t < at + n {
                        events.push(Event::Note(clap_event_note {
                            header: header::<clap_event_note>(
                                if on { CLAP_EVENT_NOTE_ON } else { CLAP_EVENT_NOTE_OFF },
                                (t - at) as u32,
                            ),
                            note_id: -1,
                            port_index: 0,
                            channel: 0,
                            key: key as i16,
                            // Surge takes 127 times this as a char, cut toward 0, which gives
                            // back every velocity from 0 to 127 exactly in f64.
                            velocity: if on { velocity as f64 / 127.0 } else { 0.0 },
                        }));
                    }
                }
            }
            let [l, r] = self.process(n, events);
            out[0].extend_from_slice(&l);
            out[1].extend_from_slice(&r);
            at += n;
        }
        out
    }
}

fn header<T>(kind: u16, time: u32) -> clap_event_header {
    clap_event_header { size: size_of::<T>() as u32, time, space_id: CLAP_CORE_EVENT_SPACE_ID, type_: kind, flags: 0 }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        // Sound: the plugin was created, activated, and started in load, and is stopped,
        // deactivated, and destroyed in that order, before the entry is deinited.
        unsafe {
            if let Some(f) = (*self.plugin).stop_processing {
                f(self.plugin);
            }
            if let Some(f) = (*self.plugin).deactivate {
                f(self.plugin);
            }
            if let Some(f) = (*self.plugin).destroy {
                f(self.plugin);
            }
            if let Some(f) = (*self.entry).deinit {
                f();
            }
        }
        drop(self.library.take());
    }
}
