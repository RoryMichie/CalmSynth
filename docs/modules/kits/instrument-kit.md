# Instrument kit

## 1. What it is

An acoustic instrument in one module: an exciter acting on a part for each note, and a body every note shares. The exciter is a felt hammer, a round hammer, a pluck, a bow, a reed, or a jet of air; the part is strings, a part of modes (bar, tine, membrane, plate, modal string, closed tube), or a bore. The body is a plate soundboard, with an optional bank of sympathetic strings. A preset starts the kit as a piano, marimba, clarinet, flute, pan flute, or bowed string, and any exciter acts on any part, so a reed on a bar or a bow on a membrane is whatever the physics gives.

Everything that changes over the keyboard is a pair of inputs, one at the bass end (A0) and one at the treble (C8). The kit evens its own keys by measuring itself, so every preset and every pairing comes out at about the same loudness on every key.

Engine name "instrument kit", key "instrument", category kits; the kinds list offers it only as six shortcuts, one per preset: piano, marimba, clarinet, flute, pan flute, bowed string (engine/src/kinds.rs). A new kit is the piano. Code: engine/src/modules/kit.rs. Its arithmetic is drawn from the parts modules but none of them is used as a module: the mallet's blow (dsp/src/mallet.rs; docs/modules/oscillators/mallet.md), the string's Karplus-Strong lines and places (dsp/src/string.rs; docs/modules/filters/string.md), the resonator's modes (dsp/src/modal.rs; docs/modules/filters/resonator.md), the tube's bore (dsp/src/tube.rs; docs/modules/filters/tube.md), and the bow's and breath's exciters (engine/src/modules/wind.rs; docs/modules/oscillators/bow.md, breath.md).

## 2. Two halves

An instrument is both per voice and global: each note has its own exciter, part, and damper, and every note shares the bridge and the board. The kit is a module of two halves, an engine facility (`module::Half`; docs/engine/voices.md):

* **The voice half** runs for each sounding voice, as a per-voice module. It holds the exciter, the part, the dampers, the tube, the thumps, the level and evening, and the width. Its inputs are the first 40, and its output is the voice output.
* **The whole half** runs once after the voices, as a global module. It holds the soundboard and the sympathetic strings, and the audio, strings, and body outputs. Its inputs are marked `.whole()`.
* **The link** between them is hidden and summed across voices: three channels, the note placed left and right by the width, and the note unplaced (mono), which the board and the sympathetic bank hear.

The tree shows one module. Nothing is on a cycle: the exciter and the part are joined inside the voice half's own loop. The voicing is per voice and fixed. A global input of the whole half hears per-voice modulators only as their sum. A whole output (audio, strings, body) connected into the voice sum is added once, not once per voice (docs/modules/core/voice-sum.md); the voice output is added for each voice, as any per-voice sound is. A whole output into a module that is per voice, such as an EQ whose frequency follows the key, is heard whole by every voice, so a chord of n notes reaches the voice sum n times over: what is to be done to each note on its own belongs on the voice output (Rory, 8 October 2026, after the matched grand did this).

The whole half learns which keys are held and whether the pedal is down from the patch's notes (`Voices::patch_notes`), and where each voice-half input rests through `Module::rest_moved`, so the sympathetic strings follow the pairs as they are moved.

## 3. Settings

Only the settings that apply to the current part and body are offered. One not offered can still be set (a patch file sets them in any order), is not saved, and is as the preset has it on load.

* **preset**: piano, marimba, clarinet, flute, pan flute, bowed string. Choosing one starts the kit afresh, every setting and every rest (`ModuleSpec::forgets_rests`); it asks no confirmation, as there is undo.
* **exciter** (category exciter): felt hammer, round hammer, pluck, bow, reed, jet.
* **part** (category part): strings, bar, tine, membrane, plate, modal string, closed tube, bore.
* **part modes**, 1 to 1024, for a part of modes. Rest 24.
* **part aspect**, 1 to 16, for a plate part: length over width. Rest 1.5.
* **mouth**, closed or open, for a bore.
* **strings**, 1 to 3, for strings: the most strings a note has.
* **two strings from**, **three strings from**, keys, for strings, offered where the most allows: a note below "two from" has one string, below "three from" two, else three, capped by "strings".
* **dampers to** (category dampers), a key: notes at or below it have dampers; above, the part rings until it dies. 0 means no dampers.
* **body** (category soundboard): plate, none, or board. The plate is a body of a plate's modes beside the part; the board is a piano's board, dense modes heard on two sides (section 6.8), meant to be heard alone with the strings level at -60.
* **soundboard modes**, 1 to 1024, with a plate or a board (a board wants hundreds: the patches use 768), and **soundboard aspect**, 1 to 16, with a plate.
* **tubes** (category tube), a switch: a tube under each note, as a marimba's.
* **sympathetic** (category sympathetic), a switch, and **sympathetic modes**, 1 to 64, when on.

## 4. Inputs

All add. Each pair is "bass X" and "treble X"; the tree shows a pair as one line saying what it comes to at C4, with the two ends inside it (docs/controller/tree.md). A key between A0 (MIDI 21) and C8 (MIDI 108) takes the geometric line between the ends where both are above 0, and the straight line otherwise; keys outside are held at the ends. The level pair is always a straight line, in dB.

"Used" below says when the tree shows an input as in use.

### 4.1. Module level

* **pitch**, semitones from the note, key tracking 1.
* **width**, 0 to 1: how far notes are spread left (bass) to right (treble) by key, by the pan module's law, the far side coming down and the near side staying. 0 is mono.
* **spacing**, seconds, 0 to 0.002: how late a note's far side arrives at either end of the keyboard, as a pair of microphones over the bridge hears it, the bass late on the right and the treble on the left, a key in the middle not at all and the rest by how far they are from it. 0, the rest, is no lateness. It is time beside the width's level, and the ear places a note by time far more readily; through the board alone (below) it is nothing, since the board hears the note before it is placed.

### 4.2. Exciter

* **bass/treble hardness**, Hz: the blow's hardness, as the mallet's (contact lasts about 1 / hardness). Hammers and pluck.
* **dynamics**, dB, 0 to 60: how much softer the softest note is. A hammer or pluck strikes more gently; a bow, reed, or jet is quieter by this much in level.
* **stiffening**, octaves, 0 to 4: how much less hard the hammer is for the softest note. Hammers and pluck.
* **noise**, 0 to 1: the blow's rasp, or the breath's turbulence. Not with the bow.
* **bass/treble give**, 0 to 4: the share of the part's travel the felt feels. Felt hammer.
* **bounce time**, seconds, 0 to 1, and **bounciness**, up to 0.95: bounces as the mallet has them. Hammers and pluck.
* **pressure**, 0 to 2: how hard a reed or jet is blown.
* **jet**, 0.05 to 1: the jet's travel as a share of the period, at a pressure of 0.7. Jet.
* **jet offset**, 0 to 1: how far off the edge the jet rests. Jet.
* **jet cutoff**, 0.25 to 64 times the note: the low pass on the jet. Jet.
* **velocity**, 0 to 1, and **force**: the bow's speed and pressure. Bow.
* **knock**, dB, -60 to 24 (-60 is none): the hammer's knock. Hammers and pluck.

### 4.3. Part

* **detune**, semitones, 0 to 1: the outermost strings of a note either side of the pitch, the rest evenly between. Strings, more than one.
* **bass/treble stiffness**, 0 to 0.1: inharmonicity B. Strings and modal string.
* **bass/treble decay**, seconds, 0 to 60: T60 with the key held.
* **bass/treble top decay**, seconds: T60 of the partials at 4 kHz. Not with the bore.
* **bass/treble prompt decay**, seconds, 0 to 60: T60 of what a note's strings do together (section 6.3). Strings, more than one.
* **bass/treble strike point**, 0 to 1: where the exciter acts. For strings, 0 is nowhere (the string as it is); for the bow, the bow's point from the bridge. Not with the bore.
* **bass/treble pickup point**, 0 to 1: where a part of modes is heard. Parts of modes only; strings are heard everywhere and a bore at its bell.
* **bass/treble bell**, Hz: the bore's bell cutoff. Bore.
* **bass/treble level**, dB, -60 to 24: the player's tilt on top of the evening.

### 4.4. Dampers

* **bass/treble damped decay**, seconds: T60 with the damper down (key up and pedal up), never longer than the decay.
* **damper noise**, dB, -60 to 24: the damper's fall as a key is let go.

### 4.5. Tube

* **tube level**, dB, and **tube decay**, seconds, 0.01 to 10. With tubes.

### 4.6. Soundboard and sympathetic (whole half)

* **soundboard frequency**, Hz: the board's lowest mode.
* **soundboard decay**, **soundboard top decay**, seconds.
* **soundboard strike point**, **soundboard pickup point**, 0 to 1. The plate's; the board has no places.
* **soundboard width**, 0 to 1: how far apart the board's two sides hear its higher modes (section 6.8). The board's; the plate is alike on both sides.
* **soundboard coincidence**, Hz, 200 to 8000: where the board's bending waves reach the speed of sound; its sound is level up to it and falls 6 dB an octave beyond (section 6.8). The board's.
* **soundboard level**, dB: the board beside the part.
* **soundboard strings level**, dB: the part itself in the audio output beside the board; at -60 or below, not heard, so the instrument is heard through its board alone.
* **sympathetic level**, dB: the bank beside the strings that ring it. At 0, with the pedal down, the bank is about as loud as the notes.

### 4.7. Outputs

* **audio**: the part (at the strings level, placed by the width) plus the board and the bank (unplaced, alike on both sides).
* **strings**: the part alone, placed, without board or bank, whatever the strings level says.
* **voice**, per voice: the note's own part, placed, as it goes down the link; summed over the voices it is the strings output. For a filter or an EQ on each note before the voice sum.
* **body**: the board and the bank alone, unplaced as they are, without the part; audio is the strings at the strings level plus the body.

## 5. Presets

Numbers as bass, treble where a pair. Every preset's level pair is 0 dB; the evening does the rest.

### 5.1. Piano

Felt hammer on strings; up to 3 strings, two from F sharp 1 (MIDI 30), three from G2 (MIDI 43); dampers to E6 (MIDI 88); a board of 768 modes (section 6.8), the strings heard through it alone; sympathetic strings on, 8 modes; no tubes.

* hardness 450, 15000 Hz; dynamics 14 dB; stiffening 1.5; noise 0.03; give 0.63, 1.62; no bounce.
* detune 0.025; stiffness 0.000214, 0.00502; decay 50, 3 s (14 s at C4); top decay 6, 1; prompt decay 20, 1.2 (5.7 at C4); strike point 0.107, 0.0666; damped decay 0.12.
* soundboard 50 Hz, decay 0.4, top decay 0.15, level 0 dB, strings level -60, width 1, coincidence 1500 Hz (the strike and pickup points, 0.3 and 0.65, are the plate's and not used). Until the board was built the piano had a plate of 48 modes from 85 Hz at -14 dB beside its strings, and a saved patch with that body keeps it.
* width 0.5; knock -18 dB; damper noise -24 dB; sympathetic level 0 dB.

The hammer pair is harder than a first guess (150 to 9000 Hz) would give: with a softer treble hammer, whose contact outlasts the string's period at the top, the felt fed on the returning wave and blew the top keys up by 20 dB. The decays are from the literature's rates for a piano, not measured from one.

### 5.2. Marimba

Round hammer on a bar of 24 modes; 1 string; no dampers; no body; no sympathetic strings; tubes on.

* hardness 600, 3000 Hz; dynamics 14; stiffening 1; noise 0.02.
* stiffness 0; decay 1.5, 0.3; top decay 0.6, 0.15; strike point 0.45; pickup point 0.3.
* width 0.5; knock and damper noise -60; tube level 0 dB, tube decay 0.25 s.

A first guess from the physics, not measured against a marimba.

### 5.3. Clarinet

Reed on a bore closed at the mouth; no dampers; no body; no sympathetic strings.

* pressure 0.7; noise 0.05.
* decay 1.5, 0.041 s; bell 535, 5350 Hz. Both pass through what they were at C4 (0.3 s, 1500 Hz). A decay the same in seconds on every key is a greater loss each trip on a long bore, too great below C3 for the reed to keep it going; a fixed bell sits under the note above C5. As pairs, the clarinet speaks within 2 cents from A1 to C7.
* width 0; knock and damper noise as the piano (unused: the reed does not strike and there are no dampers).

### 5.4. Flute

The clarinet with a jet and an open mouth: jet 0.5, jet offset 0.2, jet cutoff 1 (times the note), decay 0.3 s on every key, bell 3000 Hz.

### 5.5. Pan flute

The flute with jet offset 0.1 and jet cutoff 16: the odd harmonics stand alone, hollow and near a square.

### 5.6. Bowed string

Bow on 1 string; dampers to 127 (every key damped when let go); plate body of 256 modes, aspect 1.6; no sympathetic strings.

* velocity 0.2, force 0.9; stiffness 0; decay 6, 0.8 s; top decay 0.05, 0.02 s; strike point (the bow's) 0.127; damped decay 0.3; width 0; damper noise -60.
* body: 110 Hz, decay 0.03, top decay 0.01, strike 0.11, pickup 0.83, level 14 dB, strings level -60: a plate of many modes that ring so briefly they run together, heard in place of the string, taking the sawtooth's edge off.

No stiffness, because a bow holds a string to whole multiples of its note and a stiff string's own partials, a little sharp of those, ring beside the bowed ones as a shrill metallic resonance (at B = 0.0002 the share off the harmonics was -11 to -13 dB; with none, -22 to -27). A short top decay, because a string whose top rings long squeals under a bow, the corner breaking into many. Speed and force go together: 0.15 at 0.5 and 0.25 at 0.8 both play every key from E1 to C7, 0.25 at 0.5 does not; of six pairs tried, 0.2 at 0.9 settles cleanest.

## 6. How it works

### 6.1. A voice's sample

```
heard = inputs at this sample, pairs taken at the voice's key
(decay, top) = damper down ? (min(damped, decay), min(top, damped)) : (decay, top)
if the part is modes: retune every 16 samples where an input moved;
    read how it moves at the strike point before anything goes in (modal::ahead)
x = the exciter's push (section 6.2)
given = the part's sample with x (section 6.3), giving what is heard and what the exciter feels
sounded = given.heard + tube(given.heard) * tube_gain        (where tubes are on)
out = sounded * gain(evening(key) + level(key) + softer) + thump
far  = out late by spacing * rate * |2 (along(key) - 0.5)| samples   (a line, read by the cubic;
                                                                      within a sample, a straight line)
link = (left * left_side, right * right_side, out)     left, right = (out, far) below the middle,
                                                                     (far, out) above it
```

`softer` is `-dynamics * (1 - velocity)` dB for a bow, reed, or jet, and 0 for a hammer or pluck, whose blow is already softer.

Where every voice-half input is steady over a span, the pairs are taken once for the span. A part of modes is retuned on a 16-sample grid counted from the voice's building, and put at rest where a span ends on the grid, so the samples are the same however the spans are cut.

A voice is held while the exciter is pending, sounding, bouncing, or acting, and after the key while the part rings above 90 dB under full scale, for no longer than 1.5 times its decay.

### 6.2. Exciters

* **Felt hammer, round hammer, pluck** strike once at note-on, with bounces as the mallet has them. A softer note is softer by the dynamics and duller by the stiffening:

  ```
  softer   = dB(-dynamics * (1 - velocity))
  duller   = stiffening * (1 - velocity * share)       share is 1, or the bounce's share
  hardness = hardness(key) * 2^(-duller)
  blow: length mallet::contact(hardness), peak softer * share * mallet::height(hardness)
  ```

  The round hammer is the mallet's round hump and feels nothing. The pluck is a blow at its peak from its first sample, falling straight to nothing over the contact (`BlowShape::Pluck`), so its spectrum falls 6 dB an octave above the hardness where the hump's falls 18.

  The felt hammer and the part are two bodies with the felt between (`Blow::next_against`). The part is read first, so the hammer knows how fast it moves under it at this sample and how much of the hammer's force moves it at once (for strings at a strike point, half: the other half goes the other way along the string). The string's travel since the blow began is the sum of that speed; the felt is pressed by the hammer's travel less the give times the string's. The force is always taken back from the hammer, which can only lose what the string takes. The string's travel is measured in the blow's own units, its length times its peak over 4, so a blow twice as hard moves the string twice as far and is the same blow. This applies to strings and parts of modes; on a bore the felt hammer feels the bore a sample late.

* **Bow** acts while the key is held, landing and lifting over 15 ms. Its speed is `velocity * on`, and the friction is the Synthesis ToolKit's BowTable, as the bow module has it:

  ```
  slope = 5 - 4 * force
  friction(d) = min(1, ((|d * slope| + 0.75)^-4))
  gives = d * friction(d),   d = bow speed - string speed under the bow
  ```

  On strings, the bow is at the strike point, and the string is in two parts at the bow within the one loop (Smith; the ToolKit's Bowed). With nv what the bow gives, F the loop's loss and stiffness, P the period, and b the bow's share of the string from the bridge:

  ```
  L(t) = F[L(t - P)] + nv(t) - nv(t - (1 - b) P)
  string speed under the bow = (F[L(t - P)] - nv(t - (1 - b) P)) - 0.9 * L(t - b P)
  ```

  The first term is exact, the loop's own return; the second is the loop tapped at the bow point. The short part between bow and bridge has a loss of its own, 0.9 (`BOW_BRIDGE`): taken as lossless, a pattern seven periods long built up in it, heard 24 dB under the high notes; with the loss it is 44 to 63 dB under. Nothing is a sample late. The bow point is clamped to 0.02 to 0.5, and is 0.127 where the strike point is 0. A unison's other strings are given what the first is. On a part of modes or a bore, the bow feels the part as read before it acts (modes) or a sample late (bore).

* **Reed** and **jet** act while the key is held, starting and stopping over 15 ms. One draw of turbulence a sample:

  ```
  harder = 1 + 0.3 * max(0, velocity - 0.7)
  blown  = clamp(pressure * harder * on, 0, 4) * (1 + noise * turbulence)
  ```

  A note harder than 0.7 is blown up to 1.09 times harder, which brightens it; a softer one is only quieter (by the dynamics), since blowing it less hard put the clarinet's soft notes too near where a reed begins to speak (25 dB down at a velocity of 0.1).

  The reed is McIntyre, Schumacher, and Woodhouse's as the ToolKit's ReedTable has it (`tube::reed_reflection`): with `d = returned - blown`, it gives `blown + d * reed_reflection(d)`.

  The jet: half of what returns from the bore is reflected at the open mouth and half bends the jet. What returns passes a DC-blocking high pass at 2 Hz (at 10 Hz, its lead at a low note's first harmonic set the harmonics against the bore and flattened the pan flute's C3 by 12 cents). The bent jet travels down a line, is low passed at the jet cutoff, and switches sides of the edge by a hyperbolic tangent of slope 3 (`tube::jet_switch`), resting at the jet offset plus a stir of 0.001 of the turbulence so a jet resting on the edge has something to begin from:

  ```
  travel = jet * period * sqrt(0.7 / pressure') - lag       pressure' = clamp(pressure * 1.6, ...)
  gives  = blown * 1.6 * jet_switch(lowpass(jet line at travel) + offset + 0.001 * turbulence) + returned_half
  ```

  A jet on the edge with travel half the period feeds every odd harmonic and starves the even ones, which is a pan flute's sound. A concert flute's jet rests a little off the edge, so it spends longer on one side and makes even harmonics, and is slow, bending less to faster motion, so above the note the bore's own resonances ring (Fletcher; Verge). Those are the jet offset and the jet cutoff.

  **The kit tunes the bore to the jet** (`tube::jet_tuning`, looked at every 16 samples). The loop speaks where

  ```
  H e^(-jwD) (1/2 - g e^(-j theta)) = 1,    theta = 2 pi * jet
  ```

  with H the bore's loss and filters, D its trip, and g whatever gain the jet settles at. The magnitude gives g without knowing the jet's curve, `g = cos(theta)/2 + sqrt(cos^2(theta)/4 - 1/4 + 1/H^2)`; the angle phi of `1/2 - g e^(-j theta)` then gives `D = P (1 + phi / 2 pi)`. At a jet of 0.5 the bore is the note's own length; shorter, the bore is longer and its harmonics sit off the note's, which softens them. Much below 0.35 the octave takes over, as on a flute. So the jet input sets tone, not tuning; the travel still shortens with the square root of harder breath, so the pitch rises a little with pressure, exact at 0.7. The bore's frequency is the note's divided by the tuning's stretch; the low pass's lag comes off the travel.

Every exciter's view of the part is held within four times full scale (`FELT_MOST`): a string or bore gives back less than it is given, but a part of modes rings up under a steady push, and a reed on a membrane fed it without end, to 250 times full scale.

### 6.3. Parts

* **Strings.** One to three Karplus-Strong lines per note (dsp/src/string.rs), read in turn and run together as the string module's unison is, the first string's fit adopted by the others. The exciter goes in through the strike point's comb (`Place`), and what the exciter feels is read through a second comb at the strike point. Detune spreads the strings evenly between -detune and +detune semitones. The lowest note is 20 Hz, fixed (the lines are about 40 KB a voice for it).

  **The bridge couples a note's strings** (Weinreich, 1977). Each trip, the bridge takes from every string a share of the mean of what came back round their loops (`KarplusStrong::rest_coupled`). What the strings do together falls in the prompt decay; what they do against one another falls in the decay; the detune turns the one into the other. So a note falls fast and then slowly, as a piano's does: one string with one decay either rings like a harpsichord or is muted. The share:

  ```
  P = rate / hertz                     (period in samples)
  g(T) = 10^(-3 P / (rate * T))         (the loop gain for a T60 of T)
  takes = 1 - g(prompt) / g(decay)      (0 where prompt >= decay)
  ```

  It costs an add and a multiply a string. A key with one string has no prompt sound.

* **Parts of modes**: bar, tine, membrane, plate (with its aspect), modal string, closed tube, as the resonator has them (dsp/src/modal.rs; docs/modules/filters/resonator.md), with "part modes" modes. Driven at the strike point by how far each mode moves there, heard at the pickup point, tuned to the pitch with the stiffness, decay, and top decay. The exciter feels the sum of the modes by their shapes at the strike point. The damper is the whole part's: its loss retuned to the damped decay, with no damper point. The resonator's formula part is not offered.

* **Bore**: the tube's waveguide (`tube::Bore`), closed or open at the mouth. What goes in at the mouth comes back after the trip for the exciter; what the bell's low pass lets out is heard. The top decay and the strike and pickup points are not used. The damper is the loss retuned to the damped decay. A bore is felt a sample late: its length has always allowed for that sample, so it is exact.

### 6.4. Dampers

A damper is down when the key is up and the pedal (MIDI controller 64, heard as the string module hears it) is up, on keys at or below "dampers to". Down, the part rings at the damped decay, and the top decay is held no longer than it.

### 6.5. Tubes

One mode per note at the note's own pitch, driven by what the part gives and heard beside it at the tube level, ringing for the tube decay (dsp modal arithmetic, one lane). It is driven by what it loses each sample, `1 - 0.001^(1 / (decay * rate))`, so at its pitch it comes to what rings it: at 0 dB, once rung up, it is as loud at the note's pitch as the part, which is the bloom after a marimba's stroke. A real tube also answers at three and five times the note, where a marimba's bar has nothing, so one mode is the tube. It is each note's, so it is in the voice half.

### 6.6. Knock and damper noise

Each is a low sine and low-passed noise, each falling 60 dB in its time, starting at a peak of 0.2 times its gain at 0 dB (about a note's own):

* **knock**, at each note's own blow (not its bounces), softer for a softer note by the dynamics: 80 Hz at A0 to 160 at C8, falling in 0.06 s; noise under 1.5 kHz, falling in 0.02, at half the tone.
* **damper noise**, as a key with a damper is let go: 50 to 100 Hz, falling in 0.08 s; noise under 800 Hz, falling in 0.03, at 0.7.

Both come after the level and evening, so they are the same on every key, and go to the soundboard with the note.

### 6.7. The evening

The kit measures itself (`InstrumentKit::evening`). A kit as set, with its inputs where the patch has them rest (given by the planner as the kit is built, `ModuleSpec::at_rests`, docs/engine/graph.md, section 4; the preset's rests until then), sympathetic strings off, one voice, at 48 kHz, is played one key at a time, every third key from A0 (30 keys), at a velocity of 0.7. Each key is measured as

```
blend = (20 log10(peak) + 20 log10(rms)) / 2
peak = the louder side's;  rms over the mean of the two sides' powers
```

Not the middle's: through a board the sides differ in phase and the middle loses what they cancel, which a listener with two ears does not; alike on both sides, as a plate is, it is the middle to the bit.

over the first 0.4 s (from 0.15 s for an exciter that does not strike), and its gain is `clamp(-22.4 - blend, -36, 36)` dB, or 0 for a key that gives no sound. Keys between are read in a straight line in dB. -22.4 dB is what the piano came to with its hand-made table.

It is measured when a kit so set is first built, on whatever thread builds (never the audio thread), and kept for every kit set alike for the life of the program, keyed by a hash of the kit's settings and rests as printed. It depends only on what the patch file holds, so a saved and loaded patch sounds the same, and a patch whose rests move the sound, a harder hammer or a board in place of the strings, is evened as it stands rather than as the preset stood; a rest moved while the kit plays is taken up when the kit is next built. The 30 keys are measured at once on every core, each in an engine of its own with denormals flushed, so the bits are the same as one after another; a board of 768 modes, most of the cost, takes about a tenth of a second where one key after another took four, once per kit setting. A fitter moves the rests on every candidate, so it pays this on each.

### 6.8. The whole half

* **Soundboard** (body plate): a plate of modes (dsp/src/modal.rs) driven by the unplaced link at the strike point, heard at the pickup point, each mode's drive scaled by 1 / sqrt(k + 1) for mode k (from 0). Retuned every 16 samples where an input has moved, on a grid counted from when the kit was built; its level and the strings level are applied run by run on the same grid, so the samples are the same however the spans are cut. A board left alone comes to rest and costs nothing.
* **Board** (body board): a piano's board as statistics rather than as a plate, the same modal bank heard on two sides (`modal::run_stereo`). A grand's board has hundreds of modes below 1 kHz, about evenly spaced in hertz, overlapping into a continuum above, and radiates from a surface two metres long, so two ears or two microphones hear each mode with a magnitude and a phase of their own, alike where the wavelength spans the board and apart above. So: `modes` modes from the soundboard frequency to 12 kHz (or 0.45 of the rate). The lowest sit one to a key, from the first key at or above the lowest up to where the even spacing is finer than a semitone (about 260 Hz for 768 modes), each within 2 percent of its key; the rest are spread evenly from there, mode k at `from + (k + u) step` with u a uniform draw, so no two are alike. Each falls by the loss the decay and top decay set, as the plate's; each is driven alike; and each is heard on a side by a complex gain,

  ```
  apart = width * clamp(log2(f / 150) / log2(10), 0, 1)       alike below 150 Hz, apart above 1.5 kHz
  left  = (1 - apart) shared + apart * own_left                 shared: a magnitude, positive;
  right = (1 - apart) shared + apart * own_right                own_left, own_right: a magnitude at a random phase
  each over sqrt((1 - apart)^2 + apart^2), by sqrt(48 / modes), and by the radiation:
  radiates(f) = 1 below the coincidence, coincidence / f above
  ```

  A magnitude is drawn with its power uniform from a quarter to one, so from a half to one. Three things were found on the way, each by the Arius recording's D sharp 3, whose fundamental is its strongest partial. Spaced evenly, a mode every 15 Hz, a bass note's fundamental sat between two modes as often as not, 10 to 20 dB down, a dead note, whatever the decay; a maker voices such a note out of a board, and the keyed modes do the same. With a normal draw for the magnitudes, a point on the board whose mobility varies by 10 dB and more from mode to mode, a fundamental came out 16 dB under its second partial; what is radiated is the board as a whole, which is smoother. With a random sign on what the sides share, the tails of two neighbouring modes of opposite sign cancelled between them, a true zero as a point on a board has between its poles, which the board as a whole does not radiate. Even so the response is rough, 9 dB in standard deviation over 60 Hz to 2 kHz by the mode law computed outright, which is what a sum of resonators at random places gives and what a measured bridge-to-sound response looks like; it is what each partial of a note draws. The radiation is a board's: its bending waves radiate more readily the nearer they come to the speed of sound, which they reach at the coincidence frequency, about 1.5 kHz for a spruce board, and the modes damp more above it; level up to it and 6 dB an octave down is a plain reading of the literature's bridge-to-sound responses, not measured from a board, and a rise of 3 dB an octave below it, tried first, put the bass fundamentals 20 dB under their partials. The draws come from one fixed seed (SplitMix64), so a board of so many modes is the same board on every machine and in every build. What a side hears of a mode is `re * gain.re + im * gain.im`, the mode and the mode a quarter of a cycle on, which is the phase. The sides' correlation at a frequency is `(1 - apart)^2 / ((1 - apart)^2 + apart^2)`: 1 in the bass, 0 above 1.5 kHz at a width of 1, a half at a width of a half; over a note it is what its partials draw, so one note's sides may correlate anywhere, and an octave of keys averages to 0.48 in the second octave and 0.01 in the sixth. The strike and pickup points are not used; the strings level at -60 hears the piano through the board alone, as a piano is heard. Cost: a thousand modes with two outputs, about four thousand multiply-adds a sample, once for the instrument.
* **Sympathetic strings**: a bank of every key's string from A0 to C8 (88 keys) as "sympathetic modes" modes of a string, driven by the unplaced link at each key's strike point and heard everywhere. Each key's string is tuned as the key's own string from the kit's pairs (decay or damped decay, top decay, stiffness, strike point). A key's string is free (at its decay) while any voice holds the key, while the pedal is down, or above "dampers to"; damped otherwise. The string of a key a voice is playing is not driven, though it rings on: that string is the voice's own, and a second one driven at its own pitch for the whole note builds far over the others. Which keys are free is read at the start of each span. The level is in dB beside the strings: the bank's own gain is the input plus -44.5 dB (`SYMPATHETIC_AT_0_DB`), where 0 makes the bank under the pedal about as loud as the strings that ring it, measured on the piano. A patch file of format 3 or earlier, whose level was the bank's own dB, loads with 44.5 added. The bank comes to rest on the same 16-sample grid when it dies away.
* The duplex scale is the bank's strings above "dampers to", always free; the extra short strings beyond the bridge are not built.

## 7. Measured

* **The kit plays what the parts play.** A mallet and a string module given the numbers the kit has at C4 (hardness 1038 Hz, give 0.845, stiffness 0.00088, decay 4.04 s, top decay 0.70, strike point 0.0866, three strings 0.025 apart), the kit with no body: peaks 0.1678 and 0.0912, a ratio of 0.544 against the kit's C4 evening of -5.2 dB (0.550), and the first sound at the same sample (`survey_bisect`). This was measured before the strings were coupled at the bridge and the hammer made two bodies.
* **The piano's decay**, no room, a held note at 0.7, RMS in dB at 20 to 100 ms, 0.3 to 0.6 s, 1 s, 2 s, 4 s: C2 -24, -26, -28, -31, -38; C4 -23, -31, -30, -35, -43; C6 -35, -44, -53, -61, -83.
* **The felt hammer**: at a velocity of 0.7, 28 keys from A0 to C8 peak between -20 and -14 dB with no two neighbours 2 dB apart; every step of velocity is 3 to 5 dB on C2, C4, C6, and C7.
* **The evening**, each C at 0.7, peak/RMS while held in dB: piano -14.7/-27.9 at A0 to -11.7/-34.8 at C8; marimba -15.0/-33.3 at C2 to -14.3/-34.1 at C7; flute RMS -23.9 to -27.1; pan flute -26.5 to -29.3; bowed string -25.7 to -27.4.
* **The flutes**: the flute within 2 cents from C3 to C7, its second harmonic 13 to 16 dB under the first and its third 9 to 23; the pan flute within 7 cents (the top a little sharp), its second harmonic 22 to 42 dB under and its third 4 to 11.
* **The bowed string**: every key from G2 to E6 is -21 dB or better off its harmonics once settled, first harmonic strongest, within 4 cents, every C from C2 to C6 3 to 4 cents sharp. Through its body, from A5 up, the sound from 4 to 8 kHz is 18 to 34 dB under the whole where the bare string had 6 to 13. The body costs evenness: a standard deviation of 3.9 dB over 22 keys where the bare string had 2.0 (before the evening); a note under the plate's lowest mode is heard by its harmonics.
* **Why the bowed string and the pan flute are sharp**: a low pass in a loop delays the first harmonic more than those above it, and the loop's length is corrected at the first harmonic alone, so the loop's upper resonances sit sharp of whole multiples and a note locked to whole multiples by a bow or a breath settles between, sharp. For the bowed string, the loss filter is heavy (the short top decay) and the string's 32 allpass stages cannot take its phase out (bowed A2 3.5 cents sharp, A4 1.9). For the pan flute, the bell's low pass (1.1 to 7 cents at C4 to C7 with the bell at 3000 Hz, 0 to 3 at 12000). The flute is not sharp because its jet follows the bore no higher than the note.
* **Velocity on breath and bow**, peak dB over the seven velocities 0.1 to 1.0: the clarinet's C4 -25.9 to -11.1; the flute's C5 -30.9 to -12.1; the bowed string's A3 -27.9 to -15.8.
* **The sympathetic strings**, on the pedal test: the phrase under the pedal is 4 dB louder by RMS with the bank than without, and with the pedal up 1.4.
* **Against a recording of a solo piece** (patches/raindrop piano.calmsynth; the measures are demos/track_note.py's, docs/cli/analysis.md, section 12). The piano is tuned to A 444 (every note +15 to +18 cents), so the kit's pitch rests at 0.16. Its D4 recurs 65 times from pianissimo to fortissimo: the fundamental spans 25 dB (dynamics 26), and from the softest to the loudest the second partial stays 3 to 8 dB under the first, the third rises from -21 to about -15, and the fifth to eighth rise by 15 to 25 dB, which stiffening 1.5 gives. Its spectrum falls from the first partial at every dynamic, about 20 dB an octave to the fifth partial and flatter after; the kit's felt at a corner that matches the first three partials falls at 30 to 40 dB an octave beyond them (at a velocity of 0.15, partials 2 to 6 at -6.5, -19, -32, -45, and -56 dB against the recording's -8, -21, -30, -34, and -32), so the fitter, given the hardness and a high shelf after the kit, took a harder hammer (D4 about 1070 Hz, 440 at pianissimo) under a shelf of -21 dB above 1.2 kHz, and the comparison by region came from 6.1 to 4.8 dB apart with the mids 500 Hz to 1.9 kHz still 10 dB quiet through the note. The partials' falls, as 60 dB times early and after: D1 7 and 12 s (one string), A2 7 and 2 (the second), F sharp 3 2 and 4, D4 3.4 and 4.5, F sharp 5 2.4, E6 and A6 0.85 and 3.5; the preset's pairs gave A6 1.9 and 4.9 and D1 29, so the patch has prompt 20 to 0.5, decay 8 to 3, top 2 to 1. The recording's treble notes sit 5 to 10 dB under the middle in a chord, where a soft hammer under the shelf left C8 33 dB under C1 at one velocity; the treble level at +26 dB brings C8 to 13 dB under. Its stereo is wide, correlation 0.5 and the sides 4 dB under the middle in a single note; the kit's width and a reverb at 0.22 reach 0.88 and 10 dB.
* **The spacing and the board, four ways on one phrase** (demos/raindrop_piano.py; demos/raindrop piano/*.ogg and measurements.txt): the raindrop piano with its plate; the same with a spacing of 0.8 ms; the same piano through a board of 768 modes alone (patches/raindrop piano board.calmsynth, its board, shelf, and room fitted to the recording's quiet D4); and that board at half its width. The whole phrase's correlation and the sides under the middle: the plate 0.74 and -8.2 dB; spaced 0.70 and -7.5; the board 0.41 and -3.8; at half width 0.65 and -6.6. The recording's loud passage reads 0.59 and -5.8, its quiet opening 0.18 and -1.6. The first 60 ms of three notes, where the ear places them: a quiet D4, in the middle of the keyboard, is 1.00 through the plate with or without the spacing (the spacing is by distance from the middle), 0.68 through the board, 0.94 at half width; A6 is 0.93 through the plate, 0.70 spaced, 0.20 through the board, 0.71 at half width; D1 0.94, 0.90, 0.89, 0.95. Against the recording's quiet D4 the board's fit came to 4.5 dB apart by region (the plate's 4.8) with a better convergence, 0.32 against 0.38, and a shelf of -12 dB above 850 Hz where the plate wanted -21 above 1.2 kHz. All four are evened at their own rests and sit within 2 dB of one another.
* **The Arius grand** (patches/arius grand.calmsynth, from a recording of Clair de Lune on a Yamaha Arius, whose piano is a sampled concert grand; mono, and quiet throughout): the piano preset through its board with no room and no shelf, tuned to A 440 with a stretch, a function of the key adding `2.5 (x - 0.5)^2` semitones above the middle and `-1.5 (0.5 - x)^2` below (the recording's F6 +6 cents, A sharp 6 +12, C7 +16, F sharp 2 -6), stiffness 5e-5 to 8e-3 (the recording's D sharp 3 1.4e-4, A sharp 3 3.6e-4, C sharp 5 1.1e-3, F5 1.6e-3), prompt decay 6 to 0.6 and decay 20 to 3 (early falls of 2.6 s at D sharp 3 and 1.6 at F5, after 7 to 15), hardness 300 to 8000 Hz with stiffening 1 and dynamics 20. Its partials against the recording's, at a velocity of 0.4, dB from the first: F5 the second +5 against -5, the third -17 against -13; A sharp 3 +1 and -16 against -8 and -11; D sharp 3 -6 and 0 against -14 and -15. Every C from C1 to C8 peaks within 2 dB of the others at one velocity, the evening at the patch's own rests. Nothing fitted: the recording is chords under the pedal throughout, so no excerpt is one note.
* **The matched grand** (patches/matched grand.calmsynth; demos/matched_grand.py renders it beside each sample it was matched to, into demos/matched grand, with measurements.txt), from single notes of a piano cut by hand: C2, C4, and C6 at MIDI velocities 15, 60, 90, and 127, held about 4.9 s (2.45 s at C6) and let go at 0.2 s. Read from the samples with `partials`: B 4e-5 at C2, 3e-4 at C4, 3e-3 at C6, a geometric line (the pair rests at 1.1e-5 and 0.03); the prompt falls 5 to 6 s at C2, 2 to 3 at C4, 0.7 at C6, and the after 7 to 20, 9 to 14, and 6; the partials at 4 kHz fall 1 s early and 3 after at C4, 0.5 and 1.4 at C6; the strike points a null at the sixth partial at C2 and the eighth at C4; a thump near 100 Hz under C4 and 200 Hz under C6, 3 and 9 dB under the fundamental and ringing half a second; peaks 22 to 26 dB apart between velocity 15 and 127, about 8 dB per halving; the tuning A 440 with no stretch worth setting (C2 0, C4 +3, C6 +2 cents). The patch is the piano preset with no body, the strings heard bare, and what the board gave built beside it, because the board's modes land on single partials by chance (its third harmonic 21 dB over the sample at C4, the ninth 31 over at C2) where the samples are smooth: a high shelf at 2.8 kHz, -15 dB (the felt's spectrum falls too steeply above its corner, section 10, so the hammer is harder than the sample's spectrum and the shelf takes the top back); a bell cut that follows the key, at eight times the note, -12 dB at C2 and nothing from C4 up (the sample's C2 has partials level from the eighth to the fortieth, 15 to 25 dB under its loudest, which no felt corner gives: a soft hammer loses the partials at 2 to 3 kHz by 40 dB and a hard one over-brightens 300 Hz to 1.3 kHz by 10 to 20); a thump of its own, a round mallet with a little noise into a resonator of six inharmonic modes (ratios 1 to 3.6) whose pitch follows the key (90 Hz at C4, 200 at C6), whose ring shortens up the keyboard (0.9 s at C2, 0.5 at C4, 0.27 at C6), and whose level falls 40 dB from velocity 1 to 0, 30 dB from C4 to C2, and 7 from C4 to C6 (two modes ringing 0.6 s read as a tone a tenth under the treble notes); and a stereo spread after the voice sum, the mid split off and put back with a side made of two allpass chains (dispersers at 700 and 2500 Hz, 12 stages) added and subtracted at 0.9, which leaves the mid as it was, and a width module holding everything under 250 Hz in the middle, since the chains' phases differ even at 70 Hz and would pan the bass. Four laws by key, each a function of the note's key driving both ends of a pair alike: the hardness (the samples want about 500 Hz at C2, 3000 at C4, and 2000 at C6, a knee the geometric pair cannot make; below 1500 Hz at C6 the felt feeds on the string and the note blows up or dies), the stiffening (0.4 octaves at C2, 1.5 at C4, 0.8 at C6: the sample's pianissimo C2 is hardly duller than its fortissimo where its C4 loses 27 dB on the fourth partial), the level, and the thump's level; and one law by velocity on the dynamics, 28 minus 14 times the velocity, which turns the kit's straight dB line into the samples' 8 dB per halving. The two-stage decay is two kits, not one: the samples' after-sound is strong, 10 dB under the prompt sound at C6 three tenths of a second in and falling in 2.5 s, and one kit cannot give it without beating, since its after-sound is only what the detune has leaked from the strings' common motion by the time the prompt sound has died (section 6.3), so a small detune (0.004) left a knee, 35 dB down to a faint tail, sharper up the keyboard and heard as the note cutting out, and a large one (0.025) filled the knee with three equal strings beating 20 dB deep at 1 to 2 Hz. So "piano" carries the prompt sound alone, detune 0.002 and the prompt pair at the samples' early falls (18 s at A0, 0.15 at C8: 8 s at C2, 2.6 at C4, 0.6 at C6), and "after strings", the same kit with one string per note, no bank, and no knock, carries the after-sound at the samples' second-stage falls (12 to 1.5 s: 8 at C2, 4.7 at C4, 2.7 at C6), 16, 14, and 31 dB under at C2, C4, and C6 by a level law of its own. Both take the same curves of the key and the velocity. With it the envelope of C4 at 127 is within 1 to 4 dB of the sample's from 100 ms to 1.5 s and C6's within 2.5 dB to 1 s, and the level's movement at C6 is the sample's 10 dB where one kit gave 18. The right cure is in the engine (section 10): a second polarisation of each string, or a bridge that pulls the strings' frequencies together as Weinreich's does, so that one kit has an after-sound without beats. The kit evens itself at its rests and does not see a modulation (section 6.7), so each curve rests at its C4 value and the function adds the difference; with the hardness resting at 0 the C6 came out 13 dB hot. The damper noise falls with velocity, as the short samples show none at pianissimo. Against the samples, by `compare`, the long notes heard apart by 9.9, 10.2, 7.7, and 7.9 dB at C2 for velocities 15, 60, 90, and 127, 5.9, 8.6, 8.4, and 7.8 at C4, and 9.5, 10.3, 10.4, and 8.3 at C6; the short notes 5 to 8; the loudness before levelling within 2.1 LU on every long note; the stereo correlation 0.3 to 0.4 at C2 (the samples 0.2 to 0.4), about 0 at C4 (0), and 0.47 at C6, where the samples are -0.5, which no spread of a mono source gives on purpose. At the peak, the partials of the patch's C4 at 127 sit within 5 dB of the sample's from the first to the sixteenth but for the third and the eighth, nulls the sample has that look like its board; C2's within 5 to 10 but for the eighth and ninth, nulls likewise; C6's second partial is 7 dB under its fundamental where the sample has 15, the felt below 1500 Hz at C6 feeding on the string, and its fourth and fifth 10 dB under the sample's, a bump at 4 to 5 kHz the shelf cannot give. The thump sits 7 dB under C4's loudest partial and 17 under C6's fundamental at full velocity, the samples 8 and 9: quieter than the sample at C6 on purpose, where it was heard as a tone. Levels at full velocity from C1 to C8 within 4 dB of one another, C1 the quietest; the level law is held at its C6 value above C6 and the hammer at 2 kHz, since the quadratic rose at the ends and a 540 Hz felt at C7 blew the note up to full scale. The early and after falls of each partial at C4 and C6 are within a factor of two of the sample's; at C2 the sample's partials at 1 to 3 kHz fall 0.4 to 2 s early and ring 6 to 13 s after, which one loop filter cannot give, since what it loses early it loses late. Levels at full velocity from C1 to C7 within 3 dB of one another.
* **Cost**, 24 voices held, one thread, blocks of 64 at 48 kHz: the piano at a median of 14.0 percent with the bank (12.1 without), against 28.7 for the same piano as a patch of parts; on eight tasks about 5. A block in which 24 notes begin takes about 0.5 ms. Measured as each part was added: the marimba 10 percent, the clarinet 3.6, the flute 5.1, the bowed string 6.8.

## 8. Tests

testing/tests/kit.rs:

* The piano with and without its board, through its board alone on both sides, and with a spacing, a kit of modes (bar with and without board, tine, membrane, plate, modal string, closed tube), and the clarinet, flute, pan flute, bowed string, and piano with a pluck: each as the reference scheduler has it, to the bit.
* The spacing puts A0's right side 48 samples late at 1 ms and the middle key's within a sample; through a board at a width of 1 the second octave's sides correlate above 0.35 and the sixth's under 0.3 (one note's correlation is what its few partials draw, so an octave is averaged), and at a width of 0 both above 0.999; through the board alone every sixth key from C2 to C7 is within 6 dB of their mean. An ignored survey, `survey_evenness`, prints every third key's blend and the evening's dB for the piano.
* The clarinet, the flutes, and the bowed string speak at A3 within a quarter tone; then by the strings output, each C over their keyboards (the clarinet from A1) in tune within 15 cents with no harmonic more than 12 dB over the first.
* Every preset is within 4 dB of its own mean on every sixth key from C2 to C7, by the evening's measure, and the presets' means are within 4 dB of one another.
* The felt hammer: the top two octaves at 0.7 step less than 3 dB between neighbours, span less than 6, and stay under full scale; on four keys each velocity step is 1 to 7 dB.
* The kit on eight shards, 24 voices, chords, runs, the pedal, and a replan: the same bits as on one.
* The sympathetic strings ring under the pedal: C4 held, G5 louder with the bank than without; as the reference has it.
* The sympathetic strings follow a decay moved while playing, as the reference has it; a kit whose patch has the decay short from the start is built so.
* The kit offers the settings of what it has, per preset, and a setting not offered may still be set.
* A kit saved with the old names ("instrument", and the soundboard's unprefixed "modes", "aspect", "frequency", "decay", and so on) loads as it was; a kit saved at format 3 with the sympathetic level at -50 loads at -5.5.

Ignored surveys in the same file print the kit beside the parts patch (`survey_the_kit_beside_the_parts`, `survey_bisect`), loudness over voices, chords, and runs (`survey_loudness`), and the kit into the voice sum (`survey_into_the_sum`).

The random patches carry kits with every exciter and part, so the scheduler, shard, saving, and allocation tests hold every pairing (docs/testing.md).

* `the_voice_output_summed_is_the_strings_output`, `the_audio_output_is_the_strings_and_the_body`, and `a_per_voice_module_after_the_voice_output_hears_its_own_note` (testing/tests/kit.rs, 8 October 2026): the voice output summed by the voice sum is the strings output within 1e-6; audio is strings plus body within 1e-6 at a strings level of 0 dB; a chord through a gain made per voice on the voice output is the strings through one gain within 1e-6, and the engine is the reference's to the bit.

## 9. Dead ends

* **A friction that grips** (Friedlander's, as McIntyre, Schumacher, and Woodhouse have it: the string held to the bow while holding takes less than the rosin's grip, sliding under a friction that falls with speed). In a copy of the loop it put every key from C2 to A6 in tune within a cent, first harmonic strongest, settling in 13 to 22 periods. On the kit's string the low and middle keys were so, but the sound off the harmonics was -9 to -35 dB (against -32 to -53 now), E6 never settled at any force, and A5 and A6 were 14 cents flat and 17 sharp. Shortening the treble top decay to 0.02 and 0.005 s, on the thought that the copy's linear interpolation was a loss the kit's cubic lacks, changed nothing. The difference was not found; the kit's string has a loss filter with its own phase, reads between samples by a cubic, and has 3 samples between bow and bridge at A6.
* **Speeding the bow's settling.** The bow needs about 30 periods to settle on every key from C2 to A3 whatever its speed, force, or point (half a second at C2, 25 ms at C5): each trip of the corner is one chance for the bow to catch it. Tried and not the cure: the bow gathering speed over 6 and 16 periods; the string's decay from 6 s down to a quarter (no change until it broke the register). A faster bow at a lighter force (0.35 at 0.5) settles in 5 to 8 periods but onto two or three slips a period, the second or third harmonic strongest.
* **A piano heard through its soundboard alone.** With the strings at -60 dB and the board made dense (256 modes from 40, 55, or 85 Hz, ringing 0.15 to 0.4 s), the keys were 5 to 8 dB apart by their peaks' standard deviation and the top two octaves fell 10 to 15 dB, the plate having few modes up there. A plate of modes is a body for a bowed string; a piano's board wants something else, which is the board body of section 6.8: modes placed by a density rather than a plate's law, so the treble has as many as the bass.
* **A plate body that rings as long as the piano's** (0.15 s) for the bowed string is no body: 19 to 36 dB between one key and another.
* **The sympathetic bank as a hidden link channel per key** would have been 128 channels of zeros written for every voice every span, about a twentieth of a core; the whole half reads the patch's notes instead.

## 10. Open

* **The felt's spectrum falls too steeply** above its corner (section 7, the recording): 30 to 40 dB an octave where a recorded hammer falls 20 and flattens to 12 by the fifth partial. A felt with hysteresis (Stulov's, the force lagging the compression) spends longer in contact at a soft blow and still rises sharply, which is the shape that keeps the upper partials; until then a patch needs a harder hammer under a shelf, and a single velocity cannot tell the two apart.
* **A pair is one geometric line from A0 to C8,** and a piano's inharmonicity, hammer, and decays are not: B sits near 1e-4 over the wound bass, 3e-4 at D4, and 4e-3 to 8e-3 by E6 and A6 (the recording's reads), a knee at the bass break that two ends overshoot in the middle by three times; the recording's prompt decay hardly falls from D1 to D4 and then falls fast. A third point in each pair, at the break, or a curve setting.
* **The evening does not see a modulation** (section 6.7): it is measured at the rests, so a patch that bends a pair over the keyboard with a function of the key (the matched grand's hardness, stiffening, and level, section 7) is evened for the rests alone, and a rest put at 0 with the curve adding everything evens the kit for a hammer of nothing, 13 dB out at C6. A curve is to rest at its middle value and add the difference. An evening measured with the patch's modulators at each key, or the evening made a setting the player can redo, would free the rests.
* **A key struck while its strings still ring** starts a new voice beside the old one, so a repeated note under the pedal sums two sets of strings where a piano has one, struck again in motion. The second blow belongs on the first voice's strings.
* **The board is statistics, not a board.** Its modes are placed by a flat density and its radiation is one curve about the coincidence (section 6.8), a plain reading of the literature and not a measured board; the board's impedance draining each partial of the strings stays in the decay pairs. A measured bridge-to-sound response of a grand, as the envelope, would be the next step.
* **The spacing is nothing through the board alone**, since the board hears the note before it is placed; a board that heard the placed sides, each side's modes driven by its own side, would carry it at twice the modal cost. The board's own phases give the attack its width instead.
* **The bow's bottom octave**: slow to settle (above) and rough at C2 (-13 dB off its harmonics settled, -3 in its first half second). A player's cure is the attack, force and acceleration matched at the start (Guettler), and a friction that grips.
* **The bowed string's high notes** are a bare sawtooth before the body; a width to the bow is not built.
* **The bowed string and pan flute are sharp** (section 7), the bowed string by a constant 3 to 4 cents.
* **The evening's limits**: a key that hardly speaks is brought up with the rest, so the clarinet's extremes are loud breath; the evening follows the preset's rests, not where the soundboard's inputs rest.
* **Half-pedalling**, which wants the pedal as a number through the engine and the protocol rather than a switch.
* **A pluck as a displacement** set on the string and let go, rather than a force pulse; a pluck's position and width.
* **A second way of moving for each string** (vertical and horizontal polarisation), which would also give single-string keys a prompt sound, and an after-sound without beats: the bridge takes a share of the strings' common motion but does not pull their frequencies together, so the after-sound is only what the detune leaks, a knee at a small detune and deep beats at a large one, which the matched grand (section 7) works round with a second kit of one string per note. Weinreich's coupling is complex: its reactive part splits the strings into a symmetric mode that decays fast and an antisymmetric one that decays slowly, both struck at once, with no beating below the coupling's bandwidth.
* **The duplex strings** beyond the bridge, tuned to harmonics.
* **A piano's board** as a filter measured from a board, or far more modes.
* **The sympathetic bank's cost**: every damped string is still run; gating could skip keys at rest.
* **Whether the room** belongs in the whole half or stays the reverb module's.
* **The breath noise** of the flutes is the same turbulence as the clarinet's and has not been listened to; the flutes' bell at 3000 Hz at both ends has not been revisited.
