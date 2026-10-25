# The minimixer

Every module that makes or works on sound has a small mixer of its own, its minimixer (Rory, 25 October 2026): a gain and pan before it, a dry and a wet with auto gain, and a gain and pan after it, as inputs of the module under the category "minimixer". A patch used to trim a module with gain modules before and after it; six of the growling acid stab's 23 modules were gains (CalmSynth-Factory, patches/bass), and an imported Serum preset made a gain for every oscillator's level and effect's mix. The kinds are engine/src/minimixer.rs; the player's words are book/src/modules.md, section 12.1.

## 1. Which modules have one

A kind has a minimixer where its category in the player's list is oscillators, kits, filters, distortion, effects, or mixing (engine/src/kinds.rs), but for the MSEG, a modulator first, and the kinds whose sound is more than their first port: the band splitter, the mid side split and join, and the dry wet. Modulators, logic, notes, flows, debugging, and the core have none.

Its shape (`Shape::of`) is from the module's own ports: its first input for sound, where it has one, and its first output for sound. An oscillator or a kit makes sound rather than working on it, and its inputs for sound are ways back into it or modulations (the wavetable oscillator's copy FM, a mallet's or a bow's string, a breath's back, the object-based kit's objects), so it has no input's part, nor a dry or wet, but for the sample and hold, which holds the sound it is given (Rory: dry and wet appeared on a wavetable oscillator's). With an input it has an input amplitude and dB, and a pan where the input is stereo; with both, a dry amplitude and dB, a wet amplitude and dB, and auto gain; with an output, an output amplitude and dB, and a pan where the output is stereo. An oscillator has the output's three; a gain all eleven.

## 2. Its inputs

`ModuleSpec::own_inputs` is every kind's own, and `ModuleSpec::inputs` is those and then the minimixer's, which no kind says otherwise; so the document, the controller, the patch file, and the protocol see them as any other inputs, connectable and modulated, and a module's own inputs keep their numbers. Each is in the half `Half::MixerIn` or `Half::MixerOut`, never a module's own.

| Input | Rests at | Connections | Notes |
|---|---|---|---|
| input amplitude | 1 | multiply | |
| input dB | 0 dB | add | mapped to a gain, as a gain's dB |
| input pan | 0 | add | stereo; the pan module's balance |
| dry amplitude | 0 | add | resting at nothing, so an envelope brings the dry in |
| dry dB | 0 dB | add | |
| wet amplitude | 1 | multiply | |
| wet dB | 0 dB | add | |
| auto gain | 0 | add | on at 0.5 and above; heard at once when set, as a choice is |
| output amplitude | 1 | multiply | |
| output dB | 0 dB | add | |
| output pan | 0 | add | stereo |

Auto gain is an input rather than a setting so that turning it on rebuilds nothing: a setting changed is a new spec, and the module would lose what it held, a reverb its tail, while a clip loops.

Where a setting renumbers a module's own inputs (a multiband compressor's bands, a superfilter's filters), its minimixer's rests and connections go to where the new spec has them by what they do (`Document::replace`, `replace_moving`); a minimixer the new spec lacks takes its connections with it.

## 3. The arithmetic

Before the module, for each channel c of its first input for sound:

    gained(c) = sound(c) * input amplitude * gain(input dB) * share(c, input pan)
    dry(c)    = sound(c)

After it, for each channel c of its first output for sound, where w is the module's sound and d the dry:

    matched   = makeup(d, w)        where auto gain is on, and otherwise 1
    mixed(c)  = w(c) * matched * wet amplitude * gain(wet dB)
              + d(c) * dry amplitude * gain(dry dB)       left out where the dry's level is exactly 0
    out(c)    = mixed(c) * output amplitude * gain(output dB) * share(c, output pan)

`share` is the pan module's balance (engine/src/modules/mixing/pan.rs): `share(left, p) = 1 - clamp(p, 0, 1)`, `share(right, p) = 1 + clamp(p, -1, 0)`, and 1 for a mono port. `makeup` is the superfilter's (`calmsynth_dsp::superfilter::Makeup`): the K-weighted powers of the dry and the wet smoothed over 50 ms, and the gain the square root of their ratio, held within 24 dB either way and held where the dry is below -90 dB. Turned on, it measures afresh; a voice that ends forgets it.

The dry is the sound before the input's gain, so the input's gain drives the module and auto gain matches what comes out to what came in before it was driven. At rest every gain is exactly 1 and the dry's level exactly 0, and the dry is left out, so a minimixer at rest gives the module's sound to the bit, whatever the dry holds.

## 4. How it is played

A minimixer is played where it is in use (`Document::minimixer_in_use`): where any of its inputs rests other than where it starts, bit for bit, or has a connection, or it has been set while playing this session (`Document::play_minimixer`, a flag on the module that is never saved). One not in use is not in the plan at all, and costs nothing.

One in use is two bodies more of its module (docs/engine/planning.md, section 1; the planner's `Body`, the reference's `Placed`): before it, with `Half::MixerIn`, the minimixer's input; after it, with `Half::MixerOut`, the rest. Each is per voice where the half of the module it joins is, built from a spec of the minimixer's own (`Shape::spec`) and carried from plan to plan by the module's number and its half. `body_ports` lays them out (`Shape::ports`):

* The body before takes the module's first input for sound, by the module's own index, so every connection to that input arrives there, then the minimixer's input gains. It gives the sound gained and the dry, by hidden connections.
* The module's own body keeps its first input and output for sound in their places, with no index of the module's: they are fed and heard by hidden connections.
* The body after hears the module's sound and the dry by hidden connections, then the rest of the minimixer's inputs, and gives the module's first output for sound, by the module's own index, so every connection from that output, and a tap on it, starts there.

The hidden connections (`RingKey::Mixer`) are joined as a module of two halves' link is, adding, undelayed: from the body before into the module, the dry from it into the body after, and the module's output into that. The dry goes beside the module, so the planner pads it to arrive with the module's latency (section 3 of planning.md), as it pads any connection, and a late module's dry and wet line up.

A bypassed module's sound goes past its minimixer too, as its first input for sound is joined to where its first output for sound went (docs/engine/graph.md, section 6).

### 4.1. Set while playing

A rest set while playing builds no plan, and the engine has no body for a minimixer not in use. So the plugin, before it sets a rest on one (`Editing::ready_minimixer`, from the controller's knob or the host's automation), has it played and sends a plan built with its rests where they were, then the rest, which glides there over 5 ms as any rest does (docs/engine/state.md, section 4). Turned back to where it started, it is played on until the patch is loaded again, the same to the bit.

## 5. Elsewhere

* **Saving:** a minimixer's input is saved only where it is moved (patchfile/src/lib.rs), as every module has up to eleven; the sprawl stress patch's file doubled to 714 KB before this.
* **Randomize** leaves them alone (`Input::rolls`): they are the player's mix, not the sound's design.
* **The book's module reference** says which of them a module has and describes them once (book/generate.py).
* **What it costs:** inputs() makes the minimixer's inputs each time it is asked. The sprawl stress patch, 971 modules all with minimixers at rest, planned in 38.2 ms against 34.8 before, saved in 7.1 ms against 2.0, and loaded in 9.3 ms against 7.0; it played in 112.6 percent of real time against 111.9, within a run's noise.

## 6. Tests

testing/tests/minimixer.rs: at rest, played or not, the module to the bit (a filter, a driven distortion, a filter per voice, a linear-phase filter table, an oscillator); every input moved and the output amplitude modulated, the same bits in any blocks and as the reference, for all voices and per voice; the dry alone, upside down, against the sound straight past a filter table of 21 ms, silence; auto gain holding a distortion driven 24 dB within 0.2 dB of its input, where unheld it is 2.8 dB louder; a rest set on a minimixer not yet played, after the plan that plays it, the same bits as a rest played at that sample; a multiband compressor's bands from three to five and to two carrying a minimixer's rest and connection; a bypass passing a minimixer by. plugin/src/editing.rs: a rest set on one not yet played sends the plan first and the rest after, and the next the rest alone. The random patches set a minimixer's input of a random module (testing/src/patches.rs, `Edit::SetMinimixer`), so the scheduler's, the shards', and saving's tests play them.

Found while they were written: a minimixer with no dry looked up the inputs it lacks and found the body's first, the module's sound, which it then multiplied by itself twice; the at-rest test caught it on the oscillator.

## 7. Open

* The modules with a mix or dry and wet of their own keep them: the distortion's mix, the scream's dry and wet, the supertap's dry, the multiband compressor's input and output gain. Those the minimixer can stand for could be moved into it, a patch's rests going with them; the distortion's dry is mixed in at the oversampled rate, so that it and the wet pass the same filters, which the minimixer's cannot.
* A static auto gain, worked out from a shape's curve at the drive rather than measured, for the distortion modules, as a second mode of the auto gain input.
* The minimixer's bodies do not tick, so a cycle through a module with one in use runs the general step a sample at a time (planning.md, section 6.1).
