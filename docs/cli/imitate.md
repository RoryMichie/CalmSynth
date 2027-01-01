# Imitating a recording

`calmsynth imitate <recording> -o <out.calmsynth>` makes a patch that sounds like a recording of one note, synthesized from what is measured off it by one of several engines (`--engine`). It plays at every key and velocity, with macros for what its engine can turn.

None of the recording's samples are in the patch, but how much of the recording it follows depends on the engine. This is resynthesis for most of them:

* **additive** keeps each partial's level, and usually its phase, every few milliseconds, in a table (section 6), with tables more for the noise and the attack.
* **wavetable** keeps each harmonic's level every few milliseconds, without phases (section 6.1).
* **noise** keeps the recording's level in bands through time, a filter table, and is nothing without it (section 6.1).
* **physical**, **fm**, **analog**, and **kit** are models with their controls fitted, and sound through such a filter table too where that brings them nearer (section 7.1). `--no-tone-match` leaves it out, and then only the controls are the recording's.

The controller's Import sample to model does the same from the command palette (docs/controller/dialogs.md, section 14).

Code: cli/src/imitate.rs; reading the file, cli/src/decode.rs; the command, `imitate_command` in cli/src/app.rs.

## 1. The command

```
calmsynth imitate <recording> -o <out.calmsynth> [--force] [--modes 64] [--budget 300]
                  [--kind struck|bowed|blown|tone] [--engine physical|additive|fm|analog|wavetable|noise|kit|layers|sequence|best] [--seed 1] [--name <name>] [--listen <file.wav>] [--auditions <folder>] [--threads 0]
```

* `-o`, `--out`: the patch file to write. One already there is refused unless `--force` is given.
* `--modes`: the most modes a struck sound is given, 1 to 512; 64 unless set. More is nearer for a bell or a cymbal and costs more to play.
* `--budget`: how many times the fit may play the patch, 300 unless set; 0 skips the fit and keeps what was measured.
* `--kind`: struck, bowed, blown, or tone, where the guess (section 3) is wrong.
* `--engine`: what plays it (sections 6 and 7): physical, the physical models, unless set; additive, the recording's own partials; fm, the classic FM kit; analog, basic waves through a filter; wavetable, noise, and kit (section 6.1); layers, several at once (section 6.2); sequence, a jingle note by note (section 6.3); or best, all eight but sequence at once, each on its own thread, the nearest kept.
* `--seed`: which version, 1 unless set. 1 is the nearest the fit finds; any other number starts the fit elsewhere and, for a synthesizer, may pick another of the nearest waves or ratios, so each seed makes another version of the same recording.
* `--name`: the patch's name; the recording's file name without its extension unless set.
* `--auditions`: keeps what every engine tried made, in this folder, named for `--out`: each one's patch, a WAV file of it playing the recording's note as it was judged, and the recording as it was listened to. A line for each, "Audition: " and then JSON (engine, db, key, patch, wav, said), the recording first and then the nearest first. Nothing is rendered again for it.
* `--listen`: also renders the patch playing the recording's note to this WAV file, for hearing beside the recording.
* `--threads`: how many threads measure and fit at once; 0 for as many as the machine has.

It prints each step as it begins, then what it found, a line to each, ending in how near the patch came (section 9). The same lines are the patch's description, which names it as imitated. It is not run inside a batch.

## 2. What is read

WAV, AIFF, FLAC, MP3, Ogg Vorbis, Opus, AAC and ALAC in M4A, CAF, and WebM, at any sample rate, in mono or stereo. WAV goes through hound and everything else through Symphonia, with Opus decoded by symphonia-opus; a packet that will not decode is left out and said, and a file that is not audio at all is refused.

Before anything is measured, the recording is made ready, and each step that changed something is said:

1. Stereo is averaged to mono. Where the two sides cancel, as a recording with one side upside down does, one side is taken instead.
2. An offset is taken out, and a 5 Hz high pass takes out any drift.
3. Clipping, a run of three or more samples flat at the peak, is drawn back in by the cubic that best fits four samples either side.
4. Silence before the note is left out: the note begins at the first millisecond within 20 dB of its loudest, moved back over its rise to where it was as quiet as what came before.
5. Silence after it is left out, 80 dB under its loudest, and only the first 12 seconds are listened to.
6. The noise under it is kept aside: what came before the note, or the end where it has died away, or, where it rings to its end with nothing before it, the quietest of each frequency over the whole file. The patch is judged with that noise added (section 9), so a recording's hiss does not count against it.

## 3. Struck, bowed, blown, or a held tone

A sound that jumps 18 dB or more within 5 ms is struck or plucked, unless it is harmonic and holds its level from a third of a second to a second, as a bowed note can begin hard. A sound shorter than half a second is struck. A held sound with nine tenths or more of its energy in one mode is a held tone (section 5.1). A held sound with many harmonics, even and odd alike, is bowed; one with few, or mostly the odd as a clarinet's, is blown.

## 4. A struck sound

A mallet into resonators of the recording's modes.

* **Modes.** The peaks of a long and a short spectrum, each followed through time by a narrow band about it to measure its level, its decay, and its energy. Peaks too close to tell apart are merged. A harmonic sound is looked at again, one mode to each harmonic where its stretched series says it should be, with any body mode between them kept. The modes most heard are kept, by energy weighted as the ear weighs it, up to `--modes`.
* **Pitch.** Where the modes are harmonics of one frequency, that is the pitch, stretched as a stiff string's are; otherwise the loudest mode. For the additive engine, a sound that is noise rather than a bell, its three strongest modes carrying under 55 percent of the modes' energy (a spark 36, a gunshot 37, a cymbal 35; a crotale 77, a xylophone 93), has no pitch of its own and plays as recorded at C4: at its loudest mode a spark's 4.7 kHz was D8, and middle C played it four octaves down, its crackle a few slow, low sines. A tuned sound whose loudest mode is below C2 or above C7 is moved whole octaves in, to C3 to C6, so it stays in tune: a crotale's loudest mode sits two octaves over the note it is written at. Either way only the key and the tuning move; everything is measured about the loudest mode as before, as measuring it about middle C came 0.8 dB further from a gunshot. A series needs three harmonics or more, and those besides the strongest must carry a hundredth of its energy, so that a sine through a lossy codec, with faint artifacts about it, is not taken for a harmonic of something lower. The patch is played at the nearest key, its resonators tuned the cents between.
* **Decays.** The modes are grouped by how their decays fall with frequency, up to six groups, each a resonator with its own decay and top decay.
* **Swelling modes.** A mode that rises for 20 ms or more after the strike, as a vibraphone's does over its tube, sounds through its own resonator, the air column.
* **Mallet.** Its hardness reaches the highest mode within 40 dB of the loudest.
* **Levels.** Each mode's level is set so that the patch's mode carries the recording's energy, measured off the patch as it plays, three times over.
* **The strike's noise.** Where the start has more in some band than the modes give it, a burst of filtered noise is added, its centre, width, decay, and level measured from what is lacking.
* **Fit.** The groups' decays, the air column's, the mallet's noise, and the burst are fitted together by CMA-ES over the first three seconds.

Macros: damping, ring, hardness, and strike noise where there is a burst.

## 5. A bowed or blown sound

A bow on a string, or a breath in a tube, its back wired to the exciter as an instrument's is (the book, chapter 7), through a body and a tone.

* **Body.** A resonator of up to eight modes at the peaks of the harmonics' envelope, ringing beside the sound passing through it; its level is fitted.
* **Tone.** Nine EQ bands an octave apart, from 63 Hz to a high shelf at 11.3 kHz, set so that each octave of the patch is as loud as the recording's.
* **Vibrato.** The strongest of the first six harmonics followed every 5 ms; where its motion has a clear period between 3 and 9 Hz, that is the vibrato, a sine on the string's or tube's pitch.
* **Attack.** What the recording has in each band of the noise's beyond what the patch plays over its first 80 ms, or half a short sound, measured on windows of about 6 ms a millisecond apart: a click or scrape that the partials and the noise, on windows of 20 ms, smear. 200 sines at the noise's places, in a table of their own a frame a millisecond (attack sines), play it once through at the recording's pace and at their own pitches whatever the key, as a mallet's click is. Their levels are set against the attack played alone twice, then tried at -24, -18, -12, -6, -3, and 0 dB, with the sines' phases all one way, which sums to a click at the note's start, and at random, which sums to a burst; the nearest kept, and none where none is nearer. It is made with the burst of filtered noise and without it, the nearer kept: the attack says band by band what the burst's one filter sketches. The click macro sets its level. Its table is a one shot: it plays through its 80 ms however soon the key is let go, where a table that held the frame it reached would leave a short note's click sounding as a chord of its sines.
* **Let go.** Where the recording falls away before its end, the patch is played as long and its string damps over the recording's release.
* **Fit.** The string's brightness from three starts, the one nearest kept, then the bow's speed and force or the breath's pressure and the tube's bell, the decays, and the body's level, fitted together.

Macro: body level. The vibrato's depth is its own modulation, "vibrato depth".

### 5.1. A held tone

A sine, a whistle, an ocarina, or a tuning fork: nearly all of it in one mode. A bow or a breath always makes harmonics, so a held tone is a mallet into a resonator of its modes, those within 40 dB of the strongest and 2 percent or more apart, that rings as long as the key is held and is damped when it is let go, risen into by an envelope as the recording rises. Its decay is fitted, up to 600 seconds, and the tone bands set as above.

## 6. FM and analog

Where `--engine` asks for a synthesizer, the recording is played by one of CalmSynth's oscillators in place of the physical models, for a synth shot, a stab, a pluck, or a bass that a synthesizer made. Its pitch, its kind, and its vibrato are measured as above; then:

* **Envelope.** An amp envelope, its attack from the rise, its decay from how fast the sound falls or, for a held sound, its sustain from the level a second in; and how long the shot was played, the key let go there.
* **Envelope.** The attack, decay, and release are fitted within a quarter and four times of what was measured: left free, a fit by ear shortened a kalimba's decay to a 12 ms click turned up 50 dB, all hiss. The key is held at least 0.3 seconds, or the whole recording if it is shorter, and past the attack: let go in its attack, a kalimba never came to its peak in the fit and was turned up 25 dB to make up for it, and held for a second as a player holds a key, it rose those 25 dB over full scale. The synthesizer is turned up no more than 40 dB.
* **FM.** The classic FM kit on its free laws: two stacks of two sine operators, the first stack's modulator at a ratio chosen by ear, swept by an envelope on its index, with feedback; the second stack's carrier at the second strongest mode with an envelope of its own, and its modulator with a sweep of its own. A harmonic sound tries ratios of 1 to 5; any other, the ratios of its strongest modes. For a harmonic sound, the first 24 harmonics are measured through time (design.rs) and the stacks are designed from them before anything is tried by ear: for each modulator ratio from 1 to 6, the index from 0 to 12 whose spectrum, by Bessel functions, is nearest the harmonics' shape in dB at each moment, and from how that index falls over the sound its level, sweep, and decay, by least squares; then the second stack's carrier on the harmonic the first stack lacks most. The design and versions of it with the index 0.6 and 1.5 times as far are the first tried.
* **Analog.** Two basic waves, the second detuned, and white noise, through a resonant low pass that follows the key, opened by its own envelope. The wave, saw, square, triangle, or sine, is chosen by ear. A harmonic sound's wave, resonance, cutoff, and how far and how fast its filter opens and closes are designed first from its harmonics as for FM: each wave's harmonics through a 2-pole low pass at every cutoff a sixth of an octave apart and three resonances, the nearest to the harmonics' shape at each moment.
* **Tone through time.** After the fit, the patch is played through a filter table made from the recording (section 7.1), where it comes nearer. The tone match macro sets how much.
* **Room at every key.** Whatever the engine, the patch is played without the safety limiter at its key and every half octave from C1 to C8, at full velocity, held a second or longer; each place that goes over full scale is turned down to 1 dB under, by a function of the key on the voice's level, a line in dB between the places and held beyond the ends. A band lifted at the recording's key lifts whatever moves into it at another, and a physical model may ring 30 dB louder an octave away, so a single gain would leave the rest of the keyboard too quiet. This is one note's room: a chord may still go over, and the safety limiter holds it.
* **Held past its end.** The table covers the recording up to where its key was let go; a player may hold a key far longer. A held sound loops (wavetable (additive)'s loop start and loop end): from its last frame back to a start after its loudest moment, chosen where the frames over the first quarter of the loop, which it fades into from the last, are nearest the last in dB, its 24 loudest partials weighed by their level, a loop of at least 0.3 seconds or a fifth of the table, and a longer one preferred by half a dB for each halving. A sound that falls away falls on at the rate its level fell over the table's last fifth, at most 10 seconds to fall 60 dB, or 2 where it fell slower than 6 dB a second (its tail decay). The noise sines loop and fall with it. Before, every partial held the last frame, at one level and pitch, stuck. Ending at the last frame, the loop changes nothing heard while the recording lasts, nor any score: an engine loop, a violin, and a flute held three times as long move from frame to frame as much as within it, and a marimba falls away.
* **Room.** What rings on after a sound is let go is each partial's release, by a law of its frequency: a partial at the same frequency dies as fast at every key, as a room's reverberation does, so the tail does not move with the note. A version whose tail was the room's, the partials let go quickly and a reverb as long as the tail measured swept after them, was tried on a footstep, a switch, and a gunshot, and came out 0.5 to 2 dB further each time: the reverb cannot say a real room's tail as closely as the partials' own releases can.
* **A pitch that moves.** Where a third or more of it is voiced, its pitch is followed every 5 ms (YIN, its dips joined along the likeliest path, a leap of an octave costing more than a small move), and further versions are made with every harmonic measured along that pitch as it moves, up to 16 kHz, the pitch kept in the table frame by frame (wavetable (additive)'s pitch track): a voice's rises and falls play as they were, moved with the note. One weighs each harmonic by how voiced each moment is, so the hiss of an "s" between vowels is left to the noise; the other does not, for a voice rough all through, a growl or a creak, whose pitch is too irregular from period to period for the tracker to be sure of but which is voiced all the same. A monster's growl came 4.7 dB from its recording as fixed partials, 5.0 followed and weighed, and 3.4 followed and not; a clavinet's pluck nearer weighed. The nearest version is kept.
* **Played at other keys.** A harmonic sound keeps its body where it was (the formants of wavetable (additive), its root the pitch measured): each harmonic takes the level the table's envelope has at the frequency it now sits at, so a violin, a piano, or a voice played an octave up sounds like the same instrument there, not the recording played faster. A harmonic quieter than both its neighbours is taken as the source's own shape, a clarinet's even harmonics or a pulse's missing ones, and keeps its place under the envelope at every key, where reading every level off the envelope gave a clarinet an octave up nothing but its quiet even harmonics' levels. Played lower, more harmonics carry on above the last one measured, as far up as the envelope was measured, so the top of the sound does not go: an octave down, the harmonics measured reach only halfway up what they were measured across. Where a partial's pitch moves in the table, as a vibrato or a beat moves it, the move is played as a glide of its frequency, scaled by how far the note is from the root, so a vibrato is as many cents at every key; a partial turned a step at every 64 samples buzzed either side of itself at the rate of the steps, a metallic edge at its key and a grit far below it. The harmonics go first in the table, one to each, then what falls between them, each run read by itself, so that a body's quiet mode between two harmonics is not given a harmonic's level. A sound is harmonic for this where the harmonics, at the stretch measured or the one of a few that gathers the most, hold half the partials' energy, and three or more of the first six are within 30 dB of the loudest. Modes of a bar, a bell, or a drum, a marimba's near 1, 4, and 10 among them, are each a resonance of the thing itself, and move together, as a smaller or larger one's would. The table plays at the recording's pace at every key.

* **The register.** One note cannot show how an instrument's upper harmonics grow or fade as it is played higher or lower, so a struck or plucked harmonic sound takes that from real instruments: the ten of NSynth's 944 training instruments (CREDITS.md, section 8) whose note at its pitch is most like it, by the levels of its first 16 harmonics and how fast it falls, and each harmonic changes, every three semitones up to three octaves either side, by the middle of their ten changes there, its power kept (cli/src/imitate/register.rs). The changes go in the table's last 25 frames, its register frames (wavetable (additive)), and it keeps no body then: the register says it. On NSynth's validation instruments, none of them among the 944, the register came 5.0 dB from the real notes' harmonics going up and 5.5 going down, where keeping the body three quarters came 6.3 and 7.2. On the real notes of work/imitate ptest.py, bells played 9 to 11 semitones away came 8.3 to 5.9 dB from the real notes, the marimbas and xylophone within a few tenths of a dB as they were; a clarinet and a flute came further, 1 and 0.3 dB, so a held sound keeps its body three quarters and has no register. `--no-register` leaves it out.

A struck sound of a second or two takes one to five seconds, a long one 10 to 20. The patch carries its table: 0.3 MB for a synth shot, 3 MB for a gong of 15 seconds.

## 6.0. The player's settings

`--length-follows-pitch` (0 to 1, 0 unless given) is how far an additive imitation's table plays faster above its key: at 0 it lasts as long at every key, at 1 an octave up is through in half the time; the length follows pitch macro sets it in the patch. `--no-tone-match` leaves out the tone through time (section 7.1) on all but additive and shaped noise, which is nothing without it. `--formants-move` lets an additive imitation's tone colour move with the note, as a sample's does. `--no-loop` holds the last moment past the recording's end, neither looping nor falling on. `--no-room` leaves out the room the synthesizers are heard in. `--no-register` keeps a struck sound's harmonics as recorded at every key, its body kept in place, rather than changing them as real instruments like it do (section 5, the register).

## 6.1. Wavetable, noise, and the sound script kit

Three more engines (`--engine wavetable`, `noise`, `kit`), each tried by best:

* **Wavetable.** For a sound of one pitch only; anything else is refused, and best goes on without it. Its first harmonics, up to 16 kHz and at most 512, stretched as measured, are each measured every 2 ms and framed every 3 ms (as additive's are), each frame one cycle of them as they are then, in a table for the wavetable oscillator, no phases. An envelope sweeps its frame from the first to the last at the recording's pace while the key is held (attack the scan, halfway 0.5, so a straight line); the amp envelope is flat through it, then holds where the sound is held and falls by the tail decay where it falls away (section 6, held past its end). Twice, what the patch plays is measured as the recording was and every level moved by what it lacks, at most four times either way, kept where nearer. Played at other keys its body moves with the note, as any wavetable's does. Across 20 recordings it came 1.0 dB from an acid bass and a Moog pluck, 1.6 from a guitar and an organ stab, 2.4 to 2.7 from a piano, flute, clarinet, and violin.
* **Noise.** White noise, and the tone through time (section 7.1) is all of it: there it is cut as far as 100 dB and lifted as far as 40, only all of it is tried, and it is kept whether nearer or not. It plays as recorded at C4, and its spectrum, the filter table at key tracking 1, moves with the key. A gunshot came 2.3 dB from its recording, an engine 2.4, a footstep 4.2, a spoken "nine" 3.8, a monster's intro 3.9; a marimba 10.7.
* **Kit.** The sound script kit: each of its 86 blueprints played at C4 as long as the recording, levelled, and heard against it; the nearest four pitched from two octaves down to two up, then to the semitone. Other keys pitch every part of it (the note's key on the kit's pitch). The tone through time follows. A part's level cannot be fitted by its rest, as the blueprints' points set it again as they play. It is a rough sketch: an engine came 2.7 dB from its recording, a guitar 4.4, a gunshot 10.4, most from 5 to 17.

A patch is made as loud as the recording only as far as its peak at its key stays at 0.9 of full scale: a shotgun blueprint with the recording's energy in a spike peaked 12 dB over, and the room kept for every key (section 6) took that back off the whole of it, far further from the recording.

## 6.2. Layers

`--engine layers`, tried by best too, plays a recording in parts, each by what suits it: a blaster is a tone that dives and a blast of noise, and no one engine does both. Code: cli/src/imitate/glides.rs, and `layer` and `layered` in cli/src/imitate.rs.

1. **What moves.** The strongest tone is followed through windows of 24 ms, each heard against sines gliding at eleven slopes from 60 octaves a second down to 30 up, so that a dive of octaves in a tenth of a second is still one line. The likeliest path through them, from 100 Hz to 8 kHz, is its pitch; its level and phase are measured along it, every 3 ms where the recording is short enough, and it is taken out as its oscillator will play it. The next is looked for in what is left, up to eight, ending at one that carries under a fortieth of the recording's energy.
2. **What is left** is modelled by additive and by noise, beside the strongest tone alone, half of them, and all of them, and by FM beside half. Each is heard together with its tones against the whole recording, and the nearest is kept.
3. **Balance.** The tones' level and the rest's are moved up and down in ever smaller steps while the whole comes nearer.

Each tone is a wavetable (additive) of one partial, `glide 1` and on, its pitch in its table (pitch track). The rest's modules are named `rest ...`. The gains `glides` and `rest` set the balance, and the macros turn each part up or down or bend the glides. It plays as recorded at C4, through once: tapped, it plays on, and held, it ends when the recording did. A recording with no tone that stands out is refused, and best goes on without it.

On four blasters, layers were nearer than either additive or noise alone: 2.9 dB against 4.0 and 3.5, 1.6 against 4.2 and 1.8, 3.6 against 4.8 and 4.2, and 4.1 against 5.0 and 4.2. On a sung shout additive stayed nearer, 2.9 against 3.1.

## 6.3. Sequence

`--engine sequence` is for a recording of several notes: a jingle, a chime, a buzzer of two tones. Each note is given a key of its own, and a polyphonic sequencer plays them all in their time. Code: cli/src/imitate/notes.rs, and `sequence` and `sequenced` in cli/src/imitate.rs.

* **Keys.** C4 and up play one note each, in order, whole though only tapped; at most 48. The keys under C4 play all of them for as long as one is held, C3 as recorded and the others moved by as far. A note played by its own key while the sequence is held stops the sequence, whose key is always the latest.
* **The sequence** is a polyphonic sequencer module, so its notes can be moved, dropped, and put in another order: a note's semitones are which note it plays, 0 the one on C4. It keeps the recording's time at 120 beats a minute and follows the host's tempo. It comes round at a whole step of its notes, or with `--no-loop` plays once.
* **Finding notes.** A note begins where the spectrum, in compressed levels, rises all at once, 45 ms or more after the last. One that begins too softly, or while another at its pitch is louder, is missed, and is part of the note before; notes struck together are one, a chord. A recording of one note is refused, and so is one whose notes last more than about six seconds together.
* **Taking them apart.** A note's tones are sines followed from its beginning through the notes after it, until they have died or are struck again, so a note rings on under the next as it did, and is not in the next's own sound. What its tones leave is cut into bands, the newest note's. Both are tables of partials, `tones` and `strikes`, each note a stretch of them.

Best makes a sequence too where it finds more than one note, and says so, but never keeps it for being nearest, as its keys play another way: it is among the auditions.

**One note as an instrument.** With `--auditions`, each note is also written by itself, as `<name> note <n>.wav`, with a line for each, "Note: " and then JSON (note, key, pitch, hertz, wav). Imitated by additive it plays at every key, in chords. Two options are for this, and additive alone hears them:

* `--tuned <hertz>`: the pitch it is known to have. The key nearest is where it plays, and every key is in tune with other instruments, where an imitation is otherwise tuned to match its recording. The patch is heard as it is played and what is left of its mistuning taken off, and it is 6 dB quieter, for chords. Its tone moves with the key, as by `--formants-move`: kept in place, a nearly pure note is silent an octave up.
* `--sustain`: held, it goes on at the tone it has 30 ms after it is loudest, its tables standing still there and looped, and dies away when let go. Without it a held key dies away as the recording does.

A note of a chord is made with the whole chord, tuned by the note its loudest tone is in.

### 7.1. Tone through time

For the synthesizers and the physical models, the recording's level in bands a sixth of an octave apart, from 40 Hz to 18 kHz, each at least 100 Hz wide, is measured every 10 ms or so, up to 256 moments, and so is the patch's. A table of as many frames, a filter table's response each, says how far each band must move at each moment, three times over, each time played through the last; it is smoothed a band and a moment either side, so no one moment or band is carved. A band is lifted at most 12 dB and cut at most 40. Where the patch is all but silent, nothing is lifted: there is nothing there to bring up, and it would blare where the patch does sound, held longer. The frames after the patch falls silent take the tone of the last it sounded in, as the table holds its last frame for as long as the key is. The patch plays through it at the recording's pace by its scan, from the key's press, with a minimum-phase kernel (filter table, phase mode minimum); the tone match macro sets its resonance, how much of the response is heard. All of it is tried, and 0.6 and 0.3 of it, as its kernel's 46 ms smears a sharp onset that less of it smears less, and the nearest kept; none where it is not nearer.

### 7.2. Without the limiter

Every rendering in a fit is made without the safety limiter (docs/engine/safety.md). Through it, a patch far over full scale was flattened to near the recording's level, and the fit, hearing only that, turned it up and kept it, so that FM and analog patches played distorted at most keys. An FM guitar played at C5 went 38 times over full scale.

## 8. Speed

Most of the time goes in playing patches, thousands of them for a fit. So:

* A fit's patches have one voice and no macros: the macros rest where they change nothing, and every module costs the engine as much each sample whatever it does.
* The recording's heard spectrogram is worked out once for each stretch measured against (cli/src/regions.rs, `Against`), not again for every patch.
* The threads are shared: a batch of patches takes as many as are free, and gives them back as it ends, so best's eight engines, running at once, hand threads to one another. The controller asks for two thirds of the processors, since playing patches gains little from a core's second thread.
* A fit that has gone a quarter of its tries, and at least 120, without coming 1 percent nearer stops.
* In the engine: an EQ band works its coefficients out again only when its frequency, gain, or Q moves, where it did every sample (dsp/src/eq.rs); and a chain of additive modules takes its members' inputs between frames only for the members that make sound (engine/src/partials.rs), where it took every member's every sample. Both give the same samples as before.

A struck sound of a few seconds takes one to five seconds additive, a long one up to about twelve; best takes as long as its slowest engine.

## 9. How near

The patch playing the recording's key at velocity 0.8, held as long as the recording or until it was let go, with the recording's noise added, is compared with the recording as `differ` compares two files: the heard distance, in dB, band by band and moment by moment, where either is heard. Below 3 dB is "very close", below 5 "close", below 8 "near, with differences you will hear", and above that "rough: a sketch of it".

On the University of Iowa's instrument recordings, after the fit: marimba 1.4 to 1.5 dB, vibraphone 1.6, xylophone 1.9, plastic bells 2.4, crotale 3.5, woodblock 3.1, piano at C 4 4.2, guitar 3.5, cymbal bell 4.5, triangle 4.0, violin 5.3, flute 6.3, piano at A 2 7.4, clarinet 7.4, cello 8.0, and a wind gong 8.0. A 440 Hz sine is 4.7 dB apart as WAV, FLAC, AIFF, or CAF, 8.0 as MP3, and 11.7 as Ogg Vorbis, whose artifacts the patch does not make. Each takes 1 to 25 seconds on six threads.

### 9.1. At other keys, against real notes

How a patch sounds away from its key is measured against the note really played there: the University of Iowa's chromatic runs cut into their notes, each set to the same peak and at most 4 seconds, the lowest and the highest of each run imitated additively, and each patch played at every other note's key, held as long as the real note sounds where it was let go, and heard against that note as an imitation is (`calmsynth -p patch imitate-judge recording --key K --hold S`, a hidden command, which takes `--played file` to judge a recording in the patch's place). Beside it, a plain sampler: the imitated note resampled to the key. Over every shift of 1 to 11 semitones, on clarinet, flute, violin, two marimbas, a xylophone, and plastic bells, the patches are 4.9 dB from the real notes and the sampler 6.4. Held sounds go furthest beyond the sampler (the clarinet 6.9 to 8.7 dB against 8.3 to 14.7); a marimba 2.5 to 2.8 against 3.5 to 3.9, measured with time tracking moving its decay as a smaller or larger bar's (now off by default, so a patch lasts as long at every key; the length follows pitch macro sets it from 0 to 1); plastic bells shifted up are as far from their real higher notes as the sampler is, both 9 to 13 dB, those bells being other bells.

## 10. Tests

cli/src/imitate.rs: a struck sound of three modes, offset and after a quarter second of noise, has its modes found with their decays, and is imitated at its key, as struck, within 5 dB, its offset said, and its patch loads; a held harmonic sound is not taken for struck and plays at its key; a held sine is a held tone at A 4 within 8 dB; flat tops are drawn back within 0.02 of the wave; silence is refused with a reason; FM, analog, and additive each play a saw pluck at its key within 12 dB, and their patches load; the same seed makes the same patch and another seed another; engines are read by their names; an envelope made by a known attack, decay, sustain, and release is fitted back to them; a sound stopped short is let go where it stops. cli/src/decode.rs: a WAV reads the same through hound and Symphonia; what is not audio is refused. The controller's are in docs/controller/dialogs.md, section 15. Additive rebuilds a fundamental beating at 3 Hz as it dies and a fifth harmonic swelling in after it within 1.5 dB; a table's frames are the means of an envelope over their shares, and a partial's level and phase are its harmonic's in the frame. testing/tests/additive.rs: the additive wavetable's harmonics sit at its ratio formula, and scanned it moves through its frames in its seconds, from where the frame input puts it, and holds the last. testing/tests/additive.rs: the additive wavetable keeps a body's peak at its frequency played a third above its root, and with no formants moves it with the note. testing/tests/additive.rs: a wavetable with a root plays a phase turning 4 times a second as a sine 4 Hz above its pitch with nothing at the frame rate either side of it, and without one is heard there. testing/tests/additive.rs: a square's missing even harmonics stay missing, and its fundamental sounds, played an octave above and below its root; eight harmonics played an octave below their root carry on to the sixteenth and no further; a frame's offset of an octave plays an octave up with the pitch track on, and not with it off. cli/src/imitate.rs: a harmonic tone sliding up an octave is tracked within 15 cents and voiced, and hiss after it is not; its third harmonic is measured along the slide within 5 percent; and it is rebuilt along its pitch, within 5 dB, with the pitch track on in a patch that loads. A decaying tone at 2.5 kHz, above where a pitch is followed, with a 5 ms click of noise at its start has the click played by the attack's sines, in a patch that loads. testing/tests/additive.rs: a sine fading out over a scan of a second, played an octave above its root, is through in half a second with time tracking at 1 and halfway at 0. testing/tests/additive.rs: a frame input moved down takes the phases with it, so it ends as the first frame does. cli/src/imitate.rs: an additive imitation of a loud puff of air stays under full scale at every C from C1 to C8, and a sound with no pitch has C4 named in its patch's description.

## 11. Open

* A bowed or blown sound is matched in its pitch, harmonics, body, vibrato, and release, not in its scrape and breath noise, nor in how its attack builds.
* A sound of several notes, or a chord, is taken as one note: the physical models give its modes to one strike, and the synthesizers play its lowest note alone.
* A long reverb tail is taken as the modes ringing longer.
* Modes closer together than the recording is long can be told apart only so far; a cymbal or a gong comes out rough.
