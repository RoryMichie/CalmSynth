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
* The effects Electra shows as a dash (1, 5, 10, 16, 23, 31, 39, 42, 51, 62, 70, 74, and 77) pass the sound untouched, so they are left out. Effects 40 (the second vocoder), 57 (Warp), 58 (Waveshaper), 59 (Ripple), 60 (Amp Sim), and 61 (Multiband) are not made; no factory preset uses them. Warp, Waveshaper, and Ripple change with the level of what goes in, and no fixed curve comes within 6 dB of them; the second vocoder takes a saw's highs down by about 45 dB where the first passes them, and is not the first through a tone. Soft Clip, Hard Clip, and Rectify are fitted to Electra's curves within 5 percent, Rectify within 16 when driven hard.
* The distortion shapers (types 9 to 15) are Electra's curves, measured on three slow saws at 17 drives, and come within 1.5 to 8 dB of Electra in each octave band on a saw. Scream rings round the sound as a spring, 2.6 dB from Electra at a quarter drive and 9.5 at full drive.
* Electra's analog waves 12 and 14 swell and fade as they are held, 16 measured 12 dB short above 6 kHz, and 20 is empty; no factory preset uses them, and they are not made.
* FM onto a noise oscillator is left out: in Electra it changes nothing that can be heard (each octave band within 0.5 dB).
* Sync onto a noise oscillator is left out too: Electra's noise synced stays as it was.
* Sync of one sample to another (one factory preset, Complexx kit, where the two never sound on the same key) starts the synced sample 1.9 samples of the output later in it, which is all that it changes there; a sample synced to a sample that sounds with it is not measured.
* Matrix slots whose destination nothing in the layer has, and slots moved by a slot that is not made, are left out.

## 4. Measured

Every module was measured against Electra X, hosted with its editor open in a window never shown (docs/electra.md, section 3), and each part of the mapping was checked by rendering single settings in both. Across the 1439 factory presets, every one imports. Of 200 presets picked at random, held a second at middle C, 176 come within 3 dB of Electra, with a median of 0.4 dB louder. Of 30 picked among the 104 with a filter at a resonance of 0.6 or more, 23 come within 3 dB, 2.1 dB off on average.

Electra's resonant filters ring on as a sine at the cutoff from a resonance of about 0.65, as loud whatever goes in; the import's filters do the same (dsp/src/electra/filter_rings.rs).

The filters' shapes were fitted to Electra's response to white noise, with the ring alone subtracted from the filtered noise's power at each resonance where it rings, so the ring's line does not pass for a sharper peak (dsp/src/electra/filter_tables.rs). Electra's resonance is also not linear. With a tone at the cutoff, its peak grows a few dB over 30 dB of input where a linear filter's grows 30. The import's resonant section is damped more as its band gets louder, by a follower of 5 milliseconds, and above a resonance of 0.625 its resonance is lifted over the noise fits, which the noise's own level held down. Each type has its own amount, measured at resonances from 0.5 to 1. The digital types and the ladder are linear in Electra and in the import.

Phys Str is a string: a delay line a period long, read between samples, through a one-pole low pass whose pole falls as the resonance rises, fed back at 0.999 less the analog control's square (dsp/src/electra/string.rs). Its pitch is 164.064 Hz at a cutoff of 0.5 and 8.573 octaves across the cutoff, with a table of small corrections by cutoff and resonance, and it follows the keys 1.0031 octaves an octave at full key follow. Phys Flu is the same loop half as long with its feedback turned over, so it rings at the odd harmonics, a pipe closed at one end. Both were fitted to Electra's impulse responses, deconvolved against a dry copy of the same render.

The FractalL and FractalF types are a square that rings on whatever goes in, as loud as the resonance, added to the sound before none to four one-pole low passes at the square root of 2 times the cutoff's Hz. The square's period is a whole number of samples, from a table measured by the cutoff in 128ths, with Electra's jumps in it (dsp/src/electra/fractal.rs). LP FM and LP Shape are two-pole low passes with no zeros that ring on as a sine from a resonance of 0.765 and 0.24. M Shape is a high pass and a low pass that part as the resonance rises. Vocals 2 is the sound low passed with two formants, one taken away and one added. Each was fitted to Electra's impulse responses or its ring with nothing going in (dsp/src/electra/special.rs).

FractalL 4 is a one-pole low pass and a peak that rises with the resonance; Vocal AM a two-pole low pass and two formants that rise and part as the resonance rises, the same shares of the cutoff at any cutoff; LP AM two two-pole low passes whose peak splits about the cutoff. Each was fitted to Electra's response to white noise (dsp/src/electra/special.rs).

Surround, Surround 2, and the Stereo Widener are exact: the sides summed and set by gains, turned by a triangle, or the middle and sides scaled (dsp/src/electra/surround.rs). The Resonator is a delay fed back turned over, through a low pass, a low cut, and a smoothing tap each pass, the right side half a sample shorter, within 0.05 dB a pass (dsp/src/electra/resonator.rs). Reverb G is a burst of velvet noise whose onset and end step through twelve lengths by its first control, as measured from clicks (dsp/src/electra/gated.rs).

FM onto a sample moves where the sample is read, ahead or behind, through the sampler's phase input: 0.82 cycles of the note at full amount in Electra, its amount squared, the same share at any pitch and any rate of the modulator, as measured from a slow sine's pull on a looped tone. Against Electra the spread it makes is within about 1 dB an octave band at amounts up to full and modulators up to the note's pitch, and within 2 dB in the top octave. A matrix slot onto it adds to the amount before it is squared, and the sum stops at 0 and 1, as in Electra.

Electra reads a sample between its frames through a cubic of the four about it, and so does the import's sampler (its reading setting, cubic). Played below the pitch it was recorded at, a sample keeps a faint top of images above its band, which a sinc would take away; on 30 factory presets that play samples, the cubic comes nearest Electra.

An oscillator synced to a noise starts its cycle again where a noise of the noise's own crosses zero rising, a curve through a fresh value each half cycle of the noise's pitch: about every two cycles, at random, and never on the noise heard. The noise's sync output gives that, and the synced wave comes within 2 dB of Electra in each octave band.

The step LFO's FM shapes play 1 + floor(15 level) whole waves in each step whatever its level; Diffusion reads a level up to half a step away, drawn each millisecond. The LFO's squares are high for an eighth, a quarter, a third, a half, two thirds, three quarters, or seven eighths of each cycle, and its stairs climb, fall, or climb and fall back in 4 or 8 steps (dsp/src/electra/steps.rs, lfo.rs).

Electra's filter distortion is followed by a DC blocker, a one-pole high pass at 14.3 Hz, which takes away the offset the lopsided Tube and Asym curves make. It is there with no distortion as well, and takes away the offset a sample under strong FM can make.

A layer's key and velocity split (Split, VelRange) gates the layer's amp with a function of the key or velocity, so a split preset plays each layer only where Electra does.

Bandlimited noise is a square at the pitch whose every cycle's length is drawn afresh; its pulse width sets how far, from a tone at 0 to a pitched noise at 1. Lowpass and Bandpass noise are two-pole filters at the pitch whose Q the pulse width sets, from 1.1 at 0 to over 300 at 1.

With Retrigger on, a key starts the arpeggiator's pattern at step 1; with it off, Electra's pattern follows the song, step 1 on the bar lines, and the import sets CalmSynth's arpeggiator to time "with the host". A pattern with no step to play is silent, so the layers it plays are too. Electra's mark 16, past the end of its list, plays as velocity 8 does. The arpeggiator's End mark stops the pattern for good, with CalmSynth's "pattern repeats" off. Each played step's note lasts through the dots and dashes after it, to the next played step or a Release, by the arpeggiator's "step # steps". Electra's slide steps (\n and /n) slide, by "step # slide": the note starts at the key and moves evenly to the step's semitones over the step, whatever the glide.

The ring modulator's product goes through a DC blocker, as in Electra, and is as loud in series as in parallel but 0.75 dB. Electra multiplies after the layer's volume and its volume envelope, so the product goes as the square of both; the import scales it by the layer's volume squared and by the envelope.

The matrix's oscillator octave and semitone slots move pitch in whole octaves and semitones, as Electra's do: the amount times the source is added to the control's place, and the control's steps are taken from there, stopping at its ends. A slot from a modulator goes through a function that takes those steps. An oscillator's volume stops at 0 and 100 however far the matrix moves it; a filter's does not.

Electra's arpeggiator chords count steps of its own triads: on the white keys those of C major, but for B, whose fifth is perfect; on C sharp, D sharp, F sharp, and G sharp a minor triad, and on B flat a major one. The arpeggiator's "steps of Electra's triads" does the same.

A matrix slot onto the ring modulator, an oscillator's filter mix, or the insert effect's mix and controls moves them as Electra does, the first two going past their ends as Electra's do (a mix of 1.3 sends 0.3 of the sound to filter 1 turned over). Electra's insert effect is the layer's, and a slot moves it only while a note sounds, so a steady slot there goes by the note's gate.

Electra's resonant filters ring at their limit, and the sound passing the resonance fills it: the ring gives way to the band's level, where it had been added at a steady level and a loud chord through a resonant filter came out up to 8 dB too loud.

Electra's reverbs' lines wander a little, so that a long tail's modes move and smear; the network's lines wander by 0.6 ms at their own slow rates, which takes a 30 second tail from ringing on as fixed tones to Electra's spread.

Electra's reverbs are darker than the network on its own, and most are thinner: each type's wet sound goes through a low pass, whose corner its damping moves from about 6 kHz down to 300 Hz, and a low cut, both fitted with its level to Electra's on noise band by band (dsp/src/electra/reverb_tones.rs). Across the twelve types and three settings of their controls, the wet sound comes within 2 dB of Electra's in most octave bands from 63 Hz to 16 kHz, and within 6 dB in all.

The fat delay passes the sound 3 dB down at any mix, and each echo is 0.708 times the mix times the last, turned over; its fourth control wobbles its time between the sides at 0.695 Hz. The wide delay's first echo is the sound itself, and each after it the feedback times the last, turned over. The dual delay's first echo is 0.915 less 0.172 times its feedback, and its low pass is darker than the wide's.

Electra's preset keeps where its mod wheel was, and the import starts the patch's mod wheel there.

Two noise oscillators play noise of their own, as Electra's do, and add up as noise does, not 3 dB louder.

Electra's Echo (effect 48) is two lines, the left its first control squared in seconds and the right its second squared; its fourth control feeds each line back into itself above a half and into the other below, and each pass goes through a low pass from 9 kHz down by its third control, the echoes through a high pass at 90 Hz as they leave. It comes within about 3 dB of Electra in each octave band, its tails too. Bitcrush (56) rounds the sound to steps and Degrader (63) holds it for a while, each its control's law, measured; the Noise effect (64) adds pink and white hiss, the same on both sides, within 0.5 dB. Vibrato (35) is the same as 36.

The distortion shapers (types 9 to 15) read Electra's curves from a table measured on three slow wavetable saws at each of 17 drives; Selfsync turns the wave over at each rising zero crossing, Degrade holds it from 35 kHz down as the drive rises, and the noise types add a noise at the drive's square or the sound's own level. Scream is a spring the sound pulls on, stiffer and freer as the drive rises and stiffest where the sound is quiet, which rings with a whistle that climbs with the drive.

Electra's other analog waves (Comb, Comb 2, Comb 3, Impulse, and waves 9, 10, and 13) are read from their first 512 harmonics, each a level and a phase, measured against Electra's saw so that its DC blocker drops out; each comes within 0.7 dB of Electra in each octave band up to 3.2 kHz and follows the saw above. Wave 8 is the square.

A layer that is on but has no oscillator on is left out: Electra's is silent, its filters not ringing as they do with an oscillator on at no volume.

Hypersaw voices start at phases chosen so that their saws keep their power with no detune, as Electra's do; evenly spread phases cancel and leave a hypersaw at no detune 4 to 7 dB quiet.

## 5. Tests

electra/src/lib.rs: a preset reads as written; what is not an Electra preset is refused; the names are Electra's in four layers. electra/src/import.rs: the steps fall where Electra's display steps. dsp/src/electra: each module's measured laws. testing/tests/suite.rs: every module's ports and descriptions.

## 6. Open

* The filter types stood in for or not made in section 3, and the analog control on all but the physical types.
* The glide after a slide step: Electra's next note jumps to its pitch, where CalmSynth's glides.
* LP Shape and LP FM above where they ring: Electra's resonance there is not linear, and puts more into the highs.
* M Shape where its high pass is over about 2 kHz, where Electra's lets a floor through.
* A ring locking to a tone near the cutoff: Electra's moves onto the note, where the import's keeps to its own pitch beside it. The level is close; the pitch is not.
* A ring at its threshold: Electra's is silent with nothing going in and starts on the least input, so the LP Butterworth at a low cutoff and a resonance near 0.75 is up to 20 dB quieter in the import on a quiet tone.
* The trance gate's patterns at some settings of its first control (0.2, for one) differ from Electra's. As the master effect, Electra's gate does not gate, and the import leaves it out.
* A short burst of band-pass noise into a low pass at a low cutoff, as Physical Harp MF plays it: Electra's is up to 6 dB louder than the import's.
* The resonance limit on noise: Electra holds a resonant filter on loud noise down by about 2 dB more than on a tone of the same level.
* LP AM's third harmonic: Electra's resonance rings one about 3.2 times the cutoff, which the import leaves out.
* The LFO's speed: Electra's runs up to 1.5 percent off the law its display shows, faster or slower by the speed.
