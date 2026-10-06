# Compressor

## 1. What it is

A compressor, downward and upward. Above its threshold the sound rises 1 dB for every ratio dB it would have; below its upward threshold it is raised, falling 1 dB for every upward ratio dB it would have, by no more than the upward limit, as OTT does. Both share a soft knee. The gain change comes in the attack and goes in the release, then the makeup is added. Both sides are turned down alike, by the louder. With its sidechain on it listens to the sidechain input instead of the sound. Its gain change in dB is an output too. Short name "comp".

Its times, as every time in CalmSynth, are the seconds to go 60 dB of the way, not the usual time constant of 63 percent: an attack of 20 ms here does what one of about 3 ms does on most compressors. A trap for settings brought from elsewhere.

Code: engine/src/modules/dynamics.rs (Compressor; its curves `compressed` and `raised` are shared with the multiband compressor, and its smoothing with the level follower).

## 2. Ports and settings

* **audio** in, stereo.
* **threshold**, dB, adds. Default -18.
* **ratio**, adds, at least 1. Default 4.
* **attack**, seconds, adds. Default 0.02.
* **release**, seconds, adds. Default 0.25.
* **knee**, dB, adds, at least 0. Default 6.
* **makeup**, dB, adds. Default 0.
* **sidechain**, audio in, stereo; used only with the sidechain switch on.
* Under "upward": **upward threshold**, dB, default -40; **upward ratio**, at least 1, default 1, which does nothing; **upward limit**, dB, default 24.
* **audio** out, stereo.
* **reduction** out, mono, dB, declared from 0 to 24: how far the sound is turned down; below 0 where it is raised.
* **sidechain**, a switch, default off.

It follows what feeds it. Latency 0. A patch saved before the upward inputs existed loads with their rests, and so sounds as it did.

## 3. How it works

After Giannoulis, Massberg, and Reiss, in dB. Per sample:

```
x = 20 log10(max(|L|, |R|))  of the sound, or of the sidechain        -200 for silence
compressed(x):   2 (x - T) < -W               ->  x
                 |2 (x - T)| <= W              ->  x + (1/R - 1) (x - T + W/2)^2 / (2W)
                 otherwise                     ->  T + (x - T) / R
raised(x):       mirror image below the upward threshold Tu, ratio Ru:
                 u = Tu - x
                 2u < -W                       ->  0
                 |2u| <= W                     ->  (1 - 1/Ru) (u + W/2)^2 / (2W)
                 otherwise                     ->  (1 - 1/Ru) u
                 held to the upward limit
target  = x - compressed(x) - raised(x)                            dB of reduction, below 0 to raise
reduced = target + (reduced - target) * c                          c = 10^(-3 / (seconds * rate)):
                                                                   the attack where the target is above, the release below
gain    = 10 ^ ((makeup - reduced) / 20)
```

So the raising goes in the attack as the sound rises and comes in the release as it falls. The level is the sample's size, not a mean; the gain, not the level, is smoothed. The multiband compressor follows the level instead, as OTT does (docs/modules/effects/multiband-compressor.md).

## 4. Tests

testing/tests/effects.rs:

* `a_compressor_holds_a_steady_sound_to_its_curve`: a steady 0.5 to Giannoulis's curve within 0.01 dB, its reduction likewise, all but a thousandth of it reached in the attack.
* `a_compressor_raises_a_quiet_sound_to_its_upward_curve_and_no_further_than_its_limit`: the upward curve hard and across its knee, the limit, and an upward ratio of 1 doing nothing, to the bit.

## 5. Open

* The reduction output's declared range stays 0 to 24 dB, so patches modulated by it map as they did; the raising takes it below 0, which a modulation clamps or not as it does any modulator past its range.
