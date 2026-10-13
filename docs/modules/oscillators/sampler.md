# Sampler

## 1. What it is

An oscillator that plays a sample: once, from its start point to its end point, or looping between its loop points with a crossfade. It reads at any pitch with nothing folding back, has a unison of up to 16 copies as the wavetable oscillator's, and gives out how long it has left, so a patch can add that into an envelope's release. It is per voice. A one-shot that runs out is silent until a note begins it again; it does not hold its voice, which is the envelopes' affair. With no sample, or its sample missing, it is silent.

Code: engine/src/modules/sampler.rs and unison.rs, over dsp/src/sample.rs. How a sample is found, embedded, and supplied by the controller is in docs/files/patchfile.md and docs/plugin/protocol.md.

## 2. Ports and settings

Settings:

* sample: the file. A newly chosen sample sets the root key and mode from the file, and the points' rests: start 0, end and loop from the file (a WAV's `smpl` chunk gives the root and first loop; failing it, root C4 and the loop the whole sample). A sample found again keeps the patch's.
* mode: one-shot or loop.
* root key: the key the sample sounds at as recorded, C4 to begin with; spoken and typed by name ("C sharp 5", "C#4", or a MIDI number).
* key tracking: 1. At 1 a key above the root plays a semitone faster; at 0 every key plays the sample as recorded; between, by that share.
* retrigger: every note, first note, or every trigger. A note also begins the sample wherever it has stopped. Every trigger begins it only when the trigger input opens, never for a note, so it is silent until then; a one-shot so begun holds its voice while it plays, and a voice let go silences it until the trigger opens again (docs/engine/voices.md, section 6.3).
* unison: copies, 1 to 16, 1. detune curve: 1.5. spread mode: sides or spaced. As the wavetable oscillator's (wavetable.md, section 3.4).
* random start: seconds, 0 or more, 0. Each copy starts a note so much later than the start point at most, uniformly at random.
* embedded: whether a saved patch carries the audio itself.

Inputs, each mono, connections adding:

* pitch: semitones, stereo, resting at 0.
* start point: seconds from the file's start, 0 to 60. Taken when a note begins the sample.
* end point: seconds, used in one-shot. Read as it plays, so moving it before where the sample is ends it there.
* loop start, loop end: seconds, used in loop mode. Read as it plays.
* crossfade: seconds over which the loop's end fades into what comes before its start, used in loop mode.
* detune (semitones, 0 to 12, resting at 0.2; used with two copies or more), blend (0.8; more than two), spread (1; two or more).
* trigger: a gate, resting at 0. Used only where the retrigger is every trigger.

Nudges are a hundredth of a second for the start and end points and a thousandth for the loop points and crossfade. The points are fractions of a frame, not rounded, so a slow sweep moves smoothly; as 32-bit inputs they are within a fifth of a frame at 48 kHz for a minute of sample, and within three frames at ten minutes.

Outputs:

* audio: stereo.
* remaining: mono, 0 to 600 seconds. The seconds left at the speed it is playing, the longest of any copy; 0 while looping or silent. Added into a release, it ends the voice exactly with the sample whatever the note.

## 3. How it works

### 3.1. Speed

```text
speed = (note / root)^tracking * 2^(pitch / 12) * sample rate / host rate     // frames of the sample a sample
```

The pitch reaches the module in hertz, already tracked from the note; the root tracked alike is where the sample plays as recorded. A left lane follows the left channel of the pitch, a right lane the right; one copy, or the middle copy of an odd number, follows the left. There is no reverse: the speed's sign is ignored.

### 3.2. Reading at any speed

Preparing a sample, off the audio thread when the module is first built after a change of sample, makes up to ten octave copies below it, each low-passed to half its band and halved from the one above: twice the sample's memory in all. Each copy is padded with silence for the filter to reach.

```text
read at speed s:
  s <= 1:  copy 0 (the sample itself), cutoff step 0
  else:    j = clamp(ceil(log2 s) - 1, 0, copies - 1)       // brings s / 2^j to between 1 and 2
           step = ceil((log2 s - j) * 16), held to 0..16
  position in copy j = position / 2^j
  out = windowed sinc at cutoff 0.9 / 2^(step / 16) of copy j's Nyquist, at that position
```

The sinc is Kaiser-windowed (beta 8, about 80 dB down), 16 zero crossings a side at full width, its cutoff 0.9 of the Nyquist so the transition falls below it (flat to about 0.37 of the rate, gone by 0.53). The cutoff is rounded down to one of 17 steps a sixteenth of an octave apart, a 4 percent step in the band kept, too small to hear. Each step is a polyphase table of 128 phases, read between two phases in a line, its taps summing to 1 and padded to a multiple of eight; the dot product is summed in eight lanes and then the lanes in order, the same order on every machine. So nothing folds back and the brightness moves smoothly with the speed, across copies too. Catmull-Rom alone aliases once a sample is read faster than it was recorded, which is why this is not it.

### 3.3. Points and the loop

The start, end, and loop points and the crossfade are worked out as they play, so each may move. A loop is held within the sample: its end from one frame to the last, its start at least a frame before its end, its crossfade within its length and within the frames before its start. The end point is not used in loop mode, and the loop is not held within the start and end points: a start after the loop's end goes round into the loop at once. A position past a moved loop's end goes round at once; one before a moved loop's start plays on into it.

Within the last crossfade frames before the loop's end, a second read a loop's length back is faded in:

```text
t = (position - (end - crossfade)) / crossfade
r = correlation of the fade's two stretches (the loop's last crossfade frames, and those before its start),
    over every channel, held to 0..1; 1 where either is silent
a = 1 - t, b = t, both scaled by 1 / sqrt(a^2 + b^2 + 2 a b r)
out = a * read(position) + b * read(position - loop length)
```

which is a straight crossfade for stretches alike and equal power for unrelated ones, keeping the level wherever the two are alike to that degree. r is measured over every frame of a fade of 256 frames or fewer, and at 256 places spread by the golden ratio through a longer one, so it costs little and no spacing falls in step with a period; it is measured again only when the loop moves (at most 256 products a channel a sample while it moves).

### 3.4. Unison

The detune, blend, gains, spread, and spread mode are the wavetable oscillator's (wavetable.md, section 3.4). Each copy has its own place in the sample; a left lane reads the sample's left channel and a right its right; the middle copy of an odd number is read once, for both channels. A voice plays until its last copy runs out. The random start delays only, since a sample has nothing before its start to go to; the draws come from the voice's own seeded stream, the middle copy drawing once, so they are the same whatever the host's blocks.

## 4. Measured

dsp's tests hold: the sample read at its own speed within 1e-3; pitch within 1e-4 from -12 to +31 semitones; 15 kHz read 2, 3, and 5.5 times as fast 60 dB down or more; 2 kHz within 1 percent at 1.5, 3, and 6 times; the memory under twice the sample's; and a crossfade taking a mismatched loop's jump of 0.38 below 0.14 a sample. `reading_costs`, ignored by default, prints the cost of a read at several speeds.

## 5. Tests

testing/tests/sampler.rs: at its root key it plays the sample as it is; an octave up twice as fast; without key tracking every key as it is; a one-shot silent once run out with the key held; a loop playing on past its end; an end point moved as it plays ending it there; a loop moved as it plays playing its new length; a newly chosen sample setting the points and one found again keeping them; a patch saved with the points as settings playing as it did; the remaining output; a note beginning at its start point; the same samples whatever the blocks, points and crossfade moving; two copies undetuned the same as one to the bit; two copies 12 semitones out an octave below on the left and above on the right; spaced copies at their places, and spaced with no spread the same as sides; unison the same whatever the blocks in both modes; the random start the same whatever the blocks; silence with no sample; an embedded sample saved and loaded to the bit; one not embedded found at its path or left missing; one found again but different marked changed; and a missing sample supplied by the controller keeping its settings.

dsp/src/sample.rs: the readings and measurements in section 4; the end point; loops of whole periods seamless; a moved loop going round where it is now; loops held within the sample; likeness near 1 for stretches whole periods apart and near 0 a quarter period apart; the crossfade's gains; the seconds left; and a stereo sample keeping its sides.

## 6. Open

* With an odd number of copies, the sampler alternates its flat and sharp sides from the first detuned pair the other way from the wavetable oscillator (whose order is Vital's): its pair 1 has the left flat, the wavetable's the left sharp. Even numbers agree.
* Not built: loop points found by ear and arithmetic (a command moving the loop's end to where the audio best matches its start, by normalised cross-correlation near where the player put it); a root found by the sample's pitch, offered and not imposed; a sustain loop kept while the key is held and played through on release, as `smpl` and SoundFont have; ping-pong and reverse; multisampling, possibly as a module of its own; the sample made a wavetable by slicing it a cycle at a time.
* Embedded audio is stored as 32-bit floats through zlib, which saves little, as their low bytes are noise. Kept at the file's depth, each sample less the one before, bytes split into planes before zlib, would be lossless and smaller; FLAC's prediction smaller still. REAPER keeps a plugin's state in its undo history, so a large embedded sample may make undo heavy; not yet measured.
