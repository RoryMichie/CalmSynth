# Reverb

## 1. What it is

CalmSynth's own reverb: a feedback delay network of eight lines after Jot, whose decay is the seconds it takes to fall 60 dB, low down, with the top's own decay beside it; a pre-delay; motion, how far its lines swing, which keeps the tail from ringing at the lines' pitches; and a mix. Surge XT's three reverbs are beside it: the classic, lush, and spring reverbs.

Code: engine/src/modules/reverb.rs (Reverb), over dsp/src/reverb.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **decay**, seconds to fall 60 dB, adds. Default 2.5. Held from 0.01 to 1000.
* **top decay**, seconds to fall 60 dB at half the rate, adds. Default 0.8. Held from 0.01 to the decay.
* **pre-delay**, seconds, adds. Default 0.02. Held from 0 to 0.5 (and at least a sample).
* **motion**, adds, 0 to 1. Default 0.3.
* **mix**, adds, 0 to 1. Default 0.3.
* **audio** out, stereo.
* **size**, a setting, 0.25 to 2, default 1: a multiplier of the lines' lengths. A setting because it sizes the lines.

Global when made, so a patch does not quietly make a reverb for every voice. Latency 0.

## 3. How it works

Per sample:

1. Each side is pre-delayed (a Line read by the cubic), then smeared by four Schroeder allpasses, Dattorro's plate lengths brought to 48 kHz, 229, 173, 611, and 447 samples, coefficients 0.75, 0.75, 0.625, 0.625, scaled to the rate (not by the size).
2. Eight lines, primes 1433, 1601, 1867, 2053, 2251, 2399, 2617, and 2797 samples at 48 kHz and a size of 1 (30 to 58 ms), scaled by the size and the rate. Each line's length swings by up to 12 samples at 48 kHz times the motion, each at a rate of its own, 0.31, 0.43, 0.53, 0.61, 0.71, 0.83, 0.97, and 1.09 Hz, read between samples by the cubic.
3. Each line's output passes Jot's absorption filter, a one-pole whose gain is the decay's at 0 Hz and the top decay's at half the rate, so every line falls 60 dB in its decay whatever its length:

```
g0 = 10 ^ (-3 * L / (rate * decay))          L the line's length in samples
gn = 10 ^ (-3 * L / (rate * top decay))
b  = (g0 - gn) / (g0 + gn)
y  = g0 (1 - b) out + b y
```

   The gains and poles are worked out again only when the decays change.
4. The left hears lines 0, 2, 4 (inverted), and 6, the right 1, 3, 5 (inverted), and 7, the sum halved.
5. The eight filtered outputs are mixed by the Hadamard matrix of order eight, by the fast transform, scaled by 1 / sqrt(8), so the mixing keeps energy; line i takes the mixed output plus the diffused left (even i) or right (odd i).

Then out = x (1 - mix) + wet mix.

## 4. Tests

dsp/src/reverb.rs:

* `it_falls_60_db_in_its_decay`: an impulse's tail falls 60 dB in its decay within a tenth, at 0.5, 1.5, and 3 seconds.
* `the_top_falls_faster_where_it_is_told_to`: a top decay of 0.2 s against 2, the top a hundredth as loud a second on.
* `nothing_comes_out_before_the_pre_delay`.

## 5. Open

* A low decay beside the decay and top decay: a low shelf in Jot's absorption filter.
* Freeze: the decay infinite and the input closed, as a gate.
* Shimmer: a pitch shifter inside the loop.
* Early reflections from a shoebox room by Allen and Berkley's image sources, each image a tap of delay distance / c and gain reflectivity^bounces / distance into the network, each with its own interaural time.
