# Gain

## 1. What it is

Multiplies the sound by two parameters, an amplitude and a level in dB:

```text
out = sound * amplitude * 10^(dB / 20)
```

The amplitude is a plain multiplier that can rest at 0, silence, which no number of dB can, so it is where an envelope goes: what is connected to it multiplies it unless the patch says otherwise, so an envelope connected there shapes the sound. The dB are where a player says how loud: what is connected adds, in dB, so a modulation from -6 to 6 dB does what a player expects.

The summed voices, where every patch's voices end (docs/modules/core/), have the same ports and the same arithmetic in the code.

Its short name is "gain". A new one has amplitude 1 and 0 dB, which leaves the sound as it is, to the bit.

Code: engine/src/modules.rs (`Gain`).

## 2. Ports and settings

Inputs:

* audio.
* amplitude: a plain multiplier, rests at 1, what is connected multiplies; a new modulation runs from 1 to 2, a nudge is 0.1, a host's automation reaches 0 to 2.
* dB: rests at 0, what is connected adds, in dB. Named for its unit, so no unit is said after its value. A new modulation runs -6 to 6, a nudge is 1, a host's automation reaches -60 to 24.

No settings. Output: audio. Voicing: follows its inputs.

## 3. How it works

The dB input is an input in dB (`Input::decibels`, map `Map::Decibels`; docs/engine/modulation.md): as a pitch's sum is in semitones and its module is given hertz, the sum of the rest and what adds is in dB and the module is given the gain they are. So what adds, adds dB, and what multiplies the dB input scales the gain, down to silence: connecting something to multiply the dB does what connecting it to the amplitude does. The engine takes the map once a span where nothing adds and the rest is still, and the reference scheduler sample by sample, to the same bits.

The gain of dB is `decibels::gain` in dsp/src/decibels.rs: 10^(dB / 20) by the pitch code's exp2, quick and the same on every machine, exactly 1 at 0 dB, within 2e-7 of the library's, and held at 200 dB either way so that no number of dB makes an infinite gain.

Each sample: out = sound * amplitude * gain, on both channels.

## 4. Measured

The sprawl stress patch, 16 voices of eight saws through 60 gains and 60 pans, 971 modules: about 1 ns a sample for each module that does next to nothing, for each voice. With the dB mapped by the engine, sprawl measured within what two runs of one build differ by against the gain before it had dB (docs/engine/performance.md).

## 5. Tests

* testing/tests/signals.rs: an envelope connected to a gain multiplies it; a sine adding -6 to 6 dB while an envelope multiplies the amplitude, and an envelope multiplying the dB themselves, each to the bit; what multiplies dB scales the gain they are.
* testing/tests/rests.rs: a gain's dB are heard on top of its amplitude, half at -20 dB a twentieth; dB set while playing move evenly in dB, -10 dB halfway to -20, the same in blocks of any size and as the reference.
* dsp/src/decibels.rs: 0 dB is exactly 1 and 6 dB near 2; within the library's power; far beyond its range, held and finite.
