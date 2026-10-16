# Classic FM kit

## 1. What it is

A DX7-style FM synthesizer in one module, under its own laws or the DX7's (section 4). Under its own, the kit has a chosen number of operators; each reads a wave (a sine or one of the TX81Z's eight) at a ratio of the note or at a fixed frequency, and sends its output either into the phase of an operator below it or to the kit's output. Any operator may have feedback, from itself or from any other operator. There are no fixed algorithms: the destination and feedback settings express every DX7 algorithm's modulation paths, and each operator's own phase input and output reach whatever the settings do not.

Engine name "classic FM kit", key "classic fm", short name "FM", category kits. Code: engine/src/modules/fm.rs. Per voice. A new kit is two operators as a stack (operator 2 feeding operator 1, operator 1 to the output), both at an index of 1.

A kit is one module, not a patch of oscillators, so that nothing is on a cycle. Operators wired as separate modules would put every feedback loop on a cycle, and a module on a cycle runs a sample at a time at 50 to 70 ns a sample a voice (docs/engine/planning.md); inside the kit the operators run top down in one loop and feedback is a one-sample history, at about 3 ns an operator a sample.

## 2. Ports and settings

Operators are numbered from 1 as the player sees them. Every operator's ports and settings are in a category named "operator N", which the tree shows as one node (docs/controller/tree.md). The module's own pitch, audio output, "operators", and "retrigger" sit at the module's level.

### 2.1. Module ports

* **pitch**, semitones from the note, rest 0, key tracking 1 (not a setting: an operator that should ignore the keyboard is set fixed instead). Two channels.
* **trigger**, a gate, rest 0, what is connected adds; second of the inputs, so that it keeps its number whatever the operators. Used only where the retrigger is every trigger (docs/engine/voices.md, section 6.3).
* **audio** (output): every operator whose destination is the output, added.

### 2.2. Each operator's ports

All parameters add.

* **operator N ratio**, in times the pitch's frequency, range 0 to 16, rest 1. Used unless the operator is fixed.
* **operator N frequency**, in hertz, rest 440. Used when the operator is fixed.
* **operator N index**, range 0 to 20, rest 1. The amplitude of the operator's output: where it feeds another operator, the peak phase deviation in radians (the modulation index of the literature, so 1 gives about two significant sidebands either side; 2 pi is one whole cycle of deviation); where it feeds the output, the gain, 1 being full scale. "Index" rather than "level" because a level reads as decibels and shares typeahead letters with other ports. For patches, the convention is an index resting at 0 and an envelope adding to it (docs/principles.md). Randomize draws it from 0 to 4 (docs/engine/randomize.md, section 3).
* **operator N feedback**, in radians, range 0 to 10, rest 0: how much of the feedback source's signal goes into this operator's phase. Randomize draws it from 0 to 1.5.
* **operator N phase**, in cycles, two channels, rest 0: anything connected here is phase modulation from outside the kit.
* **operator N** (output): the operator's output after its index, whatever its destination.

### 2.3. Settings

* **laws**: free (the default), everything below; or DX7, section 4. Choosing DX7 makes six operators, and leaves only each operator's wave among the settings below, and grit.
* **grit**, a switch, under the DX7's laws only: the Mark I's grit (section 4.6). Off for a new kit; on in the DX7 flow, and so in every voice imported.
* **operators**, a whole number from 1; more than 1024 is refused, as a guard against a slip of the keyboard. Growing adds operators as a stack, each new one feeding the one below it at an index of 1. Shrinking moves any "feedback from" that named a lost operator back to the operator itself, and is refused while a port that would go is connected.
* **retrigger**: free running, every note (the default), first note, or every trigger, as the oscillators have it. Restarting zeroes every phase and the feedback history; under the DX7's laws, a trigger begins the note again as a key does, envelopes and all.
* **operator N fixed**, a switch: ratio mode (off) or fixed frequency (on).
* **operator N destination**: "output", or any operator below N. Every non-feedback path on the DX7 runs from a higher-numbered operator to a lower one, so this covers every algorithm's modulation paths except those where one operator modulates two (algorithms 19 and 20 among them); for those, use a second operator with the same ratio and index, or connect the operator's output onward.
* **operator N feedback from**: "itself", or any other operator, above or below. This makes the DX7's odd algorithms plain: algorithm 4 is a chain 6, 5, 4 with operator 6 fed back from operator 4; algorithm 6 is 6, 5 with 6 fed back from 5. On the DX7 every algorithm has exactly one feedback path; here every operator may have one.
* **operator N wave**: sine, sine squared, half sine, half sine squared, double sine, double sine squared, double bumps, double bumps squared (section 3.2).

Envelopes are outside the kit, one per operator connected to its index. The DX7's rate and level scaling are whatever is connected to those envelopes.

### 2.4. Inserted free

A kit inserted free of anything, as a modulator (`ModuleSpec::freed`, docs/controller/tree.md), is made with every operator fixed at 2 Hz times its ratio and never restarting.

## 3. How it works

### 3.1. The loop

Per sample, per channel, with n operators numbered 0 to n-1 in code:

```
fed[0..n] = 0
sum = 0
for k from n-1 down to 0:
    f = fixed[k] ? frequency[k] : pitch_hz * ratio[k]
    s = feedback_from[k]
    radians = fed[k] + feedback[k] * 0.5 * (last[s] + before[s])
    cycles  = radians / (2 pi) + phase_input[k]
    y = wave[k](phase[k] + cycles) * index[k]
    phase[k] += f / sample_rate
    out[k] = y
    if destination[k] is operator j (j < k): fed[j] += y
    else: sum += y
before = last
last = out
audio = sum
```

* An operator reads its wave where its phase is and then steps on, as the VA oscillator does, so one operator at an index of 1 is the VA sine to the bit.
* The feedback source's last two outputs are averaged, as the DX7 did, which keeps high feedback civil. Feedback is of the source's output after its index, so an operator at an index of 0 feeds nothing back, and what an operator hears of itself is its feedback times its index: a modulator at an index of 3.5 with a feedback of 1.5 is fed back about 5 radians, which is noise, where a saw-like tone wants about 1 to 1.5 in all, a feedback near 0.35. As its index falls, so does its feedback, which suits a pluck.
* Phases are 64-bit fixed-point (dsp/src/oscillator.rs, `Phase`, `sin_of_phase`).
* Where the pitch and every phase input are alike on both channels to the bit, and so is the state, the left is computed once and copied to the right; otherwise each channel has its own phases and history.
* State (phases, two samples of history, scratch) is boxes sized by the operator count, allocated when the module is built and declared in its memory.

### 3.2. The waves

The TX81Z's eight, from memory of that instrument and not checked against a reference. With s(p) the sine at phase p, and "first half" meaning the first half of the cycle:

* sine: s(p)
* sine squared: s(p) * |s(p)|
* half sine: s(p) in the first half, 0 in the second
* half sine squared: s(p)^2 in the first half, 0 in the second
* double sine: s(2p) in the first half, 0 in the second
* double sine squared: s(2p) * |s(2p)| in the first half, 0 in the second
* double bumps: |s(2p)| in the first half, 0 in the second
* double bumps squared: s(2p)^2 in the first half, 0 in the second

### 3.3. The one trap

Connecting one of the kit's operator outputs into one of its own phase inputs is a connection from the module to itself: a cycle. The planner then runs the kit a sample at a time, at the cycle's price, and asks for the connection to be delayed. It works, but routing within the kit is free only when the destination and feedback settings do it. Connections between two kits, or from a kit to anything else, are chunked as usual while they go one way.

## 4. The DX7's laws

With laws DX7 the kit is a Yamaha DX7 voice: six operators in one of its 32 algorithms, each with the DX7's envelope, output level, keyboard scaling, velocity, and frequency, and its pitch envelope, every one in the DX7's own numbers, 0 to 99 and the like, as the DX7's panel and voice data have them. The laws are ported from Dexed's msfa engine and its Mark I core (engine/src/modules/dx7.rs; CREDITS.md, section 5), integer as they are there, so that a level or a time is the DX7's to the step; only the sine and the gain between two of the envelope's steps are floating point, and with grit (section 4.6) not even those. The DX7's numbers are the inputs, not natural units (docs/principles.md), because each law is a table or a sum of whole numbers on them: a level in decibels would have to be rounded back to its step to give the same sound. The DX7 flow (flows/README.md, section 2) shows them as the panel does and says what each is in natural units.

The DX7's LFO is one for the whole instrument, so it is a module of its own, the DX7 LFO (engine/src/modules/modulators/dx7_lfo.rs), global by its nature, whose wave and fade come into the kit.

### 4.1. Ports

The pitch, every operator's five ports, and the outputs are as in section 2; under the DX7's laws each operator's ratio, frequency, index, and feedback are not used, and its phase is. Then, each a whole number heard at once when set (`Input::steps`), a nudge a step, its range the DX7's:

* **Each operator, in its category "operator N":** oscillator mode (0 ratio, 1 fixed), frequency coarse (0 to 31), frequency fine (0 to 99), detune (-7 to 7), EG rate 1 to 4 and EG level 1 to 4 (0 to 99), break point (0 to 99, A-1 to C8), left curve and right curve (0 to 3: -LIN, -EXP, +EXP, +LIN), left depth and right depth (0 to 99), rate scaling (0 to 7), output level (0 to 99), velocity sensitivity (0 to 7), amplitude modulation sensitivity (0 to 3). They rest at the DX7's initial voice: rates 99, levels 99, 99, 99, 0, break point 39 (C3), coarse 1, and output level 99 for operator 1 and 0 for the rest.
* **The voice's:** algorithm (1 to 32, rest 1), feedback (0 to 7), oscillator key sync (0 or 1, rest 1); in "pitch EG", pitch EG rate 1 to 4 (rest 99) and level 1 to 4 (rest 50); in "LFO", LFO and LFO fade (the DX7 LFO's wave, -1 to 1, and fade, 0 to 1, taken straight, resting at 0), LFO pitch modulation depth and LFO amplitude modulation depth (0 to 99), LFO pitch modulation sensitivity (0 to 7, rest 3); in "modulation wheel" and "aftertouch", each its range (0 to 99, rest 0) and whether it reaches pitch, amplitude, and EG bias (0 or 1). On the DX7 the controllers belong to the instrument, not the voice; here they are the kit's, and its wheel and aftertouch are the note's (engine/src/modules/core/note.rs).

The kit's pitch input carries the DX7's transpose: the key the scaling hears is the pitch at the note's first sample, to the nearest semitone, so a transpose by the pitch moves the scaling as the DX7's moves the keyboard.

### 4.2. A block

Every 64 samples from the note's start, at any sample rate (Dexed's block, its rates scaled by 44.1 kHz over the rate), each input is read at that sample, rounded, and held to its range, and, as msfa's `Dx7Note::compute` does:

```
key, velocity = at the note's start (velocity as MIDI's 0 to 127)
for each operator:
    scaling  = scale_level(key, break point, depths, curves)       output level steps
    outlevel = max(0, min(127, scale_output_level(output level) + scaling) * 32
                      + scale_velocity(velocity, sensitivity))      steps of 0.0235 dB
    envelope steps once (section 4.3), with rate scaling scale_rate(key, rate scaling)
    level -= Dexed's amplitude modulation law, where the sensitivity is above 0
    attenuation = 16384 - level / 2^14                              1024 a doubling
    amplitude goes from the last block's attenuation to this one's in equal steps of
        decibels over the block's 64 samples:  2^(2 - attenuation / 1024)
    ratio mode:  frequency = pitch * 2^((ratio_octaves(coarse, fine) + pitch modulation) / 2^24
                                        + detune_octaves(log2 pitch, detune))
    fixed:       frequency = 2^(fixed_octaves(coarse, fine, detune) / 2^24) hertz
pitch modulation = pitch envelope + the LFO by its depth, delay, and sensitivity, or what the
                   controllers assigned to pitch give if more, as Dexed has it
```

The tables (output level below 20, velocity, exponential scaling, pitch envelope rates and levels, coarse ratios, the LFO's speeds, the sensitivities) and the sums are msfa's, which Dexed's authors measured from DX7s: the detune law, about a cent a step at A 440 and more in the bass, and the LFO's speeds, among them.

### 4.3. The envelope

msfa's: a level in 2^24ths of a doubling, stepped once a block towards each segment's target, `((scale_output_level(L) >> 1) << 6) + outlevel - 4256` (at least 16) shifted up 16 bits. The rate is `qrate = (rate * 41 >> 6) + rate scaling` (at most 63), and a step `(4 + (qrate & 3)) << (8 + (qrate >> 2))`, scaled to the sample rate. Falling, the level drops by the step; rising, it first jumps to 1716 (about 50 dB down) and then rises by the step times `17 - level` in whole doublings, so an attack slows as it nears the top, as the DX7's does. A segment whose target is where the level is, or an attack to level 0, takes a time of its own by its rate (Dexed's table measured from two TF1s; an attack a twentieth of it). Rates 1 to 3 run while the key is held, rate 4 after; letting go starts segment 4 from wherever the level is. The pitch envelope is msfa's too: straight in octaves, from level 4, its rates a table times `64 * 2^24 / (21.3 * rate)`.

### 4.4. Routing and feedback

An algorithm is msfa's table of six operators' buses, read from operator 6 down: an operator writes its bus, replacing or adding, and one that reads a bus is fed by every operator in it. This gives each operator the set it feeds, so operator 6 of algorithm 19 feeds both 5 and 4, which the free laws cannot. Within a sample the operators run from 6 to 1 as in section 3.1, and an operator's output is in cycles of phase where it feeds another (an amplitude of 2, an operator at full, swings the phase two cycles, an index of 4 pi). The carriers are added and halved: one at the top of its envelope at output level 99 is full scale, and Dexed plays the same an eighth as loud, -18 dB.

Feedback is the feedback operator's own last two outputs, averaged, into its phase: `(y0 + y1) * 2^-(9 - feedback)` cycles, nothing at 0. As Dexed's Mark I core has it, algorithms 4 and 6 feed back from the operator below (operator 4 into 6, and 5 into 6), round a loop, and they and algorithm 32 are two halvings quieter.

An operator heard at neither end of a block (an attenuation above 16284) gives nothing, as the Mark I core leaves it. A voice sounds on after its key while a carrier's envelope has not reached level 4, or holds a level 4 above 0, as an organ's does.

### 4.5. Measured

Against Dexed's own code: the laws in testing/tests/dx7.rs (section 6) are Dexed's to the step over grids of their arguments; a voice made to reach most of them (three pairs, feedback, velocity, every curve of scaling, rate scaling, detune, a ratio of a half, a pitch envelope, a delayed sine LFO on pitch and amplitude) plays within 0.04 dB of Dexed in every 50 ms at three keys and velocities, with grit and without. Every voice of a DX7 factory bank (ROM1A) and of Dexed's own first bank, played at C3 for 2 s of 3 by Dexed's msfa engine with its Mark I core compiled from its source and by the kit, is a median of 0.1 dB heard apart with grit (`differ`, docs/cli/analysis.md), the mean 0.3 and the worst 3.6 (SAW EM UP, 3.6 without it too), where the clean sine is a median of 0.7, the mean 1.2, and the worst 5.2; every one levels within 0.1 LU. Against Dexed's VST2 (0.9.4, by `dexed-host`, docs/cli/import-dx7.md, section 3), the factory bank's 32 voices at C3 are a median of 0.3 dB heard apart with grit and 0.8 without, all but TRAIN within 1.9 with it and 4.3 without; TRAIN's 9.5 is a tremolo whose speed law Dexed changed after 0.9.4. With grit the initial voice's harmonics above the first are 84.8 dB down, where Dexed's are 84.9 and the clean sine's 144.

### 4.6. Grit

The DX7 Mark I's chips work the sine as a logarithm and an exponential, in whole numbers, and Dexed's Mark I core (source/engine/EngineMkI.cpp) does the same; with grit the kit works it as that core does, every operator in 2^24ths of a cycle:

    phase    the operator's phase's top 24 bits, plus what feeds it, whole
    log      sinLog[top 12 bits of phase]          a quarter wave of 1024 points of -1024 log2(sin), the sign the fourth bit
    e        log + attenuation                      attenuation in 1024ths of a doubling, 16 bits
    y        (4096 + sinExp[(e & 1023) ^ 1023]) >> (e >> 10), times 2^13, negative (-y - 1) times 2^13
    sinExp[i] = round((2^(i / 1024) - 1) 4096)

So the phase is read to 12 bits, the sine to about 13, and the level to a 1024th of a doubling. The attenuation goes from one block's to the next in whole steps, (to - from + 32) >> 6 a sample, an attenuation of nothing at a block's start taken as silence; feedback is the source's last two outputs added and shifted down, kept only while the operator fed back is heard; in algorithms 4 and 6 with feedback and operator 6 heard, the operators on its loop play at the block's attenuation, unstepped, heard or not, as the core's fb3 and fb2 do. What the carriers add is made 16-bit as Dexed makes each voice, (sum >> 4) >> 9 over 32768, a sum far below the 16 bits giving the top as Dexed's does, and brought up eight times to the kit's level. A wave other than the sine is the wave times the attenuation's level, cut to a whole number toward nothing. The phases' steps are the kit's own, not Dexed's frequency table, so the kit and Dexed part in the last bits of a frequency and a sample is seldom the same; what is heard, the grit's floor 60 to 90 dB down and its aliasing, is Dexed's.

## 5. Cost

About 3 ns an operator a sample: an eight-operator kit is near 0.1 percent of a core a voice, sixteen voices about 2 percent.

Under the DX7's laws the block's work is once every 64 samples, and an operator heard at neither end of a block costs only its phase. Sixteen voices of six operators all sounding (algorithm 32), held, by the profile example (docs/cli/commands.md, section 12) on a machine busy with other builds: a median of 6 to 7 percent of a block's time, against 11 for a free kit of six; the DX7's initial voice, one operator sounding, 5. The figures are rough for the noise; they say the DX7's laws cost no more than the free kit's. Grit costs nothing more: ROM1A's E.ORGAN 1 imported (algorithm 32, the DX7 flow, sixteen voices held), three runs each, a median of 7.5 to 7.6 percent with grit and 8.1 to 8.3 without, the table and a shift being cheaper than the sine.

## 6. Tests

testing/tests/fm.rs:

* One operator at an index of 1 is the VA sine within 1e-6.
* A carrier at 480 Hz under a modulator at three times it, index 1: the carrier at J0(1), the first sidebands at J1(1), the second at J2(1), each within 0.01.
* A fixed operator plays the same bits at any key.
* Self feedback of 1 bends a sine toward a saw (a second harmonic within 10 dB) and stays within 1.
* Feedback from the carrier into the top of three (algorithm 4) is finite and differs from no feedback.
* A modulator inside the kit at an index of 2 pi equals a sine oscillator outside it into the carrier's phase input, within 1e-3.
* The operators setting grows and shrinks the ports and settings, with names and categories; destination refuses an operator above; feedback from a lost operator returns to itself; shrinking is refused while connected.
* A kit whose "operator 1 feedback from" names operator 3 saves and loads to the same file and bits (the patch file puts such a choice off to a second pass, docs/files/patchfile.md).
* A kit of three with feedback across operators, an LFO on an index, and an outside modulator on a phase gives the same bits in any blocks and as the reference scheduler.

testing/tests/dx7.rs, the DX7's laws:

* Velocity, rate, and level scaling, the output level table, the frequencies by ratio, fixed, and detune, the LFO's sine table, six envelopes, two pitch envelopes, the LFO's every wave at four speeds and five delays synced and not, and the pitch and amplitude modulations over grids, each to the checksum Dexed's own code gives over the same grid (made by compiling Dexed's msfa source with a harness that runs them).
* Every algorithm routes as the DX7's diagrams: algorithm 1's two stacks, 4's loop, 19's and 22's operator feeding two and three, 32's six carriers; each feeds only downwards and has a carrier. Feedback halves a step, and is quieter in 4, 6, and 32.
* The voice of section 4.5 within 0.1 dB of Dexed in every 50 ms, at C3 velocity 100, C5 velocity 40, and C1 velocity 127, with grit and without.
* The Mark I's sine is Dexed's to the bit over a grid of 2.6 million phases and attenuations, by the checksum Dexed's compiled mkiSin gives, and at four values; Dexed's 16-bit output at its steps, its top, and its overflow either way; with grit every sample a whole 16-bit step, and its floor on the initial voice 60 to 90 dB below the clean sine.
* The initial voice is a sine at full scale and at 440 Hz; an output level step is three quarters of a decibel.
* Three overlapping notes give the same bits in any blocks, and silence to the bit once every envelope has ended, with grit and without.

The random patches add kits of one to three operators, and the DX7's initial voice with a modulator and a DX7 LFO on its pitch, with grit or without (docs/testing.md), and testing/tests/allocation.rs holds the kit, under both laws, to its declared memory.

## 7. Open

* The eight waves are as remembered, not checked against a TX81Z reference.
* Whether a kit should hold its own envelopes, for the DX7's rate and level scaling, outside the DX7's laws.
* Under the DX7's laws a fixed operator ignores the pitch input, and so the pitch wheel, where the DX7 bends it.
