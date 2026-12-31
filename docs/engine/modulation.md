# Modulation

How an input hears what is connected to it, why every input is in its own units, and how a modulator is mapped onto an input. The modulation module itself is engine/src/modules/core/modulation.rs; the arithmetic of taking connections up in the scheduler is docs/engine/planning.md, section 5.

## 1. Natural units, adding and multiplying

Every input is in its natural units: a cutoff in hertz, a time in seconds, a gain, a pan, a phase, or a mix as they are; pitch in semitones; loudness and drive in dB. Whether a connection adds or multiplies is the connection's, set by the player (`Combines`); a new connection starts as the input usually has it (`Input::usually`). Adding is then absolute and multiplying relative: an envelope adding to a cutoff adds a flat 5000 Hz at its maximum, and an LFO multiplying it from 1 to 2 moves it up an octave from wherever it stands. A cutoff therefore needs no space of octaves, multiplying being the relative move.

An input hears:

    heard = map(rest + s1 + s2 + ...) * t1 * t2 * ...

where each s is what a connection that adds brings and each t what one that multiplies brings. The adding is done in the order the connections were made, then the map, then the multiplying in the order made. A connection has no amount of its own: how far a modulator moves an input is set by a modulation between them (section 3).

## 2. Maps

For most inputs the units are what the module uses and the map does nothing (`Map::Nothing`). Two inputs have a map:

* **Pitch** (`Map::Pitch { tracking }`): the sum is in semitones, and the module is given hertz.

      from  = 440 * 2 ^ (tracking * log2(note_frequency / 440))     (the note itself at 1, 440 Hz at 0)
      hertz = from * exp2(sum / 12)

  So a connection that adds bends by semitones, which is exponential frequency modulation; one that multiplies scales the frequency in hertz, which is linear frequency modulation, and goes through zero if the signal does, the oscillator then running backwards. Both come from one input. exp2 is the engine's own (dsp/src/pitch.rs): the whole number nearest x goes straight into the exponent, and the rest, f in [-0.5, 0.5), is e^(f ln 2) by its Taylor series to the 8th power, within 3e-10 of libm's, a whole x exact, the same on every machine and several times cheaper, which counts where a pitch is modulated and the exponential is taken every sample. `exp2_many` does N at once without branches, to the bit what exp2 gives.

* **dB** (`Map::Decibels`): the sum is in dB, and the module is given the gain they are.

      gain = 10 ^ (clamp(dB, -200, 200) / 20)      by exp2; 0 dB is exactly 1

  What adds adds dB, evenly; what multiplies scales the gain, through nothing to silence, which no number of dB is. The clamp keeps a modulator pushed far past its range from making an infinite gain.

dB cannot say silence, which is where an amplitude envelope must reach, so the gain has two inputs: an amplitude, a plain multiplier resting at 1, where an envelope goes and what is connected multiplies; and a dB, where a player says how loud and an LFO adds. The sound is multiplied by both. The drives of the ladder filter and the distortion are in dB likewise.

A pitch input with nothing adding and a rest that is still is mapped once a span per voice, not every sample.

## 3. The modulation

A modulation has a minimum, a maximum, and a modulator. It gives out:

    along = (signal - lowest) / (highest - lowest)      (0 where highest == lowest)
    out   = minimum + (maximum - minimum) * along

The ends are the modulator's, not 0 and 1. Every output declares its lowest and highest (an oscillator -1 to 1, an envelope 0 to 1), and the minimum is heard at the lowest and the maximum at the highest. If the minimum were heard at 0, an oscillator would reach it halfway through its swing and go below it for the other half. With the ends declared, a vibrato is a sine into a pitch with a minimum of -0.5 and a maximum of 0.5, and nothing anywhere needs a polarity. Beyond the ends the line carries on, which matters for sound, having no hard limit.

The modulator's lowest and highest are taken when the modulation is made, from the output's range as the patch stands (`ModuleSpec::output_range` with where the modulator's inputs rest), and kept as the modulation's settings. A map's range is its entries' outs as they rest, so a modulation from a map whose entries were typed maps the right ends. When an edit moves an output's range afterwards, a setting replaced or a rest set (`Document::ranges_moved`), every modulation from it takes the new ends: a macro's keep their line, the minimum and maximum becoming what the line reaches at the new ends, so each value of the macro is heard as before (`ModuleSpec::modulations_follow_range`); any other's keep their minimum and maximum, the input's own numbers the player set, so a function whose range setting is changed or a map whose entries are typed again is heard through the modulation as its output now stands. A formula typed again does the same (Viv, 31 December 2026), so a formula is a curve between the minimum and maximum whatever numbers it gives: `x ^ 2` and `1 - x` change the shape, and `x / 2`, still a straight line over its own ends, is heard as `x` was; how far it moves the input is the minimum's and maximum's to say. From 16 October 2026 until then its modulations kept their ends, so that `x / 2` halved them, which made a formula of any other reach go short of the minimum and maximum or past them. A formula that is one number gives the minimum. A DSP code module's code changed is the exception (`ModuleSpec::keeps_modulation_ends`), what it declares not depending on its code.

A formula inserted between a modulator and its modulations, or before the modulator's output, gives them its ends likewise, and is made over -1 to 1 where the modulator goes below 0 (`ModuleSpec::shapes`, `ModuleSpec::hearing`); deleted, they take the modulator's again. A lookup table does as a formula does, a new one's entries at -1 and 1 in place of 0 and 1. Any other module put there, a gain say, leaves the ends as they are: it declares a sound's -1 to 1 whatever goes through it, and an envelope through it still runs 0 to 1.

The minimum and maximum are inputs like any other, so the depth of a modulation can itself be modulated. Whether the input adds or multiplies what the modulation gives stays on the connection out of it, as the module gives out a number and cannot say how it is heard.

The shape of a modulation is the modulator's: the modulation draws a straight line and nothing else. A curve is made by the modulator (an envelope's curves, an MSEG, a function module between).

## 4. Where a new modulation starts

A modulation made for a new connection starts at the input's depth (`Input::depth`), in the input's units, audible and modest:

* a plain parameter that adds: -0.1 to 0.1; one that multiplies: 1 to 2;
* a pitch: -1 to 1 semitones; a frequency: -1 to 1 Hz;
* a dB: 0 to 6 dB, the dB of the 1 to 2 of a multiplier; the gain's dB: -6 to 6;
* a gate or anything straight: never a modulation;
* a kind may say otherwise: a cutoff reaches 1000 Hz above, an envelope's time 0.1 seconds, its sustain a quarter.

A nudge of the rest is the input's own step where it has one, otherwise half the depth's span where it adds and a tenth where it multiplies.

## 5. Two ways to modulate

Two ways carry most patches without a second look at what a modulator is doing (docs/principles.md, section 2):

* the input rests at 0, or its least useful value, and every modulation adds;
* the input rests at its top, a cutoff at 20 kHz, and the modulator multiplies from 0 to 1, which suits an MSEG especially, its curve then being the input's shape.

Both on one input are for fringe cases. A cutoff multiplied by 0 to 1 in a straight line hangs at the top and dives at the end, as octaves are heard evenly and hertz are not. For an even sweep, put a function between the modulator and the cutoff and modulate from it by its declared ends:

    f(x) = 2 ^ (10 * (x - 1))      ten octaves below the rest at x = 0, the rest itself at x = 1

Measured by tap: an envelope falling in a straight line from 1 to 0.5 through this function takes a 20 kHz cutoff down an even five octaves, to 625 Hz.

## 6. Two channels

A parameter has one channel unless it pays to have two: pitch, phase, cutoff, pan, and a frequency have two, and so does a modulation's output, so a modulator in stereo reaches them in stereo. A one-channel signal is heard alike on both. A modulation whose two input channels are alike to the bit computes the left and copies it. A modulation may reach one side of an input alone (docs/engine/graph.md, section 3.1), so the left and right of a cutoff can be moved by modulators of their own; its rest is still one number.

## 7. Against Vital and Surge XT

Both only add: a connection has a depth, and none multiplies. Both add in a space belonging to the parameter, not in the units the module uses: Surge keeps a frequency in semitones from A 440 and adds depth times source once every 32 samples (`SurgeVoice::applyModulationToLocalcopy`); Vital keeps each parameter in a space named by its scale (linear, quadratic, cubic, quartic, square root, exponential), adds there, and maps afterwards (`SynthModule::createPolyModControl`). In both, a depth is a fraction of the parameter's range. Every Vital source gives 0 to 1, and each connection applies a drawn curve, a bipolar switch, a power curve, the amount, and a stereo switch (`ModulationConnectionProcessor`). CalmSynth puts the curve in the modulator, the bipolar switch in the declared ends, and the depth in a module that may itself be modulated, and every signal runs at audio rate.

## 8. Tests

* testing/tests/signals.rs: a parameter at rest; an envelope multiplying a gain; the same connection told to add; a modulation running from its minimum to its maximum; one from nothing to nothing changing nothing; a modulation modulated; adding before multiplying whichever was connected first; sound multiplying sound; both crossings between one channel and two; twelve semitones added to a pitch are an octave, a pitch multiplied by 2 is an octave and by -1 runs backwards; each channel of an oscillator following its own pitch.
* dsp/src/pitch.rs: exp2 within 3e-10 of libm's over -27 to 27, exact at whole numbers, infinite and nothing beyond the exponents; exp2_many to the bit. dsp/src/decibels.rs: 0 dB exactly 1, within 2e-7 of libm's power, held and finite beyond 200 dB.
* testing/tests/modulators.rs: a map's range as it rests, taken by a modulation made from it.
* Deliberate breakages caught: the map taken after what multiplies, a pitch at rest heard with the first voice's note, a modulation ignoring its modulator's lowest, audio reaching a parameter as the sum of its channels, connections taken up in the order made whether they add or multiply, a parameter resting at nothing, a control signal reaching only the left of an audio input.

## 9. Open

* The range every input can reach could be worked out by interval arithmetic along the connections and said by the controller ("cutoff 800 Hz, the envelope adds up to 5000: from 800 to 5800 Hz"): sums of intervals for what adds, the bounds of products for what multiplies, the pitch map taken at its ends. Exact but for cycles, where it is a bound. Not built.
* A modulation costs a module and a buffer where a connection alone would do; fusing it into the input it feeds is not done (docs/engine/performance.md, section 11).
