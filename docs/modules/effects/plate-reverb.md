# Plate reverb

## 1. What it is

A reverb, Serum's Plate as its code builds it (reference/serum-reverb.md, section 3): each side through a high shelf and a low shelf, three allpasses whose lengths a slow LFO sweeps, and a short line back into the other side's input, so the two sides ring through each other. The Serum import makes Serum's reverb in its Plate mode with it. A new one is a small, bright plate at a quarter wet. Its short name is "plate".

Code: engine/src/modules/reverb.rs (`PlateReverb`) over dsp/src/plate.rs (`Plate`).

## 2. Ports

Inputs, each one channel, what is connected adding:

* audio.
* size: seconds, rests at 0.06, held to 1: the middle left allpass's length. The left's others are 8 and 4 semitones' worth shorter (a factor of 2^(-8/12) and 2^(-4/12)), the right's 10, 6, and 2, and the long lines 7 and 5 longer. Serum's knob is the period of the note 30 - 60 k, 21.6 ms at 0 and 692 ms at full.
* decay: seconds, rests at 2, held to 200: the time to fall 60 dB in a line as long, in milliseconds, as the long line reads in samples (section 3). Serum's knob is the period of the note -120 k, 0.122 s at 0 and 125 s at full.
* low cut: hertz, rests at 90; low cut gain: dB, rests at 0, a low shelf of Q 0.3. Serum's knob is 90 + 270 k Hz and -24 k^2 dB.
* high cut: hertz, rests at 3,330; high cut gain: dB, rests at -6, a high shelf of Q 0.3. Serum's knob is 3,330 - 1,000 k^2 Hz and -24 k^2 dB.
* rate: hertz, rests at 0.5: the LFO. Serum's Spin Rate is 2 k.
* depth: seconds, rests at 0.0005, held to 0.01: how far the LFO swings each length either way. Serum's Spin Depth is 0.002 k.
* dry, wet: plain multipliers, rest at 1 and 0.25.

No settings. Output: audio. Voicing: global.

## 3. How it works

As reference/serum-reverb.md, section 3, has it. The allpasses' lengths are milliseconds at any rate. The long lines are Serum's: handed milliseconds, read as samples at 44.1 kHz, so a few milliseconds long, scaled by the rate here so the plate sounds the same at any rate; the loop's gain is worked out from the same number, so the loop decays faster than the decay says, as Serum's does. Each length glides toward where it is heading by 1/3001 a sample at 44.1 kHz, in single precision rounding toward zero as Serum's arithmetic does, so the lengths stop where Serum's stop, a fraction of a sample short; before the first sample they are set where such a glide from nothing stops, as Serum's are after a preset loads. The LFO's phase rounds so too.

```text
x = low shelf(high shelf(in + back from the other side))
x = three allpasses of 0.625, each length glided toward size 2^(-offset/12) +- depth sin(2 pi (phase - i/14))
back to the other side = clamp(long line(x, m) 10^(-3 m / decay in ms), -1, 1)
out = dry in + wet x
```

## 4. Tests

* dsp/src/plate.rs: a glide stops where Serum's did, to 2e-4 ms, and where 200,000 steps of it from nothing do, to the bit; the first sound out is the input times -0.625^3; a tail at a decay of 8 s outlasts one at 0.5 s by over 20 dB; finite at every extreme; a long line read a few ten-millionths of a sample behind its start, which added to the line's 280,608 samples rounds to the length in single precision, reads its start rather than past its end (two Serum presets' plates panicked so).
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum: run over Serum's own dry sound, it gives Serum's wet 51 to 69 dB under it with the LFO standing (reference/serum-reverb.md, section 3). Imported, 80 presets with the Plate went from a median of 7.7 to 5.5 dB heard of Serum, 58 better and 11 worse.

## 5. Open

* Serum's LFO runs while its effects are awake and stops while they sleep after a silence, so its phase at a note depends on what was played before; here it starts at 0 when the module is made. With the LFO running, a comparison with serum-host is apart by where the two phases stand.
