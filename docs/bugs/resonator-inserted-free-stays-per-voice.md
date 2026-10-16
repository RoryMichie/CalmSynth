# A resonator inserted free stays per voice

A resonator inserted free with key tracking off stays per voice, where with nothing per voice feeding it, it would be cheaper and sound the same global. Found by the factory agents; whether it is a bug or the documented rule for every module inserted free is to be settled, and documented either way.

## 1. What it is

Nothing to do with inserting free. A module's voicing is taken from its kind once, when it is added (`Document::add_named`), and is the player's from then on (docs/engine/voices.md, section 2: "a module starts as its kind usually is"); `Document::replace` changes it only for a kind whose voicing is fixed. A new resonator follows the keys, so it starts per voice; key tracking turned off after leaves it per voice. Inserted with key tracking already off it starts following, and with nothing per voice feeding it is global. Every kind whose usual voicing hangs on a setting does the same: the oscillators, the wavetable oscillator, noise, and the MSEG, by their key tracking.

Checked through `gestures::insert` with `Insert::Free`: a new resonator is per voice; with key tracking then turned off it is still per voice; one made with key tracking off and inserted follows and is global.

## 2. What to settle

Whether turning a setting that says the usual voicing should move the voicing with it. Recommended: move it when the module's voicing is still what its kind usually is for the setting as it was, so a voicing the player chose is never overruled, and say so in docs/engine/voices.md, section 2. It changes no saved patch, which carries its voicings; it changes what an edit does, so it is the player's to decide.
