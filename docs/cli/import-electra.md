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

* Filter types not yet ported are stood in for by the nearest measured type: LP FM, LP Shape and FractalL by LP 12dB or 18dB, FractalF by EQ Peak, Vocals 2 by Vocals, M Shape, Phys Str and Phys Flu by BP 12dB. Blank slots in Electra's list are a bypass, as in Electra.
* LFO wave 11, band-limited random, by smooth random.
* Filter types 36 and 37 are not made yet, and the sound passes them unfiltered. About a dozen presets use one.
* Effect 16, shown in Electra as a dash, passes the sound untouched, so it is left out. Every other effect is made.
* Matrix slots whose destination nothing in the layer has, and slots moved by a slot that is not made, are left out.

## 4. Measured

Every module was measured against Electra X, hosted with its editor open in a window never shown (docs/electra.md, section 3), and each part of the mapping was checked by rendering single settings in both. Across the 1439 factory presets, every one imports. Of 40 presets picked at random, held a second at middle C, 34 come within 3 dB of Electra, with a median of 0.9 dB louder.

Electra's resonant filters ring on as a sine at the cutoff from a resonance of about 0.65, as loud whatever goes in; the import's filters do the same (dsp/src/electra/filter_rings.rs).

## 5. Tests

electra/src/lib.rs: a preset reads as written; what is not an Electra preset is refused; the names are Electra's in four layers. electra/src/import.rs: the steps fall where Electra's display steps. dsp/src/electra: each module's measured laws. testing/tests/suite.rs: every module's ports and descriptions.

## 6. Open

* The filter types stood in for or not made in section 3.
* LFO waves digital (10), the squares (19 to 25), and the stairs (27 to 30).
* Matrix source 22 (key and saturation) and destinations 8, 42, 43, and 84 to 86.
* The controller's Open patch on an Electra preset.
