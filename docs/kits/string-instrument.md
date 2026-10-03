# The string instrument kit

A kit is a module that holds a whole way of making sound in one loop in Rust, with the player's handles on it as ports (classic-fm.md). This is the second: a hammer or a pluck, strings for each note, dampers, and a soundboard every note shares, which the piano patch of 3 October 2026 builds from parts and which cost it 29 modules a voice and a cycle run a sample at a time (tests.md, the piano's cost). Rory's idea, 3 October 2026, on reading what the cost work left: now is the time for a string instrument kit, and it would need what no module has done yet, parts processed once for all the voices, so that its soundboard is not run for every note. Not built; everything below but the idea is Claude's design, 3 October 2026, for Rory to accept or cut, the name first of all.

## 1. The name

Kits are named for the way of making sound a player already knows: "classic FM kit". The candidates:

* **"string instrument kit"**, Claude's choice: honest about its reach, struck and plucked strings on a board, which is a piano, a harpsichord, a harp, a guitar, a dulcimer, and things that do not exist; three words as the FM kit's name is. Spoken "string instrument kit 1" in the tree.
* **"piano kit"**: what most players will come looking for, and would be the right name if plucked instruments are to be a kit of their own later; it narrows what players try.
* **"string kit"**: short, but it begins as the string module's name does, so typed letters in the tree land on both, and a player might take it for the string module's bigger sibling rather than an instrument.

## 2. Two halves: one for each voice, one for the whole

Every module so far is per voice, global, or follows what feeds it, and a voice ends at the summed voices. An instrument has both at once: each note has its own hammer, strings, and damper, and every note shares the bridge and the board. Built from parts that is a per-voice string into the summed voices into a global resonator, which the engine runs well; what it cannot do is let one module in the tree be both, which is what a kit wants, so that the player sets up an instrument and not a signal chain.

The design is **a module with two halves**, a facility of the engine for any kit and not of this one: the spec says which of its ports belong to the voice half, run in the shards for each sounding voice as a per-voice module is, and which to the whole half, run once on the audio thread after them as a global module is. The planner makes two slots of the one module, and between them one hidden connection, summed across the voices as a connection from a per-voice module to a global one already is (Across::Summed), carrying what the voice half gives the whole: here the force at the bridge. The tree shows one module, its ports in categories as a kit's are; the controller needs nothing new. Nothing is on a cycle: the voice half feeds the whole half one way, and the hammer feeling its string is inside the voice half's own loop, a sample late as the patch has it, free. A global input of the whole half hears per-voice modulators only as their sum, as any global module does.

The hidden connection may need more than two channels. Sympathetic resonance (section 5) wants the whole half to know which strings are undamped, which the voice half knows from its notes and the whole half cannot: a hidden signal of a channel for each key, which each voice fills at its own key and the sum across voices carries, is the engine's existing machinery with more channels, and the plan's ports already have any number. That is for the second step; the first needs one channel.

## 3. The voice half

What the patch does today, in one loop, with the key-dependent curves inside it:

* **The hammer:** the mallet's blow, round or felt (a setting, felt to begin with), with hardness, dynamics, stiffening, noise, and give; the felt feels the string at the strike point a sample late, as the patch has it, which the loop does for nothing. A pluck is a setting of the same part: a short raised cosine of displacement rather than a force pulse, released, which is a plectrum or a finger. A key going down strikes once; bounces as the mallet has them.
* **The strings:** one, two, or three for each note, a setting, or by register: one to a key, two to another, three above, three settings, as a piano has them; detune in semitones; stiffness, decay, top decay, strike point, and level each a pair of numbers, and the damped decay too (section 4). The strings are the string module's Karplus-Strong lines with their places and the allpass chains as lanes (dsp/src/string.rs), and nothing of the module's plumbing around them.
* **Pairs by key.** Everything the patch makes a function of the key is a straight exponential of it: hardness 150 Hz at the bottom to 9 kHz at the top, stiffness 0.0001 to 0.01, decay 12 seconds to 1.2, top decay 1.5 to 0.3, strike point an eighth to a seventeenth, give a half to 2. So each is **two inputs, one at the bass end of the keyboard and one at the treble, A0 and C8, the key between them taking the geometric line, and keys outside held at the ends**: "bass hardness" and "treble hardness", in the category "hammer". Two numbers a player can reason with, each a port a modulator can still reach, in place of a function, two modulations, and the range arithmetic for each of six quantities. Claude's names; Rory's to choose, "low" and "high" being the other reading, which might be taken for a range rather than two ends of the keyboard.
* **The level by key.** The patch needs a map of sixteen measured entries because the hammer's pulse is as tall as it is hard, so the treble's blow is 36 dB taller than the bass's, which the strings and the comb partly undo. The kit knows all of that, so it evens the keys itself: the measured curve of the piano patch is its built-in compensation to begin with, and "bass level" and "treble level" in dB tilt it. Later the kit can measure its own compensation when its parts are edited, striking each octave's string in silence for a moment; that is a want, not the first step.
* **Outputs of the voice half:** none to the tree in the first step. The bridge force goes to the whole half.

The voice half's inputs at the module's level: pitch, in semitones from the note, as every module has it. Velocity is the note's, as the mallet takes it.

## 4. Dampers

A damper on each string, down when its key is up and the pedal is up, as the string module's is; the damped decay a bass and treble pair, 0.12 seconds for the piano's at both ends. **"Dampers to"**, a key setting, C6 to begin with: strings above it have no damper and ring until they die, as a piano's top two octaves do. The pedal is the engine's, MIDI controller 64, and the kit hears it as the string module does, a release the pedal keeps being a key still down. A half pedal is open (section 6).

## 5. The whole half

* **The bridge:** the sum of every voice's string output, which is the hidden connection.
* **The soundboard:** the resonator's modes (dsp/src/modal.rs) as a plate, the piano's: a modes setting, 48; frequency, aspect, decay, top decay, strike point and pickup point along it, and level in dB beside the strings, -14 for the piano. The strings are heard dry beside the board, as the patch has them, and the board's share is the level; a piano is heard through its board alone, which a level of 0 dB and a "dry" input at nothing would give.
* **Outputs:** "audio", the strings and the board together; and "strings", the bridge alone, for a player who wants their own board or none.
* **Second step, sympathetic resonance and the duplex scale:** every undamped string rings to what the bridge carries, which is the piano's halo under the pedal. Not the strings themselves, 88 of three waveguides would be 40 percent of a core with the pedal down and run on the audio thread, but a bank of a few modes a key, 8, driven from the bridge and gated by which keys are undamped, about 460 ns a sample for all 88, 2 percent of a core; the duplex scale a second bank of fixed modes above the dampers' reach. The gate is the hidden signal of a channel a key, section 2.

## 6. What it costs, and what it leaves open

* **Cost, reckoned from the measurements:** a voice is a hammer, 2 ns, three strings' chains as lanes, about 50, their reads and places, about 45, and the tuning, 5: about 100 ns a sample, where the patch stands at 250, and the whole half once. Twenty-four voices on one thread about 12 percent of a core, on the plugin's eight shards 2 or 3; and no first-block spike beyond the fit, 15 microseconds a note.
* **What the parts keep:** the string, the mallet, the resonator, and the rest stay as they are, for instruments that are not this one; the kit is made of their arithmetic and not of them.
* **Open:** a half pedal, the damper following the pedal's depth; the key and damper noises, a trigger on key-up; the hammer's two-way coupling made exact rather than a sample late; a pluck's position and width; the compensation measured by the kit itself; whether the room belongs inside the whole half or stays the reverb module's; and "bass" and "treble" against "low" and "high".
