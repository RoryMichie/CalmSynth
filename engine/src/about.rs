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

const FILTERED: &str = "The sound to be filtered.";
const FILTERED_OUT: &str = "The filtered sound.";
const CUTOFF: &str = "The cutoff frequency, in hertz. A connection that adds moves it by so many hertz, so an envelope can open it by a fixed amount. A connection that multiplies scales it, which moves it by a musical interval wherever it starts.";
const FILTER_TRACKING: &str = "How far the cutoff follows the note, from 0 to 1. The cutoff you set is where it sits for the A at 440 Hz. At 1 it doubles for every octave played higher, so the filter keeps the same tone across the whole keyboard. At 0 it stays where it is.";
const RESONANCE: &str = "How strongly the filter rings at its cutoff, from 0 to 1. Low values are smooth, and high values sing and whistle, ringing on long after the sound that set them off.";
const MIX: &str = "How much of the effect is heard, from 0 for only the dry sound to 1 for only the effect.";
const PROCESSED: &str = "The sound to be processed.";
const PROCESSED_OUT: &str = "The processed sound.";
const LOWEST_NOTE: &str = "The lowest frequency it can play, in hertz. It sets how much memory is set aside, and changing it rebuilds the module, which cuts off anything ringing.";

static ABOUT: &[About] = &[
    About {
        name: "filter",
        text: "A state-variable filter with two poles, in Andrew Simper's form. It has five responses: low pass, band pass, high pass, notch, and peak. It works out its coefficients afresh at every sample, so its cutoff and Q can be swept at audio rate without zipper noise or blowing up. It sounds clean and precise, and it never adds saturation of its own. You can use it for classic subtractive sweeps, for thinning or darkening a sound, or, with a high Q, for a resonant, vocal edge.",
        inputs: &[
            ("audio", FILTERED),
            ("cutoff", CUTOFF),
            ("Q", "How sharply the filter resonates at its cutoff, from 0.1 to 25. At 0.707, the default, a low pass is as flat as it can be without a bump. Higher values add a resonant peak, which grows narrower and louder as Q rises."),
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
            ("Q", "How strongly the filter resonates at its cutoff, from 0.25 to 100. At 0.707 it has no bump. Higher values bring a resonant peak, though the filter stops just short of ringing on its own."),
            ("drive", "How hard the sound is pushed into the filter's saturation. At 1 quiet sounds pass cleanly. Higher values saturate loud sounds more, while quiet sounds stay as loud as they were."),
        ],
        outputs: &[("audio", FILTERED_OUT)],
        settings: &[
            ("response", "Which frequencies pass. The 24 dB low pass is the classic ladder sound, steep and heavy. The 12 dB low pass is gentler and brighter. Band pass keeps a band around the cutoff, and high pass keeps what is above it."),
            ("key tracking", FILTER_TRACKING),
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
        text: "A comb filter: the sound fed back through a delay one period of the note long. It rings at the note's pitch and every one of its harmonics, with a metallic, resonant tone. Turned negative, it rings at only the odd harmonics, an octave lower, which sounds hollow like a clarinet. You can use it to tune noise into pitched tones, make metallic and flanged textures, or add a resonant body to a sound.",
        inputs: &[
            ("audio", PROCESSED),
            ("pitch", "The pitch it rings at, in semitones counted from the note being played."),
            ("decay", "How long it rings, in seconds, until it has faded by 60 dB. Longer decays ring more sharply at the pitch."),
            ("mix", MIX),
        ],
        outputs: &[("audio", PROCESSED_OUT)],
        settings: &[
            ("negative", "When on, the feedback is turned upside down each time round. It then rings at only the odd harmonics, an octave lower, and sounds hollow."),
            ("lowest", LOWEST_NOTE),
        ],
    },
    About {
        name: "string",
        text: "A plucked string, after the Karplus-Strong algorithm. It rings at the note's pitch when sound is put into it: a short burst of noise plucks it, and a steady sound bows it. It stays in tune at any brightness, and it dies away just as a real string does, the higher harmonics first. You can use it for plucked guitars and harps, bowed and ringing textures, or as a resonator that gives any sound a pitched body.",
        inputs: &[
            ("audio", "The sound that excites the string. A short burst of noise, shaped by a quick envelope, makes a clean pluck."),
            ("pitch", "The pitch the string plays, in semitones counted from the note being played."),
            ("decay", "How long the string rings, in seconds, until its fundamental has faded by 60 dB."),
            ("brightness", "How bright the string sounds, measured in harmonics. It is how far above the fundamental the string lets sound through. Low values sound soft and nylon, and high values bright and steely."),
        ],
        outputs: &[("audio", "The sound of the string.")],
        settings: &[("lowest", LOWEST_NOTE)],
    },
    About {
        name: "band splitter",
        text: "A band splitter, which divides a sound into 2 to 8 bands by frequency, each with an output of its own. Its bands can add up exactly to the original sound, or can be Linkwitz-Riley crossovers, which are steeper. You can use it to treat the lows, mids, and highs of a sound differently, such as distorting only the mids or widening only the highs, and then add the bands back together.",
        inputs: &[
            ("audio", "The sound to be split."),
            ("band # up to", "The frequency where this band ends and the next begins, in hertz."),
        ],
        outputs: &[("band #", "One band of the sound, counted from the lowest. The last band reaches to the top of hearing.")],
        settings: &[
            ("bands", "How many bands the sound is split into, from 2 to 8. It cannot be lowered while a band that would be lost is still connected."),
            ("sum", "How the bands are split. Exact bands slope gently, 6 dB an octave, and add back up to precisely the original sound. Linkwitz-Riley bands slope steeply, 24 dB an octave, and add up to the original's level with its phase turned a little."),
        ],
    },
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
