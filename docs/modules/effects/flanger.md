# Flanger

## 1. What it is

One copy of the sound, delayed by a short time swinging slowly about its delay, fed back into itself and mixed with the sound. The feedback's sign chooses which harmonics of the swept comb ring. For a flange that stands still at a pitch, the comb's flange form (in the filters).

Code: engine/src/modules/delays.rs (Flanger, over SwingVoice, which the chorus shares), and dsp/src/line.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **rate**, Hz, multiplies. Default 0.2.
* **delay**, milliseconds, adds. Default 2.
* **depth**, milliseconds, adds. Default 1.5. The delay swings from delay - depth to delay + depth, held from 0 to 25 ms (and so at least one sample).
* **feedback**, adds, held from -0.95 to 0.95. Default 0.5.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.

No settings. It follows what feeds it. Latency 0.

## 3. How it works

The chorus's swing (docs/modules/effects/chorus.md, section 3) with one copy and no rate spread, its line keeping 25 ms, and what it reads fed back:

```
push(x[c] + feedback * wet_before[c])
wet[c] = read((delay + depth sin(2 pi (phase - c / 4))) ms)     the right a quarter cycle behind
out[c] = x[c] (1 - m) + wet[c] m
```

## 4. Tests

testing/tests/effects.rs, `a_chorus_or_flanger_mixed_to_nothing_is_the_sound`, to the bit.
