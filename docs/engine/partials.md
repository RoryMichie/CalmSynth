# Partials

Additive synthesis with cables (Rory, 7 November 2026): modules joined not by sound but by a list of sines, each with its own frequency, level, pan, and phase. A source makes the list, the modules after it change it partial by partial, and one renderer at the end turns it into sound. Working on a partial costs a few operations a frame; sounding it costs a sine a sample. So the cable is what lets a chain of additive modules render once, at the end, rather than each module rendering its own sines.

The kinds are engine/src/modules/additive/; the lists and chains are engine/src/partials.rs; the bank of sines is dsp/src/additive.rs.

## 1. A partial

Each partial has five fields:

* **frequency,** in hertz;
* **amplitude,** the sine's peak: 1 is a sine from -1 to 1, and 0 a slot with nothing in it;
* **pan,** from -1 to 1, a balance as the pan module's: at 0 both sides at the amplitude;
* **phase,** in cycles, added to where the sine is;
* **number,** which partial it is, 1 for the fundamental, and 0 for an empty slot. A partial keeps its number wherever its frequency goes, so a module choosing partials by number chooses the same ones after a stretch or a shift.

A list holds as many partials as its chain's render says, 1024 unless set and up to 8192 (section 10.1), each in a slot. A source puts partial n in slot n - 1, but a slot is only a place: what a module goes by is the number.

## 2. Chains

A cable of partials is a cable to the player and to the document, which hold that it joins only partials (section 3); it never reaches the planner. Before a patch is planned, `Document::with_partials` makes every chain of modules joined by partials one hidden module, a chain (`partials::Chain`), as `Document::with_zones` puts crossings into oversampled flows; the planner and the reference both play the patch so made, so they agree to the bit as for any module.

* **Who is in a chain:** the modules joined by connections of partials that are played (a muted module's go nowhere, and a bypassed one's are joined past it), undelayed, within one group of voices, followed either way. A module of partials joined to nothing is a chain of its own.
* **Its order:** each member after every member that feeds it, the lowest number first among those free to go.
* **Its ports:** its members' inputs and outputs that are not partials, member by member in its order. Every connection played to or from a member that is not a join of partials is made to or from the chain, keeping its number, side, and whether it adds or multiplies; one that joins the chain to itself, as a render modulating a shaper before it, is delayed. A member's rests go with its inputs, and a rest set while playing on a member's input is sent to the chain's (`Document::alias`).
* **Its voices:** per voice where any member is, and otherwise for all voices; in the group, and the flow, of its first member. So a render for all voices after a source per voice plays every voice.
* **Its name:** its first member's number with the second highest bit set; its generation a hash of its members, their generations, what feeds what, and its voicing. So the planner carries its state from plan to plan while the chain is unchanged, through any edit elsewhere, and builds it anew when anything in it changes.

A chain keeps a list (`partials::List`, five fields of the chain's capacity in slots, the slots in use first) for each member, for each voice. Every 64 samples, a frame, counted from the voice's note, it works out every member in its order: a source fills its list, a shaper reads the list before it and fills its own, the render reads the last and tells its sines. Each member is given its own inputs that are not partials as they stand at the frame's first sample. Between frames only what makes sound runs, a sample at a time: the render's sines. A frame is 1.3 ms at 48 kHz and 0.67 ms at 96 kHz; the note's first frame is its first sample, so nothing is late to the note.

This is the one place the engine works below the host's rate (docs/principles.md, section 4): partials are worked a frame at a time, as a list of a thousand sines worked every sample would cost a thousand times what the sound gains. What reaches a member at the rate of sound is taken once a frame, and the render's lines between frames make what it changes smooth.

Why a chain and not a cable through the planner: a cable through the planner carried a list as 81 channels, 16 partials a sample, every one taken up and copied at every connection, and that copying was nearly all an additive module cost before it did anything (section 6). In a chain a member reads the list before it where it lies.

## 3. Connections

* A port of partials joins only another, and is refused with anything else (`EditError::Partials`): sound read as a list is no list.
* An input of partials hears every connection to it (Rory, 7 November 2026: the mixer is still useful, but it shouldn't be required). Two or more are merged (`List::merge_from`) in the chain's order of what feeds it: slot 0 of each, then slot 1 of each, a list passed over once it has no more, until all are taken or the list is full. So every partial of each is kept where they fit, and where they do not, each keeps its lowest slots alike; every partial keeps its number. Unlike the mix, which puts each list's slot s at 2 s and 2 s + 1 and so keeps at most half the capacity of each, nothing is left out while there is room, and there is no level for each; a merge is worked into a list of the chain's own once a frame, a copy of every partial merged.
* A connection of partials between two groups of voices, or delayed, is not played: the input hears no partials. A cycle of partials is so broken where its delay is.
* A module of partials bypassed is joined past as any other: its partials go straight to what it fed. The render, partials in and sound out, cannot be bypassed.
* An input of partials is never randomized, and takes no host slot, as an input for sound does not.

## 4. Sources and the render

A source fills as many slots as it gives each frame; a slot it no longer gives is told silence by the render, and fades over a frame.

The render (engine/src/modules/additive/render.rs) tells each partial's sine what it hears once a frame. A gain moves in a straight line to what it was told over the frame and stops there, so a level changed frame by frame is a line through its frames, never a step. A frequency takes effect at once, and the sine's phase carries on unbroken, so glides and vibrato are smooth. A partial that starts from silence starts where it would be had it sounded since the bank began, plus its phase, so partials that start together line up as the wave their phases say. A partial at or above the ceiling, or half the sample rate, is told silence and fades out over the frame: nothing aliases, and a partial gliding past the ceiling fades rather than clicks. The bank begins again, every partial silent, on a key pressed with none held and when the voice ends.

## 5. Oversampled flows

A chain plays at the host's rate wherever it is (`Document::zone_factor`), its sound crossing into an oversampled zone as any sound does.

## 6. What it costs

Measured by the profile example (render/examples/profile.rs, every voice held, one task; 7 November 2026), 16 voices, harmonics through a tilt and a spread into the render:

* one partial a voice, a chain with nothing to do: a mean block of 2.5 percent, where carried through the planner as a cable of 81 channels it was 12.8;
* 1024 partials a voice, 3,550 sounding below the ceiling: 44.1 percent, where it was 52.1. Of it, VTune finds the bank of sines the most by far, telling them their frequencies and levels each frame next, and the shapers' own arithmetic after: what is left is the synthesis.

The render costs a turn of a sine (four multiplies and two adds) and two gains a sample for each partial, eight at once, up to the highest block of eight that sounds, about 0.6 ns a partial a sample; telling a sine its frequency costs a sine and a cosine of its own, worked only when the frequency moves, and a slot told silence while silent is passed over. A shaper costs its arithmetic for each slot in use, once a frame.

## 7. Kinds

* **harmonics** (additive/harmonics): the harmonics of a sine, saw, square, triangle, or pulse, at their classic levels, or each at a level formula of n; each at a ratio formula of n times the pitch, n unless it says otherwise; up to 8192, or 1024 with a formula. The formulas are the resonator's kinds (`FormulaAbout::ModeRatio` and `ModeLevel`), worked out at 1024 places off the audio thread.
* **wavetable** (additive/wavetable): a wavetable's harmonics at the frame the frame input chooses, each frame's amplitudes and phases worked out once from its spectrum; between frames a harmonic's level in a line and its phase the shorter way round, or the frame's that has it.
* **modes** (additive/modes): a bar's, tine's, membrane's, plate's, string's, or closed tube's modes, the resonator's, each at weight times its shape at the strike times its shape at the pickup, below 0 where a shape is; nothing decays, which the envelopes give.
* **sync** (additive/sync): hard sync, a slave wave at a ratio of the note restarting each period, its harmonics integrated exactly (section 10.7).
* **operators** (additive/operators): four FM operators in a DX7's manner, of whole-number ratios, in four algorithms with feedback on operator 4; one period of their wave worked out and its harmonics read off by a Fourier transform, again only when an input moves.
* **resynthesis** (additive/resynthesis): a recording analysed into tracks of sines and played as partials, its time apart from its pitch (section 10.10).
* **render** (additive/render): partials into sound, with a ceiling, and a phase input that turns partial n by n times its move, phase modulation of the whole wave, worked out on the sines as they sound: the one part of additive whose sidebands may alias.

Every module that changes partials one at a time is a shaper (engine/src/modules/additive/shaper.rs): it says what it does to one partial, and the shaper weighs each partial by how far it is chosen (section 7.1) and moves it that share of the way. An empty slot is passed on untouched.

* **level** (additive/level): an amplitude and dB, as the gain's.
* **tilt** (additive/tilt): dB an octave about a pivot, and the odd and even partials apart.
* **filter** (additive/filter): an analog filter's magnitude, the cookbook's seven responses, in up to 8 stages; no phase, no ringing, exact however fast it moves.
* **notches** (additive/notches): a phaser's notches octaves apart or a flanger's hertz apart, moved by a position and a rate, faded in and out at the ends of their range: the barber pole.
* **stretch** (additive/stretch): a stiff string's stretch, a power of n, and a shift in hertz.
* **envelopes** (additive/envelopes): an envelope for each partial, its decay and release scaled by its frequency; it holds the voice through the longest release.
* **spread** (additive/spread): each partial placed in the stereo field, alternate, random, or rotating, the lows kept centred.
* **flutter** (additive/flutter): each partial's level and pitch wandering on a smoothed random path of its own, drawn afresh for each note, the highs more or less by a ratio an octave.
* **saturator** (additive/saturator): harmonic partials made one period, put through a distortion's shape, and read back: distortion that cannot alias (section 10.8). Not a shaper, as it makes harmonics where there were none.
* **spectral delay** (additive/spectral delay): every partial echoed after a time of its own by its frequency, with feedback, the echoes in slots of their own (section 10.9).
* **compressor** (additive/compressor): a compressor on each partial by itself, exact as its level is known; a ratio below 1 expands.
* **phase** (additive/phase): every chosen partial's phase set: zero, alternate, random for each note, or Schroeder's, the peak kept low (section 10.2).
* **loudest** (additive/loudest): the loudest partials kept, by a count and by dB below the loudest, the rest silenced (section 10.3).

Drawn to targets: the **magnet** (additive/magnet), each chosen partial towards the nearest of a list of frequencies in pitch, fusing those on one target (section 10.5).

Not a shaper, as a partial that stops coming must still be followed: the **lag** (additive/lag), each partial's level at an attack and a release and its frequency at a glide, a hold freezing them (section 10.4).

Unison, which makes more partials (engine/src/modules/additive/stack.rs):

* **stack** (additive/stack): each chosen partial as up to 8 copies, detuned and spread evenly, each at a phase of its own, at 1 / sqrt(n) each; capacity / n partials kept.
* **intervals** (additive/intervals): each chosen partial copied at up to 8 intervals in semitones, as a chord, every copy all the time and capacity / n partials kept; or as particles, single partials at an interval drawn from the list, under a sin^2 window about the duration long, the density a second, up to 64 at once in the list's last 64 slots, each following its partial while it lives.

Two lists become one (engine/src/modules/additive/combine.rs):

* **mix** (additive/mix): both lists interleaved, slot s of the first to 2 s and of the second to 2 s + 1, each at its level, so 512 of each; every partial keeps its number.
* **imprint** (additive/imprint): the first list's partials at the second's spectral envelope, the mean power of its partials near each frequency on a grid of 24 steps an octave, smoothed across the width and filled between in dB; flatten takes the first's own envelope off first. A vocoder of partials.
* **excitable morph** (additive/excitable morph): a morph from a to b by how near a probe's spectrum is to most excited's than to least excited's, a slerp of the levels (section 10.6).
* **morph** (additive/morph): each partial of the first moved towards the same slot of the second, frequency evenly in pitch, level, pan, and phase in lines, by the morph times how far it is chosen: so one wave in one band and another elsewhere.

Partials read as signals: the **follower** (additive/follower), the chosen partials' RMS level and their centroid in hertz, moved to in a line over each frame.

Modulation by a sine, worked out as sidebands (engine/src/modules/additive/sidebands.rs):

* **FM** (additive/fm): frequency, amplitude, or ring modulation of every chosen carrier by a sine at the ratio times the pitch. FM's sidebands are J_k(I) each side, k to the sidebands setting; AM's and ring's a pair at half the depth. An amplitude may be below 0, a sine turned over, so an index swept through a sign change of J_k passes through silence smoothly. Sidebands are never merged: each carrier's take slots of their own, and those that coincide add in the render with their phases, as every sine starts where it would have been since the note began. So it keeps only the carriers whose sidebands fit in the list.

### 7.1. Choosing

Every shaper chooses the partials it works on the same way (engine/src/modules/additive/choose.rs): all of them; by number, from a list such as "1, 3, 5-9, primes, every 3 from 2"; or by frequency, from and to, each with a soft edge some octaves wide and centred on it, so that a partial gliding across fades rather than switches. Invert takes the rest. A partial chosen partly is changed partly.

## 8. Tests

testing/tests/additive.rs: the saw rendered is its series below the ceiling, to 2e-3; nothing sounds above half the rate however high a note plays; the ceiling leaves out what is above it; each shape peaks where its wave does; a chain is the same bits in any blocks and as the reference; partials join only partials, and an input takes more than one; two sources into the render's input or a level's are both, the same bits in any blocks and as the reference; the render cannot be bypassed; a chain is per voice where any member is. Of chains: a rest set while playing reaches a member, as the reference has it; a muted member silences what it feeds; one source branched into two shapers and mixed is both; a chain keeps its state through an edit elsewhere, to the bit. Of the shapers: a level by number turns only the partials listed; choosing by frequency fades across its edges; a low pass is 3 dB down at its cutoff; a tilt slopes by octaves and turns odd from even; a stiff string's partials sharpen as sqrt(1 + B n^2); a comb's notches cut where it has them; envelopes let the high partials die first, and hold the voice through the release and then let it go; spread alternate puts odd partials left and even right; a mix keeps every partial of both; a morph chosen by frequency is the second list only there, and halfway moves a frequency evenly in pitch; two lists are the same bits in any blocks and as the reference; FM rendered is FM worked out on the wave, harmonic, folded below 0 Hz, and not harmonic, and AM and ring the wave times the modulator, each to 2e-3; FM chosen by number modulates only those carriers; the sidebands are the same bits in any blocks and as the reference; formulas place and level the partials; a wavetable's harmonics are its wave at each frame and between, its phases as the wave's; a string struck in the middle has no even modes; every shaper in one chain is the same bits in any blocks and as the reference. Of the rest: flutter moves each partial's level within its depth and on its own path; a compressor holds each loud partial at its threshold and leaves the quiet; a stack is its copies, detuned, at their share; the follower reads a sine's level and frequency; an imprint gives the first list the second's levels, flattened or not; the operators rendered are FM worked out on the wave; the render's phase moves the wave; and the new modules, with an LFO on the phase and a level, are the same bits in any blocks and as the reference; a chord of intervals sounds every copy at its level; particles come and go at their intervals and nowhere else, the partial itself as it came; intervals in either mode are the same bits in any blocks and as the reference; a recording resynthesized is its sines at their levels and places, an octave up doubles them and key tracking off keeps them, time moves at the speed with the pitch kept, and resynthesis is the same bits in any blocks and as the reference; a stack skips partials none of whose copies can sound; Schroeder's phases keep a flat spectrum's peak low and the levels as they were; the loudest keeps so many and those within so far; the lag rises at its attack and holds still; the phase, the loudest, and the lag are the same bits in any blocks and as the reference; the magnet draws each harmonic to the octave nearest in pitch and fuses them at their power, leaves them at no strength, holds a target in hertz whatever the note, and is the same bits in any blocks and as the reference; the excitable morph's excitement is how far the probe is from least to most, a saw measured against a sine and two harmonics as its distances say; least excited is a and most b; halfway between spectra with nothing in common the power is kept; and it is the same bits in any blocks and as the reference; a saw synced at a whole ratio is a saw that many times higher, and a sine synced at 1.5 is its series worked on the wave; the saturator of a sine hard clipped is the clipped wave's series; and the sync and the saturator are the same bits in any blocks and as the reference; a partial echoes after its time and again at the feedback, the tilt moves the time by frequency, and the spectral delay is the same bits in any blocks and as the reference. dsp/src/resynthesis.rs: a sine in each band is found at its frequency and level, with no sidelobes; it is one track from hop to hop; left and right are told apart as a pan. engine/src/partials.rs tests the merge: each list in turn, one with no more passed over, and too many keeping each list's lowest alike. engine/src/modules/additive/choose.rs and filter.rs test the lists, the edges, and each response at its cutoff and far off. dsp/src/additive.rs: a partial is a sine at its frequency and level; a gain moves in a line and holds; the size stays 1; a partial starting late lines up with one sounding; silent blocks at the top are left out. testing/tests/kinds.rs holds every kind to its rules, a port of partials being left unconnected there; testing/tests/allocation.rs holds a chain of four to the memory it declares, and every kind built alone.

## 9. Open

* The controller shows an input of partials as one for sound ("partials in") and lets the engine refuse a wrong connection; with `partials` on every port of the protocol (since version 55) it could offer only what joins.
* A chain follows the host's tempo where any member does, every member alike.
* A member's report, a probe's reading, or a tap on a member's output is not yet carried through a chain; nothing of partials has one.
* The render glides no frequency between frames: a fast, wide sweep of a partial's frequency steps at the frame's rate, its phase unbroken. Gliding it would cost a turn's sine and cosine a partial a sample.

## 10. The next round

Designed with Rory, 7 November 2026, and not yet built; built in this order, the limit first, as several of the rest lean on it.

### 10.1. The limit

Built 7 November 2026. The render has a setting, partials, from 64 to 8192 and 1024 unless set (64 as the intervals keep their particles in the last 64 slots): how many slots its lists hold. Before a patch is planned, a chain takes the largest of its renders' settings, and every member's lists, and every member's state kept for each slot, are made that size when the chain is built, off the audio thread (`Chain::capacity`; `ModuleSpec::partials_capacity`, and `partial_unit` and a shaper's `state` given the capacity). A chain's generation hashes its members', so a change builds it anew. The wavetable gives at most 1024 harmonics, half its frame of 2048, and the harmonics' formulas at most 1024, the resonator's modes, which they share; the classic shapes go to 8192.

What it is for: a harmonic source alone gains little, as 1024 harmonics already reach half of 48 kHz from 23.4 Hz up. What gains is what multiplies partials: the stack and the intervals keeping limit / n, the sidebands keeping only the carriers that fit, the mix keeping half of each. Seven copies of a 40 Hz saw's 600 sounding harmonics is 4,200. Cost: 0.6 ns a sounding partial a sample, so 4,096 sounding at 48 kHz is some 12 percent of a core; a list is 20 bytes a slot, for each member and voice.

Built 7 November 2026: the stack, the intervals in chord mode, and the sidebands have a setting, skip unheard, on unless set: a partial none of whose copies can sound, at or above half the rate, takes no slots (`partials::unheard`). Half the rate and not the render's ceiling, as the ceiling is an input and may move. Off where a shaper after them lowers frequencies. Where the list rises, as every source's but resynthesis's does, those that cannot sound are at its end and would not have been kept anyway; it matters where the list does not rise: after a merge, a ratio formula that falls, resynthesis, whose list is in the order of its tracks, or a shift down. A partial gliding across half the rate moves those after it a slot, which the render hears as each of their frequencies stepping.

### 10.2. The phase

Built 7 November 2026 (engine/src/modules/additive/phase.rs). Every chosen partial's phase set: zero; alternate, 0 and a half; random, drawn for each note; or Schroeder's, phase(n) = sum over k < n of (n - k) p(k) cycles, p(k) partial k's share of the power, which for N of one level is n (n - 1) / (2 N): it spreads the energy across the period and so keeps the peak low. All at zero is not the peaky case for sines, being the saw for a saw's levels; the peaky case is a flat spectrum at zero, 64 harmonics peaking above 1.6 times what Schroeder's give. A shaper may now survey the whole list before changing its partials (`Shape::survey`), as Schroeder's and the loudest need. The same spectrum, a different wave, which matters to whatever follows the render, a distortion above all, and to the saturator (10.8).

### 10.3. The loudest

Built 7 November 2026 (engine/src/modules/additive/loudest.rs). Every partial heard is ranked, chosen or not, and the chosen outside are silenced; a partial tied at the last place is kept. Keeps the N loudest partials chosen, or those within some dB of the loudest, and silences the rest, each faded over a frame. A sound of its own, sparse and glassy, and a way to bound what a large limit costs.

### 10.4. The lag

Built 7 November 2026 (engine/src/modules/additive/lag.rs). Each slot's level follows what it is given, rising at the attack and falling at the release, each the time to go 60 dB of the way as the compressor's; its frequency in pitch at the glide, to 99.9 percent; a partial that starts from silence starts at its own frequency, and one that stops coming fades at the release, holding the voice while it does. A hold input, at 0.5 and above, freezes every partial where it is: the spectrum blurred in time, or frozen. Each slot is followed as one partial, so a partial moved to another slot glides from where that slot's was.

### 10.5. The magnet

Built 7 November 2026 (engine/src/modules/additive/magnet.rs); not a shaper, as fusing weighs the partials drawn to a target together, choosing and all. Each chosen partial is drawn to its nearest target, by the strength, from 0 to 1.

* **Targets:** a list, each in semitones above the fundamental ("7s", "-12s") or hertz ("440h"), with "every 12s" repeating the semitones above and below at that interval, so "0s, 4s, 7s, every 12s" is a major chord in every octave: the spectrum quantized to a chord or a scale.
* **The fundamental:** the note's pitch, as the sidebands and intervals take it, or partial 1's frequency as it stands; either way seen whether or not it is chosen.
* **Nearest and moving, in pitch:** the boundary between targets at 100 and 200 Hz is at sqrt(100 * 200) = 141.4 Hz, not 150, and a partial moves f * (target / f)^strength.
* **Reach:** how far in semitones a target draws, the pull falling to 0 over a semitone beyond it; at 96, as unless set, unbounded.
* **Normalization,** on unless set. As first designed, k partials drawn to one target were each to be scaled by (1 / sqrt(k))^strength to hold their mean power; but k sines of unrelated phases already carry the sum of their powers on average, and that scaling would have cut it to 1/k. What varies is the sum about that mean: once on one frequency, k sines add to whatever the phases they arrived at make, from silence to the sum of their levels, differing note by note. So normalizing is fusing alone: over the last tenth of the pull, u = (pull - 0.9) / 0.1, each partial drawn to a target hands its power to the loudest drawn there, itself at a sqrt(1 - u) and the loudest at sqrt(a^2 + sum of u a^2); at a full pull they are one partial at sqrt(sum of a_i^2), their mean power exactly, in one slot.
* **Cost:** targets in semitones keep their order, as do targets in hertz; the two are merged each frame, and a partial finds its target by walking the list alongside, as a source's partials rise, or by a binary search where they do not. Nothing to speak of beside the render's sine and cosine for each partial moved.

### 10.6. The excitable morph

Built 7 November 2026 (engine/src/modules/additive/excitable.rs); a module may now hear up to five inputs of partials (`partials::MOST_INPUTS`). The probe is a where it hears nothing, as an input with nothing connected and one given an empty list are alike to a chain. Unlike the morph it has no choosing, as a slerp turns the whole list at once. Five inputs of partials: a, the carrier, heard at excitement 0; b, heard at 1; least and most excited, which say what excitement means; and the probe, what is measured against them, a where unconnected. So "least excited by a sine and most by a square", or one branch of a parallel chain into a and another into least.

* **Excitement:** with d the distance from the probe to each,

      excitement = d_least / (d_least + d_most),   0 where both are 0

  exactly x where the probe is x of the way from least to most, and between 0 and 1 wherever it is; smoothed over a time, and given out as a signal, as the follower's are, a meter of how much like most the probe is.
* **Distance:** each list's levels in dB below its own loudest, floored at -60, so shape counts and loudness does not; lined up by number, or on a grid of 24 steps an octave as the imprint's, for lists that are not harmonic. Euclidean.
* **The morph,** a slerp: the amplitudes of a and b by slot, each as a vector, turned from one to the other along the great circle between them, their sizes moved in dB, so two spectra with nothing in common keep their power midway where a line between them would lose 3 dB; frequency evenly in pitch, pan in a line, phase the shorter way round.

### 10.7. The sync

Built 7 November 2026 (engine/src/modules/additive/sync.rs). Not by a transform of the period, as designed, which would fold sync's jumps back as error, but exactly: the slave's wave over a period of the master is pieces in a line, f(t) = a + b (t - t0), whose harmonics are the sum over them of F(t1) - F(t0), F(t) = e^(-i w t) (i f(t) / w + b / w^2), w = 2 pi n; the sine's by its own closed form. Each piece's e^(-i w t) is turned from harmonic to harmonic by one multiplication, so a sweep costs some 35,000 multiplications a frame at a ratio of 16 and 1024 harmonics. As designed: a source: a slave wave (sine, saw, triangle, square) at a ratio of the master, reset each master period, its harmonics read off one period by a Fourier transform as the operators' are, only when an input moves. Hard sync swept without aliasing.

### 10.8. The saturator

Built 7 November 2026 (engine/src/modules/additive/saturator.rs): the fundamental partial 1's frequency where it is and the note's where not, a partial within 0.02 of a whole multiple of it that harmonic; the transform from 64 to 16,384; the mix taken harmonic by harmonic; every harmonic it gives in the middle, the wave being one. As designed: partials whose frequencies are whole multiples of the pitch, made one period of their wave by an inverse transform, put through a curve (the distortion's shapes, a shaper table, or a formula), and read back by a transform: distortion exact and alias-free. The transform is four times the highest harmonic or more, so what the curve makes above is folded only where it is far below the floor. Partials that are not harmonic pass through, or are rounded to the nearest harmonic, as set. About 2 percent of a core a voice at 8192 points.

### 10.9. The spectral delay

Built 7 November 2026 (engine/src/modules/additive/spectral_delay.rs). Its echoes take slots of their own, the list's second half, slot for slot with the first, rather than moving the partial's own level, so that an echo sounds at the frequency its partial had when heard. The time is time(f) = time * 2^(tilt * log2(f / 1000 Hz)); what is kept for a slot each frame is the partial, or its echo at the feedback where that is louder, the two at their power together. The voice is held while an echo sounds, or until the longest delay has passed since anything was heard, as the string holds by its sound: so a source with no envelope, giving on after its key, is held as long as it gives. As designed: each partial's level, and optionally its frequency, heard some time after it was given, the time set by a curve over frequency, with feedback: echoes that fall through the spectrum. Kept for each slot, frame by frame; memory is the delay's length times the limit, not bounded beyond what is asked.

### 10.10. Resynthesis

Built 7 November 2026, first of the round (Rory: "I will be putting entire songs through it, so don't set an upper memory bound"). A recording analysed, off the audio thread, into partials (dsp/src/resynthesis.rs), and a source that plays them (engine/src/modules/additive/resynthesis.rs).

* **Analysis,** as first built (since sharpened, below): four Hann windows at once, each for a band, 170 ms below 200 Hz down to 21 ms above 3200, at a hop of a quarter of the shortest, 5.3 ms; left and right in one complex transform, told apart by its symmetry. A peak is placed between bins by a parabola in dB and its level read as its bin over Hann's response at that offset, sinc(d) / (1 - d^2); its pan is the balance of its two sides. Kept above -100 dB, within the floor (80 dB unless set) of the loudest at its hop, and not within six bins of one 30 dB louder, a sidelobe. Joined hop to hop into tracks, the loudest first, each to the nearest unjoined peak within 3/4 of a bin or 1.5 percent. Worked on all the machine's threads less five; the result is the same whatever the threads.
* **When:** the first time a patch with the recording is planned, as the convolver makes its response, and shared by every voice and plan after; a new recording or floor makes it anew. Nothing is saved: a patch holds the recording, or where it is, and analyses it on loading. 16 seconds of piano: analysed and played through in under a second. In memory, 16 bytes a peak.
* **Playing:** at each frame, every track at the two hops about the moment, moved in a line between them, frequency in pitch, a track at only one fading towards the other. A track keeps one slot while it sounds; a slot let go rests a frame while the render fades it before another track takes it; where more sound than the list holds, the loudest are kept. Speed mode starts at the position as its note does and moves at the speed (below 0 backwards, 0 frozen); position mode is where the position says. Off either end it is silent, or loops. The pitch: with key tracking 1, as recorded at the root key and moved with the note. A partial's number is its frequency over the pitch, rounded.
* **Sharper, 8 November 2026** (Rory: transients smeared and time-stretching artifacts; "I would be thinking more like 20 ms for bass and down to 2, even 1, ms for the airiest top end"; a logarithmic transform as an option). Windows that short cannot tell a sinusoidal model's partials apart: two sines are told apart under a Hann window of T seconds about 2 / T Hz apart, so 20 ms merges a bass's harmonics 55 Hz apart into one beating lump and 1 ms makes the top a few whistles. A codec switches to short windows because it keeps every coefficient with its phase and rebuilds the wave; a sinusoidal model must say which sines there are. A band-pass filter before a short transform gains nothing either, its ringing being a long window by another name. What was done:
  * **Reassignment** (Auger and Flandrin; Fitz and Haken's Loris): two more transforms a window, through its derivative and through it times time, place each peak's energy in frequency and in time. A peak whose energy lies more than half a hop ahead of its moment is an attack the window sees coming and is dropped; one whose energy lies behind is a decay and is kept, its time held to half a hop. Each peak keeps its time, and playing reads a track between its peaks at their times, so a 60 Hz partial begins at its attack, not 85 ms before.
  * **Bands at their own hops,** an eighth of each window, each its own tracks, numbered after the band before; four bands as before, or **octaves** (a constant-Q analysis), each window so many cycles of its band's lowest frequency, resolving about half that many harmonics of a note, as the ear does above 500 Hz.
  * **Bridging:** a track may be lost for two moments and found again, the gap filled.
  * **Attacks** found by spectral flux where the sound's power rises, and played at their own speed for 40 ms when slowed.
  * On the piano demo (dsp/examples/resynthesis_tracks.rs, which counts tracks' lengths and breaks, a track ending where another begins beside it a moment later): in four bands, broken tracks' energy fell from 8.5 to 5.4 percent and long tracks', of a quarter second or more, rose from 92.5 to 94.8; in octaves of 10 cycles, breaks carried no energy to speak of but tracks of 50 to 250 ms 14 percent; of 20 cycles, 22 percent in breaks, the long windows likely telling apart a piano's unison strings, which beat. The count is within a band, so a track crossing octaves is not counted a break.
* **Phases and noise, 8 November 2026** (Rory: "Why not just use partials to mimic the noise? I don't want the noise to leave the additive domain"):
  * **Phases.** Each peak keeps its phase at its moment, arg X(k) + pi k a cosine's. Every member of a chain is now given the render's clock (`Context::time`, samples since the voice's first note or its end, as the bank counts), so a new track's partial is given the phase that meets its peak's at the peak's time, the output's time to it worked along the playing's own map, slowed, attacks at their own speed (`ResynthesisUnit::until`). A slot keeps that phase while its track lives, as the render turns a sounding partial told a new one.
  * **Attacks.** Reassigned, a peak whose energy lay ahead was dropped even after an attack, the long window still part silence, so partials began 10 to 20 ms late and low. Now a track begun within half a window after an onset is begun at it, its phase carried back along its frequency, and its levels raised by the share of each window that heard it, 1 - (u - sin(2 pi u) / 2 pi) of a Hann window for a sine begun u along it. A track's first peak fades in over 1 ms. Three sines begun at once come back, at speed 1, within 0.01 cycles and 2 percent from 10 ms after.
  * **Sines and noise.** Every local maximum within the floor had been a peak, so noise became a forest of short tracks: on the piano demo, 10,128 tracks and 800 begun a second. Now only a peak whose neighbours are reassigned within a quarter of a bin of it, a sine's main lobe, begins a track; one that is not may go on with a track for eight moments, as a sine's end does not pass; and a track with fewer than three that are sines is noise. The piano demo's tracks fell to 2,556, its breaks from 708 to 1.
  * **Noise as partials.** The noise is measured in the spectrum, as taking the partials from the recording would need their phases exact everywhere: each sine taken out as its own bin says the bins about it are, X(k0) (-1)^(k - k0) W(k - f) / W(k0 - f) (taking out its power from an estimate of its level left 0.1 percent, -30 dB, beside every sine); peaks dropped by the floor or as no sine give theirs; the rest summed into 40 critical bands each an ERB wide, every 5 ms. Played by partials of its own, the noise density for each band (6 unless set), in the list's top slots, each wandering within its share of the band to a new place every 50 to 150 ms by the output's time, so a stretch keeps its grain; at sqrt(2 P / n) each, P the band's power. A sum of sines at wandering frequencies, beating, is noise to the ear; fixed, it would ring as a chord. White noise comes back within 1.5 dB and flat.
* **Open:** a noisiness for each partial, as Loris has, for grit (Rory: "fun"); short windows at attacks, if beginning tracks at their onsets proves not enough; the analysis holds up planning while it is made, for a long song some seconds, where it could be made aside and the patch planned again when it is ready.
