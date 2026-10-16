# A constant's output is declared -1 to 1 whatever its value

A constant declares its output's range as -1 to 1 whatever value it holds, so a modulation from a constant (or a constant formula) maps from the wrong range and gives nothing. Its declared range should follow its value. Found by the factory agents.

## What was found

The declaration is `Output::stereo("out", -1.0, 1.0)` in engine/src/modules/modulators/constant.rs. A modulation takes its lowest and highest from it when made, and takes new ones whenever the source's range moves (a rest set or a setting replaced; docs/engine/modulation.md, section 3). So whatever range the constant declares from its value is followed by every modulation from it as the value's rest is turned, and decides what such a modulation gives:

* Following the value exactly, from the value less the spread to the value plus it: with no spread the lowest and highest meet, and the modulation gives its minimum throughout. This is the "constant formula" case the report names: a function whose formula is a number declares that number as both ends, and gives nothing through a modulation for the same reason.
* From 0 to the value (taking in both sides with the spread): the plain constant of 1 gives the modulation's maximum, as it does now, and the import's value 0 with spread 1 still declares -1 to 1, so nothing made so far changes. But turning the value's rest moves the ends with it, so the modulation gives its maximum at any rest; only what is added to the value moves it.
* Fixed at 0 to 1: a constant of 0.3 through a modulation from 0 to 1 gives 0.3, which is what a player is likeliest to expect, but the Serum import's parted cutoffs (value 0, spread 1) would need the import to rest the value at 0.5 and the spread at 0.5; patches already imported keep the ends they were saved with.

Each changes what a new modulation from a constant gives, which is the player's ground (a module's ports and their ranges are shared ground, CLAUDE.md section 1). Recommendation: from 0 to the value, as it keeps every existing case the same and makes a constant through a modulation read as "on" at its value and "off" at 0; the modulation's minimum and maximum then say what on and off are. A test to add with the fix: a modulation made from a constant resting at 0.25 gives its maximum, and its minimum once -0.25 is added to the value.
