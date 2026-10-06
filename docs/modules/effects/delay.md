# Delay

## 1. What it is

The sound heard again, so many seconds later, and nothing more: no feedback, no mix. For echoes with feedback and a mix, the echo (docs/modules/effects/echo.md); for loops of one's own, a delay inside a cycle of the patch, its feedback and filters built from other modules. Moving the time bends the pitch, as tape does.

Code: engine/src/modules/delays.rs (Delay), over dsp/src/line.rs (Line).

## 2. Ports and settings

* **audio** in, stereo.
* **time**, seconds, stereo, what is connected adds. Default 0.25. Held from one sample to the longest. Each channel may have its own.
* **audio** out, stereo.
* **longest**, a setting: the seconds the delay keeps, and so the longest its time may be. From 0.001 to 30, default 1. A setting because it sizes the line, which is allocated when the module is built.

It follows what feeds it (follow voicing). Latency 0.

## 3. How it works

Each channel is a Line: storage of a power of two, at least the longest plus four samples. A sample is pushed, then read so many samples before the newest:

```
push(x[n])
y[n] = read(time * rate)        held from 1 to the longest; a time of 0 is one sample
```

Between samples the line is read by the Catmull-Rom cubic through the four samples about the delay, which passes through every sample, so a whole delay reads the sample exactly:

```
read(d):  w = floor(d), t = d - w
          p0..p3 = the samples w - 1, w, w + 1, w + 2 before the newest
          p1 + t/2 (p2 - p0 + t (2 p0 - 5 p1 + 4 p2 - p3 + t (3 (p1 - p2) + p3 - p0)))
```

A NaN delay reads as 1.

## 4. Tests

* testing/tests/effects.rs: `the_impulse_is_one_sample` (the test impulse, the gate less itself a sample later) and `a_delay_is_its_time_late`, half a second late to the sample.
* dsp/src/line.rs: a whole delay reads the sample exactly; a straight line is read straight between samples and a sine nearly; a delay is held to what the line keeps, and NaN to 1.
