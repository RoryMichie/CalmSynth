//! What every kind of module is, and every input, output, and setting of it, in the words the
//! player reads on Alt+Space, a box read line by line. A kind's text is written for someone who has
//! just met the module: it opens with what the module does, in the words to search for, then says
//! what only it has, how it differs from its neighbours, and when to pick another, in paragraphs
//! split by a blank line. Its parameters are left to their own descriptions, and a use is given
//! only where it is this module's own (Rory, 5 November 2026: Rory's examples, the kits' and basic
//! waves', set the voice; every text was checked against its module's source).
//!
//! A part's name may hold `#`, which stands for any whole number: "band # up to" describes "band
//! 1 up to" and "band 7 up to" alike, and "octave # fifth" "octave -2 fifth".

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Input,
    Output,
    Setting,
}

/// The kind the engine calls `name`, described; nothing for a kind not yet written here. Airwindows'
/// effects, the ports and the library's, are described where they are listed
/// (engine/src/modules/airwindows/).
pub fn of(name: &str) -> Option<&'static About> {
    ABOUT
        .iter()
        .find(|about| about.name == name)
        .or_else(|| crate::modules::airwindows::about(name))
        .or_else(|| crate::modules::airwindows::library::about(name))
}

/// What one part of a module of the kind `name` is, or nothing where it is not written.
/// [`TEMPO_SYNC`](crate::TEMPO_SYNC), which every module with a time offers, is described once
/// for all of them.
pub fn part(name: &str, which: Part, part: &str) -> Option<&'static str> {
    if which == Part::Setting && part == crate::TEMPO_SYNC && name == "time multiplier" {
        return Some(
            "On, every module it applies to follows the host's tempo as well, as if its own tempo sync were on: at 120 beats a minute nothing changes, and the multiplier is then of the tempo's pace.",
        );
    }
    if which == Part::Setting && part == crate::TEMPO_SYNC {
        return Some(TEMPO_SYNC_ABOUT);
    }
    if which == Part::Setting && part == crate::AUTOSTACK {
        return Some(AUTOSTACK_ABOUT);
    }
    if which == Part::Input
        && let Some(about) = minimixer(part)
    {
        return Some(about);
    }
    // Every additive module that works on some partials chooses them the same way.
    if crate::kinds::by_name(name).is_some_and(|kind| kind.function() == "additive")
        && let Some((_, about)) = CHOOSING.iter().find(|(n, _)| *n == part)
        && of(name).is_none_or(|own| !own.inputs.iter().chain(own.settings).any(|(own, _)| *own == part))
    {
        return Some(about);
    }
    // The code module's ports are its variables, named by the player.
    if name == "DSP code" && which == Part::Input && part == crate::modules::CodeModule::INSPECTOR_RESET {
        return Some(
            "Hidden: the inspector sets it to forget a watched variable's statistics, its rest set anew each time.",
        );
    }
    if name == "DSP code" && which != Part::Setting {
        return Some(match which {
            Part::Input => CODE_INPUT,
            _ => CODE_OUTPUT,
        });
    }
    let about = of(name)?;
    let parts = match which {
        Part::Input => about.inputs,
        Part::Output => about.outputs,
        Part::Setting => about.settings,
    };
    parts.iter().find(|(pattern, _)| matches(pattern, part)).map(|(_, text)| *text)
}

/// Whether `name` is `pattern`, where each `#` in the pattern stands for any whole number.
pub fn matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('#') {
        None => pattern == name,
        Some((before, after)) => {
            let Some(rest) = name.strip_prefix(before) else {
                return false;
            };
            let rest = rest.strip_prefix('-').unwrap_or(rest);
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            digits > 0 && matches(after, &rest[digits..])
        }
    }
}

const QUANTIZE: &str = "What the pitch spread moves grains to, counted up from each grain's own pitch. Off, anywhere within the spread. Otherwise only to the pitches allowed within it, each as likely as the others: every semitone, the octaves, the octaves and fifths, one of the seven modes, a pentatonic, or harmonic or melodic minor. Custom is a scale of your own, the semitones of each octave from four down to four up ticked one by one; it begins as the choice it was chosen from, and Copy octave to all copies the octave the cursor is in to the others. Only the octaves the pitch spread reaches are shown. The pitch input is never quantized, so it can still be vibrato or a tuning.";
const SEMITONE: &str = "In a custom scale, whether grains may be moved to this semitone of this octave: octave 0 is the grain's own, 1 the one above, -1 the one below.";

const CODE_INPUT: &str = "One of the code's variables, declared an input: what is connected here is what the code reads by its name, taken as it is.";
const CODE_OUTPUT: &str = "One of the code's variables, declared an output: what the code gives it at each sample, from -1 to 1 for sound, though nothing holds it there.";

/// The minimixer's inputs (engine/src/minimixer.rs), which every module that makes or works on
/// sound has, described once for all of them.
fn minimixer(part: &str) -> Option<&'static str> {
    Some(match part.strip_prefix("minimixer ")? {
        "input amplitude" => {
            "How much of the sound goes into the module, as a plain multiplier: 1 is as it comes, 0 is nothing. Part of the minimixer, which every module that makes or works on sound has, so you need no gain before it. Into a distortion or a saturating filter, this is how hard it is driven."
        }
        "input dB" => {
            "How loud the sound going into the module is, in dB, on top of the input amplitude. 0 leaves it as it comes. Into a distortion or a saturating filter, this is the drive; with auto gain on, the module comes out as loud as the sound before it, however hard it is driven."
        }
        "input pan" => {
            "Moves the sound going into the module to the left or the right, by turning the other side down, as the pan module does. 0 leaves both sides as they are. Useful for placing a sound inside a stereo reverb or delay."
        }
        "dry amplitude" => {
            "How much of the sound coming in is heard past the module, mixed with what the module makes, as a plain multiplier. It starts at 0, no dry. The dry is the sound before the input's gain, so driving the module harder does not make the dry louder, and it is delayed to line up with a module that is late, so the two never comb."
        }
        "dry dB" => {
            "How loud the dry is, in dB, on top of the dry amplitude. The dry amplitude must be above 0 for any dry to be heard."
        }
        "wet amplitude" => {
            "How much of what the module makes is heard, as a plain multiplier: 1 is all of it, 0 is none, leaving the dry alone."
        }
        "wet dB" => "How loud what the module makes is, in dB, on top of the wet amplitude.",
        "auto gain" => {
            "Whether what the module makes is kept as loud as the sound coming into it, before the input's gain, so that drive, resonance, or a different shape change the tone but not the level: off, measured, or static. Off by default. Measured listens as a loudness meter does, over the last 50 milliseconds, and turns the sound up or down by at most 24 dB; it takes the edge off the dynamics a distortion adds. Static does not listen: it undoes the input's gain, and on the distortion, the shaper table, the pickup, and the bit crusher, it works out from the curve how loud a sine at half of full scale comes out at the drive, and makes up the difference, so the drive changes the tone and the dynamics stay."
        }
        "output amplitude" => {
            "How much of the module's sound, dry and wet together, goes on to whatever it is connected to, as a plain multiplier: 1 is as it is, 0 is silence. An envelope connected here shapes the module's sound, as it would through a gain after it."
        }
        "output dB" => "How loud the module's sound is, in dB, on top of the output amplitude. 0 leaves it as it is.",
        "output pan" => {
            "Moves the module's sound to the left or the right, by turning the other side down, as the pan module does. 0 leaves both sides as they are."
        }
        _ => return None,
    })
}

/// What Twist's four controls do in each of its engines, in the engine's order: harmonics,
/// timbre, morph, and aux mix, each said where the controller calls it by its engine's label
/// (Rory, 6 November 2026; the meanings from dsp/src/plaits/engines).
macro_rules! aux {
    ($what:literal) => {
        concat!($what, " With aux mode on mix, how much of the sound is AUX rather than the main output: 0 all main and 1 all AUX. With aux mode on pan, the two are panned apart: at 0 AUX is on the left and the main output on the right, at 1 the other way round, at a half both in the middle.")
    };
}
pub const TWIST: [[&str; 4]; 16] = [
    [
        "How far the saw is detuned from the square: none at the middle, then a fifth, an octave, an octave and a fifth, and two octaves, up above the middle and down below it, gliding between.",
        "The square: silent at 0, a thin pulse, a full square at the middle, then hard synced ever higher towards 1.",
        "The saw: a triangle at 0, a saw by the middle, then a notch widening in it towards 1, until it is nearly gone.",
        aux!(
            "AUX here is a hard-synced wave, set against the main sound, its sync by square shape and its shape by saw shape."
        ),
    ],
    [
        "Which curve the waveshaper has, blending across five of them from 0 to 1, each bending the wave into a different set of harmonics.",
        "How hard the wavefolder folds: at 0 not at all, rising to dense, metallic folding at 1.",
        "How lopsided the wave is before it is shaped: a symmetrical triangle at 0, leaning further towards a ramp as it rises, which adds even harmonics.",
        aux!("AUX here is a sine, crossfaded into a second folder as fold rises, smoother and more hollow."),
    ],
    [
        "The ratio of the modulator's frequency to the carrier's, from an octave below upwards. It holds still on the ratios that sound in tune, with slightly detuned ones beside some of them, and glides between, where the inharmonic, bell-like ratios are.",
        "How deep the modulation is: at 0 a pure sine, brighter and brighter towards 1.",
        "Feedback from the sound back into the modulator: none at the middle; below it, the modulator's frequency is bent, chaotic and noisy; above it, its phase, rough and buzzy.",
        aux!("AUX here is a sub-oscillator an octave below, modulated by the carrier."),
    ],
    [
        "The ratio of the second formant to the first, from two octaves below to two octaves above; below the middle, the wave under the formants bleeds through too. For AUX, it chooses the filter type.",
        "Where the formants are, from low and dark at 0 to high and bright at 1, the main sound's vowel.",
        "The width and shape of the formants, which changes how vocal or how buzzy they sound.",
        aux!(
            "AUX here is a phase-distortion formant, like a resonant filter swept over a wave, its filter type set by ratio and its frequency by formant."
        ),
    ],
    [
        "How many bumps the spectrum has besides its peak, from one smooth peak at 0 to a comb of bumps at 1.",
        "Which harmonic is loudest, the peak's place: low and dark at 0, up to the 24th, bright and glassy, at 1.",
        "How narrow the peak is, from wide and flat, many harmonics together, at 0, to a sharp peak on a few at 1.",
        aux!("AUX here is the eight harmonics of a drawbar organ, levelled by the same peak."),
    ],
    [
        "Which bank of waves plays, gliding from bank to bank; the further past the middle, the more the waves snap from one to the next rather than glide.",
        "Where across the bank's grid of waves it is, one way.",
        "Where across the bank's grid of waves it is, the other way.",
        aux!("AUX here is the same wave at 5 bits, lo-fi and gritty."),
    ],
    [
        "Which chord: from 0, the octave, the fifth, sus4, minor, minor 7th, minor 9th, minor 11th, 6/9, major 9th, major 7th and major at 1.",
        "Its inversion: as it rises, the notes of the chord climb one by one an octave up, across five voices.",
        "What plays it: up to the middle, string-machine waves of different octaves blended, organ-like; past it, a sweep through a small wavetable.",
        aux!("AUX here is the chord's root alone."),
    ],
    [
        "What speaks: up to about a sixth, simple formant vowels; to a third, the SAM speech synthesiser; then LPC vowels and consonants; then five banks of words from Texas Instruments' speaking toys.",
        "The species: the formants moved from deep, like a giant, at 0, to high, like a chipmunk, at 1, without moving the pitch.",
        "Which vowel, phoneme or word, or with the LPG off, how far through the word it is, so that moving it scrubs through the speech.",
        aux!("AUX here is the bare voice before its formants, or SAM's."),
    ],
    [
        "How far each grain's pitch wanders from the note at random, from in unison at 0 to wide clouds at 1.",
        "How dense the grains are, from a few sparse blips at 0 to a constant swarm at 1.",
        "How long each grain is, from short clicks at 0 to long grains that overlap into a smooth, drifting supersaw at 1.",
        aux!("AUX here is the same swarm made of sines."),
    ],
    [
        "The filter's type, from a low pass at 0 through a band pass at the middle to a high pass at 1. For AUX, how far apart its two band passes are.",
        "How fast the noise is clocked, from a slow, stepped rumble at 0 to a fine white hiss at 1.",
        "The filter's resonance, from none at 0 to a whistling ring at the note's pitch at 1.",
        aux!("AUX here is two band passes, set apart by type."),
    ],
    [
        "How far each click's band pass is tuned from the note at random, from all at the note at 0 to scattered over up to four octaves at 1.",
        "How dense the clicks are, from sparse ticks at 0 to a dense crackle at 1.",
        "How the clicks ring: below the middle, smeared through a diffuser into a reverberant haze, the more the lower; above it, through ever more resonant band passes, pitched and ringing.",
        aux!("AUX here is the raw clicks."),
    ],
    [
        "How inharmonic the string is, from a plucked string at 0 to stiff, metallic and bell-like at 1.",
        "How bright the strike is, and with the LPG off, how dense the dust that excites the string.",
        "How long it rings, from a short damped pluck at 0 to a long ring at 1.",
        aux!("AUX here is what strikes the string, alone."),
    ],
    [
        "What the body is made of, from soft and wooden at 0 to glassy and metallic at 1, its modes ever less in tune with each other.",
        "How bright the strike is, and with the LPG off, how dense the dust that excites the body.",
        "How long it rings, from a dull knock at 0 to a long, ringing bell at 1.",
        aux!("AUX here is what strikes the body, alone."),
    ],
    [
        "The attack: up to a quarter, more pitch sweep for punch; to the middle, the drum also bends its own pitch; above it, overdrive.",
        "How bright the drum is, the tone of its resonator.",
        "How long it rings, from a short thump at 0 to a long boom at 1.",
        aux!("AUX here is a second, more synthetic kick, in the manner of the 909's."),
    ],
    [
        "How much of the snare is the drum's tone and how much its snappy noise, tone at 0 and noise at 1.",
        "The balance between the drum's modes, the tone of its body.",
        "How long it rings, from short at 0 to long at 1.",
        aux!("AUX here is a second, more synthetic snare, in the manner of the 909's."),
    ],
    [
        "How much of the hat is the square waves' metal and how much noise, metal at 0 and noise at 1.",
        "Where the hat's high pass cuts, from full at 0 to thin and sizzling at 1.",
        "How long it rings, from a closed hat at 0 to an open one at 1.",
        aux!("AUX here is a cleaner hat whose metal is three ring-modulated pairs of squares."),
    ],
];

/// The parts every additive module that works on some partials has for choosing them
/// (engine/src/modules/additive/choose.rs).
const CHOOSING: &[(&str, &str)] = &[
    (
        "choose",
        "Which partials the module works on: all of them, the ones whose numbers you list, or the ones between two frequencies. A frequency range has soft edges, and a partial that is only partly chosen is only partly changed.",
    ),
    (
        "numbers",
        "The partials to work on, by number. Write numbers and ranges separated by commas, such as 1, 3, 5-9. You can also use the words odd, even, primes, and all, or every 3 (partials 1, 4, 7, and so on) and every 3 from 2 (partials 2, 5, 8, and so on). Partial 1 is the fundamental. A partial keeps its number even when its frequency moves.",
    ),
    ("invert", "When on, the module works on every partial except the chosen ones."),
    ("from", "The lowest frequency to work on, in Hz. This is the middle of the soft edge."),
    ("to", "The highest frequency to work on, in Hz. This is the middle of the soft edge."),
    (
        "edge",
        "How wide each soft edge is, in octaves. A partial gliding across an edge fades in or out over this width. 0 makes a hard edge.",
    ),
];

/// The skip unheard setting, which the stack, the intervals, and FM share.
const SKIP_UNHEARD: &str = "On by default. A partial none of whose copies could be heard, because they would be at or above half the sample rate, takes no slots, which leaves them for partials that can be heard. It matters when the list isn't in rising order, such as after a merge, a ratio formula that falls, or resynthesis. Turn it off when something later in the chain lowers frequencies again.";

const AUTOSTACK_ABOUT: &str = "How many of this module are played in a row, each working on the sound of the one before. At 1 it is the module alone. Every one of them has the same settings and hears the same inputs and modulations, so eight all-pass filters or four of a filter are still one module to set. The module's minimixer and its bypass are around the whole row, and the row is as late as all of them together. Changing the number starts the module from silence.";
const TEMPO_SYNC_ABOUT: &str = "Whether the module follows the host's tempo. On, rates in hertz speed up and times in seconds shorten in proportion to the tempo over 120 beats a minute: at 120 nothing changes, a second is a half note, and 1 Hz is one cycle every two beats. The numbers read the same either way. A pitch that follows the keyboard stays in tune, and a delay's longest time stays as set, so a slow tempo can still reach it.";
const PITCH: &str = "The pitch, in semitones from the note being played: 12 is an octave up. Connect an LFO that adds for vibrato, or an oscillator for exponential FM.";
const PHASE: &str = "Shifts the wave along its cycle, in cycles: 0.5 is half a cycle. Connect another oscillator here for phase modulation, the technique behind nearly everything sold as FM.";
const FREQUENCY: &str = "The frequency in hertz, played when key tracking is 0, which is how the oscillator becomes an LFO. Below 0 the wave runs backwards.";
const KEY_TRACKING: &str = "How far the pitch follows the keyboard, from 0 to 1. At 1 each key plays its own note. At 0 the keyboard is ignored and the frequency plays instead. In between, an octave on the keyboard moves the pitch by less than an octave.";
const SPREAD_MODE: &str = "How the unison copies are placed across the stereo field. Sides puts every copy fully left or right, the middle copy in both, so the sound is wide at the edges; the spread narrows the two sides together. Spaced places the copies evenly from left to right, the most detuned outermost, so the middle fills too; the spread draws them all towards the centre. With three copies or fewer the two sound the same.";
const RETRIGGER: &str = "When the wave goes back to the start of its cycle. Every note restarts it for each note, so every note begins the same way. First note restarts it only for a note played after silence. Free running never restarts it, so each note begins wherever the wave happens to be. Every trigger restarts it each time its trigger input opens, and never for a note.";

const RESTART: &str = "The gate that restarts it when the retrigger is every trigger. Each time it rises past 0.5, it starts again as a note would, at that exact sample. Connect an envelope's end output to restart it as the envelope finishes, or a rhythm to restart it on every step.";

const FILTERED: &str = "The sound to be filtered.";
const FILTERED_OUT: &str = "The filtered sound.";
const CUTOFF: &str = "The cutoff frequency, in hertz. A connection that adds moves it by a fixed number of hertz, so an envelope opens it by a set amount. A connection that multiplies moves it by a musical interval wherever it starts.";
const FILTER_TRACKING: &str = "How far the cutoff follows the note, from 0 to 1. The cutoff you set is where it sits for the A at 440 Hz. At 1 it doubles with every octave up, so the filter keeps the same tone across the keyboard; at 0 it stays put.";
/// A Surge filter's cutoff, a pitch.
const SXT_CUTOFF: &str = "The cutoff, in semitones from the A at 440 Hz, as Surge sets it: 0 is 440 Hz, 12 an octave up, -60 about 14 Hz and 70 about 25 kHz. What is connected adds semitones, so an envelope sweeps it by a musical interval wherever it starts, as Surge's filter envelope does.";
/// A Surge filter's key tracking.
const SXT_TRACKING: &str = "How far the cutoff follows the note, from -1 to 1, Surge's keytrack: the cutoff you set is where it sits for the A at 440 Hz, and at 1 it rises an octave with every octave up. 0 to begin with.";
const RESONANCE: &str = "How strongly the filter rings at its cutoff, from 0 to 1. Low is smooth; high sings and whistles, ringing on after the sound that set it off.";
const MIX: &str = "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect.";
const PROCESSED: &str = "The sound to be processed.";
const PROCESSED_OUT: &str = "The processed sound.";
// Surge XT's EQ and tone effects.
const SXT_EQ_GAIN: &str = "How much the band lifts or cuts, in dB, at its frequency: 0 leaves the sound flat.";
const SXT_EQ_FREQUENCY: &str = "Where the band is centred, in hertz.";
const SXT_EQ_BANDWIDTH: &str = "How wide the band is, in octaves, from 0 to 5: at its edges it lifts or cuts by half its gain in dB. Narrow is a sharp, resonant peak; wide a gentle tilt.";
const SXT_EQ_SWITCH: &str =
    "Whether the band is on. Off, it passes the sound untouched, as Surge's deactivated band does.";
const SXT_GRAPHIC_BAND: &str = "How much this band lifts or cuts, in dB, from -24 to 24: 0 leaves it flat.";
const LOWEST_NOTE: &str = "The lowest frequency it can play, in hertz. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything ringing.";

const LONGEST: &str = "The longest time it can hold, in seconds. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything it holds.";
const SWEEP_RATE: &str = "How fast the sweep swings back and forth, in hertz: full swings each second.";

const TRIGGER: &str = "The gate it listens to. It opens when the signal rises to 0.5 and closes when it falls below 0.45, so a signal hovering at the line doesn't flutter.";
const GATE_A: &str = "The first gate, open at 0.5 and above.";
const GATE_B: &str = "The second gate, open at 0.5 and above.";

static ABOUT: &[About] = &[
    About {
        name: "envelope",
        text: "It's an ADSR envelope: it rises over its attack, falls to its sustain level, holds there while the key is down, and dies away when the key is released. One-shot, it plays straight through whatever the key does, as a drum or a pluck wants; looping, it attacks again for as long as the key is held. Its end output fires at the moment the release finishes, to set off another envelope after it.\n\nThe decay and release can be timed, reaching their level in exactly the time you set, or exponential, falling like a real sound dies away. An exponential time is how long it takes to fall 60 dB, as every time in CalmSynth is, so an exponential release of 0.3 seconds sounds over in far less.",
        inputs: &[
            (
                "gate",
                "Opens and closes the envelope along with the key. With nothing connected it follows the key alone. Connect a gate, such as a square LFO, and the envelope is open only while the key is held and the gate is open, so rhythms play during the note and stop when it is released.",
            ),
            (
                "attack",
                "How long it takes to rise from nothing to full, in seconds. Opened again partway, it carries on from where it is.",
            ),
            (
                "decay",
                "How long it takes to fall from full to the sustain level, in seconds. An exponential decay counts its time as 60 dB of the way there.",
            ),
            ("sustain", "The level it holds while the key is down, from 0 to 1."),
            (
                "release",
                "How long it takes to die away after the key is released, in seconds. A timed release reaches silence exactly, and the voice can end there; an exponential one counts its time as a fall of 60 dB.",
            ),
            (
                "attack halfway",
                "The attack's curve, as its level halfway through, from 0 to 1. 0.5 is a straight line; nearer 1 it rises quickly and eases in; nearer 0 it starts slowly and rises late. Read when the attack begins.",
            ),
            (
                "decay halfway",
                "The decay's curve, as how much of the fall is left halfway through, from 0 to 1. 0.5 is a straight line; nearer 1 it holds high and falls late; nearer 0 it falls early and eases off. Read when the decay begins.",
            ),
            (
                "release halfway",
                "The release's curve, as its level halfway through, from 0 to 1 of where it began. 0.5 is a straight line; nearer 1 it holds and falls away at the end, as a sample left to play out wants; nearer 0 it falls early and trails off. Read when the release begins.",
            ),
            (
                "hold",
                "How long the level stays at full after the attack before the decay begins, in seconds. At 0 it goes straight to the decay; a few milliseconds adds punch.",
            ),
        ],
        outputs: &[
            ("level", "The envelope's level, from 0 to 1."),
            (
                "end",
                "A gate that is 1 for the single sample at which the release comes to rest. Connect it to another envelope's gate to play envelopes one after another.",
            ),
        ],
        settings: &[
            (
                "mode",
                "What happens after the decay. Gated holds at the sustain level until the key is released. One-shot plays attack, decay, and release straight through, whatever the key does. Looping goes back to the attack after each decay, for as long as the key is held.",
            ),
            (
                "retrigger",
                "When a new note restarts the envelope. Every note restarts it for each note. First note restarts it only for a note played after silence, so legato notes carry on from where it is.",
            ),
            (
                "retrigger on glide",
                "When on, the envelope starts again whenever the note glides to a new key, as if it were a fresh note.",
            ),
            (
                "decay shape",
                "Timed reaches the sustain level in exactly its time, along the curve decay halfway sets, keeping the time it began with. Exponential falls smoothly towards the sustain level, its time 60 dB of the way, so most of the fall is heard in the first third. Timed from full is timed, but its time is a fall from full to nothing, so a decay to a higher sustain is shorter, as on an analog envelope.",
            ),
            (
                "release shape",
                "Timed reaches silence in exactly its time, along the curve release halfway sets, keeping the time it began with. Exponential dies away smoothly, its time a fall of 60 dB, so it sounds shorter than its time. Timed from full is timed, but its time is a fall from full, so a release from half the level lasts half its time, as on an analog envelope.",
            ),
        ],
    },
    About {
        name: "filter (Surge XT)",
        text: "It is Surge XT's everyday filter family in one module: low pass, high pass and band pass at 12 or 24 dB an octave, notch at 12 or 24, and the allpass, each with Surge's subtypes. The standard subtype is a state variable filter, driven saturates as it is pushed and rings by itself at high resonance, and clean is the plain textbook filter.\n\nThese are one module because in Surge they are one family, made from the same two controls. Surge's other filters, the ladders, the OB-Xd, the warps, the comb and the rest, each have a module of their own beside this one, because their character and their subtypes are their own.\n\nLike the Surge filters here, except the Korg 35 and diode ladder modules, it runs at twice the sample rate and works its cutoff and resonance out every 32 samples, easing between them as Surge does, so it sounds as Surge's does. Its cutoff is a pitch in semitones from the A at 440 Hz, as Surge sets it, so an envelope sweeps it by a musical interval.\n\nIf you want two filters, a waveshaper and feedback wired as a Surge voice wires them, use the filter block instead: it holds this and every other Surge filter in its two slots.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the filter rings at its cutoff, from 0 to 1, Surge's 0 to 100%. For driven low and high passes, past about 0.7 it rings of itself, held by its saturation; for notch and allpass it narrows the notch or the turn of phase.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "type",
                "Which filter: low pass, high pass, or band pass, 12 or 24 dB an octave; notch, 12 or 24; or allpass, which passes every frequency at the same level and only turns their phase, most at the cutoff.",
            ),
            (
                "subtype",
                "Surge's subtype. For the passes:\nStandard: a state variable filter, smooth and quieter as it resonates.\nDriven: saturates as it is pushed, harder at higher cutoffs.\nClean: barely saturates at all.\nDriven (legacy) and clean (legacy), for band pass 12 dB only: band pass 24 dB's response run at 12 dB, as older Surge patches have them.\nFor the notches:\nStandard: the usual notch.\nMild: a narrower notch at the same resonance.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "legacy ladder (Surge XT)",
        text: "It is a Moog-style low pass of four simple stages in a row, the first soft-clipped, fed back from the last for resonance: Surge XT's Legacy Ladder, which Surge has had since it was first open sourced. You can hear it after the first, second, third or fourth stage, for 6 to 24 dB an octave, and the resonance rings at every slope because it is the loop's.\n\nIt is the simpler of Surge's two Moog ladders, warm and round with a slightly gritty resonance from that first stage's clipping. The vintage ladder models the circuit in more detail and saturates in every stage, but only at 24 dB.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the ladder rings at its cutoff, from 0 to 1, Surge's 0 to 100%. As it rises the bass thins, and near the top it rings of itself.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "slope",
                "How steeply it falls above the cutoff: 6, 12, 18, or 24 dB an octave, Surge's subtype. The resonance is the loop's, so it rings at every slope.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "vintage ladder (Surge XT)",
        text: "It models the Moog transistor ladder three ways, as Surge XT's Vintage Ladder does: a 24 dB an octave low pass that saturates in every stage, its resonance singing and taking the bass away as it rises. Gain compensation gives that bass back, as Surge's Compensated subtypes do.\n\nThe three models are different people's maths for the same circuit: type 1 is Miller Puckette's, solving the ladder's equations by the Runge-Kutta method; type 2 is Antti Huovilainen's 2004 model, with a tanh in every stage; type 3 is his improved 2010 model.\n\nIt is the more detailed of Surge's two Moog ladders; the legacy ladder is simpler and also offers gentler slopes.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the ladder rings at its cutoff, from 0 to 1, Surge's 0 to 100%. Types 1 and 3 ring of themselves near the top; type 2 is held just short of it.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "model",
                "Which model, Surge's types: type 1 solves the ladder's equations step by step, four times a sample, soft and round; type 2 is Huovilainen's 2004 model, with a tanh in every stage; type 3 is his 2010 model, brighter and more driven.",
            ),
            (
                "gain compensation",
                "Whether the bass the resonance takes away is given back, by feeding part of the input into the resonance loop, as Surge's Compensated subtypes do.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "comb (Surge XT)",
        text: "It rings at a pitch through a short delay one period of the cutoff long, fed back into itself through a soft clip, giving a sound a metallic, tuned resonance: Surge XT's Comb + and Comb -. Positive feedback rings at the pitch and all its harmonics; negative rings an octave lower at the odd harmonics only, hollow like a clarinet.\n\nSet key tracking to 1 and it rings at the note you play, so you can pitch noise or a pluck into a tuned tone.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The comb's pitch, in semitones from the A at 440 Hz, as Surge sets its cutoff: the delay is one period of it. Its lowest is about 24 Hz at 48 kHz, where the delay line ends. What is connected adds semitones.",
            ),
            (
                "resonance",
                "How much is fed back, from 0 to 1, Surge's 0 to 100%: the higher, the longer and more sharply it rings.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "feedback",
                "Positive, Surge's Comb +, rings at the pitch and its harmonics. Negative, Surge's Comb -, rings an octave lower, at its odd harmonics only, hollow like a clarinet.",
            ),
            (
                "mix",
                "50% wet mixes the comb half and half with the input; 100% wet is the comb alone. Surge's subtypes.",
            ),
            (
                "legacy tuning",
                "Whether it is tuned as Surge before version 1.8 tuned its combs, a little sharp: six samples short of the period. Older Surge patches play this way.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "sample and hold (Surge XT)",
        text: "It takes a sample of the sound at a rate its cutoff sets and holds it until the next: Surge XT's Sample & Hold filter. That makes it a sample-rate reducer, a bitcrusher's other half, but one whose rate is a pitch: with key tracking it follows the note, so the grit stays in tune across the keyboard. Its resonance takes part of what it holds away from each new sample, harsher and more buzzing as it rises.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "How often it takes a sample, in semitones from the A at 440 Hz, as Surge sets its cutoff: 0 is 440 samples a second, 12 is 880. What is connected adds semitones.",
            ),
            (
                "resonance",
                "How much of what it holds is taken away from each new sample, from 0 to 1, Surge's 0 to 100%: higher is harsher and more buzzing.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", SXT_TRACKING)],
    },
    // Surge XT's EQ and tone effects.
    About {
        name: "EQ (Surge XT)",
        text: "It lifts or cuts the sound around three frequencies of your choosing, with three bell-shaped bands one after the other, then a gain and a mix: Surge XT's EQ. Each band can be switched off.\n\nThe mix goes below zero, which takes the EQ away from the dry sound instead of adding it, so a boost becomes a cut. A narrow band with a big boost gives a resonant, nasal colour.",
        inputs: &[
            ("audio", "The sound to be equalised."),
            ("gain 1", SXT_EQ_GAIN),
            ("frequency 1", SXT_EQ_FREQUENCY),
            ("bandwidth 1", SXT_EQ_BANDWIDTH),
            ("gain 2", SXT_EQ_GAIN),
            ("frequency 2", SXT_EQ_FREQUENCY),
            ("bandwidth 2", SXT_EQ_BANDWIDTH),
            ("gain 3", SXT_EQ_GAIN),
            ("frequency 3", SXT_EQ_FREQUENCY),
            ("bandwidth 3", SXT_EQ_BANDWIDTH),
            ("gain", "The level after the bands, in dB: 0 leaves it as it is."),
            (
                "mix",
                "How much of the EQ you hear, from -1 to 1: 1 is only the EQ, 0 only the dry sound. Below 0 the EQ is taken away from the sound, turning a boost into a cut.",
            ),
        ],
        outputs: &[("audio", "The equalised sound.")],
        settings: &[("band 1", SXT_EQ_SWITCH), ("band 2", SXT_EQ_SWITCH), ("band 3", SXT_EQ_SWITCH)],
    },
    About {
        name: "graphic EQ (Surge XT)",
        text: "It lifts or cuts the sound in eleven bands at fixed frequencies from 30 Hz to 16 kHz, each half an octave wide, then sets a gain, as Surge XT's Graphic EQ does. Each band can be switched off.\n\nIt works like the sliders of a hi-fi or console graphic EQ: quick and broad. For a band at a frequency of your choosing, Surge XT's EQ or the eq band is the better pick.",
        inputs: &[
            ("audio", "The sound to be equalised."),
            ("30 Hz", SXT_GRAPHIC_BAND),
            ("60 Hz", SXT_GRAPHIC_BAND),
            ("120 Hz", SXT_GRAPHIC_BAND),
            ("250 Hz", SXT_GRAPHIC_BAND),
            ("500 Hz", SXT_GRAPHIC_BAND),
            ("1 kHz", SXT_GRAPHIC_BAND),
            ("2 kHz", SXT_GRAPHIC_BAND),
            ("4 kHz", SXT_GRAPHIC_BAND),
            ("8 kHz", SXT_GRAPHIC_BAND),
            ("12 kHz", SXT_GRAPHIC_BAND),
            ("16 kHz", SXT_GRAPHIC_BAND),
            ("gain", "The level after the bands, in dB: 0 leaves it as it is."),
        ],
        outputs: &[("audio", "The equalised sound.")],
        settings: &[
            ("30 Hz", SXT_EQ_SWITCH),
            ("60 Hz", SXT_EQ_SWITCH),
            ("120 Hz", SXT_EQ_SWITCH),
            ("250 Hz", SXT_EQ_SWITCH),
            ("500 Hz", SXT_EQ_SWITCH),
            ("1 kHz", SXT_EQ_SWITCH),
            ("2 kHz", SXT_EQ_SWITCH),
            ("4 kHz", SXT_EQ_SWITCH),
            ("8 kHz", SXT_EQ_SWITCH),
            ("12 kHz", SXT_EQ_SWITCH),
            ("16 kHz", SXT_EQ_SWITCH),
        ],
    },
    About {
        name: "conditioner (Surge XT)",
        text: "It is a master-bus tidier for the end of a patch, Surge XT's Conditioner: a bass and a treble band, a stereo width with a low cut on the side, a balance, and a limiter.\n\nThe low cut on the side keeps the low end in mono while the rest is widened. The limiter looks ahead to catch peaks before they arrive, so it can hold the sound under its threshold while you make it louder; the price is that its sound is 128 samples late.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "bass",
                "How much the low end is lifted or cut, in dB, from -12 to 12: a band two octaves wide around 78 Hz.",
            ),
            (
                "treble",
                "How much the top is lifted or cut, in dB, from -12 to 12: a band two octaves wide around 11.8 kHz.",
            ),
            (
                "width",
                "What the stereo side is multiplied by, from -1 to 1: 1 as it was, 0 mono, -1 left and right swapped.",
            ),
            ("balance", "From -1 for only the left to 1 for only the right; 0 is both."),
            (
                "threshold",
                "How far the sound is raised into the limiter, as a level in dB from -48 to 0: -12 raises it 12 dB and holds the peaks near full scale, so it sounds louder and squashed.",
            ),
            ("attack rate", "How quickly the limiter clamps down on a peak, from -1 slow to 1 fast."),
            ("release rate", "How quickly the limiter lets go after a peak, from -1 slow to 1 fast."),
            ("gain", "The level after the limiter, in dB, from -48 to 0."),
            (
                "side low cut",
                "Where the low cut on the side is, in hertz: below it the sound is mono, keeping the bass centred. Used when the side low cut is on.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("bass", "Whether the bass band is on."),
            ("treble", "Whether the treble band is on."),
            ("side low cut", "Whether the low cut on the side is on. Off to begin with, as in Surge."),
        ],
    },
    About {
        name: "distortion (Surge XT)",
        text: "It drives the sound hard through one of eight waveshapers with feedback around it, with high cuts either side of the shaper to tame its fizz and a peaking EQ band to shape what goes in and another what comes out: Surge XT's Distortion effect. It runs four times oversampled. Feedback is what sets it apart from the other distortions here: turned up, the shaper hears its own output, and the tone turns snarling and unstable.\n\nUnlike Surge's, it never switches itself off after a stretch of silence.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "pre gain",
                "How much the band before the shaper lifts or cuts, in dB: lifting a band makes it distort first.",
            ),
            ("pre frequency", "Where the band before the shaper is centred, in hertz."),
            ("pre bandwidth", SXT_EQ_BANDWIDTH),
            (
                "pre high cut",
                "A low pass before the shaper, in hertz, so the top is not distorted. Used when the pre high cut is on.",
            ),
            ("drive", "How hard the sound is driven into the shaper, in dB: 0 is as it is, 24 heavily distorted."),
            (
                "feedback",
                "How much of the shaper's output goes back into it, from -1 to 1: towards either end it growls, rings, and turns unstable.",
            ),
            ("post gain", "How much the band after the shaper lifts or cuts, in dB."),
            ("post frequency", "Where the band after the shaper is centred, in hertz."),
            ("post bandwidth", SXT_EQ_BANDWIDTH),
            (
                "post high cut",
                "A low pass after the shaper, in hertz, to smooth its harshness. Used when the post high cut is on.",
            ),
            ("gain", "The level after the shaper, in dB."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "model",
                "The waveshaper: soft, a smooth tanh; hard, a firm clip; asymmetric, which adds even harmonics; sine, which folds over when driven; digital, a coarse quantiser; OJD, a pedal-like clip; full wave, a rectifier an octave up; fuzz soft clip, a noisy fuzz.",
            ),
            ("pre high cut", "Whether the low pass before the shaper is on."),
            ("post high cut", "Whether the low pass after the shaper is on."),
        ],
    },
    About {
        name: "waveshaper effect (Surge XT)",
        text: "It runs any of Surge XT's waveshapers as an effect, with a bias and a drive, between low and high cuts before and after, then a gain and a mix: Surge's WaveShaper effect. It runs twice oversampled. Unlike the Surge XT waveshaper, which sits in each voice as Surge's scene waveshaper does, this one works on the whole sound as an effect, and the mix makes parallel distortion easy.\n\nUnlike Surge's, its drive and gain can be modulated.",
        inputs: &[
            ("audio", PROCESSED),
            ("pre low cut", "A high pass before the shaper, in hertz. Used when the pre low cut is on."),
            ("pre high cut", "A low pass before the shaper, in hertz. Used when the pre high cut is on."),
            (
                "bias",
                "An offset added before the shaper, from -1 to 1: it makes the shaping lopsided, adding even harmonics.",
            ),
            (
                "drive",
                "How hard the sound is driven into the shaper, in Surge's dB for this effect: 0 is as it is; every 6 is about twice as hard.",
            ),
            (
                "post low cut",
                "A high pass after the shaper, in hertz, to take away rumble and offset. Used when the post low cut is on.",
            ),
            (
                "post high cut",
                "A low pass after the shaper, in hertz, to smooth its fizz. Used when the post high cut is on.",
            ),
            ("gain", "The level after the shaper, in Surge's dB for this effect: 18 doubles it."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "shape",
                "The waveshaper, from Surge's list: saturators, harmonics, rectifiers, folders, fuzzes, and trigonometric shapes. Off passes the sound through at half its level, as in Surge.",
            ),
            ("pre low cut", "Whether the high pass before the shaper is on."),
            ("pre high cut", "Whether the low pass before the shaper is on."),
            ("post low cut", "Whether the high pass after the shaper is on."),
            ("post high cut", "Whether the low pass after the shaper is on."),
        ],
    },
    About {
        name: "exciter (Surge XT)",
        text: "It takes the top of the sound with a high pass, saturates it, shapes it by its own loudness, and adds it back to the dry sound: Jatin Chowdhury's exciter for Surge XT, after the Aphex Aural Exciter.\n\nThat gives presence and sparkle that a plain treble boost can't: the added part is new harmonics of what is already up there, and it follows the sound's dynamics. A high sound gains a lot; a low one hardly changes. It runs at twice the rate inside, which keeps the saturation's aliasing down.",
        inputs: &[
            ("audio", PROCESSED),
            ("drive", "How much excitement is made, from 0 to 1."),
            (
                "tone",
                "Where the top of the sound begins, from 0 for 500 Hz to 1 for 10 kHz: lower is fuller, higher airier.",
            ),
            ("attack", "How quickly the added sound follows a rise in level, in seconds, from 2.5 to 40 ms."),
            ("release", "How quickly it follows a fall, in seconds, from 25 to 400 ms."),
            (
                "mix",
                "How much of the excitement is added to the sound, from 0 to 1. The sound itself is always heard whole.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "neuron (Surge XT)",
        text: "It distorts through a gated recurrent unit, a single cell of a neural network: Surge XT's Neuron, by Jatin Chowdhury. The cell's memory of its last output is a short delay, so besides saturating it rings like a comb filter, tuned by its frequency.\n\nA built-in LFO can sweep the comb. It runs at four times the rate inside. Expect metallic, ringing distortion, from gentle grit to resonant howling.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "drive",
                "How hard the sound is driven, in dB. As in Surge, only the range from 0 to 1 dB makes a difference.",
            ),
            (
                "squash",
                "How strongly the gate opens and closes with the sound, from 0 to 1: higher is more squashed and gated.",
            ),
            ("stab", "How much the gate listens to its own memory, from 0 to 1: higher rings and sustains more."),
            (
                "asymmetry",
                "How much the memory feeds into the distortion, from 0 to 1, which makes it lopsided and richer.",
            ),
            ("bias", "Holds the gate more open or shut, from 0 to 1, and raises the level as it nears 1."),
            ("comb", "The pitch the comb rings at, in hertz, for the left channel."),
            ("separation", "How far above the left's pitch the right's comb rings, in semitones; 0 is the same."),
            ("LFO rate", "How fast the LFO sweeps the comb, in hertz. Used while the LFO runs."),
            ("LFO phase", "Where the LFO stands in its cycle, from 0 to 1, while it does not run."),
            ("LFO depth", "How far the LFO sweeps the comb's delay, from 0 to 2."),
            ("width", "What the stereo side is multiplied by, in dB: 0 as it is, lower narrower, higher wider."),
            ("gain", "The level at the end, in dB."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "LFO wave",
                "The LFO's shape: sine, triangle, saw, ramp, square, noise (a smooth random wander), or sample and hold (random steps).",
            ),
            (
                "LFO runs",
                "On, the LFO moves at its rate; off, it stands at its phase, as Surge's does when its rate is switched off.",
            ),
        ],
    },
    About {
        name: "treemonster (Surge XT)",
        text: "It tracks the pitch of the sound by timing its rising zero crossings, and plays a sine at that pitch, shifted by however many semitones you like. Surge XT calls it Treemonster. The sine is either shaped by the sound's loudness or ring-modulating the sound, or a blend of the two.\n\nIt follows one pitch at a time, so it suits a monophonic line: a tracking sub or octave, or robotic, metallic ring modulation that follows the notes. A low or quiet sound is only tracked with the threshold well down.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "threshold",
                "How loud the sound must be just after a zero crossing for the crossing to count, in dB: a quiet or low sound needs it low.",
            ),
            ("speed", "How quickly the tracked pitch follows the sound, from 0 to 1: slow glides, fast jumps."),
            (
                "low cut",
                "A high pass on what is listened to, not what is heard, in hertz: it keeps rumble from confusing the tracker. Used when the low cut is on.",
            ),
            (
                "high cut",
                "A low pass on what is listened to, in hertz: it keeps the harmonics from making extra crossings. Used when the high cut is on.",
            ),
            ("pitch", "How far the sine is from the pitch heard, in semitones: -12 is an octave down."),
            (
                "ring modulation",
                "From 0 for the sine alone, shaped by the sound's loudness, to 1 for the sine ring-modulating the sound.",
            ),
            (
                "width",
                "Surge's width, from -1 to 1, which in Surge's Treemonster moves the stereo side by only 1 dB either way.",
            ),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("low cut", "Whether the high pass on what is listened to is on."),
            ("high cut", "Whether the low pass on what is listened to is on."),
        ],
    },
    About {
        name: "bonsai (Surge XT)",
        text: "It warms, thickens and ages a sound in four stages, one after the other: a bass boost that can distort, a saturation with a filter either side of its clipper, a hiss that rises with the sound's sudden changes, and a \"dull\" that rolls away the top and bottom as an old recording does. It is Surge XT's Bonsai, a tape-ish saturator.\n\nIts gains in and out are set so that at 0 dB the sound comes out a little quieter than it went in. With the bass boost set to mono, the boost is added to the left channel only, exactly as Surge's is.",
        inputs: &[
            ("audio", PROCESSED),
            ("input gain", "The level into the effect, in dB: higher drives the saturation harder."),
            (
                "bass boost",
                "How much the low end is lifted, in dB, from -72 to 72: below about -24 the boost is gone. In mono routing only the left channel gets it, as in Surge.",
            ),
            (
                "bass distort",
                "How much the bass boost distorts, from 0 to 1: higher is grittier and lifts the bass harder.",
            ),
            (
                "saturation",
                "How hard the saturation drives, from 0 to 1: it raises the level into the clipper by up to 12 dB and lowers where it clips.",
            ),
            (
                "noise sensitivity",
                "How readily the hiss answers the sound, from 0 to 1: higher lets smaller changes in the sound bring it up.",
            ),
            ("noise gain", "The hiss's level, in dB."),
            (
                "dull",
                "How aged the sound is, from 0 to 1: higher takes away more top, from 20 kHz down to 2 kHz, and more bottom, up to 100 Hz.",
            ),
            ("output gain", "The level out of the effect, in dB."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "bass routing",
                "Stereo boosts each channel's bass by itself. Mono boosts the bass of both channels together but adds it to the left only, as Surge's does.",
            ),
            (
                "bias filter",
                "The filters either side of the saturation's clipper. Tilt leans the clipping towards the treble and puts the bass back after. Pull mids shapes the middle more strongly.",
            ),
            (
                "saturation type",
                "The saturation's clipper. Gentle rounds softly; normal is a tanh; hard folds back as it is driven; harsh adds a ringing sine to the clip.",
            ),
        ],
    },
    // End of Surge XT's EQ and tone effects.
    About {
        name: "gain",
        text: "It turns a sound up or down, and it has two controls that work together. dB is the volume control: 0 leaves the sound unchanged, and every 6 down roughly halves it, so a modulation of 6 dB either way does what you'd expect. Amplitude is a plain multiplier: 1 is unchanged, 0 is silent, which no number of dB can reach. That makes amplitude the place for an envelope, to use it as a VCA, and for amplitude modulation from an oscillator.",
        inputs: &[
            ("audio", "The sound to be turned up or down."),
            (
                "amplitude",
                "What the sound is multiplied by: 1 leaves it unchanged, 0 silences it. No number of decibels reaches silence, so this is where an envelope goes.",
            ),
            (
                "dB",
                "How much louder or quieter, in decibels, on top of the amplitude: 0 is unchanged, -6 about half, 6 about double. A connection here adds in decibels, so an LFO from -6 to 6 swings evenly either way.",
            ),
        ],
        outputs: &[("audio", "The sound, turned up or down.")],
        settings: &[],
    },
    About {
        name: "dry wet",
        text: "Mixes a dry sound and a wet one, each at its own level. Put the sound before an effect into dry and the effect's output into wet, and set how much of each you hear. Bypassed, the dry sound goes straight through, so an effect built from several modules that ends here can be switched off with one bypass.",
        inputs: &[
            ("dry", "The sound before the effect. A bypass lets this through unchanged."),
            ("wet", "The sound after the effect."),
            ("dry level", "What the dry sound is multiplied by: 1 as it is, 0 none of it."),
            ("wet level", "What the wet sound is multiplied by: 1 as it is, 0 none of it."),
        ],
        outputs: &[("audio", "The two mixed.")],
        settings: &[],
    },
    About {
        name: "harmonics",
        text: "An additive source. It makes the harmonics of the note as separate sine waves, called partials, at the levels that make a sine, saw, square, triangle, or pulse wave.\n\nIt gives you partials, not sound. Connect it to other additive modules, and end the chain with a render, which turns the partials into sound. Rendered directly, it is the wave it names with no aliasing, however high you play, because the render leaves out every partial above half the sample rate.\n\nWith the formula shape and the ratio formula, it can make any spectrum you can write down, harmonic or not.\n\nThe partials setting says how many harmonics it makes. A low bass note needs hundreds to reach the top of hearing; a high note needs a few dozen. Fewer partials sound darker and cost less. Each partial is numbered by its harmonic, with 1 as the fundamental. Modules that choose partials by number use these numbers.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this. At 1, the wave peaks at about 1."),
            ("width", "The pulse's width: the share of each cycle where it is high. 0.5 is a square."),
        ],
        outputs: &[("partials", "The harmonics, for other additive modules and the render.")],
        settings: &[
            (
                "shape",
                "Which wave's harmonics to make: sine, saw, square, triangle, or pulse. Formula sets each partial's level from the level formula instead.",
            ),
            ("partials", "How many harmonics it makes, from 1 to 1024."),
            (
                "ratio formula",
                "Where each partial sits, as a multiple of the pitch. It is a formula of n, the partial's number, counting from 1. n gives the harmonic series. n*sqrt(1+0.001*n^2) gives a stiff string, and n^1.4 a bell-like stretch. Partials keep their numbers wherever they sit.",
            ),
            (
                "level formula",
                "For the formula shape, each partial's level, as a formula of n. 1/n gives a saw, 1/n^2 something darker, and 1 makes every partial equal. A level below 0 turns the partial upside down.",
            ),
        ],
    },
    About {
        name: "wavetable (additive)",
        text: "An additive source. It turns one frame of a wavetable into its harmonics, as partials. The frame input chooses the frame.\n\nRendered directly, it sounds like the wavetable played with no aliasing. But because it is partials, you can then filter it, stretch it, morph it, spread it, or give each partial its own envelope. A wavetable oscillator can't do any of that.\n\nWhen you sweep between two frames, each harmonic's level moves in a straight line, and its phase turns the shorter way round. So no harmonic dips in the middle of a frame sweep.\n\nA table's frames hold 1024 harmonics. Use the partials setting to keep fewer, for a darker sound and less CPU.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "frame",
                "Which frame to play, from 0 for the first to 1 for the last. Between two frames, you hear a blend of them.",
            ),
        ],
        outputs: &[("partials", "The frame's harmonics.")],
        settings: &[
            ("table", "The wavetable. It loads the same way as in the wavetable oscillator."),
            ("partials", "How many harmonics it makes, from 1 to 1024."),
        ],
    },
    About {
        name: "resynthesis",
        text: "An additive source made from a recording. It analyses the recording into the sine waves it is made of, follows each sine from moment to moment as a track, and plays the tracks back as partials.\n\nYou can put anything in: a note, a voice, a loop, or a whole song. Everything after it in the chain treats it like any other partials. You can filter it, stretch it, morph it, give it envelopes, or change its pitch and its speed separately.\n\nThe analysis happens once, the first time the patch plays with the recording, and is kept in memory. For a whole song it takes a few seconds.\n\nIn speed mode, each note starts at the position and moves through the recording at the speed. 1 is the recorded speed, 0.5 is half speed at the same pitch, 0 freezes on one moment, and below 0 plays backwards. In position mode, the position input alone says where you are, so an envelope or an LFO can scan through the recording.\n\nPitch and time are separate. With key tracking at 1, the recording plays at its own pitch on the root key and follows the keys from there. At 0 it stays at its recorded pitch.\n\nThe parts of the recording that are sines become partials. Where an attack begins, each partial keeps its phase, so the attack keeps its shape. The parts that are not sines, such as breath, noise, or the hiss of a cymbal, are measured as noise in 40 critical bands. Partials of their own play that noise, each one wandering through its band so that together they sound like noise. Everything stays as partials. If more partials sound at once than the render can hold, the loudest are kept.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "speed",
                "In speed mode, how fast it moves through the recording. 1 is the recorded speed, 0 stands still, and below 0 plays backwards.",
            ),
            (
                "position",
                "Where in the recording, from 0 at the start to 1 at the end. In speed mode, it is where each note starts; in position mode, it is where playback is.",
            ),
            (
                "noise",
                "How loud the noise partials are, compared with the recording's own noise. 1 is as recorded, 0 removes the noise, and above 1 is breathier.",
            ),
        ],
        outputs: &[("partials", "The recording's partials at the current moment.")],
        settings: &[
            (
                "sample",
                "The recording: a WAV file, mono or stereo. In stereo, each partial keeps its place between left and right.",
            ),
            (
                "time",
                "Speed moves through the recording from where each note starts. Position lets the position input say where.",
            ),
            ("loop", "When off, there is silence past either end. When on, the recording wraps around."),
            (
                "root key",
                "The key that plays the recording at its own pitch. It is read from the file, if the file says.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys. At 1 it follows fully, starting from the root key. At 0 it doesn't follow at all, so the recording stays at its own pitch.",
            ),
            (
                "noise density",
                "How many partials play the noise in each of the 40 critical bands. Each one wanders through its band, so together they sound like noise. About 4 to 8 sounds like noise to the ear; fewer sounds grainy and shimmering, and 0 leaves the noise out. They use their own slots at the top of the render's partials, 40 times this number. Because they are partials, a filter, the magnet, or a morph works on the noise too.",
            ),
            (
                "model",
                "High-quality, the default, models the recording as the sines it is made of, a few dozen at a time, plus its noise as separate partials. It thins the sound a little, and suits the magnet and the morphs. Unnecessarily high-quality makes every bin of the analysis a partial, with each stereo side separate. Every frame, it steers each bin onto the recording's own phase. At the recording's own speed and pitch, you get back the recording's actual waveform, with its noise, attacks, and width, the way a codec does. When you slow it down or change its pitch, it works out each bin's phase again from the bin's frequency and from where its energy lies in time. So a steady sine stays one sine, a voice's harmonics keep their shape, and the parts of an attack still arrive together. A full mix needs about 700 partials per side, so set the render's partials to 2048 or more. Changing the model analyses the recording again.",
            ),
            (
                "sine test",
                "How sure the analysis must be that a peak is a sine before it becomes a partial. It is measured in bins: how far the neighbouring bins may point away from the peak. A strict value, such as 0.25, keeps only clean, steady tones as partials, and plays everything else as noise partials. A loose value, 1 by default, keeps more as partials: a dense mix keeps more detail, but noise turns into many short sines. 2 lets everything through. Below 200 Hz, everything becomes a partial. Changing it analyses the recording again.",
            ),
            (
                "attacks",
                "On by default. When the recording is slowed down, each attack the analysis finds plays at its original speed for the attack's length. Only the sustained part is stretched, so a slowed recording keeps its snap.",
            ),
            ("attack", "How long each attack plays at its original speed, in seconds."),
            (
                "floor",
                "How far below the loudest partial at each moment a partial can be and still be kept, in dB. Lower values give a cleaner, sparser sound; higher values keep more detail and noise. Changing it analyses the recording again.",
            ),
            (
                "bands",
                "How the spectrum is divided for analysis. Four bands uses long windows for the bass and shorter ones for the highs. Octaves looks at each octave for the same number of cycles of its own frequency, so the window shrinks smoothly from long in the bass to very short at the top. Changing it analyses the recording again.",
            ),
            (
                "cycles",
                "For octave bands, how many cycles of its frequency each band is looked at for. A few, such as 4 to 6, give snappy attacks but blurred, rougher tone. Many, such as 20, give exact, pure tone but smeared attacks. The analysis can tell apart about half this many harmonics of a note. Changing it analyses the recording again.",
            ),
            ("embedded", "Whether a saved patch contains the recording itself, rather than just where its file is."),
        ],
    },
    About {
        name: "live resynthesis",
        text: "An additive source made from sound as it comes in. It does what resynthesis does to a recording, but to whatever you connect to its audio input: an oscillator, a sampler, a whole patch. It analyses the sound into the sine waves it is made of and gives them out as partials.\n\nEverything after it in the chain then works on that sound. You can filter it with no ringing, compress each partial by itself, keep only the loudest, pull it onto a chord with the magnet, echo it down the spectrum, or morph it with another source. So you get a set of spectral effects from the modules you already have.\n\nIt is late. The analysis has to wait for the sound it looks ahead at, so the partials come out a fixed time after the sound goes in. With the high-quality model in four bands, that is about 0.84 seconds at 48 kHz. With the unnecessarily high-quality model, it is about 0.24 seconds. CalmSynth tells the host how late it is, and delays the rest of the patch to match, so a render lines up. It is not for playing live.\n\nThe pitch input moves every partial together, so it is also a pitch shifter. With key tracking at 1, each key plays the sound at its own pitch, starting from the root key.\n\nTime is the sound's own, so there is no speed or position. To freeze the spectrum, put a lag after it and use its hold.\n\nThe analysis is the same as resynthesis makes of a recording, partial for partial. It runs while the sound plays, and uses about a tenth of a core for each voice in four bands. Played per voice, each voice analyses its own sound, and holds on after its key until everything it heard has played.",
        inputs: &[
            ("audio", "The sound to analyse."),
            (
                "pitch",
                "How far every partial is moved, in semitones. With key tracking at 1, it is added to the key you play.",
            ),
            ("level", "Every partial's level is multiplied by this."),
            (
                "noise",
                "How loud the noise partials are, compared with the sound's own noise. 1 is as it came in, 0 removes the noise, and above 1 is breathier.",
            ),
        ],
        outputs: &[("partials", "The sound's partials, a fixed time after it came in.")],
        settings: &[
            (
                "model",
                "High-quality, the default, models the sound as the sines it is made of, a few dozen at a time, plus its noise as separate partials. It suits the modules that move frequencies, such as the magnet, the pitch changer, and the morphs. It is about 0.84 seconds late in four bands. Unnecessarily high-quality makes every bin of the analysis a partial, with each stereo side separate, and steers each one onto the sound's own phase. At its own pitch you get the sound's actual waveform back, with its noise, attacks, and width. It suits the modules that only change levels, such as the filter, the tilt, and the compressor. It is about 0.24 seconds late, and needs about 700 partials per side, so set the render's partials to 2048 or more.",
            ),
            (
                "channels",
                "Stereo, the default, keeps each partial's place between left and right. Mono hears the two sides as one. With the unnecessarily high-quality model, mono needs half the partials.",
            ),
            ("root key", "With key tracking, the key that plays the sound at its own pitch."),
            (
                "key tracking",
                "How far the pitch follows the keys. At 0, the default, it doesn't follow at all, so the sound stays at its own pitch. At 1 it follows fully, starting from the root key.",
            ),
            (
                "noise density",
                "How many partials play the noise in each of the 40 critical bands. Each one wanders through its band, so together they sound like noise. About 4 to 8 sounds like noise to the ear; fewer sounds grainy and shimmering, and 0 leaves the noise out. They use their own slots at the top of the render's partials, 40 times this number.",
            ),
            (
                "floor",
                "How far below the loudest partial of each moment a partial may be and still be kept, in dB. The default is 80.",
            ),
            (
                "bands",
                "How the spectrum is cut for the analysis. Four, the default, uses four bands with windows from 170 ms in the bass to 21 ms at the top. Octaves uses a band for each octave, each with a window of so many cycles of its lowest frequency. The lowest band's window sets how late the module is, and in octaves that window is long: at 10 cycles the high-quality model is about 3.2 seconds late.",
            ),
            (
                "cycles",
                "In octaves, how many cycles of its lowest frequency each band's window holds. Few is quick and blurred; many is exact and smeared, and later.",
            ),
            (
                "sine test",
                "How sure the analysis must be that a peak is a sine before it becomes a partial. It is measured in bins: how far the neighbouring bins may point away from the peak. A strict value, such as 0.25, keeps only clean, steady tones as partials, and plays everything else as noise partials. A loose value, 1 by default, keeps more as partials. 2 lets everything through. Below 200 Hz, everything becomes a partial.",
            ),
        ],
    },
    About {
        name: "modes",
        text: "An additive source. It makes the modes of a struck object as partials: the frequencies at which a bar, a tine, a round drum skin, a plate, a string, or a tube closed at one end rings. These are the same bodies as the resonator module's.\n\nEach mode's level depends on where the body is struck and where it is heard from. Moving the strike or the pickup changes the tone, as it does on a real instrument. For example, a string struck in the middle has no even modes.\n\nNothing here decays. Put the envelopes module after it, with its ratio around 0.5 to 0.8, so the high modes die first. With the rest of the additive modules, you can then stretch the body, filter it, or morph it into another body. A physical model can't do that.",
        inputs: &[
            ("pitch", "The note's pitch, which is the lowest mode's pitch, in semitones from the key you play."),
            ("level", "Every mode's level is multiplied by this."),
            (
                "strike",
                "Where the body is struck, from 0 at one end to 1 at the other. On a drum skin, 0 is the centre; on a tine, it is the held end.",
            ),
            ("pickup", "Where the body is heard from, measured along it the same way as the strike."),
        ],
        outputs: &[("partials", "The body's modes.")],
        settings: &[
            ("body", "What rings: bar, tine, membrane, plate, string, or closed tube."),
            ("modes", "How many modes it makes, from 1 to 1024."),
            ("aspect", "For a plate, how many times longer it is than it is wide, from 1 to 16."),
        ],
    },
    About {
        name: "FM synth",
        text: "A four-operator FM synthesizer, like a DX7, that gives partials. It works out the exact harmonics from one cycle of the operators' wave. Because it is partials, its FM never aliases, however bright it gets. You can then filter it, stretch it, spread it, add flutter, or give each partial its own envelope, which FM on sound can't do.\n\nThe ratios are whole numbers, because the wave has to repeat once every cycle of the note. For inharmonic, bell-like ratios, put a sine into the FM module instead.\n\nA modulator's level is its index: how far it bends its carrier. 0 is none, 1 is gentle, and 5 is bright. A carrier's level is how loud it is. Feedback makes operator 4 modulate itself, moving it towards a saw and then towards noise.\n\nIt only works out the wave again when something changes. An envelope on a level costs about 1 percent of a core per voice, and a still note costs nothing.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "operator # level",
                "The operator's level. For a carrier, it is how loud the carrier is; for a modulator, it is the index.",
            ),
            ("feedback", "How much operator 4 modulates itself."),
        ],
        outputs: &[("partials", "The FM sound's harmonics.")],
        settings: &[
            (
                "algorithm",
                "How the operators are connected: stack (4 into 3 into 2 into 1), pairs (2 into 1, and 4 into 3), three into one, or all carriers.",
            ),
            ("operator # ratio", "The operator's frequency, as a whole-number multiple of the pitch, from 1 to 32."),
            (
                "harmonics",
                "How many harmonics to work out, from 64 to 1024. Use more for low notes and bright sounds, and fewer to save CPU.",
            ),
        ],
    },
    About {
        name: "level",
        text: "Turns partials up or down, the way the gain module does for sound. On its own, it changes every partial equally. With its choosing, you can boost or cut a band, remove the even partials, or swell partials 2 to 5 with an envelope on the amplitude while the rest stay put.",
        inputs: &[
            ("partials", "The partials to change."),
            (
                "amplitude",
                "The chosen partials' levels are multiplied by this. 1 leaves them as they are, and 0 silences them. Connect an envelope here.",
            ),
            ("dB", "How far to turn the chosen partials up or down, in dB."),
        ],
        outputs: &[("partials", "The partials, with the chosen ones turned up or down.")],
        settings: &[],
    },
    About {
        name: "tilt",
        text: "Slopes the partials' levels across the spectrum by a number of dB per octave, around a pivot frequency. It can also turn the odd and even partials up or down separately.\n\nA tilt of -6 dB per octave turns a flat spectrum into a saw's, and -3 into pink noise's. Above 0 it brightens and below 0 it darkens, without a filter's resonance or the shape of its rolloff.\n\nTurning the even partials right down makes any sound hollower, towards a square or a clarinet. Turning the odd ones down lifts it an octave.",
        inputs: &[
            ("partials", "The partials to change."),
            ("tilt", "The slope, in dB per octave. Below 0 is darker, and above 0 is brighter."),
            ("pivot", "The frequency the slope turns around, in Hz. Partials here are left as they are."),
            ("odd", "How far to turn the odd partials (1, 3, 5, and so on) up or down, in dB."),
            ("even", "How far to turn the even partials (2, 4, 6, and so on) up or down, in dB."),
        ],
        outputs: &[("partials", "The partials, sloped.")],
        settings: &[],
    },
    About {
        name: "filter (additive)",
        text: "Lays an analog filter's shape over the partials. Each partial's level is multiplied by how much a low pass, high pass, band pass, notch, peak, or shelf filter would let through at its frequency.\n\nIt shapes tone the way a filter does, but nothing rings and nothing self-oscillates: a resonance here is only a peak in the curve. You can sweep the cutoff as fast as you like and it stays exact. It leaves the phases alone, which changes the waveform a little but not the sound.\n\nThe stages setting stacks more of the same filter. Each stage makes a low or high pass 12 dB per octave steeper, with the resonance only on the first stage. Other shapes get sharper.",
        inputs: &[
            ("partials", "The partials to filter."),
            (
                "cutoff",
                "The filter's frequency, in Hz. It is where a low or high pass starts to fall, the centre of a band, notch, or peak, or the halfway point of a shelf.",
            ),
            (
                "resonance",
                "The filter's Q. 0.71 is flat up to the cutoff. Higher values make a peak there, and make a band or notch narrower.",
            ),
            ("gain", "For the peak and the shelves, how far they boost or cut, in dB."),
        ],
        outputs: &[("partials", "The partials, filtered.")],
        settings: &[
            ("response", "The filter's shape: low pass, high pass, band pass, notch, peak, low shelf, or high shelf."),
            (
                "stages",
                "How many filters in a row, from 1 to 8. Each one makes a low or high pass 12 dB per octave steeper.",
            ),
        ],
    },
    About {
        name: "notches",
        text: "Lays a phaser's or a flanger's notches over the partials, and moves them.\n\nWhen the notches are spaced in octaves, they are evenly spaced in pitch, which sounds like a phaser. When they are spaced in hertz, they are evenly spaced in frequency, which gives a flanger's comb.\n\nThe position slides every notch along. The rate keeps them sliding on their own. With a rate above 0, the notches rise forever: they fade in at the lowest frequency and fade out at the highest. This is the endlessly rising barber-pole phaser.\n\nA phaser on sound has only a few notches, and a flanger has a fixed comb. Here you get as many notches as fit between the lowest and highest frequencies, and you can make them sharp or wide.",
        inputs: &[
            ("partials", "The partials to notch."),
            ("spacing", "How far apart the notches are: in octaves for a phaser, or in hertz for a flanger."),
            (
                "position",
                "Where the notches are, as a fraction of the spacing. Going from 0 to 1 slides each notch to where the next one was.",
            ),
            (
                "rate",
                "How many spacings per second the notches move on their own. Above 0 they rise forever; below 0 they fall.",
            ),
            ("depth", "How deep the notches are. 1 cuts to silence at their centres, and 0 has no notches."),
            (
                "sharpness",
                "How narrow the notches are. 1 is like a phaser's; above 1 is narrower, and below 1 is wider.",
            ),
            ("lowest", "Where the notches fade in, in Hz. There are none below this."),
            ("highest", "Where the notches fade out, in Hz. There are none above this."),
            (
                "fade",
                "How much of the range from lowest to highest the notches fade in and out over. At 0, the notches are full depth throughout. At 1, they fade over the whole range, which gives the endless rise of the barber pole.",
            ),
        ],
        outputs: &[("partials", "The partials, notched.")],
        settings: &[("spacing", "Octaves apart, like a phaser's notches, or hertz apart, like a flanger's.")],
    },
    About {
        name: "inharmonicity",
        text: "Moves partials away from the harmonic series, according to their numbers. Stiffness and power leave the fundamental where it is, or very nearly, so the note keeps its pitch while its overtones move. Shift moves everything, the fundamental included.\n\nStiffness raises the upper partials the way a stiff string does. A little is the slight stretch that makes a piano sound like a piano; a lot gives a clang.\n\nPower spreads the partials out by raising their numbers to a power. Above 1 they spread wider and sound metallic. Below 1 they squeeze together and sound like a gong. Sweeping it moves between harmonic and inharmonic.\n\nShift adds a number of hertz to every partial, as a frequency shifter does, so no two stay in a whole-number ratio. It goes from slight beating to clangorous.\n\nTo move chosen partials by musical intervals instead, use the pitch changer.",
        inputs: &[
            ("partials", "The partials to move."),
            (
                "stiffness",
                "How stiff the string is. 0 is harmonic, 0.0004 is the middle of a grand piano, and 0.01 is a clang.",
            ),
            ("power", "The partials spread out as their numbers raised to this power. 1 is harmonic."),
            ("shift", "The number of hertz added to every partial."),
        ],
        outputs: &[("partials", "The partials, moved.")],
        settings: &[],
    },
    About {
        name: "envelopes",
        text: "Gives every partial its own envelope. The decay and release are scaled by each partial's frequency, so the high partials die before the low ones, as they do in anything struck or plucked. One module gives a pluck or a bell its life; on sound, that takes a filter envelope and some luck.\n\nAt the pivot frequency, the times are as you set them. For each octave above the pivot, the times are multiplied by the ratio; for each octave below, they are divided by it. So a ratio of 0.5 halves the times every octave up, and a ratio of 1 treats every partial the same.\n\nThe decay and release are the times to fall by 60 dB. Pressing a key restarts every envelope.",
        inputs: &[
            ("partials", "The partials to shape."),
            ("attack", "How long each partial takes to rise, in seconds."),
            ("decay", "How long a partial at the pivot takes to fall 60 dB towards the sustain level, in seconds."),
            ("sustain", "The level each partial settles at while the key is held, from 0 to 1."),
            ("release", "How long a partial at the pivot takes to fall 60 dB after you let go of the key, in seconds."),
            ("pivot", "The frequency whose partials use the decay and release exactly as set, in Hz."),
            (
                "ratio",
                "The times are multiplied by this for each octave above the pivot, and divided by it for each octave below. Below 1, the highs die first.",
            ),
        ],
        outputs: &[("partials", "The partials, each with its own envelope.")],
        settings: &[],
    },
    About {
        name: "spread",
        text: "Places each partial somewhere in the stereo field. This gives width without copying the sound or delaying it, so nothing is lost when the sound is summed to mono.\n\nAlternate puts the odd partials on the left and the even ones on the right. Random gives each partial its own fixed place. Rotate swings each partial from side to side at the rate, each at its own phase, so the sound turns within itself.\n\nPartials below the mono below frequency stay in the centre, so a bass keeps its middle.",
        inputs: &[
            ("partials", "The partials to place."),
            ("width", "How far towards the sides the partials go. 0 is not at all, and 1 is fully."),
            ("rate", "For rotate, how many times per second each partial swings from side to side and back."),
            (
                "mono below",
                "Partials below this frequency stay where they were, in Hz. The spread fades in over the octave above it. 0 turns this off.",
            ),
        ],
        outputs: &[("partials", "The partials, placed.")],
        settings: &[("placing", "How the partials are placed: alternate, random, or rotate.")],
    },
    About {
        name: "intervals",
        text: "Copies partials at intervals in semitones: octaves, fifths, chords, or anything in between.\n\nIn chord mode, every chosen partial sounds at every interval all the time. So one voice can play an octave and a fifth, or a whole chord, and everything after it shapes the result as one spectrum. Each copy takes its own slot, so the more intervals you use, the fewer partials are kept.\n\nIn particles mode, the copies come and go. Each particle is a little grain: a single chosen partial at an interval picked from the list. It swells and fades over about the duration, and sits at a random place within the spread. The density says how many start each second. A particle follows its partial while it lives, so it shares that partial's envelope and flutter. Sparse, short particles add glitter to a sound. Dense, long ones make a shimmering cloud of harmony around it.",
        inputs: &[
            ("partials", "The partials to copy."),
            (
                "level",
                "How loud the copies are compared with the partials they copy. In chord mode, a copy at 0 semitones uses the dry level instead.",
            ),
            ("density", "For particles, how many start each second. At most 64 sound at once."),
            ("duration", "For particles, roughly how long each one lasts, in seconds."),
            ("spread", "For particles, how far from their partial's own place they can sit between left and right."),
            (
                "dry",
                "How loud the chosen partials are as they came in. In chord mode, this is the copy at 0 semitones; in particles mode, it is the partials the particles are drawn from. At 0, only the copies sound, so a list of \"-1\" moves the chosen partials down a semitone. Partials that aren't chosen always pass through unchanged.",
            ),
        ],
        outputs: &[("partials", "The partials and their copies.")],
        settings: &[
            ("skip unheard", SKIP_UNHEARD),
            ("mode", "Chord plays every copy all the time. Particles makes the copies come and go."),
            (
                "intervals",
                "The intervals in semitones, separated by commas, up to 8. 0, 7, 12 is the root, a fifth, and an octave. Decimals give the pitches in between, and values below 0 go down.",
            ),
        ],
    },
    About {
        name: "FM",
        text: "Frequency, amplitude, or ring modulation of partials by a sine wave, worked out exactly. Every partial becomes the sidebands that the modulation would create from it, so even the brightest FM never aliases.\n\nThe modulator is a sine at the ratio times the note's pitch. With the choosing, the depth can differ from partial to partial. For example, you can put heavy FM on the low partials and none above 3 kHz, which FM on sound can't do.\n\nFor FM, the depth is the index. About index + 1 sidebands on each side carry nearly all of the sound. So set sidebands to the highest the index reaches, plus one or two. With too few, the sound gets thinner rather than aliasing.\n\nEach carrier's sidebands take their own slots, so it keeps only as many carriers as fit in the render's partials. With the default of 1024, that is 113 carriers with 4 sidebands, or 60 with 8. For the brightest sounds, use FM on a sine or on a few partials.\n\nWhole-number ratios put every sideband on a harmonic, which gives the classic FM sounds. Other ratios give bells and clangs. An envelope on the index gives FM its life.\n\nFor a complete four-operator FM sound as partials, use the FM synth.",
        inputs: &[
            ("partials", "The partials to modulate: the carriers."),
            ("pitch", "The note's pitch, in semitones. The modulator's frequency is the ratio times this."),
            (
                "ratio",
                "The modulator's frequency, as a multiple of the pitch. Whole numbers sound harmonic; others sound clangorous.",
            ),
            (
                "index",
                "For FM, the index: how deep the modulation goes. 0 is none, 1 is gentle, and 5 is bright. For AM, it is the depth, with 1 as full.",
            ),
        ],
        outputs: &[("partials", "The carriers' sidebands.")],
        settings: &[
            ("skip unheard", SKIP_UNHEARD),
            (
                "modulation",
                "Frequency (FM), amplitude (AM), or ring modulation. Ring is AM with the carrier itself removed.",
            ),
            (
                "sidebands",
                "For FM, how many sidebands on each side of every carrier, from 1 to 16. Use the highest the index reaches, plus one or two.",
            ),
        ],
    },
    About {
        name: "flutter",
        text: "Makes every chosen partial wander a little in level and pitch, each along its own random path, the way the partials of a bowed string, a breath, or a voice wander. This is what a perfectly still additive sound is missing to sound played rather than synthesized. A chorus or an LFO moves the whole sound together, but here no two partials move alike. Each note gets its own paths.\n\nThe ratio makes partials above the pivot wander more and those below wander less, as a real instrument's high partials do. Gentle depths, a dB or two and a few cents, add life. Deep, fast settings give a broken, crackling sound.",
        inputs: &[
            ("partials", "The partials to move."),
            ("depth", "How far each partial's level wanders, in dB either way."),
            ("pitch", "How far each partial's pitch wanders, in cents either way."),
            (
                "rate",
                "How often each partial wanders somewhere new, in times per second. Each partial's own rate is close to this, so they never move in step.",
            ),
            ("pivot", "The frequency where the depths are exactly as set, in Hz."),
            (
                "ratio",
                "The depths are multiplied by this for each octave above the pivot, and divided by it for each octave below. Above 1, the highs wander more.",
            ),
        ],
        outputs: &[("partials", "The partials, wandering.")],
        settings: &[],
    },
    About {
        name: "phase",
        text: "Sets the phase of every chosen partial. The spectrum stays the same, but the waveform changes.\n\nTwo waves with the same partials at the same levels can look and behave very differently. With every phase at zero, the partials pile up into sharp peaks. With Schroeder's phases, the same energy is spread evenly across each cycle, more like a chirp than a pulse. That is about as low a peak as those levels allow.\n\nOn its own, you will hear little difference. But it matters a lot to anything that reacts to peaks: the saturator, or a distortion or compressor after the render.\n\nA partial's phase changes instantly, so set it before you play rather than moving it during a note.",
        inputs: &[("partials", "The partials whose phases to set.")],
        outputs: &[("partials", "The partials, with their phases set.")],
        settings: &[(
            "phasing",
            "Zero starts every partial together, which gives the sharpest peaks. Alternate puts the odd partials at 0 and the even ones at half a cycle. Random picks new phases for each note. Schroeder's keeps the peak low.",
        )],
    },
    About {
        name: "loudest",
        text: "Keeps only the loudest partials and silences the rest. It keeps at most the count, and drops any partial further below the loudest than the within setting allows.\n\nIt thins a spectrum down to its strongest peaks, giving a sparse, glassy, sometimes codec-like version of the sound. With a dense source such as resynthesis, it also keeps the CPU cost down.\n\nThe ranking is redone every frame, so partials come and go as their levels cross each other. Each one fades over about a millisecond instead of clicking.",
        inputs: &[
            ("partials", "The partials to thin out."),
            ("count", "The most partials to keep."),
            ("within", "How far below the loudest partial a partial can be and still be kept, in dB."),
        ],
        outputs: &[("partials", "The loudest partials.")],
        settings: &[],
    },
    About {
        name: "auto morph",
        text: "A morph from a to b that moves by itself, according to how excited it is. You decide what excitement means. Two sets of partials show what least excited and most excited sound like, and the probe is measured against them.\n\nFor example, connect a sine to least excited and a square to most excited. The morph then moves towards b as the probe's spectrum goes from sine-like to square-like. Or feed one branch of a parallel chain into a and another into least excited. The morph then follows how far the chain has changed the sound. With nothing in the probe, a itself is measured.\n\nExcitement goes from 0 to 1. It is how much nearer the probe is to most excited than to least excited, judged by the shape of the spectrum, not its loudness. It is smoothed, and it is also an output, so it can move anything else in the patch.\n\nThe morph moves a's levels to b's along the shortest path, keeping the power steady where a and b share no partials. Frequencies move evenly in pitch.",
        inputs: &[
            ("a", "The partials you hear at no excitement."),
            ("b", "The partials you hear at full excitement."),
            ("least excited", "Partials whose spectrum means no excitement."),
            ("most excited", "Partials whose spectrum means full excitement."),
            ("probe", "The partials measured against them. If nothing is connected, a is used."),
            (
                "smoothing",
                "How long excitement takes to follow, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
        ],
        outputs: &[("partials", "The morph between a and b."), ("excitement", "How excited it is, from 0 to 1.")],
        settings: &[(
            "line up",
            "How the spectra are compared. By number compares each partial with the partial of the same number, for harmonic sounds. By frequency compares them on a grid of quarter tones, for anything.",
        )],
    },
    About {
        name: "sync",
        text: "An additive source that makes hard sync, the classic sweeping, tearing oscillator sound, as partials.\n\nA slave wave at the ratio times the note's pitch restarts at every cycle of the note. The harmonics of the resulting wave are worked out exactly, so sweeping the ratio, which is the whole point of sync, never aliases, however high it goes.\n\nWhole-number ratios give the plain wave that many times higher. Everything in between gives sync's formant-like peak, moving through the harmonics. Sweep the ratio with an envelope for the classic sync lead or bass.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play. This is the master."),
            ("level", "Every partial's level is multiplied by this."),
            ("ratio", "The slave's frequency, as a multiple of the master's, from 1 to 16."),
        ],
        outputs: &[("partials", "The synced wave's harmonics.")],
        settings: &[
            ("shape", "The slave's wave: sine, triangle, saw, or square."),
            ("harmonics", "How many harmonics it makes. The render's partials setting limits them too."),
        ],
    },
    About {
        name: "saturator",
        text: "Distorts partials with no aliasing at all. It turns the harmonic partials into one cycle of their wave, puts that through one of the distortion module's shapes, and turns it back into partials. Every harmonic the shape creates lands exactly on a harmonic, however hard you drive it.\n\nPartials that are not harmonics of the fundamental pass through untouched. With round on, each one is treated as the nearest harmonic instead.\n\nThe phase module before it changes how hard the shape bites. Schroeder's phases make a much lower peak to clip than all phases at zero.\n\nThe fundamental is partial 1 if there is one, and otherwise the note. Everything it outputs is in the centre, so put a spread after it to widen the sound again.\n\nIt is made for harmonic sounds, because it builds its cycle on one fundamental. A whole resynthesized song is not one note's harmonics, so choose what it works on. For example, choose by frequency around the bass, say 30 to 120 Hz. The bass alone is then distorted on its own harmonics, and the rest of the song passes through as it was. When you choose partials, the fundamental is the lowest chosen partial within 40 dB of the loudest chosen one. To distort a whole mix, put a distortion after the render instead.",
        inputs: &[
            ("partials", "The partials to distort."),
            ("drive", "How far the wave is turned up into the shape, in dB."),
            ("bias", "For the lopsided shape, how far it leans to one side, which adds even harmonics."),
            ("amount", "For Serum's shapes, how hard the shape is."),
            ("mix", "How much of the distorted harmonics against the clean ones, mixed exactly, harmonic by harmonic."),
        ],
        outputs: &[("partials", "The partials, distorted.")],
        settings: &[
            ("shape", "The distortion's shape, the same as in the distortion module."),
            (
                "round",
                "Off by default, so partials that are not harmonics pass through. When on, each one is treated as the nearest harmonic, so a stack or a stretched sound is distorted too, but loses its detuning.",
            ),
        ],
    },
    About {
        name: "spectral echo",
        text: "An echo for every partial, each with its own delay time. You set the time at 1 kHz, and the tilt bends it across the spectrum. With the tilt below 0, the highs echo first and the lows after, so every echo falls down through the spectrum. With the tilt above 0, it goes the other way.\n\nWith feedback, each echo repeats, quieter each time. An echo keeps the pitch its partial had when it was heard, so a glide or a melody echoes where it was.\n\nWith dry at the time on, the sound itself arrives at the time, instead of at once. The echoes that come sooner lead up to it. With the tilt above 0, the lows below 1 kHz sweep up into the sound, and the highs trail after it.\n\nThe echoes use the second half of the render's partials, and the sound itself keeps the first half. So raise the render's partials for a full sound. Memory is kept for the longest delay, for every partial and every voice.\n\nFor a delay without feedback that spreads the sound out through its spectrum, with a gate that lets attacks through, use the spectral dispersion.",
        inputs: &[
            ("partials", "The partials to echo."),
            ("time", "The delay at 1 kHz, in seconds."),
            (
                "tilt",
                "How the delay bends with frequency. Each octave above 1 kHz multiplies it by 2 to the power of the tilt. Below 0, the highs come sooner and the lows later.",
            ),
            ("feedback", "How much of each echo repeats."),
            ("mix", "How loud the echoes are compared with the partials."),
        ],
        outputs: &[("partials", "The partials, followed by their echoes.")],
        settings: &[
            ("longest", "The longest delay any partial can have, in seconds. This sets how much memory is kept."),
            (
                "dry at the time",
                "Off by default, so the partials pass through at once. When on, they pass through at the time, the delay at 1 kHz, once and without feedback. This keeps twice the memory.",
            ),
        ],
    },
    About {
        name: "pitch changer",
        text: "Moves some of the partials up or down in pitch, so a sound can have the overtones you want instead of the ones the harmonic series gives it.\n\nChoose which partials to move, then set how far. Semitones move them musically: 12 is an octave. Hertz then add a fixed amount to each one, like a frequency shifter.\n\nFor example, a square wave's fifth harmonic is a major third, two octaves up. Choose partial 5 and move it down 1 semitone, and the square has a minor third in it instead. Or choose a bass's upper partials by frequency and move them a quarter tone, for a sour, beating growl.\n\nIf you choose every partial and move it by semitones, the whole sound is transposed and stays harmonic. On a simple wave this sounds clean, because each harmonic is one exact sine, and nothing else has to stay in step with it. Hertz always make a sound inharmonic. A partial that is only partly chosen, at a soft edge, moves only part of the way.\n\nA moved partial keeps its number, so a module after this one still finds it as the same partial.\n\nThe exception is resynthesis in the unnecessarily high-quality model, where one sine is made of several bins. This module moves each bin's frequency but not its phase, so the bins drift apart, the way a cheap pitch shifter smears. To move a whole recording, use the resynthesis module's own pitch instead, which keeps the bins together.",
        inputs: &[
            ("partials", "The partials to move."),
            ("semitones", "How far to move the chosen partials in pitch. 12 is an octave up."),
            ("hertz", "How many hertz to add to each chosen partial, after the semitones."),
        ],
        outputs: &[("partials", "The partials, with the chosen ones moved.")],
        settings: &[],
    },
    About {
        name: "spectral dispersion",
        text: "Delays every partial by its own time, and lets nothing through undelayed. You set the time at the pivot frequency. The slope adds or takes away a number of seconds for each octave away from the pivot, and the curve bends that. With the slope above 0, the lows sound first and the highs after. Below 0, it goes the other way.\n\nA few milliseconds across the spectrum makes a chirp, a zap on every attack, like a disperser. Tens of milliseconds or more spell a sound out through its spectrum, one partial at a time. Unlike a disperser, the times can be seconds long. Unlike the spectral echo, it has no feedback.\n\nWith transients on, attacks cut through. When an attack comes, the partials sound as they arrive, and the delayed ones drop away at once, tails and all. After the attack passes and the hold runs out, the delayed partials fade back in over the release. With transients echoed on, the delay hears the attack too, so it comes again later, smeared through the spectrum like everything else, a ghost of itself. With it off, the attack is heard only once.\n\nWith dry at the time on, the sound itself arrives at the time too, and every partial that comes sooner leads up to it. Set the pivot at the top of the spectrum and the slope above 0, and the whole spectrum sweeps up into the sound: a whipcrack before every note. Set the pivot at the bottom and the slope below 0, and the spectrum falls into it instead. With transients on as well, the gate is heard at the time along with the sound. So each attack lands whole at the end of its own sweep, and the sweep drops away for it. For the same lead-up on any sound, not just partials, use the whipcrack in Rory's specials.\n\nA resynthesis's bins come through whole. A sine made of several bins is delayed as one, because its bins share its frequency, and each delayed partial keeps its phase.",
        inputs: &[
            ("partials", "The partials to delay."),
            ("time", "The delay at the pivot, in seconds."),
            ("pivot", "The frequency where the time is set."),
            (
                "slope",
                "How the delay changes away from the pivot, in seconds per octave. Above 0, higher partials come later; below 0, they come sooner. A delay is never less than 0.",
            ),
            (
                "curve",
                "How the octaves away from the pivot are counted. At 1, each octave counts the same. Above 1, the delay changes little near the pivot and quickly far from it. Below 1, it is the other way round.",
            ),
            (
                "sensitivity",
                "With transients on, how easily an attack opens the gate. At 1, the smallest rise opens it; at 0, nothing does.",
            ),
            ("hold", "With transients on, how long the gate stays open after an attack has passed, in seconds."),
            (
                "release",
                "With transients on, how long the delayed partials take to come back after the gate closes, in seconds.",
            ),
        ],
        outputs: &[
            (
                "partials",
                "The partials as they arrive, or at the time, where the gate lets them through, followed by the delayed ones.",
            ),
            (
                "gate",
                "The gate, from 0 for closed to 1 for open, so the attacks can move anything else. With dry at the time on, it is heard at the time.",
            ),
        ],
        settings: &[
            ("longest", "The longest delay any partial can have, in seconds. This sets how much memory is kept."),
            (
                "transients",
                "Off by default, so everything is delayed. When on, attacks pass straight through a gate, and the delayed partials drop away while it is open.",
            ),
            (
                "transients echoed",
                "On by default, so the delay hears an attack too, and it comes again, delayed. When off, an attack is heard only once, as it came.",
            ),
            (
                "dry at the time",
                "Off by default, so the undelayed partials are heard only where the transients gate lets them through. When on, they are heard whole at the time, the delay at the pivot, with the gate along with them.",
            ),
        ],
    },
    About {
        name: "magnet",
        text: "Pulls every chosen partial towards the nearest of a list of target frequencies. At a strength of 0 nothing moves; at 1 every partial sits on a target.\n\nTargets in semitones follow the note. For example, 0s, 4s, 7s, every 12s snaps a whole spectrum onto a major chord in every octave. That quantizes even noise or a resynthesized recording to harmony. Targets in hertz stay put whatever the note, so you can squeeze a spectrum through fixed resonances, like a formant or the eye of a needle. Between 0 and 1, partials near a target beat against each other as they close in.\n\nNearness is measured in pitch, as you hear it, and partials move evenly in pitch.\n\nWith normalize on, partials pulled onto the same target merge into one as the strength nears 1. The merged partial carries their combined power, so the level stays steady from note to note. With it off, they add together with whatever phases they arrive at, which can give anything from silence to all of them at full strength.",
        inputs: &[
            ("partials", "The partials to pull."),
            ("strength", "How far each partial moves towards its target, from 0, not at all, to 1, all the way."),
            (
                "reach",
                "How far away a target can pull from, in semitones. The pull fades out over one more semitone beyond that. At 96, it pulls from anywhere.",
            ),
        ],
        outputs: &[("partials", "The partials, pulled.")],
        settings: &[
            (
                "targets",
                "The targets, separated by commas. Write semitones above the fundamental as 7s or -12s, and hertz as 440h. Add every 12s to repeat the semitone targets every 12 semitones, up and down; any number works.",
            ),
            (
                "fundamental",
                "What semitone targets count from: the note you play, or partial 1 as it arrives, which follows a stretched or shifted fundamental.",
            ),
            (
                "normalize",
                "On by default. Partials pulled onto the same target merge into one as the strength nears 1, keeping their combined power exactly. When off, they add together with whatever phases they arrive at.",
            ),
        ],
    },
    About {
        name: "lag",
        text: "Makes every partial follow its input slowly. Its level rises at the attack speed and falls at the release speed, and its frequency glides in pitch at the glide speed.\n\nThe spectrum smears over time, so fast changes blur into washes. A partial that stops fades out over the release instead of vanishing, and a new note's partials glide from the last note's.\n\nHold freezes every partial where it is, whatever comes in, holding the sound on one moment. It is a spectral freeze, and it sounds lovely on resynthesis.",
        inputs: &[
            ("partials", "The partials to slow down."),
            (
                "attack",
                "How quickly a partial's level rises, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How quickly a partial's level falls, in seconds, a time constant like the attack. A partial that stops arriving fades at this speed too.",
            ),
            (
                "glide",
                "How long a partial's frequency takes to reach a new one, in seconds, moving evenly in pitch. Unlike the attack and release, this is the time to arrive.",
            ),
            ("hold", "At 0.5 and above, every partial freezes where it is."),
        ],
        outputs: &[("partials", "The partials, slowed down.")],
        settings: &[],
    },
    About {
        name: "compressor (additive)",
        text: "A compressor on each chosen partial separately. Every partial above the threshold is turned down by the ratio, independently of the others. Then all of them are brought back up by the makeup gain.\n\nWith a low threshold and a high ratio, it evens the partials out, raising the quiet ones towards the loud ones, as OTT does to a mix. The result is bright, dense, and forward. It is the spectral compressor's idea made exact: each partial's level is known rather than measured, so there is no smearing and no latency.\n\nA ratio below 1 expands instead, pushing loud partials up and quiet ones down, for a sparser, more resonant sound.",
        inputs: &[
            ("partials", "The partials to compress."),
            ("threshold", "The level above which a partial is turned down, in dB."),
            (
                "ratio",
                "How hard it compresses. At 4, a partial rises 1 dB for every 4 dB it is above the threshold. At 50, it is held at the threshold. Below 1, it expands.",
            ),
            ("knee", "How gradually compression starts around the threshold, in dB."),
            (
                "attack",
                "How quickly a partial is turned down once it goes over, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            ("release", "How quickly it comes back, in seconds, a time constant like the attack."),
            ("makeup", "How far every partial is turned up afterwards, in dB."),
        ],
        outputs: &[("partials", "The partials, compressed.")],
        settings: &[],
    },
    About {
        name: "stack (additive)",
        text: "Unison inside the partials. Every chosen partial becomes several copies, detuned evenly across the detune amount and spread evenly across the stereo field, each starting at its own phase. This gives the thickness of a unison of oscillators within one voice.\n\nUnlike oscillator unison, you can choose where it applies. Thicken the highs and keep the bass as one clean partial, or detune only one band.\n\nEach copy takes its own slot, so the more copies, the fewer partials are kept. With the render's default of 1024, that is 341 partials at 3 copies, and 128 at 8. Copies of partials that aren't chosen are silent.",
        inputs: &[
            ("partials", "The partials to copy."),
            ("detune", "How far the outermost copies are from the partial, in cents."),
            (
                "spread",
                "How far apart the copies sit between left and right. 0 puts them all in the centre; 1 puts the outermost fully to each side.",
            ),
        ],
        outputs: &[("partials", "The copies.")],
        settings: &[("copies", "How many copies of each partial, from 1 to 8."), ("skip unheard", SKIP_UNHEARD)],
    },
    About {
        name: "mix",
        text: "Combines two lists of partials into one, keeping every partial of both, each list at its own level. It takes up to 512 partials from each: the lowest ones each source gives.\n\nEvery partial keeps its number, so a module after this one that chooses by number chooses from both lists alike.\n\nIf you connect two sources to one partials input, they are merged with no levels of their own. Use this module when you want to set each list's level.",
        inputs: &[
            ("a", "The first list of partials."),
            ("b", "The second list of partials."),
            ("a level", "The first list's levels are multiplied by this."),
            ("b level", "The second list's levels are multiplied by this."),
        ],
        outputs: &[("partials", "Both lists as one.")],
        settings: &[],
    },
    About {
        name: "morph (additive)",
        text: "Moves each partial of one list towards the same partial of another. Frequency moves evenly in pitch; level, pan, and phase move in straight lines. At 0 you hear the first list, and at 1 the second. In between is a true blend of the two timbres, partial by partial, rather than a crossfade between two sounds. A partial that only one list has fades in or out where it is.\n\nWith its choosing, the morph happens only where you choose. For example, put a saw into a and a square into b, set the morph to 1, and choose 1 to 2 kHz. The sound is then square-like in that band and a saw everywhere else, with soft edges between.\n\nTo have the morph move by itself, following how a sound changes, use the auto morph.",
        inputs: &[
            ("a", "The list it starts from."),
            ("b", "The list it moves towards."),
            ("morph", "How far each chosen partial moves towards b. 0 is not at all, and 1 is all the way."),
        ],
        outputs: &[("partials", "The morphed list.")],
        settings: &[],
    },
    About {
        name: "vocoder (additive)",
        text: "A vocoder made of partials. The partials of a take on b's spectral envelope: how loud b is at each frequency. The partials stay at a's frequencies, but their levels follow b's. For example, a saw vocoded with a vowel's partials sings the vowel.\n\nFlatten removes a's own envelope first, because a vocoder's carrier should be flat. Then a's partials take b's levels, whatever they were before. At 0, b's envelope is multiplied onto a's levels instead.\n\nWidth sets how closely b's envelope is followed. Narrow follows every one of b's partials; wide follows only its broad shape.",
        inputs: &[
            ("a", "The partials you hear: the carrier."),
            ("b", "The partials whose envelope is applied: the modulator."),
            ("amount", "How much of the effect to apply. 0 is none, and 1 is all of it."),
            ("flatten", "How much of a's own envelope to remove first. 0 is none, and 1 is all of it."),
            ("width", "How broadly b's envelope is smoothed, in octaves."),
        ],
        outputs: &[("partials", "The carrier's partials, at b's levels.")],
        settings: &[],
    },
    About {
        name: "follower",
        text: "Turns partials into control signals, so a spectrum can move the rest of a patch. It reads two things from the chosen partials. The level is the RMS they would have when rendered. The centroid is the frequency their power is centred on, which is what you hear as brightness.\n\nChoose partials 2 to 5 by number, or a band by frequency, and the level follows only them. For example, a filter after the render could open with the second harmonic, or a reverb's mix could follow how bright the sound is. Both outputs move smoothly from frame to frame.",
        inputs: &[("partials", "The partials to read.")],
        outputs: &[
            ("level", "The chosen partials' RMS level, from 0 up."),
            ("centroid", "The chosen partials' centroid, in Hz. It is 0 when nothing is sounding."),
        ],
        settings: &[],
    },
    About {
        name: "render",
        text: "Turns partials into sound. Every chain of additive modules ends with one. Each partial becomes a sine wave at its frequency, level, pan, and phase, and the sines are added together. A partial's level moves smoothly from one update to the next, about 1.3 ms apart at 48 kHz, so nothing steps or clicks.\n\nPartials at or above the ceiling are left out, and so is everything at or above half the sample rate, so additive sound never aliases. The ceiling also works as a perfect brick-wall low pass. Lower it to darken a sound with nothing ringing at the edge.\n\nThe CPU cost is in proportion to the highest partial that sounds.",
        inputs: &[
            ("partials", "The partials to turn into sound."),
            ("ceiling", "The frequency at and above which partials are left out, in Hz."),
            (
                "phase",
                "Phase modulation of the whole sound, in cycles of the fundamental. Each partial moves its number times as far, the same way an oscillator's phase input moves its wave. An LFO here gives vibrato of the wave's position; an oscillator gives PM. Unlike the rest of additive, the sidebands this makes are created in the render, so fast, deep modulation can alias, as it does on sound.",
            ),
        ],
        outputs: &[("audio", "The partials as sound.")],
        settings: &[(
            "partials",
            "How many partials the chain feeding it can hold, from 64 to 8192. The default is 1024. A source on its own rarely needs more than 1024, since that many harmonics reach the top of hearing even from the lowest bass note. What needs more are the modules that multiply partials (the stack, the intervals, and FM) and resynthesis of a full mix. Every voice pays for the partials that sound: about 12 percent of a core for 4096 at 48 kHz.",
        )],
    },
    About {
        name: "pan",
        text: "It places a sound between left and right by turning the other side down. It's a balance control rather than an equal-power pan: at the centre both sides are as they are, and a sound panned fully to one side is exactly as loud on that side as it was in the middle. The near side never gets louder, so a sound panned hard is a little quieter overall than at the centre, where an equal-power pan would keep its loudness the same.\n\nThe pan itself is stereo, the left side of the sound following the left of whatever drives it and the right the right, so a stereo modulator can move the two sides differently. To place a sound by time and tone, as your ears hear it, use the binaural pan.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("pan", "Where the sound sits: -1 fully left, 0 centre, 1 fully right."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "binaural pan",
        text: "It places a sound as a head hears it, rather than by turning one side down. Moved to one side, the sound reaches the far ear a fraction of a millisecond later and duller, in the head's shadow, while the near ear hears it brighter. On headphones it sounds outside your head; on speakers, wider and more natural than a plain pan. Each ear's delay can drift slowly, so the sound meanders a little, as through analog gear.\n\nIt places sounds from the left round the front to the right, but not behind you or above. Summed to mono it combs slightly, as any delay between the sides does; for width that survives mono, use the imager.",
        inputs: &[
            (
                "audio",
                "The sound to place. A stereo sound keeps its sides: the left is heard by the left ear and the right by the right.",
            ),
            (
                "angle",
                "Where the sound is, in degrees: -90 fully left, 0 in front, 90 fully right. Each ear follows its own channel of it.",
            ),
            (
                "head",
                "The head's radius, in centimetres; 8.75 is an average head. A larger head parts the ears further in time, for a wider, exaggerated placing.",
            ),
            (
                "shadow",
                "How much of the head's shadow you hear: 1 as a real head, the far ear dull and the near ear bright; 0 for none, placing by time alone.",
            ),
            (
                "drift",
                "How far each ear's delay wanders, in milliseconds. At 0 the sound is still; around 0.1 it meanders gently; near 1 it swims.",
            ),
            ("drift rate", "About how often the drift changes direction, in hertz."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "envelope follower",
        text: "It's a peak envelope follower: it measures how loud a sound is and gives that out as a modulator, from 0 for silence to 1 at full level. It's how you duck one sound under another (sidechain), open a filter on every drum hit, or build an auto-wah.\n\nIt follows the peaks rather than the average loudness, so with fast times it traces the waveform itself; below a release of about 7 ms it starts following the cycles of low notes rather than their loudness. Its times are time constants, how long it takes to get 63 percent of the way there, as on most compressors and followers, so settings brought from elsewhere mean the same here. It isn't clamped, so a sound peaking above 1 gives a level above 1.",
        inputs: &[
            ("audio", "The sound whose loudness is measured. It is not passed through."),
            (
                "attack",
                "How quickly the level rises as the sound gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            (
                "release",
                "How quickly the level falls as the sound gets quieter, in seconds, a time constant like the attack. Below about 7 milliseconds it starts to follow the individual waves of low notes rather than their loudness.",
            ),
        ],
        outputs: &[("level", "How loud the sound is, from 0 to 1.")],
        settings: &[],
    },
    About {
        name: "macro",
        text: "It's one of the 1024 controls the host can see and automate, as a signal: from 0 to 1, or from -1 to 1 with 0 in the middle, gliding to each new value over 5 milliseconds so nothing clicks. You can set it here as well as in the host, and the patch remembers where it was. It's how a patch's important controls get within reach of host automation or a hardware controller.\n\nTwo macro modules on the same number move together, so one control can reach several corners of a patch.",
        inputs: &[],
        outputs: &[("value", "The macro's value, from 0 to 1, or from -1 to 1 where its range says.")],
        settings: &[
            (
                "macro",
                "Which of the host's 1024 macros this one follows. Two macro modules on the same number move together.",
            ),
            (
                "range",
                "What the macro gives out across the host's travel: 0 to 1, or -1 to 1 with 0 in the middle, so it can push what it modulates both ways. Changing it keeps what every modulation from it gives at each value, and puts the macro back where the patch sits as designed: the middle of -1 to 1, or the bottom of 0 to 1.",
            ),
        ],
    },
    About {
        name: "flow",
        text: "It is a patch within the patch, played as one module. Outside, it shows only its controls, each named, ranged, and described by its maker, in categories of their own: a whole synthesizer behind its own panel, or one knob that does the work of many. Open it to see and change how it is built.\n\nSave it as a flow file to use in other patches; each patch keeps its own copy, which Update flow brings up to date from the file.",
        inputs: &[],
        outputs: &[],
        settings: &[
            ("description", "What the flow is, as its maker describes it."),
            (
                "version",
                "The flow's version, which its maker counts up when it changes. Update flow says the version it came from and the one it goes to.",
            ),
            ("file", "The flow file it was saved to or inserted from, which Update flow reads again."),
            (
                "voicing",
                "How the modules inside play. As its modules: each plays per voice or for all voices by its own voicing. All voices: everything inside plays once for all the voices, as an effect does, and a module that can only be per voice can't go inside. Its own voices makes it a group with a note of its own, whose polyphony settings turn its notes into voices apart from the patch's, so one part can be mono while another is poly; what comes in from outside reaches every voice, and what goes out is their sum.",
            ),
            (
                "oversampling",
                "How many times the host's sample rate everything inside runs at: as the flow around it (off at the top of the patch), off, 2x, 4x, or 8x. A chain of distortions or a feedback loop inside then aliases far less, and crosses back to the host's rate only where its sound leaves. Sound coming in is raised and sound going out lowered by steep halfband filters, a few samples late; anything else coming in is held for each of the faster samples, and anything else going out takes the last of them. Costs as many times the CPU.",
            ),
        ],
    },
    About {
        name: "control",
        text: "It is one of a flow's controls: what the flow shows outside, under its label and category, with the description its maker wrote. Its type says what it carries.\n\nA number is set and modulated from outside and used inside, held to its range. A choice gives the option chosen and, for each option, a level of 1 while it is chosen and 0 otherwise, fading over 5 milliseconds, so each option's modules can be faded in and out: a way to switch whole arrangements of modules. Sound in brings sound into the flow, and out takes sound or any signal out of it.\n\nThree types have no ports. Exposed shows a part of a module inside the flow as it is: an input, a setting, or the whole module, an MSEG's points and all. Wavetable offers a choice of whole wavetables for an oscillator inside; choosing one rebuilds the oscillator, so it can click on a held note. Section names a category of the flow's controls and can show or hide everything in it.",
        inputs: &[
            (
                "value",
                "The number, in the control's unit, that the flow shows outside: set it, nudge it, and modulate it like any parameter.",
            ),
            ("choice", "Which option is chosen, from 1. A modulation steps through the options in turn."),
            ("audio", "What the control passes through."),
        ],
        outputs: &[
            ("value", "The number, held between the control's lowest and highest."),
            ("choice", "The option chosen, from 1."),
            (
                "option #",
                "1 while this option is chosen and 0 otherwise, fading over 5 milliseconds when the choice changes: multiply whatever belongs to the option by it.",
            ),
            ("audio", "What came in, unchanged."),
        ],
        settings: &[
            (
                "type",
                "What the control carries: a number; a choice; sound into the flow; or anything out of it. Exposed shows a part of a module inside the flow as it is. Wavetable offers a choice of whole wavetables for an oscillator inside the flow, with custom last. Section is a category of the flow, by its own category setting, with a description and a condition for everything in it.",
            ),
            ("label", "What the control is called outside the flow; the module's own name when empty."),
            (
                "category",
                "Where the flow shows it: a category, or categories within categories separated by commas, such as Oscillators, Oscillator 2.",
            ),
            (
                "description",
                "What Alt+Space says of it outside the flow. A formula in braces is worked out each time it is said, from the control's value and any other control by its label: {2 ^ value * 20} Hz.",
            ),
            ("unit", "The number's unit, said after it."),
            ("lowest", "The lowest the number goes. Every modulation from it takes this as its bottom."),
            ("highest", "The highest the number goes."),
            ("options", "The choice's options, separated by commas, at most 16."),
            (
                "exposes",
                "The module inside the flow that it shows, by name; for a wavetable control, the wavetable oscillator it picks a table for.",
            ),
            ("tables", "How many tables it holds, from 1 to 16; a new one is a sine."),
            ("table #", "One of the control's tables, by name: load a wavetable into it from a file."),
            (
                "shown by",
                "The label of a choice control in the same flow that decides when this control, or for a section everything in its category, is shown: only while that choice is on one of the options in shown on. Empty, it is always shown.",
            ),
            (
                "shown on",
                "The options of the choice named in shown by, separated by commas, on which this is shown. On any other it is hidden from the tree but keeps its value, its connections, and its host parameter.",
            ),
            (
                "randomized",
                "Whether Randomize rolls this control, as its maker says. A new number or choice is randomized; a new wavetable control is not, as swapping a table can click.",
            ),
            (
                "pinned",
                "Whether the player has pinned this control, which keeps it where it is through every Randomize, whatever its maker says. Kept through Update flow.",
            ),
            (
                "distribution",
                "How Randomize draws the number. Uniform: any value in its range is as likely as any other. Normal: around its mean by its sigma, drawn again until it lands in the range. Hertz, times, and multipliers are drawn in equal ratios, as they are heard.",
            ),
            ("random lowest", "The lowest Randomize draws, in the control's unit; the control's own lowest until set."),
            ("random highest", "The highest Randomize draws; the control's own highest until set."),
            (
                "mean",
                "Where a normal draw centres, as a share of the way from the random lowest to the random highest, counted in octaves for hertz and times: 0.5 is the middle.",
            ),
            (
                "sigma",
                "How widely a normal draw spreads, as a share of the way from the random lowest to the random highest: 0.1 keeps most draws within a fifth of it.",
            ),
            (
                "weights",
                "How likely Randomize is to choose each option, separated by commas, in order: 1, 1, 3 makes the third three times as likely as either other, and 0 means never. An option left out weighs 1, except a wavetable control's custom, which weighs 0.",
            ),
            (
                "fitted",
                "Whether the fitter in the controller chooses this number when the flow is loaded or inserted, and how sure its maker is of where it rests: at low confidence the fit's first tries stray far from it, at high near. It fits within the control's range, or an exposed input's own. For a flow's most telling numbers, ten or so at most.",
            ),
            (
                "chosen",
                "Which table the oscillator plays, or custom, a table of the player's own. Choosing a table puts it into the oscillator whole, replacing what it had.",
            ),
            (
                "part",
                "The input or setting of the exposed module it shows, by name; empty, the whole module, points and all for an MSEG.",
            ),
        ],
    },
    About {
        name: "autostack",
        text: "It is a metamodule: it plays so many copies of each module it applies to, and gives no signal of its own. Hold Shift from it to a module, or from the module to it, to apply it to that module; what it applies to is listed inside its meta out. Every copy hears the module's inputs and settings, so you still set one module.\n\nSerial plays each module's copies in a row, each hearing the one before: eight all-pass filters for a disperser, or four of a filter for a steeper one. It is what a module's own autostack setting does, for as many modules as you like at once.\n\nAlternating serial takes modules that feed one another, a filter into a saturator say, and plays the pair in turn, so many times over: filter, saturator, filter, saturator. That is how to build your own filter with a saturation stage after every pole.\n\nParallel plays the copies side by side, each hearing what the first would, and adds them together; parallel average takes their mean instead, so the level stays where it was. Modules that feed one another are copied as a whole, each copy its own chain.\n\nIdentical copies side by side are only louder, so its functions tell the copies apart. Set how many functions it has, type a formula for each, and connect a function's output to any input of a module it applies to: that input is then multiplied, for each copy, by the formula's value there. In a formula, k is the copy, from 1, and m is which module this is, from 1 in the order the sound goes through them. A pitch times 2 ^ ((k - 1) / 12) puts each copy a semitone above the last; a cutoff times k makes a bank of filters at the harmonics; a delay time times 1 + 0.1 * k smears an echo.",
        inputs: &[],
        outputs: &[(
            "function #",
            "The function's value for each copy, to connect to an input of a module the autostack applies to, which it multiplies. Connected to anything else, it is 1 and changes nothing.",
        )],
        settings: &[
            ("count", "How many copies of each module it applies to are played, from 1, the module alone, to 64."),
            ("functions", "How many functions it has, from none to 8. Each has a formula and an output."),
            (
                "function # formula",
                "What the function is for each copy: a formula of k, the copy, from 1 to the count, and m, the module, from 1 in the order of the sound. 1 changes nothing.",
            ),
            (
                "mode",
                "How the copies are joined. Serial: each module's copies in a row. Alternating serial: modules that feed one another, in turn, so many times over. Parallel: side by side, added together. Parallel average: side by side, their mean.",
            ),
        ],
    },
    About {
        name: "compander",
        text: "It is a metamodule: it compresses sound as it enters the modules it applies to and expands it again as it leaves them, and gives no signal of its own. Hold Shift from it to a module, or from the module to it, to apply it to that module; what it applies to is listed inside its meta out.\n\nThe modules between hear the sound with its quiet parts brought up and its loud parts brought down. Whatever they add, the hiss of a tape, the steps of a bit crusher, the grit of a short delay, is pushed back down with the quiet parts as the sound is expanded, which is how tape noise reduction works. And whatever they do by level, a distortion or a waveshaper, they do more evenly to loud and quiet notes alike, while the notes come out as loud or quiet as they went in.\n\nThe expander follows the sound that reaches it, not the compressor's own gain, so if the modules between change the level, that change is expanded too: a reverb's tail falls away faster, and a filter's cut is deepened. Modules it applies to that feed one another are compressed once going in and expanded once coming out.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "ratio",
                "How hard it compresses and expands, from 1, not at all, to 8. At 2, every 2 dB of level coming in is 1 dB between, and 2 dB again going out.",
            ),
            (
                "attack",
                "How fast its level followers rise, a time constant in seconds: 0.001 is a millisecond. Shorter catches the start of a note sooner.",
            ),
            (
                "release",
                "How fast its level followers fall, a time constant in seconds. Shorter follows the sound more closely and distorts low notes more; longer is smoother and lets more of what was added be heard after a loud sound.",
            ),
        ],
    },
    About {
        name: "oversampler",
        text: "It is a metamodule: it runs the modules it applies to at 2, 4, or 8 times the host's sample rate, and gives no signal of its own. Hold Shift from it to a module, or from the module to it, to apply it to that module; what it applies to is listed inside its meta out.\n\nDistortion, hard sync, fast modulation, and anything else that makes frequencies above what the rate can hold fold them back down as aliasing: harsh, out-of-tune tones. At a higher rate there is room for them, and they are filtered away where the sound comes back to the host's rate. Modules it applies to that feed one another run as one stretch at the higher rate, the sound raised once going in and lowered once coming out, so apply it to a whole chain rather than to its parts. Modulation at the rate of sound, FM, wants it applied to the modulator too.\n\nIt costs as many times the processor as it oversamples. A module inside an oversampled flow as well runs at the higher of the two.",
        inputs: &[],
        outputs: &[],
        settings: &[(
            "oversampling",
            "How many times the host's sample rate the modules it applies to run at: 2x, 4x, or 8x.",
        )],
    },
    About {
        name: "undersampler",
        text: "It is a metamodule: it runs the modules it applies to at a fraction of the host's sample rate, and gives no signal of its own. Hold Shift from it to a module, or from the module to it, to apply it to that module; what it applies to is listed inside its meta out.\n\nEach module it applies to is built for the lower rate and run once in so many samples, its output held between. Without antialiasing it is a sample-rate reducer for whatever it applies to: an oscillator, a filter, or a reverb running at 6 kHz, with the folded-back tones and the stepped edge of an early sampler. With antialiasing, gentle, steep, or brickwall, the sound is low-passed coming in and going out, so it is only duller, losing what is above the lower rate's reach; that is also a way to run a costly module for a fraction of its cost where its top end is not needed. Pitches and times stay as they are set.\n\nModules it applies to that feed one another run as one stretch at the lower rate. A module that is oversampled, by a flow or an oversampler, is not undersampled.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "divide by",
                "What the host's sample rate is divided by, from 2 to 64: at 48 kHz, 4 runs the modules it applies to at 12 kHz, and 8 at 6 kHz.",
            ),
            (
                "antialiasing",
                "How sound is low-passed as it enters and leaves the modules it applies to. Off, it is taken and held as it stands: frequencies above half the lower rate fold back, and the held steps ring above it. Gentle is smooth and rings least, but lets a little fold back near the top and dulls the top third. Steep cuts far harder and keeps more of the top. Brickwall keeps nearly everything below half the lower rate and cuts as hard, at the cost of ringing at its edge, which you may hear as a faint whistle on sharp sounds.",
            ),
        ],
    },
    About {
        name: "time multiplier",
        text: "It is a metamodule: it changes how other modules keep time, and gives no signal of its own. Hold Shift from it to a module, or from the module to it, to apply it to that module; what it applies to is listed inside its meta out. Every rate of a module it applies to in hertz is multiplied by its multiplier, and every time in seconds, milliseconds, or beats divided by it. At 2, an LFO runs twice as fast and an envelope takes half as long; at 0.5, the other way. A pitch is not a time, so oscillators that follow the keys stay in tune.\n\nThe multiplier is an input like any other: set it, automate it, or modulate it. Modulated for each voice, by the key or the velocity, it shortens the envelopes of high or hard notes, as a DX7's rate scaling does. It may even be moved by a module it applies to, an LFO that speeds itself up.\n\nA time that sizes memory, as a delay's longest time does, is not changed, so a delay slowed far enough is held to its longest. Several multipliers may apply to one module, and they multiply.",
        inputs: &[(
            "multiplier",
            "How many times as fast the modules it applies to are played: 1 leaves them as they are, 2 doubles every rate and halves every time, 0.5 halves every rate and doubles every time. Heard from a 1024th to 1024.",
        )],
        outputs: &[],
        settings: &[],
    },
    About {
        name: "morph",
        text: "It is one position that moves many things, each along a path of its own. Each target holds a value for each of up to eight snapshots, spaced evenly from the first at 0 to the last at 1, and gives out its value at the position straight into whatever it is connected to, in that input's units. Modulate the position to sweep the whole set at once: one knob for a growl that moves a filter, a drive, and a warp, each as you drew it.\n\nA target can move between snapshots in a straight line, or exponentially, in equal ratios, which suits hertz and times. Connecting a target copies the input's value into every snapshot and rests the input at 0, so nothing changes until you change a snapshot.",
        inputs: &[("position", "Where the morph is, from 0 at the first snapshot to 1 at the last.")],
        outputs: &[("target #", "The target's value at the position, in the units of what it is connected to.")],
        settings: &[
            ("snapshots", "How many snapshots, from 2 to 8, evenly spaced along the position."),
            ("targets", "How many targets the morph moves, from 1 to 16."),
            ("target # snapshot #", "The target's value at this snapshot."),
            (
                "target # space",
                "How the target moves between snapshots. Straight, in equal steps, suits decibels, semitones, and plain numbers. Exponential, in equal ratios, suits hertz, times, and multipliers, so equal moves are heard as equal steps.",
            ),
            ("target # unit", "The unit its values are said in."),
        ],
    },
    About {
        name: "round robin",
        text: "It counts the notes played on the whole instrument and gives each note a step of its own, in turn or at random, held for as long as that note sounds. With two steps in turn, alternate notes get 0 and 1: switch between two timbres, or pan notes left and right in turn, the way a round robin varies a sampled instrument.",
        inputs: &[],
        outputs: &[(
            "step",
            "The step of this voice's note, from 0 for the first to 1 for the last, evenly spaced between.",
        )],
        settings: &[
            ("steps", "How many steps it counts through, from 2 to 128."),
            (
                "order",
                "How each note's step is chosen. In turn counts through the steps and starts again. At random picks any step for each note.",
            ),
        ],
    },
    About {
        name: "flip-flop",
        text: "It jumps between -1 and 1 each time its trigger opens, so it flips at half the rate of whatever drives it. Fed a square wave, it gives a square an octave lower, which is how classic synthesizers made their sub-oscillators; fed a clock or a gate, it halves it, opening every other time.\n\nIts jumps are smoothed by polyBLEP, as the basic waves oscillator's are, so it doesn't alias and is clean enough to be heard as sound. The price is one sample of delay.",
        inputs: &[("trigger", TRIGGER)],
        outputs: &[(
            "audio",
            "The output, jumping between -1 and 1. It runs one sample late, which lets it smooth each jump.",
        )],
        settings: &[(
            "retrigger",
            "When a note sends it back to -1. Every note does so for each note. First note does so only for a note played after silence. Free running never does.",
        )],
    },
    About {
        name: "Lorenz",
        text: "It's the Lorenz attractor, the classic system of chaos theory, run in real time. Its three outputs wander endlessly and smoothly, never repeating and never running away: x swings between two sides, lingering on each before crossing at irregular moments; y moves much like x, a little ahead; z rises and falls in loops without crossing sides.\n\nSlow, it's an LFO that never loops, for organic drift; very fast, it becomes a chaotic, buzzing tone. It's global to begin with and notes don't restart it; made per voice, every note wanders its own way.",
        inputs: &[(
            "speed",
            "How fast the system runs. At 1 it swings from one side to the other about once a second; doubling it doubles the pace.",
        )],
        outputs: &[
            (
                "x",
                "The system's first value, from about -1 to 1. It swings between two sides, lingering on each before jumping across.",
            ),
            ("y", "The system's second value, from about -1 to 1. It moves much like x, a little ahead of it."),
            ("z", "The system's third value, from about -1 to 1. It rises and falls in loops, without crossing sides."),
        ],
        settings: &[],
    },
    About {
        name: "comparator",
        text: "It gives out 1 while one signal is at or above another, and 0 once it falls clearly below, by a margin you set, so it doesn't chatter when the two are close. That margin is called hysteresis, and a comparator with it is often called a Schmitt trigger.\n\nIt turns any signal into a gate: open whenever an LFO is above a level, or whenever one sound's level is above another's.",
        inputs: &[("a", "The signal being compared."), ("b", "The level it is compared against.")],
        outputs: &[("out", "1 while a is at or above b, and 0 once a falls more than the hysteresis below b.")],
        settings: &[(
            "hysteresis",
            "How far a must fall below b before the output turns off again. A little keeps a noisy signal near b from flickering.",
        )],
    },
    About {
        name: "logic gate",
        text: "It combines two gates: and, or, xor, or simply the first, any of which can be inverted, giving nand, nor, xnor, and not. It gives out 1 or 0. The list offers each of the seven as its own entry under gates.\n\nEach input counts as open at 0.5 and above, and closed only once it falls below 0.45, so a signal wobbling around the middle doesn't make it flicker. Use it to build rhythms from simpler ones, or to open something only when two conditions both hold.",
        inputs: &[("a", GATE_A), ("b", GATE_B)],
        outputs: &[("out", "The result, 1 or 0.")],
        settings: &[
            (
                "operator",
                "How the two gates are combined. And is 1 when both are open; or, when either is; xor, when exactly one is. A passes on the first gate alone, which is useful with invert.",
            ),
            (
                "invert",
                "When on, the output is turned over: and becomes nand, or becomes nor, xor becomes xnor, and a becomes not a.",
            ),
        ],
    },
    About {
        name: "arithmetic",
        text: "It does simple arithmetic on signals: the smaller or larger of two, their difference, the absolute value of one, or a crossfade between two. The list offers each as its own entry. Its output is sound, so it works on audio as well as on modulators.\n\nOn signals between 0 and 1, min and max behave as a soft and and or: min to limit one modulation by another, max to let whichever is higher win. On sound, the absolute value is a full-wave rectifier, which puts the pitch up an octave.",
        inputs: &[
            ("a", "The first signal."),
            ("b", "The second signal."),
            ("mix", "How far the crossfade has gone from a to b, from 0 for only a to 1 for only b."),
        ],
        outputs: &[("out", "The result.")],
        settings: &[(
            "operator",
            "What is done. Min gives the smaller of a and b, and max the larger; on signals from 0 to 1, min works like a soft and, max like a soft or. Difference gives a minus b. Absolute value gives a without its sign. Crossfade blends from a to b by the mix.",
        )],
    },
    About {
        name: "formula",
        text: "It gives out a formula of its input. You type a formula of x, such as x ^ 2 or 0.0001 * 100 ^ x, and the output is that formula of whatever comes in.\n\nUse it to bend a straight modulation into a curve: a velocity curve, or a number that should change a hundredfold across the keyboard, as a piano's inharmonicity does. To bring a key or velocity to 0 to 1, modulate x with a minimum of 0 and a maximum of 1; the output then declares the formula's lowest and highest over its range, so a modulation from it knows its ends too.\n\nWhere the formula has no finite answer, as the square root of a negative has none, the output is 0.",
        inputs: &[
            (
                "x",
                "What the formula is a formula of, taken as it is. Modulate it from 0 to 1 to bring a key or a velocity into the range.",
            ),
            (
                "reset",
                "Clears the memory each time it rises through 0.5: a square LFO, a gate, or a counter here empties it in time.",
            ),
        ],
        outputs: &[(
            "out",
            "The formula of x. With a range of -1 to 1 or 0 to 1 and no memory, x is held to the range, so the output stays within the formula's lowest and highest; with any, or with a memory, it is not held.",
        )],
        settings: &[
            (
                "formula",
                "The formula of x, written as the wavetable and MSEG formulas are: x ^ 2 and sqrt(x) for velocity curves, 1 - x to turn it over, if(x < 0.5, 0, 1) for a switch, 0.0001 * 100 ^ x for a piano's inharmonicity across the keyboard. The snippets beside the box have these.",
            ),
            (
                "range",
                "What x runs over: -1 to 1, or 0 to 1, with the ends held beyond them; or any, where the formula is worked out live for whatever comes in, a key as a key or a frequency in hertz, at a little more cost. The output declares the formula's lowest and highest over the range, or -1 to 1 for any, so choose the range the input will use.",
            ),
            (
                "memory",
                "What the function remembers of what it has given. Off remembers nothing. Max gives the highest the formula has reached since it was last reset, and min the lowest: the hardest note of a phrase, or the furthest a wheel has been pushed. Formula lets the formula hear what it gave the sample before as m: max(x, m * 0.9995) is a peak that falls away, m + (x - m) * 0.01 smooths, and m + x counts up.",
            ),
            (
                "reset",
                "When the memory is cleared. Each note: when a note begins on its voice. All notes released: when a note begins with no key held before it, so a joined-up phrase shares one memory. Reset input: when that input rises.",
            ),
        ],
    },
    About {
        name: "DSP code",
        text: "It runs a program you type, once for every sample of sound. Use it to learn DSP by writing filters, oscillators, delays and distortions from their equations, or to try an idea out before it has a module of its own.\n\nEach line gives a variable a value. y = y + 0.1 * (x - y) is a gentle low pass: at each sample, y moves a tenth of the way to x. A variable's past is written as a textbook writes it: y[n-1] is y one sample ago, and x[n-2] is x two samples ago. So a difference equation from a book can be typed much as it is printed.\n\nYou declare the variables in the settings: how many there are, then each one's name, kind and type. The kind says where the variable lives. An input is a port that sound or modulation comes into. An output is a port the module gives out. A state stays inside the module and is remembered from one sample to the next. A name you give a value without declaring it is a scratch value, worked out afresh each sample and forgotten.\n\nThe type says what the variable does by itself, and there are twenty. Some remember: history, delay line and array. Some keep a value in bounds as you assign it: phase, clamped, wrapped, folded, saturated and whole. Some move by themselves over time: smoothed, slewed, decaying, timer, integrated and differentiated. Some make or measure a signal: trigger, noise and measured. Complex holds a complex number. Each type is a few lines of DSP you would otherwise write by hand, and the description of the type setting says what those lines are. So you can use a type first, and write it yourself once you want to know how it works.\n\nThe language is the formula language of the wavetable editor, a statement to a line. sr is the sample rate, and pi, tau and e are the numbers. The functions include sin, cos, tanh, exp, ln, sqrt, abs, floor, frac, min, max, clamp, lerp, db, and if(test, then, otherwise). y += x adds to y, and -=, *= and /= work likewise. # begins a comment. for k in 0..4, some lines, and end repeat those lines with k as 0, 1, 2 and 3. fn name(a, b), some lines, return and a value, and end define a function, so a filter written once can be used many times.\n\nEvery variable can have a unit, such as hz, seconds or radians. The units are checked as the code is compiled, as physics has them. hz cannot be added to seconds, and sin takes radians, so forgetting tau is caught before you hear it.\n\nThe inspector, Alt+E, is how you find out what your code is doing. Each variable you set to be watched has its value, lowest and highest, mean, RMS, peak and zero crossings kept as the code plays. It also counts the values that were not a number or were infinite, which is how you find where a filter you wrote is blowing up.\n\nThe code runs once for each side, left and right, each with a memory of its own, unless the channels are set to together. It can be oversampled, and sr is then the higher rate. A second piece of code, the spectrum, works on the sound's frequency bins rather than its samples. A code module is saved as a .ccm file and loaded from one, and #! use and a name lends the code the functions of a .ccm file beside the code's own file or in the library folder.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "code",
                "The program, a statement to a line, or several separated by semicolons. A state or an output read before a line gives it a value is what it was the sample before, so phase = frac(phase + 440 / sr) turns. v[n-k] is v so many samples back, within its history; a delay line may also be read at a place that moves, d[n - t]. Code that does not compile is refused with the line and why; code that a change to the variables breaks is kept, says why here, and is silent until it is fixed. A function, fn lowpass(s, x, c), then s = s + c * (x - s), return s, and end, each on its own line, is put in place wherever it is called; it reads its values, what it gives values to, and the module's variables, and a variable given it by its name alone is that variable, so lowpass(a, x, 0.5) keeps its memory in the state a. A complex state z is read as z, z.re, and z.im: z = z * polar(0.999, tau * 440 / sr) + x rings at 440 Hz, and cis, complex, conj, exp, re, im, abs, and arg make and take complex numbers.",
            ),
            (
                "spectrum",
                "Code run on the sound's spectrum: every output of the code above is cut into windows, each transformed, and this runs once for each bin of each window, from the lowest. A bin is read as bin, its number; f, its frequency in hz; mag, its size, where a sine of amplitude 1 reads 1; and phase, in radians; and channel is 0 for the left and 1 for the right, so that each side may go its own way. Give mag and phase new values and the bin goes back changed: mag = if(f < 1000, mag, 0) is a steep low pass, mag = mags[bin] * 0 + mag the sound as it is. mags[k] and phases[k] are the whole window's, so a bin may hear those above it; mag[n-1] is the bin below. States and arrays here are the spectrum's own, kept from bin to bin and window to window, so prev[bin] is that bin as it was in the window before. The module's inputs are held for each window. A spectral chorus moves each bin's phase by a slow wave of its own; a bin's own seed is frac(sin(bin * 12.9898) * 43758.5453). Empty, there is no spectrum, and nothing is late.",
            ),
            (
                "window",
                "How many samples each window of the spectrum holds. Larger windows hear frequencies more finely, a bin every sr / window hertz, and smear what changes quickly, so attacks blur into atmosphere; smaller ones keep attacks sharp and hear frequency coarsely. The sound comes out a window and a quarter late at an overlap of 4, 2048 and 512 samples being some 53 ms at 48 kHz.",
            ),
            (
                "sections",
                "What the spectrum's code runs on. Bins: every bin of the window, evenly spaced, sr / window hertz apart, so an octave low down has a few and one high up a great many. Bands: bands of so many to an octave, evenly spaced as the ear hears them, ten octaves from 20 Hz to 20480, what is below and above heard in the lowest and highest; the code runs once for each band, reading band, its number from 0, f, its centre, and mag, its level, where a sine of amplitude 1 reads 1, and whatever it makes of mag and phase is done to every bin in the band: mag = mag * 0.5 halves it, phase = phase + 1 turns it by a radian.",
            ),
            (
                "bands per octave",
                "How many bands the spectrum's code runs on to an octave, where its sections are bands: 1 an octave each, 3 a third of an octave, as a graphic equaliser has, 12 a semitone. A band holds the bins whose frequencies fall in it, so with a small window the lowest bands may hold none.",
            ),
            (
                "overlap",
                "How many windows of the spectrum overlap: a new one every window over this many samples. More is smoother, above all where bins are changed a great deal, and costs as many times more.",
            ),
            (
                "variables",
                "How many variables the code has. A new one is a state called v and its number; the last are taken away first.",
            ),
            (
                "oversampling",
                "Runs the code at 2, 4, or 8 times the sample rate, the inputs raised and the outputs brought back down by steep filters, so that what a nonlinear line makes above half the sample rate is taken away rather than folding back down as aliasing. sr is then the higher rate, and a history counts its samples. None by default.",
            ),
            (
                "channels",
                "Apart: the code runs once for each side, left and right, each with its own states, and reads an input as x. Together: it runs once for both, and reads and gives each input and output as two, x.left and x.right, its states shared, for mid and side, crossed feedback, and anything else that hears both sides at once.",
            ),
            (
                "seed",
                "Where rand's numbers begin. rand gives a number from -1 to 1, drawn afresh each time the code works it out, the same sequence every time the patch plays from the same seed, and begun again when the code's memory resets. Each voice, each side, and each channel of the spectrum draws its own, so voices and sides differ; another seed, other numbers.",
            ),
            (
                "reset",
                "When every state and history goes back to 0. Each note: when a note begins on its voice. All notes released: when a note begins with no key held before it. Never: the code rings on through every note, as a global effect's tail should.",
            ),
            (
                "library",
                "The files of functions the code uses by #! use, kept with the patch so that it plays where the files are not. Not shown: it is made as code is sent, from the code's own folder and the library folder.",
            ),
            (
                "variable # name",
                "What the code calls it: letters, digits, and _, beginning with a letter. As an input or an output, it is also the port's name.",
            ),
            (
                "variable # kind",
                "Input: what comes into the module, read only. State: kept from sample to sample, inside the module. Output: a state the module gives out.",
            ),
            (
                "variable # type",
                "What the variable does by itself. Each type has settings of its own, which are shown below once it is chosen; the settings of the other types are kept and hidden.\n\nNumber: a plain value. An input is what comes in now. A state or an output keeps what you last gave it, so reading it before a line assigns it gives its value from the sample before, and y[n-1] reads the same. That alone is enough for feedback: y = y + 0.1 * (x - y).\n\nHistory: remembers its last so many samples, by its history setting. v[n-1] is one sample back and v[n-k] is k back, k a whole number written in the code. An input needs this type to be read even one sample back. FIR filters and biquads are made of it: y = 0.5 * x + 0.5 * x[n-1] is the mean of two samples, the simplest low pass.\n\nDelay line: a history that can also be read at a place that moves, and between samples. d[n - t] is d as it was t samples ago, where t is anything the code works out, such as a time in seconds multiplied by sr. Its interpolation setting says how it is read between two samples. It is the type for echoes, comb filters, chorus, flangers and plucked strings: d = x + 0.5 * d[n - t] is a comb with feedback.\n\nPhase: a state or an output kept from 0 up to 1, wrapping round as you assign it. With f an input in hz, ph = ph + f / sr goes through one cycle f times a second, and sin(tau * ph) is then a sine at f. It is the heart of an oscillator, and is the same as writing frac yourself. It is measured in cycles, so sin(ph) without tau is refused.\n\nSmoothed: glides to what you assign it rather than jumping. It is a one-pole low pass, the simplest filter there is: at each sample it moves a fixed fraction of the distance left. Its time is how long it takes to go 63 percent of the way. A smoothed input glides to whatever comes in, which stops a stepped control from clicking. With a release different from its time, it falls at another speed than it rises, so env = abs(x) is an envelope follower.\n\nArray: a state of many places, by its length, read as a[k] and written as a[k] = value. Places are counted from 0 and wrap round, so the place after the last is the first. Use it for a filter's coefficients, a table of your own, or a buffer you read and write wherever you like. It can be read between its places by its interpolation, and can have rows and columns, read as m[i, j]. Each place can behave as another type does, by its elements setting. Only a state can be an array, and the inspector cannot watch one.\n\nClamped: held between its low and its high as you assign it, or as it comes in. Past an end, it stays at the end. On sound this is a hard clip, the harshest distortion; on a control it is a safety limit.\n\nWrapped: kept between its low and its high by wrapping round, so a value past the high comes back in at the low. A phase is a wrapped value from 0 to 1. Use it for angles, and for positions that go round.\n\nFolded: kept between its low and its high by turning back at the ends, as a ball bounces between two walls. y = 3 * x on a folded output is a wavefolder: the louder the sound, the more times it folds and the brighter it gets.\n\nSaturated: bent smoothly towards its limit by its curve, as tape and valves do. Quiet sound passes almost unchanged, and loud sound is squashed. Tanh is the classic soft clip.\n\nWhole: rounded to a whole number as you assign it, by its rounding, and wrapped back to 0 at its modulo where it has one. Use it for a counter of steps: step = step + t with a modulo of 8 counts from 0 to 7, round and round.\n\nSlewed: a state or an output that moves towards what you assign it at a limited speed, by its rise and fall, in its unit a second. Unlike a smoothed value, it moves in a straight line and arrives exactly. It turns a gate into a ramp, and makes a glide whose time depends on how far it has to go.\n\nDecaying: a state or an output that falls towards 0 by itself, losing 63 percent of its value in its time, from whatever you assign it. This is exponential decay, the way a struck or plucked thing dies away. env = max(env, gate) jumps to 1 with a gate and falls away once the gate ends.\n\nTimer: a state or an output that counts up by itself, in seconds, or in samples where that is its unit. Assign it 0 to begin it again: t = if(trig, 0, t) is the time since the last trigger.\n\nIntegrated: a state or an output you assign a rate, which reads as all of it added up so far. This is the integral of calculus, done a sample at a time: at each sample it adds the rate divided by sr. Assigned a frequency in hz, it reads in cycles, which is how a frequency becomes a phase. With a time, it leaks back towards 0; at 0 it never leaks. It is given its value with = alone.\n\nDifferentiated: a state or an output you assign a value, which reads as how fast that value is changing, a second. This is the derivative: this sample's value minus the last one's, multiplied by sr. On sound it is a gentle high pass, rising 6 dB an octave, and its numbers are large, so turn them down. On a control it is the control's speed. It is given its value with = alone.\n\nTrigger: an input that reads 1 for the one sample at which it crosses its threshold, and 0 the rest of the time. Its edge chooses whether that is going up, going down, or either. held = if(t, x, held) is a sample and hold, and count += t counts. Only an input can be a trigger.\n\nNoise: a state or an output that is a new random value at each sample. The code only reads it. Its distribution chooses uniform, Gaussian, pink, brown, or a slow walk between a low and a high.\n\nMeasured: a state or an output you assign once a sample, which reads as a measurement of the last so many values it was given, by its length: their mean, RMS, least or greatest, by its statistic. A mean over a length is a moving average, which is itself a low pass filter. As a peak, it holds the greatest size and lets it fall away over its time, as a meter does.\n\nComplex: a complex number, kept as two states, z.re and z.im, and read and assigned as one, z. Multiplying by polar(r, angle) turns it by the angle and scales it by r, so z = z * polar(0.999, tau * 440 / sr) + x is a resonator ringing at 440 Hz. This is what a filter's pole is. Only a state can be complex, so give its parts to outputs, as y = z.re, and the inspector cannot watch one.",
            ),
            (
                "variable # history",
                "How many samples back a history or a delay line reaches, at the code's rate: 48000 is a second at 48 kHz.",
            ),
            (
                "variable # interpolation",
                "How a delay line or an array is read between its samples. None: the whole sample before, which steps as the place moves. Linear: a straight line between the two either side. Cubic: a curve through four, smoother still. An array wraps round as it is read between its last place and its first, and one of rows and columns is read a straight line each way.",
            ),
            (
                "variable # time",
                "How long a smoothed value takes to glide 63 percent of the way to where it is going, rising, in seconds; a decaying value or a peak to fall 63 percent of the way to 0; an integrated value to leak 63 percent of itself away, or never at 0.",
            ),
            (
                "variable # release",
                "How long a smoothed value takes to glide 63 percent of the way down, in seconds, where it is to fall at another speed than it rises, as an envelope follower does: a short time and a long release follow a sound's peaks. As long as the time, it follows the time.",
            ),
            (
                "variable # low",
                "The lowest a clamped, wrapped, or folded value is kept at, or a walk of noise goes to.",
            ),
            (
                "variable # high",
                "The highest a clamped, wrapped, or folded value is kept at, or a walk of noise goes to.",
            ),
            (
                "variable # curve",
                "How a saturated value bends towards its limit. Tanh: the gentlest, never quite reaching it. Cubic: reaches it and goes flat. Sine: the same, rounder. Hard: held there, a hard clip.",
            ),
            ("variable # limit", "The most a saturated value reaches, either way from 0."),
            (
                "variable # rounding",
                "How a whole value is rounded: to the nearest whole number, down, up, or towards 0.",
            ),
            (
                "variable # modulo",
                "Where a whole value wraps back to 0, as a step sequencer's step does: 8 counts 0 to 7. 0 never wraps.",
            ),
            ("variable # rise", "How fast a slewed value may rise, in its unit a second."),
            ("variable # fall", "How fast a slewed value may fall, in its unit a second."),
            (
                "variable # edge",
                "When a trigger reads 1: rising, the sample its input goes above the threshold; falling, the sample it goes back below; either, both.",
            ),
            (
                "variable # threshold",
                "What a trigger's input crosses to fire: 0.5 for a gate, 0 for the zero crossings of a sound.",
            ),
            (
                "variable # distribution",
                "What noise is drawn from. Uniform: every value from -1 to 1 alike, as rand. Gaussian: the bell curve, now and then beyond 1. Pink: falling 3 dB an octave, even to the ear. Brown: falling 6 dB an octave, a rumble. Each of these about as loud as rand. Walk: wandering between the low and the high, at most the speed a second.",
            ),
            ("variable # speed", "How far a walk of noise may move in a second, at most."),
            (
                "variable # statistic",
                "What a measured value measures of its last so many values: their mean, their RMS, the least, the greatest, or a peak, the greatest size held and falling away over its time, as a meter's.",
            ),
            (
                "variable # unit",
                "What the code reads it in: none, a plain number; hz; seconds; samples; db; a gain; semitones; cycles; radians; metres; or metres per second. Values are checked as the code is compiled, as physics has them: hz times seconds is cycles, and hz cannot be added to seconds; tau times cycles is radians, and sin and cos take radians, so sin(phase) is refused for sin(tau * phase); a length over a speed is a time. A level in db meeting a gain is taken as the gain it is, and each such conversion is listed. An integrated value is given its unit a second, and a differentiated one its unit times seconds.",
            ),
            (
                "variable # given in",
                "What an input comes in, where it may come in another unit than the code reads it in. Semitones read in hz is a pitch, which a modulation moves evenly in pitch; db read as a gain is a level, which moves evenly in loudness; milliseconds are read as seconds; octaves, semitones, or cents as a ratio of frequencies, and cents as semitones; degrees as cycles or radians, and each of those as the other; centimetres and millimetres as metres.",
            ),
            (
                "variable # key tracking",
                "How far an input come in semitones and read in hz follows the note: at 1 it counts its semitones from the note the voice plays, so 0 is the note and 12 an octave above; at 0 from the A at 440 Hz.",
            ),
            (
                "variable # length",
                "How many places an array has, from 0: a[0] is its first, and a place past its last wraps round to its first, so a[k + 1] at the end is a[0]. With more than one column, how many rows. For a measured value, how many of its last values it measures.",
            ),
            (
                "variable # columns",
                "How many places each of an array's rows has. 1 is an array of one row; more make it rows and columns, read and given as m[i, j], each wrapping round within its own, so that a wavetable's frames may be its rows.",
            ),
            (
                "variable # elements",
                "What each of an array's places is as it is given a value: a number, or a phase, clamped, wrapped, folded, saturated, whole, smoothed, or slewed, as a variable of that type is, with that type's settings. An array of phases is a bank of oscillators.",
            ),
            (
                "variable # values",
                "What an array's places begin as, and go back to when it is reset: numbers separated by commas, such as 0.5, 0.25, 0.25 for a filter's coefficients, row by row. Places past the last are 0.",
            ),
            (
                "variable # watch",
                "Whether the inspector watches it: Alt+E on the module opens the inspector, where each variable watched has its value now, lowest and highest, mean, standard deviation, RMS, peak, zero crossings, and how many of its values were not a number, kept as the code plays. Watching costs a little time each sample.",
            ),
            (
                "variable # range",
                "What an output declares it runs over, -1 to 1 or 0 to 1, so that a modulation made from it knows its ends. Nothing holds it there.",
            ),
        ],
    },
    About {
        name: "lookup table",
        text: "It looks its input up in a table of entries and gives out the matching entry's value: the table for steps, as the function is the formula for curves. It can take the nearest entry, the entry at or below, or a straight line between entries, and the entries can be typed in any order.\n\nEach entry's in and out are inputs, so a macro or a sequencer can move them while the patch plays. Fed a pitch in semitones, entries at the notes of a scale make a pitch quantizer; entries at velocities make velocity layers; entries at keys make key splits; entries at drum keys, with a sampler's start points as their outs, make a drum map.",
        inputs: &[
            ("in", "The signal to look up, taken as it is."),
            ("entry # in", "Where this entry is: the input value it stands for."),
            ("entry # out", "What the map gives for this entry."),
        ],
        outputs: &[("out", "The entry found for the input. It declares the lowest and highest of the entries' outs.")],
        settings: &[
            (
                "entries",
                "How many entries there are, from 1. A new one is added after the last; one taken away is forgotten.",
            ),
            (
                "lookup",
                "How the input is found among the entries. Nearest takes the entry whose in is nearest, so entries can be in any order and moved freely; it snaps a pitch to a scale. Step takes the entry with the greatest in at or below the input and holds it, for layers and splits. Linear draws a straight line between the entries either side, for a curve of a few points. Below every entry, step and linear give the lowest entry's out, and above every entry, the highest's.",
            ),
        ],
    },
    About {
        name: "constant",
        text: "It gives out a number, resting at 1. Its value is an input, so it is also an offset and a summing point: connect two modulators to its value and the output is their sum, or modulate it to move a number nothing else drives. A stereo modulator connected to it stays stereo.\n\nA modulation from it maps its range onto the modulation's minimum and maximum, so a constant of 0.3 over 0 to 1 gives 0.3 of the way.",
        inputs: &[
            ("value", "The number given out, resting at 1. Whatever is connected adds to it."),
            (
                "spread",
                "How far the two sides part, resting at 0: taken from the left and added to the right. With the value at 0 and the spread at 1, the left gives -1 and the right 1, so a modulation from it reaches its minimum on the left and its maximum on the right, spreading whatever it moves across the stereo field.",
            ),
        ],
        outputs: &[("out", "The value, less the spread on the left and plus it on the right, held to the range.")],
        settings: &[(
            "range",
            "What the value runs over: -1 to 1, or 0 to 1, with the ends held beyond them; or any, where nothing is held. A modulation from it maps the range onto its minimum and maximum, and any maps -1 to 1. A new constant's range is any.",
        )],
    },
    About {
        name: "clock divider",
        text: "It counts the times its trigger opens and lets through one in every so many: a clock divider. What it lets through is the trigger's own gate, open for as long as the trigger stays open, so an envelope after it plays notes of the trigger's length.\n\nIts step output says where it is in the count, from 0 at the first to 1 at the last, so it can also step through a sequence of values. A reset makes the next opening the first again. It counts as high as 128.",
        inputs: &[
            ("trigger", TRIGGER),
            (
                "reset",
                "When this gate opens, the count starts again, so the next opening of the trigger is let through.",
            ),
        ],
        outputs: &[
            (
                "out",
                "The trigger itself, for every opening let through: the first after a reset, then one in every count after it.",
            ),
            ("step", "Where in the count the latest opening fell, from 0 for the first to 1 for the last."),
        ],
        settings: &[(
            "count",
            "How many openings of the trigger it counts before letting one through again, from 1 to 128. At 1 every opening gets through.",
        )],
    },
    About {
        name: "probability gate",
        text: "Each time its trigger opens, it sends the gate to one output or the other by chance: to a with the probability you set, or else to b, never both at once. It's often called a Bernoulli gate. Use it for rhythms that vary, with hits skipped or moved at random, or to choose between two sounds at random.\n\nIts chance is repeatable: each voice draws from a seeded stream of its own, so the same patch and the same notes make the same choices every time you render.",
        inputs: &[
            ("trigger", TRIGGER),
            (
                "probability",
                "The chance that an opening goes to a rather than b, from 0 to 1. At 0.5 it is a coin toss.",
            ),
        ],
        outputs: &[
            ("a", "The trigger, for the openings sent this way."),
            ("b", "The trigger, for the openings not sent to a."),
        ],
        settings: &[],
    },
    About {
        name: "filter wheel",
        text: "It spins filters of one kind evenly around a wheel, turning together, each fading in as it starts and out as it ends, so the sweep rises or falls for ever without a jump, the way a Shepard tone climbs. The barber-pole phaser and flanger are two wheels of this sort. A filter that reaches the end of its span wraps to the start only while it is silent, so you never hear the wrap.\n\nLow passes, band passes, high passes, notches, peaks, combs, vowels: anything that sweeps can spin. Its rate is how many filters a second enter the wheel, so it is the rhythm of the thing whatever the count and span, and it takes tempo sync. A wheel of vowels wants a span of five octaves or more to get through many of them.\n\nTwo filters are the least it needs; more make the wheel smoother and the pulse of the fading less heard.",
        inputs: &[
            ("audio", "The sound to filter."),
            (
                "frequency",
                "The frequency in the middle of the span, in hertz. For vowels, it chooses the vowel there, as the vowel filter's does.",
            ),
            (
                "span",
                "How many octaves each filter travels before it wraps round, half above the frequency and half below. Vowels want five or more to pass through many.",
            ),
            (
                "rate",
                "How many filters a second enter the wheel, in hertz: the rhythm of it, whatever the span and the count of filters. Rising above 0, falling below it, still at 0. Tempo sync moves it, and leaves the frequency where it is.",
            ),
            (
                "rate spread",
                "How much faster the right channel's wheel turns than the left's, in hertz, half each way: at a rate of 0 and a spread of 2, the left falls at 1 Hz and the right rises at 1 Hz.",
            ),
            (
                "position",
                "Filters' entries added to the wheel's own, 1 being one more filter in: turn it by hand, or by a modulator with the rate at 0, where a ramp from 0 to 1 at so many hertz is that rate.",
            ),
            (
                "stereo offset",
                "How far the right channel's wheel is ahead of the left's, in filters' entries: at 0.5, the right's filters sit halfway between the left's.",
            ),
            (
                "resonance",
                "From 0 to 1, as the kind has it: the state-variable filters' Q from 0.71 to 25, the combs' feedback up to 0.99, or the vowels' resonance.",
            ),
        ],
        outputs: &[("audio", "The sound through the wheel.")],
        settings: &[
            (
                "kind",
                "The kind of filter the wheel is made of: low pass, band pass, high pass, notch, peak, a comb, a comb with its feedback negative, or vowels.",
            ),
            ("filters", "How many filters go round, 2 to 8. More make a smoother wheel at more cost."),
            ("key tracking", "How far the frequency follows the keyboard: at 1, an octave up doubles it."),
        ],
    },
    About {
        name: "sample interleaver",
        text: "It began as the worst interpolator ever, and was promoted to one of Rory's Specials for its trouble. It plays one sample of sound a, then one of sound b, then a again, back and forth, every sample taken whole from one or the other. Hold says how many samples each gets before handing over.\n\nAt a hold of 1 you hear the two sounds mixed, with their difference mirrored up around half the sample rate as a harsh, aliased fizz; longer holds chop between them faster than any gate, folding that difference into a buzzing comb.\n\nA level follower inside it always listens to a and can turn b up and down with it, so b only speaks as loud as a does.\n\nSmoothing softens each handover. PolyBLEP takes out the aliasing and the clicks of long holds while leaving the chop, at the cost of one sample of delay; at a hold of 1 it only halves the fizz. Fade crossfades instead, as long as fade says, from a hard chop at 0 to a smooth sine-shaped swing between the two at 1.",
        inputs: &[
            ("a", "The first sound."),
            ("b", "The second sound."),
            ("hold", "How many samples each sound plays before the other takes over, a whole number from 1."),
            ("follow", "How far b follows the level of a: at 0, b plays as it is; at 1, b is as loud as a is."),
            (
                "attack",
                "How fast the follower rises when a gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How fast the follower falls when a gets quieter, in seconds, a time constant like the attack.",
            ),
            (
                "fade",
                "When smoothing is fade, how much of each hold the crossfade to the other sound takes, from 0 to 1: at 0 the handover is hard, at 1 one fade runs straight into the next and the swing between the sounds is a sine. It is a share of the hold, so the chop keeps its shape as the hold changes.",
            ),
        ],
        outputs: &[("audio", "Samples of a and b, taken in turn.")],
        settings: &[(
            "smoothing",
            "How each handover is smoothed. Off: hard, on time. PolyBLEP: against aliasing and clicks, keeping the chop, one sample late. Fade: a crossfade as long as fade says, on time.",
        )],
    },
    About {
        name: "whipcrack",
        text: "Leads up to every sound with its own spectrum. The lows come first, the sweep rises through the octaves to the highs, and then the sound itself lands at the end of the rise, after the time.\n\nIt is an allpass filter run backwards in time. A disperser does the reverse: it lets the highs through first and drags the lows out after. Here the lows lead, and the highs arrive with the sound. On drums, every hit gets a whip-like rise into it. On a pad, each note swells up through its spectrum before it speaks.\n\nWith band only on, only the band between low and high rises, by default from 40 Hz to 300 Hz. A bass then rises up into every note, while the rest of the sound lands untouched. The sweep's level sets how much you hear. It starts at 0 dB so you can hear what it does. For mixing, around -18 dB is the sweet spot: an excitement in the low end that saturation can't give you.\n\nThe sound comes out late by the time, on purpose. The whipcrack reports no latency, so the host doesn't move it earlier, and you hear the rise before the hit. If you want the hit on the grid, move the track earlier yourself by the time.\n\nThe time, band, and curve are settings, because the sweep is worked out when the patch is planned. The levels can be moved while it plays.",
        inputs: &[
            ("audio", "The sound to crack."),
            ("sweep", "The level of the rise, in dB."),
            ("dry", "The level of the sound itself, which lands after the time, in dB."),
        ],
        outputs: &[("audio", "The rise, followed by the sound.")],
        settings: &[
            ("time", "When the sound lands, in seconds. The rise takes up all of this time."),
            ("low", "Where the rise begins, in Hz. Everything below it comes first, all together."),
            ("high", "Where the rise ends, in Hz. Everything above it lands with the sound: the crack."),
            (
                "curve",
                "How the rise moves through the octaves. At 1 it moves evenly. Above 1 it lingers in the lows and rushes the highs at the end, like a whip speeding up. Below 1 it is the other way round.",
            ),
            (
                "band only",
                "Off by default, so the whole sound rises. When on, only the band from low to high rises. The rise is flat within the band and falls away over half an octave beyond each end, like a band pass. The sound itself still lands whole.",
            ),
        ],
    },
    About {
        name: "classic (Surge XT)",
        text: "It plays one wave that turns from a pulse into a saw as its shape moves, with a sub an octave down mixed in, hard sync, and up to 16 unison copies: Surge XT's Classic oscillator. Like all the Surge oscillators here, it runs at twice the sample rate and is brought down through the same filters Surge brings its scenes down by, so it sounds as Surge does with nothing after it. Each note starts it afresh, at the start of its wave with retrigger on, or at a random place in it with retrigger off, as Surge's does by default.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "shape",
                "From -1 to 1: at -1 a pulse, whose width is width 1; at 0 a saw; at 1 a saw with a second, narrower saw folded into it by the widths. Surge's Shape.",
            ),
            (
                "width 1",
                "From 0 to 1: the pulse's width at a shape of -1, and where in the cycle the wave's second step falls at other shapes. Half to begin with.",
            ),
            (
                "width 2",
                "From 0 to 1: where the sub's own steps fall, and so the shape of the second period of each pair. Half to begin with.",
            ),
            ("sub mix", "How much of the cycle is the sub an octave down, from 0 for none to 1 for only the sub."),
            (
                "sync",
                "Hard sync, in semitones: the wave is sped up by so many semitones and restarted at the note's own rate, the tearing, vocal sweep of a synced lead. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same, as Surge plays them in its others.",
            ),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, the same attack every time; off, each note and each copy starts at a random place in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "LFO (Surge XT)",
        text: "It plays ten shapes (sine, triangle, square, saw, noise, sample and hold, envelope, step sequencer, MSEG, and formula), each bent by its deform, and multiplies the wave by an envelope of its own, with delay, attack, hold, decay, sustain, and release: Surge XT's LFO. Like Surge's, it works itself out once every 32 samples and glides from one value to the next.\n\nAs a voice LFO each note starts its own; as a scene LFO one plays for every voice, started by the first key after silence. Its step sequencer has 16 steps that can retrigger envelopes through its trigger outputs, and its MSEG is Surge's own, segment for segment.\n\nThe formula shape is not ported and gives nothing.",
        inputs: &[
            (
                "rate",
                "How fast it cycles, in hertz: 1 is once a second. Surge shows the same rate. With tempo sync on, it follows the host's tempo, 1 Hz being a minim at 120.",
            ),
            (
                "phase",
                "Where in its cycle each note starts it, from 0 to 1, in keytrigger and freerun. With rate off it is where the LFO stands, so moving it scans the shape, and the step sequencer scans its steps.",
            ),
            (
                "shuffle",
                "For the step sequencer: from -1 to 1, how much longer every other step is than the one before it, the swing of Surge's shuffle. 0 is even.",
            ),
            ("amplitude", "How far the LFO output swings, from -1 to 1: negative turns it upside down."),
            (
                "deform",
                "From -1 to 1, bends the shape as the deform type says: bends a sine, triangle, or saw; the square's width; how smooth the noise is; how a sample and hold or the step sequencer glides between values; the envelope's curve; and for the MSEG, how much each segment bends.",
            ),
            ("delay", "Seconds before the LFO's envelope begins its attack. 0 skips it."),
            ("attack", "Seconds for the envelope to rise from nothing to full. 0 starts at full."),
            ("hold", "Seconds the envelope stays at full before it decays."),
            ("decay", "Seconds for the envelope to fall from full to the sustain."),
            ("sustain", "The level the envelope holds while the key is down, from 0 to 1."),
            (
                "release",
                "Seconds for the envelope to fall to nothing once the key is let go, heard with envelope releases on.",
            ),
            ("step #", "A step of the step sequencer, from -1 to 1. Unipolar holds negative steps at 0."),
            (
                "end level",
                "Where the MSEG's last segment ends, from -1 to 1, with its endpoint free; locked, it ends where the first begins.",
            ),
            ("segment # level", "Where this MSEG segment starts, from -1 to 1; the segment before ends here."),
            (
                "segment # duration",
                "How long this MSEG segment is, in cycles of the rate: 1 is one cycle. In the LFO edit mode the segments share one cycle.",
            ),
            (
                "segment # control",
                "This segment's control point, from -1 to 1: the bend of a linear or S-curve, the height of a bezier's handle or a bump, how many cycles a sine, triangle, saw, or square segment makes, how many treads stairs have, and how rough a brownian walk is.",
            ),
            (
                "segment # control time",
                "Where along the segment its control point is, from 0 to 1, for a bezier, a brownian walk, and the ratchets.",
            ),
        ],
        outputs: &[
            ("LFO", "The LFO: its shape times its envelope and amplitude. Connect it to anything to modulate it."),
            (
                "raw wave",
                "The shape alone, before the envelope and amplitude; for the envelope shape, the envelope curved by the deform.",
            ),
            ("envelope", "The LFO's own envelope alone, from 0 to 1."),
            (
                "filter EG trigger",
                "A gate open for one block when a step or MSEG segment set to retrigger the filter envelope begins: connect it to an envelope's gate or trigger to restart it in time with the sequence.",
            ),
            ("amp EG trigger", "The same, for steps and segments set to retrigger the amp envelope."),
        ],
        settings: &[
            ("shape", "Which of Surge's ten shapes it plays."),
            (
                "deform type",
                "Which of Surge's deforms the deform is, for the shapes that have more than one: for sine, triangle, and saw, three bends; for the envelope, a blend, a power curve, or noise and steps; for sample and hold and the step sequencer, held or gliding by type 1, or Shortcircuit's smoother shape by type 2.",
            ),
            (
                "trigger mode",
                "Keytrigger starts each note at the phase. Freerun runs in time with the host's song, every voice and note in step. Random starts each note at a random phase, and the step sequencer at a random step.",
            ),
            ("unipolar", "Whether it swings from 0 to 1 rather than -1 to 1."),
            (
                "rate off",
                "Stops the LFO where the phase input puts it, as Surge's rate switched off does: the phase then picks the place in the shape.",
            ),
            (
                "envelope",
                "Whether its envelope shapes it; off, it plays at full from the start, as Surge's delay switched off does.",
            ),
            (
                "envelope releases",
                "Whether the envelope falls by the release time when the key is let go. Off, it never does, Surge's release of Forever, and an MSEG plays its own release instead.",
            ),
            ("extra outputs scaled", "Whether the raw wave and envelope outputs are multiplied by the amplitude too."),
            (
                "scene LFO",
                "Off, a voice LFO, one for every note, started with it; on, a scene LFO, one for all voices, started by the first key after silence and released when the last is let go.",
            ),
            (
                "scene retrigger",
                "For a scene LFO: whether only the first key after silence starts it, or every key does.",
            ),
            (
                "block smoothing",
                "On, each 32-sample block's value is reached in a straight line, as most of Surge's destinations hear it; off, each block's value is held, as Surge's oscillators hear it.",
            ),
            (
                "step loop start",
                "The first step of the step sequencer's loop, from 1 to 16. Steps before it play once.",
            ),
            ("step loop end", "The last step of the step sequencer's loop."),
            (
                "step # trigger",
                "Whether this step retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, as it begins.",
            ),
            (
                "segments",
                "How many segments the MSEG has, from 1 to 256. A new one is added at the end; to add one in the middle, split a segment.",
            ),
            (
                "MSEG edit mode",
                "Envelope: the segments last as long as they say, in cycles. LFO: the whole MSEG is one cycle of the rate. Changing it scales the durations to fit.",
            ),
            (
                "MSEG loop mode",
                "Oneshot plays through once and holds the end. Loop goes round between the loop points. Gated loop goes round while the key is held, then plays on from the loop's end.",
            ),
            (
                "MSEG endpoint",
                "Free: the last segment ends at the end level. Locked: it ends where the first begins, so the loop joins up.",
            ),
            ("MSEG loop start point", "The point the loop goes back to, counted from 1 at the first segment's start."),
            ("MSEG loop end point", "The point the loop turns back at, counted the same way."),
            (
                "segment # type",
                "This MSEG segment's curve: hold, linear, S-curve, bezier, bump, stairs, smooth stairs, brownian, sine, triangle, sawtooth, square, or a ratchet of 1 to 8 strikes.",
            ),
            ("segment # deform", "Whether the deform bends this segment, not at all, or the opposite way."),
            (
                "segment # retrigger",
                "Whether this segment retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, as it begins.",
            ),
        ],
    },
    About {
        name: "filter block (Surge XT)",
        text: "It is Surge XT's whole per-voice filter section in one module: two filters and a waveshaper, wired in one of Surge's eight configurations (three serial, two dual, stereo, ring and wide), with a feedback loop around them and the amp's gain inside that loop, then the scene's pan and width.\n\nEach of its two slots can hold any filter from Surge's menu, the same filters the separate Surge XT modules play: the standard filters, the ladders, the OB-Xd and Xpander, the warps, the tri-pole, the SVFs, the comb, the sample and hold, the Korg 35 and the diode ladder. A separate module is one filter with its own controls; the block is the wiring between two of them, which is why it exists. Surge runs its feedback a sample at a time, at twice the rate, through both filters and the shaper, so it could not be built from separate modules and still ring and scream as Surge's does.\n\nThe feedback passes a soft clip on its way back in, so high settings scream rather than blow up. Because the amp's gain sits inside the loop, the feedback falls as the amp envelope does, which is how Surge's patches stop ringing when a note ends: connect your amp envelope to its gain input, not after the block.\n\nPick it to rebuild a Surge patch, or when you want two filters feeding back into each other. For a single filter, the separate modules are simpler and offer a few things the block leaves out, as Surge's own scene leaves them out: the OB-Xd morphs, and the Fast SVF's bell and shelves with a gain.",
        inputs: &[
            (
                "to filter 1",
                "The sound sent to filter 1, as Surge's oscillator mixer routes it: a source routed to both filters goes to both inputs, except in Serial 1 to 3, where it goes to this one alone, as filter 2 hears filter 1 there anyway. In Wide only its left side is heard.",
            ),
            (
                "to filter 2",
                "The sound sent to filter 2. In Serial 1 to 3 it joins filter 1's sound on its way into filter 2; in Wide only its right side is heard, as the right side of the whole block.",
            ),
            (
                "cutoff 1",
                "Filter 1's cutoff, in semitones from the A at 440 Hz: 0 is 440 Hz, 12 an octave up. Surge's cutoff is the same number. Connect the filter envelope here for Surge's envelope amount.",
            ),
            ("resonance 1", "Filter 1's resonance, from 0 to 1: higher rings more at the cutoff."),
            (
                "cutoff 2",
                "Filter 2's cutoff, the same way; with filter 2 offset on, in semitones from filter 1's cutoff instead.",
            ),
            ("resonance 2", "Filter 2's resonance. With link resonance on, filter 1's is used and this is not heard."),
            (
                "balance",
                "Surge's filter balance, from -1 to 1. In the serial configurations, Ring, and Wide, below 0 it fades filter 2 out and above 0 it fades filter 1 out towards the dry sound; in Dual and Stereo it crossfades the two filters' paths, 0 being half of each.",
            ),
            (
                "feedback",
                "How much of the output goes back into the input, from -4 to 4: Surge's feedback, whose slider runs from -1 to 1 and four times that extended. It passes a soft clip on the way, so high settings scream rather than blow up. Serial 1 has none.",
            ),
            ("drive", "How hard the sound is pushed into the waveshaper, in dB, from -48 to 48."),
            (
                "gain",
                "The amp's gain inside the loop, a multiplier: connect the amp envelope here. As it falls, the feedback falls with it, as Surge's does.",
            ),
            ("volume", "The level after the loop, a multiplier: Surge's scene volume."),
            ("pan", "Where the sound sits, from -1 for left to 1 for right."),
            (
                "width",
                "In Stereo and Wide, how far apart the two sides are, from -1 to 1: at 1 filter 1's side is hard left and filter 2's hard right.",
            ),
        ],
        outputs: &[("audio", "The filtered sound, in stereo.")],
        settings: &[
            (
                "configuration",
                "How the two filters and the waveshaper are wired:\nSerial 1: filter 1, the waveshaper, then filter 2, with no feedback.\nSerial 2: the same, with feedback from the end back to the start.\nSerial 3: filter 1 and the waveshaper are heard, and filter 2 is only in the feedback path, good for a comb in physical models.\nDual 1: the two filters side by side, mixed, then shaped.\nDual 2: filter 1 shaped, then mixed with filter 2.\nStereo: the two filters side by side, filter 1 on the left and filter 2 on the right, each shaped.\nRing: the two filters' sounds multiplied together.\nWide: Serial 2 twice, one on the left and one on the right.",
            ),
            (
                "filter 1 type",
                "Filter 1's type, from Surge's filter menu in its order: low passes, band passes, high passes, notches, multi-mode filters, and the effects, the allpasses, combs, and sample and hold. Off leaves filter 1 out.",
            ),
            (
                "filter 1 subtype",
                "Filter 1's subtype, as Surge lists them for the type: the standard filters' standard, driven, and clean; the ladders' slopes; the K35's saturation; the warps' stages and saturator; and so on.",
            ),
            (
                "filter 1 key tracking",
                "How far filter 1's cutoff follows the keys, from -1 to 1: at 1 it moves a semitone for every semitone played, counted from the A at 440 Hz.",
            ),
            ("filter 2 type", "Filter 2's type, the same way."),
            ("filter 2 subtype", "Filter 2's subtype."),
            ("filter 2 key tracking", "How far filter 2's cutoff follows the keys."),
            (
                "filter 2 offset",
                "Whether filter 2's cutoff is counted from filter 1's, so that moving filter 1 moves both, as Surge's filter 2 offset mode does.",
            ),
            ("link resonance", "Whether filter 2 takes filter 1's resonance."),
            (
                "waveshaper type",
                "The waveshaper's shape, by Surge's names and in its order, as the waveshaper has them. Off leaves it out.",
            ),
            (
                "legacy comb tuning",
                "Whether a comb filter is tuned as in Surge patches from before Surge 1.8, a few samples short, so a little sharp.",
            ),
        ],
    },
    About {
        name: "sine (Surge XT)",
        text: "It reads a sine through one of 32 shapes, halves and quarters of the sine kept, folded, or doubled, the TX81Z's eight waves among them, with feedback that bends it toward a saw or a square, a low and a high cut, and up to 16 unison copies. It is Surge XT's Sine oscillator, and each note starts it afresh, at the start of its wave with retrigger on, or at a random place with it off.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range. Positive feedback leans the wave toward a saw; negative feeds back the output squared, toward a square. Not heard with the legacy behaviour.",
            ),
            ("low cut", "A high pass at this frequency, 12 dB an octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB an octave, when high cut on is on."),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "shape",
                "Which of Surge's 32 shapes the sine is read through. Wave 1 is the sine; waves 1 to 8 are the TX81Z's; waves 29 to 32 are Surge's older takes on four of them.",
            ),
            (
                "behaviour",
                "Same as FM2 and FM3, Surge's own since version 1.6.2, or legacy, the oscillator as it was before: no feedback, and the FM depth taken as it is rather than cubed. Old presets use legacy.",
            ),
            (
                "feedback type",
                "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did.",
            ),
            ("low cut on", "Whether the low cut is on. Off by default, as Surge's is."),
            ("high cut on", "Whether the high cut is on. Off by default, as Surge's is."),
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, the same attack every time; off, each note and each copy starts at a random place in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "FM2 (Surge XT)",
        text: "Two sines bend the phase of a third, each at a whole-number multiple of its pitch, for the bells, electric pianos, and basses of FM: Surge XT's FM2 oscillator. An offset pushes the first modulator up and the second down so that they beat, and feedback of the sine's own sound leans it toward a saw or a square. For more operators and any routing, there is the classic FM kit.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "M1 amount",
                "How deeply the first modulator bends the sine, from 0 to 1; the depth grows as its cube, to 8 pi radians.",
            ),
            ("M2 amount", "How deeply the second modulator bends the sine, from 0 to 1, as M1 amount."),
            (
                "M1/2 offset",
                "How far the first modulator is pushed up and the second down, in Surge's hertz, -10 to 10, and on to -1000 and 1000 for Surge's extended range. Surge divides it by pi on the way, so 10 moves each by about 3.2 Hz; the beating it makes is Surge's.",
            ),
            (
                "M1/2 phase",
                "Where both modulators start their cycle against the sine's, from 0 to 1 for a whole cycle: shifts the tone without moving the pitch.",
            ),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range: positive toward a saw, negative, the output squared, toward a square.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            ("M1 ratio", "The first modulator's frequency as a multiple of the pitch, from 1 to 32."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, from 1 to 32."),
            (
                "feedback type",
                "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, the same attack every time; off, each note starts at a random place in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "FM3 (Surge XT)",
        text: "Three sines bend the phase of a fourth, in Surge XT's FM3 oscillator. The first two follow the pitch at any ratio, whole or not, or each stays at a fixed frequency; the third is always at a fixed frequency, for clangs and metallic sidebands that do not move with the note. Feedback of the sine's own sound leans it toward a saw or a square.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "M1 amount",
                "How deeply the first modulator bends the sine, from 0 to 1; the depth grows as its cube, to 32 pi radians.",
            ),
            (
                "M1 ratio",
                "The first modulator's frequency as a multiple of the pitch, 0 to 32, fractions and all: 0.5 is an octave below. Pushed below 0, it is taken as one over its size, as Surge takes it.",
            ),
            ("M1 frequency", "The first modulator's frequency in hertz, when M1 fixed frequency is on."),
            ("M2 amount", "How deeply the second modulator bends the sine, as M1 amount."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, as M1 ratio."),
            ("M2 frequency", "The second modulator's frequency in hertz, when M2 fixed frequency is on."),
            ("M3 amount", "How deeply the third modulator bends the sine, as M1 amount."),
            (
                "M3 frequency",
                "The third modulator's frequency in hertz, the same whatever the note; middle C to begin with.",
            ),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range: positive toward a saw, negative, the output squared, toward a square.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            (
                "M1 fixed frequency",
                "Whether the first modulator stays at M1 frequency rather than following the pitch by M1 ratio. Surge's Absolute.",
            ),
            (
                "M2 fixed frequency",
                "Whether the second modulator stays at M2 frequency rather than following the pitch by M2 ratio. Surge's Absolute.",
            ),
            (
                "feedback type",
                "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, the same attack every time; off, each note starts at a random place in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "twist (Surge XT)",
        text: "It is Mutable Instruments' Plaits, as Surge XT's Twist oscillator plays it: sixteen engines, each a whole little instrument played by three controls whose meaning changes with the engine. Their names change with it too, as Surge's do: with Waveforms they are detune, square shape and saw shape, and with Wavetable bank, morph X and morph Y. Each engine has a second output, AUX, a variation on the main one, and the fourth control blends or pans between the two, named for what AUX is. Plaits runs at 48 kHz and is resampled to the synth's rate as Surge resamples it.\n\nWith the LPG on, each note strikes Plaits' low pass gate, which closes as the note fades: a plucked, vactrol-like sound for the engines that do not make their own envelope. With the LPG on, each note also strikes the drums, the string and the resonator, and they ring out as they will; with it off they sound all the time, the drums as a steady tone and the string and resonator excited by a stream of dust, as on Plaits with nothing patched into its trigger.\n\nThe engines, one a line, by the names Surge gives them:\nWaveforms: two classic analog waves, a square and a saw, which detune apart by fixed intervals, a fifth, an octave, an octave and a fifth and two octaves, up or down. The square goes from silent through a thin pulse to a full square and then into hard sync; the saw goes from a triangle to a saw with a widening notch. AUX is a hard-synced wave set against the main sound, harsher and buzzier.\nWaveshaper: a triangle-like wave through a waveshaper and then a wavefolder, for the bright, folded tones of west coast synthesis. The curve of the shaper, how hard it folds, and how lopsided the wave is are its controls. AUX is a sine crossfaded into a second folder, smoother and more hollow.\n2-Operator FM: a sine whose phase is modulated by a second sine, at a ratio, a depth and a feedback of your choosing, for bells, electric pianos and metallic basses. It runs at four times the rate, so it aliases little even when pushed. AUX is a sub an octave below, modulated by the carrier.\nFormant/PD: two formants made of bursts of a sine, for vocal, nasal and resonant tones, the second at a ratio to the first. AUX is a different way to the same kind of sound: a phase-distortion formant, like a resonant filter swept over a wave, its filter type set by the ratio control.\nHarmonic: additive synthesis of 24 harmonics, whose levels make a peak you move across them and widen or narrow, with bumps of their own, for organ-like, glassy and hollow tones. AUX keeps only the eight harmonics a drawbar organ has.\nWavetable: banks of 64 waves, each an 8 by 8 grid that two controls move across, gliding smoothly from wave to wave. Past the middle of the bank control, they snap more and more from whole wave to whole wave instead. AUX is the same at 5 bits, lo-fi and gritty.\nChords: four-note chords of eleven kinds, the octave, the fifth, sus4, minor, minor 7th, minor 9th, minor 11th, 6/9, major 9th, major 7th and major, inverted up across five voices. They are played by string-machine waves in the first half of the shape control and by wavetables in the second. AUX is the chord's root alone.\nVowels/Speech: a talking oscillator. The speak control goes from simple formant vowels, through the SAM speech synthesiser, to LPC vowels and consonants, and then through five banks of words from speaking toys; species moves the formants from deep giants to chipmunks without moving the pitch, and segment picks the vowel or the word. With the LPG on each note speaks the word; with it off, segment scrubs through it. AUX is the bare voice before its formants, or SAM's.\nGranular Cloud: a swarm of eight saw grains, each wandering in pitch, from sparse blips to, with long grains, a smooth drifting supersaw. With the LPG on each note starts a burst of them. AUX is the same swarm made of sines.\nFiltered Noise: noise, clocked at a rate you set, from a rumbling crackle to a fine hiss, through a resonant filter tuned to the note, which goes from low pass through band pass to high pass. Resonance high, it whistles at the note's pitch. AUX is two band passes, set apart by the type control.\nParticle Noise: random clicks, each ringing a band pass tuned at random around the note: rain, crackle, Geiger-counter ticks and, with resonance, pitched droplets. Below the middle of the filter type the clicks are smeared into a reverberant haze instead. AUX is the raw clicks.\nInharmonic String: a modelled string, struck and left to ring; three strings take the notes in turn, so each rings on at its own pitch. It goes from a plucked string to something metallic and bell-like as its inharmonicity rises. AUX is what strikes it, alone.\nModal Resonator: a modelled struck body, its material going from soft and wooden to glassy and metallic: bells, bars, chimes and tuned percussion. AUX is what strikes it, alone.\nAnalog Kick: the 808's bass drum, a resonator pinged by each note, with punch and overdrive. AUX is a second, more synthetic kick, in the manner of the 909's.\nAnalog Snare: the 808's snare, its drum's modes and a snappy noise. AUX is a second, more synthetic snare, in the manner of the 909's.\nAnalog Hi-Hat: the 808's hat, six square waves and noise through a band pass, played by a gritty VCA. AUX is a cleaner hat whose metal is three ring-modulated pairs of squares.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "harmonics",
                "From 0 to 1: the engine's first control, Surge's Harmonics, named and described for what it does in the engine chosen: detune with Waveforms, bank with Wavetable.",
            ),
            (
                "timbre",
                "From 0 to 1: the engine's second control, Surge's Timbre, named and described for what it does in the engine chosen.",
            ),
            (
                "morph",
                "From 0 to 1: the engine's third control, Surge's Morph, named and described for what it does in the engine chosen.",
            ),
            (
                "aux mix",
                "From 0 to 1: with aux mode on mix, how much of the sound is AUX rather than the main output, 0 all main and 1 all AUX. With aux mode on pan, the main output and AUX are panned apart: at 0 AUX is on the left and the main output on the right, at 1 the other way round, at a half both in the middle.",
            ),
            (
                "LPG response",
                "From 0 to 1, with the LPG on: how much the gate lets the highs through as it opens, from a dull, vactrol-like low pass at 0 to a brighter gate at 1. It also lengthens the decay a little.",
            ),
            (
                "LPG decay",
                "From 0 to 1, with the LPG on: how long the gate takes to close, from short at 0 to long at 1.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the pitch, as Surge's FM routing sends one oscillator into another, heard only with FM routed on: Plaits' note moves by the sound times 137 semitones, scaled by the FM depth.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06. Plaits takes it on a decibel scale of its own, so even small depths are heard.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound; stereo with aux mode on pan, else the same on both sides.")],
        settings: &[
            ("engine", "Which of Plaits' sixteen engines plays, by Surge's names for them."),
            (
                "LPG",
                "Whether the low pass gate is on: each note strikes it and it closes over the LPG decay, however long the key is held, and the drums, string and resonator are struck. Off, the sound is not gated at all and nothing is struck: those engines sound all the time. Surge's LPG Response switched on or off. As in Surge, the gate's timing runs faster than on Plaits itself.",
            ),
            (
                "aux mode",
                "Mix: aux mix blends the main output into AUX. Pan: aux mix pans the two apart, the sound in stereo. Surge's Aux Mix with its extended range off or on.",
            ),
            (
                "FM routed",
                "Whether FM reaches the oscillator, as Surge's FM routing sending another oscillator into this one. On, Plaits runs a sample at a time, which changes its envelopes' timing a little, as it does in Surge.",
            ),
            (
                "retrigger",
                "Whether each note starts Plaits after exactly a cycle or so of running; off, after a random length between one and two cycles, so that notes begin at different places.",
            ),
            (
                "character",
                "Surge's character, the patch's filter over its oscillators: warm, a gentle low pass; neutral, none; bright, a gentle lift of the highs.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "string (Surge XT)",
        text: "It plays two plucked strings, Surge XT's String oscillator: each a delay line as long as one cycle of its pitch, filled at the start of the note by a burst of noise or a wave and then fed back on itself, so that it rings and dies away like a plucked string. The constant exciters keep exciting the strings all through the note, for bowed and blown sounds, and audio in lets another sound drive them. The second string is detuned from the first for chorus and beating, and stiffness darkens or thins the tone each time round. Unlike the physical string, it needs nothing put into it: it makes its own pluck.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "exciter level",
                "From 0 to 1: how loud the strings are with a burst exciter, or how strongly a constant exciter or the audio in drives them.",
            ),
            (
                "string 1 decay",
                "How long the first string rings, from 0, a short pluck, to 1, ringing on for ever. Below 0 the feedback is inverted, which drops the string an octave and leaves only its odd harmonics, hollow like a clarinet: -1 rings as long as 1, where string 1 decay below 0 is on. Surge's String 1 Decay, its extended range below 0.",
            ),
            ("string 2 decay", "How long the second string rings, as string 1 decay."),
            (
                "string 2 detune",
                "How far the second string is tuned from the first, in cents, up to an octave either way; or in hertz with detune in hertz on, the same beating at every pitch. 10 cents to begin with.",
            ),
            (
                "string balance",
                "From -1 to 1: how much of each string you hear, -1 only the first, 1 only the second, 0 both alike.",
            ),
            (
                "stiffness",
                "From -1 to 1: below 0 a low pass in each string darkens it more every time round, like a soft, dull string; above 0 a high pass thins it, like a stiff, wiry one. At the extremes the pitch is pulled a little; tuning compensation pulls it back.",
            ),
            (
                "drift",
                "How much the first string's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1. The second string does not drift, as in Surge.",
            ),
            (
                "FM",
                "A sound that modulates both strings' lengths, as Surge's FM routing sends one oscillator into another: their pitch bends by the sound times the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
            (
                "audio in",
                "The sound the audio in exciter feeds into the strings, so that they ring in sympathy with it. Heard only with that exciter.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            (
                "exciter",
                "What sets the strings going: a burst of noise, pink noise, or a wave (sine, triangle, ramp, square, or a sweep) at the start of the note only, or the same kept up all through it; or the audio in. Surge's Exciter.",
            ),
            (
                "oversampling",
                "1x, or 2x to run the strings at twice the rate again, cleaner at high pitches and with high stiffness.",
            ),
            (
                "interpolation",
                "How the strings are read between samples, which sets how finely they tune: sinc, smooth and exact; linear, which dulls the highs a little; zero-order hold, rough and slightly out of tune, for a lo-fi edge.",
            ),
            (
                "stiffness filter",
                "Fixed, the stiffness filter at the same frequency whatever the note; or key track, following the note, so that every key sounds alike.",
            ),
            (
                "tuning compensation",
                "Whether the pitch is corrected for the pull of the stiffness filter, by the amounts Surge measured with a tuner.",
            ),
            ("detune in hertz", "Whether string 2 detune is in hertz rather than cents. Surge's Absolute."),
            (
                "character",
                "Surge's character filter over the sound: warm rolls off the highs a little, bright lifts them, neutral leaves it alone.",
            ),
            (
                "retrigger",
                "Whether each note starts the exciter's wave at its beginning, the same attack every time; off, each string's wave starts at a random place.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
            (
                "string 1 decay below 0",
                "On, string 1 decay reaches below 0, inverting the string, as Surge's extended range has it; off, as Surge's plain range, it stops at 0 however far it is modulated down.",
            ),
            ("string 2 decay below 0", "The same for string 2 decay."),
        ],
    },
    About {
        name: "S&H noise (Surge XT)",
        text: "It makes a pitched, stepped noise: random levels, each held for a while, two to a cycle at the pitch, from a rough buzz to a bitcrushed hiss as the pitch rises. Correlation makes neighbouring levels alike or opposite, width moves where the second step of each cycle falls, and hard sync restarts the cycle at the note's own rate. It is Surge XT's S&H Noise oscillator, with up to 16 unison copies and a low and a high cut.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "correlation",
                "From -1 to 1: below 0 each new level leans toward the last, smoother and darker; above 0 it leans away, the levels flipping side to side, brighter and more pitched. Surge's Correlation.",
            ),
            ("width", "From 0 to 1: how much of each cycle the first hold takes. Half to begin with."),
            ("low cut", "A high pass at this frequency, 12 dB an octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB an octave, when high cut on is on."),
            (
                "sync",
                "Hard sync, in semitones: the holds are sped up by so many semitones and the cycle restarted at the note's own rate. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("low cut on", "Whether the low cut is on. Off by default, as Surge's is."),
            ("high cut on", "Whether the high cut is on. Off by default, as Surge's is."),
            (
                "economy",
                "Surge's Economy Mode: no copy steps more than four times a sample, a faster one made quieter instead, as the extra steps would have made it. On by default, as for a new oscillator in Surge; off for presets from before it.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts the cycle at its beginning from silence; off, each note and each copy starts partway through a hold at a random level.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "wavetable (Surge XT)",
        text: "It steps through a frame of the table a sample at a time, at the frame's own length, so a short frame keeps the gritty, stepped sound of Surge XT's older tables: this is Surge's Wavetable oscillator. Morph moves through the frames, and the skews, saturation, and formant bend each frame on the way. Load any table into it; a Surge .wt or WAV is read back at the frame length it was made at.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "morph",
                "Where in the table, from 0 for the first frame to 1 for the last. With continuous morph on, the frames between blend smoothly; off, it jumps from frame to frame.",
            ),
            (
                "skew vertical",
                "From -1 to 1: bends the wave's levels up or down, a bow that thickens one half of the wave and thins the other.",
            ),
            ("saturate", "From 0 to 1: pushes the wave towards a square, flattening its tops."),
            (
                "formant",
                "In semitones from 0: plays each frame faster and pads the rest of the cycle, so its harmonics climb while the pitch stays put, the way a voice's formant moves.",
            ),
            (
                "skew horizontal",
                "From -1 to 1: squeezes the frame towards one end of the cycle and stretches the other, which tilts the brightness and the shape of the wave.",
            ),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            (
                "frame size",
                "How many samples a frame of the table is played as, Surge stepping through each one: detected finds the shortest that holds the table's harmonics, at least 256. A table made at 256 samples sounds as Surge plays it only at 256.",
            ),
            (
                "continuous morph",
                "Whether morph blends between frames, Surge's continuous morph, or steps from one to the next.",
            ),
            (
                "legacy morph",
                "Whether morph works as Surge XT 1.3.4 and earlier had it, gliding to the edge of the frame it is in before moving to the next. Patches saved by those versions use it.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning; off, each note and each copy starts at a random place in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "window (Surge XT)",
        text: "Each cycle of the note is a grain: a frame of the table played through one of nine windows, in Surge XT's own 16-bit integer arithmetic, which gives it a slightly grainy, digital edge. This is Surge's Window oscillator. Formant plays the frame faster inside each window, so its harmonics climb while the pitch stays put, the classic formant sweep; morph picks the frame. Load any table into it.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "morph",
                "Which frame of the table each grain plays, from 0 for the first to 1 for the last. Without continuous morph, a grain keeps the frame it began with.",
            ),
            (
                "formant",
                "In semitones either way: how much faster than the window the frame is played, so that 12 fits two cycles of it in each window. The harmonics move; the pitch does not.",
            ),
            ("low cut", "In hertz: a high pass over the sound, at 12 dB an octave, when low cut on is on."),
            ("high cut", "In hertz: a low pass over the sound, at 12 dB an octave, when high cut on is on."),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the rate through the window is multiplied by 1 plus the sound times 32 pi times the FM depth cubed, smoothed.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Window oscillator cubes it, so small depths are gentle.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            (
                "frame size",
                "How many samples a frame of the table is read as: detected finds the shortest that holds the table's harmonics, at least 256.",
            ),
            (
                "window",
                "The window each grain is shaped by, as Surge names them: triangle, cosine, three blends, sawtooth, sine, square, and rectangle. The sharper the window, the buzzier the sound.",
            ),
            (
                "continuous morph",
                "Whether the frame follows morph within a grain and blends between neighbouring frames, Surge's extended morph; off, each grain takes the frame morph is at as it begins.",
            ),
            ("low cut on", "Whether the low cut is heard."),
            ("high cut on", "Whether the high cut is heard."),
            (
                "unison voices",
                "How many copies play, from 1 to 15, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts its grains at the window's beginning, and spreads the copies' grains evenly through it; off, each copy starts at a random place.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "modern (Surge XT)",
        text: "It mixes a sawtooth, a pulse, and a third wave, a triangle, square, or sine, each drawn so cleanly that little aliasing gets through even when swept or synced. The third wave can instead be a sub an octave or two down. It is Surge XT's Modern oscillator, with hard sync and up to 16 unison copies.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("sawtooth", "How much sawtooth, from -1 to 1; negative turns it upside down. Half to begin with."),
            ("pulse", "How much pulse, from -1 to 1, its width set by width."),
            (
                "third",
                "How much of the third wave, from -1 to 1: the triangle, square, or sine the third wave setting picks, or the sub with sub on.",
            ),
            ("width", "The pulse's width, from 0 to 1: at half a square, towards either end thinner and more nasal."),
            (
                "sync",
                "Hard sync, in semitones: the waves are sped up by so many semitones and restarted at the note's own rate. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the waves are read ahead by the sound times 16 times the FM depth cubed, in cycles.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Modern oscillator cubes it, so small depths are gentle.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "third wave",
                "Which wave the third is: triangle, square, or sine (a smooth pair of parabolas, nearly a sine).",
            ),
            (
                "sub",
                "Whether the third wave plays as a sub, an octave below the note, untouched by unison, instead of at the note.",
            ),
            ("sub two octaves down", "Whether the sub is two octaves down rather than one."),
            ("sub skips sync", "Whether the sub ignores the sync, so that only the saw and pulse tear."),
            ("sawtooth on", "Whether the sawtooth is heard at all, Surge's deactivating it."),
            ("pulse on", "Whether the pulse is heard at all."),
            ("third on", "Whether the third wave is heard at all."),
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            (
                "retrigger",
                "Whether each note starts the waves at their beginning; off, each note and each copy starts at a random place.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
        ],
    },
    About {
        name: "alias (Surge XT)",
        text: "It makes deliberately crude 8-bit waves from the top byte of a counter, with no care taken over aliasing, for the harsh, fizzing, chip-like tones of old digital hardware. Wrap, mask, threshold, and bit crush bend the bytes in their own ways; the memory shapes play bytes of the oscillator's own workings as a wave. It is Surge XT's Alias oscillator, with up to 16 unison copies.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "wrap",
                "From 0 to 1: multiplies each byte by up to 16 and lets it wrap round, folding the wave over on itself into more and more steps. On the pulse it is a fake hard sync; on noise it pushes the noise to its extremes.",
            ),
            (
                "mask",
                "From 0 to 1: flips bits of each byte, scrambling the wave into other stepped shapes. Not heard on noise.",
            ),
            (
                "threshold",
                "From 0 to 1: where the pulse switches, so its width; where the ramp folds into a triangle; how often the noise changes; and on the table shapes, where the wave is shifted up its table.",
            ),
            ("bitcrush", "In bits, from 1 to 8: how finely the output is stepped. At 8, untouched."),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the counter is pushed ahead by the sound times 16 times the FM depth cubed, in cycles.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Alias oscillator cubes it, so small depths are gentle.",
            ),
            (
                "audio in",
                "The sound the audio in shape plays as its table, a block at a time, left and right bytes interleaved, as Surge's plays its own audio input.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "shape",
                "The wave, in Surge's order:\nSine, ramp, pulse and noise: the plain waves.\nThe memory shapes, which play bytes of memory as a wave. Alias mem reads the oscillator's own recent output. Step seq mem reads the bytes of untouched step sequencers. Osc mem, scene mem and daw chunk mem stand for bytes of Surge's own internals, and play as alias mem does.\nAudio in: the sound at the audio input.\nThe seven TX sines: sines shaped quadrant by quadrant, as a Yamaha TX81Z's are.\nAdditive: a wave built from the 16 harmonics.",
            ),
            (
                "ramp unmasked",
                "On the ramp, whether the part folded above the threshold ignores the mask. Surge's deform on its mask.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same.",
            ),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            (
                "retrigger",
                "Whether each note starts the counter at its beginning; off, each note and each copy starts at a random place.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does.",
            ),
            (
                "harmonic 1",
                "The additive shape's harmonics, 1 to 16, each from -1 to 1; at first 1 over its number, a saw. Heard only on the additive shape, scaled together so the loudest mix stays in range.",
            ),
            ("harmonic 2", "The additive shape's harmonic 2, from -1 to 1; 1 over 2 at first."),
            ("harmonic 3", "The additive shape's harmonic 3, from -1 to 1; 1 over 3 at first."),
            ("harmonic 4", "The additive shape's harmonic 4, from -1 to 1; 1 over 4 at first."),
            ("harmonic 5", "The additive shape's harmonic 5, from -1 to 1; 1 over 5 at first."),
            ("harmonic 6", "The additive shape's harmonic 6, from -1 to 1; 1 over 6 at first."),
            ("harmonic 7", "The additive shape's harmonic 7, from -1 to 1; 1 over 7 at first."),
            ("harmonic 8", "The additive shape's harmonic 8, from -1 to 1; 1 over 8 at first."),
            ("harmonic 9", "The additive shape's harmonic 9, from -1 to 1; 1 over 9 at first."),
            ("harmonic 10", "The additive shape's harmonic 10, from -1 to 1; 1 over 10 at first."),
            ("harmonic 11", "The additive shape's harmonic 11, from -1 to 1; 1 over 11 at first."),
            ("harmonic 12", "The additive shape's harmonic 12, from -1 to 1; 1 over 12 at first."),
            ("harmonic 13", "The additive shape's harmonic 13, from -1 to 1; 1 over 13 at first."),
            ("harmonic 14", "The additive shape's harmonic 14, from -1 to 1; 1 over 14 at first."),
            ("harmonic 15", "The additive shape's harmonic 15, from -1 to 1; 1 over 15 at first."),
            ("harmonic 16", "The additive shape's harmonic 16, from -1 to 1; 1 over 16 at first."),
        ],
    },
    About {
        name: "mid-side tool (Surge XT)",
        text: "It splits a stereo sound into its mid, what both sides share, and its side, what differs between them, gives each its own low cut, bell, high cut, and level, and puts them back together: Surge XT's Mid-Side Tool. That makes it a quick way to keep the low end mono, brighten or darken only the width, narrow or widen a sound, or lean it left or right, all in one module.\n\nWith the matrix set to encode or decode, it only turns left and right into mid and side, or back, for other modules to work on in between, as the mid side split and join do.",
        inputs: &[
            ("audio", "The stereo sound."),
            ("mid low cut", "A high pass on the mid, in hertz, when the mid low cut setting is on."),
            (
                "mid band gain",
                "How far the bell on the mid lifts or cuts, in dB, when the mid band setting is on. It is an octave wide.",
            ),
            ("mid band frequency", "Where the bell on the mid is, in hertz. 300 Hz to begin with."),
            ("mid high cut", "A low pass on the mid, in hertz, when the mid high cut setting is on."),
            ("side low cut", "A high pass on the side, in hertz, when the side low cut setting is on."),
            ("side band gain", "How far the bell on the side lifts or cuts, in dB, when the side band setting is on."),
            ("side band frequency", "Where the bell on the side is, in hertz. 8 kHz to begin with."),
            ("side high cut", "A low pass on the side, in hertz, when the side high cut setting is on."),
            ("mid gain", "The mid's level, in dB, from -48 to 12."),
            ("side gain", "The side's level, in dB, from -48 to 12: down for narrower, up for wider."),
            (
                "balance",
                "Leans the result left or right, from -1, the left alone, to 1, the right alone. 0 leaves both.",
            ),
        ],
        outputs: &[("audio", "The sound put back together.")],
        settings: &[
            (
                "matrix",
                "What goes in and comes out. L-R > M-S > L-R takes left and right and gives them back; L-R > M-S gives mid on the left and side on the right; M-S > L-R takes mid on the left and side on the right and gives left and right.",
            ),
            ("mid low cut", "Whether the mid's low cut is on."),
            ("mid band", "Whether the mid's bell is on."),
            ("mid high cut", "Whether the mid's high cut is on."),
            ("side low cut", "Whether the side's low cut is on."),
            ("side band", "Whether the side's bell is on."),
            ("side high cut", "Whether the side's high cut is on."),
        ],
    },
    About {
        name: "frequency shifter (Surge XT)",
        text: "It moves every frequency of the sound up or down by the same number of hertz, by single-sideband modulation, as Surge XT's Frequency Shifter does.\n\nUnlike a pitch shifter, it doesn't keep harmonics in tune with one another, so a small shift makes a slow, swirling phasing beat, and a large one turns a note metallic, bell-like or clangorous. The right side can shift by a different amount from the left. Its delay and feedback shift each echo further than the last, for rising or falling spirals of echoes.",
        inputs: &[
            ("audio", "The sound to shift."),
            (
                "shift",
                "How far every frequency moves, in hertz, from -10,000 to 10,000: a few hertz either way for a gentle swirl, hundreds for a metallic clang. 0 to begin with.",
            ),
            (
                "right",
                "The right side's shift as a share of the left's, from -1 to 1. At 1 both sides shift alike and stay locked together; -1 shifts the right the other way, for a wide, spinning sound.",
            ),
            (
                "delay",
                "How long, in seconds, before the shifted sound is heard and fed back, from about 4 milliseconds to 32 seconds (the longest the delay holds is about 5 seconds at 48 kHz).",
            ),
            ("feedback", "How much of the shifted sound goes round again, from 0 to 1, each echo shifted further."),
            (
                "mix",
                "How much of the shifted sound is heard, from 0 for only the dry sound to 1, where it begins, for only the shifted sound.",
            ),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "ring modulator (Surge XT)",
        text: "It multiplies the sound by a carrier through a model of an analog diode ring, as Surge XT's Ring Modulator does, giving the sum and difference of every frequency in the two. That is the clangorous, bell-like, robotic sound of ring modulation, with the diodes' grit on top.\n\nThe carrier is one of the Surge sine oscillator's waves, in up to 16 detuned copies spread across the stereo field, or any sound you plug into its carrier input. Its output is mono unless unison spreads the copies, as Surge's is.",
        inputs: &[
            ("audio", "The sound to modulate."),
            ("carrier", "The carrier, when the shape is audio in: another sound to multiply by."),
            ("frequency", "The carrier's frequency, in hertz. Middle C, 261.6 Hz, to begin with."),
            ("unison detune", "How far apart the unison copies of the carrier are spread, in cents."),
            (
                "forward bias",
                "The voltage, from 0 to 1, below which the diodes pass nothing: higher leaves quiet parts of the sound out and roughens it.",
            ),
            (
                "linear region",
                "Where, from 0 to 1, the diodes stop bending and pass the sound straight: lower is a cleaner multiplication, higher a softer, more distorted one.",
            ),
            ("low cut", "A high pass on the result, in hertz, when the low cut setting is on."),
            ("high cut", "A low pass on the result, in hertz, when the high cut setting is on."),
            (
                "mix",
                "How much of the result is heard, from 0 for only the dry sound to 1, where it begins, for only the result.",
            ),
        ],
        outputs: &[("audio", "The modulated sound.")],
        settings: &[
            (
                "shape",
                "The carrier's wave: the sine oscillator's 32 shapes, wave 1 a pure sine, or audio in, the carrier input.",
            ),
            (
                "unison voices",
                "How many copies of the carrier, from 1 to 16, spread across the detune and panned from right to left.",
            ),
            (
                "absolute",
                "Surge's absolute switch on the detune. In Surge's ring modulator it drops the carrier about three and a half octaves below the frequency shown, and leaves the detune in cents; it is here so that Surge patches that used it sound as they did.",
            ),
            ("low cut", "Whether the low cut is on."),
            ("high cut", "Whether the high cut is on."),
        ],
    },
    About {
        name: "envelope (Surge XT)",
        text: "It is an ADSR with Surge XT's curves, as Surge's amp and filter envelopes play, worked out every 32 samples and moved smoothly between. Digital mode draws each stage by its shape; analog mode charges and discharges like a capacitor, for the softer, rounder movement of an analog synth, and its decay settles at the sustain squared rather than the sustain itself.\n\nIt begins when the key goes down and its gate is open, and keeps the voice sounding until its release ends. Its retrigger input starts it again, from nothing or from where it is, as a Surge LFO's step sequencer can; connect the Surge XT LFO's trigger outputs to it.",
        inputs: &[
            (
                "gate",
                "Opens and closes the envelope together with the key. It rests open, so the key alone plays it; connect a rhythm to open it in time while the key is held.",
            ),
            ("attack", "How long it takes to rise, in seconds, from 1/256 s, which is none at all, to 32 s."),
            (
                "decay",
                "How long it takes to fall, in seconds. In digital mode this is the time for the whole fall from 1 to 0 in the decay's curve, so it reaches a sustain above 0 sooner than this.",
            ),
            ("sustain", "Where it stays while the key is held, from 0 to 1."),
            ("release", "How long it takes to fall away after the key is let go, in seconds."),
            (
                "retrigger",
                "Begins the envelope again each time this opens while the key is held, as a Surge LFO's step sequencer or MSEG retriggers its envelopes: connect an LFO XT's amp or filter EG trigger here. Once released, it is left to fall.",
            ),
        ],
        outputs: &[("level", "The envelope, from 0 to 1.")],
        settings: &[
            (
                "mode",
                "Digital, each stage drawn by its shape; or analog, a capacitor charged and discharged, as Surge's Analog mode.",
            ),
            (
                "attack shape",
                "Convex rises fast and eases in; linear rises evenly; concave starts slow and rushes at the end. Digital mode only.",
            ),
            (
                "decay shape",
                "Linear, quadratic, or cubic: how the decay curves down to the sustain. Digital mode only.",
            ),
            (
                "release shape",
                "Linear, quadratic, or cubic: how the release curves away, cubic dying fastest at first. Surge's amp envelope is cubic by default. Digital mode only.",
            ),
            (
                "freeze release",
                "Surge's Freeze Release at Sustain Level: when the key is let go, the level holds where it was for the release's time, then stops.",
            ),
            (
                "retrigger from",
                "Where a retrigger begins it again: from nothing, rising from silence as at a new note; or from where it is, rising on from its level, as Surge does for a voice per key or a mono voice that restarts from its latest.",
            ),
        ],
    },
    About {
        name: "delay (Surge XT)",
        text: "It has a left and a right echo, each fed back into itself and across into the other: Surge XT's Dual Delay. The repeats pass through a clipper, a low cut and a high cut on each trip round, so they grow darker and thinner as they fade.\n\nEach side reads its line in tape or clean mode. In tape mode a change of time bends the pitch as a tape delay's does; in clean mode it crossfades to the new time instead. A slow modulation can sway the time for a wobble or a chorused echo. Turn the crossfeed up for ping-pong; push the feedback past the top and the clipper holds it, for long, dark, self-oscillating dub delays.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("left time", "How long until the left echo, in seconds. Surge's line holds about 5.5 seconds at 48 kHz."),
            ("right time", "How long until the right echo, in seconds. Not used while linked."),
            (
                "feedback",
                "How much of each echo is fed back into its own side, from -1 to 1: the gain is this cubed, so 0.5 is a gentle eighth and 1 repeats forever. Below 0 the echoes are inverted, a hollower sound, with feedback inverts on; off, a feedback below 0 feeds back as much as the same above.",
            ),
            (
                "crossfeed",
                "How much of each echo is fed across into the other side, from 0 to 1, cubed as the feedback is. Up, with the feedback down, the echoes ping-pong.",
            ),
            (
                "low cut",
                "A high pass on the echoes, in hertz, so each repeat grows thinner. 110 Hz to begin with; 0 for none.",
            ),
            (
                "high cut",
                "A low pass on the echoes, in hertz, so each repeat grows darker. About 2.5 kHz to begin with; past half the sample rate, none.",
            ),
            (
                "rate",
                "How fast the modulation sways the time, in hertz. A full sway up and down takes two cycles of this.",
            ),
            ("depth", "How far the modulation sways the time, in cents of pitch bend. 0 for none."),
            ("channel", "Which of the input's channels is echoed: -1 the left alone, 0 both, 1 the right alone."),
            ("mix", "How much echo is heard, from 0 for only the dry sound to 1 for only the echoes."),
            ("width", "How wide the echoes are, in dB on their side: 0 as they are, below 0 narrower, above 0 wider."),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            (
                "left mode",
                "Tape, where a time moved glides and bends the pitch as a tape delay's does; or clean, where it jumps to the new time through a short crossfade.",
            ),
            ("right mode", "The same for the right side. Not used while linked."),
            ("linked", "On, the right side follows the left's time and mode, as Surge's right time switched off."),
            (
                "clipping",
                "What the feedback passes through: off (beware, it can run away), a soft cubic clip, a tanh clip, a hard clip at full scale, or a hard clip 18 dB above it.",
            ),
            (
                "feedback inverts",
                "On, a feedback below 0 inverts the echoes, as Surge's feedback extended to bipolar; off, as Surge's plain feedback, it feeds back its size, the sign dropped.",
            ),
        ],
    },
    About {
        name: "chorus (Surge XT)",
        text: "Four voices read one short delay, each swept by a slow triangle of its own and spread across the stereo field, for the classic shimmering, widening chorus of Surge XT. It hears the sound summed to mono and makes its stereo from the voices.\n\nFeedback thickens it towards a flanger's ring, and a low and high cut shape what the voices add. With a short time and high feedback it goes metallic. CalmSynth's own chorus is the one for many more voices.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            (
                "time",
                "The delay the voices sweep about, in seconds: a few milliseconds is a chorus, under one a flanger.",
            ),
            ("rate", "How fast the voices sweep, in hertz."),
            ("depth", "How far the voices sweep, from 0 to 1, a share of the time."),
            (
                "feedback",
                "How much of the voices is fed back into the delay, from 0 to 1: up, the sound rings and thickens.",
            ),
            ("low cut", "A high pass on the voices, in hertz. 55 Hz to begin with; 0 for none."),
            ("high cut", "A low pass on the voices, in hertz. 3520 Hz to begin with; past half the sample rate, none."),
            (
                "mix",
                "How much of the voices is heard, from 0 for only the dry sound to 1, where it begins, for only the voices.",
            ),
            ("width", "How wide the voices are, in dB on their side: 0 as they are, below 0 narrower, above 0 wider."),
        ],
        outputs: &[("audio", "The chorused sound.")],
        settings: &[],
    },
    About {
        name: "flanger (Surge XT)",
        text: "It's an unusual flanger, Surge XT's: up to four combs, each tuned to a pitch, a spacing in semitones apart, and each swept by an LFO. That gives jet-plane whooshes and metallic swirls, and with feedback, ringing, resonant chords.\n\nIn its arpeggiated modes the combs take turns, stepping through the chord at the LFO's rate. With the combs alone and the spacing up, it makes strange pitched echoes. For the plain single-delay flanger, CalmSynth's own flanger is simpler.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the combs sweep, in hertz; in the arpeggiated modes, how fast they take turns."),
            ("depth", "How far the combs sweep, from 0 to 1."),
            (
                "voices",
                "How many combs sound, from 1 to 4; between whole numbers the last is part heard. Not used in the arpeggiated modes, where all four take turns.",
            ),
            ("base pitch", "The first comb's pitch, in hertz: the note the flanging rings at. Middle C to begin with."),
            (
                "spacing",
                "How far apart the combs are tuned, in semitones: 0 all on the base pitch, 7 a stack of fifths.",
            ),
            ("feedback", "How much the combs ring, from 0 to 1."),
            ("damping", "How much the feedback is damped, from 0 to 1."),
            ("width", "How wide the sound is, in dB on its side."),
            (
                "mix",
                "How loud the combs are, from -1 to 1; below 0 they are inverted, a hollower flange. 0.8 to begin with.",
            ),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[
            (
                "mode",
                "Dry and combs, the classic flanger; combs only, a vibrato; or either with the combs arpeggiated, taking turns.",
            ),
            (
                "wave",
                "The shape of the sweep: sine, triangle, sawtooth, a wandering noise, sample and hold, or square.",
            ),
        ],
    },
    About {
        name: "phaser (Surge XT)",
        text: "It sweeps a chain of up to sixteen all-pass filters with an LFO and mixes them with the dry sound, so that notches move through the spectrum in the classic swirling, whooshing phase sound. This is Surge XT's phaser.\n\nMore stages make more notches; feedback sharpens them into a ringing, resonant sweep; spread moves them apart. The LFO has seven waves, including noise and sample and hold, and can be stopped to hold the notches still where you set them.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("center", "Where the notches sit, from -1 to 1: two octaves down to two up."),
            (
                "feedback",
                "How much the stages are fed back, from -1 to 1: the further from 0, the sharper and more resonant the notches; below 0 the peaks and notches swap.",
            ),
            ("sharpness", "How narrow each stage's sweep of phase is, from -1 to 1."),
            ("rate", "How fast the LFO sweeps, in hertz. Not used while the rate is off."),
            ("depth", "How far the LFO sweeps the notches, from 0 to 1. It begins at 0: turn it up to hear the sweep."),
            (
                "stereo",
                "How far apart the left and right sweeps are, from 0, together, to 1, a quarter of a cycle apart.",
            ),
            ("mix", "How much of the phased sound is heard, from 0 to 1; a half gives the deepest notches."),
            ("width", "How wide the phased sound is, in dB on its side."),
            ("spread", "How far apart the stages' notches are, from 0 to 1. Not used in legacy mode."),
            (
                "tone",
                "A tone filter on the phased sound, from -1 to 1: below 0 a low pass darkens it, above 0 a high pass thins it. Even at 0 it gently rolls off the top, above 5 kHz. Not used while the tone filter is off.",
            ),
            ("phase", "Where the LFO stands, from 0 to 1 of its cycle, while the rate is off."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[
            (
                "stages",
                "How many all-pass stages a channel, from 2 to 16, more stages making more notches; or 1, Surge's legacy mode, a single stage swept wide.",
            ),
            ("wave", "The LFO's shape: sine, triangle, ramp, saw, square, a wandering noise, or sample and hold."),
            (
                "rate off",
                "On, the LFO stands still where the phase input puts it, for a fixed phaser tone you can sweep yourself. It begins on, as a new phaser in Surge does: turn it off, and the depth up, to hear the LFO sweep.",
            ),
            ("tone filter", "Whether the tone filter is in. Off, as it begins, the phased sound is left as it is."),
        ],
    },
    About {
        name: "rotary speaker (Surge XT)",
        text: "It is a Leslie cabinet, Surge XT's rotary speaker. The sound is made mono and split at 800 Hz. Above that, a spinning horn throws it about, its pitch bending as it comes and goes and its level swinging as it turns. Between 200 and 800 Hz a slower rotor swings the level; below 200 Hz the sound passes steady.\n\nBefore all that, the drive can push it through one of eight waveshapers, like an overdriven organ amp. Slow, it's the chorale; fast, the tremolo.",
        inputs: &[
            ("audio", "The sound to be spun."),
            ("horn rate", "How fast the horn spins, in hertz: under 1 a slow chorale, 6 or 7 a fast tremolo."),
            (
                "doppler",
                "How far the horn's coming and going bends the pitch, from 0 to 1. It begins at 0: turn it up to hear the horn.",
            ),
            ("tremolo", "How far the horn's turning swings the level, from 0 to 1. It begins at 0."),
            (
                "rotor rate",
                "How fast the low rotor turns, a share of the horn's rate, from 0 to 2: 0.7 is about a real cabinet's.",
            ),
            ("drive", "How hard the sound is driven into the waveshaper, from 0 to 1, while the drive is on."),
            ("width", "How wide the spinning sound is, in dB on its side."),
            ("mix", "How much of the cabinet is heard, from 0 for only the dry sound to 1. A third to begin with."),
        ],
        outputs: &[("audio", "The spun sound.")],
        settings: &[
            (
                "model",
                "Which waveshaper the drive goes through: soft, hard, asymmetric, sine, digital, OJD, full wave, or fuzz soft clip.",
            ),
            (
                "drive on",
                "Whether the sound is driven through the waveshaper at all. Off, as it begins, it is left clean.",
            ),
        ],
    },
    About {
        name: "floaty delay (Surge XT)",
        text: "Its read head can play faster, slower, or backwards, which makes it a dreamy, drifting delay: Surge XT's Floaty Delay. A sine and two smooth noises wander the time and a filter on the input, and the repeats are darkened and softly clipped on each trip round.\n\nThat makes tape-like wow and flutter, octave-up or reversed echoes, and hazy, floating ambience. Surge's effect was inspired by Daniel Arena's REAPER JS plug-in.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "How long until the echo, in seconds, from 0.02 to 8."),
            (
                "playrate",
                "How fast the echoes play back, from -5 to 5: 1 as they went in, 2 an octave up, 0.5 an octave down, below 0 backwards.",
            ),
            ("feedback", "How much of each echo is fed back, from 0 to 1."),
            (
                "cutoff",
                "A low pass on what goes into the delay, in hertz; the repeats are filtered too, two and a half octaves above it. 440 Hz to begin with.",
            ),
            ("resonance", "How much the input filter rings at its cutoff, from 0 to 1."),
            ("warp rate", "How fast the warp wanders, in hertz."),
            ("warp width", "How differently the warp wanders on the left and right, from 0, alike, to 1."),
            ("pitch depth", "How far the warp moves the time, bending the echoes' pitch, from 0 to 1."),
            ("filter depth", "How far the warp moves the input filter's cutoff, from 0 to 1."),
            ("low cut", "A high pass on the echoes, in hertz. 13.75 Hz to begin with, which does next to nothing."),
            (
                "mix",
                "How much echo is heard, from 0 for only the dry sound to 1 for only the echoes. 0.3 to begin with.",
            ),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[],
    },
    About {
        name: "ensemble (Surge XT)",
        text: "It is the lush, shimmering chorus of the string machines, as Surge XT's Ensemble makes it: three short delays shared between left and right, each swept by two sine LFOs. The delays are a model of the bucket-brigade (BBD) chips those machines used, by Jatin Chowdhury, with their gritty saturation and dark filtering, or a clean digital delay if you'd rather.\n\nIt's the classic way to turn a plain saw into a string ensemble, and a warm, wide, vintage chorus besides.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            (
                "anti-alias filter",
                "How bright the sound going into the delays is, in hertz; it opens and closes with the clock, as a real bucket brigade's does. 6 kHz to begin with.",
            ),
            ("rate 1", "How fast the slow wobble sweeps the delays, in hertz."),
            ("depth 1", "How far the slow wobble sweeps them, from 0 to 1."),
            ("rate 2", "How fast the fast wobble sweeps the delays, in hertz."),
            ("depth 2", "How far the fast wobble sweeps them, from 0 to 1."),
            (
                "clock",
                "The bucket brigade's clock, in kHz, from 1.5 to 100: lower is a longer delay, darker and grittier; higher is shorter and cleaner.",
            ),
            ("saturation", "How much of the bucket brigade's saturation is heard, from 0 to 1."),
            ("feedback", "How much of the delays is fed back, from 0 to 1, for a more resonant, flanging sound."),
            ("width", "How wide the ensemble is, from -1, swapped, through 0, mono, to 1, as it is."),
            (
                "mix",
                "How much of the ensemble is heard, from 0 for only the dry sound to 1, where it begins, for only the ensemble.",
            ),
            (
                "reconstruction filter",
                "A low pass on what comes out of the delays, in hertz, as on the real chips' outputs. 6 kHz to begin with; past half the sample rate, none.",
            ),
        ],
        outputs: &[("audio", "The thickened sound.")],
        settings: &[(
            "type",
            "Which delay: a clean digital delay, or a bucket brigade of 128 to 4096 stages, the more stages the longer and darker the delay at a given clock.",
        )],
    },
    About {
        name: "tape (Surge XT)",
        text: "It is Jatin Chowdhury's CHOW Tape Model, as Surge XT has it, in three sections that can each be switched off.\n\nHysteresis is the tape's magnetism, solved as the physics has it: a warm, rounded saturation that thickens the low end and softens transients, with a tone tilt before it. Loss is the playback head, which dulls the highs more the slower the tape and the wider the gap, and adds a head bump in the bass. Degrade wears the tape out: dropouts that come and go, hiss, a darker top, and random changes of level.\n\nIt has no wow or flutter; CalmSynth's own tape is the one with those.",
        inputs: &[
            ("audio", "The sound to be put on tape."),
            ("drive", "How hard the tape is driven, from 0 to 1: more drive, more saturation."),
            (
                "saturation",
                "How soon the tape saturates, from 0 to 1: higher saturates at lower levels, more squashed and dense.",
            ),
            (
                "bias",
                "The tape's bias, from 0 to 1: low bias gives a grittier, more distorted sound, high bias a cleaner one.",
            ),
            (
                "tone",
                "A tilt before the tape, from -1 to 1: positive lifts the treble and lowers the bass, negative the other way, up to 18 dB at 800 Hz.",
            ),
            ("speed", "The tape's speed, in inches a second, from 1 to 30: slower tape loses more of the highs."),
            (
                "gap",
                "The playback head's gap, in microns, from 1 to 50: wider dulls the highs and moves the head bump down.",
            ),
            (
                "spacing",
                "How far the tape is from the head, in microns, from 0.1 to 20: further dulls the highs steeply.",
            ),
            ("thickness", "How thick the tape is, in microns, from 0.1 to 50: thicker dulls the highs gently."),
            ("depth", "How deep the degrade goes, from 0 to 1: the dropouts' strength and, with the amount, the hiss."),
            ("amount", "How much degrade, from 0 to 1: more hiss, a darker top, and more frequent dropouts."),
            (
                "variance",
                "How much the degrade wanders at random, from 0 to 1: the darkness, level, and dropouts' timing scattered.",
            ),
            ("mix", "How much of the tape is heard, from 0 for only the dry sound to 1 for only the tape."),
        ],
        outputs: &[("audio", "The sound through the tape.")],
        settings: &[
            ("hysteresis", "Whether the hysteresis section, the tape's saturation and the tone before it, is on."),
            (
                "solver",
                "How the hysteresis is solved: RK2 is the lightest, RK4 the usual, NR4 and NR8 Newton-Raphson, closer still and heavier. Each sounds slightly different when driven.",
            ),
            ("loss", "Whether the loss section, the playback head's dulling and head bump, is on."),
            (
                "degrade",
                "Whether the degrade section, the dropouts, hiss, and wear, is on. On, it darkens the very top a little even at a depth of 0, as Surge's does.",
            ),
        ],
    },
    About {
        name: "chow (Surge XT)",
        text: "It flattens one side of the wave wherever it passes the threshold, by the ratio: a compressor with no attack or release, which makes it a distortion. This is Surge XT's CHOW, Jatin Chowdhury's \"truculent\" distortion. Flip chooses which side.\n\nBecause only one side is squashed, the result is lopsided and buzzy, rich in even harmonics: rude when pushed, or a touch of asymmetry with a high threshold. Its threshold acts about 12 dB higher than it reads, in Surge as here.",
        inputs: &[
            ("audio", "The sound to be squashed."),
            (
                "threshold",
                "Where the squashing begins, in dB from -96 to 0: lower is more distorted. It acts about 12 dB higher than it reads, as in Surge.",
            ),
            ("ratio", "How hard the wave is squashed past the threshold, from 1, not at all, to 20, nearly flat."),
            ("mix", "How much of it is heard, from 0 for only the dry sound to 1 for only the squashed."),
        ],
        outputs: &[("audio", "The sound, squashed.")],
        settings: &[("flip", "Whether it squashes the negative side of the wave instead of the positive.")],
    },
    About {
        name: "resonator (Surge XT)",
        text: "It rings three resonant filters side by side, after a waveshaper that bends the sound a little more on one side than the other, as the Polymoog's power supply did: Surge XT's Resonator. Each band rings at its own frequency, through a low pass, band pass, or high pass as the mode says.\n\nIt gives a sound the hollow, vocal ring of a body or a formant: on drums and plucks it makes three pitched tones sing out, and swept it talks. In Surge the bands are held to a low, a middle and a high range; here every band reaches from 60 Hz to 7.5 kHz unless you switch its range back to Surge's.",
        inputs: &[
            ("audio", "The sound to be rung."),
            (
                "frequency #",
                "Where the band rings, in hertz, from 60 Hz to 7.5 kHz. Band 1 begins at 150 Hz, band 2 at 700 Hz, band 3 at 3.5 kHz.",
            ),
            ("resonance #", "How sharply the band rings, from 0 to 1. The mode keeps it from ringing on by itself."),
            ("gain #", "How loud the band is, as a multiplier: 0.5, where it begins, is -6 dB, and 0 silences it."),
            ("gain", "The level of the rung sound, in dB."),
            ("mix", "How much of the rung sound is heard, from 0 for only the sound put in to 1 for only the bands."),
        ],
        outputs: &[("audio", "The sound with its bands rung.")],
        settings: &[
            (
                "mode",
                "What the bands are: low pass, keeping what is below each frequency with a peak at it; band pass, keeping only around each frequency; band pass + notch, the same with the middle band turned over, so that it cuts a notch where it meets the others; or high pass. Surge's Mode; band pass to begin with.",
            ),
            (
                "frequency 1 extended",
                "On, frequency 1 reaches from 60 Hz to 7.5 kHz, as Surge's extended range; off, it is held to its own band, 60 to 300 Hz, however far it is modulated.",
            ),
            ("frequency 2 extended", "The same for frequency 2, whose own band is 300 to 1,500 Hz."),
            ("frequency 3 extended", "The same for frequency 3, whose own band is 1,500 to 7,500 Hz."),
            (
                "resonance 1 extended",
                "On, resonance 1 goes past 0 to 1 when modulated there, as Surge's extended range; off, it stops at 0 and 1.",
            ),
            ("resonance 2 extended", "The same for resonance 2."),
            ("resonance 3 extended", "The same for resonance 3."),
        ],
    },
    About {
        name: "combulator (Surge XT)",
        text: "Three comb filters side by side, each a short echo fed back into itself, ring at their frequencies and every harmonic of them: this is Surge XT's Combulator. The second and third are tuned around the first and panned apart.\n\nIt turns any sound, even a drum or a burst of noise, into a pitched, metallic or plucked chord, from a gentle shimmer to a buzzing drone. With extra noise, the combs are also excited by noise that rises and falls with the sound, so even a quiet, dull input rings.",
        inputs: &[
            ("audio", "The sound to be rung."),
            (
                "extra noise",
                "How much noise is mixed into the combs, from 0 to 1, as loud as the sound put in and following it, so that it rings only while the sound plays.",
            ),
            ("frequency 1", "Where the first comb rings, in hertz; C4 to begin with. Surge's Center."),
            (
                "offset #",
                "How far the comb rings from the first, in semitones, a quarter above and below to begin with, for a slow beating chorus.",
            ),
            ("frequency #", "Where the comb rings, in hertz, when it is set absolute."),
            (
                "feedback",
                "How long and loud the combs ring, from -1 to 1. Negative rings an octave lower and hollower, on the odd harmonics only.",
            ),
            (
                "tone",
                "Darker below 0, a low pass coming down, and brighter above, a high pass going up. 0 leaves it open.",
            ),
            ("gain #", "How loud the comb is, as a multiplier: 0.5, where each begins, is -6 dB."),
            ("pan #", "Where the comb sits, from -1 left to 1 right. The first comb is in the middle."),
            ("mix", "How much of the combs is heard, from 0 for only the sound put in to 1 for only the combs."),
        ],
        outputs: &[("audio", "The sound with its combs rung.")],
        settings: &[
            (
                "comb # absolute",
                "Whether the comb has its own frequency in hertz rather than an offset from the first comb. Surge's extended range for Offset 2 and 3.",
            ),
            (
                "tone filter",
                "Whether the tone control is on; off, its filters are left out altogether, as Surge's Tone switched off.",
            ),
        ],
    },
    About {
        name: "vocoder (Surge XT)",
        text: "It splits the sound it is on, the carrier, into up to 20 bands, and makes each band as loud as the same band of a second sound, the modulator, as Surge XT's vocoder does. Talk or sing into the modulator input and play a bright pad or saw through the audio input, and the pad speaks.\n\nEach band is a narrow band pass, and the bands are spread evenly in pitch from the min frequency to the max. CalmSynth's own vocoder is another design; this one is Surge's, as Surge's patches have it.",
        inputs: &[
            ("audio", "The carrier: the sound to be shaped, best bright and steady, a saw or a noisy pad."),
            (
                "modulator",
                "The modulator, whose loudness in each band shapes the carrier: a voice, drums, anything with a changing spectrum. With nothing here the vocoder is silent at a mix of 1.",
            ),
            ("gain", "How much the modulator is raised or lowered before it is measured, in dB."),
            (
                "gate",
                "How quiet a band of the modulator must be before it is taken as silence, in dB below the gain; -96 lets everything through. Raise it to keep background hiss from opening the bands.",
            ),
            ("env follow", "How fast each band follows the modulator, from 0, smooth and slow, to 1, quick and crisp."),
            ("Q", "How narrow the bands are, from -1, wider and smoother, to 1, narrower and more resonant."),
            ("min frequency", "The lowest band's frequency, in hertz. 180 Hz to begin with."),
            ("max frequency", "The highest band's frequency, in hertz. 7.5 kHz to begin with."),
            (
                "range",
                "How much wider (up to 1) or narrower (down to -1) the modulator's bands are spread than the carrier's: away from 0, the modulator's spectrum is stretched or squeezed onto the carrier, shifting the voice's formants.",
            ),
            (
                "center",
                "Moves the modulator's bands up (towards 1) or down (towards -1) against the carrier's, shifting the voice's formants.",
            ),
            ("mix", "How much is vocoded, from 0 for only the carrier to 1 for only the vocoded sound."),
        ],
        outputs: &[("audio", "The vocoded sound.")],
        settings: &[
            (
                "bands",
                "How many bands, from 4 to 20, used in fours: fewer is cruder and more robotic, more is clearer.",
            ),
            (
                "modulator input",
                "Which of the modulator's sides is measured: mono sums both, left or right takes one, and stereo measures each side for its own side of the carrier.",
            ),
        ],
    },
    About {
        name: "convolution (Surge XT)",
        text: "It plays the sound through an impulse response, a WAV file of a room, a hall, a cabinet, or anything struck once, so that it takes on that space or body: Surge XT's convolution. It adds no latency.\n\nWhat sets it apart is what it does to the response: stretch or squeeze it, trim it from the front, or turn it back to front for a swelling, reversed reverb, then tilt it brighter or darker and cut it low and high. With no response loaded, the sound passes as it is. CalmSynth's convolver is the plainer cousin; this one is Surge's, as Surge's patches have it.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            (
                "pre-delay",
                "How long, in seconds, before the response begins, up to 1. Once a pre-delay has been set, the convolved sound is a little darker, above about 11 kHz, as Surge's is.",
            ),
            (
                "tilt center",
                "Where the tilt pivots, in hertz: below it is lowered and above it raised, or the other way round. Heard only with the tilt setting on.",
            ),
            (
                "tilt slope",
                "How far the tilt goes, in dB, from -12 to 12: at 6, the top is 6 dB louder and the bottom 6 dB quieter; negative darkens.",
            ),
            ("low cut", "A high pass on the convolved sound, in hertz. Heard only with the low cut on setting on."),
            ("high cut", "A low pass on the convolved sound, in hertz. Heard only with the high cut on setting on."),
            ("mix", "How much is convolved, from 0 for only the dry sound to 1 for only the convolved."),
        ],
        outputs: &[("audio", "The sound, convolved.")],
        settings: &[
            (
                "sample",
                "The impulse response, a WAV file. One channel is heard on both sides; of two, each side its own.",
            ),
            ("embedded", "Whether the response is saved inside the patch, so the patch carries it wherever it goes."),
            (
                "size",
                "How far the response is stretched, from 0.5, half as long and higher, to 2, twice as long and lower. 1 leaves it as it was.",
            ),
            (
                "start",
                "How much of the response is cut from its front, from 0 to 0.9 of it; with reverse on, from its end instead.",
            ),
            (
                "reverse",
                "Whether the response is turned back to front from the reverse point on, so the tail swells up rather than dying away.",
            ),
            (
                "reverse from",
                "Where the turning back begins, from 0, the whole response reversed, to 0.5, the second half.",
            ),
            ("tilt", "Whether the tilt is heard."),
            ("low cut on", "Whether the low cut is heard."),
            ("high cut on", "Whether the high cut is heard."),
        ],
    },
    About {
        name: "probe",
        text: "It passes a signal through untouched and speaks what it hears: the last value, the mean, the lowest and highest, the peak or RMS level in decibels, or the value read as a note or as hertz. It speaks once, at regular intervals, or whenever its trigger opens. Use it to check what a patch is doing without having to listen: how loud a sound is, or how far an LFO reaches.\n\nIt does not detect pitch. Note and frequency read the signal itself as a pitch, so probe a pitch signal, such as the note module's pitch, not the sound of an oscillator.\n\nAs a per-voice module, it speaks of the note most lately pressed, or of every voice. On a source of notes, such as the pitch detector or a sequencer, the latest note is the source's own latest, not the keyboard's. A new probe put into a path of sound reads its peak.",
        inputs: &[
            ("audio", "The signal to be measured, passed through untouched."),
            (
                "trigger",
                "When it speaks at trigger, it speaks a reading each time this gate opens, summing up everything since the last. When it speaks once or every interval, the gate opening starts it again, as a new note does, so its windup counts from there. Connected straight from a source's gate, such as the pitch detector's or a sequencer's, every new note counts as an opening, even with no gap before it.",
            ),
        ],
        outputs: &[("audio", "The signal, untouched.")],
        settings: &[
            (
                "reads",
                "What it measures. Value is the latest value. Mean is the average. Range is the lowest and highest. Peak is the loudest point and RMS the average loudness, both in decibels. Note is the nearest note and how many cents off it is; frequency is in hertz.",
            ),
            (
                "when",
                "When it speaks. Once speaks one reading after its windup. Every interval speaks again and again. At trigger speaks whenever its trigger opens.",
            ),
            (
                "windup",
                "How long it waits after a note starts before its first reading, in seconds, so the note's attack doesn't colour the reading.",
            ),
            (
                "interval",
                "How long each reading covers, in seconds, and how often it speaks when set to every interval.",
            ),
            (
                "voices",
                "Which voices it reports. Latest note reports only the most recently played note. Every voice reports each voice that is sounding.",
            ),
        ],
    },
    About {
        name: "step sequencer",
        text: "It plays a loop of steps while a key is held, one note at a time, each step a note, a rest, or a glide. Its pitches count from the key you're holding, so the pattern transposes as you play, or from a fixed key of its own.\n\nConnect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys; or use them anywhere a signal goes.\n\nIts step length is in beats and always follows the host's tempo. It can start from its first step whenever a key goes down with none held, or lock to the host so its steps fall on the song's beats and bars. A key pressed in the middle of a step roots the next step, not the current one. Steps are added and removed as an MSEG's points are; their semitones can't be modulated yet.",
        inputs: &[
            (
                "step length",
                "How long each step is, in beats of the host's tempo: 0.25, a sixteenth note, to begin with.",
            ),
            (
                "gate length",
                "How much of its step a note sounds, from 0 to 1: a half to begin with. At 1 the notes join with no gap, each still a note of its own.",
            ),
        ],
        outputs: &[
            (
                "pitch",
                "The note's pitch, in semitones from the A at 440 Hz: the root plus the step's semitones. It stays where it was through a rest.",
            ),
            (
                "gate",
                "While a note sounds, its number: 1 for the first, 2 for the next, and so on, a glide keeping the number of the note it ties from. 0 between notes.",
            ),
            ("velocity", "The held key's velocity, times the step's."),
        ],
        settings: &[
            ("steps", "How many steps the loop has, 1 to 64. A step added copies the last one."),
            (
                "timing",
                "When it plays. From the first key starts it from the beginning whenever a key goes down with none held. With the host lines it up with the host's song while the song plays, so its notes fall on the host's beats and bars wherever you press a key; while the song is stopped it plays from the first key.",
            ),
            (
                "root",
                "Where the steps' semitones count from: the key held most recently, so the pattern follows your hand, or a fixed key.",
            ),
            ("root key", "The fixed root, as a MIDI key number: 60 is middle C."),
            (
                "step # kind",
                "What the step does. A note begins a new note. A rest is silent. A glide ties the note before it on into this step at this step's pitch; after a rest, it begins a note.",
            ),
            ("step # semitones", "The step's pitch, in semitones from the root, -48 to 48."),
            ("step # velocity", "The step's velocity, from 0 to 1, multiplied by the held key's: for accents."),
        ],
    },
    About {
        name: "polyphonic sequencer",
        text: "It plays a loop of notes, each with its own start, length, pitch, and velocity, as many at once as overlap, so it can play chords and overlapping lines, which the step sequencer, one note at a time, can't. It plays while a key is held, counting its pitches from that key or from a fixed key of its own.\n\nEach note sounds on a channel of its own, so whatever you connect after it is copied for each, as for each key held. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys.\n\nImport MIDI clip fills it from a MIDI file, keeping the timing. Like the step sequencer, it can start from the loop's start when a key goes down with none held, or lock to the host's song.",
        inputs: &[],
        outputs: &[
            ("pitch", "The note's pitch, in semitones from the A at 440 Hz: the root plus the note's semitones."),
            (
                "gate",
                "While a note sounds, its number, counted across every channel in the order the notes start, every time round the loop. 0 between notes.",
            ),
            ("velocity", "The held key's velocity, times the note's."),
        ],
        settings: &[
            (
                "loop length",
                "How long the loop is, in beats of the host's tempo, from a quarter to 1024. A note that runs past the end carries on into the start of the next time round.",
            ),
            ("notes", "How many notes there are, 1 to 1024. A note added copies the last one, a beat later."),
            (
                "timing",
                "When it plays. From the first key starts it from the beginning whenever a key goes down with none held. With the host lines it up with the host's song while the song plays, so its notes fall on the host's beats and bars wherever you press a key; while the song is stopped it plays from the first key.",
            ),
            (
                "root",
                "Where the notes' semitones count from: the key held most recently, so the pattern follows your hand, or a fixed key, as an imported clip has.",
            ),
            ("root key", "The fixed root, as a MIDI key number: 60 is middle C."),
            ("note # start", "Where the note starts in the loop, in beats from its start."),
            ("note # length", "How long the note sounds, in beats."),
            ("note # semitones", "The note's pitch, in semitones from the root."),
            ("note # velocity", "The note's velocity, from 0 to 1, multiplied by the held key's."),
        ],
    },
    About {
        name: "pitch detector",
        text: "Listens to a sound and plays notes from its pitch, so you can sing or play an instrument into a synth. Connect a sound to its audio input, often the host input, and connect its pitch, gate, and velocity to a note module's inputs. That group of voices then plays what you sing instead of the keys.\n\nIt is made for one voice or instrument at a time. It finds a single pitch, so a chord gives one of its notes, or none.\n\nA note only plays while the sound is loud enough and pitched. The threshold is a gate on the level: below it, nothing plays. The clarity input says how pitched the sound must be. A steady sung vowel scores near 1, while breath, noise, and most consonants score low, so they never play notes, even above the threshold. When the sound stops being both loud and pitched, the note ends after the hold time. A short hold ends notes quickly; a longer one bridges short gaps, such as a consonant in the middle of a phrase.\n\nIn continuous mode, one note lasts the whole phrase, and its pitch follows the sound exactly, including slides and vibrato. In notes mode, the pitch snaps to the nearest semitone, and each new semitone is a new note. The sound has to stay more than 0.6 of a semitone away from the note for the settle time before a new note begins, so vibrato around a note doesn't trigger new ones.\n\nWith transients on, a sudden rise in level starts a new note even on the same pitch. So each syllable you sing on one pitch is a note of its own, and an envelope starts again for each.\n\nThe pitch arrives a little late, about 1 divided by the lowest frequency: 17 ms at the default of 60 Hz. Raise the lowest to the bottom of your voice for a quicker response.\n\nThe clarity output is useful on its own as a modulation source, for example to open a filter as you move from breath to a sung tone.",
        inputs: &[
            ("audio", "The sound to listen to. A stereo sound is heard as the average of its two sides."),
            (
                "threshold",
                "The gate's level, in dB. Notes only play above it. The gate closes again 6 dB below it, so it doesn't flicker at the edge.",
            ),
            (
                "clarity",
                "How pitched the sound must be to play, from 0 to 1. Raise it if noise or breath play notes; lower it if a rough or breathy voice drops out.",
            ),
            ("hold", "How long a note keeps sounding after the sound stops being loud and pitched, in seconds."),
            (
                "settle",
                "In notes mode, how long the sound must stay on a new semitone before it becomes a new note, in seconds.",
            ),
            (
                "sensitivity",
                "With transients on, how small a rise in level starts a new note, from 0 to 1. At 0 only sharp attacks do; at 1, even gentle ones do.",
            ),
        ],
        outputs: &[
            (
                "pitch",
                "The note's pitch, in semitones from the A at 440 Hz, as the sequencers give it. Connect it to a note module's pitch in.",
            ),
            ("gate", "The note's number while it sounds, and 0 between notes. Connect it to a note module's gate in."),
            ("velocity", "How loud the sound was when the note began, from 0 at the threshold to 1 at 0 dB."),
            ("clarity", "How pitched the sound is right now, from 0 to 1."),
        ],
        settings: &[
            (
                "mode",
                "Continuous plays one note per phrase that follows the sound's pitch exactly. Notes snaps to semitones, with each new semitone a new note.",
            ),
            (
                "transients",
                "On by default. A sudden rise in level starts a new note, even on the same pitch. When off, only a change of pitch or a gap starts one.",
            ),
            (
                "lowest",
                "The lowest pitch it listens for, in Hz. Lower values take longer to respond, so set it just below the lowest note you will sing or play.",
            ),
            ("highest", "The highest pitch it listens for, in Hz."),
        ],
    },
    About {
        name: "arpeggiator",
        text: "It plays the keys you hold one at a time, a step each, in time with the host. It walks them in the order you pressed them, every key at each octave before the next octave up, going forward, back, or there and back, with the ends played once or twice; it can't yet order them by pitch. Off plays the keys as they are held, untouched.\n\nA sixteen-step pattern can skip steps for a rhythm, and a lowest and highest key let it arpeggiate only part of the keyboard. With keys sound until played, a key you press sounds as itself straight away until the arpeggiator reaches it, as RMPx's arpeggiator does.\n\nEach note sounds for its note length on a channel of its own, so notes may overlap; a step that comes back to a note still sounding starts it again. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys.",
        inputs: &[
            (
                "step length",
                "How long each step is, in beats of the host's tempo: 0.25, a sixteenth note, to begin with.",
            ),
            ("note length", "How long each note sounds, in seconds, unless its key is let go first."),
            ("lowest key", "The lowest key it plays, as a MIDI key number; keys below are left alone."),
            ("highest key", "The highest key it plays, as a MIDI key number; keys above are left alone."),
            (
                "octaves",
                "How many octaves it climbs, 1 to 4: every key at the first octave, then every key an octave up, and so on.",
            ),
            (
                "pattern",
                "Turns the step pattern on, at 0.5 and above: a step whose place among the sixteen is off then plays nothing, the pattern going round with the steps. With no place on, it plays the keys as they are held.",
            ),
            ("step #", "Whether this place in the pattern plays: on at 0.5 and above."),
        ],
        outputs: &[
            ("pitch", "The note's pitch, in semitones from the A at 440 Hz: its key and its octave."),
            ("gate", "While a note sounds, its number: 1 for the first, 2 for the next, and so on. 0 between."),
            ("velocity", "The velocity its key was struck with."),
        ],
        settings: &[
            (
                "mode",
                "The order of the steps. Off plays the keys as you hold them, each its own note, as if there were no arpeggiator. Forward plays the keys in the order you pressed them, then again; back plays them the other way. Forward and back goes up and down, turning at the ends without playing them twice; back and forward starts from the top. The ends twice modes play each end twice as they turn.",
            ),
            (
                "timing",
                "When it plays. From the first key starts its steps when a key goes down with none held. With the host lines them up with the host's song while it plays, so they fall on the host's beats.",
            ),
            (
                "keys sound until played",
                "On, a key sounds as itself from the moment you press it until the arpeggiator first reaches it at its own octave, where it begins again for its note length; off, a key sounds only when it is played.",
            ),
            (
                "notes at once",
                "How many notes it carries at once, 1 to 32: its channels. A step that comes when every channel is taken plays nothing.",
            ),
        ],
    },
    About {
        name: "stack",
        text: "Joins sources of notes into one. Each source, such as the keys or a sequencer, has a block of inputs: connect its pitch, gate, and velocity there. Every note that begins in any block takes the stack's lowest free channel until it ends, its pitch moved by its block's semitones, so what follows the stack is copied for each channel and a note's voices play them all. Three blocks of the keys at 0, 4, and 7 semitones play every key you hold as a major chord; a sequencer's block beside the keys' plays both together.",
        inputs: &[
            ("source # pitch", "The pitch of the block's source, in semitones from the A at 440 Hz."),
            (
                "source # gate",
                "The gate of the block's source, its notes' numbers. What is connected here says which source the block carries.",
            ),
            ("source # velocity", "The velocity of the block's source, from 0 to 1."),
            ("source # pressure", "The pressure of the block's source, from 0 to 1."),
        ],
        outputs: &[
            ("pitch", "The pitch of each note it carries, with its block's semitones added."),
            ("gate", "Each note's number, as its source gives it, while it sounds."),
            ("velocity", "Each note's velocity."),
            ("pressure", "Each note's pressure."),
        ],
        settings: &[
            ("sources", "How many sources it joins, 2 to 8, each a block of inputs."),
            (
                "notes at once",
                "How many notes it carries at once, 1 to 128: its channels. A note beginning when every channel is taken is dropped. A sequencer's channels are taken from the start, for good.",
            ),
            ("source # semitones", "How far the block's notes are moved, in semitones, -48 to 48."),
        ],
    },
    About {
        name: "transport",
        text: "It gives where the host's song is, as signals: its position in beats, how far through the bar and the beat it is, whether it is playing, and its tempo. The position stands still while the song is stopped, and the bar follows the host's time signature. Use it to lock an LFO or a sequence to the song, or to change a sound as the song plays.",
        inputs: &[],
        outputs: &[
            (
                "position",
                "The song's position in beats from its start, counted in quarter notes as hosts count them. It stands still while the song is stopped.",
            ),
            (
                "bar phase",
                "How far through its bar the song is, from 0 at the bar's start to just below 1 at its end, by the host's time signature.",
            ),
            ("beat phase", "How far through its beat the song is, from 0 to just below 1."),
            ("playing", "1 while the song plays, and 0 while it is stopped."),
            ("tempo", "The host's tempo, in beats a minute."),
        ],
        settings: &[],
    },
    About {
        name: "MIDI notes",
        text: "The keys the host plays, as notes you can change before they become voices. Whatever you connect after it is copied once for every key held, so a function of x + 4 on its pitch, its range set to any, transposes every key by a major third, and a comparator on its pitch multiplied into its gate splits the keyboard. Send the result to the note's inputs to play it. Every patch has one, and it cannot be removed.",
        inputs: &[],
        outputs: &[
            ("pitch", "The key's pitch, in semitones from the A at 440 Hz."),
            (
                "gate",
                "While the key is held, the note's number: 1 for the first note played, 2 for the next, and so on. 0 once the key is let go. A new number is a new note, so a key played again needs no gap, and the same number with a moving pitch is one note gliding.",
            ),
            ("velocity", "How hard the key was struck, from 0 to 1."),
            ("pressure", "How hard the key is pressed after it is struck, from 0 to 1: polyphonic aftertouch."),
        ],
        settings: &[],
    },
    About {
        name: "note",
        text: "The note being played, as signals: its pitch, gate, velocity, the wheels, and more. Use it to send velocity to a filter's cutoff, the pitch to an effect's time, or the mod wheel anywhere. With notes from MIDI notes connected to its gate in, the voices play those notes in place of the keys, so you can transpose them or let only some through on the way.\n\nIt also holds what belongs to the whole patch: the bend range, where the mod wheel starts, how random numbers are seeded, and the polyphony settings. Every patch has one, and it cannot be removed.",
        inputs: &[
            (
                "pitch in",
                "The pitch of each note coming in, in semitones from the A at 440 Hz. A held note follows it straight, without a glide, updated every 32 samples. With nothing connected, each note plays at its key.",
            ),
            (
                "gate in",
                "Where the notes come in, as MIDI notes' gate gives them: each new whole number is a new note, and 0 lets it go. Release hold and the sustain pedal work on them as on keys. With nothing connected, the voices play the keys.",
            ),
            (
                "velocity in",
                "How hard each note coming in was struck, from 0 to 1, taken when it begins. With nothing connected, the key's own.",
            ),
            (
                "pressure in",
                "How hard each note coming in is pressed, from 0 to 1. With nothing connected, the key's own.",
            ),
        ],
        outputs: &[
            ("velocity", "How hard the key was struck, from 0 to 1."),
            ("gate", "1 while the key is held, and 0 once it is released."),
            (
                "key",
                "The key played, in whole semitones from the A at 440 Hz. It jumps straight to each new key, even while the pitch glides.",
            ),
            (
                "pitch",
                "The pitch of the note, in semitones from the A at 440 Hz. It glides between keys when glide is on, and bends with the pitch wheel.",
            ),
            (
                "pedal",
                "1 while the sustain pedal is down, 0 when it is up. The pedal already holds every key's release without this; it's for a patch that wants more, such as a damper that follows the pedal.",
            ),
            (
                "mod wheel",
                "Where the mod wheel is, from 0 to 1, on any channel. It glides a few milliseconds to each new position so it doesn't click. For other controllers, use a MIDI controller module.",
            ),
            (
                "pitch bend",
                "Where the pitch wheel is, from -1 to 1, resting at 0. Every note already bends by the bend range; this is for sending the wheel elsewhere, such as to a filter.",
            ),
            (
                "aftertouch",
                "How hard the keys are pressed after they are struck, from 0 to 1: channel pressure, the same for every note.",
            ),
            (
                "pressure",
                "How hard this note's own key is pressed after it is struck, from 0 to 1: polyphonic aftertouch. It starts at 0 with each note.",
            ),
            (
                "random",
                "A random number from -1 to 1, drawn when the note begins and held for its whole length, different for every note.",
            ),
            (
                "random 2",
                "A second random number from -1 to 1, drawn apart from the first, for a second thing to vary by chance.",
            ),
            (
                "order",
                "Which note this is among those playing when it began: 1 for a note on its own, 2 for one played while another was held, and so on, fixed for the note's length. Use it to spread a chord across the stereo field, or to play each note of a chord differently.",
            ),
        ],
        settings: &[
            (
                "bend range",
                "How far the pitch wheel bends every note at its ends, in semitones, from 0 to 48. 2 to begin with, as on most synthesizers.",
            ),
            (
                "mod wheel at start",
                "Where the mod wheel sits, from 0 to 1, until the host moves it. 0 to begin with; a patch imported from Serum takes its preset's position.",
            ),
            (
                "random seed",
                "Where the random numbers come from. By time draws them afresh each time the instance is loaded, so they differ between sessions. Fixed draws them from the seed, the same every time.",
            ),
            ("seed", "Which series of random numbers a fixed seed gives, a whole number from 0 to 1,000,000."),
            (
                "order counts",
                "What a note's order counts. Held keys counts the keys held down, or by the sustain pedal, so a new phrase starts again at 1 while old notes ring out. Sounding voices counts every note still sounding, released tails too.",
            ),
            (
                "polyphony",
                "How many notes play at once. Mono with glide plays one note legato, gliding to each new key; mono retriggering plays one note, each key afresh; or 1 to 64 voices. 16 to begin with.",
            ),
            (
                "notes held",
                "The most notes held at once, all or 1 to 64. A note beyond them lets go of the one held longest, which rings out. For plucks, 1 holds one note and lets the rest ring.",
            ),
            (
                "smart glide",
                "How a chord's notes glide from the chord before. Off, they don't. Retargeting pairs each new note with a voice of the last chord so they move least, and re-pairs as more notes arrive. Nearest gives each new note the free voice nearest it. From the last note glides every note from the pitch of the note struck last, as Serum's poly portamento does.",
            ),
            (
                "chord window",
                "How long after a chord's first note its other notes still count as part of it, in milliseconds.",
            ),
            (
                "glide by",
                "Whether every glide takes the same time, by time, or moves at the same speed, by rate, so a wide leap takes longer.",
            ),
            ("glide time", "How long a glide takes, in seconds."),
            ("glide rate", "How fast a glide moves, in semitones a second."),
            (
                "glide halfway",
                "How far the pitch has gone halfway through a glide, from 0 to 1. 0.5 is a straight line in semitones; less hangs back and then rushes in; more leaves at once and settles slowly.",
            ),
            (
                "glide always",
                "On, a note played with no key held still glides from where the last note was; off, it starts at its key. Mono retriggering glides only with this on.",
            ),
            (
                "release hold",
                "How long, in milliseconds, a key's release is held back, so a note stays held a little after its key comes up and a chord played soon after can take it up. 0 to begin with.",
            ),
            (
                "old notes",
                "What happens to earlier notes when one begins. Ring out lets them ring through their release. Fade out fades every one not held, over the fade time, as most mono synthesizers do. As the polyphony suits fades them in a mono patch and lets them ring in a poly one.",
            ),
            (
                "spares",
                "Extra voices beyond the polyphony, 1 to 32, for released notes to ring out in and taken notes to fade out in. 8 to begin with. With more notes ringing than spares, the oldest fades.",
            ),
            ("fade time", "How long a taken note takes to fade out, in milliseconds, from 0.1 to 50. 3 to begin with."),
            (
                "reuse old voice if key is played again",
                "On, a key played again while its last note still sounds takes over that note's voice and carries on from where it is, as on a synthesizer with a voice per key; it doesn't count as a first note, so whatever restarts only on a first note runs on. Off, it gets a voice of its own and the old note rings out beside it.",
            ),
        ],
    },
    About {
        name: "MIDI controller",
        text: "A MIDI controller as a signal, from 0 to 1: whatever your keyboard or controller sends on one controller number, such as a breath controller, an expression pedal, or a knob you've mapped. It glides a few milliseconds to each new value so it doesn't click, and reads controllers 0 to 31 at fourteen-bit resolution when the fine parts are sent. The mod wheel is already on the note.",
        inputs: &[],
        outputs: &[("value", "Where the controller is, from 0 to 1.")],
        settings: &[
            (
                "controller",
                "Which controller number it follows, from 0 to 127: 1 is the mod wheel, 2 breath, 4 foot, 7 volume, 11 expression, 64 the sustain pedal, 74 brightness.",
            ),
            ("channel", "Which MIDI channel it listens on, 1 to 16, or any."),
        ],
    },
    About {
        name: "summed voices",
        text: "Where all the voices are added together. Everything before it runs once for each note, and everything after it once for the whole instrument, so put shared effects such as a reverb after it, where one room serves every note.\n\nIt is also a gain: a new patch sets it to 0.25, so four notes together can't pass full scale. Every patch has one, and it cannot be removed.\n\nSome sound is already one thing and not one for each note: a kit's whole output, such as a piano's soundboard, or a module set to play for all voices. Connected here, it is added once however many notes sound, and it goes through the amplitude and dB once too. If an envelope shapes the amplitude, that sound follows the newest note's envelope, and is silent between notes. For sound that should carry on regardless, connect it to whatever comes after the voice sum instead.",
        inputs: &[
            ("audio", "The sound of each voice."),
            (
                "amplitude",
                "What each voice is multiplied by before they are added. At 0 the voice is silent, so this is where the envelope that shapes each note goes.",
            ),
            (
                "dB",
                "How much louder or quieter each voice is, in decibels, on top of the amplitude. 0 leaves it unchanged; turn it down to keep chords from growing too loud.",
            ),
        ],
        outputs: &[("audio", "All the voices, added together.")],
        settings: &[],
    },
    About {
        name: "modulation",
        text: "It maps a modulator onto an input in a straight line, from its minimum where the modulator is lowest to its maximum where the modulator is highest, and adds to or multiplies the input as that input usually takes modulation. One is made for you whenever you connect a modulator to a parameter.",
        inputs: &[
            ("signal", "The modulator."),
            (
                "minimum",
                "What it gives out when the modulator is at its lowest, in the units of the input it modulates.",
            ),
            (
                "maximum",
                "What it gives out when the modulator is at its highest, in the units of the input it modulates.",
            ),
        ],
        outputs: &[("modulation", "The mapped value, which goes on to the input being modulated.")],
        settings: &[
            ("lowest", "The lowest value the modulator usually reaches, taken from it when the modulation was made."),
            ("highest", "The highest value the modulator usually reaches, taken from it when the modulation was made."),
        ],
    },
    About {
        name: "output",
        text: "The master output: what the host hears. Every patch has exactly one, and it cannot be removed.",
        inputs: &[("audio", "The sound sent to the host.")],
        outputs: &[],
        settings: &[],
    },
    About {
        name: "delay",
        text: "It plays the sound again a set time later, and nothing more: no feedback, no mix, none of the original. It's a building block rather than a finished effect, for feedback loops of your own built from other modules, for offsetting one sound against another, or for flanging and vibrato when its time is modulated. For echoes ready to use, the echo has feedback, filters and a mix built in.\n\nThe time is read between samples by a smooth cubic that passes through every sample, so it can be any length, not only whole samples, and moving it bends the pitch the way tape does. It plays per voice when what feeds it does, and adds no latency.",
        inputs: &[
            ("audio", "The sound to be delayed."),
            (
                "time",
                "How long the sound is delayed, in seconds, up to the longest setting. Sweeping it bends the pitch.",
            ),
        ],
        outputs: &[("audio", "The delayed sound, with none of the original mixed in.")],
        settings: &[("longest", LONGEST)],
    },
    About {
        name: "echo",
        text: "It is an echo, or feedback delay: the sound, then again after the time, each repeat a set number of dB quieter than the last. The feedback is counted in dB a repeat rather than as a decay time, because repeats are what you count when you listen to an echo: at -6 each is half as loud as the one before.\n\nThe low cut, the high cut, and the crossing between the sides sit in the feedback loop only, so the first echo is the sound itself and each later one has passed through them once more. The repeats thin and darken as they fade, like a tape echo, and with the cross up they bounce between the sides in ping pong. With saturate on, the feedback can go past 0 dB, and the repeats grow until a soft saturation holds them, distorting gently instead of running away.\n\nIt is global when made, so a patch doesn't quietly keep an echo for every voice. For many echoes at once, each with its own time and filters, use the supertap.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time between repeats, in seconds."),
            (
                "feedback",
                "How much quieter each repeat is than the one before, in dB. At -6 each is half as loud; at 0 they never fade. With saturate on it can go up to 6, where the repeats grow until the saturation holds them.",
            ),
            (
                "cross",
                "How much each repeat crosses to the other side, from 0 to 1. At 0 each side echoes on its own; at 1 every repeat swaps sides, which is ping pong.",
            ),
            (
                "low cut",
                "Below this frequency, in hertz, each repeat loses a little more, so the repeats grow thinner.",
            ),
            (
                "high cut",
                "Above this frequency, in hertz, each repeat loses a little more, so the repeats grow darker.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            ("longest", LONGEST),
            (
                "saturate",
                "On, the feedback passes through a soft saturation and may go above 0 dB, so the repeats build up and distort gently instead of running away.",
            ),
        ],
    },
    About {
        name: "supertap",
        text: "It is a multi-tap delay, based on REAPER's ReaDelay: up to 64 taps, each an echo with its own time, feedback, filters, level and pan, heard together and each at an output of its own. A tap can play backwards, in pieces as long as its time.\n\nSet the lines to one tape and the taps become heads on a single tape, as on a Space Echo: every head hears the others' repeats, and the echoes build into rhythms no single echo makes.\n\nWhere it differs from the echo: its filters shape every echo, the first one too, and a tap's filter can be a narrow band that rings, so its echoes take on the band's pitch, as on an old delay. A reversed tap sounds a piece late unless the module is given some latency, which the host makes up; the latency setting says how. It is global when made, like the echo.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("dry", "How loud the sound itself is in the main output, in dB."),
            (
                "tap # time",
                "How far back this tap reads, in seconds: the time to its first echo and between its repeats. Reversed, the length of each piece played backwards.",
            ),
            (
                "tap # feedback",
                "How much quieter each repeat of this tap is than the one before, in dB. At -6 each is half as loud; at 0 they never fade. With saturate on it can go up to 6. On one tape, the heads together are held back so the repeats never grow unless saturate is on.",
            ),
            (
                "tap # cross",
                "How much each repeat of this tap crosses to the other side, from 0 to 1. At 1 every repeat swaps sides, which is ping pong.",
            ),
            (
                "tap # low cut",
                "Below this frequency, in hertz, this tap's echoes are thinned, each repeat a little more. With the filter set to band, the band's lower edge.",
            ),
            (
                "tap # high cut",
                "Above this frequency, in hertz, this tap's echoes are darkened, each repeat a little more. With the filter set to band, the band's upper edge.",
            ),
            ("tap # level", "How loud this tap is, in dB, at its own output and in the main output."),
            (
                "tap # pan",
                "Where this tap sits, from -1 for left to 1 for right. Moving to one side turns the other down, so at -1 only the tap's left is heard.",
            ),
        ],
        outputs: &[
            ("audio", "The dry sound and every summed tap together."),
            ("tap #", "This tap alone, exactly as it's added to the main output: after its filters, level and pan."),
        ],
        settings: &[
            (
                "taps",
                "How many taps there are, from 1 to 64. 2 to begin with. A new tap copies the last one, an eighth of a second later and panned to the other side.",
            ),
            (
                "lines",
                "What the taps read from. Separate gives each tap its own delay line, so the taps are echoes side by side. One tape makes them heads on a single tape, each feeding its repeats back onto it, so every head hears every other's repeats.",
            ),
            ("longest", LONGEST),
            (
                "saturate",
                "On, the feedback passes through a soft saturation and may go above 0 dB, so the repeats build up and distort gently instead of running away.",
            ),
            (
                "latency",
                "How late the whole module runs, in seconds, which the host makes up so you never hear it. 0 to begin with. It's for reversed taps: a reversed tap whose time is no longer than the latency plays each piece backwards over the very stretch it came from, so a reversed note sounds where the note was. A reversed tap's time is held to it. It stays as set whatever the tempo.",
            ),
            (
                "tap # summed",
                "Whether this tap is heard in the main output. Off, it's heard only at its own output, to send elsewhere. On one tape, an unsummed head still feeds the tape, shaping the rhythm without being heard.",
            ),
            (
                "tap # filter",
                "How this tap's cuts filter its echoes. Cuts thins below the low cut and darkens above the high cut, gently. Band keeps a band between them: brought close together, they make a narrow band that rings, so the echoes take on its pitch, as on an old delay.",
            ),
            (
                "tap # reverse",
                "Whether this tap plays backwards, in pieces as long as its time, each reversed and crossfaded into the next. Its repeats are reversed again, so they turn forwards and backwards in turn. A reversed tap uses twice the memory.",
            ),
        ],
    },
    About {
        name: "tape",
        text: "It is a tape machine, recording and playing back: the warm saturation and soft compression of driven tape, the pitch wander of wow and flutter, and the darker, softer top end of slow or worn tape, with the swell in the bass that tape heads give, the head bump. Turn up the wow and flutter for a cassette's wobble.\n\nThe saturation is magnetic hysteresis solved from its physics: the Jiles-Atherton model, as Jatin Chowdhury used it in ChowTape. Lower the bias and the hysteresis grows grittier, with more harmonics. Because saturation makes new harmonics, it runs oversampled, twice by default, to keep them from aliasing; more is cleaner and costs more.\n\nSurge XT's Tape is Chowdhury's model too, as Surge has it. This one is CalmSynth's own, written from the equations: it has wow and flutter, where Surge's has a degrade section of dropouts and hiss, and it makes no tape noise. Its sound is a fraction of a millisecond late, and the rest of the patch is kept in step with it. It is global when made.",
        inputs: &[
            ("audio", "The sound recorded to tape."),
            (
                "drive",
                "How hard the sound is recorded. Around 0 dB the tape colours gently; higher, it saturates and compresses, rounding the peaks and thickening the sound; lower, it is nearly clean.",
            ),
            (
                "bias",
                "How the tape is biased, from 0 to 1. High bias is clean and smooth, saturating softly. Low bias leaves the tape's hysteresis audible: grittier, with a lag and roughness on quiet details. 0.5 is a typical machine.",
            ),
            (
                "speed",
                "How fast the tape runs, in inches a second: 30 and 15 are studio speeds, 7.5 a home or broadcast machine, 3.75 and 1.875 cassette and dictation speeds. Slower loses more of the top end for the same spacing, and moves the head bump lower.",
            ),
            (
                "spacing",
                "How far the playback head is from the tape, in micrometres. The further, the more of the top end is lost, more at slower speeds: a worn, dirty, or cheap machine. Near 1 is a machine in good order; 5 to 10 is dull; 0 loses only what the head's gap does.",
            ),
            (
                "head bump",
                "How much the playback head lifts the bass near the frequency it favours, in dB: about 27 Hz at 7.5 inches a second, 55 Hz at 15, and 110 Hz at 30. 0 leaves the bass flat.",
            ),
            (
                "wow",
                "How far the tape's speed wanders slowly, in percent, which bends the pitch up and down by about that much, irregularly. 0.1 is a good studio machine, 0.3 to 1 a cassette, more a warped tape.",
            ),
            ("wow rate", "How quickly the wow wanders, in hertz: around half a hertz for reels and capstans."),
            (
                "flutter",
                "How far the tape's speed shakes quickly, in percent: a fast, fine wobble in the pitch from the machine's turning parts. 0.05 is a good machine; more gives a gritty, watery shimmer.",
            ),
            ("flutter rate", "How fast the flutter shakes, in hertz, from a few hertz to tens."),
        ],
        outputs: &[("audio", "The sound played back from tape.")],
        settings: &[(
            "oversampling",
            "How many times over the sample rate the tape's saturation runs, to keep its new harmonics from aliasing. More is cleaner and costs more processing. Two times is the default.",
        )],
    },
    About {
        name: "chorus",
        text: "It lays up to sixteen copies of the sound over it, each delayed by a time that swings slowly back and forth, so the copies drift in and out of tune with one another. Each copy's swing is a sine, spaced evenly around the cycle from the next, and the right side runs a quarter cycle behind the left, which is what spreads it wide.\n\nThe rate spread gives each copy a rate of its own, so the copies drift through one another and the pattern never quite repeats. With many copies, short delays and the spread up, it becomes a micro-delay chorus in the manner of Serum's Hyper: the lowest harmonics stay steady while the higher ones come and go in irregular patches. That is what copies offset in time do, and what detuned oscillators don't.\n\nIt has no feedback and no filters, and plays per voice when what feeds it does. Surge XT's chorus is four voices on one delay, with feedback and cuts; Serum's chorus is four taps swept in straight lines, fed back and low-passed; the unison effect is Serum's Hyper as Serum builds it.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            (
                "delay",
                "The delay the copies swing around, in milliseconds. Longer delays sound more like separate players.",
            ),
            ("depth", "How far the delay swings either way, in milliseconds. More depth, more detuning."),
            ("mix", MIX),
            (
                "rate spread",
                "How far apart the copies' rates are, from 0 to 1. At 0 they all swing at the rate and the pattern repeats; higher, each gets its own rate around it, so the copies drift through one another and never quite repeat.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("copies", "How many delayed copies play, from 1 to 16. More copies sound richer and smoother.")],
    },
    About {
        name: "flanger",
        text: "It mixes the sound with one copy of itself, delayed by a few milliseconds that swing slowly back and forth, and fed back into itself. The two together carve a comb of notches that sweep up and down: the classic jet-plane whoosh. More feedback sharpens the notches toward a metallic ring, and turning the feedback negative rings different harmonics, for a hollower tone. The sweep is a sine, and the right side runs a quarter cycle behind the left, which spreads it across the stereo field.\n\nIt is the chorus's engine with one copy and feedback. Surge XT's flanger tunes up to four combs to a pitch and can step through them as an arpeggio; Serum's sweeps in straight lines and clips and darkens the sound going in. For a flange that stands still at a pitch, use the comb filter's flange.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("delay", "The delay the copy swings around, in milliseconds."),
            ("depth", "How far the delay swings either way, in milliseconds."),
            (
                "feedback",
                "How much of the copy is fed back into itself, from -0.95 to 0.95. More makes the notches sharper and the sound more metallic; negative moves the notches, for a hollower tone.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "reverb",
        text: "It is CalmSynth's own reverb, dense and smooth: a feedback delay network after Jean-Marc Jot. It has no early reflections, so it sounds more like the tail of a space than its walls, and its echoes drift slowly (the motion), so long tails don't ring at a pitch of their own. The decay is the time to fall 60 dB, with the top's own decay beside it, so the tail can darken as it fades, as real rooms do. With a short decay it smears transients and changes a sound's colour.\n\nIt is global when made, so a patch doesn't quietly make a reverb for every voice. Surge XT's classic, lush, and spring reverbs and Serum's hall and plate reverbs are beside it.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "top decay",
                "How long the highest frequencies last, in seconds. Shorter than the decay, the tail darkens as it fades, as real rooms do.",
            ),
            (
                "pre-delay",
                "How long, in seconds, before the reverb begins. A little keeps a voice clear of its own room.",
            ),
            (
                "motion",
                "How much the room drifts, from 0 to 1. A little keeps long tails from ringing on one note; a lot makes them wobble.",
            ),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[(
            "size",
            "How big the room is, from 0.25 to 2. Larger rooms spread their echoes further apart. Changing it cuts off any tail that's sounding.",
        )],
    },
    About {
        name: "classic reverb (Surge XT)",
        text: "It feeds sixteen delay lines back into one another through a mixing matrix, a feedback delay network, in four room shapes: Surge XT's Reverb 1, which Surge calls its classic. Each shape is a different set of line lengths, so each has its own colour, and the size scales them all.\n\nAn EQ on the reverb, a low cut, a band and a high cut, shapes what comes out. The shape and size are settings rather than inputs, so they can't be swept as it plays; the lush reverb's size can.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "damping",
                "How dark the tail grows as it fades, as a frequency in hertz: lower is darker. 12 kHz to begin with.",
            ),
            (
                "low cut",
                "A high pass on the reverb, in hertz, so the low end stays dry and clear. 110 Hz to begin with; 0 for none.",
            ),
            ("peak frequency", "Where the EQ's bell is, in hertz. It is two octaves wide."),
            ("peak gain", "How much the bell lifts or cuts the reverb, in dB. 0 leaves it flat."),
            ("high cut", "A low pass on the reverb, in hertz. It begins above what you can hear, doing nothing."),
            ("width", "How wide the reverb is: 0 is mono, 1 as it was."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[
            ("shape", "Which of the four room shapes, each with its own colour; type 4 is the longest."),
            ("size", "How big the room is, from 0 to 2; 1 is a medium room. Changing it cuts off any tail."),
        ],
    },
    About {
        name: "lush reverb (Surge XT)",
        text: "It smears the sound with a chain of allpass filters, then sends it round a loop of four blocks, each more allpasses, damping, and a slowly swinging delay. It builds up densely and smoothly into a soft tail, and the swinging delays keep long tails from ringing on one pitch. This is Surge XT's Reverb 2.\n\nIts size can move as it plays. The decay is the true time to fall 60 dB; Surge's own rings about 1.67 times as long as it says, so a decay copied by hand from Surge will sound shorter here.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins."),
            ("size", "How big the room is, from 0.5 to 2. It can be moved as it plays."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "diffusion",
                "How much the sound is smeared before the tail, from 0 to 1. At 0 the first echoes are heard apart.",
            ),
            ("buildup", "How quickly the tail thickens, from 0 to 1. At 1 it's dense at once."),
            (
                "modulation",
                "How far the delays swing, in seconds, up to 5 ms. A little keeps a long tail from ringing on one pitch; a lot makes it waver.",
            ),
            ("damping", "How dark the tail grows, as a frequency in hertz. Lower is darker."),
            (
                "low damping",
                "How thin the tail grows, as a frequency in hertz. Higher takes more of the low end away as it fades.",
            ),
            ("width", "How wide the reverb is: 0 is mono, 1 as it was."),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[],
    },
    About {
        name: "spring reverb (Surge XT)",
        text: "It models the springs in a guitar amplifier, with the drip and chirp a spring makes as its echoes are smeared out in time by frequency: Jatin Chowdhury's spring reverb for Surge XT.\n\nIt can wander, its delay bending in pitch by chaos, and it can be knocked, as if the amplifier were bumped; a knock rings the springs even with nothing coming in, so it is a sound on its own. Surf guitar, dub and vintage organs are its home, and on drums it gives a boing.",
        inputs: &[
            ("audio", "The sound sent into the springs."),
            (
                "size",
                "How long the springs are, from 0 to 1. Longer springs have later echoes and a lower, longer chirp.",
            ),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "reflections",
                "How much of the early reflections, from 0 to 1: the first bounces before the springs' own sound.",
            ),
            ("spin", "How much the springs chirp, from 0 to 1. Less spin is a stronger, more watery chirp."),
            ("damping", "How dark the springs are, as a frequency from 4 to 18 kHz. Lower is darker."),
            ("chaos", "How much the springs wander, from 0 to 1, which warbles the tail."),
            (
                "knock",
                "A gate: as it opens, the springs are knocked, a short thump that sets them ringing with nothing put in.",
            ),
            ("mix", "How much reverb is heard, from 0 for only the dry sound to 1 for only the springs."),
        ],
        outputs: &[("audio", "The sound with its springs.")],
        settings: &[],
    },
    About {
        name: "Nimbus (Surge XT)",
        text: "It's Mutable Instruments' Clouds, by Emilie Gillet, as Surge XT's Nimbus runs it: a granular texture processor. It keeps recording the last second or so of what goes in (longer in mono or at its lo-fi qualities) and plays it back in one of four modes: a cloud of grains, a pitch shifter and time stretcher, a looping delay, or a spectral processor. Then it goes through its own diffuser, filters, reverb and feedback.\n\nFreeze stops the recording and plays on over what it holds. Most controls do something different in each mode. It also has a trigger input, which Clouds has and Surge leaves unconnected: a grain, a restarted window, or a tapped loop length, by mode. The granulator does much of the same granular work more plainly; Nimbus is Clouds whole, with its sound.",
        inputs: &[
            ("audio", "The sound recorded and played back."),
            (
                "position",
                "From 0 to 1: how far back in the recording it plays from, 0 the newest. In the looping delay, the delay's time; in the spectral mode, which stored spectrum.",
            ),
            (
                "size",
                "From 0 to 1: how long each grain is, from 32 ms to half a second. In the pitch shifter, its window, smaller grainier; in the looping delay, the loop's length when frozen; in the spectral mode, a warp of the frequencies.",
            ),
            ("pitch", "How far the playback is shifted, in semitones, from -48 to 48."),
            (
                "density",
                "From -1 to 1. For grains, how many: none at 0, more either way, evenly to the left and at random to the right. In the pitch shifter and looping delay, how much the sound is diffused. In the spectral mode, how often the spectrum is taken and how far its phases scatter.",
            ),
            (
                "texture",
                "From -1 to 1. For grains, their shape, from a box through a triangle to a smooth bell, with diffusion added past a half. In the pitch shifter and looping delay, a filter: low pass to the left, high pass to the right. In the spectral mode, how the spectrum is quantized and warped.",
            ),
            ("spread", "From 0 to 1: how far the grains are scattered across the stereo field."),
            (
                "feedback",
                "From 0 to 1: how much of what comes out is recorded again. High, it builds and smears; with freeze it fades into the reverb.",
            ),
            ("reverb", "From 0 to 1: how much of its own reverb."),
            (
                "freeze",
                "A gate: while it's open, recording stops and it plays on over what it holds. In the spectral mode, it glitches the held spectrum too.",
            ),
            (
                "trigger",
                "A gate: as it opens, a grain plays at once; in the pitch shifter, the window starts again; in the looping delay, two triggers tap the loop's length.",
            ),
            ("mix", "How much is heard of Nimbus, from 0 for only the dry sound to 1 for only Nimbus."),
        ],
        outputs: &[("audio", "The sound with Nimbus.")],
        settings: &[
            (
                "mode",
                "Granularizer, pitch shifter, looping delay, or spectral madness. Changing it starts the recording afresh.",
            ),
            (
                "quality",
                "How it records: at 32 kHz and 16 bits, or grittier at 16 kHz and 8 bits, which holds more time; in stereo, or in mono, which holds twice the time. Changing it starts the recording afresh.",
            ),
        ],
    },
    About {
        name: "phaser",
        text: "It sends the sound through a chain of allpass filters whose frequency sweeps between a low and a high and back, and mixes it with the original, so notches glide through the sound; at a mix of a half they are deepest. It is softer and more liquid than a flanger, because its notches are spaced unevenly rather than in a regular comb. Each pair of stages adds a notch, from 2 stages up to 12, and feedback sharpens them into a ringing sweep.\n\nThe sweep is a sine, even in octaves as pitch is heard, and the right side runs a quarter cycle behind the left. It plays per voice when what feeds it does. Surge XT's phaser has up to sixteen stages and a choice of LFO waves; Serum's sweeps fixed pairs of stages with a triangle. For a phaser that stands still at a pitch and follows the keys, use the static phaser among the filters.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("low", "The lowest frequency the sweep reaches, in hertz."),
            ("high", "The highest frequency the sweep reaches, in hertz."),
            (
                "feedback",
                "How much of the output is fed back into the chain, from -0.95 to 0.95. More makes the notches sharper and the sweep stronger.",
            ),
            (
                "mix",
                "How much of the swept sound is mixed with the original, from 0 to 1. At 0.5 the notches are deepest.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("stages", "How many filters are in the chain, from 2 to 12. Every two stages make one notch.")],
    },
    About {
        name: "width",
        text: "It narrows or widens a stereo sound by turning its side up or down: 0 is mono, 1 leaves it as it is, 2 is twice as wide. It can also keep everything below a chosen frequency in mono, so the bass stays centred.\n\nIt only scales the width a sound already has, so a mono sound stays mono however far you turn it; to make width from nothing, use the imager.",
        inputs: &[
            ("audio", PROCESSED),
            ("width", "How wide the sound is. 0 is mono, 1 as it was, and 2 twice as wide."),
            ("mono below", "Below this frequency, in hertz, the sound is made mono. At 0 nothing is."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "imager",
        text: "A stereo widener that leaves the mono sum exactly as it was: summed to mono, nothing is lost, combed, or quieter. In the lows both sides stay equally loud and bright and only their phase is spread; in the highs, ranges of frequencies lean left and right in turn, and drift can let them wander slowly. Because it is exact, on a fully mono sound it is a bold move, all the width its own; it works best accentuating side content a sound already has, and a unison effect before it is the gentlest way to give a mono sound some. Either way, there's no worry about how it'll sound on a club system or a phone.",
        inputs: &[
            ("audio", "The sound to widen. A stereo sound keeps its own width, and the imager's is added to it."),
            (
                "width",
                "How much width is added, 0 for none, 1 for as much side as middle. Wider is louder in stereo, by 1 dB at 0.5 and 3 dB at 1, and never louder in mono.",
            ),
            (
                "mono below",
                "Below this frequency, in hertz, the sound is made mono, so bass stays centred. At 0 nothing is.",
            ),
            ("drift", "How far, in octaves, the leaning ranges wander either way. At 0 they stay still."),
            ("drift rate", "About how often the drift changes direction, in hertz."),
        ],
        outputs: &[("audio", "The widened sound.")],
        settings: &[
            (
                "spread above",
                "The frequency, in hertz, above which the highs lean left and right; below it both sides stay even. At 20 kHz the whole sound stays even and only its phase is spread. 1 kHz to begin with.",
            ),
            (
                "density",
                "How many times an octave the highs switch sides, from 1 to 8: low for a broad spread, with whole ranges left or right, high for a fine, diffuse one.",
            ),
        ],
    },
    About {
        name: "DC blocker",
        text: "It takes out DC, a constant offset, where the sound swings about some value other than 0. You can't hear the offset, but it uses up headroom, thumps where a note starts or stops, and changes what a compressor or distortion after it does; a frozen granular cloud can make one. It's a gentle high pass, so nothing you can hear is lost.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "frequency",
                "Where it is 3 dB down, in hertz. 5 to begin with. Raise it to clear rumble as well, or lower it for the deepest sub.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "mid side split",
        text: "Splits a stereo sound into its mid, what the two sides have in common, and its side, how they differ. Put a mid side join after it, and whatever you connect between them works on the mid or the side alone: an EQ on the side, a compressor on the mid, a reverb on the side only.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[
            ("mid", "What the two sides have in common: half their sum."),
            ("side", "How the two sides differ: half their difference. Silent for a mono sound."),
        ],
        settings: &[],
    },
    About {
        name: "mid side join",
        text: "Turns a mid and a side back into a stereo sound: the other end of a mid side split. The mid alone is heard in the middle; the side alone has no middle and vanishes in mono. A stereo sound connected to either input is heard as the average of its two sides.",
        inputs: &[
            ("mid", "What the two sides are to have in common."),
            ("side", "How the two sides are to differ: the left is the mid plus this, the right the mid minus it."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "phase inverter",
        text: "Flips the sound upside down. Alone it sounds the same; added to the sound it came from, it cancels it, so it can take one sound away from another, or, after a filter, leave only what the filter took out. On one side alone it makes a sound with no middle, which vanishes in mono.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("sides", "Which sides are flipped: both, the left, or the right.")],
    },
    About {
        name: "host input",
        text: "What the host sends into CalmSynth, as sound: the track it sits on, or a sidechain routed to it. Put it into the voice sum, or after it, and it sounds all the time, so CalmSynth works as an effect; put it into a module that runs for every voice, as a filter or a resonator before the voice sum, and every voice hears it while its key sounds, so it plays only through the notes you hold. It is silent where the host sends nothing on its port, when a patch is rendered without an input, and inside an oversampled flow.",
        inputs: &[],
        outputs: &[("audio", "The sound the host sends in on the chosen port.")],
        settings: &[
            (
                "port",
                "Which of the plugin's stereo inputs it takes: the main input, sidechain 1, 2, or 3, or the track's channels 1 and 2. In REAPER, the plugin's pins choose which of the track's channels reach each; by default the instrument's main input is channels 3 and 4 and its sidechains 5 and 6, 7 and 8, and 9 and 10. That is because REAPER plays whatever is on a track's channels through an instrument as well as into it, and no pin setting stops it: audio sent to channels 1 and 2 is heard dry on top of what CalmSynth makes of it. Send audio to channels 3 and up instead. In the effect, the main input is channels 1 and 2, which the effect's output replaces, and channels 1 and 2 are the main input.",
            ),
            (
                "channels",
                "What it makes of the port's two channels: both as they are, the left or the right alone on both sides, or their mid (the two added, halved) or side (their difference, halved), on both sides.",
            ),
        ],
    },
    About {
        name: "distortion",
        text: "It's a waveshaper: the sound, turned up by the drive, is bent through a curve, and the result is mixed back with the dry sound. There are four curves of its own (soft clipping, hard clipping, wavefolding, and a lopsided shaper) and a dozen modelled on Serum's, from tube and tape saturation through a diode clipper and a stomp box to sine shapers and a rectifier.\n\nBending a wave makes new harmonics, and the harder you drive it, the higher they reach; anything above half the sample rate folds back down as tones that aren't harmonics of anything, which is the harsh, inharmonic fizz of cheap digital distortion (aliasing). This module fights it twice: its own four curves are worked out by their antiderivatives, which smooths away most of what would fold, and it runs oversampled, four times by default. The dry sound goes through the same oversampling, so a partial mix doesn't comb.\n\nThe lopsided shaper, like any curve that isn't symmetrical, leaves a DC offset; put a DC blocker after it. And oversampled, the output can peak a little above 1 even when the curve itself can't, so if you need a hard ceiling, put a limiter after it.",
        inputs: &[
            ("audio", "The sound to be distorted."),
            (
                "drive",
                "How hard the sound is pushed into the shape, in dB. At 0 quiet sounds pass almost cleanly; higher distorts more. Modulation here adds in dB.",
            ),
            (
                "bias",
                "How far the lopsided curve is offset. More adds more even harmonics, for a warmer, tube-like sound.",
            ),
            ("mix", MIX),
            (
                "amount",
                "How hard the shape bites, from 0 to 1, as Serum's drive knob does. The drive still pushes the sound into it.",
            ),
        ],
        outputs: &[("audio", "The distorted sound.")],
        settings: &[
            (
                "shape",
                "The curve the sound is shaped by. Soft rounds off the peaks and sounds warm. Hard cuts them flat and sounds harsh. Fold bends the peaks back down, adding bright, shifting harmonics as the drive rises. Lopsided treats top and bottom differently, adding even harmonics. The rest bend harder as the amount rises. Tube saturates warmly and evenly. Soft knee is clean until halfway, then rounds off. Diode is a gentle curve that thickens. Diode sine is a sine bend that clips lopsidedly. Linear fold and sine fold fold the peaks back many times over. Zero square pushes towards a square wave. Asymmetric is lopsided, for even harmonics. Rectify folds the bottom half up, an octave higher. Sine shaper folds through a sine, glassy and bright. Stomp box is clean, then rises gently, like a guitar pedal. Tape is clean to two thirds, then rounds off and folds back past the top.",
            ),
            (
                "oversampling",
                "How many times over the sample rate it runs, to keep its new harmonics from aliasing. More sounds cleaner and costs more processing. Four times to begin with; none is the cheapest.",
            ),
        ],
    },
    About {
        name: "bit crusher",
        text: "It rounds every sample to a coarser set of steps, as old samplers and game consoles did, adding a gritty digital buzz that grows harsher as the bits go down. The bits needn't be whole numbers, so you can sweep them smoothly. Nothing is clipped and nothing is antialiased: the aliasing is the sound. For a lower sample rate as well, put a sample and hold before it.",
        inputs: &[
            ("audio", "The sound to be crushed."),
            (
                "bits",
                "How many bits each sample is rounded to. 16 is nearly clean, 8 audibly crunchy, and 2 or 3 very harsh. It needn't be a whole number, so it can be swept smoothly.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The crushed sound.")],
        settings: &[],
    },
    About {
        name: "waveshaper (Surge XT)",
        text: "It is the waveshaper a Surge XT voice runs between its two filters, with every one of its 44 shapes: saturators, soft harmonic and additive shapers, rectifiers, wavefolders (including the west coast fold), fuzzes, and sine-plus-x curves. It runs at twice the sample rate and is brought down by the same filters Surge brings its scenes down by, so a shape sounds as it does in Surge.\n\nIt plays in each voice, each note starting afresh, as Surge's does. For the same shapes on the whole sound, as an effect with cuts and a mix, use the Surge XT waveshaper effect.",
        inputs: &[
            ("audio", "The sound to be shaped."),
            (
                "drive",
                "How hard the sound is pushed into the shape, in dB, from -48 to 48: Surge's Waveshaper Drive, whose slider runs from -24 to 24 and twice that extended. At 0 a sound at full level just reaches most shapes' edges. Modulation here adds in dB.",
            ),
        ],
        outputs: &[("audio", "The shaped sound.")],
        settings: &[
            (
                "type",
                "The shape, by Surge's names and in its order. Soft rounds the peaks off smoothly, hard clips them flat, asymmetric bends the two halves differently, medium and OJD are saturations between. Sine bends the sound through a sine, sine fold round and round it, and digital steps it coarsely. The soft harmonics add the 2nd to 5th harmonic, and the additive shapes a fixed mix of harmonics. The rectifiers fold the bottom half up, or cut a half away. The folds fold the peaks back down as the drive rises, west coast fold as a Buchla does. The fuzzes add a rough, fixed grain. The sine shapes add wobbles of 2 to 10 cycles across the curve. Off leaves the sound alone.",
            ),
            (
                "smoothing",
                "Whether each sample is averaged with the one before it before the shape, softening the very top, as Surge does in its serial, parallel, and ring filter configurations. Off, as in its stereo and wide configurations, the sound is shaped as it comes. On to begin with.",
            ),
        ],
    },
    About {
        name: "frequency shifter",
        text: "It moves every frequency in the sound up or down by the same number of hertz. Unlike a pitch shifter, this breaks the harmonic relationships, so tones turn clangorous and bell-like, while a shift of a few hertz makes a slow, swirling beat. Each side has its own shift, so shifting the two a little apart swirls across the stereo field.\n\nIt works by single-sideband modulation over a Hilbert transformer, plays per voice when what feeds it does, and adds no latency. Surge XT's frequency shifter adds a delay whose feedback shifts each echo further, for spiralling echoes; here that is a patch of your own, this shifter in a feedback loop with a delay.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            (
                "shift",
                "How far every frequency is moved, in hertz: up for positive, down for negative. The two sides can be shifted differently.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "compressor",
        text: "It is a compressor with a soft knee: above the threshold it turns the sound down by the ratio, and the makeup brings the whole back up. It can also compress upward, raising quiet sound below a second threshold, which is half of what OTT does. Switch on the sidechain and it listens to another sound instead of its own, to duck one sound under another, and its gain reduction in dB is an output too, to drive other things with.\n\nIts attack and release are time constants, the time to move 63 percent of the way, which is the figure most compressors show, so settings brought from elsewhere mean the same here.\n\nIt reacts to each sample's peak rather than an average, and smooths its gain, after the design of Giannoulis, Massberg, and Reiss. Both sides are turned down together, by the louder. For OTT's sound across several bands, use the multiband compressor.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("threshold", "The level, in dB, above which it begins to work."),
            (
                "ratio",
                "How strongly it compresses. At 4, a sound 4 dB over the threshold comes out 1 dB over it. At 1 it does nothing.",
            ),
            (
                "attack",
                "How quickly it turns the sound down, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            ("release", "How quickly it lets the sound back up, in seconds, measured the same way as the attack."),
            (
                "knee",
                "How gradually compression begins around the threshold, in dB. 0 is abrupt; wider eases in smoothly.",
            ),
            ("makeup", "How much the sound is turned up after compressing, in dB."),
            (
                "sidechain",
                "The sound it listens to when the sidechain setting is on. A kick drum here makes it duck the main sound in time with the kick.",
            ),
            (
                "upward threshold",
                "The level, in dB, below which quiet sound is raised: upward compression, as OTT does. Quiet tails, room, and faint partials are brought up toward it.",
            ),
            (
                "upward ratio",
                "How strongly quiet sound is raised. At 4, a sound 4 dB under the upward threshold comes out 1 dB under it. At 1, no upward compression.",
            ),
            (
                "upward limit",
                "The most the sound is raised, in dB, so silence and noise aren't raised without end. 24 to begin with.",
            ),
        ],
        outputs: &[
            ("audio", "The compressed sound."),
            (
                "reduction",
                "How much the sound is being turned down at each moment, in dB; below 0 where it's being raised. Use it to drive other modulation, such as a filter that closes as the sound is compressed.",
            ),
        ],
        settings: &[(
            "sidechain",
            "On, it listens to its sidechain input to decide how much to turn the sound down, instead of the sound itself.",
        )],
    },
    About {
        name: "pitch shifter",
        text: "It moves a sound up or down by up to three octaves while keeping its timing. Two read heads sweep through a short delay line, faster or slower than the sound goes in, each fading in and out so that together they keep the sound's level. That gives it a slightly grainy, shimmering character, more so at large shifts. The window sets the trade: a longer one smears less but echoes more.\n\nEach side has its own shift, so the two can be detuned apart. It adds no latency, but it isn't band-limited, so a large shift up aliases. Inside a feedback loop with a reverb it makes a shimmer reverb, which the reverb doesn't have built in.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            (
                "shift",
                "How far the pitch moves, in semitones. 12 is an octave up, -12 an octave down. The two sides can be shifted differently.",
            ),
            (
                "window",
                "How long each grain is, in milliseconds, from 5 to 195. Longer windows smear less but add a slight echo; shorter ones are tighter but rougher.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "vocoder",
        text: "It makes one sound speak with the shape of another. The modulator, a voice or a drum loop, is split into bands spread evenly in octaves, and its loudness in each is followed; the carrier, a bright saw or chord, is split into the same bands, and each is turned up and down to match. With a voice as the modulator, the synth seems to talk.\n\nIt can have from 4 to 1024 bands. The bands always meet edge to edge, so many bands are narrow, and narrow bands ring: at a thousand, the lowest ring for most of a second, turning the carrier into a bank of tuned resonators. The modulator is heard in mono; the carrier keeps its stereo.\n\nSurge XT's vocoder is Surge's design, with up to 20 bands, a gate, and a choice of modulator channels, for Surge's patches. This one is CalmSynth's own, plays per voice when what feeds it does, and adds no latency.",
        inputs: &[
            (
                "carrier",
                "The sound you hear, shaped by the modulator. Bright sounds with many harmonics, like a saw or a chord, work best.",
            ),
            (
                "modulator",
                "The sound whose shape is laid on the carrier, such as a voice or a drum loop. It isn't heard itself.",
            ),
            ("low", "The lowest band's frequency, in hertz."),
            ("high", "The highest band's frequency, in hertz."),
            (
                "attack",
                "How quickly each band follows the modulator getting louder, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How quickly each band follows the modulator getting quieter, in seconds. Longer is smoother but less clear.",
            ),
        ],
        outputs: &[("audio", "The carrier, shaped by the modulator.")],
        settings: &[(
            "bands",
            "How many bands the sounds are split into, from 4 to 1024; 16 to begin with. More bands are clearer and cost more. Past a hundred or so the bands ring, and the carrier takes on the modulator's pitches: a smeared, resonant, spectral sound.",
        )],
    },
    About {
        name: "state variable",
        text: "It is a clean resonant filter: low pass, band pass, high pass, notch, or peak at 12 dB an octave, plus gentle 6 dB low and high passes with no resonance. It never adds saturation of its own, and it stays smooth however fast its cutoff and Q are swept, even at audio rate, which makes it the safe choice when a filter is being modulated hard.\n\nIts Q reaches far higher than most filters allow. Turned right up it rings on until the note ends, whistling at its cutoff like an analogue filter at full resonance. The 6 dB low pass also doubles as a smoother for a jumpy modulation.\n\nBased on Andrew Simper's state-variable filter, as Surge XT's CytomicSVF builds it.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How sharply the filter resonates at its cutoff, from 0.1 to a million. 0.707 is flat; higher values add a peak that grows narrower and louder and rings longer. From about 10,000 it rings on until the note ends, whistling at its cutoff like an analogue filter at full resonance.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass. Low pass keeps what is below the cutoff, high pass what is above. Band pass keeps a band around the cutoff. Notch removes that band. Peak keeps everything and boosts the cutoff. Low pass 6 dB and high pass 6 dB are gentle slopes with no resonance; the 6 dB low pass also works to smooth a modulation.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "ladder",
        text: "It is a Moog-style ladder: four filter stages in a loop, the last fed back to the first, with a saturation where the loop begins, as a transistor ladder has. It gives 24, 18, 12 and 6 dB low passes, a band pass, and a high pass, all mixed from the stages as the Oberheim Xpander's are.\n\nTurning up the drive pushes the sound harder into the saturation without making it louder, so it thickens and warms rather than simply getting hotter. Unlike a real ladder, its low end is put back as the resonance rises, so a resonant sweep keeps its weight instead of thinning out. The resonance stops just short of ringing on by itself; for a ladder that self-oscillates, try German LP or MG ladder.\n\nThere is only the one saturation point. German LP saturates every stage, which is the rounder, more strongly analogue sound when pushed.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How strongly the filter resonates at its cutoff, from 0.25 to 400. 0.707 is flat. Higher values bring a resonant peak; at the top it rings for over a second, but stops just short of ringing on its own.",
            ),
            (
                "drive",
                "How hard the sound is pushed into the filter's saturation, in dB. At 0 quiet sounds pass cleanly; higher values saturate loud sounds more while quiet ones stay as they were.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass. The 24 dB low pass is the classic ladder sound, steep and heavy. The 12 dB low pass is gentler and brighter. Band pass keeps a band around the cutoff, and high pass keeps what is above it.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "Chamberlin (Serum)",
        text: "It is a resonant filter with seventeen responses: the usual low, band and high passes, notch and peak, gentle one-pole versions, Serum's blends that change their kind as you sweep the morph, EQ shelves and a bell, and add bass. It saturates as it rings, so a high Q sings at a steady level instead of growing without end, and pushed past that it whistles on its own.\n\nIt is the older, explicit kind of state-variable filter, run four times a sample to stay in tune, and bent on purpose: brighter and a little grittier than the clean state-variable filter, which is the better choice for audio-rate sweeps. Its band pass and peak get louder as the Q rises rather than being held level.\n\nBased on Hal Chamberlin's state-variable filter, as Serum builds it; it is what Serum's state-variable, blend, EQ and add bass filter types become when imported.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How sharply the filter resonates. 0.707 is flat; higher rings longer and louder. At 0 or below, it whistles at the cutoff even with no sound coming in.",
            ),
            (
                "drive",
                "How hard the sound hits the soft clip before the filter, in dB. At 0 quiet sounds pass untouched and loud ones are rounded off at their peaks.",
            ),
            (
                "level",
                "The level going into the filter after the clip, in dB. Turn it down to keep a high resonance from ringing so loud, without changing the clip.",
            ),
            (
                "morph",
                "Where a blend sits between its three responses, from 0 to 1: the first at 0, the second at a half, the third at 1, gliding smoothly between. With add bass, how much of the original sound is kept beside the added low.",
            ),
            (
                "amount",
                "How much of the low, band, or high is added to the sound, as a plain multiplier. -1 takes it out, 0 leaves the sound alone, and 8 lifts it about 19 dB.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which part of the filter you hear. Low pass, high pass, band pass, notch, and peak are the usual 12 dB responses; band pass and peak get louder as Q rises. The 6 dB low and high passes are gentler and don't resonate. The blends (low band high, low peak high, low notch high, band peak notch) fade from one response to the next as the morph moves. The shelves and bell boost or cut the lows, a band, or the highs by the amount. Add bass thickens the low end with added low harmonics.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "three-band compressor (Serum)",
        text: "It is the OTT-style squash so many Serum presets lean on: Serum's multiband compressor, ported from Serum's code. The sound is split into lows, mids and highs at fixed crossovers, 128 Hz and 2.5 kHz; each band is turned down above its threshold and brought up 4 to 1 below a second threshold a fixed distance beneath it, and the low and high bands come back a little louder than the mids. The result is dense, bright and even, with the quiet edges of every band brought forward.\n\nThe Serum import makes Serum's multiband compressor with this. The multiband compressor beside it is CalmSynth's own take on OTT, with as many bands as you like; pick this one to sound like Serum. It is global.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            (
                "low threshold",
                "The level above which the lows are turned down, in dB. A little below it, they are lifted instead.",
            ),
            ("mid threshold", "The same for the mids, in dB."),
            ("high threshold", "The same for the highs, in dB."),
            (
                "ratio",
                "How hard each band is turned down above its threshold: at 4 a band rises a quarter as much as it would.",
            ),
            (
                "attack",
                "How quickly a band is turned down when it gets loud, in seconds. Short times let transients through barely touched.",
            ),
            (
                "release",
                "How quickly a band recovers when the sound gets quieter, in seconds. Shorter releases pump more.",
            ),
            ("gain", "How much louder the bands come out, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the compressed sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[],
    },
    About {
        name: "hall reverb (Serum)",
        text: "It is a reverb of the classic comb-and-allpass design, Serum's in its Hall mode, from Serum's code: both sides summed and sent through a pre-delay and filters, then into five comb filters a side, each darkened in its loop by the damping, then through six allpasses in a row to smear their echoes together. The combs give it a bright, slightly metallic character. There is no separate decay: the size sets how far apart the echoes are and how long they ring, together.\n\nIf you know Serum: in Hall mode its knobs mean other things than their labels, and here they have their real names. Serum's Decay is the pre-delay, its Spin Rate the damping, and its Spin Depth the width. Serum's Hall imports as this. It is global.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("size", "How big the room is, from 0 to 1. Larger rooms ring longer, with their echoes further apart."),
            (
                "pre-delay",
                "How long before the reverb begins after the sound, in seconds, up to a quarter of a second.",
            ),
            ("damping", "How much the tail darkens as it fades, from 0 to 1."),
            ("low cut", "Where the lows going into the room are thinned, in hertz."),
            ("high cut", "Where the highs going into the room are darkened, in hertz."),
            ("width", "How wide the room is, from 0, the same on both sides, to 1, fully wide."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the room is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with its room.")],
        settings: &[],
    },
    About {
        name: "plate reverb (Serum)",
        text: "It sends each side through a high and a low shelf and three allpasses whose lengths a slow LFO sweeps, then back through a short line into the other side, so the two sides ring through each other: Serum's reverb in its Plate mode, from Serum's code. It is dense from the first moment, with no distinct early echoes, and the swept allpasses give the tail a slight chorused shimmer.\n\nThe shelves act on the way in and on every pass round the tail, so cutting the highs darkens the tail as it rings. As in Serum, the tail fades somewhat faster than the decay says. Serum's Plate imports as this, and it is global.",
        inputs: &[
            ("audio", "The sound to be placed on the plate."),
            ("size", "How big the plate is, in seconds. Larger sizes spread its echoes apart."),
            ("decay", "How long the plate rings, in seconds, until it has faded by 60 dB."),
            ("low cut", "Where a shelf takes the lows down, in hertz, on the way in and as the tail rings."),
            ("low cut gain", "How far the low shelf takes them down, in dB; at 0 it does nothing."),
            ("high cut", "Where a shelf takes the highs down, in hertz, on the way in and as the tail rings."),
            ("high cut gain", "How far the high shelf takes them down, in dB; at 0 it does nothing."),
            ("rate", "How fast the tail's shimmer moves, in hertz."),
            ("depth", "How deep the shimmer is, in seconds; a millisecond or two makes the tail shimmer."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the plate is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with its plate.")],
        settings: &[],
    },
    About {
        name: "German LP (Serum)",
        text: "It is a Moog-style 24 dB low pass in which every stage saturates, so its resonance sings round and warm when pushed, and it grows thicker as it is driven. Its loop is solved at once, so it stays in tune as the resonance rises, and at the top it rings on by itself, held steady by the saturation.\n\nOf the ladder, MG ladder and this one, it is the most analogue in its saturation: the plain ladder saturates only where the loop begins, and MG ladder is an early digital copy with a ceiling instead.\n\nSerum's German LP filter, from Serum's code; the maths is Teemu Voipio's nonlinear ladder.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            ("cutoff", "Where the filter starts to fall, in hertz."),
            ("feedback", "The resonance, from 0 to 5. About 4 rings on by itself, held steady by the saturation."),
            ("drive", "How hard the sound hits the soft clip before the filter, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the filtered sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", FILTER_TRACKING)],
    },
    About {
        name: "ring modulator",
        text: "It multiplies the sound by a steady sine, so it comes out at the sums and differences of its frequencies and the sine's: new, inharmonic frequencies, metallic and bell-like, or a tremolo when the sine is very low. With two rings the sound is multiplied by a second sine too, an interval away, for a denser, harsher clang. With key tracking the sine follows the notes, so the clang keeps the same relation to whatever you play.\n\nIt is a port of Serum's Ring Mod and Ring Modx2 filters, drive and soft clip included, and the Serum import makes them with it. Its sine comes from a filter stage left ringing by itself, so it is smooth and steady. Surge XT's ring modulator is another design: a model of an analogue diode ring, with the diodes' grit, whose carrier can be any sound.",
        inputs: &[
            ("audio", "The sound to be multiplied."),
            ("frequency", "The sine's frequency, in hertz."),
            ("interval", "How far the second sine is from the first, in octaves, up or down."),
            ("drive", "How hard the sound hits the soft clip first, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the multiplied sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The multiplied sound.")],
        settings: &[
            ("rings", "One sine, or two multiplied in turn for a denser, harsher clang."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "French LP (Serum)",
        text: "It is a low pass whose output comes back round to its input through two short delays, both tuned to the cutoff. The returning sound thickens the resonance and adds a hollow, slightly vocal colour that follows the cutoff as it moves, giving the resonance more body than a plain filter's.\n\nThe filter itself is Serum's saturating state-variable stage at 12 dB an octave, its cutoff and Q the same as the Chamberlin filter's, with soft clips on the way in and round the loop.\n\nSerum's French LP filter, from Serum's code; it was once called the looped low pass here.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            ("cutoff", "Where the filter starts to fall, in hertz; the echo follows it."),
            ("Q", "How sharply the filter resonates, as the Chamberlin filter's Q."),
            ("feedback", "How much of the echo goes back in, from 0.2 to 1."),
            ("drive", "How hard the sound hits the soft clips, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the filtered sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", FILTER_TRACKING)],
    },
    About {
        name: "distorted comb (Serum)",
        text: "It feeds a comb filter back on itself and drives it hard into a clip, then shapes it with a resonant filter. It snarls and buzzes at its frequency, a gritty pitched distortion that follows the note when the frequency does. Based on Serum's Dist.Comb filters; for a clean comb with a filter in its loop, there is Serum's comb beside it.",
        inputs: &[
            ("audio", "The sound to be combed."),
            ("cutoff", "The cutoff of the filter after the comb, in hertz."),
            ("Q", "That filter's resonance, as the Chamberlin filter's Q."),
            ("frequency", "The comb's pitch, in hertz."),
            ("gain", "How strongly the comb rings, from -1 to 1."),
            (
                "feedback",
                "How much of the comb's output comes back, and so how hard it is driven into the clip, from 0 to 2.",
            ),
            ("damping", "How bright the comb's lines are, from 0 to 1: lower is darker."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the combed sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "lines",
                "Nested or filtered: two flavours of the comb, Serum's Dist.Comb 1 and 2. Filtered is darker, with damping to shape it.",
            ),
            ("response", "Low pass or band pass: which part of the filter after the comb is heard."),
        ],
    },
    About {
        name: "scream (Serum)",
        text: "It feeds the sound round a phase-smearing allpass filter, clips it hard, and shapes it with a resonant filter. It shrieks and howls, a harsh, vocal distortion that moves with the frequency, and sweeping that frequency is where it comes alive. Based on Serum's Scream filters.",
        inputs: &[
            ("audio", "The sound to scream."),
            ("cutoff", "The cutoff of the filter after the scream, in hertz."),
            ("Q", "That filter's resonance, as the Chamberlin filter's Q."),
            ("frequency", "Where the scream centres, in hertz. Sweep it for the howl to move."),
            ("feedback", "How much of the scream comes back, and so how hard it is driven into the clip, from 0 to 2."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the scream is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("response", "Low pass or band pass: which part of the filter after the scream is heard.")],
    },
    About {
        name: "vowel (Serum)",
        text: "It is a talking filter: several band passes set where a voice's formants sit, so a buzzy sound speaks or sings a vowel. The frequency does not place the formants; it chooses the vowel, so raising it glides through them in turn. The voice changes who seems to be singing, from bass to soprano in the sung table.\n\nSwept by an envelope or LFO it gives a wah or a yoi on saws and basses, and on pads a choir.\n\nSerum's Formant filters, from Serum's code, with Serum's vowel tables. The formant filter, outside the Serum branch, is the simpler one: one voice, five vowels, a shift.",
        inputs: &[
            ("audio", "The sound to be shaped."),
            ("frequency", "Which vowel, in hertz: the higher it is, the further through the table's vowels."),
            (
                "voice",
                "Who is singing, from 0 to 1: in the sung table, from bass to soprano; in the spoken, one of four speakers; in the shifted, every formant moved down or up together.",
            ),
            ("resonance", "How narrow and vocal the formants are, from 0 to 1."),
            ("gain", "How loud each formant is at its peak, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the formants are, as a plain multiplier."),
        ],
        outputs: &[("audio", "The shaped sound.")],
        settings: &[(
            "table",
            "Sung: five singers' a, e, i, o, u. Spoken: four speakers' vowels, plainer. Shifted: six vowels, moved together by the voice.",
        )],
    },
    About {
        name: "stage phaser (Serum)",
        text: "It carves notches at a frequency you set and leaves them there, rather than sweeping them with an LFO of its own. Feedback sharpens the notches and the peaks between them, and negative feedback moves them. Sweep the frequency by hand or by modulation for a phaser you play yourself.\n\nIt is Serum's Phs filters from Serum's code, with Serum's drive and an optional filter before the stages. It has no key tracking of its own; for notches that follow the note, the static phaser does that.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("frequency", "Where the notches sit, in hertz."),
            ("feedback", "From -1 to 1: sharper notches and peaks toward either end; negative moves them."),
            ("filter", "How far from the frequency the input filter sits, in octaves."),
            ("drive", "How hard the sound hits the soft clip, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the phased sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[
            ("stages", "How many stages: 2, 4, 6, or 8, one notch for each pair."),
            ("input filter", "A gentle filter before the phaser: none, low pass, high pass, or both."),
        ],
    },
    About {
        name: "reverb comb (Serum)",
        text: "It is a small, tuned reverb: Freeverb's eight combs and four allpasses shrunk to fit a frequency. At a low frequency it is a small room, at a high one a metal box, ringing at pitches the frequency sets, and swept, the space itself whooshes. Based on Freeverb, as Serum's Reverb filter builds it.",
        inputs: &[
            ("audio", "The sound to be reverberated."),
            ("frequency", "How small the room is, in hertz: doubling the frequency halves the room."),
            (
                "feedback",
                "How long the reverb rings, from 0 to just under 1. With allpasses only, how strongly they smear.",
            ),
            (
                "damping",
                "How much the tail darkens as it rings, from 0 for none to 1, where nothing comes round at all.",
            ),
            ("drive", "How hard the sound hits the soft clip before the reverb, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the reverb is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The reverberated sound.")],
        settings: &[(
            "form",
            "Combs and allpasses is the full reverb. Combs alone rings more, a more metallic sound. Allpasses alone is a smeared, diffuse sound with little ring.",
        )],
    },
    About {
        name: "comb (Serum)",
        text: "It rings at a frequency and its harmonics, with a filter inside its loop to darken or thin each return: that loop filter is what it has over the plain comb filter. Negative feedback rings at the odd harmonics an octave lower, hollow like a clarinet. Based on Serum's comb filters.",
        inputs: &[
            ("audio", "The sound to be combed."),
            ("frequency", "The pitch the comb rings at, in hertz."),
            (
                "feedback",
                "How long it rings, from -1 to 1; longer toward either end. Negative rings an octave down and hollow. Even at 1 it doesn't grow without end.",
            ),
            ("filter", "How far from the frequency the loop's filter sits, in octaves."),
            ("drive", "How hard the sound hits the soft clip before the comb, in dB."),
            ("dry", "How loud the sound itself is, as a plain multiplier."),
            ("wet", "How loud the ringing is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The combed sound.")],
        settings: &[
            (
                "form",
                "Rings hears only the ringing, so with no feedback the wet is silent. Flange hears the delayed sound itself, so with the dry it cuts flanger-like notches even with no feedback.",
            ),
            (
                "loop filter",
                "A filter inside the loop, acting again on every return so the ring changes as it dies: none, low pass for a ring that darkens, high pass for one that thins, or both.",
            ),
            ("phased", "When on, each return is smeared, bending the comb's even teeth into a phaser's notches."),
        ],
    },
    About {
        name: "MG ladder (Serum)",
        text: "It is a four-pole ladder low pass, an early digital copy of the Moog ladder: its feedback arrives a step late, and a ceiling stands in for the analogue saturation. As the feedback rises the low end thins and a peak grows a little below the cutoff, until it whistles on its own. It falls at 6, 12, 18 or 24 dB an octave.\n\nThat thinning is the character: the plain ladder puts the low end back as it resonates, and German LP saturates every stage; this one is the brighter, leaner, classic digital sound.\n\nSerum's MG filters, from Serum's code.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "feedback",
                "The resonance, as a plain multiplier: 0 for none, and at 4 the filter rings on by itself. The passband gets quieter as it rises.",
            ),
            (
                "drive",
                "How hard the sound hits the soft clip before the filter, in dB. At 0 quiet sounds pass untouched and loud ones are rounded off at their peaks.",
            ),
            ("level", "The level going into the filter after the clip, in dB."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "How steeply it falls above the cutoff, from 6 to 24 dB an octave. The resonance is the same in each.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "flanger (Serum)",
        text: "It sweeps a very short delay up and down and mixes it with the sound, so a comb of notches sweeps through it: Serum's flanger, from Serum's code. With feedback the notches turn into ringing peaks, for a jet-plane whoosh.\n\nSerum softly clips the sound and darkens it with a low pass at 8 kHz before it goes into the delay, and sweeps it in straight lines, a triangle, where CalmSynth's own flanger sweeps a clean copy with a sine. The stereo sets how far ahead the right side's sweep runs.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the sweep moves, in hertz."),
            ("depth", "How far the delay sweeps, in milliseconds."),
            ("feedback", "How much of the delayed sound is fed back, for sharper, ringing notches."),
            (
                "stereo",
                "How far apart the left and right sweeps are, in cycles, from 0 for both alike to a half for opposite.",
            ),
            ("dry", "How loud the sound itself stays, as a plain multiplier."),
            ("wet", "How loud the delayed sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[],
    },
    About {
        name: "spread phaser (Serum)",
        text: "It sweeps eight allpass stages in four pairs up and back with a triangle, each pair at its own fixed multiple of the frequency, with feedback from the last stage to the first: Serum's phaser, from Serum's code. With feedback the notches sharpen and ring.\n\nUnlike the phaser beside it, whose stages all sweep together between a low and a high you set, this one sweeps up from the frequency by a depth in octaves, as Serum's knobs do. The stereo sets how far ahead the right side's sweep runs, in cycles: at a half, the two sides sweep in opposite directions. It plays per voice when what feeds it does.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("rate", "How fast the sweep moves, in hertz."),
            ("frequency", "Where the sweep starts, in hertz."),
            ("depth", "How far the sweep goes up, in octaves."),
            ("feedback", "How much is fed back, for sharper, ringing notches; negative feedback moves them."),
            (
                "stereo",
                "How far apart the left and right sweeps are, in cycles, from 0 for both alike to a half for opposite.",
            ),
            ("dry", "How loud the sound itself stays, as a plain multiplier."),
            ("wet", "How loud the phased sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[],
    },
    About {
        name: "chorus (Serum)",
        text: "It reads four taps on two delay times, two on each side, as Serum's chorus does, each swept up and down in straight lines a quarter of a sweep apart, fed back, and darkened by a low pass before they're mixed back in. The sound swims gently in pitch and spreads across the stereo field; with feedback and short delays it turns metallic and flanger-like.\n\nThe Serum import makes Serum's chorus with this. The chorus beside it is CalmSynth's own: up to sixteen copies on sines, with no feedback.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            ("rate", "How fast the delays swing, in hertz."),
            ("first delay", "The shortest the first pair of delays gets, in milliseconds."),
            ("second delay", "The shortest the second pair of delays gets, in milliseconds."),
            ("depth", "How far the delays swing, in milliseconds. More depth is more wobble in pitch."),
            ("feedback", "How much of each delay is fed back into it, for a richer, more metallic sound."),
            ("filter", "The cutoff of the low pass that darkens the delayed sound, in hertz."),
            ("dry", "How loud the sound itself stays, as a plain multiplier."),
            ("wet", "How loud the chorused sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with its chorus.")],
        settings: &[],
    },
    About {
        name: "hyper (Serum)",
        text: "It lays up to seven detuned copies of the sound over it. Each copy is held a steady amount sharp, then turns at once to the same amount flat, and back, so the copies beat against the sound like detuned unison voices rather than wobbling like a chorus. A high pass at 240 Hz in front of the copies keeps the bass solid, and the Dimension after them spreads the result wide.\n\nIt is Serum's Hyper and Dimension, from Serum's code, and Serum's patches import them as this. As in Serum, the copies aren't shared out between themselves, so seven are louder than one. It thickens a single note toward a supersaw-like wall; the chorus beside it, with many copies and a rate spread, is a smoother micro-delay take on the same idea.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            (
                "rate",
                "How fast the copies move between sharp and flat, in hertz. Each runs at its own multiple, so they never line up.",
            ),
            ("depth", "How far the copies swing, in milliseconds. Detune grows with depth times rate."),
            ("dry", "How loud the sound itself stays, as a plain multiplier."),
            ("wet", "How loud each copy is, as a plain multiplier, so more copies are louder."),
            ("dimension", "The size of the stereo spread, in milliseconds. Longer gives a wider, roomier spread."),
            ("dimension mix", "How much of the stereo spread is added, from 0 for none to 1."),
        ],
        outputs: &[("audio", "The sound with its copies and spread.")],
        settings: &[
            (
                "copies",
                "How many copies are laid over the sound, from 0 to 7. At 0 only the dry sound and the spread are heard.",
            ),
            (
                "retrigger",
                "When on, each new note starts every copy afresh, so every note begins alike. Off, the copies run on from note to note.",
            ),
        ],
    },
    About {
        name: "Korg 35 (Surge XT)",
        text: "It is the filter of the Korg MS-20, ported from Surge XT's Korg 35: a 12 dB low pass, or a high pass, with a saturation inside its resonance loop. With the saturation at 0 it is clean; turned up, the resonance turns gritty and aggressive, which is the MS-20's raw, snarling sound.\n\nUnlike Surge's other filters here, it runs at the host's sample rate and works out its cutoff every sample, so you can sweep it at audio rate for filter FM. Its cutoff is in hertz, like CalmSynth's own filters, rather than in Surge's semitones.\n\nThat also means it is CalmSynth's own port, not quite Surge's: the filter block's Korg 35 is Surge's line for line, at twice the rate with Surge's smoothing. Use that one to match a Surge patch exactly, and this one to play the filter as a module.\n\nThe high pass falls only 6 dB an octave without resonance, gentler than the low pass.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("resonance", RESONANCE),
            (
                "saturation",
                "How much the filter saturates inside, from 0 to 4. At 0 it is clean; higher makes the resonance grittier and more aggressive.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass. Low pass keeps what is below the cutoff, falling 12 dB an octave. High pass keeps what is above it, falling a gentler 6 dB an octave.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "diode ladder (Surge XT)",
        text: "It is the diode ladder filter of the Roland TB-303, ported from Surge XT: four stages like a Moog ladder, but coupled to each other as the 303's diodes couple them, where a Moog's are kept apart, each stage depending on the next. You can take it after any of the four stages, for 6 to 24 dB an octave, and it raises its input as the resonance rises, so the bass doesn't drain away.\n\nLike the Korg 35, it runs at the host's sample rate with its cutoff worked out every sample, so it can be swept at audio rate, and its cutoff is in hertz. The filter block's diode ladder is Surge's line for line instead, at twice the rate; use that one to match a Surge patch exactly.",
        inputs: &[("audio", FILTERED), ("cutoff", CUTOFF), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "How steeply the filter falls above its cutoff, from 6 to 24 dB an octave. The steeper slopes are darker and closer to the classic sound.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "OB-Xd 12 dB (Surge XT)",
        text: "It is the 2-pole filter of the Oberheim SEM, from Vadim Filatov's OB-Xd by way of Surge XT: a state variable filter whose resonance is pulled by a diode pair, so it rounds off rather than whistles. Pushed takes the resonance a little further, so that at full it sings by itself.\n\nOne filter gives low pass, band pass, high pass and notch at 12 dB an octave, and it can morph smoothly from low pass through notch to high pass, as the OB-Xd's own filter does. Surge's synth never reaches that morph; it is here as an input you can sweep.\n\nThe OB-Xd 24 dB is its 4-pole sibling, and the Xpander is that 4-pole read more ways.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
            (
                "multimode",
                "With the response at morph, from 0 to 1: low pass at 0, a notch at the middle, and high pass at 1, sliding smoothly between them.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass: low pass, band pass, high pass, or notch, each 12 dB an octave; or morph, which slides from low pass through notch to high pass by the multimode input.",
            ),
            (
                "pushed",
                "Pushes the resonance a little past where it would stop, so that at full resonance the filter sings on by itself as a sine at its cutoff. Surge's Pushed subtype.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "OB-Xd 24 dB (Surge XT)",
        text: "Four stages in a loop like a ladder, the first softly limited, give it a full, round resonance: it is the 4-pole filter of Vadim Filatov's OB-Xd, as Surge XT has it. You can hear it at 6, 12, 18 or 24 dB an octave, or 24 dB legacy, the slope Surge 1 had; or morph smoothly between the slopes, which Surge's code has but its synth never reaches.\n\nThe Xpander is the same filter with its stages mixed into high passes, band passes, notches and a phaser; the OB-Xd 12 dB is the gentler 2-pole.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
            (
                "pole morph",
                "With the slope at morph, from 0 to 1: 6 dB an octave at 0, 12 at a third, 18 at two thirds, and 24 at 1, sliding smoothly between them.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "slope",
                "How steeply the filter falls above its cutoff: 6, 12, 18, or 24 dB an octave. 24 dB legacy is the slope Surge 1 had, a mix of the last two stages. Morph slides between the slopes by the pole morph input.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "Xpander (Surge XT)",
        text: "It is the OB-Xd 4-pole filter read as the Oberheim Xpander reads its own: the input and its four stages mixed in fifteen ways, so that one filter is a low pass, high pass, band pass, notch or phaser, all sharing the same resonance. Four of the modes put a gentle low pass after a high pass, notch or phaser, to take the edge off the top.\n\nIts low passes are the OB-Xd 24 dB's; reach for this one when a low pass alone doesn't give you the voice you want.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "mode",
                "How the stages are mixed. Low pass of 6 to 24 dB an octave; high pass of 6 to 18 dB; band pass of 12 or 24 dB; a notch; a phaser, which shifts the phase and passes everything, and with resonance makes a peak; and high pass, notch, or phaser with a gentle low pass after them, to take the edge off the top.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "cutoff warp (Surge XT)",
        text: "The louder the sound, the further its cutoff is pushed: it is one to four resonant filters in a row, each with a saturator in its feedback, Jatin Chowdhury's cutoff warp filter from Surge XT. A loud note bends the filter as it plays; quiet, it is a clean filter.\n\nIts sibling, the resonance warp, saturates in a different place and takes the resonance away instead. This one also offers OJD, a pedal's lopsided saturation curve, with a louder resonance.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass: low pass, high pass, notch, band pass, or allpass, which passes everything but shifts its phase, and with resonance rings.",
            ),
            (
                "stages",
                "How many filters are in the row, from 1 to 4. Each adds 12 dB an octave to the slope and more of the warp.",
            ),
            (
                "saturator",
                "The curve in the feedback. Tanh is smooth; soft clip is smooth too but flattens sooner; OJD is a pedal's curve, clean in the middle and lopsided, with a louder resonance.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "resonance warp (Surge XT)",
        text: "The louder the sound, the more its resonance is eaten away: it is one to four resonant filters in a row, each saturated inside, Jatin Chowdhury's resonance warp filter from Surge XT. Quiet notes ring and loud ones stay round and thick; the cutoff warp, its sibling, moves the cutoff instead.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass: low pass, high pass, notch, band pass, or allpass, which passes everything but shifts its phase, and with resonance rings.",
            ),
            (
                "stages",
                "How many filters are in the row, from 1 to 4. Each adds 12 dB an octave to the slope and saturates again.",
            ),
            ("saturator", "The curve inside: tanh is smooth, and soft clip flattens sooner and harder."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "tri-pole (Surge XT)",
        text: "It chains three one-pole stages, each a low or high pass, with a saturating resonance stage in the middle, and feeds the last back to the first: Jatin Chowdhury's emulation of Ian Fritz's Threeler, from Surge XT. Each stage saturates as an analog OTA does, and they are not matched, as real OTAs are not.\n\nIts four modes are the low and high passes in different orders, and you can take it after any of the three stages, for slopes of 6 to 18 dB an octave.\n\nA quirk, faithful to Surge: with a low pass first and last, the loop sings quietly by itself even without resonance, a few hundred hertz, which you may hear under a high note.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "mode",
                "Whether each of the three stages is a low pass or a high pass, in order: low low low is a dark low pass, high high high a thin high pass, and the two mixed are band passes of different characters.",
            ),
            (
                "output",
                "Which stage the sound is taken from: the first is the gentlest slope, 6 dB an octave, and the third the steepest, 18.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "fast SVF (Surge XT)",
        text: "It is Andrew Simper's state variable filter as Surge XT's Fast SVF has it: clean, light and precise, its resonance smooth up to a sharp peak but never singing by itself. It is the plainest filter of the Surge set, linear and well-behaved.\n\nBesides Surge's six responses, it has a bell, a low shelf and a high shelf with a gain, which Surge's code has but its synth never offers. That makes it a handy EQ band too. The cascade SVF is two of these in a resonant loop, steeper and able to drive. CalmSynth's own state variable filter is the same design worked out every sample, and its resonance can ring on by itself; reach for this one for a Surge patch.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
            ("gain", "For the bell and shelves, how much they boost or cut, in dB."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass:\nLow pass, high pass, band pass and notch: 12 dB an octave.\nPeak: low pass less high pass, a peak at the cutoff.\nAllpass: passes everything, but shifts its phase.\nBell, low shelf and high shelf: boost or cut by the gain.\nSurge itself offers the first six.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "cascade SVF (Surge XT)",
        text: "It puts two state variable filters in a row with one resonance looped around both, 24 dB an octave, its resonance full and even: Surge XT's Cascade SVF. Driven, the loop saturates, so the resonance grows thick and can sing by itself at full. For the low pass, it can compensate the bass that resonance would otherwise take away.\n\nIt is the steeper, drivable sibling of the Fast SVF, which is a single clean 12 dB stage.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass: low pass, high pass, band pass, notch, peak, or allpass, which passes everything but shifts its phase.",
            ),
            (
                "driven",
                "Puts a saturator in the resonance loop, so loud sound is rounded and full resonance sings by itself.",
            ),
            (
                "compensated",
                "For the low pass only, lifts the sound as the resonance rises, so the bass is not lost as it would otherwise be.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "EQ band",
        text: "It is one band of a parametric EQ: a bell, a low shelf, or a high shelf. It is clean and transparent, and leaves the sound untouched at 0 gain, so it costs nothing to the tone until you move it. Put several in a row for a full equalizer.\n\nIts settings are worked out afresh every sample, so its frequency and gain can be swept or modulated smoothly. It uses Andrew Simper's equalizer forms of the state-variable filter, as Surge XT's are.",
        inputs: &[
            ("audio", FILTERED),
            ("frequency", "Where the band is centred, in hertz. For a shelf, where it is halfway."),
            ("gain", "How much the band boosts or cuts, in dB, from -36 to 36."),
            (
                "Q",
                "How narrow the bell is: low values touch a wide range, high values a narrow band. For a shelf, how steeply it rises.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[(
            "band",
            "A bell boosts or cuts around its frequency and leaves everything far away alone. A low shelf boosts or cuts everything below its frequency, and a high shelf everything above it.",
        )],
    },
    About {
        name: "filter table",
        text: "It is a filter drawn as a wavetable. Each frame's harmonics are read as a filter's shape, harmonic 24 landing at the cutoff, and the position moves through the frames, morphing smoothly from one filter to the next. A frame can be any shape at all: a low pass, a vowel, a comb, a curve drawn by formula, or the tone of a recorded sound. Edit the table with Alt+E, where each frame is read as a filter.\n\nA new one sweeps from a resonant low pass through a band pass to a high pass. Moving the cutoff harmonic stretches or squeezes the whole shape around the cutoff, which no other filter does.\n\nIt works by convolution, so it cannot ring or self-oscillate as a resonant analogue filter does. The filter is redrawn at most every 256 samples, which suits sweeps and slow movement rather than audio-rate modulation. Minimum phase has no latency; linear phase is truer to the drawn shape and arrives later, which the patch makes up for.\n\nBased on Kilohearts' Filter Table.",
        inputs: &[
            ("audio", FILTERED),
            (
                "position",
                "Where in the table the filter is, from 0 at the first frame to 1 at the last, morphing smoothly between frames. Set the two sides differently for a wide sound.",
            ),
            (
                "cutoff",
                "Where the table's cutoff harmonic sits, in hertz: the whole shape moves up and down with it. A connection that adds moves it by a fixed number of hertz.",
            ),
            (
                "cutoff harmonic",
                "Which of the frame's harmonics is at the cutoff, 24 by default, as Kilohearts' Filter Table has it. Lower it and the shape spreads out above the cutoff; raise it and it squeezes in. Moving it stretches the whole filter, which makes unusual sweeps.",
            ),
            (
                "resonance",
                "How strongly the shape's peaks and dips are drawn. At 1 the filter is as the table has it; at 2 every peak is twice as tall and every dip twice as deep; at 0 it is flat and does nothing; below 0 peaks become dips. It shapes, but does not ring.",
            ),
            ("mix", MIX),
        ],
        outputs: &[
            ("audio", FILTERED_OUT),
            (
                "voiced",
                "How clearly the imported recording has a pitch where the position is, from 0 on consonants, breaths, and silence to 1 on vowels. Connect it to a crossfade between a pitched sound and noise, so the carrier sings on vowels and hisses on consonants, as a classic vocoder does. 0 for a table you draw yourself.",
            ),
        ],
        settings: &[
            (
                "table",
                "The wavetable the filters are drawn from. Open it with Alt+E, where each frame is read as a filter.",
            ),
            (
                "phase mode",
                "How the shape becomes a filter. Minimum is tight and immediate, like an analog filter, with no delay. Linear keeps every frequency in time with the others, best for mixing with the dry sound and in parallel, at about 21 milliseconds of delay that the host makes up. Original keeps the table's own phases, also delayed. Raw plays the frame's wave itself as the filter, unprocessed, for strange and unpredictable results; resonance does nothing in raw.",
            ),
            ("key tracking", FILTER_TRACKING),
            (
                "auto gain",
                "Whether the filtered sound is kept as loud as the sound going in, so the position changes the tone but not the level. Off by default, since a low pass is meant to darken. Useful for vowel and formant tables.",
            ),
        ],
    },
    About {
        name: "shaper table",
        text: "It's a distortion drawn as a wavetable: each frame is a curve from the sound going in to the sound coming out, and the position morphs from one curve to the next. A new one goes from clean through soft clipping and hard clipping to wavefolding, so turning the position up drives it harder. Because the curves are a table, you can draw your own, by hand or by formula; Alt+E opens it in the wavetable editor.\n\nThe bias pushes the sound along the curve to one side, which brings in even harmonics, and the DC filter (on by default) takes out the offset that leaves behind. Like the distortion, it is antialiased and oversampled against harsh aliasing. Based on Kilohearts' Shaper Table.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "position",
                "Which curve shapes the sound, from 0 at the first frame to 1 at the last, morphing smoothly between them. Set the two sides differently for a wide sound.",
            ),
            (
                "drive",
                "How loud the sound is going into the curve, in dB. More drive pushes it further along the curve, towards its ends and past them.",
            ),
            (
                "bias",
                "An offset added to the sound before the curve, from -1 to 1, which moves it along the curve. A curve the same both ways gives only odd harmonics; a bias makes it lopsided, adding even harmonics, warmer and more like a tube.",
            ),
            (
                "smooth",
                "How far the curve is softened, from 0 as drawn to 1 smoothed, which rounds its corners and makes the distortion gentler.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "table",
                "The wavetable the curves are drawn from. Open it with Alt+E, where each frame is read as a curve.",
            ),
            (
                "overflow",
                "What happens when the sound goes past the curve's ends. Hold keeps the end's value, a clip. Repeat starts the curve again from the other end. Mirror runs back along the curve, folding the sound.",
            ),
            (
                "phase",
                "Turns every frame round before it is read, from 0 to 1 of a cycle, moving where each curve starts. A rising line turned by a half becomes a line with a jump in the middle.",
            ),
            (
                "DC filter",
                "Takes out the offset the bias and lopsided curves leave, which wastes headroom and thumps where notes start and stop. On by default.",
            ),
            (
                "oversampling",
                "How many times faster it runs inside, to keep the harmonics it makes from folding back down as harsh, unrelated tones. 4 times by default; none saves processing.",
            ),
        ],
    },
    About {
        name: "superfilter",
        text: "It runs many filters in a row, each a bell, a shelf, a comb, or a vowel, set differently at each of its snapshots, and a morph moves the whole chain smoothly from one snapshot to the next. With many random bells and the morph moving slowly, a sound seems to talk, its tone always shifting; with an LFO on the morph, it wobbles in a way no single filter can. Randomize it to draw a new chain. The tree shows it by filter; Change view, in the palette, shows it by snapshot and back, and Delete or Ctrl+L on a filter or a snapshot removes or splits it. Inspired by an idea of Virtual Riot's.",
        inputs: &[
            ("audio", FILTERED),
            (
                "morph",
                "Where the chain is among its snapshots, from 0 at the first to 1 at the last, passing through each in turn. With loop on, 1 comes back round to the first, so an LFO can turn it forever. Set the two sides differently for a wide stereo sound.",
            ),
            (
                "level",
                "How loud the chain is afterwards, in dB, after the auto gain where it is on. Randomize sets it back to 0.",
            ),
            (
                "filter # snapshot # frequency",
                "Where this filter is centred at this snapshot, in hertz. For a shelf, where it is halfway; for a comb, the pitch of its teeth; for a vowel, which vowel, from low to high through the vowels.",
            ),
            (
                "filter # snapshot # gain",
                "How much this filter boosts or cuts at this snapshot, in dB, from -36 to 36. At 0 the filter does nothing, so a snapshot can leave it out. A comb below 0 cuts a row of notches.",
            ),
            (
                "filter # snapshot # Q",
                "How narrow this filter is at this snapshot, from 0.1 to 25. For a bell, how narrow its band; for a shelf, how steeply it rises; for a comb, how sharp its teeth; for a vowel, how sharp its formants.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "filters",
                "How many filters are in the chain, from 1 to 64. A new filter is a bell at 0 dB, so it changes nothing until you set it.",
            ),
            (
                "snapshots",
                "How many snapshots the morph moves through, from 1 to 32. A new snapshot copies the last. The snapshots are evenly spaced along the morph.",
            ),
            (
                "smooth",
                "Whether the morph curves smoothly through the snapshots, or goes in straight lines between them. Smooth has no sudden change of direction at a snapshot.",
            ),
            (
                "loop",
                "Whether the morph's end comes back round to the first snapshot, the last snapshot leading on to the first. On, the snapshots are spaced so that 0 and 1 are both the first, for an LFO or a ramp to drive round and round.",
            ),
            (
                "auto gain",
                "Whether the chain is kept as loud as the sound going in, so the morph changes the tone but not the level. On by default. It listens as a loudness meter does, so a boost counts only where the sound has something to boost. Off, many boosts in a row can make the chain much louder or quieter as it moves.",
            ),
            (
                "filter # type",
                "What this filter is. A bell boosts or cuts around its frequency. A low shelf boosts or cuts below it, a high shelf above it. A comb boosts or cuts at its pitch and every harmonic of it. A vowel boosts the formants of a sung vowel.",
            ),
        ],
    },
    About {
        name: "formant",
        text: "It makes a sound sing a vowel: five band passes sit where a tenor's formants do, and the vowel glides smoothly from a through e, i and o to u. A bright sound, a saw for one, comes out seeming to speak or sing.\n\nThe shift moves every formant up or down together, in semitones, for a smaller or larger throat. It is the simple one to reach for: one voice, five vowels, one knob between them.\n\nFor several singers and speakers, Serum's tables, and a gain on the formants, use the vowel filter in the Serum branch.",
        inputs: &[
            ("audio", "The sound to be shaped. Bright sounds with many harmonics, like a saw, work best."),
            ("vowel", "Which vowel is sung, from 0 to 4: a, e, i, o, u. Values between glide from one to the next."),
            ("shift", "Moves the voice up or down, in semitones. Up sounds smaller, down larger."),
        ],
        outputs: &[("audio", "The sound, shaped into a vowel.")],
        settings: &[],
    },
    About {
        name: "comb",
        text: "It is a comb filter: the sound fed back through a delay one period of a pitch long, so it rings at that pitch and all its harmonics, with a metallic, resonant tone. Turned negative it rings at only the odd harmonics an octave lower, hollow like a clarinet; as a flange it cuts deep notches between its peaks.\n\nIt follows the note by default, so its resonances stay in tune with what you play; switch key tracking off to set a frequency in hertz. Its feedback is a decay time in seconds rather than a gain, so you say how long it rings, not how close it is to running away.\n\nIt tunes noise into pitched tones, gives a bass resonances that follow its notes, and adds a resonant body. Its flange is based on Serum's comb and flange, measured from Serum's own renders; the Serum branch has Serum's comb itself, with a filter in its loop.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "The pitch it rings at, in semitones from the note being played."),
            ("frequency", "The frequency it rings at, in hertz."),
            (
                "decay",
                "How long it rings, in seconds, until it has faded by 60 dB. Longer decays ring more sharply at the pitch.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "form",
                "Rings hears only the ringing. Flange mixes the sound back in, cutting deep notches between the same peaks; with a short decay it is a flanger standing still.",
            ),
            ("negative", "When on, it rings at only the odd harmonics, an octave lower, and sounds hollow."),
            (
                "key tracking",
                "When on, it rings at its pitch, which follows the note played. When off, it rings at its frequency whatever is played.",
            ),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "static phaser",
        text: "It is a phaser that stands still: notches and peaks at a fixed pitch, made by a chain of allpass stages mixed back with the sound, with feedback to make the peaks ring. Two stages make a single notch, or turned negative a single ringing peak; more stages, up to sixteen, add more notches and peaks around it.\n\nIt follows the note by default, so its resonances track what you play, which makes a growl bass more interesting while keeping it in tune. It sounds the same at every sample rate.\n\nIt is modelled on Serum's Phaser filter from its renders. The phaser in the Serum branch is Serum's own code, with drive and an input filter but no key tracking.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "Where the notches and peaks sit, in semitones from the note being played."),
            ("frequency", "Where the notches and peaks sit, in hertz, whatever note is played."),
            (
                "feedback",
                "How strongly the peaks ring, from 0 to 1. At 0 the notches are plain; higher, the peaks between them grow and ring longer. The notches stay deep whatever it is.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "stages",
                "How many allpass stages, from 1 to 16. Two make one notch or one peak; every two more add another notch and peak around it.",
            ),
            (
                "negative",
                "Off, two stages cut a notch at the pitch. On, they ring a peak there instead, and every notch and peak changes places.",
            ),
            (
                "key tracking",
                "On, the notches follow the note played, set by the pitch. Off, they stay at the frequency whatever is played.",
            ),
        ],
    },
    About {
        name: "string",
        text: "It rings at the note's pitch when sound is put into it, as a plucked, struck, or bowed string does: a short burst of noise plucks it, a short pulse or the mallet strikes it like a piano's hammer, and a steady sound or the bow module bows it. It dies away as a real string does, highs first, and made stiff, its partials stretch sharp as a piano's do.\n\nIt is the Karplus-Strong algorithm, a delay line fed back on itself, with stiffness added. As well as pianos, guitars and harps, it makes a resonator that gives any sound a pitched body.",
        inputs: &[
            (
                "audio",
                "The sound that excites the string. A short burst of noise shaped by a quick envelope makes a clean pluck.",
            ),
            ("pitch", "The pitch the string plays, in semitones from the note being played."),
            ("decay", "How long the string rings, in seconds, until its fundamental has faded by 60 dB."),
            (
                "top decay",
                "How long the string's highs ring, in seconds, until the sound around 4 kHz has faded by 60 dB. Short sounds soft, like nylon; long sounds bright and steely. It is never longer than the decay.",
            ),
            (
                "inharmonicity",
                "How stiff the string is, which tunes its upper partials sharp. 0 is perfectly flexible, with exact harmonics. A piano runs from about 0.0001 in the bass to 0.01 at the top, and above 0.001 a bell-like shimmer comes in.",
            ),
            (
                "strike point",
                "Where along the string the sound goes in, from 0 to 1. Partials with a still point there go missing: at 0.5, the middle, every even partial is gone and it sounds hollow. A piano is struck about an eighth of the way along, 0.125. At 0 the whole string is driven at once.",
            ),
            (
                "pickup point",
                "Where along the string it is heard, from 0 to 1. Near an end, at 0.1, it is thin and bright like a guitar's bridge pickup; nearer the middle it is rounder. At 0 the whole string is heard.",
            ),
            (
                "detune",
                "How far the outermost strings of the unison are from the note, in semitones, one flat and one sharp. A piano's are a few hundredths of a semitone apart, which gives its slow beating.",
            ),
            (
                "damped decay",
                "How long the string rings once the key is let go and the damper comes down, in seconds. It is never longer than the decay.",
            ),
            (
                "damper point",
                "Where along the string the damper comes down, from 0 to 1. Partials with a still point there ring on: damped at the middle, 0.5, the even partials stay, which is how a harmonic is played. At 0 the damper presses on the whole string.",
            ),
        ],
        outputs: &[
            ("audio", "The sound of the string."),
            (
                "struck",
                "What the string does where it is struck. Connect it to a mallet's string input so the hammer feels the string; the two run as a cycle, a sample late.",
            ),
        ],
        settings: &[
            (
                "damper",
                "On, a damper comes down when the key is let go and the string fades over its damped decay, as a piano's does; the sustain pedal holds it off. Off, the string rings on until it dies away, as a harp's does.",
            ),
            ("lowest", LOWEST_NOTE),
            (
                "unison",
                "How many strings sound for each note, from 1 to 8, detuned so they beat together, as a piano has three for most notes. Each costs as much as the string alone.",
            ),
        ],
    },
    About {
        name: "resonator",
        text: "It is the ringing body of an instrument, made of its modes: a bar, a tine, a drum skin, a plate, a string, a closed tube, or pitches set by a formula. This is modal synthesis. It makes no sound of its own: strike it with a mallet, scrape it with noise, or play any sound through it and the sound takes on its ring. Struck, a bar sounds like a marimba or a chime, a tine like an electric piano, a membrane like a drum, and a plate like a gong.\n\nWith key tracking off it plays a frequency of its own, so one body can sit after all the voices and be shared by every note.",
        inputs: &[
            (
                "audio",
                "The sound that rings it. A mallet gives a clean strike, a burst of noise a rougher one, and a steady sound is heard through it as through a body.",
            ),
            ("pitch", "The pitch of its lowest mode, in semitones from the note being played."),
            (
                "frequency",
                "The frequency of its lowest mode, in hertz, whatever key is played: for a body every note shares.",
            ),
            (
                "decay",
                "How long it rings, in seconds, until its lowest mode has faded by 60 dB. Wood is about half a second; metal and glass ring for many seconds.",
            ),
            (
                "top decay",
                "How long its highs ring, in seconds, until the sound around 4 kHz has faded by 60 dB. Short sounds like wood or felt, long like metal or glass. It is never longer than the decay.",
            ),
            (
                "strike point",
                "Where along it the sound goes in, from 0 to 1. Modes with a still point there are not heard: a string struck at 0.5 loses its even partials. For a bar, 0 and 1 are the free ends; for a tine, 0 is the held end and 1 the tip; for a membrane, 0 is the centre and 1 the edge; for a plate, 0 and 1 are opposite corners; for a closed tube, 0 is the closed end.",
            ),
            (
                "pickup point",
                "Where along it the sound is heard, from 0 to 1, with the same places as the strike point. An electric piano's pickup is at the tip of the tine, 1.",
            ),
            (
                "inharmonicity",
                "How stiff the string is, which tunes its upper partials sharp, as on the string module. 0 is perfectly flexible.",
            ),
            ("damped decay", "How long it rings once the key is let go and the damper comes down, in seconds."),
            (
                "damper point",
                "Where along it the damper comes down, from 0 to 1, with the same places as the strike point. Modes with a still point there ring on: a string touched at its middle, 0.5, keeps its even partials, as a harmonic is played.",
            ),
        ],
        outputs: &[("audio", "The sound of the part ringing.")],
        settings: &[
            (
                "kind",
                "What the part is. Bar, free at both ends, is a marimba or a chime. Tine, held at one end, is an electric piano or a kalimba. Membrane is a round drum skin. Plate is dense and clangorous, like a gong. String has every harmonic, stretched by its stiffness. Closed tube has only the odd harmonics, hollow like a clarinet. Formula puts the modes where you say.",
            ),
            (
                "modes",
                "How many modes it has, from the lowest up. More is brighter and richer and costs a little more. Modes above half the sample rate are not played.",
            ),
            (
                "key tracking",
                "On, the lowest mode follows the keyboard by its pitch, one for each voice. Off, it stays at its frequency, as an instrument's body does, and rings with whatever is fed into it.",
            ),
            (
                "damper",
                "On, a damper comes down when the key is let go and the part fades over its damped decay. Off, it rings on until it dies away, as a bell or a marimba does.",
            ),
            (
                "aspect",
                "How long the plate is for its width, from 1, a square, to 16. A square plate has many modes paired at one pitch; an oblong one spreads them out.",
            ),
            (
                "ratio formula",
                "Where each mode is, as a multiple of the pitch, by a formula of n, the mode's number from 1. n gives every harmonic, as a string; 2 * n - 1 the odd ones; n ^ 2 spreads them as a bar's.",
            ),
            (
                "level formula",
                "How loud each mode is, by a formula of n, the mode's number from 1. 1 leaves them all as they are; 1 / n makes the higher ones quieter; n % 2 keeps only the odd-numbered ones.",
            ),
        ],
    },
    About {
        name: "mallet",
        text: "It gives one short blow for each note, a pulse of force. By itself it is a click or a thump; put into a resonator, a string, or a tube, it strikes them as a stick or a piano hammer would, and its hardness sets how bright the note is. Louder notes strike harder and brighter without anything connected, and let fall, it bounces as a ball does, striking again more softly. It is also a good way to ping a filter.",
        inputs: &[
            ("amplitude", "How strong the blow is, as a plain multiplier."),
            (
                "hardness",
                "How hard the mallet is, in hertz: higher is brighter. 200 is soft felt, 1000 rubber, and 5000 hard wood or brass. The blow lasts one over this, so 1000 is a millisecond.",
            ),
            (
                "dynamics",
                "How much softer the softest note is struck than the hardest, in dB. At 0 every note is struck alike.",
            ),
            (
                "stiffening",
                "How much softer the mallet is for the softest note than the hardest, in octaves of hardness, as felt hardens the further it is pressed. At 1 the softest note has half the hardness. This is what makes loud notes brighter; at 0 every note is equally hard.",
            ),
            (
                "noise",
                "How much of the blow is noise, from 0 to 1: the rasp of felt or the click of wood. It brightens the strike, and no two blows are quite alike.",
            ),
            (
                "bounce time",
                "How long after the blow the mallet falls back onto what it struck, in seconds, for the hardest note; softer notes bounce sooner. At 0 it does not bounce.",
            ),
            (
                "bounciness",
                "How much each bounce keeps of the one before, from 0 to 0.95, in strength and in time to the next, as a dropped ball's bounces quicken and fade. Does nothing at a bounce time of 0.",
            ),
            (
                "trigger",
                "A gate that strikes when it opens, as well as each note, so a square LFO here plays a roll. It opens when it rises to 0.5 and closes below 0.45.",
            ),
            (
                "string",
                "Connect a string's struck output here so the felt feels the string. A string that gives way lengthens and softens the blow, and in the treble its returning wave chops the blow into bumps that brighten it, as a real piano hammer's does. The two run as a cycle, a sample late.",
            ),
            (
                "give",
                "How far the string moves the felt: 0 for a string that does not move, 1 as the string is, and more for a lighter string that gives more, as a piano's treble strings do.",
            ),
        ],
        outputs: &[("audio", "The blow: a short pulse, the same on both sides.")],
        settings: &[(
            "blow",
            "The shape of the blow. Round is one smooth hump that falls away steeply above the hardness: a soft mallet on a bar. Felt is a piano hammer's: it rises steeply and peaks sharply, keeping far more brightness above the hardness, which is where a piano's upper partials come from, and it feels the string at its string input.",
        )],
    },
    About {
        name: "tube",
        text: "It is the bore of a clarinet or a flute, a waveguide to be blown by a breath. Connect a breath into it and its back output to the breath's back input, and the two sound at the tube's pitch: with the mouth closed, a clarinet's hollow odd harmonics; open, a flute's every harmonic. It rings on a little after the breath stops. Blow it with noise or a saw instead for a tube that is not an instrument.",
        inputs: &[
            ("audio", "The wave going into the mouth: a breath's output, or any sound to send down the tube."),
            (
                "pitch",
                "The note the tube plays, in semitones from the note being played, when a breath blows it. A reed pulls it a little flat.",
            ),
            (
                "decay",
                "How long the tube rings, in seconds, until it has faded by 60 dB when nothing blows it. Longer speaks more readily and holds its note more firmly.",
            ),
            ("bell", "The bell's cutoff, in hertz. Lower is duller and hollower; higher is brighter and thinner."),
        ],
        outputs: &[
            ("audio", "What the bell lets out: the tube's sound."),
            (
                "back",
                "What comes back to the mouth. Connect it to a breath's back input to blow the tube; the two run as a cycle, a sample late, which the tube allows for in its tuning.",
            ),
        ],
        settings: &[
            (
                "mouth",
                "Closed, as a reed closes it, the tube plays only the odd harmonics, like a clarinet. Open, as a flute's mouth is, it plays every harmonic, like a flute. A jet into a closed tube, or a reed into an open one, is an instrument that could not exist.",
            ),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "breath",
        text: "It blows a tube: a clarinet's reed or a flute's jet of air across an edge. Connect it to a tube's audio input, and the tube's back output to its back input. It blows while the key is held, starting and stopping over 15 milliseconds as a tongue does, so it needs no envelope. Blown harder, the tube overblows by itself: a flute jumps the octave, a clarinet the twelfth, and beyond come squeals and multiphonics. Without a tube, a jet gives only a faint breath and a reed nothing worth hearing, so always blow one into a tube.",
        inputs: &[
            (
                "pressure",
                "How hard the breath blows, where 1 shuts a reed. A reed speaks from about 0.5 and plays up to 1; harder, it overblows, then chokes. A jet speaks softly from about 0.3 and jumps the octave as it is blown harder.",
            ),
            ("back", "What comes back from the tube: connect the tube's back output here."),
            (
                "noise",
                "How much turbulence is in the breath, from 0 to 1. A little is the air in a flute's tone; more is breathy and overblown.",
            ),
            (
                "pitch",
                "The note the jet is made for, in semitones from the note being played. Set it as the tube's pitch is set.",
            ),
            (
                "jet",
                "How long the air takes to cross from the lips to the edge, as a share of the note's period, from 0.05 to 1; a third to begin with. Shorter favours the higher registers.",
            ),
        ],
        outputs: &[("audio", "The wave the breath sends into the tube: connect it to a tube's audio input.")],
        settings: &[
            (
                "kind",
                "What blows. A reed, as a clarinet's, gives the odd harmonics with a closed tube. A jet, as a flute's, air across an edge, gives every harmonic with an open tube.",
            ),
            (
                "lowest",
                "The lowest note the jet can play, in hertz. It sets how much memory is set aside, and changing it rebuilds the module.",
            ),
        ],
    },
    About {
        name: "bow",
        text: "It bows a string. Connect it to the string's audio input, and the string's output to the bow's string input. While the key is held the bow drags across the string, which sticks and tears loose over and over, and that is how a bowed note sustains. Too light or too slow and it whistles on a harmonic; too fast, it slips and falls silent. It bows at the string's end, so leave the string's strike and pickup points at 0. It can also bow a resonator, or anything else that rings.",
        inputs: &[
            (
                "velocity",
                "How fast the bow moves. About 0.5 sings from the low notes to the middle; the highest notes want more. Too slow whistles on a harmonic, and too fast slips and falls silent.",
            ),
            (
                "force",
                "How hard the bow presses, from 0 to 1. Light is thin and whistling, heavy is rough and scratchy, and about 0.5 is the note.",
            ),
            ("string", "The string under the bow: connect the string's output here."),
        ],
        outputs: &[("audio", "What the bow adds to the string: connect it to the string's audio input.")],
        settings: &[],
    },
    About {
        name: "pickup",
        text: "An electric piano's pickup: what a magnet and coil make of a tine swinging past them. A sound that swings a little way comes through nearly as it is; one that swings far, or a pickup brought near, barks with harmonics; a sound swinging right across the middle comes out an octave up, like a bell. Use it after a resonator's tine for electric pianos, or on any sound as a distortion that answers to how loud the sound is.",
        inputs: &[
            ("audio", "The sound that swings past the pickup: a tine, or anything else."),
            (
                "distance",
                "How far the pickup is from the sound, where 1 is as far as a full-scale sound swings. Nearer is more harmonics. A struck resonator swings about a quarter, so 0.25 is a moderate bark and 0.1 a fierce one. A quiet sound stays about as loud whatever the distance.",
            ),
            (
                "offset",
                "How far to one side of the pickup the sound rests, measured as the distance is. At 0 it swings across the middle and comes out an octave up, like a bell. Further off, the note itself comes through, and at a little over half the distance a quiet sound comes out as loud as it went in.",
            ),
        ],
        outputs: &[("audio", "The sound as the pickup hears it.")],
        settings: &[(
            "oversampling",
            "How many times over the sample rate the pickup runs, to keep its harmonics from aliasing. More is cleaner and costs more. Four times is the default.",
        )],
    },
    About {
        name: "convolver",
        text: "It is a convolution reverb: it plays the sound through an impulse response, a recording of how a room, a speaker cabinet, a spring, or anything else answers a single click. A recording of a hall puts the sound in that hall, and any short sound as the response makes strange resonances and smears. It adds no latency; a response of a second or two is light on processing, and the longest, 30 seconds, is heavy. Surge XT's convolution can also stretch, trim, reverse and tilt its response.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            ("gain", "How much the convolved sound is turned up or down, in dB, before it is mixed."),
            (
                "mix",
                "How much of the convolved sound is heard, from 0 for only the original to 1 for only the convolved. Around 0.3 for a reverb.",
            ),
        ],
        outputs: &[("audio", "The sound through the impulse response.")],
        settings: &[
            (
                "sample",
                "The impulse response, a WAV file. A mono file is heard on both sides; a stereo one, each side its own. It is cut at 30 seconds.",
            ),
            (
                "normalize",
                "On, the impulse response is brought to a standard loudness, so the sound comes out about as loud as it went in whatever the file's level. Off, it is as loud as the file.",
            ),
            (
                "embedded",
                "On, the impulse response is saved inside the patch, so the patch carries it wherever it goes.",
            ),
        ],
    },
    About {
        name: "autotune",
        text: "Corrects the pitch of a voice or a single instrument, moving each note towards the nearest note of a scale, or towards a target pitch you give it. It is made for one voice at a time: a chord has no single pitch to correct.\n\nThe retune speed sets the character. At 0 the pitch snaps to each note at once, the hard, stepped sound of pop vocals. Between 20 and 100 ms the correction arrives more gently, so slides and vibrato survive and it sounds natural. Amount sets how far towards the target it goes.\n\nWith the target set to input, the target input says the pitch in semitones from the A at 440 Hz, as the note module's pitch gives it. Connect a note module's pitch to it, and the keys you hold decide which note you sing.\n\nIt moves the pitch by cutting the voice into grains, one per cycle of its pitch, and laying them closer together or further apart. So the voice keeps its own formants, and moving it up does not make it sound like a chipmunk. Breath and consonants, which have no pitch, pass through unchanged. The clarity input sets how pitched a sound must be to be corrected.\n\nTranspose moves the corrected voice by semitones, for a harmony line or an octave effect.\n\nIt delays the sound by 2 divided by the lowest frequency, about 29 ms at the default of 70 Hz, and tells the host so playback stays in time. Set the lowest just below the bottom of the voice to keep the delay short.",
        inputs: &[
            ("audio", "The voice to correct."),
            ("target", "With the target set to input, the pitch to correct to, in semitones from the A at 440 Hz."),
            ("amount", "How far towards the target the pitch is moved, from 0 to 1."),
            ("retune speed", "How long the correction takes to arrive, in seconds. 0 snaps at once."),
            ("transpose", "Semitones added after the correction."),
            (
                "clarity",
                "How pitched the sound must be to be corrected, from 0 to 1. Lower it if a breathy voice is left uncorrected; raise it if noise is being moved.",
            ),
            ("mix", "How much of the corrected voice against the voice as it came, from 0 to 1, both delayed alike."),
        ],
        outputs: &[
            ("audio", "The corrected voice."),
            ("pitch", "The pitch it hears, in semitones from the A at 440 Hz."),
            ("shift", "How far it is moving the pitch right now, in semitones, transposition included."),
        ],
        settings: &[
            ("target", "Scale corrects to the nearest note of the key and scale. Input corrects to the target input."),
            ("key", "The key the scale starts from."),
            (
                "scale",
                "Which notes it corrects to: chromatic (every semitone), major, natural minor, harmonic minor, major pentatonic, or minor pentatonic. The note it is on is kept until the voice is more than 0.6 of a semitone from it.",
            ),
            (
                "lowest",
                "The lowest pitch it listens for, in Hz. The delay is 2 divided by this, so set it just below the bottom of the voice.",
            ),
            ("highest", "The highest pitch it listens for, in Hz."),
        ],
    },
    About {
        name: "spectral match",
        text: "Brings a sound towards the tone of a reference sound, frame by frame. Connect the sound to change to audio, and the sound whose tone you want to the reference. Where the reference is louder at a frequency, the sound is turned up there; where it is quieter, the sound is turned down. The sound keeps its own phases, so it stays itself and only its tone changes.\n\nIt has two modes. Bins compares the two spectra directly, each smoothed over the width in octaves. A narrow width copies the reference's every peak onto the sound, close to a vocoder; a wide one copies only its broad tone. Cepstral compares the two spectral envelopes, the smooth outline of formants and tone colour without the individual harmonics. The sound keeps its own harmonics and pitch and takes on the reference's formants. Detail sets how fine that outline is: low values give a broad tilt, higher values follow individual formants.\n\nMatching can only reshape what the sound already has. If the sound has nothing at 8 kHz, it cannot gain the reference's sibilance there. The three noise bands add band-passed noise into the sound before matching, which gives the match something to shape. The match then lets the noise through only where and when the reference has energy there. Each band starts at -150 dB, which is silent.\n\nWith follow on, the result's level also follows the reference's level, quickly, using the attack, hold, and release. The spectral matching works in frames of about 40 ms and smooths over time, so follow adds back the fast level detail of the reference.\n\nWith nothing at the reference, the sound is turned down by the cut. The sound comes out 2047 samples late at 44.1 or 48 kHz, about 43 ms, which the host is told about.",
        inputs: &[
            ("audio", "The sound to change."),
            ("reference", "The sound whose tone it is brought towards."),
            ("amount", "How far the sound is brought towards the reference, from 0, not at all, to 1, all the way."),
            (
                "smoothing",
                "How long the levels take to follow changes, in seconds. Short values follow every syllable; long ones match the average tone.",
            ),
            ("width", "In bins mode, how wide a band each frequency is compared over, in octaves."),
            (
                "detail",
                "In cepstral mode, how fine the spectral outline is: how many cepstral coefficients are kept. 10 to 20 gives the broad tone; 30 to 60 follows formants.",
            ),
            ("boost", "The most any frequency is turned up, in dB."),
            ("cut", "The most any frequency is turned down, in dB."),
            (
                "freeze",
                "While this gate is open, the reference's spectrum is held as it was, so the sound keeps being matched to that moment.",
            ),
            (
                "mix",
                "How much of the matched sound against the sound as it came, from 0 to 1. The dry sound is delayed by the same amount, so they stay in time.",
            ),
            ("attack", "With follow on, how quickly the level rises to follow the reference, in seconds."),
            ("hold", "With follow on, how long a peak is held before the level falls, in seconds."),
            ("release", "With follow on, how quickly the level falls to follow the reference, in seconds."),
            ("noise # frequency", "The centre of noise band #, in Hz."),
            ("noise # width", "How wide noise band # is, in octaves."),
            ("noise # gain", "How loud noise band # is, in dB. At -150 dB it is silent."),
        ],
        outputs: &[("audio", "The sound, matched.")],
        settings: &[
            (
                "mode",
                "Bins compares the spectra bin by bin, smoothed over the width. Cepstral compares their spectral envelopes, so the sound keeps its own harmonics.",
            ),
            (
                "follow",
                "Off by default. When on, the result's level follows the reference's level, with the attack, hold, and release.",
            ),
        ],
    },
    About {
        name: "spectral compressor",
        text: "A compressor on every frequency at once: the sound is split into thousands of narrow bands, and each is compressed on its own, turned down where it is loud and up where it is quiet. Pushed hard, it evens any sound toward pink noise: it tames resonances, brings up quiet harmonics, and turns anything into a roaring wash. With a sidechain, it can give the sound another sound's tone colour, or duck it only at the frequencies where the sidechain is loud. It adds latency, which the host is told about. Based on Robbert van der Helm's Spectral Compressor.\n\nIt is also a spectral gate, with no module of its own needed: an upward ratio of 1, a downward ratio of 500, the knees, attack, release and slope at 0, and a mix of -1 cut every frequency under the threshold to nothing. The window changes the sound most: 2048 and above is clean, under 512 gritty. Set just under a sound's quiet partials, it gives the lo-fi sparkle of modern keys.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("sidechain", "The sound whose spectrum sets the thresholds or the levels."),
            ("threshold", "The threshold at the centre frequency, in dB. 0 dB is white noise at full scale."),
            (
                "centre",
                "The frequency, in hertz, where the threshold curve is at its threshold; the slope and curve turn around it.",
            ),
            (
                "slope",
                "How much the threshold falls, or rises, for every octave above the centre, in dB. At -3, the default, it follows pink noise. With a sidechain, 0 brings the sound to the sidechain's own spectrum.",
            ),
            (
                "curve",
                "A bend in the threshold curve, in dB per octave squared. Above 0 the thresholds rise away from the centre; below 0 they fall, so only frequencies near the centre are left alone.",
            ),
            (
                "attack",
                "How fast each band reacts as it gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there. Short is crisp and smeary; long evens out the spectrum over a passage.",
            ),
            ("release", "How fast each band reacts as it gets quieter, in seconds, a time constant like the attack."),
            ("output gain", "How much the compressed sound is turned up or down, in dB, before it is mixed."),
            (
                "mix",
                "How much of the compressed sound is heard, from 0 for only the original to 1 for only the compressed. Below 0 the compressed sound is taken away from the original instead, leaving only what the compression changed: in sidechain compress mode, at -1, a vocoder of thousands of bands.",
            ),
            (
                "link",
                "How much each side of the sidechain hears of the other, from 0 for its own alone to 1 for the two alike.",
            ),
            ("upward from", "The frequency, in hertz, below which nothing is brought up, so low rumble stays down."),
            ("downward threshold", "Where downward compression begins, in dB from the threshold curve."),
            (
                "downward ratio",
                "How hard loud bands are turned down: 1 dB out for every so many in above the threshold. 1 does nothing.",
            ),
            (
                "downward rolloff",
                "How much gentler the downward ratio gets toward the highest frequencies, from 0 for the same everywhere to 1 for none at the top. Gentler highs are less harsh.",
            ),
            ("downward knee", "How gradually downward compression begins, in dB either side of the threshold."),
            ("upward threshold", "Where upward compression begins, in dB from the threshold curve."),
            (
                "upward ratio",
                "How hard quiet bands are brought up: 1 dB short for every so many below the threshold. 1 does nothing.",
            ),
            (
                "upward rolloff",
                "How much gentler the upward ratio gets toward the highest frequencies, from 0 for the same everywhere to 1 for none at the top. It begins at 0.75, so hiss is not brought up much.",
            ),
            ("upward knee", "How gradually upward compression begins, in dB either side of the threshold."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[
            (
                "window",
                "How many samples each analysis takes, from 64 to 32768. Longer sees finer frequencies but blurs time and adds latency: 2048, the default, is about 45 milliseconds at 48 kHz.",
            ),
            ("overlap", "How many times the windows overlap, from 4 to 32. More is smoother and costs more."),
            (
                "mode",
                "What sets the thresholds. Curve: the threshold curve alone. Sidechain match: the sidechain's spectrum, bringing the sound toward the sidechain's tone colour. Sidechain compress: each band is compressed by the sidechain's level instead of its own, ducking the sound where the sidechain is loud and lifting it where the sidechain has holes.",
            ),
        ],
    },
    About {
        name: "buffer glitch",
        text: "It catches one cycle of the incoming sound at the note's pitch when a note begins, and repeats it for as long as the note is held. Lightly used on a beat or a loop, it is an in-tune glitch, a CD skipping on the note; played as an instrument, its wave is whatever was sounding when the key went down. With the feedback below 1 and the tone turned down, each repeat fades and darkens, like a plucked string struck by the sound it caught. Low notes catch long stretches, so a note a few hertz up repeats a rhythmic fragment.\n\nIt plays per voice, and its own envelope is an output too, to duck the dry sound while a note glitches. Based on Robbert van der Helm's Buffr Glitch.",
        inputs: &[
            ("audio", "The sound to catch, usually from outside the voices: a loop, a beat, or another instrument."),
            ("pitch", "The pitch the catch repeats at, in semitones from the note played."),
            (
                "crossfade",
                "How long, in seconds, the start of the loop is blended with the incoming sound the second time round, so that it does not click.",
            ),
            (
                "attack",
                "How fast the loop fades in when the key goes down, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How fast the loop fades out when the key comes up, in seconds, a time constant like the attack.",
            ),
            (
                "feedback",
                "How much of the loop is kept each time round, from -1 to 1. 1, the default, repeats it unchanged forever; lower, it fades like a plucked string; negative, it sounds an octave down with only the odd harmonics.",
            ),
            (
                "tone",
                "A low pass in the loop, in hertz, so each repeat is darker than the last. At 20000 or above, the default, the loop is left as it is.",
            ),
            (
                "input",
                "How much of the incoming sound is added to the loop each time round after the first, so the string keeps ringing with it. 0, the default, is the catch alone.",
            ),
        ],
        outputs: &[
            ("audio", "The loop, through its envelope."),
            ("envelope", "The loop's envelope, from 0 to 1: use it to duck the original sound while the loop plays."),
        ],
        settings: &[
            (
                "tuning",
                "Whole samples, as the original plugin does, rounds the loop to a whole number of samples, so high notes are slightly flat and step as the pitch moves. Exact plays every pitch in tune.",
            ),
            (
                "lowest",
                "The lowest pitch the loop can repeat at, in hertz. 2, the default, catches up to half a second. Lower takes more memory.",
            ),
        ],
    },
    About {
        name: "granular",
        text: "It plays a sample as a cloud of short overlapping grains, each a fragment faded in and out. A playhead moves through the sample and the grains are taken from around it, so the recording can be slowed, frozen, or scrubbed without changing its pitch, and played at any pitch without changing its speed.\n\nThe cloud mode scatters grains at random for textures, pads, and shimmering clouds. The pitch synchronous mode (PSOLA) plays a voice at any note with its formants where they were, so a vocal stays a person rather than a chipmunk high up; the formant input moves them on their own. It looks for the recording's pitch between 50 and 1500 Hz, so a sound below 50 Hz plays as unpitched grains in that mode.\n\nIt does not hold a note by itself: put an envelope on it.",
        inputs: &[
            (
                "pitch",
                "The pitch, in semitones. In the cloud, the speed each grain plays at, as a sampler's pitch; pitch synchronous, the note played.",
            ),
            ("position", "Where in the sample the playhead starts, in seconds."),
            (
                "start point",
                "Where in the sample the playhead's stretch begins, in seconds; it wraps round to here from the end point.",
            ),
            (
                "end point",
                "Where in the sample the playhead's stretch ends, in seconds, so silence at the end of a file can be left out. A new sample sets it to the sample's end.",
            ),
            (
                "scan",
                "How fast the playhead moves through the sample: 1, the default, as recorded; 0 freezes on one moment; negative goes backwards.",
            ),
            ("formant", "Moves the formants, in semitones, without moving the pitch. 0 keeps them as recorded."),
            (
                "periods",
                "How long each grain is, in cycles of the recording. 2, the default, keeps the formants as they were. Longer, the recording's own pitch rings through beside the note's, metallic and chordal; shorter, the formants blur toward a bright, even pulse.",
            ),
            (
                "density",
                "How many grains begin each second. The density times the length is how many sound at once, up to the grain limit; keep it under the limit, or grains are dropped, which at an even regularity adds a pitch of its own.",
            ),
            (
                "length",
                "How long each grain lasts, in seconds. The cloud keeps the sound's own level however many grains overlap.",
            ),
            (
                "regularity",
                "From 0, the default, grains begin at random, like raindrops; at 1 they begin evenly, which at an audible density makes a pitch of its own.",
            ),
            (
                "taper",
                "How each grain fades in and out, from 0, a hard box that clicks, to 1, the default, a smooth rise and fall over its whole length. Between, the grain is flat in its middle.",
            ),
            (
                "position spread",
                "Each grain begins up to this many seconds later in the sample than the position, at random. 0 takes every grain from one place.",
            ),
            (
                "pitch spread",
                "Each grain's pitch is moved up to this many semitones either way, at random, to any pitch or, quantized, to the pitches the pitch quantize allows.",
            ),
            (
                "pan spread",
                "How far each grain is panned at random, from 0, the centre, to 1, anywhere from one side to the other.",
            ),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards."),
            ("trigger", RESTART),
        ],
        outputs: &[("audio", "The grains.")],
        settings: &[
            ("sample", "The recording the grains are taken from. Enter chooses one."),
            (
                "mode",
                "Cloud begins grains at the density, scattered as the spreads say. Pitch synchronous begins one each cycle of the note, keeping the recording's formants; there the pitch spread moves each cycle on its own, a rough or broken buzz rather than a chord.",
            ),
            (
                "grain limit",
                "The most grains that sound at once: 64, the default, 128, or 256. A grain begun while this many sound is not played. Twice the limit can be twice the processing.",
            ),
            ("root key", "The key at which the sample sounds as it was recorded."),
            ("key tracking", "How far the pitch follows the keyboard, from 0 to 1."),
            (
                "retrigger",
                "Every note starts the playhead from the position again. First note starts it only when no other key is held, so a legato line carries on through the recording. Every trigger starts it each time its trigger input opens and never for a note, so it is silent until then.",
            ),
            ("embedded", "On, a saved patch carries the recording itself, not only where it was found."),
            ("pitch quantize", QUANTIZE),
            ("octave # root", SEMITONE),
            ("octave # minor second", SEMITONE),
            ("octave # major second", SEMITONE),
            ("octave # minor third", SEMITONE),
            ("octave # major third", SEMITONE),
            ("octave # fourth", SEMITONE),
            ("octave # tritone", SEMITONE),
            ("octave # fifth", SEMITONE),
            ("octave # minor sixth", SEMITONE),
            ("octave # major sixth", SEMITONE),
            ("octave # minor seventh", SEMITONE),
            ("octave # major seventh", SEMITONE),
        ],
    },
    About {
        name: "granulator",
        text: "It keeps the last few seconds of the sound going through it and plays them back as a cloud of short overlapping grains, each a fragment faded in and out: a granular effect. The grains can be pitched, reversed, and spread in time, pitch, and stereo at random, and a few long grains make stuttering rhythms. Freeze stops it taking in more, so the grains play on over what it held: a pad from a single moment. For a recording rather than a live sound, the granular oscillator plays a sample the same way.",
        inputs: &[
            ("audio", "The sound to be granulated."),
            (
                "position",
                "How far back, in seconds, each grain begins. A long or high-pitched grain begins a little further back, so it can be read whole.",
            ),
            ("pitch", "Moves every grain's pitch, in semitones."),
            ("freeze", "A gate: while it is open, nothing more is taken in, and the grains play what was held."),
            ("mix", "How much of the grains against the sound, from 0, the sound alone, to 1, the grains alone."),
            (
                "density",
                "How many grains begin each second. The density times the length is how many sound at once, up to the grain limit; keep it under the limit, or grains are dropped, which at an even regularity adds a pitch of its own.",
            ),
            (
                "length",
                "How long each grain lasts, in seconds. The cloud keeps the sound's own level however many grains overlap.",
            ),
            (
                "regularity",
                "From 0, the default, grains begin at random, like raindrops; at 1 they begin evenly, which at an audible density makes a pitch of its own.",
            ),
            (
                "taper",
                "How each grain fades in and out, from 0, a hard box that clicks, to 1, the default, a smooth rise and fall over its whole length. Between, the grain is flat in its middle.",
            ),
            (
                "position spread",
                "Each grain begins up to this many seconds further back than the position, at random. 0 takes every grain from one place.",
            ),
            (
                "pitch spread",
                "Each grain's pitch is moved up to this many semitones either way, at random, to any pitch or, quantized, to the pitches the pitch quantize allows.",
            ),
            (
                "pan spread",
                "How far each grain is panned at random, from 0, the centre, to 1, anywhere from one side to the other.",
            ),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards."),
        ],
        outputs: &[("audio", "The sound mixed with the grains.")],
        settings: &[
            ("memory", "How many seconds of sound it keeps, from 1 to 30. More takes more memory."),
            (
                "grain limit",
                "The most grains that sound at once: 64, the default, 128, or 256. A grain begun while this many sound is not played. Twice the limit can be twice the processing.",
            ),
            ("pitch quantize", QUANTIZE),
            ("octave # root", SEMITONE),
            ("octave # minor second", SEMITONE),
            ("octave # major second", SEMITONE),
            ("octave # minor third", SEMITONE),
            ("octave # major third", SEMITONE),
            ("octave # fourth", SEMITONE),
            ("octave # tritone", SEMITONE),
            ("octave # fifth", SEMITONE),
            ("octave # minor sixth", SEMITONE),
            ("octave # major sixth", SEMITONE),
            ("octave # minor seventh", SEMITONE),
            ("octave # major seventh", SEMITONE),
        ],
    },
    About {
        name: "multiband compressor",
        text: "It is a multiband compressor: it splits the sound into bands and, in each, both squashes the loud parts and lifts the quiet ones. Each band is evened out on its own, so the result is dense, bright, and very even, and a note out of silence comes through with a short, bright edge; heavily used, it is the hyper-compressed sound of modern bass music. It starts with three bands set as OTT is, and can have up to 1024. It also keeps a wavetable's spectrum from drifting when it is resampled over and over. Based on Xfer's OTT.\n\nIt has no sidechain; the compressor has one. For Serum's own three-band compressor, as Serum's presets use it, there is the three-band compressor in the serum branch.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            (
                "input gain",
                "How much the sound is turned up before it is compressed, in dB. Turning it up pushes more of the sound over the thresholds.",
            ),
            ("output gain", "How much the whole is turned up after the bands are added back together, in dB."),
            ("depth", "How much of the compression is heard, from 0 for none to 1 for all of it."),
            ("time", "Multiplies every band's attack and release: 0.5 is twice as fast, 2 half as fast."),
            ("downward", "How much of the downward compression is used, from 0 for none to 1 for all of it."),
            ("upward", "How much of the upward compression is used, from 0 for none to 1 for all of it."),
            (
                "upward limit",
                "The most any band is brought up, in dB, so silence and noise are not raised without end.",
            ),
            ("knee", "How gradually compression begins around each threshold, in dB. At 0 it starts abruptly."),
            ("band # from", "The frequency where this band begins and the one below it ends, in hertz."),
            ("band # threshold", "The level, in dB, above which this band is turned down."),
            (
                "band # ratio",
                "How strongly this band is turned down above its threshold. At 4, a band 4 dB over comes out 1 dB over; at 20 and beyond it is all but held at the threshold. 1 does nothing.",
            ),
            ("band # upward threshold", "The level, in dB, below which this band is brought up."),
            (
                "band # upward ratio",
                "How strongly this band is brought up below its upward threshold. At 4, a band 4 dB under comes out 1 dB under. 1 does nothing.",
            ),
            (
                "band # attack",
                "How quickly this band reacts as it gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            (
                "band # release",
                "How quickly this band reacts as it gets quieter, in seconds, a time constant like the attack.",
            ),
            ("band # gain", "How much this band is turned up after it is compressed, in dB."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[
            (
                "bands",
                "How many bands, from 2 to 1024; 3 to begin with. A new band begins two octaves above the one below and is set as that one is. It cannot be lowered while a band that would be lost is connected.",
            ),
            (
                "sum",
                "How the bands are split, as in the band splitter. Exact bands slope gently and add back up to the original precisely. Linkwitz-Riley, the default, slope steeply and add up with the phase turned a little. Linear phase is steep and precise, but adds latency.",
            ),
            (
                "latency",
                "How late the linear-phase bands are, in seconds, from 0.001 to 0.1. Longer makes the crossovers sharper, as in the band splitter.",
            ),
        ],
    },
    About {
        name: "band splitter",
        text: "It is a band splitter, or crossover: it divides a sound into two or more bands by frequency, each with its own output, so the lows, mids and highs can be treated differently, such as distorting only the mids or widening only the highs, then added back together.\n\nIt comes in three kinds, because no filter without latency can be both steep and exact. Exact gives gentle bands that add back to the sound perfectly. Linkwitz-Riley gives steep 24 dB bands that add back to the same level, with the phase turned. Linear phase is steep and adds back exactly, but arrives late, and the patch is delayed to match.\n\nA long linear-phase split is expensive for every voice; it belongs after the voices are mixed, where it costs as one.",
        inputs: &[
            ("audio", "The sound to be split."),
            ("band # up to", "The frequency where this band ends and the next begins, in hertz."),
        ],
        outputs: &[(
            "band #",
            "One band of the sound, counted from the lowest. The last band reaches to the top of hearing.",
        )],
        settings: &[
            (
                "bands",
                "How many bands, from 2 to 1024. It cannot be lowered while a band that would be lost is connected.",
            ),
            (
                "sum",
                "How the bands are split. Exact slopes gently, 6 dB an octave, and adds back up to precisely the original. Linkwitz-Riley slopes steeply, 24 dB an octave, and adds up with the phase turned a little. Linear phase is steep and adds back up precisely, but late by the latency, which the host is told about.",
            ),
            (
                "latency",
                "How late the linear-phase bands are, in seconds, from 0.001 to 0.1; 0.02 to begin with. It also sets how sharp they are: at 0.02 each crossover changes over about 140 Hz, so a low crossover needs a longer latency. Longer costs more.",
            ),
        ],
    },
    About {
        name: "disperser",
        text: "It runs the sound through a chain of allpass filters, which leave the level of every frequency alone and change only when each one arrives. Frequencies near the chosen one are delayed the most, so a sharp attack is drawn out into a chirp: a laser zap or a springy smear. Mixed with the dry sound, it carves still notches like a phaser. Alone, it changes a sound's character without changing its tone.",
        inputs: &[
            ("audio", PROCESSED),
            ("frequency", "The frequency delayed the most, in hertz."),
            (
                "Q",
                "How narrow each stage is, from 0.1 to 25. Higher delays a narrower band by more and rings like a spring; lower spreads a smaller delay over more of the sound.",
            ),
            (
                "mix",
                "How much of the dispersed sound is heard, from 0 for only the original to 1 for only the dispersed. In between, the two partly cancel, carving notches like a still phaser.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[(
            "stages",
            "How many allpass filters are in the chain, from 1 to 1024; 8 to begin with. More draw the chirp out longer, and each costs a little more.",
        )],
    },
    About {
        name: "basic waves",
        text: "It generates smooth sine, square, saw and triangle waves: a reliable high-quality digital algorithm (with built-in antialiasing) and a certified CalmSynth classic. It used to be called the VA, or virtual analogue, oscillator.\n\nA saw or square jumps from one level to another in no time at all, and a jump that sharp holds harmonics far above anything the sample rate can carry. Drawn naively, those harmonics fold back down as inharmonic whistles that move the wrong way when you bend the pitch: that is aliasing. This oscillator uses polyBLEP, which rounds off each jump by nudging the one sample on either side of it toward the middle, just enough to take out most of what would fold back, at almost no cost. The triangle's sharp corners get the same treatment from its gentler cousin, polyBLAMP, and the correction still holds when the phase is modulated. The sine has no edges and needs none.\n\nIt is a good choice of source for a hyper-precise LFO: its phase is kept in 64 bits, so even a very slow one stays exactly in time. Inserted on its own as an LFO, its edge smoothing is off, because a modulator wants its exact shape at every sample; smoothed, a saw's sample nearest its jump sits somewhere in the middle, which a sample and hold or a comparator would notice. It also sounds good itself, nice and modern, and will never let you down.",
        inputs: &[("pitch", PITCH), ("phase", PHASE), ("frequency", FREQUENCY), ("trigger", RESTART)],
        outputs: &[("audio", "The oscillator's sound, from -1 to 1, in stereo.")],
        settings: &[
            (
                "shape",
                "Which wave it plays. Sine is pure, with no harmonics. Triangle is soft and flute-like. Saw is bright and buzzing, with every harmonic. Square is hollow, with only the odd harmonics.",
            ),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
            (
                "edge smoothing",
                "Smooth rounds off the jumps and corners so high notes do not alias: right for a sound. None draws the shape exactly: right for an LFO, as smoothing leaves a brief in-between value at each jump that a sample and hold or a comparator would catch as a click. Inserted free, an oscillator has none; inserted as a sound, smooth.",
            ),
        ],
    },
    About {
        name: "sampler",
        text: "It plays a recording once or in a loop, following the keyboard from its root key, trimmed to its start and end points. A loop can crossfade into itself so its seam does not click, and the recording is read at any pitch with nothing folding back, however far up it is played. It has the wavetable oscillator's unison too, up to 16 detuned copies.\n\nThe points are inputs, so they can move while a note plays: sweep the loop through the recording, or give each note its own start. It plays one sample across the keyboard; there is no multisampling yet.\n\nIt does not hold a note by itself: put an envelope after it, and to let a one-shot play out after the key is released, add its remaining output to the envelope's release.",
        inputs: &[
            (
                "pitch",
                "The pitch, in semitones. With key tracking at 1, each key plays a semitone higher, and the root key plays the recording as it was made.",
            ),
            (
                "start point",
                "Where a note starts, in seconds into the file. It is read when the note begins, so velocity or a random source here gives each note its own start.",
            ),
            (
                "end point",
                "Where a one-shot stops, in seconds into the file. Moving it earlier while the recording plays cuts the note short.",
            ),
            ("loop start", "Where the loop goes back to, in seconds into the file."),
            (
                "loop end",
                "Where the loop goes back from, in seconds into the file. Moving both loop points together sweeps the loop through the recording; a loop a few milliseconds long plays like a single-cycle wave.",
            ),
            (
                "crossfade",
                "How many seconds before the loop end it starts fading into what comes before the loop start, so the seam is smooth. It is held to the loop's length and to the recording before the loop start.",
            ),
            ("detune", "How far the outermost unison copies are from the note, in semitones, one flat and one sharp."),
            (
                "blend",
                "How loud the middle copies are against the rest, from 0, the middle alone, to 1, the rest alone.",
            ),
            (
                "spread",
                "How wide the copies are, from 0, both channels the same, to 1, as wide as the spread mode places them.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            ("audio", "The sample, in stereo. A mono recording plays the same in both channels."),
            (
                "remaining",
                "How many seconds of the recording are left at the speed it is playing. Nothing while it loops or is silent. Added to a timed release, it lets the voice end just as the recording does.",
            ),
        ],
        settings: &[
            (
                "sample",
                "The recording. Press Enter to choose a file. If the recording cannot be found, the sampler is silent and says it is missing.",
            ),
            (
                "mode",
                "One-shot plays from the start point to the end point and stops. Loop plays to the loop end, then goes back to the loop start for as long as the note sounds.",
            ),
            (
                "root key",
                "The key at which the recording plays as it was made, with middle C as C 4. Type it as C 4, C sharp 4, C#4, Db4, or a MIDI number. Taken from the file when the file says.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keyboard, from 0 to 1. At 0, every key plays the recording as it was made.",
            ),
            (
                "retrigger",
                "When a note starts the recording again. Every note starts it for each note. First note starts it only after silence, so legato notes carry on. Every trigger starts it each time its trigger input opens and never for a note, so it is silent until then; a one-shot so started keeps its voice sounding until it ends, so a key's release noise started as the envelope finishes is heard whole.",
            ),
            (
                "unison",
                "How many copies of the recording play at once, from 1 to 16, detuned and spread across the channels. Each copy costs as much as the sampler alone.",
            ),
            (
                "detune curve",
                "How the copies between are spaced toward the outermost: 0 evenly, and more bunches them toward the middle.",
            ),
            ("spread mode", SPREAD_MODE),
            (
                "random start",
                "Up to how many seconds after the start point each copy starts, at random, so unison copies do not start in step and even one copy differs a little each note. 0 starts every copy at the start point.",
            ),
            (
                "embedded",
                "On, a saved patch carries the recording itself, so it plays wherever the patch goes. Off, the patch keeps only where the file is.",
            ),
        ],
    },
    About {
        name: "wavetable",
        text: "It plays a table of single-cycle waves, 2048 samples each, and moves smoothly from one to the next as its frame input moves: the morphing timbre of Serum and Vital. It is built on Vital's wavetable oscillator, with Vital's phase and spectral warps and Serum's phase warps beside them, and up to 16 detuned copies in unison, under Vital's or Serum's laws for their levels, pitches and spread, for supersaws.\n\nPlayed plainly it does not alias: every wave is built with nothing above what the sample rate can carry, even for the sharpest unison copy. Warps, phase modulation, copy FM and sync add sidebands that can pass what the sample rate can carry, and then they fold back as rough tones that belong to no note. The oversampling setting takes them out: it runs the oscillator at 2, 4 or 8 times the sample rate, as Vital runs at twice.\n\nIt has a sync input and a phase output for hard sync, and gives out its copies for another wavetable oscillator's copy FM. It loads Serum's and Surge's tables, and a new one plays a single sine, waiting to be drawn on in the wavetable editor (Alt+E). Inserted on its own, it is an LFO.",
        inputs: &[
            ("pitch", PITCH),
            ("phase", PHASE),
            (
                "frame",
                "Which wave of the table plays, from 0 for the first to 1 for the last. Between two waves it plays a mixture, made as the interpolation says. Sweeping it with an envelope or an LFO is the classic wavetable sound.",
            ),
            (
                "detune",
                "How far the outermost unison copies are from the note, in semitones. A fifth of a semitone is a gentle chorus; a whole semitone is a thick supersaw.",
            ),
            (
                "blend",
                "The balance between the middle of the unison and its outer copies, from 0, the middle alone, to 1, the outer copies alone.",
            ),
            (
                "spread",
                "How wide the unison is, from 0, both channels the same, to 1, as wide as the spread mode places the copies.",
            ),
            ("warp", "How strongly the phase warp bends the wave, from 0 to 1."),
            (
                "warp phase",
                "Moves where in the cycle the phase warp is centred, in cycles. Swept slowly, a warped wave shifts and turns.",
            ),
            ("spectral warp", "How strongly the spectral warp reshapes the harmonics, from 0 to 1."),
            ("frequency", FREQUENCY),
            (
                "sweep",
                "How the harmonics change over between two frames, from -1 to 1. Above 0 the low harmonics go first, like a filter opening from one wave into the next; below 0 the high ones go first. 0 is a plain crossfade.",
            ),
            (
                "sync",
                "Connect another oscillator's phase output here for hard sync: each time it rises through 0, this oscillator restarts or turns round, as the sync setting says. It stays clean at high pitches. A wave that crosses 0 several times a cycle syncs it several times.",
            ),
            (
                "sync window",
                "How near the end of its own cycle the oscillator must be for the sync to restart it, from 0 for never to 1 for always. In between, a gentler sync that pulls it into step without restarting it every time.",
            ),
            (
                "copy FM",
                "Connect another wavetable oscillator's copies output here, and nothing else: each unison copy is phase modulated by the other's matching copy, so detuned copies each carry clean sidebands of their own instead of a smear. With one copy each, it is plain FM. An oscillator's own copies may come back into it, a sample late.",
            ),
            (
                "copy FM depth",
                "How far the copy FM moves each copy's phase, in cycles: 0.25 to begin with; 1 is bright and metallic, and more is harsher still.",
            ),
            (
                "warp spread",
                "How far the unison copies' warp amounts are spread from the warp, from -1 to 1, 0 for none, as the spread law places them. It thickens the sound and sets the copies moving against each other.",
            ),
            (
                "frame spread",
                "How far the unison copies' frames are spread from the frame, from -1 to 1, 0 for none, so each copy plays a different place in the table, as the spread law places them.",
            ),
            (
                "remap point # start",
                "Where in the wave this point of the remap curve reads, from 0, the wave's start, to 1, its end. A straight line from 0 to 1 plays the wave as it is.",
            ),
            (
                "remap point # length",
                "How wide this point's segment of the remap curve is, as a share: all the widths but the last make one cycle, so two points of 1 and 3 put the second a quarter of the way through. 0 is a jump.",
            ),
            (
                "remap point # halfway",
                "For a curved segment, how far to the next point it has gone at half its width, from 0 to 1; 0.5 is straight.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            ("audio", "The oscillator's sound, from -1 to 1, in stereo."),
            (
                "phase",
                "Where the note is in its cycle, rising from -0.5 to 0.5 and passing 0 at the cycle's start, without the unison detune. Connect it to another oscillator's sync input to sync that one to this one.",
            ),
            (
                "copies",
                "Each unison copy's wave on its own, for another wavetable oscillator's copy FM input, the only input it joins.",
            ),
        ],
        settings: &[
            (
                "table",
                "The table of waves. A new oscillator has one frame, a sine. Press Enter to load another from a Serum or Surge file, or open the wavetable editor to write one. The table is saved inside the patch.",
            ),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
            (
                "unison",
                "How many copies of the wave play at once, from 1 to 16. More is thicker, and each costs a little more.",
            ),
            (
                "detune curve",
                "How the copies between the outermost are spaced. 0 is even; higher gathers them toward the middle, which keeps the centre of the note clear while the outer copies shimmer. Vital uses 1.5.",
            ),
            ("spread mode", SPREAD_MODE),
            (
                "blend law",
                "How the blend shares loudness between the copies. Even keeps the whole equally loud at every blend, as Vital does. Rising lets it grow louder as the blend brings in the outer copies, as Serum does; Serum imports use it.",
            ),
            (
                "detune law",
                "How the copies are spaced in pitch. By the detune curve is Vital's spacing; at a curve of 0 it is Serum's linear unison. The rest are Serum's unison modes, and ignore the detune curve. Super keeps the inner copies close and flings the outermost wide. Towards the middle gathers them near the note, Serum's exp. Towards the edges pushes them toward the outermost, Serum's inv. Scattered places them unevenly but always the same way, Serum's random. Serum imports keep their mode.",
            ),
            (
                "spread law",
                "How the warp spread and frame spread move the copies. By place, the default, moves the flat copies one way and the sharp the other, the outermost furthest and the middle not at all. Serum's keeps the flattest copy where it is and alternates the rest either side, each pair half as far as the last, as Serum's Uni Warp and Uni WTPos do. Serum imports use Serum's.",
            ),
            (
                "remap points",
                "How many points the remap curve has, from 2 to 256. The remap warps read the wave through this curve, drawn and edited as an MSEG's points are.",
            ),
            (
                "remap point # curve",
                "How this point's segment of the remap curve reaches the next point, as an MSEG's curves do.",
            ),
            ("remap point # steps", "How many treads this point's staircase has, as an MSEG's."),
            ("remap point # formula", "This point's segment of the remap curve as a formula of t, as an MSEG's."),
            (
                "random phase",
                "How much each copy's starting point in its cycle is scattered, from 0 to 1. At 0 every copy starts together, a hard, identical attack on every note; at 1 they start anywhere, more like an ensemble. It matters only when the wave restarts with a note.",
            ),
            (
                "random seed",
                "Where the random phases come from. By time, the default, they differ every note, every session, and every resample, as Serum's do. By note, each voice draws the same series every time the patch plays from the start, so a resample gets the same phases every time.",
            ),
            (
                "seed",
                "Which series the random phases are drawn from, a whole number from 0 to 1,000,000. Each seed gives its own phases, the same every time.",
            ),
            (
                "warp mode",
                "Which phase warp reshapes the wave. Sync imitates hard sync, replaying the start of the wave faster. Formant squeezes each cycle into its start, adding a vocal peak. Quantize turns the wave into steps. Bend pushes the wave toward one end of its cycle; squeeze pinches it toward the middle. Pulse width squeezes the wave into a pulse with silence after it. Half curves bends each half of the cycle, the wave rushing then dawdling. Midpoint moves the middle of the wave earlier or later. Mirror plays the wave forwards then backwards each cycle. Front pulse squeezes the whole wave into the start of the cycle and holds its first value after. Steps reads the wave in steps, fewer as the amount rises, down to two. Flip turns part of the wave upside down, growing from the start and then shrinking toward the end. Sync at start, sync tapered, and sync windowed replay the wave up to sixteen times a cycle, Serum's syncs; tapered and windowed fade each restart so it does not click. The four remaps read the wave through the remap curve, mixed with the wave by the amount; twice, three times, and four times repeat the curve that many times a cycle, the last mirrored.",
            ),
            (
                "spectral warp mode",
                "Which spectral warp reshapes the harmonics. Vocode keeps the formants fixed as the pitch moves. Formant scale moves the formants up or down. Harmonic stretch spreads the harmonics apart while keeping them in tune; inharmonic stretch spreads them into bell-like tones. Smear blurs the harmonics into one another. Random amplitudes gives each harmonic a level of its own. Low pass and high pass remove the harmonics above or below a point. Phase disperse turns the harmonics' phases, which changes the wave's shape but hardly its tone, though a distortion after it will notice. Skew reads the higher harmonics from further along the table.",
            ),
            (
                "quality",
                "How closely the harmonics kept follow the pitch. Exact follows it perfectly. Coarser steps rebuild the wave less often as the pitch moves, saving processing; eighth-octave steps, the default, lose nothing audible. Aliased keeps every harmonic, so high notes fold back into gritty, inharmonic tones like the earliest digital wavetable synthesizers.",
            ),
            (
                "interpolation",
                "How the wave between two frames is made. Crossfade mixes the two waves. Audio-rate crossfade mixes them afresh at every sample, so an LFO or another oscillator can move the frame at audio rates for growls and sidebands; it takes much more memory, and the spectral warp does nothing. Smoothed step plays only the nearer frame, gliding to the next over a few milliseconds, as the PPG did; instant step jumps at once, with a click if the waves differ. Spectral morphs each harmonic's level and phase, so nothing dips halfway, which keeps morphs between tables made from recordings full. Sweep changes the harmonics over one after another, as the sweep input says. Audio-rate step plays the nearest frame afresh at every sample, so each unison copy can play its own frame with the frame spread.",
            ),
            (
                "rebuild time",
                "How often the oscillator rebuilds its wave from its inputs, in milliseconds. 3, the default, follows envelopes and LFOs smoothly up to about 67 Hz. Moving the frame or the spectral warp faster than about 200 divided by this, in hertz, blurs the movement into a slower wobble; at 1 millisecond, a 200 Hz movement comes through cleanly. Shorter costs more.",
            ),
            (
                "sync",
                "What the sync input does. Off ignores it. Hard restarts the wave each time: the classic tearing sync sound as the pitch is swept. Reverse turns the wave round instead, a softer sync that hardly aliases. Window is hard sync that happens only near the end of the oscillator's own cycle, as the sync window says.",
            ),
            (
                "sync smoothing",
                "Smooth smooths each sync restart, cutting the aliasing it makes by 20 dB or more where it is heard most. None leaves every restart raw and gritty.",
            ),
            (
                "oversampling",
                "Runs the whole oscillator at 2, 4 or 8 times the sample rate and brings its sound back down through steep filters. Use it when a warp, a remap, phase modulation, copy FM or sync sounds rough or gritty at high notes: the extra sidebands they make then have room above what you hear, and are filtered out instead of folding back. Phase modulation and copy FM are usually clean at 2 times. A strong warp gains about 12 dB with each step, and sync gains most with its smoothing on. What comes into the phase and copy FM inputs is raised through the same filters, so it arrives a few samples late; a sync is still found between samples. A plain wave with none of these gains nothing. None by default, as it costs that many times the processing.",
            ),
        ],
    },
    About {
        name: "noise",
        text: "It makes noise in three colours, all equally loud. White noise is even at every frequency and sounds like hiss. Pink falls 3 dB an octave and sounds like rain or a waterfall. Brown falls 6 dB an octave and sounds like surf or distant thunder.\n\nEvery voice has its own noise, and with stereo on, each side its own too. It is also the usual thing to pluck a string or scrape a resonator with.",
        inputs: &[],
        outputs: &[("audio", "The noise, from -1 to 1, in stereo.")],
        settings: &[
            (
                "colour",
                "Which noise it plays. White is bright hiss, pink is softer and even to the ear, and brown is deep and rumbling.",
            ),
            (
                "stereo",
                "On, each channel plays its own noise, which sounds wide. Off, both channels play the same noise, in the middle.",
            ),
        ],
    },
    About {
        name: "sample and hold",
        text: "It takes a new value at a steady rate and holds it until the next: a random one, or one taken from its sound input. Slow and random, it gives the stepped, wandering modulation of classic analogue synthesizers, and a new one starts as exactly that, random steps at 2 Hz. Inserted into the path of a sound, it holds that sound at 8 kHz, bringing the sample rate down for a gritty, lo-fi effect.",
        inputs: &[
            (
                "pitch",
                "The rate at which it takes values, as a pitch in semitones from the note being played, so the rate follows the keyboard.",
            ),
            (
                "phase",
                "Moves it along its cycle, in cycles. It takes a new value each time its cycle passes the start, so moving the phase takes one early or late.",
            ),
            (
                "frequency",
                "How many values it takes each second, in hertz, when key tracking is 0. At 8000 in the path of a sound, it brings the sound down to a sample rate of 8 kHz.",
            ),
            ("audio", "The sound it takes its values from."),
            ("trigger", RESTART),
        ],
        outputs: &[("audio", "The value it holds, from -1 to 1. It can go to a parameter or be heard directly.")],
        settings: &[
            (
                "source",
                "Where its values come from. Random draws each value at random from -1 to 1. Input takes whatever its sound input is at that moment.",
            ),
            (
                "key tracking",
                "How far its rate follows the keyboard, from 0 to 1. At 1, a key an octave higher takes values twice as fast. At 0 the keyboard is ignored, and the frequency sets the rate.",
            ),
            (
                "retrigger",
                "When its cycle restarts. Every note takes a new value at once for each note. First note does so only for a note played after silence. Free running ignores notes. Every trigger takes a new value each time its trigger input opens, and never for a note.",
            ),
            ("stereo", "On, each channel draws its own random values. Off, both channels hold the same value."),
        ],
    },
    About {
        name: "MSEG",
        text: "A multi-segment envelope you draw as points, which works as an LFO, an envelope, or an oscillator. Each point has a level, a length in seconds, and a curve to the next point. Looping, it repeats as a custom LFO; as a oneshot it plays through once, an envelope with any number of stages. With key tracking on, one second of the drawing becomes one cycle of the note, so a loop whose lengths add up to 1 plays in tune as a waveform you drew: two square points make a square wave, two linear points a triangle. Split a point to add one halfway along its segment, and remove one with Delete. Turn on its release section to give it points for after the key is let go as well as while it is held: a multi-stage envelope with a looping sustain, or a waveform that changes when the key comes up.",
        inputs: &[
            (
                "speed",
                "How fast the drawing plays, as a multiplier: 1 as written, 2 twice as fast, 0 stops it. With key tracking on it is a ratio of the note, so 2 is an octave up and 1.01 a slight detune. A connection that multiplies from 1 upward gives vibrato or a pitch sweep.",
            ),
            (
                "point # start",
                "The level this point's segment starts from. Sound runs from -1 to 1, and an envelope usually from 0 to 1. The segment before ends here. Connect a modulator to move this one point while the rest stays.",
            ),
            (
                "point # length",
                "How long this point's segment takes to reach the next point, in seconds of the drawing; with key tracking, 1 second is one cycle of the note. 0 jumps straight to the next point. Changing a length changes the whole loop's length, and so its pitch when it tracks the keyboard.",
            ),
            (
                "point # halfway",
                "For a curved segment, how far to the next point it has gone at half its time, from 0 to 1. 0.5 is straight; below starts slowly and finishes fast; above starts fast and eases in.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            (
                "audio",
                "The drawn shape. Heard directly it is a waveform; connected to a parameter it is an LFO or an envelope. A modulation made from it takes its range from the range setting.",
            ),
            (
                "ended",
                "A gate, open once a oneshot reaches its last point and until a note restarts it; always closed when it loops. With a release section, it opens when released points played once reach their last point, and never while the key is held. Use it to start something as an envelope finishes.",
            ),
        ],
        settings: &[
            (
                "points",
                "How many points the shape has, from 2. A new point is added at the end, at the last one's level. It cannot be lowered while a point that would be lost is connected. To add a point in the middle, split the one before it.",
            ),
            (
                "mode",
                "Loop goes round, returning to the first point after the last and repeating. Oneshot plays through once and stays at the last point's level. With a release section, this is how the held points play: a oneshot waits at the last held point until the key is let go.",
            ),
            (
                "release section",
                "On, the points split in two: those before the transition point play while the key is held, and those after it once the key is let go. Off, every point plays whatever the key does. Turned on, the last point is the released one and the point before it the transition, a point being added if there are only two.",
            ),
            (
                "transition point",
                "Which point leads from the held points to the released ones. When the key is let go the shape goes from wherever it is to the next point's level, taking this point's length and curve; this point's own level is not used. The points before it are held, and those after it released. It cannot be the first or the last point.",
            ),
            (
                "release mode",
                "How the released points play once the transition reaches them. Oneshot plays through once, stays at the last point's level, and keeps the voice sounding until then, as an envelope's release does. Loop goes round the released points alone, never back through the transition, and leaves ending the voice to an envelope.",
            ),
            (
                "key tracking",
                "On, one second of the drawing is one cycle of the note, so the shape plays as a pitched waveform, one for each voice. Off, the seconds are played as written, for an LFO or an envelope.",
            ),
            (
                "retrigger",
                "When the shape goes back to its first point. Every note restarts it with each note, as an envelope needs. First note restarts it only after silence. Free running ignores notes, as a steady LFO does. Every trigger restarts it each time its trigger input opens, and never for a note.",
            ),
            (
                "range",
                "What the levels run between, which sets where a modulation made from it has its minimum. -1 to 1 for sound and for an LFO that swings both ways; 0 to 1 for an envelope, so a level of 0 leaves the parameter at its minimum.",
            ),
            (
                "edge smoothing",
                "Smooth rounds off the jumps and corners between segments so a drawn wave played in tune does not alias. None draws the shape exactly: right for modulating, as smoothing leaves a brief in-between value at each jump. Inserted free, an MSEG has none; inserted as a sound, smooth.",
            ),
            (
                "point # curve",
                "How this point's segment reaches the next. Linear is a straight line. Square holds this level and jumps at the end. Slow start/end eases at both ends. Fast start covers most of the way at once, then eases in. Fast end barely moves, then rushes. Curved bends by its halfway. Steps is a staircase. Formula is a curve you type.",
            ),
            (
                "point # steps",
                "How many treads the staircase has, from 2 to 64, each the same length, the first at this point's level.",
            ),
            (
                "point # formula",
                "The curve as a formula of t, from 0 at the segment's start to 1 at its end. A result of 0 is this point's level and 1 the next point's, and it may go beyond them. For example t^2 starts slowly, sin(t * pi) rises to the next level and comes back, and t + 0.1 * sin(t * tau * 8) is a line with a wobble.",
            ),
        ],
    },
    About {
        name: "classic FM",
        text: "It's designed for creating FM sounds, like those of the DX7. You can choose how many operators you want and a destination for each one: the phase of an operator below it, or the output. Any operator can also be fed back from itself or another, so every DX7 algorithm can be built, and many it never had.\n\nIt runs phase modulation, the industry-standard technique: each operator pushes the phase of the one it feeds back and forth, rather than its frequency. Phase modulation is what creates the famous bells, basses, strings and other tones synonymous with FM. Changing frequency directly is not unheard of but is typically less musically useful; the kit's own routing never does it, though a sound cabled from outside into an operator's ratio or frequency input will.\n\nEach operator reads a sine, one of the TX81Z's other seven waves, or one of the kit's own: a saw, three pulses, two drawbar organs, and a Shepard tone. Envelopes are not built in; connect one to each operator's index.\n\nSwitch its laws to the DX7's and it becomes a DX7 voice instead, ported from Dexed: six operators in one of the 32 algorithms, each with the DX7's own envelope, scaling and velocity, every input in the DX7's own numbers, 0 to 99 and the like. Grit makes it work its sine and levels in whole numbers, as the first DX7 did.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note being played, which every operator's ratio multiplies."),
            (
                "operator # ratio",
                "The operator's frequency as a multiple of the pitch: 1 plays the note, 2 an octave above, 0.5 an octave below. Whole numbers are harmonic; slightly off, such as 1.01, beats slowly; far off gives bells and metal.",
            ),
            (
                "operator # frequency",
                "The operator's frequency in hertz, the same whatever note is played: a modulator that colours every note alike, or a slow one for vibrato.",
            ),
            (
                "operator # index",
                "How much the operator puts out. Feeding another operator, it is the modulation index: 0 leaves the operator below a plain wave, 1 adds a few sidebands, 5 or more is bright and harsh. Feeding the output, it is the gain, 1 being full scale. An envelope here makes an FM sound brighten with its attack and dull as it fades.",
            ),
            (
                "operator # feedback",
                "How much of the feedback source is fed into this operator's phase. Feedback from itself turns a sine toward a saw as it rises, and into noise beyond about 1.5.",
            ),
            (
                "operator # phase",
                "Moves the operator's wave along its cycle, in cycles. Connect another oscillator, or an operator of another kit, for phase modulation from outside. One cycle here is 6.28 of index.",
            ),
            (
                "operator # oscillator mode",
                "0 for ratio, a multiple of the note, or 1 for fixed, a frequency in hertz whatever the key.",
            ),
            (
                "operator # frequency coarse",
                "The operator's frequency, 0 to 31. In ratio mode, the multiple of the note, 0 being a half; fixed, 1, 10, 100, or 1000 hertz, repeating every four.",
            ),
            (
                "operator # frequency fine",
                "0 to 99. In ratio mode, up to 99 hundredths more of the coarse ratio, so coarse 1 and fine 41 is 1.41; fixed, up to nearly ten times the coarse frequency.",
            ),
            (
                "operator # detune",
                "-7 to 7: the operator a little sharp or flat, about a cent a step around A 440. Two operators detuned apart beat slowly, which is much of the DX7's warmth.",
            ),
            (
                "operator # EG rate #",
                "How fast the operator's envelope moves toward this segment's level, 0 to 99: 99 is instant, 0 takes minutes. Rates 1 to 3 run while the key is held, rate 4 after it is let go.",
            ),
            (
                "operator # EG level #",
                "The level this envelope segment goes to, 0 to 99, each step about three quarters of a dB. Level 3 is held while the key is; level 4 is where the release ends, and above 0 it sounds on after the key is let go, like an organ.",
            ),
            (
                "operator # break point",
                "The key where keyboard level scaling begins, 0 to 99: 0 is A-1, 39 is C3 (middle C), 99 is C8.",
            ),
            (
                "operator # left curve",
                "How the level changes below the break point: 0 falls in a straight line, 1 falls exponentially, 2 rises exponentially, 3 rises in a straight line.",
            ),
            (
                "operator # right curve",
                "How the level changes above the break point: 0 falls in a straight line, 1 falls exponentially, 2 rises exponentially, 3 rises in a straight line.",
            ),
            (
                "operator # left depth",
                "How far the level changes below the break point, 0 to 99. At 99 a straight curve changes about 24 dB an octave.",
            ),
            (
                "operator # right depth",
                "How far the level changes above the break point, 0 to 99. A modulator falling to the right keeps the treble from turning harsh.",
            ),
            (
                "operator # rate scaling",
                "0 to 7: how much faster the envelope runs on higher keys, as a piano's high notes die sooner.",
            ),
            (
                "operator # output level",
                "The operator's level, 0 to 99, each step about three quarters of a dB; 0 is silent. On a carrier it is loudness; on a modulator, brightness: at 99 it is a deep, bright modulation.",
            ),
            (
                "operator # velocity sensitivity",
                "0 to 7: how much the operator's level follows how hard the key is struck. At 7 a middling touch is about 10 dB below a hard one, and the softest all but silent.",
            ),
            (
                "operator # amplitude modulation sensitivity",
                "0 to 3: how much the LFO's amplitude modulation, and controllers set to amplitude, reach this operator. On a carrier it is tremolo; on a modulator, a shimmer of brightness.",
            ),
            (
                "algorithm",
                "Which of the DX7's 32 algorithms the six operators play in, 1 to 32: which are carriers, heard, and which modulate which. Algorithm 1 is two stacks; 32 is six carriers, an organ. Each has one operator with feedback.",
            ),
            (
                "feedback",
                "0 to 7: how much the algorithm's feedback operator feeds back into itself, turning its sine toward a saw at 6 and into noise at 7.",
            ),
            (
                "oscillator key sync",
                "1 to start every operator at the beginning of its cycle at each note, so every note begins the same; 0 to let them run on.",
            ),
            ("pitch EG rate #", "How fast the pitch envelope moves toward this segment's level, 0 to 99."),
            (
                "pitch EG level #",
                "Where the pitch envelope's segment goes, 0 to 99: 50 is the note as played, 0 four octaves below and 99 about four above, finest around 50. It starts from level 4 and returns there after the key is let go.",
            ),
            (
                "LFO",
                "The LFO's wave: connect a DX7 LFO module's LFO output here. The DX7 has one LFO shared by every voice, so it is a module of its own.",
            ),
            (
                "LFO fade",
                "How far the LFO has faded in after its delay: connect a DX7 LFO module's fade output here. At 0 the LFO depths do nothing.",
            ),
            (
                "LFO pitch modulation depth",
                "How much the LFO bends the pitch of every operator in ratio mode, 0 to 99: vibrato.",
            ),
            (
                "LFO amplitude modulation depth",
                "How much the LFO takes from each operator's level, 0 to 99, by its amplitude modulation sensitivity: tremolo, or a shimmer of brightness.",
            ),
            (
                "LFO pitch modulation sensitivity",
                "0 to 7: how far the LFO's pitch modulation reaches, and controllers set to pitch. At 3 the deepest vibrato is about a semitone and a half either way; at 7 about an octave.",
            ),
            ("modulation wheel range", "How far the modulation wheel reaches, 0 to 99, on whatever it is set to."),
            ("modulation wheel pitch", "1 for the modulation wheel to bring in vibrato from the LFO."),
            ("modulation wheel amplitude", "1 for the modulation wheel to bring in the LFO's amplitude modulation."),
            (
                "modulation wheel EG bias",
                "1 for the modulation wheel to set the level of operators with an amplitude modulation sensitivity: silent with the wheel down, full with it up.",
            ),
            (
                "aftertouch range",
                "How far pressing a held key harder reaches, 0 to 99, on whatever aftertouch is set to.",
            ),
            ("aftertouch pitch", "1 for aftertouch to bring in vibrato from the LFO."),
            ("aftertouch amplitude", "1 for aftertouch to bring in the LFO's amplitude modulation."),
            (
                "aftertouch EG bias",
                "1 for aftertouch to set the level of operators with an amplitude modulation sensitivity, as the wheel's EG bias does.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            ("audio", "The kit's sound: every operator that feeds the output, added together."),
            (
                "operator #",
                "This operator's output on its own, whatever it feeds inside the kit: to filter one operator, or modulate something else with it.",
            ),
        ],
        settings: &[
            (
                "laws",
                "Free is the kit's own: each operator's ratio, index, and feedback are inputs, its routing is set here, and envelopes are connected from outside. DX7 is the Yamaha DX7: six operators in one of its 32 algorithms, each with the DX7's own envelope, level, keyboard scaling, and frequency in its own numbers, with its pitch envelope and LFO depths inside the kit, so a DX7 voice plays as it did.",
            ),
            (
                "grit",
                "On, the DX7 Mark I's low-resolution arithmetic: a faint noise floor and a little aliasing, the DX7's grit. Off, a clean sine.",
            ),
            (
                "operators",
                "How many operators, from 1. A new operator feeds the one below it, so the kit grows as a stack. It cannot be lowered while an operator that would be lost is connected.",
            ),
            (
                "retrigger",
                "When every operator's wave goes back to the start of its cycle. Every note restarts them for each note, so every note begins alike, as the DX7 did. First note restarts them only after silence. Free running never restarts them. Every trigger restarts them each time the trigger input opens and never for a note; under the DX7's laws, a trigger begins the note again as a key does, envelopes and all.",
            ),
            (
                "operator # fixed",
                "On, the operator plays its frequency in hertz whatever note is played, instead of its ratio of the pitch.",
            ),
            (
                "operator # destination",
                "Where the operator's output goes: the kit's output, as a carrier you hear, or the phase of an operator below it, as a modulator shaping that operator's tone. Several may feed the same one, but each feeds only one; to feed two, duplicate the operator or connect its own output onward.",
            ),
            (
                "operator # feedback from",
                "Whose output is fed back into this operator's phase: itself, or another operator, which is how a loop through several operators is made. The signal is a sample late, as feedback must be.",
            ),
            (
                "operator # wave",
                "The operator's wave, the TX81Z's eight. Sine is pure. Sine squared is a little brighter. Half sine and its square play only the first half of the cycle, silent for the rest. The double waves play twice over the first half and are silent over the second; double bumps turn both halves up. The others are brighter and more hollow than the sine, the TX81Z's edge. After them, the kit's own. Saw and square are the analog shapes; quarter pulse and tenth pulse are narrower and more nasal, high for that share of the cycle, and quieter, as each is balanced about 0. Organ is a tonewheel organ's 8', 4', 2 2/3' and 2' drawbars all out, and full organ adds 1 3/5', 1 1/3' and 1'. Shepard is six octaves of the pitch, loudest in the middle, so that which octave the note is in is ambiguous; the endless rise needs the filter wheel. These are kept free of aliasing, harmonics past half the sample rate left out and the jumps smoothed, but as a modulator a saw or pulse is still very bright, a little index going a long way.",
            ),
        ],
    },
    About {
        name: "DX7 LFO",
        text: "The Yamaha DX7's LFO, for a classic FM kit under the DX7's laws: connect its LFO and fade outputs to the kit's inputs of the same names. It is shared by every voice, as on the DX7, so every note of a chord moves together and a new key pressed while others are held does not restart it. Its depths and sensitivities are set on the kit, and its numbers are the DX7's own. Based on Dexed's LFO.",
        inputs: &[
            (
                "speed",
                "How fast it runs, 0 to 99: about a sixteenth of a hertz at 0, about 6 Hz at 35, and about 50 Hz at 99.",
            ),
            (
                "delay",
                "How long it waits after a key pressed after silence before fading in, 0 to 99: 0 at once, 99 nearly three seconds, then most of a second more to fade in.",
            ),
            (
                "key sync",
                "1 to start the wave from the top of its cycle at a key pressed after silence; 0 to let it run on.",
            ),
            (
                "wave",
                "Its wave, 0 to 5: triangle, saw down, saw up, square, sine, and sample and hold, a new random level each cycle.",
            ),
        ],
        outputs: &[
            ("LFO", "The wave, from -1 to 1."),
            ("fade", "How far it has faded in after its delay, from 0 to 1."),
        ],
        settings: &[],
    },
    About {
        name: "hologram",
        text: "A source of glitch textures: beeps, chirps, metallic hums and noise, the kind often called holograms. Sound designers make them by playing hours of ambient music hundreds of times too fast, through a resampler with no filter. This kit makes the same sound without the music.\n\nIt composes a piece of music from the seed: pads, melodies, an arpeggio, a bell, a bass, drums, bursts of noise and a voice that glides. The piece is never played. The kit only reads it at the speed, and everything in it folds down into the range you hear. A held note becomes a beep. A glide becomes a chirp. A drum becomes a click. Vibrato becomes a metallic ring. Nothing in the piece repeats on a regular beat, so the texture has no rhythm of its own.\n\nUnder the piece is the ground: a low drone of evenly spaced tones, with longer tones that call over it in the piece's key. The ground is made as you hear it, so it stays where it is at any speed.\n\nEach key plays its own place in the piece, and the same key always plays the same texture. Change the seed for a new piece, or move the position to hear more of this one. A lower speed gives longer beeps and more space. A higher speed gives a denser, noisier texture.\n\nThe four pitches tune the texture. Set one to a frequency and you hear a steady tone there, with the pads drawn to it. Use them to put a bass under the glitches, or to make the texture fit a key.\n\nThe kit does not stop by itself. Put an envelope after it to shape each note.",
        inputs: &[
            (
                "speed",
                "How many times too fast the piece is read. 356 is the default. Lower is slower and sparser, higher is denser and noisier.",
            ),
            (
                "position",
                "Where in the piece a note begins, in seconds of the piece. Each key adds its own place to this. Moving it while a note plays jumps to another part of the piece.",
            ),
            (
                "dynamics",
                "How much the parts of the piece differ in loudness, from 0 to 1. At 0 the texture is level. Higher values add swells and an occasional slightly louder moment.",
            ),
            ("bed", "The level of the noise under the texture, from 0 to 1. At 0 there is none."),
            (
                "humanize",
                "How far the piece's notes are moved off its beat, from 0 to 1. It matters most at low speeds, where notes on a strict beat would be heard as a rhythm.",
            ),
            (
                "pitch 1",
                "A pitch to hear, in Hz. 0 is none. You hear a steady tone at this pitch through the whole texture, and the piece's pads move to it or to its octave.",
            ),
            ("pitch 2", "A second pitch to hear, in Hz. 0 is none."),
            ("pitch 3", "A third pitch to hear, in Hz. 0 is none."),
            ("pitch 4", "A fourth pitch to hear, in Hz. 0 is none."),
            (
                "ground",
                "The level of the ground, from 0 to 1. 0.5 is the default. The ground is a low drone in the piece's key, which each seed tunes and voices its own way, and the longer tones that call over it. It does not move with the speed. At 0 there is none, and the texture is only what folds.",
            ),
        ],
        outputs: &[("audio", "The texture, in stereo.")],
        settings: &[
            ("seed", "Which piece of music the kit composes, from 0 to 999999. Every seed is a different texture."),
            (
                "rate",
                "The sample rate the texture is made at, in Hz. 44100 is the default. The texture sounds the same at any host rate. A lower rate folds everything lower, which is duller and more lo-fi.",
            ),
            (
                "key tracking",
                "How far the speed follows the note, from 0 to 1. At 0 every key plays at the same speed. At 1 the speed doubles with each octave above middle C and halves with each octave below.",
            ),
            (
                "seconds per key",
                "How far apart in the piece two neighbouring keys begin, in seconds of the piece. At 0 every key plays the same place.",
            ),
            (
                "restart",
                "On by default, so a note always begins at its key's place and sounds the same each time. When off, each voice carries on from where it last was.",
            ),
            (
                "density",
                "How much of the piece plays at once, from 0 to 1. 0.5 is the default. Lower leaves fewer instruments and more rests, so the texture is sparse. Higher fills it in, until at 1 every instrument plays without a rest.",
            ),
            (
                "patterns",
                "How much of the piece comes back, from 0 to 1. 0.5 is the default: an instrument repeats a short motif within each part of the piece. Lower breaks the motifs up, until at 0 no two notes are drawn alike. Higher makes parts of the piece share the same few themes, so the same runs of blips return.",
            ),
            (
                "change",
                "How quickly the piece moves on, from 0 to 1. 0.5 is the default. At 0 its parts are four times as long, so the texture holds steady. At 1 they are a quarter as long, so it flickers from one sound to the next.",
            ),
            (
                "regularity",
                "How even the lengths of the piece's parts are, from 0 to 1. 0 is the default, where no two are alike and the texture has no beat. Higher values make them more alike, until at 1 they are all the same length and the texture pulses.",
            ),
            (
                "motion",
                "How much the piece's notes waver, from 0 to 1. 0.5 is the default. Wavering in the piece becomes the metallic ring in the texture. At 0 notes are steady, so you hear clean beeps and hums. At 1 the ring is twice as deep.",
            ),
            (
                "noise",
                "How much of the piece has bursts of noise in it, from 0 to 1. 0.5 is the default. Each part of the piece that has them gives them its own colour, from hiss to a dull crackle to a band of noise around one pitch. At 0 there are none, and at 1 every part has them.",
            ),
            (
                "clicks",
                "How much of the piece has drums in it, from 0 to 1. 0.5 is the default. A drum is over within a few samples at this speed, so you hear a click. At 0 there are none, and at 1 every part of the piece has them.",
            ),
            (
                "glides",
                "How much the piece's notes slide in pitch, from 0 to 1. 0.5 is the default. A slide in the piece is a chirp in the texture, sweeping up or down and turning back where it folds. Higher values give more parts of the piece a gliding voice, and make the melodies bend more often and further. At 0 nothing slides.",
            ),
            (
                "variety",
                "How different the parts of the piece are from one another, from 0 to 1. 0.5 is the default. With more variety, some parts are busier than the density and some emptier, each instrument plays longer or shorter notes from one part to the next, and most parts have a colour of their own: a band of pitches where they are loudest. A busier part is turned down so that it is no louder than the rest, which leaves how loud parts are against each other to the dynamics input. At 0 every part is composed alike.",
            ),
        ],
    },
    About {
        name: "object-based",
        text: "It was originally an Instrument Kit; we all like those. But you notice a large physics engine conspicuously attached to the side, and I seem to have misplaced some of the covers on the wires.\n\nObject-based Kit (trademark registered nowhere, and in 0 other countries) simulates modal resonators in a room: bars, tines, plates, rods, balls, shells, bowls and boxes of steel, glass, oak, rubber and more, struck or thrown by the notes. The nature of the simulated room and objects can be adjusted drastically and in detail.\n\nIt also includes gravity, a room of any size whose floor, walls and ceiling are each a material of their own or open, adjustable mics (a spaced pair, a coincident pair, or ORTF), and an Editor Panel, on Alt+E. Editor Panel can show you the status of the objects in the room, and keeps a log of object and wall collisions for debugging a patch. Objects hit as hard as they are moving fast, with no upper limit, and struck past their strength they fail as their material does: metal dents out of tune, glass shatters, wood cracks.\n\nThere are two reasons not to use this over the Instrument Kit: it is much more demanding on CPU and memory, and the UX can be very daunting. Also, per-voice modulation is only partially supported, because the physics engine is run once globally: a per-voice modulator reaches it as the newest note's value.",
        inputs: &[
            ("level", "The volume of everything the microphones hear, in dB."),
            (
                "width",
                "How wide the room is, east to west, in metres. Objects and the listener are placed in metres from its south-west corner at the floor.",
            ),
            ("depth", "How deep the room is, south to north, in metres."),
            ("height", "How high the ceiling is, in metres."),
            ("listener x", "Where the pair of microphones stands, east from the west wall, in metres."),
            (
                "listener y",
                "Where the pair stands, north from the south wall, in metres. Objects at a larger y are in front of it while it faces north.",
            ),
            ("listener z", "How high the pair is, in metres: 1.2 is a seated head."),
            (
                "listener facing",
                "Which way the pair faces, in degrees from north: 90 is east. What is to its left is heard on the left.",
            ),
            (
                "microphone spacing",
                "How far apart a spaced pair is, in metres. Wider is a wider stereo image with a hole in the middle; 0 is mono.",
            ),
            (
                "reflections",
                "How loud the first echoes off the room's surfaces are, in dB, beside how the surfaces themselves would have them. -60 is a room with no walls to the ear.",
            ),
            ("reverb", "How loud the room's tail is, in dB, beside what its size and surfaces give."),
            (
                "gravity",
                "How fast things fall, in metres a second squared: 9.81 is the Earth's, 1.6 the Moon's, and below 0 things fall upward.",
            ),
            (
                "heaviest",
                "The heaviest a thrown or struck-away object may be made, in kilograms: one that would be heavier, tuned low or sized big, is made smaller, keeping a tuned pitch. 40 to begin with, a few bowling balls; much heavier, and it bends the floor further than it should.",
            ),
            (
                "floor pitch",
                "Semitones on the floor's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the floor.",
            ),
            (
                "floor decay",
                "How long the floor's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "floor level",
                "How loud the floor rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "ceiling pitch",
                "Semitones on the ceiling's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the ceiling.",
            ),
            (
                "ceiling decay",
                "How long the ceiling's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "ceiling level",
                "How loud the ceiling rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "north wall pitch",
                "Semitones on the north wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the north wall.",
            ),
            (
                "north wall decay",
                "How long the north wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "north wall level",
                "How loud the north wall rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "east wall pitch",
                "Semitones on the east wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the east wall.",
            ),
            (
                "east wall decay",
                "How long the east wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "east wall level",
                "How loud the east wall rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "south wall pitch",
                "Semitones on the south wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the south wall.",
            ),
            (
                "south wall decay",
                "How long the south wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "south wall level",
                "How loud the south wall rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "west wall pitch",
                "Semitones on the west wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the west wall.",
            ),
            (
                "west wall decay",
                "How long the west wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds.",
            ),
            (
                "west wall level",
                "How loud the west wall rings, in dB, beside what it does to what hits it, which this does not change.",
            ),
            (
                "distance falloff",
                "How much quieter things are further from the listener. At 100 percent, as in air, 6 dB quieter each time the distance doubles; at 0, everything is as loud as at a metre, near or far, though still heard to be near or far by its delay and its reflections and reverb. For playing the kit evenly wherever its notes land.",
            ),
            (
                "doppler",
                "How far a moving thing's pitch bends as it goes by. At 1, as in air: a ball at 40 metres a second passing the listener swoops from about two semitones up to two down. At 2 twice as far, at 0 not at all. Changes of motion bend by this much, as a fly-by or a bounce; a thing coming steadily closer settles back to its own pitch over about 0.3 seconds, so that the room keeps its size.",
            ),
            (
                "repair",
                "A gate that mends every object: each time it rises past 0.5, dents, cracks, and broken pieces are forgotten and every object sounds as it was made.",
            ),
            (
                "variation",
                "How much each note differs from the last of its key, as a hand's do: at 1, by up to a tenth of its speed and a tenth of the way along where it strikes, beside everything else the room draws by chance; at 0, every note of a key is as the last, so a pattern sounds the same every time round.",
            ),
            (
                "object # x",
                "Where the object stands, east from the west wall, in metres. For one for each key, where middle C's stands; the other keys go east and west of it by the spacing. Moved, it goes there smoothly, and what it meets feels it move: modulate a placed shell's x with an envelope and the beads inside it are shaken.",
            ),
            ("object # y", "Where the object stands, north from the south wall, in metres."),
            ("object # z", "How high the object is, in metres from the floor."),
            (
                "object # size",
                "How big the object is, in centimetres: a bar's or tine's length, a ball's, shell's, or tube's width, a plate's side. Bigger is lower: a bar twice as long sounds two octaves lower. Not used while it is tuned.",
            ),
            (
                "object # thickness",
                "How thick the object is, in centimetres: a bar's, a plate's, a shell's or tube's wall, a rod's diameter. Thicker is higher and stiffer (a closed shell only a little, ringing by its whole skin), and a thin object glides further when it is struck hard.",
            ),
            (
                "object # pitch",
                "Moves every mode of the object, in semitones. Tuned, the lowest mode is the key's pitch moved by this; untuned, the pitch its size gives moved by this.",
            ),
            (
                "object # level",
                "How loud the object is heard, in dB, without changing how it moves or how hard it strikes back.",
            ),
            (
                "object # decay",
                "How long the lowest mode rings, in seconds, until it has faded by 60 dB. 0 is the material's own: steel rings for many seconds, wood for a fraction of one.",
            ),
            ("object # top decay", "How long the sound around 4 kHz rings, in seconds. 0 is the material's own."),
            (
                "object # spacing",
                "For one for each key, how far apart the keys' objects are, in centimetres, east to west. Below 0, the high keys are to the west.",
            ),
            (
                "object # strength",
                "How hard a blow it takes before it fails, as the speed of the blow in metres a second. 0 is the material's own: glass 3, oak 6, steel 12. Rubber and felt never fail.",
            ),
            (
                "object # glide",
                "How far the object's pitch rises while it moves a long way, in semitones: a hard hit starts sharp and falls to pitch as it dies, as a drum or a gong does. A plate, a shell, or a box glides so far at a movement as large as its thickness, as it stretches when it bends; a bar, a tine, or a rod only at a movement as large as its length, so it wants far more glide for the same rise. Below 0 it starts flat and rises. Every mode glides the same way, each a little apart, and no further than an octave.",
            ),
            (
                "object # wobble",
                "How far a blow at 3 metres a second sets the object's pitch wobbling, in semitones, as a thunder sheet or a flexed saw does: harder blows wobble more, and the wobble dies away with the sound.",
            ),
            (
                "object # wobble rate",
                "How fast the wobble goes, in hertz, or with wobble quickening, how fast it goes once it has settled.",
            ),
            (
                "object # drive",
                "How far the object stiffens as it moves a long way, so that a hard blow fills in upward and rounds toward a square, as a thin metal bowl or a cymbal dropped or struck hard does: what acoustics calls brassiness, gentle and around the blow, fading as the sound does. It is a spring in the object, so it gives back what it takes and grows with the blow, unlike a clipper after it. At 1, a movement as large as its thickness (a plate, a shell, a box) or its length (a bar, a tine, a rod) stiffens it as much again as its lowest mode's own spring, and it stiffens at most about four and a half times that. 0 for none.",
            ),
            (
                "object # mouth elevation",
                "For a bowl, which way its mouth faces as it is made, in degrees up from level: 90 mouth up, -90 mouth down, as a bowl turned over, a lid, or a coconut's half set down to clop. A bowl meets things by its rim and its dome, rocks, tips, and rolls round on its rim; the air in it rings, lower as its rim closes on what its mouth faces. A bowl struck with leads with its mouth.",
            ),
            (
                "object # count",
                "For an object inside an object, how many of it there are, from 0 to 16, each worked as a body of its own: beads you can hear one by one.",
            ),
            (
                "object # grains",
                "For an object inside an object, how many grains of it there are besides, up to 5000, worked together as a cloud: rice, seeds, sand, or shot, the hiss of a shaker, which no 16 beads make. Shaken, the cloud is thrown from wall to wall and the grains are stirred, ringing their container by chance as they strike it and clicking among themselves; at rest they are silent, and falling freely too, and landing they chick. Their size, material, and roundness are the object's; too many for what holds them, they are made smaller.",
            ),
            (
                "object # solidity",
                "For a ball, how solid it is, from 0, a skin as thin as can be, to 1, solid through: its wall that share of its radius. Solid, a small ball rings far above hearing and is heard by its knock, a click as long as its blow, brighter the smaller and faster it is and the harder what it meets: a steel ball a centimetre across on oak clicks up to some 12 kHz, and five centimetres up to some 3; what is softer, the oak or the ball, sets it, and the ball's own material is heard in how it bounces; hollowed, it rings as a closed shell does, by its whole skin, lower the thinner its wall, and is lighter, and its skin gives as it is struck. A hollow ball can hold an object inside it.",
            ),
            (
                "object # end",
                "For a tube, the share of its mass in a solid end, from 0 to 0.9: a casing's base, a shotgun shell's brass head. It is heavier for it, its wall ringing as before, and its end takes that share of every blow without giving: a thin open tube dents and rings and hardly leaves the floor, and with a heavy end it bounces.",
            ),
            (
                "object # roundness",
                "How round it is, from 1, a sphere that rolls, to 0, a grain that will not. A marble rolls round the inside of a bowl for seconds; seeds, rice, and the beads of a shaker tumble and slide to a stop. Less round, it is slowed by its friction as it rolls.",
            ),
            (
                "object # rim gap",
                "For a bowl, how far its rim stays open on average however hard it is pressed, in millimetres, as a rough rim never mates with what it meets: a coconut's half a few millimetres, a lid on a stove nearly none. The air in the bowl leaks out through it, so a pressed bowl closes and its air sounds no lower than so open. 0 seals.",
            ),
            (
                "object # mouth direction",
                "For a bowl, which way its mouth leans, in degrees from north toward east, where it does not face straight up or down.",
            ),
            (
                "object # wobble quickening",
                "In semitones, how deep the wobble is when it goes at half its wobble rate: deeper, it goes slower, so a hard blow sets it swinging slowly, and it quickens to its wobble rate as it dies away. 0 keeps it at its rate.",
            ),
            (
                "object # bend",
                "Bends the object, in semitones: every mode rises, and the upper modes fade as the bend traps the sound, so a bent plate sings nearly as a sine, as a flexatone or a musical saw does.",
            ),
            (
                "object # rattle",
                "How likely each mode is to be caught short when the object is struck past its strength, from 0 to 1: as a rattling or cracked part does, random modes stop ringing a moment after the blow.",
            ),
            (
                "object # coupling",
                "How fast pairs of modes trade their sound, in hertz: one fades as the other swells and back, as a cymbal's or a gong's do. 0 is none.",
            ),
            (
                "object # spin",
                "How long a thrown object spins on its edge once it comes to rest, in seconds, ticking faster and faster as it settles, as a coin or a lid spun on the floor does, then stopping dead. 0 is none.",
            ),
            (
                "object # density",
                "What its material's density is multiplied by: at 0.1, steel as light as balsa, rattling about like a ping-pong ball but ringing as steel. Lighter, it is quicker to stop and start; an untuned object rings higher for it, and a tuned one is made bigger to keep its pitch.",
            ),
            (
                "object # stiffness",
                "What its material's stiffness is multiplied by: stiffer, an untuned object rings higher, and every blow on it is shorter and brighter; softer, lower and duller, its blows longer.",
            ),
            (
                "object # bounce",
                "What every blow it is in keeps of the speed is multiplied by, the lesser of the two materials' to begin with, held to all of it: at 1.5, a rubber ball on oak bounces about twice as high.",
            ),
            (
                "object # friction",
                "What its material's friction is multiplied by: how much a glancing blow turns it, and how far it slides before it rolls.",
            ),
            (
                "object # knock",
                "How loud the object's knock is, in dB, beside its level: what its sudden stops give out as a whole, the sharp tick of a hard ball landing on a hard floor, apart from the ringing of its modes.",
            ),
            (
                "object # shards",
                "How many pieces each mode it loses becomes, from 1 to 8, each a little apart in pitch and in the way it flies: 4 is a shattering four times as full. A blow breaks off at most 32, and each takes a place among the most objects, which may want raising.",
            ),
            (
                "object # audio",
                "The sound put into the object, which its sound setting says what to do with: carry, open by its hits, or shake its modes with.",
            ),
            (
                "object # mode # level",
                "How loud this mode of the object is heard, as a multiplier: 0 silences it. Connect an envelope or an LFO to shape one mode alone. It changes what is heard, not how the mode moves.",
            ),
            ("object # mode # pitch", "Moves this mode of the object alone, in semitones."),
            (
                "launcher # slowest",
                "How fast the launcher strikes or throws for the softest note, in metres a second. A hand on a marimba is about 1 to 5; there is no limit.",
            ),
            (
                "launcher # fastest",
                "How fast it strikes or throws for the hardest note, in metres a second. Notes between go between by their velocity, evenly in ratio: from 0.5 to 50, half velocity is 5.",
            ),
            (
                "launcher # distance",
                "How far from the object the striker starts, in metres. 0 strikes at once, already moving; further away, it flies there and arrives that much later, and falls on the way if gravity has time to act. For a throw that starts short of what it hits, how far short.",
            ),
            (
                "launcher # strike point",
                "Where along the object it strikes, from 0 to 1. Modes with a still point there are not heard; near the end of a bar every mode sounds, in the middle the odd ones drop out. Only a bar, a tine, a rod, a plate, or a box has such places: every mode of a ball, a shell, a tube, or a bowl is met wherever it is struck, as each is a pair turned a quarter of a wave from each other around it.",
            ),
            (
                "launcher # striker size",
                "How big the striker is, in centimetres: a ball's width, or a stick's length. A bigger ball is heavier and duller.",
            ),
            (
                "launcher # striker mass",
                "How heavy the striker is, in grams. 0 is what its size and material make it. A heavy striker at the same speed is louder and darker; a light one at a high speed, sharp and bright. Where the striker is an object, the mass of the hand holding it, added behind it while it is held: a coconut's half held in a hand strikes with a few hundred grams behind it.",
            ),
            (
                "launcher # lifting",
                "How fast the hand lifts the striker away once it has struck, in metres a second. The striker stops where it struck and rings on; what this changes is the air: a bowl struck with lets the air back in between its rim and what it struck as fast as it is lifted. The air drawn in through the widening slit and the air the bowl sweeps as it rises all but cancel outside, so two coconut halves pulled apart are near silent at any speed, a whoosh at most, as real ones are.",
            ),
            ("launcher # stroke", "How far a holding hand moves what it holds, in centimetres: an egg shaker a few."),
            (
                "launcher # hand rate",
                "How many strokes a second a hand makes: a holding hand on and on, each way one, or a rolling hand, each a strike. With tempo sync on, 8 at 120 beats a minute are sixteenths, and follow the tempo.",
            ),
            (
                "launcher # pressure",
                "How hard a rubbing hand presses its stick on what it rubs, in newtons: ten or so for a singing bowl. Harder, it comes up sooner and sings louder; lighter, it slips and never sings.",
            ),
            (
                "launcher # grip play",
                "How loosely a holding hand holds, in millimetres: how far what it holds slides along the stroke, half each way, before it knocks against the hand, by the striker material. 0 holds it firmly, and it only follows. Only what is loose or launched slides: a placed object goes with the hand however it is held. A centimetre or so, and a shaker clacks against the fingers at every turn: with a hard material, a shaker and castanets at once.",
            ),
            (
                "launcher # x",
                "Where a thrown object starts, east from the west wall, in metres; or, struck, where a launched-only object is made to be struck away.",
            ),
            (
                "launcher # y",
                "Where a thrown or struck launched-only object starts, north from the south wall, in metres.",
            ),
            ("launcher # z", "How high a thrown or struck launched-only object starts, in metres."),
            (
                "launcher # direction",
                "For a strike, which side the striker comes from, and for a throw, which way it is thrown, in degrees from north: 90 is east.",
            ),
            (
                "launcher # elevation",
                "For a strike, how far above the object the striker comes from, and for a throw, how far upward it is thrown, in degrees: 90 is straight down onto it, or straight up; 0 is level.",
            ),
            (
                "launcher # spread",
                "How far each note's direction and elevation stray at random, in degrees, so that no two throws land alike.",
            ),
            (
                "launcher # topspin",
                "How fast what it throws, or its striker, turns as it goes, in turns a second: its top forward with topspin, so that it dips in the air and kicks on as it bounces; below 0, backspin, so that it floats and bounces back. A ping-pong ball takes 50 or more; a steel ball hardly curves for any.",
            ),
            (
                "launcher # sidespin",
                "Turns a second about the upright, clockwise seen from above, curving it right in the air and kicking it sideways off what it meets; below 0, left.",
            ),
        ],
        outputs: &[
            ("audio", "What the pair of microphones hears, left and right."),
            (
                "object # damage",
                "How broken the object is at its worst, from 0 whole to 1 all gone: its modes lost, deadened, and put out of tune, any one alone breaking it as much. For a key's object, its worst key; for one launched only, the worst of it about the room. Held until it is repaired.",
            ),
            (
                "object # hit",
                "1 for a millisecond whenever the object hits or is hit, 0 otherwise: for an envelope's or an oscillator's retrigger. The kit plays for all voices, so every voice hears it.",
            ),
            (
                "object # hit speed",
                "How fast the object's last hit was, in metres a second, held until the next: for how hard a retriggered envelope sounds.",
            ),
            ("object # broke", "1 for a millisecond whenever the object dents, cracks, or shatters."),
            ("object # shards", "1 for a millisecond whenever pieces come off the object."),
            ("floor hit", "1 for a millisecond whenever something hits the floor."),
            (
                "floor hit speed",
                "How fast the last thing to hit the floor was going, in metres a second, held until the next.",
            ),
            ("ceiling hit", "1 for a millisecond whenever something hits the ceiling."),
            (
                "ceiling hit speed",
                "How fast the last thing to hit the ceiling was going, in metres a second, held until the next.",
            ),
            ("north wall hit", "1 for a millisecond whenever something hits the north wall."),
            (
                "north wall hit speed",
                "How fast the last thing to hit the north wall was going, in metres a second, held until the next.",
            ),
            ("east wall hit", "1 for a millisecond whenever something hits the east wall."),
            (
                "east wall hit speed",
                "How fast the last thing to hit the east wall was going, in metres a second, held until the next.",
            ),
            ("south wall hit", "1 for a millisecond whenever something hits the south wall."),
            (
                "south wall hit speed",
                "How fast the last thing to hit the south wall was going, in metres a second, held until the next.",
            ),
            ("west wall hit", "1 for a millisecond whenever something hits the west wall."),
            (
                "west wall hit speed",
                "How fast the last thing to hit the west wall was going, in metres a second, held until the next.",
            ),
        ],
        settings: &[
            (
                "floor",
                "What the floor is made of, which says how things bounce on it, how it thuds, and how much of the sound it takes. Open is no floor at all: what falls, falls forever. A new kit is a studio: an oak floor under walls and a ceiling of acoustic panels, which take nearly all the sound that meets them; foam takes the highs and lets the low mids ring a while.",
            ),
            (
                "floor tuned",
                "On, the floor's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            ("ceiling", "What the ceiling is made of, or open for none, so that what is thrown high enough flies out."),
            (
                "ceiling tuned",
                "On, the ceiling's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            (
                "north wall",
                "What the wall in front of a listener facing north is made of, or open. Through a closed wall, what is outside is heard muffled, a heavy wall letting only the bass through.",
            ),
            (
                "north wall tuned",
                "On, the north wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            ("east wall", "What the wall to the right is made of, or open."),
            (
                "east wall tuned",
                "On, the east wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            ("south wall", "What the wall behind is made of, or open."),
            (
                "south wall tuned",
                "On, the south wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            ("west wall", "What the wall to the left is made of, or open."),
            (
                "west wall tuned",
                "On, the west wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does.",
            ),
            (
                "microphones",
                "How the pair of microphones is set. Spaced is two microphones apart, wide and airy. Coincident is two directional microphones at one point, angled apart, which keeps its sound in mono. ORTF is between the two, the way many stereo recordings are made.",
            ),
            (
                "postprocessing",
                "What is done to what the microphones hear, as a recording engineer does to a hard hit. None is the sound as the room gives it, every peak as it is. Peaks limited holds the loudest of it to -1 dB of full scale, looking a millisecond ahead so that nothing gets past, which makes the kit a millisecond late: a click shorter than that adds next to nothing to how loud it is heard, so taking its peak down is hardly heard, and the hardest blows sound extreme without being loud. Set the level so that ordinary hits sit well under it. Highs softened also takes the highs down from 16 kHz, as a microphone does, which takes the edge off the clicks of hard blows on steel and glass. A new kit limits and softens; a patch saved before there was a choice does neither.",
            ),
            (
                "most objects",
                "How many things can be in the room at once, the surfaces among them. A thrown object, a striker, and every broken piece each take one, and when the room is full the quietest goes.",
            ),
            (
                "object #",
                "What the object is to the room. Off is nothing. Placed stands it in the room once. Loose puts it there once too, but free: it hangs where it is put, as on a shelf no one can see, until something strikes it, and then flies, bounces, and rolls away, and comes home as its returns setting says. One for each key gives every key its own, each where the spacing puts it, struck by the launchers that strike it. Launched only is never in the room until a launcher throws it, or strikes with it. Inside an object is so many of it, its count, inside another object, a shell or a ball: beads in an egg shaker, scattered within, falling, rattling, and settling as it is moved. Inside a placed object they are there from the start; inside one launched only, they are made with it each time it is thrown or struck with, a rattle thrown about the room, and go with it. Too big for so many to fit, they are made smaller until they do, and the controller says how big.",
            ),
            (
                "object # shape",
                "What shape it is:\nBall: solid, or hollow by its solidity.\nShell: hollow and closed, a hollow ball whose thin wall is its thickness. It rings high, by its whole skin: an egg shaker, a ping-pong ball.\nTube: open, twice as long as it is across. It rings low, as a ring does, by its wall bending into an oval: a can, a jar, a casing, a shotgun shell's hull. Its end can be solid.\nBowl: half a shell, open at its rim: a bowl, a bell, a lid, or a coconut's half. It faces a way, rocks and tips on what it lands on, and has air in it that rings.\nBar: free at both ends, as a marimba's.\nTine: held at one end, as a kalimba's or an electric piano's.\nRod: a round bar.\nPlate: flat, clangorous like a gong.\nBox: a piece of furniture whose panels ring.\nFormula: puts the modes where you say.",
            ),
            (
                "object # material",
                "What it is made of, which sets its pitch for its size, how long it rings, how it bounces, how hard it strikes, and how it fails.",
            ),
            (
                "object # modes",
                "How many modes it rings by, from the lowest up. More is richer and costs a little more.",
            ),
            (
                "object # tuned",
                "On, its lowest mode is at the key that strikes it, or at A 440 for a placed one, and its size follows, though a thrown one is held to 40 kg and to half the room's least measure. Off, its size sets its pitch.",
            ),
            (
                "object # loudness",
                "As it is, it is as loud as it would be: a big bell louder than a small one, a heavy ball than a light one, a low key than a high one. Even, it is as loud whatever its size, material, and pitch, every key alike to within a few dB: a blow at 3 metres a second, by its own weight where it is thrown and by a 3 cm rubber ball where it is struck, peaks at -12 dB at a metre before its level and the kit's. It still rings as it would, and a harder blow is still louder. What it lands on is not made even: a heavy ball still rings the floor.",
            ),
            (
                "object # in",
                "For an object inside an object, which object it is in: that object's placed body holds them, and moving it, by its x, y, and z, shakes them about.",
            ),
            (
                "object # returns",
                "For a loose object, where it goes once struck away:\nOnce at rest: home, once it has come to rest.\nAt the next note: home as the next note is played, so each note finds it where it was put.\nStays: where it ends up, until it leaves the room, which sends it home.",
            ),
            (
                "object # preset",
                "Sets what the object is at once: its shape, material, modes, and tuning, and its size, thickness, solidity, roundness, end, and density, as the thing named is; and for what fills another object, its beads and grains. Bars and a tine tuned to the keys; a singing bowl, a coconut's half, a tin can, a glass jar, an egg shaker, a wooden block; a ball bearing, a marble, ping-pong and tennis balls, mallet heads of felt and rubber; the empty casing of a 9 mm round and of a twelve-gauge shotgun shell; and shaker beads, rice, dried seeds, steel shot, and sand. Anything it sets may be changed after; none leaves the object as it is.",
            ),
            (
                "object # presence",
                "Whether it is heard, and what it meets. Heard is as anything is. Silent meets everything and gives out nothing: a wall, a shelf, or a striker no one hears, its hits still told at its outputs. Invisible gives out nothing and meets only what is inside it: a cupped hand holding beads near the microphones, or a box keeping a rattle from rolling away.",
            ),
            (
                "object # when shattered",
                "Shattered whole, what becomes of what is inside it. Lets go: it is gone, and what was inside falls free about the room until it is repaired. Holds on: it goes on holding it, a shell no one can hear, its beads still rattling in it as it is moved.",
            ),
            (
                "object # breaks",
                "How it gives way past its strength. As its material is steel and brass denting, glass shattering, wood cracking, rubber never. Dents put its modes out of tune for good; cracks make it deader and now and then shed a piece; shatters breaks pieces off it, and past twice its strength breaks it all into pieces. Repair mends any of them.",
            ),
            (
                "object # sound",
                "What the object sounds by. Its modes is its own ringing. The input from where it is gives out its audio input in place of its ringing, from wherever it is, so a thrown object carries the sound past you, Doppler, echoes and all. The input by its hits gives out its audio input only as loud as its own ringing would be, so each blow opens the sound and it dies as the ringing would. The input through its modes shakes its modes with its audio input where it is struck, and they are heard, as a resonator sounds what is played through it.",
            ),
            (
                "object # ratio formula",
                "For the formula shape, where each mode is, as a multiple of the lowest, a formula of n, the mode's number from 1.",
            ),
            (
                "object # level formula",
                "How loud each mode is heard, a formula of n, the mode's number from 1: 1 / n makes the upper modes quieter.",
            ),
            (
                "launcher #",
                "What the launcher does with each note between its keys. Off is nothing. Strike sends a striker at an object. Throw throws an object into the room.",
            ),
            ("launcher # lowest key", "The lowest key the launcher answers to."),
            ("launcher # highest key", "The highest key the launcher answers to."),
            (
                "launcher # object",
                "Which object it strikes, or throws. A placed object is struck where it stands, one for each key at its key's place; a launched-only object is made at the launcher's place, at rest, and struck away, as a hammer hits a ball, flying from the side the striker comes from. Aimed at an object that is off, it does nothing, and the player is told so; it is left aimed there.",
            ),
            (
                "launcher # striker",
                "What strikes. Ball is a ball of the striker material. Stick is a stick of it, struck by its tip, which rings at a pitch of its own as a wooden stick does. An object strikes with that object, as its own settings make it.",
            ),
            (
                "launcher # striker material",
                "What a ball or a stick is made of: felt and rubber are soft and round, wood knocks, steel and glass click and ring.",
            ),
            (
                "launcher # throw starts",
                "Where a thrown object begins. At its place is the launcher's x, y, and z, from which it flies to whatever it meets. Short of what it hits puts it the distance short of the first surface or placed object it would meet going straight that way, so that at a distance of 0 it hits at once, already moving: a ball bounced off the floor the moment its key goes down.",
            ),
            (
                "launcher # hand",
                "What the hand does once the striker meets the object. Lifts takes it away. Presses holds it on until the key is let go, damping the object, as a dead stroke does. Lets fall lets it go, to bounce on the object and roll off. Holds takes hold of the object itself, with no striker, and moves it as its motion says while the key is held: an egg shaker shaken. Rubs presses a stick of the striker material on the object and draws it along while the key is held, round a bowl's or a shell's rim, or in place on anything else, at the speed the velocity gives: its friction, sticking and slipping, sets the object singing at its own pitch, coming up over a second or two, as a singing bowl does, best slow and pressed firmly; too fast or too light, it never comes up. Damps rests a hand on the object while the key is held, making no sound, and its ringing dies twenty times as fast: a hand on a cymbal, a palm on a bar. Rolls strikes again and again while the key is held, at the hand rate, its strokes by turns a little either side of the strike point and a little apart in time and force, as two sticks do: a tremolo, a roll. The striker material is then the hand's, which what it holds knocks against where the grip has play.",
            ),
            (
                "launcher # striker sound",
                "Whether the striker, a ball or a stick, is heard: silent, only what it strikes is, as with a mallet whose own knock you do not want.",
            ),
            (
                "launcher # motion",
                "How a holding hand moves what it holds, along the launcher's direction and elevation. There and back: a stroke out as the key goes down, at the speed the velocity gives between the slowest and the fastest, and back as it comes up, so a shaker is played stroke by stroke. On and on: back and forth at the hand rate for as long as the key is held, the stroke the velocity's share of its whole; let go, it finishes the way it was going and comes home.",
            ),
        ],
    },
    About {
        name: "grand piano",
        text: "A grand piano made from its physics. Each key has real strings and a real hammer, described by the numbers a piano maker would use: lengths, tensions, wire thicknesses, hammer weights. The strings end on a soundboard, and a pair of microphones hears the board. Nothing in it is a recording.\n\nPlay softly and the hammer stays on the strings longer, so the note is duller as well as quieter. Play hard and it is brighter, and the bass strings growl. Each note has up to three strings, a little out of tune with one another. Together they give the piano's two decays: a quick first fall, then a long quiet ring that beats slowly. The attack has a knock in it, because the hammer's blow also reaches the soundboard. Each note sounds where its strings meet the board, so the bass and the treble come from different places.\n\nThe instrument kit also has a piano, which is lighter on the processor and has an exciter, a part and a body that you can swap. Pick this kit when you want a piano that behaves like one.\n\nIts settings are what the piano is made of: the strings, the bridge and the soundboard. Changing one works the piano out again, which takes a moment and stops what is sounding. Its inputs are what is done as you play: the hammers, the sustain, the dampers and the levels. Several come in pairs, one for the bass end of the keyboard and one for the treble, and keys in between take a value between.\n\nWith the pedal down, every string in the piano is free, and the ones in tune with what you play ring along quietly: the halo around a pedalled note. The top keys have no dampers, as on a real grand, so they shimmer along all the time.\n\nThe first grand piano you add takes a moment to appear, while the piano is worked out.",
        inputs: &[
            ("pitch", PITCH),
            (
                "hammer speed",
                "How fast the hammer meets the strings at full velocity, in metres a second. 5 is the default, a hard blow. Raise it for a piano that can be played louder and brighter, lower it for a gentler one. A note takes it when it is struck.",
            ),
            (
                "velocity curve",
                "How the hammer's speed follows the velocity. The speed is the hammer speed times the velocity raised to this power. 2 is the default: half velocity gives a quarter of the speed, a moderate note. Lower values make soft playing louder, higher values make it softer.",
            ),
            (
                "bass hammer hardness",
                "How hard the hammers' felt is at the bass end of the keyboard, as a multiple of what each key has. 1 is the default. Higher is brighter with a sharper attack, like worn or hardened hammers. Lower is mellower, like new soft felt. Keys in between take a value between this and the treble's. A note takes it when it is struck.",
            ),
            (
                "treble hammer hardness",
                "How hard the hammers' felt is at the treble end, as a multiple of what each key has. 1 is the default. Raise it for a glassier top, lower it to take the edge off.",
            ),
            (
                "bass hammer mass",
                "How heavy the hammers are at the bass end, as a multiple of what each key has. 1 is the default. A heavier hammer stays on the strings longer, so the note is louder, rounder and duller. A lighter one is thinner and brighter. A note takes it when it is struck.",
            ),
            (
                "treble hammer mass",
                "How heavy the hammers are at the treble end, as a multiple of what each key has. 1 is the default. Heavier gives the top more body and less sparkle.",
            ),
            (
                "felt exponent",
                "How much the felt hardens as it is pressed, as a multiple of what each key has. 1 is the default. This sets how much the tone changes with how hard you play. Higher makes soft notes mellower and loud notes brighter, so the piano has a wider range of colour. Lower makes every dynamic sound more alike. A moderate blow stays about the same.",
            ),
            (
                "bass strike point",
                "Where the hammers strike along the string at the bass end, as a multiple of each key's own place. 1 is the default, about an eighth of the way along. Lower moves the hammer nearer the end of the string, for a thinner and more nasal tone. Higher moves it towards the middle, for a hollower tone.",
            ),
            (
                "treble strike point",
                "Where the hammers strike along the string at the treble end, as a multiple of each key's own place. 1 is the default, about a sixteenth of the way along at the top.",
            ),
            (
                "bass sustain",
                "How long the strings ring at the bass end, as a multiple of what the strings and soundboard give. 1 is the default. 2 rings twice as long, 0.5 half as long. A note takes it when it is struck.",
            ),
            (
                "treble sustain",
                "How long the strings ring at the treble end, as a multiple of what the strings and soundboard give. 1 is the default.",
            ),
            (
                "bass damped decay",
                "How long a note at the bass end takes to stop after its key comes up, in seconds. 0.3 is the default: a bass string is heavy and its damper takes a moment. A partial that does not move where the damper touches rings on a little, as on a real piano.",
            ),
            (
                "treble damped decay",
                "How long a note at the treble end takes to stop after its key comes up, in seconds. 0.08 is the default. Keys above the dampers' reach are not stopped at all.",
            ),
            ("level", "How loud the piano is, in dB."),
            (
                "bass level",
                "How much louder or quieter the bass end is, in dB, on top of the level. 0 is the default. With the treble level, this tilts the balance of the keyboard. A note takes it when it is struck.",
            ),
            (
                "treble level",
                "How much louder or quieter the treble end is, in dB, on top of the level. 0 is the default.",
            ),
            (
                "knock",
                "How much of the hammer's blow reaches the soundboard through the action and the case, in dB. 0 is the default. This is the thump in a piano's attack, most heard in the treble. Lower it for a cleaner attack; at -60 there is none.",
            ),
            (
                "knock tone",
                "How bright the knock and the key noise are, in hertz. 350 is the default, a dull thump, as the heavy case lets little else through. Higher lets more of the hammer's click through. A note takes it when it is struck.",
            ),
            (
                "longitudinal",
                "How much the strings' pull along their own length moves the soundboard, in dB. 0 is the default, which is subtle. It adds the metallic ring of bass strings struck hard, and grows quickly with how hard you play. Raised far, it beats against the notes' own overtones as a shimmer. At -60 there is none.",
            ),
            (
                "key noise",
                "How loud the keys are, in dB. 0 is the default. A key knocks on its bed as the note begins, harder for a harder note, and knocks again more softly as it comes back up with the damper. At -60 the keys are silent.",
            ),
            ("width", "How wide the microphones' picture is. 1 is as they hear it, 0 is mono, and 2 is twice as wide."),
            (
                "sympathetic level",
                "How loud the strings you did not play are, in dB. 0 is the default, as the physics has it. They ring with the notes you play wherever no damper holds them: every string while the pedal is down, and otherwise the strings of held keys and of the top keys, which have no dampers. At -60 they are silent.",
            ),
            (
                "direct",
                "How loud the sound is that comes straight from where each note's strings meet the soundboard, in dB. 0 is the default. This is what places each note between the two microphones: it reaches the nearer one sooner and louder. Raise it for a clearer, drier picture with each note in its own place. Lower it for a more blended one; at -60 only the soundboard's ringing is heard.",
            ),
        ],
        outputs: &[
            ("audio", "The piano, as its two microphones hear the soundboard: every note together."),
            (
                "strings",
                "Each note's strings alone, per voice: the force they put on the bridge, as sound, without the soundboard. It is thin and bright on its own. Use it to give the strings a body of your own.",
            ),
        ],
        settings: &[
            (
                "microphones",
                "Where the two microphones stand. Player is where the pianist sits, with the bass to the left. Close is just above the strings, with the most hammer. Audience is beside the piano, where a listener sits, with the whole instrument in the middle. These three are pairs of microphones close together and turned apart, so the picture is solid and sums well to mono. Wide is two microphones far apart over the two sides of the soundboard: the widest picture, but its two sides are often out of phase, so check it in mono.",
            ),
            (
                "piano",
                "Which piano this is, a whole number from 1 to 9999. Every number is a different instrument of the same make: each note's strings are out of tune with each other by different amounts, and its hammer meets them a little differently. Notes that ring long on one piano may be shorter on another. Try a few and keep the one you like.",
            ),
            (
                "unison detune",
                "How far the strings of one note are out of tune with each other, in cents. 1 is the default, a well-tuned piano: a tuner leaves about this much, because it makes notes ring longer. Each note draws its own amounts up to this. Near 0 every note is very pure and dies away sooner. At 3 or 4 the piano beats and sounds tired; higher is a honky-tonk piano.",
            ),
            (
                "string stiffness",
                "How stiff the strings are, as a multiple of what the scale gives. 1 is the default. Stiff strings have sharp overtones, which is the slightly bell-like colour of a piano, strongest at the top and in a small piano's bass. At 0 every overtone is exact, like a harp. Higher is more metallic, like an upright or a toy piano. The stretch tuning follows it.",
            ),
            (
                "string loss",
                "How quickly the strings lose their sound by themselves, as a multiple of the default. This is how fast a note's long quiet ring dies away, after its first sound has gone into the soundboard. Lower rings on for longer, higher is drier.",
            ),
            (
                "string top loss",
                "How much faster the strings' high overtones die than their low ones, as a multiple of the default. Higher makes a held note grow mellow sooner. Lower keeps it bright as it rings.",
            ),
            (
                "unison unevenness",
                "How unevenly a hammer strikes the strings of one note, as a multiple of the default. This sets how loud a note's long quiet ring is beside its first sound. At 0 every note has a clean first sound and almost no ring after it. Higher gives more of the after-ring, and more slow movement inside a held note.",
            ),
            (
                "stretch tuning",
                "On by default. A stiff string's overtones are sharp, so a tuner tunes the treble a little sharp and the bass a little flat to make octaves sound in tune. Off, every key is in equal temperament, which matches other instruments exactly but makes the piano's own octaves beat.",
            ),
            (
                "sympathetic",
                "On by default. The strings you did not play ring along with the ones you did, wherever no damper holds them: the halo under the pedal. Off, they are not there, which is lighter on the processor.",
            ),
            (
                "dampers to",
                "The highest key that has a damper. E 6 is the default, as on most grands. Keys above it ring on after you let go.",
            ),
            (
                "bridge mobility",
                "How easily the bridge moves under the strings, as a multiple of the default. This is how fast a note gives its sound to the soundboard. Higher makes notes louder at first and quicker to fall, a more percussive piano. Lower makes them quieter at first and longer, a more singing one. Sustain changes how long everything rings; this changes the shape.",
            ),
            (
                "bridge across",
                "How easily the bridge moves sideways, beside up and down, from 0.05 to 1. 0.15 is the default. A string also swings sideways, and this is how fast that part of its sound is taken. Lower gives the treble a longer quiet ring after each note. Higher makes treble notes stop more cleanly.",
            ),
            (
                "bridge stiffens from",
                "The frequency above which the bridge holds the soundboard stiller, in hertz. 800 is the default. Above it the strings' sound reaches the board less and less, so overtones up there are quieter and ring longer. Lower makes a darker, longer-ringing treble. Higher makes a brighter one that dies sooner.",
            ),
            (
                "bridge evenness",
                "How alike the notes are in how long they ring, from 0 to 1. 0.5 is the default. A soundboard has its own resonances, and a note that falls on one loses its sound much faster than its neighbour. At 0 that is left as it is, and every note has a strong character of its own. At 1 every note rings as the average does, an even and well-regulated piano.",
            ),
            (
                "soundboard modes",
                "How many resonances the soundboard has, from 64 to 1024. 512 is the default and reaches about 10 kHz. Fewer is lighter on the processor and duller.",
            ),
            (
                "soundboard size",
                "How large the soundboard is, as a multiple of a grand's, from 0.5 to 2. 1 is the default, 1.4 by 1.45 metres. A larger board has lower and closer resonances, for a deeper and smoother piano. A smaller one is boxier, like an upright or a baby grand.",
            ),
            (
                "soundboard stiffness",
                "How stiff the soundboard is, as a multiple of the default. A stiffer board has higher resonances and moves less under the strings, so notes ring longer and sound brighter and thinner. A softer one is warmer and takes the strings' sound faster.",
            ),
            (
                "soundboard ribs",
                "How much stiffer the soundboard is along its ribs than between them, as a multiple of the default, from 0.1 to 4. Strong ribs let the board give its low notes to the air, so the bass and middle are fuller. At 0.1 the board is nearly as stiff one way as the other, and the piano is thin and bright.",
            ),
            (
                "soundboard mass",
                "How heavy the soundboard is, as a multiple of the default. A heavier board moves less under the strings and has lower resonances: notes are quieter and ring longer. A lighter one is louder and quicker.",
            ),
            (
                "soundboard loss",
                "How quickly the soundboard itself stops ringing, as a multiple of the default. Lower leaves a longer woody ring after each attack, and makes notes differ more from each other. Higher is drier and more even.",
            ),
            (
                "soundboard low cut",
                "The frequency below which the soundboard gives less and less sound to the air, in hertz. 100 is the default: a real board is too small to push out its lowest notes, so a grand's bottom octave is heard mostly by its overtones. Lower it for more weight in the bass, raise it for a lighter one.",
            ),
            (
                "auto gain",
                "Keeps the piano at about the same loudness whatever you change. On is the default. Each time a setting changes, the new piano is played silently for half a second and its level is set to match the standard one, so a smaller board, more loss, an easier bridge, or other microphones change the sound and not the volume. A faster, heavier, or harder hammer is likewise made up for note by note, so the hammer inputs change the tone and how hard you play still changes the loudness. The level, knock, key noise, and direct inputs are left alone and are yours to set. Off, the piano is as loud as its physics makes it.",
            ),
            (
                "soundboard air loss",
                "How much the soundboard is quietened by the air it moves, as a multiple of the default, from 0 to 4. The resonances that send the most sound into the air are the ones the air stops soonest, which keeps any one of them from ringing over the rest. Lower lets the board's loudest resonances ring longer and stand out more. Higher makes the board drier, and the treble a little duller.",
            ),
            (
                "soundboard evenness",
                "How alike the soundboard's resonances are in loudness, from 0 to 1. 0.75 is the default. A real board's ribs, bridges, and curved rim scatter its vibration, so no one resonance is much louder than its neighbours. At 0 the board is a bare flat rectangle, which has a few very loud resonances, the strongest near 500 Hz, heard as a hollow knock on every attack and a ring on notes near them. At 1 every resonance is as loud as those around it, the smoothest piano.",
            ),
            (
                "microphone spread",
                "How wide the soundboard's own ringing is between the two microphones, from 0 to 1. 0.5 is the default. At 0 both microphones hear the board alike, and only the direct sound places each note. Higher makes the body of the sound wider. It does not apply to the wide microphones, which hear the board as it is.",
            ),
        ],
    },
    About {
        name: "instrument",
        text: "It is a whole acoustic instrument in one module: for each note an exciter acts on a part, and every note is heard through one shared body. The exciters are a felt hammer, a round hammer, a pluck, a bow, a reed, and a jet of air. The parts are strings; a set of modes shaped as a bar, a tine, a drum skin, a plate, a string, or a closed tube; or a bore. The body is a plate soundboard, a piano's soundboard, or nothing, with a bank of sympathetic strings if you want one.\n\nIt starts as a piano, and the list also offers it ready-made as a marimba, a clarinet, a flute, a pan flute, and a bowed string. Any exciter works on any part, so a reed can blow a bar or a bow scrape a drum skin, and you hear whatever the physics gives.\n\nWhatever changes across the keyboard comes as a pair, one number at A0 and one at C8, with the keys between following a line from one to the other: so the bass can have heavy, dull strings that ring for seconds and the treble light, bright ones that stop. The kit measures itself and evens out its own loudness across the keys, so its level pair is only your tilt on top.\n\nInside, it is the physical modules (mallet, string, resonator, tube, breath and bow) with the same arithmetic, already wired, plus the shared body they cannot have on their own; its bowed string can also be bowed at a point along it, which the bow module cannot do. Build from the separate modules instead when you want to patch something between the parts.",
        inputs: &[
            ("pitch", PITCH),
            (
                "bass hardness",
                "How hard the hammer is at the bass end, in hertz, as the mallet's hardness: higher is brighter. 150 is a soft bass hammer.",
            ),
            ("treble hardness", "How hard the hammer is at the treble end, in hertz. 9000 is a hard treble hammer."),
            (
                "dynamics",
                "How much softer the softest note is than the hardest, in dB. At 0 every note is alike in loudness.",
            ),
            (
                "stiffening",
                "How much softer the hammer is for the softest note than the hardest, in octaves of hardness, as felt hardens the further it is pressed. This is what makes loud notes brighter.",
            ),
            ("noise", "How much of the blow is noise, from 0 to 1: the rasp of the felt."),
            (
                "bass give",
                "How far the string moves the felt at the bass end: 0 for a string that does not move, 1 as the string is.",
            ),
            (
                "treble give",
                "How far the string moves the felt at the treble end. A piano's light treble strings give more, which chops the blow into bumps and brightens it.",
            ),
            (
                "bounce time",
                "How long after the blow the hammer falls back onto the string, in seconds, for the hardest note. At 0 it does not bounce.",
            ),
            (
                "bounciness",
                "How much each bounce keeps of the one before, from 0 to 0.95. Does nothing at a bounce time of 0.",
            ),
            (
                "pressure",
                "How hard the reed or jet is blown, where 1 shuts the reed. A reed speaks from about 0.5 and chokes above 1, and a jet likewise.",
            ),
            (
                "jet",
                "How long the air takes to cross from the mouth to the edge, as a share of the note's period. A half rings truest; much below 0.35 the flute jumps the octave. Blowing harder shortens it, sharpening the note a little, as a flute's does.",
            ),
            (
                "jet offset",
                "How far from the edge the jet rests, from 0 to 1. On the edge, at 0, only the odd harmonics sound, hollow like a pan flute; off it, the even ones come in, like a concert flute. 0.1 for the pan flute, 0.2 for the flute; much further and the note thins and stops.",
            ),
            (
                "jet cutoff",
                "How far up the jet follows the bore, in multiples of the note. At 1 the tone is rounder, with the even harmonics ringing; at 16 it is hollow and bright. 1 for the flute, 16 for the pan flute.",
            ),
            (
                "velocity",
                "How fast the bow moves: faster is louder, and wants more force with it. 0.2 at a force of 0.9 sings and settles soonest; 0.15 at 0.5 sings more gently; too fast for its force whistles on a harmonic.",
            ),
            (
                "force",
                "How hard the bow presses, from 0 to 1. Harder is rougher. Too light for the bow's speed whistles on a harmonic; too heavy for a string whose top rings long squeals.",
            ),
            (
                "detune",
                "How far the outermost strings of a note are from its pitch, in semitones, either side: a piano's strings a few cents apart beat slowly against one another.",
            ),
            (
                "bass stiffness",
                "How stiff the strings are at the bass end, which tunes their upper partials sharp. 0.0001 is a piano's bass.",
            ),
            (
                "treble stiffness",
                "How stiff the strings are at the treble end. 0.01 is a piano's top, whose short, thick strings are the stiffest.",
            ),
            (
                "bass decay",
                "How long a string at the bass end rings with the key held, in seconds, until it has faded by 60 dB. 12 is a piano's bass.",
            ),
            (
                "treble decay",
                "How long a string at the treble end rings, in seconds. A piano's top notes last about a second.",
            ),
            (
                "bass top decay",
                "How long the highs around 4 kHz last at the bass end, in seconds, never longer than the decay: the brightness dies before the body.",
            ),
            ("treble top decay", "How long the highs around 4 kHz last at the treble end, in seconds."),
            (
                "bass prompt decay",
                "How fast a note's strings fall at first, while they still move together, at the bass end, in seconds to fade by 60 dB. As they drift apart they ring on for the decay, so a piano note falls fast and then slowly. At or above the decay there is no fast fall.",
            ),
            ("treble prompt decay", "The same at the treble end."),
            (
                "bass strike point",
                "Where along the part it is struck at the bass end, from 0 to 1; partials with a still point there are not heard. A piano is struck about an eighth of the way along; for strings, 0 strikes the string as a whole. A bow plays at this point from the bridge: nearer the bridge is brighter and wants more force.",
            ),
            (
                "treble strike point",
                "Where along the part it is struck at the treble end, from 0 to 1. A piano's treble is struck nearer the end than its bass.",
            ),
            ("bass pickup point", "Where along a part of modes it is heard at the bass end, from 0 to 1."),
            ("treble pickup point", "Where along a part of modes it is heard at the treble end, from 0 to 1."),
            (
                "bass bell",
                "The bore's bell at the bass end, in hertz: higher is brighter and thinner. 1500 is a clarinet's, 3000 a flute's.",
            ),
            ("treble bell", "The bore's bell at the treble end, in hertz."),
            (
                "bass level",
                "How loud the part is at the bass end, in dB. Strings are evened across the keyboard already, and this tilts that.",
            ),
            ("treble level", "How loud the part is at the treble end, in dB."),
            (
                "knock",
                "How loud the knock of the hammer and key is at each note, in dB: a low thud and a breath of noise, softer for a softer note. -60 is none; the piano has -18.",
            ),
            (
                "damper noise",
                "How loud the dampers' fall is as a key is let go, in dB: a soft, low thump. -60 is none.",
            ),
            (
                "tube level",
                "How loud each note's tube is beside its part, in dB. At 0, once it rings up, it about doubles the note's fundamental.",
            ),
            (
                "after-sound",
                "How loud the strings' other way of moving is struck, in dB under the blow: a string swings across the soundboard as well as toward it, and that way rings on long after the strings together have died, carrying the note on as a piano's does. -60 is none; -20 to -25 is a grand's treble.",
            ),
            (
                "bridge unevenness",
                "How unevenly the bridge yields over frequency, from 0 to 0.95. At 0 the bridge draws every partial of a note's strings off alike, so they all fade at one rate; above, each partial fades at a rate of its own, as on a piano, whose soundboard answers some frequencies more than others, differently on every key. 0.5 lets one partial fade three times as fast as another.",
            ),
            (
                "damper point",
                "Where along the strings the dampers press, from 0 to 0.5 of their length. At 0 a damper stops every partial alike; above, it stops each by how far the string moves under it, so a partial with a still point there rings on softly after the key is let go, as on a piano. 0.12 is near a grand's.",
            ),
            (
                "tube decay",
                "How long a tube rings, in seconds, until it has faded by 60 dB, which is also how slowly it rings up: a quarter of a second blooms just after the stroke.",
            ),
            (
                "bass damped decay",
                "How long a string at the bass end rings once its damper comes down, in seconds, never longer than the decay. The damper comes down when the key is let go with the pedal up.",
            ),
            (
                "treble damped decay",
                "How long a string at the treble end rings once its damper comes down, in seconds.",
            ),
            (
                "width",
                "How far the keys are spread across the stereo field, from 0, mono, to 1: bass on the left and treble on the right, as a piano sounds from the keyboard.",
            ),
            (
                "spacing",
                "How late a note reaches the far side, in seconds, up to 0.002, as spaced microphones over a piano hear it: the bass late on the right and the treble on the left. This places notes far more clearly than the width alone. 0 is none. It does not apply to the soundboard.",
            ),
            (
                "soundboard frequency",
                "The soundboard's lowest resonance, in hertz. A piano's board resonates from about 80 Hz up.",
            ),
            (
                "soundboard decay",
                "How long the soundboard rings, in seconds, until it has faded by 60 dB; short, as a board is heavy and damped.",
            ),
            (
                "soundboard top decay",
                "How long the soundboard's highs around 4 kHz last, in seconds, never longer than its decay.",
            ),
            (
                "soundboard strike point",
                "Where along the soundboard the strings drive it, from 0 to 1, as the resonator's strike point.",
            ),
            ("soundboard pickup point", "Where along the soundboard it is heard, from 0 to 1."),
            (
                "soundboard level",
                "How loud the soundboard is beside the strings, in dB. At 0 it is as loud as they are; the strings carry the attack, so the board usually sits under them.",
            ),
            (
                "soundboard strings level",
                "How loud the part itself is in the audio output beside the soundboard, in dB: 0 as it comes, -60 not heard, so the instrument is heard through its soundboard alone, as a real one is. The bowed string starts so, its body taking the edge off the bow. The strings output is unaffected.",
            ),
            (
                "sympathetic level",
                "How loud the sympathetic strings are beside the notes that ring them, in dB. At 0 with the pedal down they are a full halo, about as loud as the notes; -6 is lighter, and -20 hardly there. With the pedal up they are much quieter.",
            ),
            (
                "soundboard width",
                "How different the board sounds on the two sides, from 0, the same, to 1, alike in the bass and apart in the treble, as two ears hear a large board.",
            ),
            (
                "soundboard coincidence",
                "Where the board's sound starts to fall away, in hertz, from 200 to 8000: level below it, falling 6 dB an octave above. About 1500 for a spruce board.",
            ),
        ],
        outputs: &[
            ("audio", "The instrument: the strings and the soundboard together, every note summed."),
            (
                "strings",
                "The strings alone, every note summed, without the soundboard: for a body of your own, or none.",
            ),
            (
                "voice",
                "Each note's strings on their own, per voice: for a filter or an EQ that follows the key, applied to each note before the voice sum. Summed over the voices it is the strings output.",
            ),
            (
                "body",
                "The soundboard and the sympathetic strings alone, every note summed: alongside the voice output, the rest of the instrument.",
            ),
        ],
        settings: &[
            (
                "preset",
                "What the kit starts as, every setting and number with it: a piano, felt hammers on strings under a soundboard; a marimba, yarn mallets on bars; a clarinet, a reed on a closed bore; a flute, a jet across an open bore; a pan flute, the same jet nearer its edge, hollow like a square wave; or a bowed string. Choosing one starts afresh.",
            ),
            (
                "exciter",
                "What acts on the part. Felt hammer is a piano's, feeling the string it strikes. Round hammer is a smooth pulse, a stick or yarn mallet. Pluck is bright, like a plectrum. Bow drags across the part while the key is held. Reed and jet blow while the key is held, a clarinet's and a flute's, and overblow by themselves when pushed harder.",
            ),
            (
                "part",
                "What the exciter acts on for each note. Strings are one to three piano-like strings with a damper. The parts of modes are the resonator's: a bar like a marimba's, a tine like an electric piano's, a membrane, a plate, a string of modes, or a closed tube. A bore is a blown tube, heard from its bell.",
            ),
            (
                "mouth",
                "Closed, as a reed closes it, the bore plays the odd harmonics an octave low, like a clarinet. Open, as a flute's mouth is, it plays every harmonic.",
            ),
            ("part modes", "How many modes a part of modes has, from 1. 24 is plenty for a bar."),
            ("part aspect", "A plate's length over its width, from 1 to 16."),
            (
                "strings",
                "The most strings a note has, from 1 to 3. A piano has three in its treble; a harpsichord or a harp has one.",
            ),
            (
                "two strings from",
                "The key from which notes have two strings, where the most allows. A piano's lowest notes have one string, then two, then three.",
            ),
            ("three strings from", "The key from which notes have three strings, where the most allows."),
            (
                "dampers to",
                "The highest key with a damper. Strings above it ring until they die away whatever the key does, as a piano's top two octaves do.",
            ),
            (
                "body",
                "What every note is heard through. Plate is a simple soundboard. None leaves the strings as they are. Board is a piano's full soundboard, wide in the treble, meant to be heard alone with the strings level at -60.",
            ),
            (
                "soundboard modes",
                "How many modes the soundboard has, from 1. More is fuller and costs more; 48 is plenty for a piano.",
            ),
            ("soundboard aspect", "The soundboard's length over its width, from 1, a square, to 16."),
            (
                "tubes",
                "On, each note has a tube under it tuned to the note, as a marimba's bars have, which takes up the fundamental and gives it back fuller and a little later. No preset has them on.",
            ),
            (
                "sympathetic",
                "On, every key's string rings in sympathy with what is played, as a piano's do: free while its key is held, while the pedal is down, or above the dampers, and damped otherwise. It costs a little more with the pedal down.",
            ),
            (
                "sympathetic modes",
                "How many modes each sympathetic string has, from 1 to 64. 8 is plenty for the halo; more is brighter and costs more.",
            ),
        ],
    },
    About {
        name: "combinator (Surge XT)",
        text: "It ring modulates two sounds, or combines them in any of the other modes of Surge XT's combinator, which sits between two of a scene's oscillators. Ring modulation multiplies the two sounds, giving their sum and difference frequencies: the clangorous, bell-like sound of a ring modulator.\n\nThe other modes build their result from minimums, maximums, sums, and differences instead, harsher and buzzier mixtures. Continuous XOR is like an exclusive or of the two signs, and the gradient modes are Surge's scale-invariant linear modulations: turn both sounds up by half and the result goes up by half, where a ring modulator's product would more than double. It works at twice the sample rate, so the new frequencies don't fold back. Use it to recreate a Surge patch's Ring Modulation 1x2 or 2x3.",
        inputs: &[
            ("audio 1", "The first sound: Surge's oscillator 1 for ring 1x2, or 2 for ring 2x3."),
            (
                "audio 2",
                "The second sound: Surge's oscillator 2 for ring 1x2, or 3 for ring 2x3. Apart from ring modulation, the modes treat the two differently.",
            ),
            (
                "level",
                "How loud the result is, as a multiplier, 0 to 1: Surge's ring modulation volume cubed, so 1 is 0 dB.",
            ),
        ],
        outputs: &[("audio", "The two sounds combined.")],
        settings: &[(
            "mode",
            "How the two are combined, Surge's combinator modes in its order: ring modulation, continuous XOR, the six modes of 4 gradients (modes 3 and 4 are Surge's older ones, kept for old patches, and 5 and 6 their corrections), and the five of 9 gradients.",
        )],
    },
    About {
        name: "noise (Surge XT)",
        text: "It is the noise source in a Surge XT scene's mixer, with both its generators. The colour runs from red, dark and rumbling, through white to violet, thin and hissing. The legacy generator is Surge's from before version 1.4, a rough filtered noise; the tilt generator, Surge's newer one, tilts white noise smoothly by up to 6 dB an octave either way. It plays a fresh noise for each voice, and the same noise each time a patch is rendered.\n\nReach for it when recreating a Surge patch, or when you want a colour between the noise module's three.",
        inputs: &[
            ("colour", "The noise's colour, -1 to 1: red at -1, white at 0, violet at 1, as Surge's Noise Color."),
            ("level", "How loud the noise is, as a multiplier, 0 to 1: Surge's noise volume cubed, so 1 is 0 dB."),
        ],
        outputs: &[("audio", "The noise.")],
        settings: &[
            (
                "generator",
                "Legacy, Surge's noise from before version 1.4, or tilt, its newer one, whose colour is a smooth slope. Legacy to begin with, as Surge's default is.",
            ),
            (
                "stereo",
                "On, each side is a noise of its own, as Surge's stereo noise in its Wide filter configuration; off, both sides are the same. In stereo the tilt noise fades in over the first hundredth of a second, as Surge's does. Off to begin with.",
            ),
        ],
    },
    About {
        name: "low cut (Surge XT)",
        text: "It takes away rumble and mud below its frequency with one to four gentle high passes, one after another, for 12 to 48 dB an octave. It is Surge XT's scene high pass, the low cut on a scene's output after its voices are summed.\n\nIt runs once on the whole summed sound, not once per voice, as Surge's does. Use it to recreate a Surge patch's Highpass, or as a simple low cut.",
        inputs: &[
            ("audio", "The sound to be cut."),
            (
                "frequency",
                "Where the cut begins, in hertz, from 6.88 to 1046.5 as Surge's Highpass. Each high pass is 8 dB down there.",
            ),
        ],
        outputs: &[("audio", "The sound without its lows.")],
        settings: &[(
            "slope",
            "How steeply the lows fall away: 12, 24, 36, or 48 dB an octave, one high pass more for each step, as Surge's slope menu.",
        )],
    },
    About {
        name: "hard clip (Surge XT)",
        text: "It holds every sample within a limit, and does nothing else to the sound: Surge XT's hard clip, from the end of a scene and of the whole synth. At +18 dBFS it only catches what has gone far too loud; at 0 dBFS it clips anything above full level flat.\n\nIt isn't oversampled or antialiased, which is the point: it clips exactly as Surge does, where the distortion's hard clipper is smoothed. That makes it right for recreating a Surge patch, or as a plain safety clip.",
        inputs: &[("audio", "The sound to be held within the limit.")],
        outputs: &[("audio", "The sound, clipped.")],
        settings: &[(
            "level",
            "Where it clips: +18 dBFS, a level of 8, as Surge's scenes and master do by default, or 0 dBFS, a level of 1.",
        )],
    },
];
