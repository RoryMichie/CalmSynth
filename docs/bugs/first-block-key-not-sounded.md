# A key pressed in the first block an instance is ever given is not sounded

Found 9 December 2026, hosting the plugin in CalmDAW (kb/repos/calmdaw), which could give a new instance a note in the first block it processed. A host that runs a plugin before it plays it anything, as REAPER does, never shows it.

## What happens

A note-on at sample 0 of the very first `process` call after an instance is first activated makes no sound, for as long as the key is held; the same note-on in the third block sounds as it should. The call succeeds and the output is silence to the bit. It is so for a CLAP note event and for a MIDI event alike, with the transport playing or stopped.

## How to make it happen

Load build\CalmSynth.clap with any host, activate it at 48 kHz with blocks of up to 512 samples, and make the first `process` call one of 256 samples with a note-on for key 69 at sample 0 and a transport saying 120 beats a minute. Forty blocks on, every sample is 0. Give the note-on in the third call instead and the output peaks at about 0.148, as this machine's init patch does from the command line. CalmDAW's `host\tests\calmsynth.rs` did this before it was made to give each plugin a block of silence at activation (`Hosted::activate` in its host\src\lib.rs); taking that block out brings the silence back.

## The cause

Not found. What is ruled out: the engine alone sounds a key pressed at sample 0 of its first block (plugin/src/patch.rs holds it for the default patch, and `render --notes` for this machine's init patch), so it is in what the plugin's first block does that a later one does not. The first block is the only one that sends the engine the host's tempo ahead of the key, `tempo_sent` differing from the host's for the first time, and the first to tell it where the song is; both are events at sample 0, sorted ahead of the press.
