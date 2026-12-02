# Tidying

Tidying a patch folds the gains, pans, and dry wets that only trim a neighbour's sound into that neighbour's minimixer (minimixer.md), and takes out those that do nothing, the sound the same (Rory, 3 December 2026: "we added a minimixer which can replace all these pan and volume things"). Every import ends with it (docs/cli/import.md, import-surge.md), so an import makes a level the plain way, a gain where the synth it reads has a level, and need not know what is on either side of it; a new import gets the same for nothing. The command line's `tidy` does it to any patch file. Code: editing/src/tidy.rs, `calmsynth_editing::tidy`, which says what it did, a line to each module gone.

## 1. What is tidied

A trim is a gain or a pan. Each is tried three ways, in this order, over and over until nothing changes:

* **Out:** at rest (amplitude 1, 0 dB, pan 0) and moved by nothing, it is removed, and everything that fed it is joined to everything it fed.
* **Up:** fed by one module's first output for sound and nothing else, that output feeding nothing else, its amplitude and dB become that module's minimixer's output amplitude and output dB, its pan the output pan. Where its sound goes on into a dry wet's wet, they become the wet amplitude and wet dB instead, which are the same while the dry is at nothing, and leave the dry wet free to be folded after. Into a gain or the voice sum, they become its own amplitude and dB.
* **Down:** feeding one module's first input for sound and nothing else, that input fed by nothing else, they become the minimixer's input amplitude, input dB, and input pan; only where the minimixer's dry and auto gain are at rest, as the dry is the sound before the input's gain and auto gain undoes it.

Then each dry wet: where its wet is one module's whole sound, and its dry is fed by exactly what that module's first input for sound is fed by, its levels become the module's minimixer's dry amplitude and wet amplitude, and it is removed. The module's output amplitude, dB, pan, and auto gain must be at rest, as they come after the mix. An effect made of several modules keeps its dry wet, as no one of them hears the dry.

What moved a trim's input moves the input it became, by the same modulation, renamed nothing. An input that already does something takes a level on top of its own where the two combine alike: amplitudes multiply where everything connected to both multiplies, and dB add where everything connected to both adds. A pan goes only onto a pan at rest.

## 2. What is left alone

* A trim that is muted, soloed, bypassed, stacked, or has its own minimixer in use; and any whose neighbour is soloed, bypassed, or stacked. A bypass passes a minimixer by with its module, so a level folded into a bypassed effect would be lost. A muted neighbour takes a trim, being as silent either way, but not a dry wet, whose dry would be silenced with it.
* One of the kinds every patch has, but for the voice sum as the neighbour.
* Anything within a flow that came from a flow file, so that the flow stays what its file holds.
* A trim with a connection that is delayed or to one side.
* A trim moved by something, unless its neighbour is played as it is: governed by the same metamodules, in the same flow, at the same rate, and of the same voices. One for all voices that nothing per voice moves is also folded up into a neighbour per voice, each voice then taking the level their sum took. A trim nothing moves is the same on either side of a flow's edge, a change of rate, and the sum of the voices, so it is folded across them; but not into or out of a compander, a mid or side part, a stack, or an undersampler.

Each fold is made on a copy of the patch and kept only where no connection became delayed, no pair was already joined, and every other module is per voice or not, and of the same group, as before. So a gain for all voices that sums a voice's sound stays where the module after it follows its inputs and would become per voice.

## 3. How close

A gain at rest taken out is the same to the bit. A fold multiplies in another order, so it is the same to within rounding: over every 40th of the 11,357 Serum and Surge XT presets in the corpus, the import tidied against the import untidied, a note of 1.5 seconds and its tail, was the same to the bit for 199 of 284 and nowhere more than -99 dB apart (3 December 2026).

A minimixer in use is two more bodies of its module (minimixer.md, section 4), which cost about what the gain did.

## 4. Tests

testing/tests/tidy.rs: a gain at rest out to the bit, and nothing more to tidy after; a level into the oscillator before it; what moved it moving the minimixer; a level whose source is heard elsewhere into what it feeds; a pan; a dry wet with a level before it; a dry wet over two modules left; a gain after the voice sum, moved for all voices, becoming the sum's own; a muted trim, a bypassed neighbour, and a gain after the sum moved per voice left; and a sum left whose going would make the module after it per voice.

## 5. Open

* A dry wet over an effect of several modules stays. A flow around them, with a minimixer of its own, would take it.
* `tidy` is not in the controller or the protocol: a live instance's patch is saved, tidied as a file, and loaded.
* The names of modulations still say what they moved first: "LFO 1 to Osc A volume dB" now moves Osc A's minimixer.
