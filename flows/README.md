# Flows

Flow files (docs/engine/flows.md): each is inserted with Insert flow in the controller's palette, or `calmsynth insert-flow <file>`. Each is made by a script beside it, so it can be made again after a change: `python flows/<name>.py` writes the batch, then

    calmsynth new x.calmsynth
    calmsynth batch flows/<name>.batch.txt --patch x.calmsynth
    calmsynth save-flow <Flow> flows/<name>.calmflow --patch x.calmsynth

The analog flows from section 3 on share analog.py, the pieces an analog panel is made of, and are built in one step: `python flows/build.py juno106` writes the batch and the flow. Each is in CalmSynth-Factory's flows folder as "<name> CL.calmflow"; a change is made in its script and the file copied there.

What they share:

* **Knobs in the panel's numbers.** A knob is a number control from the panel's lowest to highest, 0 to 10 for most; a function of x, the knob brought to 0 to 1, works it into the input's natural units, and its description says the natural value. Where the instrument's maker published a range (an envelope's 1.5 ms to 12 s), the law runs between its ends in equal ratios; where not, the law is chosen and said to be.
* **Switches** are choices: each option's level opens a gain, so an option not chosen is silent and, for all voices, stands still.
* **The pulse** is two reads of one saw a width apart in phase, one taken from the other (analog.py, `pulse_pair`): band-limited at every width, moved at audio rate by the phase input, with no offset; a square's even harmonics measure 60 dB and more below its first.
* **The cutoff is summed in octaves,** as analog synthesizers sum control voltages: a function `2 ^ x` multiplies a cutoff resting at its lowest, and the knob, the envelope by its amount, the keyboard, and the LFO are added into x.
* **An effect after the voices** (a chorus) is in the flow between the voice sum and the output; inserted, the flow is put between the voice sum and what it fed (docs/engine/flows.md, section 4).
* **Polyphony and glide are the patch's,** each flow's description saying how many voices its instrument had.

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

## 3. Juno-106

juno106.py, juno106.calmflow: the Roland Juno-106, its panel's sections as categories, left to right. Sliders are 0 to 10.

### 3.1. The panel

* **LFO:** rate, 0.1 to 20 Hz in equal ratios, a triangle shared by every voice; delay time, up to 3 s for the LFO to come in after a key.
* **DCO:** range, 16', 8', 4'; LFO, the pitch bent up to 12 semitones either way, by the square of the slider so vibrato sits low on it; PWM, the pulse from a square at 0 to 5 percent at 10, by hand or swung that far by the LFO, as PWM mode says; pulse and saw, each on or off; sub osc, a square an octave down; noise, white.
* **HPF:** four places: 0 lifts the bass below 100 Hz by 6 dB, 1 is flat, 2 and 3 cut below 240 and 720 Hz by a one-pole high pass.
* **VCF:** frequency, 20 Hz at 0 and an octave a step; resonance, a Q from 0.5 to 400, by `0.5 * 800 ^ (x ^ 1.5)`; envelope polarity, normal or inverted; envelope, up to 10 octaves; LFO, up to 4 octaves either way; keyboard, the cutoff following the keys fully at 10.
* **VCA:** mode, envelope or gate; level, as it comes at 5, twice at 10.
* **ENV:** attack 1.5 ms to 3 s, decay and release 1.5 ms to 12 s (the times Roland gave), each in equal ratios, the decay and release as falls of 60 dB; sustain.
* **Chorus:** off, I, II, or I and II.

### 3.2. How it is made

* The DCO is a saw and a pulse from analog.py's pulse pair, the sub a one-frame square table 12 semitones down, all running free. The mixer sums the saw and pulse, each at full when on, the sub at up to the saw's level, and the noise at up to 0.6 of it.
* The HPF's places are a map to the cutoff of a one-pole high pass (10, 10, 240, 720 Hz) and the first place's level into a low shelf at 100 Hz.
* The VCF is the ladder's 24 dB low pass (docs/modules/filters/ladder.md), clean at no drive, as the Juno's OTA filter is; its cutoff summed in octaves from 20 Hz. The envelope's depth is a gain, the polarity giving it 1 or -1 and the slider multiplying.
* The LFO reaches each voice through a gain its own envelope opens, attack the delay time, so each voice brings it in from its own key.
* The VCA's two shapes are a dry wet of the envelope and a gate (2 ms in, 5 ms out), the mode opening one.
* The chorus is three choruses of one copy each between the voice sum and the output, the mode opening one, as a BBD chorus measured from the Juno-60 sets them: I, a 0.513 Hz swing of 1.65 to 5.35 ms; II, 0.863 Hz over the same; I and II, 9.75 Hz over 3.3 to 3.7 ms. Each is half the sound and half the delayed copy, then brought up 1.5 times, so turning it on is no quieter.

### 3.3. Measured

At its defaults (saw, VCF 6 with envelope 4 and keyboard 5, ENV 0, 5, 6, 4, chorus I), C3 for 1.5 s: -21.5 LUFS integrated, true peak -11.8 dBTP; the cutoff 3.7 kHz held, 9.3 kHz at the envelope's top. Chorus off -19.8 LUFS and mono, I -21.5 and II -20.9 with the sides 2 dB below the middle, I and II -22.1 with them 12.5 dB below. A chord of four notes reads -13.9 LUFS, peak -4.3 dB. The pulse at PWM 0, a square, has every even harmonic 59 dB or more below the first; at 8, 14 percent, the 7th falls into the notch at 1 / 0.14.

### 3.4. Not yet heard, and open

* Not heard by Rory.
* The laws of the sliders without a published range (the LFO's rate and depths, the VCF's frequency, resonance, and envelope amounts, the HPF's places) are chosen, not measured from a Juno.
* The Juno-60 is the same voice with an HPF slider in place of four places, an envelope as a PWM source, and an arpeggiator; the 106's flow plays its sounds.
* The chorus's swing is a sine, the Juno's a triangle; no BBD hiss or its high cut.
* Not made: the bender's DCO and VCF amounts (the patch's bend range bends the pitch), the LFO trigger, and the key transpose.

