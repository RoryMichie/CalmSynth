# Level follower

## 1. What it is

A peak envelope follower: how loud a sound is, given out as a modulator. It follows the larger of the two sides' sizes, rising towards a louder sound in its attack and falling from a quieter one in its release. With fast times it traces the waveform itself. Uses: ducking one sound under another, a drum opening a filter, an auto-wah. Code: `Follower` in engine/src/modules/dynamics.rs; the compressor uses the same arithmetic (`FollowerVoice::follow`).

Voicing follow by default (docs/engine/voices.md). It is named "level follower" so it is not taken for an envelope; a patch that calls it "follower" still loads.

## 2. Ports

Inputs:

* audio: the sound measured, two channels. It is not passed through.
* attack: seconds to go 60 dB of the way up to a louder size, adding, rest 0.005. A new modulation runs 0 to 0.1; a nudge is 0.001.
* release: seconds to go 60 dB of the way down, adding, rest 0.05. Below about 50 ms the level starts to follow the cycles of low notes rather than their loudness.

Output: level, mono, sound, declared 0 to 1.

## 3. How it works

```text
size = max(|left|, |right|)          (not finite -> 0)
c(T) = 10^(-3 / (T * rate))          (0 for T <= 0 or not a number)
c = c(attack) if size > level else c(release)
level = size + (level - size) * c
```

A time is the seconds to go 60 dB, a factor of 1000, of the way: the convention of every time in CalmSynth, and not the usual 63 percent time constant. An attack of 20 ms here does what one of about 3 ms does on most followers and compressors, which is a trap for settings brought from elsewhere. The coefficients are worked out again only when a time changes.

The level is not clamped: a sound whose peaks pass 1 gives a level above 1, beyond the declared range.

## 4. Tests

testing/tests/effects.rs, `a_follower_rises_60_db_of_the_way_in_its_attack`: a steady 1 is 0.999 of the way at the end of its attack, within 1e-4, and never outside 0 to 1.
