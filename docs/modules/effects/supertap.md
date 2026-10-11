# Supertap

## 1. What it is

A delay of many taps, as REAPER's ReaDelay is: each tap an echo of its own, with its own time, feedback, cross, low cut, high cut, level, and pan, heard at an output of its own and, summed, in the module's output beside the dry sound. Or, with the lines set to one tape, the taps are heads on a single tape, as a Space Echo's are: each head's feedback goes back onto the one tape, so every head hears every other's repeats.

Where it differs from the echo (docs/modules/effects/echo.md): its filters shape every echo, the first too, where the echo's are in its loop alone; a tap may play backwards; and one tape makes rhythms that echoes side by side cannot.

The name is chosen for typing ahead, as the multi- kinds are many; its short name is the same, so a new one is "supertap1".

Code: engine/src/modules/supertap.rs (`Supertap`, `Tap`, `Tape`), over dsp/src/line.rs.

## 2. Ports and settings

Inputs:

* **audio**, stereo.
* **dry**, dB, adds. Default 0. The sound itself in the module's output; at or below -120 dB, none.
* For each tap n, under the category "tap n":
  * **tap n time**, seconds, stereo, adds. Held from two samples to the longest. Reversed, the length of each piece played backwards.
  * **tap n feedback**, dB each repeat is below the one before, adds. Default -6. At or below -120 dB, none. Held at 0 dB at most, or +6 with saturate on.
  * **tap n cross**, 0 to 1, adds. Default 0. How much of each repeat goes to the other side.
  * **tap n low cut**, Hz, adds. Default 20. With the filter a band, its lower edge.
  * **tap n high cut**, Hz, adds. Default 12000. With the filter a band, its upper edge.
  * **tap n level**, dB, adds. Default -6.
  * **tap n pan**, -1 to 1, stereo, adds: a balance, as the pan module's (docs/modules/mixing/pan.md).

Outputs:

* **audio**: the dry sound at its level and every summed tap.
* **tap n**: tap n alone, exactly what it adds to the audio output: after its filters, level, and pan, whether it is summed or not.

Settings:

* **taps**: 1 to 64, 2 to begin with. The 64 is a guard against a slip of the keyboard, as the band splitter's is. A new tap is the last one an eighth of a second later (at most the longest) and panned to the other side; one that goes is forgotten. The port names are made at run time and kept for good (`module::lasting`).
* **lines**: separate, one tape. Separate to begin with.
* **longest**: the seconds each line keeps, 0.001 to 30, default 4, as the echo's.
* **saturate**: a switch, default off, as the echo's.
* **latency**: seconds, 0 for none (to begin with), or 0.001 to 30. How late the module is, which the host makes up: for reversed taps, section 3.6. A setting, so the tempo never moves it, synced or not (docs/engine/tempo.md, section 1).
* **tap n summed**: a switch, default on. Off, the tap is heard at its own output alone.
* **tap n reverse**: a switch, default off.
* **tap n filter**: cuts or band, cuts to begin with. How the low and high cut filter the tap: as two cuts, or as a band pass with its -3 dB edges at them (section 3.1).

Global when made, as the echo is, since a voice of it keeps two lines a tap. Latency: the latency setting in samples, rounded.

A new supertap is two taps at 0.25 and 0.375 seconds, panned -0.5 and 0.5, each -6 dB of feedback and -6 dB of level, with the dry at 0 dB.

## 3. How it works

### 3.1. A tap

Each sample, each channel of a tap reads its line before the sample goes in, then filters what it read, the high cut a trapezoidal one-pole low pass and the low cut its complement, as the echo's loop filters are:

```
wet[c]   = filters(line.read(time[c] * rate - 1))       held from 1 to the longest
gain     = 10 ^ (min(feedback, most) / 20),  most = 0 dB, or 6 dB saturating
crossed  = [(1 - k) wet[0] + k wet[1],  (1 - k) wet[1] + k wet[0]],  k = cross held 0 to 1
back[c]  = gain * crossed[c],  tanh(back[c]) with saturate on
out[c]   = wet[c] * 10 ^ (level / 20) * balance(pan)[c]
balance  = [1 - clamp(pan_left, 0, 1),  1 + clamp(pan_right, -1, 0)]
```

The filters are on what the tap reads, so the first echo has passed them once, and the k-th echo k times. For a still cutoff this is the same as filtering what goes into the line, a linear filter commuting with a delay.

With the filter a band, the two cuts are one two-pole band pass, Simper's state-variable filter, its band output scaled by its damping so that its peak is 1, its integrators kept where the cuts' are:

```
a, b     = the cuts in order, each at least 0.01 Hz
centre   = sqrt(a b)
k        = max((b - a) / centre, 0.01)              1 / Q, Q held to 100
g        = tan(pi centre / rate),  held below half the rate
a1 = 1 / (1 + g (g + k)),  a2 = g a1,  a3 = g a2
v3 = x - ic2;  v1 = a1 ic1 + a2 v3;  v2 = ic2 + a2 ic1 + a3 v3
ic1 = 2 v1 - ic1;  ic2 = 2 v2 - ic2
out = k v1
```

The band pass's -3 dB edges are at centre (sqrt(1 + k^2 / 4) -+ k / 2), whose product is centre^2 and difference centre k, so the cuts are its edges exactly, before the bilinear transform bends them a little towards the top. Its peak is 1 at any Q, so it never gains, and the one tape's guarantee holds (section 3.3). Brought close, the cuts make a band that rings at its centre, its echoes taking its pitch, as Serum's delay's do (reference/serum-delay.md, section 4); wide apart, it is the two cuts with no loss between them, where the cuts lose about 3 dB each at a frequency between two that sit close.

### 3.2. Separate lines

Each tap has a stereo line of its own, and pushes the sound and its own feedback:

```
line[tap][c].push(x[c] + back[tap][c])
audio[c] = x[c] * 10 ^ (dry / 20) + sum over summed taps of out[tap][c]
```

So each tap is an echo, and their impulse responses add: tap i's is level_i times a geometric series of ratio g_i at multiples of d_i.

### 3.3. One tape

One stereo line; every tap reads it as a head, and the heads' feedback is added and pushed:

```
line[c].push(x[c] + sum over taps of s * back[tap][c])
s = 1 / sum(gain)  where that sum passes 1 without saturation, else 1
```

Its transfer function, for still times and no filtering, is

```
T(z)    = 1 / (1 - sum over i of g_i z^-d_i)       what is on the tape
head_i  = a_i z^-d_i T(z)
```

so the heads' delays mix in the denominator: with heads at d1 and d2, the tape holds every sum of them, d1 + d2 and 2 d1 + d2 and so on, a dense rhythm that is not periodic unless the delays are commensurate. A head that is not summed still feeds the tape, shaping the rhythm without being heard.

Without saturation the heads' gains together are held to 1. Each one-pole filter, the cross, and a reversed reading pass no more than they are given, so the loop's gain is at most the sum of the gains, and the tape never grows. With saturation the tanh holds the sum.

### 3.4. Reversed

A reversed tap reads its line with two readings half a piece apart. Each moves back through the line as the line moves forward, so twice as fast, and so plays the last L samples backwards, L = time * rate held from 2 samples to the longest:

```
phase += 1 / L, wrapped to 0..1                     double precision, a channel each
other  = phase + 0.5, wrapped
w      = sin^2(pi phase)
wet    = w * read(2 phase L - 1) + (1 - w) * read(2 other L - 1)
```

The fades are sin^2 and cos^2, which add up to 1, so every sample of the sound is heard twice, in two pieces whose fades add to 1. A sample s samples before a piece ends comes back L - s samples later in one piece, the order of a piece turned round. A reading reaches 2 L back, so a reversed tap's line keeps twice the longest (on one tape, the tape does where any head reverses). Its feedback is its reversed sound, so its repeats turn forwards and backwards in turn.

### 3.6. Latency

A reversed piece cannot begin until the whole piece has gone in, as its first sample is the last of the window, so without a latency the backwards window [s - L, s) sounds over [s, s + L), a piece late. With a latency of D samples, which the host makes up, every reading that is heard is taken D further back but a reversed one's, which is taken D - L further back, L its piece held to D:

```
heard reading (forward)   time * rate - 1 + D
heard reading (reversed)  2 phase L - 1 + (D - L)        each of the two
dry                       D samples back, on a line of its own a channel
what goes back            as without a latency
```

In a piece begun at s, at phase p, the reversed reading is heard at s + p L and reads s + L - p L - D; made up by D, it sounds at s - D + p L, playing the window [s - D, s - D + L) backwards over itself. This holds for any L up to D, so a synced reversed time that moves with the tempo stays in place while it fits under the latency. At L = D the heard reading is the one that goes back.

What goes back is read as without a latency, so the repeats keep their spacing: forward repeat k sounds at k T once made up. The heard readings pass a second set of the tap's filters, as they read another signal. The inputs, a level or a cutoff moved, are heard as they are when the sound comes out, so made up by the host they act D early on what they shape, as on any module with a latency.

### 3.7. Order

Separate lines are run tap by tap, each a whole span; one tape sample by sample, every head before the push. A span's tap outputs are kept in a chunk a channel a tap and copied out, and the sum made from them, so a tap's output is the same bits as what it adds. A tap's output nothing hears is not copied out. A tap's filter, feedback gain, and level are worked out once a span where their inputs hold still through it (`steady`), and every sample where they move.

## 4. Tests

testing/tests/supertap.rs:

* `each_tap_is_its_time_late_and_on_its_side`: taps at 10 and 15 ms panned hard, each heard whole on its side alone.
* `each_repeat_is_the_feedback_quieter_than_the_one_before`: 6 dB a repeat within 0.01, the first the sound.
* `the_filters_shape_the_first_echo_too`: a 1 kHz high cut takes the first echo's peak under 0.2, its sum kept.
* `a_band_passes_its_middle_whole_and_its_edges_3_db_down`: edges at 800 and 1250 Hz, a sine at 1 kHz within 0.01 of whole and at either edge within 0.02 of 1 / sqrt 2; the edges in either order the same.
* `a_narrow_band_rings_at_its_middle`: edges at 990 and 1010 Hz, an impulse's echo crossing 0 a hundred times in 2,400 samples, 1 kHz at 48 kHz.
* `a_tap_s_output_is_what_it_adds_to_the_sum_and_unsummed_it_is_only_there`: the same bits.
* `heads_on_one_tape_hear_each_other_s_repeats`: heads at 480 and 720 samples, half feedback each, heard at 480, 960, 1200, 1440, 1680 at 1, 0.5, 0.5, 0.25, 0.5; separate, nothing at 1200.
* `heads_on_one_tape_never_gain_without_saturation`: three heads at 0 dB for a second stay under 3.5; saturating at +6, finite.
* `a_reversed_tap_plays_each_piece_backwards`: impulses of 1 and 0.5 a hundred samples apart, through a 480-sample reversed tap: the 0.5 at 380 by cos^2(pi 100 / 480), the 1 at 480, the 0.5 again at 860 by sin^2.
* `a_supertap_is_the_same_in_any_blocks_and_as_the_reference_has_it`: swinging times, a reversed and an unsummed tap, a narrow band, both line modes.
* `taps_are_raised_from_the_last_and_lowered`.
* `the_latency_is_a_setting_in_seconds_and_refuses_what_is_out_of_range`: 0.01 s is 480 samples.
* `with_a_latency_the_dry_and_the_forward_taps_are_that_late_and_their_repeats_as_spaced`: within 1e-5 of the sound without it, 480 later.
* `a_reversed_tap_as_long_as_the_latency_is_unchanged_and_a_shorter_one_is_later_by_the_rest`: with feedback, within 1e-4.
* `a_synced_supertap_s_latency_does_not_follow_the_tempo`: 480 samples at 140 beats a minute, the dry impulse there.
* `a_supertap_with_a_latency_is_the_same_in_any_blocks_and_as_the_reference_has_it`: both line modes.

testing/tests/allocation.rs holds it to its declared memory with every kind.

## 5. Open

* A reversed tap's pieces start when the module is built, not on a beat: the latency puts each piece over its own window, but the windows are not on the bar. Anchoring them needs the host's song position (docs/engine/tempo.md, section 4).
