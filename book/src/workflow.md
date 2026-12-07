# Workflow

Draft. Not in the book's contents yet, so its sections are numbered from 1 for now.

This chapter is for people who are new to synthesis. The examples use CalmSynth, but the method works in any synthesizer, so you can take it with you.

## 1. Sound design is a set of routines

A routine is one small, repeatable move. It takes the sound you have and leaves it nearer to the sound you want. For example:

1. The sound is too bright. Put a low pass filter after it and lower the cutoff.
2. Now it is dull at the start of each note. Put an envelope on the cutoff, so the filter opens at the start and then closes.

Each step is simple and you can explain why you did it. Experienced sound designers work the same way. They can often hear a sound in their head and build it, but they still get there one explainable step at a time. They just know more routines, and they pick the right one faster.

I wrote CalmSynth and have been designing sounds for about ten years. I am closer to veteran than beginner, and I am still learning routines. Treat it like any other instrument: you get better by practising.

## 2. Two stages: get close, then get the rest of the way

Almost every routine is one of two kinds.

* **Additive** routines build a sound up from parts. Use them to get close.
* **Subtractive** routines start from a full, rich sound and remove what you don't want. Use them to get the rest of the way.

That is the usual order, not a rule. You will often carve a sound, hear what is missing, and go back to add something.

To choose a stage, ask how far off the sound is:

* If you can say which frequencies you want and when, or you would rather describe the thing that makes the sound than the sound itself, you are in the additive stage.
* If you hear the sound and wish it were only slightly different, you are in the subtractive stage.

## 3. Getting close: additive routines

These all add something to the sound.

| Routine | What it adds | Where to read more |
|---|---|---|
| Choose or draw a wave | A fixed set of harmonics | The wavetable editor |
| Add a second oscillator | Another layer, or thickness when detuned | Getting started |
| Raise the unison | Detuned copies of one oscillator | The wavetable module's page |
| Phase or frequency modulation | Sidebands around each harmonic | The oscillators' phase input |
| Build from partials | Exactly the sine waves you ask for | The additive chapter |
| Strike, bow or blow a resonator | Whatever the object does when excited | The additive chapter, and Instruments built from parts |
| Granular and samples | Pieces of a recording | The granular and sampler pages |
| Delay, comb and chorus | Delayed copies of the sound | Their module pages |
| Distortion | New harmonics made from the ones already there | The distortion page |

Distortion is the odd one. It needs a sound to work on, like a filter does, but it adds to the sound, so it belongs here.

## 4. Getting the rest of the way: subtractive routines

These all take something away.

| Routine | What it removes |
|---|---|
| Low pass filter | The top of the sound |
| High pass filter | The bottom of the sound |
| Band reject or notch | One region in the middle |
| EQ | A little from several places at once |
| An envelope on a cutoff | The top of the sound, more as the note goes on |
| An envelope on the amplitude | The sound itself, over time |

## 5. The working loop

Follow this loop for any sound.

1. Describe the target in words before you touch anything: how it starts, how it holds, how it ends, and whether it is bright or dark.
2. Pick an additive starting point from section 3. If you can't decide, start with a saw. It has every harmonic, so there is always something to remove.
3. Get close. Stop as soon as the sound is recognisably the right kind of thing.
4. Compare with the target and name the single biggest difference.
5. Apply one routine that addresses that difference. Change one thing at a time, so you know what each change did.
6. Go back to step 4.

Two rules keep the loop from stalling:

* Save often, with Ctrl+S. A saved patch costs nothing, and you can always return to it.
* If three routines in a row have not brought you closer, the starting point is wrong. Go back to step 2 and choose another one. This happens to everyone, and what you learned from the first attempt carries over.

## 6. Common routines

| What you hear | What to try |
|---|---|
| Too bright | Low pass filter, or lower its cutoff |
| Dull at the start of the note | An envelope on the cutoff with a short decay |
| The note stops dead when you release | Raise the release of whichever envelope shapes the level |
| Thin | Raise the unison, or add a second oscillator slightly detuned |
| Too clean | Distortion before the filter |
| Static, nothing moves | A slow LFO on the cutoff, the wavetable frame or the pitch. Insert Free (Ctrl+F) makes one. |
| One harsh region | Band reject, or an EQ band cutting there |
| Right tone, wrong shape over time | Leave the tone alone and change the envelopes |

Chapter 3 is two of these routines in a row: a saw to get close, then a low pass and an envelope on its cutoff.
