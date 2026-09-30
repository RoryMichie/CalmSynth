# CalmSynth: Open

Choices Claude made alone on 30 September 2026, while Rory was away with leave to add modules, each Rory's to overrule.

* **The echo's feedback is dB a repeat, not T60.** decided.md has every feedback in delays as T60; Rory's own remark that user-facing delays might want a flat dB a repeat was taken for the echo, whose repeats a player counts, and T60 kept for what resonates: the reverb, the string, and the comb. The controller could say the other number as a consequence ("-6 dB a repeat: 60 dB down after 10, 3.75 seconds at 375 ms"); it does not yet.
* **Times in the follower and compressor are 60 dB of the way,** as an envelope's decay is, not the usual time constant of 63 percent: a compressor's attack of 20 ms here does what one of about 3 ms does on most compressors. Consistent within CalmSynth, and a trap for anyone bringing settings from elsewhere.
* **The string's top decay is at 4 kHz,** or twice the note, where the reverb's is at half the rate, as a one-pole loss pinned there changed nothing that can be heard (built.md).
* **The splitter starts exact,** 6 dB an octave, as Rory asked for bands that add up to the sound; Linkwitz-Riley is a setting away.
* **The attack has no shape setting,** where Rory asked for exponential or timed per stage: it was always timed, a straight line of its length, so it has only its halfway input. An exponential attack, charging towards a level above full as an analogue one does, could be added. The names "decay shape", "release shape", and "attack halfway" and the rest are Claude's too.
* **Default voicings.** The echo and reverb start global, so that a patch does not quietly make a reverb for every voice; the delay, chorus, flanger, and others follow what feeds them; the string is per voice.
* **Not built:** cycles through a delay run a chunk at a time (a delay promising a chunk of latency could stand for a cycle's delayed connection, so that loops of one's own are cheap), linear-phase bands for the splitter, the OB-Xd and Surge's other filters, a digital mode for the delay that crossfades rather than bends when its time jumps, and saying derived numbers in the controller.
