# Principles

The rules that cut across the whole synthesizer, each stated once with its reason. Where a rule has a mechanism, the file that describes it is named.

## 1. Every number is one a player can reason with

A player working by numbers rather than knobs must be able to work out in their head what a change will do, and to read a preset by what each number means. So:

* Every input is in natural units: hertz, seconds, plain multipliers; pitch in semitones; loudness and drive in dB. A connection adds or multiplies in those units. docs/engine/modulation.md, section 1.
* A modulation is a straight line from a minimum to a maximum, mapped from the modulator's declared lowest and highest. The shape of a modulation is the modulator's, never the connection's. docs/engine/modulation.md, section 3.
* A time is given as the kind of thing it times is given everywhere else, so that a number brought from another instrument, a manual, or a paper means here what it meant there. There are two kinds, and they are the same exponential curve named at different points:
  * What chases a target is a time constant, tau, the seconds to go 63 percent of the way (1 - 1/e): the attack and release of the compressors, the followers, the vocoder, the buffer glitch, and the lag, and a smoothing. It is what most compressors show and what the papers use, Giannoulis, Massberg, and Reiss's among them. Each sample keeps e^(-1 / (tau * rate)) of the way still to go (engine/src/modules/dynamics.rs).
  * What rings out to silence is a T60, the seconds to fall 60 dB: an envelope's exponential decay and release, and every decay below. It is what every reverb shows, and what a player hears as "how long it lasts".
  * One is the other times ln 1000: T60 = 6.908 tau. Until 28 November 2026 every time was a T60, so a compressor's attack of 20 ms did what 3 ms does elsewhere, which caught settings brought in (Rory: "I've been bitten one too many times by the weird compressor attack/release values we have"); patch format 13 divides the old ones out (docs/files/patchfile.md, section 4).
  * A glide is neither: it is the time to arrive, the note's exactly and the lag's to 99.9 percent.
* Feedback in something that resonates (the reverbs, the string, the comb) is a decay time, T60, the seconds it takes to fall 60 dB, turned into a gain per trip round its loop:

      g = 10 ^ (-3 * loop_seconds / T60)

  The echo is the exception: its repeats are counted by a player, so its feedback is dB a repeat.

## 2. Two ways to modulate

Most patches should need no second look at what a modulator is doing. Two ways carry nearly all of them:

* The input rests at 0, or at its lowest useful value, and every modulation adds.
* The input rests at its top (a cutoff at 20 kHz) and the modulator multiplies from 0 to 1. This suits an MSEG, whose curve is then the input's shape.

Both on one input are for fringe cases, and are supported. A cutoff multiplied by a straight line from 0 to 1 hangs at the top and dives at the end, as octaves are heard evenly and hertz are not; for an even sweep put a function between the modulator and the cutoff, such as `2 ^ (10 * (x - 1))` for ten octaves below the rest. docs/engine/modulation.md, section 5.

## 3. Names move a player's mind the right way

A name is chosen for what it leads a player to expect. The gain's plain multiplier is "amplitude", not "gain", "level", or "signal": the envelope that goes there is the amplitude envelope, an oscillator there is amplitude modulation, and amplitude is the number dB are the logarithm of; "signal" already names what goes in at a modulation. Names are also chosen for typeahead: a new module is named by its kind's short name and a number with no space ("VA1"), and no short name ends in a digit ("korg", not "K35"), as a trailing digit would be heard as part of the number. The output's short name is "master", so that typing m finds it.

## 4. Sound and parameters are one kind of signal

Every port carries a stream of numbers at the host's rate, and any output may go to any input. Sound and a parameter differ only in channels (sound has two; a parameter one, unless it pays to have two, as pitch, phase, cutoff, pan, and a modulation do) and in how the controller joins them. Every signal is audio rate: there is no control rate, so every connection means the same thing and a modulator can move anything at any speed. docs/engine/graph.md, section 2. The one exception is partials (docs/engine/partials.md, section 2), lists of sines worked a frame of 64 samples at a time within a chain, as working a thousand sines' worth of arithmetic every sample would cost a thousand times what the sound gains; what reaches them at the rate of sound is taken once a frame.

## 5. Every modulator gives out sound

An envelope, a macro, the note, and every modulator give out sound, keeping their declared lowest and highest. Connected to an input for sound it goes straight in; to a parameter, by way of a modulation, as sound does. It hurts nobody, and a use nobody foresaw just works. The modulation module alone does not, being the connection itself, in its target's units.

## 6. The voice sum adds and never multiplies

The summed voices are where a voice ends: each sounding voice's sound, times its amplitude, added together. Sound that is one signal and not one for each voice (a module for all voices, the whole half of a kit, another sum) connected to the sum is added to what it gives once, whatever voices sound, and is not handed to every voice to be summed again, which would make it as many times louder as there are voices and step it down as they end. A modulation from every voice into a global module is not summed either: it brings the newest sounding voice's value, as what moves one thing for the whole patch is one value, and a sum would swing further with every note held (an LFO per voice on an effect after the voices; Serum, Vital, and Phase Plant do the same). docs/engine/voices.md, section 5.

## 7. The plan holds no state, and the audio thread never allocates

The plan is only the schedule. State belongs to modules, is allocated once at full size when the module is made, never moves, and outlives plans for as long as the patch contains the module. An edit builds state only for what it added. The audio thread never allocates, frees, locks, or waits. docs/engine/state.md.

## 8. Determinism

* **The same samples whatever the host's blocks,** and whatever voices are run together or split among threads. This costs next to nothing (a count of samples, chunks counted from the start of the stream) and is what lets the reference scheduler catch mistakes bit for bit. docs/engine/planning.md, section 4; docs/testing.md.
* **The same samples on every machine,** where it is cheap: transcendental functions from libm, not the platform's C library; an exp2 and Fourier transforms of our own, whose arithmetic is in a fixed order. Builds target x86-64-v2, which changes no sample.
* **Speed before determinism across machines** where the two part by more than a quarter. The one place this is taken: the string's allpass chains use the fused multiply-add where the processor has it, which rounds once where two instructions round twice, so a machine with it and one without differ in the last bits. On any one machine the bits are the same, and the reference shares the code. docs/engine/performance.md, section 6.
* **The order of connections is part of the patch,** since floating-point sums in another order give other bits.

## 9. Latency is the engine's

A module declares its latency, fixed for its life; the planner pads every early path so everything arrives together, and tells the host the latency of the output. A cycle is broken by one sample of latency on a connection marked delayed, as Phase Plant's Aux does it, and not by a chunk or a block. docs/engine/planning.md, sections 2 and 3.

## 10. Oversampling is the host's

The engine runs at whatever rate it is given, and no module assumes one. REAPER's oversampling sends a plugin a higher rate and nothing else, so it works with nothing added, and the plugin cannot tell it from a project at a high rate. A module whose algorithm leans on oversampling (the distortion) has its own, as a setting; so has the wavetable oscillator, off until a player asks, for the sidebands of its warps and of phase modulation. A flow may run everything within it at a multiple of the host's rate, crossing back only at its edge (docs/engine/flows.md, section 9); a module there leaves to the flow what the flow already does.

## 11. What is outside the engine

* The DSP core knows nothing of hosts, plugin formats, or the controller; dsp knows nothing of modules. docs/plugin/clap.md wraps the engine.
* The interface is out of process, over a Unix domain socket, because every host has focus quirks in plugin windows that differ by host, version, and machine. docs/plugin/protocol.md.
* The host's parameters are the macros, then a pool of slots that the patch's rests and settings take. docs/plugin/clap.md.
* There is no limiter: the plugin turns a sample that is not a finite number into silence, and the rest is the host's.
* Windows only, tested in REAPER.

## 12. Tests and benchmarks come first

The test suite and the benchmarks exist before the features they cover, and are the grounds for any claim of stability. docs/testing.md, docs/engine/performance.md.

## 13. Licence

GPL-3.0-only. Code may be ported straight from Surge XT and Vital (both GPL-3.0-or-later, taken at 3); CREDITS.md lists every ported file.
