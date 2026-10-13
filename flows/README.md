# Flows

Flow files (docs/engine/flows.md): each is inserted with Insert flow in the controller's palette, or `calmsynth insert-flow <file>`. Each is made by a script beside it, so it can be made again after a change: `python flows/<name>.py` writes the batch, then

    calmsynth new x.calmsynth
    calmsynth batch flows/<name>.batch.txt --patch x.calmsynth
    calmsynth save-flow <Flow> flows/<name>.calmflow --patch x.calmsynth

## 1. Minimoog

minimoog.py, minimoog.calmflow: the Minimoog Model D, its panel's sections as categories, left to right. Its knobs keep the panel's numbers, 0 to 10 or -5 to 5, and each description works out what the number is in natural units; switches are choices of off and on.

### 1.1. The panel

* **Controllers:** tune, 2 semitones either way, every oscillator; modulation mix, 0 to 10, oscillator 3 to noise, what the mod wheel sends.
* **Oscillator Bank:** oscillator modulation, off or on, the mod wheel bending oscillators 1 and 2 up to 7 semitones either way at its top. Each oscillator its range (LO, 32', 16', 8', 4', 2'), its waveform, and for 2 and 3 its frequency, 7 semitones either way. Oscillators 1 and 2 play triangle, tri-saw, reverse saw, square, wide pulse, and narrow pulse; oscillator 3 triangle, reverse saw, saw, square, wide pulse, and narrow pulse. Oscillator 3 control, off for a drone or an LFO whatever the key.
* **Mixer:** each oscillator's and the noise's volume, 0 to 10, and each on or off; the noise white or pink.
* **Modifiers, Filter:** cutoff, -5 to 5, an octave a step, 1 kHz at 0; emphasis, 0 to 10, the resonance; amount of contour, 0 to 10, up to 5 octaves; keyboard control 1 and 2, a third and two thirds; filter modulation, off or on, the mod wheel moving the cutoff up to 2 octaves either way.
* **Modifiers, Filter contour** and **Loudness contour:** attack, 1 ms to 10 s; decay, 4 ms to 35 s, the time to fall 60 dB; sustain, 0 to 10. **Modifiers:** decay, off or on, whether both contours fall by their decays after the key, or stop at once.
* **Output:** volume, 0 to 10.

### 1.2. How it is made

* Each oscillator is a wavetable oscillator of six frames, one a waveform, read by instant step; the waveform choice's number moves the frame. Running free, as the Model D's oscillators do.
* Each range is a map from the choice's number to semitones: LO -72, 32' -24, 16' -12, 8' 0, 4' 12, 2' 24. Oscillator 3 control off takes the note's pitch away from oscillator 3's, so it plays where its range and frequency put it from A 4: LO is then about 7 Hz.
* The mixer is a gain for each source, its volume multiplying its amplitude from 0 to 1.2 and its switch's on level from 0 to 1; the noise's colour fades between a white and a pink noise. Everything goes into one 24 dB ladder, which saturates as it is driven: several sources well up drive it, as the Model D's mixer does its filter.
* The cutoff is summed in octaves, as the Model D sums its control voltages: a function of x, `2 ^ x`, multiplying a cutoff resting at 1000 Hz, its x the knob, the contour times its amount (by a gain), the note's pitch over 12 times the keyboard control's third and two thirds (by a gain), and the modulation by the filter switch (by a gain). The emphasis is a function too, `0.5 * 60 ^ (x / 10)`, a Q from 0.5 at 0 to 30 at 10, in equal ratios.
* The contours are envelopes with exponential decays and releases, their times added straight from the knobs; each release rests at 10 ms and adds its decay, by a gain, where the decay switch is on.
* The modulation is a dry wet of oscillator 3 and the white noise, by the modulation mix, times the mod wheel, by a gain, then to each destination by a gain its switch's on level opens.

### 1.3. Measured

At its defaults (osc 1 reverse saw at 8 on, osc 2 reverse saw at 6 on, 0.08 semitones up, cutoff 0, emphasis 3, amount 6, keyboard control 1 on, filter contour 5 ms, 0.4 s, 3, loudness contour 2 ms, 0.5 s, 8, volume 7), C 2 for a second at velocity 0.8 through the default voice sum: -18.9 LUFS integrated, peak -9.1 dB; the cutoff tapped resting at 530 Hz and at 4.2 kHz at the contour's top. Swept at C 3 with the cutoff at 3, the waveforms' brightness rises from 213 Hz (triangle) to 948 Hz (narrow pulse); the ranges 32', 16', 8' read 32.9, 65.6, and 131 Hz.

### 1.4. Not yet heard, and open

* Not heard by Rory.
* Glide is the patch's (Glide, mono), not the flow's, as a flow holds modules and not the patch's polyphony.
* No external input, and no feedback loop from the output into it, which Model D players used for extra drive: a flow control of sound in would make one.
* The tri-saw is an even mix of a triangle and a rising saw, not measured from a Model D.

## 2. DX7

dx7.py, dx7.calmflow: the Yamaha DX7, a classic FM kit under the DX7's laws (docs/modules/kits/classic-fm.md, section 4) and a DX7 LFO (docs/modules/modulators/dx7-lfo.md), every parameter of a voice a control in the DX7's own numbers and names, in the order of its panel. `calmsynth import <file.syx>` makes a patch of it from a DX7 voice or bank (docs/cli/import-dx7.md).

### 2.1. The panel

* **Voice:** algorithm, 1 to 32; feedback, 0 to 7; grit, on or off, the kit's own switch shown as it is (docs/modules/kits/classic-fm.md, section 4.6), on; oscillator key sync, off or on; transpose, 24 semitones either way.
* **Operator 1** to **Operator 6**, each: oscillator mode (ratio, fixed); frequency coarse, 0 to 31; frequency fine, 0 to 99; detune, -7 to 7; EG rate 1 to 4 and EG level 1 to 4, 0 to 99; break point, 0 to 99; left curve and right curve (-LIN, -EXP, +EXP, +LIN); left depth and right depth, 0 to 99; rate scaling, 0 to 7; output level, 0 to 99; velocity sensitivity, 0 to 7; amplitude modulation sensitivity, 0 to 3. Each label begins "operator N", said without it inside its category.
* **Pitch EG:** rate 1 to 4 and level 1 to 4, 0 to 99.
* **LFO:** wave (triangle, saw down, saw up, square, sine, sample and hold); speed and delay, 0 to 99; pitch modulation depth and amplitude modulation depth, 0 to 99; key sync, off or on; pitch modulation sensitivity, 0 to 7.
* **Modulation wheel** and **Aftertouch:** range, 0 to 99, and pitch, amplitude, and EG bias, each off or on: the DX7's function settings, which belong to the instrument and not the voice. The wheel rests at a range of 99 reaching pitch, so it brings in vibrato by the voice's pitch modulation sensitivity, as a DX7 is usually set; aftertouch reaches nothing.

The descriptions say what each number is in natural units: a level in dB from the top, a rate as the time of a fall from the top to silence, the ratio or fixed frequency coarse and fine give together, the break point as a MIDI key, the LFO's speed in hertz and its delay in seconds.

### 2.2. How it is made

* Every number is an exposed control (docs/modules/flows/control.md): the kit's or the LFO's own input, shown by its label, its rest the DX7's initial voice, its range and nudge the input's. It passes nothing, so the 126 of them cost nothing while the patch plays; made as number controls each into the kit by a modulation, the flow's 306 modules cost about 4.4 percent of a core before a note was played, and its 16 voices 7 percent more than the kit alone.
* Every choice is a choice control, its options the panel's words, into its input by a modulation from 0 to one less than its count: 27 of them.
* The kit's sound goes through a gain of a half to the voice sum: the kit plays a carrier at full at full scale, Dexed an eighth of that, so through the voice sum's usual quarter the flow is as loud as Dexed.

### 2.3. Measured

At its defaults, the DX7's initial voice, A4 at velocity 100 plays 440.02 Hz at a peak of -18.1 dB, Dexed's level. A voice made to reach most of the laws, imported, plays within 0.04 dB of Dexed's msfa engine in every 50 ms; the kit's own measurements are docs/modules/kits/classic-fm.md, section 4.5.

### 2.4. Not yet heard, and open

* Not heard by Rory.
* Whether the categories, labels, and choices read well: each operator is one category of 21 lines; the panel's sections (oscillator, EG, keyboard scaling) could be categories within it.
* The exposed numbers are said as numbers; a curve, a mode, and the switches are choices by name, as the panel shows them.
* The pitch wheel's range and step, portamento, and mono or poly are the patch's, not the flow's.
