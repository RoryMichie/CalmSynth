# Chorus

## 1. What it is

Copies of the sound, each delayed by a time swinging slowly about the delay, mixed with the sound. With many copies and a rate spread it is a micro-delay chorus in the manner of Serum's Hyper: the lowest harmonics stay steady and the higher ones come and go in irregular patches, finer the higher, which is what copies offset in time do (each harmonic f shifted by a phase of 2 pi f times the delay), and not what detuned oscillators do.

Code: engine/src/modules/delays.rs (Chorus, over SwingVoice, which the flanger shares), and dsp/src/line.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **rate**, Hz, what is connected multiplies. Default 0.5. The swing's rate.
* **delay**, milliseconds, adds. Default 12.
* **depth**, milliseconds, adds. Default 3. Each copy is delayed from delay - depth to delay + depth, held from 0 to 50 ms (and so at least one sample).
* **mix**, adds, 0 to 1. Default 0.5.
* **rate spread**, adds, 0 to 1. Default 0. Gives each copy a rate of its own.
* **audio** out, stereo.
* **copies**, a setting, 1 to 16, default 2. Each copy is only another read of the same two lines, so many cost little.

It follows what feeds it. Latency 0.

## 3. How it works

One line a channel, keeping 50 ms. For each sample and channel c, with N copies:

```
push(x[c])
for copy k in 0..N:
    phase_k = phase + k / N + ahead[k] - c / 4          the right a quarter cycle behind the left
    ms      = clamp(delay + depth sin(2 pi phase_k), 0, 50)
    sum    += read(ms * rate / 1000)                     the Catmull-Rom cubic, as the delay's
wet[c] = sum / N
out[c] = x[c] (1 - m) + wet[c] m
phase += rate / sample rate   (wrapped)
```

The rate spread moves each copy's phase ahead of the shared one at a rate of its own:

```
spread_of(k) = 2 frac((k + 1) * golden ratio) - 1       from -1 to 1, unevenly, none equal to another
each sample, where spread > 0:
    ahead[k] += rate * spread * spread_of(k) / sample rate   (wrapped)
```

so copy k swings at rate (1 + spread * spread_of(k)). The golden ratio's steps spread the rates evenly however many copies there are, and no copy's rate is another's, so the copies drift through one another and the pattern does not repeat at the rate. At a spread of 0 nothing moves ahead, and the chorus plays bit for bit as one without the input.

Sines are libm's, the same on every machine.

## 4. Measured

Resampled at F1 through the spread chorus (7 copies, 1.8 Hz, depth 1 ms, delay 1.1 ms, mix 0.5, spread 1) and the multiband compressor, three passes come near the patches of Hyper in Au5's Hypergrowl 2.0 tables, but band across many harmonics at once and move the lowest harmonics, which Hyper's do not.

## 5. Tests

testing/tests/effects.rs:

* `a_chorus_or_flanger_mixed_to_nothing_is_the_sound`, to the bit.
* `a_chorus_with_no_depth_is_its_delay_late`: 3 copies, 1 ms, the saw 48 samples late within 1e-5.
* `a_chorus_has_up_to_sixteen_copies`: 16 taken, 0 and 17 refused, and 16 with no depth still the sound its delay late.
* `a_chorus_with_rate_spread_parts_its_copies_and_without_it_plays_as_before`: a spread of 0 is to the bit the chorus without one; at 0.5 the copies stray further from the unspread chorus as the note goes on.

## 6. Open

* Hyper's rate and detune in units, whether its copies' swings are sines, and whether a smoothed random swing would come nearer, are not known.
