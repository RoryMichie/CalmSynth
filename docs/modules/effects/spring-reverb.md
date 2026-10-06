# Spring reverb

## 1. What it is

Surge XT's spring reverb, Jatin Chowdhury's (ChowDSP): each side a loop of chirping allpasses and a delay, with early reflections, chaos that makes the delay wander, and a knock, the sound of the tank being struck. Its controls are in natural units where they are quantities, resting where Surge's defaults sound, and its decay is the true time to fall 60 dB.

Code: engine/src/modules/surge_reverbs.rs (SpringReverb), over dsp/src/spring.rs, ported from Surge's src/common/dsp/effects/chowdsp (SpringReverbProc, SchroederAllpass, ReflectionNetwork, the delay line with Lagrange and Thiran interpolation, and the shelf), with sst-basic-blocks' fasttanh (GPL-3.0-or-later; CREDITS.md).

## 2. Ports and settings

* **audio** in, stereo.
* **size**, adds, 0 to 1. Default 0.5. The delay, the allpasses, the reflections, and the knock grow with it.
* **decay**, seconds to fall 60 dB, adds. Default 1.2 (Surge's half decay, counted truly). Held from 0.01 to 100.
* **reflections**, adds, 0 to 1. Default 1. How much of the early reflections.
* **spin**, adds, 0 to 1. Default 0.5. The allpasses' coefficient, g = 0.5 - 0.4 spin.
* **damping**, Hz, multiplies, held from 4000 to 18000. Default 8500 (Surge's half). The low pass on the output.
* **chaos**, adds, 0 to 1. Default 0. How far the delay wanders.
* **knock**, a gate. Default closed. A knock as it opens.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.

No settings. Global when made. Latency 0. Its random draws come from the module's own seeded stream (xorshift), so a patch plays the same every time.

## 3. How it works

Control values are worked out every 32 samples of its own count, as Surge's once a block; the chaos moves there too. The knock gate is read every sample.

At each control step:

```
delay   = 1000 samples at 48 kHz (20.8 ms) + 0.099 s * size, in samples at the rate
wander  = from + (to - from) * (1 - cos(pi * t)) / 2,   t from 0 to 1 over 50 ms
          at t = 1: from = to, to = a draw from 0 to 1 * 0.07 * delay, t = 0
delay  += chaos^3 * wander
allpass = (0.35 + 3 size) ms                                   each allpass's delay
trip    = delay + 64 * allpass                                 two lanes of 16 stages, each two allpasses deep
feedback = 0.001 ^ (delay / (T60' * rate)),   T60' = decay * delay / trip
```

so a trip round the whole loop, allpasses included, falls 60 dB in the decay. The wander reaches each target and sets off for the next; the raised cosine makes the delay's slope, and so the pitch it bends, continuous where segments join. At a chaos of 1 and a size of 0.5 a segment moves the delay by up to 4.8 ms in 50 ms, a bend of up to about 3 semitones at its steepest (the slope there is pi/2 * 4.8 / 50, about 0.15); chaos^3 keeps the lower half of the control subtle.

Per sample, for each side:

```
looped  = the side's delay read by third-order Lagrange at the loop delay (at least 2 samples)
clipped = fasttanh(x - feedback * looped)               Surge's Pade tanh, input held to +-5
lane0   = 40 Hz Butterworth high pass of clipped + knock
```

Four lanes (each side's input lane and loop lane) then pass sixteen nested Schroeder allpasses, each two allpasses deep, read by first-order Thiran interpolation at the allpass delay. The input lanes use g and the loop lanes -g, so the input chirps as a spring does. The loop lane goes into the side's delay. The input lane, less the early reflections, is pushed into the reflections, low-passed (Butterworth) at the damping, and is the side's output and the next sample's loop lane.

The early reflections, each side: four Lagrange lines of 70, 170, 230, and 290 ms times the size, each falling 60 dB in Surge's own decay figure (worked back from the true one, so they sound as Surge's), mixed by a Householder matrix, with gain 0.23 * 0.95 reflections^2 * (0.735 + 0.235 size), and a high shelf at 800 Hz of -1 dB to -10 dB as the damping darkens (darkness = 1 - ln(damping / 4000) / ln(4.5)).

A knock, as the gate opens, is a half sine of amplitude 2, 0.5 to 1 ms long (drawn) times 1 + size / 2.

### 3.1. Where it differs from Surge

* Surge's decay counts only the delay, so with sixty-four allpass delays a trip it rings about 2.7 times as long as it says, and its decay changes with the size; here the decay is the time to fall 60 dB.
* Surge's damping is 0 to 1; here it is hertz, 4 kHz times 4.5 to the power of one less Surge's.
* Surge seeds its draws from the machine; here from the module's stream.
* Surge's chaos draws a fresh target every block and restarts its ramp each time, so its delay never reaches one and moves by a fraction of a percent. Here each target is reached, so the chaos spans its full 7 percent.
* Surge reads the knock gate once a block; here every sample, so a gate of any length knocks.
* The loop's least delay of 1000 samples is taken as at 48 kHz.
* The Padé tanh is held to plus or minus 5, past which Surge's turns back.
* Its delays are read at 2 samples at least, as chowdsp's Lagrange reads a stale sample below that.

## 4. Measured

On a saw note with every default, the tail fell 60 dB in 1.46 s at a decay of 1.2.

## 5. Tests

* dsp/src/spring.rs: `an_impulse_rings_and_dies_away_in_about_its_decay`, falling 40 to 75 dB a second on at a decay of a second; `a_knock_rings_it_with_nothing_put_in`; `a_knock_shorter_than_a_control_step_is_heard`, a gate open 3 samples; `the_same_seed_plays_the_same_with_chaos`; `the_chaos_reaches_across_its_range`, the loop delay spanning more than 4 percent over two seconds at a chaos of 1.
* testing/tests/surge_reverbs.rs: `the_spring_is_the_same_whatever_the_blocks_with_chaos_and_a_knock`, at a chaos of a half, knocked, the spin and size moved, to the bit in blocks of 1, 31, 32, 33, and 500; `a_knock_alone_rings_the_spring`, silent with nothing in and ringing once knocked.

## 6. Open

* How the full chaos sounds against Surge's has not been heard.
