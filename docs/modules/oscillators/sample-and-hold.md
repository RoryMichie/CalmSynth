# Sample and hold

## 1. What it is

An oscillator whose wave is a value held until the next is taken, frequency times a second. The value is drawn at random from -1 to 1, or taken from its input for sound. Slow and random, it is the stepped, wandering modulation of analogue synthesizers; put into a path of sound, it brings the sound's sample rate down. It does not glide from one value to the next.

Code: engine/src/modules/noise.rs (SampleAndHold), its random numbers from engine/src/modules/random.rs. Short name "S&H"; it is an oscillator.

## 2. Ports and settings

### 2.1. Inputs

* **pitch**, semitones, stereo, resting at 0; used only with a key tracking above 0. As the VA oscillator's pitch (docs/modules/oscillators/va.md): from the note with a key tracking of 1, from 440 Hz with 0.
* **phase**, cycles, stereo, resting at 0, what is connected adds. A value is taken where the phase, this offset added, passes the start of its cycle, either way, so moving the phase takes one early or late.
* **frequency**, hertz, stereo, resting at 2; used only with a key tracking of 0. What is connected adds. A host's automation reaches 0 to 100. A negative frequency counts backwards and takes values as often.
* **audio**, stereo; used, and shown, only with the source input.
* **trigger**, a gate, rests at 0, what is connected adds. Used only where the retrigger is every trigger (docs/engine/voices.md, section 6.3).

### 2.2. Output

* **audio**, sound, from -1 to 1 for the random source. A patch saved when this output was called "random" still loads (patchfile's RENAMED_PORTS).

### 2.3. Settings

* **source**: random, or input. Default random.
* **key tracking**, a number from 0 to 1. Default 0. At 0 the frequency sets the rate and the module is global; above 0 the pitch sets it and the module is per voice.
* **retrigger**: free running, every note, first note (a note played after silence), or every trigger, whenever the trigger input opens and never for a note. Default free running. A restart sets the count back to the start of the cycle and takes a value at once: a fresh draw, or what the input hears at the next sample.
* **stereo**, a switch. Default off. With the random source, on gives each channel draws of its own; off, both share one stream. The input is held channel by channel either way.

### 2.4. As made

A new one is random values at 2 Hz that notes do not disturb: key tracking 0, retrigger free running, stereo off. Inserted free, it is the same. Inserted into a path of sound, between two modules or before one (ModuleSpec::threaded), it comes with source input at 8000 Hz, key tracking 0, so that it is heard at once for what it does: the sound brought down to 8 kHz. It then plays per voice, as what feeds it does.

## 3. How it works

The phase counts as the oscillators' do, a 64-bit fixed-point cycle (dsp/src/oscillator.rs, step_of and offset_of). Each sample, for each channel:

```
phase = phase + step(hertz / sample rate)
read  = phase + offset(phase input)
moved = read - last read                  (signed, wrapping)
passed = (moved > 0 and read < last read) or (moved < 0 and read > last read)
if passed (or a restart is pending, for the input):
    held = random ? draw() : input at this sample
out = held
```

The first sample after the voice is made, and after a restart, only sets where counting starts from, and passes nothing.

Random draws come from streams of each voice's own, seeded by its number, by SplitMix64 and xorshift64 (docs/modules/oscillators/noise.md, section 3.1). The voice draws its first value when it is made.

The two channels are worked sample by sample together, not a channel at a time. With stereo off, both share one stream; were the channels worked in turn with their frequencies apart, what each drew would depend on how the host cut its blocks. Where both channels pass the start at the same sample, they take the one value. Where the two sides are alike in every bit, inputs and state, the left is worked alone and copied.

## 4. Tests

* testing/tests/noise.rs: 100 Hz at 48 kHz takes a new value every 480 samples (within one) and none between, all within -1 to 1; -100 Hz as often; at 1 Hz, every note draws at the second note, first note and free running do not.
* testing/tests/logic.rs: with the source input at 1000 Hz, a value every 48 samples, each the input's at that sample; with key tracking 1, 44 values in a tenth of a second at A 440 and twice as many an octave up; the output is sound named "audio"; inserted between an oscillator and a gain it takes the source input, connects in and out, and is per voice; a patch whose output was "random" still loads.
* The stress test of extreme values sweeps one at a megahertz, and it stays finite (docs/testing.md).
