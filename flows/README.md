# Flows

Flow files (docs/engine/flows.md): each is inserted with the Flow button of an insert or replace in the controller, or `calmsynth insert-flow <file>`. Each is made by a script beside it, so it can be made again after a change: `python flows/<name>.py` writes the batch, then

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

What they share that is open:

* **No self-oscillation.** The ladder holds its Q at 400 and the Korg 35 its feedback at 1.96, each short of oscillating, so a filter at full resonance rings on a sound but does not whistle alone, where the Juno, SH-101, Prophet, OB-Xa, Jupiter, and MS-20 do.
* **Resonance does not thin the bass.** The ladder holds its passband at 0 dB at any Q, where an analog ladder loses a share of it, so resonance makes a sound louder than on the original. The SH-101 takes half a ladder's loss back after its filter; the others do not yet.
* **A table drawn by formula keeps the oscillator's name for it, "sine",** which the factory's check lists; a flow cannot yet name the tables it draws.
* **No drift.** The originals' oscillators wander a few cents and each voice differs; only the OB-Xa has a voice detune.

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
* Ten numbers are marked for the fitter in the controller (docs/engine/flows.md, section 8, which says why these): the cutoff at low confidence; the emphasis, the amount of contour, both contours' attack, decay, and sustain, and oscillator 1's volume at middle.

### 1.3. Measured

At its defaults (osc 1 reverse saw at 8 on, osc 2 reverse saw at 6 on, 0.08 semitones up, cutoff 0, emphasis 3, amount 6, keyboard control 1 on, filter contour 5 ms, 0.4 s, 3, loudness contour 2 ms, 0.5 s, 8, volume 7), C 2 for a second at velocity 0.8 through the default voice sum: -18.9 LUFS integrated, peak -9.1 dB; the cutoff tapped resting at 530 Hz and at 4.2 kHz at the contour's top. Swept at C 3 with the cutoff at 3, the waveforms' brightness rises from 213 Hz (triangle) to 948 Hz (narrow pulse); the ranges 32', 16', 8' read 32.9, 65.6, and 131 Hz.

### 1.4. Open

* Glide is the patch's (Glide, mono), not the flow's, as a flow holds modules and not the patch's polyphony.
* No external input, and no feedback loop from the output into it, which Model D players used for extra drive: a flow control of sound in would make one.
* The tri-saw is an even mix of a triangle and a rising saw, not measured from a Model D.

## 2. DX7

dx7.py, dx7.calmflow: the Yamaha DX7, a classic FM kit under the DX7's laws (engine/src/modules/kits/classic_fm.rs, `Laws::Dx7`) and a DX7 LFO (engine/src/modules/modulators/dx7_lfo.rs), every parameter of a voice a control in the DX7's own numbers and names, in the order of its panel. `calmsynth import <file.syx>` makes a patch of it from a DX7 voice or bank (docs/cli/import-dx7.md).

### 2.1. The panel

* **Voice:** algorithm, 1 to 32; feedback, 0 to 7; grit, on or off, the kit's own switch shown as it is (engine/src/modules/kits/classic_fm.rs, `FmKit::grit`), on; oscillator key sync, off or on; transpose, 24 semitones either way.
* **Operator 1** to **Operator 6**, each: oscillator mode (ratio, fixed); frequency coarse, 0 to 31; frequency fine, 0 to 99; detune, -7 to 7; EG rate 1 to 4 and EG level 1 to 4, 0 to 99; break point, 0 to 99; left curve and right curve (-LIN, -EXP, +EXP, +LIN); left depth and right depth, 0 to 99; rate scaling, 0 to 7; output level, 0 to 99; velocity sensitivity, 0 to 7; amplitude modulation sensitivity, 0 to 3. Each label begins "operator N", said without it inside its category.
* **Pitch EG:** rate 1 to 4 and level 1 to 4, 0 to 99.
* **LFO:** wave (triangle, saw down, saw up, square, sine, sample and hold); speed and delay, 0 to 99; pitch modulation depth and amplitude modulation depth, 0 to 99; key sync, off or on; pitch modulation sensitivity, 0 to 7.
* **Modulation wheel** and **Aftertouch:** range, 0 to 99, and pitch, amplitude, and EG bias, each off or on: the DX7's function settings, which belong to the instrument and not the voice. The wheel rests at a range of 99 reaching pitch, so it brings in vibrato by the voice's pitch modulation sensitivity, as a DX7 is usually set; aftertouch reaches nothing.

The descriptions say what each number is in natural units: a level in dB from the top, a rate as the time of a fall from the top to silence, the ratio or fixed frequency coarse and fine give together, the break point as a MIDI key, the LFO's speed in hertz and its delay in seconds.

### 2.2. How it is made

* Every number is an exposed control (engine/src/modules/flows/control.rs): the kit's or the LFO's own input, shown by its label, its rest the DX7's initial voice, its range and nudge the input's. It passes nothing, so the 126 of them cost nothing while the patch plays; made as number controls each into the kit by a modulation, the flow's 306 modules cost about 4.4 percent of a core before a note was played, and its 16 voices 7 percent more than the kit alone.
* Every choice is a choice control, its options the panel's words, into its input by a modulation from 0 to one less than its count: 27 of them.
* Fifteen numbers are marked for the fitter in the controller (docs/engine/flows.md, section 8, which says why these): each operator's output level and EG rate 2, operator 1's EG level 3 and rate 4, at middle confidence, and the feedback at low.
* The kit's sound goes through a gain of a half to the voice sum: the kit plays a carrier at full at full scale, Dexed an eighth of that, so through the voice sum's usual quarter the flow is as loud as Dexed.

### 2.3. Measured

At its defaults, the DX7's initial voice, A4 at velocity 100 plays 440.02 Hz at a peak of -18.1 dB, Dexed's level. A voice made to reach most of the laws, imported, plays within 0.04 dB of Dexed's msfa engine in every 50 ms; the kit's own measurements are engine/src/modules/kits/dx7.rs.

### 2.4. Open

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

* The DCO is a saw and a pulse from analog.py's pulse pair, the sub a one-frame square table 12 semitones down, all running free. The sub is a quarter of its cycle on from the saw, its edges halfway between the saw's resets, as the Juno's flip-flop puts them (Rory, 6 November 2026, by ear): its harmonics and the saw's never meet, so any offset gives the same spectrum, but with its edges on the resets the two sum to a saw an octave down, at full sub exactly, and between they come unevenly, a roughness at half the note. Only the even spacing sounds like the Juno. The mixer sums the saw and pulse, each at full when on, the sub at up to the saw's level, and the noise at up to 0.6 of it.
* The HPF's places are a map to the cutoff of a one-pole high pass (10, 10, 240, 720 Hz) and the first place's level into a low shelf at 100 Hz.
* The VCF is the ladder's 24 dB low pass (engine/src/modules/filters/ladder.rs), clean at no drive, as the Juno's OTA filter is; its cutoff summed in octaves from 20 Hz. The envelope's depth is a gain, the polarity giving it 1 or -1 and the slider multiplying.
* The LFO reaches each voice through a gain its own envelope opens, attack the delay time, so each voice brings it in from its own key.
* The VCA's two shapes are a dry wet of the envelope and a gate (2 ms in, 5 ms out), the mode opening one.
* The chorus is three choruses of one copy each between the voice sum and the output, the mode opening one, as a BBD chorus measured from the Juno-60 sets them: I, a 0.513 Hz swing of 1.65 to 5.35 ms; II, 0.863 Hz over the same; I and II, 9.75 Hz over 3.3 to 3.7 ms. Each is half the sound and half the delayed copy, then brought up 1.5 times, so turning it on is no quieter.

### 3.3. Measured

At its defaults (saw, VCF 6 with envelope 4 and keyboard 5, ENV 0, 5, 6, 4, chorus I), C3 for 1.5 s: -21.5 LUFS integrated, true peak -11.8 dBTP; the cutoff 3.7 kHz held, 9.3 kHz at the envelope's top. Chorus off -19.8 LUFS and mono, I -21.5 and II -20.9 with the sides 2 dB below the middle, I and II -22.1 with them 12.5 dB below. A chord of four notes reads -13.9 LUFS, peak -4.3 dB. The pulse at PWM 0, a square, has every even harmonic 59 dB or more below the first; at 8, 14 percent, the 7th falls into the notch at 1 / 0.14.

### 3.4. Open

* The laws of the sliders without a published range (the LFO's rate and depths, the VCF's frequency, resonance, and envelope amounts, the HPF's places) are chosen, not measured from a Juno.
* The Juno-60 is the same voice with an HPF slider in place of four places, an envelope as a PWM source, and an arpeggiator; the 106's flow plays its sounds.
* The chorus's swing is a sine, the Juno's a triangle; no BBD hiss or its high cut.
* Not made: the bender's DCO and VCF amounts (the patch's bend range bends the pitch), the LFO trigger, and the key transpose.

## 4. Prophet-5

prophet5.py, prophet5.calmflow: the Sequential Circuits Prophet-5, Rev 3, its panel's sections as categories, left to right. Knobs are 0 to 10 but for the oscillators' frequencies and B's fine, which are in semitones.

### 4.1. The panel

* **Poly-Mod:** filter envelope and oscillator B, 0 to 10, how much of each goes into Poly-Mod, summed; frequency A, PW A, and filter, each off or on, where the sum goes. Into frequency A it moves A's pitch by up to 4 octaves at 10, the filter envelope sweeping it up and oscillator B frequency-modulating it at audio rate; into PW A, the pulse's width by up to 45 percent of the cycle; into the filter, the cutoff by up to 4 octaves.
* **LFO:** frequency, 0.1 to 20 Hz in equal ratios; saw, triangle, and square, each off or on, summed where several are on; source mix, the LFO at 0 to noise at 10; frequency A, frequency B, PW A, PW B, and filter, each off or on. The modulation wheel is the amount: nothing reaches anything until it is raised. At its top the pitches bend an octave either way, the widths swing 40 percent of the cycle, and the cutoff moves 3 octaves either way, for each wave on.
* **Oscillator A:** frequency, -24 to 24 semitones in whole semitones, as the Prophet's knob steps; saw and pulse, each off or on; pulse width, a square at 5, narrowing to 5 percent of the cycle at 0 and 95 at 10; sync, off or on, A starting its cycle afresh with each of B's.
* **Oscillator B:** frequency, as A's; fine, a semitone either way; saw, triangle, and pulse, each off or on; pulse width, as A's; low frequency, off or on, B 6 octaves down, an LFO in each voice; keyboard, off or on, off leaving B where its frequency puts it from A 4.
* **Mixer:** oscillator A, oscillator B, and noise, 0 to 10.
* **Filter:** cutoff, 20 Hz at 0 and an octave a step, at A 4; resonance, a Q from 0.5 to 400, by `0.5 * 800 ^ (x ^ 1.5)`, ringing near 10; envelope amount, an octave a step; keyboard, off, half, or full.
* **Filter envelope** and **Amplifier envelope:** attack, decay, and release, 1 ms to 10 s in equal ratios, the decay and release as falls of 60 dB; sustain.

### 4.2. How it is made

* Each oscillator is analog.py's pulse pair, a saw and a pulse from two reads of one saw, running free; B has a triangle as a third oscillator, given every pitch B's saw is, so the three stay locked. Every pitch knob is a function `round(x)` (the fine, `x`) added into the pitches.
* Sync is the wavetable oscillator's hard sync on both of A's reads, fed B's saw's phase through a gain the switch opens: closed, the sync input rests at 0 and never rises through it. Both reads reset alike, so the pulse keeps its width under sync.
* Poly-Mod is a gain summing the filter envelope and B's waves as switched (before the mixer), each by its amount; a gain for each destination, opened by its switch, carries the sum into A's pitch (semitones, 48 a unit), A's second read's phase (the width), and the cutoff's sum of octaves.
* The LFO is three VA oscillators shared by every voice, a rate law into each, each wave by a gain its switch opens; the source mix fades between their sum and a mono white noise. The wheel is a gain per voice whose amplitude is the note's mod wheel, then a gain to each destination opened by its switch. The mod wheel comes from the note by a plain connection into a gain, then a modulation inside the flow.
* Low frequency adds -72 semitones to B's pitches; keyboard off takes the note's pitch away from them, as the Minimoog's oscillator 3 control does.
* The mixer sums the three, each oscillator at up to 0.6 and the noise up to 0.4, into the ladder's 24 dB low pass (engine/src/modules/filters/ladder.rs) at no added drive: its tanh meets the sum as it is, so two oscillators near 10 lean into it a little. The cutoff is summed in octaves from 20 Hz: the knob, the envelope by its amount, Poly-Mod, the wheel, and the keyboard by half or all of the note's pitch.
* The amplifier envelope multiplies a gain at +1.5 dB into the voice sum. Both envelopes' decays and releases are exponential.

### 4.3. Measured

At its defaults (A and B saws at 7, B 8 cents up, cutoff 7 with envelope amount 4 and keyboard full, filter envelope 0, 5, 3, 4, amplifier 0, 5, 8, 4), C3 for 1.5 s: -21.0 LUFS integrated, true peak -12.1 dBTP; a chord of four notes -14.3 LUFS, peak -4.0 dB. The cutoff at C3 rests at 710 Hz held and reaches 3044 Hz at the envelope's top. A's pulse at width 5 has every even harmonic 56 dB or more below the first; at 1.11, 15 percent, the 6th and 7th fall into the notch at 1 / 0.15. A a fifth up and synced plays at B's pitch (C3 and 8 cents); its pulse, a square read 1.5 cycles each of B's, becomes a pulse of two thirds with every third harmonic 43 dB down, so the two reads stay locked under sync. Poly-Mod's filter envelope at 10 into frequency A takes C3 to 2093 Hz, 4 octaves, at the envelope's top. The wheel at its top with the triangle into frequency A swings C3 from 65.4 to 261.6 Hz. B in low frequency with the keyboard off reads 6.9 Hz at every key. The filter envelope's attack at 5 reaches its top at 0.100 s; the amplifier's decay at 7.5 falls 60 dB in 0.90 s against the 1.0 s the law gives. Resonance from 0 to 10 at C3 brightens the sound from 280 Hz to 1.21 kHz and raises it 6.9 LU.

### 4.4. Open

* Chosen, not measured from a Prophet: the depths of Poly-Mod (4 octaves at 10 into a pitch or the cutoff, 45 percent into the width) and of the wheel (an octave, 40 percent, 3 octaves); the LFO's range; the envelopes' 1 ms to 10 s; the cutoff's 20 Hz base and the resonance's law; low frequency's 6 octaves; the mixer's levels and how far they drive the filter.
* Poly-Mod into frequency A is exponential, as the Prophet's is, so oscillator B swinging A's pitch also pulls its mean pitch sharp: a triangle swinging d octaves either way multiplies the mean frequency by (2^d - 2^-d) / (2 d ln 2), about 2 semitones at an amount of 3. A player retunes A, as on the Prophet.
* Several LFO waves on are summed, so their depth adds; the Prophet's sum is the same, but its levels are not measured.
* Not made: the Prophet's glide, unison, and voice count (the patch's), the release switch, the external filter input, the oscillators' drift and the voices' differences of tuning and filter, and the tuning knob.

## 5. MS-20

ms20.py, ms20.calmflow: the Korg MS-20, its panel's sections as categories, left to right. Knobs are 0 to 10 but VCO 2's pitch, which is in semitones. It was monophonic: the patch is set to mono, and its portamento is the patch's glide. The patch panel on the right is not made; what it normals without a cable is wired.

### 5.1. The panel

* **Modulation generator:** waveform, 0 to 10, the shape from a falling ramp at 0 through a triangle at 5 to a rising ramp at 10, and a pulse whose width follows it, from 2 to 98 percent; frequency, 0.1 to 50 Hz in equal ratios, one generator for every voice; MG output, triangle or pulse, which of the two the frequency modulation and the filters hear.
* **Frequency modulation:** MG amount, up to an octave either way, by the square of the knob so vibrato sits low on it; EG 1 amount, up to four octaves up at EG 1's top, by the square of the knob. Both bend both VCOs.
* **VCO 1:** waveform, triangle, saw, pulse, or white noise; scale, 32', 16', 8', 4'; pulse width, a square at 0 narrowing to 5 percent at 10, heard only with the pulse.
* **VCO 2:** waveform, saw, square, narrow pulse (10 percent), or ring, VCO 1's pulse times VCO 2's square; scale, 16', 8', 4', 2'; pitch, an octave either way, continuous.
* **Mixer:** VCO 1 level and VCO 2 level.
* **High pass filter** and **Low pass filter:** cutoff frequency, 20 Hz at 0 and an octave a step, to 20 kHz at 10; peak, the resonance; MG/T.EXT, the modulation generator moving the cutoff up to 4 octaves either way; EG 2/EXT, EG 2 raising it an octave a step at its top.
* **EG 1:** delay time, up to 3 s by the square of the knob; attack time, 0.5 ms to 4 s; release time, 2 ms to 10 s, a fall of 60 dB. It rises after the delay over the attack, holds at its top while the key is held, and falls over the release.
* **EG 2:** hold time, up to 3 s by the square of the knob, the top kept that long after the attack; attack time, 0.5 ms to 4 s; decay time, 2 ms to 10 s to the sustain; sustain level; release time, 2 ms to 10 s; the decay and release as falls of 60 dB. EG 2 is the VCA's and both filters'.
* **Master:** master volume, as it comes at 5, twice at 10.

### 5.2. How it is made

* The modulation generator is two wavetable oscillators for all voices, key tracking 0, running free, each of 33 frames by formula, the waveform knob moving the frame: a triangle rising from -1 to 1 over the share z of its cycle and falling over the rest, and a pulse high for 0.02 + 0.96 z of it, so the pulse is high while the triangle rises. The MG output switch opens one into a gain that the frequency modulation and both filters' MG amounts hear.
* VCO 1 is analog.py's pulse pair, the pulse's second read moved from half a cycle to 0.05 by the pulse width knob, beside a one-frame triangle and a white noise. VCO 2 is a pulse pair for its saw and square, and a third read of its saw a tenth of a cycle on for the narrow pulse. Every oscillator runs free. Each scale is the choice's number into the pitch, 12 semitones a step. Each waveform choice opens one gain into its VCO's level, which the mixer knob sets from 0 to 1.
* The ring is a gain carrying VCO 2's square, its amplitude multiplied by VCO 1's pulse, both swinging -1 to 1, so it is the two squares' product as the MS-20's ring is; at the pulse width knob's 0 that is an exclusive or of two squares, metallic once the VCOs are apart and a constant where they are at one pitch in phase.
* The mixer reaches the filters through a gain of 0.3, so one VCO at 10 meets the Korg 35's saturation where it begins to hold the low pass's peak down, and both well up drive it hard.
* The filters are the Korg 35 high pass and then low pass in series (engine/src/modules/filters/korg_35.rs), each 12 dB an octave with saturation 1 in its loop. Each cutoff is summed in octaves (analog.py's `octaves`), resting at 20 Hz, the knob, the MG amount by a gain, and EG 2 by its amount by a gain added into x. The peak is the resonance from 0 to 1, a feedback from 0 to 1.96 of the 2 at which the filter would oscillate. Neither follows the keys: the MS-20 has no key tracking but by a cable.
* EG 1 is an envelope of attack, sustain at 1, and release; its gate is multiplied by a second envelope rising straight to 1 over twice the delay time, which crosses the gate's 0.5 when the delay is over, so EG 1 opens then and closes with the key. EG 2 is an envelope with its hold input, the knob's hold. EG 2's level multiplies the VCA's amplitude; the master volume's gain is the last before the voice sum.

### 5.3. Measured

At its defaults (VCO 1 saw at 8' and level 10, VCO 2 off, the high pass at 0, the low pass at 6 with peak 3 and EG 2/EXT 3, EG 2 0, 0, 5, 6, 3, master 5), C3 for 1.5 s: -21.0 LUFS integrated, true peak -13.4 dBTP. The low pass cutoff rests at 1280 Hz, reaches 10.2 kHz at EG 2's top and holds at 4.46 kHz at its sustain. A loud mono note, VCO 1 pulse and VCO 2 square at 10, the low pass peak at 10 and EG 2/EXT 4: from C1 to C5, -16.4 to -9.4 LUFS, true peak -4.0 to -5.4 dBTP. Master 10 is 6 dB louder, and on that note peaks at 2 dBTP.

* VCO 1 at C3, low pass at 6: the triangle's second harmonic 91 dB below the first and its third 22 dB; the saw's second and third 6.6 and 10.2 dB; the pulse at width 0, a square, its second 92 dB and its third 9.6 dB below the first. At pulse width 5 (27.5 percent) the fourth harmonic falls into the notch at 1 / 0.275, 19.6 dB down; at 10 (5 percent) the second and fourth are within 0.5 dB of the first. White noise's centroid is 2.85 kHz through the low pass at 1280 Hz.
* VCO 1's scales at C3 read 32.70, 65.41, 130.81, and 261.63 Hz; VCO 2's 65.41, 130.81, 261.63, and 523.25 Hz. VCO 2's pitch at -12, -7, 0, 7, and 12 semitones reads 65.41, 87.31, 130.81, 196.00, and 261.63 Hz. The ring with VCO 2 a fifth up reads its pitch at 65.36 Hz, the two pitches' difference, with odd harmonics only; at one pitch it reads -44 LUFS, the product of two squares in phase being a constant that the high pass takes out.
* The modulation generator's frequency at 0, 5, and 10 is 0.1, 2.24, and 50 Hz. Its output rises for 0.1, 50, and 99.9 percent of each cycle at waveform 0, 5, and 10. The ramps overshoot to 1.148 at their jump, the table's 1024 harmonics ringing there, where the triangle stays within 1.
* MG amount 10 bends C3 from 65.41 to 261.6 Hz, an octave either way. EG 1 with delay 5 and attack 5 stays at 0 until 0.75 s and reaches its top at 0.795 s, the delay and the attack's 45 ms; EG 1 amount 5 then raises both VCOs an octave.
* EG 2 with hold 5 (0.75 s) and decay 3 stays at its top to past 0.5 s and is at its sustain of 0.6 by 1 s.
* The low pass MG/T.EXT at 10 moves the cutoff from 80 Hz to 20.5 kHz about its 1280, 4 octaves either way, at the generator's rate.
* The low pass peak swept at a cutoff of 970 Hz, VCO 1's saw at 10, from 0 to 10: -20.4 to -16.9 LUFS, the centroid 203 to 521 Hz, the true peak -14.2 to -6.9 dBTP. The saturation holds the peak down as the level into the filter rises: with the peak at 10, the third octave at the cutoff stands 9 dB above its neighbours with a saw of 0.1 going in, 2 dB below the loudest band at 0.3, 7 dB at 0.5, and 15 dB at 0.8. With nothing going in the filter is silent at 10: Surge's Korg 35 holds its feedback below oscillation.
* The high pass peak at 10 with its cutoff at 640 Hz and the low pass open: the third octave at 630 Hz 10 dB above its neighbours, and the note 6.6 LU louder than at 0.

### 5.4. Open

* The laws of the knobs are chosen, not measured from an MS-20: the generator's 0.1 to 50 Hz, the depths of the frequency modulation and of the filters' MG and EG 2 amounts, the envelopes' times, the peak's straight line to the Korg 35's resonance, the narrow pulse's 10 percent, and the level of 0.3 into the filters.
* The ring is the two pulses' product whatever VCO 1's waveform, VCO 1's pulse at the width its knob sets; read from the MS-20's circuit it may be fixed squares.
* The generator's ramps overshoot by 15 percent at their jump, and a pulse output used for pitch rings likewise; a table made with fewer harmonics, or a sigma factor on them, would hold them to their ends.
* The Korg 35 does not oscillate on its own at peak 10, where an MS-20's filter whistles with nothing going in.
* EG 2's hold keeps the envelope's top after the attack; the MS-20's hold may instead lengthen a short key's gate.
* Not made: the patch panel and everything only it reaches (external signal processor, sample and hold, the modulation VCA, the generator's outputs to anything but its normalled places, EG 1's reversed output, the filters' key tracking by cable, the external inputs), the master tune, and the keyboard's portamento knob, which the patch's glide stands for.

## 6. TB-303

tb303.py, tb303.calmflow: the Roland TB-303 Bass Line, its knobs as categories in the 303's order. Knobs are 0 to 10, the tuning in semitones.

### 6.1. The panel

* **Tuning:** 12 semitones either way, turned smoothly, not in steps.
* **Waveform:** saw or square.
* **Cutoff frequency:** where the resonance peaks, 300 Hz to 2.5 kHz in equal ratios with env mod at 0.
* **Resonance:** the diode ladder's feedback, from none to 0.95 of its most (Surge's k of 15.2 of 16); it also slows the accent's capacitor.
* **Env mod:** how far the filter envelope sweeps the cutoff, up to 4.5 octaves at 10; turning it up lowers the base by up to an octave, so the sweep reaches both higher and lower, as the 303's two knobs meet.
* **Decay:** the filter envelope's fall, 0.2 to 2 s in equal ratios, as a fall of 60 dB.
* **Accent:** what an accented note gains: up to 7 dB louder, and the accent sweep.

A note of velocity 0.85 or more, MIDI 108 and up, is accented. The flow's description says how to set the patch: mono, with glide, glide by time 0.06 s, and glide always off, so a note slides only from a key still held, and a note after a gap starts at its own pitch.

### 6.2. How it is made

* The oscillator is a wavetable oscillator of two frames read by instant step, running free: a rising saw, and the square the 303's transistor shaper makes of it, high with its top sloping from 1 to 0.6 for half the cycle and flat at -0.8 for the rest, so its even harmonics stand about 24 dB below its first.
* The filter is the diode ladder's 24 dB response (engine/src/modules/filters/diode_ladder.rs). Its cutoff is summed in octaves, analog.py's `octaves`, from 444.4 Hz: the ladder's resonance peaks at 0.675 of its cutoff, so the cutoff knob's 300 Hz is where the peak is heard. Into the sum go the knob, env mod's dip, the filter envelope by a gain env mod opens, and the accent sweep.
* The filter envelope is a one-shot envelope per voice, attack 3 ms, an exponential decay to nothing, so it falls through its decay whatever the gate does. A legato move is not a new note, so a slid note does not start it again, as on the 303.
* The accent is a function of the note's velocity, `if(x >= 0.85, 1, 0)`, times the accent knob by a gain: the accent amount, 0 to 1. It adds up to 7 dB to the VCA's dB. It shuts a gain carrying the decay knob's time above 0.2 s, so an accented note's envelope falls in 0.2 s. It opens a gain carrying the filter envelope into the accent capacitor, a one-pole low pass for all voices, so it charges across notes; its time constant is 5 ms at resonance 0 and 105 ms at 10, in a straight line, as a pot in series with a resistor adds. The capacitor goes into the cutoff's sum by a gain the resonance raises from 1 to 3, up to 3 octaves a unit, so one accent climbs about as far at any resonance and a slow capacitor stacks.
* The VCA is a gain, its amplitude an envelope of 2 ms attack and a fixed exponential decay of 3 s, released in 10 ms when the gate closes; 7 dB of gain bring the flow to the level of the others.
* The note's velocity reaches the accent function by a straight connection, not a modulation: a modulation from the note into the flow is not saved in the flow file.

### 6.3. Measured

At its defaults (saw, every knob at 5 but the tuning), C3 for 1.5 s at velocity 0.8: -22.2 LUFS integrated, true peak -6.8 dBTP; the ladder's cutoff 917 Hz at rest, the peak heard near 612 Hz, and 4.3 kHz at the envelope's top. At velocity 1, accented, the same note peaks at -3.3 dB from C1 to C4. With every knob at 10, unaccented notes peak at -6.2 dBTP, and accented ones at +1.0 dBTP.

The ladder's response, a sine through it against the same sine bypassing it, nominal cutoff 1000 Hz: at resonance 0, -3 dB at 110 Hz, -8.8 at 220, -16.1 at 440, -26.7 at 880, its four poles spread as a diode ladder's are; at the resonance knob's 10, the passband 7.5 dB down and the peak 13.3 dB up at 675 Hz.

The accent sweep, the capacitor's part of the cutoff in octaves, at accent 10, sixteenths at 120 a minute, each note's highest: at resonance 10, one accent 1.60; two in a row 1.60 then 2.27; four in a row 1.60, 2.27, 2.49, 2.56. At resonance 5, 1.63, 1.95, 1.99, 1.99. At resonance 0, 2.18 each, with no stacking.

Tuning -7.5 plays C3 at 84.76 Hz. The square's harmonics from its first: 2nd -24 dB, 3rd -9.5, 4th -30, 5th -14; through the filter at decay 10 the 2nd reads -23.8 dB and the 3rd -8.8. The decay knob at 10 sets the envelope's decay to 2 s; an accent sets it to 0.2 s. Played overlapping, C2 then G2 slides in one voice, the pitch reaching G2 60 ms after the second key, the filter envelope not started again; a note after a gap starts at its own pitch.

### 6.4. Open

* Chosen, not measured from a 303: the cutoff's range (from the brief's 300 Hz to 2.5 kHz, read as where the resonance peaks), env mod's 4.5 octaves and its 1-octave dip, the decay's 0.2 to 2 s taken as falls of 60 dB, the accent's 7 dB, the capacitor's 5 to 105 ms and its depth from 1 to 3 times, the VCA's 3 s, the resonance's top at 0.95 of the ladder's, and the square's shape.
* An accent is a flat gain on the VCA; the 303's accent shapes the VCA with the filter envelope, a louder start that falls with it.
* Accents push the peak past the others' headroom: with accent and resonance at 10 a note peaks above 0 dBTP.
* The diode ladder at resonance 0 rolls off gently from about a tenth of its cutoff, so a low cutoff leaves the sound dark but never down to the first harmonic alone.
* The square's table is named "sine", the new oscillator's table name, as the flow cannot yet name a table it draws.
* Not made: the sequencer, its step time, and its slide and accent per step; the slide is the patch's glide and the accent the velocity. The cutoff does not follow the keys, and the oscillator does not drift.

## 7. OB-Xa

obxa.py, obxa.calmflow: the Oberheim OB-Xa, its panel's sections as categories, left to right. Knobs are 0 to 10 but for the oscillators' frequencies, in semitones, and oscillator 2's detune, in cents.

### 7.1. The panel

* **Control:** modulation wheel depth, 0 to 10, how much the wheel adds to the LFO's amount; LFO depth, 0 to 10, the LFO's amount with the wheel down, so it is heard without a wheel; the two add. Voice detune, 0 to 10, each note off its key by a random amount up to 15 cents either way at 10.
* **Modulation:** LFO rate, 0.1 to 20 Hz in equal ratios, shared by every voice; waveform, sine, square, or sample and hold. Frequency modulation, the pitch bent up to 12 semitones either way at 10, by the square of the knob so vibrato sits low on it, into oscillators 1 and 2 or 2 alone, as a switch says; PWM, both pulses' width swung up to 40 percent of the cycle either way; filter, the cutoff moved up to 4 octaves either way. Each depth is at the LFO's full amount, which the Control section sets.
* **Oscillators:** oscillator 1 frequency and oscillator 2 frequency, -24 to 24 semitones, over four octaves; oscillator 2 detune, -50 to 50 cents; sync, off or on, oscillator 2 starting its cycle afresh with each of oscillator 1's; each oscillator's saw and pulse, each off or on; pulse width, both oscillators', a square at 5, narrowing to 5 percent of the cycle at 0 and 95 at 10.
* **Filter:** noise, white, as loud as an oscillator at 10, mixed in at the filter; filter mode, 12 dB or 24 dB; cutoff, 20 Hz at 0 and an octave a step, at A 4; resonance, a Q from 0.5 to 400 in 24 dB, by `0.5 * 800 ^ (x ^ 1.5)`, and from 0.5 to 10 in 12 dB, by `0.5 * 20 ^ (x ^ 1.5)`; envelope modulation, an octave a step; key tracking, off, half, or full.
* **Filter envelope** and **Volume envelope:** attack, decay, and release, 1 ms to 10 s in equal ratios, the decay and release as falls of 60 dB; sustain.

### 7.2. How it is made

* Each oscillator is analog.py's pulse pair, a saw and a pulse from two reads of one saw, running free. The pitch knobs and the detune are functions `x` over any range added into the pitches; the voice detune is the note's random, -1 to 1, through a gain the knob opens, into all four reads alike, so a voice's two oscillators drift together.
* Sync is the wavetable oscillator's hard sync on both of oscillator 2's reads, fed oscillator 1's saw's phase through a gain the switch opens. Both reads reset alike, so the pulse keeps its width under sync.
* The LFO is a sine, a square, and a sample and hold, shared by every voice, a rate law into each, the waveform opening one. A gain per voice carries it, its amplitude the LFO depth's law added to the wheel: the note's modulation wheel comes in by a plain connection into a gain whose amplitude is the wheel depth, then a modulation inside the flow. A gain for each route takes it on by its knob: into oscillator 2's pitches always and through one more gain, the switch opening it, into oscillator 1's; into both second reads' phases; and into the cutoff's sum of octaves.
* The mixer sums each wave its switch has on at half scale, and the noise up to half scale. It feeds both filters; the mode opens one's output.
* 12 dB is the core state-variable low pass (engine/src/modules/filters/filter.rs), clean, after a soft clipper at 4 dB of drive, oversampled twice, for the little saturation of the SEM; 24 dB is the ladder's 24 dB low pass (engine/src/modules/filters/ladder.rs) at no added drive. One sum of octaves from 20 Hz multiplies both cutoffs: the knob, the filter envelope by its amount, the LFO, and the keyboard by half or all of the note's pitch.
* The volume envelope multiplies a gain at -0.5 dB into the voice sum. Both envelopes' decays and releases are exponential.

### 7.3. Measured

At its defaults (both saws, oscillator 2 6 cents up, voice detune 2, the 24 dB filter at cutoff 7 with envelope modulation 3 and full key tracking, the filter envelope 0, 5, 3, 4, the volume envelope 0, 5, 8, 4), C3 for 1.5 s: -21.8 LUFS integrated, true peak -13.1 dBTP; a chord of four notes -15.3 LUFS, peak -3.4 dBTP. The cutoff at C3 rests at 761 Hz, reaches 6089 Hz at the envelope's top, and holds at 1420 Hz on the sustain. A saw alone with the filter open reads -22.9 LUFS, its harmonics falling as 1/n; the pulse at width 5 has every even harmonic 56.8 dB or more below the first; at 1.11, 15 percent, the 6th and 7th fall into the notch at 1 / 0.15. Oscillator 2 alone at 7 semitones reads G3, and synced to oscillator 1, C3; sweeping it from 0 to 24 synced brightens the sound from 345 Hz to 976 Hz at an even loudness. The LFO at rate 5 repeats at 1.414 Hz; frequency modulation at 5 swings A3 from 185 to 261.6 Hz, 3 semitones either way, the square stepping between the two and the sample and hold to a new pitch each 0.71 s; set to oscillator 2, oscillator 1 holds at 220 Hz. With the LFO depth at 0, the wheel depth at 10, and the wheel at half, the same knob swings 1.5 semitones either way. PWM at 10 at the wheel's half swings the second read's phase 0.2 either way. Voice detune at 10 put five notes of A3 at -11.7 to +11.7 cents. The filter envelope's attack at 5 reaches its top at 0.100 s; the volume envelope's release at 7.5 falls 60 dB in 0.94 s against the 1.0 s the law gives. Key tracking takes A 5's cutoff from 2560 Hz, off, to 3620 Hz, half, and 5120 Hz, full. Noise at 10 alone through the open filter reads -23.8 LUFS beside a saw's -24.0. At a cutoff of 502 Hz under A3, 12 dB has the 4th harmonic 19.8 dB below the first and 24 dB 29.9 dB below, at about the same loudness (-22.3 and -23.3 LUFS). Resonance from 0 to 10 raises A3 10.7 LU in 12 dB and 9.6 LU in 24 dB, which changes nothing heard past 6.

### 7.4. Open

* Chosen, not measured from an OB-Xa: the LFO's range of 0.1 to 20 Hz and its depths (12 semitones, 40 percent of the cycle, 4 octaves); the envelopes' 1 ms to 10 s; the cutoff's 20 Hz base and both resonance laws; the 12 dB filter's saturation, a soft clipper at 4 dB; the pulse width's law; the mixer's levels; the voice detune's 15 cents at 10.
* The ladder never whistles on its own, where the OB-Xa's 24 dB filter self-oscillates at full resonance; the 12 dB's Q stops at 10, as the SEM's filter does not whistle either.
* The voice detune is drawn afresh for each note from the note's random, where an OB-Xa's voice keeps its own offset from note to note; with notes going to voices in turn, the effect is near the same.
* The sample and hold steps among values the module draws; how wide an OB-Xa's steps run is not measured.
* Not made: the OB-Xa's split and double modes, unison, glide, and voice count (the patch's), the pitch bend lever's routes, the oscillators' own drift apart from each other, and the master tune.

## 8. Jupiter-8

jupiter8.py, jupiter8.calmflow: the Roland Jupiter-8, its panel's sections as categories, left to right. Knobs are 0 to 10 but for VCO-2's fine tune, -5 to 5.

### 8.1. The panel

* **LFO:** rate, 0.1 to 30 Hz in equal ratios, one LFO shared by every voice; delay time, up to 5 s for the LFO to come in after a key, each voice from its own; waveform, sine, sawtooth (falling), square, or random, a new level at random each cycle.
* **VCO modulator:** LFO mod, the pitch bent up to 12 semitones either way, by the square of the knob so vibrato sits low on it; ENV-1 mod, the pitch raised up to 48 semitones at ENV-1's top, by the square of the knob; destination, VCO-1, VCO-2, or both.
* **VCO-1:** cross mod, VCO-2 as switched bending VCO-1's pitch at audio rate, up to 48 semitones either way at VCO-2's peak, by the square of the knob; range, 16', 8', 4', 2'; waveform, triangle, sawtooth, pulse, square.
* **VCO-2:** sync, off or on, VCO-2 starting its cycle afresh with each of VCO-1's; range, low, 16', 8', 4', 2', low being 7 octaves below 8' and still following the keys; fine tune, 20 cents a step, a semitone either way; waveform, sine, sawtooth, pulse, noise.
* **PWM:** amount, the pulses' width from a square at 0 to 5 percent at 10; source, the LFO swinging it that far and back, ENV-1 narrowing it as it rises, or manual. It moves the pulse of both oscillators; VCO-1's square stays square.
* **Source mixer:** VCO-1 alone at 0, both at full at 5, VCO-2 alone at 10, each falling in a straight line from 5 to its far end.
* **HPF:** cutoff, a one-pole high pass without resonance, 10 Hz at 0, which is off, to 2 kHz at 10 in equal ratios.
* **VCF:** slope, 12 or 24 dB; cutoff, 20 Hz at 0 and an octave a step, at A 4; resonance, a Q from 0.5 to 400, by `0.5 * 800 ^ (x ^ 1.5)`; envelope modulation, an octave a step, and its source, ENV-1 or ENV-2; LFO modulation, up to 4 octaves either way; key follow, the cutoff following the keys fully at 10.
* **VCA:** LFO modulation, tremolo, the loudness swung by half either way at 10 (-6 to +3.5 dB); level, as it comes at 5, twice at 10.
* **ENV-1** and **ENV-2:** attack, 1 ms to 5 s; decay and release, 1 ms to 10 s, as falls of 60 dB; each in equal ratios; sustain; key follow, off or on, on halving the attack, decay, and release two octaves above A 4 and doubling them two below. ENV-2 is the VCA's.

### 8.2. How it is made

* Each VCO is two wavetable oscillators a voice, running free. The first plays the waveform: VCO-1's a table of a triangle and a saw, VCO-2's of a sine and a saw, the waveform's first option stepping to the first frame and the rest to the second. The second is a saw read a width on, by its phase input, taken from the first for the pulse and the square (analog.py's pulse pair): VCO-1's pulse and square, VCO-2's pulse. The PWM reaches the second read only while the pulse is chosen, so the square stays at half. VCO-2's noise is a white noise a voice, its saw and second read closed.
* Sync is the wavetable oscillator's hard sync on both of VCO-2's reads, fed VCO-1's phase output through a gain the switch opens: closed, the sync input rests at 0 and never rises through it. Both reads reset alike, so the pulse keeps its width under sync. On the Jupiter-8 it is VCO-2 that is reset, VCO-1 the master, as Roland's manual for the Jupiter-8 says; and cross mod runs the other way, VCO-2 into VCO-1's frequency. With both, VCO-2 is reset by the oscillator it bends, which makes a cycle: the patch breaks it by delaying the sync connections a sample, so the resets land a sample late, about 21 microseconds at 48 kHz, and both oscillators of every voice run a sample at a time.
* Cross mod is VCO-2 as switched (before the mixer), by a gain the knob's law sets, added into both of VCO-1's pitches in semitones: exponential frequency modulation.
* The VCO modulator is a gain summing the delayed LFO, at a quarter, and ENV-1, each by the square of its knob, into a gain for each oscillator, each opened by the destinations that reach it, into the pitches at 48 semitones a unit.
* The LFO is four oscillators shared by every voice, a sine, a saw (its level inverted to fall), a square, and a sample and hold for random, a rate law into each and one opened by the waveform. Each voice brings it in through a gain its own envelope opens, attack the delay time, as flows\juno106.py does; the PWM takes the LFO undelayed.
* The mixer sums the two VCOs, each at up to half, into the high pass, then into a 12 dB and a 24 dB ladder low pass side by side, the slope opening one; only the one chosen runs. The cutoff is summed in octaves from 20 Hz into both: the knob, the envelope chosen by its amount, the LFO, and the note's pitch by the key follow.
* The VCA is a tremolo gain, its amplitude resting at 1 with the LFO added by up to a half, then a gain ENV-2 multiplies, at -0.8 dB, its level law multiplying.
* Each envelope's key follow is a gain carrying the note's pitch, opened by its switch, into a function `2 ^ (0 - x / 24)` over any range, multiplying the attack, decay, and release: 1 when off or at A 4.

### 8.3. Measured

At its defaults (VCO-1 and VCO-2 sawtooths, VCO-2 7 cents up, mixer 5, VCF 24 dB at 6 with ENV-1 at 3 and key follow 5, ENV-1 0, 5, 3, 4, ENV-2 0, 5, 8, 4), C3 for 1.5 s: -22.3 LUFS integrated, true peak -13.4 dBTP; a chord of four notes -14.6 LUFS, true peak -3.4 dBTP. The cutoff at C3 rests at 1302 Hz held and reaches 5583 Hz at ENV-1's top, 698 Hz after the release. VCO-1's waveforms at C3 read: triangle, odd harmonics only, the 3rd -19.4 dB and the 5th -28.3; sawtooth, the 2nd -6.1 and the 3rd -9.6; square, every even harmonic 57 dB or more below the first. VCO-2's sine has its 3rd harmonic 46.6 dB below the first, its noise a centroid of 5.2 kHz and flatness 0.157. The pulse at PWM 8, 14 percent, puts the 7th harmonic in the notch at 1 / 0.14, 32 dB down; VCO-1's square at PWM 8 is unchanged. The ranges read 65.4, 130.8, 261.6, and 523.3 Hz for VCO-1 at C3; VCO-2's low 1.03 Hz. ENV-1 mod at 10 into VCO-2 takes C3 from 131 to 2101 Hz, 4 octaves; LFO mod at 10 swings C3 from 65.4 to 261.6 Hz at 0.98 Hz, the rate at 4. The LFO rate reads 0.1 Hz at 0 and 30 Hz at 10. VCO-2 synced, its two reads each repeat at VCO-1's pitch with a periodicity of 1.00, and its pulse's partials lie on VCO-1's harmonics, so the pair stays locked under sync; unsynced, the same settings play a harmonic series of their own at VCO-2's pitch. Cross mod swept from 0 to 10 takes the sound from a steady pitch to none, its brightness from 360 to 475 Hz with the cutoff at 9. ENV-2's decay at 7 rests at 0.631 s, with key follow 0.316 s at A 6 and 1.26 s at A 2. Tremolo at 10 moves a single VCO 10.1 dB at the LFO's 1.73 Hz. Eight voices of a held chord render about 2.5 times faster than real time on one core of the workstation.

### 8.4. Open

* Chosen, not measured from a Jupiter-8: the LFO's 0.1 to 30 Hz and its delay's 5 s; the sawtooth falling; the depths of the VCO modulator (12 and 48 semitones) and of cross mod (48 semitones); low's 7 octaves; the HPF's 10 Hz to 2 kHz; the VCF's 20 Hz base, the resonance's law, and the envelope's 10 octaves; the tremolo's half; the envelopes' 1 ms to 5 s and 10 s; key follow's halving each two octaves; the mixer's law and levels.
* Cross mod is exponential, in semitones, so a deep one pulls VCO-1's mean pitch sharp: the sync lead reads C4 plus 7 cents at cross mod 2.5. Whether the Jupiter-8's cross mod is linear or exponential is not settled here.
* The 12 dB slope is the ladder's 12 dB low pass, not measured against a Jupiter-8 filter.
* Not made: the assign modes (solo, unison, poly 1 and 2: the patch's voices, mono, and glide stand in), the arpeggiator, the split and dual keyboard, the bender's VCO and VCF amounts, the LFO trigger, and the oscillators' drift.

## 9. CS-80

cs80.py, cs80.calmflow: the Yamaha CS-80, two whole channels a voice, I and II, each a VCO, a high pass and a low pass in series with the CS-80's envelope of initial and attack levels, and a VCA, mixed; every voice plays both. Its panel's sections are categories, in this order: Touch response, Sub oscillator, Channel I (VCO, VCF, VCA), Channel II (the same), Mixer, Master (with Chorus and tremolo within it), Keyboard scaling, Ring modulator; the order is chosen, as the CS-80's panel stacks its two channels. Knobs are 0 to 10 unless said; brilliances, detune, master resonance, and keyboard scaling are -5 to 5, 0 doing nothing. Labels within a channel begin with its number, "I feet", "II LPF cutoff", so that each host parameter's name is its own.

### 9.1. The panel

* **Touch response:** initial (velocity) brilliance, up to 3 octaves of cutoff at full velocity, and level, a key at the softest up to 24 dB below one at full; after (pressure) brilliance, up to 3 octaves, level, up to 12 dB, pitch, up to 2 semitones up, speed, the sub oscillator up to 8 times quicker, and modulation, the sub oscillator brought in on the pitch up to a semitone either way. Pressure is the key's own (poly aftertouch) and the channel's, summed, whichever the keyboard sends.
* **Sub oscillator:** speed, 0.1 to 50 Hz in equal ratios; function, sine, saw up, saw down, square, random (steps held), noise (random steps smoothed at the speed); delay, up to 3 s for it to come in after a key; VCO, up to 12 semitones either way by the square of the knob, so vibrato sits low on it; VCF, up to 4 octaves either way; VCA, up to 12 dB either way.
* **Mixer:** channel I and channel II volume; detune, channel II against channel I, 5 cents a step, 25 cents either way.
* **Master:** brilliance, every filter's cutoff, half an octave a step; resonance, every filter's Q, multiplied by 2 ^ (value / 2.5), a quarter to 4 times; volume, as it comes at 7, by the square of the knob, +6 dB at 10. **Chorus and tremolo:** off, chorus, or tremolo; speed, 0.2 to 10 Hz; depth, the chorus's swing up to 5 ms either way about 7 ms, or the tremolo's trough, down to silence at 10.
* **Keyboard scaling:** brilliance low and high, the cutoffs below and above C 4, up to 3 octaves either way at C 0 and C 8, growing in a straight line in semitones from C 4; level low and high, the loudness likewise, up to 12 dB.
* **Each channel's VCO:** feet, 16', 8', 4', 2'; PWM, the speed of the sine that swings the pulse's width, 0.1 to 10 Hz, 0 holding it still; PW, the width, a square at 0 and 5 percent at 10; square (the pulse) and sawtooth, each on or off; noise, white, about as loud as the saw at 10; sine, a sine mixed in after the filters, as loud as the saw at 10.
* **Each channel's VCF:** HPF cutoff and LPF cutoff, 20 Hz at 0 and an octave a step, at A 4, following the keys fully; HPF and LPF resonance, a Q from 0.5 to 30 in equal ratios; IL, the initial level, up to 5 octaves below the cutoff; AL, the attack level, up to 5 octaves above it; attack, 1 ms to 3 s; decay and release, 10 ms to 10 s, as falls of 60 dB.
* **Each channel's VCA:** brilliance, the channel's cutoffs, half an octave a step; level; attack, 1 ms to 3 s; decay, 10 ms to 10 s; sustain; release, 10 ms to 10 s.
* **Ring modulator:** speed, 1 to 500 Hz in equal ratios; modulation, the share of the sound ring modulated, none at 0 and all at 10; depth, how far its attack and decay sweep the speed up, 0.6 octaves a step; attack, 1 ms to 3 s; decay, 10 ms to 10 s.
* The ribbon controller is the patch's pitch bend, and portamento the patch's glide; it had eight voices.

### 9.2. How it is made

* Each channel's VCO is analog.py's pulse pair, its second read's phase resting at 0.5 less 0.45 of PW, and moved 0.2 of a cycle either way by the channel's PWM sine, one for every voice, which comes in fully by PWM 0.5. The sine is a one-frame table at the same pitch, into the VCA beside the low pass's output, so it is not filtered. One white noise a voice serves both channels. Feet are the choice's number into each oscillator's pitch, -12 to 24 semitones; detune adds into channel II's.
* The pitch every oscillator shares, the sub oscillator's bend and the pressure's, is summed per voice in a constant, which goes into all six oscillators.
* The VCF is the core state-variable high pass and low pass (engine/src/modules/filters/filter.rs), 12 dB an octave each, in series, both with key tracking 1, so their cutoffs are at A 4 and follow the keys. Both cutoffs are multiplied by one function, `2 ^ x`, a channel's sum in octaves, into which the envelope, the channel's and the master brilliance, velocity, pressure, the sub oscillator, and the keyboard scaling all add.
* The VCF envelope is the CS-80's: from IL below the cutoff it rises to AL above it over the attack, falls to the cutoff over the decay and stays there while the key is held, and returns to IL over the release. It is two envelopes of one attack summed with a constant:

      octaves = -IL + IL * held + AL * peak
      held: attack, then sustain 1, then the release
      peak: attack, then the decay to 0; its release is the decay

  so it starts at -IL, is AL at the attack's top (held and peak both 1), settles at 0, and falls back to -IL as held releases. The CS-80's sustain is no level of its own: the envelope rests at the cutoff the knob sets, and IL and AL are measured from it.
* The VCA is a gain, its amplitude the envelope, the channel's level, and the channel's volume multiplied; velocity, pressure, the sub oscillator, and the keyboard scaling add in its dB. Velocity's level is (velocity - 1) times up to 24 dB, so a key at full velocity is the patch as set and softer ones quieter.
* The sub oscillator is six oscillators for every voice, one a function, the choice opening one gain, so only the one chosen runs. Its speed is a law added into each and a function `2 ^ x` of the pressure multiplying it. Each voice brings it in through a gain its own envelope opens, attack the delay. Pressure into it is the newest voice's, as it is one for every voice.
* Keyboard scaling is two functions of the note's pitch, one rising below C 4 and one above it, each through a gain the knob opens, from -1 to 1.
* The note's outputs are connected to gains, not modulated, as a flow file keeps only connections from the note (N.4).
* After the voice sum, the ring modulator: the summed sound times a sine for every voice, mixed with the sound itself by the modulation knob, and a global envelope that begins on the first key after all are let go, as the CS-80's does, sweeping the sine's speed up by the depth over the attack and down over the decay. Then the chorus and tremolo: a one-copy chorus, mix one half, raised by 1.4; or a gain whose amplitude is 1 - depth / 2 + depth / 2 times a sine, from 1 down to 1 - depth; then the volume.

### 9.3. Measured

* At its defaults (channel I saw, channel II pulse, both 8', LPF 6 with IL 4 and AL 4 and resonance 2, initial brilliance and level 3, detune 1, chorus on), C 3 for 1.5 s at velocity 0.8: -21.6 LUFS integrated, true peak -9.9 dBTP. A chord of four notes, C 3, E 3, G 3, C 4: -15.9 LUFS, true peak -3.4 dBTP.
* The VCF envelope's octaves tapped at its defaults: -1.27 at the key (IL, -2, with velocity's 0.72), 2.72 at 11 ms (AL, 2, and 0.72), 0.72 from 0.5 s, and -1.28 once released.
* Feet at C 3: 65.41, 130.81, 261.63, 523.27 Hz. The saw's harmonics fall as 1 / h (-6.0, -9.6, -12.1 dB at the 2nd to the 4th); the square's even harmonics are 68 dB and more below its first; PW 8, 14 percent, puts the 7th 33.7 dB down, in its notch; the sine's second harmonic is 67.7 dB down. Detune 5 plays A 3 at 25 cents sharp.
* PWM 5 with PW 3: the second read's phase swings 0.165 to 0.565 about 0.365, once a second.
* VCA attack, as analyze measures it: 15 ms at 0, 60 ms at 5, 2.98 s at 10.
* With an envelope standing in for pressure (N.4), each after knob at 10 at full pressure: the pitch 2 semitones up, the cutoff 3 octaves up, the VCA 12.0 dB up, the sub oscillator 2.24 to 17.9 Hz, 8 times.
* The sub oscillator at speed 3 is 0.646 Hz; at VCO 3, ±1.08 semitones; saw up rises, saw down falls, the square holds ±1.08.
* Keyboard scaling at ±5: the cutoffs 3 octaves up at C 0, none at C 4, 3 down at C 8; the level 12 dB down and up.
* Ring modulator at speed 7, 77.5 Hz, all modulation, on A 4: partials at 363.4 and 518.3 Hz, the 440 Hz gone; with depth 5 the sweep reaches 620 Hz at the attack's top, 3 octaves, and settles back at 77.5 Hz within 0.5 s at decay 5.
* Chorus and tremolo at C 3: off -22.4 LUFS and mono; chorus -22.2 LUFS, the sides 4.4 dB below the middle; tremolo at speed 5 and depth 5, 1.41 Hz, its amplitude from 0.5 to 1.
* Cost: eight notes held for 10 s, with a 0.5 s tail, take 3.5 s to render and measure on the workstation, one note 1.37 s; the Juno-106 flow takes 1.60 s and 0.57 s. A voice costs about twice a Juno voice, as it is two channels; the rest is the flow's 90 controls and their laws, the six sub oscillators, and the effects after the voices.

### 9.4. Open

* Chosen, not measured from a CS-80: every law, the ranges of the sub oscillator's and the ring modulator's speeds, the envelope times (10 ms to 10 s for decays and releases follows what is reported of the CS-80; 1 ms to 3 s for attacks is chosen), the octaves a step of IL, AL, and the brilliances, the PWM sine's swing, and the chorus's delay and swing.
* The VCF envelope follows the CS-80V's and Deckard's Dream's account, the sustain the cutoff and the release returning to IL; it has not been measured from a CS-80.
* The ring modulator's depth sweeps the speed, as Sound On Sound's review of the CS-80 has it; its modulation knob is the amount, which some accounts call its depth.
* Pressure: the command line's renderer reads no aftertouch from a MIDI file (cli/src/play.rs reads notes and the pedal only), so the after controls were measured with an envelope modulated into the touch gain in place of pressure, not with pressure itself.
* A flow file loses modulations from the note: `modulate "note" "velocity" "g" dB -- -6 0` on a gain in a flow, `save-flow`, then `insert-flow` into a new patch, and `show` lists no connection from the note. Connections from the note are kept, so the flow connects the note to gains and modulates from those.
* The after modulation knob, bringing the sub oscillator onto the pitch by pressure, is added: the CS-80's pressure reaches the sub oscillator's depth as well as its speed, by accounts of it, but its panel has no knob of that name.
* Not made: the initial pitch bend (a velocity-set slide up into the note), the soft saturation of the filters when driven, each channel's own touch response, the sub oscillator's per-channel switches, the memory presets, and the keyboard scaling per channel (one scaling serves both).
* The sub oscillator is one for every voice, so pressure on one key quickens it for all, by the newest key's pressure.
* A choice per voice runs every option (docs/engine/flows.md, section 11); the CS-80's switches are all global here, so options not chosen stand still.

## 10. ARP Odyssey

odyssey.py, odyssey.calmflow: the ARP Odyssey, its panel's sections as categories, left to right. Sliders are 0 to 10, but for the oscillators' coarse and fine, which are in semitones.

### 10.1. The panel

* **LFO:** speed, 0.2 to 20 Hz in equal ratios, shared by every voice; its sine and its square both reach the destinations below, and its square's rise clocks the sample and hold and repeats the envelopes.
* **Sample and hold:** a mixer of VCO-1, its saw or square by a switch, and the noise, each 0 to 10; the trigger, LFO or keyboard; lag, from sharp steps to a time constant of 0.32 s.
* **VCO-1:** coarse, three octaves either way, a slider and not stepped; fine, a semitone either way; keyboard, on or drone (from A 4, whatever the key); FM by the LFO, sine or square by a switch, up to an octave either way by the square of the slider; FM by the sample and hold or the ADSR, by a switch, up to three octaves by the square of the slider; pulse width, a square at 0 to 5 percent at 10; PWM by the LFO's sine or the ADSR, up to 40 percent of the cycle.
* **VCO-2:** as VCO-1, and sync, VCO-2 restarting its cycle with each of VCO-1's.
* **Mixer:** the noise generator, white or pink, for the mixer and the sample and hold alike; noise or ring mod by a switch, and its level; VCO-1 saw or square, and its level; VCO-2 saw or square, and its level.
* **HPF:** cutoff, a one-pole high pass without resonance, 16 Hz at 0 to 16 kHz at 10 in equal ratios.
* **VCF:** type, rev 1 (a two-pole low pass, 12 dB an octave) or rev 3 (the four-pole ladder, 24 dB an octave); cutoff, 20 Hz at 0 and an octave a step; resonance; keyboard CV, the cutoff following the keys fully at 10; modulation by the sample and hold or the LFO's sine, up to 4 octaves either way; envelope, the ADSR or the AR, up to 10 octaves.
* **AR envelope:** attack, 2 ms to 5 s; release, 10 ms to 10 s, a fall of 60 dB.
* **ADSR envelope:** attack, 2 ms to 5 s; decay and release, 10 ms to 10 s, falls of 60 dB; sustain.
* **Envelope trigger:** keyboard, or LFO repeat, the LFO's square opening both envelopes' gates while the key is held.
* **VCA:** envelope, AR or ADSR; gain, opening the VCA whatever the envelope, the envelope filling what is left to full.

### 10.2. How it is made

* Each oscillator is analog.py's pulse pair, a saw and a pulse from two reads of one saw, running free. The pulse width rests the second read's phase at 0.5 less 0.45 times the slider, and the PWM adds up to 0.4 of a cycle either way.
* Each oscillator's pitch takes, by adding, its coarse and fine, the key's pitch taken away at drone, and each FM by a gain whose amplitude is the slider's law. The FM and PWM sources are chosen by gains their switch's options open. Sync is a gain from VCO-1's saw's phase into VCO-2's two reads' sync inputs, set hard, opened by the switch.
* The LFO is three global VA oscillators at one speed, a sine, a square, and a saw, running free from one start, so they keep in step: the square rises as the saw falls back. The saw is not on the panel: brought to a phase of 0 to 1, it moves the sample and hold's phase input, which takes a value where the phase passes its cycle's start, so the hold is clocked by the square's rise. At the keyboard trigger the saw's gain is closed, and the hold, set to retrigger at every note, takes a value at each key. The hold takes its input in each voice, a mixer of VCO-1 and the noise; the lag is a one-pole low pass after it, its cutoff 1 / (2 pi tau).
* The ring modulator is a gain of VCO-2's pulse, its amplitude multiplied by VCO-1's pulse: the product of the two squares, as their pulse widths have them. The ring and noise reach the mixer at 0.55 and 0.6 of the slider, pink noise at 1.5 times white, so each at 10 is about as loud as a saw at 10 (within 0.2 LU). The mixer sums at half, so two oscillators well up meet the rev 3 ladder's saturation.
* The VCF is two filters side by side, the state-variable low pass (rev 1) and the ladder's 24 dB low pass (rev 3), the type opening one. Their cutoffs are summed in octaves by one function `2 ^ x` multiplying both, resting at 20 Hz: the slider, the keyboard (the note's pitch over 12 times the slider's share), the modulation by its gain, and the envelope by its gain add into x. The resonance is a Q by `0.5 * 800 ^ (x ^ 1.5)` on rev 3, as the other ladder flows have it, and `0.7 * 40 ^ (x ^ 1.5)` on rev 1, which rings more gently.
* Both envelopes have exponential decays and releases. Their gates hear a summing constant: 1 at the keyboard trigger; at LFO repeat 0.5 and half the square, 1 while it is high and 0 while low. The gate is the key held and this open, together.
* The VCA's amplitude rests at 0 and adds the gain slider's share and the chosen envelope's level, times one less the gain's share. A gain at the end sets the level, 2.5 dB up.

### 10.3. Measured

At its defaults (VCO-1 saw at 10, VCF rev 3 at 6 with keyboard 5 and the ADSR at 3, ADSR 0, 5, 7, 4), C3 for 1.5 s, mono: -21.8 LUFS integrated, true peak -14.0 dBTP; the cutoff 3.0 kHz held, 5.6 kHz at the envelope's top. Both oscillators and the noise at 10 with the resonance at 7, C2 then C4: -14.6 LUFS, true peak -4.0 dBTP; every source, the cutoff, the resonance, and the VCA gain at 10: -2.5 dBTP.

* The LFO reads 0.2, 2, and 20 Hz at 0, 5, and 10; at 4, 1.26 Hz, the square high over the first half of each cycle and the saw rising from -1 over the whole, the sine rising through 0 at the start.
* The sample and hold at LFO 5 holds each value for 0.5 s, new values at 0.5, 1, 1.5 s; at the keyboard trigger it holds one value a note, a new one at each key. Its lag at 10 rises to 63 percent of a step in 0.32 s.
* VCO-1's coarse at 12 reads C4, 261.63 Hz; fine at 1, 138.59 Hz; drone, 440.01 Hz at any key. VCO-2 alone at coarse 7 reads G3, 196.00 Hz; synced, C3, 130.81 Hz, its third, sixth, ninth, and twelfth harmonics lifted (-4.7, -10.6, -14.0, -16.6 dB against a saw's -9.5, -15.4, -19, -21.5).
* The square at pulse width 0 has every even harmonic 68 dB or more below the first; at 8, 14 percent, the 7th falls into the notch at 1 / 0.14, -28 dB.
* FM by the LFO at 10 swings 65.4 to 261.6 Hz at C3, an octave either way; by the square at 5, 110 and 155.6 Hz, 3 semitones either way. FM by the ADSR at 10 reaches 1051 Hz at its top, 36 semitones, and 563 Hz at the sustain of 0.7.
* PWM by the LFO at 10 swings the second read's phase from 0.1 to 0.9, the width 10 to 90 percent; by the ADSR from 0.5 to 0.1 at its top.
* The ring modulator with VCO-2 7.3 semitones up reads no steady pitch (periodicity 0.83), -20.6 LUFS against the saw's -20.3 at the same slider; white and pink noise -20.7.
* The HPF at 5, 506 Hz, takes C3 down 6.5 dB, its second harmonic 0.7 dB below the first. The resonance at 7 with the cutoff at 650 Hz lifts the fifth harmonic 4.8 dB above the first on rev 3, to -0.1 dB on rev 1.
* At LFO repeat with LFO 4, the ADSR opens every 0.79 s, as the sample and hold takes its values, falling through its release over the square's low half.
* The AR's release at 2 falls 60 dB in 40 ms; its attack at 3, 21 ms, peaks 45 ms after the onset.

### 10.4. Open

* The Odyssey was duophonic, its two oscillators split between the lowest and highest keys held; here both oscillators play on every voice. Set the patch to mono to play it as one; two-key splits are not made.
* The laws of the sliders are chosen, not measured from an Odyssey: the envelopes' times (2 ms to 5 s, 10 ms to 10 s), the FM depths (an octave by the LFO, three by the hold or the ADSR, each by the square of the slider), the PWM's 40 percent, the coarse's three octaves, the lag's 0.32 s, the HPF's 16 Hz to 16 kHz, the VCF's cutoff, resonance, and amounts. The LFO's 0.2 to 20 Hz is the range the brief gives, not a published figure checked.
* Rev 1's filter is the clean state-variable low pass, not a model of ARP's 4023; it does not saturate. Neither filter oscillates on its own at 10: the ladder's Q is held short of it.
* The pulse width and the PWM together can carry the second read past the cycle's end, where the width wraps round from 5 to 95 percent rather than closing to silence, as the Odyssey's did.
* The VCA's gain sounds only while a voice does: the drone holds no voice open with no key, as the Odyssey's did.
* The noise generator's white or pink switch is under the Mixer, as the brief puts the noise there; on the panel it sits beside the sample and hold.
* Each first note draws the same first held value, as the sample and hold's random streams are seeded by the voice.
* Not made: the proportional pitch control pads (the patch's pitch bend bends both oscillators), the audio input, VCO-2's square as the sample and hold mixer's second source on some revisions, and the keyboard transpose switch.

## 11. SH-101

sh101.py, sh101.calmflow: the Roland SH-101, its panel's sections as categories, left to right. Sliders are 0 to 10.

### 11.1. The panel

* **Modulator:** rate, 0.1 to 30 Hz in equal ratios, one for the whole instrument; waveform, triangle, square, random (a new step each cycle), or noise.
* **VCO:** modulation, the modulator bending the pitch up to 12 semitones either way, by the square of the slider so vibrato sits low on it; range, 16', 8', 4', 2'; pulse width, from a square at 0 to 5 percent at 10; PW source, LFO (the modulator swings the width that far and back), manual (the slider sets it), or envelope (the envelope narrows it that far at its top).
* **Source mixer:** pulse, sawtooth, sub osc, and noise, each 0 to 10; sub osc type, a square 1 octave down, a square 2 octaves down, or a pulse a quarter of its cycle wide 2 octaves down.
* **VCF:** frequency, 20 Hz at 0 and an octave a step; resonance, a Q from 0.5 to 400, by `0.5 * 800 ^ (x ^ 1.5)`, the bass beneath the peak thinning as it rises; envelope, up to 10 octaves; modulation, the modulator moving the cutoff up to 4 octaves either way; keyboard, the cutoff following the keys fully at 10.
* **VCA:** env or gate.
* **Envelope:** trigger, gate and trigger (every key starts it, legato or not), LFO (the modulator's square starts it at each rise while a key is held), or gate (only a key after every key was let go starts it); A, 1.5 ms to 4 s; D and R, 2 ms to 10 s, as falls of 60 dB; S.

The flow's description says how to set the patch: mono, with glide, the glide the portamento, glide by time 0 for none.

### 11.2. How it is made

* The VCO is a saw and a pulse from analog.py's pulse pair; the sub is a wavetable oscillator of two frames read by instant step, a square and a quarter-cycle pulse (1.5 for a quarter, -0.5 for the rest, so it has no offset), resting 24 semitones down, the first type adding 12 back and the third moving to the second frame. Range is the choice's number into the pitch of all three, -12 at 16' to 24 at 2'. All run free.
* The mixer is a gain a source, each slider a straight line to full: the pulse, the saw, and the sub each at the saw's level at 10, and the noise, white, as loud as the saw by its peak.
* The modulator is a triangle, a square, and a sample and hold for all voices, each at the rate's law, and a white noise; the waveform choice opens one gain each into a sum, which every destination hears.
* The pulse width's narrowing, 0 to 1, is the modulator brought to 0 to 1, or 1 by hand, or the envelope's level, as the PW source opens one, times the slider, moving the second read's phase from 0.5 to 0.05, as the Juno-106's does.
* The VCF is the ladder's 24 dB low pass (engine/src/modules/filters/ladder.rs), clean at no drive; its cutoff summed in octaves from 20 Hz, as the Juno-106's. The ladder module keeps its passband at 0 dB whatever the Q, where a ladder's falls by 1 / (1 + k) as its feedback k rises; a gain after it, by a function of the resonance slider, takes half of that fall in dB, from where it is at the slider's 0: 4.0 dB at 5 and 4.8 at 10.
* The envelope is two envelopes alike, their times from the same sliders: one retriggering at every note and on a legato move (`retrigger on glide`), one at the first note only. Gate and trigger hears the first; LFO and gate hear the second, so a legato key does not restart it. Both follow one gate: 1 for gate and trigger and gate, and for LFO the modulator's square, high half of each cycle, whatever the waveform choice, so the envelope opens at each rise and releases at each fall while a key is held.
* The VCA's two shapes are a dry wet of the envelope heard and a gate (2 ms in, 5 ms out), the choice opening one.

### 11.3. Measured

At its defaults (saw 10, VCF 6 with envelope 4 and keyboard 5, A 0, D 5, S 6, R 3, gate and trigger), C3 for 1.5 s, mono: -19.8 LUFS integrated, true peak -12.6 dBTP; the cutoff 3.68 kHz held, 11.2 kHz at the envelope's top. The resonance from 0 to 10 in steps of 2.5 reads -19.8, -21.3, -22.6, -22.1, and -21.6 LUFS, the peak from -12.6 to -12.0 dBTP. A loud note, pulse, saw, sub, and noise at 10, VCF 6, resonance 10, peaks at -9.2 dBTP at C1, -6.1 at C3, and -5.2 at C5; with the resonance at 0 and the VCF at 10, and no noise, -9.5, -7.6, and -6.4.

Range plays C3 at 65.41, 130.81, 261.63, and 523.26 Hz. The sub at C4: 1 octave down at 130.81 Hz, its even harmonics 73 dB and more below its first; 2 octaves down at 65.40 Hz; the narrow pulse with every fourth harmonic 67 dB below the first and the 2nd at -3.0 dB. The pulse at width 0, a square, has every even harmonic 73 dB or more below the first; at 8, 14 percent, the 7th falls into the notch at 1 / 0.14, -34.4 dB. PW source LFO at the slider's 10 swings the second read's phase from 0.05 to 0.5; envelope, held at sustain 0.6, holds it at 0.23.

With the keyboard at 0, the cutoff is 20 Hz at frequency 0, 640 Hz at 5, and 20.5 kHz at 10; with the keyboard at 10 and frequency 5, 190 Hz at C3 and 761 Hz at C5, two octaves. The rate at 7 runs at 5.42 Hz and at 10 at 30 Hz. VCO modulation at 10 bends C3 from 65.4 to 261.6 Hz. The envelope's times at the sliders' 0 and 10: attack 1.5 ms and 4 s, decay and release 2 ms and 10 s. Noise alone at 10 through the default filter reads -26.2 LUFS.

The trigger, three keys, C3 and then E3 played legato and C4 after a gap, decay 0.06 s and sustain 0: gate and trigger starts the envelope at each of the three; gate at C3 and C4 only, the mean level over the legato pair half of gate and trigger's; LFO at its rises, at 1.73 Hz, from a key held.

### 11.4. Open

* The envelope's and the modulator's ranges are those Roland gave for the SH-101 as recalled, not checked against the owner's manual. Chosen, not measured from an SH-101: the VCF's frequency, resonance, envelope, and modulation laws (the Juno-106's), the share of the ladder's passband fall the resonance takes, the VCO modulation's depth, the pulse width's 5 percent at 10, and the mixer's levels.
* The ladder never whistles on its own: at resonance 10 it rings long, but does not sound without a source, as the 101's does.
* The random waveform's steps are drawn by a sample and hold of its own, not by sampling the noise; the noise waveform is white noise, unfiltered.
* The VCA is the envelope or the gate only; the 101's VCA has no level slider, and its volume is the patch's.
* The sub's table is named "sine", the new oscillator's table name, as the flow cannot yet name a table it draws.
* Not made: the arpeggiator and sequencer, the bender and its VCO, VCF, and LFO amounts (the patch's bend range bends the pitch), the external clock and CV inputs, the portamento switch's auto (the patch's glide always off is the nearest), and the key transpose.
