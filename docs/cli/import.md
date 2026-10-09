# Importing Serum presets

`calmsynth import <preset.fxp> -o <file>` makes a CalmSynth patch from a Serum 1 preset. The serum crate reads the preset as Serum does (reference/serum-preset.md) and writes a batch of the command line's own edits, which is carried out on the starting patch; the batch and a report are kept beside the patch. Each part of Serum is made as CalmSynth's nearest module, in Serum's names, and where there is no match yet the report says what stands in for it or what is left out.

Code: serum/src/import.rs (the voice, the mod matrix, the knobs), import/filter.rs, import/lfo.rs, import/effects.rs; cli/src/main.rs, `import_serum`.

## 1. What is made

* Osc A and Osc B: wavetable oscillators, per voice, with the preset's table (carried in it, among Serum's own under Documents\Xfer\Serum Presets\Tables, or at the path it names), Serum's unison (spread mode spaced, as Serum spreads its copies), and a gain and a pan each ("Osc A volume", "Osc A pan").
* Noise: a sampler looping the noise's sample, carried in the preset or under Serum Presets\Noises; an AIFF is made a WAV first.
* Sub: a VA oscillator of the sub's shape, a gain and a pan.
* Filter: what each oscillator sends through it ("Filter input"), the filter as made for its type (import/filter.rs), and where the mix is less than full a crossfade of what went in and what came out ("Filter mix"). What is not sent goes to the voice sum as it is.
* Env 1, and Env 2 and Env 3 where a slot uses them: envelopes. Env 1 multiplies the voice sum's amplitude.
* LFO n, where a slot uses it: an MSEG of its points, ranging 0 to 1, each segment straight or the MSEG's curved one at the halfway Serum's curve gives, its lengths the LFO's cycle at 120 BPM with tempo sync on, or in hertz where the LFO is free; oneshot where Serum's is an envelope, and started at each note where Serum's is triggered.
* The macros a slot uses, by Serum's names for them; the mod wheel, aftertouch, poly aftertouch, and pitch bend as macros 5 to 8, which CalmSynth's note does not give; velocity and the key from the note; NoteOn Alt. as an alternator; Fixed as a constant.
* The effects Serum has on, after the voice sum in the rack's order, then "Master volume".

## 2. Units

Every rest is set in natural units from Serum's knob by Serum's own curve: the formulas below where they are exact, and elsewhere what Serum shows for the knob (serum/src/displays.rs, read from the host's display at steps of 0.01, between which it is taken in a straight line).

```text
oscillator, noise volume   dB = 40 log10 k
master volume              dB = 60 log10 k
envelope times             seconds = 32 k^5
filter cutoff              Hz = 8.1758 * 2^(11.4 k), at most 22,050
effects filter cutoff      Hz = 8.1758 * 2^(10.666 k)
octave, semitone           steps: round(8 k) - 4 octaves, round(24 k) - 12 semitones
fine, coarse               -1 to 1, -64 to 64 semitones
unison detune              semitones to the outermost copy = k^2.5 * 48 * the oscillator's range word
free LFO rate              Hz = 100 k^4
```

Measured against Serum through the harness (section 4) and fitted where a formula was not found:

* Env 1 to 3: every sustain is k^2 (Env 2 at 0.5 holds 0.250, at 0.25 0.0625); the times as above; each stage's curve is the exponential of the LFOs' segments, h(c) = (1 - c)^2.5 / (c^2.5 + (1 - c)^2.5): an attack's level halfway is 1 - h(c), a decay's or release's level left halfway h(c). Within 0.25 dB heard of Serum.
* The sub's level is linear in its knob, dB = 20 log10 k - 3.64; the noise's is the oscillators' and 0.85 dB louder. The noise's pitch, not following the key: 96 semitones over the knob's upper half, 384 over its lower.
* The unison: Serum's copies are Vital's sides, placed by Serum's mode (linear, super, exp, inv, random; reference/serum-preset.md, section 2.11) as the wavetable oscillator's detune law, with Serum's blend law (docs/modules/oscillators/wavetable.md, section 3.4): two to seven copies within 0.1 LU of Serum at every blend, and every mode within 0.02 to 0.24 dB heard at 4, 7, and 16 copies. The detune, 200 k^2.5 cents to the outermost copy at the default range, read from a sine's copies in the spectrum, the same at every key.
* A unison with random phase cannot be matched note for note, as each copy starts where chance puts it: compare with the random phase at 0 in both, as the harness does, to see what the import gets wrong.
* Serum's MG Low 6, 12, 18, and 24 are the linear Moog ladder, read from their responses with every harmonic at one level played at C1: four one-poles, the feedback k = 4 r of the resonance r, the output from the first, second, third, or fourth stage, the passband falling as 1 / (1 + k) (6.4, 10.3, 13.1 dB at r = 0.3, 0.6, 0.9, and 1 + 4r predicts 6.8, 10.6, 13.2), and above the cutoff the same at every resonance. CalmSynth's ladder is that loop, its Q (1 + k) / (4 - k) and its passband put back by 1 + k, so the import sets Q = (1 + 4r) / (4 - 4r) and takes 20 log10(1 + 4r) dB off before it: within 0.3 to 0.84 dB heard and 0.5 LU of Serum at every resonance measured, nothing fitted.
* The state-variable filters' resonance as a Q and a level into the filter, fitted at 11 points: within 0.2 to 0.5 dB heard to 70 percent; the band pass by its own points, gaining as it rings. The warp mode is its index over 23: Serum's list has an empty 24th entry.
* Serum's Peak 12 and 24 are a bell, y = x + k (A^2 - 1) v1 with k = 1 / (Q A), the EQ band's (docs/modules/filters/eq.md): its gain and Q at each resonance fitted with every harmonic at one level, within 0.05 dB at every harmonic to 90 percent (a broad cut of 6 dB at no resonance, +12.4 dB at Q 2.05 at 60 percent, +39 dB at full), the level before it falling as the state-variable filters' does. Peak 24 is the same once it resonates and cuts 12 dB at none. Within 0.15 to 0.3 dB heard of Serum on a saw.
* FM from the other oscillator or the noise: the source's own sound into the oscillator's phase, whatever its level, 60 k^4 radians, phase modulation, read on a sine carrier from its first sideband against itself, the same with the source two octaves down or one up. FM from the sub is frequency modulation, its index doubling for each octave the sub goes down: a deviation of 129 k^4 times the carrier's frequency, made as phase modulation by the sub's integral, a hidden "Sub FM" oscillator at the sub's pitch (a sine a quarter cycle behind for the sub's sine, a triangle for its square); within 0.3 dB heard at 0.2 of the knob and 3 to 9 dB apart from 0.3, where no depth of it comes nearer than 5.5 dB and exponential FM is worse. Where Serum's source is off, there is no FM.
* The master tune, 128 (k - 0.5) semitones as the coarse pitch, onto both oscillators and the sub. A modulated LFO rate is the MSEG's speed, by the ratio of the cycle at rest to the cycle at the knob.
* The noise's one-shot and key tracking and mono, from the block of flags whose place moved with the version (reference/serum-preset.md, section 2.11), and glide, 8 k^5 seconds. The noise tracked plays 128 (k - 0.5) + (key - 72) semitones from the sample as recorded.
* The Hyper, CalmSynth's chorus fitted at two mixes within 2 to 3 dB heard, a gain after it bringing the level up as Serum's does (Serum adds its copies to the sound); its Dimension, the mid delayed and turned over into the side, 20.9 ms at size 0 to 7.3 at full, at 0.65 times the mix: within 0.3 dB heard.
* The reverb, read from Serum's impulse response, a click carried as an embedded one-shot noise, over a grid of its size and decay: CalmSynth's reverb's decay and top decay set to the nearest of Serum's decay at 500 Hz, 4 kHz, and 8 kHz (within about 12 percent in every band to a decay of 0.4; past 0.5 Serum damps its top harder than the top decay reaches), the high cut both a damping (at full the tail 35 percent shorter at 500 Hz than at its default) and a shelf from 1.5 kHz (-20 dB at full, +3 at none), and CalmSynth's size from Serum's, so that a small room answers by 5 ms. The wet is no crossfade: the tail comes in as sin^2(pi w / 2) and the dry stays whole to a quarter and is gone at full, with the reverb's own direct tap, the sound turned over at 0.19, in it. A reverb whose wet rests at 0 and that no slot moves is not made: a quarter of those in the presets.
* Two reverbs' tails share no fine structure, so the region measure puts CalmSynth's reverb 4 to 5 dB from itself a little changed. By the energy in octave bands over 50 ms frames, whose floor is about 2 dB, the import's impulse response is 3.3 to 4.3 dB from Serum's, its lows dying sooner: Serum's decay at 125 Hz is 1.4 times its decay at 500, and CalmSynth's the same.
* The multiband compressor, fitted at full mix on a pluck, within 0.2 to 0.9 dB heard.
* Serum's mix of an effect, measured from a click through its delay and its reverb, is no crossfade: the wet comes in as s = sin^2(pi w / 2) and the dry goes as 1 - s^2 (at half, the dry 0.75 and the wet 0.5). The delay, distortion, compressor, and effects filter are mixed so after them; the flanger, phaser, and chorus keep their own mix, not yet measured. At exactly 1 Serum's delay passes the dry whole again, which is not made.
* The delay: each repeat the feedback's gain under the last (0.4 makes each 8 dB under), each side's time times its offset, 0.5 + k, and a free time of 500 k^4 ms (Serum shows a millisecond more); within 0.5 to 2 dB heard on a pluck at every wet, feedback, offset, and free time tried. Its band filter shapes the first echo too, where the echo's filters are in its loop alone (4.2 dB heard at a narrow band), and its ping-pong is not like the echo's cross (6.8 dB): Serum's gives the left one echo and the right the next, at full level whatever the feedback, and its later repeats come at a period not yet read.
* The envelopes' hold, 32 k^5 seconds, a stage CalmSynth's envelope now has (docs/modules/modulators/envelope.md).
* The warps, each the amount of CalmSynth's nearest warp heard closest to Serum's at points of a saw at C3: Bend + as the squeeze and Bend - as the formant warp, within 0.15 to 1.25 dB heard; PWM as the pulse width, within 0.9 to 1.9 dB, Serum's least amounts at CalmSynth's 0.45 as its pulse width adds a click where Serum's does not; sync within 0.2 to 2 dB to half way and 6 to 7 dB past three quarters, Serum's restarts not CalmSynth's. Bend +/- and the asymmetric warps are played as the squeeze unmeasured.
* The distortion, CalmSynth's soft clipper, its drive and a gain after it fitted at full mix at drives 0.25, 0.5, and 1 within 0.1 to 1.3 dB heard: Serum's soft clip barely drives below half way and its tube far harder; the other modes take the nearer of the two.
* The filter's drive: on the MG ladders, CalmSynth's ladder drive for the saturation, none to half way, 10 dB at three quarters and 14 at full, and a gain after for the level Serum's drive adds, 7.85 dB at a quarter to 22 at full, fitted on a saw at C2 within 0.07 to 0.53 dB heard at every drive; on the state-variable filters and the peaks, a gain after alone, 18 dB at full, Serum's saturation near the top not made (2.6 dB heard at full).
* A modulated synced LFO rate holds each step of its staircase, as Serum does, through a map of step lookup: a rate between two steps took a speed between them, a fifth of an octave off.
* The level: 13.7 dB on the master volume brings the init patch to Serum's loudness, the voice sum resting at a quarter.

## 3. Modulation as Serum makes it

Serum adds a slot to the knob it modulates, in the knob's 0 to 1, and only then turns the knob into units by its curve (reference/serum-preset.md, section 2.1). So a modulated parameter is made as a map, "<parameter> knob": its input rests at the knob's value, every slot from a source adds to its input in the knob's terms (amount times output, from 0, or bipolar centred on the knob, from minus half that to half that, measured), and its entries are the curve, 33 points in a straight line between, or one a step where the knob is stepped; its output adds onto the target input, which rests at 0 and at what other parameters give it. A cutoff swept by an envelope therefore moves evenly in octaves, as Serum's does. An aux source multiplies the slot's minimum and maximum, by 1 less itself where the aux is inverted. A slot whose destination is not made, or whose source is not, is left out and said.

## 4. Measuring an import

serum-host plays a preset through Serum itself, each note twice and the second kept, as Serum's effects sleep after a silence and the first sound that wakes them is lost (a delay at full wet passes none of the first note): `serum-host render <preset.fxp> <out.wav> <key> <velocity> <held> <tail>`, at 44.1 kHz and 120 BPM. `calmsynth --patch <file> compare --against <out.wav> --notes "C3:2 _:2" --velocity 0.787` plays the import at the same note (velocity 100 of 127) and says where the two differ. Give the preset's macros with `--macro`, as the report says them: a patch file does not keep a macro's value.

## 5. Open

* Serum's two-filter blends (LP, PP, PN, and the like) are made as their first filter. Their second comes in with Fil Var: none at 0 or 1, strongest at a half, where PN's notch is at 0.77 times the cutoff, and at a quarter and three quarters a weaker one far below and far above; PP at a half is two bells in a row, about 6 dB more. Its law is not yet read.
* Not yet measured against Serum: the MG ladders' drive, the state-variable filters past 70 percent resonance, the asymmetric and mirrored warps, and most effects' parameters past their mix; the distortion's gain after it is fitted at full mix and applies at every mix;
* Sync past three quarters, FM of a saw by a saw (4.5 dB heard), the reverb's lows and its size past 0.45 (and Serum's own at 0.6 and more, which stays silent through the first sounds after a silence, so that serum-host's one note hears none of it), FM from the sub past 0.25 of the warp knob (section 2), the reverb's character, and the Hyper are the widest of what is measured.
* Not yet made: an LFO's smoothing, rise, and delay, Serum's AM and RM warps, remap, flip and mirror, the filters' variation and stereo, the formant, comb, and scream filters, chaos and the note-on randoms, and the remap curves.
* A patch file does not keep a macro's value, so an import opens with its macros at 0 where Serum's preset had them turned: a starting value for a macro is Rory's to decide.
