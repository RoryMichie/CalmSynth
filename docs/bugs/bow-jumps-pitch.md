# The bowed string kit jumps pitch on some keys

The bow jumps pitch on some keys. Found by the factory agents.

## What was found

testing/tests/kit.rs, `survey_held` (KIT=bowed), the bowed string preset held two seconds on every key from E1 to E7, its pitch in each tenth of a second:

* In the attack, D sharp 2 to F2 (keys 39 to 41) speak on the note for a tenth, then from about 0.15 s to 0.35 s on the twelfth (+1900 cents) or a fifth over the octave (+710), then settle on the note: the bow slips two or three times a period, Guettler's multiple slipping, the bow gathering speed too fast for its force. The bass from E1 to A1 sits 20 to 30 cents sharp for the first half second to a second and a half before settling at 6; by the strings alone, with no body, it is 11 to 16 cents sharp from 0.5 s to 0.7 s, so it is in the string and not the measure. This is the bow's slow settling (30 periods, so half a second at C2).
* At the top, by the strings output with no body, half the note sits 20 dB under it on A sharp 6 (94), 27 on B6 (95), and 31 on D sharp 7 (99), where on D sharp 7 the third harmonic is also 4 dB over the first; the keys between are 70 dB or more under. Which keys it falls on moves with the strike point.
* D7 (98) through the body reads an octave down, but its half note is 59 dB under the note there and 76 dB by the strings alone: the measure (`pitch_near`) misreads a note that the body has left nearly a pure sine. It is not a fault of the sound.

Each key's pitch is otherwise within 10 cents once settled, and from A6 up 5 to 12 cents off, the sign changing from key to key.

## What was tried

Each against the same survey, the preset at its rests (speed 0.2, force 0.9):

* The bow landing over at least so many periods, where the 15 ms of `TONGUE` is less, as Guettler's limit on the bow's acceleration rises with the note: over 4 periods, keys 39 to 41 speak on the note throughout, but E1 to A1 drop an octave (two periods to a slip) for tenths at a time from 0.3 s to 0.7 s, and the bass is no less sharp; over 8 or 16 periods the octave drops last longer, and 35 to 43 begin on the twelfth.
* The force landing with the speed, so that their ratio holds through the attack: alone, E1 to F sharp 1 go to the octave above (two slips a period) or below for most of a second; with the 4 periods, much as the 4 periods alone.
* At the top: a force of 0.7 takes the half note on every key from F sharp 6 to C7 to 52 dB under or less, and 0.5 to 87 dB or less but for D sharp 7 (44); a faster bow (0.3) or a point of 0.1 or 0.18 does not, and 0.18 makes B6's half note 8 dB under. The top is above the most force the bow can take there, which on a real string falls with a shorter vibrating length.
* A friction that grips was tried before, in a copy of the loop and on the kit's string: see `friction` in engine/src/modules/kits/instrument.rs.

## What is to be chosen

Nothing internal cures all three: the attack and the bass are one regime, near the edge of what the friction curve allows at the preset's force, and moving the attack one way brings the octave drops in the bass. The cure at the top is less force there, which is the player's: either the bowed string preset's force lower, or force made a pair, "bass force" and "treble force", as the decays and points are, so that a preset can rest it at 0.9 in the bass and 0.6 at the top. The pair is the cure recommended, because the most force a bow can take does fall toward the top and a single number cannot say so; it is a new pair of inputs and names the player meets, and it changes every patch that bows. The attack would then want listening, with the landing over 4 periods, against the octave drops it brings in the bass.
