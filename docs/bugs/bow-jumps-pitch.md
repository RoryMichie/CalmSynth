# The bowed string kit jumps pitch on some keys

The bow jumps pitch on some keys. Found by the factory agents.

## What was found

testing/tests/kit.rs, `survey_held` (KIT=bowed), the bowed string preset held two seconds on every key from E1 to E7, its pitch in each tenth of a second:

* In the attack, D sharp 2 to F2 (keys 39 to 41) speak first on a higher register, 700 to 1900 cents up (the fifth above the octave and the twelfth) for one or two tenths, then settle on the note; B1 (35) drops an octave for a tenth at 0.2 s. The bass from E1 to A1 sits 20 to 30 cents sharp for the first half second to a second and a half before settling at 6. This is the bow's slow settling (30 periods, so half a second at C2), which the dead end of the friction that grips and of speeding the settling did not cure.
* On D sharp 7 (99), held, by the strings output, a subharmonic at half the note sits 15 dB under the note: the bow slips every other period. Through the body the pitch reads an octave down on D7 (98) as well.

Each key's pitch is otherwise within 10 cents once settled. A cure for the attack is the player's (force and acceleration matched at the start, Guettler) or a friction that grips; for the top, a bow width, or a force that rises toward the treble. Either changes how the bowed string sounds on every key, so it is not done without listening.
