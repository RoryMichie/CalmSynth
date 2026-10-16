# Voice sum

## 1. What it is

Where each voice ends and all the voices are added together. Everything before it runs once for each note; everything after it runs once for the whole instrument, so shared effects such as a reverb go after it. Every patch has one (the starting patch adds it), and it cannot be inserted, deleted, or replaced. Its kind is "summed voices", as a patch file has it; its short name is "voice sum". Code: `SummedVoices` in engine/src/modules.rs.

It is a gain for every voice: it has the gain module's ports and the same voice code (engine/src/modules/mixing/gain.rs).

## 2. Ports

Inputs:

* audio: the sound of each voice, stereo.
* amplitude: a plain multiplier, rests at 1 when inserted (the starting patch rests it at 0.25, so that four notes together cannot pass full scale). What is connected multiplies, so an envelope connected here shapes each note. Host range 0 to 2.
* dB: in decibels, rests at 0. What is connected adds, in dB. Host range -60 to 24; a new modulation runs from -6 to 6. The engine maps the dB to a gain before the module sees it (`Input::decibels`, `Map::Decibels`), so what multiplies the dB input scales the gain.

Output:

* audio: every voice's sound added together.

Per voice:

    out = audio * amplitude * 10^(dB / 20)

At 0 dB the gain is exactly 1. `decibels::gain` in dsp/src/decibels.rs holds the dB within 200 either way, so no number of dB makes an infinite gain.

Voicing is per voice and fixed. The module's output counts as one signal: a follow module after it is global, and a per-voice module fed from it hears the sum in every voice.

## 3. One signal into the sum is added once

The voice sum's job is to add the voices, not to multiply anything. Sound that is already one signal, connected to the sum's audio input, is added once, as it is, whatever voices are sounding. Such sound comes from a module that plays for all voices (global, or a follower that settled global), from another sum, or from the whole half of a module of two halves (an instrument kit's). Handing it to every voice to be summed again would make it as many times louder as there are voices, and step it down as they end.

`Document::connections_played` does this: each such connection is played as one from the same output to everything the sum feeds, in the way of the sum's own connection (same side, adds or multiplies as that connection does, delayed if either is). The patch keeps the connection as it was made, and the tree shows it so.

Consequences:

* The sum's amplitude and dB, and an envelope on them, do not touch such sound; a gain of its own before the sum shapes it.
* It sounds with no key held, and a kit's room rings on after the voices end.
* A gain set to global between per-voice modules gives the sum one signal, so a chord is its notes added together.
* Modulation of the sum's parameters is unaffected.

## 4. Tests

* testing/tests/voices.rs: `a_chord_is_the_sum_of_its_notes`; `sound_for_all_voices_into_the_sum_is_added_once_whatever_is_played`; `a_gain_told_to_be_global_before_the_sum_gives_one_signal_which_the_sum_adds_once`.
* testing/tests/gestures.rs: `a_whole_half_goes_into_the_voice_sum_and_is_added_once`.
* testing/tests/document.rs: `the_output_and_the_summed_voices_are_what_they_are`; `what_comes_after_the_summed_voices_is_global`.
* testing/tests/signals.rs and rests.rs hold the dB, shared with the gain: a sine adding -6 to 6 dB while an envelope multiplies the amplitude; an amplitude of a half at -20 dB as a twentieth; dB set while playing move evenly in dB.
