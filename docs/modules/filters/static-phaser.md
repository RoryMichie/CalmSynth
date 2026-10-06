# Static phaser

## 1. What it is

A chain of first-order allpasses all sitting at one pitch, fed back and mixed with the sound, that does not sweep: a filter that adds notches and resonances at fixed places, keytracked, for resonances on a sound that are interesting but still fairly harmonic. With two stages, positive is a notch at the pitch and negative a band pass that rings there; more stages make more notches and peaks around it. It is Serum's Phaser filter, and with the comb's flange form (docs/modules/filters/comb.md) covers Serum's static filters.

It is named "static phaser", not "phaser filter", so that typeahead does not land on the phaser effect. A new one follows the note, 2 stages, feedback 0.5, mix 1.

Code: engine/src/modules/filter.rs (`StaticPhaser`).

## 2. Ports and settings

Inputs:

* audio.
* pitch: semitones from the note, two channels, rests at 0, what is connected adds. Used with key tracking on.
* frequency: hertz, two channels, rests at 220, what is connected adds. Used with key tracking off.
* feedback: rests at 0.5, what is connected adds; held from 0 to 0.99. A host's automation reaches 0 to 1.
* mix: 0 to 1, rests at 1, what is connected adds.

Settings:

* stages: 1 to 16, 2 to begin with.
* negative: a switch, off. It turns the sign of the sound's path and of the loop together, as Serum's plus and minus do.
* key tracking: a switch, on.

Output: audio. Voicing: follows its inputs.

## 3. How it works

Each stage is a first-order allpass in topology-preserving form, turning the phase a quarter cycle at the pitch: twice a zero-delay one-pole low pass less what went in. With A the chain of n stages, s the sign and g the feedback:

```text
H = 0.5 / (1 + g) * (1 + s A) / (1 - s g A)
```

The loop is solved with no delay in it. Each stage gives k times what goes in plus a part from its state alone, so the chain gives k^n u plus free, where free is what it would give for silence:

```text
G = tan(pi * clamp(max(f, 1) / rate, 0, 0.499));  a = G / (1 + G);  k = 2 a - 1
through = k^n
free    = folded over the stages: free = k free + 2 (1 - a) state
fed     = (x + s g free) / (1 - s g through)      (u = x + s g A u, solved)
y = fed; for each stage: v = (y - state) a; lp = v + state; state = lp + v; y = 2 lp - y
wet     = 0.5 / (1 + g) * (fed + s y)
out     = x (1 - m) + wet m
```

Because the loop has no delay it sounds the same at every sample rate; the dry scale 0.5 / (1 + g) is the comb's, which keeps the notches deep.

## 4. Measured

Against renders of Serum's Phs12 at 0 and 80 percent resonance (reference/serum-static-filters.md, section 3):

* Serum places its stages at half its cutoff, about 30 cents above: Serum's 330 Hz is a pitch of 165 Hz here.
* At 0 percent the two agree.
* At 80 percent they agree within about a decibel below 1 kHz and part above. Serum's loop holds about a sample and a low pass. Positive, Serum peaks +8.5 dB at 2 to 2.5 kHz and falls to -5 dB at 20 kHz, where this one is a shelf of +9 dB from 5 kHz up, 13 dB brighter at 12 kHz. Negative, Serum's top climbs back to -2 dB at 20 kHz where this one keeps falling, -44 dB at 12 kHz against Serum's -12.

## 5. Tests

testing/tests/effects.rs:

* Two stages notch a sine at the pitch to under 0.01 at feedback 0, 0.5, and 0.9; negative, it rings there at 1 / (1 - g^2) within 2 percent. Without key tracking at 1000 Hz, it notches 1000 Hz and passes 440.
* Sixteen stages at the most feedback, positive and negative, stay finite at 30 Hz, 440 Hz, and 15 kHz.

## 6. Open

* If the difference from Serum above 1 kHz is heard, a low pass in hertz inside the loop would bring it nearer while staying the same at every rate.
* Serum's resonance law between 0 and 80 percent, and Phs24 and Phs48, were not measured.
