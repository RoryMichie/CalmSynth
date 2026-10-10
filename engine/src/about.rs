//! What every kind of module is, and every input, output, and setting of it, in the words the
//! player hears on Alt+Space. They are written to be read by someone who has just met the module:
//! first what it is, in the words to search for, then what it sounds like, then what it is for.
//!
//! A part's name may hold `#`, which stands for any whole number: "band # up to" describes "band
//! 1 up to" and "band 7 up to" alike.

/// A kind of module, described.
pub struct About {
    /// The kind, as the engine names it: [`ModuleSpec::name`](crate::ModuleSpec::name).
    pub name: &'static str,
    /// What the module is.
    pub text: &'static str,
    /// Each input by its name, and what it is.
    pub inputs: &'static [(&'static str, &'static str)],
    pub outputs: &'static [(&'static str, &'static str)],
    pub settings: &'static [(&'static str, &'static str)],
}

/// Which of a module's parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Input,
    Output,
    Setting,
}

/// The kind the engine calls `name`, described; nothing for a kind not yet written here.
pub fn of(name: &str) -> Option<&'static About> {
    ABOUT.iter().find(|about| about.name == name)
}

/// What one part of a module of the kind `name` is, or nothing where it is not written.
/// [`TEMPO_SYNC`](crate::TEMPO_SYNC), which every module with a time offers, is described once
/// for all of them.
pub fn part(name: &str, which: Part, part: &str) -> Option<&'static str> {
    if which == Part::Setting && part == crate::TEMPO_SYNC {
        return Some(TEMPO_SYNC_ABOUT);
    }
    let about = of(name)?;
    let parts = match which {
        Part::Input => about.inputs,
        Part::Output => about.outputs,
        Part::Setting => about.settings,
    };
    parts.iter().find(|(pattern, _)| matches(pattern, part)).map(|(_, text)| *text)
}

/// Whether `name` is `pattern`, where a `#` in the pattern stands for any whole number.
pub fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('#') {
        None => pattern == name,
        Some((before, after)) => name
            .strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())),
    }
}

const TEMPO_SYNC_ABOUT: &str = "Whether the module follows the host's tempo. On, everything it takes in hertz runs faster as the tempo rises and everything in seconds gets shorter, in proportion to the tempo over 120 beats a minute: at 120 nothing changes, a second is a half note, and 1 Hz is a cycle every two beats. The numbers read the same either way. A pitch that follows the keyboard stays in tune. A delay's longest time stays as it is set, so a slow tempo can reach it.";
const PITCH: &str ="The pitch, in semitones counted from the note being played, so that 12 sounds an octave above it. A connection that adds bends the pitch, which is how vibrato and exponential FM are made.";
const PHASE: &str = "Moves the wave along its cycle, in cycles, so that 0.5 is half a cycle. Connecting another oscillator here is phase modulation, the technique behind nearly everything sold as FM.";
const FREQUENCY: &str = "The frequency in hertz, which is played when key tracking is 0. This is how the oscillator runs as an LFO. Below 0 the wave runs backwards.";
const KEY_TRACKING: &str = "How far the pitch follows the keyboard, from 0 to 1. At 1 each key plays its own note. At 0 the keyboard is ignored, and the frequency is played instead of the pitch. Between the two, an octave on the keyboard moves the pitch by less than an octave.";
const SPREAD_MODE: &str = "How the unison copies are placed across the stereo field. Sides, as Vital does it, puts every copy fully on one side or the other, the middle copy in both, so the sound is wide at the edges; the spread then narrows the two sides together. Spaced, as Serum does it, spaces the copies evenly from left to right, the most detuned outermost, so the middle is filled too; the spread then draws them all in towards the centre. With three copies or fewer, the two are the same.";
const RETRIGGER: &str ="When the wave goes back to the start of its cycle. Every note restarts it with each note, so that every note begins the same way. First note restarts it only for a note played after silence. Free running never restarts it, so each note begins wherever the wave happens to be.";

const FILTERED: &str = "The sound to be filtered.";
const FILTERED_OUT: &str = "The filtered sound.";
const CUTOFF: &str = "The cutoff frequency, in hertz. A connection that adds moves it by so many hertz, so an envelope can open it by a fixed amount. A connection that multiplies scales it, which moves it by a musical interval wherever it starts.";
const FILTER_TRACKING: &str = "How far the cutoff follows the note, from 0 to 1. The cutoff you set is where it sits for the A at 440 Hz. At 1 it doubles for every octave played higher, so the filter keeps the same tone across the whole keyboard. At 0 it stays where it is.";
const RESONANCE: &str = "How strongly the filter rings at its cutoff, from 0 to 1. Low values are smooth, and high values sing and whistle, ringing on long after the sound that set them off.";
const MIX: &str = "How much of the effect is heard, from 0 for only the dry sound to 1 for only the effect.";
const PROCESSED: &str = "The sound to be processed.";
const PROCESSED_OUT: &str = "The processed sound.";
const LOWEST_NOTE: &str = "The lowest frequency it can play, in hertz. It sets how much memory is set aside, and changing it rebuilds the module, which cuts off anything ringing.";

const LONGEST: &str = "The longest time it can hold, in seconds. It sets how much memory is set aside, and changing it rebuilds the module, which cuts off anything it holds.";
const SWEEP_RATE: &str = "How fast the sweep swings back and forth, in hertz: the number of full swings each second.";

const TRIGGER: &str = "The gate it listens to. It opens when its signal rises to 0.5, and closes when it falls below 0.45, so a signal wavering at the line does not flutter.";
const GATE_A: &str = "The first gate. It is open at 0.5 and above.";
const GATE_B: &str = "The second gate. It is open at 0.5 and above.";

static ABOUT: &[About] = &[
    About {
        name: "envelope",
        text: "An ADSR envelope: attack, decay, sustain, and release. It rises during its attack, then falls to its sustain level, holds there while the key is down, and dies away when the key is released. It can also play through once regardless of the key, or loop for as long as it is held. The decay and release can each be timed, lasting exactly their time along a curve you set, or exponential, a smooth fall whose time is a fall of 60 dB. You can use it to shape the loudness of a note, sweep a filter, or move anything else once per note.",
        inputs: &[
            ("gate", "Opens and closes the envelope, together with the key. With nothing connected, it follows the key alone. With a gate connected, such as a square LFO, the envelope opens only when the key is held and the gate is open, so rhythms play while the note is held and stop when it is released."),
            ("attack", "How long the envelope takes to rise from nothing to full, in seconds. Opened again partway, it carries on along its curve from where it is."),
            ("decay", "How long it takes to fall from full to the sustain level, in seconds. Timed, it reaches the sustain level exactly; exponential, it is measured as 60 dB of the way there."),
            ("sustain", "The level it holds while the key is down, from 0 to 1."),
            ("release", "How long it takes to die away once the key is released, in seconds. Timed, it reaches silence exactly, and the voice can end then; exponential, it is measured as a fall of 60 dB."),
            ("attack halfway", "The curve of the attack, as its level halfway through, from 0 to 1. 0.5 is a straight line; nearer 1 it rises quickly and then eases in; nearer 0 it starts slowly and rises late. Taken when the attack begins."),
            ("decay halfway", "The curve of a timed decay, as how much of the way it has left to fall halfway through, from 0 to 1. 0.5 is a straight line; nearer 1 it holds high and falls late; nearer 0 it falls early and then eases. Taken when the decay begins. An exponential decay has no curve to set, so this is there only while the decay is timed."),
            ("release halfway", "The curve of a timed release, as its level halfway through, from 0 to 1 of where it began. 0.5 is a straight line; nearer 1 it holds and falls away at the end, as a sample left to play out wants; nearer 0 it falls early and trails off. Taken when the release begins. An exponential release has no curve to set, so this is there only while the release is timed."),
            ("hold", "Seconds the level stays at full after the attack before the decay begins: 0, at rest, goes straight to the decay. Serum's envelopes have it, and a punch of a few milliseconds is how it is often used."),
        ],
        outputs: &[
            ("level", "The envelope's level, from 0 to 1."),
            ("end", "A gate that is 1 for the single sample at which the release comes to rest. It can start another envelope, so envelopes can play one after another."),
        ],
        settings: &[
            ("mode", "What happens after the decay. Gated holds at the sustain level until the key is released. One-shot plays attack, decay, and release straight through, whatever the key does. Looping goes back to the attack after each decay, for as long as the key is held."),
            ("retrigger", "When a new note starts the envelope again. Every note restarts it for each note. First note restarts it only for a note played after silence, so legato notes carry on from where it is."),
            ("retrigger on glide", "When on, the envelope starts again whenever the note glides to a new key, as if the new key were a fresh note."),
            ("decay shape", "Timed or exponential. Timed reaches the sustain level at exactly its time, along the curve its halfway input sets, and keeps the time it began with. Exponential falls smoothly towards the sustain level, its time a fall of 60 dB of the way, so most of the fall is heard in the first third of it."),
            ("release shape", "Timed or exponential. Timed reaches silence at exactly its time, along the curve its halfway input sets, and keeps the time it began with. Exponential dies away smoothly, its time a fall of 60 dB, so it sounds shorter than its time."),
        ],
    },
    About {
        name: "gain",
        text: "A gain, which turns a sound up or down. It has two controls that work together. dB is the volume control: 0 leaves the sound unchanged, and each 6 below roughly halves it. Amplitude is a plain multiplier: at 1 the sound is unchanged, and at 0 it is silent. You can use dB to set how loud a sound is or for tremolo with an LFO, and amplitude as a VCA, with an amplitude envelope connected to it, or for amplitude modulation with an oscillator.",
        inputs: &[
            ("audio", "The sound to be turned up or down."),
            ("amplitude", "What the sound is multiplied by. At 1 it is unchanged, and at 0 it is silent, which no number of decibels is, so this is where an envelope goes."),
            ("dB", "How much louder or quieter the sound is, in decibels, on top of the amplitude. 0 leaves it unchanged, -6 is about half, and 6 about double. What is connected here adds in decibels, so an LFO from -6 to 6 swings evenly either way."),
        ],
        outputs: &[("audio", "The sound, turned up or down.")],
        settings: &[],
    },
    About {
        name: "pan",
        text: "A pan, which places a sound between the left and right. You can use it to position a sound in the stereo field, or to make it move from side to side with an LFO.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("pan", "Where the sound sits, from -1 for fully left, through 0 for the centre, to 1 for fully right."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "level follower",
        text: "A peak envelope follower. It measures how loud a sound is and gives that out as a value from 0 to 1. It follows the peaks of the sound rather than its average loudness, so with fast settings it traces the waveform itself. You can use it to duck one sound under another, open a filter on each drum hit, make an auto-wah, or turn the dynamics of any sound into a modulator.",
        inputs: &[
            ("audio", "The sound whose loudness is measured. It is not passed through."),
            ("attack", "How quickly the level rises when the sound gets louder, in seconds to go 60 dB of the way."),
            ("release", "How quickly the level falls when the sound gets quieter, in seconds to go 60 dB of the way. Shorter than about 50 milliseconds, the level starts to follow the waves of low notes, rather than their loudness."),
        ],
        outputs: &[("level", "How loud the sound is, from 0 to 1.")],
        settings: &[],
    },
    About {
        name: "macro",
        text: "A macro: one of the 1024 controls the host can see and automate. It gives out the value the host has set, from 0 to 1, or from -1 to 1 with 0 in the middle, gliding to each new value over 5 milliseconds so that nothing clicks. Its value can be set here as well as in the host. You can use it to put the important controls of a patch within reach of the host's automation, or of a hardware controller.",
        inputs: &[],
        outputs: &[("value", "The macro's value, from 0 to 1, or from -1 to 1 where its range says.")],
        settings: &[
            ("macro", "Which of the host's 1024 macros this one follows. Two macro modules on the same number move together."),
            ("range", "What the macro gives out across the host's travel: 0 to 1, or -1 to 1, with 0 in the middle, so that it can move what it modulates both ways. Changing it keeps what every modulation from it gives at each value, and puts the macro where the patch is as designed, the middle of -1 to 1 or the bottom of 0 to 1."),
        ],
    },
    About {
        name: "alternator",
        text: "A note alternator. It counts the notes played on the whole instrument, and gives each note a step of its own, in turn or at random. With two steps, alternate notes are 0 and 1. You can use it to vary each note, such as alternating between two timbres, or panning notes left and right in turn.",
        inputs: &[],
        outputs: &[("step", "The step of this voice's note, from 0 for the first to 1 for the last, evenly spaced between.")],
        settings: &[
            ("steps", "How many steps it counts through, from 2 to 128."),
            ("order", "How each note's step is chosen. In turn counts through the steps and starts again. At random picks any step for each note."),
        ],
    },
    About {
        name: "flip-flop",
        text: "A flip-flop, which jumps between -1 and 1 each time its trigger opens. It gives out sound, smoothed at each jump so it does not alias. Fed with a square wave, it gives a square an octave lower, which is how the sub-oscillators of classic synthesizers were made. You can use it for sub-oscillators, or to halve the rate of any rhythm or gate.",
        inputs: &[("trigger", TRIGGER)],
        outputs: &[("audio", "The flip-flop's output, jumping between -1 and 1. It is one sample late, which lets it smooth each jump.")],
        settings: &[("retrigger", "When a note sends it back to -1. Every note does so for each note. First note does so only for a note played after silence. Free running never does.")],
    },
    About {
        name: "Lorenz",
        text: "A Lorenz attractor, the classic system of chaos theory, run in real time. Its three outputs wander endlessly and smoothly, never repeating yet never running away. You can use it as an LFO that never loops, for slow organic drift, or at high speeds for a chaotic, buzzing tone.",
        inputs: &[("speed", "How fast the system runs. At 1 it swings from one side to the other about once a second. It multiplies, so doubling it doubles the pace.")],
        outputs: &[
            ("x", "The system's first value, from about -1 to 1. It swings between two sides, lingering on each before jumping across."),
            ("y", "The system's second value, from about -1 to 1. It moves much like x, a little ahead of it, since x is always chasing y."),
            ("z", "The system's third value, from about -1 to 1. It rises and falls in loops, without crossing sides."),
        ],
        settings: &[],
    },
    About {
        name: "comparator",
        text: "A comparator. It gives out 1 while one signal is at or above another, and 0 once it falls clearly below, with hysteresis so it does not chatter when they are close. You can use it to turn any signal into a gate, such as opening a gate whenever an LFO is above a level, or whenever one sound is louder than another.",
        inputs: &[
            ("a", "The signal being compared."),
            ("b", "The level it is compared against."),
        ],
        outputs: &[("out", "1 while a is at or above b, and 0 once a falls more than the hysteresis below b.")],
        settings: &[("hysteresis", "How far a must fall below b before the output turns off again. A little keeps a noisy signal near b from flickering on and off.")],
    },
    About {
        name: "logic",
        text: "A logic gate, which combines two gates. It can be and, or, xor, or simply pass on the first, and each of these can be inverted. It gives out 1 or 0. You can use it to build rhythms from simpler ones, or to open something only when two conditions are both met.",
        inputs: &[("a", GATE_A), ("b", GATE_B)],
        outputs: &[("out", "The result, 1 or 0.")],
        settings: &[
            ("operator", "How the two gates are combined. And is 1 when both are open, or when either is, and xor when exactly one is. A passes on the first gate alone, which is useful with invert."),
            ("invert", "When on, the output is turned over, so and becomes nand, or becomes nor, xor becomes xnor, and a becomes not a."),
        ],
    },
    About {
        name: "math",
        text: "A math module, which combines or changes signals: the smaller or larger of two, their difference, the absolute value of one, or a crossfade between two. You can use it to limit a modulation, combine two modulators, or crossfade between two sounds. On sound, the absolute value doubles the pitch, an octave up.",
        inputs: &[
            ("a", "The first signal."),
            ("b", "The second signal. The absolute value does not use it."),
            ("mix", "How far the crossfade has gone from a to b, from 0 for only a to 1 for only b. Only the crossfade uses it."),
        ],
        outputs: &[("out", "The result.")],
        settings: &[("operator", "What is done. Min gives the smaller of a and b, and max the larger. On signals from 0 to 1, min works like a soft and, and max like a soft or. Difference gives a minus b. Absolute value gives a without its sign. Crossfade blends from a to b by the mix.")],
    },
    About {
        name: "function",
        text: "A function, which gives a formula of its input. You type the formula of x, such as x ^ 2 or 0.0001 * 100 ^ x, and the output is that formula of whatever comes in. A modulation from the keyboard or a velocity is a straight line, and many of an instrument's numbers bend: a piano's inharmonicity is about 0.0001 in the bass and 0.01 at the top, a hundredfold, and its decays and hammers bend likewise. The function is how to bend them. To bring the note's key, from -69 to 58, to 0 to 1, modulate x with a minimum of 0 and a maximum of 1, which is what a modulation does with any modulator's declared ends; the output then declares the formula's lowest and highest over the range, so the modulation made from the function knows its ends too. Where the formula is not a finite number, as the square root of a negative is not, the output is 0.",
        inputs: &[
            ("x", "What the formula is a formula of, taken as it is. Modulate it from 0 to 1 to bring a key or a velocity to the range."),
            ("reset", "Forgets the memory when it rises through a half: a square LFO, a gate, or a counter here empties it in time. Used where the memory is reset by the reset input."),
        ],
        outputs: &[("out", "The formula of x. Over a range of -1 to 1 or 0 to 1, with no memory in the formula, x is held to the range, so the output stays within the formula's lowest and highest there; over any range, or with a memory, it is not held.")],
        settings: &[
            ("formula", "The formula of x, as the wavetable and MSEG formulas are written: x ^ 2 and sqrt(x) for velocity curves, 1 - x to turn it over, if(x < 0.5, 0, 1) for a switch, 0.0001 * 100 ^ x for a piano's inharmonicity over the keyboard. The snippets beside the box have these. It is worked out once, when typed, into a table of 2049 places from -1 to 1, and playing it is a read."),
            ("range", "What x runs over: -1 to 1, or 0 to 1, outside which the ends are held; or any, where the formula is worked out as it is typed for whatever comes in, a key as a key or a frequency in hertz, which costs a little more than the read it otherwise is. The output's declared lowest and highest are the formula over the range, and from -1 to 1 for any, so choose the range the input will use."),
            ("memory", "What the function remembers of what it has given. Off, it remembers nothing. Max, it gives the highest the formula has come to since it was last reset, and min the lowest: the hardest note of a phrase, or the furthest a wheel has been pushed. Formula, the formula hears what it gave at the sample before as m: max(x, m * 0.9995) is a peak that falls away, m + (x - m) * 0.01 smooths, and m + x counts up."),
            ("reset", "When the memory is forgotten: each note, when a note begins on its voice; all notes released, when a note begins with no key held before it, so that a phrase played joined up shares one memory; or the reset input, when that rises. Offered where there is a memory."),
        ],
    },
    About {
        name: "map",
        text: "A map, which looks its input up in a table of entries and gives the entry's value: a table for steps, where the function is a formula for curves. Each entry is an in and an out, both inputs, so a macro or a sequencer can move an entry while the patch plays, and the number of entries is a setting, adding at the end. A pitch in semitones in and entries at the notes of a scale is a pitch quantizer; entries at velocities are velocity layers; entries at keys are key splits; entries at drum keys with a sampler's start points as their outs are a drum map.",
        inputs: &[
            ("in", "The signal to look up, taken as it is."),
            ("entry # in", "Where this entry is: the input value it stands for."),
            ("entry # out", "What the map gives for this entry."),
        ],
        outputs: &[("out", "The entry found for the input. It declares the lowest and highest of the entries' outs.")],
        settings: &[
            ("entries", "How many entries there are, from 1. One added is one past the last, in and out; one taken away is forgotten."),
            ("lookup", "How the input is found among the entries. Nearest takes the entry whose in is nearest, which needs no order among the entries, so they can be typed in any order and moved freely; it snaps a pitch to a scale. Step takes the entry with the greatest in at or below the input, and holds it, which makes layers and splits. Linear draws a straight line between the entries either side of the input, which makes a curve of a few points. Below every entry, step and linear give the lowest entry's out, and above every entry, the highest's."),
        ],
    },
    About {
        name: "constant",
        text: "A constant: a number given out, which rests at 1. Its value is an input, so it can be modulated, which makes it an offset and a summing point as well as a constant: connect two modulators to its value and the output is their sum, or modulate it to move a number that nothing else gives. The output declares -1 to 1.",
        inputs: &[("value", "The number given out, resting at 1. Whatever is connected adds to it.")],
        outputs: &[("out", "The value, as it is.")],
        settings: &[],
    },
    About {
        name: "counter",
        text: "A counter, or clock divider. It counts the times its trigger opens, and lets through one in every so many. It also gives out where it is in the count. You can use it to make slower rhythms from faster ones, or to step through a sequence of values.",
        inputs: &[
            ("trigger", TRIGGER),
            ("reset", "When this gate opens, the count starts again, so the next opening of the trigger is let through."),
        ],
        outputs: &[
            ("out", "The trigger itself, for every opening that is let through: the first after a reset, then one in every count after it."),
            ("step", "Where in the count the latest opening fell, from 0 for the first to 1 for the last."),
        ],
        settings: &[("count", "How many openings of the trigger it counts before letting one through again, from 1 to 128. At 1 it lets every opening through.")],
    },
    About {
        name: "probability gate",
        text: "A probability gate, often called a Bernoulli gate. Each time its trigger opens, it sends the gate to one output or the other, by chance. You can use it to make rhythms that vary, with some hits skipped or moved at random, or to choose between two sounds at random.",
        inputs: &[
            ("trigger", TRIGGER),
            ("probability", "The chance that an opening goes to a rather than b, from 0 to 1. At 0.5 it is a coin toss."),
        ],
        outputs: &[
            ("a", "The trigger, for the openings sent this way."),
            ("b", "The trigger, for the openings not sent to a."),
        ],
        settings: &[],
    },
    About {
        name: "probe",
        text: "A probe, which listens to a signal and tells you what it hears. It passes its sound through untouched, and speaks a reading such as the level, peak, pitch, or frequency, once, at regular intervals, or whenever its trigger opens. You can use it to check what a patch is doing: how loud a sound is, how far an LFO reaches, or what note an oscillator is really playing.",
        inputs: &[
            ("audio", "The signal to be measured, passed through untouched."),
            ("trigger", "When its reads are set to at trigger, it speaks a reading each time this gate opens, summing up everything since the last."),
        ],
        outputs: &[("audio", "The signal, untouched.")],
        settings: &[
            ("reads", "What it measures. Value is the latest value. Mean is the average. Range is the lowest and highest. Peak is the loudest point, and RMS the average loudness, both in decibels. Note is the nearest note and how many cents off it is, and frequency is in hertz."),
            ("when", "When it speaks. Once speaks one reading after its windup. Every interval speaks again and again. At trigger speaks whenever its trigger opens."),
            ("windup", "How long it waits after a note starts before its first reading, in seconds, so the attack of the note does not colour the reading."),
            ("interval", "How long each reading covers, and how often it speaks when set to every interval, in seconds."),
            ("voices", "Which voices it reports. Latest note reports only the note played most recently. Every voice reports each voice that is sounding."),
        ],
    },
    About {
        name: "note",
        text: "The note being played, given out as signals. Every patch has one, and it cannot be removed. You can use it to send velocity, the gate, or the pitch anywhere, such as velocity to a filter's cutoff or the pitch to an effect's time.",
        inputs: &[],
        outputs: &[
            ("velocity", "How hard the key was struck, from 0 to 1."),
            ("gate", "1 while the key is held, and 0 once it is released."),
            ("key", "The key played, in whole semitones counted from the A at 440 Hz. It jumps straight to each new key, even while the pitch glides."),
            ("pitch", "The pitch of the note, in semitones counted from the A at 440 Hz. It glides smoothly between keys when glide is on."),
            ("pedal", "1 while the sustain pedal is down and 0 when it is up. The pedal works without this: while it is down, every key's release is kept back, so the gate stays open and envelopes and dampers hold, and when it comes up every kept release is heard at once. This output is for a patch that wants more, such as a damper that follows the pedal and not only the key."),
        ],
        settings: &[],
    },
    About {
        name: "summed voices",
        text: "Where each voice ends and all the voices are added together. Every patch has one, and it cannot be removed. Everything before it runs once for each note, and everything after it runs once for the whole instrument. Put shared effects, such as a reverb, after it, so that one room serves every note.",
        inputs: &[
            ("audio", "The sound of each voice."),
            ("amplitude", "What each voice is multiplied by before they are added. At 0 the voice is silent, so this is where an envelope that shapes each note goes."),
            ("dB", "How much louder or quieter each voice is, in decibels, on top of the amplitude. 0 leaves it unchanged. Turning it down keeps a chord from growing too loud."),
        ],
        outputs: &[("audio", "All the voices, added together.")],
        settings: &[],
    },
    About {
        name: "modulation",
        text: "A modulation, which maps a modulator onto an input along a straight line. Where the modulator is at its lowest, the modulation gives out its minimum, and where the modulator is at its highest, its maximum. It is made for you whenever you connect a modulator to a parameter.",
        inputs: &[
            ("signal", "The modulator."),
            ("minimum", "What the modulation gives out when the modulator is at its lowest, in the units of the input it modulates."),
            ("maximum", "What the modulation gives out when the modulator is at its highest, in the units of the input it modulates."),
        ],
        outputs: &[("modulation", "The mapped value, which goes on to the input being modulated.")],
        settings: &[
            ("lowest", "The lowest value the modulator usually reaches, taken from the modulator when the modulation was made."),
            ("highest", "The highest value the modulator usually reaches, taken from the modulator when the modulation was made."),
        ],
    },
    About {
        name: "output",
        text: "The master, the output: what the host hears. Every patch has exactly one, and it cannot be removed.",
        inputs: &[("audio", "The sound that is sent to the host.")],
        outputs: &[],
        settings: &[],
    },
    About {
        name: "delay",
        text: "A plain delay line: the sound again, a set time later, and nothing more. It reads between samples with a cubic curve, so any time is exact, and moving the time bends the pitch the way tape does. It is a building block rather than a finished effect. You can use it to make feedback loops of your own design, to offset one sound against another, or for flanging and vibrato when its time is modulated.",
        inputs: &[
            ("audio", "The sound to be delayed."),
            ("time", "How long the sound is delayed, in seconds, up to the longest setting. Sweeping it bends the pitch as the delay speeds up or slows down."),
        ],
        outputs: &[("audio", "The delayed sound, with none of the original mixed in.")],
        settings: &[("longest", LONGEST)],
    },
    About {
        name: "echo",
        text: "An echo, or feedback delay. Each repeat is a set number of decibels quieter than the one before, and passes through a low cut and a high cut, so the repeats thin and darken as they fade, like tape echoes. The repeats can bounce between the two sides in ping pong. You can use it for rhythmic echoes, dub throws, slapback, and a sense of space behind a sound.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time between repeats, in seconds."),
            ("feedback", "How much quieter each repeat is than the one before, in decibels. At -6 each repeat is half as loud, and at 0 the repeats never fade. With saturate on it can go up to 6, where the repeats grow until the saturation holds them back."),
            ("cross", "How much each repeat crosses to the other side, from 0 to 1. At 0 each side echoes on its own. At 1 every repeat moves to the other side, which is ping pong."),
            ("low cut", "Below this frequency, in hertz, each repeat loses a little more, so the repeats grow thinner as they fade."),
            ("high cut", "Above this frequency, in hertz, each repeat loses a little more, so the repeats grow darker as they fade."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            ("longest", LONGEST),
            ("saturate", "When on, the feedback passes through a soft saturation, and may go above 0 dB. The repeats then build up and distort gently instead of running away."),
        ],
    },
    About {
        name: "chorus",
        text: "A chorus: up to sixteen copies of the sound, each delayed by a time that swings slowly back and forth. The copies drift in and out of tune with one another, and the right side swings a quarter of a cycle behind the left, which spreads the sound wide. You can use it to thicken pads and strings, widen a mono sound, or give an electric piano its classic shimmer. With seven copies, a delay and depth of a millisecond or so, some rate spread, and the mix at a half, it is a micro-delay chorus as Serum's Hyper is: the lowest harmonics stay steady while the higher ones come and go.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("delay", "The delay the copies swing around, in milliseconds. Longer delays sound more like separate players."),
            ("depth", "How far the delay swings either way, in milliseconds. More depth means more detuning."),
            ("mix", MIX),
            ("rate spread", "How far apart the copies' rates are, from 0 to 1. At 0 they all swing at the rate, evenly spaced, and the pattern repeats; above it each has a rate of its own, unevenly spread around the rate, up to twice it and down to nothing at 1, so the copies drift through one another and never quite repeat."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("copies", "How many delayed copies play, from 1 to 16. They are spread evenly through the sweep, so more copies sound richer and smoother.")],
    },
    About {
        name: "flanger",
        text: "A flanger: one copy of the sound delayed by a few milliseconds, swinging back and forth and fed back into itself. Mixed with the original, it carves a comb of notches that sweep up and down, which is the jet-plane whoosh of the classic effect. You can use it on pads, guitars, drums, and anything that wants movement.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("delay", "The delay the copy swings around, in milliseconds."),
            ("depth", "How far the delay swings either way, in milliseconds."),
            ("feedback", "How much of the copy is fed back into itself, from -0.95 to 0.95. More feedback makes the notches sharper and the sound more metallic. Negative feedback moves the notches, for a hollower tone."),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "reverb",
        text: "A feedback delay network reverb, based on Jean-Marc Jot's design. It uses eight delay lines that feed into one another, with allpass filters in front to diffuse the sound, and the lengths of the lines drift slowly over time. It sounds dense and smooth. It has no early reflections, so it sounds more like the tail of a space than its walls. You can use it to create atmosphere, simulate rooms and halls, widen the stereo image, or smear transients with a short decay to change the timbre of a patch.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB, which is silence for most listening."),
            ("top decay", "How long the highest frequencies last, in seconds. When it is shorter than the decay, the tail darkens as it fades, as real rooms do."),
            ("pre-delay", "How long, in seconds, before the reverb begins after the sound. A little keeps a voice clear of its own room."),
            ("motion", "How much the room drifts, from 0 to 1. A little keeps long tails from ringing on one note, and a lot makes them wobble."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[("size", "How big the room is, from 0.25 to 2. Larger rooms have their echoes further apart. Changing it rebuilds the reverb, which cuts off any tail that is sounding.")],
    },
    About {
        name: "classic reverb",
        text: "Surge XT's Reverb 1, its classic reverb: sixteen delay lines feeding one another, in four room shapes, each a different set of line lengths, with an EQ on the reverb it gives. Its echoes are sparser and more grainy than the reverb's, and each shape has a colour of its own, metallic in some and woody in others. You can use it for small rooms and chambers, for a bright, lively space on drums and plucks, or, with a long decay and the low cut up, for a thin, airy wash.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins after the sound."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            ("damping", "How dark the tail grows as it fades, as a frequency in hertz: each line loses what is above it. 12 kHz, where it begins, is Surge's own; lower is darker."),
            ("low cut", "A high pass on the reverb, in hertz, so the low end stays dry and clear: 110 Hz, where it begins. At 0, none."),
            ("peak frequency", "Where the EQ's band is, in hertz: a bell two octaves wide."),
            ("peak gain", "How much the band lifts or cuts the reverb there, in dB. 0, where it begins, leaves it flat."),
            ("high cut", "A low pass on the reverb, in hertz. Above half the sample rate it does nothing; where it begins, it is past what 48 kHz holds, as Surge's."),
            ("width", "How wide the reverb is: its side multiplied by this. 0 is mono, 1 as it was."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[
            ("shape", "Which of Surge's four room shapes: four sets of line lengths, type 4 the longest."),
            ("size", "How big the room is, a multiplier of the shape's lengths, from 0.05 to 2; 1 is Surge's size of 50 percent. Changing it rebuilds the reverb, which cuts off any tail."),
        ],
    },
    About {
        name: "lush reverb",
        text: "Surge XT's Reverb 2: the sound smeared by allpasses and sent round a loop of four blocks, each more allpasses, damping, and a delay that swings slowly. It builds up densely and smoothly and has a soft, lush tail with a gentle shimmer. You can use it for halls and plates, big pads and leads, and long ambient tails, where its modulation keeps the tail from ringing.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins after the sound."),
            ("size", "How big the room is, a multiplier of every length, from 0.5 to 2. It can be moved as it plays."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB. Surge's own figure counts only the loop's delays and so rings longer than it says; this is the true time, and 2.8 seconds, where it begins, is Surge's default."),
            ("diffusion", "How much the sound is smeared before the loop, from 0 to 1: at 0 the first echoes are heard apart."),
            ("buildup", "How much the loop smears it each time round, from 0 to 1: at 1 the tail thickens at once."),
            ("modulation", "How far the loop's delays swing, in seconds, up to 5 ms, slowly: it keeps a long tail from ringing on one pitch, and a lot of it makes the tail waver."),
            ("damping", "How dark the tail grows, as a frequency in hertz: a low pass in the loop. Lower is darker."),
            ("low damping", "How thin the tail grows, as a frequency in hertz: a high pass in the loop. Higher takes more of the low end away each time round."),
            ("width", "How wide the reverb is: its side multiplied by this. 0 is mono, 1 as it was."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[],
    },
    About {
        name: "spring reverb",
        text: "Surge XT's spring reverb, by Jatin Chowdhury: a model of the springs in a guitar amplifier, whose chains of allpasses make the drip and chirp a spring has as its high notes arrive before its low. It has early reflections, a chaos that makes the spring wander, and a knock, as if the amplifier were bumped. You can use it for surf guitar, dub, and vintage organs, on drums for a boing, or knocked on its own as a sound.",
        inputs: &[
            ("audio", "The sound sent into the springs."),
            ("size", "How long the springs are, from 0 to 1: longer springs have later echoes and a lower, longer chirp."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB. Surge's own figure counts only the spring's delay; this is the true time, and 1.2 seconds, where it begins, is Surge's default at a size of a half."),
            ("reflections", "How much of the early reflections, from 0 to 1: the first bounces before the spring's own sound."),
            ("spin", "How much the springs chirp, from 0 to 1: less spin is a stronger, more watery chirp."),
            ("damping", "How dark the springs are, as a frequency in hertz from 4 to 18 kHz: lower is darker."),
            ("chaos", "How much the springs wander, from 0 to 1: their delay drifts at random, which warbles the tail."),
            ("knock", "A gate: as it opens, the springs are knocked, a short thump that sets them ringing with nothing put in."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the springs."),
        ],
        outputs: &[("audio", "The sound with its springs.")],
        settings: &[],
    },
    About {
        name: "nimbus",
        text: "Surge XT's Nimbus: Mutable Instruments' Clouds, Emilie Gillet's texture synthesizer, as Surge runs it. It keeps recording the last second or more of what goes in, at 32 kHz and 16 bits as the module did, or grittier at 16 kHz and 8 bits, and plays it back in one of four modes: a cloud of grains, a pitch shifter and time stretcher, a looping delay, or a spectral processor; then through its own diffuser, filters, and reverb, with feedback. Freeze stops the recording and plays on over what it held. Most controls mean something different in each mode, as on the module. You can use it for clouds and pads from anything, frozen textures, stretched and shifted voices, glitchy loops, and smeared, spectral washes.",
        inputs: &[
            ("audio", "The sound recorded and played back."),
            ("position", "From 0 to 1: how far back in the recording it plays from, 0 the newest. In the looping delay, the delay's time; in the spectral mode, which of the stored spectra."),
            ("size", "From 0 to 1: how long each grain is, from 32 ms to half a second; in the pitch shifter, its window, smaller grainier; in the looping delay, the loop's length when frozen; in the spectral mode, a warp of the frequencies."),
            ("pitch", "How far the playback is moved, in semitones, from -48 to 48."),
            ("density", "From -1 to 1. In the granularizer, how many grains: none at 0, more to either side, evenly to the left and at random to the right. In the pitch shifter and the looping delay, how much the sound is diffused. In the spectral mode, how often the spectrum is taken in and how far its phases are scattered."),
            ("texture", "From -1 to 1. In the granularizer, the grains' shape, from a box through a triangle to a smooth bell, and past a half, diffusion as well. In the pitch shifter and the looping delay, a filter: a low pass to the left, a high pass to the right. In the spectral mode, how the spectrum is quantized and warped."),
            ("spread", "From 0 to 1: how far the grains are scattered across the stereo field, in the granularizer."),
            ("feedback", "From 0 to 1: how much of what comes out is recorded again. High, it builds and smears; with freeze it fades into the reverb."),
            ("reverb", "From 0 to 1: how much of Clouds' own reverb."),
            ("freeze", "A gate: while it is open, recording stops and it plays on over what it held. In the spectral mode, it glitches the held spectrum too."),
            ("trigger", "A gate: as it opens, a trigger to Clouds, which Surge's own Nimbus leaves unconnected. In the granularizer, a grain at once; in the pitch shifter, the window starts again; in the looping delay, two triggers tap the loop's length."),
            ("mix", "How much is heard of Nimbus, from 0 for only the dry sound to 1 for only Nimbus."),
        ],
        outputs: &[("audio", "The sound with Nimbus.")],
        settings: &[
            ("mode", "Which of Clouds' four modes: granularizer, pitch shifter, looping delay, or spectral madness. Changing it starts the recording afresh."),
            ("quality", "How it records: at 32 kHz and 16 bits, or 16 kHz and 8 bits, which keeps more time and sounds grittier; in stereo, or in mono, which keeps twice the time. Changing it starts the recording afresh."),
        ],
    },
    About {
        name: "phaser",
        text: "A phaser: the sound passed through a chain of allpass filters whose frequencies sweep up and down, then mixed with the original. Where the two are out of step they cancel, which carves notches that glide through the sound. It is softer and more liquid than a flanger, because its notches are spaced unevenly. You can use it on electric pianos, pads, and guitars, and on anything that wants a slow, swirling movement.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("low", "The lowest frequency the sweep reaches, in hertz."),
            ("high", "The highest frequency the sweep reaches, in hertz."),
            ("feedback", "How much of the output is fed back into the chain, from -0.95 to 0.95. More feedback makes the notches sharper and the sweep more pronounced."),
            ("mix", "How much of the swept sound is mixed with the original, from 0 to 1. At 0.5 the notches are deepest."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("stages", "How many allpass filters are in the chain, from 2 to 12. Every two stages make one notch, so more stages make more notches.")],
    },
    About {
        name: "width",
        text: "A stereo width control, working on the mid and side of the sound. It can narrow a sound to mono, leave it as it is, or make it wider. It can also keep everything below a chosen frequency in mono, so bass stays in the centre. You can use it to widen pads, tighten basses, and check how a patch sounds in mono.",
        inputs: &[
            ("audio", PROCESSED),
            ("width", "How wide the sound is. At 0 it is mono, at 1 it is as it was, and at 2 it is twice as wide."),
            ("mono below", "Below this frequency, in hertz, the sound is made mono. At 0 nothing is made mono."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "DC blocker",
        text: "A DC blocker: it takes out a constant offset, where the sound swings about some value other than 0. The offset is not heard, but it uses up headroom, makes a step that thumps where a note starts or stops, and changes what a compressor or a distortion after it does. A frozen granular cloud can make one. It is a gentle high pass, so nothing you can hear is lost, and an offset dies away with no overshoot.",
        inputs: &[
            ("audio", PROCESSED),
            ("frequency", "Where it is 3 dB down, in hertz, 5 where it begins. An offset dies away in about a sixth of a second divided by this: 32 ms at 5 Hz. At 5 Hz, 30 Hz loses 0.15 dB; raise it to clear rumble as well, or lower it for the deepest sub."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "mid side split",
        text: "Splits a stereo sound into its mid and its side, each a sound of one channel: the mid is what the two sides have in common, and the side is how they differ. Put a mid side join after it, and whatever you connect between the two works on the mid or the side alone: an EQ on the side alone, a compressor on the mid alone, a reverb on the side only. A mono sound has no side.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[
            ("mid", "What the two sides have in common: half their sum."),
            ("side", "How the two sides differ: half their difference. Silent for a mono sound."),
        ],
        settings: &[],
    },
    About {
        name: "mid side join",
        text: "Turns a mid and a side back into a stereo sound: the other end of a mid side split. The mid alone is heard in the middle; the side alone is a sound whose middle is gone, which vanishes in mono. A stereo sound connected to either input is heard as the average of its two sides.",
        inputs: &[
            ("mid", "What the two sides are to have in common."),
            ("side", "How the two sides are to differ: the left is the mid plus this, the right the mid less it."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "phase inverter",
        text: "A phase inverter: it turns the sound upside down, every sample times -1. Alone it sounds the same; added to the sound it came from, it cancels it, so it can take one sound away from another, or, after a filter, leave what the filter took out. On one side alone it makes a sound whose middle is gone, which vanishes in mono.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("sides", "Which sides are turned over: both, where it begins, the left, or the right.")],
    },
    About {
        name: "distortion",
        text: "A waveshaping distortion with four shapes: soft clipping, hard clipping, wavefolding, and a lopsided curve that adds even harmonics. It is antialiased and oversampled, four times by default, so even heavy drive stays free of harsh aliasing. You can use it to add warmth and grit, turn a sine into something rich, or make a sound snarl.",
        inputs: &[
            ("audio", "The sound to be distorted."),
            ("drive", "How hard the sound is pushed into the shape, in decibels. At 0 quiet sounds pass almost cleanly, and higher values distort more. What is connected here adds in decibels."),
            ("bias", "How far the lopsided curve is offset. More bias adds more even harmonics, for a warmer, tube-like sound. Only the lopsided shape uses it."),
            ("mix", MIX),
            ("amount", "How hard Serum's shapes bite, from 0 to 1: their own drive, inside the curve, as Serum's drive knob is. The drive still pushes the sound into them as a gain. Only Serum's shapes use it, tube to asymmetric."),
        ],
        outputs: &[("audio", "The distorted sound.")],
        settings: &[
            ("shape", "The curve the sound is shaped by. Soft rounds off the peaks smoothly and sounds warm. Hard cuts them off flat and sounds harsh. Fold bends the peaks back down, which adds bright, shifting harmonics as the drive rises. Lopsided treats the top and bottom differently, which adds even harmonics. The rest are Serum's, each bending harder as the amount rises. Tube saturates warmly and evenly. Soft knee is straight until a half and then rounds off. Diode is a gentle curve that thickens. Diode sine is a sine bend that clips lopsidedly and goes quiet at no amount. Linear fold and sine fold fold the peaks back many times over as the amount rises. Zero square pushes every sample away from zero, towards a square. Asymmetric is lopsided, for even harmonics."),
            ("oversampling", "How many times over the sample rate the distortion runs, to keep its new harmonics from aliasing. More sounds cleaner and costs more processing. Four times is the default, and none is the cheapest."),
        ],
    },
    About {
        name: "bit crusher",
        text: "A bit crusher, which rounds every sample to a coarser set of steps, as old samplers and game consoles did. It adds a gritty, digital buzz that grows harsher as the bits go down. You can use it for lo-fi drums, chiptune textures, and digital grit. For a lower sample rate as well, put a sample and hold before it.",
        inputs: &[
            ("audio", "The sound to be crushed."),
            ("bits", "How many bits each sample is rounded to. Sixteen is nearly clean, eight is audibly crunchy, and two or three is very harsh. It need not be a whole number, so it can be swept smoothly."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The crushed sound.")],
        settings: &[],
    },
    About {
        name: "frequency shifter",
        text: "A frequency shifter, using a Hilbert transform. It moves every frequency in the sound up or down by the same number of hertz. Unlike a pitch shifter, this breaks the harmonic relationships, so tones become clangorous and bell-like. Small shifts, a few hertz apart on each side, make a slow, swirling phasing. You can use it for metallic and alien sounds, barber-pole effects, or subtle stereo movement.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            ("shift", "How far every frequency is moved, in hertz. Positive values move them up and negative values down. The two sides can be shifted differently."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "compressor",
        text: "A feed-forward compressor, after Giannoulis, Massberg, and Reiss, with a soft knee. When the sound rises above the threshold, it turns the sound down by the ratio, and then makeup gain brings the whole back up. It can also compress upward, raising sound that falls below a second, lower threshold, which is half of what OTT does. Both sides are turned down together, so the stereo image holds still. It can also listen to a sidechain instead of its own sound. You can use it to even out dynamics, add punch, glue sounds together, or duck one sound under another.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("threshold", "The level, in decibels, above which the compressor begins to work."),
            ("ratio", "How strongly it compresses. At 4, a sound rising 4 dB above the threshold comes out only 1 dB above it. At 1 it does nothing."),
            ("attack", "How quickly it turns the sound down once it rises above the threshold, in seconds to go 60 dB of the way. This is about seven times the figure most compressors show, so 20 milliseconds here is like 3 on most others."),
            ("release", "How quickly it lets the sound back up once it falls, in seconds to go 60 dB of the way."),
            ("knee", "How gradually compression begins around the threshold, in decibels. At 0 it starts abruptly, and wider knees ease in smoothly."),
            ("makeup", "How much the sound is turned up after compressing, in decibels, to make up for what was taken away."),
            ("sidechain", "The sound the compressor listens to when its sidechain setting is on. A kick drum here makes the compressor duck the main sound in time with it."),
            ("upward threshold", "The level, in decibels, below which the compressor raises the sound: upward compression, as OTT does. Quiet tails, room, and faint partials are brought up toward it."),
            ("upward ratio", "How strongly quiet sound is raised. At 4, a sound 4 dB under the upward threshold comes out only 1 dB under it. At 1, where it begins, there is no upward compression at all."),
            ("upward limit", "The most the sound is raised, in decibels, so that silence and noise are not raised without end. 24 to begin with."),
        ],
        outputs: &[
            ("audio", "The compressed sound."),
            ("reduction", "How much the sound is being turned down at each moment, in decibels; below 0 where upward compression is raising it. It can drive other modulation, such as a filter that closes whenever the sound is compressed."),
        ],
        settings: &[("sidechain", "When on, the compressor listens to its sidechain input to decide how much to turn the sound down, instead of listening to the sound itself.")],
    },
    About {
        name: "pitch shifter",
        text: "A pitch shifter, using two taps that sweep through a short window and crossfade. It moves the pitch of a sound up or down while keeping its timing. It has a slightly grainy, shimmering character, especially at large shifts. You can use it for octave doubling, harmonies, and shimmering textures, especially in a feedback loop with a reverb.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            ("shift", "How far the pitch moves, in semitones. Twelve is an octave up, and -12 an octave down. The two sides can be shifted differently."),
            ("window", "How long each grain is, in milliseconds, from 5 to 195. Longer windows smear the sound less but add a slight echo. Shorter ones are tighter but rougher."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "vocoder",
        text: "A channel vocoder. It splits two sounds into matching bands, and turns each band of the carrier up and down by how loud the same band of the modulator is. With a voice as the modulator and a bright synth as the carrier, the synth seems to speak. You can use it for robot voices, talking synths, and rhythmic textures, with a drum loop as the modulator.",
        inputs: &[
            ("carrier", "The sound that is heard, shaped by the modulator. Bright sounds with many harmonics, like a saw or a chord, work best."),
            ("modulator", "The sound whose shape is imposed on the carrier, such as a voice or a drum loop. It is not heard directly."),
            ("low", "The lowest band's frequency, in hertz."),
            ("high", "The highest band's frequency, in hertz."),
            ("attack", "How quickly each band follows the modulator getting louder, in seconds."),
            ("release", "How quickly each band follows the modulator getting quieter, in seconds. Longer releases sound smoother but less clear."),
        ],
        outputs: &[("audio", "The carrier, shaped by the modulator.")],
        settings: &[("bands", "How many bands the sounds are split into, from 4 to 1024; 16 to begin with. More bands sound clearer and more intelligible, and cost more processing, in proportion. Past a hundred or so the bands are so narrow that they ring, and the carrier takes on the modulator's very pitches, a smeared, resonant, spectral sound: 1024 bands from 100 Hz to 8 kHz ring for most of a second at the bottom.")],
    },
    About {
        name: "filter",
        text: "A state-variable filter with two poles, in Andrew Simper's form. It has five responses: low pass, band pass, high pass, notch, and peak. It works out its coefficients afresh at every sample, so its cutoff and Q can be swept at audio rate without zipper noise or blowing up. It sounds clean and precise, and it never adds saturation of its own. You can use it for classic subtractive sweeps, for thinning or darkening a sound, or, with a high Q, for a resonant, vocal edge.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("Q", "How sharply the filter resonates at its cutoff. At 0.707, the default, a low pass is as flat as it can be without a bump. Higher values add a resonant peak, which grows narrower and louder as Q rises. At 25 a struck filter rings for about a quarter of a second at 200 Hz; the ring time grows with Q, and from about 10,000 the filter rings on until the note ends, whistling at its cutoff for as long as anything sets it going, as an analog filter at full resonance does. It is held from 0.1 to a million."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass. Low pass keeps what is below the cutoff, and high pass what is above it. Band pass keeps a band around the cutoff, at its full level whatever the Q. Notch removes a band around the cutoff. Peak keeps everything and adds a resonant boost at the cutoff."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "ladder filter",
        text: "A ladder filter in the manner of Moog's: four one-pole stages in a feedback loop, with the input driven through a tanh curve. It has low pass responses of 24 and 12 dB an octave, band pass, and high pass. It sounds warm and round, and turning up the drive thickens it without making it louder. You can use it for fat basses, smooth leads, and any sound that wants the weight of a classic analogue filter.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("Q", "How strongly the filter resonates at its cutoff, from 0.25 to 400. At 0.707 it has no bump. Higher values bring a resonant peak, and at the top a struck filter rings for over a second, though the filter stops just short of ringing on its own."),
            ("drive", "How hard the sound is pushed into the filter's saturation, in decibels. At 0 quiet sounds pass cleanly. Higher values saturate loud sounds more, while quiet sounds stay as loud as they were. What is connected here adds in decibels."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass. The 24 dB low pass is the classic ladder sound, steep and heavy. The 12 dB low pass is gentler and brighter. Band pass keeps a band around the cutoff, and high pass keeps what is above it."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "Chamberlin filter",
        text: "Hal Chamberlin's state-variable filter, the classic digital one, built as Serum builds its filters. The sound goes through a soft clip, then the filter, which runs four steps for every sample so that it stays in tune up to the top of the range. Unlike the core filter it saturates inside: as it rings louder, its band is held back, so at the highest Q it sings with a level of its own instead of growing without end. Its band pass and peak get louder as the Q rises, as Chamberlin's do. You can use it for the bright, slightly gritty resonance of Serum's filters, for screaming self-oscillating sweeps, and for a resonant peak that stays musical when pushed.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("Q", "How sharply the filter resonates, one over its damping. At 0.707 a low pass is as flat as it can be; higher values ring longer and louder. From about 1,000 it rings on for seconds. At 0 it has no damping at all and rings until its saturation takes it. Below 0 the filter rings up of itself, whistling at its cutoff even with no sound coming in, held at a steady level by its saturation: Serum's filters at full resonance are about -49,000. Values between -0.5 and 0.5 are taken as 0.5 either way, and 0 as no damping."),
            ("drive", "How hard the sound meets the soft clip before the filter, in dB. At 0 a quiet sound passes untouched and a loud one is rounded off at its peaks; higher values push more of it into the clip."),
            ("level", "The level of the sound after the clip, going into the filter, in dB. Turning it down keeps a high resonance from ringing as loud, without changing how hard the clip is driven."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which part of the filter you hear. Low pass keeps what is below the cutoff, and high pass what is above it, each falling 12 dB an octave. Band pass keeps a band around the cutoff, getting louder as the Q rises. Notch takes the band out. Peak keeps the whole sound and lifts the band at the cutoff by as much as the Q."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "unison effect",
        text: "Copies of the sound laid over it, each held a little sharp and then a little flat in turn, built as Serum builds its Hyper and Dimension. Each copy's pitch is steady while it is sharp or flat and turns over at once, so the copies beat against the sound like detuned unison voices rather than wobbling like a chorus. The copies hear the sound with its lows taken off below 240 Hz, so the bass stays solid. After them the Dimension spreads the sound across the stereo field with four short delays. You can use it to thicken a single note into a supersaw-like wall, to widen pads, or, with few copies and a slow rate, for a gentle shimmer.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            ("rate", "How fast the copies turn over between sharp and flat, in hertz: each copy runs at its own multiple of this, from about half to twice it, so they never line up. Serum's rate knob is this as its square, 0.4 being 0.16 Hz."),
            ("depth", "How far the copies' delays swing, in milliseconds. The pitch each copy is held off by is the depth times its rate, so more depth or more rate is more detune. Serum's detune knob is 0.4 milliseconds plus 40 times the knob."),
            ("dry", "How loud the sound itself stays, as a plain multiplier."),
            ("wet", "How loud the copies are, as a plain multiplier. Each copy plays at this level, so more copies are louder."),
            ("dimension", "The length of the Dimension's first delay, in milliseconds; the other three are each 1.18 times the one before. Longer delays give a wider, roomier spread."),
            ("dimension mix", "How much of the Dimension's spread is added, from 0 for none to 1."),
        ],
        outputs: &[("audio", "The sound with its copies and spread.")],
        settings: &[
            ("copies", "How many copies are laid over the sound, from 0 to 7. At 0 only the dry sound and the Dimension are heard."),
            ("retrigger", "Whether each new note puts every copy back where it starts, so that every note begins alike. Off, the copies run on from note to note."),
        ],
    },
    About {
        name: "Korg 35",
        text: "A model of the Korg 35, the filter of the MS-20, ported from Surge XT. It has a low pass of 12 dB an octave and a high pass. Its resonance and saturation give it an aggressive, screaming character. You can use it for acid lines, snarling leads, and anything that wants to sound raw.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("resonance", RESONANCE),
            ("saturation", "How much the signal is saturated inside the filter's loop, from 0 to 4. At 0 it is clean, and higher values make the resonance grittier and more aggressive."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass. Low pass keeps what is below the cutoff, falling 12 dB an octave. High pass keeps what is above it, falling a gentler 6 dB an octave below."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "diode ladder",
        text: "A model of the diode ladder filter of the Roland TB-303, ported from Surge XT. Its four poles are coupled to one another, as diodes couple them, which gives its resonance a thinner, squelchier sound than Moog's ladder. You can take the output after one to four poles, for slopes of 6 to 24 dB an octave. You can use it for acid basslines above all, and for any sound that wants a rubbery, liquid resonance.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "How steeply the filter falls above its cutoff, from 6 dB an octave, after one pole, to 24 dB an octave, after all four. The steeper slopes are darker and closer to the classic sound."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "EQ band",
        text: "One band of a parametric equalizer, using Andrew Simper's filters. It can be a bell, a low shelf, or a high shelf. It is clean and transparent, and it leaves the sound untouched when its gain is 0. You can use it to shape the tone of a sound, cut out a harsh frequency, or add weight or air. Several in a row make a full equalizer.",
        inputs: &[
            ("audio", FILTERED),
            ("frequency", "The frequency the band is centred on, in hertz. For a shelf, it is where the shelf is halfway."),
            ("gain", "How much the band boosts or cuts, in decibels, from -36 to 36. Positive values boost and negative values cut."),
            ("Q", "How narrow the bell is. Low values affect a wide range of frequencies, and high values only a narrow band. For a shelf, it sets how steeply the shelf rises."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("band", "The shape of the band. A bell boosts or cuts around its frequency and leaves everything far away alone. A low shelf boosts or cuts everything below its frequency, and a high shelf everything above it.")],
    },
    About {
        name: "formant filter",
        text: "A formant filter: five band pass filters tuned to the formants of a tenor singing a vowel. It glides smoothly between the vowels a, e, i, o, and u. A bright sound put through it seems to speak or sing. You can use it for talking basses, choral pads, and vowel sweeps.",
        inputs: &[
            ("audio", "The sound to be shaped. Bright sounds with many harmonics, like a saw, work best."),
            ("vowel", "Which vowel is sung, from 0 to 4: 0 is a, 1 is e, 2 is i, 3 is o, and 4 is u. Values between glide from one vowel to the next."),
            ("shift", "Moves all the formants up or down together, in semitones. Upwards the voice sounds smaller, and downwards larger."),
        ],
        outputs: &[("audio", "The sound, shaped into a vowel.")],
        settings: &[],
    },
    About {
        name: "comb",
        text: "A comb filter: the sound fed back through a delay one period of a pitch long. It rings at the pitch and every one of its harmonics, with a metallic, resonant tone. Turned negative, it rings at only the odd harmonics, an octave lower, which sounds hollow like a clarinet. As a flange, it is Serum's comb and flange: the sound is mixed back in so that between the peaks it cuts to nothing, and with the shortest decay it is the plain notches of a flanger standing still. You can use it to tune noise into pitched tones, add resonances to a bass that follow its notes, make metallic and flanged textures, or add a resonant body to a sound.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "The pitch it rings at, in semitones counted from the note being played. Used with key tracking on."),
            ("frequency", "The frequency it rings at, in hertz. Used with key tracking off."),
            ("decay", "How long it rings, in seconds, until it has faded by 60 dB. Longer decays ring more sharply at the pitch."),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("form", "Rings hears only what comes round the loop, which rings at the pitch. Flange mixes the sound back in as Serum's comb and flange do, cutting deep notches between the peaks; the peaks are the same, and the decay sets how sharply they ring."),
            ("negative", "When on, the feedback is turned upside down each time round. It then rings at only the odd harmonics, an octave lower, and sounds hollow."),
            ("key tracking", "When on, it rings at its pitch, which follows the note played. When off, it rings at its frequency whatever is played."),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "static phaser",
        text: "A phaser that stands still: a chain of allpass stages at a pitch, mixed with the sound so that they cancel it at some frequencies and add to it at others, with feedback to make the peaks ring. With two stages, it is a single notch at its pitch, or turned negative a single ringing peak there; more stages make more notches and peaks spread around the pitch. Played keytracked, its resonances follow the notes, which makes a growl bass more interesting while it stays harmonic.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "Where the stages sit, in semitones counted from the note being played. Used with key tracking on."),
            ("frequency", "Where the stages sit, in hertz. Used with key tracking off."),
            ("feedback", "How strongly it rings, from 0 to 1. At 0 the notches are plain; higher, the peaks between them grow and ring longer. The notches stay deep whatever it is."),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("stages", "How many allpass stages, from 1 to 16. Two make one notch or one peak at the pitch; every two more add another notch and peak around it."),
            ("negative", "When off, two stages cut a notch at the pitch. When on, they ring a peak there instead, and every notch and peak changes places."),
            ("key tracking", "When on, the stages sit at its pitch, which follows the note played. When off, they sit at its frequency whatever is played."),
        ],
    },
    About {
        name: "string",
        text: "A physically modelled string, after the Karplus-Strong algorithm, made stiff. It rings at the note's pitch when sound is put into it: a short burst of noise plucks it, a short pulse strikes it like a piano's hammer, and a steady sound bows it. It dies away as a real string does, its higher partials first, and when it is stiff its partials stretch sharp, as a piano's do. It rings on after the key is let go until it has died away. You can use it for pianos, plucked guitars and harps, bowed and ringing textures, or as a resonator that gives any sound a pitched body.",
        inputs: &[
            ("audio", "The sound that excites the string. A short burst of noise, shaped by a quick envelope, makes a clean pluck."),
            ("pitch", "The pitch the string plays, in semitones counted from the note being played."),
            ("decay", "How long the string rings, in seconds, until its fundamental has faded by 60 dB."),
            ("top decay", "How long the string's highs ring, in seconds, until the sound at 4 kilohertz has faded by 60 dB; or at twice the note, where that is higher. Short values sound soft and nylon, and long values bright and steely. It is never longer than the decay."),
            ("inharmonicity", "How stiff the string is, as the coefficient B: each partial is sharp of a whole multiple by the square root of 1 plus B times its number squared. 0 is a perfectly flexible string, whose partials are exact. A piano's strings run from about 0.0001 in the bass to 0.01 or more at the very top. Stiffness is much of why a piano sounds like a piano, and a bell-like shimmer comes in above 0.001."),
            ("strike point", "Where along the string the sound goes in, from 0 to 1. Each partial is driven by how far it moves there, so one with a still point at that place is missing: at 0.5, the middle, every even partial is gone, which sounds hollow, and a piano's hammers strike about an eighth of the way along, 0.125. At 0 the string has no strike point, and the sound goes into the whole of it, as it did before the string had one."),
            ("pickup point", "Where along the string it is heard, from 0 to 1, as the strike point is where it is struck. Near an end, at 0.1, it is thin and bright, as a guitar's bridge pickup is, and nearer the middle it is rounder. At 0 it has none, and the whole string is heard."),
            ("detune", "How far the outermost strings of the unison are from the note, in semitones, one flat and one sharp, with the rest evenly between. A piano's are a few hundredths of a semitone apart, which is its slow beating. Used with more than one string."),
            ("damped decay", "How long the string rings once the key is let go, in seconds, where the damper presses on it. It is never longer than the decay. Used with the damper on."),
            ("damper point", "Where along the string the damper comes down, from 0 to 1, with the same places as the strike point. Each partial is damped by how far it moves there, so a partial that is still at that place rings on in the decay: a string damped at its middle, 0.5, keeps its even partials, which is how a harmonic is played. At 0 the damper has no point and presses on the whole string, so every partial falls in the damped decay. Used with the damper on."),
        ],
        outputs: &[
            ("audio", "The sound of the string."),
            ("struck", "What the string does where it is struck: the sound put in, as the strike point has it, with what comes back to that point from the ends. Connect it to a felt mallet's string input so the hammer feels the string; the patch runs the two as a cycle, a sample late."),
        ],
        settings: &[
            ("damper", "When on, a damper comes down when the key is let go, and the string then fades in its damped decay, as a piano's dampers do; the sustain pedal holds it off. When off, the string rings on after the key until it has died away, as a harp's does."),
            ("lowest", LOWEST_NOTE),
            ("unison", "How many strings sound for each note, from 1 to 8, as a piano has three for most of its notes. They are detuned from one another and beat together. Each costs as much as the string alone."),
        ],
    },
    About {
        name: "resonator",
        text: "A resonator: a part of an instrument, as the set of pitches it rings at. It can be a bar, a tine, a drum skin, a plate, a string, or a tube, or ring wherever a formula says. It makes no sound of its own. A mallet strikes it, a burst of noise scrapes it, and any sound played through it takes on its ring, as a guitar's body colours its strings. Struck, a bar sounds like a marimba or a chime, a tine like an electric piano, a membrane like a drum, and a plate like a gong. It rings on after the key is let go until it has died away. You can use it for mallet instruments, bells, and drums, as the body of another sound, or to build an instrument that could not exist.",
        inputs: &[
            ("audio", "The sound that rings it. A mallet gives a clean strike, a short burst of noise a rougher one, and a steady sound is heard through it as through a body."),
            ("pitch", "The pitch of its lowest mode, in semitones counted from the note being played. Used with key tracking on."),
            ("frequency", "The frequency of its lowest mode, in hertz, whatever key is played. Used with key tracking off, which is how a body that every note shares is tuned."),
            ("decay", "How long it rings, in seconds, until its lowest mode has faded by 60 dB. Wood is short, about half a second, and metal and glass ring for many seconds."),
            ("top decay", "How long its highs ring, in seconds, until the sound at 4 kilohertz has faded by 60 dB; or at twice the lowest mode, where that is higher. Above that they die sooner still. Short values sound like wood or felt, and long values like metal or glass. It is never longer than the decay."),
            ("strike point", "Where along it the sound goes in, from 0 to 1. Each mode is driven by how far it moves there, so a mode with a still point at that place is not heard: a string struck at 0.5 loses every even partial, and struck a seventh of the way along, at 0.143, its seventh. For a bar, 0 and 1 are its free ends and 0.5 its middle. For a tine, 0 is the held end and 1 the tip. For a membrane, 0 is the centre and 1 the edge, which is held still. For a plate, 0 and 1 are opposite corners and 0.5 the middle. For a string, 0 and 1 are its ends. For a closed tube, 0 is the closed end and 1 the open one. A formula has no places, so it has no strike point."),
            ("pickup point", "Where along it the sound is heard, from 0 to 1, with the same places as the strike point. Each mode is heard by how far it moves there. An electric piano's pickup is at the tip of the tine, 1."),
            ("inharmonicity", "How stiff the string is, as the coefficient B, as the string module's is: each partial is sharp of a whole multiple by the square root of 1 plus B times its number squared. 0 is a perfectly flexible string. Only the string kind uses it."),
            ("damped decay", "How long it rings once the key is let go, in seconds, where the damper presses on it. Used with the damper on."),
            ("damper point", "Where along it the damper comes down, from 0 to 1, with the same places as the strike point. Each mode is damped by how far it moves there, so a mode that is still at that place rings on: a string touched at its middle, 0.5, keeps its even partials, which is how a harmonic is played. Used with the damper on."),
        ],
        outputs: &[("audio", "The sound of the part ringing.")],
        settings: &[
            ("kind", "What the part is, which sets where its modes are. Bar is a bar free at both ends, as a marimba's or a chime's, with modes at 1, 2.76, 5.4, and 8.93 times its pitch. Tine is a bar held at one end, as an electric piano's or a kalimba's, at 1, 6.27, and 17.55. Membrane is a round drum skin, at 1, 1.59, 2.14, 2.3, and many more close together. Plate is a stiff oblong plate, dense like a gong. String has every whole multiple, made sharp by its inharmonicity. Closed tube has only the odd multiples, hollow like a clarinet. Formula puts the modes where you say."),
            ("modes", "How many modes it has, from the lowest up. More modes are brighter and richer, and each costs a little processing. A mode above half the sample rate is not played."),
            ("key tracking", "When on, the lowest mode follows the keyboard by its pitch, and there is one of the part for each voice. When off, it stays at its frequency, as the body of an instrument does, and it takes after whatever is fed into it."),
            ("damper", "When on, a damper comes down when the key is let go, and the part then fades in its damped decay. When off, it rings on after the key until it has died away, as a bell or a marimba does."),
            ("aspect", "How long the plate is for its width, from 1, a square, to 16. A square plate has many of its modes in pairs at one frequency, and an oblong one spreads them out. Only the plate uses it."),
            ("ratio formula", "Where each mode is, as a multiple of the pitch, by a formula of n, the mode's number from 1. The formula n gives the whole multiples, as a string has; 2 * n - 1 gives the odd ones; n ^ 2 spreads them out as a bar's are. Only the formula kind uses it."),
            ("level formula", "How strongly each mode sounds, by a formula of n, the mode's number from 1. The formula 1 leaves every mode as it is; 1 / n makes the higher ones quieter; n % 2 keeps only the odd-numbered ones."),
        ],
    },
    About {
        name: "mallet",
        text: "A mallet, which strikes: one short pulse for each note, as long as a mallet is in touch with what it hits. By itself it is a click or a thump. Put into a resonator or a string, it rings them as a hammer or a stick would, and its hardness sets how bright the note is. It plays harder and brighter for louder notes without anything connected. You can use it for pianos, mallet percussion, bells, and drums, or to ping a filter.",
        inputs: &[
            ("amplitude", "How strong the blow is, as a plain multiplier."),
            ("hardness", "How hard the mallet is, in hertz. The blow is in touch for one over this, so 1000 is a millisecond. What it strikes is driven fully up to about half this frequency, by half at it, and not at all from twice it. 200 is soft felt, 1000 is rubber, and 5000 is hard wood or brass. A harder mallet brightens the note and leaves its low partials as loud as they were."),
            ("dynamics", "How much softer the softest note is struck than the hardest, in decibels. At 0 every note is struck alike."),
            ("stiffening", "How much less hard the mallet is for the softest note than for the hardest, in octaves, as felt is harder the further it is pressed in. At 1 the softest note has half the hardness. This is what makes loud notes brighter, and at 0 every note is struck with the same hardness."),
            ("noise", "How much of the blow is noise, from 0 to 1: the rasp of felt or the click of wood. Noise reaches far above the hardness, so it brightens the strike, and no two blows are quite alike."),
            ("bounce time", "How long after the blow the mallet falls back onto what it struck, in seconds, for the hardest note. A softer note bounces sooner, as from a lower drop. At 0 it does not bounce."),
            ("bounciness", "What each bounce keeps of the one before, from 0 to 0.95, both in strength and in the time to the next, as a dropped ball's bounces quicken and fade. Used with a bounce time above 0."),
            ("trigger", "A gate that strikes when it opens, as well as each note, so a square LFO here plays a roll. It opens when its signal rises to 0.5, and closes when it falls below 0.45."),
            ("string", "What the string does where it is struck: connect the string's struck output here, and the felt feels it. A string that gives way under the hammer lengthens and softens the blow, and its returning wave, which in the treble comes back several times during one contact, chops the force into bumps that carry far above the hardness, as a real hammer's does. The patch runs the two as a cycle, a sample late. Used with the felt blow."),
            ("give", "How far the string moves the felt, 0 for a string that does not move, 1 as the string is, and more for a lighter string that gives more under the hammer, as a piano's treble strings do. Used with the felt blow."),
        ],
        outputs: &[("audio", "The blow: a short pulse, the same on both sides.")],
        settings: &[("blow", "How the blow is given. Round is one smooth hump, whose spectrum falls away steeply above the hardness: a soft mallet on a bar. Felt is the pulse a hammer of felt makes: felt is a hardening spring, its force the compression to the power 2.5, so the blow rises steeply, peaks sharply, and keeps far more above the hardness, which is where a piano's upper partials come from; and the felt feels the string at its string input. Both last one over the hardness against a string that does not move, and peak the same.")],
    },
    About {
        name: "tube",
        text: "A tube, as a clarinet's or a flute's bore: a wave put in at the mouth travels to the bell and comes back turned over, duller and a little weaker, to be given back at the mouth. Blown by a breath, with the tube's back connected to the breath's back, the two make a cycle that sounds at the tube's pitch: with the mouth closed, as a reed closes it, the odd harmonics of a clarinet; open, as a flute's embouchure is, every harmonic. Its sound is what the bell lets out. It rings on a little after the breath stops. You can use it for clarinets, flutes, and pipes, or blow it with anything, a noise or a saw, for a tube that is not an instrument.",
        inputs: &[
            ("audio", "The wave going into the mouth: a breath's output, or any sound to send down the tube."),
            ("pitch", "The note the tube plays, in semitones counted from the note being played, with a breath in a loop with it: its length. A reed pulls it a little flat."),
            ("decay", "How long the tube rings for 60 dB when nothing blows it, in seconds: how little the walls and the bell lose each trip. Longer speaks more readily and holds its note more firmly."),
            ("bell", "The bell's cutoff, in hertz. Below it the bell reflects the wave back up the tube, and above it lets it out into the room, so a lower bell is a duller, hollower tube and a higher one a brighter, thinner one."),
        ],
        outputs: &[
            ("audio", "What the bell lets out: the tube's sound."),
            ("back", "What comes back to the mouth after the trip to the bell and back. Connect it to a breath's back to blow the tube, which closes a cycle; the patch makes that connection a sample late, and the tube is made that sample shorter."),
        ],
        settings: &[
            ("mouth", "Whether the mouth is closed, as a reed closes it, or open, as a flute's embouchure is. Closed, the wave turns over only at the bell, two trips make a cycle, and the tube plays its pitch with the odd harmonics only, like a clarinet. Open, it turns over at both ends, one trip is a cycle, and every harmonic is there, like a flute. A jet with a closed mouth, or a reed with an open one, is a tube that could not exist."),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "breath",
        text: "A breath, which blows a tube: it hears what comes back from the tube at its back input and gives the wave that goes in. It blows while the key is held, at its pressure, starting and stopping over 15 milliseconds as a tongue does, so a patch of a breath and a tube needs no envelope. A reed is a clarinet's; a jet is a flute's, air across an edge. Blown harder, a tube overblows of itself: a flute jumps the octave, a clarinet the twelfth, and past that come squeals and multiphonics, which is where the instrument's limits are. Connect the breath to a tube and the tube's back to the breath's back. Heard alone, with no tube, a jet gives only a faint breath; a reed gives its pressure, a steady push that sums over a chord and is not a sound, so a reed is best always blown into a tube.",
        inputs: &[
            ("pressure", "How hard the breath blows, where 1 is the pressure that shuts a reed. Below about 0.4 a reed does not speak; from 0.5 to 1 it plays; harder, it overblows, and harder still it chokes. A jet speaks softly from about 0.3 and jumps the octave as its travel shortens with the pressure."),
            ("back", "What comes back from the tube: connect the tube's back output here."),
            ("noise", "How much turbulence is in the breath, from 0 to 1, as a share of the pressure. A little is the air in a flute's tone; more is a breathy, overblown sound."),
            ("pitch", "The note the jet is made for, in semitones counted from the note being played: its travel time is a share of this note's period. Set it as the tube's pitch is set. Only the jet uses it."),
            ("jet", "The jet's travel time from the lips to the edge, as a share of the note's period at a pressure of a half, from 0.05 to 1; a third to begin with. Shorter favours the higher registers. Only the jet uses it."),
        ],
        outputs: &[("audio", "The wave the breath sends into the tube: connect it to a tube's audio input.")],
        settings: &[
            ("kind", "What blows: a reed, as a clarinet's, which shuts as the pressure across it rises and gives the odd harmonics with a closed tube; or a jet, as a flute's, air across an edge that switches sides, which gives every harmonic with an open tube."),
            ("lowest", "The lowest note the jet is made for, in hertz. It sets how much memory the jet's travel takes, and changing it rebuilds the module."),
        ],
    },
    About {
        name: "bow",
        text: "A bow, which bows a string: connect it to the string's audio input and the string's output to the bow's string input, which closes a cycle. While the key is held the bow moves at its velocity and presses with its force; the string sticks to it and tears loose over and over, which is how a bowed note sustains. Bowed too lightly or too slowly it whistles on a harmonic; too hard, it growls and crunches; too fast, it slips and falls silent. It bows the string at its end, so the string's strike point and pickup point are best left at 0. You can use it for bowed strings, or bow a resonator or anything else that rings.",
        inputs: &[
            ("velocity", "How fast the bow moves, where 1 is the speed at which the string itself moves at full scale. About a half sings from the low notes to the middle; the highest notes want more. Too slow whistles on a harmonic, and too fast slips and falls silent."),
            ("force", "How hard the bow presses, from 0 to 1. Light is thin and whistling, heavy is rough and scratchy, and between, about a half, is the note."),
            ("string", "The string moving under the bow: connect the string's output here."),
        ],
        outputs: &[("audio", "What the bow's friction adds to the string's motion: connect it to the string's audio input.")],
        settings: &[],
    },
    About {
        name: "pickup",
        text: "A pickup, as an electric piano has: what a magnet and coil make of a tine swinging past them. A sound that swings a little way beside it comes through nearly as it is. One that swings far, or a pickup brought near, comes out with a bark of harmonics. A sound resting right in front of it comes out an octave up, like a bell. It makes no sound of its own. You can use it after a resonator's tine for electric pianos, or on any sound as a distortion that answers to how loud the sound is.",
        inputs: &[
            ("audio", "The sound that swings past the pickup: a tine, or anything else."),
            ("distance", "How far the pickup is from the sound, where 1 is as far as a sound of full scale swings. Far off, the sound comes through gently, and nearer it is squeezed into harmonics. A struck resonator swings about a quarter, so 0.25 is a moderate bark and 0.1 a fierce one. A quiet sound stays about as loud whatever the distance."),
            ("offset", "How far to one side of the pickup the sound rests, in the same measure as the distance. At 0 it swings across the pickup's middle, each way alike, and comes out an octave up, like a bell. Further off, the note itself comes through, and at a little over half the distance a quiet sound comes out as loud as it went in."),
        ],
        outputs: &[("audio", "The sound as the pickup hears it.")],
        settings: &[
            ("oversampling", "How many times over the sample rate the pickup runs, to keep its new harmonics from aliasing. More sounds cleaner and costs more processing. Four times is the default, and none is the cheapest."),
        ],
    },
    About {
        name: "convolver",
        text: "A convolver: the sound played through an impulse response, a recording of how a room, a speaker cabinet, a spring, or anything else answers a single click. Whatever the impulse response does to that click, the convolver does to the sound, so a recording of a hall puts the sound in that hall. It has no latency, and its cost grows with the length of the response: a second or two is light, and the longest, 30 seconds, is heavy. Begin with it after the voice sum, as a reverb. You can use it for real rooms and halls, guitar and bass cabinets, the colour of old equipment, and, with any short sound as the response, strange resonances and smears.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            ("gain", "How much the convolved sound is turned up or down, in decibels, before it is mixed."),
            ("mix", "How much of the convolved sound is heard, from 0 for only the original to 1 for only the convolved. For a reverb, around 0.3."),
        ],
        outputs: &[("audio", "The sound through the impulse response.")],
        settings: &[
            ("sample", "The impulse response, a WAV file, chosen as a sampler's sample is. One channel is heard on both sides; two, each side its own. It is brought to the synthesizer's rate, and cut at 30 seconds."),
            ("normalize", "When on, where it begins, the impulse response is brought to a standard loudness, so that noise comes out about as loud as it went in, whatever the file's own level. Off, it is as loud as the file."),
            ("embedded", "When on, the impulse response is saved inside the patch file, so that the patch carries it wherever it goes."),
        ],
    },
    About {
        name: "spectral compressor",
        text: "A compressor on every frequency at once: the sound is cut into thousands of narrow bands by a Fourier transform, and each is compressed on its own, downward where it is loud and upward where it is quiet, as OTT does with three. The thresholds follow a curve over frequency, set by its level at a centre, a slope, and a bend. Its slope begins at that of pink noise, so that heavy compression brings any sound toward pink noise: it evens a spectrum out, tames resonances, brings up the quiet harmonics, and, pushed, turns anything into a roaring wash. With a sidechain, it can bring the sound toward the sidechain's own spectrum, so that one sound takes on another's colour, or duck the sound only at the frequencies where the sidechain is loud. It is late by its window and a little more, which the synthesizer makes up for elsewhere in the patch and tells the host. Ported from Robbert van der Helm's Spectral Compressor.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("sidechain", "With the mode set to a sidechain, the sound whose spectrum sets the thresholds or the levels."),
            ("threshold", "The level of the threshold curve at its centre, in decibels. A bin's level is read so that white noise reads its own loudness in every bin: 0 dB is noise at full scale."),
            ("centre", "The frequency, in hertz, at which the threshold curve is at its threshold; the slope and curve turn about it."),
            ("slope", "How much the threshold falls, or rises, for every octave above the centre, in decibels. At -3, where it begins, the curve is the spectrum of pink noise. With a sidechain, 0 brings the sound to the sidechain's own spectrum."),
            ("curve", "A bend in the threshold curve, in decibels for every octave squared: above 0 the thresholds rise away from the centre, making a V, and below 0 they fall, so that only frequencies near the centre are left alone."),
            ("attack", "How fast each bin's level rises to a louder sound, in seconds to go 60 decibels of the way. Short times are crisp and smeary; long ones even out the spectrum over a passage."),
            ("release", "How fast each bin's level falls to a quieter sound, in seconds to go 60 decibels of the way."),
            ("output gain", "How much the compressed sound is turned up or down, in decibels, before it is mixed."),
            ("mix", "How much of the compressed sound is heard, from 0 for only the original to 1 for only the compressed. Below 0 the compressed sound is taken away from the original instead, all of it at -1, leaving only what the compression changed: in sidechain compress mode, the sound at the frequencies where the sidechain is loud, a vocoder of thousands of bands. The original is made as late as the compressed, so the two mix and cancel cleanly."),
            ("link", "With a sidechain, how much of the other side of the sidechain each side hears, from 0 for its own alone to 1 for the two alike."),
            ("upward from", "The frequency, in hertz, below which nothing is raised: the lowest bins hold any steady offset, and raising them only raises rumble."),
            ("downward threshold", "Where downward compression begins, in decibels from the threshold curve."),
            ("downward ratio", "How hard loud bins are turned down: above the threshold, 1 decibel out for every so many in. 1 does nothing."),
            ("downward rolloff", "How much gentler the downward ratio is toward the highest frequencies, from 0 for the same everywhere to 1 for no compression at all at the top. Gentler highs are less harsh."),
            ("downward knee", "How gradually downward compression begins, in decibels either side of the threshold."),
            ("upward threshold", "Where upward compression begins, in decibels from the threshold curve."),
            ("upward ratio", "How hard quiet bins are brought up: below the threshold, 1 decibel short for every so many. 1 does nothing."),
            ("upward rolloff", "How much gentler the upward ratio is toward the highest frequencies, from 0 for the same everywhere to 1 for none at the top. It begins at 0.75, so that hiss is not brought up much."),
            ("upward knee", "How gradually upward compression begins, in decibels either side of the threshold."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[
            ("window", "How many samples each Fourier transform takes, from 64 to 32768. Longer windows see finer frequencies but blur time, and make the compressor later: 2048, where it begins, is about 45 milliseconds at 48 kHz."),
            ("overlap", "How many times the windows overlap, from 4 to 32. More is smoother and costs more processing."),
            ("mode", "What sets the thresholds. Curve: the threshold curve alone. Sidechain match: the sidechain's spectrum raises each threshold by its level there, bringing the sound toward the sidechain's spectrum. Sidechain compress: each bin is compressed by the sidechain's level instead of its own, ducking the sound where the sidechain is loud and raising it where the sidechain has holes."),
        ],
    },
    About {
        name: "buffer glitch",
        text: "A buffer glitch: when a note begins, it catches one cycle's worth of the sound coming in, at the note's pitch, and plays it over and over for as long as the note is held. Used lightly on a beat or a loop, it is an in-tune glitch, a CD skipping on the note; played as an instrument, it is a synthesizer whose wave is whatever was sounding when the key went down. With the feedback below 1 and the tone turned down, each time round the loop fades and darkens, and it becomes a plucked string struck by the sound it caught; let more of the sound in with the input, and the string keeps ringing with it. Low notes catch long stretches, so a note a few hertz up repeats a rhythmic fragment. Ported from Robbert van der Helm's Buffr Glitch, which it is with every new input at its rest.",
        inputs: &[
            ("audio", "The sound to catch, usually from outside the voices: a loop, a beat, or another instrument."),
            ("pitch", "The pitch the catch repeats at, in semitones from the note played."),
            ("crossfade", "How long, in seconds, the start of the loop is blended with the sound still coming in, the second time round, so that it does not click."),
            ("attack", "How fast the loop fades in when the key goes down, in seconds to go 60 decibels of the way."),
            ("release", "How fast the loop fades out when the key comes up, in seconds to go 60 decibels of the way."),
            ("feedback", "How much of the loop is kept each time round, from -1 to 1. 1, where it begins, repeats it unchanged forever; below, it fades as a plucked string does; negative, it flips each time round, which sounds an octave down with only the odd harmonics."),
            ("tone", "A low pass in the loop, in hertz, so that each time round is darker than the last, as a string's highs die first. At 20000 or above, where it begins, the loop is left as it is."),
            ("input", "How much of the sound coming in is added to the loop each time round after the first, from 0, where it begins, for the catch alone."),
        ],
        outputs: &[
            ("audio", "The loop, through its envelope."),
            ("envelope", "The loop's envelope, from 0 to 1: to duck the sound it caught while the loop plays."),
        ],
        settings: &[
            ("tuning", "Whole samples, as Buffr Glitch does, holds the loop to a whole number of samples, so that high notes are slightly flat and step as the pitch moves; exact plays every pitch in tune."),
            ("lowest", "The lowest pitch the loop can repeat at, in hertz: 2, where it begins, catches up to half a second. Lower takes more memory."),
        ],
    },
    About {
        name: "granular oscillator",
        text: "A granular oscillator: it plays a sample as a cloud of short grains, each a fragment of the recording faded in and out, overlapping. A playhead moves through the sample from the position at the scan's speed, and the grains are taken from around it, so the recording can be slowed, frozen, or scrubbed without changing its pitch, and played at any pitch without changing its speed. In the cloud mode, grains begin at a density, each its length long, and are spread in place, pitch, and stereo at random: textures, pads, and shimmering clouds. In the pitch synchronous mode, a grain begins once for every cycle of the note, two cycles of the recording long, taken from where the recording's own cycles are: this is PSOLA, and it plays a voice at any note with its formants where they were, so a vocal stays a person rather than a chipmunk high up and stays as loud on every key. The formant moves the formants on their own. A sample with no pitch, such as breath or noise, is played as overlapping noise in this mode. It does not hold a note by itself: put an envelope on it.",
        inputs: &[
            ("pitch", "The pitch, in semitones. In the cloud, the speed each grain is read at, as a sampler's pitch is; pitch synchronous, the note's cycle, which grains are begun at."),
            ("position", "Where in the sample the playhead starts, in seconds."),
            ("start point", "Where in the sample the playhead's stretch begins, in seconds: it goes round to here from the end point."),
            ("end point", "Where in the sample the playhead's stretch ends, in seconds, so that silence at the end of a file can be left out. A new sample sets it to the sample's end."),
            ("scan", "How fast the playhead moves through the sample: 1, where it begins, as it was recorded; 0 stands still on one moment; negative goes backwards. It goes round from the end point to the start point."),
            ("formant", "Pitch synchronous only: moves the formants, in semitones, without moving the pitch. 0, where it begins, keeps them as recorded."),
            ("periods", "Pitch synchronous only: how long each grain is, in cycles of the recording. 2, where it begins, keeps the recording's formants as they were. Longer, the recording's own pitch rings through beside the note's, metallic and chordal, as only the note's harmonics near the recording's are heard; shorter, the formants blur toward a bright, even pulse. A sound with no pitch is played as it was whatever this is."),
            ("density", "How many grains begin each second, in the cloud. The density times the length is how many would sound at once, but no more than the grain limit do, 64 unless it is set higher: a grain begun while that many sound is not played. Begun evenly, grains past the limit are dropped in a pattern that repeats, which pulls the pitch to one of its own, so keep the density times the length under the limit, or raise the limit, which costs more."),
            ("length", "How long each grain lasts, in seconds, in the cloud. The density times the length is how many grains sound at once on average; the cloud is kept at the sound's own level however many that is."),
            ("regularity", "From 0, where it begins, grains begin at random, as raindrops fall; at 1 they begin evenly, which at a density in the range of hearing is a pitch of its own."),
            ("taper", "How each grain fades in and out, from 0, a box that starts and stops at once and clicks, to 1, where it begins, a smooth rise and fall over its whole length. Between, the grain is flat in its middle."),
            ("position spread", "Each grain begins up to this many seconds further than the position, at random: 0, where it begins, takes every grain from one place."),
            ("pitch spread", "Each grain's pitch is moved up to this many semitones either way, at random, in the cloud."),
            ("pan spread", "How far each grain is panned left or right, at random, from 0, where it begins, to 1, anywhere from one side to the other."),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards, in the cloud."),
        ],
        outputs: &[("audio", "The grains.")],
        settings: &[
            ("sample", "The recording the grains are taken from. Enter chooses one. The recording's cycles are found when it is loaded, for the pitch synchronous mode."),
            ("mode", "Cloud begins grains at the density; pitch synchronous begins one each cycle of the note, keeping the recording's formants."),
            ("grain limit", "The most grains that sound at once: 64, where it begins, 128, or 256. Pitch synchronous, a grain of many periods on a note far above the recording overlaps many others. A grain begun while this many sound is not played. Each grain sounding costs as much as the next, so twice the limit can be twice the work."),
            ("root key", "The key at which the sample sounds as it was recorded."),
            ("key tracking", "How far the pitch follows the keyboard, from 0 to 1."),
            ("retrigger", "Every note starts the playhead from the position again; first note starts it only when no other key is held, so a legato line carries on through the recording."),
            ("embedded", "Whether a saved patch carries the recording itself, not only where it was found."),
        ],
    },
    About {
        name: "granulator",
        text: "A granulator: it keeps the last few seconds of the sound going through it and plays them back as a cloud of short grains, each a fragment faded in and out, overlapping. Each grain begins the position back in time, and can be moved in pitch, spread in time, pitch, and stereo, and reversed, at random. Freeze stops it taking in more, so the grains play on over what it held: a pad from a moment. You can use it for smeared, shimmering textures after a pluck or a voice, stuttering rhythms with few long grains, clouds of pitched echoes, or held drones from whatever was playing.",
        inputs: &[
            ("audio", "The sound to be granulated."),
            ("position", "How far back, in seconds, each grain begins. A grain is kept to where it can be read whole, so a long or high-pitched grain begins a little further back than this."),
            ("pitch", "Moves every grain's pitch, in semitones."),
            ("freeze", "A gate: while it is open, nothing more is taken in, and the grains play what was held."),
            ("mix", "How much of the grains against the sound, from 0, the sound alone, to 1, the grains alone."),
            ("density", "How many grains begin each second, in the cloud. The density times the length is how many would sound at once, but no more than the grain limit do, 64 unless it is set higher: a grain begun while that many sound is not played. Begun evenly, grains past the limit are dropped in a pattern that repeats, which pulls the pitch to one of its own, so keep the density times the length under the limit, or raise the limit, which costs more."),
            ("length", "How long each grain lasts, in seconds, in the cloud. The density times the length is how many grains sound at once on average; the cloud is kept at the sound's own level however many that is."),
            ("regularity", "From 0, where it begins, grains begin at random, as raindrops fall; at 1 they begin evenly, which at a density in the range of hearing is a pitch of its own."),
            ("taper", "How each grain fades in and out, from 0, a box that starts and stops at once and clicks, to 1, where it begins, a smooth rise and fall over its whole length. Between, the grain is flat in its middle."),
            ("position spread", "Each grain begins up to this many seconds further than the position, at random: 0, where it begins, takes every grain from one place."),
            ("pitch spread", "Each grain's pitch is moved up to this many semitones either way, at random, in the cloud."),
            ("pan spread", "How far each grain is panned left or right, at random, from 0, where it begins, to 1, anywhere from one side to the other."),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards, in the cloud."),
        ],
        outputs: &[("audio", "The sound mixed with the grains.")],
        settings: &[
            ("memory", "How many seconds of sound it keeps, from 1 to 30. More takes more memory."),
            ("grain limit", "The most grains that sound at once: 64, where it begins, 128, or 256. A grain begun while this many sound is not played. Each grain sounding costs as much as the next, so twice the limit can be twice the work."),
        ],
    },
    About {
        name: "multiband compressor",
        text: "A multiband compressor that works the way OTT does, and begins set as OTT is. It splits the sound into bands by frequency, as the band splitter does, and compresses each band on its own, both downward and upward: loud parts are turned down, and quiet parts are brought up. Then it adds the bands back together. Since each band is evened out on its own, the result is dense, bright, and very even; heavily used, it is the hyper-compressed sound of modern bass music. As in OTT, each band follows its own level and is turned up or down by how loud it is, so a note out of silence comes through with a short, bright edge. It begins with OTT's three bands, split at 88 Hz and 2500 Hz, each set as OTT's is, and can have as many as 1024. You can use it on basses and leads for aggression and detail, on pads and drums to bring up their tails, and when resampling a wavetable over and over, to stop the spectrum from drifting away.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("input gain", "How much the sound is turned up before it is split and compressed, in decibels. Turning it up pushes more of the sound over the thresholds, as OTT's input knob does."),
            ("output gain", "How much the whole is turned up after the bands are added back together, in decibels."),
            ("depth", "How much of the compression is heard, from 0 for none to 1 for all of it, as OTT's depth. Each band is mixed with itself uncompressed, so at 0 it is the bands added together as they were."),
            ("time", "How fast every band moves, as OTT's time knob: it multiplies every attack and release, so 0.5 is twice as fast and 2 half as fast."),
            ("downward", "How much of the downward compression is used, from 0 for none to 1 for all of it, as OTT's downward knob."),
            ("upward", "How much of the upward compression is used, from 0 for none to 1 for all of it, as OTT's upward knob."),
            ("upward limit", "The most any band is brought up, in decibels, so that silence and noise are not raised without end."),
            ("knee", "How gradually compression begins around each threshold, in decibels. At 0 it starts abruptly."),
            ("band # from", "The frequency where this band begins and the one below it ends, in hertz."),
            ("band # threshold", "The level, in decibels, above which this band is turned down."),
            ("band # ratio", "How strongly this band is turned down above its threshold. At 4, a band rising 4 dB above its threshold comes out only 1 dB above it; at 20 and beyond it is all but held at the threshold. At 1 there is no downward compression."),
            ("band # upward threshold", "The level, in decibels, below which this band is brought up."),
            ("band # upward ratio", "How strongly this band is brought up below its upward threshold. At 4, a band 4 dB under its upward threshold comes out only 1 dB under it. At 1 there is no upward compression."),
            ("band # attack", "How quickly this band follows its level as it gets louder, in seconds to go 60 dB of the way. This is about seven times the figure most compressors show."),
            ("band # release", "How quickly this band follows its level as it gets quieter, in seconds to go 60 dB of the way."),
            ("band # gain", "How much this band is turned up after it is compressed, in decibels. With the depth below 1, it turns up only the compressed part of the band."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[
            ("bands", "How many bands the sound is split into, from 2 to 1024; 3 to begin with. A new band begins two octaves above the one below it and is set as that one is. It cannot be lowered while a band that would be lost is still connected."),
            ("sum", "How the bands are split, as in the band splitter. Exact bands slope gently and add back up to the original sound precisely. Linkwitz-Riley bands, where it begins, slope steeply and add up to the original's level with its phase turned a little. Linear-phase bands are steep and add back up precisely, but late, by the latency."),
            ("latency", "How late the linear-phase bands are, in seconds, from 0.001 to 0.1; as in the band splitter."),
        ],
    },
    About {
        name: "band splitter",
        text: "A band splitter, which divides a sound into 2 or more bands by frequency, each with an output of its own. Its bands can add up exactly to the original sound; can be Linkwitz-Riley crossovers, which are steeper; or can be linear phase, steep and adding up to the original sound a little late. You can use it to treat the lows, mids, and highs of a sound differently, such as distorting only the mids or widening only the highs, and then add the bands back together.",
        inputs: &[
            ("audio", "The sound to be split."),
            ("band # up to", "The frequency where this band ends and the next begins, in hertz."),
        ],
        outputs: &[("band #", "One band of the sound, counted from the lowest. The last band reaches to the top of hearing.")],
        settings: &[
            ("bands", "How many bands the sound is split into, 2 or more, up to 1024. It cannot be lowered while a band that would be lost is still connected."),
            ("sum", "How the bands are split. Exact bands slope gently, 6 dB an octave, and add back up to precisely the original sound. Linkwitz-Riley bands slope steeply, 24 dB an octave, and add up to the original's level with its phase turned a little. Linear-phase bands are steep and add back up to precisely the original sound, but late, by the latency; the splitter tells the host, which lines the rest of the mix up with it."),
            ("latency", "How late the linear-phase bands are, in seconds, from 0.001 to 0.1; 0.02 to begin with. It is also how sharp they are: each crossover changes over a width of about 2.75 divided by the latency, in hertz, so 0.02 seconds gives about 140 Hz, and a crossover below that width is not sharp. Longer costs more processing, in proportion. The exact and Linkwitz-Riley sums are not late and do not offer it."),
        ],
    },
    About {
        name: "disperser",
        text: "A disperser: the sound passed through a chain of allpass filters, all at one frequency. It leaves the level of every frequency as it was and changes only when each one arrives: frequencies near the chosen one are delayed the most, so a sharp attack is drawn out into a chirp, a laser-like zap or a springy smear, that sweeps toward the frequency from above and below. Each stage delays the frequency by about 0.64 times the Q divided by the frequency, in seconds, so 8 stages at 500 Hz with a Q of 1 hold it back by about 10 milliseconds. You can use it on drums and plucks for zaps and lasers, on basses to soften or reshape their attack, and on anything to change its character without changing its tone.",
        inputs: &[
            ("audio", PROCESSED),
            ("frequency", "The frequency the stages are centred on, in hertz: the one delayed the most."),
            ("Q", "How narrow each stage is, from 0.1 to 25; Phase Plant's Disperser calls it pinch. Higher Q delays a narrower band of frequencies by more, and rings like a spring; lower Q spreads a smaller delay over more of the sound."),
            ("mix", "How much of the dispersed sound is heard, from 0 for only the original to 1 for only the dispersed. In between, the two partly cancel, which carves notches like a phaser's that stay still."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("stages", "How many allpass filters are in the chain, from 1 to 1024; 8 to begin with. Each is second order, so the chain is an allpass of twice that order. More stages draw the chirp out longer, and each costs a little processing on every sample.")],
    },
    About {
        name: "VA oscillator",
        text: "A virtual analogue oscillator with four shapes: sine, triangle, saw, and square. With edge smoothing on, it uses polyBLEP to smooth the jumps of the saw and square and the corners of the triangle, so that high notes do not alias. It sounds bright and exact, like a clean analogue synthesizer that never drifts out of tune. You can use it for basses, leads, and pads, or turn its key tracking off and use it as an LFO; an LFO wants its edge smoothing off, so that a saw is a plain ramp at every sample, as one inserted free has it.",
        inputs: &[("pitch", PITCH), ("phase", PHASE), ("frequency", FREQUENCY)],
        outputs: &[("audio", "The oscillator's sound, from -1 to 1, in stereo.")],
        settings: &[
            ("shape", "Which wave it plays. The sine is pure, with no harmonics at all. The triangle is soft and flute-like. The saw is bright and buzzing, with every harmonic. The square is hollow, with only the odd harmonics."),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
            ("edge smoothing", "Whether the jumps of the saw and square, and the corners of the triangle, are smoothed. Smooth uses polyBLEP, so high notes do not alias: right for a sound. None draws the shape plain at every sample: right for an LFO, as the smoothing pulls the one or two samples nearest each jump toward the middle, which a sample and hold, a comparator, or a fade shaped to be 0 at both ends would hear as a value the wave never has, a click once a cycle. Inserted free, an oscillator has none; inserted as a sound, smooth."),
        ],
    },
    About {
        name: "sampler",
        text: "A sampler, which plays a recording. It plays once or loops, follows the keyboard from its root key, and trims the recording to its start and end points. A loop can crossfade into itself so that its seam does not click. The points and the crossfade are inputs, so they can be modulated while a note plays: sweep the loop through the recording, or give each note its own start. It plays cleanly at any pitch, without aliasing. It does not keep a note sounding by itself: put an envelope after it, and to let a one-shot play out after the key is released, add its remaining output to the envelope's release. You can use it for drums, sampled instruments, vocal chops, and textures.",
        inputs: &[
            ("pitch", "The pitch, in semitones. With key tracking at 1, each key plays a semitone higher, and the root key plays the recording as it was made."),
            ("start point", "Where a note starts, in seconds into the file. It is read when the note begins, so velocity or a random source connected here gives each note its own start."),
            ("end point", "Where a one-shot stops, in seconds into the file. It is read as the recording plays, so moving it earlier cuts a note short. Used in one-shot mode."),
            ("loop start", "Where the loop goes back to, in seconds into the file. Used in loop mode."),
            ("loop end", "Where the loop goes back from, in seconds into the file. Moving both loop points together sweeps the loop through the recording; a loop a few milliseconds long plays like a single-cycle wave. Used in loop mode."),
            ("crossfade", "How many seconds before the loop end it starts fading into what comes before the loop start, so the seam is smooth. The fade is shaped by how alike the two stretches are. It is held to the loop's length and to the recording before the loop start. Used in loop mode."),
            ("detune", "How far the outermost unison copies are from the note, in semitones, one flat and one sharp. Used with more than one copy."),
            ("blend", "How loud the middle copies are against the rest, from 0, the middle alone, to 1, the rest alone. Used with more than two copies."),
            ("spread", "How far the copies are spread between the channels, from 0, both channels the same, to 1, as wide as the spread mode places them. Used with more than one copy."),
        ],
        outputs: &[
            ("audio", "The sample, in stereo. A mono recording plays the same in both channels."),
            ("remaining", "How many seconds of the recording are left at the speed it is playing. Nothing while it loops or is silent. Added to a timed release, it lets the voice end just as the recording does."),
        ],
        settings: &[
            ("sample", "The recording. Press Enter to choose a file. If the recording cannot be found, the sampler is silent and says it is missing."),
            ("mode", "One-shot plays from the start point to the end point and then stops. Loop plays to the loop end, then goes back to the loop start for as long as the note sounds."),
            ("root key", "The key at which the recording plays as it was made, by its note and octave, with middle C as C 4. Type it as C 4, C sharp 4, C#4, Db4, or a MIDI number. Taken from the file when it says."),
            ("key tracking", "How far the pitch follows the keyboard, from 0 to 1. At 0, every key plays the recording as it was made."),
            ("retrigger", "When a note starts the recording again. Every note starts it for each note. First note starts it only after silence, so legato notes carry on."),
            ("unison", "How many copies of the recording play at once, from 1 to 16, detuned from one another and spread across the channels, as the wavetable oscillator's are. Each copy costs as much as the sampler alone."),
            ("detune curve", "How the copies between are spaced towards the outermost: 0 evenly, and more bunches them towards the middle."),
            ("spread mode", SPREAD_MODE),
            ("random start", "Up to how many seconds later than the start point each copy starts a note, at random, so that unison copies do not start in step, and even one copy sounds a little different each note. 0 starts every copy at the start point."),
            ("embedded", "When on, a saved patch carries the recording itself, so it plays wherever the patch goes. When off, the patch keeps only where the file is."),
        ],
    },
    About {
        name: "wavetable oscillator",
        text: "A wavetable oscillator, modelled on Vital's. It plays a table of single-cycle waves and can move smoothly from one wave to the next. It rebuilds each wave from its harmonics as it plays, and leaves out any harmonic that would alias. It can play up to 16 detuned copies in unison, and it has phase warps and spectral warps that reshape the wave. It loads tables from Serum and Surge files. You can use it for supersaws, evolving pads, growling basses, and almost anything else that needs a moving timbre.",
        inputs: &[
            ("pitch", PITCH),
            ("phase", PHASE),
            ("frame", "Which wave of the table plays, from 0 for the first to 1 for the last. Between two waves it plays a mixture of both, made as the interpolation setting says. Sweeping the frame with an envelope or an LFO gives the classic wavetable sound."),
            ("detune", "How far the outermost unison copies are from the note, in semitones, with the other copies between them. A fifth of a semitone is a gentle chorus, and a whole semitone is a thick supersaw. It does nothing with only one copy."),
            ("blend", "The balance between the middle of the unison and its outer copies, from 0 to 1. At 0 only the middle pair is heard, and at 1 only the outer copies. The loudness stays the same throughout."),
            ("spread", "How wide the unison is in stereo, from 0 to 1. At 0 both channels are the same, and at 1 the copies are as wide as the spread mode places them."),
            ("warp", "How strongly the phase warp bends the wave, from 0 for not at all to 1 for fully. Which warp it is, is chosen in the warp mode."),
            ("warp phase", "Moves where in the cycle the phase warp is centred, in cycles. Sweeping it slowly makes a warped wave shift and turn."),
            ("spectral warp", "How strongly the spectral warp reshapes the harmonics, from 0 for not at all to 1 for fully. Which warp it is, is chosen in the spectral warp mode. It does nothing with the audio-rate crossfade."),
            ("frequency", FREQUENCY),
            ("sweep", "With the sweep interpolation, how far apart the harmonics change over between two frames, from -1 to 1. Above 0 the low harmonics go first and the high ones follow, like a filter opening from one wave into the next; below 0 the high ones go first. At 0 it is a plain crossfade, and at 1 or -1 each harmonic jumps over at its own point."),
            ("sync", "Connect another oscillator's phase output here for hard sync. Each time what is connected rises through 0, the oscillator does what the sync setting says: goes back to the start of its wave, or turns round. The timing is worked out to a fraction of a sample, so the sync stays clean at high pitches; the reset itself falls one sample after the rise, about 21 microseconds at 48 kHz, so that it can be smoothed while the sound stays on time. A sine, a square, an LFO, or a gate works too, but a wave that crosses 0 several times a cycle sends it back several times."),
            ("sync window", "With the window sync, how near the end of its own cycle the oscillator must be for the sync to send it back, from 0 for never to 1 for always. In between, it is a gentler sync that pulls the oscillator into step without restarting it every time."),
        ],
        outputs: &[
            ("audio", "The oscillator's sound, from -1 to 1, in stereo."),
            ("phase", "Where the note is in its cycle, rising from -0.5 to 0.5 once a cycle and passing 0 at the cycle's start, without the detune of the unison copies. Connect it to another oscillator's sync input to sync that one to this one."),
        ],
        settings: &[
            ("table", "The table of waves being played. A new oscillator has one frame, a sine. Press Enter to load another from a Serum or Surge file, or open the wavetable editor to write one. The table is saved inside the patch, so the patch can be shared without the file."),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
            ("unison", "How many copies of the wave play at once, from 1 to 16. More copies sound thicker, and each one costs a little more processing."),
            ("detune curve", "How the copies between the outermost ones are spaced. At 0 they are spaced evenly. Higher values gather them towards the middle, which keeps the centre of the note clear while the outer copies shimmer. Vital uses 1.5."),
            ("spread mode", SPREAD_MODE),
            ("blend law", "How the blend shares the loudness between the copies. Even keeps the whole as loud at every blend, sharing one power between the middle and the rest; it is Vital's. Rising lets the whole grow louder as the blend brings in the outer copies, and a quarter of a dB quieter for each copy; it is Serum's, measured copy by copy from its renders. A patch imported from Serum has rising."),
            ("detune law", "How the copies are spread in pitch between the middle and the outermost. By the detune curve is Vital's spacing, set by the detune curve; at a curve of 0 it is Serum's linear unison. The rest are Serum's unison modes, measured from its renders, and with them the detune curve does nothing. Super keeps the inner copies close and flings the outermost wide, Serum's super. Towards the middle gathers them near the note, Serum's exp. Towards the edges pushes them out near the outermost, Serum's inv. Scattered places them unevenly, always in the same places, Serum's random. A patch imported from Serum takes the mode it had."),
            ("random phase", "How much each copy's starting point in its cycle is scattered at random, from 0 to 1. At 0 every copy starts together, which gives a hard, identical attack on every note. At 1 they start anywhere, which sounds more like an ensemble. It only matters when the wave restarts with a note."),
            ("random seed", "Where the random phases come from. By note, each voice draws them afresh at each of its notes, the same series every time the patch is played from the start, so a resample, which plays one note from the start, gets the same phases every time. By time, they are drawn from the moment the note begins, so a note a moment later, or a resample after a pre-roll, gets other phases."),
            ("warp mode", "Which phase warp reshapes the wave. Sync imitates hard sync, replaying the start of the wave faster. Formant squeezes each cycle into its start, which adds a vocal peak. Quantize turns the wave into steps. Bend pushes the wave towards one end of its cycle, and squeeze pinches it towards the middle. Pulse width squeezes the wave into a pulse and leaves silence after it. The last five are Serum's. Half curves bends each half of the cycle, the wave rushing then dawdling. Midpoint moves the middle of the wave earlier or later. Mirror plays the wave forwards and then backwards in each cycle. Front pulse squeezes the whole wave into the start of the cycle and holds its first value for the rest. Steps reads the wave in steps, fewer as the amount rises, down to two. Flip turns the wave upside down over part of its cycle: the start of it, growing to the whole at a half, and then the end of it, shrinking to none."),
            ("spectral warp mode", "Which spectral warp reshapes the harmonics. Vocode keeps the wave's formants fixed in hertz as the pitch moves. Formant scale moves those formants up or down. Harmonic stretch spreads the harmonics apart while keeping them in tune with one another, and inharmonic stretch spreads them into bell-like tones. Smear blurs the harmonics into one another. Random amplitudes gives each harmonic a level of its own. Low pass and high pass remove the harmonics above or below a point. Phase disperse turns the harmonics' phases, which changes the shape of the wave but hardly its tone, though a distortion after it will notice. Skew reads the higher harmonics from further along the table."),
            ("quality", "How closely the number of harmonics follows the pitch. Exact follows it perfectly. The coarser steps rebuild the wave less often while the pitch moves, which saves processing. Eighth-octave steps, the default, lose at worst the harmonics above about 22 kHz, which nobody can hear. Aliased keeps every harmonic whatever the pitch, so high notes fold back into gritty, inharmonic tones, as the earliest digital wavetable synthesizers did."),
            ("interpolation", "How the wave between two frames is made. Crossfade mixes the two waves. Audio-rate crossfade mixes them afresh at every sample, so the frame can be moved as fast as you like, by an LFO or another oscillator at audio rates, for growls and sidebands; the table takes much more memory, about 79 MB for 256 frames, and the spectral warp does nothing. Smoothed step plays only the nearer frame, moving to the next over a few milliseconds, as the PPG did; instant step moves at once, with a click if the waves differ. Spectral moves each harmonic's loudness and phase from one frame to the other, so no harmonic dips halfway, which keeps morphs between tables made from recordings full. Sweep moves the harmonics over one octave after another, as the sweep input says."),
            ("rebuild time", "How often the oscillator rebuilds its wave from its inputs, in milliseconds, and how long it fades into each new one. 7, the default, follows envelopes and slow LFOs smoothly. Moving the frame or the spectral warp faster than about 200 divided by the rebuild time, in hertz, blurs the movement and then folds it back into a slower wobble; at 1 millisecond a 200 Hz movement comes through cleanly. Shorter times cost more processing, a few microseconds a voice for each rebuild. With the audio-rate crossfade nothing is rebuilt, and it is only how quickly the harmonics kept follow the pitch."),
            ("sync", "What the sync input does. Off ignores it. Hard sends the wave back to its start each time, the classic tearing sync sound when the oscillator's pitch is swept. Reverse turns the wave round to play backwards instead, a softer sync that hardly aliases at all. Window is hard sync that only happens near the end of the oscillator's own cycle, as the sync window input says."),
            ("sync smoothing", "How each sync reset is smoothed. Smooth corrects both the jump in the wave and the bend in its slope, on the samples either side of the reset, which takes what folds back down by 20 dB and more where it is heard most. None leaves every reset raw and gritty."),
        ],
    },
    About {
        name: "noise",
        text: "A noise generator in three colours: white, pink, and brown, all equally loud. White noise has the same energy at every frequency and sounds like hiss. Pink noise falls by 3 dB an octave and sounds like rain or a waterfall. Brown noise falls by 6 dB an octave and sounds like surf or distant thunder. You can use it for breath in a pad, the snap of a snare, wind and ocean effects, or as something to pluck a string with.",
        inputs: &[],
        outputs: &[("audio", "The noise, from -1 to 1, in stereo.")],
        settings: &[
            ("colour", "Which noise it plays. White is bright hiss, pink is softer and even to the ear, and brown is deep and rumbling."),
            ("stereo", "When on, each channel plays noise of its own, which sounds wide. When off, both channels play the same noise, which sits in the middle."),
        ],
    },
    About {
        name: "sample and hold",
        text: "A sample and hold that works as an oscillator. At a steady rate it takes a new value and holds it until the next one. The value is either drawn at random or taken from its sound input. At a slow rate with random values, it gives the stepped, wandering modulation of classic analogue synthesizers. Put into a path of sound, it lowers the sound's sample rate for a gritty, lo-fi effect.",
        inputs: &[
            ("pitch", "The rate at which it takes values, as a pitch in semitones counted from the note being played. It is used when key tracking is above 0, so that the rate follows the keyboard."),
            ("phase", "Moves it along its cycle, in cycles. It takes a new value whenever its cycle passes the start, so moving the phase makes it take one early or late."),
            ("frequency", "How many values it takes each second, in hertz, when its key tracking is 0. At 8000 in a path of sound, it brings the sound down to a sample rate of 8000 Hz."),
            ("audio", "The sound it takes its values from, when its source is set to input."),
        ],
        outputs: &[("audio", "The value it holds, from -1 to 1. Like every modulator's output, it is sound, so it can go to a parameter or be heard directly.")],
        settings: &[
            ("source", "Where its values come from. Random draws each new value at random from -1 to 1. Input takes whatever its sound input is at that moment."),
            ("key tracking", "How far its rate follows the keyboard, from 0 to 1. At 1, a key an octave higher takes values twice as fast. At 0 the keyboard is ignored, and the frequency sets the rate instead of the pitch."),
            ("retrigger", "When its cycle goes back to the start. With every note, a new note takes a new value immediately. First note does so only for a note played after silence. Free running ignores notes altogether."),
            ("stereo", "When on, each channel draws its own random values. When off, both channels hold the same value."),
        ],
    },
    About {
        name: "MSEG",
        text: "A multi-segment envelope generator that is also an oscillator: a shape you draw as points, as many as you like. Each point has a start, the level its segment begins at, a length in seconds, and a curve that says how the segment gets to the next point's start. Looping, the last point leads back to the first and the shape repeats, which makes a custom LFO. As a oneshot it plays through once and stays on the last point, which makes an envelope with any number of stages. With key tracking on, one second of the drawing becomes one cycle of the note, so a loop whose lengths add up to 1 second plays in tune as a waveform you drew: two square points make a square wave, two linear points a triangle. Split a point to put a new one halfway along its segment, and remove one with Delete.",
        inputs: &[
            ("speed", "How fast the drawing is played, in times: 1 plays the seconds as written, 2 twice as fast, 0.5 at half speed, and 0 stops it where it is. With key tracking on it works as a ratio of the note, so 2 is an octave up and 1.01 a slight detune. A connection that multiplies from 1 upward gives vibrato or a pitch sweep."),
            ("point # start", "The level this point's segment starts from. Sound runs from -1 to 1, and an envelope usually from 0 to 1. The segment before this one ends here. Connect a modulator to move this one point of the shape while the rest stays."),
            ("point # length", "How long this point's segment takes to reach the next point, in seconds of the drawing. With key tracking on, 1 second is one cycle of the note, so 0.5 is half a cycle. A length of 0 makes a jump straight to the next point. Changing a length changes how long the whole loop is, and so its pitch when it is tracking the keyboard."),
            ("point # halfway", "For a curved segment, how far of the way to the next point it has gone at half its time, from 0 to 1. 0.5 is a straight line. Below 0.5 it starts slowly and finishes fast, and above 0.5 it starts fast and eases in."),
        ],
        outputs: &[("audio", "The drawn shape, as sound. Heard directly it is a waveform; connected to a parameter it is an LFO or an envelope. A modulation made from it takes its lowest from the range setting.")],
        settings: &[
            ("points", "How many points the shape has, from 2. A new point is added at the end, starting where the last one does. It cannot be lowered while a point that would be lost is still connected. To put a point in the middle, split the one before it."),
            ("mode", "Loop goes round: after the last point's segment it returns to the first point and repeats. Oneshot plays through once and stays at the last point's start, ignoring the last point's length and curve."),
            ("key tracking", "When on, the speed is multiplied by the frequency of the note in hertz, so one second of the drawing is one cycle of the note and the shape is played as a pitched waveform, one for each voice. When off, the seconds are played as written, for an LFO or an envelope."),
            ("retrigger", "When the shape goes back to its first point. Every note restarts it with each note, as an envelope needs. First note restarts it only for a note played after silence. Free running ignores notes altogether, as a steady LFO does."),
            ("range", "What the levels are taken to run between, which sets where a modulation made from the output puts its minimum. Use -1 to 1 for sound and for an LFO that swings both ways, and 0 to 1 for an envelope, so that a start of 0 leaves the parameter at its minimum."),
            ("edge smoothing", "Whether the jumps and corners where segments meet are smoothed. Smooth corrects each over the sample either side, a jump by polyBLEP and a corner by polyBLAMP, so a drawn wave played in tune does not alias. None draws the shape plain at every sample: right for modulating, as the smoothing pulls the samples beside a jump toward the middle, a value the shape never has. Inserted free, an MSEG has none; inserted as a sound, smooth."),
            ("point # curve", "How this point's segment gets to the next point's start. Linear is a straight line. Square holds this point's level and jumps at the end. Slow start/end eases at both ends and joins its neighbours smoothly. Fast start covers most of the way at once and then eases in. Fast end barely moves and then rushes. Curved bends by its halfway. Steps is a staircase. Formula is a curve you type."),
            ("point # steps", "How many treads the staircase has, from 2 to 64. Each tread lasts the same time, the first at this point's level, with a last jump to the next point."),
            ("point # formula", "The curve as a formula of t, which runs from 0 at the start of the segment to 1 at its end. A result of 0 is this point's level and 1 is the next point's, and it may go outside them. For example t^2 starts slowly, sin(t * pi) rises to the next point's level and comes back, and t + 0.1 * sin(t * tau * 8) is a straight line with a wobble."),
        ],
    },
    About {
        name: "classic FM kit",
        text: "A classic FM synthesizer in one module, in the manner of the DX7: a number of operators, each a sine or one of the TX81Z's waves at a ratio of the note, each feeding its output into the phase of an operator below it or into the kit's output, with feedback from itself or another operator. It makes the bells, electric pianos, basses, brass, and glassy pads that FM is known for, without the 32 fixed algorithms: you choose how many operators there are and what each one feeds. Every operator also has a phase input and an output of its own, so anything the settings do not reach is a connection, and two kits can be joined. Operators run from the highest numbered down to the first in one loop, so a kit costs about as much as that many sine oscillators and is never on a cycle.",
        inputs: &[
            ("pitch", "The pitch, in semitones counted from the note being played, which every operator's ratio multiplies. 12 sounds an octave above the note."),
            ("operator # ratio", "The operator's frequency as a multiple of the pitch, in times: 1 plays the note, 2 an octave above, 0.5 an octave below. Whole numbers give harmonic tones; a little off, such as 1.01, gives a slow beating; far off gives bells and metal. Used unless the operator is fixed."),
            ("operator # frequency", "The operator's frequency in hertz when it is fixed, the same whatever note is played: for a modulator that gives every note the same colour, or a slow one that adds vibrato."),
            ("operator # index", "How much the operator puts out. Where it feeds another operator, this is the modulation index, the peak phase deviation in radians: 0 leaves the operator below as a plain wave, 1 adds a few sidebands, 5 or more is bright and harsh. To think in cycles, divide by 6.28, so an index of 6.28 swings the phase one whole cycle. Where it feeds the output, it is the gain, 1 being full scale. An envelope added here is how an FM sound brightens with its attack and dulls as it fades."),
            ("operator # feedback", "How much of the feedback source's output is fed into this operator's phase, as an index in radians. Feedback from itself turns a sine towards a saw as it rises, and into noise beyond about 1.5. The source's last two samples are averaged first, as the DX7 did, which keeps it civil."),
            ("operator # phase", "Moves the operator's wave along its cycle, in cycles. Anything connected here is phase modulation from outside the kit: another oscillator, or an operator of another kit. One cycle here is 6.28 of index."),
        ],
        outputs: &[
            ("audio", "The kit's sound: every operator that feeds the output, added together."),
            ("operator #", "This operator's output on its own, after its index, whatever it feeds inside the kit: to filter one operator, or to modulate something else with it."),
        ],
        settings: &[
            ("operators", "How many operators the kit has, from 1. A new operator feeds the one below it, so a kit grows as a stack. It cannot be lowered while an operator that would be lost is still connected."),
            ("retrigger", "When every operator's wave goes back to the start of its cycle. Every note restarts them with each note, so every note begins the same way, as the DX7 did. First note restarts them only for a note played after silence. Free running never restarts them."),
            ("operator # fixed", "Whether the operator plays its frequency in hertz, the same whatever note is played, instead of its ratio of the pitch."),
            ("operator # destination", "Where the operator's output goes: into the kit's output, as a carrier you hear, or into the phase of an operator below it, as a modulator that shapes that operator's tone. Several operators may feed the same one. An operator can only feed one below it; to feed two, use a second operator with the same settings, or connect its own output onward."),
            ("operator # feedback from", "Whose output is fed back into this operator's phase, by the feedback amount: itself, or another operator, including one below it, which is how a loop through several operators is made. The signal is a sample late, as feedback must be."),
            ("operator # wave", "The wave the operator reads, the TX81Z's eight. Sine is the pure one. Sine squared keeps its sign and is a little brighter. Half sine and its square are only the first half of the cycle, the rest silent. The double waves run twice as fast over the first half of the cycle and are silent over the second; double bumps turn both halves of that up. The others are brighter and more hollow than the sine, and give the TX81Z its edge."),
        ],
    },
    About {
        name: "instrument kit",
        text: "An instrument in one module: an exciter acting on a part for each note, and a soundboard every note shares. The exciter is a hammer of felt or a round one, a pluck, a bow, a reed, or a jet of air; the part is strings, a bar, a tine, a drum skin, a plate, a string of modes, a closed tube of modes, or a bore blown as a tube is; every part can have dampers. It starts as a piano, a marimba, a clarinet, a flute, a pan flute, or a bowed string, which the preset setting chooses, every number with it, and any exciter will act on any part, which is how instruments that could not exist are made. Everything that changes over the keyboard is a pair of numbers, one for the bass end and one for the treble, A0 and C8, and a key between takes the line between them; so the bass can have heavy, dull strings that ring for seconds and the treble light, bright ones that stop. The strings are read in turn and run together, the hammer feels the string it strikes, and the soundboard is run once for the whole instrument, not once a note, so a chord costs little more than a note. You can use it for pianos, harpsichords, harps, dulcimers, and instruments that could not exist; other exciters and parts are to come as choices of the same settings.",
        inputs: &[
            ("pitch", PITCH),
            ("bass hardness", "How hard the hammer is at the bass end of the keyboard, in hertz, as the mallet's hardness: the blow is in touch for one over this, and what it strikes is driven fully up to about half of it. 150 is a soft bass hammer."),
            ("treble hardness", "How hard the hammer is at the treble end, in hertz. 9000 is a hard treble hammer; a key between the ends takes the geometric line between the two."),
            ("dynamics", "How much softer the softest note is than the hardest, in decibels. A hammer or a pluck strikes that much more gently; a breath or a bow, which does not strike, is that much quieter, and the hardest notes are blown a little harder, which brightens them. At 0 every note is alike in loudness."),
            ("stiffening", "How much less hard the hammer is for the softest note than for the hardest, in octaves, as felt is harder the further it is pressed in. This is what makes loud notes brighter."),
            ("noise", "How much of the blow is noise, from 0 to 1: the rasp of the felt."),
            ("bass give", "How far the string moves the felt at the bass end, 0 for a string that does not move and 1 as the string is. Used with the felt hammer."),
            ("treble give", "How far the string moves the felt at the treble end; a piano's light treble strings give more, which chops the blow into bumps and brightens it. Used with the felt hammer."),
            ("bounce time", "How long after the blow the hammer falls back onto the string, in seconds, for the hardest note; at 0 it does not bounce."),
            ("bounciness", "What each bounce keeps of the one before, from 0 to 0.95. Used with a bounce time above 0."),
            ("pressure", "How hard the reed or the jet is blown, as a share of what shuts the reed: a reed speaks from about 0.5 and chokes above 1, and a jet likewise. Used with the reed and the jet."),
            ("jet", "How long the jet of air takes to cross from the mouth to the edge, as a share of the note's period at a pressure of 0.7, shorter as the breath is harder, so that blowing harder sharpens the note a little, as a flute's does. At a half the bore is the note's own length and its harmonics ring truest; the kit lengthens the bore for a shorter travel so that the note stays in tune, and its harmonics then sit a little off the bore's, which softens them. Much below 0.35 the flute jumps the octave. Used with the jet."),
            ("jet offset", "How far from the edge the jet rests, from 0 to 1. On the edge, at 0, the jet spends as long on one side as on the other and gives the odd harmonics alone, hollow, as a pan flute or a square wave; off it, the even harmonics come in, as a concert flute's. 0.1 for the pan flute, 0.2 for the flute; much further and the jet stays on one side and the note thins and stops. Used with the jet."),
            ("jet cutoff", "How far up the jet follows the bore, in multiples of the note: the jet is slow to bend, and above this it bends less and less, 6 dB for each octave. At 1 it follows the note itself and little above, which leaves the bore's own harmonics to ring, the even ones among them, and rounds the tone; far up, at 16, it follows every harmonic, which keeps the even ones down and the tone hollow and bright. 1 for the flute, 16 for the pan flute. Used with the jet."),
            ("velocity", "How fast the bow moves, where the part's own motion at full scale is 1: the faster, the louder. On strings a faster bow wants more force with it: 0.2 at a force of 0.9 sings and settles soonest, and 0.15 at a half sings more gently; too fast for its force and the string whistles on a harmonic. Used with the bow."),
            ("force", "How hard the bow presses, from 0 to 1: harder, the string sticks longer and the tone is rougher. Too light for the bow's speed whistles on a harmonic, and too heavy for a string whose top rings long squeals. Used with the bow."),
            ("detune", "How far the outermost strings of a note are from its pitch, in semitones, either side: a piano's three strings a few cents apart beat slowly against one another. Used with more than one string."),
            ("bass stiffness", "The strings' inharmonicity at the bass end, B: a stiff string's partials are sharp of whole multiples, partial n at n times the square root of (1 + B n squared) over (1 + B). 0.0001 is a piano's bass."),
            ("treble stiffness", "The strings' inharmonicity at the treble end. 0.01 is a piano's top, whose short thick strings are the stiffest."),
            ("bass decay", "How long a string at the bass end rings before it is 60 dB down with the key held, in seconds. 12 is a piano's bass."),
            ("treble decay", "How long a string at the treble end rings, in seconds. A piano's top notes last about a second."),
            ("bass top decay", "How long the partials at 4 kHz last at the bass end, in seconds, which is never longer than the decay: the string's brightness dies before its body."),
            ("treble top decay", "How long the partials at 4 kHz last at the treble end, in seconds."),
            ("bass prompt decay", "How long the strings of a note take to fall 60 dB while they move together, at the bass end, in seconds: struck alike, a piano's two or three strings push the bridge together and lose their sound to it quickly, and as they drift apart they push against one another and ring on for the decay. So a note falls fast at first and slowly after. At or above the decay there is no such part. Used with more than one string."),
            ("treble prompt decay", "The same at the treble end."),
            ("bass strike point", "Where along the part the hammer strikes at the bass end, from 0 to 1: a mode or partial is driven by how far it moves there, so one with a still point there is not heard. For the strings, 0 is nowhere, the string as it is; a piano is struck about an eighth of the way along. A bow on strings is at this point, from the bridge, an eighth where none is given: nearer the bridge is brighter and wants more force."),
            ("treble strike point", "Where along the part the hammer strikes at the treble end, from 0 to 1. A piano's treble is struck nearer the end than its bass."),
            ("bass pickup point", "Where along the part it is heard at the bass end, from 0 to 1, for a part of modes: a mode is heard by how far it moves there. The strings are heard everywhere, and a bore at its bell."),
            ("treble pickup point", "Where along the part it is heard at the treble end, from 0 to 1, for a part of modes."),
            ("bass bell", "The bore's bell at the bass end: the frequency in hertz below which the bell reflects the wave back up the bore and above which it lets it out as sound. 1500 is a clarinet's, 3000 a flute's; higher is brighter and shorter. Used with the bore."),
            ("treble bell", "The bore's bell at the treble end, in hertz. Used with the bore."),
            ("bass level", "How loud the part is at the bass end, in decibels. For the strings it is on top of what evens the keys: the kit brings every note to about the same loudness by itself, and this tilts that; a part of modes has this alone."),
            ("treble level", "How loud the part is at the treble end, in decibels."),
            ("knock", "How loud the knock of the hammer and the key is at each note, in decibels beside the note: a low thud and a breath of noise as the key reaches its bed, softer for a softer note. At -60 there is none. The piano has it at -18, and every other preset at -60. Used with a hammer or a pluck."),
            ("damper noise", "How loud the damper's fall is as a key is let go, in decibels: the felt coming back onto the strings, a soft low thump. At -60 there is none. Used where keys have dampers."),
            ("tube level", "How loud each note's tube is beside its part, in decibels. At 0 the tube, once it has rung up, is as loud at the note's pitch as the part that rings it, which about doubles the note's first harmonic. Used with tubes."),
            ("tube decay", "How long a tube rings before it is 60 dB down, in seconds, which is also how slowly it rings up: a quarter of a second blooms just after the stroke. Used with tubes."),
            ("bass damped decay", "How long a string at the bass end rings once its damper comes down, in seconds, which is never longer than the decay. The damper comes down when the key is let go and the pedal is up."),
            ("treble damped decay", "How long a string at the treble end rings once its damper comes down, in seconds."),
            ("width", "How far the keys are spread left and right, from 0 to 1: the bass end of the keyboard to the left and the treble to the right, the middle in the middle, as a piano is heard from the keyboard. 0 is mono."),
            ("spacing", "How late a note's far side arrives at either end of the keyboard, in seconds, up to 0.002: as a pair of microphones spaced over the bridge hears it, the bass late on the right and the treble on the left, a key in the middle not at all. Time beside the width's level, which the ear places a note by far more readily. 0 is no lateness. Through the board alone it is nothing, as the board hears the note before it is placed."),
            ("soundboard frequency", "The soundboard's lowest mode, in hertz. A piano's board resonates from about 80 Hz up."),
            ("soundboard decay", "How long the soundboard rings before it is 60 dB down, in seconds; short, as a board is heavy and damped."),
            ("soundboard top decay", "How long the soundboard's modes at 4 kHz last, in seconds, never longer than its decay."),
            ("soundboard strike point", "Where along the soundboard the strings drive it, from 0 to 1, as the resonator's strike point: a mode is driven by how far it moves there."),
            ("soundboard pickup point", "Where along the soundboard it is heard, from 0 to 1: a mode is heard by how far it moves there."),
            ("soundboard level", "How loud the soundboard is beside the strings, in decibels. At 0 it is as loud as they are; a piano is heard through its board alone, but the strings' own sound carries the attack, so the board sits under them."),
            ("soundboard strings level", "How loud the part itself is in the audio output beside the soundboard, in decibels: 0 as it comes, and at -60 not heard at all, so that the instrument is heard through its soundboard alone, as a real one is. The bowed string starts so, its soundboard a body that takes the edge off the bowed string's sawtooth. The strings output is the part alone whatever this says. Used with a soundboard."),
            ("sympathetic level", "How loud the sympathetic strings are beside the strings that ring them, in decibels. At 0, with the pedal down, they are about as loud as the notes themselves, a full halo; -6 is a lighter one, and -20 hardly there. With the pedal up only the strings above the dampers and those of keys held are free, and they are some 15 dB quieter than with it down. Used with sympathetic strings."),
            ("soundboard width", "How far apart the board's two sides hear its higher modes, from 0 to 1: at 1 the sides are alike below 150 Hz and apart above 1.5 kHz, as two ears hear a large board; at 0 the board is the same on both sides. Used with a board."),
            ("soundboard coincidence", "The board's coincidence frequency, in hertz, 200 to 8000: a board radiates more readily the nearer its bending waves come to the speed of sound, which they reach here, about 1.5 kHz for a spruce board, so its sound is level up to it and falls 6 dB an octave beyond. Used with a board."),
        ],
        outputs: &[
            ("audio", "The instrument: the strings and the soundboard together, every note summed."),
            ("strings", "The strings alone, every note summed, without the soundboard: for a board of your own, or none."),
            ("voice", "Each note's strings on their own, for every voice: for a filter or an EQ that follows the key, applied to each note before the voice sum adds them. Summed over the voices it is the strings output. Into the voice sum, it is added for each voice."),
            ("body", "The soundboard and the sympathetic strings alone, every note summed, without the strings: beside the voice output, what makes the rest of the instrument."),
        ],
        settings: &[
            ("preset", "What the kit starts as, every setting and every number with it: a piano, felt hammers on strings under a soundboard; a marimba, yarn mallets on bars; a clarinet, a reed on a bore closed at the mouth; a flute, a jet across a bore open there, as a concert flute; a pan flute, the same jet nearer its edge, hollow as a square wave; or a bowed string. Choosing one starts afresh; then change what you like."),
            ("exciter", "What acts on the part. The felt hammer is a mass on a hardening spring that feels the part it strikes, as a piano's is; the round hammer is a smooth pulse that does not, a stick or a yarn mallet; the pluck is a pulse that falls away from its first sample, bright as a plectrum. The bow moves at its velocity and presses with its force while the key is held, sticking and slipping on the part; the reed and the jet blow at the pressure while the key is held, the reed shutting against what comes back and the jet switching sides across its edge, so that a bore blown harder overblows of itself."),
            ("part", "What the exciter acts on for each note: strings, one to three lines with the strike point's comb and a damper, as a piano's; a part of modes as the resonator has them, a bar free at both ends as a marimba's, a tine held at one end as an electric piano's, a membrane, a plate, a string of modes made sharp by its stiffness, or a tube closed at one end; or a bore, a tube as a waveguide, which what blows it hears back from and whose bell is heard."),
            ("mouth", "Whether the bore is closed at the mouth, as a reed closes it, so that it plays the odd harmonics an octave below its length as a clarinet does, or open, as a flute's is. Used with the bore."),
            ("part modes", "How many modes a part of modes has, from 1. 24 is plenty for a bar."),
            ("part aspect", "A plate's length over its width, from 1 to 16, for a part that is a plate."),
            ("strings", "The most strings a note has, from 1 to 3, where the part is strings. A piano has three in its treble; a harpsichord or a harp has one."),
            ("two strings from", "The key from which a note has two strings, where the most allows. A piano's lowest notes have one string each, then two, then three."),
            ("three strings from", "The key from which a note has three strings, where the most allows."),
            ("dampers to", "The highest key with a damper. Strings above it ring until they die away whatever the key does, as a piano's top two octaves do."),
            ("body", "What every note is heard through: a plate, as a soundboard; none, the strings as they are; or a board, a piano's board as hundreds of modes heard on two sides, alike in the bass and apart in the treble, meant to be heard alone with the strings level at -60."),
            ("soundboard modes", "How many modes the soundboard has, from 1. More is a fuller board at more cost; 48 is plenty for a piano."),
            ("soundboard aspect", "The soundboard's length over its width, from 1, a square, to 16. It sets where the plate's modes fall."),
            ("tubes", "Whether each note has a tube under it tuned to the note, as a marimba's bars have: the tube takes up the note's first harmonic and gives it back fuller and a little later. No preset has them on."),
            ("sympathetic", "Whether every key's string rings in sympathy with what is played, as a piano's do: a string is free to ring while its key is held, while the pedal is down, or above the dampers' reach, and damped otherwise. Each string is a few modes tuned as the key's own string is, from the part's pairs as they rest; it costs about a fiftieth of a core with the pedal down."),
            ("sympathetic modes", "How many modes each sympathetic string has, from 1 to 64. 8 is plenty for the halo; more is brighter and dearer."),
        ],
    },
];
