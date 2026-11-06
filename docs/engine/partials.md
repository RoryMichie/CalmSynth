# Partials

Additive synthesis with cables (Rory, 7 November 2026): modules joined not by sound but by a list of sines, each with its own frequency, level, pan, and phase. A source makes the list, the modules after it change it partial by partial, and one renderer at the end turns it into sound. Working on a partial costs a few operations a frame; sounding it costs a sine a sample. So the cable is what lets a chain of additive modules render once, at the end, rather than each module rendering its own sines.

The kinds are engine/src/modules/additive/; the stream is engine/src/partials.rs; the bank of sines is dsp/src/additive.rs.

## 1. A partial

Each partial has five fields:

* **frequency,** in hertz;
* **amplitude,** the sine's peak: 1 is a sine from -1 to 1, and 0 a slot with nothing in it;
* **pan,** from -1 to 1, a balance as the pan module's: at 0 both sides at the amplitude;
* **phase,** in cycles, added to where the sine is;
* **number,** which partial it is, 1 for the fundamental, and 0 for an empty slot. A partial keeps its number wherever its frequency goes, so a module choosing partials by number chooses the same ones after a stretch or a shift.

A list holds up to 1024 partials, each in a slot. A source puts partial n in slot n - 1, but a slot is only a place: what a module goes by is the number.

## 2. The stream

Every port carries numbers at the host's rate (docs/principles.md, section 4), so a list of partials is streamed: cut into 64 groups of 16 partials, one group to a sample. A port of partials (`Signal::Partials`) has 81 channels: channel 0 says which group the sample carries, and the rest carry each field of each of its 16 partials, field by field. A source counts its groups round and round, so every partial is said again every 64 samples, a frame: 1.3 ms at 48 kHz, 0.67 ms at 96 kHz.

What hears a stream reads each slot by the group a sample says it carries, never by when it came. So a stream may be delayed by a cycle's sample, held back by the planner to meet a later path, or cut into any spans, and every slot still lands where it belongs. A module that needs a whole frame, or two streams at once, keeps every slot as it last heard it (`partials::Slots`).

Why a stream and not a frame handed from module to module: the planner, the reference, latency, cycles, shards, and the same bits in any blocks all work on samples, and a stream of samples needs none of them changed. A frame would need its own kind of buffer, its own rate, and its own rules in each.

Why 16 lanes: a frame of 64 samples is quick enough that a level moved frame by frame is heard as moved smoothly, an envelope's attack of a millisecond or two coming through, while 81 channels a connection is cheap to copy. Fewer lanes would make the frame longer; more would make every connection dearer.

## 3. Connections

* A port of partials joins only another, and is refused with anything else (`EditError::Partials`): two lists added channel by channel are no list, and neither is sound read as one.
* An input of partials hears one connection (`EditError::PartialsTaken`). Two lists are mixed by a module that knows they are lists.
* From every voice into a module with one, partials are the newest voice's, as a modulation is (docs/principles.md, section 6), and never their sum. The same from one group's voices into another's. A global render after per-voice sources plays the latest note.
* A module whose first input and first output for sound are both partials is bypassed as any other, its partials passing straight through. The render, partials in and sound out, cannot be bypassed.
* An input of partials is never randomized, and takes no host slot, as an input for sound does not.

## 4. Sources and the render

A source writes every slot every frame, empty ones included, so a partial it stops giving falls silent within a frame.

The render (engine/src/modules/additive/render.rs) tells each partial's sine what it hears once a frame. A gain moves in a straight line to what it was told over the frame and stops there, so a level changed frame by frame is a line through its frames, never a step, and a partial not heard from again holds still. A frequency takes effect at once, and the sine's phase carries on unbroken, so glides and vibrato are smooth. A partial that starts from silence starts where it would be had it sounded since the note began, plus its phase, so partials that start together line up as the wave their phases say. A partial at or above the ceiling, or half the sample rate, is told silence and fades out over the frame: nothing aliases, and a partial gliding past the ceiling fades rather than clicks. The bank begins again, every partial silent, on a key pressed with none held and when the voice ends.

## 5. Oversampled flows

A module that hears or gives partials plays at the host's rate wherever it is, as a source of notes does (`Document::zone_factor`). A frame's 64 samples cannot all cross a zone's edge, where anything but sound is held going in and taken once a sample coming out. So no connection of partials ever crosses an edge: within an oversampled flow, the additive chain runs at the host's rate, and the render's sound crosses into the zone as any sound does.

## 6. What it costs

The render costs a turn of a sine (four multiplies and two adds) and two gains a sample for each partial, eight at once, up to the highest block of eight that sounds; a source of 32 partials costs a sixteenth of one of 512. Telling a sine its frequency costs a sine and a cosine of its own (calmsynth_dsp::oscillator's, the same on every machine), worked only when the frequency moves. A module working on partials does its arithmetic for 16 partials a sample, every slot once a frame, whether or not they sound; an empty slot is copied through untouched, and the render passes over silence told to a silent sine before reading anything else of it.

Measured by the profile example (render/examples/profile.rs, every voice held, one task; 7 November 2026), 16 voices: harmonics of one partial a voice through a tilt and a spread into the render, a mean block of 12.8 percent, about 0.2 percent a module a voice before it does anything; the same of 1024 partials a voice, 3,550 sounding below the ceiling, 52.1 percent. Of the first, VTune finds the planner taking up the ports 2.6 percent, the harmonics 1.9, the shapers' copying about 1 each, the render 1: nearly all of it is in proportion to the 81 channels. The bank of sines costs about 0.6 ns a partial a sample; a shaper working on a partial a few nanoseconds a frame. The one lever left of any size is fewer lanes, which would make a frame longer than the 1.3 ms that lets a partial's attack through.

## 7. Kinds

* **harmonics** (additive/harmonics): the harmonics of a sine, saw, square, triangle, or pulse, at their classic levels, or each at a level formula of n; each at a ratio formula of n times the pitch, n unless it says otherwise; up to 1024. The formulas are the resonator's kinds (`FormulaAbout::ModeRatio` and `ModeLevel`), worked out at 1024 places off the audio thread.
* **wavetable** (additive/wavetable): a wavetable's harmonics at the frame the frame input chooses, each frame's amplitudes and phases worked out once from its spectrum; between frames a harmonic's level in a line and its phase the shorter way round, or the frame's that has it.
* **modes** (additive/modes): a bar's, tine's, membrane's, plate's, string's, or closed tube's modes, the resonator's, each at weight times its shape at the strike times its shape at the pickup, below 0 where a shape is; nothing decays, which the envelopes give.
* **render** (additive/render): partials into sound, with a ceiling.

Every module that changes partials one at a time is a shaper (engine/src/modules/additive/shaper.rs): it says what it does to one partial, and the shaper weighs each partial by how far it is chosen (section 7.1) and moves it that share of the way. An empty slot is passed on untouched.

* **level** (additive/level): an amplitude and dB, as the gain's.
* **tilt** (additive/tilt): dB an octave about a pivot, and the odd and even partials apart.
* **filter** (additive/filter): an analog filter's magnitude, the cookbook's seven responses, in up to 8 stages; no phase, no ringing, exact however fast it moves.
* **notches** (additive/notches): a phaser's notches octaves apart or a flanger's hertz apart, moved by a position and a rate, faded in and out at the ends of their range: the barber pole.
* **stretch** (additive/stretch): a stiff string's stretch, a power of n, and a shift in hertz.
* **envelopes** (additive/envelopes): an envelope for each partial, its decay and release scaled by its frequency; it holds the voice through the longest release.
* **spread** (additive/spread): each partial placed in the stereo field, alternate, random, or rotating, the lows kept centred.

Two lists become one (engine/src/modules/additive/combine.rs), each module keeping the list it does not follow as its slots stood, at most a frame old:

* **mix** (additive/mix): both lists interleaved, slot s of the first to 2 s and of the second to 2 s + 1, each at its level, so 512 of each; every partial keeps its number.
* **morph** (additive/morph): each partial of the first moved towards the same slot of the second, frequency evenly in pitch, level, pan, and phase in lines, by the morph times how far it is chosen: so one wave in one band and another elsewhere.

Modulation by a sine, worked out as sidebands (engine/src/modules/additive/sidebands.rs):

* **FM** (additive/fm): frequency, amplitude, or ring modulation of every chosen carrier by a sine at the ratio times the pitch. FM's sidebands are J_k(I) each side, k to the sidebands setting; AM's and ring's a pair at half the depth. An amplitude may be below 0, a sine turned over, so an index swept through a sign change of J_k passes through silence smoothly. Sidebands are never merged: each carrier's take slots of their own, and those that coincide add in the render with their phases, as every sine starts where it would have been since the note began. So it keeps only the carriers whose sidebands fit in 1024 slots.

### 7.1. Choosing

Every shaper chooses the partials it works on the same way (engine/src/modules/additive/choose.rs): all of them; by number, from a list such as "1, 3, 5-9, primes, every 3 from 2"; or by frequency, from and to, each with a soft edge some octaves wide and centred on it, so that a partial gliding across fades rather than switches. Invert takes the rest. A partial chosen partly is changed partly.

## 8. Tests

testing/tests/additive.rs: the saw rendered is its series below the ceiling, to 2e-3; nothing sounds above half the rate however high a note plays; the ceiling leaves out what is above it; each shape peaks where its wave does; a chain is the same bits in any blocks and as the reference; partials join only partials and from one connection, and the render cannot be bypassed; partials from every voice into a global render are the newest voice's. Of the shapers: a level by number turns only the partials listed; choosing by frequency fades across its edges; a low pass is 3 dB down at its cutoff; a tilt slopes by octaves and turns odd from even; a stiff string's partials sharpen as sqrt(1 + B n^2); a comb's notches cut where it has them; envelopes let the high partials die first, and hold the voice through the release and then let it go; spread alternate puts odd partials left and even right; a mix keeps every partial of both; a morph chosen by frequency is the second list only there, and halfway moves a frequency evenly in pitch; two lists are the same bits in any blocks and as the reference; FM rendered is FM worked out on the wave, harmonic, folded below 0 Hz, and not harmonic, and AM and ring the wave times the modulator, each to 2e-3; FM chosen by number modulates only those carriers; the sidebands are the same bits in any blocks and as the reference; formulas place and level the partials; a wavetable's harmonics are its wave at each frame and between, its phases as the wave's; a string struck in the middle has no even modes; every shaper in one chain is the same bits in any blocks and as the reference. engine/src/modules/additive/choose.rs and filter.rs test the lists, the edges, and each response at its cutoff and far off. dsp/src/additive.rs: a partial is a sine at its frequency and level; a gain moves in a line and holds; the size stays 1; a partial starting late lines up with one sounding; silent blocks at the top are left out. testing/tests/kinds.rs holds every kind to its rules, a port of partials being left unconnected there.

## 9. Open

* **A connection taken up without a copy.** A single connection taken up in one pass (docs/engine/planning.md, section 5.3) could hand the input the output's own buffers instead, with no pass at all; every module reads its inputs through one array of its own buffers, so it would take an indirection there.

* The controller shows an input of partials as one for sound ("partials in") and lets the engine refuse a wrong connection; with `partials` on every port of the protocol (since version 55) it could offer only what joins.
* A rest set on an input of partials, by the command line's `set`, is heard on all 81 channels; nothing sets one, and nothing should.
* The modules to come, roughly in this order: imprint; a formula over n and frequency; shimmer and detune; per-partial compression; FM operator stacks as a source; unison and chords, which make more partials; a phase modulation input on the render; a partial follower.
