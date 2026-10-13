# Echo

## 1. What it is

Echoes: the sound, and again after the time, each repeat a fixed number of dB quieter than the one before, through a low cut and a high cut in the loop, crossing from side to side as much as asked (0 each side its own, 1 ping pong), and mixed with the sound.

Its feedback is in dB a repeat, not a decay time: a player counts an echo's repeats, so a flat loss per repeat is the number they reason with. What resonates (the reverbs, the comb, the string) takes T60 instead.

Code: engine/src/modules/delays.rs (Echo), over dsp/src/line.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **time**, seconds, stereo, adds. Default 0.375. Held from two samples to the longest.
* **feedback**, dB each repeat is below the one before, adds. Default -6. At or below -120 dB, none. Held at 0 dB at most, or +6 with saturate on.
* **cross**, adds, 0 to 1. Default 0. How much of each side's repeat goes to the other.
* **low cut**, Hz, adds. Default 20.
* **high cut**, Hz, adds. Default 12000.
* **mix**, adds, 0 to 1. Default 0.3. 0 dry, 1 only the echoes.
* **audio** out, stereo.
* **longest**, a setting, seconds kept, 0.001 to 30, default 4: as the delay's.
* **saturate**, a switch, default off. On, a tanh in the loop lets the feedback go to +6 dB and holds loud repeats down.

Global when made, so a patch does not quietly keep an echo for every voice. Latency 0.

## 3. How it works

Per sample, the line is read before the sample goes in; the cross, the filters, and the saturation are in the feedback path only, so the first echo is the sound itself, and each later one has passed them once more.

```
wet[c]   = line[c].read(time[c] * rate - 1)                 the sound time samples ago
gain     = 10 ^ (min(feedback, most) / 20),  most = 0 dB, or 6 dB saturating
crossed  = [(1 - k) wet[0] + k wet[1],  (1 - k) wet[1] + k wet[0]],  k = cross held 0 to 1
for each channel:
    cut   = one-pole low pass of crossed at the high cut      (trapezoidal, a = g / (1 + g), g = tan(pi f / rate))
    low   = one-pole low pass of cut at the low cut
    back  = gain * (cut - low)                                 so the low cut is the complement of a low pass
    back  = tanh(back)          with saturate on
    line[c].push(x[c] + back)
out[c]   = x[c] (1 - m) + wet[c] m,  m = mix held 0 to 1
```

Reading before pushing makes the shortest echo two samples: a time of one sample reads as two.

The feedback's gain and the two cuts' coefficients are kept with the value each was worked out from, to the bit, and worked out again only when it moves: a power and two tangents a sample were most of a still echo's cost, and a Freeverb built of echoes, as the RMPx flow's, holds two dozen.

## 4. Tests

testing/tests/effects.rs:

* `each_echo_is_the_feedback_quieter_than_the_one_before`: the first echo is the sound, each after it 6 dB below the last within 0.01.
* `crossed_the_echoes_go_from_side_to_side`: ping pong, left, right, left.
* `without_saturation_the_feedback_goes_no_higher_than_nothing`: held at 0 dB without saturation, finite with it.

## 5. Open

* The controller could say the feedback's consequence in other numbers ("-6 dB a repeat: 60 dB down after 10 repeats, 3.75 seconds at 375 ms"); it does not.
