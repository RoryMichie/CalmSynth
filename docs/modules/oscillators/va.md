# VA oscillator

## 1. What it is

The basic oscillator: a sine, triangle, saw, or square, swinging from -1 to 1. The same module serves as a sound and as an LFO; inserted on its own it is a sound that follows the keys, and inserted free of anything ("free VA1") it is a 2 Hz LFO with no key tracking, running free, for all voices. Its short name is "VA", so modules are named "VA1", "VA2".

Code: engine/src/modules.rs (`Oscillator`, `OscillatorVoice`), over dsp/src/oscillator.rs.

## 2. Ports and settings

Settings:

* shape: sine, triangle, saw, or square. Sine to begin with.
* edge smoothing: smooth or none. Smooth, the saw's and square's jumps and the triangle's corners are smoothed over the sample either side so that a sound does not alias (section 3); none, the shape is its plain self at every sample, which a modulator wants (section 3.1). Smooth to begin with; none for one inserted free.
* key tracking: a number, 1 to begin with. At 1 the pitch is counted from the note played; at 0 the pitch input is not used and the frequency input is; between, the note moves the pitch by that share of its distance from 440 Hz (`pitch::tracked`: 440 * (f / 440)^tracking).
* retrigger: free running, every note, first note (only when no other key was held), or every trigger (whenever the trigger input opens, and never for a note; docs/engine/voices.md, section 6.3). Every note to begin with. Retriggering sets both channels' phase back to 0.

Inputs:

* pitch: semitones, stereo, rests at 0; connections add. Used only where key tracking is not 0.
* phase: cycles, stereo, rests at 0; connections add. An offset added to the phase for that sample only, so audio into it is phase modulation (FM in the DX7 sense).
* frequency: hertz, stereo, rests at 440 (2 for a free one); connections add. Used only where key tracking is 0.
* trigger: a gate, rests at 0; connections add. Used only where the retrigger is every trigger.

Output: audio, stereo. Each channel follows its own channel of the pitch and phase.

Voicing, by default: per voice with key tracking, global without (docs/engine/voices.md).

## 3. How it works

The phase is a 64-bit whole number, 2^64 parts to a cycle, which wraps of itself on overflow; the difference of two phases taken as signed is how far apart they are the short way round. Each sample's step is rounded to a whole number of parts, so a frequency is out by at most half a part in its step, about 1e-14 relative; Vital's 32-bit phase is out by a tenth of a cent for a 0.1 Hz LFO at 48 kHz. A phase offset is converted from single precision after taking off its whole cycles, to 2^32 parts of a cycle.

```text
per sample:
  at   = phase + offset
  dt   = |at - at_before| as cycles, at most 0.5      // so phase modulation is corrected too
  t    = at as a share of the cycle, 0 to 1
  out  = shape(t, dt)
  phase += round(frequency / rate * 2^64)

saw(t)      = 2t - 1 - blep(t, dt)
square(t)   = (t < 0.5 ? 1 : -1) + blep(t, dt) - blep(frac(t + 0.5), dt)
triangle(t) = plain triangle - 8 dt blamp(t, 0.25, dt) + 8 dt blamp(t, 0.75, dt)

blep(t, dt):                       // polyBLEP, for a jump of 2 at phase 0
  t < dt:      x = t / dt;        2x - x^2 - 1
  t > 1 - dt:  x = (t - 1) / dt;  x^2 + 2x + 1
  else 0
blamp(t, corner, dt):              // polyBLAMP, the integral of polyBLEP
  a = distance from t to corner, round the cycle
  a < dt:  (1 - a / dt)^3 / 6
  else 0
```

With edge smoothing, the saw and square jump and are corrected by polyBLEP over the sample either side; the triangle's corners by polyBLAMP. With none, dt is taken as 0, and the correction is 0 everywhere: the shape is its plain self at every sample, and the sample on the jump is at the end the plain shape has there. A step over half a cycle is above Nyquist, where no correction helps, and is taken as half a cycle. The phase may run backwards (a negative frequency); the correction is the same either way.

### 3.1. Why a modulator is not smoothed

The correction is one sample wide whatever the frequency, so at an LFO's rate it touches two samples a cycle, one either side of the jump, and as a wave that is nothing. But each of the two is pulled toward the middle by how near it falls to the jump:

```text
the sample just after the jump:  saw = (1 - x)^2 - 1    // x = t / dt, from 0 to 1
the sample just before the jump: saw = 1 - (1 + x)^2    // x = (t - 1) / dt, from -1 to 0
```

A sample that falls on the jump reads 0, the middle of the ramp, in place of -1 or 1. Anything that reads the value rather than hearing the wave sees that once a cycle: a fade shaped to be 0 at both ends and 1 in the middle puts out one sample at full level, a click; abs, a square, a Function formula, or a Map keyed to the ends does the like; a sample and hold or a comparator clocked on that sample takes a value the ramp never has. As a pitch it is one sample at the middle pitch, which is not heard. So a modulator is not smoothed, and one inserted free is not; an oscillator inserted as a sound and then used as a modulator wants the setting turned to none.

The sine is computed from the top 32 bits of the phase: taken as signed it is already the half cycle either side of 0, folded again to the quarter either side as a whole number, then made a float and put through its Taylor series to the 11th power in single precision (error below about 6e-8). It is plain arithmetic in a fixed order with no branch, so the same on every machine and vectorizable.

`fill` makes a run of up to 32 samples in two passes: first where each sample is read (one addition a sample, a step converted again only where the frequency changed), then the shape at each, which no sample waits on another for. It gives the same bits as one sample at a time. A module on a cycle, asked for one sample, skips the passes. Where both channels' inputs and states are alike to the bit, the right channel is the left copied.

## 4. Measured

* A saw at 5 kHz at 48 kHz has under a quarter of a plain saw's folded energy between its harmonics (dsp test `corrected_shapes_alias_less_than_plain_ones`).
* The 64-bit phase made the sine benchmark about a tenth slower than a 32-bit one (6.5 against 5.9 percent of a block at a factor of 1); it was kept, as the wavetable oscillator needs it.
* Tried and taken out: four voices or sides computed side by side, phases carried together. Same bits, slower (90 microseconds a block against 82), as the phase chain is one addition and gathering the runs cost more.

## 5. Tests

* dsp/src/oscillator.rs: the sine of a phase within 2e-7 of libm's; a run the same to the bit as single samples; a quarter of the sample rate visiting the four corners; a quarter-cycle offset giving a cosine; each shape its plain self away from its jumps at 1 Hz; the saw halfway at its jump; with no smoothing every shape its plain self at every sample, at 1 Hz and at a step that lands on the jump, where the saw is at -1; backwards being forwards reversed; a phase pushed along at the frequency corrected as twice the frequency; and the aliasing test above.
* testing/tests/signals.rs: each channel follows its own pitch; twelve semitones added is an octave, a pitch multiplied by 2 an octave, by -1 backwards.
* testing/tests/gestures.rs: one inserted free has its edge smoothing none, and one inserted as a sound smooth.

## 6. Open

* A third retrigger, locked to the host's transport (the phase computed from the position in beats), which needs the host's position and tempo reaching modules.
* A once-through mode, one cycle and stop.
* A phase output and a sync input, as the wavetable oscillator has (wavetable.md, section 2.5).
