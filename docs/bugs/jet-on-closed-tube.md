# A jet on a closed tube does not speak steadily

A jet on a closed tube does not speak steadily. Found by the factory agents.

## What was found

testing/tests/kit.rs, `survey_held`, every key held two seconds, the pitch in each tenth of a second:

* The flute with its part a closed tube of modes (KIT="jet tube"): from E1 to C sharp 2 no pitch is found at all; from C sharp 2 to C sharp 4 (37 to 49) it hops from tenth to tenth between the note, its third harmonic (+1700 cents), and a sixth above (+810); from E4 up it speaks steadily on the note. The jet's travel is tuned to a bore (`tube::jet_tuning`, from the decay and the bell as a bore has them), not to the tube's modes, so below the middle the jet's delay does not sit against the tube's first mode and the loop finds whichever mode is nearest in phase.
* The flute with its bore closed at the mouth (KIT="jet closed bore") speaks steadily but 1200 to 1560 cents flat: the jet tuning takes the bore as open at the mouth, a whole period for the trip, where a closed bore's trip is half the period, and the loop speaks well below the note.

A cure is a jet tuned to the part it is on: for a closed bore, the tuning with the trip a half period; for modes, the jet's travel set from the first mode's phase rather than a bore's. Both change the sound of those pairings, which no preset uses.
