# String

## 1. What it is

A string after Karplus and Strong, made stiff, rung by the sound put into it: a burst of noise or a short pulse through an envelope plucks or strikes it, a mallet strikes it, and a steady sound or a bow (docs/modules/oscillators/bow.md) bows it. Its pitch follows the note. It falls 60 dB in its decay at its fundamental and in its top decay at 4 kHz, and its inharmonicity stretches its partials sharp as a stiff string's are. It may be struck and heard at places along it, sound as a unison of several strings, and have a damper that comes down with the key.

A new string follows the note, decay 2 seconds, top decay 0.5, no stiffness, no places, one string, no damper.

Code: engine/src/modules/effects.rs (`StringResonator`) over dsp/src/string.rs (`KarplusStrong`, `Place`). The instrument kit's strings are the same dsp arithmetic (docs/modules/kits/instrument-kit.md).

## 2. Ports and settings

Inputs:

* audio.
* pitch: semitones from the note, two channels, rests at 0, what is connected adds. There is no frequency input; the string always follows the keyboard.
* decay: seconds to fall 60 dB at the fundamental, rests at 2, what is connected adds; a new modulation reaches 0 to 1, a nudge is 0.1. Held from 0.001 to 1000.
* top decay: seconds to fall 60 dB at 4 kHz, or twice the fundamental where that is higher (held under 0.45 of the rate); rests at 0.5; a new modulation reaches 0 to 0.5, a nudge is 0.05. Never longer than the decay.
* inharmonicity: B, rests at 0, held from 0 to 0.1; a new modulation reaches 0 to 0.001, a nudge is 0.0001. About 1e-4 in a piano's middle and 1e-2 at its top.
* strike point, pickup point: 0 to 1 along the string, rest at 0, what is connected adds; a new modulation reaches 0 to 0.1, a nudge is 0.01. 0 (or 1, or anything not within the string) is no place: the string as it was without places, to the bit.
* detune: semitones, rests at 0.03, what is connected adds; a host's automation reaches 0 to 1. Used with a unison above 1.
* damped decay: seconds, rests at 0.2. Used with the damper on.
* damper point: 0 to 1, rests at 0 (no point). Used with the damper on.

Settings:

* lowest: hertz, 20 to begin with, from 5 to 1000. It sets how long a line each string keeps.
* unison: 1 to 8 strings for the one note.
* damper: a switch, off.

Outputs:

* audio.
* struck: what the string does where it is struck, the sound put in as the strike point's comb has it plus what comes back to the point from the ends; for a felt mallet that feels the string. Connected back to the mallet's string input it closes a cycle, which the patch runs a sample late (docs/engine/graph.md).

Voicing: per voice.

## 3. How it works

### 3.1 The loop

A delay line, a one-pole loss filter, and a chain of first-order allpasses for the stiffness, fed back. With L = rate / f1 samples to a trip:

```text
g1    = 10^(-3 L / (rate decay))       (the loop's gain at the fundamental, at most 0.99999)
g_top = 10^(-3 L / (rate top))         (at f_top = max(4000, 2 f1), under 0.45 rate)
loss  H(z) = c / (1 - b z^-1), solved so |H| is g1 at w1 and g_top at w_top:
  (g1^2 - g_top^2) b^2 - 2 (g1^2 cos w1 - g_top^2 cos w_top) b + (g1^2 - g_top^2) = 0
  b the root from 0 to 1 (the two are reciprocals);  c = g1 sqrt(1 - 2 b cos w1 + b^2)
```

The loss filter is loudest at 0 Hz, where the loop has a mode too, so b is held down where c / (1 - b) would reach 1: a high note with a long decay and a short top decay comes out brighter than asked rather than growing.

Each sample:

```text
out  = line read at delay d          (Catmull-Rom cubic between samples)
loss = c out + b loss
v    = allpass chain (a + z^-1) / (1 + a z^-1), n stages, of loss
push x + v into the line
heard = out through a high pass at 5 Hz   (outside the loop, so no partial's phase moves)
d    = L - (loss filter's phase delay at w1) - n (allpass phase delay at w1),  at least 2
```

The line makes the fundamental exact; the loss filter's phase is allowed for at the fundamental, and at the partials by the allpasses.

The top decay is at 4 kHz and not at half the rate because a one-pole loss pinned at half the rate hardly touched what can be heard: a partial at 1.1 kHz fell no faster than the fundamental.

### 3.2 Stiffness

A stiff string's partial n is at

```text
f_n = n f1 sqrt((1 + B n^2) / (1 + B))
```

so a trip at partial n must take n rate / f_n samples, fewer the higher the partial. A chain of first-order allpasses all of one coefficient a, from -1 to 0, makes it so (Van Duyne and Smith's stiff string): for a small a each stage's delay goes as 1 - 2 a cos w, falling with the square of the frequency as a stiff string's must, so many gentle stages fit better than a few strong ones (doubling the stages about halves the worst error). There are as many as a third of a period's samples, up to 32.

a is chosen to make the worst error, over the partials from the second to the one nearest 5 kHz (at most the 24th, below a third of the rate, and short of 0.95 of half the rate), least, by a golden-section search of 28 steps over partials whose sines, cosines, and loss delays are worked out once; about 15 microseconds. The fit is done again only where the pitch moves 10 cents, the stiffness changes, or the loss's pole moves a hundredth; the line follows the pitch every sample. Worst errors at 32 stages: 1.4 cents at C1, 2.0 at C2, 2.5 at C3, 1.6 at C4, less above.

With no stiffness there are no stages unless the loss filter alone would put a partial half a cent out; then they are fitted with an a that may be above 0, so every partial is a whole multiple.

The chain is a run of waits, each stage on the one before, so it is written twice, plainly and with the fused multiply-add, the processor asked at run time which it has: the two differ in their last bits, which trades determinism across machines for speed and keeps the same bits on any one machine.

### 3.3 Places

A blow at a place sets off a wave each way; the one going to the near end comes back turned over, later by the place's share of the whole trip. So the sound less itself that much later, halved, is what the string is given:

```text
at(x, p) = 0.5 (x - x delayed p L)      partial n driven by sin(n pi p)
```

not at all where the place is a still point of the partial: struck a seventh of the way along, a string has no seventh partial. What is heard at the pickup point is the same comb on what the string gives. A place given while the string rings starts from silence before it, which may click if the string is loud.

### 3.4 Unison

So many strings for the one note, the outermost the detune either side of it and the rest evenly between, added and divided by their number, beating as a piano's do. The first string fits its allpasses and the rest take its fit, being within the 10 cents over which a fit is kept anyway (at most half a cent more error at a detune of 2.5 cents). A string further than 10 cents from the first takes the fit once, fits its own, and is not offered the same fit again: one that took it back every sample searched every sample, which made a wide unison thirty times dearer (the honky-tonk piano, 16 notes held, 407 percent of real time at its detune of 0.15, and 12.9 with each string keeping its own fit). The strings' chains then run as lanes of one vector, four or eight wide, which is one string's arithmetic to the bit in about a third of the time. The strike point is one for the whole unison, at the note's own pitch.

### 3.5 The damper

With the damper on and the key up (a release the sustain pedal keeps is a key still down):

* with no damper point, the loss is retuned to the damped decay, which is held no longer than the decay, the top decay held under it too;
* with a point p, a comb on the loss with no phase of its own: the loop's read at its delay d, and the line at d - pL and d + pL either side of it,

```text
out' = (1 - k/2) out + (k/4) (line[d - pL] + line[d + pL])
     => gain at partial n = 1 - k sin^2(n pi p),   k = clamp(1 - g_damped / g1, 0, 1)
```

real and from 0 to 1, so no partial is moved, only quietened; a partial moving fully at the damper falls 60 dB in the damped decay and one still there in the decay. A place and its mirror damp alike, so the nearer end is used. A string with a damper keeps a line half as long again, for the tap past the trip, declared in its memory; at the very top of the keyboard the tap is shortened to what fits.

### 3.6 Running

* One string with no places goes by a loop with nothing else in it, which the compiler keeps in registers.
* The two sides are run once and copied while what goes in and the pitch are alike on both to the bit; the first time they differ, the right takes up the left's state.
* It holds its voice after its key while it rings: while it has been 90 dB under full scale for less than two periods of its lowest note, and for no longer than one and a half of its decay after the key, so that a sound that never stops going in does not hold the voice for good. How long since it was last loud enough is a count of samples found from the end of each span, so it is the same however the samples are cut.
* A voice let go is stilled: the lines and places cleared, so its next note begins clean (docs/engine/voices.md).

## 4. Measured

* Fundamental within half a cent from 55 to 2637 Hz; stiff partials at C4 +2.2, +11.7, and +45.8 cents at partials 2, 5, and 10, against 1.4, 10.8, and 44.6 by the formula.
* A damper at the middle: the fundamental falls more than 60 dB in a quarter of a second, and the second partial as with no damper.
* render/benches/instrument.rs, ns a sample a voice: a string without places fed noise 12.6; with both places 24.7; three in unison 34.1; three with both places 42.2. Each string more of a unison costs about 11.

## 5. Tests

* dsp/src/string.rs: a place drives each partial by sin(n pi place); a string cleared is silent and plays as new, to the bit; the fundamental within half a cent from 55 to 2637 Hz at top decays of 0.05 to 4 s; partials whole multiples within half a cent with no stiffness; stiff partials within 2.5 cents of the formula at C2, C4, and C6; the fundamental falls 60 dB in its decay within a decibel and the partial at 4 kHz in its top decay within 3 dB; a damper quietens each partial by how far it moves at the point; nothing grows with a decay of 1000 s and a top decay of a millisecond; the golden-section fit lands where a ternary search does to a ten-thousandth of a, and a unison's outer string given the middle's fit is within six tenths of a cent of its own; a unison wider than a fit holds fits each string once while its pitch holds.
* testing/tests/effects.rs: a string plucked at A 440 plays it within half a cent; let go a second in, its fundamental falls about 2.5 dB in a quarter of a second with no damper, more than 60 dB damped at no point, and damped at the middle likewise while the second partial falls as with no damper, within 1.5 dB; before the key is let go the damper changes no bit, and switched off it is the string as it was.
* testing/tests/instrument.rs: struck in the middle its even partials are 40 dB down, and heard a third along every third is; with no places it is as it was, to the bit; two strings no detune apart are one, and two a tenth of a semitone either side are quietest 0.197 seconds in and loud again at 0.394; a string of two with places is stilled when its voice is taken; it rings on after its key and is let go.
* An ignored survey, `survey_stages`, prints the worst error over the piano's keys for chains of so many identical stages and for chains of two groups.

## 6. Open

* A place of 0 is no place and 0.001 is a place so near the end it is nearly silent: a step a player will meet.
* The unison is evenly spaced with no blend or stereo spread, where the oscillators' unisons have Vital's curve, blend, and spread.
* A bow at a point along the string needs the string cut in two at the bow; the bow module bows this string at its end (places left at 0), and the instrument kit's bowed string has the point.
