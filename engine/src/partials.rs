//! Partials as a stream (docs/engine/partials.md): how a port of [`Signal::Partials`] carries a
//! list of up to [`MOST`] sines through a patch whose every port carries numbers at the host's
//! rate.
//!
//! The list is cut into [`GROUPS`] groups of [`LANES`] partials, and each sample carries one
//! group: channel 0 says which, and the rest carry each of its partials' fields, a channel for each
//! field of each lane. Partial `group * LANES + lane` is its slot. A source counts its groups round
//! and round, so every partial is said again every [`GROUPS`] samples, a frame: 1.3 ms at 48 kHz.
//! What hears the stream keeps what it was last told of each slot; so the stream may be delayed,
//! padded for latency, or cut into any spans, and a slot is still known by the group that carries
//! it, not by when it came.
//!
//! The fields of a partial:
//!
//! * frequency, in hertz;
//! * amplitude, the sine's peak, so 1 is a sine from -1 to 1; 0 is a slot with nothing in it;
//! * pan, -1 to 1, a balance as the pan module's: at 0 both sides at the amplitude;
//! * phase, in cycles, added to where the sine is;
//! * number, which partial it is, 1 for the fundamental: what a module choosing partials by number
//!   reads, kept by a partial wherever its frequency goes. 0 for an empty slot.
//!
//! [`Signal::Partials`]: crate::Signal::Partials

use crate::module::{ModuleSpec, Signal, VoiceInputs, VoiceOutputs};

/// Whether a module hears or gives partials. Such a module plays at the host's rate wherever it
/// is, as a frame's samples within an oversampled flow could not all cross its edge
/// (docs/engine/partials.md, section 5).
pub fn carries(spec: &dyn ModuleSpec) -> bool {
    spec.inputs().iter().any(|input| input.signal == Signal::Partials)
        || spec.outputs().iter().any(|output| output.signal == Signal::Partials)
}

/// Whether output `port` of a module gives partials: a connection from it into a module with
/// fewer voices takes the newest voice's, as a modulation's does, and never their sum.
pub fn gives(spec: &dyn ModuleSpec, port: usize) -> bool {
    spec.outputs().get(port).is_some_and(|output| output.signal == Signal::Partials)
}

/// Partials carried in each sample.
pub const LANES: usize = 16;
/// Samples to a frame, in which every slot is said once.
pub const GROUPS: usize = 64;
/// The most partials a stream carries.
pub const MOST: usize = LANES * GROUPS;
/// The fields of a partial, in the order of their channels.
pub const FIELDS: usize = 5;
/// The channels of a port of partials: the group, and each field of each lane.
pub const CHANNELS: usize = 1 + FIELDS * LANES;

/// A field of a partial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Frequency = 0,
    Amplitude = 1,
    Pan = 2,
    Phase = 3,
    Number = 4,
}

impl Field {
    pub const ALL: [Field; FIELDS] = [Field::Frequency, Field::Amplitude, Field::Pan, Field::Phase, Field::Number];
}

/// The channel saying which group a sample carries.
pub const GROUP: usize = 0;

/// The channel of a field of a lane.
pub const fn channel(field: Field, lane: usize) -> usize {
    1 + field as usize * LANES + lane
}

/// The group a sample says it carries, held to the groups there are, so a stream of nothing (an
/// input with nothing connected hears 0) is group 0 with every slot empty.
#[inline(always)]
pub fn group_of(sample: f32) -> usize {
    // A sample of the group channel is a whole number from 0 to 63, exactly, from any source.
    (sample as usize).min(GROUPS - 1)
}

/// The slot of a lane of a group.
#[inline(always)]
pub const fn slot(group: usize, lane: usize) -> usize {
    group * LANES + lane
}

/// A stream heard at a port, for one voice and one span.
#[derive(Clone, Copy)]
pub struct Heard<'a> {
    pub group: &'a [f32],
    channels: [&'a [f32]; CHANNELS],
}

impl<'a> Heard<'a> {
    pub fn new(inputs: &VoiceInputs<'a>, port: usize) -> Self {
        let channels = std::array::from_fn(|channel| inputs.channel(port, channel));
        Self { group: channels[GROUP], channels }
    }

    /// What one field of one lane carries over the span.
    #[inline(always)]
    pub fn field(&self, field: Field, lane: usize) -> &'a [f32] {
        self.channels[channel(field, lane)]
    }

    /// The span's length.
    pub fn span(&self) -> usize {
        self.group.len()
    }
}

/// Copies the group and the fields not named from a stream heard to an output, as a module
/// that changes some fields passes the rest on.
pub fn pass_except(heard: &Heard<'_>, outputs: &mut VoiceOutputs<'_>, port: usize, changed: &[Field]) {
    outputs.channel(port, GROUP).copy_from_slice(heard.group);
    for field in Field::ALL.into_iter().filter(|field| !changed.contains(field)) {
        for lane in 0..LANES {
            outputs.channel(port, channel(field, lane)).copy_from_slice(heard.field(field, lane));
        }
    }
}

/// Where a source is in its round of groups: the group each sample of a span carries.
#[derive(Clone, Copy, Debug, Default)]
pub struct Round {
    next: usize,
}

impl Round {
    /// The group the first sample of the next span carries.
    pub fn first(&self) -> usize {
        self.next
    }

    /// Writes the group channel for a span and moves on past it.
    pub fn write(&mut self, groups: &mut [f32]) {
        for (k, sample) in groups.iter_mut().enumerate() {
            *sample = ((self.next + k) % GROUPS) as f32;
        }
        self.next = (self.next + groups.len()) % GROUPS;
    }
}

/// Every slot's fields as last heard, kept by a module that hears a stream: what a module
/// working on whole frames, or on two streams at once, reads a slot from whenever it needs it.
#[derive(Clone, Debug)]
pub struct Slots {
    pub frequency: Box<[f32; MOST]>,
    pub amplitude: Box<[f32; MOST]>,
    pub pan: Box<[f32; MOST]>,
    pub phase: Box<[f32; MOST]>,
    pub number: Box<[f32; MOST]>,
}

impl Default for Slots {
    fn default() -> Self {
        Self {
            frequency: Box::new([0.0; MOST]),
            amplitude: Box::new([0.0; MOST]),
            pan: Box::new([0.0; MOST]),
            phase: Box::new([0.0; MOST]),
            number: Box::new([0.0; MOST]),
        }
    }
}

impl Slots {
    /// Bytes a set of slots allocates.
    pub const MEMORY: usize = FIELDS * MOST * std::mem::size_of::<f32>();

    /// Takes in what sample `k` of a stream says of its group's slots.
    #[inline]
    pub fn hear(&mut self, heard: &Heard<'_>, k: usize) -> usize {
        let group = group_of(heard.group[k]);
        for lane in 0..LANES {
            let at = slot(group, lane);
            self.frequency[at] = heard.field(Field::Frequency, lane)[k];
            self.amplitude[at] = heard.field(Field::Amplitude, lane)[k];
            self.pan[at] = heard.field(Field::Pan, lane)[k];
            self.phase[at] = heard.field(Field::Phase, lane)[k];
            self.number[at] = heard.field(Field::Number, lane)[k];
        }
        group
    }

    /// Every slot emptied.
    pub fn clear(&mut self) {
        for field in [&mut self.frequency, &mut self.amplitude, &mut self.pan, &mut self.phase, &mut self.number] {
            field.fill(0.0);
        }
    }
}

/// One partial's fields, as a module working on partials one at a time reads and changes them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Partial {
    pub frequency: f32,
    pub amplitude: f32,
    pub pan: f32,
    pub phase: f32,
    pub number: f32,
}

impl Partial {
    /// Partial `lane` of sample `k` of a stream.
    #[inline(always)]
    pub fn of(heard: &Heard<'_>, lane: usize, k: usize) -> Self {
        Self {
            frequency: heard.field(Field::Frequency, lane)[k],
            amplitude: heard.field(Field::Amplitude, lane)[k],
            pan: heard.field(Field::Pan, lane)[k],
            phase: heard.field(Field::Phase, lane)[k],
            number: heard.field(Field::Number, lane)[k],
        }
    }

    /// This partial moved `weight` of the way to `to`: 0 is this one, 1 the other.
    #[inline(always)]
    pub fn towards(self, to: Self, weight: f32) -> Self {
        if weight >= 1.0 {
            return to;
        }
        if weight <= 0.0 {
            return self;
        }
        let between = |a: f32, b: f32| a + (b - a) * weight;
        Self {
            frequency: between(self.frequency, to.frequency),
            amplitude: between(self.amplitude, to.amplitude),
            pan: between(self.pan, to.pan),
            phase: between(self.phase, to.phase),
            number: self.number,
        }
    }
}

/// A stream heard, each partial changed by `change` and written to output `port`: given the
/// sample, the lane, the slot, and the partial, it changes the partial in place. The group goes
/// through as it came, so the output carries the same slots in the same samples. An empty slot,
/// number 0 at no amplitude, is passed on as it came without `change` seeing it.
pub fn reshape(
    heard: &Heard<'_>,
    outputs: &mut VoiceOutputs<'_>,
    port: usize,
    mut change: impl FnMut(usize, usize, usize, &mut Partial),
) {
    let span = heard.span();
    outputs.channel(port, GROUP).copy_from_slice(heard.group);
    for lane in 0..LANES {
        let [frequency, amplitude, pan, phase, number] = Field::ALL.map(|field| heard.field(field, lane));
        let [out_frequency, out_amplitude, out_pan, out_phase, out_number] =
            outputs.channels(Field::ALL.map(|field| (port, channel(field, lane))));
        out_frequency.copy_from_slice(&frequency[..span]);
        out_amplitude.copy_from_slice(&amplitude[..span]);
        out_pan.copy_from_slice(&pan[..span]);
        out_phase.copy_from_slice(&phase[..span]);
        out_number.copy_from_slice(&number[..span]);
        for k in 0..span {
            if amplitude[k] == 0.0 && number[k] == 0.0 {
                continue;
            }
            let mut partial = Partial {
                frequency: frequency[k],
                amplitude: amplitude[k],
                pan: pan[k],
                phase: phase[k],
                number: number[k],
            };
            change(k, lane, slot(group_of(heard.group[k]), lane), &mut partial);
            out_frequency[k] = partial.frequency;
            out_amplitude[k] = partial.amplitude;
            out_pan[k] = partial.pan;
            out_phase[k] = partial.phase;
            out_number[k] = partial.number;
        }
    }
}
