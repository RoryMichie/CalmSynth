# Nimbus

## 1. What it is

Surge XT's Nimbus, its wrapping of Mutable Instruments' Clouds, Emilie Gillet's texture synthesizer: it records what comes in and plays it back as grains, stretched, as a looping delay, or through a phase vocoder, then through its own diffuser, pitch shifter, filters, reverb, and feedback. Much of its granular work the granulator also does; Nimbus is Clouds whole, with its sound.

Its controls are Surge's, not natural units, as they are Clouds' knobs and not quantities.

Code: engine/src/modules/nimbus.rs (Nimbus), over dsp/src/clouds/. Ported from sst-effects' Nimbus.h and NimbusImpl.h (GPL-3.0-or-later), Clouds' own code (MIT), and stmlib's pieces (MIT); CREDITS.md, section 4, lists each file.

## 2. Ports and settings

* **audio** in, stereo.
* **position**, adds, 0 to 1. Default 0. Where in the recording it reads; 0 is the newest.
* **size**, adds, 0 to 1. Default 0.
* **pitch**, semitones, adds, held from -48 to 48. Default 0.
* **density**, adds, -1 to 1. Default 0. Clouds' 0 to 1, centred.
* **texture**, adds, -1 to 1. Default 0. Likewise.
* **spread**, adds, 0 to 1. Default 0. Clouds' stereo spread.
* **feedback**, adds, 0 to 1. Default 0.
* **reverb**, adds, 0 to 1. Default 0.
* **freeze**, a gate. While open, nothing new is recorded.
* **trigger**, a gate. Its rising edge is a trigger to Clouds for one block: a grain in the granularizer, the window begun again in the pitch shifter, a tapped loop length in the looping delay. Clouds has this input; Surge's effect leaves it unconnected.
* **mix**, adds, 0 to 1. Default 0.5.
* **audio** out, stereo.
* **mode**, a setting: granularizer, pitch shifter (WSOLA), looping delay, or spectral madness (the phase vocoder). Default granularizer.
* **quality**, a setting: 32k 16-bit stereo, 32k 16-bit mono, 16k 8-bit stereo, or 16k 8-bit mono. Default 32k 16-bit stereo.

Changing the mode or quality builds the module anew and its recording starts again, as a change of quality does in Clouds anyway. Global when made.

## 3. How it works

Clouds runs at its own 32 kHz in Surge's blocks of 8 frames of 16-bit stereo: its grain sizes, buffer lengths, and 16-bit and 8-bit (mu-law, at 16 kHz) recording count samples at 32 kHz and are its sound. The sound is taken to 32 kHz by a Lanczos resampler of four lobes (sst-basic-blocks', as Surge's), held to plus or minus 1 and made 16-bit, run through Clouds a block at a time as each block's eighth frame comes in, and brought back to the engine's rate by another Lanczos resampler. Every step is a sample of the engine's rate at a time, so it is the same whatever the host's blocks. Clouds' own dry/wet is held at 0.99999, as Surge's (Clouds reads past its crossfade's end at 1); the module's mix does the mixing.

The way back waits until 24 of Clouds' frames have come before it reads, which keeps it ahead of what it reads: up to 0.75 ms late, not declared as latency, as Surge declares none.

Control mapping each block: position, size, spread, feedback, and reverb held 0 to 1; density and texture (x + 1) / 2; pitch held to plus or minus 48; Clouds' gate follows the freeze.

### 3.1. Where it differs from Clouds and Surge

* Clouds' random numbers are this instance's own seeded stream, where stmlib's is one for the program, seeded 0x21: the grains' timing and pans, the glitches, and the spectral randomness differ from Surge's, as Surge's own do from one instance to the next.
* Where Clouds reads past what it has, this stays inside: the crossfade's one-past-the-end read, the grain table's 257th point, a read index outside the buffer (brought round fully, the same for every index Clouds makes), the warp's reads past the replayed magnitudes (read as nothing), and the correlator's last word. The correlator's shift by 32 bits is no shift, as on the x86 Surge runs on.
* The phase vocoder's transform is CalmSynth's own, a complex one of 4096 points, laid out and scaled as ShyFFT's; its rounding differs from ShyFFT's in the last bits.
* Clouds' lookup tables are worked out at the start from the formulas that made them (clouds/resources/lookup_tables.py), in double precision, where Clouds' are printed to ten figures; the half-band filter, a Remez design, is copied.
* The trigger input, which Surge does not connect.

## 4. Measured

A C major chord through each mode with density 0.6, size 0.5, reverb 0.4, and feedback 0.3: all four heard, trailing 60 dB in about 3 s through Clouds' reverb. Twenty seconds of a dense cloud rendered in 0.45 s.

At a position of 0.3, near the start the grains read the silence recorded before the sound, the longer the recording (mono and 8-bit qualities record longer) the longer. That is Clouds, not a fault.

## 5. Tests

* dsp/src/clouds/mod.rs: `every_mode_and_quality_makes_sound_and_stays_finite`, half a second of a 220 Hz sine then silence, each mode in each quality heard, finite, and within full scale; `frozen_the_granularizer_plays_on_over_what_it_held`, grains heard a second after the sine ends, and silent unfrozen; `the_same_seed_plays_the_same`.
* testing/tests/surge_reverbs.rs: `nimbus_is_the_same_whatever_the_blocks_in_every_mode`, a saw wholly wet in each mode with the pitch, a trigger, freeze, texture, and position moved as it plays, to the bit in odd blocks, finite, within full scale, and heard.
