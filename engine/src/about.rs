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
            "Syncs every module it applies to to the host's tempo, as if each had its own tempo sync on. At 120 BPM nothing changes. The multiplier still applies on top.",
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
    // An oscillator's ratio and linear pitch (engine/src/tuned.rs) are the same in every kind
    // that has them; a kind with a ratio of its own calls this one the pitch ratio.
    if which == Part::Input
        && let Some(about) = tuned(part)
        && of(name).is_none_or(|own| !own.inputs.iter().any(|(own, _)| *own == part))
    {
        return Some(about);
    }
    // The code module's ports are its variables, named by the player.
    if name == "DSP code" && which == Part::Input && part == crate::modules::CodeModule::INSPECTOR_RESET {
        return Some(
            "Hidden. The inspector uses it to reset a watched variable's statistics, and sets its value again each time.",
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

const QUANTIZE: &str = "Which pitches the pitch spread can move grains to, counted up from each grain's own pitch. Off: anywhere within the spread. Otherwise, only to the allowed pitches within the spread, each equally likely: every semitone, the octaves, the octaves and fifths, one of the seven modes, a pentatonic, or harmonic or melodic minor. Custom is your own scale: you tick the semitones of each octave one by one, from four octaves down to four octaves up. It starts as a copy of the choice that was selected before it, and Copy octave to all copies the octave the cursor is in to the other octaves. Only the octaves the pitch spread reaches are shown. The pitch input is never quantized, so it can still be used for vibrato or tuning.";
const SEMITONE: &str = "In a custom scale, whether grains can be moved to this semitone of this octave. Octave 0 is the grain's own octave, 1 is the octave above, and -1 is the octave below.";

const CODE_INPUT: &str = "One of the code's variables, declared as an input. The code reads whatever is connected here by the variable's name, unchanged.";
const CODE_OUTPUT: &str = "One of the code's variables, declared as an output. It outputs the value the code assigns to the variable at each sample. For sound that is from -1 to 1, but the value isn't clamped.";

/// An oscillator's ratio and linear pitch (engine/src/tuned.rs), described once for every kind
/// that has them.
fn tuned(part: &str) -> Option<&'static str> {
    match part {
        crate::tuned::RATIO | crate::tuned::PITCH_RATIO => Some(
            "Multiplies the oscillator's frequency. 1 leaves it unchanged, 2 is an octave up, 3 is an octave and a fifth up, and 0.5 is an octave down. Whole numbers give the harmonics of the note, which is what FM ratios are. It applies after the pitch, and to the frequency when key tracking is 0.",
        ),
        crate::tuned::LINEAR => Some(
            "Adds this many hertz to the oscillator's frequency, after the pitch and the ratio. Unlike the pitch, which moves by more hertz the higher the note, this moves every note by the same number of hertz, so two oscillators detuned with it beat at the same speed all over the keyboard. 0 leaves the frequency unchanged.",
        ),
        _ => None,
    }
}

/// The minimixer's inputs (engine/src/minimixer.rs), which every module that makes or works on
/// sound has, described once for all of them.
fn minimixer(part: &str) -> Option<&'static str> {
    Some(match part.strip_prefix("minimixer ")? {
        "input amplitude" => {
            "How much of the sound goes into the module, as a plain multiplier: 1 is unchanged and 0 is nothing. It's part of the minimixer, which every module that makes or processes sound has, so you don't need a gain before the module. For a distortion or a saturating filter, this sets how hard it is driven."
        }
        "input dB" => {
            "How loud the sound going into the module is, in dB, on top of the input amplitude. 0 leaves it unchanged. For a distortion or a saturating filter, this is the drive. With auto gain on, the module's output is as loud as the sound before it, no matter how hard it is driven."
        }
        "input pan" => {
            "Moves the sound going into the module to the left or the right by turning the other side down, like the pan module. 0 leaves both sides unchanged. Useful for placing a sound inside a stereo reverb or delay."
        }
        "dry amplitude" => {
            "How much of the incoming sound passes around the module and is mixed with the module's output, as a plain multiplier. The default is 0, no dry. The dry signal is taken before the input's gain, so driving the module harder does not make the dry louder. It is also delayed to match the module's latency, so the two never comb-filter."
        }
        "dry dB" => {
            "How loud the dry signal is, in dB, on top of the dry amplitude. The dry amplitude must be above 0 for any dry signal to be heard."
        }
        "wet amplitude" => {
            "How much of the module's own output is heard, as a plain multiplier: 1 is all of it, and 0 is none, which leaves only the dry signal."
        }
        "wet dB" => "How loud the module's own output is, in dB, on top of the wet amplitude.",
        "auto gain" => {
            "Whether the module's output is kept as loud as the sound coming into it, measured before the input's gain. Then drive, resonance, or a different shape changes the tone but not the level. The options are off, measured, and static. Off is the default. Measured works like a loudness meter: it measures the last 50 milliseconds and turns the sound up or down by at most 24 dB. It softens the dynamics a distortion adds. Static does not measure anything: it reverses the input's gain. On the distortion, the shaper table, the pickup, and the bit crusher, it also calculates from the curve how loud a sine at half of full scale comes out at the current drive, and compensates for the difference. So the drive changes the tone, and the dynamics are kept."
        }
        "output amplitude" => {
            "How much of the module's sound, dry and wet together, goes on to whatever it is connected to, as a plain multiplier: 1 is unchanged and 0 is silence. An envelope connected here shapes the module's sound, the same as it would through a gain module after it."
        }
        "output dB" => "How loud the module's sound is, in dB, on top of the output amplitude. 0 leaves it unchanged.",
        "output pan" => {
            "Moves the module's sound to the left or the right by turning the other side down, like the pan module. 0 leaves both sides unchanged."
        }
        _ => return None,
    })
}

/// What Twist's four controls do in each of its engines, in the engine's order: harmonics,
/// timbre, morph, and aux mix, each said where the controller calls it by its engine's label
/// (Rory, 6 November 2026; the meanings from dsp/src/plaits/engines).
macro_rules! aux {
    ($what:literal) => {
        concat!($what, " With aux mode on mix, how much of the sound is AUX rather than the main output: 0 is all main and 1 is all AUX. With aux mode on pan, the two are panned apart: at 0 AUX is on the left and the main output is on the right, at 1 they are swapped, and at 0.5 both are in the middle.")
    };
}
pub const TWIST: [[&str; 4]; 16] = [
    [
        "How far the saw is detuned from the square. There is no detune at the middle. Above the middle it is detuned up, and below the middle down, by a fifth, an octave, an octave and a fifth, and two octaves, gliding between them.",
        "The square's shape: silent at 0, then a thin pulse, a full square at the middle, then hard-synced higher and higher towards 1.",
        "The saw's shape: a triangle at 0, a saw by the middle, then a saw with a notch that widens towards 1 until the wave is nearly gone.",
        aux!(
            "AUX here is a hard-synced wave, to contrast with the main sound. Square shape sets its sync and saw shape sets its shape."
        ),
    ],
    [
        "Which curve the waveshaper uses. It blends across five curves from 0 to 1, and each one bends the wave into a different set of harmonics.",
        "How hard the wavefolder folds: not at all at 0, rising to dense, metallic folding at 1.",
        "How asymmetrical the wave is before it is shaped: a symmetrical triangle at 0, leaning further towards a ramp as it rises, which adds even harmonics.",
        aux!("AUX here is a sine, crossfaded into a second folder as fold rises. It is smoother and more hollow."),
    ],
    [
        "The ratio of the modulator's frequency to the carrier's, starting from an octave below. It stays still on the ratios that sound in tune, with slightly detuned ratios next to some of them. Between them it glides through the inharmonic, bell-like ratios.",
        "How deep the modulation is: a pure sine at 0, getting brighter towards 1.",
        "Feedback from the sound back into the modulator. There is none at the middle. Below the middle it bends the modulator's frequency, which sounds chaotic and noisy. Above the middle it bends the modulator's phase, which sounds rough and buzzy.",
        aux!("AUX here is a sub-oscillator an octave below, modulated by the carrier."),
    ],
    [
        "The ratio of the second formant to the first, from two octaves below to two octaves above. Below the middle, the wave underneath the formants also bleeds through. For AUX, it chooses the filter type.",
        "Where the formants are, from low and dark at 0 to high and bright at 1. This is the main sound's vowel.",
        "The width and shape of the formants, which changes how vocal or how buzzy they sound.",
        aux!(
            "AUX here is a phase-distortion formant, like a resonant filter swept over a wave. Ratio sets its filter type and formant sets its frequency."
        ),
    ],
    [
        "How many bumps the spectrum has besides its peak, from one smooth peak at 0 to a comb of bumps at 1.",
        "Which harmonic is loudest, which is where the peak is: low and dark at 0, up to the 24th harmonic, bright and glassy, at 1.",
        "How narrow the peak is, from wide and flat at 0, covering many harmonics, to a sharp peak on a few harmonics at 1.",
        aux!("AUX here is the eight harmonics of a drawbar organ, with their levels set by the same peak."),
    ],
    [
        "Which bank of waves plays, gliding from bank to bank. The further past the middle, the more the waves snap from one to the next instead of gliding.",
        "The position across the bank's grid of waves, in one direction.",
        "The position across the bank's grid of waves, in the other direction.",
        aux!("AUX here is the same wave at 5 bits, lo-fi and gritty."),
    ],
    [
        "Which chord. From 0 to 1: the octave, the fifth, sus4, minor, minor 7th, minor 9th, minor 11th, 6/9, major 9th, major 7th and major.",
        "Its inversion: as it rises, the notes of the chord move up an octave one by one, across five voices.",
        "What plays the chord. Up to the middle, it's a blend of string-machine waves at different octaves, which sounds organ-like. Past the middle, it's a sweep through a small wavetable.",
        aux!("AUX here is only the chord's root."),
    ],
    [
        "What speaks. Up to about a sixth of the way, simple formant vowels. Up to a third, the SAM speech synthesiser. Then LPC vowels and consonants, then five banks of words from Texas Instruments' speaking toys.",
        "The species: it moves the formants from deep, like a giant, at 0, to high, like a chipmunk, at 1, without changing the pitch.",
        "Which vowel, phoneme or word. With the LPG off, it is the position within the word, so moving it scrubs through the speech.",
        aux!("AUX here is the raw voice before its formants, or SAM's."),
    ],
    [
        "How far each grain's pitch is randomly detuned from the note, from unison at 0 to wide clouds at 1.",
        "How dense the grains are, from a few sparse blips at 0 to a constant swarm at 1.",
        "How long each grain is, from short clicks at 0 to long grains that overlap into a smooth, drifting supersaw at 1.",
        aux!("AUX here is the same swarm made of sines."),
    ],
    [
        "The filter's type, from a low pass at 0 through a band pass at the middle to a high pass at 1. For AUX, it sets how far apart its two band passes are.",
        "How fast the noise is clocked, from a slow, stepped rumble at 0 to a fine white hiss at 1.",
        "The filter's resonance, from none at 0 to a whistling ring at the note's pitch at 1.",
        aux!("AUX here is two band passes, spaced apart by type."),
    ],
    [
        "How far each click's band pass is randomly tuned from the note, from all at the note at 0 to scattered over up to four octaves at 1.",
        "How dense the clicks are, from sparse ticks at 0 to a dense crackle at 1.",
        "How the clicks ring. Below the middle, they are smeared through a diffuser into a reverberant haze, more so the lower it goes. Above the middle, they pass through more and more resonant band passes, so they are pitched and ringing.",
        aux!("AUX here is the raw clicks."),
    ],
    [
        "How inharmonic the string is, from a plucked string at 0 to stiff, metallic and bell-like at 1.",
        "How bright the strike is, and with the LPG off, how dense the dust that excites the string is.",
        "How long it rings, from a short damped pluck at 0 to a long ring at 1.",
        aux!("AUX here is only the signal that strikes the string."),
    ],
    [
        "What the body is made of, from soft and wooden at 0 to glassy and metallic at 1. Its modes get less and less in tune with each other.",
        "How bright the strike is, and with the LPG off, how dense the dust that excites the body is.",
        "How long it rings, from a dull knock at 0 to a long, ringing bell at 1.",
        aux!("AUX here is only the signal that strikes the body."),
    ],
    [
        "The attack. Up to a quarter, it adds more pitch sweep for punch. From there to the middle, the drum also bends its own pitch. Above the middle, it adds overdrive.",
        "How bright the drum is: the tone of its resonator.",
        "How long it rings, from a short thump at 0 to a long boom at 1.",
        aux!("AUX here is a second, more synthetic kick, in the style of the 909's."),
    ],
    [
        "The balance between the drum's tone and its snappy noise: all tone at 0 and all noise at 1.",
        "The balance between the drum's modes, which sets the tone of its body.",
        "How long it rings, from short at 0 to long at 1.",
        aux!("AUX here is a second, more synthetic snare, in the style of the 909's."),
    ],
    [
        "The balance between the metallic sound of the hat's square waves and noise: all metal at 0 and all noise at 1.",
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
const SKIP_UNHEARD: &str = "On by default. If none of a partial's copies could be heard, because they would all be at or above half the sample rate, the partial uses no slots. That leaves the slots for partials that can be heard. It matters when the list isn't in rising order, such as after a merge, a ratio formula that falls, or resynthesis. Turn it off when something later in the chain lowers frequencies again.";

const AUTOSTACK_ABOUT: &str = "How many copies of this module are chained one after another. At 1 it's just the module. All copies share the same settings, inputs and modulations, so eight all-pass filters or four filters are still one module to edit. The module's minimixer and bypass wrap the whole chain, and its latency is the sum of all the copies'. Changing the count resets the module to silence.";
const TEMPO_SYNC_ABOUT: &str = "Whether the module follows the host's tempo. When on, rates in hertz speed up and times in seconds shorten in proportion to the tempo divided by 120 BPM. At 120 BPM nothing changes: a second is a half note, and 1 Hz is one cycle every two beats. The displayed numbers are the same either way. A pitch that follows the keyboard stays in tune. A delay's longest time also stays as set, so a slow tempo can still reach it.";
const PITCH: &str = "The pitch, in semitones from the note being played: 12 is an octave up. Connect an LFO that adds for vibrato, or an oscillator for exponential FM.";
const PHASE: &str = "Shifts the wave along its cycle, in cycles: 0.5 is half a cycle. Connect another oscillator here for phase modulation, the technique behind nearly everything sold as FM.";
const FREQUENCY: &str = "The frequency in hertz. It is used when key tracking is 0, which is how the oscillator becomes an LFO. Below 0 the wave runs backwards.";
const KEY_TRACKING: &str = "How far the pitch follows the keyboard, from 0 to 1. At 1 each key plays its own note. At 0 the keyboard is ignored and the frequency is used instead. In between, an octave on the keyboard moves the pitch by less than an octave.";
const SPREAD_MODE: &str = "How the unison copies are placed across the stereo field. Sides puts every copy fully left or fully right, with the middle copy in both, so the sound is wide at the edges. The spread then narrows the two sides together. Spaced places the copies evenly from left to right, with the most detuned copies outermost, so the middle is filled too. The spread then pulls them all towards the centre. With three copies or fewer the two modes sound the same.";
const RETRIGGER: &str = "When the wave goes back to the start of its cycle. Every note restarts it on each note, so every note begins the same way. First note restarts it only on a note played after silence. Free running never restarts it, so each note begins wherever the wave happens to be. Every trigger restarts it each time its trigger input opens, and never on a note.";

const RESTART: &str = "The gate that restarts it when the retrigger is every trigger. Each time the gate rises past 0.5, it restarts like it would for a new note, at that exact sample. Connect an envelope's end output to restart it when the envelope finishes, or a rhythm to restart it on every step.";

const FILTERED: &str = "The sound to be filtered.";
const FILTERED_OUT: &str = "The filtered sound.";
const CUTOFF: &str = "The cutoff frequency, in hertz. A connection that adds moves it by a fixed number of hertz, so an envelope opens it by a set amount. A connection that multiplies moves it by a musical interval from any starting point.";
const FILTER_TRACKING: &str = "How far the cutoff follows the note, from 0 to 1. The cutoff you set applies at the A at 440 Hz. At 1 it doubles with every octave up, so the filter keeps the same tone across the keyboard. At 0 it doesn't move.";
/// A Surge filter's cutoff, a pitch.
const SXT_CUTOFF: &str = "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz, 12 is an octave up, -60 is about 14 Hz and 70 is about 25 kHz. Connections add semitones, so an envelope sweeps it by a musical interval from any starting point, like Surge's filter envelope.";
/// A Surge filter's key tracking.
const SXT_TRACKING: &str = "How far the cutoff follows the note, from -1 to 1. This is Surge's keytrack. The cutoff you set applies at the A at 440 Hz, and at 1 it rises an octave with every octave up. 0 by default.";
const RESONANCE: &str = "How strongly the filter rings at its cutoff, from 0 to 1. Low values are smooth. High values whistle, and the filter keeps ringing after the sound that triggered it.";
const MIX: &str = "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect.";
const PROCESSED: &str = "The sound to be processed.";
const PROCESSED_OUT: &str = "The processed sound.";
// Surge XT's EQ and tone effects.
const SXT_EQ_GAIN: &str = "How much the band boosts or cuts, in dB, at its frequency. 0 leaves the sound flat.";
const SXT_EQ_FREQUENCY: &str = "Where the band is centred, in hertz.";
const SXT_EQ_BANDWIDTH: &str = "How wide the band is, in octaves, from 0 to 5. At its edges it boosts or cuts by half its gain in dB. A narrow band is a sharp, resonant peak, and a wide band is a gentle tilt.";
const SXT_EQ_SWITCH: &str =
    "Whether the band is on. When off, it passes the sound unchanged, like a deactivated band in Surge XT.";
const SXT_GRAPHIC_BAND: &str = "How much this band boosts or cuts, in dB, from -24 to 24. 0 leaves it flat.";
const LOWEST_NOTE: &str = "The lowest frequency it can play, in hertz. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything that is still ringing.";

const LONGEST: &str = "The longest time it can hold, in seconds. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything it holds.";
const SWEEP_RATE: &str = "How fast the sweep moves back and forth, in hertz: full cycles per second.";

const TRIGGER: &str = "The gate it responds to. It opens when the signal rises to 0.5 and closes when it falls below 0.45, so a signal hovering near the threshold doesn't flutter.";
const GATE_A: &str = "The first gate, open at 0.5 and above.";
const GATE_B: &str = "The second gate, open at 0.5 and above.";

static ABOUT: &[About] = &[
    About {
        name: "envelope",
        text: "It's an ADSR envelope: it rises over its attack, falls to its sustain level, stays there while the key is down, and fades out when the key is released. In one-shot mode it plays straight through regardless of the key, which suits a drum or a pluck. In looping mode it repeats the attack and decay for as long as the key is held. Its end output fires at the moment the release finishes, so it can trigger another envelope.\n\nThe decay and release can be timed, reaching their level in exactly the time you set, or exponential, falling the way a real sound fades out. An exponential time is how long it takes to fall 60 dB, like every time in CalmSynth, so an exponential release of 0.3 seconds sounds finished much sooner.",
        inputs: &[
            (
                "gate",
                "Opens and closes the envelope along with the key. With nothing connected it follows only the key. Connect a gate, such as a square LFO, and the envelope is open only while the key is held and the gate is open, so rhythms play during the note and stop when it is released.",
            ),
            (
                "attack",
                "How long it takes to rise from zero to full, in seconds. If it is opened again partway through, it continues from its current level.",
            ),
            (
                "decay",
                "How long it takes to fall from full to the sustain level, in seconds. For an exponential decay, the time is how long it takes to get 60 dB of the way there.",
            ),
            ("sustain", "The level it holds while the key is down, from 0 to 1."),
            (
                "release",
                "How long it takes to fade out after the key is released, in seconds. A timed release reaches silence exactly, and the voice can end there. For an exponential release, the time is how long it takes to fall 60 dB.",
            ),
            (
                "attack halfway",
                "The attack's curve, set as its level halfway through, from 0 to 1. 0.5 is a straight line. Nearer 1, it rises quickly and then eases in. Nearer 0, it starts slowly and rises late. It is read when the attack begins.",
            ),
            (
                "decay halfway",
                "The decay's curve, set as how much of the fall is left halfway through, from 0 to 1. 0.5 is a straight line. Nearer 1, it stays high and falls late. Nearer 0, it falls early and then eases off. It is read when the decay begins.",
            ),
            (
                "release halfway",
                "The release's curve, set as its level halfway through, from 0 to 1 of where it began. 0.5 is a straight line. Nearer 1, it stays high and drops at the end, which suits a sample that should play out. Nearer 0, it falls early and trails off. It is read when the release begins.",
            ),
            (
                "hold",
                "How long the level stays at full after the attack before the decay begins, in seconds. At 0 it goes straight to the decay. A few milliseconds adds punch.",
            ),
        ],
        outputs: &[
            ("level", "The envelope's level, from 0 to 1."),
            (
                "end",
                "A gate that is 1 for the single sample at which the release finishes. Connect it to another envelope's gate to play envelopes one after another.",
            ),
        ],
        settings: &[
            (
                "mode",
                "What happens after the decay. Gated stays at the sustain level until the key is released. One-shot plays attack, decay, and release straight through, regardless of the key. Looping goes back to the attack after each decay, for as long as the key is held.",
            ),
            (
                "retrigger",
                "When a new note restarts the envelope. Every note restarts it on each note. First note restarts it only on a note played after silence, so legato notes continue from its current level.",
            ),
            (
                "retrigger on glide",
                "When on, the envelope restarts whenever the note glides to a new key, as if it were a new note.",
            ),
            (
                "decay shape",
                "Timed reaches the sustain level in exactly its time, along the curve that decay halfway sets, and keeps the time it started with. Exponential falls smoothly towards the sustain level. Its time is how long it takes to get 60 dB of the way there, so most of the fall happens in the first third. Timed from full is like timed, but its time is for a fall from full to zero, so a decay to a higher sustain is shorter, like on an analog envelope.",
            ),
            (
                "release shape",
                "Timed reaches silence in exactly its time, along the curve that release halfway sets, and keeps the time it started with. Exponential fades out smoothly. Its time is for a fall of 60 dB, so it sounds shorter than its time. Timed from full is like timed, but its time is for a fall from full, so a release from half the level lasts half its time, like on an analog envelope.",
            ),
        ],
    },
    About {
        name: "filter (Surge XT)",
        text: "It's Surge XT's everyday filter family in one module: low pass, high pass and band pass at 12 or 24 dB per octave, notch at 12 or 24, and the allpass, each with Surge's subtypes. The standard subtype is a state variable filter. Driven saturates as it is pushed and self-oscillates at high resonance. Clean is the plain textbook filter.\n\nThese are one module because in Surge they are one family, built from the same two controls. Surge's other filters (the ladders, the OB-Xd, the warps, the comb and the rest) each have their own module, because each has its own character and subtypes.\n\nLike the other Surge filters here, except the Korg 35 and diode ladder modules, it runs at twice the sample rate. It recalculates its cutoff and resonance every 32 samples and interpolates between them, the same as Surge, so it sounds the same as Surge's. Its cutoff is a pitch in semitones from the A at 440 Hz, the same as in Surge, so an envelope sweeps it by a musical interval.\n\nIf you want two filters, a waveshaper and feedback wired like a Surge voice, use the filter block instead. Its two slots can hold this and every other Surge filter.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the filter rings at its cutoff, from 0 to 1, which is Surge's 0 to 100%. For driven low and high passes, above about 0.7 it self-oscillates, kept stable by its saturation. For notch and allpass, it narrows the notch or the phase shift.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "type",
                "Which filter: low pass, high pass, or band pass at 12 or 24 dB per octave, notch at 12 or 24, or allpass. An allpass passes every frequency at the same level and only shifts the phase, most at the cutoff.",
            ),
            (
                "subtype",
                "Surge's subtype. For the low, high and band passes:\nStandard: a state variable filter, smooth, and quieter as it resonates.\nDriven: saturates as it is pushed, harder at higher cutoffs.\nClean: barely saturates at all.\nDriven (legacy) and clean (legacy), for band pass 12 dB only: band pass 24 dB's response run at 12 dB, the way older Surge patches use them.\nFor the notches:\nStandard: the usual notch.\nMild: a narrower notch at the same resonance.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "legacy ladder (Surge XT)",
        text: "It's a Moog-style low pass made of four simple stages in series. The first stage is soft-clipped, and the output of the last stage is fed back for resonance. This is Surge XT's Legacy Ladder, which Surge has had since it was first open sourced. You can take the output after the first, second, third or fourth stage, for 6 to 24 dB per octave. The resonance works at every slope because it comes from the feedback loop.\n\nIt's the simpler of Surge's two Moog ladders: warm and round, with a slightly gritty resonance from the first stage's clipping. The vintage ladder models the circuit in more detail and saturates in every stage, but only at 24 dB.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the ladder rings at its cutoff, from 0 to 1, which is Surge's 0 to 100%. As it rises the bass gets thinner, and near the top it self-oscillates.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "slope",
                "How steeply it falls above the cutoff: 6, 12, 18, or 24 dB per octave. This is Surge's subtype. The resonance comes from the feedback loop, so it works at every slope.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "vintage ladder (Surge XT)",
        text: "It models the Moog transistor ladder in three ways, like Surge XT's Vintage Ladder. It's a 24 dB per octave low pass that saturates in every stage. As its resonance rises, it whistles and removes bass. Gain compensation restores that bass, like Surge's Compensated subtypes.\n\nThe three models are different people's maths for the same circuit. Type 1 is Miller Puckette's, which solves the ladder's equations with the Runge-Kutta method. Type 2 is Antti Huovilainen's 2004 model, with a tanh in every stage. Type 3 is his improved 2010 model.\n\nIt's the more detailed of Surge's two Moog ladders. The legacy ladder is simpler and also offers gentler slopes.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            (
                "resonance",
                "How strongly the ladder rings at its cutoff, from 0 to 1, which is Surge's 0 to 100%. Types 1 and 3 self-oscillate near the top. Type 2 is limited to just below that point.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "model",
                "Which model. These are Surge's types. Type 1 solves the ladder's equations step by step, four times per sample, and is soft and round. Type 2 is Huovilainen's 2004 model, with a tanh in every stage. Type 3 is his 2010 model, which is brighter and more driven.",
            ),
            (
                "gain compensation",
                "Whether the bass that the resonance removes is restored, by feeding part of the input into the resonance loop, like Surge's Compensated subtypes.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "comb (Surge XT)",
        text: "It rings at a pitch, using a short delay that is one period of the cutoff long and is fed back into itself through a soft clip. It gives a sound a metallic, tuned resonance. This is Surge XT's Comb + and Comb -. Positive feedback rings at the pitch and all its harmonics. Negative feedback rings an octave lower at the odd harmonics only, which sounds hollow like a clarinet.\n\nSet key tracking to 1 and it rings at the note you play, so you can turn noise or a pluck into a pitched tone.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The comb's pitch, in semitones from the A at 440 Hz, like a Surge cutoff. The delay is one period of this pitch. Its lowest pitch is about 24 Hz at 48 kHz, which is the length of the delay line. Connections add semitones.",
            ),
            (
                "resonance",
                "How much is fed back, from 0 to 1, which is Surge's 0 to 100%. Higher values ring longer and more sharply.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "feedback",
                "Positive is Surge's Comb +, and rings at the pitch and its harmonics. Negative is Surge's Comb -, and rings an octave lower, at the odd harmonics only, which sounds hollow like a clarinet.",
            ),
            (
                "mix",
                "50% wet mixes the comb equally with the input. 100% wet is only the comb. These are Surge's subtypes.",
            ),
            (
                "legacy tuning",
                "Whether it is tuned like Surge's combs before version 1.8, which were slightly sharp: six samples shorter than the period. Older Surge patches play this way.",
            ),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "sample and hold (Surge XT)",
        text: "It samples the sound at a rate set by its cutoff and holds each sample until the next one. This is Surge XT's Sample & Hold filter. That makes it a sample-rate reducer, the other half of a bitcrusher, but its rate is a pitch. With key tracking it follows the note, so the grit stays in tune across the keyboard. Its resonance subtracts part of the held value from each new sample, which gets harsher and buzzier as it rises.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "How often it takes a sample, in semitones from the A at 440 Hz, like a Surge cutoff: 0 is 440 samples per second, and 12 is 880. Connections add semitones.",
            ),
            (
                "resonance",
                "How much of the held value is subtracted from each new sample, from 0 to 1, which is Surge's 0 to 100%. Higher is harsher and buzzier.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", SXT_TRACKING)],
    },
    // Surge XT's EQ and tone effects.
    About {
        name: "EQ (Surge XT)",
        text: "It boosts or cuts the sound around three frequencies you choose, using three bell-shaped bands in series, followed by a gain and a mix. This is Surge XT's EQ. Each band can be switched off.\n\nThe mix goes below zero, which subtracts the EQ from the dry sound instead of adding it, so a boost becomes a cut. A narrow band with a big boost gives a resonant, nasal colour.",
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
            ("gain", "The level after the bands, in dB. 0 leaves it unchanged."),
            (
                "mix",
                "How much of the EQ you hear, from -1 to 1: 1 is only the EQ, and 0 is only the dry sound. Below 0 the EQ is subtracted from the sound, which turns a boost into a cut.",
            ),
        ],
        outputs: &[("audio", "The equalised sound.")],
        settings: &[("band 1", SXT_EQ_SWITCH), ("band 2", SXT_EQ_SWITCH), ("band 3", SXT_EQ_SWITCH)],
    },
    About {
        name: "graphic EQ (Surge XT)",
        text: "It boosts or cuts the sound in eleven bands at fixed frequencies from 30 Hz to 16 kHz, each half an octave wide, followed by a gain, like Surge XT's Graphic EQ. Each band can be switched off.\n\nIt works like the sliders of a hi-fi or console graphic EQ: quick and broad. For a band at a frequency you choose, Surge XT's EQ or the eq band is the better choice.",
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
            ("gain", "The level after the bands, in dB. 0 leaves it unchanged."),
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
        text: "It's a master-bus processor for the end of a patch, Surge XT's Conditioner: a bass band and a treble band, a stereo width control with a low cut on the side signal, a balance, and a limiter.\n\nThe low cut on the side keeps the low end in mono while the rest is widened. The limiter uses lookahead to catch peaks before they arrive, so it can keep the sound under its threshold while you make it louder. The cost is 128 samples of latency.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "bass",
                "How much the low end is boosted or cut, in dB, from -12 to 12. The band is two octaves wide, around 78 Hz.",
            ),
            (
                "treble",
                "How much the top is boosted or cut, in dB, from -12 to 12. The band is two octaves wide, around 11.8 kHz.",
            ),
            (
                "width",
                "What the stereo side signal is multiplied by, from -1 to 1: 1 is unchanged, 0 is mono, and -1 swaps left and right.",
            ),
            ("balance", "From -1 for only the left to 1 for only the right. 0 is both."),
            (
                "threshold",
                "How far the sound is raised into the limiter, as a level in dB from -48 to 0. -12 raises it by 12 dB and keeps the peaks near full scale, so it sounds louder and more compressed.",
            ),
            ("attack rate", "How quickly the limiter clamps down on a peak, from -1 slow to 1 fast."),
            ("release rate", "How quickly the limiter lets go after a peak, from -1 slow to 1 fast."),
            ("gain", "The level after the limiter, in dB, from -48 to 0."),
            (
                "side low cut",
                "Where the low cut on the side is, in hertz. Below it the sound is mono, which keeps the bass centred. Used when the side low cut is on.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("bass", "Whether the bass band is on."),
            ("treble", "Whether the treble band is on."),
            ("side low cut", "Whether the low cut on the side is on. Off by default, as in Surge."),
        ],
    },
    About {
        name: "distortion (Surge XT)",
        text: "It drives the sound hard through one of eight waveshapers with feedback around it. High cuts before and after the shaper tame its fizz, and a peaking EQ band on each side shapes what goes in and what comes out. This is Surge XT's Distortion effect. It runs at four times oversampling. Feedback is what sets it apart from the other distortions here: when it is turned up, the shaper receives its own output, and the tone becomes snarling and unstable.\n\nUnlike Surge's, it never switches itself off after a period of silence.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "pre gain",
                "How much the band before the shaper boosts or cuts, in dB. Boosting a band makes it distort first.",
            ),
            ("pre frequency", "Where the band before the shaper is centred, in hertz."),
            ("pre bandwidth", SXT_EQ_BANDWIDTH),
            (
                "pre high cut",
                "A low pass before the shaper, in hertz, so the top is not distorted. Used when the pre high cut is on.",
            ),
            (
                "drive",
                "How hard the sound is driven into the shaper, in dB: 0 is unchanged, and 24 is heavily distorted.",
            ),
            (
                "feedback",
                "How much of the shaper's output goes back into it, from -1 to 1. Towards either end it growls, rings, and becomes unstable.",
            ),
            ("post gain", "How much the band after the shaper boosts or cuts, in dB."),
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
                "The waveshaper: soft is a smooth tanh, hard is a firm clip, asymmetric adds even harmonics, sine folds over when driven, digital is a coarse quantiser, OJD is a pedal-like clip, full wave is a rectifier an octave up, and fuzz soft clip is a noisy fuzz.",
            ),
            ("pre high cut", "Whether the low pass before the shaper is on."),
            ("post high cut", "Whether the low pass after the shaper is on."),
        ],
    },
    About {
        name: "waveshaper effect (Surge XT)",
        text: "It runs any of Surge XT's waveshapers as an effect. It has a bias and a drive, low and high cuts before and after the shaper, then a gain and a mix. This is Surge's WaveShaper effect. It runs at two times oversampling. The Surge XT waveshaper module sits in each voice, like Surge's scene waveshaper. This one processes the whole sound as an effect, and the mix makes parallel distortion easy.\n\nUnlike Surge's, its drive and gain can be modulated.",
        inputs: &[
            ("audio", PROCESSED),
            ("pre low cut", "A high pass before the shaper, in hertz. Used when the pre low cut is on."),
            ("pre high cut", "A low pass before the shaper, in hertz. Used when the pre high cut is on."),
            (
                "bias",
                "An offset added before the shaper, from -1 to 1. It makes the shaping asymmetrical, which adds even harmonics.",
            ),
            (
                "drive",
                "How hard the sound is driven into the shaper, in Surge's dB for this effect: 0 is unchanged, and every 6 is about twice as hard.",
            ),
            (
                "post low cut",
                "A high pass after the shaper, in hertz, to remove rumble and offset. Used when the post low cut is on.",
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
        text: "It isolates the top of the sound with a high pass, saturates it, shapes it by its own loudness, and adds it back to the dry sound. This is Jatin Chowdhury's exciter for Surge XT, based on the Aphex Aural Exciter.\n\nThat gives presence and sparkle that a plain treble boost can't. The added part is new harmonics of what is already up there, and it follows the sound's dynamics. A high sound gains a lot, and a low one hardly changes. It runs at two times oversampling internally, which reduces the saturation's aliasing.",
        inputs: &[
            ("audio", PROCESSED),
            ("drive", "How much excitement is produced, from 0 to 1."),
            (
                "tone",
                "Where the top of the sound begins, from 0 for 500 Hz to 1 for 10 kHz. Lower is fuller, and higher is airier.",
            ),
            ("attack", "How quickly the added sound follows a rise in level, in seconds, from 2.5 to 40 ms."),
            ("release", "How quickly it follows a fall, in seconds, from 25 to 400 ms."),
            (
                "mix",
                "How much of the excitement is added to the sound, from 0 to 1. The original sound always passes at full level.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "neuron (Surge XT)",
        text: "It distorts through a gated recurrent unit, a single cell of a neural network. This is Surge XT's Neuron, by Jatin Chowdhury. The cell's memory of its last output is a short delay, so besides saturating it rings like a comb filter, tuned by its frequency.\n\nA built-in LFO can sweep the comb. It runs at four times oversampling internally. Expect metallic, ringing distortion, from gentle grit to resonant howling.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "drive",
                "How hard the sound is driven, in dB. As in Surge, only the range from 0 to 1 dB makes a difference.",
            ),
            (
                "squash",
                "How strongly the gate opens and closes with the sound, from 0 to 1. Higher is more squashed and gated.",
            ),
            ("stab", "How much the gate responds to its own memory, from 0 to 1. Higher rings and sustains more."),
            (
                "asymmetry",
                "How much the memory feeds into the distortion, from 0 to 1, which makes it asymmetrical and richer.",
            ),
            ("bias", "Keeps the gate more open or more closed, from 0 to 1, and raises the level as it nears 1."),
            ("comb", "The pitch the comb rings at, in hertz, for the left channel."),
            ("separation", "How far above the left's pitch the right's comb rings, in semitones. 0 is the same pitch."),
            ("LFO rate", "How fast the LFO sweeps the comb, in hertz. Used while the LFO runs."),
            ("LFO phase", "The LFO's position in its cycle, from 0 to 1, while it is not running."),
            ("LFO depth", "How far the LFO sweeps the comb's delay, from 0 to 2."),
            (
                "width",
                "What the stereo side signal is multiplied by, in dB: 0 is unchanged, lower is narrower, and higher is wider.",
            ),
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
                "When on, the LFO moves at its rate. When off, it stays at its phase, like Surge's when its rate is switched off.",
            ),
        ],
    },
    About {
        name: "treemonster (Surge XT)",
        text: "It tracks the pitch of the sound by timing its rising zero crossings, and plays a sine at that pitch, shifted by any number of semitones. Surge XT calls it Treemonster. The sine is either shaped by the sound's loudness, or ring-modulates the sound, or a blend of the two.\n\nIt follows one pitch at a time, so it suits a monophonic line: a tracking sub or octave, or robotic, metallic ring modulation that follows the notes. A low or quiet sound is only tracked when the threshold is set well down.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "threshold",
                "How loud the sound must be just after a zero crossing for the crossing to count, in dB. A quiet or low sound needs a low threshold.",
            ),
            ("speed", "How quickly the tracked pitch follows the sound, from 0 to 1: slow glides, fast jumps."),
            (
                "low cut",
                "A high pass on the signal the tracker analyses, not on the sound you hear, in hertz. It stops rumble from confusing the tracker. Used when the low cut is on.",
            ),
            (
                "high cut",
                "A low pass on the signal the tracker analyses, in hertz. It stops the harmonics from creating extra crossings. Used when the high cut is on.",
            ),
            ("pitch", "How far the sine is from the detected pitch, in semitones: -12 is an octave down."),
            (
                "ring modulation",
                "From 0 for only the sine, shaped by the sound's loudness, to 1 for the sine ring-modulating the sound.",
            ),
            (
                "width",
                "Surge's width, from -1 to 1, which in Surge's Treemonster moves the stereo side by only 1 dB either way.",
            ),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("low cut", "Whether the high pass on the signal the tracker analyses is on."),
            ("high cut", "Whether the low pass on the signal the tracker analyses is on."),
        ],
    },
    About {
        name: "bonsai (Surge XT)",
        text: "It warms, thickens and ages a sound in four stages, one after another: a bass boost that can distort, a saturation stage with a filter on each side of its clipper, a hiss that rises with sudden changes in the sound, and a \"dull\" control that rolls off the top and bottom like an old recording. It's Surge XT's Bonsai, a tape-style saturator.\n\nIts input and output gains are set so that at 0 dB the sound comes out a little quieter than it went in. With the bass boost set to mono, the boost is added to the left channel only, exactly like Surge XT.",
        inputs: &[
            ("audio", PROCESSED),
            ("input gain", "The level into the effect, in dB. Higher drives the saturation harder."),
            (
                "bass boost",
                "How much the low end is boosted, in dB, from -72 to 72. Below about -24 there is no boost. In mono routing only the left channel gets it, the same as in Surge XT.",
            ),
            (
                "bass distort",
                "How much the bass boost distorts, from 0 to 1. Higher is grittier and boosts the bass harder.",
            ),
            (
                "saturation",
                "How hard the saturation drives, from 0 to 1. It raises the level into the clipper by up to 12 dB and lowers the level at which it clips.",
            ),
            (
                "noise sensitivity",
                "How easily the sound triggers the hiss, from 0 to 1. Higher lets smaller changes in the sound bring the hiss up.",
            ),
            ("noise gain", "The hiss's level, in dB."),
            (
                "dull",
                "How aged the sound is, from 0 to 1. Higher removes more top, from 20 kHz down to 2 kHz, and more bottom, up to 100 Hz.",
            ),
            ("output gain", "The level out of the effect, in dB."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "bass routing",
                "Stereo boosts each channel's bass separately. Mono boosts the bass of both channels together but adds it to the left only, the same as in Surge XT.",
            ),
            (
                "bias filter",
                "The filters on each side of the saturation's clipper. Tilt pushes the clipping towards the treble and restores the bass afterwards. Pull mids shapes the midrange more strongly.",
            ),
            (
                "saturation type",
                "The saturation's clipper. Gentle rounds softly. Normal is a tanh. Hard folds the wave back as it is driven. Harsh adds a ringing sine to the clipping.",
            ),
        ],
    },
    // End of Surge XT's EQ and tone effects.
    About {
        name: "gain",
        text: "It turns a sound up or down, and it has two controls that work together. dB is the volume control: 0 leaves the sound unchanged, and every 6 down roughly halves it, so a modulation of 6 dB either way does what you'd expect. Amplitude is a plain multiplier: 1 is unchanged and 0 is silent, which no number of dB can reach. That makes amplitude the right input for an envelope, to use the module as a VCA, and for amplitude modulation from an oscillator.",
        inputs: &[
            ("audio", "The sound to be turned up or down."),
            (
                "amplitude",
                "What the sound is multiplied by: 1 leaves it unchanged and 0 silences it. No number of decibels reaches silence, so connect an envelope here.",
            ),
            (
                "dB",
                "How much louder or quieter, in decibels, on top of the amplitude: 0 is unchanged, -6 is about half, and 6 is about double. A connection here adds in decibels, so an LFO from -6 to 6 swings evenly both ways.",
            ),
        ],
        outputs: &[("audio", "The sound, turned up or down.")],
        settings: &[],
    },
    About {
        name: "dry wet",
        text: "Mixes a dry sound and a wet one, each at its own level. Put the sound before an effect into dry and the effect's output into wet, and set how much of each you hear. When bypassed, the dry sound passes straight through, so an effect built from several modules that ends here can be switched off with one bypass.",
        inputs: &[
            ("dry", "The sound before the effect. When the module is bypassed, this passes through unchanged."),
            ("wet", "The sound after the effect."),
            ("dry level", "What the dry sound is multiplied by: 1 is unchanged, and 0 is none of it."),
            ("wet level", "What the wet sound is multiplied by: 1 is unchanged, and 0 is none of it."),
        ],
        outputs: &[("audio", "The mix of the two.")],
        settings: &[],
    },
    About {
        name: "harmonics",
        text: "An additive source. It makes the harmonics of the note as separate sine waves, called partials, at the levels that make a sine, saw, square, triangle, or pulse wave.\n\nIt outputs partials, not sound. Connect it to other additive modules, and end the chain with a render, which turns the partials into sound. Rendered directly, it is the named wave with no aliasing at any pitch, because the render leaves out every partial above half the sample rate.\n\nWith the formula shape and the ratio formula, it can make any spectrum you can write down, harmonic or not.\n\nThe partials setting says how many harmonics it makes. A low bass note needs hundreds to reach the top of hearing. A high note needs a few dozen. Fewer partials sound darker and cost less. Each partial is numbered by its harmonic, with 1 as the fundamental. Modules that choose partials by number use these numbers.",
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
                "Where each partial sits, as a multiple of the pitch. It is a formula of n, the partial's number, counting from 1. n gives the harmonic series. n*sqrt(1+0.001*n^2) gives a stiff string, and n^1.4 gives a bell-like stretch. Partials keep their numbers wherever the formula puts them.",
            ),
            (
                "level formula",
                "For the formula shape, each partial's level, as a formula of n. 1/n gives a saw, 1/n^2 gives something darker, and 1 makes every partial equal. A level below 0 inverts the partial.",
            ),
        ],
    },
    About {
        name: "wavetable (additive)",
        text: "An additive source. It turns one frame of a wavetable into its harmonics, as partials. The frame input chooses the frame.\n\nRendered directly, it sounds like the wavetable played with no aliasing. But because it is partials, you can then filter it, stretch it, morph it, spread it, or give each partial its own envelope. A wavetable oscillator can't do any of that.\n\nWhen you sweep between two frames, each harmonic's level moves in a straight line, and its phase turns the shorter way round. So no harmonic dips in the middle of a frame sweep.\n\nA table's frames hold 1024 harmonics. Use the partials setting to keep fewer, for a darker sound and less CPU.\n\nThe ratio formula moves each harmonic off the series, so a table can hold a bell's modes. With the scan above 0, it plays through the table by itself while you hold the key, first frame to last in that many seconds, and stays where it is when you let go. Held past the last frame it stays there, unless you give it a loop, which it plays through again and again while the key is held, or a tail decay, which lets it fade on. Turn on one shot and it plays on to the last frame after you let go, so a click or a hit plays out whole however short the note. Imitate builds its additive patches this way: each partial's level and pitch, measured from the recording a few milliseconds apart.\n\nPlayed far from the pitch it was made at, a table moves everything with the note, and the body that shaped it sounds smaller or larger, like a sample played faster or slower. Set the root to that pitch and turn up formants, and each partial takes the level the table has at the frequency it now sits at, so the body stays the same size while the note moves. It keeps apart the broad shape, which stays put, and each harmonic's own place under it, which goes with the note: a clarinet's quiet even harmonics stay quiet at every key. Played lower, more harmonics carry on above the ones the table has, as far up as its shape was measured, so the top end doesn't vanish.\n\nWith the pitch track on, each frame also says the pitch at that moment, so a voice's rises and falls play as they were, moved with the note.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "frame",
                "Which frame to play, from 0 for the first to 1 for the last. Between two frames, you hear a blend of them.",
            ),
            (
                "scan",
                "Seconds to play through the table, first frame to last, while the key is held, starting from the frame input. At 0 it does not move by itself.",
            ),
            (
                "formants",
                "How much of the table's shape stays at its own frequencies as you play away from the root. 1 keeps the body where it was; 0 moves it with the note.",
            ),
            (
                "time tracking",
                "How much faster it plays through the table as you play above the root, and slower below it. At 1, an octave up takes half the time, as a sample played faster does; at 0, every key takes the same time.",
            ),
            (
                "loop start",
                "Where the loop begins, from 0 for the first frame to 1 for the last. The loop is on when its end is past its start.",
            ),
            (
                "loop end",
                "Where the loop ends. Held past it, the scan goes back to the loop start and plays through again, fading from the loop end into the start over the first quarter of each pass so you don't hear the jump. Up to the loop end it plays as it would with no loop. At 0 there is no loop.",
            ),
            (
                "tail decay",
                "With no loop, the seconds the sound takes to fall 60 dB once the scan has passed the last frame and you are still holding the key. At 0 it holds the last frame as it is.",
            ),
            (
                "timbre tracking",
                "Played above the root, how much sooner the higher partials die away against the lowest, as a smaller bar's or bell's higher modes do, while the note lasts as long. At 1, an octave up reads the partials' balance at twice the pace; at 0, the balance is the table's at every key.",
            ),
        ],
        outputs: &[("partials", "The frame's harmonics.")],
        settings: &[
            ("table", "The wavetable. It loads the same way as in the wavetable oscillator."),
            ("partials", "How many harmonics it makes, from 1 to 1024."),
            ("root", "The pitch the table was made at, in hertz, which formants are kept about. 0 for none."),
            (
                "pitch track",
                "On: each frame's offset is the pitch at that moment, in octaves from the root, so the table carries its own pitch curve. Off: frames have no pitch of their own.",
            ),
            (
                "one shot",
                "On: once the scan has started it plays to the last frame even after you let go. Off: it stays on the frame it reached when you let go.",
            ),
            ("ratio formula", "Where harmonic n sits, as a multiple of the pitch. n keeps the harmonic series."),
            (
                "register frames",
                "How many of the table's last frames are a register instead of time. Each register frame is a gain for every harmonic, spread evenly from three octaves below the root to three above, so the harmonics change as the note is played higher or lower. 0 for none.",
            ),
        ],
    },
    About {
        name: "resynthesis",
        text: "An additive source made from a recording. It analyses the recording into the sine waves it is made of, follows each sine from moment to moment as a track, and plays the tracks back as partials.\n\nYou can put anything in: a note, a voice, a loop, or a whole song. Everything after it in the chain treats it like any other partials. You can filter it, stretch it, morph it, give it envelopes, or change its pitch and its speed separately.\n\nThe analysis happens once, the first time the patch plays with the recording, and is kept in memory. For a whole song it takes a few seconds.\n\nIn speed mode, each note starts at the position and moves through the recording at the speed. 1 is the recorded speed, 0.5 is half speed at the same pitch, 0 freezes on one moment, and below 0 plays backwards. In position mode, the position input alone says where you are, so an envelope or an LFO can scan through the recording.\n\nPitch and time are separate. With key tracking at 1, the recording plays at its own pitch on the root key and follows the keys from there. At 0 it stays at its recorded pitch.\n\nThe parts of the recording that are sines become partials. Where an attack begins, each partial keeps its phase, so the attack keeps its shape. The parts that are not sines, such as breath, noise, or the hiss of a cymbal, are measured as noise in 40 critical bands. Separate partials play that noise, each one wandering through its band so that together they sound like noise. Everything stays as partials. If more partials sound at once than the render can hold, the loudest are kept.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "speed",
                "In speed mode, how fast it moves through the recording. 1 is the recorded speed, 0 stands still, and below 0 plays backwards.",
            ),
            (
                "position",
                "Where in the recording, from 0 at the start to 1 at the end. In speed mode, it is where each note starts. In position mode, it is where playback is.",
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
                "The key that plays the recording at its own pitch. It is read from the file, if the file contains it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys. At 1 it follows fully, starting from the root key. At 0 it doesn't follow at all, so the recording stays at its own pitch.",
            ),
            (
                "noise density",
                "How many partials play the noise in each of the 40 critical bands. Each one wanders through its band, so together they sound like noise. About 4 to 8 sounds like noise to the ear. Fewer sounds grainy and shimmering, and 0 leaves the noise out. They use their own slots at the top of the render's partials, 40 times this number. Those slots are at most half the list, so with 1024 partials, anything above 12 plays as 12. Because they are partials, a filter, the magnet, or a morph works on the noise too.",
            ),
            (
                "model",
                "High-quality, the default, models the recording as the sines it is made of, a few dozen at a time, plus its noise as separate partials. It thins the sound a little, and suits the magnet and the morphs. Unnecessarily high-quality makes every bin of the analysis a partial, with each stereo side separate. Every frame, it steers each bin onto the recording's own phase. At the recording's own speed and pitch, you get back the recording's actual waveform, with its noise, attacks, and width, the way a codec does. When you slow it down or change its pitch, it works out each bin's phase again from the bin's frequency and from where its energy lies in time. So a steady sine stays one sine, a voice's harmonics keep their shape, and the parts of an attack still arrive together. A full mix needs about 700 partials per side, so set the render's partials to 2048 or more. Changing the model analyses the recording again.",
            ),
            (
                "sine test",
                "How sure the analysis must be that a peak is a sine before it becomes a partial. It is measured in bins: how far the neighbouring bins can point away from the peak. A strict value, such as 0.25, keeps only clean, steady tones as partials, and plays everything else as noise partials. A loose value, 1 by default, keeps more as partials: a dense mix keeps more detail, but noise turns into many short sines. 2 lets everything through. Below 200 Hz, everything becomes a partial. Changing it analyses the recording again.",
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
        text: "An additive source made from sound as it comes in. It does what resynthesis does to a recording, but to whatever you connect to its audio input: an oscillator, a sampler, a whole patch. It analyses the sound into the sine waves it is made of and outputs them as partials.\n\nEverything after it in the chain then works on that sound. You can filter it with no ringing, compress each partial by itself, keep only the loudest, pull it onto a chord with the magnet, echo it down the spectrum, or morph it with another source. So you get a set of spectral effects from the modules you already have.\n\nIt has latency. The analysis has to wait for the sound it looks ahead at, so the partials come out a fixed time after the sound goes in. With the high-quality model in four bands, that is about 0.84 seconds at 48 kHz. With the unnecessarily high-quality model, it is about 0.24 seconds. CalmSynth reports the latency to the host, and delays the rest of the patch to match, so a render lines up. It is not for playing live.\n\nThe pitch input moves every partial together, so it is also a pitch shifter. With key tracking at 1, each key plays the sound at its own pitch, starting from the root key.\n\nIt follows the incoming sound's own timing, so there is no speed or position. To freeze the spectrum, put a lag after it and use its hold.\n\nThe analysis is the same one that resynthesis makes of a recording, partial for partial. It runs while the sound plays, and uses about a tenth of a core for each voice in four bands. Played per voice, each voice analyses its own sound, and keeps sounding after its key is released until everything it received has played.",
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
                "High-quality, the default, models the sound as the sines it is made of, a few dozen at a time, plus its noise as separate partials. It suits the modules that move frequencies, such as the magnet, the pitch changer, and the morphs. Its latency is about 0.84 seconds in four bands. Unnecessarily high-quality makes every bin of the analysis a partial, with each stereo side separate, and steers each one onto the sound's own phase. At its own pitch you get the sound's actual waveform back, with its noise, attacks, and width. It suits the modules that only change levels, such as the filter, the tilt, and the compressor. Its latency is about 0.24 seconds, and it needs about 700 partials per side, so set the render's partials to 2048 or more.",
            ),
            (
                "channels",
                "Stereo, the default, keeps each partial's place between left and right. Mono sums the two sides into one. With the unnecessarily high-quality model, mono needs half the partials.",
            ),
            ("root key", "With key tracking, the key that plays the sound at its own pitch."),
            (
                "key tracking",
                "How far the pitch follows the keys. At 0, the default, it doesn't follow at all, so the sound stays at its own pitch. At 1 it follows fully, starting from the root key.",
            ),
            (
                "noise density",
                "How many partials play the noise in each of the 40 critical bands. Each one wanders through its band, so together they sound like noise. About 4 to 8 sounds like noise to the ear. Fewer sounds grainy and shimmering, and 0 leaves the noise out. They use their own slots at the top of the render's partials, 40 times this number. Those slots are at most half the list, so with 1024 partials, anything above 12 plays as 12.",
            ),
            (
                "floor",
                "How far below the loudest partial at each moment a partial can be and still be kept, in dB. The default is 80.",
            ),
            (
                "bands",
                "How the spectrum is divided for the analysis. Four, the default, uses four bands with windows from 170 ms in the bass to 21 ms at the top. Octaves uses a band for each octave, each with a window that is a set number of cycles of its lowest frequency. The lowest band's window sets the module's latency, and in octaves that window is long: at 10 cycles the high-quality model has about 3.2 seconds of latency.",
            ),
            (
                "cycles",
                "In octaves, how many cycles of its lowest frequency each band's window holds. Few is quick and blurred. Many is exact and smeared, with more latency.",
            ),
            (
                "sine test",
                "How sure the analysis must be that a peak is a sine before it becomes a partial. It is measured in bins: how far the neighbouring bins can point away from the peak. A strict value, such as 0.25, keeps only clean, steady tones as partials, and plays everything else as noise partials. A loose value, 1 by default, keeps more as partials. 2 lets everything through. Below 200 Hz, everything becomes a partial.",
            ),
        ],
    },
    About {
        name: "modes",
        text: "An additive source. It makes the modes of a struck object as partials: the frequencies at which a bar, a tine, a round drum skin, a plate, a string, or a tube closed at one end rings. These are the same bodies as the resonator module's.\n\nEach mode's level depends on where the body is struck and where it is picked up. Moving the strike or the pickup changes the tone, like on a real instrument. For example, a string struck in the middle has no even modes.\n\nNothing here decays. Put the envelopes module after it, with its ratio around 0.5 to 0.8, so the high modes decay first. With the rest of the additive modules, you can then stretch the body, filter it, or morph it into another body. A physical model can't do that.",
        inputs: &[
            ("pitch", "The note's pitch, which is the lowest mode's pitch, in semitones from the key you play."),
            ("level", "Every mode's level is multiplied by this."),
            (
                "strike",
                "Where the body is struck, from 0 at one end to 1 at the other. On a drum skin, 0 is the centre. On a tine, 0 is the held end.",
            ),
            ("pickup", "Where the body is picked up, measured along it the same way as the strike."),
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
        text: "A four-operator FM synthesizer, like a DX7, that outputs partials. It works out the exact harmonics from one cycle of the operators' wave. Because it is partials, its FM never aliases, no matter how bright it gets. You can then filter it, stretch it, spread it, add flutter, or give each partial its own envelope, which FM on sound can't do.\n\nThe ratios are whole numbers, because the wave has to repeat once every cycle of the note. For inharmonic, bell-like ratios, put a sine into the FM module instead.\n\nA modulator's level is its index: how far it bends its carrier. 0 is none, 1 is gentle, and 5 is bright. A carrier's level is how loud it is. Feedback makes operator 4 modulate itself, moving it towards a saw and then towards noise.\n\nIt only works out the wave again when something changes. An envelope on a level costs about 1 percent of a core per voice, and a still note costs nothing.",
        inputs: &[
            ("pitch", "The note's pitch, in semitones from the key you play."),
            ("level", "Every partial's level is multiplied by this."),
            (
                "operator # level",
                "The operator's level. For a carrier, it is how loud the carrier is. For a modulator, it is the index.",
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
                "How many spacings per second the notches move on their own. Above 0 they rise forever. Below 0 they fall.",
            ),
            ("depth", "How deep the notches are. 1 cuts to silence at their centres, and 0 has no notches."),
            (
                "sharpness",
                "How narrow the notches are. 1 is like a phaser's. Above 1 is narrower, and below 1 is wider.",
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
        text: "Moves partials away from the harmonic series, according to their numbers. Stiffness and power leave the fundamental where it is, or very nearly, so the note keeps its pitch while its overtones move. Shift moves everything, including the fundamental.\n\nStiffness raises the upper partials the way a stiff string does. A little is the slight stretch that makes a piano sound like a piano. A lot gives a clang.\n\nPower spreads the partials out by raising their numbers to a power. Above 1 they spread wider and sound metallic. Below 1 they squeeze together and sound like a gong. Sweeping it moves between harmonic and inharmonic.\n\nShift adds a number of hertz to every partial, like a frequency shifter, so no two stay in a whole-number ratio. It goes from slight beating to clangorous.\n\nTo move chosen partials by musical intervals instead, use the pitch changer.",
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
        text: "Gives every partial its own envelope. The decay and release are scaled by each partial's frequency, so the high partials die before the low ones, like in anything struck or plucked. This one module makes a pluck or a bell sound natural. On sound, that takes a filter envelope and some luck.\n\nAt the pivot frequency, the times are as you set them. For each octave above the pivot, the times are multiplied by the ratio. For each octave below, they are divided by it. So a ratio of 0.5 halves the times every octave up, and a ratio of 1 treats every partial the same.\n\nThe decay and release are the times to fall by 60 dB. Pressing a key restarts every envelope.",
        inputs: &[
            ("partials", "The partials to shape."),
            ("attack", "How long each partial takes to rise, in seconds."),
            ("decay", "How long a partial at the pivot takes to fall 60 dB towards the sustain level, in seconds."),
            ("sustain", "The level each partial settles at while the key is held, from 0 to 1."),
            ("release", "How long a partial at the pivot takes to fall 60 dB after you let go of the key, in seconds."),
            ("pivot", "The frequency whose partials use the decay and release exactly as set, in Hz."),
            (
                "ratio",
                "The times are multiplied by this for each octave above the pivot, and divided by it for each octave below. Below 1, the highs decay first.",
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
        text: "Copies partials at intervals in semitones: octaves, fifths, chords, or anything in between.\n\nIn chord mode, every chosen partial sounds at every interval all the time. So one voice can play an octave and a fifth, or a whole chord, and everything after it shapes the result as one spectrum. Each copy takes its own slot, so the more intervals you use, the fewer partials are kept.\n\nIn particles mode, the copies come and go. Each particle is a little grain: a single chosen partial at an interval picked from the list. It swells and fades over about the duration, and sits at a random place within the spread. The density says how many start each second. A particle follows its partial for as long as it lasts, so it shares that partial's envelope and flutter. Sparse, short particles add glitter to a sound. Dense, long ones make a shimmering cloud of harmony around it.",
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
                "How loud the chosen partials are as they came in. In chord mode, this is the copy at 0 semitones. In particles mode, it is the partials the particles are drawn from. At 0, only the copies sound, so a list of \"-1\" moves the chosen partials down a semitone. Partials that aren't chosen always pass through unchanged.",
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
        text: "Frequency, amplitude, or ring modulation of partials by a sine wave, worked out exactly. Every partial becomes the sidebands that the modulation would create from it, so even the brightest FM never aliases.\n\nThe modulator is a sine at the ratio times the note's pitch. With the choosing, the depth can differ from partial to partial. For example, you can put heavy FM on the low partials and none above 3 kHz, which FM on sound can't do.\n\nFor FM, the depth is the index. About index + 1 sidebands on each side carry nearly all of the sound. So set sidebands to the highest the index reaches, plus one or two. With too few, the sound gets thinner rather than aliasing.\n\nEach carrier's sidebands take their own slots, so it keeps only as many carriers as fit in the render's partials. With the default of 1024, that is 113 carriers with 4 sidebands, or 60 with 8. For the brightest sounds, use FM on a sine or on a few partials.\n\nWhole-number ratios put every sideband on a harmonic, which gives the classic FM sounds. Other ratios give bells and clangs. An envelope on the index is what makes FM sound alive.\n\nFor a complete four-operator FM sound as partials, use the FM synth.",
        inputs: &[
            ("partials", "The partials to modulate: the carriers."),
            ("pitch", "The note's pitch, in semitones. The modulator's frequency is the ratio times this."),
            (
                "ratio",
                "The modulator's frequency, as a multiple of the pitch. Whole numbers sound harmonic. Others sound clangorous.",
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
        text: "Makes every chosen partial wander a little in level and pitch, each along its own random path, the way the partials of a bowed string, a breath, or a voice wander. This is what a perfectly still additive sound is missing to sound played rather than synthesized. A chorus or an LFO moves the whole sound together, but here no two partials move the same way. Each note gets its own paths.\n\nThe ratio makes partials above the pivot wander more and those below wander less, like a real instrument's high partials. Gentle depths, a dB or two and a few cents, add life. Deep, fast settings give a broken, crackling sound.",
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
        text: "An additive source that makes hard sync, the classic sweeping, tearing oscillator sound, as partials.\n\nA slave wave at the ratio times the note's pitch restarts at every cycle of the note. The harmonics of the resulting wave are worked out exactly, so sweeping the ratio, which is the whole point of sync, never aliases, at any ratio.\n\nWhole-number ratios give the plain wave that many times higher. Everything in between gives sync's formant-like peak, moving through the harmonics. Sweep the ratio with an envelope for the classic sync lead or bass.",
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
        text: "Distorts partials with no aliasing at all. It turns the harmonic partials into one cycle of their wave, puts that through one of the distortion module's shapes, and turns it back into partials. Every harmonic the shape creates lands exactly on a harmonic, no matter how hard you drive it.\n\nPartials that are not harmonics of the fundamental pass through untouched. With round on, each one is treated as the nearest harmonic instead.\n\nThe phase module before it changes how strongly the shape acts. Schroeder's phases make a much lower peak to clip than all phases at zero.\n\nThe fundamental is partial 1 if there is one, and otherwise the note. Everything it outputs is in the centre, so put a spread after it to widen the sound again.\n\nIt is made for harmonic sounds, because it builds its cycle on one fundamental. A whole resynthesized song is not one note's harmonics, so choose what it works on. For example, choose by frequency around the bass, say 30 to 120 Hz. The bass alone is then distorted on its own harmonics, and the rest of the song passes through as it was. When you choose partials, the fundamental is the lowest chosen partial within 40 dB of the loudest chosen one. To distort a whole mix, put a distortion after the render instead.",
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
        text: "An echo for every partial, each with its own delay time. You set the time at 1 kHz, and the tilt bends it across the spectrum. With the tilt below 0, the highs echo first and the lows after, so every echo falls down through the spectrum. With the tilt above 0, it goes the other way.\n\nWith feedback, each echo repeats, quieter each time. An echo keeps the pitch its partial had when it came in, so a glide or a melody echoes where it was.\n\nWith dry at the time on, the sound itself arrives at the time, instead of immediately. The echoes that come sooner lead up to it. With the tilt above 0, the lows below 1 kHz sweep up into the sound, and the highs trail after it.\n\nThe echoes use the second half of the render's partials, and the sound itself keeps the first half. So raise the render's partials for a full sound. Memory is kept for the longest delay, for every partial and every voice.\n\nFor a delay without feedback that spreads the sound out through its spectrum, with a gate that lets attacks through, use the spectral dispersion.",
        inputs: &[
            ("partials", "The partials to echo. It keeps up to half the list's slots of them, wherever they are in the list. Any beyond that are left out."),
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
                "Off by default, so the partials pass through immediately. When on, they pass through at the time, the delay at 1 kHz, once and without feedback. This keeps twice the memory.",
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
        text: "Delays every partial by its own time, and lets nothing through undelayed. You set the time at the pivot frequency. The slope adds or takes away a number of seconds for each octave away from the pivot, and the curve bends that. With the slope above 0, the lows sound first and the highs after. Below 0, it goes the other way.\n\nA few milliseconds across the spectrum makes a chirp, a zap on every attack, like a disperser. Tens of milliseconds or more spread a sound out through its spectrum, one partial at a time. Unlike a disperser, the times can be seconds long. Unlike the spectral echo, it has no feedback.\n\nWith transients on, attacks cut through. When an attack comes, the partials sound as they arrive, and the delayed ones drop away immediately, tails and all. After the attack passes and the hold runs out, the delayed partials fade back in over the release. With transients echoed on, the delay receives the attack too, so the attack comes again later, smeared through the spectrum like everything else. With it off, the attack sounds only once.\n\nWith dry at the time on, the sound itself arrives at the time too, and every partial that comes sooner leads up to it. Set the pivot at the top of the spectrum and the slope above 0, and the whole spectrum sweeps up into the sound: a whipcrack before every note. Set the pivot at the bottom and the slope below 0, and the spectrum falls into it instead. With transients on as well, the gate takes effect at the time, along with the sound. So each attack lands whole at the end of its own sweep, and the sweep drops away for it. For the same lead-up on any sound, not just partials, use the whipcrack in Rory's specials.\n\nA resynthesis's bins pass through intact. A sine made of several bins is delayed as one, because its bins share its frequency, and each delayed partial keeps its phase.",
        inputs: &[
            ("partials", "The partials to delay. It keeps up to half the list's slots of them, wherever they are in the list. Any beyond that are left out."),
            ("time", "The delay at the pivot, in seconds."),
            ("pivot", "The frequency where the time is set."),
            (
                "slope",
                "How the delay changes away from the pivot, in seconds per octave. Above 0, higher partials come later. Below 0, they come sooner. A delay is never less than 0.",
            ),
            (
                "curve",
                "How the octaves away from the pivot are counted. At 1, each octave counts the same. Above 1, the delay changes little near the pivot and quickly far from it. Below 1, it is the other way round.",
            ),
            (
                "sensitivity",
                "With transients on, how easily an attack opens the gate. At 1, the smallest rise opens it. At 0, nothing does.",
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
                "The gate, from 0 for closed to 1 for open, so the attacks can modulate anything else. With dry at the time on, it takes effect at the time.",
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
                "On by default, so the delay receives an attack too, and the attack comes again, delayed. When off, an attack sounds only once, as it came in.",
            ),
            (
                "dry at the time",
                "Off by default, so the undelayed partials sound only where the transients gate lets them through. When on, they sound in full at the time, the delay at the pivot, and the gate takes effect at the time with them.",
            ),
        ],
    },
    About {
        name: "magnet",
        text: "Pulls every chosen partial towards the nearest of a list of target frequencies. At a strength of 0 nothing moves; at 1 every partial sits on a target.\n\nTargets in semitones follow the note. For example, 0s, 4s, 7s, every 12s snaps a whole spectrum onto a major chord in every octave. That quantizes even noise or a resynthesized recording to harmony. Targets in hertz stay put regardless of the note, so you can squeeze a spectrum through fixed resonances, like a formant or the eye of a needle. Between 0 and 1, partials near a target beat against each other as they close in.\n\nDistance is measured in pitch, the way you hear it, and partials move evenly in pitch.\n\nWith normalize on, partials pulled onto the same target merge into one as the strength nears 1. The merged partial has their combined power, so the level stays steady from note to note. With it off, they add together at the phases they arrive with, which can produce anything from silence to all of them at full strength.",
        inputs: &[
            ("partials", "The partials to pull."),
            ("strength", "How far each partial moves towards its target, from 0 (not at all) to 1 (all the way)."),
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
                "Where semitone targets are counted from: the note you play, or partial 1 as it arrives. Partial 1 follows a stretched or shifted fundamental.",
            ),
            (
                "normalize",
                "On by default. Partials pulled onto the same target merge into one as the strength nears 1, keeping their combined power exactly. When off, they add together at the phases they arrive with.",
            ),
        ],
    },
    About {
        name: "lag",
        text: "Makes every partial follow its input slowly. Its level rises at the attack speed and falls at the release speed, and its frequency glides in pitch at the glide speed.\n\nThe spectrum smears over time, so fast changes blur into washes. A partial that stops fades out over the release instead of vanishing, and a new note's partials glide from the previous note's.\n\nHold freezes every partial where it is and ignores the input, so the sound stays on one moment. It's a spectral freeze, and it sounds lovely on resynthesis.",
        inputs: &[
            ("partials", "The partials to slow down."),
            (
                "attack",
                "How quickly a partial's level rises, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How quickly a partial's level falls, in seconds. It's a time constant like the attack. A partial that stops arriving fades at this speed too.",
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
        text: "A compressor on each chosen partial separately. Every partial above the threshold is turned down by the ratio, independently of the others. Then all of them are brought back up by the makeup gain.\n\nWith a low threshold and a high ratio, it evens the partials out, raising the quiet ones towards the loud ones, like OTT on a mix. The result is bright, dense, and forward. It's an exact version of what the spectral compressor does: each partial's level is known rather than measured, so there is no smearing and no latency.\n\nA ratio below 1 expands instead, pushing loud partials up and quiet ones down, for a sparser, more resonant sound.",
        inputs: &[
            ("partials", "The partials to compress."),
            ("threshold", "The level above which a partial is turned down, in dB."),
            (
                "ratio",
                "How hard it compresses. At 4, a partial rises 1 dB for every 4 dB it is above the threshold. At 50, it stays at the threshold. Below 1, it expands.",
            ),
            ("knee", "How gradually compression starts around the threshold, in dB."),
            (
                "attack",
                "How quickly a partial is turned down once it goes over, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            ("release", "How quickly it comes back, in seconds. It's a time constant like the attack."),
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
        text: "Combines two lists of partials into one, keeping every partial of both, each list at its own level. It reads up to 512 partials from each list: the lowest ones each source outputs.\n\nEvery partial keeps its number, so a module after this one that chooses by number chooses from both lists the same way.\n\nIf you connect two sources to one partials input, they are merged without separate levels. Use this module when you want to set each list's level.",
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
        text: "Moves each partial of one list towards the same partial of another. Frequency moves evenly in pitch; level, pan, and phase move in straight lines. At 0 you hear the first list, and at 1 the second. In between is a true blend of the two timbres, partial by partial, rather than a crossfade between two sounds. A partial that only one list has fades in or out where it is.\n\nThe morph only applies to the partials you choose. For example, put a saw into a and a square into b, set the morph to 1, and choose 1 to 2 kHz. The sound is then square-like in that band and a saw everywhere else, with soft edges between.\n\nTo have the morph move by itself, following how a sound changes, use the auto morph.",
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
        text: "A vocoder made of partials. The partials of a take on b's spectral envelope: how loud b is at each frequency. The partials stay at a's frequencies, but their levels follow b's. For example, a saw vocoded with a vowel's partials sings the vowel.\n\nFlatten removes a's own envelope first, because a vocoder's carrier should be flat. Then a's partials take b's levels, regardless of their own levels before. At 0, b's envelope is multiplied onto a's levels instead.\n\nWidth sets how closely b's envelope is followed. Narrow follows every one of b's partials; wide follows only its broad shape.",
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
        text: "Turns partials into sound. Every chain of additive modules ends with one. Each partial becomes a sine wave at its frequency, level, pan, and phase, and the sines are added together. A partial's level moves smoothly from one update to the next, about 1.3 ms apart at 48 kHz, so nothing steps or clicks.\n\nPartials at or above the ceiling are left out, and so is everything at or above half the sample rate, so additive sound never aliases. The ceiling also works as a perfect brick-wall low pass. Lower it to darken a sound with nothing ringing at the edge.\n\nThe CPU cost is proportional to the highest partial that sounds.",
        inputs: &[
            ("partials", "The partials to turn into sound."),
            ("ceiling", "The frequency at and above which partials are left out, in Hz."),
            (
                "phase",
                "Phase modulation of the whole sound, in cycles of the fundamental. Each partial moves its number times as far, the same way an oscillator's phase input moves its wave. An LFO here produces vibrato of the wave's position. An oscillator produces PM. Unlike the rest of additive, the sidebands this makes are created in the render, so fast, deep modulation can alias, as it would on any audio signal.",
            ),
        ],
        outputs: &[("audio", "The partials as sound.")],
        settings: &[(
            "partials",
            "How many partials the chain feeding it can hold, from 64 to 8192. The default is 1024. A source on its own rarely needs more than 1024, since that many harmonics reach the top of hearing even from the lowest bass note. What needs more are the modules that multiply partials (the stack, the intervals, and FM) and resynthesis of a full mix. Every voice uses CPU for the partials that sound: about 12 percent of a core for 4096 at 48 kHz.",
        )],
    },
    About {
        name: "pan",
        text: "Places a sound between left and right by turning the other side down. It's a balance control rather than an equal-power pan. At the centre, both sides are unchanged. A sound panned fully to one side is exactly as loud on that side as it was in the middle. The near side never gets louder, so a hard-panned sound is a little quieter overall than at the centre. An equal-power pan would keep its loudness the same.\n\nThe pan input is stereo: the left side of the sound follows the left channel of the modulator, and the right side follows the right. So a stereo modulator can move the two sides differently. To place a sound by time and tone, the way your ears locate it, use the binaural pan.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("pan", "Where the sound sits: -1 is fully left, 0 is centre, and 1 is fully right."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "binaural pan",
        text: "Places a sound the way a head hears it, rather than by turning one side down. When the sound moves to one side, it reaches the far ear a fraction of a millisecond later and duller, because the head shadows it. The near ear gets it brighter. On headphones it sounds outside your head. On speakers it sounds wider and more natural than a plain pan. Each ear's delay can drift slowly, so the sound wanders a little, like a signal through analog gear.\n\nIt places sounds from the left, around the front, to the right, but not behind or above you. Summed to mono it combs slightly, like any delay between the sides. For width that survives mono, use the imager.",
        inputs: &[
            (
                "audio",
                "The sound to place. A stereo sound keeps its sides: the left channel goes to the left ear and the right channel to the right ear.",
            ),
            (
                "angle",
                "Where the sound is, in degrees: -90 is fully left, 0 is in front, and 90 is fully right. Each ear follows its own channel of this input.",
            ),
            (
                "head",
                "The head's radius, in centimetres. 8.75 is an average head. A larger head increases the time difference between the ears, for a wider, exaggerated placement.",
            ),
            (
                "shadow",
                "How much of the head's shadow you hear. At 1 it's like a real head: the far ear is dull and the near ear is bright. At 0 there is none, and the sound is placed by time alone.",
            ),
            (
                "drift",
                "How far each ear's delay wanders, in milliseconds. At 0 the sound is still. Around 0.1 it wanders gently. Near 1 it swims.",
            ),
            ("drift rate", "About how often the drift changes direction, in hertz."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "envelope follower",
        text: "It's a peak envelope follower. It measures how loud a sound is and outputs that as a modulator, from 0 for silence to 1 at full level. Use it to duck one sound under another (sidechain), open a filter on every drum hit, or build an auto-wah.\n\nIt follows the peaks rather than the average loudness, so with fast times it traces the waveform itself. Below a release of about 7 ms, it starts following the cycles of low notes rather than their loudness. Its times are time constants: how long it takes to get 63 percent of the way there. Most compressors and followers work the same way, so settings from elsewhere mean the same here. It isn't clamped, so a sound peaking above 1 outputs a level above 1.",
        inputs: &[
            ("audio", "The sound whose loudness is measured. It is not passed through."),
            (
                "attack",
                "How quickly the level rises as the sound gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there, which is the figure most compressors show.",
            ),
            (
                "release",
                "How quickly the level falls as the sound gets quieter, in seconds. It's a time constant like the attack. Below about 7 milliseconds it starts to follow the individual waves of low notes rather than their loudness.",
            ),
        ],
        outputs: &[("level", "How loud the sound is, from 0 to 1.")],
        settings: &[],
    },
    About {
        name: "macro",
        text: "It's one of the 1024 controls the host can see and automate, as a signal. It runs from 0 to 1, or from -1 to 1 with 0 in the middle, and glides to each new value over 5 milliseconds so nothing clicks. You can set it here as well as in the host, and the patch remembers its value. Use it to make a patch's important controls available to host automation or a hardware controller.\n\nTwo macro modules on the same number move together, so one control can reach several parts of a patch.",
        inputs: &[],
        outputs: &[("value", "The macro's value, from 0 to 1, or from -1 to 1 if its range is set that way.")],
        settings: &[
            (
                "macro",
                "Which of the host's 1024 macros this one follows. Two macro modules on the same number move together.",
            ),
            (
                "range",
                "What the macro outputs across the host's range: 0 to 1, or -1 to 1 with 0 in the middle, so it can push what it modulates both ways. Changing it keeps what every modulation from it produces at each value. It also resets the macro to its designed position: the middle of -1 to 1, or the bottom of 0 to 1.",
            ),
        ],
    },
    About {
        name: "flow",
        text: "It's a patch within the patch, played as one module. From outside, it shows only its controls. Its maker names each control, sets its range, describes it, and sorts the controls into categories. A flow can be a whole synthesizer behind its own panel, or one knob that does the work of many. Open it to see and change how it is built.\n\nSave it as a flow file to use in other patches. Each patch keeps its own copy, and Update flow brings that copy up to date from the file.",
        inputs: &[],
        outputs: &[],
        settings: &[
            ("description", "What the flow is, as described by its maker."),
            (
                "version",
                "The flow's version, which its maker increases when it changes. Update flow reports the version it came from and the one it goes to.",
            ),
            ("file", "The flow file it was saved to or inserted from. Update flow reads this file again."),
            (
                "voicing",
                "How the modules inside play. As its modules: each plays per voice or for all voices, according to its own voicing. All voices: everything inside plays once for all the voices, like an effect, and a module that can only be per voice can't go inside. Its own voices: the flow becomes a group with its own note, and that note's polyphony settings turn its notes into voices separate from the patch's. So one part can be mono while another is poly. Signals coming in from outside reach every voice, and the output is the sum of the voices.",
            ),
            (
                "oversampling",
                "How many times the host's sample rate everything inside runs at: as the flow around it (off at the top of the patch), off, 2x, 4x, or 8x. A chain of distortions or a feedback loop inside then aliases far less, because it only returns to the host's rate where its sound leaves the flow. Audio coming in is upsampled and audio going out is downsampled by steep halfband filters, with a few samples of latency. Any other signal coming in is repeated for each of the faster samples, and any other signal going out uses the last of them. CPU cost multiplies by the same factor.",
            ),
        ],
    },
    About {
        name: "control",
        text: "It's one of a flow's controls: something the flow shows outside, under its label and category, with the description its maker wrote. Its type sets what kind of control it is.\n\nA number is set and modulated from outside and used inside, limited to its range. A choice outputs the chosen option. It also outputs a level for each option: 1 while that option is chosen and 0 otherwise, fading over 5 milliseconds. So each option's modules can be faded in and out, which is a way to switch whole arrangements of modules. Sound in brings sound into the flow, and out takes sound or any signal out of it.\n\nThree types have no ports. Exposed shows a part of a module inside the flow as it is: an input, a setting, or the whole module, including all the points of an MSEG. Wavetable offers a choice of whole wavetables for an oscillator inside. Choosing one rebuilds the oscillator, so it can click on a held note. Section names a category of the flow's controls and can show or hide everything in it.",
        inputs: &[
            (
                "value",
                "The number, in the control's unit, that the flow shows outside. Set it, nudge it, and modulate it like any parameter.",
            ),
            (
                "choice",
                "Which option is chosen, counting from 1. A modulation steps through the options one after another.",
            ),
            ("audio", "What the control passes through."),
        ],
        outputs: &[
            ("value", "The number, limited to between the control's lowest and highest."),
            ("choice", "The chosen option, counting from 1."),
            (
                "option #",
                "1 while this option is chosen and 0 otherwise, fading over 5 milliseconds when the choice changes. Multiply anything that belongs to the option by it.",
            ),
            ("audio", "What came in, unchanged."),
        ],
        settings: &[
            (
                "type",
                "What kind of control it is: a number, a choice, sound into the flow, or anything out of it. Exposed shows a part of a module inside the flow as it is. Wavetable offers a choice of whole wavetables for an oscillator inside the flow, with custom last. Section is a category of the flow, named by its own category setting, with a description and a condition for everything in it.",
            ),
            ("label", "What the control is called outside the flow. When empty, it uses the module's own name."),
            (
                "category",
                "Where the flow shows it: a category, or nested categories separated by commas, such as Oscillators, Oscillator 2.",
            ),
            (
                "description",
                "What Alt+Space reads for it outside the flow. A formula in braces is calculated each time it is read, from the control's value and any other control by its label: {2 ^ value * 20} Hz.",
            ),
            ("unit", "The number's unit, spoken after it."),
            ("lowest", "The lowest the number goes. Every modulation from it uses this as its bottom."),
            ("highest", "The highest the number goes."),
            ("options", "The choice's options, separated by commas, at most 16."),
            (
                "exposes",
                "The name of the module inside the flow that it shows. For a wavetable control, the wavetable oscillator it picks a table for.",
            ),
            ("tables", "How many tables it holds, from 1 to 16. A new one is a sine."),
            ("table #", "One of the control's tables, by name. Load a wavetable into it from a file."),
            (
                "shown by",
                "The label of a choice control in the same flow that decides when this control is shown (or, for a section, everything in its category). It is shown only while that choice is on one of the options in shown on. When empty, it is always shown.",
            ),
            (
                "shown on",
                "The options of the choice named in shown by, separated by commas, for which this is shown. On any other option it is hidden from the tree but keeps its value, its connections, and its host parameter.",
            ),
            (
                "randomized",
                "Whether Randomize changes this control, as set by its maker. A new number or choice is randomized. A new wavetable control is not, because swapping a table can click.",
            ),
            (
                "pinned",
                "Whether you have pinned this control. A pinned control stays where it is through every Randomize, regardless of its maker's setting. Kept through Update flow.",
            ),
            (
                "distribution",
                "How Randomize draws the number. Uniform: any value in its range is as likely as any other. Normal: centred on its mean with a spread of its sigma, and drawn again until it lands in the range. Hertz, times, and multipliers are drawn in equal ratios, the way they are heard.",
            ),
            (
                "random lowest",
                "The lowest Randomize draws, in the control's unit. Until set, it is the control's own lowest.",
            ),
            ("random highest", "The highest Randomize draws. Until set, it is the control's own highest."),
            (
                "mean",
                "Where a normal draw is centred, as a fraction of the way from the random lowest to the random highest, counted in octaves for hertz and times. 0.5 is the middle.",
            ),
            (
                "sigma",
                "How widely a normal draw spreads, as a fraction of the way from the random lowest to the random highest. 0.1 keeps most draws within a fifth of it.",
            ),
            (
                "weights",
                "How likely Randomize is to choose each option, separated by commas, in order. 1, 1, 3 makes the third three times as likely as either of the others, and 0 means never. An option left out has a weight of 1, except a wavetable control's custom, which has a weight of 0.",
            ),
            (
                "fitted",
                "Whether the fitter in the controller chooses this number when the flow is loaded or inserted, and how confident its maker is in its current value. At low confidence the fit's first tries go far from it. At high confidence they stay near. It fits within the control's range, or an exposed input's own range. Use it for a flow's most important numbers, about ten at most.",
            ),
            (
                "chosen",
                "Which table the oscillator plays, or custom, which is your own table. Choosing a table loads it into the oscillator whole, replacing what was there.",
            ),
            (
                "part",
                "The name of the input or setting of the exposed module that it shows. When empty, it shows the whole module, including all the points of an MSEG.",
            ),
        ],
    },
    About {
        name: "autostack",
        text: "Plays multiple copies of each module it applies to. All copies share the original's inputs and settings, so there's still only one module to edit. Its minimixer is copied too, so each copy has its own level, pan and dry wet.\n\nSerial chains each module's copies one after another: eight all-pass filters make a disperser, and four filters make a steeper one. It's the same as a module's own autostack setting, but for any number of modules at once.\n\nAlternating serial takes modules connected in a chain, such as a filter into a saturator, and repeats the whole chain: filter, saturator, filter, saturator. Use it to build a filter with saturation after every pole.\n\nParallel runs the copies side by side on the same input and sums them. Parallel average divides the sum by the count, so the level doesn't change. Modules connected in a chain are copied as a whole chain.\n\nConnections between two modules it applies to go copy to copy. Apply it to an LFO and to the filter the LFO modulates, and each copy of the filter is moved by its own copy of the LFO. Anything outside the stack is heard by every copy alike. What a copied modulator gives to modules outside the stack is set by outside hears.\n\nCopies of a module that uses randomness, such as noise or a Lorenz system, each draw their own. Other identical parallel copies are just louder, so functions make them differ. Each function has a formula and an output. Connect the output to any input of a module the autostack applies to, and that input is multiplied by the formula's value for each copy. In a formula, k is the copy number and m is the module's position in the chain, both starting at 1. Pitch times 2 ^ ((k - 1) / 12) puts each copy a semitone above the last. Cutoff times k makes a filter bank at the harmonics. Delay time times 1 + 0.1 * k smears an echo.",
        inputs: &[],
        outputs: &[(
            "function #",
            "The function's value for each copy. Connect it to an input of a module the autostack applies to, and it multiplies that input. Connected anywhere else, it outputs 1 and does nothing.",
        )],
        settings: &[
            ("count", "How many copies of each module to play, from 1 (just the module) to 64."),
            (
                "outside hears",
                "What modules outside the stack get from a copied module that isn't part of a serial chain, such as an LFO. First copy: only the first copy, as if it weren't stacked. Total: all copies added. Average: all copies averaged. Sound from parallel copies is always summed or averaged as the mode says.",
            ),
            ("functions", "How many functions it has, from 0 to 8. Each has a formula and an output."),
            (
                "function # formula",
                "The function's value for each copy: a formula using k, the copy number from 1 to the count, m, the module's position in the chain from 1, and n, the count. (k - 1) / (n - 1) runs evenly from 0 at the first copy to 1 at the last, whatever the count. A formula of 1 changes nothing.",
            ),
            (
                "mode",
                "How the copies are connected. Serial: each module's copies one after another. Alternating serial: a chain of modules repeated as a whole. Parallel: side by side, summed. Parallel average: side by side, averaged.",
            ),
        ],
    },
    About {
        name: "mid side processor",
        text: "Makes the modules it applies to work on only the mid of the sound, or only the side, and passes the other part through untouched.\n\nThe mid is what the left and right channels share: the centre of the stereo image. The side is the difference between them: the width. Apply this to a compressor to compress only the centre, to a high pass to clear the low end out of the sides, or to a distortion to dirty the width while the centre stays clean.\n\nYou don't need a split before the modules or a join after them, and the untouched part stays in time with the processed part even when a module adds latency. Each module hears the chosen part on both channels and its output is taken as that part again, so an effect that widens the sound, like a chorus, is narrowed to one channel. An oscillator it applies to plays entirely in the mid or entirely in the side.\n\nSet process to both and it makes a copy of every module it applies to. The originals work on the mid, the copies work on the side, and the two are added back together. The copies share the originals' settings and inputs, so there is still one set of modules to edit. In this mode it also has an output, side, which tells the two apart. Connect it to a parameter of one of the modules, and the modulation's minimum is the value the mid gets and its maximum is the value the side gets. That is how you compress the mid and the side by different amounts, or filter the side higher than the mid, with one module.",
        inputs: &[],
        outputs: &[(
            "side",
            "Appears when process is both. It is 0 for the copy that works on the mid and 1 for the copy that works on the side. Connected to a parameter of a module this applies to, it gives the mid the modulation's minimum and the side its maximum. Anything else it is connected to gets 0.",
        )],
        settings: &[(
            "process",
            "Which part the modules work on: mid, side, or both. With both, each module is copied, the original works on the mid and the copy works on the side.",
        )],
    },
    About {
        name: "compander",
        text: "Compresses sound on its way into the modules it applies to and expands it again on the way out, like tape noise reduction.\n\nAnything the modules add, such as tape hiss, bit crusher steps or the grit of a short delay, is pushed down along with the quiet parts when the sound is expanded. Level-dependent effects like distortion and waveshaping act more evenly on loud and quiet notes, while the notes keep their original dynamics.\n\nThe expander follows the level it receives, not the compressor's gain, so level changes made in between are exaggerated: reverb tails fade faster and filter cuts get deeper. Modules it applies to that are connected to each other are compressed once on the way in and expanded once on the way out.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "ratio",
                "How hard it compresses and expands, from 1 (not at all) to 8. At 2, a 2 dB change at the input becomes 1 dB in between and 2 dB again at the output.",
            ),
            (
                "attack",
                "How fast the level detectors respond to rising levels, as a time constant in seconds: 0.001 is 1 ms. Shorter catches the start of a note sooner.",
            ),
            (
                "release",
                "How fast the level detectors respond to falling levels, as a time constant in seconds. Shorter tracks the sound more closely but distorts low notes more. Longer is smoother but lets more of the added noise through after a loud sound.",
            ),
        ],
    },
    About {
        name: "oversampler",
        text: "Runs the modules it applies to at 2, 4 or 8 times the host's sample rate to reduce aliasing: the harsh, out-of-tune tones that distortion, hard sync and fast modulation produce when they create frequencies too high for the sample rate.\n\nModules it applies to that are connected to each other are oversampled as one chain, converted up once on the way in and down once on the way out. So apply it to the whole chain rather than parts of it. For audio-rate modulation such as FM, apply it to the modulator too.\n\nCPU cost multiplies by the oversampling factor. If a module is also inside an oversampled flow, the higher of the two rates is used.",
        inputs: &[],
        outputs: &[],
        settings: &[("oversampling", "How many times the host's sample rate to run at: 2x, 4x or 8x.")],
    },
    About {
        name: "undersampler",
        text: "Runs the modules it applies to at a fraction of the host's sample rate.\n\nWith antialiasing off, it's a sample-rate reducer for anything: an oscillator, filter or reverb running at 6 kHz, with the aliasing and stepped edges of an early sampler. With antialiasing on, the sound is just duller, which also makes it a way to run an expensive module cheaply when its top end isn't needed. Pitches and times are unaffected.\n\nModules it applies to that are connected to each other are undersampled as one chain. Modules that are oversampled, by a flow or an oversampler, are not undersampled.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "divide by",
                "What the host's sample rate is divided by, from 2 to 64. At 48 kHz, 4 gives 12 kHz and 8 gives 6 kHz.",
            ),
            (
                "antialiasing",
                "The low-pass filter applied on the way in and out. Off: no filtering, so frequencies above half the lower rate alias and the output is stepped. Gentle: smooth with the least ringing, but lets a little aliasing through near the top and dulls the top third. Steep: cuts much harder and keeps more of the top. Brickwall: keeps nearly everything below half the lower rate, but rings at the cutoff, which can sound like a faint whistle on sharp sounds.",
            ),
        ],
    },
    About {
        name: "time multiplier",
        text: "Multiplies all time values (except some relating to pitch) of the modules it applies to, effectively speeding them up or slowing them down, without artifacts or the need to manually modulate each individual parameter.\n\nThe multiplier can be modulated like any other input. Modulate it per voice from the key or velocity to shorten the envelopes of high or hard notes, like a DX7's rate scaling.\n\nDelay memory isn't resized, so a slowed delay stops at its longest time. Several time multipliers on one module multiply together.",
        inputs: &[(
            "multiplier",
            "The speed: 1 changes nothing, 2 doubles rates and halves times, and 0.5 does the opposite. Limited to between 1/1024 and 1024.",
        )],
        outputs: &[],
        settings: &[],
    },
    About {
        name: "morph",
        text: "It's one position that moves many things, each along its own path. Each target holds a value for each of up to eight snapshots, spaced evenly from the first at 0 to the last at 1. It outputs its value at the current position directly into the input it is connected to, in that input's units. Modulate the position to sweep the whole set at once: one knob for a growl that moves a filter, a drive, and a warp, each the way you set it.\n\nA target can move between snapshots in a straight line, or exponentially (in equal ratios), which suits hertz and times. Connecting a target copies the input's value into every snapshot and sets the input itself to 0, so nothing changes until you change a snapshot.",
        inputs: &[("position", "Where the morph is, from 0 at the first snapshot to 1 at the last.")],
        outputs: &[("target #", "The target's value at the position, in the units of the input it is connected to.")],
        settings: &[
            ("snapshots", "How many snapshots, from 2 to 8, evenly spaced along the position."),
            ("targets", "How many targets the morph moves, from 1 to 16."),
            ("target # snapshot #", "The target's value at this snapshot."),
            (
                "target # space",
                "How the target moves between snapshots. Straight, in equal steps, suits decibels, semitones, and plain numbers. Exponential, in equal ratios, suits hertz, times, and multipliers, so equal moves sound like equal steps.",
            ),
            ("target # unit", "The unit its values are spoken in."),
        ],
    },
    About {
        name: "round robin",
        text: "It counts the notes played on the whole instrument and gives each note its own step, by its order setting: in turn or at random. The step stays the same for as long as that note sounds. With two steps and the order set to in turn, alternate notes get 0 and 1. Use it to switch between two timbres, or to pan notes left and right alternately, the way a round robin varies a sampled instrument.",
        inputs: &[],
        outputs: &[(
            "step",
            "The step of this voice's note, from 0 for the first to 1 for the last, evenly spaced in between.",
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
        name: "note timing",
        text: "What the host's score says about the note a voice plays, as a signal: how long the note is written, where it starts in the song or in its section, or how long it is until the next note. Its reads setting chooses which. Every value is in minims, so a minim is 1, a crotchet 0.5, and a quaver 0.25. That's the same scale as tempo sync, where a second lasts a minim: a time in seconds on a tempo-synced module that is given the length lasts exactly as long as the note is written, at any tempo.\n\nThe value is taken when the note starts and stays the same for as long as it sounds. Only a host that has the score can say any of this, which Music Editor does. In any other host every note counts as a crotchet at the start of the song with the next note a crotchet later, and this module isn't offered in the list of modules. In Music Editor, a key you play by hand counts as a note of the grid's length.",
        inputs: &[],
        outputs: &[(
            "value",
            "What its reads setting chooses about this voice's note, in minims.",
        )],
        settings: &[(
            "reads",
            "Which fact about the note it gives. Length is how long the note is written, however it's articulated or played. Position in song is how far into the song the note starts, counted along the way the song is played, repeats included. Position in section is how far into its section the note starts, counted from the start of the section the note is written in, and it's the position in the song for a note that isn't in a section. Time until next note is how long after this note starts the next one starts on the same track, and it's the note's own length for the last note.",
        )],
    },
    About {
        name: "flip-flop",
        text: "It jumps between -1 and 1 each time its trigger opens, so it flips at half the rate of its input. When you feed it a square wave, it outputs a square an octave lower, which is how classic synthesizers made their sub-oscillators. When you feed it a clock or a gate, it halves it, opening every other time.\n\nIts jumps are smoothed by polyBLEP, like the basic waves oscillator's, so it doesn't alias and is clean enough to use as audio. The cost is one sample of latency.",
        inputs: &[("trigger", TRIGGER)],
        outputs: &[(
            "audio",
            "The output, jumping between -1 and 1. It has one sample of latency, which lets it smooth each jump.",
        )],
        settings: &[(
            "retrigger",
            "When a note resets it to -1. Every note resets it for each note. First note resets it only for a note played after silence. Free running never resets it.",
        )],
    },
    About {
        name: "Lorenz",
        text: "It's the Lorenz attractor, the classic system of chaos theory, run in real time. Its three outputs wander endlessly and smoothly. They never repeat and never run away. x swings between two sides, staying on each for a while before crossing at irregular moments. y moves much like x, a little ahead. z rises and falls in loops without crossing sides.\n\nWhen slow, it's an LFO that never loops, for organic drift. When very fast, it becomes a chaotic, buzzing tone. It's global by default, and notes don't restart it. When it is set to per voice, every note wanders differently. Each copy made by an autostack wanders differently too.",
        inputs: &[(
            "speed",
            "How fast the system runs. At 1 it swings from one side to the other about once a second. Doubling it doubles the speed.",
        )],
        outputs: &[
            (
                "x",
                "The system's first value, from about -1 to 1. It swings between two sides, staying on each for a while before jumping across.",
            ),
            ("y", "The system's second value, from about -1 to 1. It moves much like x, a little ahead of it."),
            ("z", "The system's third value, from about -1 to 1. It rises and falls in loops, without crossing sides."),
        ],
        settings: &[],
    },
    About {
        name: "comparator",
        text: "It outputs 1 while one signal is at or above another, and 0 once it falls below by a margin you set. The margin stops the output chattering when the two are close. That margin is called hysteresis, and a comparator with it is often called a Schmitt trigger.\n\nIt turns any signal into a gate: open whenever an LFO is above a level, or whenever one sound's level is above another's.",
        inputs: &[("a", "The signal being compared."), ("b", "The level it is compared against.")],
        outputs: &[("out", "1 while a is at or above b, and 0 once a falls more than the hysteresis below b.")],
        settings: &[(
            "hysteresis",
            "How far a must fall below b before the output turns off again. A small amount stops a noisy signal near b from making the output flicker.",
        )],
    },
    About {
        name: "logic gate",
        text: "It combines two gates with and, or, xor, or just the first gate. Any of these can be inverted, which gives nand, nor, xnor, and not. It outputs 1 or 0. The list offers each of the seven as its own entry under gates.\n\nEach input counts as open at 0.5 and above, and closed only once it falls below 0.45, so a signal hovering around the middle doesn't make it flicker. Use it to build rhythms from simpler ones, or to open something only when two conditions are both true.",
        inputs: &[("a", GATE_A), ("b", GATE_B)],
        outputs: &[("out", "The result, 1 or 0.")],
        settings: &[
            (
                "operator",
                "How the two gates are combined. And is 1 when both are open. Or is 1 when either is open. Xor is 1 when exactly one is open. A passes the first gate alone, which is useful with invert.",
            ),
            (
                "invert",
                "When on, the output is inverted: and becomes nand, or becomes nor, xor becomes xnor, and a becomes not a.",
            ),
        ],
    },
    About {
        name: "arithmetic",
        text: "It does simple arithmetic on signals: the smaller or larger of two, their difference, the absolute value of one, or a crossfade between two. The list offers each as its own entry. Its output is sound, so it works on audio as well as on modulators.\n\nOn signals between 0 and 1, min and max behave like a soft and and or. Use min to limit one modulation by another, and max to let the higher one win. On sound, the absolute value is a full-wave rectifier, which raises the pitch an octave.",
        inputs: &[
            ("a", "The first signal."),
            ("b", "The second signal."),
            ("mix", "How far the crossfade has gone from a to b, from 0 for only a to 1 for only b."),
        ],
        outputs: &[("out", "The result.")],
        settings: &[(
            "operator",
            "The operation. Min outputs the smaller of a and b, and max the larger. On signals from 0 to 1, min works like a soft and, and max like a soft or. Difference outputs a minus b. Absolute value outputs a without its sign. Crossfade blends from a to b by the mix.",
        )],
    },
    About {
        name: "formula",
        text: "It applies a formula to its input. You type a formula of x, such as x ^ 2 or 0.0001 * 100 ^ x, and the output is that formula applied to whatever comes in.\n\nUse it to bend a straight modulation into a curve: a velocity curve, or a number that should change a hundredfold across the keyboard, like a piano's inharmonicity. To bring a key or velocity to 0 to 1, modulate x with a minimum of 0 and a maximum of 1. The output then declares the formula's lowest and highest values over its range, so a modulation from it knows its limits too.\n\nWhere the formula has no finite answer, such as the square root of a negative number, the output is 0.",
        inputs: &[
            (
                "x",
                "The formula's input, used unchanged. Modulate it from 0 to 1 to bring a key or a velocity into the range.",
            ),
            (
                "reset",
                "Clears the memory each time it rises through 0.5. A square LFO, a gate, or a counter here clears it in rhythm.",
            ),
        ],
        outputs: &[(
            "out",
            "The formula of x. With a range of -1 to 1 or 0 to 1 and no memory, x is clamped to the range, so the output stays within the formula's lowest and highest. With any, or with a memory, it is not clamped.",
        )],
        settings: &[
            (
                "formula",
                "The formula of x, written the same way as the wavetable and MSEG formulas: x ^ 2 and sqrt(x) for velocity curves, 1 - x to invert it, if(x < 0.5, 0, 1) for a switch, 0.0001 * 100 ^ x for a piano's inharmonicity across the keyboard. The snippets beside the box have these.",
            ),
            (
                "range",
                "The range of x. -1 to 1 and 0 to 1 clamp values beyond the ends. With any, the formula is calculated live for whatever comes in, such as a key as a key or a frequency in hertz, at a slightly higher CPU cost. The output declares the formula's lowest and highest over the range, or -1 to 1 for any, so choose the range the input will use.",
            ),
            (
                "memory",
                "What the function remembers of its past output. Off remembers nothing. Max outputs the highest value the formula has reached since it was last reset, and min the lowest: the hardest note of a phrase, or the furthest a wheel has been pushed. Formula lets the formula read its output from the previous sample as m: max(x, m * 0.9995) is a peak that decays, m + (x - m) * 0.01 smooths, and m + x counts up.",
            ),
            (
                "reset",
                "When the memory is cleared. Each note: when a note begins on its voice. All notes released: when a note begins with no key already held, so a legato phrase shares one memory. Reset input: when that input rises.",
            ),
        ],
    },
    About {
        name: "DSP code",
        text: "It runs a program you type, once for every sample of sound. Use it to learn DSP by writing filters, oscillators, delays and distortions from their equations, or to try an idea out before it has its own module.\n\nEach line gives a variable a value. y = y + 0.1 * (x - y) is a gentle low pass: at each sample, y moves a tenth of the way to x. A variable's past is written the way a textbook writes it: y[n-1] is y one sample ago, and x[n-2] is x two samples ago. So a difference equation from a book can be typed almost exactly as it is printed.\n\nYou declare the variables in the settings: how many there are, then each one's name, kind and type. The kind says where the variable lives. An input is a port that sound or modulation comes into. An output is a port that sends a signal out of the module. A state stays inside the module and is remembered from one sample to the next. A name you give a value without declaring it is a scratch value, calculated again each sample and then forgotten.\n\nThe type says what the variable does by itself, and there are twenty. Some remember: history, delay line and array. Some keep a value in bounds as you assign it: phase, clamped, wrapped, folded, saturated and whole. Some move by themselves over time: smoothed, slewed, decaying, timer, integrated and differentiated. Some make or measure a signal: trigger, noise and measured. Complex holds a complex number. Each type is a few lines of DSP you would otherwise write by hand, and the description of the type setting says what those lines are. So you can use a type first, and write it yourself once you want to know how it works.\n\nThe language is the formula language of the wavetable editor, with one statement per line. sr is the sample rate, and pi, tau and e are the numbers. The functions include sin, cos, tanh, exp, ln, sqrt, abs, floor, frac, min, max, clamp, lerp, db, and if(test, then, otherwise). y += x adds to y, and -=, *= and /= work the same way. # begins a comment. for k in 0..4, some lines, and end repeat those lines with k as 0, 1, 2 and 3. fn name(a, b), some lines, return and a value, and end define a function, so a filter written once can be used many times.\n\nEvery variable can have a unit, such as hz, seconds or radians. The units are checked when the code is compiled, following the rules of physics. hz cannot be added to seconds, and sin takes radians, so forgetting tau is caught before you hear it.\n\nThe inspector, Alt+E, is how you find out what your code is doing. For each variable you set to be watched, it tracks the value, lowest and highest, mean, RMS, peak and zero crossings while the code plays. It also counts the values that were not a number or were infinite, which is how you find where a filter you wrote is blowing up.\n\nThe code runs once for each side, left and right, each with its own memory, unless the channels are set to together. It can be oversampled, and sr is then the higher rate. A second piece of code, the spectrum, works on the sound's frequency bins rather than its samples. A code module is saved as a .ccm file and loaded from one. #! use followed by a name imports the functions of a .ccm file that is next to the code's own file or in the library folder.",
        inputs: &[],
        outputs: &[],
        settings: &[
            (
                "code",
                "The program, one statement per line, or several separated by semicolons. A state or an output read before a line assigns it has its value from the previous sample, so phase = frac(phase + 440 / sr) keeps advancing. v[n-k] is v from k samples back, within its history. A delay line can also be read at a moving position, d[n - t]. Code that does not compile is rejected with the line and the reason. Code that breaks because the variables changed is kept, shows the reason here, and is silent until it is fixed. A function, written as fn lowpass(s, x, c), then s = s + c * (x - s), return s, and end, each on its own line, is inserted in place wherever it is called. It can read its arguments, the variables it assigns, and the module's variables. A variable passed to it by name alone is that variable itself, so lowpass(a, x, 0.5) keeps its memory in the state a. A complex state z is read as z, z.re, and z.im: z = z * polar(0.999, tau * 440 / sr) + x rings at 440 Hz. cis, complex, conj, exp, re, im, abs, and arg create and take apart complex numbers.",
            ),
            (
                "spectrum",
                "Code that runs on the sound's spectrum. Every output of the code above is cut into windows, each window is transformed, and this code runs once for each bin of each window, starting from the lowest. A bin is read through these names: bin is its number, f is its frequency in hz, mag is its magnitude (a sine of amplitude 1 reads 1), and phase is in radians. channel is 0 for the left and 1 for the right, so each side can be treated differently. Assign new values to mag and phase to change the bin: mag = if(f < 1000, mag, 0) is a steep low pass, and mag = mags[bin] * 0 + mag leaves the sound unchanged. mags[k] and phases[k] read the whole window, so a bin can read the bins above it. mag[n-1] is the bin below. States and arrays here belong to the spectrum code and are kept from bin to bin and window to window, so prev[bin] is that bin's value in the previous window. The module's inputs are read once for each window. A spectral chorus moves each bin's phase by its own slow wave. A separate seed for each bin is frac(sin(bin * 12.9898) * 43758.5453). When empty, there is no spectrum processing and no latency.",
            ),
            (
                "window",
                "How many samples each window of the spectrum holds. Larger windows resolve frequency more finely, with a bin every sr / window hertz, but smear fast changes, so attacks blur into atmosphere. Smaller windows keep attacks sharp but resolve frequency coarsely. The latency is a window and a quarter at an overlap of 4: 2048 and 512 samples, about 53 ms at 48 kHz.",
            ),
            (
                "sections",
                "What the spectrum's code runs on. Bins: every bin of the window, evenly spaced sr / window hertz apart, so a low octave has only a few and a high octave has very many. Bands: bands with a set number per octave, evenly spaced the way the ear hears them, over ten octaves from 20 Hz to 20480. Anything below goes into the lowest band and anything above into the highest. The code runs once for each band. It reads band, its number from 0, f, its centre, and mag, its level, where a sine of amplitude 1 reads 1. Whatever it does to mag and phase is applied to every bin in the band: mag = mag * 0.5 halves it, and phase = phase + 1 rotates it by a radian.",
            ),
            (
                "bands per octave",
                "How many bands per octave the spectrum's code runs on, when its sections are bands: 1 is an octave each, 3 is a third of an octave like a graphic equaliser, and 12 is a semitone. A band holds the bins whose frequencies fall in it, so with a small window the lowest bands can be empty.",
            ),
            (
                "overlap",
                "How many windows of the spectrum overlap: a new window starts every window divided by this many samples. More is smoother, especially where bins are changed a lot, and CPU cost multiplies by the same amount.",
            ),
            (
                "variables",
                "How many variables the code has. A new one is a state named v followed by its number. Reducing the count removes the last ones first.",
            ),
            (
                "oversampling",
                "Runs the code at 2, 4, or 8 times the sample rate. The inputs are upsampled and the outputs downsampled by steep filters, so frequencies that a nonlinear line creates above half the sample rate are removed instead of aliasing. sr is then the higher rate, and a history counts samples at that rate. None by default.",
            ),
            (
                "channels",
                "Apart: the code runs once for each side, left and right, each with its own states, and reads an input as x. Together: it runs once for both sides with shared states, and reads and assigns each input and output as a pair, x.left and x.right. Use together for mid and side, cross feedback, and anything else that needs both sides at once.",
            ),
            (
                "seed",
                "Where rand's numbers start. rand returns a number from -1 to 1, drawn again each time the code calculates it. The sequence is the same every time the patch plays from the same seed, and it restarts when the code's memory resets. Each voice, each side, and each channel of the spectrum draws its own sequence, so voices and sides differ. A different seed gives different numbers.",
            ),
            (
                "reset",
                "When every state and history returns to 0. Each note: when a note begins on its voice. All notes released: when a note begins with no key already held. Never: the code keeps ringing through every note, which suits a global effect's tail.",
            ),
            (
                "library",
                "The function files the code imports with #! use, stored with the patch so that it plays where the files aren't available. Not shown: it is built when code is sent, from the code's own folder and the library folder.",
            ),
            (
                "variable # name",
                "The variable's name in the code: letters, digits, and _, starting with a letter. For an input or an output, it is also the port's name.",
            ),
            (
                "variable # kind",
                "Input: comes into the module, read only. State: kept from sample to sample, inside the module. Output: a state the module sends out.",
            ),
            (
                "variable # type",
                "What the variable does by itself. Each type has its own settings, which are shown below once it is chosen. The settings of the other types are kept but hidden.\n\nNumber: a plain value. An input is what comes in now. A state or an output keeps what you last assigned, so reading it before a line assigns it gives its value from the sample before, and y[n-1] reads the same. That alone is enough for feedback: y = y + 0.1 * (x - y).\n\nHistory: remembers a number of its last samples, set by its history setting. v[n-1] is one sample back and v[n-k] is k back, where k is a whole number written in the code. An input needs this type to be read even one sample back. FIR filters and biquads are made of it: y = 0.5 * x + 0.5 * x[n-1] is the mean of two samples, the simplest low pass.\n\nDelay line: a history that can also be read at a moving position, and between samples. d[n - t] is d as it was t samples ago, where t is anything the code calculates, such as a time in seconds multiplied by sr. Its interpolation setting sets how it is read between two samples. It is the type for echoes, comb filters, chorus, flangers and plucked strings: d = x + 0.5 * d[n - t] is a comb with feedback.\n\nPhase: a state or an output kept from 0 up to 1, wrapping round as you assign it. With f an input in hz, ph = ph + f / sr goes through one cycle f times a second, and sin(tau * ph) is then a sine at f. It is the core of an oscillator, and is the same as writing frac yourself. It is measured in cycles, so sin(ph) without tau is rejected.\n\nSmoothed: glides to what you assign it rather than jumping. It is a one-pole low pass, the simplest filter there is: at each sample it moves a fixed fraction of the distance left. Its time is how long it takes to go 63 percent of the way. A smoothed input glides to whatever comes in, which stops a stepped control from clicking. With a release different from its time, it falls at a different speed than it rises, so env = abs(x) is an envelope follower.\n\nArray: a state with many places, set by its length, read as a[k] and written as a[k] = value. Places are counted from 0 and wrap round, so the place after the last is the first. Use it for a filter's coefficients, a table of your own, or a buffer you read and write wherever you like. It can be read between its places by its interpolation, and can have rows and columns, read as m[i, j]. Each place can behave like another type, set by its elements setting. Only a state can be an array, and the inspector cannot watch one.\n\nClamped: limited to between its low and its high when you assign it, or when it comes in. Past an end, it stays at the end. On sound this is a hard clip, the harshest distortion; on a control it is a safety limit.\n\nWrapped: kept between its low and its high by wrapping round, so a value past the high comes back in at the low. A phase is a wrapped value from 0 to 1. Use it for angles, and for positions that go round.\n\nFolded: kept between its low and its high by turning back at the ends, like a ball bouncing between two walls. y = 3 * x on a folded output is a wavefolder: the louder the sound, the more times it folds and the brighter it gets.\n\nSaturated: bent smoothly towards its limit by its curve, like tape and valves. Quiet sound passes almost unchanged, and loud sound is squashed. Tanh is the classic soft clip.\n\nWhole: rounded to a whole number when you assign it, using its rounding setting, and wrapped back to 0 at its modulo if it has one. Use it for a counter of steps: step = step + t with a modulo of 8 counts from 0 to 7, over and over.\n\nSlewed: a state or an output that moves towards what you assign it at a limited speed, set by its rise and fall, in its unit per second. Unlike a smoothed value, it moves in a straight line and arrives exactly. It turns a gate into a ramp, and makes a glide whose time depends on how far it has to go.\n\nDecaying: a state or an output that falls towards 0 by itself, losing 63 percent of its value in its time, starting from the value you assign. This is exponential decay, the way a struck or plucked object fades. env = max(env, gate) jumps to 1 with a gate and decays once the gate ends.\n\nTimer: a state or an output that counts up by itself, in seconds, or in samples where that is its unit. Assign it 0 to restart it: t = if(trig, 0, t) is the time since the last trigger.\n\nIntegrated: a state or an output you assign a rate, and it reads as the running total. This is the integral of calculus, done a sample at a time: at each sample it adds the rate divided by sr. Assigned a frequency in hz, it reads in cycles, which is how a frequency becomes a phase. With a time, it leaks back towards 0; at 0 it never leaks. It can only be assigned with =.\n\nDifferentiated: a state or an output you assign a value, which reads as how fast that value is changing, per second. This is the derivative: this sample's value minus the last one's, multiplied by sr. On sound it is a gentle high pass, rising 6 dB per octave, and its numbers are large, so turn them down. On a control it is the control's speed. It can only be assigned with =.\n\nTrigger: an input that reads 1 for the one sample at which it crosses its threshold, and 0 the rest of the time. Its edge chooses whether that is going up, going down, or either. held = if(t, x, held) is a sample and hold, and count += t counts. Only an input can be a trigger.\n\nNoise: a state or an output that is a new random value at each sample. The code only reads it. Its distribution chooses uniform, Gaussian, pink, brown, or a slow walk between a low and a high.\n\nMeasured: a state or an output you assign once a sample, which reads as a measurement of the most recent values it was given. Its length sets how many, and its statistic chooses their mean, RMS, least or greatest. A mean over a length is a moving average, which is itself a low pass filter. As a peak, it holds the greatest magnitude and lets it decay over its time, like a meter.\n\nComplex: a complex number, kept as two states, z.re and z.im, and read and assigned as one, z. Multiplying by polar(r, angle) rotates it by the angle and scales it by r, so z = z * polar(0.999, tau * 440 / sr) + x is a resonator ringing at 440 Hz. This is what a filter's pole is. Only a state can be complex, so assign its parts to outputs, such as y = z.re. The inspector cannot watch one.",
            ),
            (
                "variable # history",
                "How many samples back a history or a delay line reaches, at the code's rate: 48000 is a second at 48 kHz.",
            ),
            (
                "variable # interpolation",
                "How a delay line or an array is read between its samples. None: the previous whole sample, which steps as the position moves. Linear: a straight line between the two samples on either side. Cubic: a curve through four samples, which is smoother. An array wraps around when it is read between its last place and its first. An array with rows and columns is read along a straight line in each direction.",
            ),
            (
                "variable # time",
                "For a smoothed value, how long it takes to glide 63 percent of the way to its target when rising, in seconds. For a decaying value or a peak, how long it takes to fall 63 percent of the way to 0. For an integrated value, how long it takes to leak 63 percent of itself away. At 0 it never leaks.",
            ),
            (
                "variable # release",
                "How long a smoothed value takes to glide 63 percent of the way down, in seconds. Use it when the value should fall at a different speed than it rises, like an envelope follower: a short time and a long release follow a sound's peaks. As long as the time, it follows the time.",
            ),
            (
                "variable # low",
                "The lowest a clamped, wrapped, or folded value is kept at, or the lowest a noise walk goes.",
            ),
            (
                "variable # high",
                "The highest a clamped, wrapped, or folded value is kept at, or the highest a noise walk goes.",
            ),
            (
                "variable # curve",
                "How a saturated value bends towards its limit. Tanh: the gentlest, never quite reaching it. Cubic: reaches it and goes flat. Sine: the same, but rounder. Hard: clamped at the limit, a hard clip.",
            ),
            ("variable # limit", "The most a saturated value reaches, in either direction from 0."),
            (
                "variable # rounding",
                "How a whole value is rounded: to the nearest whole number, down, up, or towards 0.",
            ),
            (
                "variable # modulo",
                "Where a whole value wraps back to 0, like a step sequencer's step: 8 counts 0 to 7. 0 never wraps.",
            ),
            ("variable # rise", "How fast a slewed value can rise, in its unit per second."),
            ("variable # fall", "How fast a slewed value can fall, in its unit per second."),
            (
                "variable # edge",
                "When a trigger reads 1. Rising: the sample its input goes above the threshold. Falling: the sample it goes back below. Either: both.",
            ),
            (
                "variable # threshold",
                "The level a trigger's input crosses to fire: 0.5 for a gate, 0 for the zero crossings of a sound.",
            ),
            (
                "variable # distribution",
                "The kind of noise. Uniform: every value from -1 to 1 is equally likely, like rand. Gaussian: the bell curve, occasionally beyond 1. Pink: falling 3 dB per octave, which sounds even to the ear. Brown: falling 6 dB per octave, a rumble. Each of these is about as loud as rand. Walk: wandering between the low and the high, at most the speed per second.",
            ),
            ("variable # speed", "The most a noise walk can move in a second."),
            (
                "variable # statistic",
                "What a measured value measures of its most recent values: their mean, their RMS, the least, the greatest, or a peak. A peak holds the greatest magnitude and decays over its time, like a meter.",
            ),
            (
                "variable # takes sound",
                "Whether this input is a sound input. It is offered for an input with no unit, or a gain. When it is on, inserting the module into a signal path connects the sound to this input, bypassing the module passes that sound through, and the controller shows it as a sound input rather than a value. If more than one is on, the first is used. It is on by default for a new module's x, and off for variables you add.",
            ),
            (
                "variable # unit",
                "The unit the code reads it in: none (a plain number), hz, seconds, samples, db, a gain, semitones, cycles, radians, metres, or metres per second. Units are checked when the code is compiled, following the rules of physics. hz times seconds is cycles, and hz cannot be added to seconds. tau times cycles is radians, and sin and cos take radians, so sin(phase) is rejected and sin(tau * phase) is accepted. A length divided by a speed is a time. When a level in db meets a gain, it is converted to the equivalent gain, and each such conversion is listed. An integrated value is assigned in its unit per second, and a differentiated one in its unit times seconds.",
            ),
            (
                "variable # given in",
                "The unit an input arrives in, when that differs from the unit the code reads it in. Semitones read in hz is a pitch, which a modulation moves evenly in pitch. db read as a gain is a level, which moves evenly in loudness. Milliseconds are read as seconds. Octaves, semitones, or cents are read as a ratio of frequencies, and cents as semitones. Degrees are read as cycles or radians, and each of those as the other. Centimetres and millimetres are read as metres.",
            ),
            (
                "variable # key tracking",
                "How far an input that arrives in semitones and is read in hz follows the note. At 1 it counts its semitones from the note the voice plays, so 0 is the note and 12 is an octave above. At 0 it counts from the A at 440 Hz.",
            ),
            (
                "variable # length",
                "How many places an array has, counting from 0: a[0] is its first, and a place past its last wraps around to its first, so a[k + 1] at the end is a[0]. With more than one column, this is the number of rows. For a measured value, it is how many of its most recent values it measures.",
            ),
            (
                "variable # columns",
                "How many places each of an array's rows has. 1 is an array of one row. More makes it rows and columns, read and assigned as m[i, j], each wrapping around within its own, so a wavetable's frames can be its rows.",
            ),
            (
                "variable # elements",
                "What each of an array's places does when it is assigned a value: a number, or a phase, clamped, wrapped, folded, saturated, whole, smoothed, or slewed, behaving like a variable of that type with that type's settings. An array of phases is a bank of oscillators.",
            ),
            (
                "variable # values",
                "The initial values of an array's places, which they also return to when it is reset: numbers separated by commas, such as 0.5, 0.25, 0.25 for a filter's coefficients, row by row. Places past the last value are 0.",
            ),
            (
                "variable # watch",
                "Whether the inspector watches it. Alt+E on the module opens the inspector. For each watched variable, it tracks the current value, lowest and highest, mean, standard deviation, RMS, peak, zero crossings, and how many of its values were not a number, while the code plays. Watching costs a little CPU each sample.",
            ),
            (
                "variable # range",
                "The range an output declares, -1 to 1 or 0 to 1, so that a modulation made from it knows its limits. Nothing clamps it to that range.",
            ),
        ],
    },
    About {
        name: "lookup table",
        text: "It looks its input up in a table of entries and outputs the matching entry's value. Use it for steps, the way you would use the formula module for curves. It can use the nearest entry, the entry at or below the input, or a straight line between entries, and the entries can be typed in any order.\n\nEach entry's in and out are inputs, so a macro or a sequencer can move them while the patch plays. If you feed it a pitch in semitones, entries at the notes of a scale make a pitch quantizer. Entries at velocities make velocity layers. Entries at keys make key splits. Entries at drum keys, with a sampler's start points as their outs, make a drum map.",
        inputs: &[
            ("in", "The signal to look up, used unchanged."),
            ("entry # in", "Where this entry is: the input value it stands for."),
            ("entry # out", "The value the table outputs for this entry."),
        ],
        outputs: &[(
            "out",
            "The entry found for the input. Its declared range is from the lowest to the highest of the entries' outs.",
        )],
        settings: &[
            (
                "entries",
                "How many entries there are, from 1. A new entry is added after the last one. A removed entry is deleted.",
            ),
            (
                "lookup",
                "How the input is matched to the entries. Nearest uses the entry whose in is nearest, so entries can be in any order and moved freely. It snaps a pitch to a scale. Step uses the entry with the greatest in at or below the input and holds it, for layers and splits. Linear draws a straight line between the entries on either side, for a curve of a few points. When the input is below every entry, step and linear output the lowest entry's out. When it is above every entry, they output the highest entry's out.",
            ),
        ],
    },
    About {
        name: "constant",
        text: "It outputs a number, 1 by default. Its value is an input, so it also works as an offset and a summing point: connect two modulators to its value and the output is their sum, or modulate it to move a number that nothing else drives. A stereo modulator connected to it stays stereo.\n\nA modulation from it maps its range onto the modulation's minimum and maximum, so a constant of 0.3 with a range of 0 to 1 gives 0.3 of the way.",
        inputs: &[
            ("value", "The number it outputs, 1 by default. Anything connected adds to it."),
            (
                "spread",
                "How far apart the left and right sides are, 0 by default. It is subtracted from the left and added to the right. With the value at 0 and the spread at 1, the left outputs -1 and the right outputs 1. A modulation from it then reaches its minimum on the left and its maximum on the right, which spreads whatever it moves across the stereo field.",
            ),
        ],
        outputs: &[(
            "out",
            "The value, minus the spread on the left and plus the spread on the right, clamped to the range.",
        )],
        settings: &[(
            "range",
            "The range of the value: -1 to 1, or 0 to 1, with the value clamped at the ends, or any, where nothing is clamped. A modulation from it maps the range onto its minimum and maximum, and any maps -1 to 1. A new constant's range is any.",
        )],
    },
    About {
        name: "clock divider",
        text: "It's a clock divider: it counts how many times its trigger opens and passes one opening out of every count. It passes the trigger's own gate, which stays open for as long as the trigger stays open, so an envelope after it plays notes of the trigger's length.\n\nIts step output shows where it is in the count, from 0 at the first opening to 1 at the last, so it can also step through a sequence of values. A reset makes the next opening the first again. It counts up to 128.",
        inputs: &[
            ("trigger", TRIGGER),
            ("reset", "When this gate opens, the count starts again, so the next opening of the trigger is passed."),
        ],
        outputs: &[
            (
                "out",
                "The trigger itself, for every opening that is passed: the first after a reset, then one out of every count after it.",
            ),
            ("step", "Where in the count the latest opening was, from 0 for the first to 1 for the last."),
        ],
        settings: &[(
            "count",
            "How many openings of the trigger it counts before it passes one again, from 1 to 128. At 1 every opening is passed.",
        )],
    },
    About {
        name: "probability gate",
        text: "Each time its trigger opens, it sends the gate to one output or the other at random: to a with the probability you set, or otherwise to b, never both at once. It's often called a Bernoulli gate. Use it for rhythms that vary, with hits skipped or moved at random, or to choose between two sounds at random.\n\nIts randomness is repeatable. Each voice draws from its own seeded stream, so the same patch and the same notes make the same choices every time you render.",
        inputs: &[
            ("trigger", TRIGGER),
            (
                "probability",
                "The chance that an opening goes to a rather than b, from 0 to 1. At 0.5 it is a coin toss.",
            ),
        ],
        outputs: &[
            ("a", "The trigger, for the openings sent to a."),
            ("b", "The trigger, for the openings not sent to a."),
        ],
        settings: &[],
    },
    About {
        name: "filter clasp",
        text: "A low pass and a high pass that close on one point. Each has its own cutoff while the clasp is open, and both move to the midpoint as morph goes from 0 to 1.\n\nSide by side, the default, both filters hear the sound and are added together. With the low pass set below the high pass, the band between them is removed, and closing the clasp narrows that gap. What it closes to depends on the slope. At 12 dB it closes to a notch at the midpoint. At 6 dB, and at 24 dB with a Q of 0.71, it closes to the plain sound, so the gap disappears. In a row, the high pass filters what the low pass lets through. Open, that is nearly silent. Closed, it is a band pass that rings at the midpoint, more with a higher Q.\n\nYou can also set the low pass above the high pass. Side by side, the band they share is then twice as loud as the rest. In a row, it is a wide band pass that narrows as the clasp closes.\n\nThe downsampler is a sample and hold after the filters, so the filters decide what it folds. With a gap open, the highs above the high pass fold down into the gap and fill it again. Its rate is counted in multiples of the note's pitch, and moves from its start to its end with the same morph. At a whole multiple, everything that folds lands on a harmonic of the note, so the gap fills with pitched sound. Between whole multiples it lands between the harmonics, and glides as the multiple moves. For this the sound must be at the note's own pitch: detune, vibrato or a chord will beat against it.\n\nWith the downsampler on, the module is two samples late, which the host makes up.",
        inputs: &[
            ("audio", FILTERED),
            ("low pass", "The low pass's cutoff while the clasp is open, in Hz."),
            ("high pass", "The high pass's cutoff while the clasp is open, in Hz."),
            ("midpoint", "Where both cutoffs meet when the clasp is closed, in Hz."),
            (
                "morph",
                "How far the clasp is closed, from 0 to 1. At 0 each filter is at its own cutoff. At 1 both are at the midpoint. Each cutoff moves evenly in pitch, so at 0.5 it is halfway there in octaves.",
            ),
            (
                "Q",
                "The resonance of both filters. At 0.71 neither has a peak. Higher values ring at each cutoff, and where the two meet.",
            ),
            (
                "downsampler start",
                "The downsampler's rate while the clasp is open, as a multiple of the pitch. At 64, it takes 64 samples for every cycle of the note.",
            ),
            (
                "downsampler end",
                "The downsampler's rate when the clasp is closed, as a multiple of the pitch. The rate moves from the start to this as morph goes from 0 to 1, evenly in pitch.",
            ),
            (
                "downsampler offset",
                "Moves every sample the downsampler takes later, from 0 to 1 of the time between two samples. It changes which points of each cycle are taken, so it changes the tone of what folds and leaves its pitch alone. Modulate it slowly for movement that stays in tune.",
            ),
            (
                "downsampler frequency",
                "The pitch the downsampler's multiples are counted from, in Hz, when its key tracking is off. Connect whatever sets the pitch of the sound. At 1 Hz, the start and end are plain rates in Hz.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "wiring",
                "How the two filters are joined. Side by side: both hear the sound and are added. In a row: the high pass filters what the low pass lets through.",
            ),
            (
                "slope",
                "How steep both filters are: 6, 12, or 24 dB per octave. It also decides what the clasp closes to side by side: the plain sound at 6 dB, a notch at 12 dB, and the plain sound again at 24 dB with a Q of 0.71. The 6 dB filters have no Q.",
            ),
            (
                "key tracking",
                "How far the low pass, the high pass and the midpoint follow the note, from 0 to 1. What you set applies at the A at 440 Hz. At 1 all three double with every octave up.",
            ),
            ("downsampler", "Turns on the sample and hold after the filters."),
            (
                "downsampler key tracking",
                "On: the downsampler's multiples are counted from the note's pitch. Off: they are counted from the downsampler frequency.",
            ),
            (
                "whole multiples",
                "Rounds the downsampler's multiple to a whole number, so that what folds always lands on harmonics. A morph then steps from one multiple to the next where it would glide.",
            ),
        ],
    },
    About {
        name: "filter wheel",
        text: "It sweeps several filters of one kind, evenly spaced and moving together. Each filter fades in as it starts and fades out as it ends, so the sweep rises or falls forever without a jump, like a Shepard tone. The barber-pole phaser and flanger are two examples of this kind of wheel. A filter that reaches the end of its span wraps to the start only while it is silent, so you never hear the wrap.\n\nAnything that sweeps can be used: low passes, band passes, high passes, notches, peaks, combs and vowels. Its rate is how many filters enter the wheel each second, so it sets the rhythm regardless of the count and span, and it supports tempo sync. A wheel of vowels needs a span of five octaves or more to pass through many of them.\n\nIt needs at least two filters. More filters make the wheel smoother and make the pulse of the fading less audible.",
        inputs: &[
            ("audio", "The sound to filter."),
            (
                "frequency",
                "The frequency in the middle of the span, in hertz. For vowels, it chooses the vowel there, like the vowel filter's frequency.",
            ),
            (
                "span",
                "How many octaves each filter travels before it wraps around, half above the frequency and half below. Vowels need five or more to pass through many of them.",
            ),
            (
                "rate",
                "How many filters enter the wheel each second, in hertz. It sets the rhythm, regardless of the span and the number of filters. Above 0 the sweep rises, below 0 it falls, and at 0 it stays still. Tempo sync changes the rate and leaves the frequency unchanged.",
            ),
            (
                "rate spread",
                "How much faster the right channel's wheel turns than the left's, in hertz, split half each way. At a rate of 0 and a spread of 2, the left falls at 1 Hz and the right rises at 1 Hz.",
            ),
            (
                "position",
                "An offset added to the wheel's own position, counted in filters: 1 moves the wheel on by one filter. Turn it by hand, or set the rate to 0 and modulate it. A ramp from 0 to 1 at a given number of hertz is the same as that rate.",
            ),
            (
                "stereo offset",
                "How far the right channel's wheel is ahead of the left's, counted in filters. At 0.5, the right's filters sit halfway between the left's.",
            ),
            (
                "resonance",
                "From 0 to 1, with a meaning that depends on the kind: the state-variable filters' Q from 0.71 to 25, the combs' feedback up to 0.99, or the vowels' resonance.",
            ),
        ],
        outputs: &[("audio", "The sound after the wheel.")],
        settings: &[
            (
                "kind",
                "The kind of filter the wheel is made of: low pass, band pass, high pass, notch, peak, a comb, a comb with negative feedback, or vowels.",
            ),
            ("filters", "How many filters are in the wheel, 2 to 8. More make a smoother wheel but use more CPU."),
            ("key tracking", "How far the frequency follows the keyboard: at 1, an octave up doubles it."),
        ],
    },
    About {
        name: "sample interleaver",
        text: "It began as the worst interpolator ever, and was promoted to one of Rory's Specials for its trouble. It plays one sample of sound a, then one of sound b, then a again, back and forth. Every sample comes whole from one sound or the other. Hold sets how many samples each sound gets before the other takes over.\n\nAt a hold of 1 you hear the two sounds mixed, with their difference mirrored up around half the sample rate as a harsh, aliased fizz. Longer holds chop between them faster than any gate, and turn that difference into a buzzing comb.\n\nAn internal level follower always tracks a and can turn b up and down with it, so b is only as loud as a.\n\nSmoothing softens each switch. PolyBLEP removes the aliasing and the clicks of long holds but keeps the chop, at the cost of one sample of delay. At a hold of 1 it only halves the fizz. Fade crossfades instead, for the length that fade sets, from a hard chop at 0 to a smooth sine-shaped swing between the two at 1.",
        inputs: &[
            ("a", "The first sound."),
            ("b", "The second sound."),
            ("hold", "How many samples each sound plays before the other takes over, a whole number from 1."),
            ("follow", "How far b follows the level of a. At 0, b plays unchanged. At 1, b is as loud as a."),
            (
                "attack",
                "How fast the follower rises when a gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there.",
            ),
            (
                "release",
                "How fast the follower falls when a gets quieter, in seconds. It is a time constant, like the attack.",
            ),
            (
                "fade",
                "When smoothing is fade, how much of each hold the crossfade to the other sound takes, from 0 to 1. At 0 the switch is hard. At 1 each fade runs straight into the next, and the swing between the sounds is a sine. It is a fraction of the hold, so the chop keeps its shape as the hold changes.",
            ),
        ],
        outputs: &[("audio", "Samples of a and b, alternating.")],
        settings: &[(
            "smoothing",
            "How each switch is smoothed. Off: hard, with no delay. PolyBLEP: removes aliasing and clicks and keeps the chop, with one sample of delay. Fade: a crossfade for the length that fade sets, with no delay.",
        )],
    },
    About {
        name: "spectral waves",
        text: "Moving patterns laid along the spectrum. The sound is split into narrow bands, and a pattern decides what happens to each band in each channel: how loud it is, or how it is combed. The pattern then moves. It can do what phasers and flangers do, in ways they can't: notches that rise forever and never come back down, notches spaced by octaves or by harmonics of the note, and a widener that leaves the level of the sound alone.\n\nThere are six modes, each with its own inputs, shown straight after the mode. A mode's inputs keep their values and connections while another mode is selected.\n\nPan wave pans each band left or right by a wave along the octaves, which rises forever. Every band stays as loud as it was, so it widens without changing the tone. Shimmer does the same with a smooth random pattern in place of the wave, separately for each channel, so bands come and go. Phaser cuts notches at even spacing in octaves and moves them up forever. Flanger cuts notches at even spacing in hertz, like a short delay mixed with the sound, and moves them up forever. Chorus adds copies of the sound, each a few milliseconds late and shifted by a few hertz, which makes slow combs that cross each other, some rising and some falling. Water is what several choruses in a row do to a sound: every harmonic fades in and out on its own, separately in each channel. Unlike the choruses, you set how deep that goes, whether the wave keeps its shape, and whether the loudness is held steady, so it needs no compressor after it.\n\nIt adds latency, which is reported to the host: the window plus one hop, about 48 milliseconds at the defaults. A longer window gives finer bands, which patterns spaced by octaves need in the bass, but more latency, and it blurs fast movement: at the default window a pattern keeps its full depth up to about 10 cycles a second, at 512 up to about 40, and at 8192 only up to about 2.\n\nIt applies to all voices together when first added. Set per voice, every voice runs a whole analysis of its own.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "offset",
                "Moves the pattern along, in cycles, on top of its own movement. With a mode's rate at 0 this is the pattern's position, so an envelope or an LFO can place the notches or the wave by hand.",
            ),
            (
                "from",
                "The frequency, in hertz, below which nothing is changed. The effect fades in above it and is complete at three times this frequency, so the bass stays solid and in the middle.",
            ),
            ("mix", MIX),
            (
                "pan wave rate",
                "How fast the wave moves, in cycles per second. Above 0 it rises, below 0 it falls. At 0 it stays where the offset puts it.",
            ),
            (
                "pan wave density",
                "How many cycles of the wave fit in each octave. At 1.5, bands two thirds of an octave apart are panned the same way.",
            ),
            (
                "pan wave depth",
                "How far the wave pans, from 0 for not at all to 1 for fully left and right at its peaks. Above 1 the wave is squared off, so more bands are fully to one side.",
            ),
            (
                "pan wave stereo",
                "How far the right channel's wave is ahead of the left's, in cycles. At 0.5, the default, what one channel loses the other gains, which is a pan. At 0 both channels rise and fall together, a ripple in level with no stereo.",
            ),
            ("shimmer rate", "How fast the random pattern changes, in new values per second for each band."),
            (
                "shimmer density",
                "How many separately moving bands there are in each octave. Low values move wide bands together. High values move narrow ones, down to single harmonics.",
            ),
            (
                "shimmer depth",
                "How far bands rise and fall, from 0 for not at all. At 1 a band can vanish or come up by 3 dB at the extremes. Above 1 bands spend more time fully gone or fully up.",
            ),
            (
                "shimmer stereo",
                "How the two channels relate. At 1 each channel has its own pattern. At 0 both share one, so the sound stays in the middle. At -1 the right channel does the opposite of the left, which pans each band and keeps its level.",
            ),
            (
                "phaser rate",
                "How fast the notches move, in notches passing per second. Above 0 they rise forever, below 0 they fall. At 0 they stay where the offset puts them.",
            ),
            ("phaser density", "How many notches there are in each octave."),
            ("phaser depth", "How deep the notches are, from 0 for none to 1 for silent at their centres."),
            (
                "phaser feedback",
                "Sharpens the pattern, from -0.99 to 0.99. Above 0 the peaks between the notches get narrower and louder, 6 dB louder at 0.75, while the overall level stays the same. Below 0 the notches get narrower.",
            ),
            (
                "phaser stereo",
                "How far the right channel's notches are ahead of the left's, in cycles. At 0 both channels are the same. At 0.25 or 0.5 they are spread apart, which sounds wide.",
            ),
            (
                "flanger rate",
                "How fast the notches move, in notches passing per second. Above 0 they rise forever, below 0 they fall. At 0 they stay where the offset puts them. For an ordinary flanger sweep, leave this at 0 and modulate the delay.",
            ),
            (
                "flanger delay",
                "The delay behind the notches, in milliseconds. The notches are 1000 divided by this many hertz apart: 500 Hz at 2 ms. The delay and its repeats from feedback need to fit well inside the window, 43 ms at the default. If they don't, the part that doesn't fit is heard before the sound: use a longer window for long delays or high feedback.",
            ),
            (
                "flanger cycles",
                "The delay in cycles of the note, used with key tracking. The notches are then spaced in harmonics: at 0.25 one notch every four harmonics, at 0.5 every other harmonic. At 1 all harmonics rise and fall together.",
            ),
            ("flanger depth", "How deep the notches are, from 0 for none to 1 for silent at their centres."),
            (
                "flanger feedback",
                "Sharpens the pattern, from -0.99 to 0.99. Above 0 the peaks get narrower and louder, like a tuned comb, while the overall level stays the same. Below 0 the notches get narrower.",
            ),
            (
                "flanger stereo",
                "How far the right channel's notches are ahead of the left's, in cycles. At 0 both channels are the same.",
            ),
            (
                "chorus rate",
                "The most any copy is shifted, in hertz. Each copy is shifted by its own share of this, up or down, so every pair of copies beats at its own speed. Every harmonic beats at those same speeds, however high it is.",
            ),
            (
                "chorus delay",
                "How late the latest copy is, in milliseconds. The copies are spread between the sound and this. Longer gives combs with closer teeth.",
            ),
            (
                "chorus stereo",
                "How different the right channel's copies are from the left's, from 0 for the same to 1 for its own.",
            ),
            (
                "water rate",
                "How fast the pattern churns, in hertz. Each of the sixteen paths is turned by its own share of this, so every harmonic comes and goes at the same few speeds, however high it is. At 0, with the drift at 0 too, the pattern stands still.",
            ),
            (
                "water drift",
                "How fast the paths' delays wander. It is the most a harmonic at 1 kHz is made to beat by it, in hertz, and higher harmonics beat faster in proportion, as they do under a real chorus. Keep it low: movement that is too fast for the window is blurred away, which happens in the treble first.",
            ),
            (
                "water spread",
                "How far apart in time the sixteen paths are, in milliseconds. It sets how fine the pattern is: harmonics closer together than 1000 divided by this many hertz rise and fall together, 50 Hz at 20 ms. A longer spread also smears the sound more when the phase is up. It needs to fit well inside the window.",
            ),
            (
                "water cycles",
                "The spread in cycles of the note, used with key tracking. The pattern is then the same on every key: at 1, neighbouring harmonics move mostly on their own, and at lower values several move together.",
            ),
            (
                "water depth",
                "How far harmonics rise and fall. At 1 they do what many chorus copies do: often nearly silent, sometimes 6 dB up. At 0.5 the same pattern is half as deep in dB. At 0 no levels change. Above 1 it is exaggerated, up to 8, where a few harmonics at a time stand out of near silence. The overall level is the same at every depth.",
            ),
            (
                "water phase",
                "How much the paths smear the sound in time. At 1 it is what the chorus copies do: the wave's shape is taken apart and a click is spread over the spread, like a very small reverb. At 0 only the levels change, and the wave keeps its shape, which sounds clean and close.",
            ),
            (
                "water keep power",
                "Puts back the loudness the pattern takes away. Most of a bass sound's power is in its lowest few harmonics, so when the pattern fades those, the whole sound dips, which is why a stack of choruses wants a compressor after it. At 1, every octave of each channel is kept as loud as it came in, instantly, while the harmonics inside it still trade places. At 0 nothing is put back. It goes from -1 to 2: above 1 it overcorrects, so an octave the pattern made quiet comes out loud, and below 0 it exaggerates the dips.",
            ),
            (
                "water stereo",
                "How different the right channel's paths are from the left's, from 0 for the same to 1 for its own.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "mode",
                "What the pattern is and what it does: pan wave, shimmer, phaser, flanger, chorus, or water. Each has its own inputs, which are shown straight after this. Choosing water sets a window shorter than 4096 to 8192.",
            ),
            (
                "window",
                "How many samples each analysis uses, from 256 to 16384. Longer gives finer bands, which patterns spaced by octaves need in the bass and water needs everywhere, but blurs fast movement and adds latency: 2048, the default, is about 48 milliseconds late at 48 kHz, 512 about 12, and 8192 about 190.",
            ),
            (
                "overlap",
                "How many windows overlap at any moment: 4, 8, or 16. More is smoother when the pattern moves fast and costs more CPU.",
            ),
            (
                "key tracking",
                "On: patterns spaced by octaves start from the note being played, so every harmonic keeps its place in the pattern whatever the key, and the flanger's delay and the water's spread are set in cycles of the note. Off: they start from 20 Hz.",
            ),
            ("voices", "How many copies the chorus adds, from 2 to 16. The level stays the same however many."),
        ],
    },
    About {
        name: "ultracomb",
        text: "Up to 32 short delay lines for each channel, side by side, whose lengths are placed by a pattern and moved by a motion. With scattered lengths and slow movement it is the dense, moving comb sound of several choruses in a row, without their drop in level: within 30 milliseconds it sounds like a small reverb, and within 8 like unison that keeps the shape of the wave. With evenly spaced lengths it is one sharp comb. With harmonic lengths and feedback it rings at a pitch and its harmonics.\n\nEach line's output is added with a sign. With alternating signs the lines cancel in the bass, where they all say nearly the same thing, so the sound below the from frequency is passed through untouched to fill that in. With the same sign they add up in the bass instead, which is much louder there. A short pattern cancels higher up: if the low mids thin out, raise from.\n\nWith feedback every line rings at its own pitch, through a low pass set by the damping.\n\nWith key tracking the pattern is measured in cycles of the note, which makes effects that keep their tone at every key. Scattered lines within one cycle give each harmonic a fixed level of its own, a different tone for every seed. Even lines of the same sign pick out single harmonics: 8 lines from an eighth of a cycle to one cycle pass the 8th harmonic and its multiples and almost nothing else, and moving the longest length glides that through the harmonics.\n\nThe motion bends the pitch of each line a little, which is where the chorus-like thickness comes from: by up to about 15 cents at the default depth and rate, and in proportion to both.\n\nIt applies to all voices together when first added. Set per voice, each voice has its own set of lines, chosen by the seed, and keeps about a megabyte of them.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "taps",
                "How many delay lines each channel uses, from 1 to 32. It moves smoothly: the next line fades in as the number rises. The level stays the same however many.",
            ),
            ("shortest", "The shortest delay in the pattern, in milliseconds."),
            (
                "longest",
                "The longest delay in the pattern, in milliseconds, up to 60. With the harmonic pattern this is the only length: the lines are this, half of it, a third of it, and so on.",
            ),
            ("shortest cycles", "The shortest delay in the pattern, in cycles of the note, used with key tracking."),
            (
                "longest cycles",
                "The longest delay in the pattern, in cycles of the note, used with key tracking. With the harmonic pattern at 1, the lines ring on the note's own harmonics.",
            ),
            (
                "depth",
                "How far the motion moves each delay, in milliseconds. In sweep, how far it stretches the longest delay, with the others stretched in proportion.",
            ),
            (
                "rate",
                "How fast the motion goes, in hertz. In drift and sines each line moves at its own share of this, from a tenth of it to a little over it.",
            ),
            (
                "feedback",
                "How much of each line's output goes back into it, from -1 to 1. Each line then rings at its own pitch. Below 0 it rings an octave lower with odd harmonics only.",
            ),
            (
                "damping",
                "The cutoff of the low pass inside each line's feedback, in hertz. Lower makes the ringing duller and shorter in the highs.",
            ),
            (
                "from",
                "The frequency, in hertz, below which the sound is passed through untouched. The lines only hear what is above it.",
            ),
            (
                "width",
                "How different the right channel's lines are from the left's, from 0 for the same lines and the same movement to 1 for its own.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            (
                "pattern",
                "Where the delays sit between the shortest and the longest. Scattered: at random, set by the seed. Even: equally spaced, which makes one comb with sharp teeth. Geometric: closer together toward the short end. Harmonic: the longest divided by 1, 2, 3 and so on, which with feedback rings at a pitch and its harmonics.",
            ),
            (
                "motion",
                "How the delays move. Drift: each wanders on its own. Sines: each swings at its own speed. Wave: one swing passes down the lines in turn. Sweep: all the delays stretch and shrink together, so the pattern keeps its shape. Still: nothing moves.",
            ),
            (
                "signs",
                "Alternating: every other line is inverted, so the lines cancel in the bass and add up elsewhere. Same: none is inverted, so they add up in the bass, up to 15 dB louder there with 32 lines.",
            ),
            (
                "key tracking",
                "On: the shortest and longest delays are set in cycles of the note being played, so the pattern has the same tone at every key. Off: they are set in milliseconds.",
            ),
            ("seed", "Which random set of delays and movements is used, a whole number from 0 to 999999."),
        ],
    },
    About {
        name: "whipcrack",
        text: "Leads up to every sound with its own spectrum. The lows come first, the sweep rises through the octaves to the highs, and then the sound itself lands at the end of the rise, after the time.\n\nIt is an allpass filter run backwards in time. A disperser does the reverse: it lets the highs through first and drags the lows out after. Here the lows lead, and the highs arrive with the sound. On drums, every hit gets a whip-like rise into it. On a pad, each note swells up through its spectrum before it starts.\n\nWith band only on, only the band between low and high rises, by default from 40 Hz to 300 Hz. A bass then rises up into every note, while the rest of the sound lands untouched. The sweep's level sets how much you hear. It starts at 0 dB so you can hear what it does. For mixing, around -18 dB is the sweet spot: an excitement in the low end that saturation can't give you.\n\nThe sound comes out late by the time, on purpose. The whipcrack reports no latency, so the host doesn't move it earlier, and you hear the rise before the hit. If you want the hit on the grid, move the track earlier yourself by the time.\n\nThe time, band, and curve are settings, because the sweep is worked out when the patch is planned. The levels can be moved while it plays.",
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
        text: "It's Surge XT's Classic oscillator. It plays one wave that changes from a pulse into a saw as its shape moves, with a sub an octave down mixed in, hard sync, and up to 16 unison copies. Like all the Surge oscillators here, it runs at twice the sample rate and is downsampled through the same filters Surge uses for its scenes, so it sounds the same as in Surge with nothing after it. Each note restarts it: at the start of its wave with retrigger on, or at a random place in the wave with retrigger off, which is Surge's default.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "shape",
                "From -1 to 1. At -1 it is a pulse, whose width is width 1. At 0 it is a saw. At 1 it is a saw with a second, narrower saw folded into it by the widths. It is Surge's Shape.",
            ),
            (
                "width 1",
                "From 0 to 1: the pulse's width at a shape of -1, and where in the cycle the wave's second step falls at other shapes. 0.5 by default.",
            ),
            (
                "width 2",
                "From 0 to 1: where the sub's own steps fall, which sets the shape of the second period of each pair. 0.5 by default.",
            ),
            ("sub mix", "How much of the cycle is the sub an octave down, from 0 for none to 1 for only the sub."),
            (
                "sync",
                "Hard sync, in semitones: the wave is sped up by that many semitones and restarted at the note's own rate. This gives the tearing, vocal sweep of a synced lead. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, like Surge's FM routing from one oscillator into another. At each sample the frequency is multiplied by 1 plus the sound times the FM depth, clamped between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, and -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz rather than in cents, which gives the same beating at every pitch. It is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same, like oscillators in Surge's other configurations.",
            ),
            (
                "character",
                "Surge's Character: warm gently rolls off the highs, neutral leaves them unchanged, and bright boosts them.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, which gives the same attack every time. When off, each note and each copy starts at a random place in the wave.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "LFO (Surge XT)",
        text: "It's Surge XT's LFO. It plays ten shapes (sine, triangle, square, saw, noise, sample and hold, envelope, step sequencer, MSEG, and formula), each bent by its deform. It multiplies the wave by its own envelope, which has delay, attack, hold, decay, sustain, and release. Like Surge's, it calculates a new value once every 32 samples and glides from one value to the next.\n\nAs a voice LFO, each note starts its own copy. As a scene LFO, one copy plays for every voice, started by the first key after silence. Its step sequencer has 16 steps that can retrigger envelopes through its trigger outputs. Its MSEG is ported directly from Surge, segment for segment.\n\nThe formula shape is not ported and outputs nothing.",
        inputs: &[
            (
                "rate",
                "How fast it cycles, in hertz: 1 is once a second. Surge shows the same rate. With tempo sync on, it follows the host's tempo, and 1 Hz is a half note at 120 BPM.",
            ),
            (
                "phase",
                "Where in its cycle each note starts it, from 0 to 1, in keytrigger and freerun. With rate off it is the LFO's current position, so moving it scans the shape, and the step sequencer scans its steps.",
            ),
            (
                "shuffle",
                "For the step sequencer: from -1 to 1, how much longer every other step is than the previous one, like the swing of Surge's shuffle. 0 is even.",
            ),
            ("amplitude", "How far the LFO output swings, from -1 to 1. Negative values invert it."),
            (
                "deform",
                "From -1 to 1. It bends the shape in the way the deform type sets. It bends a sine, triangle, or saw. It sets the square's width, how smooth the noise is, how a sample and hold or the step sequencer glides between values, and the envelope's curve. For the MSEG, it sets how much each segment bends.",
            ),
            ("delay", "Seconds before the LFO's envelope begins its attack. 0 skips it."),
            ("attack", "Seconds for the envelope to rise from zero to full. 0 starts at full."),
            ("hold", "Seconds the envelope stays at full before it decays."),
            ("decay", "Seconds for the envelope to fall from full to the sustain."),
            ("sustain", "The level the envelope holds while the key is down, from 0 to 1."),
            (
                "release",
                "Seconds for the envelope to fall to zero once the key is released. It only has an effect with envelope releases on.",
            ),
            ("step #", "A step of the step sequencer, from -1 to 1. Unipolar clamps negative steps to 0."),
            (
                "end level",
                "Where the MSEG's last segment ends, from -1 to 1, when its endpoint is free. When the endpoint is locked, it ends where the first segment begins.",
            ),
            ("segment # level", "Where this MSEG segment starts, from -1 to 1. The previous segment ends here."),
            (
                "segment # duration",
                "How long this MSEG segment is, in cycles of the rate: 1 is one cycle. In the LFO edit mode the segments share one cycle.",
            ),
            (
                "segment # control",
                "This segment's control point, from -1 to 1. It sets the bend of a linear or S-curve, the height of a bezier's handle or a bump, how many cycles a sine, triangle, saw, or square segment makes, how many steps stairs have, and how rough a brownian walk is.",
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
                "The shape alone, before the envelope and amplitude. For the envelope shape, it is the envelope curved by the deform.",
            ),
            ("envelope", "The LFO's own envelope alone, from 0 to 1."),
            (
                "filter EG trigger",
                "A gate that opens for one block when a step or MSEG segment set to retrigger the filter envelope begins. Connect it to an envelope's gate or trigger to restart the envelope in time with the sequence.",
            ),
            ("amp EG trigger", "The same, for steps and segments set to retrigger the amp envelope."),
        ],
        settings: &[
            ("shape", "Which of Surge's ten shapes it plays."),
            (
                "deform type",
                "Which of Surge's deforms the deform uses, for the shapes that have more than one. Sine, triangle, and saw have three bends. The envelope has a blend, a power curve, or noise and steps. Sample and hold and the step sequencer are held or gliding with type 1, or use Shortcircuit's smoother shape with type 2.",
            ),
            (
                "trigger mode",
                "Keytrigger starts each note at the phase. Freerun runs in time with the host's song, with every voice and note in sync. Random starts each note at a random phase, and the step sequencer at a random step.",
            ),
            ("unipolar", "Whether it swings from 0 to 1 rather than -1 to 1."),
            (
                "rate off",
                "Stops the LFO at the position the phase input sets, like Surge's rate switched off. The phase then picks the place in the shape.",
            ),
            (
                "envelope",
                "Whether its envelope shapes it. When off, it plays at full from the start, like Surge's delay switched off.",
            ),
            (
                "envelope releases",
                "Whether the envelope falls over the release time when the key is released. When off, it never falls, like Surge's release of Forever, and an MSEG plays its own release instead.",
            ),
            ("extra outputs scaled", "Whether the raw wave and envelope outputs are multiplied by the amplitude too."),
            (
                "scene LFO",
                "When off, it is a voice LFO: one for every note, started with the note. When on, it is a scene LFO: one for all voices, started by the first key after silence and released when the last key is released.",
            ),
            (
                "scene retrigger",
                "For a scene LFO: whether only the first key after silence starts it, or every key does.",
            ),
            (
                "block smoothing",
                "When on, each 32-sample block's value is reached in a straight line, which is what most of Surge's destinations receive. When off, each block's value is held, which is what Surge's oscillators receive.",
            ),
            (
                "step loop start",
                "The first step of the step sequencer's loop, from 1 to 16. Steps before it play once.",
            ),
            ("step loop end", "The last step of the step sequencer's loop."),
            (
                "step # trigger",
                "Whether this step retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, when it begins.",
            ),
            (
                "segments",
                "How many segments the MSEG has, from 1 to 256. A new one is added at the end. To add one in the middle, split a segment.",
            ),
            (
                "MSEG edit mode",
                "Envelope: each segment lasts for its own duration, in cycles. LFO: the whole MSEG is one cycle of the rate. Changing it scales the durations to fit.",
            ),
            (
                "MSEG loop mode",
                "Oneshot plays through once and holds the end. Loop repeats between the loop points. Gated loop repeats while the key is held, then continues from the loop's end.",
            ),
            (
                "MSEG endpoint",
                "Free: the last segment ends at the end level. Locked: it ends where the first segment begins, so the loop has no jump.",
            ),
            ("MSEG loop start point", "The point the loop goes back to, counted from 1 at the first segment's start."),
            ("MSEG loop end point", "The point where the loop goes back, counted the same way."),
            (
                "segment # type",
                "This MSEG segment's curve: hold, linear, S-curve, bezier, bump, stairs, smooth stairs, brownian, sine, triangle, sawtooth, square, or a ratchet of 1 to 8 strikes.",
            ),
            (
                "segment # deform",
                "Whether the deform bends this segment, does not bend it, or bends it the opposite way.",
            ),
            (
                "segment # retrigger",
                "Whether this segment retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, when it begins.",
            ),
        ],
    },
    About {
        name: "filter block (Surge XT)",
        text: "It is Surge XT's whole per-voice filter section in one module: two filters and a waveshaper, wired in one of Surge's eight configurations (three serial, two dual, stereo, ring and wide). A feedback loop goes around them, with the amp's gain inside that loop, and the scene's pan and width come after.\n\nEach of its two slots can hold any filter from Surge's menu. These are the same filters as the separate Surge XT modules: the standard filters, the ladders, the OB-Xd and Xpander, the warps, the tri-pole, the SVFs, the comb, the sample and hold, the Korg 35 and the diode ladder. A separate module is one filter with its own controls. The block is the wiring between two of them, which is why it exists. Surge runs its feedback one sample at a time, at twice the sample rate, through both filters and the shaper. Separate modules can't do that, so they could not ring and scream the way Surge does.\n\nThe feedback goes through a soft clip on its way back in, so high settings scream rather than blow up. Because the amp's gain is inside the loop, the feedback falls when the amp envelope falls. This is how Surge's patches stop ringing when a note ends. So connect your amp envelope to its gain input, not after the block.\n\nUse it to rebuild a Surge patch, or when you want two filters feeding back into each other. For a single filter, the separate modules are simpler. They also offer a few things the block doesn't have, because Surge's own scene doesn't have them either: the OB-Xd morphs, and the Fast SVF's bell and shelves with a gain.",
        inputs: &[
            (
                "to filter 1",
                "The sound sent to filter 1, routed like Surge's oscillator mixer. A source routed to both filters goes to both inputs. The exception is Serial 1 to 3, where it goes only to this one, because filter 2 receives filter 1's output there anyway. In Wide only its left side is used.",
            ),
            (
                "to filter 2",
                "The sound sent to filter 2. In Serial 1 to 3 it is added to filter 1's sound on its way into filter 2. In Wide only its right side is used, as the right side of the whole block.",
            ),
            (
                "cutoff 1",
                "Filter 1's cutoff, in semitones from the A at 440 Hz: 0 is 440 Hz, and 12 is an octave up. Surge's cutoff is the same number. Connect the filter envelope here for Surge's envelope amount.",
            ),
            ("resonance 1", "Filter 1's resonance, from 0 to 1: higher rings more at the cutoff."),
            (
                "cutoff 2",
                "Filter 2's cutoff, in the same units. With filter 2 offset on, it is in semitones from filter 1's cutoff instead.",
            ),
            ("resonance 2", "Filter 2's resonance. With link resonance on, filter 1's is used and this is ignored."),
            (
                "balance",
                "Surge's filter balance, from -1 to 1. In the serial configurations, Ring, and Wide, below 0 it fades filter 2 out, and above 0 it fades filter 1 out towards the dry sound. In Dual and Stereo it crossfades the two filters' paths, and 0 is half of each.",
            ),
            (
                "feedback",
                "How much of the output goes back into the input, from -4 to 4. It is Surge's feedback, whose slider goes from -1 to 1, or four times that in its extended range. It goes through a soft clip on the way, so high settings scream rather than blow up. Serial 1 has no feedback.",
            ),
            ("drive", "How hard the sound is pushed into the waveshaper, in dB, from -48 to 48."),
            (
                "gain",
                "The amp's gain inside the loop, a multiplier. Connect the amp envelope here. When it falls, the feedback falls with it, like in Surge.",
            ),
            ("volume", "The level after the loop, a multiplier: Surge's scene volume."),
            ("pan", "The stereo position of the sound, from -1 for left to 1 for right."),
            (
                "width",
                "In Stereo and Wide, how far apart the two sides are, from -1 to 1: at 1 filter 1's side is hard left and filter 2's side is hard right.",
            ),
        ],
        outputs: &[("audio", "The filtered sound, in stereo.")],
        settings: &[
            (
                "configuration",
                "How the two filters and the waveshaper are wired:\nSerial 1: filter 1, the waveshaper, then filter 2, with no feedback.\nSerial 2: the same, with feedback from the end back to the start.\nSerial 3: filter 1 and the waveshaper are in the output path, and filter 2 is only in the feedback path, good for a comb in physical models.\nDual 1: the two filters side by side, mixed, then shaped.\nDual 2: filter 1 shaped, then mixed with filter 2.\nStereo: the two filters side by side, filter 1 on the left and filter 2 on the right, each shaped.\nRing: the two filters' sounds multiplied together.\nWide: Serial 2 twice, one on the left and one on the right.",
            ),
            (
                "filter 1 type",
                "Filter 1's type, from Surge's filter menu in the same order: low passes, band passes, high passes, notches, multi-mode filters, and the effects, which are the allpasses, combs, and sample and hold. Off removes filter 1.",
            ),
            (
                "filter 1 subtype",
                "Filter 1's subtype, as Surge lists them for the type: the standard filters' standard, driven, and clean, the ladders' slopes, the K35's saturation, the warps' stages and saturator, and so on.",
            ),
            (
                "filter 1 key tracking",
                "How far filter 1's cutoff follows the keys, from -1 to 1: at 1 it moves a semitone for every semitone played, counted from the A at 440 Hz.",
            ),
            ("filter 2 type", "Filter 2's type, with the same choices."),
            ("filter 2 subtype", "Filter 2's subtype."),
            ("filter 2 key tracking", "How far filter 2's cutoff follows the keys."),
            (
                "filter 2 offset",
                "Whether filter 2's cutoff is counted from filter 1's, so that moving filter 1 moves both, like Surge's filter 2 offset mode.",
            ),
            ("link resonance", "Whether filter 2 uses filter 1's resonance."),
            (
                "waveshaper type",
                "The waveshaper's shape, with Surge's names in Surge's order, the same as in the waveshaper module. Off removes it.",
            ),
            (
                "legacy comb tuning",
                "Whether a comb filter is tuned as in Surge patches from before Surge 1.8: a few samples short, so a little sharp.",
            ),
        ],
    },
    About {
        name: "sine (Surge XT)",
        text: "It's Surge XT's Sine oscillator. It reads a sine through one of 32 shapes, in which halves and quarters of the sine are kept, folded, or doubled. They include the TX81Z's eight waves. It has feedback that bends the wave toward a saw or a square, a low cut and a high cut, and up to 16 unison copies. Each note restarts it: at the start of its wave with retrigger on, or at a random place with retrigger off.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, or up to -4 and 4 for Surge's extended range. Positive feedback bends the wave toward a saw. Negative feedback feeds back the output squared, which bends it toward a square. It has no effect with the legacy behaviour.",
            ),
            ("low cut", "A high pass at this frequency, 12 dB per octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB per octave, when high cut on is on."),
            (
                "unison detune",
                "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, like Surge's FM routing from one oscillator into another. The phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1 and -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "shape",
                "Which of Surge's 32 shapes the sine is read through. Wave 1 is the sine. Waves 1 to 8 are the TX81Z's. Waves 29 to 32 are Surge's older versions of four of them.",
            ),
            (
                "behaviour",
                "Same as FM2 and FM3 is Surge's behaviour since version 1.6.2. Legacy is the oscillator as it was before: no feedback, and the FM depth used directly rather than cubed. Old presets use legacy.",
            ),
            (
                "feedback type",
                "Surge feeds back the last output. Vintage FM feeds back the mean of the last two, which is smoother, like Yamaha's chips.",
            ),
            ("low cut on", "Whether the low cut is on. Off by default, like in Surge."),
            ("high cut on", "Whether the high cut is on. Off by default, like in Surge."),
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz rather than in cents, which gives the same beating at every pitch. It is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "character",
                "Surge's Character: warm gently rolls off the highs, neutral leaves them unchanged, and bright boosts them.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, which gives the same attack every time. When off, each note and each copy starts at a random place in the wave.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "FM2 (Surge XT)",
        text: "It's Surge XT's FM2 oscillator. Two sines modulate the phase of a third, each at a whole-number multiple of its pitch, for the bells, electric pianos, and basses of FM. An offset pushes the first modulator up and the second down so that they beat against each other. Feedback of the sine's own sound bends it toward a saw or a square. For more operators and any routing, use the classic FM kit.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "M1 amount",
                "How deeply the first modulator bends the sine, from 0 to 1. The depth grows as the cube of the amount, up to 8 pi radians.",
            ),
            ("M2 amount", "How deeply the second modulator bends the sine, from 0 to 1, like M1 amount."),
            (
                "M1/2 offset",
                "How far the first modulator is pushed up and the second down, in Surge's hertz, from -10 to 10, or up to -1000 and 1000 for Surge's extended range. Surge divides it by pi, so 10 moves each by about 3.2 Hz. The beating this makes is the same as in Surge.",
            ),
            (
                "M1/2 phase",
                "Where both modulators start their cycle relative to the sine's, from 0 to 1 for a whole cycle. It changes the tone without changing the pitch.",
            ),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, or up to -4 and 4 for Surge's extended range. Positive feedback bends the wave toward a saw. Negative feedback feeds back the output squared, which bends it toward a square.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, like Surge's FM routing from one oscillator into another. The phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1 and -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            ("M1 ratio", "The first modulator's frequency as a multiple of the pitch, from 1 to 32."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, from 1 to 32."),
            (
                "feedback type",
                "Surge feeds back the last output. Vintage FM feeds back the mean of the last two, which is smoother, like Yamaha's chips.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, which gives the same attack every time. When off, each note starts at a random place in the wave.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "FM3 (Surge XT)",
        text: "It's Surge XT's FM3 oscillator. Three sines modulate the phase of a fourth. The first two each follow the pitch at any ratio, whole or not, or stay at a fixed frequency. The third is always at a fixed frequency, for clangs and metallic sidebands that do not move with the note. Feedback of the sine's own sound bends it toward a saw or a square.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "M1 amount",
                "How deeply the first modulator bends the sine, from 0 to 1. The depth grows as the cube of the amount, up to 32 pi radians.",
            ),
            (
                "M1 ratio",
                "The first modulator's frequency as a multiple of the pitch, from 0 to 32, including fractions: 0.5 is an octave below. Below 0, it is treated as one over its size, like in Surge.",
            ),
            ("M1 frequency", "The first modulator's frequency in hertz, when M1 fixed frequency is on."),
            ("M2 amount", "How deeply the second modulator bends the sine, like M1 amount."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, like M1 ratio."),
            ("M2 frequency", "The second modulator's frequency in hertz, when M2 fixed frequency is on."),
            ("M3 amount", "How deeply the third modulator bends the sine, like M1 amount."),
            ("M3 frequency", "The third modulator's frequency in hertz, the same for every note. Middle C by default."),
            (
                "feedback",
                "How far the sine's own last output bends its phase, from -1 to 1, or up to -4 and 4 for Surge's extended range. Positive feedback bends the wave toward a saw. Negative feedback feeds back the output squared, which bends it toward a square.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, like Surge's FM routing from one oscillator into another. The phase moves by the sound times 32 pi times the cube of the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1 and -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            (
                "M1 fixed frequency",
                "Whether the first modulator stays at M1 frequency rather than following the pitch by M1 ratio. It is Surge's Absolute.",
            ),
            (
                "M2 fixed frequency",
                "Whether the second modulator stays at M2 frequency rather than following the pitch by M2 ratio. It is Surge's Absolute.",
            ),
            (
                "feedback type",
                "Surge feeds back the last output. Vintage FM feeds back the mean of the last two, which is smoother, like Yamaha's chips.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning, which gives the same attack every time. When off, each note starts at a random place in the wave.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "twist (Surge XT)",
        text: "It is Mutable Instruments' Plaits, ported directly from Surge XT's Twist oscillator. It has sixteen engines. Each engine is a small complete instrument played by three controls, and the meaning of the controls changes with the engine. Their names change with the engine too, like in Surge: with Waveforms they are detune, square shape and saw shape, and with Wavetable they are bank, morph X and morph Y. Each engine has a second output, AUX, which is a variation on the main one. The fourth control blends or pans between the two, and is named after what AUX is. Plaits runs at 48 kHz and is resampled to the synth's sample rate the same way Surge does it.\n\nWith the LPG on, each note triggers Plaits' low pass gate, which closes as the note fades. This gives a plucked, vactrol-like sound for the engines that do not make their own envelope. With the LPG on, each note also triggers the drums, the string and the resonator, and they ring out naturally. With it off they sound continuously: the drums as a steady tone, and the string and resonator excited by a stream of dust, like Plaits with nothing patched into its trigger.\n\nThe engines, one per line, with Surge's names:\nWaveforms: two classic analog waves, a square and a saw, which detune apart by fixed intervals: a fifth, an octave, an octave and a fifth, and two octaves, up or down. The square goes from silent through a thin pulse to a full square and then into hard sync. The saw goes from a triangle to a saw with a widening notch. AUX is a hard-synced wave set against the main sound, harsher and buzzier.\nWaveshaper: a triangle-like wave through a waveshaper and then a wavefolder, for the bright, folded tones of west coast synthesis. Its controls are the curve of the shaper, how hard it folds, and how asymmetric the wave is. AUX is a sine crossfaded into a second folder, smoother and more hollow.\n2-Operator FM: a sine whose phase is modulated by a second sine, with a ratio, a depth and a feedback that you set, for bells, electric pianos and metallic basses. It runs at four times the sample rate, so it aliases little even when pushed. AUX is a sub an octave below, modulated by the carrier.\nFormant/PD: two formants made of bursts of a sine, for vocal, nasal and resonant tones. The second is at a ratio to the first. AUX makes the same kind of sound in a different way: a phase-distortion formant, like a resonant filter swept over a wave, with its filter type set by the ratio control.\nHarmonic: additive synthesis of 24 harmonics. Their levels form a peak that you move across them and widen or narrow, with extra bumps, for organ-like, glassy and hollow tones. AUX keeps only the eight harmonics a drawbar organ has.\nWavetable: banks of 64 waves, each an 8 by 8 grid that two controls move across, gliding smoothly from wave to wave. Past the middle of the bank control, they increasingly snap from whole wave to whole wave instead. AUX is the same at 5 bits, lo-fi and gritty.\nChords: four-note chords of eleven kinds: the octave, the fifth, sus4, minor, minor 7th, minor 9th, minor 11th, 6/9, major 9th, major 7th and major, inverted upward across five voices. They are played by string-machine waves in the first half of the shape control and by wavetables in the second. AUX is the chord's root alone.\nVowels/Speech: a talking oscillator. The speak control goes from simple formant vowels, through the SAM speech synthesiser, to LPC vowels and consonants, and then through five banks of words from speaking toys. Species moves the formants from deep giants to chipmunks without moving the pitch, and segment picks the vowel or the word. With the LPG on each note speaks the word. With it off, segment scrubs through it. AUX is the bare voice before its formants, or SAM's.\nGranular Cloud: a swarm of eight saw grains, each wandering in pitch. It goes from sparse blips to a smooth drifting supersaw with long grains. With the LPG on each note starts a burst of them. AUX is the same swarm made of sines.\nFiltered Noise: noise, clocked at a rate you set, from a rumbling crackle to a fine hiss. It goes through a resonant filter tuned to the note, which goes from low pass through band pass to high pass. With high resonance, it whistles at the note's pitch. AUX is two band passes, spaced apart by the type control.\nParticle Noise: random clicks, each ringing a band pass tuned at random around the note: rain, crackle, Geiger-counter ticks and, with resonance, pitched droplets. Below the middle of the filter type the clicks are smeared into a reverberant haze instead. AUX is the raw clicks.\nInharmonic String: a modelled string, struck and left to ring. Three strings take the notes one after another, so each keeps ringing at its own pitch. It goes from a plucked string to something metallic and bell-like as its inharmonicity rises. AUX is the exciter that strikes it, alone.\nModal Resonator: a modelled struck body. Its material goes from soft and wooden to glassy and metallic: bells, bars, chimes and tuned percussion. AUX is the exciter that strikes it, alone.\nAnalog Kick: the 808's bass drum, a resonator pinged by each note, with punch and overdrive. AUX is a second, more synthetic kick, similar to the 909's.\nAnalog Snare: the 808's snare, with its drum's modes and a snappy noise. AUX is a second, more synthetic snare, similar to the 909's.\nAnalog Hi-Hat: the 808's hat, six square waves and noise through a band pass, played by a gritty VCA. AUX is a cleaner hat whose metallic tone is three ring-modulated pairs of squares.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "harmonics",
                "From 0 to 1: the engine's first control, Surge's Harmonics. It is named and described by what it does in the chosen engine: detune with Waveforms, bank with Wavetable.",
            ),
            (
                "timbre",
                "From 0 to 1: the engine's second control, Surge's Timbre. It is named and described by what it does in the chosen engine.",
            ),
            (
                "morph",
                "From 0 to 1: the engine's third control, Surge's Morph. It is named and described by what it does in the chosen engine.",
            ),
            (
                "aux mix",
                "From 0 to 1. With aux mode on mix, it is how much of the sound is AUX rather than the main output: 0 is all main and 1 is all AUX. With aux mode on pan, the main output and AUX are panned apart. At 0 AUX is on the left and the main output on the right, at 1 they are the other way round, and at 0.5 both are in the middle.",
            ),
            (
                "LPG response",
                "From 0 to 1, with the LPG on: how much of the highs the gate passes as it opens, from a dull, vactrol-like low pass at 0 to a brighter gate at 1. It also lengthens the decay a little.",
            ),
            (
                "LPG decay",
                "From 0 to 1, with the LPG on: how long the gate takes to close, from short at 0 to long at 1.",
            ),
            (
                "drift",
                "How much the pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the pitch, like Surge's FM routing from one oscillator into another. It only has an effect with FM routed on. Plaits' note moves by the sound times 137 semitones, scaled by the FM depth.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, and -24 dB is about 0.06. Plaits applies it on its own decibel scale, so even small depths are audible.",
            ),
        ],
        outputs: &[(
            "audio",
            "The oscillator's sound. It is stereo with aux mode on pan, and otherwise the same on both sides.",
        )],
        settings: &[
            ("engine", "Which of Plaits' sixteen engines plays, with Surge's names for them."),
            (
                "LPG",
                "Whether the low pass gate is on. When on, each note triggers it and it closes over the LPG decay, regardless of how long the key is held, and the drums, string and resonator are triggered. When off, the sound is not gated at all and nothing is triggered, so those engines sound continuously. It is Surge's LPG Response switched on or off. As in Surge, the gate's timing runs faster than on Plaits itself.",
            ),
            (
                "aux mode",
                "Mix: aux mix blends the main output into AUX. Pan: aux mix pans the two apart, and the sound is stereo. It is Surge's Aux Mix with its extended range off or on.",
            ),
            (
                "FM routed",
                "Whether FM reaches the oscillator, like Surge's FM routing from another oscillator into this one. When on, Plaits runs one sample at a time, which changes its envelopes' timing a little, the same as in Surge.",
            ),
            (
                "retrigger",
                "Whether each note starts Plaits after it has run for about one cycle. When off, it starts after a random length between one and two cycles, so that notes begin at different places.",
            ),
            (
                "character",
                "Surge's character, the patch's filter over its oscillators: warm is a gentle low pass, neutral is no filter, and bright is a gentle boost of the highs.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "string (Surge XT)",
        text: "It's Surge XT's String oscillator, which plays two plucked strings. Each string is a delay line as long as one cycle of its pitch. At the start of the note it is filled with a burst of noise or a wave, and then it is fed back into itself, so it rings and decays like a plucked string. The constant exciters keep exciting the strings for the whole note, for bowed and blown sounds, and audio in lets another sound drive them. The second string is detuned from the first for chorus and beating. Stiffness darkens or thins the tone on each pass through the delay line. Unlike the physical string module, it needs no input: it makes its own pluck.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "exciter level",
                "From 0 to 1: how loud the strings are with a burst exciter, or how strongly a constant exciter or the audio in drives them.",
            ),
            (
                "string 1 decay",
                "How long the first string rings, from 0, a short pluck, to 1, ringing forever. Below 0 the feedback is inverted. This drops the string an octave and leaves only its odd harmonics, which sounds hollow like a clarinet. -1 rings as long as 1. Values below 0 need string 1 decay below 0 to be on. It is Surge's String 1 Decay, and below 0 is its extended range.",
            ),
            ("string 2 decay", "How long the second string rings, like string 1 decay."),
            (
                "string 2 detune",
                "How far the second string is tuned from the first, in cents, up to an octave either way. With detune in hertz on, it is in hertz, which gives the same beating at every pitch. 10 cents by default.",
            ),
            (
                "string balance",
                "From -1 to 1: how much of each string you hear. -1 is only the first, 1 is only the second, and 0 is both equally.",
            ),
            (
                "stiffness",
                "From -1 to 1. Below 0 a low pass in each string darkens it more on every pass, like a soft, dull string. Above 0 a high pass thins it, like a stiff, wiry one. At the extremes the pitch shifts a little, and tuning compensation corrects it.",
            ),
            (
                "drift",
                "How much the first string's pitch wanders, slowly and at random, like an analog oscillator's: from 0 for none to 1. The second string does not drift, as in Surge.",
            ),
            (
                "FM",
                "A sound that modulates both strings' lengths, like Surge's FM routing from one oscillator into another. Their pitch bends by the sound times the FM depth.",
            ),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1 and -24 dB is about 0.06."),
            (
                "audio in",
                "The sound the audio in exciter feeds into the strings, so that they resonate with it. It is only used with that exciter.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            (
                "exciter",
                "What excites the strings. It can be a burst of noise, pink noise, or a wave (sine, triangle, ramp, square, or a sweep) at the start of the note only. It can be the same sources played constantly for the whole note. Or it can be the audio in. It is Surge's Exciter.",
            ),
            (
                "oversampling",
                "1x, or 2x to run the strings at twice the sample rate again. 2x is cleaner at high pitches and with high stiffness.",
            ),
            (
                "interpolation",
                "How the strings are read between samples, which sets how accurately they tune. Sinc is smooth and exact. Linear dulls the highs a little. Zero-order hold is rough and slightly out of tune, for a lo-fi sound.",
            ),
            (
                "stiffness filter",
                "Fixed keeps the stiffness filter at the same frequency for every note. Key track makes it follow the note, so that every key has the same tone.",
            ),
            (
                "tuning compensation",
                "Whether the pitch is corrected for the shift caused by the stiffness filter, by the amounts Surge measured with a tuner.",
            ),
            ("detune in hertz", "Whether string 2 detune is in hertz rather than cents. It is Surge's Absolute."),
            (
                "character",
                "Surge's character filter over the sound: warm rolls off the highs a little, bright boosts them, and neutral leaves them unchanged.",
            ),
            (
                "retrigger",
                "Whether each note starts the exciter's wave at its beginning, which gives the same attack every time. When off, each string's wave starts at a random place.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
            (
                "string 1 decay below 0",
                "When on, string 1 decay can go below 0, which inverts the string, like Surge's extended range. When off, like Surge's normal range, it stops at 0 no matter how far down it is modulated.",
            ),
            ("string 2 decay below 0", "The same for string 2 decay."),
        ],
    },
    About {
        name: "S&H noise (Surge XT)",
        text: "It makes a pitched, stepped noise: random levels, each held for a while, with two holds per cycle at the pitch. It goes from a rough buzz to a bitcrushed hiss as the pitch rises. Correlation makes neighbouring levels similar or opposite, width moves where the second step of each cycle falls, and hard sync restarts the cycle at the note's own rate. It's Surge XT's S&H Noise oscillator, with up to 16 unison copies, a low cut and a high cut.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "correlation",
                "From -1 to 1. Below 0, each new level leans toward the previous one, which is smoother and darker. Above 0, it leans away, so the levels flip from side to side, which is brighter and more pitched. This is Surge's Correlation.",
            ),
            ("width", "From 0 to 1: how much of each cycle the first hold takes. 0.5 by default."),
            ("low cut", "A high pass at this frequency, 12 dB per octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB per octave, when high cut on is on."),
            (
                "sync",
                "Hard sync, in semitones: the holds are sped up by that many semitones and the cycle is restarted at the note's own rate. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies are spread in pitch, in cents from the lowest to the highest, or in hertz when detune in hertz is on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders slowly and randomly, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, like Surge's FM routing from one oscillator into another. At each sample the frequency is multiplied by 1 plus the sound times the FM depth, clamped between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input. Surge's FM depth of 0 dB is 1, and -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("low cut on", "Whether the low cut is on. Off by default, like Surge's."),
            ("high cut on", "Whether the high cut is on. Off by default, like Surge's."),
            (
                "economy",
                "Surge's Economy Mode: no copy steps more than four times per sample. A faster copy is made quieter instead, by as much as the extra steps would have made it. On by default, like a new oscillator in Surge. Off for presets made before Surge had it.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, which gives the same beating at every pitch, rather than in cents. This is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts the cycle at its beginning, from silence. When off, each note and each copy starts partway through a hold at a random level.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1. At 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "wavetable (Surge XT)",
        text: "It steps through a frame of the table one sample at a time, at the frame's own length, so a short frame keeps the gritty, stepped sound of Surge XT's older tables. This is Surge's Wavetable oscillator. Morph moves through the frames, and the skews, saturation and formant bend each frame along the way. You can load any table into it. A Surge .wt or WAV file is played at the frame length it was made at.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "morph",
                "The position in the table, from 0 for the first frame to 1 for the last. With continuous morph on, the frames in between blend smoothly. With it off, it jumps from frame to frame.",
            ),
            (
                "skew vertical",
                "From -1 to 1: bends the wave's levels up or down in a curve that thickens one half of the wave and thins the other.",
            ),
            ("saturate", "From 0 to 1: pushes the wave towards a square, flattening its peaks."),
            (
                "formant",
                "In semitones from 0: plays each frame faster and pads the rest of the cycle, so its harmonics rise while the pitch stays the same, like a moving vocal formant.",
            ),
            (
                "skew horizontal",
                "From -1 to 1: squeezes the frame towards one end of the cycle and stretches the other, which tilts the brightness and changes the shape of the wave.",
            ),
            (
                "unison detune",
                "How far the unison copies are spread in pitch, in cents from the lowest to the highest, or in hertz when detune in hertz is on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders slowly and randomly, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, like Surge's FM routing from one oscillator into another. At each sample the frequency is multiplied by 1 plus the sound times the FM depth, clamped between 0.1 and 1.9.",
            ),
            (
                "FM depth",
                "How deep the FM is, as a multiplier of the FM input. Surge's FM depth of 0 dB is 1, and -24 dB is about 0.06.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            (
                "frame size",
                "How many samples long a frame of the table is played as, because Surge steps through each sample. Detected finds the shortest size that holds the table's harmonics, at least 256. A table made at 256 samples only sounds the same as in Surge at 256.",
            ),
            (
                "continuous morph",
                "Whether morph blends between frames, which is Surge's continuous morph, or steps from one to the next.",
            ),
            (
                "legacy morph",
                "Whether morph works the way it did in Surge XT 1.3.4 and earlier, gliding to the edge of the current frame before moving to the next. Patches saved by those versions use it.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, which gives the same beating at every pitch, rather than in cents. This is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts the wave at its beginning. When off, each note and each copy starts at a random position in it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1. At 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "window (Surge XT)",
        text: "Each cycle of the note is a grain: a frame of the table played through one of nine windows. It uses Surge XT's own 16-bit integer arithmetic, which gives it a slightly grainy, digital edge. This is Surge's Window oscillator. Formant plays the frame faster inside each window, so its harmonics rise while the pitch stays the same, which is the classic formant sweep. Morph picks the frame. You can load any table into it.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "morph",
                "Which frame of the table each grain plays, from 0 for the first to 1 for the last. Without continuous morph, a grain keeps the frame it started with.",
            ),
            (
                "formant",
                "In semitones, up or down: how much faster than the window the frame is played, so that 12 fits two cycles of it in each window. The harmonics move, but the pitch doesn't.",
            ),
            ("low cut", "In hertz: a high pass on the sound, at 12 dB per octave, when low cut on is on."),
            ("high cut", "In hertz: a low pass on the sound, at 12 dB per octave, when high cut on is on."),
            (
                "unison detune",
                "How far the unison copies are spread in pitch, in cents from the lowest to the highest, or in hertz when detune in hertz is on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders slowly and randomly, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the frequency, like Surge's FM routing from one oscillator into another. At each sample the rate through the window is multiplied by 1 plus the sound times 32 pi times the FM depth cubed, smoothed.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1. The Window oscillator cubes it, so small depths are gentle.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            (
                "frame size",
                "How many samples long a frame of the table is read as. Detected finds the shortest size that holds the table's harmonics, at least 256.",
            ),
            (
                "window",
                "The window that shapes each grain, with Surge's names: triangle, cosine, three blends, sawtooth, sine, square, and rectangle. The sharper the window, the buzzier the sound.",
            ),
            (
                "continuous morph",
                "Whether the frame follows morph within a grain and blends between neighbouring frames, which is Surge's extended morph. When off, each grain uses the frame that morph points to when the grain starts.",
            ),
            ("low cut on", "Whether the low cut is on."),
            ("high cut on", "Whether the high cut is on."),
            (
                "unison voices",
                "How many copies play, from 1 to 15. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, which gives the same beating at every pitch, rather than in cents. This is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "retrigger",
                "Whether each note starts its grains at the window's beginning and spreads the copies' grains evenly through it. When off, each copy starts at a random position.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1. At 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "modern (Surge XT)",
        text: "It mixes a sawtooth, a pulse, and a third wave, which is a triangle, square, or sine. Each is generated so cleanly that there is very little aliasing, even when swept or synced. The third wave can be a sub instead, one or two octaves down. It's Surge XT's Modern oscillator, with hard sync and up to 16 unison copies.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("sawtooth", "How much sawtooth, from -1 to 1. Negative values invert it. 0.5 by default."),
            ("pulse", "How much pulse, from -1 to 1. Its width is set by width."),
            (
                "third",
                "How much of the third wave, from -1 to 1: the triangle, square, or sine chosen by the third wave setting, or the sub when sub is on.",
            ),
            (
                "width",
                "The pulse's width, from 0 to 1. At 0.5 it's a square. Towards either end it's thinner and more nasal.",
            ),
            (
                "sync",
                "Hard sync, in semitones: the waves are sped up by that many semitones and restarted at the note's own rate. 0 is no sync.",
            ),
            (
                "unison detune",
                "How far the unison copies are spread in pitch, in cents from the lowest to the highest, or in hertz when detune in hertz is on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders slowly and randomly, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, like Surge's FM routing from one oscillator into another. The waves are read ahead by the sound times 16 times the FM depth cubed, in cycles.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1. The Modern oscillator cubes it, so small depths are gentle.",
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
                "Whether the third wave plays as a sub, an octave below the note and unaffected by unison, instead of at the note.",
            ),
            ("sub two octaves down", "Whether the sub is two octaves down rather than one."),
            ("sub skips sync", "Whether the sub ignores the sync, so that only the saw and pulse are synced."),
            ("sawtooth on", "Whether the sawtooth plays at all. This is Surge's deactivate option."),
            ("pulse on", "Whether the pulse plays at all."),
            ("third on", "Whether the third wave plays at all."),
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, which gives the same beating at every pitch, rather than in cents. This is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "character",
                "Surge's Character: warm gently rolls off the highs, neutral leaves them, and bright boosts them.",
            ),
            (
                "retrigger",
                "Whether each note starts the waves at their beginning. When off, each note and each copy starts at a random position.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1. At 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
        ],
    },
    About {
        name: "alias (Surge XT)",
        text: "It makes deliberately crude 8-bit waves from the top byte of a counter, with no attempt to prevent aliasing, for the harsh, fizzing, chip-like tones of old digital hardware. Wrap, mask, threshold, and bit crush each change the bytes in a different way. The memory shapes play bytes of the oscillator's own internal data as a wave. It's Surge XT's Alias oscillator, with up to 16 unison copies.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            (
                "wrap",
                "From 0 to 1: multiplies each byte by up to 16 and lets it wrap around, folding the wave over on itself into more and more steps. On the pulse it's a fake hard sync. On noise it pushes the noise to its extremes.",
            ),
            (
                "mask",
                "From 0 to 1: flips bits of each byte, scrambling the wave into other stepped shapes. It has no effect on noise.",
            ),
            (
                "threshold",
                "From 0 to 1. On the pulse, it sets where the pulse switches, which is its width. On the ramp, it sets where the ramp folds into a triangle. On noise, it sets how often the noise changes. On the table shapes, it sets where the wave is shifted up its table.",
            ),
            ("bitcrush", "In bits, from 1 to 8: how finely the output is stepped. At 8, it's unchanged."),
            (
                "unison detune",
                "How far the unison copies are spread in pitch, in cents from the lowest to the highest, or in hertz when detune in hertz is on. It only has an effect with more than one unison voice.",
            ),
            (
                "drift",
                "How much each copy's pitch wanders slowly and randomly, like an analog oscillator's: from 0 for none to 1.",
            ),
            (
                "FM",
                "A sound that modulates the phase, like Surge's FM routing from one oscillator into another. The counter is pushed ahead by the sound times 16 times the FM depth cubed, in cycles.",
            ),
            (
                "FM depth",
                "How deep the FM is: Surge's FM depth as a gain, where 0 dB is 1. The Alias oscillator cubes it, so small depths are gentle.",
            ),
            (
                "audio in",
                "The sound that the audio in shape plays as its table, one block at a time, with left and right bytes interleaved, like Surge's does with its own audio input.",
            ),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            (
                "shape",
                "The wave, in Surge's order:\nSine, ramp, pulse and noise: the plain waves.\nThe memory shapes, which play bytes of memory as a wave. Alias mem reads the oscillator's own recent output. Step seq mem reads the bytes of unedited step sequencers. Osc mem, scene mem and daw chunk mem stand in for bytes of Surge's own internals, and play the same as alias mem.\nAudio in: the sound at the audio input.\nThe seven TX sines: sines shaped quadrant by quadrant, like a Yamaha TX81Z's.\nAdditive: a wave built from the 16 harmonics.",
            ),
            (
                "ramp unmasked",
                "On the ramp, whether the part folded above the threshold ignores the mask. This is Surge's deform option on its mask.",
            ),
            (
                "unison voices",
                "How many copies play, from 1 to 16. They are spread across the unison detune, and their combined level is kept the same as one copy's.",
            ),
            (
                "detune in hertz",
                "Whether the unison detune is in hertz, which gives the same beating at every pitch, rather than in cents. This is Surge's Absolute.",
            ),
            (
                "wide",
                "Whether the unison copies are panned across left and right, like oscillators in Surge's Wide filter configuration. When off, both sides are the same.",
            ),
            (
                "character",
                "Surge's Character: warm gently rolls off the highs, neutral leaves them, and bright boosts them.",
            ),
            (
                "retrigger",
                "Whether each note starts the counter at its beginning. When off, each note and each copy starts at a random position.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keys, from 0 to 1. At 0 every key plays middle C's pitch, like Surge with keytrack switched off.",
            ),
            (
                "harmonic 1",
                "The additive shape's harmonics, 1 to 16, each from -1 to 1. By default each is 1 over its number, which makes a saw. They only have an effect on the additive shape, and are scaled together so the loudest mix stays in range.",
            ),
            ("harmonic 2", "The additive shape's harmonic 2, from -1 to 1. 1 over 2 by default."),
            ("harmonic 3", "The additive shape's harmonic 3, from -1 to 1. 1 over 3 by default."),
            ("harmonic 4", "The additive shape's harmonic 4, from -1 to 1. 1 over 4 by default."),
            ("harmonic 5", "The additive shape's harmonic 5, from -1 to 1. 1 over 5 by default."),
            ("harmonic 6", "The additive shape's harmonic 6, from -1 to 1. 1 over 6 by default."),
            ("harmonic 7", "The additive shape's harmonic 7, from -1 to 1. 1 over 7 by default."),
            ("harmonic 8", "The additive shape's harmonic 8, from -1 to 1. 1 over 8 by default."),
            ("harmonic 9", "The additive shape's harmonic 9, from -1 to 1. 1 over 9 by default."),
            ("harmonic 10", "The additive shape's harmonic 10, from -1 to 1. 1 over 10 by default."),
            ("harmonic 11", "The additive shape's harmonic 11, from -1 to 1. 1 over 11 by default."),
            ("harmonic 12", "The additive shape's harmonic 12, from -1 to 1. 1 over 12 by default."),
            ("harmonic 13", "The additive shape's harmonic 13, from -1 to 1. 1 over 13 by default."),
            ("harmonic 14", "The additive shape's harmonic 14, from -1 to 1. 1 over 14 by default."),
            ("harmonic 15", "The additive shape's harmonic 15, from -1 to 1. 1 over 15 by default."),
            ("harmonic 16", "The additive shape's harmonic 16, from -1 to 1. 1 over 16 by default."),
        ],
    },
    About {
        name: "mid-side tool (Surge XT)",
        text: "It splits a stereo sound into mid, which is what both sides share, and side, which is what differs between them. Each gets its own low cut, bell, high cut, and level, and then they are combined again. This is Surge XT's Mid-Side Tool. It's a quick way to keep the low end mono, brighten or darken only the width, narrow or widen a sound, or shift it left or right, all in one module.\n\nWith the matrix set to encode or decode, it only converts left and right into mid and side, or back, so other modules can process them in between, like the mid side split and join modules.",
        inputs: &[
            ("audio", "The stereo sound."),
            ("mid low cut", "A high pass on the mid, in hertz, when the mid low cut setting is on."),
            (
                "mid band gain",
                "How much the bell on the mid boosts or cuts, in dB, when the mid band setting is on. It's an octave wide.",
            ),
            ("mid band frequency", "The frequency of the bell on the mid, in hertz. 300 Hz by default."),
            ("mid high cut", "A low pass on the mid, in hertz, when the mid high cut setting is on."),
            ("side low cut", "A high pass on the side, in hertz, when the side low cut setting is on."),
            (
                "side band gain",
                "How much the bell on the side boosts or cuts, in dB, when the side band setting is on.",
            ),
            ("side band frequency", "The frequency of the bell on the side, in hertz. 8 kHz by default."),
            ("side high cut", "A low pass on the side, in hertz, when the side high cut setting is on."),
            ("mid gain", "The mid's level, in dB, from -48 to 12."),
            ("side gain", "The side's level, in dB, from -48 to 12: down for narrower, up for wider."),
            (
                "balance",
                "Shifts the result left or right, from -1 for only the left to 1 for only the right. 0 keeps both.",
            ),
        ],
        outputs: &[("audio", "The recombined sound.")],
        settings: &[
            (
                "matrix",
                "What goes in and comes out. L-R > M-S > L-R takes left and right in and outputs left and right. L-R > M-S outputs mid on the left and side on the right. M-S > L-R takes mid on the left and side on the right, and outputs left and right.",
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
        text: "It moves every frequency of the sound up or down by the same number of hertz, using single-sideband modulation. It's ported directly from Surge XT's Frequency Shifter.\n\nUnlike a pitch shifter, it doesn't keep harmonics in tune with each other. A small shift makes a slow, swirling, phasing beat, and a large one makes a note metallic, bell-like or clangorous. The right side can shift by a different amount from the left. Its delay and feedback shift each echo further than the previous one, for rising or falling spirals of echoes.",
        inputs: &[
            ("audio", "The sound to shift."),
            (
                "shift",
                "How far every frequency moves, in hertz, from -10,000 to 10,000: a few hertz up or down for a gentle swirl, hundreds for a metallic clang. 0 by default.",
            ),
            (
                "right",
                "The right side's shift as a fraction of the left's, from -1 to 1. At 1 both sides shift by the same amount and stay locked together. At -1 the right shifts in the opposite direction, for a wide, spinning sound.",
            ),
            (
                "delay",
                "How long, in seconds, before the shifted sound is output and fed back, from about 4 milliseconds to 32 seconds (the longest the delay can hold is about 5 seconds at 48 kHz).",
            ),
            ("feedback", "How much of the shifted sound is fed back, from 0 to 1. Each echo is shifted further."),
            (
                "mix",
                "How much of the shifted sound is in the output, from 0 for only the dry sound to 1 for only the shifted sound. 1 by default.",
            ),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "ring modulator (Surge XT)",
        text: "It multiplies the sound by a carrier through a model of an analog diode ring, which produces the sum and difference of every frequency in the two. It's ported directly from Surge XT's Ring Modulator. This is the clangorous, bell-like, robotic sound of ring modulation, with the diodes' grit on top.\n\nThe carrier is one of the Surge sine oscillator's waves, in up to 16 detuned copies spread across the stereo field, or any sound you connect to its carrier input. Like Surge's, its output is mono unless unison spreads the copies.",
        inputs: &[
            ("audio", "The sound to modulate."),
            ("carrier", "The carrier, when the shape is audio in: another sound to multiply by."),
            ("frequency", "The carrier's frequency, in hertz. Middle C, 261.6 Hz, by default."),
            ("unison detune", "How far apart the unison copies of the carrier are spread, in cents."),
            (
                "forward bias",
                "The voltage, from 0 to 1, below which the diodes pass nothing. Higher values remove quiet parts of the sound and make it rougher.",
            ),
            (
                "linear region",
                "The point, from 0 to 1, where the diodes stop curving and pass the sound linearly. Lower is a cleaner multiplication, and higher is softer and more distorted.",
            ),
            ("low cut", "A high pass on the result, in hertz, when the low cut setting is on."),
            ("high cut", "A low pass on the result, in hertz, when the high cut setting is on."),
            (
                "mix",
                "How much of the result is in the output, from 0 for only the dry sound to 1 for only the result. 1 by default.",
            ),
        ],
        outputs: &[("audio", "The modulated sound.")],
        settings: &[
            (
                "shape",
                "The carrier's wave: one of the sine oscillator's 32 shapes, where wave 1 is a pure sine, or audio in, which uses the carrier input.",
            ),
            (
                "unison voices",
                "How many copies of the carrier, from 1 to 16, spread across the detune and panned from right to left.",
            ),
            (
                "absolute",
                "Surge's absolute switch on the detune. In Surge's ring modulator it drops the carrier about three and a half octaves below the frequency shown, and leaves the detune in cents. It's here so that Surge patches that used it sound the same.",
            ),
            ("low cut", "Whether the low cut is on."),
            ("high cut", "Whether the high cut is on."),
        ],
    },
    About {
        name: "envelope (Surge XT)",
        text: "It's an ADSR with Surge XT's curves, the same as Surge's amp and filter envelopes. It's calculated every 32 samples and smoothed in between. Digital mode draws each stage by its shape. Analog mode charges and discharges like a capacitor, for the softer, rounder movement of an analog synth, and its decay settles at the sustain squared rather than the sustain itself.\n\nIt starts when the key goes down and its gate is open, and keeps the voice sounding until its release ends. Its retrigger input restarts it, from zero or from its current level, like a Surge LFO's step sequencer can. Connect the Surge XT LFO's trigger outputs to it.",
        inputs: &[
            (
                "gate",
                "Opens and closes the envelope together with the key. It's open by default, so the key alone plays it. Connect a rhythm to open it in time while the key is held.",
            ),
            ("attack", "How long it takes to rise, in seconds, from 1/256 s, which is instant, to 32 s."),
            (
                "decay",
                "How long it takes to fall, in seconds. In digital mode this is the time for the whole fall from 1 to 0 along the decay's curve, so it reaches a sustain above 0 sooner than this.",
            ),
            ("sustain", "The level it stays at while the key is held, from 0 to 1."),
            ("release", "How long it takes to fade out after the key is released, in seconds."),
            (
                "retrigger",
                "Restarts the envelope each time this opens while the key is held, like a Surge LFO's step sequencer or MSEG retriggering its envelopes. Connect an LFO XT's amp or filter EG trigger here. After the key is released, it has no effect.",
            ),
        ],
        outputs: &[("level", "The envelope, from 0 to 1.")],
        settings: &[
            (
                "mode",
                "Digital, where each stage is drawn by its shape, or analog, which charges and discharges like a capacitor, like Surge's Analog mode.",
            ),
            (
                "attack shape",
                "Convex rises fast and eases in. Linear rises evenly. Concave starts slow and speeds up at the end. Digital mode only.",
            ),
            (
                "decay shape",
                "Linear, quadratic, or cubic: how the decay curves down to the sustain. Digital mode only.",
            ),
            (
                "release shape",
                "Linear, quadratic, or cubic: how the release curves down. Cubic falls fastest at the start. Surge's amp envelope is cubic by default. Digital mode only.",
            ),
            (
                "freeze release",
                "Surge's Freeze Release at Sustain Level: when the key is released, the level stays where it was for the release time, then stops.",
            ),
            (
                "retrigger from",
                "Where a retrigger restarts it from. From nothing: it rises from silence, like a new note. From where it is: it rises from its current level, like Surge does for a voice per key or a mono voice that restarts from its latest.",
            ),
        ],
    },
    About {
        name: "filter (Electra X)",
        text: "It's a filter made after Tone2 Electra X's, with Electra's low pass, high pass, and band pass types at 12, 18, and 24 dB, its digital ones, and its ladder, Butterworth, and Tone2 low passes. Each was measured from Electra across its cutoff and resonance, so it keeps Electra's character: the analog types lose some low end as the resonance rises, and the digital low pass loses much more.\n\nIts cutoff is Electra's control from 0 to 1, not hertz: 0 is 50 Hz, 0.5 is 1 kHz, and 1 is 20 kHz, so a modulation moves it by the same number of octaves wherever it is. Electra presets brought in with calmsynth import use it for their filters.",
        inputs: &[
            ("audio", "The sound to filter."),
            (
                "cutoff",
                "Where the filter cuts, from 0, 50 Hz, through 0.5, 1 kHz, to 1, 20 kHz. Each 0.116 is an octave.",
            ),
            ("resonance", "How much it rings at the cutoff, from 0 to 1. Near 1 it whistles."),
            (
                "analog",
                "Electra's analog control, from 0 to 1. On Phys Str and Phys Flu it damps the string or pipe, which stops ringing at all at 1, and lets more of the plucked sound through; the other types ignore it.",
            ),
        ],
        outputs: &[("audio", "The filtered sound.")],
        settings: &[("type", "Which of Electra's filter types it is.")],
    },
    About {
        name: "LFO (Electra X)",
        text: "It's an LFO made after Tone2 Electra X's, with its sine, triangle, saws, square, and random waves, its start point, and its fade in. Its rate runs from very slow to audio rate, and tempo sync locks it to the host's tempo, as Electra's BPM modes do.\n\nIt has two outputs, one swinging both ways and one from 0 to 1, as Electra's matrix offers both. Electra presets brought in with calmsynth import use it for their three LFOs.",
        inputs: &[
            ("rate", "How fast it cycles, in hertz. With tempo sync on, this is the rate at 120 beats a minute."),
            ("fade", "How long it takes to fade in from nothing at the start of each note, in seconds. 0 is no fade."),
        ],
        outputs: &[
            ("bipolar", "The LFO from -1 to 1. The saws and the square reach 0.785 either way, as Electra's do."),
            ("unipolar", "The LFO from 0 to 1."),
        ],
        settings: &[
            (
                "wave",
                "Its shape. Random holds a new value each cycle, and smooth random glides to each new value. The fades ignore the rate and play once over the fade time from each note, from 0 to 1: fade out falls from 1 to 0, fade in rises from 0 to 1, fade in and out rises and falls back, and fade step holds at 1 and then drops to 0, fade step 2 the other way about. Digital is 1 or -1 by chance each cycle, and band-limited random runs in lines from side to side. The numbered squares are high for an eighth to seven eighths of each cycle, and the stairs climb, fall, or climb and fall back in 4 or 8 even steps.",
            ),
            (
                "retrigger",
                "When on, each note starts it again at the start setting, as Electra's Trigger and Key modes do. When off, it runs on freely.",
            ),
            ("start", "Where in its cycle it starts, from 0 to 1. A quarter starts a sine at its top."),
            (
                "key follow",
                "How far its rate follows the key from middle C: 0 not at all, 1 an octave faster for an octave up.",
            ),
        ],
    },
    About {
        name: "step LFO (Electra X)",
        text: "It's Tone2 Electra X's step LFO, its shapes measured from Electra. It plays up to 16 levels in turn, each from 0 to 1, and loops. Each step is drawn by the shape: hold keeps each level for its step, the smooth shapes glide into the next level just before it, linear and cubic slide all the way from one level to the next, and the analog shapes follow the levels with a lag, slow, medium or fast, or arrive early with analog reverse. The rest draw a curve inside each step at its level: saws, a triangle, pulses, cosine bumps, decays and attacks, half waves, a sine swinging about the middle, noise, or triangles peaking early or late. The FM shapes play a whole wave in each step whatever its level, more of them the higher the level, and diffusion blurs each step into its neighbours near where they meet.\n\nWith tempo sync on, its rate follows the host's tempo, as Electra's step speeds do. Electra presets brought in with calmsynth import use it where their matrix uses the step LFO.",
        inputs: &[("rate", "How many steps it plays each second. With tempo sync on, this is the rate at 120 beats a minute, where 8 is sixteenth notes.")],
        outputs: &[("level", "The step's level, from 0 to 1, drawn by the shape.")],
        settings: &[
            ("steps", "How many of the 16 levels it plays before it loops, from 1 to 16."),
            ("shape", "How each step is drawn, as Electra names its shapes."),
            ("retrigger", "When on, each note starts it again from the first step. When off, it runs on."),
            ("once", "When on, it plays its steps once per note and holds the last, like an envelope."),
            ("step #", "The step's level, from 0 to 1."),
        ],
    },
    About {
        name: "envelope (Electra X)",
        text: "It's an envelope with attack, hold, decay, sustain, and release, made after Tone2 Electra X's. One shape control bends every stage, as Electra's does. At 0 the attack, decay, and release are straight lines. Raised, the attack rises faster at first and eases in, and the decay and release drop fast and slow down as they near the bottom.\n\nEach stage ends at its time exactly, whatever the shape. It starts when the key goes down and its gate is open, and keeps the voice sounding until its release ends. Electra presets brought in with calmsynth import use it for each of their envelopes.",
        inputs: &[
            (
                "gate",
                "Opens and closes the envelope together with the key. It's open by default, so the key alone plays it.",
            ),
            ("attack", "How long it takes to rise from where it is to full, in seconds, up to 21."),
            ("hold", "How long it stays at full after the attack before it starts to fall, in seconds."),
            ("decay", "How long it takes to fall from full to the sustain, in seconds."),
            ("sustain", "The level it stays at while the key is held, from 0 to 1."),
            ("release", "How long it takes to fall to nothing after the key is released, in seconds."),
            (
                "shape",
                "How curved the stages are, from 0, straight lines, to 1, a quick attack and decays and releases that drop fast then slow down. Electra shows this as 0 to 9.",
            ),
        ],
        outputs: &[("level", "The envelope, from 0 to 1.")],
        settings: &[],
    },
    About {
        name: "wavetable (Electra X)",
        text: "It's a wavetable oscillator made after Tone2 Electra X's. Its position steps from one wave of the table to the next with no blending between them, as Electra's does, so moving the position slowly gives a stepped change rather than a smooth morph.\n\nIts tone control tilts the sound darker or brighter, and the tilt follows the pitch, so it changes the same harmonics on every note. Its voices setting plays several copies at once, spread evenly over its detune either side of the pitch, as Electra's hypersaws do.\n\nElectra presets brought in with calmsynth import use it for their wavetable oscillators, with the tables read from your own copy of Electra, and for their hypersaw, analog, and custom wave oscillators, with those waves made as tables.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note."),
            ("position", "Which wave of the table plays, from 0, the first, to 1, the last."),
            (
                "tone",
                "Tilts the sound, from -1, darker, through 0, untouched, to 1, brighter, with the low end thinned.",
            ),
            ("detune", "How far the outermost voices are from the pitch, in cents, when there are several."),
            ("fm", "A sound that bends the wave's phase, as Electra's FM does from the oscillator before."),
            ("fm amount", "How deep the fm goes, from 0 to 1, as Electra's FM control. The depth rises with its square, so the low half is gentle."),
            ("sync", "Where this is 1, the wave starts its cycle again: connect another's sync output here for hard sync."),
            ("start offset", "Added to the start as each note begins, in cycles, so a modulator can move where each note starts."),
        ],
        outputs: &[
            ("audio", "The oscillator's sound."),
            ("sync", "1 on each sample its cycle comes round, for another oscillator's sync input."),
        ],
        settings: &[
            ("table", "The wavetable it plays."),
            (
                "free running",
                "When on, each note carries on from wherever the wave was, as Electra's Free start does. When off, each note starts at the start setting.",
            ),
            ("start", "Where in the wave's cycle each note begins, from 0 to 1."),
            ("key tracking", "How far the pitch follows the keys: 1 follows them, 0 stays at one pitch."),
            ("voices", "How many copies of the wave play at once, from 1 to 9, spread over the detune."),
        ],
    },
    About {
        name: "EQ (Electra X)",
        text: "It's Tone2 Electra X's master EQ and sound mode. The EQ has three bands: a low shelf around 150 Hz, a broad bell around 1.3 kHz, and a high shelf around 5.5 kHz, each flat at 0.5 and cutting or boosting toward 0 and 1, as Electra's do. The sound mode is a fixed tone curve of Electra's; Dynamic and the modes like it also hold a fading sound up as it falls, by up to 5.6 dB.\n\nElectra presets brought in with calmsynth import end with it, and use it for their Equalizer effect, which is the same EQ with the bell's frequency on a control of its own.",
        inputs: &[
            ("audio", "The sound to be equalized."),
            ("low", "The low shelf: 0.5 is flat, 0 cuts, 1 boosts about 11 dB in the deep bass."),
            ("mid", "The bell: 0.5 is flat, 0 cuts about 13 dB, 1 boosts as much."),
            ("high", "The high shelf: 0.5 is flat, 0 cuts about 11 dB, 1 boosts as much."),
            ("mid frequency", "Where the bell is, as Electra's Equalizer has it: 0.5 is the master EQ's 1.3 kHz, 0 is 250 Hz, and 1 is 4.75 kHz."),
        ],
        outputs: &[("audio", "The sound equalized.")],
        settings: &[("sound mode", "Which of Electra's sound modes it applies.")],
    },
    About {
        name: "phaser (Electra X)",
        text: "It's a phaser made to sound like Tone2 Electra X's Phaser F: six all-pass stages at one corner frequency, fed back around, with the dry sound mixed in, so the sound has notches, or with feedback peaks, that sweep up and down together. The corner sweeps by a triangle in octaves, down from its top.\n\nElectra presets brought in with calmsynth import use it for their Phaser, Phaser F, and Phaser S.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("dry", "How much of the dry sound is in its output."),
            ("wet", "How much of the stages' output is in it."),
            ("feedback", "How much of the stages' output goes back into them: above 0 it rings at peaks, below 0 between them."),
            ("top", "The highest the corner sweeps to, in Hz."),
            ("octaves", "How far below the top it sweeps, in octaves."),
            ("rate", "How fast it sweeps, in Hz."),
            ("mix", MIX),
            ("stages", "How many all-passes, 1 to 16: each pair makes another notch."),
            ("spread", "How far apart the all-passes' corners sit, in octaves from the lowest to the highest: at 0 they are all alike."),
        ],
        outputs: &[("audio", "The sound phased.")],
        settings: &[("sides", "Alike sweeps both sides together, as Phaser F does; opposite sweeps the right side down while the left goes up, as Phaser S does.")],
    },
    About {
        name: "chorus (Electra X)",
        text: "It's a chorus made to sound like Tone2 Electra X's. Its wide type is Electra's Chorus Wide: each side a short delay swept by a triangle, the right side's sweep the opposite of the left's, inside an all-pass whose feedback thickens it. Its ensemble type is Electra's Ensemble: four delays, two a side, each swept at its own rate, so that they never line up. Its chorus type is Electra's Chorus: one delay a side, swept by a triangle, the left's sweep the mirror of the right's.\n\nElectra presets brought in with calmsynth import use it for their choruses.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            ("rate", "How fast the delays sweep, in Hz; for the ensemble, the first of its four, the others faster."),
            ("depth", "How far they sweep: for the wide type, 1 is from 0.15 ms to about 4 ms; for the ensemble, each sweeps half again as far at 1 as at 0.5."),
            ("feedback", "For the wide type, the all-pass's coefficient: how much of the dry sound is in its output, and how much of each echo feeds the next, negated. The ensemble has none."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound chorused.")],
        settings: &[("type", "Which of Electra's choruses it is.")],
    },
    About {
        name: "multitap (Electra X)",
        text: "It's Tone2 Electra X's Multitap delay: a rhythm of echoes on each side, at halves of its time over four times its time, that then repeats every four times its time, each repeat quieter by its feedback. Its pattern picks which of Electra's 20 rhythms it plays: steady echoes, dotted ones, ping-pong ones, echoes that fade in or out, and others.\n\nElectra presets brought in with calmsynth import use it for their Multitap.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The rhythm's step, in seconds; with tempo sync on, 0.5 is a crotchet. Electra's steps are an eighth of a beat to two beats, doubling."),
            ("feedback", "How slowly the echoes fade: at 1 they never do."),
            ("pattern", "Which of the 20 rhythms it plays, from 0 to 1, as Electra's third control."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[],
    },
    About {
        name: "tube amp (Electra X)",
        text: "It's Tone2 Electra X's Tube Amp: a soft clip that warms and thickens what goes in, with a gentle low pass that closes as it's driven harder, and a gain after it. A quiet sound comes up by its drive, a loud one is held back.\n\nElectra presets brought in with calmsynth import use it for their Tube Amp.",
        inputs: &[
            ("audio", "The sound to be driven."),
            ("drive", "How hard it drives the sound: at 0 it passes untouched, at 1 a quiet sound comes up 22 dB."),
            ("gain", "The level after, from 35 dB down to 35 dB up; 0.5 leaves it."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The driven sound.")],
        settings: &[],
    },
    About {
        name: "vocoder (Electra X)",
        text: "It's Tone2 Electra X's Vocoder. The left side of what goes in is the voice, and the right side is what speaks: 24 bands from 156 Hz to 15 kHz follow the left side, and each opens the same band of the right side. Pan one sound left and another right to vocode one with the other. One sound in the middle is vocoded by itself, which brings out its loudest bands and makes it louder the louder it is. Either side alone is silent.\n\nElectra presets brought in with calmsynth import use it for their Vocoder.",
        inputs: &[
            ("audio", "Left: the voice. Right: what speaks."),
            ("formant", "Moves the voice's bands against the other side's: at 0.5 a band opens its own, at 1 one 1.68 times as high, at 0 one 0.59 times as high."),
            ("stereo", "Spreads the bands, every other one to the left and the rest to the right: at 0 all are in the middle."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The vocoded sound.")],
        settings: &[],
    },
    About {
        name: "flanger (Electra X)",
        text: "It's Tone2 Electra X's Flanger, measured from Electra: the sound with an echo of itself a millisecond or so later, the echo's delay swept up and down by a triangle, so a comb of notches rises and falls through the sound. With feedback, the echo comes back again and again, each time rising and falling back in turn, as Electra's does, which rings the comb into a metallic whoosh.\n\nElectra presets brought in with calmsynth import use it for their Flanger.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the delay sweeps, in hertz."),
            ("depth", "How far the delay sweeps, from 0, not at all, to 1, 2.2 ms up from its shortest."),
            ("feedback", "How much the echo comes back, from 0, once only, to 1, ringing longest."),
            ("delay", "The shortest delay, from 0, 1.5 ms, to 1, none at all."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[],
    },
    About {
        name: "laser (Electra X)",
        text: "It's Tone2 Electra X's Laser Pu effect, measured from Electra: a chain of up to 80 all-pass filters, which leave every frequency as loud as it was but hold the low end back longer than the top. A click comes out as a falling chirp, a laser's zap, and a drum or a pluck gets a zap of its own at its start; a steady sound changes little.\n\nElectra presets brought in with calmsynth import use it for their Laser Pu effect.",
        inputs: &[
            ("audio", "The sound to be zapped."),
            ("length", "How many all-passes, from none at 0 to 80 at 1: the longer the chirp."),
            ("brightness", "Where the chirp sits, from 0, low and long, to 1, high and short."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The zapped sound.")],
        settings: &[],
    },
    About {
        name: "vibrato (Electra X)",
        text: "It's Tone2 Electra X's Vibrato, measured from Electra: the sound alone through a delay that swings up and back, which bends its pitch up and down, the right side bending down while the left bends up. However fast it goes, the pitch swings as far.\n\nElectra presets brought in with calmsynth import use it for their Vibrato.",
        inputs: &[
            ("audio", "The sound to be bent."),
            ("rate", "How fast the pitch swings, in hertz."),
            ("depth", "How far the pitch swings, from 0, not at all, to 1."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The bent sound.")],
        settings: &[],
    },
    About {
        name: "rotary (Electra X)",
        text: "It's Tone2 Electra X's Rotary, measured from Electra: a rotating speaker, the low end on a slow drum and the top on a horn turning half as fast again, each bending the pitch and swelling the loudness as it comes round, the right side hearing it half a turn from the left. Its speed can drift up and down, as a real one does when it changes speed.\n\nElectra presets brought in with calmsynth import use it for their Rotary.",
        inputs: &[
            ("audio", "The sound to be spun."),
            ("speed", "How fast the drum turns, in hertz; the horn turns 1.45 times as fast."),
            ("depth", "How far the loudness swells as the rotors come round, from 0 to 1."),
            ("wobble rate", "How fast the speed drifts up and down, in hertz: one drift up and back in each cycle."),
            ("wobble", "How far the speed drifts, from 0, steady, to 1, nearly an octave and a half either way."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The spun sound.")],
        settings: &[],
    },
    About {
        name: "hyper unison (Electra X)",
        text: "It's Tone2 Electra X's Hyper Unison, measured from Electra: up to four copies a side of the sound, each a little late and drifting in pitch, the way a stack of detuned voices thickens a single one.\n\nElectra presets brought in with calmsynth import use it for their Hyper Unison.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            ("voices", "How many copies a side, 1 to 4."),
            ("depth", "How far each copy's pitch drifts, from 0 to 1."),
            ("rate", "How fast the copies drift, in hertz."),
            ("width", "How far apart the sides' copies sit, from 0, both in the middle, to 1, each side's on its own side."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The thickened sound.")],
        settings: &[],
    },
    About {
        name: "haas (Electra X)",
        text: "It's Tone2 Electra X's Haas Effect, measured from Electra: one side of the sound a little late, up to 40 ms, which moves it toward the other side and widens it without changing its tone.\n\nElectra presets brought in with calmsynth import use it for their Haas Effect.",
        inputs: &[
            ("audio", "The sound to be widened."),
            ("time", "How late the delayed side comes, in seconds, up to 0.04."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The widened sound.")],
        settings: &[("side", "Which side comes late.")],
    },
    About {
        name: "stereo flanger (Electra X)",
        text: "It's Tone2 Electra X's Stereo Flanger, measured from Electra: each side through a short delay that sweeps from nothing up to its depth and back, the right side's falling while the left's rises, fed back on itself, so the comb of notches sweeps the two sides opposite ways.\n\nElectra presets brought in with calmsynth import use it for their Stereo Flanger.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the delays sweep, in hertz."),
            ("depth", "The longest the delays reach, in seconds."),
            ("feedback", "How much of each side comes round again; Electra feeds back with the sign turned over, up to -0.85."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[],
    },
    About {
        name: "tape delay (Electra X)",
        text: "It's Tone2 Electra X's Tape Delay, measured from Electra: echoes that lose their lows, and their highs each time round, the tape's speed wobbling so their pitch wavers. Electra feeds them back turned over, so the echoes alternate.\n\nElectra presets brought in with calmsynth import use it for their Tape Delay.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time between echoes, in seconds."),
            ("level", "How loud the first echo is beside what went in."),
            ("feedback", "How much of each echo comes round again; negative turns it over, as Electra does."),
            ("tone", "Where each echo coming round starts to lose its highs, in hertz."),
            ("wow", "How far the tape wobbles, in seconds either way, at 0.43 Hz."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The echoed sound.")],
        settings: &[],
    },
    About {
        name: "chorus S (Electra X)",
        text: "It's Tone2 Electra X's Chorus S, measured from Electra: each side through a delay of 15 ms swinging up and back, the right side's falling while the left's rises, so the two sides waver in pitch against each other.\n\nElectra presets brought in with calmsynth import use it for their Chorus S.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            ("rate", "How fast the delays swing, in hertz."),
            ("depth", "How far they swing, from 0 to 1, 5 ms either way at 1."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The chorused sound.")],
        settings: &[],
    },
    About {
        name: "reflections (Electra X)",
        text: "It's Tone2 Electra X's Reflections, measured from Electra: each side through two echoes of different lengths fed back on themselves, and through both one after the other, so the echoes come back at every sum of the two lengths, longer on the right than on the left.\n\nElectra presets brought in with calmsynth import use it for their Reflections.",
        inputs: &[
            ("audio", "The sound to be reflected."),
            ("time", "The shorter echo on the left, in seconds; the others are 1.73, 1.18, and 2.09 times as long."),
            ("feedback", "How much of each echo comes round again, turned over."),
            ("dry", "How much of the dry sound comes through."),
            ("echoes", "How loud the two echoes are."),
            ("late", "How loud the echoes through both are, which come later."),
            ("damping", "Where the echoes start to lose their highs, in hertz."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The reflected sound.")],
        settings: &[],
    },
    About {
        name: "saturate (Electra X)",
        text: "It's Tone2 Electra X's Saturate, measured from Electra: the sound rounded off as it gets loud, harder as the drive rises, which thickens it and holds its peaks down. Its other types are Electra's Soft Clip, Hard Clip, and Rectify, which drive the sound into a ceiling that comes down quickly as the drive rises, until it is nearly a square. Bitcrush rounds the sound to coarse steps, like a low bit depth, the steps 64 times bigger at full drive than at none. Degrader holds each sample for a while, like a low sample rate, from about 100 Hz at no drive to 14 kHz at full drive.\n\nElectra presets brought in with calmsynth import use it for their Saturate, their clips, Bitcrush, and Degrader.",
        inputs: &[
            ("audio", "The sound to be saturated."),
            ("drive", "How hard the sound is rounded off, from 0, not at all, to 1."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The saturated sound.")],
        settings: &[("type", "Saturate, Soft Clip, Hard Clip, Rectify, Bitcrush, or Degrader, as Electra has them.")],
    },
    About {
        name: "surround (Electra X)",
        text: "It's Tone2 Electra X's Surround, Surround 2, and Stereo Widener, measured from Electra. Surround sums the two sides and sets the sum somewhere around the speakers, including the places where one side is turned over, which sound as if they come from behind or outside them. Surround 2 does the same but keeps turning the sound around you. The widener raises the sides against the middle, from mono up to the sides alone.\n\nElectra presets brought in with calmsynth import use it for these three.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("place", "For Surround, where the sound sits: 0 left with the right turned over, a quarter left, a half both, three quarters right, 1 right with the left turned over. For the widener, how wide: 0 mono, a half as it was, 1 the sides alone. Surround 2 doesn't use it."),
            ("rate", "For Surround 2, how many turns a second. The others don't use it."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[("type", "Surround, turning (Surround 2), or widener (Stereo Widener).")],
    },
    About {
        name: "resonator (Electra X)",
        text: "It's Tone2 Electra X's Resonator, measured from Electra: a delay fed back into itself turned over, so that at short times it rings at a pitch and at long ones it echoes. Each pass goes through a low pass and a low cut, so the ringing darkens or thins as it dies away. Each side runs on its own, the right half a sample shorter.\n\nElectra presets brought in with calmsynth import use it for their Resonator.",
        inputs: &[
            ("audio", "The sound to ring."),
            ("time", "The delay, in seconds, up to 1."),
            ("feedback", "How much comes back each pass, from -1 to 1; the sound out is the same share. At 0 it is silent; Electra's 0 and 1 are -1 and 1 here."),
            ("low pass", "Each pass's low pass, in hertz; from 20000 up, none."),
            ("low cut", "Each pass's low cut, in hertz."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The ringing sound.")],
        settings: &[],
    },
    About {
        name: "gated reverb (Electra X)",
        text: "It's Tone2 Electra X's Reverb G, measured from Electra: a burst of dense echoes that starts a little after the sound, holds, and cuts off, the eighties gated drum sound. Its echoes are the same each time a preset plays.\n\nElectra presets brought in with calmsynth import use it for their Reverb G.",
        inputs: &[
            ("audio", "The sound to be reverberated."),
            ("size", "How late the burst starts and how long it holds, in twelve steps, from 0, 34 ms to 118 ms, to 1, half a second to a second."),
            ("start", "Below a quarter, how much of the burst's start is cut off; at 0 only its last third sounds."),
            ("high cut", "The low pass on the reverb, in hertz."),
            ("low cut", "The low cut on the reverb, in hertz."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The reverberated sound.")],
        settings: &[],
    },
    About {
        name: "noise effect (Electra X)",
        text: "It's Tone2 Electra X's Noise effect, measured from Electra: a hiss added to the sound, pink, white, or both, which goes on whether anything is playing or not, as in Electra.\n\nElectra presets brought in with calmsynth import use it for their Noise effect.",
        inputs: &[
            ("audio", "The sound the hiss is added to."),
            ("pink", "How loud the pink hiss is, from 0 to 1, rising with its square."),
            ("white", "How loud the white hiss is, from 0 to 1, rising with its square."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound with the hiss.")],
        settings: &[],
    },
    About {
        name: "tremolo (Electra X)",
        text: "It's Tone2 Electra X's Tremolo, measured from Electra: the sound turned all the way down and back up again, smoothly, over and over.\n\nElectra presets brought in with calmsynth import use it for both of Electra's Tremolos.",
        inputs: &[
            ("audio", "The sound to be turned up and down."),
            ("rate", "How many times a second it goes down and back up."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound turned up and down.")],
        settings: &[("sides", "Together turns both sides down at once, as Electra's first Tremolo does; opposite turns the right down while the left is up, as its second does.")],
    },
    About {
        name: "pan (Electra X)",
        text: "It's the pan after each of Tone2 Electra X's filters, measured from Electra: it turns one side down and the other up a little. It does not stop at the ends, so moved beyond them the far side comes back turned over, as Electra's does.\n\nElectra presets brought in with calmsynth import use it after their filters.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("pan", "Where the sound is, from -1, left, through 0, the middle, to 1, right; beyond them, to 2 either way, the far side comes back turned over."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "trance gate (Electra X)",
        text: "It's Tone2 Electra X's Trance Gate: it chops the sound in time with the song by one of Electra's 22 rhythms, each 32 steps long, some steps fully open and some only partly. The steps follow the host's song while it plays; while it's stopped they run on at the host's tempo.\n\nElectra presets brought in with calmsynth import use it for their Trance Gate.",
        inputs: &[
            ("audio", "The sound to be gated."),
            ("pattern", "Which of the 22 rhythms it plays, from 0 to 1, as Electra's first control."),
            ("rate", "How long a step is, by each fifth: a sixteenth, a triplet sixteenth, a thirty-second, a triplet thirty-second, or a sixty-fourth."),
            ("smoothing", "How softly it opens and closes: at 1 it glides over about 23 ms, a little ahead of each step."),
            ("shift", "Moves the rhythm on by a few steps for each quarter past the first."),
            ("mix", "How much it gates: at 0 the sound passes untouched."),
        ],
        outputs: &[("audio", "The gated sound.")],
        settings: &[],
    },
    About {
        name: "compressor (Electra X)",
        text: "It's Tone2 Electra X's Compressor: it follows the peaks of the sound and turns it down when they pass its threshold. At full depth it's a limiter, holding the peaks at the threshold; at less, it only ever takes away so much.\n\nElectra presets brought in with calmsynth import use it for their Compressor.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("threshold", "Where it begins: the peak level, from 0 to 1, is 0.62 times this squared."),
            ("attack", "How fast it turns down as the sound grows louder: about 50 ms at 0 to 1.7 seconds at 1."),
            ("release", "How fast it lets go as the sound falls: about 50 ms at 0 to 3 seconds at 1."),
            ("depth", "How much it can take away: at 1 it holds the sound at the threshold, at 0.25 it takes away at most half."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[],
    },
    About {
        name: "reverb (Electra X)",
        text: "It's a reverb made to sound like Tone2 Electra X's: a network of eight delay lines whose decay is set at three bands, so the lows, middle, and highs can each ring for their own time, as Electra's reverb types do. Its level sets how loud the reverb is against the sound, whatever its decay.\n\nElectra presets brought in with calmsynth import use it for their reverbs, its decays, predelay, and level worked out from Electra's controls by readings taken from each of Electra's reverb types.",
        inputs: &[
            ("audio", "The sound to be reverberated."),
            ("low decay", "How long the lows, around 250 Hz, take to fall 60 dB, in seconds."),
            ("decay", "How long the middle, around 1 kHz, takes to fall 60 dB, in seconds."),
            ("high decay", "How long the highs, around 4 kHz, take to fall 60 dB, in seconds."),
            ("predelay", "How long before the reverb begins, in seconds."),
            ("level", "How loud the reverb is: the energy of its whole response against the sound's, in dB."),
            ("mix", MIX),
            ("high cut", "A low pass on the reverb, in Hz, as Electra's types darken theirs; none at 0."),
            ("low cut", "A low cut on the reverb, in Hz, as most of Electra's types thin theirs; none at 0."),
        ],
        outputs: &[("audio", "The sound with its reverb.")],
        settings: &[],
    },
    About {
        name: "delay (Electra X)",
        text: "It's Tone2 Electra X's delay, measured from Electra: an echo whose repeats each lose the feedback's share, and grow darker as they go. The ping pong type bounces its repeats from left to right, the band type passes each repeat through a band pass so the echoes thin to one region of the spectrum, and the diffuse type darkens more gently. The wide type holds its left side a few milliseconds behind its right, for width, and can thin its repeats with a low cut as well as darken them. The fat type passes the sound 3 dB down and repeats it, each repeat turned over and down by the mix's share of 3 dB whatever the feedback, darkened and thinned by its damping and low cut, its time wobbling between the sides. The dual type has a time for each side, each side's repeats feeding the other's, so the echoes fall into a rhythm of the two times. The echo type also has a time for each side; its feedback sends each side's repeats into the other side at 0, nowhere at 0.5, and back into the same side at 1, and its damping darkens every repeat.\n\nThe first echo is already the feedback's share of the sound, as in Electra, but for the wide, fat, dual, and echo types, whose first echo is as loud whatever the feedback. Electra presets brought in with calmsynth import use it for their delay effects, with tempo sync on.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time between repeats, in seconds."),
            ("feedback", "How much of each repeat comes back, from 0 to 1. At 0.5 each is half as loud as the one before. For the echo type, where it goes: into the other side at 0, nowhere at 0.5, the same side at 1."),
            ("damping", "How dark the repeats get, from 0 to 1: a low pass, or for the band type the band's frequency, from low at 0 to high at 1."),
            ("mix", MIX),
            ("low cut", "For the wide and fat types, how thin the repeats get, from 0 to 1: a low cut on each repeat, up to 2 kHz at 1."),
            ("right time", "For the dual and echo types, the right side's time between repeats, in seconds; the time is the left side's."),
            ("wobble", "For the fat type, how far its time wobbles, from 0 to 1: the left side's grows by up to 6 ms and the right side's by the rest of it, by turns, a little under once a second."),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[("type", "Delay, ping pong, band, diffuse, wide, fat, dual, or echo, as Electra has them.")],
    },
    About {
        name: "distortion (Electra X)",
        text: "It's the distortion Tone2 Electra X puts after each of its filters, its curves measured from Electra. Tube and asym bend one side of the wave further than the other, for a warmer, more even-harmonic grit. Soft rounds the peaks off, and fuzz squares them hard. Crush steps the wave into coarse levels, like a low bit depth, and shape sine folds it back on itself through a sine, more and more as the drive rises, for metallic, buzzy tones. The other shapes (tri, asym, pulse, warp, half, zap, and sym) bend the wave through other measured curves: tri folds it like shape sine but with sharp corners, warp turns it into a square, pulse into thin spikes, and half keeps one side of it.\n\nSelfsync turns every other cycle upside down, which adds the octave below. Degrade lowers the sample rate, down to 1.5 kHz at full drive, for a grainy, aliased sound. Noise adds hiss on top, louder as the drive rises. Noise RM adds hiss that rises and falls with the sound. Scream makes the wave ring with a whistle that climbs higher as the drive rises, strongest where the sound is quiet.\n\nAt no drive, all but shape sine and shape tri leave the sound alone. Electra presets brought in with calmsynth import use it where a filter has a distortion type.",
        inputs: &[
            ("audio", "The sound to distort."),
            ("drive", "How hard it is driven, from 0 to 1, as Electra's drive control."),
        ],
        outputs: &[("audio", "The distorted sound.")],
        settings: &[(
            "type",
            "Tube, soft, fuzz, asym, crush, shape sine, shape tri, shape asym, shape pulse, shape warp, shape half, shape zap, shape sym, selfsync, degrade, noise, noise RM, or scream, as Electra names them.",
        )],
    },
    About {
        name: "tone (Electra X)",
        text: "It's Electra X's oscillator tone control as an effect, for a sample or anything else that has no tone of its own. It tilts the sound darker or brighter, and the tilt follows the pitch it is given, so it changes the same harmonics on every note.\n\nElectra presets brought in with calmsynth import put one after a sample oscillator whose tone is turned.",
        inputs: &[
            ("audio", "The sound to tilt."),
            ("pitch", "The pitch the tilt follows, in semitones from the note."),
            (
                "tone",
                "Tilts the sound, from -1, darker, through 0, untouched, to 1, brighter, with the low end thinned.",
            ),
        ],
        outputs: &[("audio", "The tilted sound.")],
        settings: &[("key tracking", "How far the pitch follows the keys: 1 follows them, 0 stays at one pitch.")],
    },
    About {
        name: "noise (Electra X)",
        text: "It's a noise oscillator made after Tone2 Electra X's. Its colours are white noise shaped by a filter that follows the pitch, so a noise played higher is brighter, as Electra's are, and each colour stays as loud as white noise on any key.\n\nWhite and pink are the same on every key. Brown falls away toward the top. Low passes the noise below a multiple of the pitch, band keeps a band about one, and held holds each value for a moment, at a multiple of the pitch, for a gritty, stepped noise. Square is a square wave at the pitch whose every cycle is a little longer or shorter than the last: steady it is a hollow tone, and as its shape grows it blurs into a pitched noise. Resonant is low with a peak at its corner, as tall as its shape, its Q. Electra presets brought in with calmsynth import use it for their noise oscillators, with each of Electra's noises given its colour.",
        inputs: &[
            ("pitch", "The pitch the colour follows, in semitones from the note."),
            (
                "tone",
                "Tilts the sound, from -1, darker, through 0, untouched, to 1, brighter, with the low end thinned.",
            ),
        ],
        outputs: &[
            ("audio", "The noise."),
            (
                "sync",
                "1 on each sample a synced oscillator should start its cycle again, for Electra's sync of a wave to a noise. It comes at random, about every two cycles of the pitch, so the synced wave turns rough and loses its pitch.",
            ),
        ],
        settings: &[
            ("colour", "White, pink, brown, low, band, held, soft (a gentler low pass than low), square, or resonant."),
            ("times", "Where the colour's filter sits, in multiples of the pitch: the low passes' corners, the band's centre, or how often the held noise takes a new value."),
            ("shape", "For band and resonant, how narrow its peak is, its Q. For held, where its smoothing low pass sits, in multiples of the pitch. For square, how far each cycle's length may wander, as a share of the pitch's: 0.67 at most of Electra's."),
            ("key tracking", "How far the pitch follows the keys: 1 follows them, 0 stays at one pitch."),
        ],
    },
    About {
        name: "delay (Surge XT)",
        text: "It has a left and a right echo, each fed back into itself and across into the other. This is Surge XT's Dual Delay. The repeats pass through a clipper, a low cut and a high cut on each pass, so they get darker and thinner as they fade.\n\nEach side reads its delay line in tape or clean mode. In tape mode, changing the time bends the pitch like a tape delay. In clean mode, it crossfades to the new time instead. A slow modulation can vary the time for a wobble or a chorused echo. Turn the crossfeed up for ping-pong. Push the feedback past the maximum and the clipper limits it, for long, dark, self-oscillating dub delays.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            (
                "left time",
                "The time until the left echo, in seconds. Surge's delay line holds about 5.5 seconds at 48 kHz.",
            ),
            ("right time", "The time until the right echo, in seconds. Not used while linked."),
            (
                "feedback",
                "How much of each echo is fed back into its own side, from -1 to 1. The gain is this value cubed, so 0.5 is a gentle 1/8 and 1 repeats forever. With feedback inverts on, the echoes are inverted below 0, which is a hollower sound. With it off, a feedback below 0 feeds back the same amount as the same value above 0.",
            ),
            (
                "crossfeed",
                "How much of each echo is fed across into the other side, from 0 to 1, cubed like the feedback. With this up and the feedback down, the echoes ping-pong.",
            ),
            (
                "low cut",
                "A high pass on the echoes, in hertz, so each repeat gets thinner. 110 Hz by default. 0 turns it off.",
            ),
            (
                "high cut",
                "A low pass on the echoes, in hertz, so each repeat gets darker. About 2.5 kHz by default. Above half the sample rate, it's off.",
            ),
            (
                "rate",
                "How fast the modulation varies the time, in hertz. A full swing up and down takes two cycles of this.",
            ),
            ("depth", "How far the modulation varies the time, in cents of pitch bend. 0 for none."),
            (
                "channel",
                "Which of the input's channels is echoed: -1 is only the left, 0 is both, and 1 is only the right.",
            ),
            ("mix", "How much echo is in the output, from 0 for only the dry sound to 1 for only the echoes."),
            (
                "width",
                "How wide the echoes are, in dB on their side signal: 0 is unchanged, below 0 is narrower, and above 0 is wider.",
            ),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            (
                "left mode",
                "Tape, where a change of time glides and bends the pitch like a tape delay, or clean, where it jumps to the new time through a short crossfade.",
            ),
            ("right mode", "The same for the right side. Not used while linked."),
            (
                "linked",
                "When on, the right side follows the left's time and mode, like Surge with its right time switched off.",
            ),
            (
                "clipping",
                "What the feedback passes through: off (beware, it can run away), a soft cubic clip, a tanh clip, a hard clip at full scale, or a hard clip 18 dB above it.",
            ),
            (
                "feedback inverts",
                "When on, a feedback below 0 inverts the echoes, like Surge's feedback extended to bipolar. When off, like Surge's plain feedback, it feeds back its absolute value and the sign is ignored.",
            ),
        ],
    },
    About {
        name: "chorus (Surge XT)",
        text: "Four voices read one short delay, each swept by its own slow triangle LFO and spread across the stereo field, for the classic shimmering, widening chorus of Surge XT. It sums its input to mono and makes its stereo from the voices.\n\nFeedback thickens it towards the ringing of a flanger, and a low and high cut shape what the voices add. With a short time and high feedback it sounds metallic. For many more voices, use CalmSynth's own chorus.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            (
                "time",
                "The delay that the voices sweep around, in seconds: a few milliseconds is a chorus, and under one millisecond is a flanger.",
            ),
            ("rate", "How fast the voices sweep, in hertz."),
            ("depth", "How far the voices sweep, from 0 to 1, as a fraction of the time."),
            (
                "feedback",
                "How much of the voices is fed back into the delay, from 0 to 1. Higher values make the sound ring and thicken.",
            ),
            ("low cut", "A high pass on the voices, in hertz. 55 Hz by default. 0 turns it off."),
            (
                "high cut",
                "A low pass on the voices, in hertz. 3520 Hz by default. Above half the sample rate, it's off.",
            ),
            (
                "mix",
                "How much of the voices is in the output, from 0 for only the dry sound to 1 for only the voices. 1 by default.",
            ),
            (
                "width",
                "How wide the voices are, in dB on their side signal: 0 is unchanged, below 0 is narrower, and above 0 is wider.",
            ),
        ],
        outputs: &[("audio", "The chorused sound.")],
        settings: &[],
    },
    About {
        name: "flanger (Surge XT)",
        text: "It's Surge XT's unusual flanger: up to four combs, each tuned to a pitch, a spacing in semitones apart, and each swept by an LFO. It makes jet-plane whooshes and metallic swirls, and with feedback, ringing, resonant chords.\n\nIn its arpeggiated modes the combs play one after another, stepping through the chord at the LFO's rate. With only the combs and the spacing turned up, it makes strange pitched echoes. For a plain single-delay flanger, CalmSynth's own flanger is simpler.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            (
                "rate",
                "How fast the combs sweep, in hertz. In the arpeggiated modes, how fast they step from one to the next.",
            ),
            ("depth", "How far the combs sweep, from 0 to 1."),
            (
                "voices",
                "How many combs play, from 1 to 4. Between whole numbers, the last comb plays at partial level. Not used in the arpeggiated modes, where all four play one after another.",
            ),
            ("base pitch", "The first comb's pitch, in hertz: the note the flanging rings at. Middle C by default."),
            (
                "spacing",
                "How far apart the combs are tuned, in semitones: 0 puts them all on the base pitch, and 7 makes a stack of fifths.",
            ),
            ("feedback", "How much the combs ring, from 0 to 1."),
            ("damping", "How much the feedback is damped, from 0 to 1."),
            ("width", "How wide the sound is, in dB on its side signal."),
            (
                "mix",
                "How loud the combs are, from -1 to 1. Below 0 they are inverted, which is a hollower flange. 0.8 by default.",
            ),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[
            (
                "mode",
                "Dry and combs, the classic flanger. Combs only, a vibrato. Or either of these with the combs arpeggiated, playing one after another.",
            ),
            (
                "wave",
                "The shape of the sweep: sine, triangle, sawtooth, a smooth random noise, sample and hold, or square.",
            ),
        ],
    },
    About {
        name: "phaser (Surge XT)",
        text: "It sweeps a chain of up to sixteen all-pass filters with an LFO and mixes them with the dry sound, so that notches move through the spectrum for the classic swirling, whooshing phaser sound. This is Surge XT's phaser.\n\nMore stages make more notches. Feedback sharpens them into a ringing, resonant sweep. Spread moves them apart. The LFO has seven waves, including noise and sample and hold, and can be stopped to keep the notches where you set them.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("center", "The position of the notches, from -1 to 1: two octaves down to two octaves up."),
            (
                "feedback",
                "How much the stages are fed back, from -1 to 1. The further from 0, the sharper and more resonant the notches. Below 0 the peaks and notches swap.",
            ),
            ("sharpness", "How narrow each stage's phase sweep is, from -1 to 1."),
            ("rate", "How fast the LFO sweeps, in hertz. Not used while the rate is off."),
            ("depth", "How far the LFO sweeps the notches, from 0 to 1. 0 by default: turn it up to hear the sweep."),
            (
                "stereo",
                "How far apart the left and right sweeps are, from 0 for in phase to 1 for a quarter of a cycle apart.",
            ),
            ("mix", "How much of the phased sound is in the output, from 0 to 1. 0.5 gives the deepest notches."),
            ("width", "How wide the phased sound is, in dB on its side signal."),
            ("spread", "How far apart the stages' notches are, from 0 to 1. Not used in legacy mode."),
            (
                "tone",
                "A tone filter on the phased sound, from -1 to 1. Below 0, a low pass darkens it. Above 0, a high pass thins it. Even at 0 it gently rolls off the highs above 5 kHz. Not used while the tone filter is off.",
            ),
            ("phase", "The LFO's position, from 0 to 1 of its cycle, while the rate is off."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[
            (
                "stages",
                "How many all-pass stages per channel, from 2 to 16, where more stages make more notches. Or 1, which is Surge's legacy mode: a single stage swept wide.",
            ),
            ("wave", "The LFO's shape: sine, triangle, ramp, saw, square, a smooth random noise, or sample and hold."),
            (
                "rate off",
                "When on, the LFO stays at the position set by the phase input, for a fixed phaser tone you can sweep yourself. It's on by default, like a new phaser in Surge. Turn it off and turn the depth up to hear the LFO sweep.",
            ),
            (
                "tone filter",
                "Whether the tone filter is on. It's off by default, which leaves the phased sound unfiltered.",
            ),
        ],
    },
    About {
        name: "rotary speaker (Surge XT)",
        text: "It's a Leslie cabinet, Surge XT's rotary speaker. The sound is summed to mono and split at 800 Hz. Above that, a spinning horn bends its pitch as the horn moves towards and away from you, and changes its level as the horn turns. Between 200 and 800 Hz a slower rotor changes the level. Below 200 Hz the sound passes through unchanged.\n\nBefore all that, the drive can push the sound through one of eight waveshapers, like an overdriven organ amp. A slow rate is the chorale setting, and a fast rate is the tremolo.",
        inputs: &[
            ("audio", "The sound to be spun."),
            (
                "horn rate",
                "How fast the horn spins, in hertz: under 1 is a slow chorale, and 6 or 7 is a fast tremolo.",
            ),
            (
                "doppler",
                "How much the horn's movement towards and away from you bends the pitch, from 0 to 1. 0 by default: turn it up to hear the horn.",
            ),
            ("tremolo", "How much the horn's rotation changes the level, from 0 to 1. 0 by default."),
            (
                "rotor rate",
                "How fast the low rotor turns, as a fraction of the horn's rate, from 0 to 2: 0.7 is about the same as a real cabinet.",
            ),
            ("drive", "How hard the sound is driven into the waveshaper, from 0 to 1, while the drive is on."),
            ("width", "How wide the spinning sound is, in dB on its side signal."),
            (
                "mix",
                "How much of the cabinet is in the output, from 0 for only the dry sound to 1. One third by default.",
            ),
        ],
        outputs: &[("audio", "The spun sound.")],
        settings: &[
            (
                "model",
                "Which waveshaper the drive goes through: soft, hard, asymmetric, sine, digital, OJD, full wave, or fuzz soft clip.",
            ),
            (
                "drive on",
                "Whether the sound is driven through the waveshaper at all. It's off by default, which leaves the sound clean.",
            ),
        ],
    },
    About {
        name: "floaty delay (Surge XT)",
        text: "Its read head can play faster, slower, or backwards, which makes it a dreamy, drifting delay. This is Surge XT's Floaty Delay. A sine and two smooth noises modulate the time and a filter on the input, and the repeats are darkened and softly clipped on each pass.\n\nIt makes tape-like wow and flutter, octave-up or reversed echoes, and hazy, floating ambience. Surge's effect was inspired by Daniel Arena's REAPER JS plug-in.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time until the echo, in seconds, from 0.02 to 8."),
            (
                "playrate",
                "How fast the echoes play back, from -5 to 5: 1 is the original speed, 2 is an octave up, 0.5 is an octave down, and below 0 is backwards.",
            ),
            ("feedback", "How much of each echo is fed back, from 0 to 1."),
            (
                "cutoff",
                "A low pass on what goes into the delay, in hertz. The repeats are filtered too, two and a half octaves above it. 440 Hz by default.",
            ),
            ("resonance", "How much the input filter rings at its cutoff, from 0 to 1."),
            ("warp rate", "How fast the warp modulation moves, in hertz."),
            ("warp width", "How different the warp modulation is on the left and right, from 0 for the same to 1."),
            ("pitch depth", "How far the warp moves the time, which bends the echoes' pitch, from 0 to 1."),
            ("filter depth", "How far the warp moves the input filter's cutoff, from 0 to 1."),
            ("low cut", "A high pass on the echoes, in hertz. 13.75 Hz by default, which does almost nothing."),
            (
                "mix",
                "How much echo is in the output, from 0 for only the dry sound to 1 for only the echoes. 0.3 by default.",
            ),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[],
    },
    About {
        name: "ensemble (Surge XT)",
        text: "It's the lush, shimmering chorus of the string machines, ported directly from Surge XT's Ensemble: three short delays shared between left and right, each swept by two sine LFOs. The delays are a model by Jatin Chowdhury of the bucket-brigade (BBD) chips those machines used, with their gritty saturation and dark filtering. You can choose a clean digital delay instead.\n\nIt's the classic way to turn a plain saw into a string ensemble, and it's also a warm, wide, vintage chorus.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            (
                "anti-alias filter",
                "How bright the sound going into the delays is, in hertz. It opens and closes with the clock, like a real bucket brigade's. 6 kHz by default.",
            ),
            ("rate 1", "How fast the slow LFO sweeps the delays, in hertz."),
            ("depth 1", "How far the slow LFO sweeps them, from 0 to 1."),
            ("rate 2", "How fast the fast LFO sweeps the delays, in hertz."),
            ("depth 2", "How far the fast LFO sweeps them, from 0 to 1."),
            (
                "clock",
                "The bucket brigade's clock, in kHz, from 1.5 to 100. Lower is a longer delay, darker and grittier. Higher is shorter and cleaner.",
            ),
            ("saturation", "How much of the bucket brigade's saturation is applied, from 0 to 1."),
            ("feedback", "How much of the delays is fed back, from 0 to 1, for a more resonant, flanging sound."),
            ("width", "How wide the ensemble is, from -1 for swapped sides, through 0 for mono, to 1 for unchanged."),
            (
                "mix",
                "How much of the ensemble is in the output, from 0 for only the dry sound to 1 for only the ensemble. 1 by default.",
            ),
            (
                "reconstruction filter",
                "A low pass on the output of the delays, in hertz, like the one on the real chips' outputs. 6 kHz by default. Above half the sample rate, it's off.",
            ),
        ],
        outputs: &[("audio", "The thickened sound.")],
        settings: &[(
            "type",
            "Which delay: a clean digital delay, or a bucket brigade of 128 to 4096 stages. More stages make the delay longer and darker at a given clock.",
        )],
    },
    About {
        name: "tape (Surge XT)",
        text: "It's Jatin Chowdhury's CHOW Tape Model, ported directly from Surge XT, in three sections that can each be switched off.\n\nHysteresis is the tape's magnetism, solved from the physical equations: a warm, rounded saturation that thickens the low end and softens transients, with a tone tilt before it. Loss is the playback head, which dulls the highs more when the tape is slower and the gap is wider, and adds a head bump in the bass. Degrade wears the tape out: intermittent dropouts, hiss, duller highs, and random changes of level.\n\nIt has no wow or flutter. For those, use CalmSynth's own tape.",
        inputs: &[
            ("audio", "The sound to be put on tape."),
            ("drive", "How hard the tape is driven, from 0 to 1: more drive gives more saturation."),
            (
                "saturation",
                "How early the tape saturates, from 0 to 1: higher values saturate at lower levels, which sounds more squashed and dense.",
            ),
            (
                "bias",
                "The tape's bias, from 0 to 1: low bias gives a grittier, more distorted sound, and high bias gives a cleaner one.",
            ),
            (
                "tone",
                "A tilt before the tape, from -1 to 1: positive boosts the treble and cuts the bass, and negative does the opposite, by up to 18 dB around 800 Hz.",
            ),
            ("speed", "The tape's speed, in inches per second, from 1 to 30: slower tape loses more of the highs."),
            (
                "gap",
                "The playback head's gap, in microns, from 1 to 50: wider dulls the highs and moves the head bump down.",
            ),
            (
                "spacing",
                "How far the tape is from the head, in microns, from 0.1 to 20: further dulls the highs steeply.",
            ),
            ("thickness", "How thick the tape is, in microns, from 0.1 to 50: thicker dulls the highs gently."),
            (
                "depth",
                "How deep the degrade goes, from 0 to 1: the strength of the dropouts and, together with the amount, the hiss.",
            ),
            ("amount", "How much degrade, from 0 to 1: more hiss, duller highs, and more frequent dropouts."),
            (
                "variance",
                "How much the degrade varies at random, from 0 to 1: it randomizes the dullness, the level, and the timing of the dropouts.",
            ),
            ("mix", "How much of the tape is in the output, from 0 for only the dry sound to 1 for only the tape."),
        ],
        outputs: &[("audio", "The sound through the tape.")],
        settings: &[
            ("hysteresis", "Whether the hysteresis section is on: the tape's saturation and the tone before it."),
            (
                "solver",
                "How the hysteresis is solved. RK2 uses the least CPU, and RK4 is the usual choice. NR4 and NR8 are Newton-Raphson, which is more accurate and uses more CPU. Each sounds slightly different when driven.",
            ),
            ("loss", "Whether the loss section is on: the playback head's dulling and head bump."),
            (
                "degrade",
                "Whether the degrade section is on: the dropouts, hiss, and wear. When on, it slightly dulls the very top even at a depth of 0, like Surge's.",
            ),
        ],
    },
    About {
        name: "chow (Surge XT)",
        text: "It flattens one side of the wave where it passes the threshold, by the ratio. That is a compressor with no attack or release, which makes it a distortion. This is Surge XT's CHOW, Jatin Chowdhury's \"truculent\" distortion. Flip chooses which side.\n\nBecause only one side is squashed, the result is asymmetric and buzzy, and rich in even harmonics. It's aggressive when pushed, or adds a little asymmetry with a high threshold. Its threshold acts about 12 dB higher than it reads, the same as in Surge.",
        inputs: &[
            ("audio", "The sound to be squashed."),
            (
                "threshold",
                "Where the squashing starts, in dB from -96 to 0: lower is more distorted. It acts about 12 dB higher than it reads, the same as in Surge.",
            ),
            ("ratio", "How hard the wave is squashed past the threshold, from 1 for not at all to 20 for nearly flat."),
            (
                "mix",
                "How much of the effect is in the output, from 0 for only the dry sound to 1 for only the squashed sound.",
            ),
        ],
        outputs: &[("audio", "The squashed sound.")],
        settings: &[("flip", "Whether it squashes the negative side of the wave instead of the positive.")],
    },
    About {
        name: "resonator (Surge XT)",
        text: "It's three resonant filters in parallel, ported directly from Surge XT's Resonator. Before the filters, a waveshaper distorts the sound slightly more on one side of the wave than the other, like the Polymoog's power supply did. Each band resonates at its own frequency, and the mode sets whether the bands are low pass, band pass, or high pass.\n\nIt gives a sound the hollow, vocal resonance of a body or a formant. On drums and plucks it brings out three pitched tones, and when you sweep it, it sounds like speech. In Surge XT the bands are limited to a low, a middle and a high range. Here every band covers 60 Hz to 7.5 kHz unless you switch its range back to Surge XT's.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            (
                "frequency #",
                "The band's resonant frequency, in hertz, from 60 Hz to 7.5 kHz. By default, band 1 is at 150 Hz, band 2 is at 700 Hz, and band 3 is at 3.5 kHz.",
            ),
            ("resonance #", "How sharply the band resonates, from 0 to 1. The mode stops it from self-oscillating."),
            ("gain #", "The band's level, as a multiplier. The default of 0.5 is -6 dB, and 0 silences the band."),
            ("gain", "The level of the filtered sound, in dB."),
            (
                "mix",
                "How much of the filtered sound you hear, from 0 for only the input sound to 1 for only the bands.",
            ),
        ],
        outputs: &[("audio", "The sound after the resonant bands.")],
        settings: &[
            (
                "mode",
                "The type of filter each band is. Low pass keeps what is below each frequency, with a peak at the frequency. Band pass keeps only what is around each frequency. Band pass + notch is the same as band pass but with the middle band inverted, so it cuts a notch where it overlaps the others. High pass keeps what is above each frequency. This is Surge XT's Mode. The default is band pass.",
            ),
            (
                "frequency 1 extended",
                "When on, frequency 1 covers 60 Hz to 7.5 kHz, like Surge XT's extended range. When off, it is limited to its own band, 60 to 300 Hz, no matter how far it is modulated.",
            ),
            ("frequency 2 extended", "The same for frequency 2. Its own band is 300 to 1,500 Hz."),
            ("frequency 3 extended", "The same for frequency 3. Its own band is 1,500 to 7,500 Hz."),
            (
                "resonance 1 extended",
                "When on, modulation can push resonance 1 outside 0 to 1, like Surge XT's extended range. When off, it is clamped to 0 and 1.",
            ),
            ("resonance 2 extended", "The same for resonance 2."),
            ("resonance 3 extended", "The same for resonance 3."),
        ],
    },
    About {
        name: "combulator (Surge XT)",
        text: "It's three comb filters in parallel, ported directly from Surge XT's Combulator. Each comb is a short delay with feedback, so it resonates at its frequency and at every harmonic of it. The second and third combs are tuned relative to the first and panned apart.\n\nIt turns any sound, even a drum or a burst of noise, into a pitched, metallic or plucked chord, from a gentle shimmer to a buzzing drone. With extra noise, the combs are also driven by noise that follows the level of the sound, so even a quiet, dull input makes them resonate.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            (
                "extra noise",
                "How much noise is mixed into the combs, from 0 to 1. The noise is as loud as the input sound and follows its level, so the combs only resonate from it while the sound plays.",
            ),
            ("frequency 1", "The first comb's frequency, in hertz. The default is C4. This is Surge XT's Center."),
            (
                "offset #",
                "How far the comb is tuned from the first comb, in semitones. By default the two are a quarter of a semitone above and below, which gives a slow beating chorus.",
            ),
            ("frequency #", "The comb's frequency, in hertz, when it is set to absolute."),
            (
                "feedback",
                "How long and loud the combs resonate, from -1 to 1. Negative feedback sounds an octave lower and more hollow, with only the odd harmonics.",
            ),
            (
                "tone",
                "Below 0 the sound gets darker, because a low pass closes. Above 0 it gets brighter, because a high pass rises. At 0 nothing is filtered.",
            ),
            ("gain #", "The comb's level, as a multiplier. The default of 0.5 is -6 dB."),
            ("pan #", "The comb's stereo position, from -1 for left to 1 for right. The first comb is in the centre."),
            ("mix", "How much of the combs you hear, from 0 for only the input sound to 1 for only the combs."),
        ],
        outputs: &[("audio", "The sound after the combs.")],
        settings: &[
            (
                "comb # absolute",
                "Whether the comb has its own frequency in hertz instead of an offset from the first comb. This is Surge XT's extended range for Offset 2 and 3.",
            ),
            (
                "tone filter",
                "Whether the tone control is on. When off, its filters are removed from the signal path completely, like switching off Tone in Surge XT.",
            ),
        ],
    },
    About {
        name: "vocoder (Surge XT)",
        text: "It's Surge XT's vocoder, ported directly. It splits its input sound, the carrier, into up to 20 bands. It then makes each band as loud as the same band of a second sound, the modulator. Talk or sing into the modulator input and play a bright pad or saw through the audio input, and the pad speaks.\n\nEach band is a narrow band pass, and the bands are spaced evenly in pitch from the min frequency to the max frequency. CalmSynth's own vocoder is a different design. This one is Surge XT's, so imported Surge XT patches sound the same.",
        inputs: &[
            (
                "audio",
                "The carrier: the sound to be shaped. A bright, steady sound works best, such as a saw or a noisy pad.",
            ),
            (
                "modulator",
                "The modulator. Its loudness in each band shapes the carrier. Use a voice, drums, or anything with a changing spectrum. With nothing connected here, the vocoder is silent at a mix of 1.",
            ),
            ("gain", "How much the modulator is boosted or cut before it is measured, in dB."),
            (
                "gate",
                "The level below which a band of the modulator is treated as silence, in dB below the gain. -96 lets everything through. Raise it to stop background hiss from opening the bands.",
            ),
            (
                "env follow",
                "How fast each band follows the modulator, from 0 for smooth and slow to 1 for quick and crisp.",
            ),
            ("Q", "How narrow the bands are, from -1 for wider and smoother to 1 for narrower and more resonant."),
            ("min frequency", "The lowest band's frequency, in hertz. The default is 180 Hz."),
            ("max frequency", "The highest band's frequency, in hertz. The default is 7.5 kHz."),
            (
                "range",
                "How much wider (up to 1) or narrower (down to -1) the modulator's bands are spaced than the carrier's. Away from 0, the modulator's spectrum is stretched or squeezed onto the carrier, which shifts the voice's formants.",
            ),
            (
                "center",
                "Moves the modulator's bands up (towards 1) or down (towards -1) relative to the carrier's, which shifts the voice's formants.",
            ),
            (
                "mix",
                "How much of the vocoded sound you hear, from 0 for only the carrier to 1 for only the vocoded sound.",
            ),
        ],
        outputs: &[("audio", "The vocoded sound.")],
        settings: &[
            (
                "bands",
                "How many bands, from 4 to 20, in steps of four. Fewer bands sound cruder and more robotic. More bands sound clearer.",
            ),
            (
                "modulator input",
                "Which channels of the modulator are measured. Mono sums both channels. Left or right uses one channel. Stereo measures each channel separately and applies it to the same channel of the carrier.",
            ),
        ],
    },
    About {
        name: "convolution (Surge XT)",
        text: "It's Surge XT's convolution effect, ported directly. It plays the sound through an impulse response: a WAV file recorded from a room, a hall, a cabinet, or anything struck once. The sound then takes on the character of that space or object. It adds no latency.\n\nIts special feature is how it can change the response. You can stretch or shrink it, trim its start, or reverse it for a swelling, reversed reverb. You can then tilt it brighter or darker and cut its lows and highs. With no response loaded, the sound passes through unchanged. CalmSynth's convolver is the simpler alternative. This one is Surge XT's, so imported Surge XT patches sound the same.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            (
                "pre-delay",
                "The delay before the response begins, in seconds, up to 1. Once a pre-delay has been set, the convolved sound is slightly darker above about 11 kHz, the same as in Surge XT.",
            ),
            (
                "tilt center",
                "The frequency the tilt pivots around, in hertz. Frequencies below it are cut and those above it are boosted, or the opposite. It only has an effect when the tilt setting is on.",
            ),
            (
                "tilt slope",
                "How strong the tilt is, in dB, from -12 to 12. At 6, the top is 6 dB louder and the bottom is 6 dB quieter. Negative values make the sound darker.",
            ),
            (
                "low cut",
                "A high pass on the convolved sound, in hertz. It only has an effect when the low cut on setting is on.",
            ),
            (
                "high cut",
                "A low pass on the convolved sound, in hertz. It only has an effect when the high cut on setting is on.",
            ),
            (
                "mix",
                "How much of the convolved sound you hear, from 0 for only the dry sound to 1 for only the convolved sound.",
            ),
        ],
        outputs: &[("audio", "The convolved sound.")],
        settings: &[
            (
                "sample",
                "The impulse response, a WAV file. A mono file plays on both channels. A stereo file plays each of its channels on the matching side.",
            ),
            (
                "embedded",
                "Whether the response is saved inside the patch, so the patch still has it when moved to another computer.",
            ),
            (
                "size",
                "How much the response is stretched, from 0.5 for half as long and higher in pitch to 2 for twice as long and lower in pitch. 1 leaves it unchanged.",
            ),
            (
                "start",
                "How much of the response is cut from its start, from 0 to 0.9 of its length. With reverse on, it is cut from the end instead.",
            ),
            (
                "reverse",
                "Whether the response is reversed from the reverse point onwards, so the tail swells up instead of fading away.",
            ),
            (
                "reverse from",
                "Where the reversed part begins, from 0 for the whole response reversed to 0.5 for only the second half.",
            ),
            ("tilt", "Whether the tilt is applied."),
            ("low cut on", "Whether the low cut is applied."),
            ("high cut on", "Whether the high cut is applied."),
        ],
    },
    About {
        name: "probe",
        text: "It passes a signal through unchanged and speaks what it measures: the last value, the mean, the lowest and highest, the peak or RMS level in decibels, or the value read as a note or as hertz. It speaks once, at regular intervals, or every time its trigger opens. Use it to check what a patch is doing without having to listen, for example how loud a sound is or how far an LFO reaches.\n\nIt does not detect pitch. Note and frequency read the signal's value as a pitch. So probe a pitch signal, such as the note module's pitch, and not the sound of an oscillator.\n\nAs a per-voice module, it reports the most recently pressed note, or every voice. On a source of notes, such as the pitch detector or a sequencer, the latest note is the source's own latest note, not the keyboard's. A new probe inserted into an audio path reads its peak.",
        inputs: &[
            ("audio", "The signal to be measured. It passes through unchanged."),
            (
                "trigger",
                "When the probe is set to speak at trigger, it speaks a reading each time this gate opens, covering everything since the last reading. When it is set to speak once or every interval, the gate opening restarts it, like a new note does, so its windup counts from that moment. When this is connected directly from a source's gate, such as the pitch detector's or a sequencer's, every new note counts as an opening, even with no gap before it.",
            ),
        ],
        outputs: &[("audio", "The signal, unchanged.")],
        settings: &[
            (
                "reads",
                "What it measures. Value is the latest value. Mean is the average. Range is the lowest and highest. Peak is the loudest point and RMS is the average loudness, both in decibels. Note is the nearest note and how many cents off it is. Frequency is in hertz.",
            ),
            (
                "when",
                "When it speaks. Once speaks one reading after its windup. Every interval speaks repeatedly. At trigger speaks every time its trigger opens.",
            ),
            (
                "windup",
                "How long it waits after a note starts before its first reading, in seconds, so the note's attack doesn't affect the reading.",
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
        text: "It plays a loop of steps while a key is held, one note at a time. Each step is a note, a rest, or a glide. Its pitches are relative to the key you're holding, so the pattern transposes as you play, or relative to a fixed key.\n\nConnect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys. You can also use them anywhere else a signal can go.\n\nIts step length is in beats and always follows the host's tempo. It can restart from its first step every time you press a key with no others held, or lock to the host so its steps land on the song's beats and bars. A key pressed in the middle of a step sets the root for the next step, not the current one. You add and remove steps the same way as an MSEG's points. Their semitones can't be modulated yet.",
        inputs: &[
            (
                "step length",
                "How long each step is, in beats of the host's tempo. The default is 0.25, a sixteenth note.",
            ),
            (
                "gate length",
                "How much of its step a note sounds for, from 0 to 1. The default is 0.5. At 1 the notes join with no gap, but each is still a separate note.",
            ),
        ],
        outputs: &[
            (
                "pitch",
                "The note's pitch, in semitones from the A at 440 Hz: the root plus the step's semitones. It keeps its last value during a rest.",
            ),
            (
                "gate",
                "While a note sounds, the note's number: 1 for the first, 2 for the next, and so on. A glide keeps the number of the note it ties from. It is 0 between notes.",
            ),
            ("velocity", "The held key's velocity multiplied by the step's velocity."),
        ],
        settings: &[
            ("steps", "How many steps the loop has, from 1 to 64. A new step copies the last one."),
            (
                "timing",
                "When it plays. From the first key restarts it from the beginning every time you press a key with no others held. With the host aligns it with the host's song while the song plays, so its notes land on the host's beats and bars no matter when you press a key. While the song is stopped, it plays from the first key.",
            ),
            (
                "root",
                "What the steps' semitones are relative to: the most recently held key, so the pattern follows your playing, or a fixed key.",
            ),
            ("root key", "The fixed root, as a MIDI key number: 60 is middle C."),
            (
                "step # kind",
                "What the step does. A note starts a new note. A rest is silent. A glide ties the previous note into this step at this step's pitch. After a rest, a glide starts a note.",
            ),
            ("step # semitones", "The step's pitch, in semitones from the root, from -48 to 48."),
            (
                "step # velocity",
                "The step's velocity, from 0 to 1, multiplied by the held key's velocity. Use it for accents.",
            ),
        ],
    },
    About {
        name: "polyphonic sequencer",
        text: "It plays a loop of notes, each with its own start, length, pitch, and velocity. Notes that overlap play at the same time, so it can play chords and overlapping lines, which the step sequencer can't because it plays one note at a time. It plays while a key is held, and its pitches are relative to that key or to a fixed key.\n\nEach note plays on its own channel, so everything you connect after it is copied for each note, the same as for each held key. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys.\n\nImport MIDI clip fills it from a MIDI file and keeps the timing. Like the step sequencer, it can restart from the start of the loop when you press a key with no others held, or lock to the host's song.",
        inputs: &[],
        outputs: &[
            ("pitch", "The note's pitch, in semitones from the A at 440 Hz: the root plus the note's semitones."),
            (
                "gate",
                "While a note sounds, the note's number. Numbers are counted across all channels in the order the notes start, and keep counting on every pass through the loop. It is 0 between notes.",
            ),
            ("velocity", "The held key's velocity multiplied by the note's velocity."),
        ],
        settings: &[
            (
                "loop length",
                "How long the loop is, in beats of the host's tempo, from 0.25 to 1024. A note that runs past the end continues into the start of the next pass.",
            ),
            ("notes", "How many notes there are, from 1 to 1024. A new note copies the last one, a beat later."),
            (
                "timing",
                "When it plays. From the first key restarts it from the beginning every time you press a key with no others held. With the host aligns it with the host's song while the song plays, so its notes land on the host's beats and bars no matter when you press a key. While the song is stopped, it plays from the first key.",
            ),
            (
                "root",
                "What the notes' semitones are relative to: the most recently held key, so the pattern follows your playing, or a fixed key, which is what an imported clip uses.",
            ),
            ("root key", "The fixed root, as a MIDI key number: 60 is middle C."),
            ("note # start", "Where the note starts in the loop, in beats from the start of the loop."),
            ("note # length", "How long the note sounds, in beats."),
            ("note # semitones", "The note's pitch, in semitones from the root."),
            ("note # velocity", "The note's velocity, from 0 to 1, multiplied by the held key's velocity."),
        ],
    },
    About {
        name: "pitch detector",
        text: "Listens to a sound and plays notes from its pitch, so you can sing or play an instrument into a synth. Connect a sound to its audio input, often the host input, and connect its pitch, gate, and velocity to a note module's inputs. That group of voices then plays what you sing instead of the keys.\n\nIt is made for one voice or instrument at a time. It finds a single pitch, so a chord produces one of its notes, or none.\n\nA note only plays while the sound is loud enough and pitched. The threshold is a gate on the level: below it, nothing plays. The clarity input sets how pitched the sound must be. A steady sung vowel scores near 1, while breath, noise, and most consonants score low, so they never play notes, even above the threshold. When the sound stops being both loud and pitched, the note ends after the hold time. A short hold ends notes quickly. A longer one bridges short gaps, such as a consonant in the middle of a phrase.\n\nIn continuous mode, one note lasts the whole phrase, and its pitch follows the sound exactly, including slides and vibrato. In notes mode, the pitch snaps to the nearest semitone, and each new semitone is a new note. The sound has to stay more than 0.6 of a semitone away from the note for the settle time before a new note begins, so vibrato around a note doesn't trigger new ones.\n\nWith transients on, a sudden rise in level starts a new note even on the same pitch. So each syllable you sing on one pitch is a separate note, and an envelope restarts for each.\n\nThe pitch has a small delay, about 1 divided by the lowest frequency: 17 ms at the default of 60 Hz. Raise the lowest to the bottom of your voice for a quicker response.\n\nThe clarity output is useful on its own as a modulation source, for example to open a filter as you move from breath to a sung tone.",
        inputs: &[
            ("audio", "The sound to listen to. A stereo sound is measured as the average of its two channels."),
            (
                "threshold",
                "The gate's level, in dB. Notes only play above it. The gate closes again 6 dB below it, so it doesn't flicker at the edge.",
            ),
            (
                "clarity",
                "How pitched the sound must be to play, from 0 to 1. Raise it if noise or breath play notes. Lower it if a rough or breathy voice drops out.",
            ),
            ("hold", "How long a note keeps sounding after the sound stops being loud and pitched, in seconds."),
            (
                "settle",
                "In notes mode, how long the sound must stay on a new semitone before it becomes a new note, in seconds.",
            ),
            (
                "sensitivity",
                "With transients on, how small a rise in level starts a new note, from 0 to 1. At 0 only sharp attacks do. At 1, even gentle ones do.",
            ),
        ],
        outputs: &[
            (
                "pitch",
                "The note's pitch, in semitones from the A at 440 Hz, the same as the sequencers output it. Connect it to a note module's pitch in.",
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
        text: "It plays the keys you hold one at a time, one per step, in time with the host. It goes through them in the order you pressed them, and plays every key at one octave before moving up to the next octave. It can go forward, back, or forward and back, with the end notes played once or twice. It can't order the keys by pitch yet, except in its pedal, chord, and lowest modes. Off plays the keys as you hold them, unchanged.\n\nA pattern of up to sixteen steps can skip steps to make a rhythm, move each step's note by semitones, and set each step's velocity, and a lowest and highest key let it arpeggiate only part of the keyboard. With keys sound until played, a key you press sounds normally right away until the arpeggiator reaches it, like RMPx's arpeggiator.\n\nEach note sounds for its note length on its own channel, so notes can overlap. If a step returns to a note that is still sounding, the note restarts. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys.",
        inputs: &[
            (
                "step length",
                "How long each step is, in beats of the host's tempo. The default is 0.25, a sixteenth note.",
            ),
            ("note length", "How long each note sounds, in seconds, unless its key is released first."),
            ("lowest key", "The lowest key it plays, as a MIDI key number. Keys below it are not arpeggiated."),
            ("highest key", "The highest key it plays, as a MIDI key number. Keys above it are not arpeggiated."),
            (
                "octaves",
                "How many octaves it covers, from 1 to 4: every key at the first octave, then every key an octave up, and so on.",
            ),
            (
                "pattern",
                "Turns the step pattern on, at 0.5 and above. The pattern has sixteen places and repeats along with the steps. A step that lands on a place that is off plays nothing. If no place is on, it plays the keys as you hold them.",
            ),
            ("step #", "Whether this place in the pattern plays: on at 0.5 and above."),
            (
                "step # semitones",
                "How many semitones this place in the pattern moves its note, up or down, when the pattern is on.",
            ),
            (
                "step # velocity",
                "What this place in the pattern multiplies its note's velocity by, from 0 to 1, when the pattern is on.",
            ),
            (
                "pattern length",
                "How many of the pattern's places it plays before starting the pattern again, from 1 to 16.",
            ),
            (
                "swing",
                "How late every second step comes, from 0 to 1. At 1 it is a third of a step late, a triplet shuffle.",
            ),
            (
                "swing steps",
                "How many steps swing together, from 1 to 8. At 2, the first two steps of every four are longer and the next two shorter, as Tone2 Electra X swings.",
            ),
            (
                "step # slide",
                "Whether this place in the pattern slides, on at 0.5 and above: its note starts at the key and moves evenly to the step's semitones over the step, as Tone2 Electra X's slides do. A step that moves no semitones doesn't slide.",
            ),
            (
                "step # steps",
                "How many steps this place's note sounds, when the pattern is on and it is above 0, in place of the note length: 2 holds it through the next step. At 0 the note length is used.",
            ),
        ],
        outputs: &[
            ("pitch", "The note's pitch, in semitones from the A at 440 Hz: its key plus its octave."),
            (
                "gate",
                "While a note sounds, the note's number: 1 for the first, 2 for the next, and so on. It is 0 between notes.",
            ),
            ("velocity", "The velocity its key was pressed with."),
        ],
        settings: &[
            (
                "mode",
                "The order of the steps. Off plays the keys as you hold them, each as a separate note, as if there were no arpeggiator. Forward plays the keys in the order you pressed them, then repeats. Back plays them in the opposite order. Forward and back goes up and then down, and turns around at the ends without playing them twice. Back and forward starts from the top. The ends twice modes play each end note twice as they turn around. Pedal up plays the lowest key between each of the others, going up through them by pitch, and pedal down goes down through them. Chord plays every key at once on each step, and lowest plays only the lowest key. These four play at one octave.",
            ),
            (
                "timing",
                "When it plays. From the first key starts its steps when you press a key with no others held. With the host aligns them with the host's song while it plays, so they land on the host's beats.",
            ),
            (
                "keys sound until played",
                "When on, a key sounds normally from the moment you press it until the arpeggiator first reaches it at its own octave. There it restarts and plays for its note length. When off, a key sounds only when the arpeggiator plays it.",
            ),
            (
                "notes at once",
                "How many notes it can play at once, from 1 to 32. These are its channels. A step that arrives when every channel is in use plays nothing.",
            ),
            (
                "chord",
                "Numbers separated by spaces, up to eight, such as 0 4 7. When set, the arpeggiator plays this chord built on the newest key you hold, in place of the keys held, and walks its notes as it walks keys. Empty plays the keys held.",
            ),
            (
                "chord counts",
                "Whether the chord's numbers are semitones, steps of the C major scale, or steps of Electra's triads. In steps of the scale, 0 2 4 on D plays D, F, and A, and a key off the scale takes the shape of the scale note above it. Electra's triads are the same on the white keys but for B, whose fifth is perfect; the black keys get minor chords, but B flat a major one, so 0 2 4 on B flat plays B flat, D, and F.",
            ),
            (
                "pattern repeats",
                "When on, the default, the pattern begins again after its last step. When off, it is played once each time the arpeggiator starts, and then it is silent until you let go of every key and play again. It needs the pattern on.",
            ),
        ],
    },
    About {
        name: "stack",
        text: "Combines several sources of notes into one. Each source, such as the keys or a sequencer, has a block of inputs: connect its pitch, gate, and velocity there. Every note that starts in any block uses the stack's lowest free channel until it ends, and its pitch is shifted by its block's semitones. Everything after the stack is copied for each channel, and a note's voices play all of them. Three blocks of the keys at 0, 4, and 7 semitones play every key you hold as a major chord. A block for a sequencer next to a block for the keys plays both together.",
        inputs: &[
            ("source # pitch", "The pitch of the block's source, in semitones from the A at 440 Hz."),
            (
                "source # gate",
                "The gate of the block's source: its notes' numbers. The connection here decides which source the block uses.",
            ),
            ("source # velocity", "The velocity of the block's source, from 0 to 1."),
            ("source # pressure", "The pressure of the block's source, from 0 to 1."),
        ],
        outputs: &[
            ("pitch", "The pitch of each note it is playing, with its block's semitones added."),
            ("gate", "Each note's number while it sounds, unchanged from its source."),
            ("velocity", "Each note's velocity."),
            ("pressure", "Each note's pressure."),
        ],
        settings: &[
            ("sources", "How many sources it combines, from 2 to 8. Each is a block of inputs."),
            (
                "notes at once",
                "How many notes it can play at once, from 1 to 128. These are its channels. A note that starts when every channel is in use is dropped. A sequencer's channels are reserved from the start and never freed.",
            ),
            ("source # semitones", "How far the block's notes are shifted, in semitones, from -48 to 48."),
        ],
    },
    About {
        name: "transport",
        text: "It outputs the host's song position as signals: the position in beats, how far through the bar and the beat it is, whether the song is playing, and the tempo. The position stays still while the song is stopped, and the bar follows the host's time signature. Use it to lock an LFO or a sequence to the song, or to change a sound as the song plays.",
        inputs: &[],
        outputs: &[
            (
                "position",
                "The song's position in beats from its start, counted in quarter notes like hosts count them. It stays still while the song is stopped.",
            ),
            (
                "bar phase",
                "How far through the current bar the song is, from 0 at the bar's start to just below 1 at its end, using the host's time signature.",
            ),
            ("beat phase", "How far through the current beat the song is, from 0 to just below 1."),
            ("playing", "1 while the song plays, and 0 while it is stopped."),
            ("tempo", "The host's tempo, in BPM."),
        ],
        settings: &[],
    },
    About {
        name: "MIDI notes",
        text: "The keys the host plays, as notes you can change before they become voices. Everything you connect after it is copied once for every held key. So a function of x + 4 on its pitch, with its range set to any, transposes every key by a major third. A comparator on its pitch multiplied into its gate splits the keyboard. Send the result to the note's inputs to play it. Every patch has one, and it cannot be removed.",
        inputs: &[],
        outputs: &[
            ("pitch", "The key's pitch, in semitones from the A at 440 Hz."),
            (
                "gate",
                "While the key is held, the note's number: 1 for the first note played, 2 for the next, and so on. It is 0 once the key is released. A new number is a new note, so a key played again needs no gap. The same number with a moving pitch is one note gliding.",
            ),
            ("velocity", "How hard the key was pressed, from 0 to 1."),
            ("pressure", "How hard the key is pressed after the note starts, from 0 to 1: polyphonic aftertouch."),
        ],
        settings: &[],
    },
    About {
        name: "note",
        text: "The note being played, as signals: its pitch, gate, velocity, the wheels, and more. Use it to send velocity to a filter's cutoff, the pitch to an effect's time, or the mod wheel anywhere. With notes from MIDI notes connected to its gate in, the voices play those notes instead of the keys, so you can transpose them or let only some of them through first.\n\nIt also has the settings that belong to the whole patch: the bend range, where the mod wheel starts, how random numbers are seeded, and the polyphony settings. Every patch has one, and it cannot be removed.",
        inputs: &[
            (
                "pitch in",
                "The pitch of each incoming note, in semitones from the A at 440 Hz. A held note follows it directly, without a glide, updated every 32 samples. With nothing connected, each note plays at its key.",
            ),
            (
                "gate in",
                "The incoming notes, in the format of MIDI notes' gate: each new whole number is a new note, and 0 releases it. Release hold and the sustain pedal work on them the same as on keys. With nothing connected, the voices play the keys.",
            ),
            (
                "velocity in",
                "How hard each incoming note was pressed, from 0 to 1, read when the note starts. With nothing connected, the key's own velocity is used.",
            ),
            (
                "pressure in",
                "How hard each incoming note is pressed, from 0 to 1. With nothing connected, the key's own pressure is used.",
            ),
        ],
        outputs: &[
            ("velocity", "How hard the key was pressed, from 0 to 1."),
            ("gate", "1 while the key is held, and 0 once it is released."),
            (
                "key",
                "The key played, in whole semitones from the A at 440 Hz. It jumps directly to each new key, even while the pitch glides.",
            ),
            (
                "pitch",
                "The pitch of the note, in semitones from the A at 440 Hz. It glides between keys when glide is on, and bends with the pitch wheel.",
            ),
            (
                "pedal",
                "1 while the sustain pedal is down, 0 when it is up. The pedal already holds every key's release without this. It's for a patch that needs more, such as a damper that follows the pedal.",
            ),
            (
                "mod wheel",
                "The mod wheel's position, from 0 to 1, on any channel. It glides for a few milliseconds to each new position so it doesn't click. For other controllers, use a MIDI controller module.",
            ),
            (
                "pitch bend",
                "The pitch wheel's position, from -1 to 1, with 0 at the centre. Every note already bends by the bend range. This is for sending the wheel somewhere else, such as to a filter.",
            ),
            (
                "aftertouch",
                "How hard the keys are pressed after the notes start, from 0 to 1: channel pressure, the same for every note.",
            ),
            (
                "pressure",
                "How hard this note's own key is pressed after the note starts, from 0 to 1: polyphonic aftertouch. It starts at 0 with each note.",
            ),
            (
                "random",
                "A random number from -1 to 1, chosen when the note starts and kept for its whole length, different for every note.",
            ),
            (
                "random 2",
                "A second random number from -1 to 1, chosen independently of the first, for a second thing to vary randomly.",
            ),
            (
                "order",
                "This note's position among the notes playing when it started: 1 for a note played alone, 2 for one played while another was held, and so on. It stays fixed for the note's length. Use it to spread a chord across the stereo field, or to play each note of a chord differently.",
            ),
            (
                "keys held",
                "How many keys are held right now, the same for every note, changing as keys go down and come up. A chord can grow louder or brighter as it gets bigger.",
            ),
        ],
        settings: &[
            (
                "bend range",
                "How far the pitch wheel bends every note at its extremes, in semitones, from 0 to 48. The default is 2, like on most synthesizers.",
            ),
            (
                "mod wheel at start",
                "The mod wheel's position, from 0 to 1, until the host moves it. The default is 0. A patch imported from Serum uses its preset's position.",
            ),
            (
                "random seed",
                "Where the random numbers come from. By time generates new ones each time the instance is loaded, so they differ between sessions. Fixed generates them from the seed, the same every time.",
            ),
            ("seed", "Which sequence of random numbers a fixed seed produces, a whole number from 0 to 1,000,000."),
            (
                "order counts",
                "What a note's order counts. Held keys counts the keys held down, by hand or by the sustain pedal, so a new phrase starts again at 1 while old notes ring out. Sounding voices counts every note still sounding, including released tails.",
            ),
            (
                "polyphony",
                "How many notes play at once. Mono with glide plays one note legato and glides to each new key. Mono retriggering plays one note and restarts it for each key. Otherwise it is 1 to 64 voices. The default is 16.",
            ),
            (
                "notes held",
                "The maximum number of notes held at once: all, or 1 to 64. A note beyond the limit releases the note that has been held longest, which rings out. For plucks, 1 holds one note and lets the others ring.",
            ),
            (
                "smart glide",
                "How a chord's notes glide from the previous chord. Off: they don't glide. Retargeting pairs each new note with a voice of the last chord so that the voices move as little as possible, and re-pairs them as more notes arrive. Nearest gives each new note the nearest free voice. From the last note glides every note from the pitch of the most recently played note, like Serum's poly portamento.",
            ),
            (
                "chord window",
                "How long after a chord's first note its other notes still count as part of it, in milliseconds.",
            ),
            (
                "glide by",
                "Whether every glide takes the same time (by time), or moves at the same speed (by rate), so a wide interval takes longer.",
            ),
            ("glide time", "How long a glide takes, in seconds."),
            ("glide rate", "How fast a glide moves, in semitones per second."),
            (
                "glide halfway",
                "How far the pitch has moved halfway through a glide, from 0 to 1. 0.5 is a straight line in semitones. Lower values start slowly and finish fast. Higher values start fast and settle slowly.",
            ),
            (
                "glide always",
                "When on, a note played with no key held still glides from the last note's pitch. When off, it starts at its key. Mono retriggering glides only with this on.",
            ),
            (
                "release hold",
                "How long a key's release is delayed, in milliseconds. A note stays held for a short time after its key comes up, so a chord played soon after can glide from it. The default is 0.",
            ),
            (
                "old notes",
                "What happens to earlier notes when a new one starts. Ring out lets them play through their release. Fade out fades every note that isn't held, over the fade time, like most mono synthesizers. As the polyphony suits fades them in a mono patch and lets them ring in a poly one.",
            ),
            (
                "spares",
                "Extra voices beyond the polyphony, from 1 to 32. Released notes ring out in them and stolen notes fade out in them. The default is 8. With more notes ringing than spares, the oldest fades.",
            ),
            (
                "fade time",
                "How long a stolen note takes to fade out, in milliseconds, from 0.1 to 50. The default is 3.",
            ),
            (
                "reuse old voice if key is played again",
                "When on, a key played again while its last note still sounds takes over that note's voice and continues from its current state, like on a synthesizer with one voice per key. It doesn't count as a first note, so anything that restarts only on a first note keeps running. When off, it gets a separate voice and the old note rings out next to it.",
            ),
        ],
    },
    About {
        name: "MIDI controller",
        text: "A MIDI controller as a signal, from 0 to 1: anything your keyboard or controller sends on one controller number, such as a breath controller, an expression pedal, or a knob you've mapped. It glides for a few milliseconds to each new value so it doesn't click. It reads controllers 0 to 31 at 14-bit resolution when the fine values are sent. The mod wheel is already on the note.",
        inputs: &[],
        outputs: &[("value", "The controller's position, from 0 to 1.")],
        settings: &[
            (
                "controller",
                "Which controller number it follows, from 0 to 127: 1 is the mod wheel, 2 is breath, 4 is foot, 7 is volume, 11 is expression, 64 is the sustain pedal, and 74 is brightness.",
            ),
            ("channel", "Which MIDI channel it listens on, 1 to 16, or any."),
        ],
    },
    About {
        name: "summed voices",
        text: "Where all the voices are added together. Everything before it runs once for each note, and everything after it runs once for the whole instrument. So put shared effects such as a reverb after it, where one reverb serves every note.\n\nIt is also a gain: a new patch sets it to 0.25, so four notes together can't exceed full scale. Every patch has one, and it cannot be removed.\n\nSome sound is already a single signal and not one per note: a kit's whole output, such as a piano's soundboard, or a module set to play for all voices. When connected here, it is added once regardless of how many notes are sounding, and the amplitude and dB are applied to it once too. If an envelope shapes the amplitude, that sound follows the newest note's envelope, and is silent between notes. For sound that should continue regardless, connect it to whatever comes after the voice sum instead.",
        inputs: &[
            ("audio", "The sound of each voice."),
            (
                "amplitude",
                "What each voice is multiplied by before they are added. At 0 the voice is silent, so this is where the envelope that shapes each note goes.",
            ),
            (
                "dB",
                "How much louder or quieter each voice is, in decibels, on top of the amplitude. 0 leaves it unchanged. Turn it down to stop chords from getting too loud.",
            ),
        ],
        outputs: &[("audio", "All the voices, added together.")],
        settings: &[],
    },
    About {
        name: "modulation",
        text: "It maps a modulator onto an input linearly, from its minimum when the modulator is at its lowest to its maximum when the modulator is at its highest. It adds to or multiplies the input, depending on how that input normally combines modulation. One is created automatically every time you connect a modulator to a parameter.",
        inputs: &[
            ("signal", "The modulator."),
            ("minimum", "What it outputs when the modulator is at its lowest, in the units of the input it modulates."),
            (
                "maximum",
                "What it outputs when the modulator is at its highest, in the units of the input it modulates.",
            ),
        ],
        outputs: &[("modulation", "The mapped value, which goes to the input being modulated.")],
        settings: &[
            (
                "lowest",
                "The lowest value the modulator usually reaches, read from the modulator when the modulation was created.",
            ),
            (
                "highest",
                "The highest value the modulator usually reaches, read from the modulator when the modulation was created.",
            ),
        ],
    },
    About {
        name: "output",
        text: "The master output: the sound sent to the host. Every patch has exactly one, and it cannot be removed.",
        inputs: &[("audio", "The sound sent to the host.")],
        outputs: &[],
        settings: &[],
    },
    About {
        name: "delay",
        text: "It plays the sound again a set time later, and nothing more: no feedback, no mix, and none of the original. It's a building block and not a finished effect. Use it to build your own feedback loops from other modules, to offset one sound against another, or for flanging and vibrato when its time is modulated. For ready-made echoes, the echo has feedback, filters and a mix built in.\n\nThe delay line is read with cubic interpolation that passes through every sample, so the time can be any length, not only whole samples, and changing it bends the pitch like tape does. It runs per voice when its input is per voice, and adds no latency.",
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
        text: "It's an echo, or feedback delay: the sound, then the sound again after the time, with each repeat a set number of dB quieter than the previous one. The feedback is set in dB per repeat and not as a decay time, because repeats are what you count when you listen to an echo. At -6 each repeat is half as loud as the previous one.\n\nThe low cut, the high cut, and the cross are inside the feedback loop only. So the first echo is the unfiltered sound, and each later echo has passed through them one more time. The repeats get thinner and darker as they fade, like a tape echo, and with the cross turned up they bounce between left and right as a ping pong delay. With saturate on, the feedback can go above 0 dB. The repeats then grow until a soft saturation limits them, so they distort gently instead of running away.\n\nIt's created as a global module, so a patch doesn't silently run an echo for every voice. For many echoes at once, each with its own time and filters, use the supertap.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "The time between repeats, in seconds."),
            (
                "feedback",
                "How much quieter each repeat is than the previous one, in dB. At -6 each is half as loud. At 0 they never fade. With saturate on it can go up to 6, where the repeats grow until the saturation limits them.",
            ),
            (
                "cross",
                "How much of each repeat crosses to the other channel, from 0 to 1. At 0 each channel echoes separately. At 1 every repeat swaps channels, which is ping pong.",
            ),
            ("low cut", "Below this frequency, in hertz, each repeat loses a little more, so the repeats get thinner."),
            ("high cut", "Above this frequency, in hertz, each repeat loses a little more, so the repeats get darker."),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            ("longest", LONGEST),
            (
                "saturate",
                "When on, the feedback passes through a soft saturation and can go above 0 dB, so the repeats build up and distort gently instead of running away.",
            ),
        ],
    },
    About {
        name: "supertap",
        text: "It's a multi-tap delay, based on REAPER's ReaDelay. It has up to 64 taps. Each tap is an echo with its own time, feedback, filters, level and pan. The taps are mixed together in the main output, and each also has its own output. A tap can play backwards, in pieces as long as its time.\n\nSet the lines to one tape and the taps become heads on a single tape, like on a Space Echo. Every head picks up the other heads' repeats, and the echoes build into rhythms that a single echo can't make.\n\nIt differs from the echo in two ways. Its filters shape every echo, including the first. And a tap's filter can be a narrow, resonant band, so its echoes take on the band's pitch, like on an old delay. A reversed tap sounds one piece late unless the module is given some latency, which the host compensates for. The latency setting explains how. It's created as a global module, like the echo.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("dry", "The level of the dry sound in the main output, in dB."),
            (
                "tap # time",
                "This tap's delay time, in seconds: the time to its first echo and between its repeats. When the tap is reversed, it is the length of each piece played backwards.",
            ),
            (
                "tap # feedback",
                "How much quieter each repeat of this tap is than the previous one, in dB. At -6 each is half as loud. At 0 they never fade. With saturate on it can go up to 6. On one tape, the heads' combined feedback is limited so the repeats never grow unless saturate is on.",
            ),
            (
                "tap # cross",
                "How much of each repeat of this tap crosses to the other channel, from 0 to 1. At 1 every repeat swaps channels, which is ping pong.",
            ),
            (
                "tap # low cut",
                "Below this frequency, in hertz, this tap's echoes are thinned, a little more with each repeat. With the filter set to band, this is the band's lower edge.",
            ),
            (
                "tap # high cut",
                "Above this frequency, in hertz, this tap's echoes are darkened, a little more with each repeat. With the filter set to band, this is the band's upper edge.",
            ),
            ("tap # level", "This tap's level, in dB, at its own output and in the main output."),
            (
                "tap # pan",
                "This tap's stereo position, from -1 for left to 1 for right. Panning to one side turns the other side down, so at -1 you hear only the tap's left channel.",
            ),
        ],
        outputs: &[
            ("audio", "The dry sound mixed with every summed tap."),
            ("tap #", "This tap alone, exactly as it's added to the main output: after its filters, level and pan."),
        ],
        settings: &[
            (
                "taps",
                "How many taps there are, from 1 to 64. The default is 2. A new tap copies the last one, an eighth of a second later and panned to the opposite side.",
            ),
            (
                "lines",
                "What the taps read from. Separate gives each tap its own delay line, so the taps are independent echoes in parallel. One tape makes them heads on a single tape. Each head feeds its repeats back onto the tape, so every head picks up every other head's repeats.",
            ),
            ("longest", LONGEST),
            (
                "saturate",
                "When on, the feedback passes through a soft saturation and can go above 0 dB, so the repeats build up and distort gently instead of running away.",
            ),
            (
                "latency",
                "The latency of the whole module, in seconds. The host compensates for it, so you never hear it. The default is 0. It's for reversed taps: a reversed tap whose time is no longer than the latency plays each piece backwards over exactly the stretch of time it came from, so a reversed note sounds where the original note was. A reversed tap's time is limited to the latency. The latency stays as set at any tempo.",
            ),
            (
                "tap # summed",
                "Whether this tap is included in the main output. When off, you hear it only at its own output, so you can send it somewhere else. On one tape, an unsummed head still feeds the tape, so it shapes the rhythm without being heard directly.",
            ),
            (
                "tap # filter",
                "How this tap's cuts filter its echoes. Cuts gently thins the sound below the low cut and darkens it above the high cut. Band keeps a band between them. When the two are close together, they make a narrow, resonant band, so the echoes take on its pitch, like on an old delay.",
            ),
            (
                "tap # reverse",
                "Whether this tap plays backwards, in pieces as long as its time. Each piece is reversed and crossfaded into the next. Its repeats are reversed again, so they alternate between forwards and backwards. A reversed tap uses twice the memory.",
            ),
        ],
    },
    About {
        name: "tape",
        text: "It's a tape machine that records and plays back. It has the warm saturation and soft compression of overdriven tape, the pitch drift of wow and flutter, and the darker, softer top end of slow or worn tape. It also has the head bump, the bass boost that tape heads produce. Turn up the wow and flutter for the wobble of a cassette.\n\nThe saturation is magnetic hysteresis, calculated from its physics with the Jiles-Atherton model, the same way Jatin Chowdhury used it in ChowTape. Lower the bias and the hysteresis gets grittier, with more harmonics. Saturation creates new harmonics, so it runs oversampled, 2x by default, to stop them from aliasing. More oversampling is cleaner and uses more CPU.\n\nSurge XT's Tape is also Chowdhury's model, in Surge XT's version. This one is CalmSynth's own, written from the equations. It has wow and flutter, where Surge XT's has a degrade section with dropouts and hiss, and it adds no tape noise. It has a fraction of a millisecond of latency, which is compensated in the rest of the patch. It's created as a global module.",
        inputs: &[
            ("audio", "The sound recorded to tape."),
            (
                "drive",
                "How hard the sound is recorded. Around 0 dB the tape adds gentle colour. Higher, it saturates and compresses, which rounds the peaks and thickens the sound. Lower, it is nearly clean.",
            ),
            (
                "bias",
                "How the tape is biased, from 0 to 1. High bias is clean and smooth, and saturates softly. Low bias makes the tape's hysteresis audible: grittier, with a lag and roughness on quiet details. 0.5 is a typical machine.",
            ),
            (
                "speed",
                "How fast the tape runs, in inches per second. 30 and 15 are studio speeds, 7.5 is a home or broadcast machine, and 3.75 and 1.875 are cassette and dictation speeds. Slower speeds lose more of the top end for the same spacing, and move the head bump lower.",
            ),
            (
                "spacing",
                "The distance between the playback head and the tape, in micrometres. A larger distance loses more of the top end, and more still at slower speeds, like a worn, dirty, or cheap machine. Near 1 is a machine in good condition. 5 to 10 is dull. At 0, only the loss from the head's gap remains.",
            ),
            (
                "head bump",
                "How much the playback head boosts the bass near its resonant frequency, in dB. That frequency is about 27 Hz at 7.5 inches per second, 55 Hz at 15, and 110 Hz at 30. 0 leaves the bass flat.",
            ),
            (
                "wow",
                "How much the tape's speed drifts slowly, in percent. This bends the pitch up and down by about that much, irregularly. 0.1 is a good studio machine, 0.3 to 1 is a cassette, and more is a warped tape.",
            ),
            ("wow rate", "How quickly the wow drifts, in hertz. Around 0.5 Hz is typical for reels and capstans."),
            (
                "flutter",
                "How much the tape's speed shakes quickly, in percent: a fast, fine wobble in the pitch caused by the machine's rotating parts. 0.05 is a good machine. More gives a gritty, watery shimmer.",
            ),
            ("flutter rate", "How fast the flutter shakes, in hertz, from a few hertz to tens of hertz."),
        ],
        outputs: &[("audio", "The sound played back from tape.")],
        settings: &[(
            "oversampling",
            "How many times the sample rate the tape's saturation runs at, to stop its new harmonics from aliasing. More is cleaner and uses more CPU. The default is 2x.",
        )],
    },
    About {
        name: "chorus",
        text: "It layers up to sixteen copies of the sound on top of it. Each copy is delayed by a time that slowly sweeps back and forth, so the copies drift in and out of tune with each other. Each copy's sweep is a sine wave, spaced evenly around the cycle from the next copy's. The right channel runs a quarter cycle behind the left, which makes it wide.\n\nThe rate spread gives each copy its own rate, so the copies drift past each other and the pattern never quite repeats. With many copies, short delays and the spread turned up, it becomes a micro-delay chorus like Serum's Hyper: the lowest harmonics stay steady while the higher ones come and go in irregular patches. Copies offset in time do that, and detuned oscillators don't.\n\nIt has no feedback and no filters, and it runs per voice when its input does. Surge XT's chorus is four voices on one delay, with feedback and cut filters. Serum's chorus is four taps swept in straight lines, with feedback and a low pass. The unison effect is Serum's Hyper, built the same way as in Serum.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            (
                "delay",
                "The delay time the copies sweep around, in milliseconds. Longer delays sound more like separate players.",
            ),
            ("depth", "How far the delay sweeps in each direction, in milliseconds. More depth gives more detuning."),
            ("mix", MIX),
            (
                "rate spread",
                "How far apart the copies' rates are, from 0 to 1. At 0 they all sweep at the rate and the pattern repeats. Higher values give each copy its own rate around it, so the copies drift past each other and never quite repeat.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("copies", "How many delayed copies play, from 1 to 16. More copies sound richer and smoother.")],
    },
    About {
        name: "flanger",
        text: "It mixes the sound with one copy of itself. The copy is delayed by a few milliseconds, the delay slowly sweeps back and forth, and the copy is fed back into itself. Together they create a comb of notches that sweep up and down: the classic jet-plane whoosh. More feedback sharpens the notches toward a metallic ring. Negative feedback makes different harmonics ring, for a hollower tone. The sweep is a sine wave, and the right channel runs a quarter cycle behind the left, which spreads it across the stereo field.\n\nIt's the chorus's engine with one copy and feedback. Surge XT's flanger tunes up to four combs to a pitch and can step through them as an arpeggio. Serum's flanger sweeps in straight lines, and clips and darkens the sound on the way in. For a flange that stays fixed at a pitch, use the comb filter's flange.",
        inputs: &[
            ("audio", PROCESSED),
            ("rate", SWEEP_RATE),
            ("delay", "The delay time the copy sweeps around, in milliseconds."),
            ("depth", "How far the delay sweeps in each direction, in milliseconds."),
            (
                "feedback",
                "How much of the copy is fed back into itself, from -0.95 to 0.95. More makes the notches sharper and the sound more metallic. Negative values move the notches, for a hollower tone.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "reverb",
        text: "It's CalmSynth's own reverb, dense and smooth: a feedback delay network based on Jean-Marc Jot's design. It has no early reflections, so it sounds more like the tail of a space than its walls. Its echoes drift slowly (the motion), so long tails don't ring at one pitch. The decay is the time to fall by 60 dB. The top decay is a separate time for the high frequencies, so the tail can get darker as it fades, like a real room. With a short decay it smears transients and changes a sound's colour.\n\nIt's global when created, so a patch doesn't silently create a reverb for every voice. See also Surge XT's classic, lush, and spring reverbs and Serum's hall and plate reverbs.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "top decay",
                "How long the highest frequencies last, in seconds. When it's shorter than the decay, the tail gets darker as it fades, like a real room.",
            ),
            (
                "pre-delay",
                "How long, in seconds, before the reverb begins. A little keeps a voice clear of its own room.",
            ),
            (
                "motion",
                "How much the room drifts, from 0 to 1. A little stops long tails from ringing on one note. A lot makes them wobble.",
            ),
            ("mix", "How much reverb you hear, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with reverb added.")],
        settings: &[(
            "size",
            "How big the room is, from 0.25 to 2. Larger rooms spread their echoes further apart. Changing it cuts off any tail that's still playing.",
        )],
    },
    About {
        name: "classic reverb (Surge XT)",
        text: "It feeds sixteen delay lines back into each other through a mixing matrix (a feedback delay network), in four room shapes. This is Surge XT's Reverb 1, which Surge calls its classic. Each shape is a different set of delay line lengths, so each has its own colour, and the size scales them all.\n\nAn EQ on the reverb (a low cut, a band and a high cut) shapes the output. The shape and size are settings rather than inputs, so they can't be swept while it plays. The lush reverb's size can.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "damping",
                "How dark the tail gets as it fades, as a frequency in hertz: lower is darker. 12 kHz by default.",
            ),
            (
                "low cut",
                "A high pass on the reverb, in hertz, so the low end stays dry and clear. 110 Hz by default. 0 turns it off.",
            ),
            ("peak frequency", "Where the EQ's bell is, in hertz. It's two octaves wide."),
            ("peak gain", "How much the bell lifts or cuts the reverb, in dB. 0 leaves it flat."),
            (
                "high cut",
                "A low pass on the reverb, in hertz. By default it's above the range of hearing, so it does nothing.",
            ),
            ("width", "How wide the reverb is: 0 is mono, and 1 leaves it unchanged."),
            ("mix", "How much reverb you hear, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with reverb added.")],
        settings: &[
            ("shape", "Which of the four room shapes to use. Each has its own colour, and type 4 is the longest."),
            ("size", "How big the room is, from 0 to 2. 1 is a medium room. Changing it cuts off any tail."),
        ],
    },
    About {
        name: "lush reverb (Surge XT)",
        text: "It smears the sound with a chain of allpass filters, then sends it around a loop of four blocks. Each block has more allpasses, damping, and a slowly sweeping delay. It builds up densely and smoothly into a soft tail, and the sweeping delays stop long tails from ringing on one pitch. This is Surge XT's Reverb 2.\n\nIts size can be changed while it plays. The decay is the true time to fall by 60 dB. Surge's own reverb rings about 1.67 times as long as its decay value says, so a decay copied by hand from Surge will sound shorter here.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("pre-delay", "How long, in seconds, before the reverb begins."),
            ("size", "How big the room is, from 0.5 to 2. It can be changed while it plays."),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "diffusion",
                "How much the sound is smeared before the tail, from 0 to 1. At 0 you can hear the first echoes separately.",
            ),
            ("buildup", "How quickly the tail thickens, from 0 to 1. At 1 it's dense immediately."),
            (
                "modulation",
                "How far the delays sweep, in seconds, up to 5 ms. A little stops a long tail from ringing on one pitch. A lot makes it waver.",
            ),
            ("damping", "How dark the tail gets, as a frequency in hertz. Lower is darker."),
            (
                "low damping",
                "How thin the tail gets, as a frequency in hertz. Higher removes more of the low end as it fades.",
            ),
            ("width", "How wide the reverb is: 0 is mono, and 1 leaves it unchanged."),
            ("mix", "How much reverb you hear, from 0 for only the dry sound to 1 for only the reverb."),
        ],
        outputs: &[("audio", "The sound with reverb added.")],
        settings: &[],
    },
    About {
        name: "spring reverb (Surge XT)",
        text: "It models the springs in a guitar amplifier, with the drip and chirp that a spring makes because its echoes are spread out in time by frequency. This is Jatin Chowdhury's spring reverb for Surge XT.\n\nIt can wander, with chaos bending the pitch of its delay. It can also be knocked, as if the amplifier were bumped. A knock makes the springs ring even with no input, so it's a sound source too. It suits surf guitar, dub and vintage organs, and on drums it makes a boing.",
        inputs: &[
            ("audio", "The sound sent into the springs."),
            (
                "size",
                "How long the springs are, from 0 to 1. Longer springs have later echoes and a lower, longer chirp.",
            ),
            ("decay", "How long the tail lasts, in seconds, until it has faded by 60 dB."),
            (
                "reflections",
                "How much of the early reflections you hear, from 0 to 1: the first bounces before the springs' own sound.",
            ),
            ("spin", "How much the springs chirp, from 0 to 1. Less spin is a stronger, more watery chirp."),
            ("damping", "How dark the springs are, as a frequency from 4 to 18 kHz. Lower is darker."),
            ("chaos", "How much the springs wander, from 0 to 1, which warbles the tail."),
            (
                "knock",
                "A gate. When it opens, the springs are knocked: a short thump that makes them ring with no input.",
            ),
            ("mix", "How much reverb you hear, from 0 for only the dry sound to 1 for only the springs."),
        ],
        outputs: &[("audio", "The sound with the spring reverb added.")],
        settings: &[],
    },
    About {
        name: "Nimbus (Surge XT)",
        text: "It's Mutable Instruments' Clouds, by Emilie Gillet, ported directly from Surge XT's Nimbus: a granular texture processor. It continuously records the last second or so of its input (longer in mono or at its lo-fi qualities) and plays it back in one of four modes: a cloud of grains, a pitch shifter and time stretcher, a looping delay, or a spectral processor. The result then goes through its own diffuser, filters, reverb and feedback.\n\nFreeze stops the recording and keeps playing from what is stored. Most controls do something different in each mode. It also has a trigger input, which Clouds has and Surge leaves unconnected. Depending on the mode, it plays a grain, restarts the window, or taps the loop length. The granulator does much of the same granular work more simply. Nimbus is the complete Clouds, with its sound.",
        inputs: &[
            ("audio", "The sound recorded and played back."),
            (
                "position",
                "From 0 to 1: how far back in the recording it plays from, where 0 is the newest. In the looping delay, it's the delay time. In the spectral mode, it selects the stored spectrum.",
            ),
            (
                "size",
                "From 0 to 1: how long each grain is, from 32 ms to half a second. In the pitch shifter, it's the window size, and smaller is grainier. In the looping delay, it's the loop's length when frozen. In the spectral mode, it warps the frequencies.",
            ),
            ("pitch", "How far the playback is shifted, in semitones, from -48 to 48."),
            (
                "density",
                "From -1 to 1. For grains, it's how many: none at 0 and more in either direction, evenly spaced to the left and random to the right. In the pitch shifter and looping delay, it's how much the sound is diffused. In the spectral mode, it's how often the spectrum is captured and how far its phases scatter.",
            ),
            (
                "texture",
                "From -1 to 1. For grains, it's their shape, from a box through a triangle to a smooth bell, with diffusion added above a half. In the pitch shifter and looping delay, it's a filter: low pass to the left, high pass to the right. In the spectral mode, it's how the spectrum is quantized and warped.",
            ),
            ("spread", "From 0 to 1: how far the grains are scattered across the stereo field."),
            (
                "feedback",
                "From 0 to 1: how much of the output is recorded again. At high values it builds up and smears. With freeze it fades into the reverb.",
            ),
            ("reverb", "From 0 to 1: how much of its own reverb is added."),
            (
                "freeze",
                "A gate. While it's open, recording stops and it keeps playing from what is stored. In the spectral mode, it also glitches the stored spectrum.",
            ),
            (
                "trigger",
                "A gate. When it opens, a grain plays immediately. In the pitch shifter, the window restarts. In the looping delay, two triggers tap the loop's length.",
            ),
            ("mix", "How much of Nimbus you hear, from 0 for only the dry sound to 1 for only Nimbus."),
        ],
        outputs: &[("audio", "The sound with Nimbus applied.")],
        settings: &[
            (
                "mode",
                "Granularizer, pitch shifter, looping delay, or spectral madness. Changing it restarts the recording.",
            ),
            (
                "quality",
                "How it records: at 32 kHz and 16 bits, or grittier at 16 kHz and 8 bits, which stores more time. Also in stereo, or in mono, which stores twice the time. Changing it restarts the recording.",
            ),
        ],
    },
    About {
        name: "phaser",
        text: "It sends the sound through a chain of allpass filters whose frequency sweeps between a low and a high point and back, then mixes the result with the original. This makes notches that glide through the sound. They are deepest at a mix of a half. It's softer and more liquid than a flanger, because its notches are spaced unevenly rather than in a regular comb. Each pair of stages adds a notch, from 2 stages up to 12, and feedback sharpens them into a ringing sweep.\n\nThe sweep is a sine wave, even in octaves, which matches how we hear pitch. The right channel runs a quarter cycle behind the left. It runs per voice when its input does. Surge XT's phaser has up to sixteen stages and a choice of LFO waves. Serum's phaser sweeps fixed pairs of stages with a triangle wave. For a phaser that stays fixed at a pitch and follows the keys, use the static phaser in the filters.",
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
        text: "It narrows or widens a stereo sound by turning its side signal up or down: 0 is mono, 1 leaves it unchanged, and 2 is twice as wide. It can also keep everything below a chosen frequency in mono, so the bass stays centred.\n\nIt only scales the width a sound already has, so a mono sound stays mono at any setting. To create width from nothing, use the imager.",
        inputs: &[
            ("audio", PROCESSED),
            ("width", "How wide the sound is. 0 is mono, 1 leaves it unchanged, and 2 is twice as wide."),
            ("mono below", "Below this frequency, in hertz, the sound is made mono. At 0 nothing is made mono."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "imager",
        text: "A stereo widener that leaves the mono sum exactly as it was: when summed to mono, nothing is lost, comb-filtered, or made quieter. In the lows, both channels stay equally loud and bright and only their phase is spread. In the highs, alternating ranges of frequencies lean left and right, and drift can make them wander slowly. Because it's exact, using it on a fully mono sound is a bold move, since all the width comes from the imager. It works best when it accentuates side content a sound already has, and a unison effect before it is the gentlest way to give a mono sound some. Either way, you don't need to worry about how it will sound on a club system or a phone.",
        inputs: &[
            ("audio", "The sound to widen. A stereo sound keeps its own width, and the imager's width is added to it."),
            (
                "width",
                "How much width is added: 0 for none, 1 for as much side as mid. Wider is louder in stereo, by 1 dB at 0.5 and 3 dB at 1, and never louder in mono.",
            ),
            (
                "mono below",
                "Below this frequency, in hertz, the sound is made mono, so bass stays centred. At 0 nothing is made mono.",
            ),
            ("drift", "How far, in octaves, the leaning ranges wander in each direction. At 0 they don't move."),
            ("drift rate", "About how often the drift changes direction, in hertz."),
        ],
        outputs: &[("audio", "The widened sound.")],
        settings: &[
            (
                "spread above",
                "The frequency, in hertz, above which the highs lean left and right. Below it both channels stay even. At 20 kHz the whole sound stays even and only its phase is spread. 1 kHz by default.",
            ),
            (
                "density",
                "How many times per octave the highs switch sides, from 1 to 8. Low values give a broad spread, with whole ranges left or right. High values give a fine, diffuse spread.",
            ),
        ],
    },
    About {
        name: "DC blocker",
        text: "It removes DC: a constant offset, where the sound swings around some value other than 0. You can't hear the offset, but it uses up headroom, thumps when a note starts or stops, and changes how a compressor or distortion after it behaves. A frozen granular cloud can create one. It's a gentle high pass, so nothing you can hear is lost.",
        inputs: &[
            ("audio", PROCESSED),
            (
                "frequency",
                "The frequency where it's 3 dB down, in hertz. 5 by default. Raise it to remove rumble as well, or lower it to keep the deepest sub.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "mid side split",
        text: "Splits a stereo sound into its mid (what the two channels have in common) and its side (how they differ). Put a mid side join after it, and anything you connect between them works on the mid or the side alone: an EQ on the side, a compressor on the mid, a reverb on the side only.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[
            ("mid", "What the two channels have in common: half their sum."),
            ("side", "How the two channels differ: half their difference. Silent for a mono sound."),
        ],
        settings: &[],
    },
    About {
        name: "mid side join",
        text: "Turns a mid and a side back into a stereo sound: the other end of a mid side split. The mid alone plays in the centre. The side alone has no centre and disappears in mono. A stereo sound connected to either input is treated as the average of its two channels.",
        inputs: &[
            ("mid", "What the two channels should have in common."),
            (
                "side",
                "How the two channels should differ: the left is the mid plus this, and the right is the mid minus it.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "phase inverter",
        text: "Inverts the sound's polarity. Alone it sounds the same. Added to the sound it came from, it cancels it. So it can subtract one sound from another or, after a filter, leave only what the filter removed. On one side only, it makes a sound with no centre, which disappears in mono.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("sides", "Which sides are flipped: both, the left, or the right.")],
    },
    About {
        name: "host input",
        text: "The audio the host sends into CalmSynth: the track it's on, or a sidechain routed to it. Connect it to the voice sum, or after it, and it plays all the time, so CalmSynth works as an effect. Connect it to a per-voice module, such as a filter or a resonator before the voice sum, and every voice receives it while its key is playing, so it only plays through the notes you hold. It's silent when the host sends nothing on its port, when a patch is rendered without an input, and inside an oversampled flow.",
        inputs: &[],
        outputs: &[
            (
                "main",
                "The plugin's main input. In REAPER, the plugin's pins choose which of the track's channels reach each input. By default the instrument's main input is channels 3 and 4. That's because REAPER plays whatever is on a track's channels through an instrument as well as into it, and no pin setting stops it: audio sent to channels 1 and 2 plays dry on top of CalmSynth's processed version of it. Send audio to channels 3 and up instead. In the effect, the main input is channels 1 and 2, which the effect's output replaces.",
            ),
            (
                "sidechain 1",
                "The first sidechain input: whatever the host routes to it, such as a kick drum to duck by. By default the instrument's sidechains are channels 5 and 6, 7 and 8, and 9 and 10.",
            ),
            ("sidechain 2", "The second sidechain input."),
            ("sidechain 3", "The third sidechain input."),
            (
                "channels 1 and 2",
                "The track's channels 1 and 2 as the host sends them to an instrument. In an effect these are the main input.",
            ),
        ],
        settings: &[
            (
                "channels",
                "What it does with each port's two channels: both unchanged, the left or the right alone on both sides, or their mid (the two added, then halved) or side (their difference, halved) on both sides.",
            ),
        ],
    },
    About {
        name: "distortion",
        text: "It's a waveshaper: the sound is boosted by the drive and bent through a curve, and the result is mixed back with the dry sound. It has four curves of its own (soft clipping, hard clipping, wavefolding, and a lopsided shaper) and a dozen modelled on Serum's, from tube and tape saturation through a diode clipper and a stomp box to sine shapers and a rectifier.\n\nBending a wave creates new harmonics, and the harder you drive it, the higher they reach. Anything above half the sample rate aliases: it comes back down as tones that aren't harmonics of anything, which is the harsh, inharmonic fizz of cheap digital distortion. This module reduces aliasing in two ways. Its own four curves are computed from their antiderivatives, which removes most of it, and it runs oversampled, four times by default. The dry sound goes through the same oversampling, so a partial mix doesn't comb-filter.\n\nThe lopsided shaper, like any curve that isn't symmetrical, leaves a DC offset, so put a DC blocker after it. When oversampled, the output can also peak a little above 1 even when the curve itself can't. If you need a hard ceiling, put a limiter after it.",
        inputs: &[
            ("audio", "The sound to be distorted."),
            (
                "drive",
                "How hard the sound is pushed into the shape, in dB. At 0 quiet sounds pass almost cleanly. Higher values distort more. Modulation here adds in dB.",
            ),
            (
                "bias",
                "How far the lopsided curve is offset. More adds more even harmonics, for a warmer, tube-like sound.",
            ),
            ("mix", MIX),
            (
                "amount",
                "How strong the shape's effect is, from 0 to 1, like Serum's drive knob. The drive still pushes the sound into it.",
            ),
        ],
        outputs: &[("audio", "The distorted sound.")],
        settings: &[
            (
                "shape",
                "The curve that shapes the sound. Soft rounds off the peaks and sounds warm. Hard cuts them flat and sounds harsh. Fold bends the peaks back down, adding bright, shifting harmonics as the drive rises. Lopsided treats top and bottom differently, adding even harmonics. The rest bend harder as the amount rises. Tube saturates warmly and evenly. Soft knee is clean until halfway, then rounds off. Diode is a gentle curve that thickens. Diode sine is a sine bend that clips lopsidedly. Linear fold and sine fold fold the peaks back many times. Zero square pushes towards a square wave. Asymmetric is lopsided, for even harmonics. Rectify folds the bottom half up, which sounds an octave higher. Sine shaper folds through a sine, glassy and bright. Stomp box is clean, then rises gently, like a guitar pedal. Tape is clean up to two thirds, then rounds off and folds back past the top.",
            ),
            (
                "oversampling",
                "How many times the sample rate it runs at, to stop its new harmonics from aliasing. More sounds cleaner and uses more CPU. Four times by default. None is the cheapest.",
            ),
        ],
    },
    About {
        name: "bit crusher",
        text: "It rounds every sample to a coarser set of steps, like old samplers and game consoles, adding a gritty digital buzz that gets harsher as the bits go down. The bits don't have to be whole numbers, so you can sweep them smoothly. Nothing is clipped and nothing is antialiased: the aliasing is the sound. To lower the sample rate as well, put a sample and hold before it.",
        inputs: &[
            ("audio", "The sound to be crushed."),
            (
                "bits",
                "How many bits each sample is rounded to. 16 is nearly clean, 8 is audibly crunchy, and 2 or 3 is very harsh. It doesn't have to be a whole number, so it can be swept smoothly.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The crushed sound.")],
        settings: &[],
    },
    About {
        name: "waveshaper (Surge XT)",
        text: "It's the waveshaper that a Surge XT voice runs between its two filters, with all 44 of its shapes: saturators, soft harmonic and additive shapers, rectifiers, wavefolders (including the west coast fold), fuzzes, and sine-plus-x curves. It runs at twice the sample rate and is downsampled with the same filters Surge uses for its scenes, so a shape sounds the same as in Surge.\n\nIt runs in each voice, and each note starts fresh, the same as in Surge. For the same shapes on the whole sound, as an effect with cut filters and a mix, use the Surge XT waveshaper effect.",
        inputs: &[
            ("audio", "The sound to be shaped."),
            (
                "drive",
                "How hard the sound is pushed into the shape, in dB, from -48 to 48. This is Surge's Waveshaper Drive, whose slider runs from -24 to 24, or twice that when extended. At 0 a sound at full level just reaches the edges of most shapes. Modulation here adds in dB.",
            ),
        ],
        outputs: &[("audio", "The shaped sound.")],
        settings: &[
            (
                "type",
                "The shape, with Surge's names and in Surge's order. Soft rounds the peaks off smoothly, hard clips them flat, and asymmetric bends the two halves differently. Medium and OJD are saturations in between. Sine bends the sound through a sine, sine fold wraps it around the sine repeatedly, and digital quantizes it into coarse steps. The soft harmonics add the 2nd to 5th harmonic, and the additive shapes add a fixed mix of harmonics. The rectifiers fold the bottom half up, or remove one half. The folds fold the peaks back down as the drive rises, and west coast fold does it like a Buchla. The fuzzes add a rough, fixed grain. The sine shapes add wobbles of 2 to 10 cycles across the curve. Off leaves the sound unchanged.",
            ),
            (
                "smoothing",
                "Whether each sample is averaged with the previous one before the shape, which softens the very top. Surge does this in its serial, parallel, and ring filter configurations. When off, as in Surge's stereo and wide configurations, the sound is shaped without averaging. On by default.",
            ),
        ],
    },
    About {
        name: "frequency shifter",
        text: "It moves every frequency in the sound up or down by the same number of hertz. Unlike a pitch shifter, this breaks the harmonic relationships, so tones become clangorous and bell-like, while a shift of a few hertz makes a slow, swirling beat. Each channel has its own shift, so shifting the two slightly differently swirls across the stereo field.\n\nIt works by single-sideband modulation with a Hilbert transformer, runs per voice when its input does, and adds no latency. Surge XT's frequency shifter adds a delay whose feedback shifts each echo further, for spiralling echoes. Here you can patch that yourself: put this shifter in a feedback loop with a delay.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            (
                "shift",
                "How far every frequency is moved, in hertz: positive is up, negative is down. The two channels can be shifted differently.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "erosion",
        text: "It wears a sound down with digital grit, like Ableton's Erosion. The sound goes through a very short delay, and the delay time is shaken very quickly by noise, a sine, or another sound. High frequencies are affected far more than low ones, so the top of the sound turns rough or metallic while the bass stays mostly clean.\n\nWith noise, each frequency in the sound is smeared into a band of hiss, for a dusty, degraded tone. With a sine, each frequency gets new frequencies above and below it, spaced by the sine's frequency, for a metallic, ringing tone like FM. With the input mode, any sound you connect shakes the delay: try another oscillator or a drum loop.\n\nThree more modes are harsher. Self lets the sound shake its own delay, a distortion that eats the sound from the top down. Feedback lets the eroded sound shake the delay it was just read from, which goes from a rasp to a scream to plain noise as you raise the amount. Steps makes the delay jump to a new random time again and again, and every jump is a click, for crackle and glitches. Self and feedback do the most to chords and to sounds with strong low harmonics. A plain saw wave on its own passes through them almost unchanged. Both depend on how loud the sound is, so if they seem tame, turn up the drive.\n\nShaking a delay time is phase modulation. That is why the effect grows with frequency: the same small change in time is a larger part of a short wave than of a long one. The delayed sound is late by twice the amount, a fraction of a millisecond, so mixing it with the dry sound also colours it slightly, like a comb filter.",
        inputs: &[
            ("audio", "The sound to be eroded."),
            (
                "frequency",
                "In the noise modes, the centre of the band of noise that shakes the delay, in hertz. In sine mode, the sine's frequency. In steps mode, how many times a second the delay jumps. Low values give a slow wobble or flutter, and high values give a brighter, finer grit. With key tracking it is multiplied to follow the notes. Not used in the input, self, and feedback modes.",
            ),
            (
                "width",
                "How wide the band of noise is, in octaves. A narrow band sounds more like an unsteady tone, and a wide band more like plain hiss. Used in the noise modes.",
            ),
            (
                "amount",
                "How far the delay time is shaken, in milliseconds. 0 leaves the sound as it is. A tenth of a millisecond is already strong at high frequencies. The noise is levelled so the same amount is about as strong in the noise and sine modes. In feedback mode, small changes here make large changes in the sound. It goes up to 10 milliseconds. Automation and Randomize cover the first 2.5, where the grit is. Beyond that the noise and sine modes become more of a pitch wobble.",
            ),
            ("mix", MIX),
            (
                "modulator",
                "The sound that shakes the delay in input mode. Each channel shakes its own side. A sound at full level shakes it by the amount, and sound louder than twice full level is limited.",
            ),
            (
                "drive",
                "How hard the sound that shakes the delay is pushed, in dB. Used in the input, self, and feedback modes, where a quiet sound shakes the delay less than a loud one. Turn it up when those modes sound too tame, for example after the voice sum, where the sound is usually quiet. Pushed far enough, the sound is limited, which makes the result harsher and more square.",
            ),
        ],
        outputs: &[("audio", "The eroded sound.")],
        settings: &[
            (
                "mode",
                "What shakes the delay. Noise is filtered noise, the same for both channels. Wide noise uses different noise for each channel, so the grit is also spread across the stereo field. Sine is a sine wave. Input is the sound connected to the modulator input, which appears in this mode. Self is the sound being eroded, each channel shaking its own side. Feedback is the eroded sound itself, one sample earlier. Steps is a random value that changes at the frequency and holds still in between, the same for both channels.",
            ),
            (
                "key tracking",
                "How far the frequency follows the notes. At 0 it is the same for every note. At 1 it moves with the notes, and the frequency you set is what you get at the A above middle C, 440 Hz. With a sine, this keeps the new frequencies in the same relationship to each note.",
            ),
            (
                "interpolation",
                "How the delay is read between samples. Smooth is clean. Rough is the cheap method early digital effects used, which adds a little dullness and extra grit of its own.",
            ),
        ],
    },
    About {
        name: "texture",
        text: "It adds a second sound, the texture, whose loudness is controlled by the loudness of the sound passing through. The texture is noise by default, or any sound you connect. It's like Devious Machines' Texture: use it to add sizzle that follows a snare, air that breathes with a pad, or a click on every attack.\n\nThe mode chooses how the texture reacts. Follow makes it loud when the sound is loud. Duck does the opposite, so the texture fills the gaps. Transient plays a short burst on each attack. Gate switches the texture fully on while the sound is above a threshold.\n\nWith the bands setting above 1, the module works like a small vocoder. The sound and the texture are both split into that many frequency bands, and each band of the texture reacts to the same band of the sound. A bright hit then gets bright noise, and a dull one gets dull noise, which sounds much more like part of the original sound.\n\nThe low cut and high cut shape the texture's tone, and the two levels set how loud the dry sound and the texture are. The texture is also an output without the dry sound, so you can send it through other effects.\n\nBoth channels of the sound are measured together, by the louder of the two. With one band, you can build the same thing from an envelope follower, a noise source and a gain. This module is that patch in one place.",
        inputs: &[
            ("audio", "The sound that controls the texture. It also passes through, at the dry level."),
            (
                "attack",
                "How quickly the texture rises when the sound gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there. In transient mode, a shorter attack gives a sharper burst.",
            ),
            (
                "release",
                "How quickly the texture falls when the sound gets quieter, in seconds, measured the same way as the attack. In transient mode it is about how long each burst lasts.",
            ),
            (
                "sensitivity",
                "How strongly the texture reacts to the sound, in dB. Turn it up for quiet sounds, and when using several bands, because each band holds only part of the sound. Not used in gate mode.",
            ),
            (
                "curve",
                "How the texture's loudness follows the sound's. At 1 it follows directly. Above 1 the texture only appears on the loud parts. Below 1 it stays up on quieter parts too. Not used in gate mode.",
            ),
            (
                "threshold",
                "The level, in dB, above which the gate opens. It closes again when the sound falls 3 dB below this. Used in gate mode.",
            ),
            ("low cut", "Removes the texture's frequencies below this, in hertz, at 12 dB per octave."),
            ("high cut", "Removes the texture's frequencies above this, in hertz, at 12 dB per octave."),
            ("dry level", "How loud the sound itself is in the audio output, in dB."),
            ("texture level", "How loud the texture is, in dB, in both outputs."),
            (
                "texture input",
                "The sound used as the texture when the source setting is input: a recording of rain or vinyl crackle, another oscillator, anything.",
            ),
        ],
        outputs: &[
            ("audio", "The sound with the texture mixed in."),
            ("texture", "The texture alone, without the dry sound."),
        ],
        settings: &[
            (
                "mode",
                "How the sound's loudness controls the texture. Follow: the texture is loud when the sound is loud. Duck: the texture is loud when the sound is quiet. Transient: a short burst of texture on each attack. Gate: the texture is fully on while the sound is above the threshold, and off otherwise.",
            ),
            (
                "source",
                "Where the texture comes from. Noise is the module's own noise, different in each channel. Input is the sound connected to the texture input, which appears with this choice.",
            ),
            (
                "colour",
                "The colour of the module's own noise. White is the brightest, pink is softer, and brown is dark and rumbling. All three are equally loud. Not used when the source is input.",
            ),
            (
                "bands",
                "How many frequency bands the sound is followed in, from 1 to 64. At 1 the whole sound controls the whole texture. With more, the bands are spread evenly from 100 Hz to 10 kHz, and each band of the texture follows the same band of the sound, in whichever mode is chosen. More bands follow the sound's tone more closely and use more CPU. Past 30 or so they are narrow enough to ring a little. In gate mode each band has its own gate, and the threshold applies to each band.",
            ),
        ],
    },
    About {
        name: "compressor",
        text: "It's a compressor with a soft knee: above the threshold it turns the sound down by the ratio, and the makeup brings the overall level back up. It can also compress upward, raising quiet sound below a second threshold, which is half of what OTT does. Turn on the sidechain and it follows another sound's level instead of its own input's, to duck one sound under another. Its gain reduction in dB is also an output, so it can drive other things.\n\nIts attack and release are time constants: the time to move 63 percent of the way, which is the figure most compressors show. Settings from other compressors mean the same here.\n\nIt reacts to each sample's peak rather than an average, and smooths its gain, following the design of Giannoulis, Massberg, and Reiss. Both channels are turned down together, by the louder of the two. For OTT's sound across several bands, use the multiband compressor.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("threshold", "The level, in dB, above which it starts compressing."),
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
                "How gradually compression begins around the threshold, in dB. 0 is abrupt. Wider values ease in smoothly.",
            ),
            ("makeup", "How much the sound is turned up after compressing, in dB."),
            (
                "sidechain",
                "The sound it follows when the sidechain setting is on. A kick drum here makes it duck the main sound in time with the kick.",
            ),
            (
                "upward threshold",
                "The level, in dB, below which quiet sound is raised: upward compression, like OTT. Quiet tails, room sound, and faint partials are brought up toward it.",
            ),
            (
                "upward ratio",
                "How strongly quiet sound is raised. At 4, a sound 4 dB under the upward threshold comes out 1 dB under it. At 1, there is no upward compression.",
            ),
            (
                "upward limit",
                "The most the sound is raised, in dB, so silence and noise aren't raised without limit. 24 by default.",
            ),
        ],
        outputs: &[
            ("audio", "The compressed sound."),
            (
                "reduction",
                "How much the sound is being turned down at each moment, in dB. It's below 0 when the sound is being raised. Use it to drive other modulation, such as a filter that closes as the sound is compressed.",
            ),
        ],
        settings: &[(
            "sidechain",
            "When on, it uses its sidechain input instead of the sound itself to decide how much to turn the sound down.",
        )],
    },
    About {
        name: "pitch shifter",
        text: "It moves a sound up or down by up to three octaves while keeping its timing. Two read heads sweep through a short delay line, faster or slower than the sound goes in. Each fades in and out so that together they keep the sound's level. That gives it a slightly grainy, shimmering character, more so at large shifts. The window sets the trade-off: a longer one smears less but echoes more.\n\nEach channel has its own shift, so the two can be detuned from each other. It adds no latency, but it isn't band-limited, so a large shift up aliases. In a feedback loop with a reverb it makes a shimmer reverb, which the reverb doesn't have built in.",
        inputs: &[
            ("audio", "The sound to be shifted."),
            (
                "shift",
                "How far the pitch moves, in semitones. 12 is an octave up, and -12 is an octave down. The two channels can be shifted differently.",
            ),
            (
                "window",
                "How long each grain is, in milliseconds, from 5 to 195. Longer windows smear less but add a slight echo. Shorter ones are tighter but rougher.",
            ),
            ("mix", MIX),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "vocoder",
        text: "It makes one sound speak with the shape of another. The modulator, such as a voice or a drum loop, is split into bands spaced evenly in octaves, and its loudness in each band is tracked. The carrier, such as a bright saw or chord, is split into the same bands, and each band is turned up and down to match. With a voice as the modulator, the synth seems to talk.\n\nIt can have from 4 to 1024 bands. The bands always meet edge to edge, so many bands means narrow bands, and narrow bands ring. At a thousand, the lowest ring for most of a second, which turns the carrier into a bank of tuned resonators. The modulator is read in mono. The carrier keeps its stereo.\n\nThe depth sets how strongly the carrier is shaped, and the gate silences every band the modulator is quiet in. Connect one sound to both the carrier and the modulator and raise the gate, and each band of that sound plays only while it is loud: noise breaks up into a sputter, which is what Ableton's vocoder does in its modulator mode.\n\nSurge XT's vocoder is Surge's design, with up to 20 bands and a choice of modulator channels, for Surge's patches. This one is CalmSynth's own. It runs per voice when its input does, and adds no latency.",
        inputs: &[
            (
                "carrier",
                "The sound you hear, shaped by the modulator. Bright sounds with many harmonics, like a saw or a chord, work best.",
            ),
            (
                "modulator",
                "The sound whose shape is applied to the carrier, such as a voice or a drum loop. You don't hear it directly.",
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
            (
                "gate",
                "A threshold for every band, in dB. A band is silent while the modulator is quieter than this in that band, and plays as usual while it is louder. At its lowest, -120 dB, nothing is gated. A sine at full level in the middle of a band reads 0 dB. A sound spread over many bands has less in each, so useful thresholds are often -20 dB or lower. The bands open and close as fast as the attack and release let them.",
            ),
            (
                "depth",
                "How much of the modulator's shape the carrier takes, from 0 to 2. At 1 it is a normal vocoder. At 0 the modulator is ignored and the carrier just passes through the bands. Above 1 the shape is exaggerated, and at 2 only the modulator's loudest moments come through.",
            ),
            (
                "width",
                "How wide each band is, as a multiple of the spacing between bands, from 0.25 to 32. At 1 each band is exactly as wide as the gap to the next, as it always was. Above 1 the bands overlap: they ring less and follow the modulator faster, so many bands can stay clear instead of smearing, at the cost of a little detail. Below 1 the bands are narrower than their spacing and ring more.",
            ),
            (
                "hold",
                "At 0.5 or more, every band keeps the level it has: the vowel is frozen, and the carrier plays on through it like a pad. At 0, the bands follow the modulator as usual.",
            ),
        ],
        outputs: &[("audio", "The carrier, shaped by the modulator.")],
        settings: &[(
            "bands",
            "How many bands the sounds are split into, from 4 to 1024. 16 by default. More bands are clearer and use more CPU. Above a hundred or so the bands ring, and the carrier takes on the modulator's pitches: a smeared, resonant, spectral sound.",
        ), (
            "steepness",
            "How sharply each band cuts off either side, from 1 to 4: 6 dB an octave for each step. 1 by default, gentle bands that need many of them to be clear. At 4 the bands are as steep as an old analog vocoder's, and as few as 16 bands speak clearly and sound chunky. It uses more CPU.",
        )],
    },
    About {
        name: "state variable",
        text: "It's a clean resonant filter: low pass, band pass, high pass, notch, or peak at 12 dB per octave, plus gentle 6 dB low and high passes with no resonance. It never adds its own saturation, and it stays smooth no matter how fast its cutoff and Q are swept, even at audio rate. That makes it the safe choice when a filter is modulated hard.\n\nIts Q goes far higher than most filters allow. At the maximum it rings until the note ends, whistling at its cutoff like an analogue filter at full resonance. The 6 dB low pass also works as a smoother for a jumpy modulation.\n\nBased on Andrew Simper's state-variable filter, as implemented in Surge XT's CytomicSVF.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How sharply the filter resonates at its cutoff, from 0.1 to a million. 0.707 is flat. Higher values add a peak that gets narrower and louder and rings longer. From about 10,000 it rings until the note ends, whistling at its cutoff like an analogue filter at full resonance.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass. Low pass keeps what is below the cutoff, and high pass keeps what is above. Band pass keeps a band around the cutoff. Notch removes that band. Peak keeps everything and boosts the cutoff. Low pass 6 dB and high pass 6 dB are gentle slopes with no resonance. The 6 dB low pass also works for smoothing a modulation.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "band reject",
        text: "It removes a band of frequencies and leaves everything outside it alone. It is also called a band stop. The band is silent at its centre and 3 dB down at its two edges.\n\nA notch does the same job with a Q. This filter takes a width in octaves instead, and its slope setting makes the edges steeper, so a wide band is removed evenly rather than as a narrow hole with long sloping sides. Use it to take out a whole region, such as the mids of a pad or the range a vocal sits in. At the 6 dB slope it is exactly a notch.\n\nThe centre and the width can both be swept at audio rate, though a fast-moving width costs more CPU.\n\nIt's a Butterworth band stop built from the state variable filter's sections.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "The centre of the rejected band, in Hz."),
            (
                "width",
                "How wide the rejected band is from edge to edge, in octaves, from 0.01 to 10. Half lies on each side of the centre: at 1000 Hz and 2 octaves, the edges are at 500 Hz and 2000 Hz.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "slope",
                "How steeply the edges fall into the band: 6, 12, or 24 dB. Steeper slopes leave more of the sound outside the band untouched and remove more of the sound inside it.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "ladder",
        text: "It's a Moog-style ladder: four filter stages in a loop, with the last fed back to the first and a saturation where the loop begins, like a transistor ladder. It has 24, 18, 12 and 6 dB low passes, a band pass, and a high pass, all mixed from the stages like the Oberheim Xpander's.\n\nTurning up the drive pushes the sound harder into the saturation without making it louder, so it gets thicker and warmer rather than just louder. Unlike a real ladder, its low end is restored as the resonance rises, so a resonant sweep keeps its weight instead of thinning out. The resonance stops just short of self-oscillation. For a ladder that self-oscillates, try German LP or MG ladder.\n\nIt has only one saturation point. German LP saturates every stage, which gives a rounder, more strongly analogue sound when pushed.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How strongly the filter resonates at its cutoff, from 0.25 to 400. 0.707 is flat. Higher values add a resonant peak. At the top it rings for over a second, but stops just short of self-oscillation.",
            ),
            (
                "drive",
                "How hard the sound is pushed into the filter's saturation, in dB. At 0 quiet sounds pass cleanly. Higher values saturate loud sounds more while quiet ones stay unchanged.",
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
        text: "It's a resonant filter with seventeen responses: the usual low, band and high passes, notch and peak, gentle one-pole versions, Serum's blends that change type as you sweep the morph, EQ shelves and a bell, and add bass. It saturates as it rings, so a high Q rings at a steady level instead of growing without limit. Pushed further, it self-oscillates.\n\nIt's the older, explicit kind of state-variable filter, run four times per sample to stay in tune, and deliberately imperfect: brighter and a little grittier than the clean state-variable filter, which is the better choice for audio-rate sweeps. Its band pass and peak get louder as the Q rises instead of staying at the same level.\n\nBased on Hal Chamberlin's state-variable filter, as implemented in Serum. Serum's state-variable, blend, EQ and add bass filter types become this when imported.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "Q",
                "How sharply the filter resonates. 0.707 is flat. Higher values ring longer and louder. At 0 or below, it whistles at the cutoff even with no input.",
            ),
            (
                "drive",
                "How hard the sound hits the soft clip before the filter, in dB. At 0 quiet sounds pass unchanged and loud ones are rounded off at their peaks.",
            ),
            (
                "level",
                "The level going into the filter after the clip, in dB. Turn it down to stop a high resonance from ringing so loudly, without changing the clip.",
            ),
            (
                "morph",
                "Where a blend sits between its three responses, from 0 to 1: the first at 0, the second at a half, and the third at 1, with a smooth glide between them. With add bass, it's how much of the original sound is kept alongside the added low end.",
            ),
            (
                "amount",
                "How much of the low, band, or high is added to the sound, as a plain multiplier. -1 removes it, 0 leaves the sound unchanged, and 8 boosts it by about 19 dB.",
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
        text: "It's the OTT-style squash that many Serum presets rely on: Serum's multiband compressor, ported from Serum's code. The sound is split into lows, mids and highs at fixed crossovers, 128 Hz and 2.5 kHz. Each band is turned down above its threshold, and brought up at 4 to 1 below a second threshold that sits a fixed distance under the first. The low and high bands come back a little louder than the mids. The result is dense, bright and even, with the quiet details of every band brought forward.\n\nThe Serum import uses this for Serum's multiband compressor. The multiband compressor is CalmSynth's own take on OTT, with as many bands as you like. Pick this one to sound like Serum. It is global.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            (
                "low threshold",
                "The level above which the lows are turned down, in dB. A little below it, they are raised instead.",
            ),
            ("mid threshold", "The same for the mids, in dB."),
            ("high threshold", "The same for the highs, in dB."),
            (
                "ratio",
                "How hard each band is turned down above its threshold: at 4, a band rises a quarter as much as it would otherwise.",
            ),
            (
                "attack",
                "How quickly a band is turned down when it gets loud, in seconds. Short times let transients through almost unchanged.",
            ),
            (
                "release",
                "How quickly a band recovers when the sound gets quieter, in seconds. Shorter releases pump more.",
            ),
            ("gain", "How much louder the bands come out, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the compressed sound is, as a plain multiplier."),
            (
                "sidechain",
                "The sound that turns each band down when the sidechain setting is on. It is split into the same three bands, so a kick drum here ducks the lows and leaves the highs alone.",
            ),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[(
            "sidechain",
            "When on, each band is turned down by that band of its sidechain input instead of by the sound itself. Quiet bands are still raised by their own level, as before. Serum's own compressor has no sidechain.",
        )],
    },
    About {
        name: "hall reverb (Serum)",
        text: "It's a reverb of the classic comb-and-allpass design: Serum's reverb in its Hall mode, ported from Serum's code. Both channels are summed and sent through a pre-delay and filters, then into five comb filters per channel, each darkened in its loop by the damping, then through six allpasses in series to smear their echoes together. The combs give it a bright, slightly metallic character. There is no separate decay: the size sets both how far apart the echoes are and how long they ring.\n\nIf you know Serum: in Hall mode its knobs don't do what their labels say, and here they have their real names. Serum's Decay is the pre-delay, its Spin Rate is the damping, and its Spin Depth is the width. Serum's Hall imports as this. It is global.",
        inputs: &[
            ("audio", "The sound to be placed in the room."),
            ("size", "How big the room is, from 0 to 1. Larger rooms ring longer, with their echoes further apart."),
            ("pre-delay", "How long after the sound the reverb begins, in seconds, up to a quarter of a second."),
            ("damping", "How much darker the tail gets as it fades, from 0 to 1."),
            ("low cut", "Where the lows going into the room are thinned, in hertz."),
            ("high cut", "Where the highs going into the room are darkened, in hertz."),
            ("width", "How wide the room is, from 0 (the same on both sides) to 1 (fully wide)."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the room is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with the room added.")],
        settings: &[],
    },
    About {
        name: "plate reverb (Serum)",
        text: "It sends each channel through a high and a low shelf and three allpasses whose lengths are swept by a slow LFO, then back through a short delay line into the other channel, so the two channels ring through each other. This is Serum's reverb in its Plate mode, ported from Serum's code. It's dense from the first moment, with no distinct early echoes, and the swept allpasses give the tail a slight chorused shimmer.\n\nThe shelves act on the way in and on every pass around the tail, so cutting the highs darkens the tail as it rings. As in Serum, the tail fades somewhat faster than the decay value says. Serum's Plate imports as this, and it is global.",
        inputs: &[
            ("audio", "The sound to be placed on the plate."),
            ("size", "How big the plate is, in seconds. Larger sizes spread its echoes apart."),
            ("decay", "How long the plate rings, in seconds, until it has faded by 60 dB."),
            ("low cut", "Where a shelf cuts the lows, in hertz, on the way in and as the tail rings."),
            ("low cut gain", "How far the low shelf cuts them, in dB. At 0 it does nothing."),
            ("high cut", "Where a shelf cuts the highs, in hertz, on the way in and as the tail rings."),
            ("high cut gain", "How far the high shelf cuts them, in dB. At 0 it does nothing."),
            ("rate", "How fast the tail's shimmer moves, in hertz."),
            ("depth", "How deep the shimmer is, in seconds. A millisecond or two makes the tail shimmer."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the plate is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with the plate added.")],
        settings: &[],
    },
    About {
        name: "German LP (Serum)",
        text: "It's a Moog-style 24 dB low pass in which every stage saturates, so its resonance sounds round and warm when pushed, and it gets thicker as it is driven. Its feedback loop is solved within each sample, so it stays in tune as the resonance rises. At the top it self-oscillates, kept at a steady level by the saturation.\n\nOf the ladder, MG ladder and this one, this has the most analogue saturation. The plain ladder saturates only where the loop begins, and MG ladder is an early digital copy with a ceiling instead.\n\nThis is Serum's German LP filter, ported from Serum's code. The maths is Teemu Voipio's nonlinear ladder.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            ("cutoff", "Where the filter starts to roll off, in hertz."),
            (
                "feedback",
                "The resonance, from 0 to 5. At about 4 it self-oscillates, kept at a steady level by the saturation.",
            ),
            ("drive", "How hard the sound hits the soft clip before the filter, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the filtered sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", FILTER_TRACKING)],
    },
    About {
        name: "ring modulator",
        text: "It multiplies the sound by a steady sine wave, so the output is at the sums and differences of the sound's frequencies and the sine's. These are new, inharmonic frequencies, metallic and bell-like, or a tremolo when the sine is very low. With two rings the sound is also multiplied by a second sine, an interval away, for a denser, harsher clang. With key tracking the sine follows the notes, so the clang keeps the same relationship to the notes you play.\n\nIt's a port of Serum's Ring Mod and Ring Modx2 filters, including the drive and soft clip, and the Serum import uses it for them. Its sine comes from a self-oscillating filter stage, so it's smooth and steady. Surge XT's ring modulator is a different design: a model of an analogue diode ring, with the diodes' grit, whose carrier can be any sound.",
        inputs: &[
            ("audio", "The sound to be multiplied."),
            ("frequency", "The sine's frequency, in hertz."),
            ("interval", "How far the second sine is from the first, in octaves, up or down."),
            ("drive", "How hard the sound hits the soft clip first, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the multiplied sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The multiplied sound.")],
        settings: &[
            ("rings", "One sine, or two multiplied one after the other for a denser, harsher clang."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "French LP (Serum)",
        text: "It's a low pass whose output is fed back to its input through two short delays, both tuned to the cutoff. The feedback thickens the resonance and adds a hollow, slightly vocal colour that follows the cutoff as it moves. This gives the resonance more body than a plain filter's.\n\nThe filter itself is Serum's saturating state-variable stage at 12 dB per octave. Its cutoff and Q are the same as the Chamberlin filter's, and it has soft clips on the way in and inside the loop.\n\nThis is Serum's French LP filter, ported from Serum's code. It used to be called the looped low pass here.",
        inputs: &[
            ("audio", "The sound to be filtered."),
            ("cutoff", "Where the filter starts to roll off, in hertz. The echo follows it."),
            ("Q", "How sharply the filter resonates, the same as the Chamberlin filter's Q."),
            ("feedback", "How much of the echo goes back in, from 0.2 to 1."),
            ("drive", "How hard the sound hits the soft clips, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the filtered sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", FILTER_TRACKING)],
    },
    About {
        name: "distorted comb (Serum)",
        text: "It feeds a comb filter back into itself and drives it hard into a clip, then shapes it with a resonant filter. It snarls and buzzes at its frequency: a gritty pitched distortion that follows the note when the frequency does. Based on Serum's Dist.Comb filters. For a clean comb with a filter in its loop, use Serum's comb.",
        inputs: &[
            ("audio", "The sound to be combed."),
            ("cutoff", "The cutoff of the filter after the comb, in hertz."),
            ("Q", "That filter's resonance, the same as the Chamberlin filter's Q."),
            ("frequency", "The comb's pitch, in hertz."),
            ("gain", "How strongly the comb rings, from -1 to 1."),
            (
                "feedback",
                "How much of the comb's output is fed back, and so how hard it is driven into the clip, from 0 to 2.",
            ),
            ("damping", "How bright the comb's lines are, from 0 to 1: lower is darker."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the combed sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "lines",
                "Nested or filtered: two versions of the comb, Serum's Dist.Comb 1 and 2. Filtered is darker, with damping to shape it.",
            ),
            ("response", "Low pass or band pass: which output of the filter after the comb you hear."),
        ],
    },
    About {
        name: "scream (Serum)",
        text: "It feeds the sound back through a phase-smearing allpass filter, clips it hard, and shapes it with a resonant filter. The result is a harsh, vocal, howling distortion that moves with the frequency. It sounds best when you sweep that frequency. Based on Serum's Scream filters.",
        inputs: &[
            ("audio", "The sound to scream."),
            ("cutoff", "The cutoff of the filter after the scream, in hertz."),
            ("Q", "That filter's resonance. It works like the Chamberlin filter's Q."),
            ("frequency", "The centre frequency of the scream, in hertz. Sweep it to move the howl."),
            (
                "feedback",
                "How much of the scream is fed back, which also sets how hard it is driven into the clipper, from 0 to 2.",
            ),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the scream is, as a plain multiplier."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("response", "Low pass or band pass: which output of the filter after the scream you hear.")],
    },
    About {
        name: "vowel (Serum)",
        text: "It's a talking filter: several band passes placed at the formants of a voice, so a buzzy sound speaks or sings a vowel. The frequency doesn't position the formants. It chooses the vowel, so raising it glides through the vowels one after another. The voice input changes who seems to be singing, from bass to soprano in the sung table.\n\nSweep it with an envelope or LFO for a wah or a yoi on saws and basses, or a choir on pads.\n\nThese are Serum's Formant filters, ported from Serum's code, with Serum's vowel tables. The formant filter, outside the Serum branch, is the simpler one: it has one voice, five vowels and a shift.",
        inputs: &[
            ("audio", "The sound to be shaped."),
            ("frequency", "Which vowel, in hertz: the higher it is, the further through the table's vowels."),
            (
                "voice",
                "Who is singing, from 0 to 1. In the sung table, it goes from bass to soprano. In the spoken table, it picks one of four speakers. In the shifted table, it moves every formant down or up together.",
            ),
            ("resonance", "How narrow and vocal the formants are, from 0 to 1."),
            ("gain", "How loud each formant is at its peak, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the formants are, as a plain multiplier."),
        ],
        outputs: &[("audio", "The shaped sound.")],
        settings: &[(
            "table",
            "Sung: a, e, i, o and u from five singers. Spoken: vowels from four speakers, which sound plainer. Shifted: six vowels, moved together by the voice input.",
        )],
    },
    About {
        name: "stage phaser (Serum)",
        text: "It carves notches at a frequency you set and leaves them there, rather than sweeping them with its own LFO. Feedback sharpens the notches and the peaks between them, and negative feedback moves them. Sweep the frequency by hand or by modulation for a phaser you play yourself.\n\nThese are Serum's Phs filters, ported from Serum's code, with Serum's drive and an optional filter before the stages. It has no key tracking. For notches that follow the note, use the static phaser.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("frequency", "Where the notches sit, in hertz."),
            (
                "feedback",
                "From -1 to 1. The notches and peaks get sharper toward either end. Negative values move them.",
            ),
            ("filter", "How far from the frequency the input filter sits, in octaves."),
            ("drive", "How hard the sound hits the soft clip, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the phased sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[
            ("stages", "How many stages: 2, 4, 6, or 8. Each pair makes one notch."),
            ("input filter", "A gentle filter before the phaser: none, low pass, high pass, or both."),
        ],
    },
    About {
        name: "reverb comb (Serum)",
        text: "It's a small, tuned reverb: Freeverb's eight combs and four allpasses, shrunk to fit a frequency. At a low frequency it sounds like a small room. At a high frequency it sounds like a metal box, ringing at pitches set by the frequency. When you sweep the frequency, the whole space whooshes. Based on Freeverb, the way Serum's Reverb filter builds it.",
        inputs: &[
            ("audio", "The sound to be reverberated."),
            ("frequency", "How small the room is, in hertz: doubling the frequency halves the room."),
            (
                "feedback",
                "How long the reverb rings, from 0 to just under 1. With allpasses alone, it sets how strongly they smear.",
            ),
            (
                "damping",
                "How much the tail darkens as it rings, from 0 for none to 1, where nothing is fed back at all.",
            ),
            ("drive", "How hard the sound hits the soft clip before the reverb, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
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
        text: "It rings at a frequency and its harmonics, with a filter inside its feedback loop that darkens or thins each repeat. That loop filter is what it adds to the plain comb filter. Negative feedback rings at the odd harmonics an octave lower, which sounds hollow like a clarinet. Based on Serum's comb filters.",
        inputs: &[
            ("audio", "The sound to be combed."),
            ("frequency", "The pitch the comb rings at, in hertz."),
            (
                "feedback",
                "How long it rings, from -1 to 1. It rings longer toward either end. Negative values ring an octave lower and sound hollow. Even at 1 it doesn't grow without limit.",
            ),
            ("filter", "How far from the frequency the loop's filter sits, in octaves."),
            ("drive", "How hard the sound hits the soft clip before the comb, in dB."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the ringing is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The combed sound.")],
        settings: &[
            (
                "form",
                "Rings outputs only the ringing, so with no feedback the wet is silent. Flange outputs the delayed sound itself, so mixed with the dry it cuts flanger-like notches even with no feedback.",
            ),
            (
                "loop filter",
                "A filter inside the loop, applied again on every repeat, so the ringing changes as it fades: none, low pass for a ring that darkens, high pass for one that thins, or both.",
            ),
            (
                "phased",
                "When on, each repeat is smeared, which turns the comb's evenly spaced teeth into a phaser's notches.",
            ),
        ],
    },
    About {
        name: "MG ladder (Serum)",
        text: "It's a four-pole ladder low pass, an early digital copy of the Moog ladder. Its feedback arrives one step late, and a hard limit replaces the analogue saturation. As the feedback rises, the low end thins and a peak grows a little below the cutoff, until it self-oscillates. Its slope is 6, 12, 18 or 24 dB an octave.\n\nThat thinning is its character. The plain ladder restores the low end as it resonates, and German LP saturates every stage. This one is the brighter, leaner, classic digital sound.\n\nThese are Serum's MG filters, ported from Serum's code.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            (
                "feedback",
                "The resonance, as a plain multiplier: 0 is none, and at 4 the filter self-oscillates. The passband gets quieter as it rises.",
            ),
            (
                "drive",
                "How hard the sound hits the soft clip before the filter, in dB. At 0, quiet sounds pass unchanged and loud ones are rounded off at their peaks.",
            ),
            ("level", "The level going into the filter after the clip, in dB."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "How steep the slope is above the cutoff, from 6 to 24 dB an octave. The resonance is the same at each slope.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "flanger (Serum)",
        text: "It sweeps a very short delay up and down and mixes it with the sound, so a comb of notches sweeps through it. It's Serum's flanger, ported from Serum's code. With feedback the notches turn into ringing peaks, for a jet-plane whoosh.\n\nSerum soft-clips the sound and darkens it with a low pass at 8 kHz before it goes into the delay, and sweeps the delay with a triangle wave. CalmSynth's own flanger sweeps a clean copy with a sine instead. The stereo input sets how far ahead the right side's sweep runs.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the sweep moves, in hertz."),
            ("depth", "How far the delay sweeps, in milliseconds."),
            ("feedback", "How much of the delayed sound is fed back, for sharper, ringing notches."),
            (
                "stereo",
                "How far apart the left and right sweeps are, in cycles, from 0, where both are the same, to 0.5, where they are opposite.",
            ),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the delayed sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[],
    },
    About {
        name: "spread phaser (Serum)",
        text: "It sweeps eight allpass stages in four pairs up and back with a triangle, each pair at its own fixed multiple of the frequency, with feedback from the last stage to the first. It's Serum's phaser, ported from Serum's code. With feedback the notches sharpen and ring.\n\nThe phaser next to it sweeps all its stages together between a low and a high frequency that you set. This one sweeps up from the frequency by a depth in octaves, like Serum's knobs. The stereo input sets how far ahead the right side's sweep runs, in cycles: at 0.5, the two sides sweep in opposite directions. It runs per voice when its input is per voice.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("rate", "How fast the sweep moves, in hertz."),
            ("frequency", "Where the sweep starts, in hertz."),
            ("depth", "How far the sweep goes up, in octaves."),
            ("feedback", "How much is fed back, for sharper, ringing notches. Negative feedback moves them."),
            (
                "stereo",
                "How far apart the left and right sweeps are, in cycles, from 0, where both are the same, to 0.5, where they are opposite.",
            ),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the phased sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[],
    },
    About {
        name: "chorus (Serum)",
        text: "It reads four taps on two delay times, two on each side, like Serum's chorus. Each tap is swept up and down by a triangle wave, a quarter of a sweep apart from the others. The taps are fed back and darkened by a low pass before they're mixed back in. The pitch drifts gently and the sound spreads across the stereo field. With feedback and short delays it turns metallic and flanger-like.\n\nThe Serum import uses this module for Serum's chorus. The chorus next to it is CalmSynth's own: up to sixteen copies swept by sines, with no feedback.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            ("rate", "How fast the delays swing, in hertz."),
            ("first delay", "The shortest the first pair of delays gets, in milliseconds."),
            ("second delay", "The shortest the second pair of delays gets, in milliseconds."),
            ("depth", "How far the delays swing, in milliseconds. More depth is more wobble in pitch."),
            ("feedback", "How much of each delay is fed back into it, for a richer, more metallic sound."),
            ("filter", "The cutoff of the low pass that darkens the delayed sound, in hertz."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud the chorused sound is, as a plain multiplier."),
        ],
        outputs: &[("audio", "The sound with its chorus.")],
        settings: &[],
    },
    About {
        name: "hyper (Serum)",
        text: "It layers up to seven detuned copies over the sound. Each copy stays a steady amount sharp, then switches instantly to the same amount flat, and back again. So the copies beat against the sound like detuned unison voices rather than wobbling like a chorus. A high pass at 240 Hz before the copies keeps the bass solid, and the Dimension after them spreads the result wide.\n\nIt's Serum's Hyper and Dimension, ported from Serum's code, and Serum's patches import them as this module. As in Serum, the copies' level isn't divided by their number, so seven are louder than one. It thickens a single note into something like a supersaw. The chorus next to it, with many copies and a rate spread, is a smoother micro-delay version of the same idea.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            (
                "rate",
                "How fast the copies move between sharp and flat, in hertz. Each runs at its own multiple, so they never line up.",
            ),
            ("depth", "How far the copies swing, in milliseconds. Detune grows with depth times rate."),
            ("dry", "How loud the dry sound is, as a plain multiplier."),
            ("wet", "How loud each copy is, as a plain multiplier, so more copies are louder."),
            ("dimension", "The size of the stereo spread, in milliseconds. Longer gives a wider, roomier spread."),
            ("dimension mix", "How much of the stereo spread is added, from 0 for none to 1."),
        ],
        outputs: &[("audio", "The sound with its copies and spread.")],
        settings: &[
            (
                "copies",
                "How many copies are layered over the sound, from 0 to 7. At 0 you hear only the dry sound and the spread.",
            ),
            (
                "retrigger",
                "When on, each new note restarts every copy, so every note begins the same way. When off, the copies keep running from note to note.",
            ),
        ],
    },
    About {
        name: "Korg 35 (Surge XT)",
        text: "It is the filter of the Korg MS-20, ported from Surge XT's Korg 35: a 12 dB low pass, or a high pass, with a saturation inside its resonance loop. With the saturation at 0 it's clean. As you turn it up, the resonance becomes gritty and aggressive, which is the MS-20's raw, snarling sound.\n\nUnlike Surge's other filters here, it runs at the host's sample rate and recalculates its cutoff every sample, so you can sweep it at audio rate for filter FM. Its cutoff is in hertz, like CalmSynth's own filters, rather than in Surge's semitones.\n\nThat also means it's CalmSynth's own port and not identical to Surge's. The filter block's Korg 35 is ported from Surge line for line, at twice the sample rate with Surge's smoothing. Use that one to match a Surge patch exactly, and this one to play the filter as a module.\n\nThe high pass has a slope of only 6 dB an octave without resonance, gentler than the low pass.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("resonance", RESONANCE),
            (
                "saturation",
                "How much the filter saturates inside, from 0 to 4. At 0 it is clean. Higher values make the resonance grittier and more aggressive.",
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
        text: "It is the diode ladder filter of the Roland TB-303, ported from Surge XT. It has four stages like a Moog ladder. A Moog's stages are isolated from each other, but here they are coupled like the 303's diodes, so each stage depends on the next. You can take the output after any of the four stages, for 6 to 24 dB an octave. It boosts its input as the resonance rises, so the bass isn't lost.\n\nLike the Korg 35, it runs at the host's sample rate with its cutoff recalculated every sample, so it can be swept at audio rate, and its cutoff is in hertz. The filter block's diode ladder is ported from Surge line for line instead, at twice the sample rate. Use that one to match a Surge patch exactly.",
        inputs: &[("audio", FILTERED), ("cutoff", CUTOFF), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "How steep the filter's slope is above its cutoff, from 6 to 24 dB an octave. The steeper slopes are darker and closer to the classic sound.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "OB-Xd 12 dB (Surge XT)",
        text: "It's the 2-pole filter of the Oberheim SEM, from Vadim Filatov's OB-Xd, ported from Surge XT. It's a state variable filter with a diode pair that limits its resonance, so the resonance rounds off rather than whistling. Pushed takes the resonance a little further, so that at full resonance it self-oscillates.\n\nOne filter provides low pass, band pass, high pass and notch at 12 dB an octave. It can also morph smoothly from low pass through notch to high pass, like the OB-Xd's own filter. Surge's synth never exposes that morph. Here it's an input you can sweep.\n\nThe OB-Xd 24 dB is its 4-pole sibling, and the Xpander is that 4-pole filter with more output modes.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
            ),
            ("resonance", RESONANCE),
            (
                "multimode",
                "Used when the response is morph, from 0 to 1: low pass at 0, a notch in the middle, and high pass at 1, moving smoothly between them.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass: low pass, band pass, high pass, or notch, each 12 dB an octave. Or morph, which moves from low pass through notch to high pass, set by the multimode input.",
            ),
            (
                "pushed",
                "Pushes the resonance a little past its normal limit, so that at full resonance the filter self-oscillates as a sine at its cutoff. This is Surge's Pushed subtype.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "OB-Xd 24 dB (Surge XT)",
        text: "It's the 4-pole filter of Vadim Filatov's OB-Xd, ported directly from Surge XT. Four stages in a feedback loop like a ladder, the first one softly limited, give it a full, round resonance. You can use it at 6, 12, 18 or 24 dB an octave, or at 24 dB legacy, the slope Surge 1 had. You can also morph smoothly between the slopes, which Surge's code supports but its synth never exposes.\n\nThe Xpander is the same filter with its stages mixed into high passes, band passes, notches and a phaser. The OB-Xd 12 dB is the gentler 2-pole filter.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
            ),
            ("resonance", RESONANCE),
            (
                "pole morph",
                "Used when the slope is morph, from 0 to 1: 6 dB an octave at 0, 12 at one third, 18 at two thirds, and 24 at 1, moving smoothly between them.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "slope",
                "How steep the filter's slope is above its cutoff: 6, 12, 18, or 24 dB an octave. 24 dB legacy is the slope Surge 1 had, a mix of the last two stages. Morph moves between the slopes, set by the pole morph input.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "Xpander (Surge XT)",
        text: "It's the OB-Xd 4-pole filter with its outputs mixed the way the Oberheim Xpander mixes its own. The input and the four stages are mixed in fifteen ways, so one filter can be a low pass, high pass, band pass, notch or phaser, all sharing the same resonance. Four of the modes put a gentle low pass after a high pass, notch or phaser, to soften the top end.\n\nIts low passes are the same as the OB-Xd 24 dB's. Use this one when a low pass alone doesn't give you the character you want.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "mode",
                "How the stages are mixed. Low pass at 6 to 24 dB an octave. High pass at 6 to 18 dB. Band pass at 12 or 24 dB. A notch. A phaser, which shifts the phase and passes everything, and makes a peak with resonance. And high pass, notch, or phaser followed by a gentle low pass, to soften the top end.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "cutoff warp (Surge XT)",
        text: "The louder the sound, the further its cutoff moves. It's one to four resonant filters in series, each with a saturator in its feedback path: Jatin Chowdhury's cutoff warp filter, ported from Surge XT. A loud note bends the filter as it plays. With a quiet sound it's a clean filter.\n\nIts sibling, the resonance warp, saturates in a different place and reduces the resonance instead. This one also offers OJD, an asymmetric saturation curve from a pedal, with a louder resonance.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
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
                "How many filters are in series, from 1 to 4. Each adds 12 dB an octave to the slope and more of the warp.",
            ),
            (
                "saturator",
                "The curve in the feedback. Tanh is smooth. Soft clip is smooth too but flattens sooner. OJD is a pedal's curve, clean in the middle and asymmetric, with a louder resonance.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "resonance warp (Surge XT)",
        text: "The louder the sound, the more its resonance is reduced. It's one to four resonant filters in series, each with saturation inside: Jatin Chowdhury's resonance warp filter, ported from Surge XT. Quiet notes ring, and loud ones stay round and thick. Its sibling, the cutoff warp, moves the cutoff instead.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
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
                "How many filters are in series, from 1 to 4. Each adds 12 dB an octave to the slope and saturates again.",
            ),
            ("saturator", "The curve inside: tanh is smooth, and soft clip flattens sooner and harder."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "tri-pole (Surge XT)",
        text: "It chains three one-pole stages, each a low or high pass, with a saturating resonance stage in the middle, and feeds the last back to the first. It's Jatin Chowdhury's emulation of Ian Fritz's Threeler, ported from Surge XT. Each stage saturates like an analog OTA, and the stages are not matched, just as real OTAs are not.\n\nIts four modes are the low and high passes in different orders, and you can take the output after any of the three stages, for slopes of 6 to 18 dB an octave.\n\nOne quirk is kept from Surge: with a low pass first and last, the loop oscillates quietly even without resonance, at a few hundred hertz. You might hear it under a high note.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
            ),
            ("resonance", RESONANCE),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "mode",
                "Whether each of the three stages is a low pass or a high pass, in order: low low low is a dark low pass, high high high is a thin high pass, and the mixed ones are band passes with different characters.",
            ),
            (
                "output",
                "Which stage the sound is taken from: the first is the gentlest slope, 6 dB an octave, and the third is the steepest, 18.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "fast SVF (Surge XT)",
        text: "It's Andrew Simper's state variable filter, ported directly from Surge XT's Fast SVF. It's clean, light and precise. Its resonance is smooth up to a sharp peak but never self-oscillates. It's the plainest filter of the Surge set, linear and well-behaved.\n\nBesides Surge's six responses, it has a bell, a low shelf and a high shelf with a gain, which Surge's code supports but its synth never offers. That makes it a handy EQ band too. The cascade SVF is two of these in a resonant loop, which is steeper and can be driven. CalmSynth's own state variable filter is the same design recalculated every sample, and its resonance can self-oscillate. Use this one for a Surge patch.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
            ),
            ("resonance", RESONANCE),
            ("gain", "For the bell and shelves, how much they boost or cut, in dB."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            (
                "response",
                "Which frequencies pass:\nLow pass, high pass, band pass and notch: 12 dB an octave.\nPeak: low pass minus high pass, which makes a peak at the cutoff.\nAllpass: passes everything, but shifts its phase.\nBell, low shelf and high shelf: boost or cut by the gain.\nSurge itself offers the first six.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "cascade SVF (Surge XT)",
        text: "It puts two state variable filters in series with one resonance loop around both, for 24 dB an octave and a full, even resonance. It's Surge XT's Cascade SVF. With driven on, the loop saturates, so the resonance gets thick and can self-oscillate at full. For the low pass, it can compensate for the bass that resonance would otherwise remove.\n\nIt is the steeper, drivable sibling of the Fast SVF, which is a single clean 12 dB stage.",
        inputs: &[
            ("audio", FILTERED),
            (
                "cutoff",
                "The cutoff, in semitones from the A at 440 Hz, the same as in Surge XT: 0 is 440 Hz and 12 is an octave up. Connections to it add semitones, so an envelope sweeps it by the same musical interval from any starting point.",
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
                "Puts a saturator in the resonance loop, so loud sound is rounded and full resonance self-oscillates.",
            ),
            (
                "compensated",
                "For the low pass only. It boosts the sound as the resonance rises, so the bass is not lost.",
            ),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "EQ band",
        text: "It is one band of a parametric EQ: a bell, a low shelf, or a high shelf. It is clean and transparent, and leaves the sound unchanged at 0 gain, so it doesn't affect the tone until you move it. Put several in series for a full equalizer.\n\nIts settings are recalculated every sample, so its frequency and gain can be swept or modulated smoothly. It uses Andrew Simper's equalizer forms of the state-variable filter, the same ones Surge XT uses.",
        inputs: &[
            ("audio", FILTERED),
            (
                "frequency",
                "Where the band is centred, in hertz. For a shelf, it's the point where the shelf is halfway up.",
            ),
            ("gain", "How much the band boosts or cuts, in dB, from -36 to 36."),
            (
                "Q",
                "How narrow the bell is: low values affect a wide range, and high values affect a narrow band. For a shelf, it sets how steeply it rises.",
            ),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[(
            "band",
            "A bell boosts or cuts around its frequency and leaves everything far away alone. A low shelf boosts or cuts everything below its frequency, and a high shelf boosts or cuts everything above it.",
        )],
    },
    About {
        name: "filter table",
        text: "It's a filter drawn as a wavetable. Each frame's harmonics are used as a filter's shape, with harmonic 24 at the cutoff. The position moves through the frames, morphing smoothly from one filter to the next. A frame can be any shape: a low pass, a vowel, a comb, a curve drawn by formula, or the tone of a recorded sound. Edit the table with Alt+E, where each frame is read as a filter.\n\nBy default, the table sweeps from a resonant low pass through a band pass to a high pass. Moving the cutoff harmonic stretches or squeezes the whole shape around the cutoff, which no other filter does.\n\nIt works by convolution, so it cannot ring or self-oscillate like a resonant analogue filter. The filter is redrawn at most every 256 samples, which suits sweeps and slow movement rather than audio-rate modulation. Minimum phase has no latency. Linear phase is more faithful to the drawn shape but adds latency, which the patch compensates for.\n\nBased on Kilohearts' Filter Table.",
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
                "Which of the frame's harmonics is at the cutoff, 24 by default, the same as in Kilohearts' Filter Table. Lower it and the shape spreads out above the cutoff. Raise it and the shape squeezes in. Moving it stretches the whole filter, which makes unusual sweeps.",
            ),
            (
                "resonance",
                "How strongly the shape's peaks and dips are drawn. At 1 the filter matches the table. At 2 every peak is twice as tall and every dip is twice as deep. At 0 it is flat and does nothing. Below 0, peaks become dips. It changes the shape but does not ring.",
            ),
            ("mix", MIX),
            (
                "scan",
                "Above 0, the position moves on by itself from where you set it, from the first frame to the last in this many seconds from the start of each note, and stays at the last. It keeps moving after you let go. Imitate uses it to play a recording's tone through time.",
            ),
        ],
        outputs: &[
            ("audio", FILTERED_OUT),
            (
                "voiced",
                "How clearly the imported recording has a pitch where the position is, from 0 on consonants, breaths, and silence to 1 on vowels. Connect it to a crossfade between a pitched sound and noise, so the carrier sings on vowels and hisses on consonants, like a classic vocoder. It is 0 for a table you draw yourself.",
            ),
        ],
        settings: &[
            (
                "table",
                "The wavetable the filters are drawn from. Open it with Alt+E, where each frame is read as a filter.",
            ),
            (
                "phase mode",
                "How the shape becomes a filter. Minimum is tight and immediate, like an analog filter, with no latency. Linear keeps every frequency in time with the others, which is best for mixing with the dry sound and for parallel use. It has about 21 milliseconds of latency, which the host compensates for. Original keeps the table's own phases, also with latency. Raw uses the frame's wave itself as the filter, unprocessed, for strange and unpredictable results. Resonance does nothing in raw.",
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
        text: "It's a distortion drawn as a wavetable: each frame is a curve that maps the input level to the output level, and the position morphs from one curve to the next. By default, the table goes from clean through soft clipping and hard clipping to wavefolding, so turning the position up drives it harder. Because the curves are a table, you can draw your own, by hand or by formula. Alt+E opens it in the wavetable editor.\n\nThe bias pushes the sound along the curve to one side, which brings in even harmonics, and the DC filter (on by default) removes the DC offset this causes. Like the distortion module, it is antialiased and oversampled to reduce harsh aliasing. Based on Kilohearts' Shaper Table.",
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
                "An offset added to the sound before the curve, from -1 to 1, which moves it along the curve. A symmetric curve produces only odd harmonics. A bias makes it asymmetric, which adds even harmonics and sounds warmer, more like a tube.",
            ),
            (
                "smooth",
                "How far the curve is softened, from 0 (as drawn) to 1 (fully smoothed), which rounds its corners and makes the distortion gentler.",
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
                "What happens when the sound goes past the curve's ends. Hold keeps the end's value, which clips the sound. Repeat starts the curve again from the other end. Mirror runs back along the curve, folding the sound.",
            ),
            (
                "phase",
                "Rotates every frame before it is read, from 0 to 1 of a cycle, which moves where each curve starts. A rising line rotated by half a cycle becomes a line with a jump in the middle.",
            ),
            (
                "DC filter",
                "Removes the DC offset that the bias and asymmetric curves cause, which wastes headroom and thumps where notes start and stop. On by default.",
            ),
            (
                "oversampling",
                "How many times the sample rate it runs at internally, to stop the harmonics it creates from aliasing into harsh, unrelated tones. 4 times by default. None saves CPU.",
            ),
        ],
    },
    About {
        name: "superfilter",
        text: "It runs many filters in series, each a bell, a shelf, a comb, or a vowel. Each filter is set differently at each snapshot, and the morph moves the whole chain smoothly from one snapshot to the next. With many random bells and the morph moving slowly, a sound seems to talk, with its tone always shifting. With an LFO on the morph, it wobbles in a way no single filter can. Randomize it to generate a new chain. The tree shows it by filter. Change view, in the palette, switches between showing it by filter and by snapshot. Delete or Ctrl+L on a filter or a snapshot removes or splits it. Inspired by an idea from Virtual Riot.",
        inputs: &[
            ("audio", FILTERED),
            (
                "morph",
                "Where the chain is among its snapshots, from 0 at the first to 1 at the last, passing through each one in order. With loop on, 1 wraps around to the first, so an LFO can cycle it forever. Set the two sides differently for a wide stereo sound.",
            ),
            (
                "level",
                "The output level of the chain, in dB, applied after the auto gain if that is on. Randomize resets it to 0.",
            ),
            (
                "filter # snapshot # frequency",
                "Where this filter is centred at this snapshot, in hertz. For a shelf, it's the point where the shelf is halfway up. For a comb, it's the pitch of its teeth. For a vowel, it chooses the vowel, going through the vowels from low to high.",
            ),
            (
                "filter # snapshot # gain",
                "How much this filter boosts or cuts at this snapshot, in dB, from -36 to 36. At 0 the filter does nothing, so a snapshot can leave it out. A comb below 0 cuts a row of notches.",
            ),
            (
                "filter # snapshot # Q",
                "How narrow this filter is at this snapshot, from 0.1 to 25. For a bell, it sets how narrow its band is. For a shelf, how steeply it rises. For a comb, how sharp its teeth are. For a vowel, how sharp its formants are.",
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
                "Whether the end of the morph wraps around, so the last snapshot leads into the first. When on, the snapshots are spaced so that 0 and 1 are both the first snapshot, so an LFO or a ramp can cycle through them continuously.",
            ),
            (
                "auto gain",
                "Whether the chain is kept as loud as the sound going in, so the morph changes the tone but not the level. On by default. It measures level like a loudness meter, so a boost counts only where the sound has something to boost. When off, many boosts in series can make the chain much louder or quieter as it moves.",
            ),
            (
                "filter # type",
                "What this filter is. A bell boosts or cuts around its frequency. A low shelf boosts or cuts below it, and a high shelf boosts or cuts above it. A comb boosts or cuts at its pitch and every harmonic of it. A vowel boosts the formants of a sung vowel.",
            ),
        ],
    },
    About {
        name: "formant",
        text: "It makes a sound sing a vowel: five band passes are placed at a tenor's formants, and the vowel glides smoothly from a through e, i and o to u. A bright sound, such as a saw, comes out sounding like it speaks or sings.\n\nThe shift moves every formant up or down together, in semitones, for a smaller or larger throat. It's the simple option: one voice, five vowels, and one knob to move between them.\n\nFor several singers and speakers, Serum's tables, and a gain on the formants, use the vowel filter in the Serum branch.",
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
        text: "It's a comb filter: the sound is fed back through a delay that is one period of a pitch long, so it rings at that pitch and all its harmonics, with a metallic, resonant tone. With negative on, it rings at only the odd harmonics an octave lower, which sounds hollow like a clarinet. As a flange, it cuts deep notches between its peaks.\n\nIt follows the note by default, so its resonances stay in tune with what you play. Switch key tracking off to set a frequency in hertz. Its feedback is a decay time in seconds rather than a gain, so you set how long it rings, not how close it is to runaway feedback.\n\nIt turns noise into pitched tones, gives a bass resonances that follow its notes, and adds a resonant body to a sound. Its flange is based on Serum's comb and flange, measured from Serum's own renders. The Serum branch has Serum's comb itself, with a filter in its loop.",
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
                "Rings outputs only the ringing. Flange mixes the sound back in, which cuts deep notches between the same peaks. With a short decay it is a flanger that doesn't sweep.",
            ),
            ("negative", "When on, it rings at only the odd harmonics, an octave lower, and sounds hollow."),
            (
                "key tracking",
                "When on, it rings at its pitch, which follows the note played. When off, it rings at its frequency regardless of the note played.",
            ),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "static phaser",
        text: "It's a phaser that doesn't sweep: notches and peaks at a fixed pitch, made by a chain of allpass stages mixed back with the sound, with feedback to make the peaks ring. Two stages make a single notch, or with negative on, a single ringing peak. More stages, up to sixteen, add more notches and peaks around it.\n\nIt follows the note by default, so its resonances track what you play, which makes a growl bass more interesting while keeping it in tune. It sounds the same at every sample rate.\n\nIt's modelled on Serum's Phaser filter, measured from Serum's renders. The phaser in the Serum branch is ported from Serum's own code, with drive and an input filter but no key tracking.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "Where the notches and peaks sit, in semitones from the note being played."),
            ("frequency", "Where the notches and peaks sit, in hertz, regardless of the note played."),
            (
                "feedback",
                "How strongly the peaks ring, from 0 to 1. At 0 the notches are plain. At higher values the peaks between them grow and ring longer. The notches stay deep at any setting.",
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
                "When off, two stages cut a notch at the pitch. When on, they make a ringing peak there instead, and every notch and peak swaps places.",
            ),
            (
                "key tracking",
                "When on, the notches follow the note played, set by the pitch. When off, they stay at the frequency regardless of the note played.",
            ),
        ],
    },
    About {
        name: "string",
        text: "It rings at the note's pitch when sound is fed into it, like a plucked, struck, or bowed string. A short burst of noise plucks it, a short pulse or the mallet strikes it like a piano's hammer, and a steady sound or the bow module bows it. It decays like a real string, with the highs fading first. With stiffness added, its partials stretch sharp like a piano's.\n\nIt is the Karplus-Strong algorithm, a delay line fed back on itself, with stiffness added. As well as pianos, guitars and harps, it works as a resonator that gives any sound a pitched body.",
        inputs: &[
            (
                "audio",
                "The sound that excites the string. A short burst of noise shaped by a quick envelope makes a clean pluck.",
            ),
            ("pitch", "The pitch the string plays, in semitones from the note being played."),
            ("decay", "How long the string rings, in seconds, until its fundamental has faded by 60 dB."),
            (
                "top decay",
                "How long the string's highs ring, in seconds, until the sound around 4 kHz has faded by 60 dB. Short values sound soft, like nylon. Long values sound bright and steely. It is never longer than the decay.",
            ),
            (
                "inharmonicity",
                "How stiff the string is, which tunes its upper partials sharp. 0 is perfectly flexible, with exact harmonics. A piano ranges from about 0.0001 in the bass to 0.01 at the top, and above 0.001 you get a bell-like shimmer.",
            ),
            (
                "strike point",
                "Where along the string the sound goes in, from 0 to 1. Partials that have a node there are missing: at 0.5, the middle, every even partial is gone and it sounds hollow. A piano is struck about an eighth of the way along, 0.125. At 0 the whole string is driven at once.",
            ),
            (
                "pickup point",
                "Where along the string the output is picked up, from 0 to 1. Near an end, at 0.1, it is thin and bright like a guitar's bridge pickup. Nearer the middle it is rounder. At 0 you hear the whole string.",
            ),
            (
                "detune",
                "How far the outermost strings of the unison are from the note, in semitones, one flat and one sharp. A piano's are a few hundredths of a semitone apart, which gives its slow beating.",
            ),
            (
                "damped decay",
                "How long the string rings once the key is released and the damper comes down, in seconds. It is never longer than the decay.",
            ),
            (
                "damper point",
                "Where along the string the damper comes down, from 0 to 1. Partials that have a node there keep ringing: damped at the middle, 0.5, the even partials stay, which is how a harmonic is played. At 0 the damper presses on the whole string.",
            ),
        ],
        outputs: &[
            ("audio", "The sound of the string."),
            (
                "struck",
                "The string's movement at the point where it is struck. Connect it to a mallet's string input so the hammer feels the string. The two form a feedback loop with one sample of delay.",
            ),
        ],
        settings: &[
            (
                "damper",
                "When on, a damper comes down when the key is released and the string fades over its damped decay, like a piano's. The sustain pedal holds the damper off. When off, the string keeps ringing until it fades out, like a harp's.",
            ),
            ("lowest", LOWEST_NOTE),
            (
                "unison",
                "How many strings sound for each note, from 1 to 8, detuned so they beat together. A piano has three for most notes. Each one costs as much CPU as a single string.",
            ),
        ],
    },
    About {
        name: "resonator",
        text: "It is the ringing body of an instrument, made of its modes: a bar, a tine, a drum skin, a plate, a string, a closed tube, or pitches set by a formula. This is modal synthesis. It makes no sound by itself: strike it with a mallet, scrape it with noise, or play any sound through it, and the sound takes on its ring. Struck, a bar sounds like a marimba or a chime, a tine like an electric piano, a membrane like a drum, and a plate like a gong.\n\nWith key tracking off it plays a fixed frequency, so one body can sit after all the voices and be shared by every note.",
        inputs: &[
            (
                "audio",
                "The sound that rings it. A mallet gives a clean strike, a burst of noise gives a rougher one, and a steady sound is coloured by it like the body of an instrument.",
            ),
            ("pitch", "The pitch of its lowest mode, in semitones from the note being played."),
            (
                "frequency",
                "The frequency of its lowest mode, in hertz, regardless of the key played. Use it for a body that every note shares.",
            ),
            (
                "decay",
                "How long it rings, in seconds, until its lowest mode has faded by 60 dB. Wood is about half a second; metal and glass ring for many seconds.",
            ),
            (
                "top decay",
                "How long its highs ring, in seconds, until the sound around 4 kHz has faded by 60 dB. Short values sound like wood or felt, and long values like metal or glass. It is never longer than the decay.",
            ),
            (
                "strike point",
                "Where along it the sound goes in, from 0 to 1. Modes that have a node there are silent: a string struck at 0.5 loses its even partials. For a bar, 0 and 1 are the free ends. For a tine, 0 is the held end and 1 is the tip. For a membrane, 0 is the centre and 1 is the edge. For a plate, 0 and 1 are opposite corners. For a closed tube, 0 is the closed end.",
            ),
            (
                "pickup point",
                "Where along it the output is picked up, from 0 to 1, with the same positions as the strike point. An electric piano's pickup is at the tip of the tine, 1.",
            ),
            (
                "inharmonicity",
                "How stiff the string is, which tunes its upper partials sharp, like on the string module. 0 is perfectly flexible.",
            ),
            ("damped decay", "How long it rings once the key is released and the damper comes down, in seconds."),
            (
                "damper point",
                "Where along it the damper comes down, from 0 to 1, with the same positions as the strike point. Modes that have a node there keep ringing: a string touched at its middle, 0.5, keeps its even partials, which is how a harmonic is played.",
            ),
        ],
        outputs: &[("audio", "The sound of the part ringing.")],
        settings: &[
            (
                "kind",
                "What the part is. Bar, free at both ends, is a marimba or a chime. Tine, held at one end, is an electric piano or a kalimba. Membrane is a round drum skin. Plate is dense and clanging, like a gong. String has every harmonic, stretched by its stiffness. Closed tube has only the odd harmonics, hollow like a clarinet. Formula puts the modes where you choose.",
            ),
            (
                "modes",
                "How many modes it has, from the lowest up. More is brighter and richer and costs a little more. Modes above half the sample rate are not played.",
            ),
            (
                "key tracking",
                "When on, the lowest mode follows the keyboard, set by its pitch, with one resonator per voice. When off, it stays at its frequency, like an instrument's body, and rings with whatever is fed into it.",
            ),
            (
                "damper",
                "When on, a damper comes down when the key is released and the part fades over its damped decay. When off, it keeps ringing until it fades out, like a bell or a marimba.",
            ),
            (
                "aspect",
                "The plate's length divided by its width, from 1, a square, to 16. A square plate has many modes paired at one pitch. An oblong one spreads them out.",
            ),
            (
                "ratio formula",
                "The frequency of each mode, as a multiple of the pitch, set by a formula using n, the mode's number starting at 1. n gives every harmonic, like a string. 2 * n - 1 gives the odd ones. n ^ 2 spreads them out like a bar's.",
            ),
            (
                "level formula",
                "How loud each mode is, set by a formula using n, the mode's number starting at 1. 1 leaves them all unchanged. 1 / n makes the higher ones quieter. n % 2 keeps only the odd-numbered ones.",
            ),
        ],
    },
    About {
        name: "mallet",
        text: "It produces one short strike for each note, a pulse of force. By itself it's a click or a thump. Fed into a resonator, a string, or a tube, it strikes them like a stick or a piano hammer, and its hardness sets how bright the note is. Louder notes strike harder and brighter without anything connected. With a bounce time set, it bounces like a ball, striking again more softly each time. It's also a good way to ping a filter.",
        inputs: &[
            ("amplitude", "How strong the strike is, as a plain multiplier."),
            (
                "hardness",
                "How hard the mallet is, in hertz: higher is brighter. 200 is soft felt, 1000 is rubber, and 5000 is hard wood or brass. The strike lasts 1 divided by this many seconds, so 1000 is a millisecond.",
            ),
            (
                "dynamics",
                "How much softer the softest note is struck than the hardest, in dB. At 0 every note is struck with the same strength.",
            ),
            (
                "stiffening",
                "How much softer the mallet is for the softest note than the hardest, in octaves of hardness. Real felt gets harder the further it is compressed. At 1 the softest note has half the hardness. This is what makes loud notes brighter. At 0 every note is equally hard.",
            ),
            (
                "noise",
                "How much of the strike is noise, from 0 to 1: the rasp of felt or the click of wood. It brightens the strike, and makes each strike slightly different.",
            ),
            (
                "bounce time",
                "How long after the strike the mallet falls back onto what it struck, in seconds, for the hardest note. Softer notes bounce sooner. At 0 it doesn't bounce.",
            ),
            (
                "bounciness",
                "How much each bounce keeps of the previous one, from 0 to 0.95, both in strength and in time to the next bounce. Like a dropped ball, the bounces get faster and weaker. Does nothing at a bounce time of 0.",
            ),
            (
                "trigger",
                "A gate that strikes when it opens, in addition to each note, so a square LFO here plays a roll. It opens when it rises to 0.5 and closes below 0.45.",
            ),
            (
                "string",
                "Connect a string's struck output here so the felt responds to the string. A string that yields makes the strike longer and softer. In the treble, the string's returning wave breaks the strike into several bumps that brighten it, like a real piano hammer. The two form a feedback loop with one sample of delay.",
            ),
            (
                "give",
                "How far the string moves the felt. 0 is a string that doesn't move. 1 uses the string as it is. Higher values are a lighter string that yields more, like a piano's treble strings.",
            ),
        ],
        outputs: &[("audio", "The strike: a short pulse, the same in both channels.")],
        settings: &[(
            "blow",
            "The shape of the strike. Round is one smooth hump that rolls off steeply above the hardness: a soft mallet on a bar. Felt is a piano hammer: it rises steeply and peaks sharply, keeping far more brightness above the hardness, which is where a piano's upper partials come from. Felt also responds to the string at its string input.",
        )],
    },
    About {
        name: "tube",
        text: "It's the bore of a clarinet or a flute, a waveguide meant to be blown by a breath. Connect a breath into it and its back output to the breath's back input, and the two play at the tube's pitch. With the mouth closed, you get a clarinet's hollow odd harmonics. With it open, you get a flute's full set of harmonics. It keeps ringing a little after the breath stops. Feed it noise or a saw instead for a tube that isn't an instrument.",
        inputs: &[
            ("audio", "The wave going into the mouth: a breath's output, or any sound to send down the tube."),
            (
                "pitch",
                "The note the tube plays, in semitones from the note being played, when a breath blows it. A reed pulls it a little flat.",
            ),
            (
                "decay",
                "How long the tube rings, in seconds, until it has faded by 60 dB when nothing blows it. Longer makes the note start more easily and hold more firmly.",
            ),
            ("bell", "The bell's cutoff, in hertz. Lower is duller and hollower. Higher is brighter and thinner."),
        ],
        outputs: &[
            ("audio", "The sound that leaves the bell: the tube's sound."),
            (
                "back",
                "The wave that returns to the mouth. Connect it to a breath's back input to blow the tube. The two form a feedback loop with one sample of delay, which the tube compensates for in its tuning.",
            ),
        ],
        settings: &[
            (
                "mouth",
                "Closed, like a tube closed by a reed, it plays only the odd harmonics, like a clarinet. Open, like a flute's mouth, it plays every harmonic. A jet into a closed tube, or a reed into an open one, is an instrument that couldn't exist.",
            ),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "breath",
        text: "It blows a tube: a clarinet's reed, or a flute's jet of air across an edge. Connect it to a tube's audio input, and the tube's back output to its back input. It blows while the key is held, starting and stopping over 15 milliseconds like a player's tongue, so it doesn't need an envelope. When blown harder, the tube overblows by itself: a flute jumps an octave, a clarinet jumps a twelfth, and beyond that come squeals and multiphonics. Without a tube, a jet produces only a faint breath and a reed nothing useful, so always connect it to a tube.",
        inputs: &[
            (
                "pressure",
                "How hard the breath blows, where 1 shuts a reed. A reed starts sounding at about 0.5 and plays up to 1. Above that it overblows, then chokes. A jet starts sounding softly at about 0.3 and jumps an octave as it is blown harder.",
            ),
            ("back", "The wave returning from the tube: connect the tube's back output here."),
            (
                "noise",
                "How much turbulence is in the breath, from 0 to 1. A little is the air in a flute's tone. More is breathy and overblown.",
            ),
            (
                "pitch",
                "The note the jet is tuned for, in semitones from the note being played. Set it to the same value as the tube's pitch.",
            ),
            (
                "jet",
                "How long the air takes to cross from the lips to the edge, as a fraction of the note's period, from 0.05 to 1. The default is a third. Shorter favours the higher registers.",
            ),
        ],
        outputs: &[("audio", "The wave the breath sends into the tube: connect it to a tube's audio input.")],
        settings: &[
            (
                "kind",
                "What does the blowing. A reed, like a clarinet's, produces the odd harmonics with a closed tube. A jet, like a flute's air across an edge, produces every harmonic with an open tube.",
            ),
            (
                "lowest",
                "The lowest note the jet can play, in hertz. It sets how much memory is reserved, and changing it rebuilds the module.",
            ),
        ],
    },
    About {
        name: "bow",
        text: "It bows a string. Connect it to the string's audio input, and the string's output to the bow's string input. While the key is held, the bow drags across the string, which sticks and slips over and over. That is how a bowed note sustains. If the bow is too light or too slow, it whistles on a harmonic. If it is too fast, it slips and the note stops. It bows at the string's end, so leave the string's strike and pickup points at 0. It can also bow a resonator, or anything else that rings.",
        inputs: &[
            (
                "velocity",
                "How fast the bow moves. About 0.5 works from the low notes to the middle. The highest notes need more. Too slow whistles on a harmonic, and too fast slips and stops the note.",
            ),
            (
                "force",
                "How hard the bow presses, from 0 to 1. Light is thin and whistling, heavy is rough and scratchy, and about 0.5 gives a normal note.",
            ),
            ("string", "The string under the bow: connect the string's output here."),
        ],
        outputs: &[("audio", "What the bow adds to the string: connect it to the string's audio input.")],
        settings: &[],
    },
    About {
        name: "pickup",
        text: "An electric piano's pickup: it models what a magnet and coil produce from a tine swinging past them. A sound that swings a small distance comes through nearly unchanged. A sound that swings far, or a pickup placed close, barks with harmonics. A sound swinging right across the middle comes out an octave up, like a bell. Use it after a resonator's tine for electric pianos, or on any sound as a distortion that responds to how loud the sound is.",
        inputs: &[
            ("audio", "The sound that swings past the pickup: a tine, or anything else."),
            (
                "distance",
                "How far the pickup is from the sound, where 1 is as far as a full-scale sound swings. Closer gives more harmonics. A struck resonator swings about a quarter, so 0.25 is a moderate bark and 0.1 is a fierce one. A quiet sound stays about as loud at any distance.",
            ),
            (
                "offset",
                "How far to one side of the pickup the sound sits, in the same units as the distance. At 0 it swings across the middle and comes out an octave up, like a bell. Further off, the note itself comes through. At a little over half the distance, a quiet sound comes out as loud as it went in.",
            ),
        ],
        outputs: &[("audio", "The sound as the pickup senses it.")],
        settings: &[(
            "oversampling",
            "How many times the sample rate the pickup runs at, to keep its harmonics from aliasing. More is cleaner and uses more CPU. Four times is the default.",
        )],
    },
    About {
        name: "convolver",
        text: "It's a convolution reverb: it plays the sound through an impulse response, a recording of how a room, a speaker cabinet, a spring, or anything else responds to a single click. A recording of a hall puts the sound in that hall. Any short sound used as the response makes strange resonances and smears. It adds no latency. A response of a second or two is light on CPU, and the longest, 30 seconds, is heavy. Surge XT's convolution can also stretch, trim, reverse and tilt its response.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            ("gain", "How much the convolved sound is turned up or down, in dB, before it is mixed."),
            (
                "mix",
                "How much of the convolved sound you hear, from 0 for only the original to 1 for only the convolved. Use around 0.3 for a reverb.",
            ),
        ],
        outputs: &[("audio", "The sound through the impulse response.")],
        settings: &[
            (
                "sample",
                "The impulse response, a WAV file. A mono file is used for both channels. A stereo file uses its left channel for the left and its right for the right. It is cut off at 30 seconds.",
            ),
            (
                "normalize",
                "When on, the impulse response is adjusted to a standard loudness, so the sound comes out about as loud as it went in, regardless of the file's level. When off, it is as loud as the file.",
            ),
            (
                "embedded",
                "When on, the impulse response is saved inside the patch, so the patch works on any computer.",
            ),
        ],
    },
    About {
        name: "autotune",
        text: "Corrects the pitch of a voice or a single instrument, moving each note towards the nearest note of a scale, or towards a target pitch you give it. It is made for one voice at a time: a chord has no single pitch to correct.\n\nThe retune speed sets the character. At 0 the pitch snaps to each note immediately, the hard, stepped sound of pop vocals. Between 20 and 100 ms the correction arrives more gently, so slides and vibrato survive and it sounds natural. Amount sets how far towards the target it goes.\n\nWith the target set to input, the target input sets the pitch in semitones from the A at 440 Hz, the same as the note module's pitch output. Connect a note module's pitch to it, and the keys you hold decide which note you sing.\n\nIt moves the pitch by cutting the voice into grains, one per cycle of its pitch, and placing them closer together or further apart. So the voice keeps its own formants, and moving it up does not make it sound like a chipmunk. Breath and consonants, which have no pitch, pass through unchanged. The clarity input sets how pitched a sound must be to be corrected.\n\nTranspose moves the corrected voice by semitones, for a harmony line or an octave effect.\n\nIts latency is 2 divided by the lowest frequency, about 29 ms at the default of 70 Hz. It reports this to the host so playback stays in time. Set the lowest just below the bottom of the voice to keep the latency short.",
        inputs: &[
            ("audio", "The voice to correct."),
            ("target", "With the target set to input, the pitch to correct to, in semitones from the A at 440 Hz."),
            ("amount", "How far towards the target the pitch is moved, from 0 to 1."),
            ("retune speed", "How long the correction takes to arrive, in seconds. 0 snaps immediately."),
            ("transpose", "Semitones added after the correction."),
            (
                "clarity",
                "How pitched the sound must be to be corrected, from 0 to 1. Lower it if a breathy voice is left uncorrected. Raise it if noise is being moved.",
            ),
            (
                "mix",
                "The balance between the corrected voice and the original voice, from 0 to 1. Both are delayed by the same amount.",
            ),
        ],
        outputs: &[
            ("audio", "The corrected voice."),
            ("pitch", "The pitch it detects, in semitones from the A at 440 Hz."),
            ("shift", "How far it is moving the pitch right now, in semitones, including the transposition."),
        ],
        settings: &[
            ("target", "Scale corrects to the nearest note of the key and scale. Input corrects to the target input."),
            ("key", "The key the scale starts from."),
            (
                "scale",
                "Which notes it corrects to: chromatic (every semitone), major, natural minor, harmonic minor, major pentatonic, or minor pentatonic. It stays on the current note until the voice is more than 0.6 of a semitone from it.",
            ),
            (
                "lowest",
                "The lowest pitch it listens for, in Hz. The latency is 2 divided by this, so set it just below the bottom of the voice.",
            ),
            ("highest", "The highest pitch it listens for, in Hz."),
        ],
    },
    About {
        name: "spectral match",
        text: "Brings a sound towards the tone of a reference sound, frame by frame. Connect the sound to change to audio, and the sound whose tone you want to the reference. Where the reference is louder at a frequency, the sound is turned up there. Where it is quieter, the sound is turned down. The sound keeps its own phases, so it keeps its character and only its tone changes.\n\nIt has two modes. Bins compares the two spectra directly, each smoothed over the width in octaves. A narrow width copies every peak of the reference onto the sound, close to a vocoder. A wide one copies only its broad tone. Cepstral compares the two spectral envelopes, the smooth outline of formants and tone colour without the individual harmonics. The sound keeps its own harmonics and pitch and takes on the reference's formants. Detail sets how fine that outline is: low values give a broad tilt, higher values follow individual formants.\n\nMatching can only reshape what the sound already has. If the sound has nothing at 8 kHz, it cannot gain the reference's sibilance there. The three noise bands add band-passed noise into the sound before matching, which gives the match something to shape. The match then lets the noise through only where and when the reference has energy there. Each band starts at -150 dB, which is silent.\n\nWith follow on, the result's level also follows the reference's level, quickly, using the attack, hold, and release. The spectral matching works in frames of about 40 ms and smooths over time, so follow adds back the fast level detail of the reference.\n\nWith nothing at the reference, the sound is turned down by the cut. The latency is 2047 samples at 44.1 or 48 kHz, about 43 ms, and is reported to the host.",
        inputs: &[
            ("audio", "The sound to change."),
            ("reference", "The sound whose tone it is brought towards."),
            ("amount", "How far the sound is brought towards the reference, from 0 (not at all) to 1 (all the way)."),
            (
                "smoothing",
                "How long the levels take to follow changes, in seconds. Short values follow every syllable. Long ones match the average tone.",
            ),
            ("width", "In bins mode, how wide a band each frequency is compared over, in octaves."),
            (
                "detail",
                "In cepstral mode, how fine the spectral outline is: how many cepstral coefficients are kept. 10 to 20 gives the broad tone. 30 to 60 follows formants.",
            ),
            ("boost", "The most any frequency is turned up, in dB."),
            ("cut", "The most any frequency is turned down, in dB."),
            (
                "freeze",
                "While this gate is open, the reference's spectrum is frozen, so the sound keeps being matched to that moment.",
            ),
            (
                "mix",
                "The balance between the matched sound and the original sound, from 0 to 1. The dry sound is delayed by the same amount, so they stay in time.",
            ),
            ("attack", "With follow on, how quickly the level rises to follow the reference, in seconds."),
            ("hold", "With follow on, how long a peak is held before the level falls, in seconds."),
            ("release", "With follow on, how quickly the level falls to follow the reference, in seconds."),
            ("noise # frequency", "The centre of noise band #, in Hz."),
            ("noise # width", "How wide noise band # is, in octaves."),
            ("noise # gain", "How loud noise band # is, in dB. At -150 dB it is silent."),
        ],
        outputs: &[("audio", "The matched sound.")],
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
        text: "A compressor on every frequency at once. The sound is split into thousands of narrow bands, and each is compressed separately: turned down where it is loud and up where it is quiet. Pushed hard, it flattens any sound toward pink noise: it tames resonances, brings up quiet harmonics, and turns anything into a roaring wash. With a sidechain, it can give the sound another sound's tone colour, or duck it only at the frequencies where the sidechain is loud. It adds latency, which is reported to the host. Based on Robbert van der Helm's Spectral Compressor.\n\nIt also works as a spectral gate, so no separate module is needed. Set an upward ratio of 1, a downward ratio of 500, the knees, attack, release and slope to 0, and a mix of -1. This removes every frequency under the threshold completely. The window changes the sound most: 2048 and above is clean, and under 512 is gritty. With the threshold just under a sound's quiet partials, it produces the lo-fi sparkle of modern keys.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("sidechain", "The sound whose spectrum sets the thresholds or the levels."),
            ("threshold", "The threshold at the centre frequency, in dB. 0 dB is white noise at full scale."),
            (
                "centre",
                "The frequency, in hertz, where the threshold curve is at its threshold. The slope and curve pivot around it.",
            ),
            (
                "slope",
                "How much the threshold falls, or rises, for every octave above the centre, in dB. At -3, the default, it follows pink noise. With a sidechain, 0 brings the sound to the sidechain's own spectrum.",
            ),
            (
                "curve",
                "A bend in the threshold curve, in dB per octave squared. Above 0 the thresholds rise away from the centre. Below 0 they fall, so only frequencies near the centre are left alone.",
            ),
            (
                "attack",
                "How fast each band reacts as it gets louder, in seconds. This is a time constant: the time to get 63 percent of the way there. Short is crisp and smeary. Long evens out the spectrum over a passage.",
            ),
            ("release", "How fast each band reacts as it gets quieter, in seconds, a time constant like the attack."),
            ("output gain", "How much the compressed sound is turned up or down, in dB, before it is mixed."),
            (
                "mix",
                "How much of the compressed sound you hear, from 0 for only the original to 1 for only the compressed. Below 0 the compressed sound is subtracted from the original instead, leaving only what the compression changed. In sidechain compress mode, at -1, this is a vocoder with thousands of bands.",
            ),
            (
                "link",
                "How much each channel of the sidechain is mixed with the other, from 0 for fully separate channels to 1 for both channels the same.",
            ),
            ("upward from", "The frequency, in hertz, below which nothing is brought up, so low rumble stays quiet."),
            ("downward threshold", "Where downward compression begins, in dB from the threshold curve."),
            (
                "downward ratio",
                "How hard loud bands are turned down: for every this many dB in above the threshold, 1 dB comes out. 1 does nothing.",
            ),
            (
                "downward rolloff",
                "How much gentler the downward ratio gets toward the highest frequencies, from 0 for the same everywhere to 1 for no compression at the top. Gentler highs are less harsh.",
            ),
            ("downward knee", "How gradually downward compression begins, in dB either side of the threshold."),
            ("upward threshold", "Where upward compression begins, in dB from the threshold curve."),
            (
                "upward ratio",
                "How hard quiet bands are brought up: for every this many dB below the threshold, the output is 1 dB below. 1 does nothing.",
            ),
            (
                "upward rolloff",
                "How much gentler the upward ratio gets toward the highest frequencies, from 0 for the same everywhere to 1 for no compression at the top. The default is 0.75, so hiss is not brought up much.",
            ),
            ("upward knee", "How gradually upward compression begins, in dB either side of the threshold."),
        ],
        outputs: &[("audio", "The compressed sound.")],
        settings: &[
            (
                "window",
                "How many samples each analysis uses, from 64 to 32768. Longer resolves finer frequencies but blurs time and adds latency: 2048, the default, is about 45 milliseconds at 48 kHz.",
            ),
            ("overlap", "How many times the windows overlap, from 4 to 32. More is smoother and uses more CPU."),
            (
                "mode",
                "What sets the thresholds. Curve: the threshold curve only. Sidechain match: the sidechain's spectrum, bringing the sound toward the sidechain's tone colour. Sidechain compress: each band is compressed by the sidechain's level instead of its own. This ducks the sound where the sidechain is loud and lifts it where the sidechain has gaps.",
            ),
        ],
    },
    About {
        name: "buffer glitch",
        text: "When a note begins, it captures one cycle of the incoming sound at the note's pitch, and repeats it for as long as the note is held. Used lightly on a beat or a loop, it's an in-tune glitch, like a CD skipping on the note. Played as an instrument, its wave is whatever was playing when the key went down. With the feedback below 1 and the tone turned down, each repeat fades and darkens, like a plucked string excited by the captured sound. Low notes capture long stretches, so a note of a few hertz repeats a rhythmic fragment.\n\nIt plays per voice. Its envelope is also an output, so you can duck the dry sound while a note glitches. Based on Robbert van der Helm's Buffr Glitch.",
        inputs: &[
            ("audio", "The sound to capture, usually from outside the voices: a loop, a beat, or another instrument."),
            ("pitch", "The pitch the captured cycle repeats at, in semitones from the note played."),
            (
                "crossfade",
                "How long, in seconds, the start of the loop is blended with the incoming sound on the second pass, so that it doesn't click.",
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
                "How much of the loop is kept on each pass, from -1 to 1. 1, the default, repeats it unchanged forever. Lower values fade like a plucked string. Negative values sound an octave down with only the odd harmonics.",
            ),
            (
                "tone",
                "A low-pass filter in the loop, in hertz, so each repeat is darker than the last. At 20000 or above, the default, the loop is not filtered.",
            ),
            (
                "input",
                "How much of the incoming sound is added to the loop on each pass after the first, so the string keeps ringing with it. 0, the default, is only the captured cycle.",
            ),
        ],
        outputs: &[
            ("audio", "The loop, shaped by its envelope."),
            ("envelope", "The loop's envelope, from 0 to 1: use it to duck the original sound while the loop plays."),
        ],
        settings: &[
            (
                "tuning",
                "Whole samples rounds the loop to a whole number of samples, like the original plugin, so high notes are slightly flat and step as the pitch moves. Exact plays every pitch in tune.",
            ),
            (
                "lowest",
                "The lowest pitch the loop can repeat at, in hertz. 2, the default, captures up to half a second. Lower uses more memory.",
            ),
        ],
    },
    About {
        name: "granular",
        text: "It plays a sample as a cloud of short overlapping grains, each a fragment faded in and out. A playhead moves through the sample and the grains are read from around it. So the recording can be slowed, frozen, or scrubbed without changing its pitch, and played at any pitch without changing its speed.\n\nThe cloud mode scatters grains at random for textures, pads, and shimmering clouds. The pitch synchronous mode (PSOLA) plays a voice at any note and keeps its formants in place, so a vocal played high still sounds like a person rather than a chipmunk. The formant input moves the formants separately. It looks for the recording's pitch between 50 and 1500 Hz, so a sound below 50 Hz plays as unpitched grains in that mode.\n\nIt doesn't sustain or end a note by itself: put an envelope on it.",
        inputs: &[
            (
                "pitch",
                "The pitch, in semitones. In cloud mode, it is the speed each grain plays at, like a sampler's pitch. In pitch synchronous mode, it is the note played.",
            ),
            ("position", "Where in the sample the playhead starts, in seconds."),
            (
                "start point",
                "Where in the sample the playhead's range begins, in seconds. The playhead wraps around to here from the end point.",
            ),
            (
                "end point",
                "Where in the sample the playhead's range ends, in seconds, so silence at the end of a file can be left out. Loading a new sample sets it to the sample's end.",
            ),
            (
                "scan",
                "How fast the playhead moves through the sample. 1, the default, is the recorded speed. 0 freezes on one moment. Negative values go backwards.",
            ),
            ("formant", "Moves the formants, in semitones, without moving the pitch. 0 keeps them as recorded."),
            (
                "periods",
                "How long each grain is, in cycles of the recording. 2, the default, keeps the formants unchanged. With longer grains, the recording's own pitch rings through next to the note's pitch, metallic and chordal. With shorter grains, the formants blur toward a bright, even pulse.",
            ),
            (
                "density",
                "How many grains begin each second. The density times the length is how many play at once, up to the grain limit. Keep it under the limit, or grains are dropped, which at an even regularity adds an extra pitch.",
            ),
            (
                "length",
                "How long each grain lasts, in seconds. The cloud keeps the sound's own level regardless of how many grains overlap.",
            ),
            (
                "regularity",
                "At 0, the default, grains begin at random, like raindrops. At 1 they begin evenly, which at an audible density creates an extra pitch.",
            ),
            (
                "taper",
                "How each grain fades in and out, from 0, a hard rectangle that clicks, to 1, the default, a smooth rise and fall over its whole length. In between, the grain is flat in its middle.",
            ),
            (
                "position spread",
                "Each grain begins up to this many seconds later in the sample than the position, at random. At 0 every grain is read from the same place.",
            ),
            (
                "pitch spread",
                "Each grain's pitch is moved up to this many semitones either way, at random. It moves to any pitch, or, when quantized, only to the pitches the pitch quantize allows.",
            ),
            (
                "pan spread",
                "How far each grain is panned at random, from 0, the centre, to 1, anywhere from fully left to fully right.",
            ),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards."),
            ("trigger", RESTART),
        ],
        outputs: &[("audio", "The grains.")],
        settings: &[
            ("sample", "The recording the grains are read from. Press Enter to choose one."),
            (
                "mode",
                "Cloud begins grains at the density, scattered by the spreads. Pitch synchronous begins one grain each cycle of the note, keeping the recording's formants. In that mode the pitch spread moves each cycle separately, which gives a rough or broken buzz rather than a chord.",
            ),
            (
                "grain limit",
                "The most grains that play at once: 64, the default, 128, or 256. A grain that begins while this many are playing is skipped. Twice the limit can use twice the CPU.",
            ),
            ("root key", "The key at which the sample plays at its recorded pitch."),
            ("key tracking", "How far the pitch follows the keyboard, from 0 to 1."),
            (
                "retrigger",
                "Every note starts the playhead from the position again. First note starts it only when no other key is held, so a legato line continues through the recording. Every trigger starts it each time its trigger input opens and never for a note, so it is silent until then.",
            ),
            ("embedded", "When on, a saved patch contains the recording itself, not only the file's location."),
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
        text: "A granular effect. It records the last few seconds of the sound passing through it and plays them back as a cloud of short overlapping grains, each a fragment faded in and out. The grains can be pitched, reversed, and spread at random in time, pitch, and stereo, and a few long grains make stuttering rhythms. Freeze stops it recording, so the grains keep playing what it already holds: a pad from a single moment. For a recording rather than a live sound, the granular oscillator plays a sample the same way.",
        inputs: &[
            ("audio", "The sound to be granulated."),
            (
                "position",
                "How far back, in seconds, each grain begins. A long or high-pitched grain begins a little further back, so that all of it can be read.",
            ),
            ("pitch", "Moves every grain's pitch, in semitones."),
            ("freeze", "A gate: while it is open, recording stops, and the grains play what is already held."),
            (
                "mix",
                "The balance between the sound and the grains, from 0 for only the sound to 1 for only the grains.",
            ),
            (
                "density",
                "How many grains begin each second. The density times the length is how many play at once, up to the grain limit. Keep it under the limit, or grains are dropped, which at an even regularity adds an extra pitch.",
            ),
            (
                "length",
                "How long each grain lasts, in seconds. The cloud keeps the sound's own level regardless of how many grains overlap.",
            ),
            (
                "regularity",
                "At 0, the default, grains begin at random, like raindrops. At 1 they begin evenly, which at an audible density creates an extra pitch.",
            ),
            (
                "taper",
                "How each grain fades in and out, from 0, a hard rectangle that clicks, to 1, the default, a smooth rise and fall over its whole length. In between, the grain is flat in its middle.",
            ),
            (
                "position spread",
                "Each grain begins up to this many seconds further back than the position, at random. At 0 every grain is read from the same place.",
            ),
            (
                "pitch spread",
                "Each grain's pitch is moved up to this many semitones either way, at random. It moves to any pitch, or, when quantized, only to the pitches the pitch quantize allows.",
            ),
            (
                "pan spread",
                "How far each grain is panned at random, from 0, the centre, to 1, anywhere from fully left to fully right.",
            ),
            ("reverse", "The chance, from 0 to 1, that a grain plays backwards."),
        ],
        outputs: &[("audio", "The sound mixed with the grains.")],
        settings: &[
            ("memory", "How many seconds of sound it keeps, from 1 to 30. More uses more memory."),
            (
                "grain limit",
                "The most grains that play at once: 64, the default, 128, or 256. A grain that begins while this many are playing is skipped. Twice the limit can use twice the CPU.",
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
        text: "It's a multiband compressor: it splits the sound into bands and, in each band, both turns down the loud parts and lifts the quiet ones. Each band is levelled separately, so the result is dense, bright, and very even, and a note that starts from silence comes through with a short, bright edge. Used heavily, it is the hyper-compressed sound of modern bass music. It starts with three bands set up like OTT, and can have up to 1024. It also keeps a wavetable's spectrum from drifting when it is resampled over and over. Based on Xfer's OTT.\n\nIt has no sidechain. The compressor module has one. For Serum's own three-band compressor, the one Serum's presets use, see the three-band compressor in the serum branch.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            (
                "input gain",
                "How much the sound is turned up before it is compressed, in dB. Turning it up pushes more of the sound over the thresholds.",
            ),
            ("output gain", "How much the whole sound is turned up after the bands are added back together, in dB."),
            ("depth", "How much of the compression is applied, from 0 for none to 1 for all of it."),
            ("time", "Multiplies every band's attack and release: 0.5 is twice as fast, and 2 is half as fast."),
            ("downward", "How much of the downward compression is used, from 0 for none to 1 for all of it."),
            ("upward", "How much of the upward compression is used, from 0 for none to 1 for all of it."),
            (
                "upward limit",
                "The most any band is brought up, in dB, so silence and noise are not boosted without limit.",
            ),
            ("knee", "How gradually compression begins around each threshold, in dB. At 0 it starts abruptly."),
            (
                "sidechain",
                "The sound that turns each band down when the sidechain setting is on. It is split into the same bands as the sound, so a kick drum here ducks the lows and leaves the highs alone. The input gain does not apply to it.",
            ),
            ("band # from", "The frequency where this band begins and the band below it ends, in hertz."),
            ("band # threshold", "The level, in dB, above which this band is turned down."),
            (
                "band # ratio",
                "How strongly this band is turned down above its threshold. At 4, a band 4 dB over comes out 1 dB over. At 20 and above it is almost limited to the threshold. 1 does nothing.",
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
                "sidechain",
                "When on, each band is turned down by that band of its sidechain input instead of by the sound itself. Quiet bands are still brought up by their own level, as before.",
            ),
            (
                "bands",
                "How many bands, from 2 to 1024. The default is 3. A new band begins two octaves above the band below it and copies that band's settings. The number can't be lowered while a band that would be removed is connected.",
            ),
            (
                "sum",
                "How the bands are split, as in the band splitter. Exact bands have gentle slopes and add back up to the original precisely. Linkwitz-Riley bands, the default, have steep slopes and add up with a small phase shift. Linear phase is steep and precise, but adds latency.",
            ),
            (
                "latency",
                "The latency of the linear-phase bands, in seconds, from 0.001 to 0.1. Longer makes the crossovers sharper, as in the band splitter.",
            ),
        ],
    },
    About {
        name: "band splitter",
        text: "It's a band splitter, or crossover: it divides a sound into two or more bands by frequency, each with its own output. The lows, mids and highs can then be processed differently, such as distorting only the mids or widening only the highs, and added back together.\n\nIt has three modes, because no filter without latency can be both steep and exact. Exact has gentle bands that add back to the original sound perfectly. Linkwitz-Riley has steep 24 dB bands that add back to the same level, with the phase shifted. Linear phase is steep and adds back exactly, but adds latency, and the rest of the patch is delayed to match.\n\nA long linear-phase split is expensive when it runs for every voice. Put it after the voices are mixed, where it runs only once.",
        inputs: &[
            ("audio", "The sound to be split."),
            ("band # up to", "The frequency where this band ends and the next begins, in hertz."),
        ],
        outputs: &[(
            "band #",
            "One band of the sound, counted from the lowest. The last band extends to the top of the audible range.",
        )],
        settings: &[
            (
                "bands",
                "How many bands, from 2 to 1024. The number can't be lowered while a band that would be removed is connected.",
            ),
            (
                "sum",
                "How the bands are split. Exact has gentle slopes, 6 dB per octave, and adds back up to precisely the original. Linkwitz-Riley has steep slopes, 24 dB per octave, and adds up with a small phase shift. Linear phase is steep and adds back up precisely, but is delayed by the latency setting, which is reported to the host.",
            ),
            (
                "latency",
                "The latency of the linear-phase bands, in seconds, from 0.001 to 0.1. The default is 0.02. It also sets how sharp they are: at 0.02 each crossover is about 140 Hz wide, so a low crossover needs a longer latency. Longer uses more CPU.",
            ),
        ],
    },
    About {
        name: "disperser",
        text: "It runs the sound through a chain of allpass filters, which don't change the level of any frequency and change only when each frequency arrives. Frequencies near the chosen one are delayed the most, so a sharp attack is stretched into a chirp: a laser zap or a springy smear. Mixed with the dry sound, it creates fixed notches like a phaser that isn't moving. Used alone, it changes a sound's character without changing its tone.",
        inputs: &[
            ("audio", PROCESSED),
            ("frequency", "The frequency delayed the most, in hertz."),
            (
                "Q",
                "How narrow each stage is, from 0.1 to 25. Higher delays a narrower band by more and rings like a spring. Lower spreads a smaller delay over more of the sound.",
            ),
            (
                "mix",
                "How much of the dispersed sound you hear, from 0 for only the original to 1 for only the dispersed. In between, the two partly cancel, which creates notches like a phaser that isn't moving.",
            ),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[(
            "stages",
            "How many allpass filters are in the chain, from 1 to 1024. The default is 8. More stages stretch the chirp out longer, and each uses a little more CPU.",
        )],
    },
    About {
        name: "basic waves",
        text: "It generates smooth sine, square, saw and triangle waves: a reliable high-quality digital algorithm (with built-in antialiasing) and a certified CalmSynth classic. It used to be called the VA, or virtual analogue, oscillator.\n\nA saw or square jumps from one level to another instantly, and a jump that sharp contains harmonics far above anything the sample rate can represent. Drawn naively, those harmonics fold back down as inharmonic whistles that move the wrong way when you bend the pitch: that is aliasing. This oscillator uses polyBLEP, which rounds off each jump by nudging the one sample on either side of it toward the middle. That is just enough to remove most of the aliasing, at almost no CPU cost. The triangle's sharp corners get the same treatment from a gentler version, polyBLAMP, and the correction still works when the phase is modulated. The sine has no edges and needs no correction.\n\nIt is a good choice of source for a hyper-precise LFO: its phase is stored in 64 bits, so even a very slow one stays exactly in time. When it is inserted as an LFO, its edge smoothing is off, because a modulator needs its exact shape at every sample. With smoothing, a saw's sample nearest its jump sits somewhere in the middle, which a sample and hold or a comparator would pick up. It also sounds good itself, nice and modern, and will never let you down.",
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
                "Smooth rounds off the jumps and corners so high notes don't alias: use it for a sound. None draws the shape exactly: use it for an LFO, because smoothing leaves a brief in-between value at each jump, which a sample and hold or a comparator would pick up as a click. An oscillator inserted with Insert free starts with none. One inserted as a sound starts with smooth.",
            ),
        ],
    },
    About {
        name: "sampler",
        text: "It plays a recording once or in a loop, following the keyboard from its root key, trimmed to its start and end points. A loop can crossfade into itself so its seam doesn't click. The recording is read at any pitch without aliasing, no matter how high it is played. It also has the wavetable oscillator's unison, up to 16 detuned copies.\n\nThe points are inputs, so they can move while a note plays: sweep the loop through the recording, or give each note a different start. It plays one sample across the keyboard. There is no multisampling yet.\n\nIt doesn't sustain or end a note by itself: put an envelope after it. To let a one-shot play to its end after the key is released, add its remaining output to the envelope's release.",
        inputs: &[
            (
                "pitch",
                "The pitch, in semitones. With key tracking at 1, each key plays a semitone higher, and the root key plays the recording at its original pitch.",
            ),
            (
                "start point",
                "Where a note starts, in seconds into the file. It is read when the note begins, so velocity or a random source here gives each note a different start.",
            ),
            (
                "end point",
                "Where a one-shot stops, in seconds into the file. Moving it earlier while the recording plays cuts the note short.",
            ),
            ("loop start", "Where the loop jumps back to, in seconds into the file."),
            (
                "loop end",
                "Where the loop jumps back from, in seconds into the file. Moving both loop points together sweeps the loop through the recording. A loop a few milliseconds long plays like a single-cycle wave.",
            ),
            (
                "crossfade",
                "How many seconds before the loop end it starts fading into the sound just before the loop start, so the seam is smooth. It is limited to the loop's length and to the length of the recording before the loop start.",
            ),
            ("detune", "How far the outermost unison copies are from the note, in semitones, one flat and one sharp."),
            (
                "blend",
                "The balance between the middle copies and the rest, from 0 for only the middle to 1 for only the rest.",
            ),
            (
                "spread",
                "How wide the copies are, from 0, both channels the same, to 1, as wide as the spread mode places them.",
            ),
            ("trigger", RESTART),
            (
                "phase",
                "Moves where it reads, ahead or behind, by this many cycles of its pitch, for phase modulation: an oscillator into it, through a gain, bends the recording's timing as FM bends a wave's.",
            ),
        ],
        outputs: &[
            ("audio", "The sample, in stereo. A mono recording plays the same in both channels."),
            (
                "remaining",
                "How many seconds of the recording are left at the current playback speed. It outputs nothing while it loops or is silent. Added to a timed release, it lets the voice end exactly when the recording does.",
            ),
        ],
        settings: &[
            (
                "sample",
                "The recording. Press Enter to choose a file. If the recording can't be found, the sampler is silent and reports it as missing.",
            ),
            (
                "mode",
                "One-shot plays from the start point to the end point and stops. Loop plays to the loop end, then jumps back to the loop start for as long as the note plays.",
            ),
            (
                "root key",
                "The key at which the recording plays at its original pitch, with middle C as C 4. Type it as C 4, C sharp 4, C#4, Db4, or a MIDI number. It is read from the file when the file contains it.",
            ),
            (
                "key tracking",
                "How far the pitch follows the keyboard, from 0 to 1. At 0, every key plays the recording at its original pitch.",
            ),
            (
                "retrigger",
                "When a note starts the recording again. Every note starts it for each note. First note starts it only after silence, so legato notes continue through the recording. Every trigger starts it each time its trigger input opens and never for a note, so it is silent until then. A one-shot started this way keeps its voice playing until it ends. So a key's release noise, started when the envelope finishes, plays in full.",
            ),
            (
                "unison",
                "How many copies of the recording play at once, from 1 to 16, detuned and spread across the channels. Each copy uses as much CPU as the sampler does with one.",
            ),
            (
                "detune curve",
                "How the copies between the middle and the outermost are spaced. 0 is even, and higher values bunch them toward the middle.",
            ),
            ("spread mode", SPREAD_MODE),
            (
                "random start",
                "Up to how many seconds after the start point each copy starts, at random. This keeps unison copies from starting in step, and makes even a single copy differ a little on each note. At 0 every copy starts at the start point.",
            ),
            (
                "embedded",
                "When on, a saved patch contains the recording itself, so it plays on any computer. When off, the patch stores only the file's location.",
            ),
            (
                "reading",
                "How it reads between the recording's samples. Sinc is clean at any pitch: played high, nothing folds back, and played low, nothing is added above the recording. Line draws a straight line between each two samples, as simpler samplers and older synthesizers do. Played low, it adds a faint metallic top above the recording, and played high, it folds back. Cubic draws a curve through each four samples, and adds less of that top than line does. Imported presets of synthesizers that read either way use it to sound as they did.",
            ),
        ],
    },
    About {
        name: "wavetable",
        text: "It plays a table of single-cycle waves, 2048 samples each, and moves smoothly from one to the next as its frame input moves: the morphing timbre of Serum and Vital. It is built on Vital's wavetable oscillator, with Vital's phase and spectral warps and Serum's phase warps as well. It has up to 16 detuned copies in unison for supersaws, with a choice of Vital's or Serum's rules for their levels, pitches and spread.\n\nPlayed plainly it doesn't alias: every wave is built with nothing above what the sample rate can represent, even for the sharpest unison copy. Warps, phase modulation, copy FM and sync add sidebands that can go above that limit. They then alias as rough tones that don't belong to any note. The oversampling setting removes them: it runs the oscillator at 2, 4 or 8 times the sample rate. Vital runs at 2 times.\n\nIt has a sync input and a phase output for hard sync, and outputs its copies for another wavetable oscillator's copy FM. It loads Serum's and Surge's tables, and a WAV file of a single cycle of any length as a table of one frame. A new one plays a single sine, ready to be edited in the wavetable editor (Alt+E). Inserted with Insert free, it is an LFO.",
        inputs: &[
            ("pitch", PITCH),
            ("phase", PHASE),
            (
                "frame",
                "Which wave of the table plays, from 0 for the first to 1 for the last. Between two waves it plays a mixture, made the way the interpolation setting says. Sweeping it with an envelope or an LFO is the classic wavetable sound.",
            ),
            (
                "detune",
                "How far the outermost unison copies are from the note, in semitones. A fifth of a semitone is a gentle chorus. A whole semitone is a thick supersaw.",
            ),
            (
                "blend",
                "The balance between the middle of the unison and its outer copies, from 0 for only the middle to 1 for only the outer copies.",
            ),
            (
                "spread",
                "How wide the unison is, from 0, both channels the same, to 1, as wide as the spread mode places the copies.",
            ),
            ("warp", "How strongly the phase warp bends the wave, from 0 to 1."),
            (
                "warp phase",
                "Moves where in the cycle the phase warp is centred, in cycles. Sweeping it slowly makes a warped wave shift and rotate.",
            ),
            ("spectral warp", "How strongly the spectral warp reshapes the harmonics, from 0 to 1."),
            ("frequency", FREQUENCY),
            (
                "sweep",
                "The order in which the harmonics change between two frames, from -1 to 1. Above 0 the low harmonics change first, like a filter opening from one wave into the next. Below 0 the high ones change first. 0 is a plain crossfade.",
            ),
            (
                "sync",
                "Connect another oscillator's phase output here for hard sync. Each time it rises through 0, this oscillator restarts or reverses, depending on the sync setting. It stays clean at high pitches. A wave that crosses 0 several times a cycle syncs it several times.",
            ),
            (
                "sync window",
                "How near the end of its own cycle the oscillator must be for the sync to restart it, from 0 for never to 1 for always. In between, it is a gentler sync that pulls the oscillator into step without restarting it every time.",
            ),
            (
                "copy FM",
                "Connect another wavetable oscillator's copies output here, and nothing else. Each unison copy is phase modulated by the other oscillator's matching copy, so each detuned copy gets its own clean sidebands instead of a smear. With one copy each, it is plain FM. An oscillator's own copies can be fed back into it, with one sample of delay.",
            ),
            (
                "copy FM depth",
                "How far the copy FM moves each copy's phase, in cycles. The default is 0.25. 1 is bright and metallic, and higher is harsher.",
            ),
            (
                "warp spread",
                "How far the unison copies' warp amounts are spread from the warp, from -1 to 1, with 0 for none. The spread law sets how they are placed. It thickens the sound and makes the copies move against each other.",
            ),
            (
                "frame spread",
                "How far the unison copies' frames are spread from the frame, from -1 to 1, with 0 for none, so each copy plays a different place in the table. The spread law sets how they are placed.",
            ),
            (
                "remap point # start",
                "Where in the wave this point of the remap curve reads, from 0, the wave's start, to 1, its end. A straight line from 0 to 1 plays the wave unchanged.",
            ),
            (
                "remap point # length",
                "How wide this point's segment of the remap curve is, as a proportion. All the widths except the last add up to one cycle, so two points of 1 and 3 put the second a quarter of the way through. 0 is a jump.",
            ),
            (
                "remap point # halfway",
                "For a curved segment, how far toward the next point it has gone at half its width, from 0 to 1. 0.5 is straight.",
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
                "Each unison copy's wave separately, for another wavetable oscillator's copy FM input. That is the only input it can connect to.",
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
                "How many copies of the wave play at once, from 1 to 16. More is thicker, and each uses a little more CPU.",
            ),
            (
                "detune curve",
                "How the copies between the middle and the outermost are spaced. 0 is even. Higher gathers them toward the middle, which keeps the centre of the note clear while the outer copies shimmer. Vital uses 1.5.",
            ),
            ("spread mode", SPREAD_MODE),
            (
                "blend law",
                "How the blend shares loudness between the copies. Even keeps the total equally loud at every blend, like Vital. Rising lets it get louder as the blend brings in the outer copies, like Serum. Serum imports use it.",
            ),
            (
                "detune law",
                "How the copies are spaced in pitch. By the detune curve is Vital's spacing. At a curve of 0 it is Serum's linear unison. The rest are Serum's unison modes, and ignore the detune curve. Super keeps the inner copies close and places the outermost far out. Towards the middle gathers them near the note, Serum's exp. Towards the edges pushes them toward the outermost, Serum's inv. Scattered places them unevenly but always the same way, Serum's random. Serum imports keep their mode.",
            ),
            (
                "spread law",
                "How the warp spread and frame spread move the copies. By place, the default, moves the flat copies one way and the sharp copies the other, the outermost furthest and the middle not at all. Serum's keeps the flattest copy where it is and alternates the rest either side, each pair half as far as the last, like Serum's Uni Warp and Uni WTPos. Serum imports use Serum's.",
            ),
            (
                "remap points",
                "How many points the remap curve has, from 2 to 256. The remap warps read the wave through this curve, which is drawn and edited like an MSEG's points.",
            ),
            (
                "remap point # curve",
                "How this point's segment of the remap curve reaches the next point, like an MSEG's curves.",
            ),
            ("remap point # steps", "How many steps this point's staircase has, like an MSEG's."),
            ("remap point # formula", "This point's segment of the remap curve as a formula of t, like an MSEG's."),
            (
                "random phase",
                "How much each copy's starting point in its cycle is randomized, from 0 to 1. At 0 every copy starts together, a hard, identical attack on every note. At 1 they start anywhere, more like an ensemble. It matters only when the wave restarts with a note.",
            ),
            (
                "random seed",
                "Where the random phases come from. By time, the default, they differ every note, every session, and every resample, like Serum's. By note, each voice draws the same series every time the patch plays from the start, so a resample gets the same phases every time.",
            ),
            (
                "seed",
                "Which series the random phases are drawn from, a whole number from 0 to 1,000,000. Each seed produces different phases, the same every time.",
            ),
            (
                "warp mode",
                "Which phase warp reshapes the wave. Sync imitates hard sync, replaying the start of the wave faster. Formant squeezes each cycle into its start, adding a vocal peak. Quantize turns the wave into steps. Bend pushes the wave toward one end of its cycle. Squeeze pinches it toward the middle. Pulse width squeezes the wave into a pulse with silence after it. Half curves bends each half of the cycle, so the wave speeds up and then slows down. Midpoint moves the middle of the wave earlier or later. Mirror plays the wave forwards then backwards each cycle. Front pulse squeezes the whole wave into the start of the cycle and holds its first value after. Steps reads the wave in steps, fewer as the amount rises, down to two. Flip turns part of the wave upside down, growing from the start and then shrinking toward the end. Sync at start, sync tapered, and sync windowed replay the wave up to sixteen times a cycle, Serum's syncs. Tapered and windowed fade each restart so it doesn't click. The four remaps read the wave through the remap curve, mixed with the wave by the amount. Twice, three times, and four times repeat the curve that many times a cycle, the last mirrored.",
            ),
            (
                "spectral warp mode",
                "Which spectral warp reshapes the harmonics. Vocode keeps the formants fixed as the pitch moves. Formant scale moves the formants up or down. Harmonic stretch spreads the harmonics apart while keeping them in tune. Inharmonic stretch spreads them into bell-like tones. Smear blurs the harmonics into one another. Random amplitudes gives each harmonic a different level. Low pass and high pass remove the harmonics above or below a point. Phase disperse rotates the harmonics' phases, which changes the wave's shape but hardly its tone, though a distortion after it will respond differently. Skew reads the higher harmonics from further along the table.",
            ),
            (
                "quality",
                "How closely the harmonics kept follow the pitch. Exact follows it perfectly. Coarser steps rebuild the wave less often as the pitch moves, saving CPU. Eighth-octave steps, the default, lose nothing audible. Aliased keeps every harmonic, so high notes alias into gritty, inharmonic tones like the earliest digital wavetable synthesizers.",
            ),
            (
                "interpolation",
                "How the wave between two frames is made. Crossfade mixes the two waves. Audio-rate crossfade mixes them again at every sample, so an LFO or another oscillator can move the frame at audio rates for growls and sidebands. It uses much more memory, and the spectral warp does nothing. Smoothed step plays only the nearer frame, gliding to the next over a few milliseconds, like the PPG. Instant step jumps immediately, with a click if the waves differ. Spectral morphs each harmonic's level and phase, so nothing dips halfway, which keeps morphs between tables made from recordings full. Sweep changes the harmonics one after another, as set by the sweep input. Audio-rate step picks the nearest frame again at every sample, so each unison copy can play its own frame with the frame spread.",
            ),
            (
                "rebuild time",
                "How often the oscillator rebuilds its wave from its inputs, in milliseconds. 3, the default, follows envelopes and LFOs smoothly up to about 67 Hz. Moving the frame or the spectral warp faster than about 200 divided by this, in hertz, blurs the movement into a slower wobble. At 1 millisecond, a 200 Hz movement comes through cleanly. Shorter uses more CPU.",
            ),
            (
                "sync",
                "What the sync input does. Off ignores it. Hard restarts the wave each time: the classic tearing sync sound as the pitch is swept. Reverse reverses the wave's direction instead, a softer sync that hardly aliases. Window is hard sync that happens only near the end of the oscillator's own cycle, as set by the sync window.",
            ),
            (
                "sync smoothing",
                "Smooth smooths each sync restart, cutting the aliasing it makes by 20 dB or more where it is most audible. None leaves every restart raw and gritty.",
            ),
            (
                "oversampling",
                "Runs the whole oscillator at 2, 4 or 8 times the sample rate and converts its sound back down through steep filters. Use it when a warp, a remap, phase modulation, copy FM or sync sounds rough or gritty at high notes. The extra sidebands they make then have room above the audible range, and are filtered out instead of aliasing. Phase modulation and copy FM are usually clean at 2 times. A strong warp improves by about 12 dB with each step, and sync improves most with its smoothing on. Signals at the phase and copy FM inputs are upsampled through the same filters, so they arrive with a few samples of latency. A sync is still located between samples. A plain wave with none of these gains nothing. The default is None, because it multiplies the CPU cost by that factor.",
            ),
        ],
    },
    About {
        name: "noise",
        text: "It makes noise in three colours, all equally loud. White noise is even at every frequency and sounds like hiss. Pink falls 3 dB an octave and sounds like rain or a waterfall. Brown falls 6 dB an octave and sounds like surf or distant thunder.\n\nEvery voice has its own noise. With stereo on, each side has its own too. Noise is also the usual way to pluck a string or scrape a resonator.\n\nTurn the density down and the noise thins out into crackle: separate clicks, like vinyl or a Geiger counter.",
        inputs: &[(
            "density",
            "How much of the noise is there, from 0 to 1. At 1 it is ordinary noise. Lower, more and more of its samples are left out, so it thins into a crackle of separate clicks, and at 0 it is silent. It gets quieter as it thins. The clicks start to separate below about 0.01. Try 0.001 for vinyl crackle. Pink and brown clicks are soft thuds rather than ticks.",
        )],
        outputs: &[("audio", "The noise, from -1 to 1, in stereo.")],
        settings: &[
            (
                "colour",
                "Which noise it plays. White is bright hiss, pink is softer and sounds even to the ear, and brown is deep and rumbling.",
            ),
            (
                "stereo",
                "When on, each channel plays its own noise, which sounds wide. When off, both channels play the same noise, in the middle.",
            ),
        ],
    },
    About {
        name: "sample and hold",
        text: "It reads a new value at a steady rate and holds it until the next one. The value is either random or read from its sound input. Slow and random, it produces the stepped, wandering modulation of classic analogue synthesizers. A new one starts as exactly that: random steps at 2 Hz. Inserted into the path of a sound, it holds that sound at 8 kHz, which reduces the sample rate for a gritty, lo-fi effect.",
        inputs: &[
            (
                "pitch",
                "The rate at which it reads values, as a pitch in semitones from the note being played, so the rate follows the keyboard.",
            ),
            (
                "phase",
                "Moves it along its cycle, in cycles. It reads a new value each time its cycle passes the start, so moving the phase makes it read one early or late.",
            ),
            (
                "frequency",
                "How many values it reads each second, in hertz, when key tracking is 0. At 8000 in the path of a sound, it reduces the sound to a sample rate of 8 kHz.",
            ),
            ("audio", "The sound it reads its values from."),
            ("trigger", RESTART),
        ],
        outputs: &[(
            "audio",
            "The value it holds, from -1 to 1. You can connect it to a parameter or listen to it directly.",
        )],
        settings: &[
            (
                "source",
                "Where its values come from. Random picks each value at random from -1 to 1. Input reads the value of its sound input at that moment.",
            ),
            (
                "key tracking",
                "How far its rate follows the keyboard, from 0 to 1. At 1, a key an octave higher reads values twice as fast. At 0 the keyboard is ignored, and the frequency sets the rate.",
            ),
            (
                "retrigger",
                "When its cycle restarts. Every note reads a new value immediately for each note. First note does so only for a note played after silence. Free running ignores notes. Every trigger reads a new value each time its trigger input opens, and never for a note.",
            ),
            (
                "stereo",
                "When on, each channel picks its own random values. When off, both channels hold the same value.",
            ),
        ],
    },
    About {
        name: "MSEG",
        text: "A multi-segment envelope you draw as points, which works as an LFO, an envelope, or an oscillator. Each point has a level, a length in seconds, and a curve to the next point. When it loops, it repeats as a custom LFO. As a oneshot it plays through once, like an envelope with any number of stages. With key tracking on, one second of the drawing becomes one cycle of the note. A loop whose lengths add up to 1 then plays in tune as a waveform you drew: two square points make a square wave, and two linear points make a triangle. Split a point to add one halfway along its segment, and remove one with Delete. Turn on its release section to give it separate points for after the key is released. That makes a multi-stage envelope with a looping sustain, or a waveform that changes when the key is released.",
        inputs: &[
            (
                "speed",
                "How fast the drawing plays, as a multiplier: 1 is as written, 2 is twice as fast, and 0 stops it. With key tracking on it is a ratio of the note, so 2 is an octave up and 1.01 is a slight detune. A connection that multiplies from 1 upward produces vibrato or a pitch sweep.",
            ),
            (
                "point # start",
                "The level this point's segment starts from. Sound runs from -1 to 1, and an envelope usually from 0 to 1. The previous segment ends here. Connect a modulator to move this one point while the others stay.",
            ),
            (
                "point # length",
                "How long this point's segment takes to reach the next point, in seconds of the drawing. With key tracking, 1 second is one cycle of the note. 0 jumps straight to the next point. Changing a length changes the whole loop's length, and so its pitch when it tracks the keyboard.",
            ),
            (
                "point # halfway",
                "For a curved segment, how far towards the next point it has moved at half its time, from 0 to 1. 0.5 is straight. Below 0.5 it starts slowly and finishes fast. Above 0.5 it starts fast and slows down at the end.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            (
                "audio",
                "The drawn shape. Listened to directly it is a waveform. Connected to a parameter it is an LFO or an envelope. A modulation made from it gets its range from the range setting.",
            ),
            (
                "ended",
                "A gate that opens when a oneshot reaches its last point and stays open until a note restarts it. It is always closed when the shape loops. With a release section, it opens when released points played once reach their last point, and never while the key is held. Use it to start something as an envelope finishes.",
            ),
        ],
        settings: &[
            (
                "points",
                "How many points the shape has, from 2. A new point is added at the end, at the last point's level. You can't lower it while a point that would be removed is connected. To add a point in the middle, split the point before it.",
            ),
            (
                "mode",
                "Loop returns to the first point after the last and repeats. Oneshot plays through once and stays at the last point's level. With a release section, this is how the held points play: a oneshot waits at the last held point until the key is released.",
            ),
            (
                "release section",
                "When on, the points are split in two: those before the transition point play while the key is held, and those after it play once the key is released. When off, every point plays regardless of the key. When you turn it on, the last point becomes the released one and the point before it becomes the transition. A point is added if there are only two.",
            ),
            (
                "transition point",
                "Which point leads from the held points to the released ones. When the key is released, the shape moves from its current level to the next point's level, using this point's length and curve. This point's own level is not used. The points before it are held, and those after it are released. It can't be the first or the last point.",
            ),
            (
                "release mode",
                "How the released points play once the transition reaches them. Oneshot plays through once, stays at the last point's level, and keeps the voice sounding until then, like an envelope's release. Loop repeats only the released points, never going back through the transition, and leaves ending the voice to an envelope.",
            ),
            (
                "key tracking",
                "When on, one second of the drawing is one cycle of the note, so the shape plays as a pitched waveform, one for each voice. When off, the seconds are played as written, for an LFO or an envelope.",
            ),
            (
                "retrigger",
                "When the shape goes back to its first point. Every note restarts it with each note, which is what an envelope needs. First note restarts it only after silence. Free running ignores notes, like a steady LFO. Every trigger restarts it each time its trigger input opens, and never for a note.",
            ),
            (
                "range",
                "The range the levels cover, which sets where a modulation made from it has its minimum. Use -1 to 1 for sound and for an LFO that swings both ways. Use 0 to 1 for an envelope, so a level of 0 leaves the parameter at its minimum.",
            ),
            (
                "edge smoothing",
                "Smooth rounds off the jumps and corners between segments so a drawn wave played in tune does not alias. None draws the shape exactly. That is right for modulating, because smoothing leaves a brief in-between value at each jump. An MSEG inserted with Insert free uses none. One inserted as a sound uses smooth.",
            ),
            (
                "point # curve",
                "How this point's segment reaches the next. Linear is a straight line. Square holds this level and jumps at the end. Slow start/end is slow at both ends. Fast start covers most of the distance immediately, then slows down. Fast end barely moves, then rushes. Curved bends according to its halfway. Steps is a staircase. Formula is a curve you type.",
            ),
            (
                "point # steps",
                "How many steps the staircase has, from 2 to 64. Each step is the same length, and the first is at this point's level.",
            ),
            (
                "point # formula",
                "The curve as a formula of t, from 0 at the segment's start to 1 at its end. A result of 0 is this point's level and 1 is the next point's, and it can go beyond them. For example t^2 starts slowly, sin(t * pi) rises to the next level and comes back, and t + 0.1 * sin(t * tau * 8) is a line with a wobble.",
            ),
        ],
    },
    About {
        name: "classic FM",
        text: "It's designed for creating FM sounds, like those of the DX7. You can choose how many operators you want and a destination for each one: the phase of an operator below it, or the output. Any operator can also be fed back from itself or another, so every DX7 algorithm can be built, and many it never had.\n\nIt runs phase modulation, the industry-standard technique: each operator pushes the phase of the one it feeds back and forth, rather than its frequency. Phase modulation is what creates the famous bells, basses, strings and other tones synonymous with FM. Changing frequency directly is not unheard of but is typically less musically useful. The kit's own routing never does it, though a sound cabled from outside into an operator's ratio or frequency input will.\n\nEach operator reads a sine, one of the TX81Z's other seven waves, or one of the kit's own: a saw, three pulses, two drawbar organs, and a Shepard tone. Envelopes are not built in, so connect one to each operator's index.\n\nSwitch its laws to the DX7's and it becomes a DX7 voice instead, ported from Dexed: six operators in one of the 32 algorithms, each with the DX7's own envelope, scaling and velocity. Every input then uses the DX7's own numbers, such as 0 to 99. Grit makes it calculate its sine and levels in whole numbers, like the first DX7.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note being played. Every operator's ratio multiplies it."),
            (
                "operator # ratio",
                "The operator's frequency as a multiple of the pitch: 1 plays the note, 2 is an octave above, and 0.5 is an octave below. Whole numbers are harmonic. Slightly off, such as 1.01, beats slowly. Far off produces bells and metallic sounds.",
            ),
            (
                "operator # frequency",
                "The operator's frequency in hertz, the same for every note. Use it for a modulator that colours every note the same way, or a slow one for vibrato.",
            ),
            (
                "operator # index",
                "The operator's output level. When it feeds another operator, it is the modulation index: 0 leaves the operator below as a plain wave, 1 adds a few sidebands, and 5 or more is bright and harsh. When it feeds the output, it is the gain, where 1 is full scale. An envelope here makes an FM sound get brighter with its attack and duller as it fades.",
            ),
            (
                "operator # feedback",
                "How much of the feedback source is fed into this operator's phase. Feedback from itself turns a sine toward a saw as it rises, and into noise beyond about 1.5.",
            ),
            (
                "operator # phase",
                "Moves the operator's wave along its cycle, in cycles. Connect another oscillator, or an operator of another kit, for phase modulation from outside. One cycle here equals 6.28 of index.",
            ),
            (
                "operator # oscillator mode",
                "0 for ratio, a multiple of the note. 1 for fixed, a frequency in hertz that is the same for every key.",
            ),
            (
                "operator # frequency coarse",
                "The operator's frequency, 0 to 31. In ratio mode, it is the multiple of the note, where 0 is a half. In fixed mode, it is 1, 10, 100, or 1000 hertz, repeating every four.",
            ),
            (
                "operator # frequency fine",
                "0 to 99. In ratio mode, it adds up to 99 hundredths of the coarse ratio, so coarse 1 and fine 41 is 1.41. In fixed mode, it reaches nearly ten times the coarse frequency.",
            ),
            (
                "operator # detune",
                "-7 to 7. Makes the operator slightly sharp or flat, about a cent a step around A 440. Two operators detuned apart beat slowly, which is a large part of the DX7's warmth.",
            ),
            (
                "operator # EG rate #",
                "How fast the operator's envelope moves toward this segment's level, 0 to 99: 99 is instant, and 0 takes minutes. Rates 1 to 3 run while the key is held, and rate 4 runs after it is released.",
            ),
            (
                "operator # EG level #",
                "The level this envelope segment goes to, 0 to 99. Each step is about three quarters of a dB. Level 3 is held while the key is held. Level 4 is where the release ends. If level 4 is above 0, the sound continues after the key is released, like an organ.",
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
                "How far the level changes above the break point, 0 to 99. A modulator that falls to the right stops the treble from becoming harsh.",
            ),
            (
                "operator # rate scaling",
                "0 to 7: how much faster the envelope runs on higher keys, like a piano's high notes, which fade sooner.",
            ),
            (
                "operator # output level",
                "The operator's level, 0 to 99. Each step is about three quarters of a dB, and 0 is silent. On a carrier it sets loudness. On a modulator it sets brightness: at 99 it is a deep, bright modulation.",
            ),
            (
                "operator # velocity sensitivity",
                "0 to 7: how much the operator's level follows how hard the key is struck. At 7 a medium touch is about 10 dB below a hard one, and the softest touch is almost silent.",
            ),
            (
                "operator # amplitude modulation sensitivity",
                "0 to 3: how much the LFO's amplitude modulation, and controllers set to amplitude, affect this operator. On a carrier it is tremolo. On a modulator it is a shimmer in brightness.",
            ),
            (
                "algorithm",
                "Which of the DX7's 32 algorithms the six operators use, 1 to 32. The algorithm sets which operators are carriers, which you hear, and which modulate which. Algorithm 1 is two stacks. Algorithm 32 is six carriers, like an organ. Each has one operator with feedback.",
            ),
            (
                "feedback",
                "0 to 7: how much the algorithm's feedback operator feeds back into itself. It turns its sine toward a saw at 6 and into noise at 7.",
            ),
            (
                "oscillator key sync",
                "1 starts every operator at the beginning of its cycle at each note, so every note begins the same way. 0 lets them keep running.",
            ),
            ("pitch EG rate #", "How fast the pitch envelope moves toward this segment's level, 0 to 99."),
            (
                "pitch EG level #",
                "Where the pitch envelope's segment goes, 0 to 99: 50 is the note as played, 0 is four octaves below, and 99 is about four above. The steps are finest around 50. It starts from level 4 and returns there after the key is released.",
            ),
            (
                "LFO",
                "The LFO's wave: connect a DX7 LFO module's LFO output here. The DX7 has one LFO shared by every voice, so it is a separate module.",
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
                "How much the LFO reduces each operator's level, 0 to 99, scaled by its amplitude modulation sensitivity: tremolo, or a shimmer in brightness.",
            ),
            (
                "LFO pitch modulation sensitivity",
                "0 to 7: how strong the LFO's pitch modulation is, and that of controllers set to pitch. At 3 the deepest vibrato is about a semitone and a half either way. At 7 it is about an octave.",
            ),
            (
                "modulation wheel range",
                "How strong the modulation wheel's effect is, 0 to 99, on everything it is set to.",
            ),
            ("modulation wheel pitch", "1 makes the modulation wheel bring in vibrato from the LFO."),
            ("modulation wheel amplitude", "1 makes the modulation wheel bring in the LFO's amplitude modulation."),
            (
                "modulation wheel EG bias",
                "1 makes the modulation wheel set the level of operators with an amplitude modulation sensitivity: silent with the wheel down, full with it up.",
            ),
            (
                "aftertouch range",
                "How strong the effect of pressing a held key harder is, 0 to 99, on everything aftertouch is set to.",
            ),
            ("aftertouch pitch", "1 makes aftertouch bring in vibrato from the LFO."),
            ("aftertouch amplitude", "1 makes aftertouch bring in the LFO's amplitude modulation."),
            (
                "aftertouch EG bias",
                "1 makes aftertouch set the level of operators with an amplitude modulation sensitivity, like the wheel's EG bias.",
            ),
            ("trigger", RESTART),
        ],
        outputs: &[
            ("audio", "The kit's sound: every operator that feeds the output, added together."),
            (
                "operator #",
                "This operator's output alone, regardless of what it feeds inside the kit. Use it to filter one operator, or to modulate something else with it.",
            ),
        ],
        settings: &[
            (
                "laws",
                "Free is the kit's own design: each operator's ratio, index, and feedback are inputs, its routing is set here, and envelopes are connected from outside. DX7 is the Yamaha DX7: six operators in one of its 32 algorithms. Each has the DX7's own envelope, level, keyboard scaling, and frequency, in the DX7's own numbers. Its pitch envelope and LFO depths are inside the kit, so a DX7 voice plays as it did on the DX7.",
            ),
            (
                "grit",
                "When on, it uses the DX7 Mark I's low-resolution arithmetic: a faint noise floor and a little aliasing, the DX7's grit. When off, it uses a clean sine.",
            ),
            (
                "operators",
                "How many operators, from 1. A new operator feeds the one below it, so the kit grows as a stack. You can't lower it while an operator that would be removed is connected.",
            ),
            (
                "retrigger",
                "When every operator's wave goes back to the start of its cycle. Every note restarts them for each note, so every note begins the same way, like the DX7. First note restarts them only after silence. Free running never restarts them. Every trigger restarts them each time the trigger input opens and never for a note. Under the DX7's laws, a trigger starts the note again like a key does, including the envelopes.",
            ),
            (
                "operator # fixed",
                "When on, the operator plays its frequency in hertz for every note, instead of its ratio of the pitch.",
            ),
            (
                "operator # destination",
                "Where the operator's output goes: the kit's output, as a carrier you hear, or the phase of an operator below it, as a modulator shaping that operator's tone. Several operators can feed the same one, but each feeds only one. To feed two, duplicate the operator or connect its own output onward.",
            ),
            (
                "operator # feedback from",
                "Which output is fed back into this operator's phase: its own, or another operator's, which is how you make a loop through several operators. The signal is delayed by one sample, which feedback requires.",
            ),
            (
                "operator # wave",
                "The operator's wave. The first eight are the TX81Z's. Sine is pure. Sine squared is a little brighter. Half sine and its square play only the first half of the cycle and are silent for the rest. The double waves play twice over the first half and are silent over the second. Double bumps makes both halves positive. The others are brighter and more hollow than the sine, which is the TX81Z's edge. After them come the kit's own. Saw and square are the analog shapes. Quarter pulse and tenth pulse are narrower and more nasal. They are high for that share of the cycle, and quieter, because each is balanced around 0. Organ is a tonewheel organ's 8', 4', 2 2/3' and 2' drawbars all out, and full organ adds 1 3/5', 1 1/3' and 1'. Shepard is six octaves of the pitch, loudest in the middle, so the octave of the note is ambiguous. The endless rise needs the filter wheel. These waves are free of aliasing: harmonics past half the sample rate are left out and the jumps are smoothed. But as a modulator a saw or pulse is still very bright, so a little index has a large effect.",
            ),
        ],
    },
    About {
        name: "DX7 LFO",
        text: "The Yamaha DX7's LFO, for a classic FM kit under the DX7's laws: connect its LFO and fade outputs to the kit's inputs of the same names. It is shared by every voice, like on the DX7. So every note of a chord moves together, and a new key pressed while others are held does not restart it. Its depths and sensitivities are set on the kit, and its numbers are the DX7's own. Based on Dexed's LFO.",
        inputs: &[
            (
                "speed",
                "How fast it runs, 0 to 99: about a sixteenth of a hertz at 0, about 6 Hz at 35, and about 50 Hz at 99.",
            ),
            (
                "delay",
                "How long it waits before fading in, after a key pressed after silence, 0 to 99. 0 is no wait. 99 is nearly three seconds, followed by most of a second more to fade in.",
            ),
            (
                "key sync",
                "1 starts the wave from the top of its cycle at a key pressed after silence. 0 lets it keep running.",
            ),
            (
                "wave",
                "Its wave, 0 to 5: triangle, saw down, saw up, square, sine, and sample and hold, which is a new random level each cycle.",
            ),
        ],
        outputs: &[
            ("LFO", "The wave, from -1 to 1."),
            ("fade", "How far it has faded in after its delay, from 0 to 1."),
        ],
        settings: &[],
    },
    About {
        name: "sound script",
        text: "Sounds of things happening: a knock, something dropped, a ball rolling, a creak, a ratchet, a motor, an engine, water, wind, a gunshot. You do not build a room and throw things around in it. You write a script that says what happens and when.\n\nA script is made of parts. Each part is one kind of sound source, such as a struck object or a motor. Most kinds have a body: an object with a shape, a size and a material, which rings when something hits or drives it. Each part has a list of points. A point has a time, in seconds from the start of the script, and an action. The action either triggers the part or sets one of the part's values. Triggering does whatever the part does once: a struck body is hit, a dropped one falls, a blast goes off.\n\nIt is set up like the MSEG. The parts setting is the number of parts, and each part's points setting is the number of points it has. Unlike the MSEG, a point has a time and not a length, so moving one point does not move the others. Every value of a part is also an input. The input is the value's starting point, before any point changes it.\n\nThe length is where the script ends. Triggers at or after the length do not happen, and parts that run continuously, such as wind or a motor, stop there. With the loop setting, the script repeats instead of ending: forward, backward, or back and forth. The loop can end when you release the key, after a number of loops, or after a time. Bodies keep ringing through the loop point and after the script ends.\n\nEach note plays the script from its start. Parts are normalized to about the same loudness, whatever they are, so you balance a script with the parts' levels. A motor or an engine is as loud as its level at the fastest speed its script gives it.\n\nThe blueprint setting writes a whole script for you: a campfire, a valve, a car's engine, rain. Choose one and then change anything in it. Use the object-based kit instead when you want things to move, collide and break by themselves.",
        inputs: &[
            ("pitch", "Transposes every body in the script, in semitones. At 0 each body is at the pitch its size and material give it. Connect the note's pitch here to play a struck object in tune."),
            ("length", "How long the script is, in seconds. The script ends here, or loops back if the loop setting is on. Triggers at or after this time do not happen. Continuous parts, such as wind, a motor or ticking, stop at the end. A change takes effect at the start of the next loop. With tempo sync on, the length, the loop time and every point's time follow the host's tempo: at 120 beats a minute, half a second is one beat."),
            ("loop time", "How long the script loops, in seconds, when the loop ends after a time. It stops at that moment, even in the middle of a loop."),
            ("part # level", "The part's volume, in dB. At 0, parts are about as loud as one another."),
            ("part # direction", "The angle of the part around the listener, in degrees. With the compass convention, 0 is ahead and 90 is to the right. The angle convention setting changes this to the unit circle, where 0 is to the right and 90 is ahead."),
            ("part # elevation", "The angle of the part above or below the listener, in degrees. 90 is straight up."),
            ("part # distance", "How far the part is from the listener, in metres. At 0 it is at the listener's position, whatever its direction. The studio is 5 by 4 by 3 metres, with the listener 1.2 metres from the wall behind and 1.3 metres above the floor. A part placed beyond a wall or under the floor is nearly silent, so use the open surroundings for anything far away."),
            ("part # speed", "Speed, in metres a second. For a struck or ticking part it is the speed of each hit: faster is louder and a little brighter. For rolling and rubbing it is how fast the object moves along the body. For wind it is the speed of the air."),
            ("part # strike point", "Where along the body the part is hit, from 0 to 1. This changes which of the body's modes ring: the middle of a bar is duller than a point near its end."),
            ("part # contact point", "Where along the body the rolling or rubbing object is, from 0 to 1. This changes which of the body's modes ring. Move it as a ball rolls, and the sound changes along the way."),
            ("part # height", "How far a dropped part falls before it first lands, in metres. Higher lands later and harder."),
            ("part # bounce", "How much of its speed a dropped part keeps at each bounce, from 0 to 0.99."),
            ("part # tumble", "How much a dropped part tumbles, from 0 to 1. At 0 it bounces like a ball. Higher, it lands on one end and then the other, loses a different amount of speed at each bounce, and is hit in a different place each time, like a shell casing or a spoon."),
            ("part # length", "How long the dropped object is, in centimetres. It sets how soon the other end lands when the object tumbles."),
            ("part # rate", "How often it happens, on average. For ticking, the number of ticks a second, in Hz. For crackling, the number of snaps a second. For liquid, the number of bubbles a second: tens are a trickle and hundreds a stream. 0 is silent."),
            ("part # variation", "How much the repeats differ from one another, from 0 to 1. For ticking, it varies each tick's timing and strength. For rubbing, it varies the grip from one catch to the next, which stops a creak from sounding like a comb filter. For a motor, it makes the poles unequal, which adds a buzz at the rotation speed. For an engine, it makes the cylinders unequal and each firing different from the last, which is the lumpy sound of an idle."),
            ("part # off centre", "How far off centre the wheel or the motor's weight is, from 0 to 1. For ticking, the ticks swell and fade once per turn. For a motor, it adds a hum that grows with the square of the speed."),
            ("part # tick-tock", "How much weaker every second tick is, from 0 to 1. Above 0 you hear a tick and a tock."),
            ("part # minimum speed", "The speed of the weakest hits of a crackling part, in metres a second."),
            ("part # maximum speed", "The speed of the strongest hits of a crackling part, in metres a second."),
            ("part # size spread", "How the sizes are distributed. Higher gives more small ones and fewer large ones. For crackling it is the size of the snaps, and for liquid the size of the bubbles."),
            ("part # slip", "How much a rolling part slides, from 0, pure rolling, to 1, pure sliding. Sliding is about three times as rough."),
            ("part # lumps", "How far from round a rolling part is, from 0 to 1. Its sound swells and fades once per turn."),
            ("part # patchy", "How much the surface changes from one stretch to the next as a part rolls along it, from 0 to 1."),
            ("part # flat spots", "How often a flat spot or a seam on a rolling part touches the surface, from 0 to 1, as a share of its turns. When it does, the part taps or skids for a moment."),
            ("part # press", "How hard the part is pressed against its body. For rolling, as a multiple of its weight. For rubbing, in newtons."),
            ("part # stiffness", "The stiffness of the spring that holds a rubbing part, in newtons a metre. At 0 the part is held rigidly, like a bow, and the body sings at its own pitch, if it is one that rings for long: a bowl or a glass, not a board. Above 0 the part sticks and slips again and again, which is a creak. The creak gets faster as the speed rises. A new rubbing part creaks."),
            ("part # mass", "The mass of the rubbing object, in grams. It matters only when the stiffness is above 0."),
            ("part # grip", "The friction between a rubbing part and its body while they are stuck together. Higher sticks harder."),
            ("part # slip range", "The range of sliding speeds, in metres a second, over which friction drops once the two start to slide. About 0.25 suits a body that sings. A few thousandths suits a creak, which lets go all at once."),
            ("part # rotation speed", "How fast the motor or the engine turns, in turns a second. 0 is stopped. Automate it with points to start it and let it run down. An engine's note is its cylinders times half this: a four-cylinder engine idling at 15 turns a second, which is 900 a minute, fires 30 times a second."),
            ("part # width", "How long each of the motor's pulses is, as a share of the time between them, from 0.05 to 1. Shorter is buzzier."),
            ("part # wobble speed", "The rotation speed, in turns a second, at which the off-centre weight pulls as hard as the motor's poles push."),
            ("part # rub", "How much friction noise the motor makes, from 0 to 1: brushes, bearings, air. The noise is louder as each pole passes."),
            ("part # flutter", "How much the motor's speed wavers by itself, from 0 to 1. At 1 it wavers by about one part in a hundred, a few times a second. A little of it stops the motor from sitting exactly on one of its body's resonances."),
            ("part # throttle", "How hard the engine is driven, from 0 to 1. Higher makes each firing stronger and sharper."),
            ("part # pipe length", "The length of the engine's exhaust pipe, in centimetres. The pipe rings at its own pitches, and a longer pipe is lower: 150 cm rings at 83 Hz and its odd multiples."),
            ("part # muffling", "How much the engine's silencer takes away, from 0, a straight pipe, to 1. Higher is duller and rings less."),
            ("part # uneven firing", "How unevenly the engine's cylinders fire around its cycle, from 0 to 1. At 0 they are evenly spaced. Higher gives the burble of a V-twin or an American V8."),
            ("part # mechanical noise", "How much of the engine's valve gear and intake you hear, from 0 to 1: a clatter and a hiss that swell with each firing."),
            ("part # smallest bubble", "The radius of the smallest bubble, in millimetres. Small bubbles are high: 0.3 mm rings at 10 kHz."),
            ("part # largest bubble", "The radius of the largest bubble, in millimetres. Large bubbles are low: 3 mm rings at 1 kHz."),
            ("part # rise", "How much a bubble's pitch rises as it fades, from 0 to 1. A rising pitch is the plink of a drip near the surface."),
            ("part # depth", "How much bubbles of the same size differ in loudness, from 0, all the same, to 1."),
            ("part # bubble", "The radius, in millimetres, of the single bubble made when a liquid part is triggered. Set the rate to 0 and use triggers for single drips."),
            ("part # duration", "How long a blast's pressure pulse lasts, in milliseconds. Half a millisecond is a pistol's crack. Tens of milliseconds are a boom."),
            ("part # falls", "How fast a blast's pressure drops. 1 is the standard blast wave."),
            ("part # shock", "At 0.5 or above, a triggered blast is a shock wave: the N-shaped wave of something moving faster than sound, like a whip crack or a bullet passing."),
            ("part # opening size", "The size of the thing the air passes, in millimetres: a wire's thickness or a nozzle's width. Together with the speed it sets the pitch. The pitch in Hz is a fifth of the speed divided by this size in metres."),
            ("part # tone", "From 0, a roar about two octaves wide, to 1, a whistle."),
            ("part # gusts", "How much the wind's speed varies by itself, from 0 to 1."),
            ("part # gust rate", "How often the gusts come, in Hz."),
            ("part # loudness growth", "How much louder the wind, the motor or the engine gets as it speeds up, from 0, the same loudness at every speed, to 1, as steeply as the real thing. A motor is not made any louder below a quarter of its fastest speed, so it fades as it runs down."),
            ("part # reference speed", "The speed, in metres a second, at which the wind is exactly as loud as its level."),
            ("part # value #", "Not used. It is a placeholder, so that every part's values keep their numbers when another part changes kind."),
            ("part # point # time", "When this point happens, in seconds from the start of the script."),
            ("part # point # value", "The number this point sets its value to, in that value's unit. A point that triggers does not use it."),
        ],
        outputs: &[
            ("audio", "The script in stereo, as a pair of microphones hears it in its surroundings."),
        ],
        settings: &[
            ("blueprint", "A ready-made script: a campfire, a steam hiss, a pneumatic valve, an explosion, a car's engine, rain, footsteps, and many more. Choosing one replaces the whole script with it: its parts, their points, the length, the loop and the surroundings. You can then change anything. Anything that was modulating the old script's values or points is disconnected. Sounds that go on, such as a fire or an idling engine, loop while you hold the key. Sounds that happen once, such as a shot or a door, play to their end. None leaves the script as it is."),
            ("parts", "The number of parts in the script, from 1 to 16. Each part appears as its own category. A new part is a struck board with no points."),
            ("loop", "Whether the script repeats when it reaches its length. Off: it plays once. Forward: it starts again from the beginning. Backward: every pass plays from the end to the beginning. Back and forth: it plays forward, then backward, and so on. Going backward, values move in reverse and triggers happen in reverse order. Bodies keep ringing across the loop point."),
            ("loop ends", "When a looping script stops. At the loop's end after the key is released: it finishes the loop it is in. When the key is released: it stops at once. After a number of loops, or after a time: the key does not matter. When it stops, continuous parts stop and whatever is ringing fades out naturally."),
            ("loop count", "How many times the script plays, when the loop ends after a number of loops. In back and forth, each direction counts as one."),
            ("loop randomness", "Whether each loop sounds different. New each loop: random details, such as the timing of crackles, are different in every loop. Same each loop: every loop repeats the first one exactly. In both cases every note sounds the same as the last note."),
            ("surroundings", "The space the whole script is heard in. Studio: a room with a wooden floor and treated walls, which adds a short, quiet reverb. Open: outdoors, with only the ground, so the sound is dry. Wood: outdoors among trees, which add a long, thin tail of echoes. The difference is small on a quiet knock and clear on a gunshot."),
            ("ground", "The material of the ground, outdoors."),
            ("trees nearest", "The distance to the nearest trees, in metres. Their echo comes back first."),
            ("trees furthest", "The distance to the furthest trees, in metres, up to 170."),
            ("tree density", "The number of trees per hectare. 50 is a park, 500 a wood, 2000 a thicket."),
            ("echoes", "The volume of the wood's echoes, in dB. At 0 they are as loud as real tree trunks reflect, which is very faint. 30 is the default: a quiet tail you can hear after a knock."),
            ("angle convention", "How the parts' directions are measured. Compass: 0 is ahead and 90 is to the right. Unit circle: 0 is to the right and 90 is ahead."),
            ("housing", "Whether the script has a housing: a case that parts can be inside, like the body of a drill. Its panels ring with the parts attached to them, and its walls muffle the sound inside."),
            ("housing material", "The material of the housing."),
            ("housing size", "The length of the housing, in centimetres."),
            ("housing wall", "The thickness of the housing's walls, in millimetres."),
            ("housing openness", "From 0, sealed, to 1, the lid off. Sealed, the sound inside loses 6 dB per octave."),
            ("housing coupling", "How firmly the parts inside are attached to the housing, from 0 to 1. Higher makes its panels ring more."),
            ("housing resonance", "How much the air inside the housing resonates, from 0 to 1."),
            ("part # name", "A name of your own for the part, such as boom or casing. The part's category is then listed by this name instead of its number. Leave it empty to list it as part 1, part 2 and so on. Its inputs and settings keep their numbered names in patch files and on the command line."),
            ("part # kind", "The kind of sound source the part is. Struck: a body hit once at each trigger. Dropped: a body that falls at a trigger and bounces until it rests. Ticking: a body hit at a steady rate. Crackling: a body hit at random times. Rolling: an object rolling or sliding along a body. Rubbing: an object dragged along a body, which creaks or sings. Motor: a motor inside a body. Liquid: bubbles. Blast: a blast or a shock wave at each trigger. Wind: moving air. Engine: a combustion engine, heard through its exhaust. Changing the kind resets the part's own values to the new kind's defaults."),
            ("part # shape", "The shape of the part's body. It sets how the body's modes are spaced."),
            ("part # material", "The material of the part's body. You hear it mostly in how long the body rings: steel for seconds, oak for a fraction of a second."),
            ("part # size", "The length or width of the body, in centimetres. Larger is lower."),
            ("part # thickness", "The thickness of the body or of its wall, in millimetres."),
            ("part # modes", "The number of modes calculated for the body, from 1 to 32. A plate or a box gets more modes added above these, up to 128 in total."),
            ("part # ring", "How long the body rings, as a multiple of what its material gives. 2 rings twice as long."),
            ("part # decay", "How long the body's lowest mode takes to fade by 60 dB, in seconds. 0 uses the material's own decay."),
            ("part # damping", "How much the body's support damps it. The number is how many times per second every mode loses an extra 60 dB. 0 is hanging free. 25 is held in a hand."),
            ("part # knock", "How much of the body's own impact thud you hear, from 0 to 1. Use 1 for an object that is itself dropped. A steel ball rings far above hearing, so its knock is all you hear of it."),
            ("part # beating", "How imperfect a round body is, from 0 to 1. A tube, a bowl or a shell then beats, like a struck singing bowl or a dropped shell casing."),
            ("part # striker material", "The material of the object that hits, rolls on or rubs the body. For a dropped part, it is the floor."),
            ("part # striker mass", "The mass of the object that meets the body, in grams. Heavier gives a longer, duller hit."),
            ("part # striker radius", "The radius of the object where it touches the body, in millimetres. Smaller gives a shorter, brighter hit."),
            ("part # normalize", "Whether the part is made about as loud as every other part. Off, it is as loud as the physics makes it, which puts a bead far below a hammer."),
            ("part # speed to loudness", "How much louder a faster hit is, from 0 to 1. At 1 it behaves like a real hit. At 0 the speed changes only how hard the hit sounds, and the level alone sets the loudness."),
            ("part # in housing", "Whether the part is inside the housing."),
            ("part # poles", "The number of pulses the motor gives per turn. Its whine is at this number times the rotation speed."),
            ("part # cylinders", "The number of cylinders the engine has, from 1 to 16. Each fires once every two turns."),
            ("part # seed", "The random seed for the part. The same seed gives the same sound on every note."),
            ("part # points", "The number of points the part has, from 0 to 256. Each point appears as its own category inside the part. A new point is half a second after the last one and has the same action."),
            ("part # point # action", "What this point does. Trigger: the part does its one-off action, such as a hit or a drop. Any other choice is the value this point sets."),
            ("part # point # curve", "How the value moves from this point to the next point that sets the same value. Hold: it stays until the next point. Linear: a straight line. Exponential: equal ratios in equal times, which is how the ear hears a rate or a pitch change evenly. Smooth: slow at both ends."),
        ],
    },
    About {
        name: "hologram",
        text: "A source of glitch textures: beeps, chirps, metallic hums and noise, the kind often called holograms. Sound designers make them by playing hours of ambient music hundreds of times too fast, through a resampler with no filter. This kit makes the same sound without the music.\n\nIt composes a piece of music from the seed: pads, melodies, an arpeggio, a bell, a bass, drums, bursts of noise and a voice that glides. The piece is never played. The kit only reads it at the speed, and everything in it folds down into the range you hear. A held note becomes a beep. A glide becomes a chirp. A drum becomes a click. Vibrato becomes a metallic ring. Nothing in the piece repeats on a regular beat, so the texture has no rhythm.\n\nUnder the piece is the ground: a low drone of evenly spaced tones, with longer tones that call over it in the piece's key. The ground is made as you hear it, so it stays where it is at any speed.\n\nEach key plays its own place in the piece, and the same key always plays the same texture. Change the seed for a new piece, or move the position to hear more of this one. A lower speed gives longer beeps and more space. A higher speed gives a denser, noisier texture.\n\nThe four pitches tune the texture. Set one to a frequency and you hear a steady tone there, with the pads drawn to it. Use them to put a bass under the glitches, or to make the texture fit a key.\n\nThe kit does not stop by itself. Put an envelope after it to shape each note.",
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
                "How far the piece's notes are moved off its beat, from 0 to 1. It matters most at low speeds, where notes on a strict beat would sound like a rhythm.",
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
                "The level of the ground, from 0 to 1. 0.5 is the default. The ground is a low drone in the piece's key, which each seed tunes and voices differently, plus the longer tones that call over it. It does not move with the speed. At 0 there is none, and the texture is only what folds.",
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
                "On by default, so a note always begins at its key's place and sounds the same each time. When off, each voice continues from where it last was.",
            ),
            (
                "density",
                "How much of the piece plays at once, from 0 to 1. 0.5 is the default. Lower leaves fewer instruments and more rests, so the texture is sparse. Higher fills it in, until at 1 every instrument plays without a rest.",
            ),
            (
                "patterns",
                "How much of the piece comes back, from 0 to 1. 0.5 is the default: an instrument repeats a short motif within each part of the piece. Lower breaks the motifs up, until at 0 no two notes are the same. Higher makes parts of the piece share the same few themes, so the same runs of blips return.",
            ),
            (
                "change",
                "How quickly the piece moves on, from 0 to 1. 0.5 is the default. At 0 its parts are four times as long, so the texture holds steady. At 1 they are a quarter as long, so it flickers from one sound to the next.",
            ),
            (
                "regularity",
                "How even the lengths of the piece's parts are, from 0 to 1. 0 is the default, where no two are the same length and the texture has no beat. Higher values make them more similar, until at 1 they are all the same length and the texture pulses.",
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
                "How different the parts of the piece are from one another, from 0 to 1. 0.5 is the default. With more variety, some parts are busier than the density and some emptier, each instrument plays longer or shorter notes from one part to the next, and most parts have their own colour: a band of pitches where they are loudest. A busier part is turned down so that it is no louder than the rest, so the dynamics input alone sets how loud the parts are relative to each other. At 0 every part is composed the same way.",
            ),
        ],
    },
    About {
        name: "object-based",
        text: "It was originally an Instrument Kit; we all like those. But you notice a large physics engine conspicuously attached to the side, and I seem to have misplaced some of the covers on the wires.\n\nObject-based Kit (trademark registered nowhere, and in 0 other countries) simulates modal resonators in a room: bars, tines, plates, rods, balls, shells, bowls and boxes of steel, glass, oak, rubber and more, struck or thrown by the notes. The nature of the simulated room and objects can be adjusted drastically and in detail.\n\nIt also includes gravity, a room of any size whose floor, walls and ceiling can each be a different material or open, adjustable mics (a spaced pair, a coincident pair, or ORTF), and an Editor Panel, on Alt+E. Editor Panel can show you the status of the objects in the room, and keeps a log of object and wall collisions for debugging a patch. Objects hit harder the faster they are moving, with no upper limit. Struck past their strength, they fail the way their material does: metal dents out of tune, glass shatters, wood cracks.\n\nThere are two reasons not to use this over the Instrument Kit: it is much more demanding on CPU and memory, and the UX can be very daunting. Also, per-voice modulation is only partially supported, because the physics engine is run once globally: a per-voice modulator reaches it as the newest note's value.",
        inputs: &[
            ("level", "The volume of everything the microphones pick up, in dB."),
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
                "Which way the pair faces, in degrees from north: 90 is east. Anything to its left is heard on the left.",
            ),
            (
                "microphone spacing",
                "How far apart a spaced pair is, in metres. Wider gives a wider stereo image with a hole in the middle. 0 is mono.",
            ),
            (
                "reflections",
                "How loud the first echoes off the room's surfaces are, in dB, relative to the level the surfaces themselves would produce. At -60 the room sounds as if it has no walls.",
            ),
            (
                "reverb",
                "How loud the room's reverb tail is, in dB, relative to the level its size and surfaces produce.",
            ),
            (
                "gravity",
                "How fast things fall, in metres per second squared: 9.81 is the Earth's, 1.6 is the Moon's, and below 0 things fall upward.",
            ),
            (
                "heaviest",
                "The maximum mass of a thrown or struck-away object, in kilograms. An object that would be heavier, because it is tuned low or sized big, is made smaller, and a tuned object keeps its pitch. The default is 40, a few bowling balls. Much heavier, and it bends the floor further than it should.",
            ),
            (
                "floor pitch",
                "Shifts the floor's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the floor.",
            ),
            (
                "floor decay",
                "How long the floor's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "floor level",
                "How loud the floor rings, in dB. This does not change how the floor affects the things that hit it.",
            ),
            (
                "ceiling pitch",
                "Shifts the ceiling's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the ceiling.",
            ),
            (
                "ceiling decay",
                "How long the ceiling's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "ceiling level",
                "How loud the ceiling rings, in dB. This does not change how the ceiling affects the things that hit it.",
            ),
            (
                "north wall pitch",
                "Shifts the north wall's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the north wall.",
            ),
            (
                "north wall decay",
                "How long the north wall's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "north wall level",
                "How loud the north wall rings, in dB. This does not change how the north wall affects the things that hit it.",
            ),
            (
                "east wall pitch",
                "Shifts the east wall's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the east wall.",
            ),
            (
                "east wall decay",
                "How long the east wall's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "east wall level",
                "How loud the east wall rings, in dB. This does not change how the east wall affects the things that hit it.",
            ),
            (
                "south wall pitch",
                "Shifts the south wall's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the south wall.",
            ),
            (
                "south wall decay",
                "How long the south wall's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "south wall level",
                "How loud the south wall rings, in dB. This does not change how the south wall affects the things that hit it.",
            ),
            (
                "west wall pitch",
                "Shifts the west wall's modes, in semitones, from its own pitch, or from A 440 when it is tuned. Connect a macro here to play the west wall.",
            ),
            (
                "west wall decay",
                "How long the west wall's lowest mode rings, in seconds. Its higher modes fade in the same proportion as its material's. At 0, it rings like its material, but damped ten times by the building that holds it. Without that damping a wall would boom for seconds.",
            ),
            (
                "west wall level",
                "How loud the west wall rings, in dB. This does not change how the west wall affects the things that hit it.",
            ),
            (
                "distance falloff",
                "How much quieter things are when they are further from the listener. At 100 percent it is the same as in air: 6 dB quieter each time the distance doubles. At 0, everything is as loud as it would be at a metre, near or far. You can still hear how near or far it is from its delay, reflections and reverb. Use it to play the kit evenly wherever its notes land.",
            ),
            (
                "doppler",
                "How far a moving object's pitch bends as it passes. At 1 it is the same as in air: a ball at 40 metres a second passing the listener sweeps from about two semitones up to two down. At 2 it bends twice as far, and at 0 not at all. Changes of motion, such as a fly-by or a bounce, bend by this amount. An object that approaches steadily returns to its own pitch over about 0.3 seconds, so that the room keeps its size.",
            ),
            (
                "repair",
                "A gate that repairs every object. Each time it rises past 0.5, dents, cracks, and broken pieces are cleared and every object sounds like new.",
            ),
            (
                "variation",
                "How much each note differs from the previous note of the same key, like a human hand. At 1, a note differs by up to a tenth of its speed and a tenth of the way along where it strikes, in addition to everything else the room randomizes. At 0, every note of a key is the same as the previous one, so a pattern sounds the same every time it repeats.",
            ),
            (
                "object # x",
                "Where the object stands, east from the west wall, in metres. For one for each key, this is where middle C's object stands, and the other keys go east and west of it by the spacing. When moved, it travels there smoothly, and anything touching it feels the movement: modulate a placed shell's x with an envelope and the beads inside it are shaken.",
            ),
            ("object # y", "Where the object stands, north from the south wall, in metres."),
            ("object # z", "How high the object is, in metres from the floor."),
            (
                "object # size",
                "How big the object is, in centimetres: a bar's or tine's length, a ball's, shell's, or tube's width, or a plate's side. Bigger is lower: a bar twice as long sounds two octaves lower. Not used while it is tuned.",
            ),
            (
                "object # thickness",
                "How thick the object is, in centimetres: the thickness of a bar or a plate, the wall of a shell or tube, or the diameter of a rod. Thicker is higher and stiffer. A closed shell changes only a little, because its whole skin rings. A thin object glides further when it is struck hard.",
            ),
            (
                "object # pitch",
                "Shifts every mode of the object, in semitones. When tuned, the lowest mode is the key's pitch shifted by this. When untuned, it is the pitch set by its size, shifted by this.",
            ),
            (
                "object # level",
                "How loud the object sounds, in dB, without changing how it moves or how hard it strikes back.",
            ),
            (
                "object # decay",
                "How long the lowest mode rings, in seconds, until it has faded by 60 dB. 0 uses the material's own decay: steel rings for many seconds, wood for a fraction of a second.",
            ),
            ("object # top decay", "How long the sound around 4 kHz rings, in seconds. 0 uses the material's own."),
            (
                "object # spacing",
                "For one for each key, how far apart the keys' objects are, in centimetres, east to west. Below 0, the high keys are to the west.",
            ),
            (
                "object # strength",
                "How hard a blow must be before the object fails, as the speed of the blow in metres a second. 0 uses the material's own: glass 3, oak 6, steel 12. Rubber and felt never fail.",
            ),
            (
                "object # glide",
                "How far the object's pitch rises when its movement is large, in semitones. A hard hit starts sharp and falls to pitch as it fades, like a drum or a gong. A plate, a shell, or a box glides by this amount when its movement is as large as its thickness, because it stretches when it bends. A bar, a tine, or a rod glides by this amount only when its movement is as large as its length, so it needs far more glide for the same rise. Below 0 it starts flat and rises. Every mode glides the same way, each by a slightly different amount, and by at most an octave.",
            ),
            (
                "object # wobble",
                "How far a blow at 3 metres a second makes the object's pitch wobble, in semitones, like a thunder sheet or a flexed saw. Harder blows wobble more, and the wobble fades with the sound.",
            ),
            (
                "object # wobble rate",
                "How fast the wobble is, in hertz. With wobble quickening, this is the rate once it has settled.",
            ),
            (
                "object # drive",
                "How much the object stiffens when its movement is large. A hard blow then adds higher harmonics and rounds the wave toward a square, like a thin metal bowl or a cymbal that is dropped or struck hard. Acoustics calls this brassiness. It is gentle, happens around the blow, and fades as the sound does. It is a spring inside the object, so it gives back the energy it takes and grows with the blow, unlike a clipper placed after it. At 1, a movement as large as its thickness (a plate, a shell, a box) or its length (a bar, a tine, a rod) adds as much stiffness again as its lowest mode's own spring. It stiffens by at most about four and a half times that. 0 is none.",
            ),
            (
                "object # mouth elevation",
                "For a bowl, which way its mouth faces when it is created, in degrees up from level: 90 is mouth up and -90 is mouth down, like an upturned bowl, a lid, or a coconut half set down to make a clop. A bowl touches things with its rim and its dome. It rocks, tips, and rolls around on its rim. The air inside it rings, and rings lower as its rim closes against the surface its mouth faces. A bowl used as a striker leads with its mouth.",
            ),
            (
                "object # count",
                "For an object inside an object, how many there are, from 0 to 16. Each is simulated as a separate body: beads you can hear one by one.",
            ),
            (
                "object # grains",
                "For an object inside an object, how many additional grains there are, up to 5000, simulated together as a cloud: rice, seeds, sand, or shot. This is the hiss of a shaker, which 16 beads can't make. When shaken, the cloud is thrown from wall to wall and the grains are stirred. They ring their container at random as they strike it and click against each other. They are silent at rest and in free fall, and make a short chick sound when they land. Their size, material, and roundness are the object's. If there are too many to fit in their container, they are made smaller.",
            ),
            (
                "object # solidity",
                "For a ball, how solid it is, from 0, the thinnest possible skin, to 1, completely solid. Its wall is that share of its radius. A small solid ball rings far above the range of hearing, so you hear its knock instead: a click as long as its impact. The click is brighter when the ball is smaller and faster, and when the surface it hits is harder: a steel ball a centimetre across on oak clicks up to about 12 kHz, and one five centimetres across up to about 3 kHz. The softer of the two, the oak or the ball, sets the click, and you hear the ball's own material in how it bounces. A hollowed ball rings like a closed shell, with its whole skin, and lower when its wall is thinner. It is also lighter, and its skin flexes when it is struck. A hollow ball can hold an object inside it.",
            ),
            (
                "object # end",
                "For a tube, the share of its mass that is in a solid end, from 0 to 0.9: a casing's base, or a shotgun shell's brass head. The end makes it heavier, while its wall rings as before. The end takes that share of every blow without flexing: a thin open tube dents, rings, and hardly leaves the floor, but with a heavy end it bounces.",
            ),
            (
                "object # roundness",
                "How round it is, from 1, a sphere that rolls, to 0, a grain that does not. A marble rolls around the inside of a bowl for seconds. Seeds, rice, and the beads of a shaker tumble and slide to a stop. When it is less round, its friction slows it as it rolls.",
            ),
            (
                "object # rim gap",
                "For a bowl, how far its rim stays open on average, in millimetres, no matter how hard it is pressed. A rough rim never fits perfectly against a surface: a coconut half leaves a few millimetres, and a lid on a stove leaves almost none. The air in the bowl leaks out through the gap, so when a pressed bowl closes, its air sounds no lower than this gap allows. 0 seals it.",
            ),
            (
                "object # mouth direction",
                "For a bowl, which way its mouth leans, in degrees from north toward east, when it does not face straight up or down.",
            ),
            (
                "object # wobble quickening",
                "The wobble depth, in semitones, at which the wobble runs at half its wobble rate. A deeper wobble is slower, so a hard blow starts it swinging slowly, and it speeds up to its wobble rate as it fades. 0 keeps it at its rate.",
            ),
            (
                "object # bend",
                "Bends the object, in semitones. Every mode rises, and the upper modes fade because the bend traps the sound. A bent plate then sounds almost like a sine, like a flexatone or a musical saw.",
            ),
            (
                "object # rattle",
                "How likely each mode is to be cut short when the object is struck past its strength, from 0 to 1. Random modes stop ringing a moment after the blow, like a rattling or cracked part.",
            ),
            (
                "object # coupling",
                "How fast pairs of modes exchange their energy, in hertz: one fades as the other swells, and back again, like the modes of a cymbal or a gong. 0 is none.",
            ),
            (
                "object # spin",
                "How long a thrown object spins on its edge once it comes to rest, in seconds. It ticks faster and faster as it settles and then stops abruptly, like a coin or a lid spun on the floor. 0 is none.",
            ),
            (
                "object # density",
                "A multiplier for its material's density. At 0.1, steel is as light as balsa: it rattles around like a ping-pong ball but rings like steel. A lighter object stops and starts more quickly. An untuned object rings higher when it is lighter, and a tuned one is made bigger to keep its pitch.",
            ),
            (
                "object # stiffness",
                "A multiplier for its material's stiffness. When stiffer, an untuned object rings higher, and every blow on it is shorter and brighter. When softer, it rings lower and duller, and its blows are longer.",
            ),
            (
                "object # bounce",
                "A multiplier for how much of the speed is kept in every collision it is part of. By default a collision keeps the lower of the two materials' amounts. The result is limited to all of the speed. At 1.5, a rubber ball on oak bounces about twice as high.",
            ),
            (
                "object # friction",
                "A multiplier for its material's friction: how much a glancing blow makes it spin, and how far it slides before it rolls.",
            ),
            (
                "object # knock",
                "How loud the object's knock is, in dB, relative to its level. The knock is the sound its sudden stops produce as a whole, such as the sharp tick of a hard ball landing on a hard floor. It is separate from the ringing of its modes.",
            ),
            (
                "object # shards",
                "How many pieces each mode it loses becomes, from 1 to 8. Each piece has a slightly different pitch and flight path: 4 makes a shatter four times as full. One blow breaks off at most 32 pieces. Each piece counts toward most objects, which you might need to raise.",
            ),
            (
                "object # audio",
                "The sound fed into the object. Its sound setting decides what to do with it: carry it, open it with its hits, or shake its modes with it.",
            ),
            (
                "object # mode # level",
                "How loud this mode of the object sounds, as a multiplier: 0 silences it. Connect an envelope or an LFO to shape one mode alone. It changes what you hear, not how the mode moves.",
            ),
            ("object # mode # pitch", "Shifts only this mode of the object, in semitones."),
            (
                "launcher # slowest",
                "How fast the launcher strikes or throws for the softest note, in metres a second. A hand on a marimba is about 1 to 5. There is no limit.",
            ),
            (
                "launcher # fastest",
                "How fast it strikes or throws for the hardest note, in metres a second. Notes in between are scaled by their velocity, evenly in ratio: from 0.5 to 50, half velocity is 5.",
            ),
            (
                "launcher # distance",
                "How far from the object the striker starts, in metres. At 0 it strikes immediately, already moving. From further away, it flies there, arrives that much later, and falls on the way if gravity has time to act. For a throw that starts short of what it hits, this is how far short.",
            ),
            (
                "launcher # strike point",
                "Where along the object it strikes, from 0 to 1. Modes that have a node there, a point that does not move, are not heard: near the end of a bar every mode sounds, and in the middle the odd ones drop out. Only a bar, a tine, a rod, a plate, or a box has such points. Every mode of a ball, a shell, a tube, or a bowl sounds wherever it is struck, because each mode is a pair, rotated a quarter of a wave from each other around the object.",
            ),
            (
                "launcher # striker size",
                "How big the striker is, in centimetres: a ball's width, or a stick's length. A bigger ball is heavier and duller.",
            ),
            (
                "launcher # striker mass",
                "How heavy the striker is, in grams. At 0, its size and material set its mass. A heavy striker at the same speed is louder and darker. A light one at a high speed is sharp and bright. When the striker is an object, this is the mass of the hand holding it, added behind it while it is held: a coconut half held in a hand strikes with a few hundred grams behind it.",
            ),
            (
                "launcher # lifting",
                "How fast the hand lifts the striker away after it strikes, in metres a second. The striker stops where it struck and keeps ringing. What this changes is the air: a bowl used as a striker lets the air back in between its rim and the surface it struck as fast as it is lifted. The air drawn in through the widening gap and the air the bowl pushes as it rises almost cancel outside. So two coconut halves pulled apart are nearly silent at any speed, a whoosh at most, like real ones.",
            ),
            (
                "launcher # stroke",
                "How far a holding hand moves the object it holds, in centimetres: a few for an egg shaker.",
            ),
            (
                "launcher # hand rate",
                "How many strokes a second a hand makes. For a holding hand moving on and on, each direction is one stroke. For a rolling hand, each stroke is a strike. With tempo sync on, 8 at 120 BPM is sixteenth notes, and it follows the tempo.",
            ),
            (
                "launcher # pressure",
                "How hard a rubbing hand presses its stick on the object it rubs, in newtons: about ten for a singing bowl. With more pressure, the tone builds sooner and is louder. With less, the stick slips and the tone never starts.",
            ),
            (
                "launcher # grip play",
                "How loosely a holding hand holds, in millimetres. This is how far the held object slides along the stroke, half in each direction, before it knocks against the hand. The hand is made of the striker material. 0 holds it firmly, so it only follows the hand. Only a loose or launched object slides: a placed object moves with the hand however it is held. At about a centimetre, a shaker clacks against the fingers at every change of direction. With a hard material, that is a shaker and castanets at once.",
            ),
            (
                "launcher # x",
                "Where a thrown object starts, east from the west wall, in metres. For a strike, where a launched-only object is created to be struck away.",
            ),
            (
                "launcher # y",
                "Where a thrown or struck launched-only object starts, north from the south wall, in metres.",
            ),
            ("launcher # z", "How high a thrown or struck launched-only object starts, in metres."),
            (
                "launcher # direction",
                "For a strike, which side the striker comes from. For a throw, which way the object is thrown. In degrees from north: 90 is east.",
            ),
            (
                "launcher # elevation",
                "For a strike, how far above the object the striker comes from. For a throw, how far upward the object is thrown. In degrees: 90 is straight down onto it, or straight up, and 0 is level.",
            ),
            (
                "launcher # spread",
                "How far each note's direction and elevation vary at random, in degrees, so that no two throws land the same way.",
            ),
            (
                "launcher # topspin",
                "How fast the thrown object, or the striker, spins as it travels, in turns a second. With topspin its top moves forward, so it dips in the air and kicks forward when it bounces. Below 0 is backspin, so it floats and bounces back. A ping-pong ball needs 50 or more. A steel ball hardly curves at any value.",
            ),
            (
                "launcher # sidespin",
                "Spin around the vertical axis, in turns a second, clockwise seen from above. It curves the object right in the air and kicks it sideways off the surface it hits. Below 0 curves it left.",
            ),
        ],
        outputs: &[
            ("audio", "What the pair of microphones picks up, left and right."),
            (
                "object # damage",
                "How broken the object is at its worst, from 0 for whole to 1 for completely gone: its modes lost, deadened, and put out of tune, any one alone breaking it as much. For one for each key, it is the worst key's object. For a launched-only object, it is the worst one in the room. The value stays until the object is repaired.",
            ),
            (
                "object # hit",
                "1 for a millisecond whenever the object hits something or is hit, and 0 otherwise. Use it for an envelope's or an oscillator's retrigger. The kit plays once for all voices, so every voice receives it.",
            ),
            (
                "object # hit speed",
                "How fast the object's last hit was, in metres a second. The value stays until the next hit. Use it to set how loud a retriggered envelope sounds.",
            ),
            ("object # broke", "1 for a millisecond whenever the object dents, cracks, or shatters."),
            ("object # shards", "1 for a millisecond whenever pieces come off the object."),
            ("floor hit", "1 for a millisecond whenever something hits the floor."),
            (
                "floor hit speed",
                "How fast the last thing to hit the floor was moving, in metres a second. The value stays until the next hit.",
            ),
            ("ceiling hit", "1 for a millisecond whenever something hits the ceiling."),
            (
                "ceiling hit speed",
                "How fast the last thing to hit the ceiling was moving, in metres a second. The value stays until the next hit.",
            ),
            ("north wall hit", "1 for a millisecond whenever something hits the north wall."),
            (
                "north wall hit speed",
                "How fast the last thing to hit the north wall was moving, in metres a second. The value stays until the next hit.",
            ),
            ("east wall hit", "1 for a millisecond whenever something hits the east wall."),
            (
                "east wall hit speed",
                "How fast the last thing to hit the east wall was moving, in metres a second. The value stays until the next hit.",
            ),
            ("south wall hit", "1 for a millisecond whenever something hits the south wall."),
            (
                "south wall hit speed",
                "How fast the last thing to hit the south wall was moving, in metres a second. The value stays until the next hit.",
            ),
            ("west wall hit", "1 for a millisecond whenever something hits the west wall."),
            (
                "west wall hit speed",
                "How fast the last thing to hit the west wall was moving, in metres a second. The value stays until the next hit.",
            ),
        ],
        settings: &[
            (
                "floor",
                "What the floor is made of. This sets how things bounce on it, how it thuds, and how much sound it absorbs. Open is no floor at all: anything that falls keeps falling forever. A new kit is a studio: an oak floor under walls and a ceiling of acoustic panels, which absorb nearly all the sound that reaches them. Foam absorbs the highs and lets the low mids ring a while.",
            ),
            (
                "floor tuned",
                "When on, the floor's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            (
                "ceiling",
                "What the ceiling is made of, or open for none, so that anything thrown high enough flies out.",
            ),
            (
                "ceiling tuned",
                "When on, the ceiling's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            (
                "north wall",
                "What the wall in front of a listener facing north is made of, or open. Sound from outside a closed wall is muffled, and a heavy wall lets only the bass through.",
            ),
            (
                "north wall tuned",
                "When on, the north wall's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            ("east wall", "What the wall to the right is made of, or open."),
            (
                "east wall tuned",
                "When on, the east wall's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            ("south wall", "What the wall behind is made of, or open."),
            (
                "south wall tuned",
                "When on, the south wall's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            ("west wall", "What the wall to the left is made of, or open."),
            (
                "west wall tuned",
                "When on, the west wall's lowest mode is at A 440, and its pitch shifts it from there. When off, it rings like a plate of its material and the room's size.",
            ),
            (
                "microphones",
                "How the pair of microphones is set up. Spaced is two microphones apart, wide and airy. Coincident is two directional microphones at one point, angled apart, which still sounds right in mono. ORTF is between the two, and is how many stereo recordings are made.",
            ),
            (
                "postprocessing",
                "What is done to the sound the microphones pick up, the way a recording engineer treats a hard hit. None is the sound as the room produces it, with every peak unchanged. Peaks limited limits the loudest peaks to -1 dB of full scale. It looks a millisecond ahead so that nothing gets past, which gives the kit a millisecond of latency. A click shorter than that adds almost nothing to how loud it sounds, so reducing its peak is hardly audible, and the hardest blows sound extreme without being loud. Set the level so that ordinary hits sit well under the limit. Highs softened also reduces the highs from 16 kHz, like a microphone does, which softens the clicks of hard blows on steel and glass. A new kit limits and softens. A patch saved before this setting existed does neither.",
            ),
            (
                "most objects",
                "How many things can be in the room at once, including the surfaces. A thrown object, a striker, and every broken piece each count as one. When the room is full, the quietest is removed.",
            ),
            (
                "object #",
                "What the object is to the room. Off is nothing. Placed puts it in the room once, fixed in place. Loose puts it there once too, but free: it hangs where it is placed, as if on an invisible shelf, until something strikes it. Then it flies, bounces, and rolls away, and returns home as its returns setting says. One for each key gives every key its own object, each positioned by the spacing and struck by the launchers that strike it. Launched only is not in the room until a launcher throws it, or strikes with it. Inside an object puts several of it, set by its count, inside another object, a shell or a ball: beads in an egg shaker, scattered inside, which fall, rattle, and settle as it is moved. Inside a placed object, they are there from the start. Inside a launched-only object, they are created with it each time it is thrown or used as a striker, and travel with it: a rattle thrown around the room. If they are too big for that many to fit, they are made smaller until they fit, and the controller says how big.",
            ),
            (
                "object # name",
                "A name of your own for the object, such as bowl or stick. The object's category is then listed by this name instead of its number. Leave it empty to list it as object 1, object 2 and so on. Its inputs and settings keep their numbered names in patch files and on the command line.",
            ),
            (
                "object # shape",
                "What shape it is:\nBall: solid, or hollow by its solidity.\nShell: hollow and closed, a hollow ball whose thin wall is its thickness. It rings high, with its whole skin: an egg shaker, a ping-pong ball.\nTube: open, twice as long as it is wide. It rings low, like a ring, by its wall bending into an oval: a can, a jar, a casing, a shotgun shell's hull. Its end can be solid.\nBowl: half a shell, open at its rim: a bowl, a bell, a lid, or a coconut half. It faces a direction, rocks and tips on the surface it lands on, and has air inside it that rings.\nBar: free at both ends, like a marimba's.\nTine: held at one end, like a kalimba's or an electric piano's.\nRod: a round bar.\nPlate: flat, clangorous like a gong.\nBox: a piece of furniture whose panels ring.\nFormula: puts the modes where you say.",
            ),
            (
                "object # material",
                "What it is made of. This sets its pitch for its size, how long it rings, how it bounces, how hard it strikes, and how it fails.",
            ),
            (
                "object # modes",
                "How many modes it rings with, from the lowest up. More is richer and costs a little more.",
            ),
            (
                "object # tuned",
                "When on, its lowest mode is at the key that strikes it, or at A 440 for a placed one, and its size follows. A thrown one is still limited to 40 kg and to half the room's smallest dimension. When off, its size sets its pitch.",
            ),
            (
                "object # loudness",
                "As it is: it is as loud as it would really be. A big bell is louder than a small one, a heavy ball louder than a light one, and a low key louder than a high one. Even: it is equally loud regardless of its size, material, and pitch, with every key within a few dB. A blow at 3 metres a second peaks at -12 dB at a metre, before its level and the kit's. For a thrown object that blow is by its own weight, and for a struck one it is by a 3 cm rubber ball. It still rings as it would, and a harder blow is still louder. The surface it lands on is not evened out: a heavy ball still rings the floor.",
            ),
            (
                "object # in",
                "For an object inside an object, which object it is in. That object's placed body holds them, and moving it, with its x, y, and z, shakes them around.",
            ),
            (
                "object # returns",
                "For a loose object, where it goes after it is struck away:\nOnce at rest: home, after it has come to rest.\nAt the next note: home when the next note is played, so each note finds it where it was placed.\nStays: wherever it ends up, until it leaves the room, which sends it home.",
            ),
            (
                "object # preset",
                "Sets everything about the object at once to match the named thing: its shape, material, modes, and tuning, and its size, thickness, solidity, roundness, end, and density. For an object that fills another object, it also sets its beads and grains. The presets are: bars and a tine tuned to the keys; a singing bowl, a coconut half, a tin can, a glass jar, an egg shaker, a wooden block; a ball bearing, a marble, ping-pong and tennis balls, mallet heads of felt and rubber; the empty casing of a 9 mm round and of a twelve-gauge shotgun shell; and shaker beads, rice, dried seeds, steel shot, and sand. You can change anything it sets afterwards. None leaves the object as it is.",
            ),
            (
                "object # presence",
                "Whether it is heard, and what it collides with. Heard is normal. Silent collides with everything and makes no sound: a wall, a shelf, or a striker no one hears. Its hits are still reported at its outputs. Invisible makes no sound and collides only with what is inside it: a cupped hand holding beads near the microphones, or a box that stops a rattle from rolling away.",
            ),
            (
                "object # when shattered",
                "What happens to its contents when it shatters completely. Lets go: it is gone, and its contents fall free around the room until it is repaired. Holds on: it keeps holding them as a shell no one can hear, and its beads still rattle in it as it is moved.",
            ),
            (
                "object # breaks",
                "How it fails past its strength. As its material means steel and brass dent, glass shatters, wood cracks, and rubber never fails. Dents put its modes permanently out of tune. Cracks make it deader and occasionally break off a piece. Shatters breaks pieces off it, and past twice its strength breaks all of it into pieces. Repair fixes any of them.",
            ),
            (
                "object # sound",
                "What sound the object makes. Its modes is its own ringing. The input from where it is plays its audio input instead of its ringing, from the object's position, so a thrown object carries the sound past you, with Doppler, echoes and everything else. The input by its hits plays its audio input only as loud as its own ringing would be, so each blow opens the sound and it fades as the ringing would. The input through its modes drives its modes with its audio input at the point where it is struck, and you hear the modes, like a resonator sounding what is played through it.",
            ),
            (
                "object # ratio formula",
                "For the formula shape, the frequency of each mode as a multiple of the lowest: a formula of n, the mode's number from 1.",
            ),
            (
                "object # level formula",
                "How loud each mode sounds: a formula of n, the mode's number from 1. For example, 1 / n makes the upper modes quieter.",
            ),
            (
                "launcher #",
                "What the launcher does with each note between its keys. Off is nothing. Strike sends a striker at an object. Throw throws an object into the room.",
            ),
            ("launcher # lowest key", "The lowest key the launcher responds to."),
            ("launcher # highest key", "The highest key the launcher responds to."),
            (
                "launcher # object",
                "Which object it strikes or throws. A placed object is struck where it stands, and one for each key at its key's position. A launched-only object is created at the launcher's position, at rest, and struck away, like a hammer hitting a ball. It flies away from the side the striker comes from. If the launcher is aimed at an object that is off, it does nothing, and you are told so. It stays aimed there.",
            ),
            (
                "launcher # striker",
                "What strikes. Ball is a ball of the striker material. Stick is a stick of it, which strikes with its tip and rings at its own pitch like a wooden stick. An object strikes with that object, as its own settings define it.",
            ),
            (
                "launcher # striker material",
                "What a ball or a stick is made of: felt and rubber are soft and round, wood knocks, and steel and glass click and ring.",
            ),
            (
                "launcher # throw starts",
                "Where a thrown object starts. At its place is the launcher's x, y, and z, and it flies from there until it hits something. Short of what it hits starts it the distance short of the first surface or placed object it would hit going straight in that direction. At a distance of 0 it hits immediately, already moving: a ball bounced off the floor the moment its key goes down.",
            ),
            (
                "launcher # hand",
                "What the hand does once the striker meets the object. Lifts takes it away. Presses holds it against the object until the key is released, which damps the object, like a dead stroke. Lets fall releases it, to bounce on the object and roll off. Holds takes hold of the object itself, with no striker, and moves it as its motion says while the key is held: an egg shaker being shaken. Rubs presses a stick of the striker material on the object and drags it along while the key is held, around the rim of a bowl or a shell, or in place on anything else, at the speed set by the velocity. Its friction, sticking and slipping, makes the object ring at its own pitch, building up over a second or two, like a singing bowl. It works best slow and pressed firmly. Too fast or too light, and the tone never builds. Damps rests a hand on the object while the key is held. It makes no sound, and the object's ringing fades twenty times as fast: a hand on a cymbal, a palm on a bar. Rolls strikes repeatedly while the key is held, at the hand rate. Its strokes alternate slightly either side of the strike point and vary slightly in time and force, like two sticks: a tremolo, a roll. The striker material is then the hand's material, which the held object knocks against when the grip has play.",
            ),
            (
                "launcher # striker sound",
                "Whether the striker, a ball or a stick, is heard. When silent, you hear only the object it strikes, for a mallet whose own knock you do not want.",
            ),
            (
                "launcher # motion",
                "How a holding hand moves the object it holds, along the launcher's direction and elevation. There and back: one stroke out when the key goes down, at the speed the velocity sets between the slowest and the fastest, and one stroke back when the key is released, so a shaker is played stroke by stroke. On and on: back and forth at the hand rate for as long as the key is held, with the stroke length scaled by the velocity. When the key is released, it finishes the stroke it was on and returns home.",
            ),
        ],
    },
    About {
        name: "grand piano",
        text: "A grand piano made from its physics. Each key has real strings and a real hammer, described by the numbers a piano maker would use: lengths, tensions, wire thicknesses, hammer weights. The strings end on a soundboard, and a pair of microphones picks up the board. Nothing in it is a recording.\n\nPlay softly and the hammer stays on the strings longer, so the note is duller as well as quieter. Play hard and it is brighter, and the bass strings growl. Each note has up to three strings, a little out of tune with one another. Together they produce the piano's two decays: a quick first fall, then a long quiet ring that beats slowly. The attack has a knock in it, because the hammer's blow also reaches the soundboard. Each note sounds where its strings meet the board, so the bass and the treble come from different places.\n\nThe instrument kit also has a piano, which is lighter on the CPU and has an exciter, a part and a body that you can swap. Pick this kit when you want a piano that behaves like one.\n\nIts settings are what the piano is made of: the strings, the bridge and the soundboard. Changing one recalculates the piano, which takes a moment and stops any notes that are sounding. Its inputs control how it is played: the hammers, the sustain, the dampers and the levels. Several come in pairs, one for the bass end of the keyboard and one for the treble, and keys in between use a value in between.\n\nWith the pedal down, every string in the piano is free, and the ones in tune with what you play ring along quietly: the halo around a pedalled note. The top keys have no dampers, like on a real grand, so they always ring along.\n\nThe first grand piano you add takes a moment to appear, while the piano is calculated.",
        inputs: &[
            ("pitch", PITCH),
            (
                "hammer speed",
                "How fast the hammer hits the strings at full velocity, in metres a second. 5 is the default, a hard blow. Raise it for a piano that can be played louder and brighter, lower it for a gentler one. It is read when a note is struck.",
            ),
            (
                "velocity curve",
                "How the hammer's speed follows the velocity. The speed is the hammer speed times the velocity raised to this power. 2 is the default: half velocity gives a quarter of the speed, a moderate note. Lower values make soft playing louder, higher values make it softer.",
            ),
            (
                "bass hammer hardness",
                "How hard the hammers' felt is at the bass end of the keyboard, as a multiple of each key's own value. 1 is the default. Higher is brighter with a sharper attack, like worn or hardened hammers. Lower is mellower, like new soft felt. Keys in between use a value between this and the treble's. It is read when a note is struck.",
            ),
            (
                "treble hammer hardness",
                "How hard the hammers' felt is at the treble end, as a multiple of each key's own value. 1 is the default. Raise it for a glassier top, lower it to take the edge off.",
            ),
            (
                "bass hammer mass",
                "How heavy the hammers are at the bass end, as a multiple of each key's own value. 1 is the default. A heavier hammer stays on the strings longer, so the note is louder, rounder and duller. A lighter one is thinner and brighter. It is read when a note is struck.",
            ),
            (
                "treble hammer mass",
                "How heavy the hammers are at the treble end, as a multiple of each key's own value. 1 is the default. Heavier gives the top more body and less sparkle.",
            ),
            (
                "felt exponent",
                "How much the felt hardens as it is pressed, as a multiple of each key's own value. 1 is the default. This sets how much the tone changes with how hard you play. Higher makes soft notes mellower and loud notes brighter, so the piano has a wider range of colour. Lower makes every dynamic sound more similar. A moderate blow stays about the same.",
            ),
            (
                "bass strike point",
                "Where the hammers strike along the string at the bass end, as a multiple of each key's own position. 1 is the default, about an eighth of the way along. Lower moves the hammer nearer the end of the string, for a thinner and more nasal tone. Higher moves it towards the middle, for a hollower tone.",
            ),
            (
                "treble strike point",
                "Where the hammers strike along the string at the treble end, as a multiple of each key's own position. 1 is the default, about a sixteenth of the way along at the top.",
            ),
            (
                "bass sustain",
                "How long the strings ring at the bass end, as a multiple of what the strings and soundboard produce. 1 is the default. 2 rings twice as long, 0.5 half as long. It is read when a note is struck.",
            ),
            (
                "treble sustain",
                "How long the strings ring at the treble end, as a multiple of what the strings and soundboard produce. 1 is the default.",
            ),
            (
                "bass damped decay",
                "How long a note at the bass end takes to stop after its key is released, in seconds. 0.3 is the default: a bass string is heavy and its damper takes a moment. A partial that does not move where the damper touches rings on a little, like on a real piano.",
            ),
            (
                "treble damped decay",
                "How long a note at the treble end takes to stop after its key is released, in seconds. 0.08 is the default. Keys above the highest damper are not stopped at all.",
            ),
            ("level", "How loud the piano is, in dB."),
            (
                "bass level",
                "How much louder or quieter the bass end is, in dB, on top of the level. 0 is the default. With the treble level, this tilts the balance of the keyboard. It is read when a note is struck.",
            ),
            (
                "treble level",
                "How much louder or quieter the treble end is, in dB, on top of the level. 0 is the default.",
            ),
            (
                "knock",
                "How much of the hammer's blow reaches the soundboard through the action and the case, in dB. 0 is the default. This is the thump in a piano's attack, most audible in the treble. Lower it for a cleaner attack. At -60 there is none.",
            ),
            (
                "knock tone",
                "How bright the knock and the key noise are, in hertz. 350 is the default, a dull thump, because the heavy case lets little else through. Higher lets more of the hammer's click through. It is read when a note is struck.",
            ),
            (
                "longitudinal",
                "How much the strings' pull along their own length moves the soundboard, in dB. 0 is the default, which is subtle. It adds the metallic ring of bass strings struck hard, and grows quickly with how hard you play. When raised a lot, it beats against the notes' own overtones, which sounds like a shimmer. At -60 there is none.",
            ),
            (
                "key noise",
                "How loud the keys are, in dB. 0 is the default. A key knocks on its bed as the note begins, harder for a harder note, and knocks again more softly as it comes back up with the damper. At -60 the keys are silent.",
            ),
            (
                "width",
                "How wide the stereo image from the microphones is. 1 is as they pick it up, 0 is mono, and 2 is twice as wide.",
            ),
            (
                "sympathetic level",
                "How loud the strings you did not play are, in dB. 0 is the default, the level the physics produces. They ring along with the notes you play wherever no damper is holding them: every string while the pedal is down, and otherwise the strings of held keys and of the top keys, which have no dampers. At -60 they are silent.",
            ),
            (
                "direct",
                "How loud the sound is that comes straight from where each note's strings meet the soundboard, in dB. 0 is the default. This is what places each note between the two microphones: it reaches the nearer one sooner and louder. Raise it for a clearer, drier stereo image with each note in its own place. Lower it for a more blended one. At -60 you hear only the soundboard's ringing.",
            ),
        ],
        outputs: &[
            ("audio", "The piano, as its two microphones pick up the soundboard, with every note mixed together."),
            (
                "strings",
                "Each note's strings alone, per voice: the force they put on the bridge, as sound, without the soundboard. It is thin and bright on its own. Use it to put the strings through your own body.",
            ),
        ],
        settings: &[
            (
                "microphones",
                "Where the two microphones are placed. Player is where the pianist sits, with the bass to the left. Close is just above the strings, with the most hammer sound. Audience is beside the piano, where a listener sits, with the whole instrument in the middle. These three are pairs of microphones close together and angled apart, so the stereo image is solid and sums well to mono. Wide is two microphones far apart over the two sides of the soundboard: the widest stereo image, but its two sides are often out of phase, so check it in mono.",
            ),
            (
                "piano",
                "Which piano this is, a whole number from 1 to 9999. Every number is a different instrument of the same make: each note's strings are out of tune with each other by different amounts, and its hammer meets them a little differently. Notes that ring long on one piano can be shorter on another. Try a few and keep the one you like.",
            ),
            (
                "unison detune",
                "How far the strings of one note are out of tune with each other, in cents. 1 is the default, a well-tuned piano: a tuner leaves about this much, because it makes notes ring longer. Each note gets its own random amounts up to this. Near 0 every note is very pure and dies away sooner. At 3 or 4 the piano beats and sounds tired. Higher is a honky-tonk piano.",
            ),
            (
                "string stiffness",
                "How stiff the strings are, as a multiple of the value from the piano's string scale. 1 is the default. Stiff strings have sharp overtones, which is the slightly bell-like colour of a piano, strongest at the top and in a small piano's bass. At 0 every overtone is exact, like a harp. Higher is more metallic, like an upright or a toy piano. The stretch tuning follows it.",
            ),
            (
                "string loss",
                "How quickly the strings lose energy on their own, as a multiple of the default. This is how fast a note's long quiet ring dies away, after its first sound has gone into the soundboard. Lower rings on for longer, higher is drier.",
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
                "On by default. A stiff string's overtones are sharp, so a tuner tunes the treble a little sharp and the bass a little flat to make octaves sound in tune. When off, every key is in equal temperament, which matches other instruments exactly but makes the piano's own octaves beat.",
            ),
            (
                "sympathetic",
                "On by default. The strings you did not play ring along with the ones you did, wherever no damper is holding them: the halo under the pedal. When off, they are left out, which is lighter on the CPU.",
            ),
            (
                "dampers to",
                "The highest key that has a damper. E 6 is the default, like on most grands. Keys above it ring on after you let go.",
            ),
            (
                "bridge mobility",
                "How easily the bridge moves under the strings, as a multiple of the default. This is how fast a note passes its sound to the soundboard. Higher makes notes louder at the start and quicker to decay, for a more percussive piano. Lower makes them quieter at the start and longer, for a more singing one. Sustain changes how long everything rings; this changes the shape.",
            ),
            (
                "bridge across",
                "How easily the bridge moves sideways, as well as up and down, from 0.05 to 1. 0.15 is the default. A string also swings sideways, and this is how fast that part of its sound is absorbed. Lower gives the treble a longer quiet ring after each note. Higher makes treble notes stop more cleanly.",
            ),
            (
                "bridge stiffens from",
                "The frequency above which the bridge holds the soundboard stiller, in hertz. 800 is the default. Above it the strings' sound reaches the board less and less, so overtones up there are quieter and ring longer. Lower makes a darker, longer-ringing treble. Higher makes a brighter one that dies sooner.",
            ),
            (
                "bridge evenness",
                "How similar the notes are in how long they ring, from 0 to 1. 0.5 is the default. A soundboard has its own resonances, and a note that falls on one loses its sound much faster than its neighbour. At 0 this is left unchanged, and every note has its own strong character. At 1 every note rings like the average, which gives an even, well-regulated piano.",
            ),
            (
                "soundboard modes",
                "How many resonances the soundboard has, from 64 to 1024. 512 is the default and reaches about 10 kHz. Fewer is lighter on the CPU and duller.",
            ),
            (
                "soundboard size",
                "How large the soundboard is, as a multiple of a grand's, from 0.5 to 2. 1 is the default, 1.4 by 1.45 metres. A larger board has lower and closer resonances, for a deeper and smoother piano. A smaller one is boxier, like an upright or a baby grand.",
            ),
            (
                "soundboard stiffness",
                "How stiff the soundboard is, as a multiple of the default. A stiffer board has higher resonances and moves less under the strings, so notes ring longer and sound brighter and thinner. A softer one is warmer and absorbs the strings' sound faster.",
            ),
            (
                "soundboard ribs",
                "How much stiffer the soundboard is along its ribs than between them, as a multiple of the default, from 0.1 to 4. Strong ribs let the board radiate its low notes into the air, so the bass and middle are fuller. At 0.1 the board is nearly as stiff one way as the other, and the piano is thin and bright.",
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
                "The frequency below which the soundboard radiates less and less sound into the air, in hertz. 100 is the default: a real board is too small to push out its lowest notes, so a grand's bottom octave is heard mostly through its overtones. Lower it for more weight in the bass, raise it for a lighter one.",
            ),
            (
                "auto gain",
                "Keeps the piano at about the same loudness regardless of what you change. On is the default. Each time a setting changes, the new piano is played silently for half a second and its level is set to match the standard one, so a smaller board, more loss, an easier bridge, or other microphones change the sound and not the volume. A faster, heavier, or harder hammer is also compensated note by note, so the hammer inputs change the tone and how hard you play still changes the loudness. The level, knock, key noise, and direct inputs are not compensated, so you set them yourself. When off, the piano is as loud as its physics makes it.",
            ),
            (
                "soundboard air loss",
                "How much the soundboard is damped by the air it moves, as a multiple of the default, from 0 to 4. The resonances that send the most sound into the air are the ones the air damps fastest, which stops any single one from ringing louder than the rest. Lower lets the board's loudest resonances ring longer and stand out more. Higher makes the board drier, and the treble a little duller.",
            ),
            (
                "soundboard evenness",
                "How similar the soundboard's resonances are in loudness, from 0 to 1. 0.75 is the default. A real board's ribs, bridges, and curved rim scatter its vibration, so no single resonance is much louder than its neighbours. At 0 the board is a bare flat rectangle, which has a few very loud resonances. The strongest is near 500 Hz. You hear them as a hollow knock on every attack and a ring on notes near them. At 1 every resonance is as loud as those around it, which gives the smoothest piano.",
            ),
            (
                "microphone spread",
                "How wide the soundboard's own ringing is between the two microphones, from 0 to 1. 0.5 is the default. At 0 both microphones pick up the board identically, and only the direct sound places each note. Higher makes the body of the sound wider. It does not apply to the wide microphones, which pick up the board as it is.",
            ),
        ],
    },
    About {
        name: "instrument",
        text: "It's a whole acoustic instrument in one module. For each note, an exciter acts on a part, and every note passes through one shared body. The exciters are a felt hammer, a round hammer, a pluck, a bow, a reed, and a jet of air. The parts are strings, a bore, or a set of modes shaped as a bar, a tine, a drum skin, a plate, a string, or a closed tube. The body is a plate soundboard, a piano's soundboard, or nothing, with an optional bank of sympathetic strings.\n\nBy default it's a piano, and the list also offers it ready-made as a marimba, a clarinet, a flute, a pan flute, and a bowed string. Any exciter works on any part, so a reed can blow a bar or a bow can scrape a drum skin, and you hear what the physics produces.\n\nEverything that changes across the keyboard comes as a pair of values, one at A0 and one at C8. The keys in between follow a straight line from one to the other. So the bass can have heavy, dull strings that ring for seconds, and the treble can have light, bright ones that stop. The kit measures itself and evens out its own loudness across the keys, so its level pair is only your own tilt on top.\n\nInside, it's the physical modules (mallet, string, resonator, tube, breath and bow) with the same math, already wired, plus the shared body that they can't have separately. Its bowed string can also be bowed at a point along its length, which the bow module can't do. Build from the separate modules instead when you want to patch something between the parts.",
        inputs: &[
            ("pitch", PITCH),
            (
                "bass hardness",
                "How hard the hammer is at the bass end, in hertz, like the mallet module's hardness. Higher is brighter. 150 is a soft bass hammer.",
            ),
            ("treble hardness", "How hard the hammer is at the treble end, in hertz. 9000 is a hard treble hammer."),
            (
                "dynamics",
                "How much softer the softest note is than the hardest, in dB. At 0 every note is equally loud.",
            ),
            (
                "stiffening",
                "How much softer the hammer is for the softest note than the hardest, in octaves of hardness. Felt gets harder the further it is pressed. This is what makes loud notes brighter.",
            ),
            ("noise", "How much of the blow is noise, from 0 to 1: the rasp of the felt."),
            (
                "bass give",
                "How far the string moves the felt at the bass end. 0 is a string that does not move, and 1 is the string as it really is.",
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
                "How much of the previous bounce each bounce keeps, from 0 to 0.95. Does nothing at a bounce time of 0.",
            ),
            (
                "pressure",
                "How hard the reed or jet is blown, where 1 shuts the reed. A reed speaks from about 0.5 and chokes above 1. A jet behaves the same way.",
            ),
            (
                "jet",
                "How long the air takes to cross from the mouth to the edge, as a share of the note's period. A half gives the cleanest tone. Well below 0.35, the flute jumps up an octave. Blowing harder shortens it, which sharpens the note a little, like on a real flute.",
            ),
            (
                "jet offset",
                "How far from the edge the jet sits, from 0 to 1. At 0, on the edge, only the odd harmonics sound, which is hollow like a pan flute. Away from the edge, the even harmonics come in, like a concert flute. Use 0.1 for the pan flute and 0.2 for the flute. Much further, the note gets thin and stops.",
            ),
            (
                "jet cutoff",
                "How far up the jet follows the bore, in multiples of the note. At 1 the tone is rounder, with the even harmonics ringing. At 16 it is hollow and bright. Use 1 for the flute and 16 for the pan flute.",
            ),
            (
                "velocity",
                "How fast the bow moves. Faster is louder and needs more force. 0.2 at a force of 0.9 sings and settles fastest. 0.15 at 0.5 sings more gently. A bow that is too fast for its force whistles on a harmonic.",
            ),
            (
                "force",
                "How hard the bow presses, from 0 to 1. Harder is rougher. Too little force for the bow's speed whistles on a harmonic. Too much force on a string whose high partials ring for a long time squeals.",
            ),
            (
                "detune",
                "How far the outermost strings of a note are from its pitch, in semitones to either side. A piano's strings are a few cents apart and beat slowly against each other.",
            ),
            (
                "bass stiffness",
                "How stiff the strings are at the bass end, which tunes their upper partials sharp. 0.0001 is a piano's bass.",
            ),
            (
                "treble stiffness",
                "How stiff the strings are at the treble end. 0.01 is a piano's top, where the short, thick strings are the stiffest.",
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
                "How long the highs around 4 kHz last at the bass end, in seconds. It is never longer than the decay, so the brightness fades before the body of the note.",
            ),
            ("treble top decay", "How long the highs around 4 kHz last at the treble end, in seconds."),
            (
                "bass prompt decay",
                "How fast a note's strings decay at the start, while they still move together, at the bass end, in seconds to fade by 60 dB. As they drift apart, they ring on for the decay time, so a piano note falls fast and then slowly. At or above the decay, there is no fast fall.",
            ),
            ("treble prompt decay", "The same at the treble end."),
            (
                "bass strike point",
                "Where along the part it is struck at the bass end, from 0 to 1. Partials that have a node there do not sound. A piano is struck about an eighth of the way along. For strings, 0 strikes the whole string. A bow plays at this distance from the bridge. Nearer the bridge is brighter and needs more force.",
            ),
            (
                "treble strike point",
                "Where along the part it is struck at the treble end, from 0 to 1. A piano's treble is struck nearer the end than its bass.",
            ),
            ("bass pickup point", "Where along a part of modes the sound is picked up at the bass end, from 0 to 1."),
            (
                "treble pickup point",
                "Where along a part of modes the sound is picked up at the treble end, from 0 to 1.",
            ),
            (
                "bass bell",
                "The bore's bell at the bass end, in hertz. Higher is brighter and thinner. 1500 is a clarinet's and 3000 is a flute's.",
            ),
            ("treble bell", "The bore's bell at the treble end, in hertz."),
            (
                "bass level",
                "How loud the part is at the bass end, in dB. Strings are already evened out across the keyboard, and this tilts that balance.",
            ),
            ("treble level", "How loud the part is at the treble end, in dB."),
            (
                "knock",
                "How loud the knock of the hammer and key is at each note, in dB. It is a low thud and a little noise, quieter for a softer note. -60 is none, and the piano uses -18.",
            ),
            (
                "damper noise",
                "How loud the dampers are as they fall when a key is released, in dB: a soft, low thump. -60 is none.",
            ),
            (
                "tube level",
                "How loud each note's tube is compared with its part, in dB. At 0, once it has built up, it roughly doubles the note's fundamental.",
            ),
            (
                "after-sound",
                "How strongly the strings' second direction of motion is struck, in dB below the main blow. A string swings across the soundboard as well as toward it. That sideways motion rings on long after the main motion has died, which keeps the note going like on a piano. -60 is none, and -20 to -25 is a grand's treble.",
            ),
            (
                "bridge unevenness",
                "How unevenly the bridge yields over frequency, from 0 to 0.95. At 0 the bridge drains every partial of a note's strings equally, so they all fade at the same rate. Above 0, each partial fades at its own rate, like on a piano, where the soundboard responds to some frequencies more than others, differently on every key. 0.5 lets one partial fade three times as fast as another.",
            ),
            (
                "damper point",
                "Where along the strings the dampers press, from 0 to 0.5 of their length. At 0 a damper stops every partial equally. Above 0, it stops each partial by how far the string moves under it, so a partial with a node there rings on softly after the key is released, like on a piano. 0.12 is close to a grand's.",
            ),
            (
                "tube decay",
                "How long a tube rings, in seconds, until it has faded by 60 dB. This is also how slowly it builds up: at a quarter of a second it blooms just after the stroke.",
            ),
            (
                "bass damped decay",
                "How long a string at the bass end rings once its damper comes down, in seconds. It is never longer than the decay. The damper comes down when the key is released with the pedal up.",
            ),
            (
                "treble damped decay",
                "How long a string at the treble end rings once its damper comes down, in seconds.",
            ),
            (
                "width",
                "How far the keys are spread across the stereo field, from 0 (mono) to 1, with the bass on the left and the treble on the right, like a piano heard from the keyboard.",
            ),
            (
                "spacing",
                "How much later a note reaches the far side, in seconds, up to 0.002, like spaced microphones over a piano. The bass arrives late on the right and the treble late on the left. This places notes far more clearly than the width alone. 0 is none. It does not apply to the soundboard.",
            ),
            (
                "soundboard frequency",
                "The soundboard's lowest resonance, in hertz. A piano's board resonates from about 80 Hz up.",
            ),
            (
                "soundboard decay",
                "How long the soundboard rings, in seconds, until it has faded by 60 dB. It is short, because a board is heavy and damped.",
            ),
            (
                "soundboard top decay",
                "How long the soundboard's highs around 4 kHz last, in seconds. It is never longer than its decay.",
            ),
            (
                "soundboard strike point",
                "Where along the soundboard the strings drive it, from 0 to 1, like the resonator's strike point.",
            ),
            ("soundboard pickup point", "Where along the soundboard the sound is picked up, from 0 to 1."),
            (
                "soundboard level",
                "How loud the soundboard is compared with the strings, in dB. At 0 it is as loud as they are. The strings have the attack, so the board is usually set quieter than them.",
            ),
            (
                "soundboard strings level",
                "How loud the part itself is in the audio output compared with the soundboard, in dB. 0 is unchanged. At -60 it is silent, so you hear the instrument through its soundboard alone, like a real one. The bowed string uses -60 by default, so its body softens the edge of the bow. The strings output is unaffected.",
            ),
            (
                "sympathetic level",
                "How loud the sympathetic strings are compared with the notes that excite them, in dB. At 0 with the pedal down they are a full halo, about as loud as the notes. -6 is lighter, and -20 is barely audible. With the pedal up they are much quieter.",
            ),
            (
                "soundboard width",
                "How different the board sounds on the two sides, from 0 (the same) to 1, where the two sides are similar in the bass and different in the treble, like two ears hearing a large board.",
            ),
            (
                "soundboard coincidence",
                "Where the board's sound starts to fall away, in hertz, from 200 to 8000. It is flat below this frequency and falls 6 dB an octave above it. About 1500 for a spruce board.",
            ),
        ],
        outputs: &[
            ("audio", "The instrument: the strings and the soundboard together, every note summed."),
            (
                "strings",
                "The strings alone, every note summed, without the soundboard. Use it with your own body, or with none.",
            ),
            (
                "voice",
                "Each note's strings separately, per voice. Use it for a filter or an EQ that follows the key, applied to each note before the voices are summed. Summed over the voices, it equals the strings output.",
            ),
            (
                "body",
                "The soundboard and the sympathetic strings alone, every note summed. It is the rest of the instrument, to go alongside the voice output.",
            ),
        ],
        settings: &[
            (
                "preset",
                "What the kit starts as, including every setting and value. A piano: felt hammers on strings under a soundboard. A marimba: yarn mallets on bars. A clarinet: a reed on a closed bore. A flute: a jet across an open bore. A pan flute: the same jet nearer its edge, hollow like a square wave. Or a bowed string. Choosing one resets everything.",
            ),
            (
                "exciter",
                "What acts on the part. Felt hammer is a piano's, and it responds to the string it strikes. Round hammer is a smooth pulse, a stick or yarn mallet. Pluck is bright, like a plectrum. Bow drags across the part while the key is held. Reed and jet blow while the key is held, like a clarinet and a flute, and overblow on their own when pushed harder.",
            ),
            (
                "part",
                "What the exciter acts on for each note. Strings are one to three piano-like strings with a damper. The parts of modes are the same as the resonator module's: a bar like a marimba's, a tine like an electric piano's, a membrane, a plate, a string of modes, or a closed tube. A bore is a blown tube, heard from its bell.",
            ),
            (
                "mouth",
                "When closed, as with a reed, the bore plays the odd harmonics an octave lower, like a clarinet. When open, as on a flute, it plays every harmonic.",
            ),
            ("part modes", "How many modes a part of modes has, from 1. 24 is plenty for a bar."),
            ("part aspect", "A plate's length over its width, from 1 to 16."),
            (
                "strings",
                "The most strings a note has, from 1 to 3. A piano has three in its treble. A harpsichord or a harp has one.",
            ),
            (
                "two strings from",
                "The key from which notes have two strings, if the strings setting allows it. A piano's lowest notes have one string, then two, then three.",
            ),
            ("three strings from", "The key from which notes have three strings, if the strings setting allows it."),
            (
                "dampers to",
                "The highest key with a damper. Strings above it ring until they die away regardless of the key, like a piano's top two octaves.",
            ),
            (
                "body",
                "What every note passes through. Plate is a simple soundboard. None leaves the strings unchanged. Board is a piano's full soundboard, wide in the treble, meant to be used alone with the soundboard strings level at -60.",
            ),
            (
                "soundboard modes",
                "How many modes the soundboard has, from 1. More is fuller and costs more CPU. 48 is plenty for a piano.",
            ),
            ("soundboard aspect", "The soundboard's length over its width, from 1 (a square) to 16."),
            (
                "tubes",
                "When on, each note has a tube under it tuned to the note, like a marimba's bars. The tube picks up the fundamental and returns it fuller and a little later. No preset has them on.",
            ),
            (
                "sympathetic",
                "When on, every key's string rings in sympathy with what is played, like a piano's. A string is free while its key is held, while the pedal is down, or if it is above the dampers. Otherwise it is damped. It costs a little more CPU with the pedal down.",
            ),
            (
                "sympathetic modes",
                "How many modes each sympathetic string has, from 1 to 64. 8 is plenty for the halo. More is brighter and costs more CPU.",
            ),
        ],
    },
    About {
        name: "combinator (Surge XT)",
        text: "Ring modulates two sounds, or combines them using any of the other modes of Surge XT's combinator, which sits between two of a scene's oscillators. Ring modulation multiplies the two sounds, which produces their sum and difference frequencies: the clangorous, bell-like sound of a ring modulator.\n\nThe other modes build their result from minimums, maximums, sums, and differences instead, which gives harsher and buzzier mixtures. Continuous XOR is like an exclusive or of the two signs. The gradient modes are Surge's scale-invariant linear modulations: turn both sounds up by half and the result goes up by half, where a ring modulator's product would more than double. It runs at twice the sample rate, so the new frequencies don't alias. Use it to recreate a Surge patch's Ring Modulation 1x2 or 2x3.",
        inputs: &[
            ("audio 1", "The first sound: Surge's oscillator 1 for ring 1x2, or 2 for ring 2x3."),
            (
                "audio 2",
                "The second sound: Surge's oscillator 2 for ring 1x2, or 3 for ring 2x3. Apart from ring modulation, the modes treat the two differently.",
            ),
            (
                "level",
                "How loud the result is, as a multiplier from 0 to 1. It is Surge's ring modulation volume cubed, so 1 is 0 dB.",
            ),
        ],
        outputs: &[("audio", "The two sounds combined.")],
        settings: &[(
            "mode",
            "How the two are combined. These are Surge's combinator modes, in Surge's order: ring modulation, continuous XOR, the six modes of 4 gradients (modes 3 and 4 are Surge's older ones, kept for old patches, and 5 and 6 are their corrections), and the five modes of 9 gradients.",
        )],
    },
    About {
        name: "noise (Surge XT)",
        text: "It's the noise source from a Surge XT scene's mixer, with both of its generators. The colour runs from red, which is dark and rumbling, through white to violet, which is thin and hissing. The legacy generator is Surge's from before version 1.4, a rough filtered noise. The tilt generator is Surge's newer one, which tilts white noise smoothly by up to 6 dB an octave in either direction. Each voice gets different noise, and the noise is the same each time a patch is rendered.\n\nUse it when recreating a Surge patch, or when you want a colour between the noise module's three.",
        inputs: &[
            (
                "colour",
                "The noise's colour, from -1 to 1: red at -1, white at 0, and violet at 1, the same as Surge's Noise Color.",
            ),
            (
                "level",
                "How loud the noise is, as a multiplier from 0 to 1. It is Surge's noise volume cubed, so 1 is 0 dB.",
            ),
        ],
        outputs: &[("audio", "The noise.")],
        settings: &[
            (
                "generator",
                "Legacy is Surge's noise from before version 1.4. Tilt is its newer one, whose colour is a smooth slope. Legacy by default, like in Surge.",
            ),
            (
                "stereo",
                "When on, each side has its own noise, like Surge's stereo noise in its Wide filter configuration. When off, both sides are the same. In stereo, the tilt noise fades in over the first hundredth of a second, like in Surge. Off by default.",
            ),
        ],
    },
    About {
        name: "low cut (Surge XT)",
        text: "Removes rumble and mud below its frequency with one to four gentle high-pass filters in series, for 12 to 48 dB an octave. It's Surge XT's scene high pass, the low cut on a scene's output after its voices are summed.\n\nIt runs once on the whole summed sound, not once per voice, like in Surge. Use it to recreate a Surge patch's Highpass, or as a simple low cut.",
        inputs: &[
            ("audio", "The sound to be cut."),
            (
                "frequency",
                "Where the cut begins, in hertz, from 6.88 to 1046.5, the same range as Surge's Highpass. Each high pass is 8 dB down at this frequency.",
            ),
        ],
        outputs: &[("audio", "The sound without its lows.")],
        settings: &[(
            "slope",
            "How steeply the lows are cut: 12, 24, 36, or 48 dB an octave, with one more high pass for each step, like Surge's slope menu.",
        )],
    },
    About {
        name: "hard clip (Surge XT)",
        text: "Clamps every sample to a limit and does nothing else to the sound. It's Surge XT's hard clip, from the end of a scene and of the whole synth. At +18 dBFS it only catches sound that has become far too loud. At 0 dBFS it clips anything above full level flat.\n\nIt isn't oversampled or antialiased, which is the point: it clips exactly like Surge, whereas the distortion module's hard clipper is smoothed. That makes it right for recreating a Surge patch, or as a plain safety clip.",
        inputs: &[("audio", "The sound to be clipped.")],
        outputs: &[("audio", "The sound, clipped.")],
        settings: &[(
            "level",
            "Where it clips: +18 dBFS (a level of 8), like Surge's scenes and master by default, or 0 dBFS (a level of 1).",
        )],
    },
];
