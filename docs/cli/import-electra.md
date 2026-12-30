# Importing Tone2 Electra X presets

`calmsynth import <preset.fxp> -o <file>` knows an Electra X preset by its FXP plugin id, `T2DI`, as it knows Serum's (docs/cli/import.md) and Surge's (import-surge.md). The patch is made on CalmSynth's ports of Electra's modules, the Electra X category (docs/electra.md), and each part of the mapping was checked against Electra hosted (section 4). Code: electra/src/lib.rs reads the preset; electra/src/import.rs gives the steps; cli/src/app.rs, `import_electra_quietly`, carries them out and writes the batch beside the patch, the report its description.

Electra's wavetables and samples are not part of CalmSynth. The import reads them from the player's Electra folder: the one holding ElectraX_data above the preset, or beside the plugin named by the `ELECTRA_X` environment variable. A table it cannot find is said, and the oscillator is left a saw.

## 1. What is read

The preset's name, its 1224 parameters (docs/electra.md, sections 1 and 2), and each oscillator's sample or drawn wave. Layers that are off are left out.

## 2. What is made

On the saw patch, its saw taken away:

1. Each layer that is on: its three oscillators (wavetable, hypersaw, analog, noise, sample, and custom wave, with sync, FM, and ring modulation), its two filters in parallel or in series with their pans and volumes, the distortion after each, the volume envelope into the layer's amp, the filter and aux envelopes, three LFOs, the step LFO, and the matrix's slots as modulations, mod-of-mod among them. The layer's insert effect follows its amp.
2. The play mode, glide, bend, key and velocity ranges, as the patch's note.
3. The arpeggiator, as CalmSynth's own, with Electra's mode, octaves, speed, steps, swing, and chord. Electra arpeggiates each layer by its own settings and plays the others from the keys. The layers played the first arpeggiated layer's way are the patch's voices; each other way of playing gets a flow with its own voices, note, and arpeggiator (docs/engine/voices.md, section 2.1). All go to a global mix, "Layers".
4. The master effect after the layers, then Electra's master volume as a global gain, then the EQ and the sound mode.

## 3. Stood in for, and not made

Said in the report wherever a preset uses one:

* Electra's second FractalF (type 39) is stood in for by EQ Peak, the nearest measured. Blank slots in Electra's list are a bypass, as in Electra.
* The filters' analog control (FilAnalo) changes Electra's other types' harmonics by 1 to 3 dB, more as the sound is louder; only Phys Str and Phys Flu hear it here.
* LFO wave 11, band-limited random, by smooth random.
* Filter types 37 (a fourth FractalL) and 42 (Vocal AM) are not made yet, and the sound passes them unfiltered. Five presets use one.
* Effect 16, shown in Electra as a dash, passes the sound untouched, so it is left out. Every other effect is made.
* Matrix slots whose destination nothing in the layer has, and slots moved by a slot that is not made, are left out.

## 4. Measured

Every module was measured against Electra X, hosted with its editor open in a window never shown (docs/electra.md, section 3), and each part of the mapping was checked by rendering single settings in both. Across the 1439 factory presets, every one imports. Of 40 presets picked at random, held a second at middle C, 34 come within 3 dB of Electra, with a median of 0.9 dB louder.

Electra's resonant filters ring on as a sine at the cutoff from a resonance of about 0.65, as loud whatever goes in; the import's filters do the same (dsp/src/electra/filter_rings.rs).

Phys Str is a string: a delay line a period long, read between samples, through a one-pole low pass whose pole falls as the resonance rises, fed back at 0.999 less the analog control's square (dsp/src/electra/string.rs). Its pitch is 164.064 Hz at a cutoff of 0.5 and 8.573 octaves across the cutoff, with a table of small corrections by cutoff and resonance, and it follows the keys 1.0031 octaves an octave at full key follow. Phys Flu is the same loop half as long with its feedback turned over, so it rings at the odd harmonics, a pipe closed at one end. Both were fitted to Electra's impulse responses, deconvolved against a dry copy of the same render.

The FractalL and FractalF types are a square that rings on whatever goes in, as loud as the resonance, added to the sound before none to four one-pole low passes at the square root of 2 times the cutoff's Hz. The square's period is a whole number of samples, from a table measured by the cutoff in 128ths, with Electra's jumps in it (dsp/src/electra/fractal.rs). LP FM and LP Shape are two-pole low passes with no zeros that ring on as a sine from a resonance of 0.765 and 0.24. M Shape is a high pass and a low pass that part as the resonance rises. Vocals 2 is the sound low passed with two formants, one taken away and one added. Each was fitted to Electra's impulse responses or its ring with nothing going in (dsp/src/electra/special.rs).

Electra's filter distortion is followed by a DC blocker, a one-pole high pass at 14.3 Hz, which takes away the offset the lopsided Tube and Asym curves make.

A layer's key and velocity split (Split, VelRange) gates the layer's amp with a function of the key or velocity, so a split preset plays each layer only where Electra does.

Bandlimited noise is a square at the pitch whose every cycle's length is drawn afresh; its pulse width sets how far, from a tone at 0 to a pitched noise at 1. Lowpass and Bandpass noise are two-pole filters at the pitch whose Q the pulse width sets, from 1.1 at 0 to over 300 at 1.

The arpeggiator's End mark stops the pattern for good, with CalmSynth's "pattern repeats" off.

## 5. Tests

electra/src/lib.rs: a preset reads as written; what is not an Electra preset is refused; the names are Electra's in four layers. electra/src/import.rs: the steps fall where Electra's display steps. dsp/src/electra: each module's measured laws. testing/tests/suite.rs: every module's ports and descriptions.

## 6. Open

* The filter types stood in for or not made in section 3, and the analog control on all but the physical types.
* M Shape where its high pass is over about 2 kHz, where Electra's lets a floor through.
* LFO waves digital (10), the squares (19 to 25), and the stairs (27 to 30).
* Matrix source 22 (key and saturation) and destinations 8, 42, 43, and 84 to 86.
* The controller's Open patch on an Electra preset.
