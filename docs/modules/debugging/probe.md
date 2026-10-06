# Probe

## 1. What it is

A module that passes its signal through untouched and tells the player what it heard, spoken by the controller: a value, a mean, a range, a peak or RMS level, a note, or a frequency, once, every interval, or at each opening of a trigger. It is for finding out what a patch is doing without having to hear it: how loud a sound is, how far an LFO reaches, what pitch a signal carries. It is the only module in the debugging category. Code: `Probe` in engine/src/modules/probe.rs; the controller's speech in controller/CalmSynth/Readings.cs.

How a reporting module's readings are gathered by the engine, stamped, filtered for the latest note, and carried to the controller is docs/engine/reports.md.

## 2. Ports and settings

* audio in: two channels, taken straight (docs/engine/graph.md), so a modulator connected to it is heard in its own units, not mapped by a modulation.
* trigger: a gate, mono, rest 0. Used only where when is "at trigger".
* audio out: the input, to the bit.
* reads: value, mean, range, peak, RMS, note, or frequency (section 3.2). Default value.
* when: once, every interval, or at trigger. Default once.
* windup: seconds from the note before it first tells, and before a trigger is heard; 0 or more, default 0.5.
* interval: seconds between tellings, and the window each sums up; at least 0.001, default 1.
* voices: latest note or every voice. Default latest note.

Voicing follow by default. Inserted into a path of sound (`ModuleSpec::threaded`), a new probe reads peak.

## 3. How it works

### 3.1. When it tells

Its clock starts at each note its voice is given; a global probe's at each key pressed. Counting samples from there:

* once: tells at the windup, summing up the interval before it, or as much of it as there has been since the note. Then never again until the next note.
* every interval: the same at the windup, then every interval after, each telling summing up the interval since the last.
* at trigger: from the windup on, tells at each opening of its trigger, summing up everything since the last telling (the first from the windup).

Per voice, it tells either of the note most lately pressed only or of every voice; the filtering is the engine's. It holds no voice, and a global probe says nothing while no voice sounds. Each voice keeps up to four tellings between spans; more in one span are dropped.

### 3.2. What it tells

Over the window, per channel, it keeps the count, sum, sum of squares (in 64 bits), lowest, highest, largest size, and last sample.

* value: the last sample.
* mean: sum / count.
* range: lowest and highest, two numbers.
* peak: the largest |sample|. The controller says it in dB.
* RMS: sqrt(sum of squares / count). The controller says it in dB.
* note: the last sample, taken as semitones from the A at 440 Hz, as the note module's pitch output gives it. The probe does not detect pitch; it reads a signal that carries one.
* frequency: the last sample, as hertz.

A summary over a window with anything infinite or not a number in it is not a number; value, note, and frequency are the last sample as it is.

### 3.3. How the controller speaks it

Readings arriving together are spoken as one line a probe, the latest of each of its voices, joined by semicolons:

* Numbers to four significant figures, whole from 10,000 up, "not finite" for no number.
* Peak and RMS in dB to a tenth, "silence" for 0.
* Note as the nearest note, middle C as C4, sharps in words, and cents off it: "A4 plus 12 cents", "C sharp 5".
* Frequency as "440 Hz"; range as "from -0.5 to 0.5".
* "left 0.25, right 0.5" where the two channels differ.
* ", voice 3" after each where it tells of every voice.
* The probe's name goes first only where another probe reads the same way, so one probe alone is heard as just its numbers: "cutoff, 2300 Hz". Where a probe of the same name reads the same way in another instance, the instance's name goes first too: "Lead, probe 1, -6.0 dB".

## 4. Tests

testing/tests/probe.rs: the sound through untouched to the bit; once at the windup after the note; every interval summing the interval before; the first window's mean counted back as far as the note; peak and RMS of a sine; a summary over what is not finite not a number; at a trigger from the windup on; latest note against every voice; a global probe without a voice and silent while none sounds; the same readings to the bit in any blocks and among 2 to 8 shards, on threads or in turn. controller/CalmSynth.Tests/CalmSynthTests.cs holds the speech.

## 5. Open

* A history of readings, to arrow through in the tree, is not built.
* Readings dropped for lack of room are counted by the engine but the count does not reach the controller.
