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
    ABOUT.iter()
        .find(|about| about.name == name)
        .or_else(|| crate::modules::airwindows::about(name))
        .or_else(|| crate::modules::airwindows::library::about(name))
}

/// What one part of a module of the kind `name` is, or nothing where it is not written.
/// [`TEMPO_SYNC`](crate::TEMPO_SYNC), which every module with a time offers, is described once
/// for all of them.
pub fn part(name: &str, which: Part, part: &str) -> Option<&'static str> {
    if which == Part::Setting && part == crate::TEMPO_SYNC {
        return Some(TEMPO_SYNC_ABOUT);
    }
    if which == Part::Input
        && let Some(about) = minimixer(part)
    {
        return Some(about);
    }
    // The code module's ports are its variables, named by the player.
    if name == "logic/code" && which == Part::Input && part == crate::modules::CodeModule::INSPECTOR_RESET {
        return Some(
            "Hidden: the inspector sets it to forget a watched variable's statistics, its rest set anew each time.",
        );
    }
    if name == "logic/code" && which != Part::Setting {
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
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            digits > 0 && matches(after, &rest[digits..])
        }
    }
}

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
        "dry dB" => "How loud the dry is, in dB, on top of the dry amplitude. The dry amplitude must be above 0 for any dry to be heard.",
        "wet amplitude" => "How much of what the module makes is heard, as a plain multiplier: 1 is all of it, 0 is none, leaving the dry alone.",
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
const SXT_EQ_SWITCH: &str = "Whether the band is on. Off, it passes the sound untouched, as Surge's deactivated band does.";
const SXT_GRAPHIC_BAND: &str = "How much this band lifts or cuts, in dB, from -24 to 24: 0 leaves it flat.";
const LOWEST_NOTE: &str = "The lowest frequency it can play, in hertz. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything ringing.";

const LONGEST: &str = "The longest time it can hold, in seconds. It sets how much memory is reserved, and changing it rebuilds the module, cutting off anything it holds.";
const SWEEP_RATE: &str = "How fast the sweep swings back and forth, in hertz: full swings each second.";

const TRIGGER: &str = "The gate it listens to. It opens when the signal rises to 0.5 and closes when it falls below 0.45, so a signal hovering at the line doesn't flutter.";
const GATE_A: &str = "The first gate, open at 0.5 and above.";
const GATE_B: &str = "The second gate, open at 0.5 and above.";

static ABOUT: &[About] = &[
    About {
        name: "modulators/envelope",
        text: "An ADSR envelope: attack, decay, sustain, and release. It rises over its attack, falls to its sustain level, holds there while the key is down, and dies away when the key is released. It can also play straight through whatever the key does, or loop for as long as the key is held. Use it to shape a note's loudness, sweep a filter, or move anything else once per note.",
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
        name: "filters/surge xt/filter",
        text: "Surge XT's standard filters, as Surge plays them: low pass, high pass, and band pass at 12 or 24 dB an octave, notch at 12 or 24, and the allpass, each type with Surge's subtypes. It runs at twice the sample rate as Surge's filters do, and works out its cutoff and resonance every 32 samples, easing between them as Surge does. Use it for any Surge-style subtractive sound: the standard subtype is smooth and musical, driven grits up as it is pushed and rings of itself at high resonance, and clean is the plain textbook filter.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            ("resonance", "How strongly the filter rings at its cutoff, from 0 to 1, Surge's 0 to 100%. For driven low and high passes, past about 0.7 it rings of itself, held by its saturation; for notch and allpass it narrows the notch or the turn of phase."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("type", "Which filter: low pass, high pass, or band pass, 12 or 24 dB an octave; notch, 12 or 24; or allpass, which passes every frequency at the same level and only turns their phase, most at the cutoff."),
            ("subtype", "Surge's subtype. For the passes: standard, a state variable filter, smooth and quieter as it resonates; driven, which saturates as it is pushed, harder at higher cutoffs; clean, which barely saturates at all. Band pass 12 dB also has driven and clean (legacy), as older Surge patches have them: band pass 24 dB's response run at 12 dB. For the notches: standard, or mild, a narrower notch at the same resonance."),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/legacy ladder",
        text: "Surge XT's Legacy Ladder, the Moog-style low pass Surge has had from the start: four stages in a row, the first saturating, fed back from the last for resonance, heard after the first, second, third, or fourth stage for 6 to 24 dB an octave. It runs at twice the sample rate as Surge's filters do. Use it for warm, round basses and leads with a thick, slightly gritty resonance.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            ("resonance", "How strongly the ladder rings at its cutoff, from 0 to 1, Surge's 0 to 100%. As it rises the bass thins, and near the top it rings of itself."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("slope", "How steeply it falls above the cutoff: 6, 12, 18, or 24 dB an octave, Surge's subtype. The resonance is the loop's, so it rings at every slope."),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/vintage ladder",
        text: "Surge XT's Vintage Ladder: three models of the Moog transistor ladder, a 24 dB an octave low pass that saturates in every stage, its resonance singing and taking the bass away as it rises. It runs at twice the sample rate as Surge's filters do. Use it for classic analog basses, leads, and sweeps; type 1 is the roundest, types 2 and 3 the more detailed models of the circuit.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", SXT_CUTOFF),
            ("resonance", "How strongly the ladder rings at its cutoff, from 0 to 1, Surge's 0 to 100%. Types 1 and 3 ring of themselves near the top; type 2 is held just short of it."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("model", "Which model, Surge's types: type 1 solves the ladder's equations step by step, four times a sample, soft and round; type 2 is Huovilainen's 2004 model, with a tanh in every stage; type 3 is his 2010 model, brighter and more driven."),
            ("gain compensation", "Whether the bass the resonance takes away is given back, by feeding part of the input into the resonance loop, as Surge's Compensated subtypes do."),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/comb",
        text: "Surge XT's comb filters, Comb + and Comb -: a short delay a period of the cutoff long, fed back into itself, which rings at a pitch and gives a sound a metallic, tuned resonance. It runs at twice the sample rate as Surge's filters do. Use it with key tracking at 1 to pitch noise or a pluck to the note, or swept for flanging and resonant effects.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "The comb's pitch, in semitones from the A at 440 Hz, as Surge sets its cutoff: the delay is one period of it. Its lowest is about 24 Hz at 48 kHz, where the delay line ends. What is connected adds semitones."),
            ("resonance", "How much is fed back, from 0 to 1, Surge's 0 to 100%: the higher, the longer and more sharply it rings."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("feedback", "Positive, Surge's Comb +, rings at the pitch and its harmonics. Negative, Surge's Comb -, rings an octave lower, at its odd harmonics only, hollow like a clarinet."),
            ("mix", "50% wet mixes the comb half and half with the input; 100% wet is the comb alone. Surge's subtypes."),
            ("legacy tuning", "Whether it is tuned as Surge before version 1.8 tuned its combs, a little sharp: six samples short of the period. Older Surge patches play this way."),
            ("key tracking", SXT_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/sample and hold",
        text: "Surge XT's Sample & Hold filter: it takes a sample of the sound at a rate set by its cutoff and holds it until the next, a sample-rate reducer whose steps can follow the note. It runs at twice the sample rate as Surge's filters do. Use it for crunchy, aliased, lo-fi tones, or with key tracking so the grit stays in tune across the keyboard.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "How often it takes a sample, in semitones from the A at 440 Hz, as Surge sets its cutoff: 0 is 440 samples a second, 12 is 880. What is connected adds semitones."),
            ("resonance", "How much of what it holds is taken away from each new sample, from 0 to 1, Surge's 0 to 100%: higher is harsher and more buzzing."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[("key tracking", SXT_TRACKING)],
    },
    // Surge XT's EQ and tone effects.
    About {
        name: "effects/surge xt/eq",
        text: "Surge XT's EQ: three bell-shaped bands, each lifting or cutting the sound around its own frequency, one after the other, then a gain and a mix. Each band can be switched off. Use it to shape a tone, carve room for other parts, or with a narrow band and a big boost for resonant, nasal colour.",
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
            ("mix", "How much of the EQ you hear, from -1 to 1: 1 is only the EQ, 0 only the dry sound. Below 0 the EQ is taken away from the sound, turning a boost into a cut."),
        ],
        outputs: &[("audio", "The equalised sound.")],
        settings: &[
            ("band 1", SXT_EQ_SWITCH),
            ("band 2", SXT_EQ_SWITCH),
            ("band 3", SXT_EQ_SWITCH),
        ],
    },
    About {
        name: "effects/surge xt/graphic eq",
        text: "Surge XT's Graphic EQ: eleven bands at fixed frequencies from 30 Hz to 16 kHz, each half an octave wide, lifting or cutting the sound around its frequency, then a gain. Each band can be switched off. Use it for broad tone shaping, like the sliders of a hi-fi EQ.",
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
        name: "effects/surge xt/conditioner",
        text: "Surge XT's Conditioner, a master-bus tidier: a bass and a treble band, a stereo width with a low cut on the side, a balance, and a limiter that looks ahead to catch peaks before they arrive, so its sound is 128 samples late. Use it at the end of a patch to brighten or warm it, keep the low end in mono, and hold it under full scale while making it louder.",
        inputs: &[
            ("audio", PROCESSED),
            ("bass", "How much the low end is lifted or cut, in dB, from -12 to 12: a band two octaves wide around 78 Hz."),
            ("treble", "How much the top is lifted or cut, in dB, from -12 to 12: a band two octaves wide around 11.8 kHz."),
            ("width", "What the stereo side is multiplied by, from -1 to 1: 1 as it was, 0 mono, -1 left and right swapped."),
            ("balance", "From -1 for only the left to 1 for only the right; 0 is both."),
            ("threshold", "How far the sound is raised into the limiter, as a level in dB from -48 to 0: -12 raises it 12 dB and holds the peaks near full scale, so it sounds louder and squashed."),
            ("attack rate", "How quickly the limiter clamps down on a peak, from -1 slow to 1 fast."),
            ("release rate", "How quickly the limiter lets go after a peak, from -1 slow to 1 fast."),
            ("gain", "The level after the limiter, in dB, from -48 to 0."),
            ("side low cut", "Where the low cut on the side is, in hertz: below it the sound is mono, keeping the bass centred. Used when the side low cut is on."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("bass", "Whether the bass band is on."),
            ("treble", "Whether the treble band is on."),
            ("side low cut", "Whether the low cut on the side is on. Off to begin with, as in Surge."),
        ],
    },
    About {
        name: "distortion/surge xt/distortion",
        text: "Surge XT's Distortion: an EQ band to shape what goes in, a choice of eight waveshapers driven hard with feedback, high cuts either side of the shaper to tame its fizz, and an EQ band to shape what comes out. It runs four times oversampled. Use it for warm saturation at low drive, fuzz and grit at high, or with feedback for snarling, unstable tones.",
        inputs: &[
            ("audio", PROCESSED),
            ("pre gain", "How much the band before the shaper lifts or cuts, in dB: lifting a band makes it distort first."),
            ("pre frequency", "Where the band before the shaper is centred, in hertz."),
            ("pre bandwidth", SXT_EQ_BANDWIDTH),
            ("pre high cut", "A low pass before the shaper, in hertz, so the top is not distorted. Used when the pre high cut is on."),
            ("drive", "How hard the sound is driven into the shaper, in dB: 0 is as it is, 24 heavily distorted."),
            ("feedback", "How much of the shaper's output goes back into it, from -1 to 1: towards either end it growls, rings, and turns unstable."),
            ("post gain", "How much the band after the shaper lifts or cuts, in dB."),
            ("post frequency", "Where the band after the shaper is centred, in hertz."),
            ("post bandwidth", SXT_EQ_BANDWIDTH),
            ("post high cut", "A low pass after the shaper, in hertz, to smooth its harshness. Used when the post high cut is on."),
            ("gain", "The level after the shaper, in dB."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("model", "The waveshaper: soft, a smooth tanh; hard, a firm clip; asymmetric, which adds even harmonics; sine, which folds over when driven; digital, a coarse quantiser; OJD, a pedal-like clip; full wave, a rectifier an octave up; fuzz soft clip, a noisy fuzz."),
            ("pre high cut", "Whether the low pass before the shaper is on."),
            ("post high cut", "Whether the low pass after the shaper is on."),
        ],
    },
    About {
        name: "distortion/surge xt/waveshaper effect",
        text: "Surge XT's WaveShaper effect: any of Surge's waveshapers, with a bias and a drive, between low and high cuts before and after, then a gain and a mix. It runs twice oversampled. Unlike the waveshaper, which sits in each voice as Surge's scene waveshaper does, this one works on the whole sound as an effect. Use it for saturation, folding, rectifying, or harmonic colour on a bus, with the mix for parallel distortion.",
        inputs: &[
            ("audio", PROCESSED),
            ("pre low cut", "A high pass before the shaper, in hertz. Used when the pre low cut is on."),
            ("pre high cut", "A low pass before the shaper, in hertz. Used when the pre high cut is on."),
            ("bias", "An offset added before the shaper, from -1 to 1: it makes the shaping lopsided, adding even harmonics."),
            ("drive", "How hard the sound is driven into the shaper, in Surge's dB for this effect: 0 is as it is; every 6 is about twice as hard."),
            ("post low cut", "A high pass after the shaper, in hertz, to take away rumble and offset. Used when the post low cut is on."),
            ("post high cut", "A low pass after the shaper, in hertz, to smooth its fizz. Used when the post high cut is on."),
            ("gain", "The level after the shaper, in Surge's dB for this effect: 18 doubles it."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("shape", "The waveshaper, from Surge's list: saturators, harmonics, rectifiers, folders, fuzzes, and trigonometric shapes. Off passes the sound through at half its level, as in Surge."),
            ("pre low cut", "Whether the high pass before the shaper is on."),
            ("pre high cut", "Whether the low pass before the shaper is on."),
            ("post low cut", "Whether the high pass after the shaper is on."),
            ("post high cut", "Whether the low pass after the shaper is on."),
        ],
    },
    About {
        name: "effects/surge xt/exciter",
        text: "Surge XT's Exciter, by Jatin Chowdhury, after the Aphex Aural Exciter: it takes the top of the sound, saturates it, shapes it by its own loudness, and adds it back, for presence and sparkle without simply turning up the treble. It runs twice oversampled. Use it to bring a dull pad or vocal forward, or to add bite to a bass's upper harmonics.",
        inputs: &[
            ("audio", PROCESSED),
            ("drive", "How much excitement is made, from 0 to 1."),
            ("tone", "Where the top of the sound begins, from 0 for 500 Hz to 1 for 10 kHz: lower is fuller, higher airier."),
            ("attack", "How quickly the added sound follows a rise in level, in seconds, from 2.5 to 40 ms."),
            ("release", "How quickly it follows a fall, in seconds, from 25 to 400 ms."),
            ("mix", "How much of the excitement is added to the sound, from 0 to 1. The sound itself is always heard whole."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "effects/surge xt/neuron",
        text: "Surge XT's Neuron, by Jatin Chowdhury: a distortion built from the gated recurrent unit of a neural network, whose memory of its last output is a short delay, so that besides saturating it rings like a comb filter. An LFO can sweep the comb. It runs four times oversampled. Use it for strange, vocal, metallic distortion, from gentle grit to resonant howling.",
        inputs: &[
            ("audio", PROCESSED),
            ("drive", "How hard the sound is driven, in dB. As in Surge, only the range from 0 to 1 dB makes a difference."),
            ("squash", "How strongly the gate opens and closes with the sound, from 0 to 1: higher is more squashed and gated."),
            ("stab", "How much the gate listens to its own memory, from 0 to 1: higher rings and sustains more."),
            ("asymmetry", "How much the memory feeds into the distortion, from 0 to 1, which makes it lopsided and richer."),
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
            ("LFO wave", "The LFO's shape: sine, triangle, saw, ramp, square, noise (a smooth random wander), or sample and hold (random steps)."),
            ("LFO runs", "On, the LFO moves at its rate; off, it stands at its phase, as Surge's does when its rate is switched off."),
        ],
    },
    About {
        name: "effects/surge xt/treemonster",
        text: "Surge XT's Treemonster: it listens for the pitch of the sound by counting the time between its rising zero crossings, and plays a sine at that pitch, either shaped by the sound's loudness or ring-modulating the sound. Use it to add a tracking sub or octave to a monophonic line, or for robotic, metallic ring modulation that follows the notes.",
        inputs: &[
            ("audio", PROCESSED),
            ("threshold", "How loud the sound must be just after a zero crossing for the crossing to count, in dB: a quiet or low sound needs it low."),
            ("speed", "How quickly the tracked pitch follows the sound, from 0 to 1: slow glides, fast jumps."),
            ("low cut", "A high pass on what is listened to, not what is heard, in hertz: it keeps rumble from confusing the tracker. Used when the low cut is on."),
            ("high cut", "A low pass on what is listened to, in hertz: it keeps the harmonics from making extra crossings. Used when the high cut is on."),
            ("pitch", "How far the sine is from the pitch heard, in semitones: -12 is an octave down."),
            ("ring modulation", "From 0 for the sine alone, shaped by the sound's loudness, to 1 for the sine ring-modulating the sound."),
            ("width", "Surge's width, from -1 to 1, which in Surge's Treemonster moves the stereo side by only 1 dB either way."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("low cut", "Whether the high pass on what is listened to is on."),
            ("high cut", "Whether the low pass on what is listened to is on."),
        ],
    },
    About {
        name: "effects/surge xt/bonsai",
        text: "Surge XT's Bonsai: a tape-ish saturator in four stages, one after the other. A bass boost that can distort, a saturation with a filter either side of its clipper, a hiss that rises with the sound's sudden changes, and a dull that rolls away the top and bottom as an old recording does. Use it to warm, thicken and age a sound; its gains in and out are set so that at 0 dB the sound comes out a little quieter than it went in.",
        inputs: &[
            ("audio", PROCESSED),
            ("input gain", "The level into the effect, in dB: higher drives the saturation harder."),
            ("bass boost", "How much the low end is lifted, in dB, from -72 to 72: below about -24 the boost is gone. In mono routing only the left channel gets it, as in Surge."),
            ("bass distort", "How much the bass boost distorts, from 0 to 1: higher is grittier and lifts the bass harder."),
            ("saturation", "How hard the saturation drives, from 0 to 1: it raises the level into the clipper by up to 12 dB and lowers where it clips."),
            ("noise sensitivity", "How readily the hiss answers the sound, from 0 to 1: higher lets smaller changes in the sound bring it up."),
            ("noise gain", "The hiss's level, in dB."),
            ("dull", "How aged the sound is, from 0 to 1: higher takes away more top, from 20 kHz down to 2 kHz, and more bottom, up to 100 Hz."),
            ("output gain", "The level out of the effect, in dB."),
            ("mix", "How much of the effect you hear, from 0 for only the dry sound to 1 for only the effect."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("bass routing", "Stereo boosts each channel's bass by itself. Mono boosts the bass of both channels together but adds it to the left only, as Surge's does."),
            ("bias filter", "The filters either side of the saturation's clipper. Tilt leans the clipping towards the treble and puts the bass back after. Pull mids shapes the middle more strongly."),
            ("saturation type", "The saturation's clipper. Gentle rounds softly; normal is a tanh; hard folds back as it is driven; harsh adds a ringing sine to the clip."),
        ],
    },
    // End of Surge XT's EQ and tone effects.
    About {
        name: "mixing/gain",
        text: "A gain, which turns a sound up or down. It has two controls that work together. dB is the volume control: 0 leaves the sound unchanged, and every 6 down roughly halves it. Amplitude is a plain multiplier: 1 is unchanged, 0 is silent. Use dB to set a sound's level, or for tremolo with an LFO; use amplitude as a VCA with an envelope connected, or for amplitude modulation from an oscillator.",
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
        name: "mixing/dry wet",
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
        name: "mixing/pan",
        text: "A pan, which places a sound between left and right. Use it to position a sound in the stereo field, or to move it from side to side with an LFO.",
        inputs: &[
            ("audio", "The sound to be placed."),
            ("pan", "Where the sound sits: -1 fully left, 0 centre, 1 fully right."),
        ],
        outputs: &[("audio", "The placed sound.")],
        settings: &[],
    },
    About {
        name: "mixing/binaural pan",
        text: "A pan that places a sound as a head hears it, rather than by turning one side down. Moved to one side, the sound reaches the far ear a fraction of a millisecond later and duller, in the head's shadow, while the near ear hears it brighter. On headphones it sounds outside your head; on speakers, wider and more natural than a plain pan. Each ear's delay can drift slowly, so the sound meanders a little, as through analog gear. Summed to mono it combs slightly, as any delay between the sides does.",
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
        name: "modulators/level follower",
        text: "A peak envelope follower: it measures how loud a sound is and gives that out from 0 to 1. It follows the peaks rather than the average loudness, so at fast settings it traces the waveform itself. Use it to duck one sound under another, open a filter on each drum hit, build an auto-wah, or turn any sound's dynamics into a modulator.",
        inputs: &[
            ("audio", "The sound whose loudness is measured. It is not passed through."),
            ("attack", "How quickly the level rises as the sound gets louder, in seconds to go 60 dB of the way."),
            (
                "release",
                "How quickly the level falls as the sound gets quieter, in seconds to go 60 dB of the way. Below about 50 milliseconds it starts to follow the individual waves of low notes rather than their loudness.",
            ),
        ],
        outputs: &[("level", "How loud the sound is, from 0 to 1.")],
        settings: &[],
    },
    About {
        name: "modulators/macro",
        text: "A macro: one of the 1024 controls the host can see and automate. It gives out the value the host sets, from 0 to 1 or from -1 to 1, gliding to each new value over 5 milliseconds so nothing clicks. You can set it here as well as in the host. Use it to put a patch's important controls within reach of host automation or a hardware controller.",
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
        name: "flows/flow",
        text: "A flow: a patch within the patch, played as one module. Outside, it shows only its controls, each named, ranged, and described by its maker, in categories of their own: a whole synthesizer behind its own panel, or one knob that does the work of many. Open it to see and change how it is built. Save it as a flow file to use in other patches; each patch keeps its own copy, which Update flow brings up to date from the file.",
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
        name: "flows/control",
        text: "A control of a flow: one of the ports the flow shows outside, passing what it is given from one side to the other. A number is set and modulated from outside and used inside, held to its range. A choice gives the option chosen and, for each option, a level of 1 while it is chosen and 0 otherwise, fading over 5 milliseconds, so each option's modules can be faded in and out. Sound in brings sound into the flow, and out takes sound or any signal out of it. Outside the flow it shows by its label, under its category.",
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
        name: "flows/morph",
        text: "A morph: one position that moves many things, each along a path of its own. Each target holds a value for each of several snapshots, spaced evenly from the first at 0 to the last at 1, and gives out its value at the position straight into whatever it is connected to, in that input's units. Connecting a target copies the input's value into every snapshot and rests the input at 0, so nothing changes until you change a snapshot. Modulate the position to sweep the whole set at once.",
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
        name: "modulators/alternator",
        text: "A note alternator. It counts the notes played on the whole instrument and gives each note a step of its own, in turn or at random. With two steps, alternate notes get 0 and 1. Use it to vary each note, such as switching between two timbres, or panning notes left and right in turn.",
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
        name: "logic/flip-flop",
        text: "A flip-flop, which jumps between -1 and 1 each time its trigger opens. Its jumps are smoothed so it doesn't alias, so it can be heard as sound. Fed a square wave, it gives a square an octave lower, which is how classic synthesizers made their sub-oscillators. Use it for sub-oscillators, or to halve the rate of any rhythm or gate.",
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
        name: "modulators/lorenz",
        text: "A Lorenz attractor, the classic system of chaos theory, run in real time. Its three outputs wander endlessly and smoothly, never repeating yet never running away. Use it as an LFO that never loops, for slow organic drift, or at high speeds for a chaotic, buzzing tone.",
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
        name: "logic/comparator",
        text: "A comparator. It gives out 1 while one signal is at or above another, and 0 once it falls clearly below, so it doesn't chatter when the two are close. Use it to turn any signal into a gate: open whenever an LFO is above a level, or whenever one sound is louder than another.",
        inputs: &[("a", "The signal being compared."), ("b", "The level it is compared against.")],
        outputs: &[("out", "1 while a is at or above b, and 0 once a falls more than the hysteresis below b.")],
        settings: &[(
            "hysteresis",
            "How far a must fall below b before the output turns off again. A little keeps a noisy signal near b from flickering.",
        )],
    },
    About {
        name: "logic/logic",
        text: "A logic gate, which combines two gates: and, or, xor, or simply the first, each of which can be inverted. It gives out 1 or 0. Use it to build rhythms from simpler ones, or to open something only when two conditions are both met.",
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
        name: "logic/math",
        text: "A math module, which combines or changes signals: the smaller or larger of two, their difference, the absolute value of one, or a crossfade between two. Use it to limit a modulation, combine two modulators, or crossfade between two sounds. On sound, the absolute value doubles the pitch, an octave up.",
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
        name: "logic/function",
        text: "A function, which gives out a formula of its input. You type a formula of x, such as x ^ 2 or 0.0001 * 100 ^ x, and the output is that formula of whatever comes in. Use it to bend a straight modulation into a curve: a velocity curve, or a number that should change a hundredfold across the keyboard, as a piano's inharmonicity does. To bring a key or velocity to 0 to 1, modulate x with a minimum of 0 and a maximum of 1; the output then declares the formula's lowest and highest over its range, so a modulation from it knows its ends too. Where the formula has no finite answer, as the square root of a negative has none, the output is 0.",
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
        name: "logic/code",
        text: "Code, which runs a program you type, of as many lines as you like, once every sample. Each line gives a variable a value, such as y = y + 0.1 * (x - y) for a gentle low pass, and a variable's past is read as a textbook writes it, y[n-1] for one sample back. You declare the variables as its settings: how many, then each one's name, whether it is an input, a state kept from sample to sample, or an output, and its type. Inputs and outputs are the module's ports. Use it to learn DSP by writing filters, oscillators and delays from their equations, or to try an idea out before it has a module of its own. sr is the sample rate; for k in 0..4, its lines, and end repeat them; # begins a comment. fn name(a, b), its lines, return and a value, and end define a function, which name(x, y) then calls, so a filter written once may be used many times; #! use and a name lends the code the functions of a .ccm file beside the code's own file or in the library folder. A code module is saved as a .ccm file and loaded from one, its variables and settings said above its code in lines beginning #!.",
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
            ("variables", "How many variables the code has. A new one is a state called v and its number; the last are taken away first."),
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
            ("variable # name", "What the code calls it: letters, digits, and _, beginning with a letter. As an input or an output, it is also the port's name."),
            (
                "variable # kind",
                "Input: what comes into the module, read only. State: kept from sample to sample, inside the module. Output: a state the module gives out.",
            ),
            (
                "variable # type",
                "Number: itself, and as a state what it was the sample before. History: its last so many samples, read as v[n-1] to v[n-k]. Delay line: a history that may also be read at a place that moves, between samples. Phase: a state kept within 0 and 1, wrapping, for an oscillator. Smoothed: glides to what is given it, or to what comes in, so that a step becomes a curve. Array: a state of so many places, read as a[k] and given as a[k] = value, for a filter's coefficients, a table, or a buffer of your own; with more than one column, read and given as m[i, j]. Clamped, wrapped, and folded: kept between a low and a high, held at the ends, wrapping round, or folding back. Saturated: bent towards a limit by a curve. Whole: rounded to a whole number. Slewed: moves towards what is given it no faster than so much a second. Decaying: falls away towards 0 by itself, so env = max(env, gate) is struck by a gate. Timer: counts up by itself, in seconds or samples, until given 0. Integrated: given a rate, and read as all of it added up, so a frequency becomes a phase. Differentiated: read as how fast what is given it changes, a second. Trigger: an input read as 1 at the sample it crosses its threshold, and 0 otherwise. Noise: drawn afresh each sample, read only. Measured: given a value each sample, and read as the mean, RMS, least, or greatest of its last so many, or its peak. Complex: two states, z.re and z.im, read and given as one complex number.",
            ),
            ("variable # history", "How many samples back a history or a delay line reaches, at the code's rate: 48000 is a second at 48 kHz."),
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
            ("variable # low", "The lowest a clamped, wrapped, or folded value is kept at, or a walk of noise goes to."),
            ("variable # high", "The highest a clamped, wrapped, or folded value is kept at, or a walk of noise goes to."),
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
            ("variable # threshold", "What a trigger's input crosses to fire: 0.5 for a gate, 0 for the zero crossings of a sound."),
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
        name: "logic/map",
        text: "A map, which looks its input up in a table of entries and gives out the entry's value: the table for steps, as the function is the formula for curves. Each entry's in and out are inputs, so a macro or a sequencer can move them while the patch plays. Fed a pitch in semitones, entries at the notes of a scale make a pitch quantizer; entries at velocities make velocity layers; entries at keys make key splits; entries at drum keys, with a sampler's start points as their outs, make a drum map.",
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
        name: "modulators/constant",
        text: "A constant: a number given out, resting at 1. Its value is an input, so it is also an offset and a summing point: connect two modulators to its value and the output is their sum, or modulate it to move a number nothing else drives. A modulation from it maps its range onto its minimum and maximum, so a constant of 0.3 over 0 to 1 gives 0.3 of the way.",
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
        name: "logic/counter",
        text: "A counter, or clock divider. It counts the times its trigger opens and lets through one in every so many, and gives out where it is in the count. Use it to make slower rhythms from faster ones, or to step through a sequence of values.",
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
        name: "logic/probability gate",
        text: "A probability gate, often called a Bernoulli gate. Each time its trigger opens, it sends the gate to one output or the other, by chance. Use it to make rhythms that vary, with hits skipped or moved at random, or to choose between two sounds at random.",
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
        name: "rory's specials/filter wheel",
        text: "A filter wheel, one of Rory's Specials: filters of one kind spaced evenly around a wheel, turning together, each fading in as it starts and out as it ends, so the sweep rises or falls for ever without a jump, the way a Shepard tone climbs. A filter that reaches the end of its span wraps to the start only while it is silent, so you never hear the wrap. Low passes, band passes, combs, vowels: anything that sweeps can spin. Two filters are the least it needs; more make the wheel smoother and the pulse of the fading less heard.",
        inputs: &[
            ("audio", "The sound to filter."),
            ("frequency", "The frequency in the middle of the span, in hertz. For vowels, it chooses the vowel there, as the vowel filter's does."),
            ("span", "How many octaves each filter travels before it wraps round, half above the frequency and half below. Vowels want five or more to pass through many."),
            ("rate", "How many filters a second enter the wheel, in hertz: the rhythm of it, whatever the span and the count of filters. Rising above 0, falling below it, still at 0. Tempo sync moves it, and leaves the frequency where it is."),
            ("rate spread", "How much faster the right channel's wheel turns than the left's, in hertz, half each way: at a rate of 0 and a spread of 2, the left falls at 1 Hz and the right rises at 1 Hz."),
            ("position", "Filters' entries added to the wheel's own, 1 being one more filter in: turn it by hand, or by a modulator with the rate at 0, where a ramp from 0 to 1 at so many hertz is that rate."),
            ("stereo offset", "How far the right channel's wheel is ahead of the left's, in filters' entries: at 0.5, the right's filters sit halfway between the left's."),
            ("resonance", "From 0 to 1, as the kind has it: the state-variable filters' Q from 0.71 to 25, the combs' feedback up to 0.99, or the vowels' resonance."),
        ],
        outputs: &[("audio", "The sound through the wheel.")],
        settings: &[
            ("kind", "The kind of filter the wheel is made of: low pass, band pass, high pass, notch, peak, a comb, a comb with its feedback negative, or vowels."),
            ("filters", "How many filters go round, 2 to 8. More make a smoother wheel at more cost."),
            ("key tracking", "How far the frequency follows the keyboard: at 1, an octave up doubles it."),
        ],
    },
    About {
        name: "rory's specials/sample interleaver",
        text: "A sample interleaver, one of Rory's Specials, which began as the worst interpolator ever. It plays one sample of sound a, then one of sound b, then a again, back and forth. Hold says how many samples each gets before handing over. At a hold of 1 you hear the two sounds mixed, with their difference mirrored up around half the sample rate as a harsh, aliased fizz; longer holds chop between them faster than any gate, folding that difference into a buzzing comb. A level follower inside it listens to a and can turn b up and down with it, so b only speaks as loud as a does. Smoothing softens each handover: polyBLEP takes out the aliasing and the clicks of long holds while leaving the chop, at the cost of one sample of delay; fade crossfades instead, as long as fade says, from a hard chop at 0 to a smooth sine-shaped swing between the two at 1.",
        inputs: &[
            ("a", "The first sound."),
            ("b", "The second sound."),
            ("hold", "How many samples each sound plays before the other takes over, a whole number from 1."),
            ("follow", "How far b follows the level of a: at 0, b plays as it is; at 1, b is as loud as a is."),
            ("attack", "How fast the follower rises when a gets louder, in seconds to go 60 dB of the way."),
            ("release", "How fast the follower falls when a gets quieter, in seconds to go 60 dB of the way."),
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
        name: "oscillators/surge xt/classic",
        text: "Surge XT's Classic oscillator, as Surge plays it: one wave that turns from a pulse through a saw by its shape, with a sub an octave down mixed in, hard sync, and up to 16 unison copies. It runs at twice the sample rate and is brought down as Surge brings its scenes down, so it sounds as Surge does with nothing after it. Each note starts it afresh, at the start of its wave with retrigger on, or at a random place in it with retrigger off, as Surge's does by default.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("shape", "From -1 to 1: at -1 a pulse, whose width is width 1; at 0 a saw; at 1 a saw with a second, narrower saw folded into it by the widths. Surge's Shape."),
            ("width 1", "From 0 to 1: the pulse's width at a shape of -1, and where in the cycle the wave's second step falls at other shapes. Half to begin with."),
            ("width 2", "From 0 to 1: where the sub's own steps fall, and so the shape of the second period of each pair. Half to begin with."),
            ("sub mix", "How much of the cycle is the sub an octave down, from 0 for none to 1 for only the sub."),
            ("sync", "Hard sync, in semitones: the wave is sped up by so many semitones and restarted at the note's own rate, the tearing, vocal sweep of a synced lead. 0 is no sync."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9."),
            ("FM depth", "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same, as Surge plays them in its others."),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            ("retrigger", "Whether each note starts the wave at its beginning, the same attack every time; off, each note and each copy starts at a random place in it."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "modulators/surge xt/lfo",
        text: "Surge XT's LFO, as Surge plays it: a modulator of ten shapes, sine, triangle, square, saw, noise, sample and hold, envelope, step sequencer, MSEG, and formula, each bent by its deform, with its own delay, attack, hold, decay, sustain, and release that it is multiplied by. Like Surge's, it works itself out once every 32 samples and glides from one value to the next. As a voice LFO each note starts its own; as a scene LFO one plays for every voice, started by the first key after silence. Its step sequencer has 16 steps that can retrigger envelopes through its trigger outputs, and its MSEG is Surge's own, segment for segment. The formula shape is not ported and gives nothing.",
        inputs: &[
            ("rate", "How fast it cycles, in hertz: 1 is once a second. Surge shows the same rate. With tempo sync on, it follows the host's tempo, 1 Hz being a minim at 120."),
            ("phase", "Where in its cycle each note starts it, from 0 to 1, in keytrigger and freerun. With rate off it is where the LFO stands, so moving it scans the shape, and the step sequencer scans its steps."),
            ("shuffle", "For the step sequencer: from -1 to 1, how much longer every other step is than the one before it, the swing of Surge's shuffle. 0 is even."),
            ("amplitude", "How far the LFO output swings, from -1 to 1: negative turns it upside down."),
            ("deform", "From -1 to 1, bends the shape as the deform type says: bends a sine, triangle, or saw; the square's width; how smooth the noise is; how a sample and hold or the step sequencer glides between values; the envelope's curve; and for the MSEG, how much each segment bends."),
            ("delay", "Seconds before the LFO's envelope begins its attack. 0 skips it."),
            ("attack", "Seconds for the envelope to rise from nothing to full. 0 starts at full."),
            ("hold", "Seconds the envelope stays at full before it decays."),
            ("decay", "Seconds for the envelope to fall from full to the sustain."),
            ("sustain", "The level the envelope holds while the key is down, from 0 to 1."),
            ("release", "Seconds for the envelope to fall to nothing once the key is let go, heard with envelope releases on."),
            ("step #", "A step of the step sequencer, from -1 to 1. Unipolar holds negative steps at 0."),
            ("end level", "Where the MSEG's last segment ends, from -1 to 1, with its endpoint free; locked, it ends where the first begins."),
            ("segment # level", "Where this MSEG segment starts, from -1 to 1; the segment before ends here."),
            ("segment # duration", "How long this MSEG segment is, in cycles of the rate: 1 is one cycle. In the LFO edit mode the segments share one cycle."),
            ("segment # control", "This segment's control point, from -1 to 1: the bend of a linear or S-curve, the height of a bezier's handle or a bump, how many cycles a sine, triangle, saw, or square segment makes, how many treads stairs have, and how rough a brownian walk is."),
            ("segment # control time", "Where along the segment its control point is, from 0 to 1, for a bezier, a brownian walk, and the ratchets."),
        ],
        outputs: &[
            ("LFO", "The LFO: its shape times its envelope and amplitude. Connect it to anything to modulate it."),
            ("raw wave", "The shape alone, before the envelope and amplitude; for the envelope shape, the envelope curved by the deform."),
            ("envelope", "The LFO's own envelope alone, from 0 to 1."),
            ("filter EG trigger", "A gate open for one block when a step or MSEG segment set to retrigger the filter envelope begins: connect it to an envelope's gate or trigger to restart it in time with the sequence."),
            ("amp EG trigger", "The same, for steps and segments set to retrigger the amp envelope."),
        ],
        settings: &[
            ("shape", "Which of Surge's ten shapes it plays."),
            ("deform type", "Which of Surge's deforms the deform is, for the shapes that have more than one: for sine, triangle, and saw, three bends; for the envelope, a blend, a power curve, or noise and steps; for sample and hold and the step sequencer, held or gliding by type 1, or Shortcircuit's smoother shape by type 2."),
            ("trigger mode", "Keytrigger starts each note at the phase. Freerun runs in time with the host's song, every voice and note in step. Random starts each note at a random phase, and the step sequencer at a random step."),
            ("unipolar", "Whether it swings from 0 to 1 rather than -1 to 1."),
            ("rate off", "Stops the LFO where the phase input puts it, as Surge's rate switched off does: the phase then picks the place in the shape."),
            ("envelope", "Whether its envelope shapes it; off, it plays at full from the start, as Surge's delay switched off does."),
            ("envelope releases", "Whether the envelope falls by the release time when the key is let go. Off, it never does, Surge's release of Forever, and an MSEG plays its own release instead."),
            ("extra outputs scaled", "Whether the raw wave and envelope outputs are multiplied by the amplitude too."),
            ("scene LFO", "Off, a voice LFO, one for every note, started with it; on, a scene LFO, one for all voices, started by the first key after silence and released when the last is let go."),
            ("scene retrigger", "For a scene LFO: whether only the first key after silence starts it, or every key does."),
            ("block smoothing", "On, each 32-sample block's value is reached in a straight line, as most of Surge's destinations hear it; off, each block's value is held, as Surge's oscillators hear it."),
            ("step loop start", "The first step of the step sequencer's loop, from 1 to 16. Steps before it play once."),
            ("step loop end", "The last step of the step sequencer's loop."),
            ("step # trigger", "Whether this step retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, as it begins."),
            ("segments", "How many segments the MSEG has, from 1 to 256. A new one is added at the end; to add one in the middle, split a segment."),
            ("MSEG edit mode", "Envelope: the segments last as long as they say, in cycles. LFO: the whole MSEG is one cycle of the rate. Changing it scales the durations to fit."),
            ("MSEG loop mode", "Oneshot plays through once and holds the end. Loop goes round between the loop points. Gated loop goes round while the key is held, then plays on from the loop's end."),
            ("MSEG endpoint", "Free: the last segment ends at the end level. Locked: it ends where the first begins, so the loop joins up."),
            ("MSEG loop start point", "The point the loop goes back to, counted from 1 at the first segment's start."),
            ("MSEG loop end point", "The point the loop turns back at, counted the same way."),
            ("segment # type", "This MSEG segment's curve: hold, linear, S-curve, bezier, bump, stairs, smooth stairs, brownian, sine, triangle, sawtooth, square, or a ratchet of 1 to 8 strikes."),
            ("segment # deform", "Whether the deform bends this segment, not at all, or the opposite way."),
            ("segment # retrigger", "Whether this segment retriggers the filter envelope, the amp envelope, or both, through the trigger outputs, as it begins."),
        ],
    },
    About {
        name: "filters/surge xt/filter block",
        text: "Surge XT's whole filter section, as each Surge voice has it: two filters and a waveshaper wired in one of Surge's eight configurations, with a feedback loop around them and the amp's gain inside the loop, then the scene's pan and width. It runs at twice the sample rate, a sample at a time, as Surge's does, so its feedback rings and screams as Surge's does. Use it to rebuild a Surge patch, or as a pair of Surge's filters with feedback between them. Connect your oscillators to its two inputs and an envelope to its gain.",
        inputs: &[
            ("to filter 1", "The sound sent to filter 1, as Surge's oscillator mixer routes it: a source routed to both filters goes to both inputs, except in Serial 1 to 3, where it goes to this one alone, as filter 2 hears filter 1 there anyway. In Wide only its left side is heard."),
            ("to filter 2", "The sound sent to filter 2. In Serial 1 to 3 it joins filter 1's sound on its way into filter 2; in Wide only its right side is heard, as the right side of the whole block."),
            ("cutoff 1", "Filter 1's cutoff, in semitones from the A at 440 Hz: 0 is 440 Hz, 12 an octave up. Surge's cutoff is the same number. Connect the filter envelope here for Surge's envelope amount."),
            ("resonance 1", "Filter 1's resonance, from 0 to 1: higher rings more at the cutoff."),
            ("cutoff 2", "Filter 2's cutoff, the same way; with filter 2 offset on, in semitones from filter 1's cutoff instead."),
            ("resonance 2", "Filter 2's resonance. With link resonance on, filter 1's is used and this is not heard."),
            ("balance", "Surge's filter balance, from -1 to 1. In the serial configurations, Ring, and Wide, below 0 it fades filter 2 out and above 0 it fades filter 1 out towards the dry sound; in Dual and Stereo it crossfades the two filters' paths, 0 being half of each."),
            ("feedback", "How much of the output goes back into the input, from -4 to 4: Surge's feedback, whose slider runs from -1 to 1 and four times that extended. It passes a soft clip on the way, so high settings scream rather than blow up. Serial 1 has none."),
            ("drive", "How hard the sound is pushed into the waveshaper, in dB, from -48 to 48."),
            ("gain", "The amp's gain inside the loop, a multiplier: connect the amp envelope here. As it falls, the feedback falls with it, as Surge's does."),
            ("volume", "The level after the loop, a multiplier: Surge's scene volume."),
            ("pan", "Where the sound sits, from -1 for left to 1 for right."),
            ("width", "In Stereo and Wide, how far apart the two sides are, from -1 to 1: at 1 filter 1's side is hard left and filter 2's hard right."),
        ],
        outputs: &[("audio", "The filtered sound, in stereo.")],
        settings: &[
            ("configuration", "How the two filters and the waveshaper are wired. Serial 1: filter 1, the waveshaper, then filter 2, with no feedback. Serial 2: the same with feedback from the end to the start. Serial 3: filter 1 and the waveshaper are heard, and filter 2 is only in the feedback path, good for a comb in physical models. Dual 1: the two filters side by side, mixed, then shaped. Dual 2: filter 1 shaped, then mixed with filter 2. Stereo: the two filters side by side, filter 1 left and filter 2 right, each shaped. Ring: the two filters' sounds multiplied together. Wide: Serial 2 twice, a left and a right."),
            ("filter 1 type", "Filter 1's type, from Surge's filter menu in its order: low passes, band passes, high passes, notches, multi-mode filters, and the effects, the allpasses, combs, and sample and hold. Off leaves filter 1 out."),
            ("filter 1 subtype", "Filter 1's subtype, as Surge lists them for the type: the standard filters' standard, driven, and clean; the ladders' slopes; the K35's saturation; the warps' stages and saturator; and so on."),
            ("filter 1 key tracking", "How far filter 1's cutoff follows the keys, from -1 to 1: at 1 it moves a semitone for every semitone played, counted from the A at 440 Hz."),
            ("filter 2 type", "Filter 2's type, the same way."),
            ("filter 2 subtype", "Filter 2's subtype."),
            ("filter 2 key tracking", "How far filter 2's cutoff follows the keys."),
            ("filter 2 offset", "Whether filter 2's cutoff is counted from filter 1's, so that moving filter 1 moves both, as Surge's filter 2 offset mode does."),
            ("link resonance", "Whether filter 2 takes filter 1's resonance."),
            ("waveshaper type", "The waveshaper's shape, by Surge's names and in its order, as the waveshaper has them. Off leaves it out."),
            ("legacy comb tuning", "Whether a comb filter is tuned as in Surge patches from before Surge 1.8, a few samples short, so a little sharp."),
        ],
    },
    About {
        name: "oscillators/surge xt/sine",
        text: "Surge XT's Sine oscillator, as Surge plays it: a sine read through one of 32 shapes, halves and quarters of the sine kept, folded, or doubled, the TX81Z's eight waves among them, with feedback that bends it toward a saw or a square, a low and a high cut, and up to 16 unison copies. It runs at twice the sample rate and is brought down as Surge brings its scenes down. Each note starts it afresh, at the start of its wave with retrigger on, or at a random place with it off.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("feedback", "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range. Positive feedback leans the wave toward a saw; negative feeds back the output squared, toward a square. Not heard with the legacy behaviour."),
            ("low cut", "A high pass at this frequency, 12 dB an octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB an octave, when high cut on is on."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("shape", "Which of Surge's 32 shapes the sine is read through. Wave 1 is the sine; waves 1 to 8 are the TX81Z's; waves 29 to 32 are Surge's older takes on four of them."),
            ("behaviour", "Same as FM2 and FM3, Surge's own since version 1.6.2, or legacy, the oscillator as it was before: no feedback, and the FM depth taken as it is rather than cubed. Old presets use legacy."),
            ("feedback type", "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did."),
            ("low cut on", "Whether the low cut is on. Off by default, as Surge's is."),
            ("high cut on", "Whether the high cut is on. Off by default, as Surge's is."),
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            ("retrigger", "Whether each note starts the wave at its beginning, the same attack every time; off, each note and each copy starts at a random place in it."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/fm2",
        text: "Surge XT's FM2 oscillator, as Surge plays it: a sine whose phase two more sines bend, each at a whole-number multiple of its pitch, for the bells, electric pianos, and basses of two-operator FM. An offset pushes the first modulator up and the second down so that they beat, and feedback of the sine's own sound leans it toward a saw or a square. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("M1 amount", "How deeply the first modulator bends the sine, from 0 to 1; the depth grows as its cube, to 8 pi radians."),
            ("M2 amount", "How deeply the second modulator bends the sine, from 0 to 1, as M1 amount."),
            ("M1/2 offset", "How far the first modulator is pushed up and the second down, in Surge's hertz, -10 to 10, and on to -1000 and 1000 for Surge's extended range. Surge divides it by pi on the way, so 10 moves each by about 3.2 Hz; the beating it makes is Surge's."),
            ("M1/2 phase", "Where both modulators start their cycle against the sine's, from 0 to 1 for a whole cycle: shifts the tone without moving the pitch."),
            ("feedback", "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range: positive toward a saw, negative, the output squared, toward a square."),
            ("drift", "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            ("M1 ratio", "The first modulator's frequency as a multiple of the pitch, from 1 to 32."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, from 1 to 32."),
            ("feedback type", "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did."),
            ("retrigger", "Whether each note starts the wave at its beginning, the same attack every time; off, each note starts at a random place in it."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/fm3",
        text: "Surge XT's FM3 oscillator, as Surge plays it: a sine whose phase three more sines bend. The first two follow the pitch at any ratio, whole or not, or each stays at a fixed frequency; the third is always at a fixed frequency, for clangs and metallic sidebands that do not move with the note. Feedback of the sine's own sound leans it toward a saw or a square. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("M1 amount", "How deeply the first modulator bends the sine, from 0 to 1; the depth grows as its cube, to 32 pi radians."),
            ("M1 ratio", "The first modulator's frequency as a multiple of the pitch, 0 to 32, fractions and all: 0.5 is an octave below. Pushed below 0, it is taken as one over its size, as Surge takes it."),
            ("M1 frequency", "The first modulator's frequency in hertz, when M1 fixed frequency is on."),
            ("M2 amount", "How deeply the second modulator bends the sine, as M1 amount."),
            ("M2 ratio", "The second modulator's frequency as a multiple of the pitch, as M1 ratio."),
            ("M2 frequency", "The second modulator's frequency in hertz, when M2 fixed frequency is on."),
            ("M3 amount", "How deeply the third modulator bends the sine, as M1 amount."),
            ("M3 frequency", "The third modulator's frequency in hertz, the same whatever the note; middle C to begin with."),
            ("feedback", "How far the sine's own last output bends its phase, from -1 to 1, and on to -4 and 4 for Surge's extended range: positive toward a saw, negative, the output squared, toward a square."),
            ("drift", "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the phase moves by the sound times 32 pi times the cube of the FM depth."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            ("M1 fixed frequency", "Whether the first modulator stays at M1 frequency rather than following the pitch by M1 ratio. Surge's Absolute."),
            ("M2 fixed frequency", "Whether the second modulator stays at M2 frequency rather than following the pitch by M2 ratio. Surge's Absolute."),
            ("feedback type", "Surge feeds back the last output; vintage FM the mean of the last two, smoother, as Yamaha's chips did."),
            ("retrigger", "Whether each note starts the wave at its beginning, the same attack every time; off, each note starts at a random place in it."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/twist",
        text: "Surge XT's Twist oscillator, which is Mutable Instruments' Plaits: sixteen engines, each a whole little instrument played by three controls, harmonics, timbre and morph, whose meaning changes with the engine. Each engine has a second output, AUX, a variation on the main one, and aux mix blends between them. Plaits runs at 48 kHz and is resampled to the synth's rate as Surge resamples it. With the LPG on, each note strikes Plaits' low pass gate, which closes as the note fades: a plucked, vactrol-like sound for the engines that do not make their own envelope. The engines, by the names Surge gives them and what harmonics, timbre and morph do in each: Waveforms, two classic oscillators detuned by harmonics, timbre the square's width and sync, morph the saw's shape; Waveshaper, a triangle through a waveshaper chosen by harmonics and a wavefolder by timbre, morph its symmetry; 2-Operator FM, harmonics the ratio, timbre the amount, morph the feedback; Formant/PD, formants whose ratio is harmonics, frequency timbre and shape morph, AUX phase distortion; Harmonic, 24 harmonics peaking at timbre, morph the peak's width, harmonics its bumps, AUX drawbar-organ harmonics; Wavetable, harmonics the bank, timbre and morph moving across it, AUX at 5 bits; Chords, harmonics the chord, timbre its inversion, morph from string-machine waves into wavetables, AUX the root alone; Vowels/Speech, harmonics from formant vowels to SAM to spoken words, timbre the species, morph the vowel or word; Granular Cloud, a swarm of eight saws, harmonics their pitch spread, timbre their density, morph their length, AUX sines; Filtered Noise, clocked noise through a filter at the note, harmonics moving it from low pass to high pass, timbre the noise's clock, morph the resonance, AUX two band passes; Particle Noise, random clicks ringing resonant filters around the note, harmonics how far their pitches spread, timbre how dense they are, morph from a smeared, reverberant haze below the middle to sharper ringing above, AUX the raw clicks; Inharmonic String, a modelled string, harmonics its inharmonicity, timbre the brightness, morph the decay; Modal Resonator, a struck modal body, harmonics its material, timbre the brightness, morph the decay; Analog Kick, Analog Snare and Analog Hi-Hat, drums modelled on the 808's circuits, harmonics their character (the kick's punch and drive, the snare's and hat's noisiness), timbre their tone, morph their decay, AUX a second, more synthetic model. With the LPG on, each note strikes the drums, the string and the resonator, and they ring out as they will; with it off they sound all the time, the drums as a steady tone and the string and resonator excited by a stream of dust, as on Plaits with nothing patched into its trigger.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("harmonics", "From 0 to 1: the engine's first control, Surge's Harmonics. What it does is in the description above."),
            ("timbre", "From 0 to 1: the engine's second control, Surge's Timbre."),
            ("morph", "From 0 to 1: the engine's third control, Surge's Morph."),
            ("aux mix", "From 0 to 1: with aux mode on mix, how much of the sound is AUX rather than the main output, 0 all main and 1 all AUX. With aux mode on pan, the main output and AUX are panned apart: at 0 AUX is on the left and the main output on the right, at 1 the other way round, at a half both in the middle."),
            ("LPG response", "From 0 to 1, with the LPG on: how much the gate lets the highs through as it opens, from a dull, vactrol-like low pass at 0 to a brighter gate at 1. It also lengthens the decay a little."),
            ("LPG decay", "From 0 to 1, with the LPG on: how long the gate takes to close, from short at 0 to long at 1."),
            ("drift", "How much the pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the pitch, as Surge's FM routing sends one oscillator into another, heard only with FM routed on: Plaits' note moves by the sound times 137 semitones, scaled by the FM depth."),
            ("FM depth", "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06. Plaits takes it on a decibel scale of its own, so even small depths are heard."),
        ],
        outputs: &[("audio", "The oscillator's sound; stereo with aux mode on pan, else the same on both sides.")],
        settings: &[
            ("engine", "Which of Plaits' sixteen engines plays, by Surge's names for them."),
            ("LPG", "Whether the low pass gate is on: each note strikes it and it closes over the LPG decay, however long the key is held, and the drums, string and resonator are struck. Off, the sound is not gated at all and nothing is struck: those engines sound all the time. Surge's LPG Response switched on or off. As in Surge, the gate's timing runs faster than on Plaits itself."),
            ("aux mode", "Mix: aux mix blends the main output into AUX. Pan: aux mix pans the two apart, the sound in stereo. Surge's Aux Mix with its extended range off or on."),
            ("FM routed", "Whether FM reaches the oscillator, as Surge's FM routing sending another oscillator into this one. On, Plaits runs a sample at a time, which changes its envelopes' timing a little, as it does in Surge."),
            ("retrigger", "Whether each note starts Plaits after exactly a cycle or so of running; off, after a random length between one and two cycles, so that notes begin at different places."),
            ("character", "Surge's character, the patch's filter over its oscillators: warm, a gentle low pass; neutral, none; bright, a gentle lift of the highs."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/string",
        text: "Surge XT's String oscillator, as Surge plays it: two plucked strings, each a delay line as long as one cycle of its pitch, filled at the start of the note by a burst of noise or a wave and then fed back on itself, so that it rings and dies away like a plucked string. The constant exciters keep exciting the strings all through the note, for bowed and blown sounds, and audio in lets another sound drive them. The second string is detuned from the first for chorus and beating, and stiffness darkens or thins the tone each time round. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("exciter level", "From 0 to 1: how loud the strings are with a burst exciter, or how strongly a constant exciter or the audio in drives them."),
            ("string 1 decay", "How long the first string rings, from 0, a short pluck, to 1, ringing on for ever. Below 0 the feedback is inverted, which drops the string an octave and leaves only its odd harmonics, hollow like a clarinet: -1 rings as long as 1, where string 1 decay below 0 is on. Surge's String 1 Decay, its extended range below 0."),
            ("string 2 decay", "How long the second string rings, as string 1 decay."),
            ("string 2 detune", "How far the second string is tuned from the first, in cents, up to an octave either way; or in hertz with detune in hertz on, the same beating at every pitch. 10 cents to begin with."),
            ("string balance", "From -1 to 1: how much of each string you hear, -1 only the first, 1 only the second, 0 both alike."),
            ("stiffness", "From -1 to 1: below 0 a low pass in each string darkens it more every time round, like a soft, dull string; above 0 a high pass thins it, like a stiff, wiry one. At the extremes the pitch is pulled a little; tuning compensation pulls it back."),
            ("drift", "How much the first string's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1. The second string does not drift, as in Surge."),
            ("FM", "A sound that modulates both strings' lengths, as Surge's FM routing sends one oscillator into another: their pitch bends by the sound times the FM depth."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1, -24 dB about 0.06."),
            ("audio in", "The sound the audio in exciter feeds into the strings, so that they ring in sympathy with it. Heard only with that exciter."),
        ],
        outputs: &[("audio", "The oscillator's sound, the same on both sides.")],
        settings: &[
            ("exciter", "What sets the strings going: a burst of noise, pink noise, or a wave (sine, triangle, ramp, square, or a sweep) at the start of the note only, or the same kept up all through it; or the audio in. Surge's Exciter."),
            ("oversampling", "1x, or 2x to run the strings at twice the rate again, cleaner at high pitches and with high stiffness."),
            ("interpolation", "How the strings are read between samples, which sets how finely they tune: sinc, smooth and exact; linear, which dulls the highs a little; zero-order hold, rough and slightly out of tune, for a lo-fi edge."),
            ("stiffness filter", "Fixed, the stiffness filter at the same frequency whatever the note; or key track, following the note, so that every key sounds alike."),
            ("tuning compensation", "Whether the pitch is corrected for the pull of the stiffness filter, by the amounts Surge measured with a tuner."),
            ("detune in hertz", "Whether string 2 detune is in hertz rather than cents. Surge's Absolute."),
            ("character", "Surge's character filter over the sound: warm rolls off the highs a little, bright lifts them, neutral leaves it alone."),
            ("retrigger", "Whether each note starts the exciter's wave at its beginning, the same attack every time; off, each string's wave starts at a random place."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
            ("string 1 decay below 0", "On, string 1 decay reaches below 0, inverting the string, as Surge's extended range has it; off, as Surge's plain range, it stops at 0 however far it is modulated down."),
            ("string 2 decay below 0", "The same for string 2 decay."),
        ],
    },
    About {
        name: "oscillators/surge xt/s&h noise",
        text: "Surge XT's S&H Noise oscillator, as Surge plays it: random levels, each held for a while, two to a cycle at the pitch, a pitched, stepped noise, from a rough buzz to a bitcrushed hiss as the pitch rises. Correlation makes neighbouring levels alike or opposite, width moves where the second step of each cycle falls, and hard sync restarts the cycle at the note's own rate. Up to 16 unison copies, and a low and a high cut. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("correlation", "From -1 to 1: below 0 each new level leans toward the last, smoother and darker; above 0 it leans away, the levels flipping side to side, brighter and more pitched. Surge's Correlation."),
            ("width", "From 0 to 1: how much of each cycle the first hold takes. Half to begin with."),
            ("low cut", "A high pass at this frequency, 12 dB an octave, when low cut on is on."),
            ("high cut", "A low pass at this frequency, 12 dB an octave, when high cut on is on."),
            ("sync", "Hard sync, in semitones: the holds are sped up by so many semitones and the cycle restarted at the note's own rate. 0 is no sync."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9."),
            ("FM depth", "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("low cut on", "Whether the low cut is on. Off by default, as Surge's is."),
            ("high cut on", "Whether the high cut is on. Off by default, as Surge's is."),
            ("economy", "Surge's Economy Mode: no copy steps more than four times a sample, a faster one made quieter instead, as the extra steps would have made it. On by default, as for a new oscillator in Surge; off for presets from before it."),
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("retrigger", "Whether each note starts the cycle at its beginning from silence; off, each note and each copy starts partway through a hold at a random level."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/wavetable",
        text: "Surge XT's Wavetable oscillator, as Surge plays it: it steps through a frame of the table a sample at a time, at the frame's own length, so a short frame keeps the gritty, stepped sound of Surge's older tables. Morph moves through the frames, and the skews, saturation, and formant bend each frame on the way. It runs at twice the sample rate and is brought down as Surge brings its scenes down. Load any table into it; a Surge .wt or WAV is read back at the frame length it was made at.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("morph", "Where in the table, from 0 for the first frame to 1 for the last. With continuous morph on, the frames between blend smoothly; off, it jumps from frame to frame."),
            ("skew vertical", "From -1 to 1: bends the wave's levels up or down, a bow that thickens one half of the wave and thins the other."),
            ("saturate", "From 0 to 1: pushes the wave towards a square, flattening its tops."),
            ("formant", "In semitones from 0: plays each frame faster and pads the rest of the cycle, so its harmonics climb while the pitch stays put, the way a voice's formant moves."),
            ("skew horizontal", "From -1 to 1: squeezes the frame towards one end of the cycle and stretches the other, which tilts the brightness and the shape of the wave."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the frequency is multiplied by 1 plus the sound times the FM depth, held between 0.1 and 1.9."),
            ("FM depth", "How deep the FM is, as a multiplier of the FM input: Surge's FM depth of 0 dB is 1, -24 dB is about 0.06."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            ("frame size", "How many samples a frame of the table is played as, Surge stepping through each one: detected finds the shortest that holds the table's harmonics, at least 256. A table made at 256 samples sounds as Surge plays it only at 256."),
            ("continuous morph", "Whether morph blends between frames, Surge's continuous morph, or steps from one to the next."),
            ("legacy morph", "Whether morph works as Surge XT 1.3.4 and earlier had it, gliding to the edge of the frame it is in before moving to the next. Patches saved by those versions use it."),
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("retrigger", "Whether each note starts the wave at its beginning; off, each note and each copy starts at a random place in it."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/window",
        text: "Surge XT's Window oscillator, as Surge plays it: each cycle of the note is a grain, a frame of the table played through one of Surge's nine windows, in Surge's own 16-bit integer arithmetic, which gives it a slightly grainy, digital edge. Formant plays the frame faster inside each window, so its harmonics climb while the pitch stays put, the classic formant sweep; morph picks the frame. It runs at twice the sample rate and is brought down as Surge brings its scenes down. Load any table into it.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("morph", "Which frame of the table each grain plays, from 0 for the first to 1 for the last. Without continuous morph, a grain keeps the frame it began with."),
            ("formant", "In semitones either way: how much faster than the window the frame is played, so that 12 fits two cycles of it in each window. The harmonics move; the pitch does not."),
            ("low cut", "In hertz: a high pass over the sound, at 12 dB an octave, when low cut on is on."),
            ("high cut", "In hertz: a low pass over the sound, at 12 dB an octave, when high cut on is on."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the frequency, as Surge's FM routing sends one oscillator into another: at each sample the rate through the window is multiplied by 1 plus the sound times 32 pi times the FM depth cubed, smoothed."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Window oscillator cubes it, so small depths are gentle."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("table", "The wavetable it plays."),
            ("frame size", "How many samples a frame of the table is read as: detected finds the shortest that holds the table's harmonics, at least 256."),
            ("window", "The window each grain is shaped by, as Surge names them: triangle, cosine, three blends, sawtooth, sine, square, and rectangle. The sharper the window, the buzzier the sound."),
            ("continuous morph", "Whether the frame follows morph within a grain and blends between neighbouring frames, Surge's extended morph; off, each grain takes the frame morph is at as it begins."),
            ("low cut on", "Whether the low cut is heard."),
            ("high cut on", "Whether the high cut is heard."),
            ("unison voices", "How many copies play, from 1 to 15, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("retrigger", "Whether each note starts its grains at the window's beginning, and spreads the copies' grains evenly through it; off, each copy starts at a random place."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/modern",
        text: "Surge XT's Modern oscillator, as Surge plays it: a sawtooth, a pulse, and a third wave, a triangle, square, or sine, mixed together, each drawn so cleanly that little aliasing gets through even when swept or synced. The third wave can instead be a sub an octave or two down. With hard sync and up to 16 unison copies. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("sawtooth", "How much sawtooth, from -1 to 1; negative turns it upside down. Half to begin with."),
            ("pulse", "How much pulse, from -1 to 1, its width set by width."),
            ("third", "How much of the third wave, from -1 to 1: the triangle, square, or sine the third wave setting picks, or the sub with sub on."),
            ("width", "The pulse's width, from 0 to 1: at half a square, towards either end thinner and more nasal."),
            ("sync", "Hard sync, in semitones: the waves are sped up by so many semitones and restarted at the note's own rate. 0 is no sync."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the waves are read ahead by the sound times 16 times the FM depth cubed, in cycles."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Modern oscillator cubes it, so small depths are gentle."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("third wave", "Which wave the third is: triangle, square, or sine (a smooth pair of parabolas, nearly a sine)."),
            ("sub", "Whether the third wave plays as a sub, an octave below the note, untouched by unison, instead of at the note."),
            ("sub two octaves down", "Whether the sub is two octaves down rather than one."),
            ("sub skips sync", "Whether the sub ignores the sync, so that only the saw and pulse tear."),
            ("sawtooth on", "Whether the sawtooth is heard at all, Surge's deactivating it."),
            ("pulse on", "Whether the pulse is heard at all."),
            ("third on", "Whether the third wave is heard at all."),
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            ("retrigger", "Whether each note starts the waves at their beginning; off, each note and each copy starts at a random place."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
        ],
    },
    About {
        name: "oscillators/surge xt/alias",
        text: "Surge XT's Alias oscillator, as Surge plays it: deliberately crude 8-bit waves made from the top byte of a counter, with no care taken over aliasing, for the harsh, fizzing, chip-like tones of old digital hardware. Wrap, mask, threshold, and bit crush bend the bytes in their own ways; the memory shapes play bytes of the oscillator's own workings as a wave. With up to 16 unison copies. It runs at twice the sample rate and is brought down as Surge brings its scenes down.",
        inputs: &[
            ("pitch", "The pitch, in semitones from the note played: 12 is an octave up."),
            ("wrap", "From 0 to 1: multiplies each byte by up to 16 and lets it wrap round, folding the wave over on itself into more and more steps. On the pulse it is a fake hard sync; on noise it pushes the noise to its extremes."),
            ("mask", "From 0 to 1: flips bits of each byte, scrambling the wave into other stepped shapes. Not heard on noise."),
            ("threshold", "From 0 to 1: where the pulse switches, so its width; where the ramp folds into a triangle; how often the noise changes; and on the table shapes, where the wave is shifted up its table."),
            ("bitcrush", "In bits, from 1 to 8: how finely the output is stepped. At 8, untouched."),
            ("unison detune", "How far the unison copies spread, in cents from the lowest to the highest, or in hertz with detune in hertz on. Heard only with more than one unison voice."),
            ("drift", "How much each copy's pitch wanders, slowly and at random, as an analog oscillator's does: from 0 for none to 1."),
            ("FM", "A sound that modulates the phase, as Surge's FM routing sends one oscillator into another: the counter is pushed ahead by the sound times 16 times the FM depth cubed, in cycles."),
            ("FM depth", "How deep the FM is: Surge's FM depth as a gain, its 0 dB being 1. The Alias oscillator cubes it, so small depths are gentle."),
            ("audio in", "The sound the audio in shape plays as its table, a block at a time, left and right bytes interleaved, as Surge's plays its own audio input."),
        ],
        outputs: &[("audio", "The oscillator's sound.")],
        settings: &[
            ("shape", "The wave, in Surge's order: sine, ramp, pulse, and noise; the memory shapes, which play bytes as a wave (alias mem reads the oscillator's own recent output; step seq mem the bytes of untouched step sequencers; osc mem, scene mem, and daw chunk mem, whose bytes are Surge's own internals, play as alias mem does); audio in; the seven TX sines, shaped quadrant by quadrant like a Yamaha TX81Z's; and additive, built from the 16 harmonics."),
            ("ramp unmasked", "On the ramp, whether the part folded above the threshold ignores the mask. Surge's deform on its mask."),
            ("unison voices", "How many copies play, from 1 to 16, spread across the unison detune and kept as loud together as one."),
            ("detune in hertz", "Whether the unison detune is in hertz, the same beating at every pitch, rather than in cents. Surge's Absolute."),
            ("wide", "Whether the unison copies are panned across left and right, as Surge plays oscillators in its Wide filter configuration. Off, both sides are the same."),
            ("character", "Surge's Character: warm rolls off the top gently, neutral leaves it, bright lifts it."),
            ("retrigger", "Whether each note starts the counter at its beginning; off, each note and each copy starts at a random place."),
            ("key tracking", "How far the pitch follows the keys, from 0 to 1: at 0 every key plays middle C's pitch, as Surge's keytrack switched off does."),
            ("harmonic 1", "The additive shape's harmonics, 1 to 16, each from -1 to 1; at first 1 over its number, a saw. Heard only on the additive shape, scaled together so the loudest mix stays in range."),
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
        name: "mixing/surge xt/mid-side tool",
        text: "Surge XT's Mid-Side Tool: it splits a stereo sound into its mid, what both sides share, and its side, what differs between them, gives each its own low cut, bell, high cut, and level, and puts them back together. Use it to keep the low end mono, brighten or darken only the width, narrow or widen a sound, or lean it left or right. With the matrix set to encode or decode, it turns left and right into mid and side, or back, for other modules to work on between.",
        inputs: &[
            ("audio", "The stereo sound."),
            ("mid low cut", "A high pass on the mid, in hertz, when the mid low cut setting is on."),
            ("mid band gain", "How far the bell on the mid lifts or cuts, in dB, when the mid band setting is on. It is an octave wide."),
            ("mid band frequency", "Where the bell on the mid is, in hertz. 300 Hz to begin with."),
            ("mid high cut", "A low pass on the mid, in hertz, when the mid high cut setting is on."),
            ("side low cut", "A high pass on the side, in hertz, when the side low cut setting is on."),
            ("side band gain", "How far the bell on the side lifts or cuts, in dB, when the side band setting is on."),
            ("side band frequency", "Where the bell on the side is, in hertz. 8 kHz to begin with."),
            ("side high cut", "A low pass on the side, in hertz, when the side high cut setting is on."),
            ("mid gain", "The mid's level, in dB, from -48 to 12."),
            ("side gain", "The side's level, in dB, from -48 to 12: down for narrower, up for wider."),
            ("balance", "Leans the result left or right, from -1, the left alone, to 1, the right alone. 0 leaves both."),
        ],
        outputs: &[("audio", "The sound put back together.")],
        settings: &[
            ("matrix", "What goes in and comes out. L-R > M-S > L-R takes left and right and gives them back; L-R > M-S gives mid on the left and side on the right; M-S > L-R takes mid on the left and side on the right and gives left and right."),
            ("mid low cut", "Whether the mid's low cut is on."),
            ("mid band", "Whether the mid's bell is on."),
            ("mid high cut", "Whether the mid's high cut is on."),
            ("side low cut", "Whether the side's low cut is on."),
            ("side band", "Whether the side's bell is on."),
            ("side high cut", "Whether the side's high cut is on."),
        ],
    },
    About {
        name: "effects/surge xt/frequency shifter",
        text: "Surge XT's Frequency Shifter: it moves every frequency of the sound up or down by the same number of hertz. Unlike a pitch shifter it does not keep harmonics in tune with one another, so a small shift makes a slow, swirling phasing beat, and a large one turns a note metallic and bell-like or clangorous. Its delay and feedback shift each echo further, for rising or falling spirals of echoes.",
        inputs: &[
            ("audio", "The sound to shift."),
            ("shift", "How far every frequency moves, in hertz, from -10,000 to 10,000: a few hertz either way for a gentle swirl, hundreds for a metallic clang. 0 to begin with."),
            ("right", "The right side's shift as a share of the left's, from -1 to 1. At 1 both sides shift alike and stay locked together; -1 shifts the right the other way, for a wide, spinning sound."),
            ("delay", "How long, in seconds, before the shifted sound is heard and fed back, from about 4 milliseconds to 32 seconds (the longest the delay holds is about 5 seconds at 48 kHz)."),
            ("feedback", "How much of the shifted sound goes round again, from 0 to 1, each echo shifted further."),
            ("mix", "How much of the shifted sound is heard, from 0 for only the dry sound to 1, where it begins, for only the shifted sound."),
        ],
        outputs: &[("audio", "The shifted sound.")],
        settings: &[],
    },
    About {
        name: "effects/surge xt/ring modulator",
        text: "Surge XT's Ring Modulator: it multiplies the sound by a carrier through a model of an analog diode ring, giving the sum and difference of every frequency in the two, the clangorous, bell-like, robotic sound of ring modulation, with the diodes' grit. The carrier is a sine or one of the sine oscillator's other waves, in up to 16 detuned copies spread across the stereo field, or any sound put into its carrier input. Its output is mono unless unison spreads the copies, as Surge's is.",
        inputs: &[
            ("audio", "The sound to modulate."),
            ("carrier", "The carrier, when the shape is audio in: another sound to multiply by."),
            ("frequency", "The carrier's frequency, in hertz. Middle C, 261.6 Hz, to begin with."),
            ("unison detune", "How far apart the unison copies of the carrier are spread, in cents."),
            ("forward bias", "The voltage, from 0 to 1, below which the diodes pass nothing: higher leaves quiet parts of the sound out and roughens it."),
            ("linear region", "Where, from 0 to 1, the diodes stop bending and pass the sound straight: lower is a cleaner multiplication, higher a softer, more distorted one."),
            ("low cut", "A high pass on the result, in hertz, when the low cut setting is on."),
            ("high cut", "A low pass on the result, in hertz, when the high cut setting is on."),
            ("mix", "How much of the result is heard, from 0 for only the dry sound to 1, where it begins, for only the result."),
        ],
        outputs: &[("audio", "The modulated sound.")],
        settings: &[
            ("shape", "The carrier's wave: the sine oscillator's 32 shapes, wave 1 a pure sine, or audio in, the carrier input."),
            ("unison voices", "How many copies of the carrier, from 1 to 16, spread across the detune and panned from right to left."),
            ("absolute", "Surge's absolute switch on the detune. In Surge's ring modulator it drops the carrier about three and a half octaves below the frequency shown, and leaves the detune in cents; it is here so that Surge patches that used it sound as they did."),
            ("low cut", "Whether the low cut is on."),
            ("high cut", "Whether the high cut is on."),
        ],
    },
    About {
        name: "modulators/surge xt/envelope",
        text: "Surge XT's envelope, as Surge's amp and filter envelopes play: attack, decay, sustain, and release, with Surge's curves, worked out every 32 samples and moved smoothly between. Digital mode draws each stage by its shape; analog mode charges and discharges like a capacitor, its decay settling at the sustain squared, for the softer, rounder movement of an analog synth. It begins when the key goes down and its gate is open, and lets the voice ring until its release ends.",
        inputs: &[
            ("gate", "Opens and closes the envelope together with the key. It rests open, so the key alone plays it; connect a rhythm to open it in time while the key is held."),
            ("attack", "How long it takes to rise, in seconds, from 1/256 s, which is none at all, to 32 s."),
            ("decay", "How long it takes to fall, in seconds. In digital mode this is the time for the whole fall from 1 to 0 in the decay's curve, so it reaches a sustain above 0 sooner than this."),
            ("sustain", "Where it stays while the key is held, from 0 to 1."),
            ("release", "How long it takes to fall away after the key is let go, in seconds."),
            ("retrigger", "Begins the envelope again each time this opens while the key is held, as a Surge LFO's step sequencer or MSEG retriggers its envelopes: connect an LFO XT's amp or filter EG trigger here. Once released, it is left to fall."),
        ],
        outputs: &[("level", "The envelope, from 0 to 1.")],
        settings: &[
            ("mode", "Digital, each stage drawn by its shape; or analog, a capacitor charged and discharged, as Surge's Analog mode."),
            ("attack shape", "Convex rises fast and eases in; linear rises evenly; concave starts slow and rushes at the end. Digital mode only."),
            ("decay shape", "Linear, quadratic, or cubic: how the decay curves down to the sustain. Digital mode only."),
            ("release shape", "Linear, quadratic, or cubic: how the release curves away, cubic dying fastest at first. Surge's amp envelope is cubic by default. Digital mode only."),
            ("freeze release", "Surge's Freeze Release at Sustain Level: when the key is let go, the level holds where it was for the release's time, then stops."),
            ("retrigger from", "Where a retrigger begins it again: from nothing, rising from silence as at a new note; or from where it is, rising on from its level, as Surge does for a voice per key or a mono voice that restarts from its latest."),
        ],
    },
    About {
        name: "effects/surge xt/delay",
        text: "Surge XT's Dual Delay, the delay most of Surge's presets use: a left and a right echo, each fed back into itself and across into the other, through a clipper, a low cut, and a high cut, so that the repeats grow darker and thinner as they fade. A slow modulation sways the time for a tape-like wobble or a chorused echo. Use it for slapback, ping-pong echoes with the crossfeed up, or long, dark, self-oscillating dub delays with the feedback high.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("left time", "How long until the left echo, in seconds. Surge's line holds about 5.5 seconds at 48 kHz."),
            ("right time", "How long until the right echo, in seconds. Not used while linked."),
            ("feedback", "How much of each echo is fed back into its own side, from -1 to 1: the gain is this cubed, so 0.5 is a gentle eighth and 1 repeats forever. Below 0 the echoes are inverted, a hollower sound, with feedback inverts on; off, a feedback below 0 feeds back as much as the same above."),
            ("crossfeed", "How much of each echo is fed across into the other side, from 0 to 1, cubed as the feedback is. Up, with the feedback down, the echoes ping-pong."),
            ("low cut", "A high pass on the echoes, in hertz, so each repeat grows thinner. 110 Hz to begin with; 0 for none."),
            ("high cut", "A low pass on the echoes, in hertz, so each repeat grows darker. About 2.5 kHz to begin with; past half the sample rate, none."),
            ("rate", "How fast the modulation sways the time, in hertz. A full sway up and down takes two cycles of this."),
            ("depth", "How far the modulation sways the time, in cents of pitch bend. 0 for none."),
            ("channel", "Which of the input's channels is echoed: -1 the left alone, 0 both, 1 the right alone."),
            ("mix", "How much echo is heard, from 0 for only the dry sound to 1 for only the echoes."),
            ("width", "How wide the echoes are, in dB on their side: 0 as they are, below 0 narrower, above 0 wider."),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[
            ("left mode", "Tape, where a time moved glides and bends the pitch as a tape delay's does; or clean, where it jumps to the new time through a short crossfade."),
            ("right mode", "The same for the right side. Not used while linked."),
            ("linked", "On, the right side follows the left's time and mode, as Surge's right time switched off."),
            ("clipping", "What the feedback passes through: off (beware, it can run away), a soft cubic clip, a tanh clip, a hard clip at full scale, or a hard clip 18 dB above it."),
            ("feedback inverts", "On, a feedback below 0 inverts the echoes, as Surge's feedback extended to bipolar; off, as Surge's plain feedback, it feeds back its size, the sign dropped."),
        ],
    },
    About {
        name: "effects/surge xt/chorus",
        text: "Surge XT's chorus: four voices reading one short delay, each swept by a slow triangle of its own and spread across the stereo field, for the classic shimmering, widening chorus. Feedback thickens it towards a flanger's ring, and a low and high cut shape what the voices add. Use it on pads, keys, and clean guitars, or with a short time and high feedback for metallic swirls.",
        inputs: &[
            ("audio", "The sound to be chorused."),
            ("time", "The delay the voices sweep about, in seconds: a few milliseconds is a chorus, under one a flanger."),
            ("rate", "How fast the voices sweep, in hertz."),
            ("depth", "How far the voices sweep, from 0 to 1, a share of the time."),
            ("feedback", "How much of the voices is fed back into the delay, from 0 to 1: up, the sound rings and thickens."),
            ("low cut", "A high pass on the voices, in hertz. 55 Hz to begin with; 0 for none."),
            ("high cut", "A low pass on the voices, in hertz. 3520 Hz to begin with; past half the sample rate, none."),
            ("mix", "How much of the voices is heard, from 0 for only the dry sound to 1, where it begins, for only the voices."),
            ("width", "How wide the voices are, in dB on their side: 0 as they are, below 0 narrower, above 0 wider."),
        ],
        outputs: &[("audio", "The chorused sound.")],
        settings: &[],
    },
    About {
        name: "effects/surge xt/flanger",
        text: "Surge XT's flanger: up to four combs tuned to a pitch, each swept by an LFO, for jet-plane whooshes, metallic, pitched swirls, and with feedback, ringing, resonant chords. In its arpeggiated modes the combs take turns, stepping through a chord at the rate. Use it on drums, pads, and synth lines, or with the combs alone and the spacing up for strange pitched echoes.",
        inputs: &[
            ("audio", "The sound to be flanged."),
            ("rate", "How fast the combs sweep, in hertz; in the arpeggiated modes, how fast they take turns."),
            ("depth", "How far the combs sweep, from 0 to 1."),
            ("voices", "How many combs sound, from 1 to 4; between whole numbers the last is part heard. Not used in the arpeggiated modes, where all four take turns."),
            ("base pitch", "The first comb's pitch, in hertz: the note the flanging rings at. Middle C to begin with."),
            ("spacing", "How far apart the combs are tuned, in semitones: 0 all on the base pitch, 7 a stack of fifths."),
            ("feedback", "How much the combs ring, from 0 to 1."),
            ("damping", "How much the feedback is damped, from 0 to 1."),
            ("width", "How wide the sound is, in dB on its side."),
            ("mix", "How loud the combs are, from -1 to 1; below 0 they are inverted, a hollower flange. 0.8 to begin with."),
        ],
        outputs: &[("audio", "The flanged sound.")],
        settings: &[
            ("mode", "Dry and combs, the classic flanger; combs only, a vibrato; or either with the combs arpeggiated, taking turns."),
            ("wave", "The shape of the sweep: sine, triangle, sawtooth, a wandering noise, sample and hold, or square."),
        ],
    },
    About {
        name: "effects/surge xt/phaser",
        text: "Surge XT's phaser: a chain of all-pass filters swept by an LFO and mixed with the dry sound, so that notches move through the spectrum in the classic swirling, whooshing phase sound. More stages make more notches; feedback sharpens them into a ringing, resonant sweep; spread moves them apart. Use it on pads, keys, and guitars, slowly for movement or quickly for a watery wobble.",
        inputs: &[
            ("audio", "The sound to be phased."),
            ("center", "Where the notches sit, from -1 to 1: two octaves down to two up."),
            ("feedback", "How much the stages are fed back, from -1 to 1: the further from 0, the sharper and more resonant the notches; below 0 the peaks and notches swap."),
            ("sharpness", "How narrow each stage's sweep of phase is, from -1 to 1."),
            ("rate", "How fast the LFO sweeps, in hertz. Not used while the rate is off."),
            ("depth", "How far the LFO sweeps the notches, from 0 to 1. It begins at 0: turn it up to hear the sweep."),
            ("stereo", "How far apart the left and right sweeps are, from 0, together, to 1, a quarter of a cycle apart."),
            ("mix", "How much of the phased sound is heard, from 0 to 1; a half gives the deepest notches."),
            ("width", "How wide the phased sound is, in dB on its side."),
            ("spread", "How far apart the stages' notches are, from 0 to 1. Not used in legacy mode."),
            ("tone", "A tone filter on the phased sound, from -1 to 1: below 0 a low pass darkens it, above 0 a high pass thins it. Even at 0 it gently rolls off the top, above 5 kHz. Not used while the tone filter is off."),
            ("phase", "Where the LFO stands, from 0 to 1 of its cycle, while the rate is off."),
        ],
        outputs: &[("audio", "The phased sound.")],
        settings: &[
            ("stages", "How many all-pass stages a channel, from 2 to 16, more stages making more notches; or 1, Surge's legacy mode, a single stage swept wide."),
            ("wave", "The LFO's shape: sine, triangle, ramp, saw, square, a wandering noise, or sample and hold."),
            ("rate off", "On, the LFO stands still where the phase input puts it, for a fixed phaser tone you can sweep yourself. It begins on, as a new phaser in Surge does: turn it off, and the depth up, to hear the LFO sweep."),
            ("tone filter", "Whether the tone filter is in. Off, as it begins, the phased sound is left as it is."),
        ],
    },
    About {
        name: "effects/surge xt/rotary speaker",
        text: "Surge XT's rotary speaker, a Leslie cabinet: the top end is thrown about by a spinning horn, its pitch bending as it comes and goes and its level swinging as it turns, while a slower rotor swings the low mids, and the drive can push it through one of eight waveshapers like an overdriven organ amp. Use it on organs and electric pianos, slow for a chorale, fast for a tremolo, or on anything that wants that swirling, spinning motion.",
        inputs: &[
            ("audio", "The sound to be spun."),
            ("horn rate", "How fast the horn spins, in hertz: under 1 a slow chorale, 6 or 7 a fast tremolo."),
            ("doppler", "How far the horn's coming and going bends the pitch, from 0 to 1. It begins at 0: turn it up to hear the horn."),
            ("tremolo", "How far the horn's turning swings the level, from 0 to 1. It begins at 0."),
            ("rotor rate", "How fast the low rotor turns, a share of the horn's rate, from 0 to 2: 0.7 is about a real cabinet's."),
            ("drive", "How hard the sound is driven into the waveshaper, from 0 to 1, while the drive is on."),
            ("width", "How wide the spinning sound is, in dB on its side."),
            ("mix", "How much of the cabinet is heard, from 0 for only the dry sound to 1. A third to begin with."),
        ],
        outputs: &[("audio", "The spun sound.")],
        settings: &[
            ("model", "Which waveshaper the drive goes through: soft, hard, asymmetric, sine, digital, OJD, full wave, or fuzz soft clip."),
            ("drive on", "Whether the sound is driven through the waveshaper at all. Off, as it begins, it is left clean."),
        ],
    },
    About {
        name: "effects/surge xt/floaty delay",
        text: "Surge XT's Floaty Delay: a dreamy, drifting delay whose echoes can play back faster, slower, or backwards, warbled by a slow wander of the time and a filter on the input, with darkened, softly clipped repeats. Use it for tape-like wow and flutter, octave-up or reversed echoes, and hazy, floating ambience.",
        inputs: &[
            ("audio", "The sound to be echoed."),
            ("time", "How long until the echo, in seconds, from 0.02 to 8."),
            ("playrate", "How fast the echoes play back, from -5 to 5: 1 as they went in, 2 an octave up, 0.5 an octave down, below 0 backwards."),
            ("feedback", "How much of each echo is fed back, from 0 to 1."),
            ("cutoff", "A low pass on what goes into the delay, in hertz; the repeats are filtered too, two and a half octaves above it. 440 Hz to begin with."),
            ("resonance", "How much the input filter rings at its cutoff, from 0 to 1."),
            ("warp rate", "How fast the warp wanders, in hertz."),
            ("warp width", "How differently the warp wanders on the left and right, from 0, alike, to 1."),
            ("pitch depth", "How far the warp moves the time, bending the echoes' pitch, from 0 to 1."),
            ("filter depth", "How far the warp moves the input filter's cutoff, from 0 to 1."),
            ("low cut", "A high pass on the echoes, in hertz. 13.75 Hz to begin with, which does next to nothing."),
            ("mix", "How much echo is heard, from 0 for only the dry sound to 1 for only the echoes. 0.3 to begin with."),
        ],
        outputs: &[("audio", "The sound with its echoes.")],
        settings: &[],
    },
    About {
        name: "effects/surge xt/ensemble",
        text: "Surge XT's Ensemble, the lush, shimmering chorus of the string machines of the 1970s: three short delays, shared between left and right, each swept by a slow and a fast wobble, built on a model of the bucket-brigade chips those machines used, with their gritty saturation and dark filtering. Use it to turn a plain saw into a classic string ensemble, or for a warm, wide, vintage chorus on pads and keys.",
        inputs: &[
            ("audio", "The sound to be thickened."),
            ("anti-alias filter", "How bright the sound going into the delays is, in hertz; it opens and closes with the clock, as a real bucket brigade's does. 6 kHz to begin with."),
            ("rate 1", "How fast the slow wobble sweeps the delays, in hertz."),
            ("depth 1", "How far the slow wobble sweeps them, from 0 to 1."),
            ("rate 2", "How fast the fast wobble sweeps the delays, in hertz."),
            ("depth 2", "How far the fast wobble sweeps them, from 0 to 1."),
            ("clock", "The bucket brigade's clock, in kHz, from 1.5 to 100: lower is a longer delay, darker and grittier; higher is shorter and cleaner."),
            ("saturation", "How much of the bucket brigade's saturation is heard, from 0 to 1."),
            ("feedback", "How much of the delays is fed back, from 0 to 1, for a more resonant, flanging sound."),
            ("width", "How wide the ensemble is, from -1, swapped, through 0, mono, to 1, as it is."),
            ("mix", "How much of the ensemble is heard, from 0 for only the dry sound to 1, where it begins, for only the ensemble."),
            ("reconstruction filter", "A low pass on what comes out of the delays, in hertz, as on the real chips' outputs. 6 kHz to begin with; past half the sample rate, none."),
        ],
        outputs: &[("audio", "The thickened sound.")],
        settings: &[
            ("type", "Which delay: a clean digital delay, or a bucket brigade of 128 to 4096 stages, the more stages the longer and darker the delay at a given clock."),
        ],
    },
    About {
        name: "effects/surge xt/tape",
        text: "Surge XT's Tape, Jatin Chowdhury's model of an analog tape machine, in three sections that can each be switched off. Hysteresis is the tape's magnetism, solved as the physics has it: a warm, rounded saturation that thickens the low end and softens transients, with a tone tilt before it. Loss is the playback head, which dulls the highs more the slower the tape and the wider the gap, and adds a head bump. Degrade wears the tape out: dropouts that come and go, hiss, a darker top, and wobbling level. Use it to warm and glue a mix, or, pushed, for lo-fi and worn cassette sounds.",
        inputs: &[
            ("audio", "The sound to be put on tape."),
            ("drive", "How hard the tape is driven, from 0 to 1: more drive, more saturation."),
            ("saturation", "How soon the tape saturates, from 0 to 1: higher saturates at lower levels, more squashed and dense."),
            ("bias", "The tape's bias, from 0 to 1: low bias gives a grittier, more distorted sound, high bias a cleaner one."),
            ("tone", "A tilt before the tape, from -1 to 1: positive lifts the treble and lowers the bass, negative the other way, up to 18 dB at 800 Hz."),
            ("speed", "The tape's speed, in inches a second, from 1 to 30: slower tape loses more of the highs."),
            ("gap", "The playback head's gap, in microns, from 1 to 50: wider dulls the highs and moves the head bump down."),
            ("spacing", "How far the tape is from the head, in microns, from 0.1 to 20: further dulls the highs steeply."),
            ("thickness", "How thick the tape is, in microns, from 0.1 to 50: thicker dulls the highs gently."),
            ("depth", "How deep the degrade goes, from 0 to 1: the dropouts' strength and, with the amount, the hiss."),
            ("amount", "How much degrade, from 0 to 1: more hiss, a darker top, and more frequent dropouts."),
            ("variance", "How much the degrade wanders at random, from 0 to 1: the darkness, level, and dropouts' timing scattered."),
            ("mix", "How much of the tape is heard, from 0 for only the dry sound to 1 for only the tape."),
        ],
        outputs: &[("audio", "The sound through the tape.")],
        settings: &[
            ("hysteresis", "Whether the hysteresis section, the tape's saturation and the tone before it, is on."),
            ("solver", "How the hysteresis is solved: RK2 is the lightest, RK4 the usual, NR4 and NR8 Newton-Raphson, closer still and heavier. Each sounds slightly different when driven."),
            ("loss", "Whether the loss section, the playback head's dulling and head bump, is on."),
            ("degrade", "Whether the degrade section, the dropouts, hiss, and wear, is on. On, it darkens the very top a little even at a depth of 0, as Surge's does."),
        ],
    },
    About {
        name: "effects/surge xt/chow",
        text: "Surge XT's CHOW, Jatin Chowdhury's truculent distortion: a compressor with no attack or release, which flattens one side of the wave wherever it passes the threshold, by the ratio. It makes a lopsided, buzzy, gated-sounding grit, rich in even harmonics. Use it for rude basses and leads, or with a high threshold for a touch of asymmetry.",
        inputs: &[
            ("audio", "The sound to be squashed."),
            ("threshold", "Where the squashing begins, in dB from -96 to 0: lower is more distorted. It acts about 12 dB higher than it reads, as in Surge."),
            ("ratio", "How hard the wave is squashed past the threshold, from 1, not at all, to 20, nearly flat."),
            ("mix", "How much of it is heard, from 0 for only the dry sound to 1 for only the squashed."),
        ],
        outputs: &[("audio", "The sound, squashed.")],
        settings: &[("flip", "Whether it squashes the negative side of the wave instead of the positive.")],
    },
    About {
        name: "effects/surge xt/resonator",
        text: "Surge XT's Resonator: three resonant filters side by side, a low, a middle, and a high band, each ringing at its own frequency, after a waveshaper that bends the sound a little more on one side than the other, as the Polymoog's power supply did. It gives a sound the hollow, vocal ring of a body or a formant: on drums and plucks it makes three pitched tones sing out, and swept it talks. It runs at twice the rate inside. Based on Surge XT's Resonator effect.",
        inputs: &[
            ("audio", "The sound to be rung."),
            ("frequency #", "Where the band rings, in hertz, from 60 Hz to 7.5 kHz. Band 1 begins at 150 Hz, band 2 at 700 Hz, band 3 at 3.5 kHz."),
            ("resonance #", "How sharply the band rings, from 0 to 1. The mode keeps it from ringing on by itself."),
            ("gain #", "How loud the band is, as a multiplier: 0.5, where it begins, is -6 dB, and 0 silences it."),
            ("gain", "The level of the rung sound, in dB."),
            ("mix", "How much of the rung sound is heard, from 0 for only the sound put in to 1 for only the bands."),
        ],
        outputs: &[("audio", "The sound with its bands rung.")],
        settings: &[
            ("mode", "What the bands are: low pass, keeping what is below each frequency with a peak at it; band pass, keeping only around each frequency; band pass + notch, the same with the middle band turned over, so that it cuts a notch where it meets the others; or high pass. Surge's Mode; band pass to begin with."),
            ("frequency 1 extended", "On, frequency 1 reaches from 60 Hz to 7.5 kHz, as Surge's extended range; off, it is held to its own band, 60 to 300 Hz, however far it is modulated."),
            ("frequency 2 extended", "The same for frequency 2, whose own band is 300 to 1,500 Hz."),
            ("frequency 3 extended", "The same for frequency 3, whose own band is 1,500 to 7,500 Hz."),
            ("resonance 1 extended", "On, resonance 1 goes past 0 to 1 when modulated there, as Surge's extended range; off, it stops at 0 and 1."),
            ("resonance 2 extended", "The same for resonance 2."),
            ("resonance 3 extended", "The same for resonance 3."),
        ],
    },
    About {
        name: "effects/surge xt/combulator",
        text: "Surge XT's Combulator: three comb filters side by side, each a short echo fed back into itself so that it rings at its frequency and every harmonic of it, the second and third tuned around the first and panned apart. It turns any sound, even a drum or a burst of noise, into a pitched, metallic or plucked chord, from a gentle shimmer to a buzzing drone; with extra noise, the combs are excited by noise that rises and falls with the sound. It runs at twice the rate inside. Based on Surge XT's Combulator effect.",
        inputs: &[
            ("audio", "The sound to be rung."),
            ("extra noise", "How much noise is mixed into the combs, from 0 to 1, as loud as the sound put in and following it, so that it rings only while the sound plays."),
            ("frequency 1", "Where the first comb rings, in hertz; C4 to begin with. Surge's Center."),
            ("offset #", "How far the comb rings from the first, in semitones, a quarter above and below to begin with, for a slow beating chorus."),
            ("frequency #", "Where the comb rings, in hertz, when it is set absolute."),
            ("feedback", "How long and loud the combs ring, from -1 to 1. Negative rings an octave lower and hollower, on the odd harmonics only."),
            ("tone", "Darker below 0, a low pass coming down, and brighter above, a high pass going up. 0 leaves it open."),
            ("gain #", "How loud the comb is, as a multiplier: 0.5, where each begins, is -6 dB."),
            ("pan #", "Where the comb sits, from -1 left to 1 right. The first comb is in the middle."),
            ("mix", "How much of the combs is heard, from 0 for only the sound put in to 1 for only the combs."),
        ],
        outputs: &[("audio", "The sound with its combs rung.")],
        settings: &[
            ("comb # absolute", "Whether the comb has its own frequency in hertz rather than an offset from the first comb. Surge's extended range for Offset 2 and 3."),
            ("tone filter", "Whether the tone control is on; off, its filters are left out altogether, as Surge's Tone switched off."),
        ],
    },
    About {
        name: "effects/surge xt/vocoder",
        text: "Surge XT's vocoder: the sound it is on, the carrier, split into up to 20 bands, each band as loud as the same band of a second sound, the modulator. Talk or sing into the modulator and play a bright pad or saw through the audio input, and the pad speaks. Each band is a narrow band pass; the bands are spread evenly in pitch from the min frequency to the max. CalmSynth's own vocoder is another design; this one is Surge's, as Surge's patches have it.",
        inputs: &[
            ("audio", "The carrier: the sound to be shaped, best bright and steady, a saw or a noisy pad."),
            ("modulator", "The modulator, whose loudness in each band shapes the carrier: a voice, drums, anything with a changing spectrum. With nothing here the vocoder is silent at a mix of 1."),
            ("gain", "How much the modulator is raised or lowered before it is measured, in dB."),
            ("gate", "How quiet a band of the modulator must be before it is taken as silence, in dB below the gain; -96 lets everything through. Raise it to keep background hiss from opening the bands."),
            ("env follow", "How fast each band follows the modulator, from 0, smooth and slow, to 1, quick and crisp."),
            ("Q", "How narrow the bands are, from -1, wider and smoother, to 1, narrower and more resonant."),
            ("min frequency", "The lowest band's frequency, in hertz. 180 Hz to begin with."),
            ("max frequency", "The highest band's frequency, in hertz. 7.5 kHz to begin with."),
            ("range", "How much wider (up to 1) or narrower (down to -1) the modulator's bands are spread than the carrier's: away from 0, the modulator's spectrum is stretched or squeezed onto the carrier, shifting the voice's formants."),
            ("center", "Moves the modulator's bands up (towards 1) or down (towards -1) against the carrier's, shifting the voice's formants."),
            ("mix", "How much is vocoded, from 0 for only the carrier to 1 for only the vocoded sound."),
        ],
        outputs: &[("audio", "The vocoded sound.")],
        settings: &[
            ("bands", "How many bands, from 4 to 20, used in fours: fewer is cruder and more robotic, more is clearer."),
            ("modulator input", "Which of the modulator's sides is measured: mono sums both, left or right takes one, and stereo measures each side for its own side of the carrier."),
        ],
    },
    About {
        name: "effects/surge xt/convolution",
        text: "Surge XT's convolution: the sound played through an impulse response, a WAV file of a room, a hall, a cabinet, or anything struck once, so that it takes on that space or body. The response can be stretched or squeezed, trimmed from the front, or turned back to front for a swelling, reversed reverb, then tilted brighter or darker and cut low and high. With no response loaded, the sound passes as it is. CalmSynth's convolver is the plainer cousin; this one is Surge's, as Surge's patches have it.",
        inputs: &[
            ("audio", "The sound to be convolved."),
            ("pre-delay", "How long, in seconds, before the response begins, up to 1. Once a pre-delay has been set, the convolved sound is a little darker, above about 11 kHz, as Surge's is."),
            ("tilt center", "Where the tilt pivots, in hertz: below it is lowered and above it raised, or the other way round. Heard only with the tilt setting on."),
            ("tilt slope", "How far the tilt goes, in dB, from -12 to 12: at 6, the top is 6 dB louder and the bottom 6 dB quieter; negative darkens."),
            ("low cut", "A high pass on the convolved sound, in hertz. Heard only with the low cut on setting on."),
            ("high cut", "A low pass on the convolved sound, in hertz. Heard only with the high cut on setting on."),
            ("mix", "How much is convolved, from 0 for only the dry sound to 1 for only the convolved."),
        ],
        outputs: &[("audio", "The sound, convolved.")],
        settings: &[
            ("sample", "The impulse response, a WAV file. One channel is heard on both sides; of two, each side its own."),
            ("embedded", "Whether the response is saved inside the patch, so the patch carries it wherever it goes."),
            ("size", "How far the response is stretched, from 0.5, half as long and higher, to 2, twice as long and lower. 1 leaves it as it was."),
            ("start", "How much of the response is cut from its front, from 0 to 0.9 of it; with reverse on, from its end instead."),
            ("reverse", "Whether the response is turned back to front from the reverse point on, so the tail swells up rather than dying away."),
            ("reverse from", "Where the turning back begins, from 0, the whole response reversed, to 0.5, the second half."),
            ("tilt", "Whether the tilt is heard."),
            ("low cut on", "Whether the low cut is heard."),
            ("high cut on", "Whether the high cut is heard."),
        ],
    },
    About {
        name: "debugging/probe",
        text: "A probe, which listens to a signal and tells you what it hears. It passes the signal through untouched and speaks a reading, such as the level, peak, pitch, or frequency: once, at regular intervals, or whenever its trigger opens. Use it to check what a patch is doing: how loud a sound is, how far an LFO reaches, or what note an oscillator is really playing.",
        inputs: &[
            ("audio", "The signal to be measured, passed through untouched."),
            (
                "trigger",
                "When it speaks at trigger, it speaks a reading each time this gate opens, summing up everything since the last.",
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
        name: "notes/step sequencer",
        text: "A loop of steps that plays notes of its own while a key is held, in time with the host: one note at a time, each step a note, a rest, or a glide, from the key you hold or from a key of its own. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys; or use them anywhere a signal goes. It starts from its first step when a key goes down with none held, and stops when the last key comes up.",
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
        name: "notes/polyphonic sequencer",
        text: "Notes placed in a loop, each with its own start, length, pitch, and velocity, as many sounding at once as overlap, played while a key is held, in time with the host, from the key you hold or from a key of its own. Each note sounds on a channel of its own, so whatever you connect after it is copied for each channel, as for each key held. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys. Import MIDI clip fills it from a MIDI file. It starts from the loop's start when a key goes down with none held, and stops when the last key comes up.",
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
        name: "notes/arpeggiator",
        text: "An arpeggiator: it plays the keys you hold one at a time, a step each, in time with the host, in the order you pressed them, every key at each octave before the next octave up. Each note sounds for its note length on a channel of its own, so notes may overlap; a step that comes back to a note still sounding starts it again. Connect its pitch, gate, and velocity to a note's pitch in, gate in, and velocity in, and that note's voices play its notes instead of the keys. It starts again when a key goes down with none held.",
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
        name: "notes/stack",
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
        name: "notes/transport",
        text: "Where the host's song is, as signals: its position, how far through the bar and the beat it is, whether it is playing, and its tempo. Use it to lock an LFO or a sequence to the song, or to change a sound as the song plays.",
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
        text: "The note being played, as signals: its pitch, gate, velocity, the wheels, and more. Use it to send velocity to a filter's cutoff, the pitch to an effect's time, or the mod wheel anywhere. With notes from MIDI notes connected to its gate in, the voices play those notes in place of the keys, so you can transpose them or let only some through on the way. Every patch has one, and it cannot be removed.",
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
        name: "modulators/midi controller",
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
        text: "Where all the voices are added together. Everything before it runs once for each note, and everything after it once for the whole instrument, so put shared effects such as a reverb after it, where one room serves every note. Every patch has one, and it cannot be removed.",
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
        text: "A modulation: it maps a modulator onto an input in a straight line, from its minimum where the modulator is lowest to its maximum where the modulator is highest. One is made for you whenever you connect a modulator to a parameter.",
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
        name: "effects/delay",
        text: "A plain delay line: the sound again, a set time later, and nothing more. Any time is exact, and moving the time bends the pitch the way tape does. It's a building block rather than a finished effect: use it for feedback loops of your own, to offset one sound against another, or for flanging and vibrato when its time is modulated.",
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
        name: "effects/echo",
        text: "An echo, or feedback delay. Each repeat is quieter than the last and passes through a low cut and a high cut, so the repeats thin and darken as they fade, like a tape echo, and they can bounce between the sides in ping pong. Use it for rhythmic echoes, dub throws, slapback, and a sense of space behind a sound.",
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
        name: "effects/supertap",
        text: "A multi-tap delay: any number of taps, each an echo with its own time, feedback, filters, level and pan, heard together and each at an output of its own. A tap can play backwards. Set the lines to one tape and the taps become heads on a single tape, as on a Space Echo: every head hears the others' repeats, and the echoes build into rhythms no single echo makes. Use it for stereo delays with a different time on each side, rhythmic patterns, reverse echoes, and tape-echo textures. Based on REAPER's ReaDelay.",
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
        name: "effects/tape",
        text: "A tape machine, recording and playing back: the warm saturation and soft compression of driven tape, the gentle pitch wander of wow and flutter, and the darker, softer top end of slow or worn tape, with the swell in the bass that tape heads give. Modelled on the physics of magnetic tape. Use it on a whole mix for glue, drive it on drums and bass for weight, or turn up the wow and flutter for a lo-fi or cassette wobble. Its sound is a fraction of a millisecond late, and the rest of the patch is kept in step with it.",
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
        name: "effects/chorus",
        text: "A chorus: up to sixteen copies of the sound, each delayed by a slowly swinging time, drifting in and out of tune with one another and spread wide. Use it to thicken pads and strings, widen a mono sound, or give an electric piano its shimmer. Based on Serum's chorus.",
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
        name: "effects/flanger",
        text: "A flanger: one copy of the sound, delayed by a few swinging milliseconds and fed back into itself. Mixed with the original, it carves a comb of notches that sweep up and down: the classic jet-plane whoosh. Use it on pads, guitars, drums, and anything that wants movement.",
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
        name: "effects/reverb",
        text: "A dense, smooth reverb. It has no early reflections, so it sounds more like the tail of a space than its walls, and its echoes drift slowly so long tails don't ring. Use it for atmosphere, rooms and halls, widening, or, with a short decay, to smear transients and change a sound's colour. Based on Jean-Marc Jot's feedback delay network.",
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
        name: "effects/surge xt/classic reverb",
        text: "A classic digital reverb in four room shapes, each with a colour of its own, metallic in some and woody in others, and an EQ on the reverb. Its echoes are sparser and grainier than the reverb's. Use it for small rooms and chambers, a bright, lively space on drums and plucks, or, with a long decay and the low cut up, a thin, airy wash. Based on Surge XT's Reverb 1.",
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
        name: "effects/surge xt/lush reverb",
        text: "A lush reverb that builds up densely and smoothly into a soft tail with a gentle shimmer. Its slowly swinging delays keep long tails from ringing on one pitch. Use it for halls and plates, big pads and leads, and long ambient tails. Based on Surge XT's Reverb 2.",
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
        name: "effects/surge xt/spring reverb",
        text: "A spring reverb, like the springs in a guitar amplifier, with the drip and chirp a spring makes as its high notes arrive before its low. It can wander, and it can be knocked, as if the amplifier were bumped. Use it for surf guitar, dub, and vintage organs, on drums for a boing, or knocked on its own as a sound. Based on Jatin Chowdhury's spring reverb in Surge XT.",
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
        name: "effects/surge xt/nimbus",
        text: "A granular texture processor. It keeps recording the last second or so of what goes in and plays it back as a cloud of grains, a pitch shifter and time stretcher, a looping delay, or a spectral processor, then through its own diffuser, filters, reverb, and feedback. Freeze stops the recording and plays on over what it holds. Most controls do something different in each mode. Use it for clouds and pads from anything, frozen textures, stretched and shifted voices, glitchy loops, and smeared washes. Based on Mutable Instruments' Clouds, by Emilie Gillet, as Surge XT's Nimbus runs it.",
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
        name: "effects/phaser",
        text: "A phaser: a chain of filters sweeping up and down, mixed with the original so that notches glide through the sound. It is softer and more liquid than a flanger, because its notches are spaced unevenly. Use it on electric pianos, pads and guitars, and anything that wants a slow, swirling movement.",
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
        name: "mixing/width",
        text: "A stereo width control. It can narrow a sound to mono, leave it as it is, or make it wider, and it can keep everything below a chosen frequency in mono so the bass stays centred. Use it to widen pads, tighten basses, and check how a patch sounds in mono.",
        inputs: &[
            ("audio", PROCESSED),
            ("width", "How wide the sound is. 0 is mono, 1 as it was, and 2 twice as wide."),
            ("mono below", "Below this frequency, in hertz, the sound is made mono. At 0 nothing is."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "mixing/imager",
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
        name: "mixing/dc blocker",
        text: "A DC blocker: it takes out a constant offset, where the sound swings about some value other than 0. You can't hear the offset, but it uses up headroom, thumps where a note starts or stops, and changes what a compressor or distortion after it does; a frozen granular cloud can make one. It's a gentle high pass, so nothing you can hear is lost.",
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
        name: "mixing/mid side split",
        text: "Splits a stereo sound into its mid, what the two sides have in common, and its side, how they differ. Put a mid side join after it, and whatever you connect between them works on the mid or the side alone: an EQ on the side, a compressor on the mid, a reverb on the side only.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[
            ("mid", "What the two sides have in common: half their sum."),
            ("side", "How the two sides differ: half their difference. Silent for a mono sound."),
        ],
        settings: &[],
    },
    About {
        name: "mixing/mid side join",
        text: "Turns a mid and a side back into a stereo sound: the other end of a mid side split. The mid alone is heard in the middle; the side alone has no middle and vanishes in mono. A stereo sound connected to either input is heard as the average of its two sides.",
        inputs: &[
            ("mid", "What the two sides are to have in common."),
            ("side", "How the two sides are to differ: the left is the mid plus this, the right the mid minus it."),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[],
    },
    About {
        name: "mixing/phase inverter",
        text: "Flips the sound upside down. Alone it sounds the same; added to the sound it came from, it cancels it, so it can take one sound away from another, or, after a filter, leave only what the filter took out. On one side alone it makes a sound with no middle, which vanishes in mono.",
        inputs: &[("audio", PROCESSED)],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[("sides", "Which sides are flipped: both, the left, or the right.")],
    },
    About {
        name: "distortion/distortion",
        text: "A distortion, or waveshaper, with a choice of curves from warm saturation to hard clipping, folding, and rectifying. It's oversampled, so even heavy drive stays free of harsh aliasing. Use it to add warmth and grit, turn a sine into something rich, or make a sound snarl. Many of its shapes are based on Serum's.",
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
        name: "distortion/bit crusher",
        text: "A bit crusher: it rounds every sample to a coarser set of steps, as old samplers and game consoles did, adding a gritty digital buzz that grows harsher as the bits go down. Use it for lo-fi drums, chiptune textures, and digital grit. For a lower sample rate as well, put a sample and hold before it.",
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
        name: "distortion/surge xt/waveshaper",
        text: "Surge XT's scene waveshaper, as a Surge voice runs it between its two filters, with every one of its shapes: saturators, harmonic and additive shapers, rectifiers, wavefolders, fuzzes, and trigonometric curves. It runs at twice the sample rate and is brought down as Surge brings its scenes down, so a shape sounds as it does in Surge. Use it to recreate a Surge patch, or for any of its many characters of distortion.",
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
        name: "effects/frequency shifter",
        text: "A frequency shifter: it moves every frequency in the sound up or down by the same number of hertz. Unlike a pitch shifter, this breaks the harmonic relationships, so tones turn clangorous and bell-like; small shifts, a few hertz different on each side, make a slow, swirling phasing. Use it for metallic and alien sounds, barber-pole effects, or subtle stereo movement.",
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
        name: "effects/compressor",
        text: "A compressor with a soft knee: above the threshold it turns the sound down by the ratio, and makeup gain brings the whole back up. It can also compress upward, raising quiet sound below a second threshold, which is half of what OTT does, and it can listen to a sidechain instead of its own sound. Use it to even out dynamics, add punch, glue sounds together, or duck one sound under another. Based on the design of Giannoulis, Massberg, and Reiss.",
        inputs: &[
            ("audio", "The sound to be compressed."),
            ("threshold", "The level, in dB, above which it begins to work."),
            (
                "ratio",
                "How strongly it compresses. At 4, a sound 4 dB over the threshold comes out 1 dB over it. At 1 it does nothing.",
            ),
            (
                "attack",
                "How quickly it turns the sound down, in seconds. This is about seven times the figure most compressors show: 20 ms here is like 3 ms on most others.",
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
        name: "effects/pitch shifter",
        text: "A pitch shifter: it moves a sound up or down in pitch while keeping its timing. It has a slightly grainy, shimmering character, more so at large shifts. Use it for octave doubling, harmonies, and shimmering textures, above all in a feedback loop with a reverb.",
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
        name: "effects/vocoder",
        text: "A vocoder: it makes one sound speak with the shape of another. With a voice as the modulator and a bright synth as the carrier, the synth seems to talk. Use it for robot voices, talking synths, and rhythmic textures with a drum loop as the modulator.",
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
            ("attack", "How quickly each band follows the modulator getting louder, in seconds."),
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
        name: "filters/state variable",
        text: "A clean resonant filter: low pass, band pass, high pass, notch, or peak, plus gentle one-pole low and high passes. It never adds saturation of its own and stays smooth however fast its cutoff and Q are swept, even at audio rate. Use it for classic subtractive sweeps, thinning or darkening a sound, or a resonant, vocal edge. Based on Andrew Simper's state-variable filter.",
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
        name: "filters/ladder",
        text: "A Moog-style ladder filter, with 24 and 12 dB low passes, a band pass, and a high pass. It sounds warm and round, and turning up the drive thickens it without making it louder. Use it for fat basses, smooth leads, and anything that wants the weight of a classic analogue filter.",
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
        name: "filters/serum/chamberlin",
        text: "A resonant filter with a dozen responses, from low pass to blends that change their kind as you sweep the morph. It saturates as it rings, so a high Q sings at a steady level instead of growing without end, and pushed past that it whistles on its own. Use it for bright, slightly gritty sweeps and screaming resonance. Based on Hal Chamberlin's state-variable filter, as Serum builds it.",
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
        name: "effects/serum/three-band compressor",
        text: "A multiband compressor that splits the sound into lows, mids and highs, and both squashes the loud parts and lifts the quiet ones in each. The result is dense, bright and even, with the quiet edges of every band brought forward: the over-the-top sound of so much modern electronic music. Based on Serum's multiband compressor.",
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
        name: "effects/serum/hall reverb",
        text: "A hall reverb: a bright, slightly metallic room that builds up quickly and fades evenly. Use it to put a synth in a space, from a small room to a long hall. Based on Serum's Hall reverb.",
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
        name: "effects/serum/plate reverb",
        text: "A plate reverb: dense from the first moment, smooth and a little chorused, with no distinct early echoes. Use it for vocal-style plates on leads and plucks, and for long washes. Based on Serum's Plate reverb.",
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
        name: "filters/serum/german lp",
        text: "A Moog-style 24 dB low pass in which every stage saturates, so it stays in tune and its resonance sings round and warm when pushed. It grows thicker as it's driven. Use it for fat analogue basses and leads and squelchy resonant sweeps. Based on Serum's German LP filter.",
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
        name: "effects/ring modulator",
        text: "A ring modulator: it multiplies the sound by a steady sine, so it comes out at new, inharmonic frequencies, metallic and bell-like, or as a tremolo when the frequency is very low. Use it for clangorous bells, robot voices, and harsh sci-fi textures, and with key tracking for tones that stay in tune. Based on Serum's Ring Mod filters.",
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
        name: "filters/serum/french lp",
        text: "A 24 dB low pass with a short echo of its own output fed back in, tuned to the cutoff. The returning sound thickens the resonance and adds a hollow, slightly vocal colour that follows the cutoff. Use it for warm, vintage-sounding basses and pads, and for a resonance with more body than a plain filter's. Based on Serum's French LP filter.",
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
        name: "filters/serum/distorted comb",
        text: "A comb filter fed back on itself and driven hard into a clip, then shaped by a resonant filter. It snarls and buzzes at its frequency, a gritty pitched distortion that follows the note when the frequency does. Use it for aggressive basses, growls, and metallic leads. Based on Serum's Dist.Comb filters.",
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
        name: "filters/serum/scream",
        text: "A screaming distortion: the sound is fed round a phase-smearing filter, clipped hard, and shaped by a resonant filter. It shrieks and howls, a harsh, vocal distortion that moves with the frequency. Use it for screaming leads, aggressive basses, and wild sweeps. Based on Serum's Scream filters.",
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
        name: "filters/serum/vowel",
        text: "A talking filter: several band passes set where a voice's formants sit, so a buzzy sound speaks or sings a vowel. Raising the frequency glides through the vowels, and the voice changes who seems to be singing. Use it on saws and basses for a vocal growl, swept by an envelope or LFO for a wah or a yoi, and on pads for a choir. Based on Serum's Formant filters.",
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
        name: "filters/serum/phaser",
        text: "A phaser that stands still: notches carved at a frequency you set, rather than swept by its own LFO. Feedback sharpens the notches and the peaks between them, and negative feedback moves them. Use it for hollow, vocal colours, sweeping the frequency for a phaser you play by hand, or tracking the note for a growl. Based on Serum's Phs filters.",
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
        name: "filters/serum/reverb comb",
        text: "A small, tuned reverb: at a low frequency it is a small room, at a high one a metal box, ringing at pitches the frequency sets. Use it for short tuned ambience, metallic and boxy resonances, and, swept, a whooshing change of space. Based on Freeverb, as Serum's Reverb filter builds it.",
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
        name: "filters/serum/comb",
        text: "A comb filter that rings at a frequency and its harmonics, with a filter inside its loop to darken or thin each return. Negative feedback rings at the odd harmonics an octave lower, hollow like a clarinet. Use it to make plucked strings and metallic tones from noise, and to give any sound a pitch. Based on Serum's comb filters.",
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
        name: "filters/serum/mg ladder",
        text: "A four-pole ladder low pass, an early digital copy of the Moog ladder. As the feedback rises the low end thins and a peak grows at the cutoff, until it whistles on its own. Use it for classic basses and leads, a warm low pass that thins as it resonates, and whistling self-oscillating sweeps. Based on Serum's MG filters.",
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
        name: "effects/serum/flanger",
        text: "A flanger: a very short delay sweeping up and down, mixed with the sound so a comb of notches sweeps through it. With feedback the notches turn into ringing peaks, for a jet-plane whoosh. Use it on pads, guitars, and drums, slowly for a swirl or fast for a metallic warble. Based on Serum's flanger.",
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
        name: "effects/serum/phaser",
        text: "A phaser: notches that glide up and down through the sound. With feedback the notches sharpen and ring. Use it on pads, keys, and guitars for a slow swirl, or quickly for a bubbling warble. Based on Serum's phaser.",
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
        name: "effects/serum/chorus",
        text: "A four-voice chorus: slowly swinging delays that make the sound swim gently in pitch and spread across the stereo field, darkened before they're mixed back in. Use it to widen pads and leads, thicken a single voice, or, with feedback and short delays, for metallic, flanger-like colour. Based on Serum's chorus.",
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
        name: "effects/unison",
        text: "A unison effect: up to seven detuned copies of the sound laid over it, beating against it like unison voices rather than wobbling like a chorus, then spread wide. The bass stays solid, since the copies leave the lows alone. Use it to thicken a single note into a supersaw-like wall, widen pads, or, with few copies and a slow rate, add a gentle shimmer. Based on Serum's Hyper and Dimension.",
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
        name: "filters/surge xt/korg 35",
        text: "The filter of the Korg MS-20, with a 12 dB low pass and a high pass. Its resonance and saturation give it an aggressive, screaming character. Use it for acid lines, snarling leads, and anything that wants to sound raw. Based on Surge XT's Korg 35.",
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
        name: "filters/surge xt/diode ladder",
        text: "The diode ladder filter of the Roland TB-303. Its resonance is thinner and squelchier than a Moog ladder's, with slopes of 6 to 24 dB an octave. Use it for acid basslines above all, and for any sound that wants a rubbery, liquid resonance. Based on Surge XT's diode ladder.",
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
        name: "filters/surge xt/ob-xd 12 db",
        text: "The 2-pole filter of the Oberheim SEM and OB-X, as OB-Xd and Surge XT have it: a state variable filter that is smooth and open, its resonance gently pulled by a diode pair, so it rounds off rather than whistles. Use it for warm pads, brass, and polysynth sounds. It runs at twice the sample rate, as in Surge.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."),
            ("resonance", RESONANCE),
            ("multimode", "With the response at morph, from 0 to 1: low pass at 0, a notch at the middle, and high pass at 1, sliding smoothly between them."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass: low pass, band pass, high pass, or notch, each 12 dB an octave; or morph, which slides from low pass through notch to high pass by the multimode input."),
            ("pushed", "Pushes the resonance a little past where it would stop, so that at full resonance the filter sings on by itself as a sine at its cutoff. Surge's Pushed subtype."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/ob-xd 24 db",
        text: "The 4-pole filter of OB-Xd, as Surge XT has it: four stages in a loop like a ladder, the first softly limited, so that its resonance is full and round. Use it for fat basses, sweeps, and classic polysynth leads. It runs at twice the sample rate, as in Surge.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."),
            ("resonance", RESONANCE),
            ("pole morph", "With the slope at morph, from 0 to 1: 6 dB an octave at 0, 12 at a third, 18 at two thirds, and 24 at 1, sliding smoothly between them."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("slope", "How steeply the filter falls above its cutoff: 6, 12, 18, or 24 dB an octave. 24 dB legacy is the slope Surge 1 had, a mix of the last two stages. Morph slides between the slopes by the pole morph input."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/xpander",
        text: "The OB-Xd 4-pole filter read as the Oberheim Xpander reads its own: the input and its four stages mixed in fifteen ways, so that one filter is a low pass, high pass, band pass, notch, or phaser, each with the same resonance. Use it to find a voice for a sound that a low pass alone does not give. It runs at twice the sample rate, as in Surge XT.",
        inputs: &[("audio", FILTERED), ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("mode", "How the stages are mixed. Low pass of 6 to 24 dB an octave; high pass of 6 to 18 dB; band pass of 12 or 24 dB; a notch; a phaser, which shifts the phase and passes everything, and with resonance makes a peak; and high pass, notch, or phaser with a gentle low pass after them, to take the edge off the top."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/cutoff warp",
        text: "Jatin Chowdhury's cutoff warp filter, as Surge XT has it: one to four resonant filters in a row, each with a saturator in its feedback, so that the louder the sound the further its cutoff is pushed, and a loud note bends the filter as it plays. Quiet, it is a clean filter; driven, it growls and smears. It runs at twice the sample rate, as in Surge.",
        inputs: &[("audio", FILTERED), ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass: low pass, high pass, notch, band pass, or allpass, which passes everything but shifts its phase, and with resonance rings."),
            ("stages", "How many filters are in the row, from 1 to 4. Each adds 12 dB an octave to the slope and more of the warp."),
            ("saturator", "The curve in the feedback. Tanh is smooth; soft clip is smooth too but flattens sooner; OJD is a pedal's curve, clean in the middle and lopsided, with a louder resonance."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/resonance warp",
        text: "Jatin Chowdhury's resonance warp filter, as Surge XT has it: one to four resonant filters in a row, each saturated inside, so that the louder the sound the more its resonance is eaten away. Quiet notes ring and loud ones stay round and thick. It runs at twice the sample rate, as in Surge.",
        inputs: &[("audio", FILTERED), ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass: low pass, high pass, notch, band pass, or allpass, which passes everything but shifts its phase, and with resonance rings."),
            ("stages", "How many filters are in the row, from 1 to 4. Each adds 12 dB an octave to the slope and saturates again."),
            ("saturator", "The curve inside: tanh is smooth, and soft clip flattens sooner and harder."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/tri-pole",
        text: "Surge XT's tri-pole, after Ian Fritz's Threeler: three simple filter stages, each low or high pass, with a loop of resonance around them that saturates as an analog circuit does. It is wild and unstable at high resonance, screaming and chirping, and gritty when driven. It runs at twice the sample rate, as in Surge.",
        inputs: &[("audio", FILTERED), ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("mode", "Whether each of the three stages is a low pass or a high pass, in order: low low low is a dark low pass, high high high a thin high pass, and the two mixed are band passes of different characters."),
            ("output", "Which stage the sound is taken from: the first is the gentlest slope, 6 dB an octave, and the third the steepest, 18."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/fast svf",
        text: "Surge XT's Fast SVF: Andrew Simper's state variable filter, clean, light, and precise, its resonance smooth up to a sharp peak but never singing by itself. Use it wherever you want a plain, well-behaved filter, or a bell or shelf to shape tone. It runs at twice the sample rate, as in Surge.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."),
            ("resonance", RESONANCE),
            ("gain", "For the bell and shelves, how much they boost or cut, in dB."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass. Low pass, high pass, band pass, and notch, 12 dB an octave; peak, which is low pass less high pass, a peak at the cutoff; allpass, which passes everything but shifts its phase; and a bell, a low shelf, and a high shelf, which boost or cut by the gain. Surge itself offers the first six."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/surge xt/cascade svf",
        text: "Surge XT's Cascade SVF: two state variable filters in a row with one resonance looped around both, 24 dB an octave, its resonance full and even. Driven, the loop saturates, so the resonance grows thick and can sing by itself at full. It runs at twice the sample rate, as in Surge.",
        inputs: &[("audio", FILTERED), ("cutoff", "The cutoff, in semitones from the A at 440 Hz, as Surge XT sets it: 0 is 440 Hz and 12 an octave up. What is connected to it adds semitones, so an envelope sweeps it by a musical interval wherever it starts."), ("resonance", RESONANCE)],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass: low pass, high pass, band pass, notch, peak, or allpass, which passes everything but shifts its phase."),
            ("driven", "Puts a saturator in the resonance loop, so loud sound is rounded and full resonance sings by itself."),
            ("compensated", "For the low pass only, lifts the sound as the resonance rises, so the bass is not lost as it would otherwise be."),
            ("key tracking", FILTER_TRACKING),
        ],
    },
    About {
        name: "filters/eq band",
        text: "One band of a parametric EQ: a bell, a low shelf, or a high shelf. It is clean and transparent, and leaves the sound untouched at 0 gain. Use it to shape tone, cut a harsh frequency, or add weight or air; several in a row make a full equalizer.",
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
        name: "filters/filter table",
        text: "A filter drawn as a wavetable: each frame's harmonics are a filter's shape, harmonic 24 at the cutoff, and the position moves through the frames, morphing smoothly from one filter to the next. A frame can be any shape at all: a low pass, a vowel, a comb, a curve you draw by formula, or the tone of a recorded sound. Use it for filter sweeps no ordinary filter makes, talking and vowel movement, and evolving tone; edit its table with Ctrl+Shift+W. A new one sweeps from a resonant low pass through a band pass to a high pass. It cannot ring or self-oscillate, as a resonant analog filter does. Based on Kilohearts' Filter Table.",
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
        name: "distortion/shaper table",
        text: "A distortion drawn as a wavetable: each frame is a curve from the sound going in to the sound coming out, and the position morphs from one curve to the next. A new one goes from clean through soft clipping and hard clipping to wavefolding, so turning the position up drives it harder. Use it for distortion that changes over time, from gentle warmth to aggressive folds, and for curves you draw yourself; edit its table with Ctrl+Shift+W. Based on Kilohearts' Shaper Table.",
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
        name: "filters/superfilter",
        text: "Many filters in a row, each a bell, a shelf, a comb, or a vowel, set differently at each of its snapshots, and a morph that moves the whole chain smoothly from one snapshot to the next. With many random bells and the morph moving slowly, a sound seems to talk, its tone always shifting. Use it for moving, vocal textures on basses and pads, slow evolving colour, and with an LFO on the morph, a wobble no single filter makes. Randomize it to draw a new chain. The tree shows it by filter; Change view, in the palette, shows it by snapshot and back, and Delete or Ctrl+L on a filter or a snapshot removes or splits it. Inspired by an idea of Virtual Riot's.",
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
        name: "filters/formant",
        text: "A formant filter that makes a sound sing a vowel, gliding smoothly between a, e, i, o, and u. A bright sound put through it seems to speak or sing. Use it for talking basses, choral pads, and vowel sweeps.",
        inputs: &[
            ("audio", "The sound to be shaped. Bright sounds with many harmonics, like a saw, work best."),
            ("vowel", "Which vowel is sung, from 0 to 4: a, e, i, o, u. Values between glide from one to the next."),
            ("shift", "Moves the voice up or down, in semitones. Up sounds smaller, down larger."),
        ],
        outputs: &[("audio", "The sound, shaped into a vowel.")],
        settings: &[],
    },
    About {
        name: "filters/comb",
        text: "A comb filter that rings at a pitch and all its harmonics, with a metallic, resonant tone. Turned negative it rings at only the odd harmonics an octave lower, hollow like a clarinet; as a flange it cuts deep notches between its peaks. Use it to tune noise into pitched tones, add resonances to a bass that follow its notes, make metallic and flanged textures, or give a sound a resonant body. Its flange is based on Serum's comb and flange.",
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
        name: "filters/static phaser",
        text: "A phaser that stands still: notches and peaks at a fixed pitch, made by a chain of allpass stages mixed back with the sound, with feedback to make the peaks ring. Two stages make a single notch, or turned negative a single ringing peak; more stages add more notches and peaks around it. Played with key tracking, its resonances follow the notes, which makes a growl bass more interesting while keeping it in tune.",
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
        name: "physical/string",
        text: "A plucked, struck, or bowed string, physically modelled. It rings at the note's pitch when sound is put into it: a short burst of noise plucks it, a short pulse strikes it like a piano's hammer, and a steady sound bows it. It dies away as a real string does, highs first, and made stiff, its partials stretch sharp as a piano's do. Use it for pianos, guitars, harps, and bowed textures, or as a resonator that gives any sound a pitched body. Based on the Karplus-Strong algorithm.",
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
        name: "physical/resonator",
        text: "A resonator: the ringing body of an instrument, as a bar, a tine, a drum skin, a plate, a string, a tube, or pitches set by a formula. It makes no sound of its own: strike it with a mallet, scrape it with noise, or play any sound through it and the sound takes on its ring. Struck, a bar sounds like a marimba or a chime, a tine like an electric piano, a membrane like a drum, and a plate like a gong. Use it for mallets, bells, and drums, as the body of another sound, or to build an instrument that could not exist.",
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
        name: "physical/mallet",
        text: "A mallet or hammer: one short pulse for each note. By itself it is a click or a thump; put into a resonator or a string, it strikes them as a stick or a piano hammer would, and its hardness sets how bright the note is. Louder notes strike harder and brighter without anything connected. Use it for pianos, mallet percussion, bells, and drums, or to ping a filter.",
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
        name: "physical/tube",
        text: "A tube, the bore of a clarinet or a flute, to be blown by a breath. Connect a breath into it and its back output to the breath's back input, and the two sound at the tube's pitch: with the mouth closed, a clarinet's hollow odd harmonics; open, a flute's every harmonic. It rings on a little after the breath stops. Use it for clarinets, flutes, and pipes, or blow it with noise or a saw for a tube that is not an instrument.",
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
        name: "physical/breath",
        text: "A breath that blows a tube: a clarinet's reed or a flute's jet of air across an edge. Connect it to a tube's audio input, and the tube's back output to its back input. It blows while the key is held, starting and stopping over 15 milliseconds as a tongue does, so it needs no envelope. Blown harder, the tube overblows by itself: a flute jumps the octave, a clarinet the twelfth, and beyond come squeals and multiphonics. Without a tube, a jet gives only a faint breath and a reed nothing worth hearing, so always blow one into a tube.",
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
        name: "physical/bow",
        text: "A bow for a string. Connect it to the string's audio input, and the string's output to the bow's string input. While the key is held the bow drags across the string, which sticks and tears loose over and over, and that is how a bowed note sustains. Too light or too slow and it whistles on a harmonic; too hard, it growls and crunches; too fast, it slips and falls silent. It bows at the string's end, so leave the string's strike and pickup points at 0. Use it for bowed strings, or bow a resonator or anything else that rings.",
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
        name: "distortion/pickup",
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
        name: "effects/convolver",
        text: "A convolution reverb: the sound played through an impulse response, a recording of how a room, a speaker cabinet, a spring, or anything else answers a single click. A recording of a hall puts the sound in that hall. It adds no latency; a response of a second or two is light on processing, and the longest, 30 seconds, is heavy. Use it after the voice sum for real rooms and halls, guitar and bass cabinets, the colour of old equipment, or, with any short sound as the response, strange resonances and smears.",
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
        name: "effects/spectral compressor",
        text: "A compressor on every frequency at once: the sound is split into thousands of narrow bands, and each is compressed on its own, turned down where it is loud and up where it is quiet. Pushed hard, it evens any sound toward pink noise: it tames resonances, brings up quiet harmonics, and turns anything into a roaring wash. With a sidechain, it can give the sound another sound's tone colour, or duck it only at the frequencies where the sidechain is loud. It adds latency, which the host is told about. Based on Robbert van der Helm's Spectral Compressor.",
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
                "How fast each band reacts as it gets louder, in seconds to go 60 dB of the way. Short is crisp and smeary; long evens out the spectrum over a passage.",
            ),
            ("release", "How fast each band reacts as it gets quieter, in seconds to go 60 dB of the way."),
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
        name: "effects/buffer glitch",
        text: "A buffer glitch: when a note begins, it catches one cycle of the incoming sound at the note's pitch and repeats it for as long as the note is held. Lightly used on a beat or a loop, it is an in-tune glitch, a CD skipping on the note; played as an instrument, its wave is whatever was sounding when the key went down. With the feedback below 1 and the tone turned down, each repeat fades and darkens, like a plucked string struck by the sound it caught. Low notes catch long stretches, so a note a few hertz up repeats a rhythmic fragment. Based on Robbert van der Helm's Buffr Glitch.",
        inputs: &[
            ("audio", "The sound to catch, usually from outside the voices: a loop, a beat, or another instrument."),
            ("pitch", "The pitch the catch repeats at, in semitones from the note played."),
            (
                "crossfade",
                "How long, in seconds, the start of the loop is blended with the incoming sound the second time round, so that it does not click.",
            ),
            ("attack", "How fast the loop fades in when the key goes down, in seconds to go 60 dB of the way."),
            ("release", "How fast the loop fades out when the key comes up, in seconds to go 60 dB of the way."),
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
        name: "oscillators/granular",
        text: "A granular oscillator: it plays a sample as a cloud of short overlapping grains, each a fragment faded in and out. A playhead moves through the sample and the grains are taken from around it, so the recording can be slowed, frozen, or scrubbed without changing its pitch, and played at any pitch without changing its speed. The cloud mode scatters grains at random for textures, pads, and shimmering clouds. The pitch synchronous mode plays a voice at any note with its formants where they were, so a vocal stays a person rather than a chipmunk high up; the formant input moves them on their own. It does not hold a note by itself: put an envelope on it.",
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
            ("pitch spread", "Each grain's pitch is moved up to this many semitones either way, at random."),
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
                "Cloud begins grains at the density, scattered as the spreads say. Pitch synchronous begins one each cycle of the note, keeping the recording's formants.",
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
        ],
    },
    About {
        name: "effects/granulator",
        text: "A granular effect: it keeps the last few seconds of the sound going through it and plays them back as a cloud of short overlapping grains, each a fragment faded in and out. The grains can be pitched, reversed, and spread in time, pitch, and stereo at random. Freeze stops it taking in more, so the grains play on over what it held: a pad from a single moment. Use it for smeared, shimmering textures after a pluck or a voice, stuttering rhythms from a few long grains, clouds of pitched echoes, or drones from whatever was playing.",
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
            ("pitch spread", "Each grain's pitch is moved up to this many semitones either way, at random."),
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
        ],
    },
    About {
        name: "effects/multiband compressor",
        text: "A multiband compressor that splits the sound into bands and both squashes the loud parts and lifts the quiet ones in each. Each band is evened out on its own, so the result is dense, bright, and very even, and a note out of silence comes through with a short, bright edge; heavily used, it is the hyper-compressed sound of modern bass music. It starts with three bands set as OTT is, and can have up to 1024. Use it on basses and leads for aggression and detail, on pads and drums to bring up their tails, and when resampling a wavetable over and over, to stop the spectrum drifting. Based on Xfer's OTT.",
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
                "How quickly this band reacts as it gets louder, in seconds to go 60 dB of the way, which is about seven times the figure most compressors show.",
            ),
            ("band # release", "How quickly this band reacts as it gets quieter, in seconds to go 60 dB of the way."),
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
        name: "filters/band splitter",
        text: "A band splitter, or crossover: it divides a sound into two or more bands by frequency, each with its own output. Use it to treat the lows, mids, and highs differently, such as distorting only the mids or widening only the highs, then add the bands back together.",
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
        name: "filters/disperser",
        text: "A disperser: a chain of allpass filters that leaves the level of every frequency alone and changes only when each one arrives. Frequencies near the chosen one are delayed the most, so a sharp attack is drawn out into a chirp: a laser zap or a springy smear. Mixed with the dry sound, it carves still notches like a phaser. Use it on drums and plucks for zaps and lasers, on basses to soften or reshape the attack, and on anything to change its character without changing its tone.",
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
        name: "oscillators/basic waves",
        text: "A virtual analogue oscillator with four classic waves: sine, triangle, saw, and square. It sounds bright and exact, like a clean analogue synthesizer that never drifts, and its edges are smoothed so high notes do not alias. Use it for basses, leads, and pads, or turn its key tracking off and use it as an LFO.",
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
        name: "oscillators/sampler",
        text: "A sampler: it plays a recording once or in a loop, following the keyboard from its root key, trimmed to its start and end points. A loop can crossfade into itself so its seam does not click. The points are inputs, so they can move while a note plays: sweep the loop through the recording, or give each note its own start. It does not hold a note by itself: put an envelope after it, and to let a one-shot play out after the key is released, add its remaining output to the envelope's release. Use it for drums, sampled instruments, vocal chops, and textures.",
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
        name: "oscillators/wavetable",
        text: "A wavetable oscillator: it plays a table of single-cycle waves and moves smoothly from one to the next, the classic sound of a morphing timbre. It plays up to 16 detuned copies in unison, has phase and spectral warps that reshape the wave, and never aliases unless you ask it to. It loads tables from Serum and Surge files. Use it for supersaws, evolving pads, growling basses, and almost anything that needs a moving timbre. Based on Vital's wavetable oscillator.",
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
        ],
    },
    About {
        name: "oscillators/noise",
        text: "A noise generator in three colours, all equally loud. White noise is even at every frequency and sounds like hiss. Pink falls 3 dB an octave and sounds like rain or a waterfall. Brown falls 6 dB an octave and sounds like surf or distant thunder. Use it for breath in a pad, the snap of a snare, wind and ocean effects, or to pluck a string.",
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
        name: "oscillators/sample and hold",
        text: "A sample and hold: at a steady rate it takes a new value and holds it until the next. The value is random or taken from its sound input. Slow and random, it gives the stepped, wandering modulation of classic analogue synthesizers. Put in the path of a sound, it lowers the sample rate for a gritty, lo-fi effect.",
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
        name: "oscillators/mseg",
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
        name: "kits/classic fm",
        text: "A classic FM synthesizer in one module, like the DX7: a set of sine operators, each at a ratio of the note, feeding the phase of an operator below it or the output, with feedback. It makes the bells, electric pianos, basses, brass, and glassy pads FM is known for, and instead of fixed algorithms you choose how many operators there are and what each one feeds. Every operator also has its own phase input and output, so anything the settings do not reach can be connected, and two kits can be joined. Switched to the DX7's laws, it plays a DX7 voice as the DX7 did, in the DX7's own numbers.",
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
        name: "modulators/dx7 lfo",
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
        name: "kits/object-based",
        text: "Physically modelled objects in a room: bars, tines, plates, balls, shells, rods, and boxes of steel, glass, wood, rubber, and more, struck or thrown by the notes, bouncing off the floor, the walls, and one another, and heard by a pair of microphones standing in the room. Each object rings by its own modes, which its shape, size, and material set, and a blow is as hard as its speed makes it: twice as fast is louder and a little brighter, and there is no limit, so an object can be struck harder than any hand could. Struck past its strength an object fails as its material does: metal dents out of tune, glass shatters into pieces that fly and clatter, wood cracks and goes dead, until the repair input mends them. Walls can be open, and what goes out through one is heard from outside. Use it for mallet instruments, bells, and percussion in a real space, for impacts and falling debris, and for sounds that could only happen with superhuman force.",
        inputs: &[
            ("level", "The volume of everything the microphones hear, in dB."),
            ("width", "How wide the room is, east to west, in metres. Objects and the listener are placed in metres from its south-west corner at the floor."),
            ("depth", "How deep the room is, south to north, in metres."),
            ("height", "How high the ceiling is, in metres."),
            ("listener x", "Where the pair of microphones stands, east from the west wall, in metres."),
            ("listener y", "Where the pair stands, north from the south wall, in metres. Objects at a larger y are in front of it while it faces north."),
            ("listener z", "How high the pair is, in metres: 1.2 is a seated head."),
            ("listener facing", "Which way the pair faces, in degrees from north: 90 is east. What is to its left is heard on the left."),
            ("microphone spacing", "How far apart a spaced pair is, in metres. Wider is a wider stereo image with a hole in the middle; 0 is mono."),
            ("reflections", "How loud the first echoes off the room's surfaces are, in dB, beside how the surfaces themselves would have them. -60 is a room with no walls to the ear."),
            ("reverb", "How loud the room's tail is, in dB, beside what its size and surfaces give."),
            ("gravity", "How fast things fall, in metres a second squared: 9.81 is the Earth's, 1.6 the Moon's, and below 0 things fall upward."),
            ("heaviest", "The heaviest a thrown or struck-away object may be made, in kilograms: one that would be heavier, tuned low or sized big, is made smaller, keeping a tuned pitch. 40 to begin with, a few bowling balls; much heavier, and it bends the floor further than it should."),
            ("floor pitch", "Semitones on the floor's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the floor."),
            ("floor decay", "How long the floor's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("floor level", "How loud the floor rings, in dB, beside what it does to what hits it, which this does not change."),
            ("ceiling pitch", "Semitones on the ceiling's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the ceiling."),
            ("ceiling decay", "How long the ceiling's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("ceiling level", "How loud the ceiling rings, in dB, beside what it does to what hits it, which this does not change."),
            ("north wall pitch", "Semitones on the north wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the north wall."),
            ("north wall decay", "How long the north wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("north wall level", "How loud the north wall rings, in dB, beside what it does to what hits it, which this does not change."),
            ("east wall pitch", "Semitones on the east wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the east wall."),
            ("east wall decay", "How long the east wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("east wall level", "How loud the east wall rings, in dB, beside what it does to what hits it, which this does not change."),
            ("south wall pitch", "Semitones on the south wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the south wall."),
            ("south wall decay", "How long the south wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("south wall level", "How loud the south wall rings, in dB, beside what it does to what hits it, which this does not change."),
            ("west wall pitch", "Semitones on the west wall's modes: on its own pitch, or on A 440 where it is tuned. A macro here plays the west wall."),
            ("west wall decay", "How long the west wall's lowest mode rings, in seconds, its higher modes falling as its material's do; at 0, as its material does, damped ten times by the building that holds it, or a wall would boom for seconds."),
            ("west wall level", "How loud the west wall rings, in dB, beside what it does to what hits it, which this does not change."),
            ("distance falloff", "How much quieter things are further from the listener. At 100 percent, as in air, 6 dB quieter each time the distance doubles; at 0, everything is as loud as at a metre, near or far, though still heard to be near or far by its delay and its reflections and reverb. For playing the kit evenly wherever its notes land."),
            ("doppler", "How far a moving thing's pitch bends as it goes by. At 1, as in air: a ball at 40 metres a second passing the listener swoops from about two semitones up to two down. At 2 twice as far, at 0 not at all. Changes of motion bend by this much, as a fly-by or a bounce; a thing coming steadily closer settles back to its own pitch over about 0.3 seconds, so that the room keeps its size."),
            ("repair", "A gate that mends every object: each time it rises past 0.5, dents, cracks, and broken pieces are forgotten and every object sounds as it was made."),
            ("variation", "How much each note differs from the last of its key, as a hand's do: at 1, by up to a tenth of its speed and a tenth of the way along where it strikes, beside everything else the room draws by chance; at 0, every note of a key is as the last, so a pattern sounds the same every time round."),
            ("object # x", "Where the object stands, east from the west wall, in metres. For one for each key, where middle C's stands; the other keys go east and west of it by the spacing. Moved, it goes there smoothly, and what it meets feels it move: modulate a placed shell's x with an envelope and the beads inside it are shaken."),
            ("object # y", "Where the object stands, north from the south wall, in metres."),
            ("object # z", "How high the object is, in metres from the floor."),
            ("object # size", "How big the object is, in centimetres: a bar's or tine's length, a ball's, shell's, or tube's width, a plate's side. Bigger is lower: a bar twice as long sounds two octaves lower. Not used while it is tuned."),
            ("object # thickness", "How thick the object is, in centimetres: a bar's, a plate's, a shell's or tube's wall, a rod's diameter. Thicker is higher and stiffer (a closed shell only a little, ringing by its whole skin), and a thin object glides further when it is struck hard."),
            ("object # pitch", "Moves every mode of the object, in semitones. Tuned, the lowest mode is the key's pitch moved by this; untuned, the pitch its size gives moved by this."),
            ("object # level", "How loud the object is heard, in dB, without changing how it moves or how hard it strikes back."),
            ("object # decay", "How long the lowest mode rings, in seconds, until it has faded by 60 dB. 0 is the material's own: steel rings for many seconds, wood for a fraction of one."),
            ("object # top decay", "How long the sound around 4 kHz rings, in seconds. 0 is the material's own."),
            ("object # spacing", "For one for each key, how far apart the keys' objects are, in centimetres, east to west. Below 0, the high keys are to the west."),
            ("object # strength", "How hard a blow it takes before it fails, as the speed of the blow in metres a second. 0 is the material's own: glass 3, oak 6, steel 12. Rubber and felt never fail."),
            ("object # glide", "How far the object's pitch rises while it moves a long way, in semitones: a hard hit starts sharp and falls to pitch as it dies, as a drum or a gong does. A plate, a shell, or a box glides so far at a movement as large as its thickness, as it stretches when it bends; a bar, a tine, or a rod only at a movement as large as its length, so it wants far more glide for the same rise. Below 0 it starts flat and rises. Every mode glides the same way, each a little apart, and no further than an octave."),
            ("object # wobble", "How far a blow at 3 metres a second sets the object's pitch wobbling, in semitones, as a thunder sheet or a flexed saw does: harder blows wobble more, and the wobble dies away with the sound."),
            ("object # wobble rate", "How fast the wobble goes, in hertz, or with wobble quickening, how fast it goes once it has settled."),
            ("object # drive", "How far the object stiffens as it moves a long way, so that a hard blow fills in upward and rounds toward a square, as a thin metal bowl or a cymbal dropped or struck hard does: what acoustics calls brassiness, gentle and around the blow, fading as the sound does. It is a spring in the object, so it gives back what it takes and grows with the blow, unlike a clipper after it. At 1, a movement as large as its thickness (a plate, a shell, a box) or its length (a bar, a tine, a rod) stiffens it as much again as its lowest mode's own spring, and it stiffens at most about four and a half times that. 0 for none."),
            ("object # mouth elevation", "For a bowl, which way its mouth faces as it is made, in degrees up from level: 90 mouth up, -90 mouth down, as a bowl turned over, a lid, or a coconut's half set down to clop. A bowl meets things by its rim and its dome, rocks, tips, and rolls round on its rim; the air in it rings, lower as its rim closes on what its mouth faces. A bowl struck with leads with its mouth."),
            ("object # count", "For an object inside an object, how many of it there are, from 0 to 16, each worked as a body of its own: beads you can hear one by one."),
            ("object # grains", "For an object inside an object, how many grains of it there are besides, up to 5000, worked together as a cloud: rice, seeds, sand, or shot, the hiss of a shaker, which no 16 beads make. Shaken, the cloud is thrown from wall to wall and the grains are stirred, ringing their container by chance as they strike it and clicking among themselves; at rest they are silent, and falling freely too, and landing they chick. Their size, material, and roundness are the object's; too many for what holds them, they are made smaller."),
            ("object # solidity", "For a ball, how solid it is, from 0, a skin as thin as can be, to 1, solid through: its wall that share of its radius. Solid, a small ball rings far above hearing and is heard by its knock, a click as long as its blow, brighter the smaller and faster it is and the harder what it meets: a steel ball a centimetre across on oak clicks up to some 12 kHz, and five centimetres up to some 3; what is softer, the oak or the ball, sets it, and the ball's own material is heard in how it bounces; hollowed, it rings as a closed shell does, by its whole skin, lower the thinner its wall, and is lighter, and its skin gives as it is struck. A hollow ball can hold an object inside it."),
            ("object # end", "For a tube, the share of its mass in a solid end, from 0 to 0.9: a casing's base, a shotgun shell's brass head. It is heavier for it, its wall ringing as before, and its end takes that share of every blow without giving: a thin open tube dents and rings and hardly leaves the floor, and with a heavy end it bounces."),
            ("object # roundness", "How round it is, from 1, a sphere that rolls, to 0, a grain that will not. A marble rolls round the inside of a bowl for seconds; seeds, rice, and the beads of a shaker tumble and slide to a stop. Less round, it is slowed by its friction as it rolls."),
            ("object # rim gap", "For a bowl, how far its rim stays open on average however hard it is pressed, in millimetres, as a rough rim never mates with what it meets: a coconut's half a few millimetres, a lid on a stove nearly none. The air in the bowl leaks out through it, so a pressed bowl closes and its air sounds no lower than so open. 0 seals."),
            ("object # mouth direction", "For a bowl, which way its mouth leans, in degrees from north toward east, where it does not face straight up or down."),
            ("object # wobble quickening", "In semitones, how deep the wobble is when it goes at half its wobble rate: deeper, it goes slower, so a hard blow sets it swinging slowly, and it quickens to its wobble rate as it dies away. 0 keeps it at its rate."),
            ("object # bend", "Bends the object, in semitones: every mode rises, and the upper modes fade as the bend traps the sound, so a bent plate sings nearly as a sine, as a flexatone or a musical saw does."),
            ("object # rattle", "How likely each mode is to be caught short when the object is struck past its strength, from 0 to 1: as a rattling or cracked part does, random modes stop ringing a moment after the blow."),
            ("object # coupling", "How fast pairs of modes trade their sound, in hertz: one fades as the other swells and back, as a cymbal's or a gong's do. 0 is none."),
            ("object # spin", "How long a thrown object spins on its edge once it comes to rest, in seconds, ticking faster and faster as it settles, as a coin or a lid spun on the floor does, then stopping dead. 0 is none."),
            ("object # density", "What its material's density is multiplied by: at 0.1, steel as light as balsa, rattling about like a ping-pong ball but ringing as steel. Lighter, it is quicker to stop and start; an untuned object rings higher for it, and a tuned one is made bigger to keep its pitch."),
            ("object # stiffness", "What its material's stiffness is multiplied by: stiffer, an untuned object rings higher, and every blow on it is shorter and brighter; softer, lower and duller, its blows longer."),
            ("object # bounce", "What every blow it is in keeps of the speed is multiplied by, the lesser of the two materials' to begin with, held to all of it: at 1.5, a rubber ball on oak bounces about twice as high."),
            ("object # friction", "What its material's friction is multiplied by: how much a glancing blow turns it, and how far it slides before it rolls."),
            ("object # knock", "How loud the object's knock is, in dB, beside its level: what its sudden stops give out as a whole, the sharp tick of a hard ball landing on a hard floor, apart from the ringing of its modes."),
            ("object # shards", "How many pieces each mode it loses becomes, from 1 to 8, each a little apart in pitch and in the way it flies: 4 is a shattering four times as full. A blow breaks off at most 32, and each takes a place among the most objects, which may want raising."),
            ("object # audio", "The sound put into the object, which its sound setting says what to do with: carry, open by its hits, or shake its modes with."),
            ("object # mode # level", "How loud this mode of the object is heard, as a multiplier: 0 silences it. Connect an envelope or an LFO to shape one mode alone. It changes what is heard, not how the mode moves."),
            ("object # mode # pitch", "Moves this mode of the object alone, in semitones."),
            ("launcher # slowest", "How fast the launcher strikes or throws for the softest note, in metres a second. A hand on a marimba is about 1 to 5; there is no limit."),
            ("launcher # fastest", "How fast it strikes or throws for the hardest note, in metres a second. Notes between go between by their velocity, evenly in ratio: from 0.5 to 50, half velocity is 5."),
            ("launcher # distance", "How far from the object the striker starts, in metres. 0 strikes at once, already moving; further away, it flies there and arrives that much later, and falls on the way if gravity has time to act. For a throw that starts short of what it hits, how far short."),
            ("launcher # strike point", "Where along the object it strikes, from 0 to 1. Modes with a still point there are not heard; near the end of a bar every mode sounds, in the middle the odd ones drop out. Only a bar, a tine, a rod, a plate, or a box has such places: every mode of a ball, a shell, a tube, or a bowl is met wherever it is struck, as each is a pair turned a quarter of a wave from each other around it."),
            ("launcher # striker size", "How big the striker is, in centimetres: a ball's width, or a stick's length. A bigger ball is heavier and duller."),
            ("launcher # striker mass", "How heavy the striker is, in grams. 0 is what its size and material make it. A heavy striker at the same speed is louder and darker; a light one at a high speed, sharp and bright. Where the striker is an object, the mass of the hand holding it, added behind it while it is held: a coconut's half held in a hand strikes with a few hundred grams behind it."),
            ("launcher # lifting", "How fast the hand lifts the striker away once it has struck, in metres a second. The striker stops where it struck and rings on; what this changes is the air: a bowl struck with lets the air back in between its rim and what it struck as fast as it is lifted. The air drawn in through the widening slit and the air the bowl sweeps as it rises all but cancel outside, so two coconut halves pulled apart are near silent at any speed, a whoosh at most, as real ones are."),
            ("launcher # stroke", "How far a holding hand moves what it holds, in centimetres: an egg shaker a few."),
            ("launcher # hand rate", "How many strokes a second a hand makes: a holding hand on and on, each way one, or a rolling hand, each a strike. With tempo sync on, 8 at 120 beats a minute are sixteenths, and follow the tempo."),
            ("launcher # pressure", "How hard a rubbing hand presses its stick on what it rubs, in newtons: ten or so for a singing bowl. Harder, it comes up sooner and sings louder; lighter, it slips and never sings."),
            ("launcher # grip play", "How loosely a holding hand holds, in millimetres: how far what it holds slides along the stroke, half each way, before it knocks against the hand, by the striker material. 0 holds it firmly, and it only follows. Only what is loose or launched slides: a placed object goes with the hand however it is held. A centimetre or so, and a shaker clacks against the fingers at every turn: with a hard material, a shaker and castanets at once."),
            ("launcher # x", "Where a thrown object starts, east from the west wall, in metres; or, struck, where a launched-only object is made to be struck away."),
            ("launcher # y", "Where a thrown or struck launched-only object starts, north from the south wall, in metres."),
            ("launcher # z", "How high a thrown or struck launched-only object starts, in metres."),
            ("launcher # direction", "For a strike, which side the striker comes from, and for a throw, which way it is thrown, in degrees from north: 90 is east."),
            ("launcher # elevation", "For a strike, how far above the object the striker comes from, and for a throw, how far upward it is thrown, in degrees: 90 is straight down onto it, or straight up; 0 is level."),
            ("launcher # spread", "How far each note's direction and elevation stray at random, in degrees, so that no two throws land alike."),
            ("launcher # topspin", "How fast what it throws, or its striker, turns as it goes, in turns a second: its top forward with topspin, so that it dips in the air and kicks on as it bounces; below 0, backspin, so that it floats and bounces back. A ping-pong ball takes 50 or more; a steel ball hardly curves for any."),
            ("launcher # sidespin", "Turns a second about the upright, clockwise seen from above, curving it right in the air and kicking it sideways off what it meets; below 0, left."),
        ],
        outputs: &[
            ("audio", "What the pair of microphones hears, left and right."),
            ("object # damage", "How broken the object is at its worst, from 0 whole to 1 all gone: its modes lost, deadened, and put out of tune, any one alone breaking it as much. For a key's object, its worst key; for one launched only, the worst of it about the room. Held until it is repaired."),
            ("object # hit", "1 for a millisecond whenever the object hits or is hit, 0 otherwise: for an envelope's or an oscillator's retrigger. The kit plays for all voices, so every voice hears it."),
            ("object # hit speed", "How fast the object's last hit was, in metres a second, held until the next: for how hard a retriggered envelope sounds."),
            ("object # broke", "1 for a millisecond whenever the object dents, cracks, or shatters."),
            ("object # shards", "1 for a millisecond whenever pieces come off the object."),
            ("floor hit", "1 for a millisecond whenever something hits the floor."),
            ("floor hit speed", "How fast the last thing to hit the floor was going, in metres a second, held until the next."),
            ("ceiling hit", "1 for a millisecond whenever something hits the ceiling."),
            ("ceiling hit speed", "How fast the last thing to hit the ceiling was going, in metres a second, held until the next."),
            ("north wall hit", "1 for a millisecond whenever something hits the north wall."),
            ("north wall hit speed", "How fast the last thing to hit the north wall was going, in metres a second, held until the next."),
            ("east wall hit", "1 for a millisecond whenever something hits the east wall."),
            ("east wall hit speed", "How fast the last thing to hit the east wall was going, in metres a second, held until the next."),
            ("south wall hit", "1 for a millisecond whenever something hits the south wall."),
            ("south wall hit speed", "How fast the last thing to hit the south wall was going, in metres a second, held until the next."),
            ("west wall hit", "1 for a millisecond whenever something hits the west wall."),
            ("west wall hit speed", "How fast the last thing to hit the west wall was going, in metres a second, held until the next."),
        ],
        settings: &[
            ("floor", "What the floor is made of, which says how things bounce on it, how it thuds, and how much of the sound it takes. Open is no floor at all: what falls, falls forever. A new kit is a studio: an oak floor under walls and a ceiling of acoustic panels, which take nearly all the sound that meets them; foam takes the highs and lets the low mids ring a while."),
            ("floor tuned", "On, the floor's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("ceiling", "What the ceiling is made of, or open for none, so that what is thrown high enough flies out."),
            ("ceiling tuned", "On, the ceiling's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("north wall", "What the wall in front of a listener facing north is made of, or open. Through a closed wall, what is outside is heard muffled, a heavy wall letting only the bass through."),
            ("north wall tuned", "On, the north wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("east wall", "What the wall to the right is made of, or open."),
            ("east wall tuned", "On, the east wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("south wall", "What the wall behind is made of, or open."),
            ("south wall tuned", "On, the south wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("west wall", "What the wall to the left is made of, or open."),
            ("west wall tuned", "On, the west wall's lowest mode is at A 440, its pitch moving it from there; off, it rings as a plate of its material and the room's size does."),
            ("microphones", "How the pair of microphones is set. Spaced is two microphones apart, wide and airy. Coincident is two directional microphones at one point, angled apart, which keeps its sound in mono. ORTF is between the two, the way many stereo recordings are made."),
            ("postprocessing", "What is done to what the microphones hear, as a recording engineer does to a hard hit. None is the sound as the room gives it, every peak as it is. Peaks limited holds the loudest of it to -1 dB of full scale, looking a millisecond ahead so that nothing gets past, which makes the kit a millisecond late: a click shorter than that adds next to nothing to how loud it is heard, so taking its peak down is hardly heard, and the hardest blows sound extreme without being loud. Set the level so that ordinary hits sit well under it. Highs softened also takes the highs down from 16 kHz, as a microphone does, which takes the edge off the clicks of hard blows on steel and glass. A new kit limits and softens; a patch saved before there was a choice does neither."),
            ("most objects", "How many things can be in the room at once, the surfaces among them. A thrown object, a striker, and every broken piece each take one, and when the room is full the quietest goes."),
            ("object #", "What the object is to the room. Off is nothing. Placed stands it in the room once. Loose puts it there once too, but free: it hangs where it is put, as on a shelf no one can see, until something strikes it, and then flies, bounces, and rolls away, and comes home as its returns setting says. One for each key gives every key its own, each where the spacing puts it, struck by the launchers that strike it. Launched only is never in the room until a launcher throws it, or strikes with it. Inside an object is so many of it, its count, inside another object, a shell or a ball: beads in an egg shaker, scattered within, falling, rattling, and settling as it is moved. Inside a placed object they are there from the start; inside one launched only, they are made with it each time it is thrown or struck with, a rattle thrown about the room, and go with it. Too big for so many to fit, they are made smaller until they do, and the controller says how big."),
            ("object # shape", "What shape it is. Ball is solid, or hollow by its solidity. Shell is hollow and closed, a hollow ball of a thin wall its thickness, which rings high, by its whole skin: an egg shaker, a ping-pong ball. Tube is open, twice as long as it is across, and rings low as a ring does, by its wall bending into an oval: a can, a jar, a casing, a shotgun shell's hull; its end can be solid. Bowl is half a shell, open at its rim: a bowl, a bell, a lid, or a coconut's half, which faces a way, rocks and tips on what it lands on, and has air in it that rings. Bar is free at both ends, as a marimba's. Tine is held at one end, as a kalimba's or an electric piano's. Rod is a round bar. Plate is flat, clangorous like a gong. Box is a piece of furniture whose panels ring. Formula puts the modes where you say."),
            ("object # material", "What it is made of, which sets its pitch for its size, how long it rings, how it bounces, how hard it strikes, and how it fails."),
            ("object # modes", "How many modes it rings by, from the lowest up. More is richer and costs a little more."),
            ("object # tuned", "On, its lowest mode is at the key that strikes it, or at A 440 for a placed one, and its size follows, though a thrown one is held to 40 kg and to half the room's least measure. Off, its size sets its pitch."),
            ("object # loudness", "As it is, it is as loud as it would be: a big bell louder than a small one, a heavy ball than a light one, a low key than a high one. Even, it is as loud whatever its size, material, and pitch, every key alike to within a few dB: a blow at 3 metres a second, by its own weight where it is thrown and by a 3 cm rubber ball where it is struck, peaks at -12 dB at a metre before its level and the kit's. It still rings as it would, and a harder blow is still louder. What it lands on is not made even: a heavy ball still rings the floor."),
            ("object # in", "For an object inside an object, which object it is in: that object's placed body holds them, and moving it, by its x, y, and z, shakes them about."),
            ("object # returns", "For a loose object, where it goes once struck away. Once at rest: home once it has come to rest. At the next note: home as the next note is played, so each note finds it where it was put. Stays: where it ends up, until it leaves the room, which sends it home."),
            ("object # preset", "Sets what the object is at once: its shape, material, modes, and tuning, and its size, thickness, solidity, roundness, end, and density, as the thing named is; and for what fills another object, its beads and grains. Bars and a tine tuned to the keys; a singing bowl, a coconut's half, a tin can, a glass jar, an egg shaker, a wooden block; a ball bearing, a marble, ping-pong and tennis balls, mallet heads of felt and rubber; the empty casing of a 9 mm round and of a twelve-gauge shotgun shell; and shaker beads, rice, dried seeds, steel shot, and sand. Anything it sets may be changed after; none leaves the object as it is."),
            ("object # presence", "Whether it is heard, and what it meets. Heard is as anything is. Silent meets everything and gives out nothing: a wall, a shelf, or a striker no one hears, its hits still told at its outputs. Invisible gives out nothing and meets only what is inside it: a cupped hand holding beads near the microphones, or a box keeping a rattle from rolling away."),
            ("object # when shattered", "Shattered whole, what becomes of what is inside it. Lets go: it is gone, and what was inside falls free about the room until it is repaired. Holds on: it goes on holding it, a shell no one can hear, its beads still rattling in it as it is moved."),
            ("object # breaks", "How it gives way past its strength. As its material is steel and brass denting, glass shattering, wood cracking, rubber never. Dents put its modes out of tune for good; cracks make it deader and now and then shed a piece; shatters breaks pieces off it, and past twice its strength breaks it all into pieces. Repair mends any of them."),
            ("object # sound", "What the object sounds by. Its modes is its own ringing. The input from where it is gives out its audio input in place of its ringing, from wherever it is, so a thrown object carries the sound past you, Doppler, echoes and all. The input by its hits gives out its audio input only as loud as its own ringing would be, so each blow opens the sound and it dies as the ringing would. The input through its modes shakes its modes with its audio input where it is struck, and they are heard, as a resonator sounds what is played through it."),
            ("object # ratio formula", "For the formula shape, where each mode is, as a multiple of the lowest, a formula of n, the mode's number from 1."),
            ("object # level formula", "How loud each mode is heard, a formula of n, the mode's number from 1: 1 / n makes the upper modes quieter."),
            ("launcher #", "What the launcher does with each note between its keys. Off is nothing. Strike sends a striker at an object. Throw throws an object into the room."),
            ("launcher # lowest key", "The lowest key the launcher answers to."),
            ("launcher # highest key", "The highest key the launcher answers to."),
            ("launcher # object", "Which object it strikes, or throws. A placed object is struck where it stands, one for each key at its key's place; a launched-only object is made at the launcher's place, at rest, and struck away, as a hammer hits a ball, flying from the side the striker comes from. Aimed at an object that is off, it does nothing, and the player is told so; it is left aimed there."),
            ("launcher # striker", "What strikes. Ball is a ball of the striker material. Stick is a stick of it, struck by its tip, which rings at a pitch of its own as a wooden stick does. An object strikes with that object, as its own settings make it."),
            ("launcher # striker material", "What a ball or a stick is made of: felt and rubber are soft and round, wood knocks, steel and glass click and ring."),
            ("launcher # throw starts", "Where a thrown object begins. At its place is the launcher's x, y, and z, from which it flies to whatever it meets. Short of what it hits puts it the distance short of the first surface or placed object it would meet going straight that way, so that at a distance of 0 it hits at once, already moving: a ball bounced off the floor the moment its key goes down."),
            ("launcher # hand", "What the hand does once the striker meets the object. Lifts takes it away. Presses holds it on until the key is let go, damping the object, as a dead stroke does. Lets fall lets it go, to bounce on the object and roll off. Holds takes hold of the object itself, with no striker, and moves it as its motion says while the key is held: an egg shaker shaken. Rubs presses a stick of the striker material on the object and draws it along while the key is held, round a bowl's or a shell's rim, or in place on anything else, at the speed the velocity gives: its friction, sticking and slipping, sets the object singing at its own pitch, coming up over a second or two, as a singing bowl does, best slow and pressed firmly; too fast or too light, it never comes up. Damps rests a hand on the object while the key is held, making no sound, and its ringing dies twenty times as fast: a hand on a cymbal, a palm on a bar. Rolls strikes again and again while the key is held, at the hand rate, its strokes by turns a little either side of the strike point and a little apart in time and force, as two sticks do: a tremolo, a roll. The striker material is then the hand's, which what it holds knocks against where the grip has play."),
            ("launcher # striker sound", "Whether the striker, a ball or a stick, is heard: silent, only what it strikes is, as with a mallet whose own knock you do not want."),
            ("launcher # motion", "How a holding hand moves what it holds, along the launcher's direction and elevation. There and back: a stroke out as the key goes down, at the speed the velocity gives between the slowest and the fastest, and back as it comes up, so a shaker is played stroke by stroke. On and on: back and forth at the hand rate for as long as the key is held, the stroke the velocity's share of its whole; let go, it finishes the way it was going and comes home."),
        ],
    },
    About {
        name: "kits/instrument",
        text: "A physically modelled acoustic instrument in one module: an exciter, such as a hammer, a pluck, a bow, a reed, or a jet of air, acting on a part for each note, such as strings, a bar, a tine, a drum skin, a plate, or a bore, all heard through a shared soundboard. It starts as a piano, a marimba, a clarinet, a flute, a pan flute, or a bowed string, and any exciter will act on any part, which is how instruments that could not exist are made. Most numbers come in pairs, one for the bass end of the keyboard and one for the treble, with the keys between following the line between them, so the bass can have heavy, dull strings that ring for seconds and the treble light, bright ones that stop. A chord costs little more than a single note. Use it for pianos, harpsichords, harps, dulcimers, mallets, winds, and bowed strings.",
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
        name: "mixing/surge xt/combinator",
        text: "Surge XT's ring modulator between two of a scene's oscillators, with all of Surge's combinator modes. Ring modulation multiplies the two sounds, giving their sum and difference frequencies, the clangorous, bell-like sound of a ring modulator. The other modes combine them with minimums, maximums, sums, and differences instead: continuous XOR is like an exclusive or of their signs, and the gradient modes are Surge's scale-invariant linear modulations, harsher and buzzier mixtures that keep each sound's loudness. It works at twice the sample rate, so the products do not fold back. Use it to recreate a Surge patch's Ring Modulation 1x2 or 2x3, or for metallic and digital tones of your own.",
        inputs: &[
            ("audio 1", "The first sound: Surge's oscillator 1 for ring 1x2, or 2 for ring 2x3."),
            ("audio 2", "The second sound: Surge's oscillator 2 for ring 1x2, or 3 for ring 2x3. Apart from ring modulation, the modes treat the two differently."),
            ("level", "How loud the result is, as a multiplier, 0 to 1: Surge's ring modulation volume cubed, so 1 is 0 dB."),
        ],
        outputs: &[("audio", "The two sounds combined.")],
        settings: &[(
            "mode",
            "How the two are combined, Surge's combinator modes in its order: ring modulation, continuous XOR, the six modes of 4 gradients (modes 3 and 4 are Surge's older ones, kept for old patches, and 5 and 6 their corrections), and the five of 9 gradients.",
        )],
    },
    About {
        name: "oscillators/surge xt/noise",
        text: "Surge XT's scene noise, the noise source in a scene's mixer, with both its generators. The colour runs from red, dark and rumbling, through white to violet, thin and hissing. The legacy generator is Surge's from before version 1.4, a rough filtered noise; the tilt generator, Surge's newer one, tilts white noise smoothly by up to 6 dB an octave either way. It plays a fresh noise for each voice, and the same noise each time a patch is rendered. Use it to recreate a Surge patch, or for breath, wind, and the noisy part of a percussive sound.",
        inputs: &[
            ("colour", "The noise's colour, -1 to 1: red at -1, white at 0, violet at 1, as Surge's Noise Color."),
            ("level", "How loud the noise is, as a multiplier, 0 to 1: Surge's noise volume cubed, so 1 is 0 dB."),
        ],
        outputs: &[("audio", "The noise.")],
        settings: &[
            ("generator", "Legacy, Surge's noise from before version 1.4, or tilt, its newer one, whose colour is a smooth slope. Legacy to begin with, as Surge's default is."),
            ("stereo", "On, each side is a noise of its own, as Surge's stereo noise in its Wide filter configuration; off, both sides are the same. In stereo the tilt noise fades in over the first hundredth of a second, as Surge's does. Off to begin with."),
        ],
    },
    About {
        name: "filters/surge xt/low cut",
        text: "Surge XT's scene high pass, the low cut on a scene's output after its voices are summed: one to four gentle high passes, one after another, which take away rumble and mud below the frequency. Use it to recreate a Surge patch's Highpass, or as a simple low cut of 12 to 48 dB an octave.",
        inputs: &[
            ("audio", "The sound to be cut."),
            ("frequency", "Where the cut begins, in hertz, from 6.88 to 1046.5 as Surge's Highpass. Each high pass is 8 dB down there."),
        ],
        outputs: &[("audio", "The sound without its lows.")],
        settings: &[("slope", "How steeply the lows fall away: 12, 24, 36, or 48 dB an octave, one high pass more for each step, as Surge's slope menu.")],
    },
    About {
        name: "distortion/surge xt/hard clip",
        text: "Surge XT's hard clip, at the end of a scene and of the whole synth: every sample is held within a limit, and nothing else is done to the sound. At +18 dBFS it only catches what has gone far too loud; at 0 dBFS it clips anything above full level flat. Use it to recreate a Surge patch's clipping, or as a plain safety clip.",
        inputs: &[("audio", "The sound to be held within the limit.")],
        outputs: &[("audio", "The sound, clipped.")],
        settings: &[("level", "Where it clips: +18 dBFS, a level of 8, as Surge's scenes and master do by default, or 0 dBFS, a level of 1.")],
    },
];
