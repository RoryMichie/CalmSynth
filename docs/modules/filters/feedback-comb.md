# Feedback comb

## 1. What it is

Serum's comb filters as its code builds them (reference/serum-filter.md, section 4): the sound through Serum's soft clip into a delay a period of the frequency long; what comes back, times the feedback and held to five sixths either way, goes through a filter in the loop and is fed in again, so the sound rings at the frequency's harmonics, or with negative feedback at the odd harmonics an octave below. Only the ringing is the wet; the dry is the sound itself, a sample late. It runs at twice the rate, as Serum's voices do. The Serum import makes Serum's Cmb + to Cmb HL6- with its rings form and Flg + to Flg HL6- with its flange form. Its short name is "fcomb".

Code: engine/src/modules/delays.rs (`FeedbackCombFilter`) over dsp/src/feedback_comb.rs (`FeedbackComb`).

## 2. Ports and settings

Inputs, each one channel, what is connected adding:

* audio.
* frequency: hertz, rests at 440, held to 5 to 22,000: the loop is a period of it long.
* feedback: -1 to 1, rests at 0.5.
* filter: octaves, rests at 0: for a low or high pass in the loop, how far above or below the frequency it sits; for both, how far below the high pass and above the low pass. Hidden with no loop filter.
* drive: dB, rests at 0, into the soft clip.
* dry, wet: plain multipliers, rest at 0.5.

Settings: form, rings (only what goes round the loop is the wet, Serum's Cmb types) or flange (the delayed sound itself is the wet, the feedback on what goes back in, Serum's Flg types); loop filter: none (a high pass at about 1 Hz alone, against a creeping offset), low pass, high pass, or both; phased, off or on: two first-order allpasses after the loop filter, Serum's FPhs types. Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, the line's place n, x the sound through the clip:

```text
line[n] = x
d glides to 2 rate / frequency + 1 by pi 50 / (4 rate) of the way a step   (the first step jumps there)
y = the line read at n - d by the Catmull-Rom cubic
rings:   v = loop(clamp(feedback y, -5/6, 5/6));  line[n - 1] += v
flange:  v = loop(clamp(y, -5/6, 5/6));           line[n - 1] += feedback v
out = wet v + dry x_before
the two steps' outs averaged
```

Written a place behind, what comes back goes round in d - 1 steps, a period exactly, while the sound's first echo comes d steps late. The loop's one-poles are Serum's 6 dB filters in two half-steps (docs/modules/filters/chamberlin.md, section 3), their coefficient 2 sin(pi f / (4 rate)), held to a quarter of the half-steps' rate; the blocker is one step at 0.000071 at 44.1 kHz.

Phased, the loop filter's output goes through two first-order allpasses, each y = a (u - y') + u', a = tan(2 pi frequency / (4 rate)) - 1 as the stage phaser's, its input held to 5/6, once a step, before it is heard and fed back.

## 4. Tests

* dsp/src/feedback_comb.rs: a click comes back after a period and then at half its level with a feedback of a half, and nothing before; negative feedback turns each return over; a flange at no feedback with the dry and wet alike cuts a notch at half the frequency under a tenth of the peak; with every input at its most and each loop filter, finite and under 10.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Against Serum on one saw voice, Cmb +, -, L6+, H6+, HL6+ and HL6-, and Flg +, -, L6+, H6+, and HL6+: within 0.3 to 0.8 dB heard and 0.3 LU at resonances to 0.9 and a drive of 0.5.
* dsp/src/feedback_comb.rs: phased, as a flange with no feedback, a steady sine at 200 Hz and 1 kHz comes out of the wet within 3 percent of its level; finite and held with everything at its most, phased or not.

## 5. Open

* Serum's way from its doubled rate back to the host's is not read; the two steps are averaged, the input held across them.
