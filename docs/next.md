# CalmSynth: Next

What the next session is to do, written at the end of 3 October 2026 so that it can begin without working any of this out again. Rory's aim is a piano, voiced on the parts built on 3 October (built.md, instruments built from parts and the parts that push back). Three things are to be built first, because without them the piano would be a fight with the tools rather than a voicing; then the piano itself; then what is left over. Each is Rory's to reorder or strike.

## 1. Before the piano

### 1.1 A sustain pedal

There is no MIDI beyond keys pressed and released (built.md). A piano is not a piano without the pedal.

* **In the engine, as the release hold is.** `Document::release_hold` already holds every key's release back for so many seconds before the patch hears it (built.md, release hold; engine.rs, `held_back`). The pedal is the same with no due time: while it is down, a key's release is kept, and when it lifts, every kept release is heard at that sample, in the order of the keys, before anything played then. A key pressed again while its release is kept has the release first, as now. So every patch gets the pedal with nothing wired, envelopes and dampers included, which is what a piano's dampers do.
* **A new `Played::Pedal { down }`,** timed to a sample like the rest, from the CLAP side's MIDI (controller 64, down from 64 up) and raw MIDI alike, where plugin/src reads note events; `render --notes` and `play --notes` could take a pedal mark in a step, and MIDI files carry it already.
* **The reference scheduler** must do the same by its own code, as it does for the release hold (testing/src/reference.rs), and random playing should press and lift the pedal.
* **The note module** gets a `pedal` output, 1 while it is down, so that a patch may do something of its own with it: a damper that follows the pedal and not only the key, or half-pedalling later.
* **Tests:** a release under the pedal heard when it lifts, to the bit as a key coming up then; a key pressed again under the pedal released first; the pedal lifting with nothing held; the engine against the reference.
* **Protocol:** nothing need change unless the controller is to show the pedal; it need not.

### 1.2 A function module

A modulation from the key is a straight line, and a piano's numbers bend: inharmonicity is about 0.0001 in the bass and 0.01 at the top, a hundredfold; decays and hammers bend likewise. A small module, a signal in and a formula of it out.

* **Ports:** one input, `x`, two channels, taken straight (as the math module's are); one output, two channels, sound as every modulator's is, declaring its lowest and highest from the table.
* **Setting:** `formula`, of `x`, worked into a table of 1025 places as the MSEG's curve is (wavetables/src/curve.rs, settings::FormulaAbout, a new `Function` kind), over a `range` setting of -1 to 1 or 0 to 1 for `x`; outside it the ends are held. A formula that is no number somewhere is refused in words.
* **Examples for its snippets,** a new list in snippets.json: `0.0001 * 100 ^ x` for inharmonicity over the keyboard once the key is brought to 0 to 1; `x ^ 2` and `sqrt(x)` for velocity curves; `1 - x`; `if(x < 0.5, 0, 1)`.
* **The key as `x`:** the note module's key runs from -69 to 58 semitones. A modulation into `x` with a minimum of 0 and a maximum of 1 brings it to 0 to 1 by the modulator's declared ends, which is what a modulation does already; the description should say so.
* **Costs** a table read a sample; nothing else.

### 1.3 A damper on the string

The resonator has a damper, damped decay and damper point, coming down with the key (built.md); the string has not. Today a string is damped by modulating its decay from the note's gate, which works and will work with the pedal, but the two should agree.

* **A `damper` setting and a `damped decay` input,** as the resonator's: with the key up the loop's loss is for the damped decay. In the Karplus-Strong loop that is the loss filter's gain and nothing more, cheap.
* **A damper point** is the open question: in the resonator each mode is damped by its shape at the point, so a mode still there rings on; in a delay-line string there are no modes to damp apart. A comb on the loss, as the strike point is a comb on the input, would damp partials by sin(n pi place) and leave those with a still point at the damper. Worth trying and measuring; if it does not fall out cleanly, the string's damper has no point and the description says so.
* **The pedal** needs nothing here: a release kept by the pedal is a key still down to the string.

### 1.4 A constant

Rory, 3 October 2026: just really useful to have. One output; its value an input, resting at 1, so that it can be modulated, which makes it an offset and a summing point as well as a constant, as VCV Rack's is used. The output declares -1 to 1. Trivial to build.

### 1.5 A map

Rory, 3 October 2026: in the spirit of the MSEG with its unlimited points, but for discrete values. A signal in, looked up in a table, a value out; with interpolation modes for a signal between two entries, none by default, the nearest entry chosen. Claude's reading of the design, to be built as it says unless Rory says otherwise:

* **Entries as the MSEG has points:** an `entries` setting from 1 up, each a category "entry 3" with two inputs, `in` and `out`, so a sequencer or a macro can move an entry while the patch plays; and `split-point`-like adding and removing need not come first, the count adding at the end as the splitter's bands do.
* **Lookup,** a setting: `nearest`, the entry whose `in` is nearest the signal, which needs no order among the entries and so lets them be typed in any order and moved freely, a scan a sample; `step`, the entry at or below the signal, held; `linear`, a line between the two entries about it. Step and linear sort as they look up, which for the dozens of entries this will have is nothing.
* **What it buys:** a pitch quantizer, a pitch in semitones in and entries at the notes of a scale, nearest snapping to the scale; velocity layers and key splits; a drum map onto a sampler's start point.
* **Beside the function module (1.2):** the function is a formula for curves, the map a table for steps; they are two modules and not one.

## 2. The piano

Voiced with the command line and measured, then heard. What it is made of, as far as can be seen now:

* **Hammer:** a mallet, hardness by key through a function module and the mallet's own stiffening by velocity; a little noise.
* **Strings:** the string module in a unison of three, detune a few hundredths, strike point about 0.12, inharmonicity by key through a function, decay and top decay by key likewise (a piano's bass rings for ten seconds and its top for one), the damper on.
* **Soundboard:** a resonator with key tracking off, a plate of a few dozen modes at a fixed frequency, after the summed voices, a body every note shares; perhaps two, for the low and the high.
* **The pedal** as built above.
* **Measured against:** a real piano recording if Rory has one, by `compare`; and Pianoteq's own figures where the manual gives them.

What a piano wants that stays out of reach until a piano kit: sympathetic resonance and the duplex scale, which need every string present whether or not its key is down; strings per note by register, the unison being a setting of the one module; and the key and damper noises, which want a trigger on key-up that the logic modules do not make. docs/kits/ would get piano.md when that kit is designed.

## 3. Left over from 3 October

* **To hear:** the clarinet, the flute, and the bowed string (patches/), none heard; and the tube, breath, and bow in the tree. Measured limits are in built.md and the skill: a reed plays from a pressure of 0.5 to 1.5, a jet from 0.6 to 0.9 with the octave at a jet of 0.3, a bow sings at a velocity and force of a half.
* **Choices to overrule,** all in open.md under the two instrument entries: the mallet's hardness in hertz; the pickup's loudness not following its distance; the string's strike point of 0 meaning no point; one pressure input blowing both kinds of breath; the jet's travel shortening with the square root of the pressure; the bow at the string's end.
* **Known wants:** a fuller jet (the ToolKit's gives little of the even harmonics); a reed's stiffness as an input; a bow at a point along the string, which is a bowed-string module or kit; two-way joins between parts; blooming; a tube's tone holes and a brass player's lips.
* **The manual.** Rory began public-manual.md, in the repository's root, on 3 October 2026: Rory's words for players, early and unfinished.

## 4. How to start

1. `git pull`; `cargo build --release -p calmsynth-cli`; `.\build-clap.ps1` with CalmSynth off every track; `dotnet build` in controller.
2. Read docs/decided.md's last entries and this file.
3. Build 1.1, 1.2, 1.3 in that order, each with its tests and its lines in built.md, tests.md, and open.md; one whole-suite run before the commit that touches the engine.
4. Then the piano, as a patch in patches/, measured first.
