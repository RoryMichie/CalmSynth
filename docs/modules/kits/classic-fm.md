# Classic FM kit

## 1. What it is

A DX7-style FM synthesizer in one module. The kit has a chosen number of operators; each reads a wave (a sine or one of the TX81Z's eight) at a ratio of the note or at a fixed frequency, and sends its output either into the phase of an operator below it or to the kit's output. Any operator may have feedback, from itself or from any other operator. There are no fixed algorithms: the destination and feedback settings express every DX7 algorithm's modulation paths, and each operator's own phase input and output reach whatever the settings do not.

Engine name "classic FM kit", key "classic fm", short name "FM", category kits. Code: engine/src/modules/fm.rs. Per voice. A new kit is two operators as a stack (operator 2 feeding operator 1, operator 1 to the output), both at an index of 1.

A kit is one module, not a patch of oscillators, so that nothing is on a cycle. Operators wired as separate modules would put every feedback loop on a cycle, and a module on a cycle runs a sample at a time at 50 to 70 ns a sample a voice (docs/engine/planning.md); inside the kit the operators run top down in one loop and feedback is a one-sample history, at about 3 ns an operator a sample.

## 2. Ports and settings

Operators are numbered from 1 as the player sees them. Every operator's ports and settings are in a category named "operator N", which the tree shows as one node (docs/controller/tree.md). The module's own pitch, audio output, "operators", and "retrigger" sit at the module's level.

### 2.1. Module ports

* **pitch**, semitones from the note, rest 0, key tracking 1 (not a setting: an operator that should ignore the keyboard is set fixed instead). Two channels.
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

* **operators**, a whole number from 1; more than 1024 is refused, as a guard against a slip of the keyboard. Growing adds operators as a stack, each new one feeding the one below it at an index of 1. Shrinking moves any "feedback from" that named a lost operator back to the operator itself, and is refused while a port that would go is connected.
* **retrigger**: free running, every note (the default), or first note, as the oscillators have it. Restarting zeroes every phase and the feedback history.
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

## 4. Cost

About 3 ns an operator a sample: an eight-operator kit is near 0.1 percent of a core a voice, sixteen voices about 2 percent.

## 5. Tests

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

The random patches add kits of one to three operators (docs/testing.md), and testing/tests/allocation.rs holds the kit to its declared memory through the kinds list.

## 6. Open

* The eight waves are as remembered, not checked against a TX81Z reference.
* Whether a kit should hold its own envelopes, for the DX7's rate scaling, or whether an envelope kit is a better home for that.
