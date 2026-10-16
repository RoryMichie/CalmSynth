# MIDI notes' transposing example is unchecked

MIDI notes' description (engine/src/about.rs) transposes by "a function of x + 4", and docs/engine/voices.md, section 2.2, by "a gain adding 4"; neither has been tried in the controller. Try both, and make the description and the doc say what works. The public manual says only "adding 4 semitones" until then.
