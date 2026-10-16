# Bowed bars are quiet in the bass and silent in the treble

A bow on a bar is 15 dB down at C2 and C3, and silent at C7. Found by the factory agents.

## What was found

testing/tests/kit.rs, `survey_held`, every key held two seconds, RMS in dB of the audio output:

* The bowed string preset with its part a bar (KIT="bowed string bar"): C2 -39 and C3 -36 settled, where the bowed string's strings are -26; from C4 (60) up -60 to -170, dying through the note. Its treble top decay of 0.02 s and its plate body heard in place of the part leave the bar's fundamental alone, and the bow cannot keep that going.
* The marimba with a bow (KIT="bowed bar"), velocity 0.5 and force 0.5: steady at -23 from E1 to G2; from C3 up it dies while held, faster the higher, to nothing by C6.
* The same at velocity 0.5 and force 0.9: from G3 up it keeps growing over the two seconds, past full scale (+11 dB at E4, +15 at A sharp 4).

The cause is how a bow meets a part of modes. The bow feels the modes' sum at the strike point as the part's speed there, and the part yields to the bow's force as the modes' drive over their loss, so its admittance at a mode's peak is the strike point's shape squared, times the mode's weight, times `modal::DRIVE` times the decay, over 2 ln 1000. That is a number of the modal bank's own scale, not the string's (where the bow's force goes half each way along the string), and it falls with the decay: so a bar whose treble rings 0.3 s or less presents too little for the friction's falling slope to overcome its loss, and a bass bar too much, ringing up until the friction's tail holds it. The evening, measured from 0.15 s to 0.55 s, also misreads a sound still building, and raises it by up to 36 dB.

A cure is the bow made to meet a part of modes as it meets a string: the modes' admittance at the strike point normalised to a string's, so that a bow's velocity and force mean the same on any part. That changes how every kit with a bow on modes sounds, and wants listening to choose the normalisation.
