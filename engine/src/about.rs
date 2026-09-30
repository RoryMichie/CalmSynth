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
pub fn part(name: &str, which: Part, part: &str) -> Option<&'static str> {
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

const PITCH: &str = "The pitch, in semitones counted from the note being played, so that 12 sounds an octave above it. A connection that adds bends the pitch, which is how vibrato and exponential FM are made.";
const PHASE: &str = "Moves the wave along its cycle, in cycles, so that 0.5 is half a cycle. Connecting another oscillator here is phase modulation, the technique behind nearly everything sold as FM.";
const FREQUENCY: &str = "The frequency in hertz, which is played when key tracking is 0. This is how the oscillator runs as an LFO. Below 0 the wave runs backwards.";
const KEY_TRACKING: &str = "How far the pitch follows the keyboard, from 0 to 1. At 1 each key plays its own note. At 0 the keyboard is ignored, and the frequency is played instead of the pitch. Between the two, an octave on the keyboard moves the pitch by less than an octave.";
const RETRIGGER: &str = "When the wave goes back to the start of its cycle. Every note restarts it with each note, so that every note begins the same way. First note restarts it only for a note played after silence. Free running never restarts it, so each note begins wherever the wave happens to be.";

static ABOUT: &[About] = &[
    About {
        name: "VA oscillator",
        text: "A virtual analogue oscillator with four shapes: sine, triangle, saw, and square. It uses polyBLEP to smooth the corners of the saw and square, so that high notes do not alias. It sounds bright and exact, like a clean analogue synthesizer that never drifts out of tune. You can use it for basses, leads, and pads, or turn its key tracking off and use it as an LFO.",
        inputs: &[("pitch", PITCH), ("phase", PHASE), ("frequency", FREQUENCY)],
        outputs: &[("audio", "The oscillator's sound, from -1 to 1, in stereo.")],
        settings: &[
            ("shape", "Which wave it plays. The sine is pure, with no harmonics at all. The triangle is soft and flute-like. The saw is bright and buzzing, with every harmonic. The square is hollow, with only the odd harmonics."),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
        ],
    },
    About {
        name: "wavetable oscillator",
        text: "A wavetable oscillator, modelled on Vital's. It plays a table of single-cycle waves and can move smoothly from one wave to the next. It rebuilds each wave from its harmonics as it plays, and leaves out any harmonic that would alias. It can play up to 16 detuned copies in unison, and it has phase warps and spectral warps that reshape the wave. It loads tables from Serum and Surge files. You can use it for supersaws, evolving pads, growling basses, and almost anything else that needs a moving timbre.",
        inputs: &[
            ("pitch", PITCH),
            ("phase", PHASE),
            ("frame", "Which wave of the table plays, from 0 for the first to 1 for the last. Between two waves it plays a mixture of both. Sweeping the frame with an envelope or an LFO gives the classic wavetable sound."),
            ("detune", "How far the outermost unison copies are from the note, in semitones, with the other copies between them. A fifth of a semitone is a gentle chorus, and a whole semitone is a thick supersaw. It does nothing with only one copy."),
            ("blend", "The balance between the middle of the unison and its outer copies, from 0 to 1. At 0 only the middle pair is heard, and at 1 only the outer copies. The loudness stays the same throughout."),
            ("spread", "How wide the unison is in stereo, from 0 to 1. At 0 both channels are the same, and at 1 each copy is placed fully on its own side."),
            ("warp", "How strongly the phase warp bends the wave, from 0 for not at all to 1 for fully. Which warp it is, is chosen in the warp setting."),
            ("warp phase", "Moves where in the cycle the phase warp is centred, in cycles. Sweeping it slowly makes a warped wave shift and turn."),
            ("spectral warp", "How strongly the spectral warp reshapes the harmonics, from 0 for not at all to 1 for fully. Which warp it is, is chosen in the spectral warp setting."),
            ("frequency", FREQUENCY),
        ],
        outputs: &[("audio", "The oscillator's sound, from -1 to 1, in stereo.")],
        settings: &[
            ("table", "The table of waves being played. Press Enter to load another from a Serum or Surge file. The table is saved inside the patch, so the patch can be shared without the file."),
            ("key tracking", KEY_TRACKING),
            ("retrigger", RETRIGGER),
            ("unison", "How many copies of the wave play at once, from 1 to 16. More copies sound thicker, and each one costs a little more processing."),
            ("detune curve", "How the copies between the outermost ones are spaced. At 0 they are spaced evenly. Higher values gather them towards the middle, which keeps the centre of the note clear while the outer copies shimmer. Vital uses 1.5."),
            ("random phase", "How much each copy's starting point in its cycle is scattered at random, from 0 to 1. At 0 every copy starts together, which gives a hard, identical attack on every note. At 1 they start anywhere, which sounds more like an ensemble. It only matters when the wave restarts with a note."),
            ("warp", "Which phase warp reshapes the wave. Sync imitates hard sync, replaying the start of the wave faster. Formant squeezes each cycle into its start, which adds a vocal peak. Quantize turns the wave into steps. Bend pushes the wave towards one end of its cycle, and squeeze pinches it towards the middle. Pulse width squeezes the wave into a pulse and leaves silence after it."),
            ("spectral warp", "Which spectral warp reshapes the harmonics. Vocode keeps the wave's formants fixed in hertz as the pitch moves. Formant scale moves those formants up or down. Harmonic stretch spreads the harmonics apart while keeping them in tune with one another, and inharmonic stretch spreads them into bell-like tones. Smear blurs the harmonics into one another. Random amplitudes gives each harmonic a level of its own. Low pass and high pass remove the harmonics above or below a point. Phase disperse turns the harmonics' phases, which changes the shape of the wave but hardly its tone, though a distortion after it will notice. Skew reads the higher harmonics from further along the table."),
            ("quality", "How closely the number of harmonics follows the pitch. Exact follows it perfectly. The coarser steps rebuild the wave less often while the pitch moves, which saves processing. Eighth-octave steps, the default, lose at worst the harmonics above about 22 kHz, which nobody can hear."),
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
];
