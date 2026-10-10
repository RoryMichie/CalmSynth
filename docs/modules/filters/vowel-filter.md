# Vowel filter

## 1. What it is

Serum's formant filters, Formant-I, -II, and -III, as its code builds them (reference/serum-filter.md, section 4): band passes side by side at a vowel's formants, the vowel chosen by the frequency and a second axis of the table by the voice, each peaking at the gain, summed. It runs at twice the rate, as Serum's voices do. The Serum import makes Serum's formant types with it. Its short name is "vowel". It is not the formant filter, whose vowels are its own.

Code: engine/src/modules/filter.rs (`VowelFilter`) over dsp/src/formant.rs (`Formant`).

## 2. Ports and settings

Inputs, each one channel, what is connected adding:

* audio.
* frequency: hertz, rests at 1,000: its note over 128 is how far through the table's vowels (8.18 Hz the first, 13.3 kHz the last).
* voice: 0 to 1, rests at a half: the table's second axis.
* resonance: 0 to 1, rests at a half: each band's Q is its frequency over its width times this plus a half.
* gain: dB, rests at 0: each band's peak.
* dry, wet: plain multipliers, rest at 0 and 1.

Setting: table: sung (Formant-I: Csound's five singers, bass at a voice of 0 to soprano at 1, of a, e, i, o, u, five formants), spoken (Formant-II: four speakers' vowels, three formants), or shifted (Formant-III: six vowels of four formants, all moved from an eighth of their frequencies at a voice of 0 to twice at 1). Output: audio. Voicing: follows its inputs.

## 3. How it works

```text
p = clamp(12 log2(frequency / 8.1758) / 128, 0, 1)
sung:    vowel 4 p, voice 4 (1 - voice), both blended between neighbours
spoken:  vowel 5 p, voice 3 voice
shifted: vowel 5 p; every frequency times 0.125 + 1.875 (0.98 voice)
each band: f and width from the table, Q = f / width (resonance + 0.5),
           a band pass peaking at the gain; the bands summed
out = wet bands + dry x;  twice a sample, averaged
```

Serum's bands are biquads; here each is the trapezoidal state-variable band pass, the same response, which stays steady however fast its frequency is moved.

## 4. Tests

* dsp/src/formant.rs: the tables give Serum's first bands at a place and voice copied from it; a band peaks at the gain at its frequency; finite with every input swept fast in each table.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Against Serum on one saw voice, each type in the voice's filter and the effects': within 0.1 to 0.3 dB heard and 0.4 LU at cutoffs, resonances, Vars, and drives across their ranges.
