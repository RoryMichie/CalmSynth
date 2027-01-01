# Taking a recording apart

`calmsynth separate <recording> -o <folder>` takes a recording that plays several instruments, such as a jingle's bass, lead, chords, and drums, into a WAV file for each, to be modelled by itself with `imitate` (docs/cli/imitate.md). Nothing is learnt from other recordings: each instrument is found from what its own partials do. Together the files add up to the recording.

The controller's Import sample to model does the same when Pick one instrument from it first is checked (docs/controller/dialogs.md, section 14).

Code: cli/src/separate.rs; the command, `separate_command` in cli/src/app.rs.

## 1. The command

```
calmsynth separate <recording> -o <folder> [--threads 0]
```

It reads what `imitate` reads, up to 90 seconds, and writes each part to the folder as "<recording> <part>.wav", at the recording's rate and in both its channels. It says each on a line in JSON, the most of the sound first:

```
Part: {"part":1,"name":"Bass","said":"Bass, C2 to G2, 14 notes, 44 percent of the sound","share":0.44,"wav":"...\\jingle bass.wav"}
```

and last, "3 instruments found in jingle.wav." The share is of the recording's power.

## 2. How it hears them

The recording is read in windows of about 70 ms, an eighth of one apart.

1. **Tones and hits.** What holds still through time, a tone's partials, and what holds still across frequency, a hit, are told apart by medians each way: each bin's over about 100 ms, shorter than a fast note, and each window's over about 180 Hz.
2. **Notes.** In what holds still, each window's notes are found one at a time, the loudest first: the pitch whose harmonics stand highest, each heard as the square root of its level, taken out before the next is looked for. A pitch with none of its first three harmonics, or whose harmonics are all at even or all at third places of another, is passed over; so is one without its first or second harmonic, which is what others and noise leave. A harmonic much louder than the mean of its neighbours is shared with a note above whose partial falls there. A peak counts only where it stands 10 dB over the spectrum about it.
3. **Lines.** Notes of one window are joined to those of the next within 0.8 of a semitone, across gaps of up to three windows; a note much louder than a window before is struck again and begins anew. Notes shorter than three windows are left to the rest.
4. **Instruments.** Notes are gathered by how alike they are, the pairs alike first, until the nearest two left differ by more than 1.2: the balance of their first eight harmonics in dB against their loudest, and of their harmonics in bands a third of an octave wide, where an instrument's body keeps its colour whatever the note, half the nearer of the two and half their mean, in 9 dB steps; half how far apart they lie, in two-octave steps; a quarter how differently they die, in 60 dB a second; and 0.15 of how differently they rise, in 150 ms. A note that begins as another ends, within a fifth of it, is 0.7 as far, as a line one instrument plays. Past that, parts under 3 percent go where they are nearest, and there are no more than five.
5. **Hits.** Hits are found where the struck part's spectrum rises over the median about it, and gathered by the shape of their spectra in thirds of an octave until the nearest differ by 7 dB a band, into no more than four kinds. Each kind's mean spectrum is held while its loudness through time is fitted to the struck part, so a kick under a hat is still a kick. A kind is a kick where its power is centred under 250 Hz, hats over 5 kHz, a snare over 700 Hz, and a drum between. A tone whose notes nearly all begin on one kind of hit, and last under a quarter of a second, is that hit's own pitch, a tuned kick's or tom's, and is heard with it.
6. **Taking them apart.** Each part is heard through a mask on both channels' spectra. A tone's partials claim the bins about them, the window's main lobe and a little past it, as much as twice their level says they have there, shared between tones by the square of each's; the hits share what is left as their fitted spectra say; the rest is everything neither says. The masks add up to 1, so the parts add up to the recording.

## 3. Names

The lowest tone is the bass where its middle note is under E3. A tone that plays 1.6 notes at once or more on average is chords. The loudest tone left with its middle note at A3 or above is the lead, or the loudest left where none is. Other tones are a low, middle, or high tone, by their middle note against C3 and G4. What no part takes is "Everything else", kept where it is 2 percent of the sound or more; a part under half a percent goes into it. Two of a name are numbered.

## 4. How near it comes

On 24 mixes of NSynth's notes with their stems known, a bass line and a lead, and in some a chord part or a counter line, each part its own instrument (work/imitate tools/sepeval.py): the part holding most of an instrument holds 71 percent of it on average, 4.9 dB of the instrument over what is not it, and there are 0.2 parts more than instruments. Two instruments part well, bass often 7 to 13 dB and lead 4 to 9 dB; chords above a bass an octave or two down, whose harmonics fall on the bass's, are the hardest, and are often heard as one.
