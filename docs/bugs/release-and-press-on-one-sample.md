# A release and a press on one sample are ordered differently by a flow's note and the patch's

Found 3 December 2026, comparing the Surge XT import that made every scene a flow with voices of its own against the one that makes a scene alone straight in the patch (docs/cli/import-surge.md, section 3.2).

## What happens

Where one key is released and another pressed on the same sample, as `render --notes "C3:0.6 G3:0.5"` plays them with no gap and as a host plays notes quantized end to end, the same modules sound a little different for the moment of the change according to whose note plays them: the patch's own, or a flow's with voices of its own, fed by MIDI notes. With 50 ms between the notes the two are the same to the bit.

## How to make it happen

Import Surge's factory Leads/Boll (a mono lead) with the command line of commit 0f9d92a3, which makes scene A a flow, and with the one after 3 December 2026, which makes it alone. Render each with `--notes "C3:0.6 G3:0.5 C3+E3:0.7" --tail 1.2 --no-limiter` and subtract: -200 dB throughout but for the tenth of a second after each change of note, about 38 dB under the sound there, and its echoes in the delay. With `--notes "C3:0.6 _:0.05 G3:0.5 _:0.05 C3+E3:0.7"`, nothing above -140 dB. Ten of 297 Surge presets tried were so, most of them mono.

## The cause

Not looked for. The two notes are given the same settings by the import (polyphony, glide, old notes), so it is in how each takes a release and a press of one sample: which comes first, and so whether the voice is taken over or begun, or how the old note is faded. Which of the two is right is not settled either.
