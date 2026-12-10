# The minimixer

Every module that makes or works on sound has a small mixer of its own, its minimixer (Rory, 25 October 2026): a gain and pan before it, a dry and a wet with auto gain, and a gain and pan after it, as inputs of the module under the category "minimixer". A patch used to trim a module with gain modules before and after it; six of the growling acid stab's 23 modules were gains (CalmSynth-Factory, patches/bass), and an imported Serum preset made a gain for every oscillator's level and effect's mix. The kinds are engine/src/minimixer.rs; the player's words are book/src/modules.md, section 12.1.

## 1. Which modules have one

A kind has a minimixer unless its category in the player's list is modulators, logic, notes, flows, debugging, or additive (`UNMIXED_CATEGORIES`, engine/src/minimixer.rs), so that a category new to the list has one unless it is named there. The list was once of the categories that had one, and the filter wheel's and Airwindows' categories, which came after it, had none (Rory, 7 November 2026: I thought they all did). A category that is a path ("filters/surge xt") goes by its first step. Of the rest, none for the MSEG, a modulator first, and the kinds whose sound is more than their first port: the band splitter, the mid side split and join, the dry wet, and the sample interleaver, whose two inputs are heard alike; and Surge XT's scene parts, its noise, filter block, low cut, hard clip, and combinator, which the Surge import places as Surge has them. Of physical, the bow, breath, and mallet are makers, as the oscillators are, and the rest take sound in, as filters do. An Airwindows effect with a dry and wet of its own has the minimixer's too, as the distortion has (section 7).

Additive has none yet, as its kinds are played within a chain of partials (docs/engine/partials.md, section 2), which plays no member's minimixer (section 7). A port of partials is never the minimixer's sound (`Shape::of`), so the render would have the output's part alone and the others none.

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
| auto gain | 0 | add | a choice: 0 off, 1 measured, 2 static (`AUTO_GAINS`); heard at once when set |
| output amplitude | 1 | multiply | |
| output dB | 0 dB | add | |
| output pan | 0 | add | stereo |

Auto gain is an input rather than a setting so that turning it on rebuilds nothing: a setting changed is a new spec, and the module would lose what it held, a reverb its tail, while a clip loops. It is a choice all the same (Rory: autogain is a number rather than a menu): an input's `options` (`Input::choosing`) name its values from 0, and the protocol's input carries them (protocol 49), so the controller says and sets it as a choice, the command line's `set` takes an option by its name and `show` says it, and the plugin gives the host its options. A value is the nearest option (`AutoGain::of`), so a patch saved when auto gain was on from 0.5 is measured as it was.

Where a setting renumbers a module's own inputs (a multiband compressor's bands, a superfilter's filters), its minimixer's rests and connections go to where the new spec has them by what they do (`Document::replace`, `replace_moving`); a minimixer the new spec lacks takes its connections with it.

## 3. The arithmetic

Before the module, for each channel c of its first input for sound:

    gained(c) = sound(c) * input amplitude * gain(input dB) * share(c, input pan)
    dry(c)    = sound(c)

After it, for each channel c of its first output for sound, where w is the module's sound and d the dry:

    matched   = makeup(d, w)            where auto gain is measured
              = reckoned               where it is static, and the module reckons its own
              = 1 / |input gain|       where it is static otherwise, held within 24 dB
              = 1                      where it is off
    mixed(c)  = w(c) * matched * wet amplitude * gain(wet dB)
              + d(c) * dry amplitude * gain(dry dB)       left out where the dry's level is exactly 0
    out(c)    = mixed(c) * output amplitude * gain(output dB) * share(c, output pan)

`share` is the pan module's balance (engine/src/modules/mixing/pan.rs): `share(left, p) = 1 - clamp(p, 0, 1)`, `share(right, p) = 1 + clamp(p, -1, 0)`, and 1 for a mono port. `makeup` is the superfilter's (`calmsynth_dsp::superfilter::Makeup`): the K-weighted powers of the dry and the wet smoothed over 50 ms, and the gain the square root of their ratio, held within 24 dB either way and held where the dry is below -90 dB. Turned on, it measures afresh; a voice that ends forgets it.

The dry is the sound before the input's gain, so the input's gain drives the module and auto gain matches what comes out to what came in before it was driven. At rest every gain is exactly 1 and the dry's level exactly 0, and the dry is left out, so a minimixer at rest gives the module's sound to the bit, whatever the dry holds.

### 3.1. Static auto gain

Measured auto gain follows the sound, so it takes the edge off the dynamics a distortion adds, and it is late by its 50 ms. Static auto gain is worked out rather than measured, so it follows nothing but the controls. Everywhere it undoes the input's gain, `input amplitude * gain(input dB)`, the pan aside, which a module that does not distort gives back exactly: a filter driven 18 dB is the filter at rest. A shaper also knows its curve, so the distortion, the shaper table, the pickup, and the bit crusher reckon their own (`minimixer::RECKONING`), the makeup that brings a reference sine back to its level:

    x(t)     = R sin(2 pi t),  R = 0.5, at the middles of 64 equal steps of a cycle
    w_c(t)   = out_c(input gain * x(t)) - its mean      out the plain curve at the module's drive, bias, and mix
    reckoned = rms(x) / sqrt((ms(w_left) + ms(w_right)) / 2),   held within 24 dB

The reference is half of full scale, about where an oscillator sits; a sound louder than it comes out louder than it went in and a quieter one quieter, as a saturating curve squeezes, so the shaper's own dynamics are kept. The curve is the plain one: an antialiased and oversampled shaper loses what its curve makes past half the rate, so a fold driven 36 dB in all comes out 0.7 dB under its reference and at 48 dB 3.4 dB under; every other shape is within 0.06 dB however hard it is driven. Plain RMS, too, where measured auto gain weighs the highs as a loudness meter does.

A shaper works it out again only where what it is worked out from has moved, a gain by 0.1 dB or anything else by 0.005, and follows it over 2 ms (`minimixer::Reckoned`): an LFO sweeping a drive has it worked out a few hundred times a second, and the sound does not step. It is sample by sample, so the same in any blocks.

## 4. How it is played

A minimixer is played where it is in use (`Document::minimixer_in_use`): where any of its inputs rests other than where it starts, bit for bit, or has a connection, or it has been set while playing this session (`Document::play_minimixer`, a flag on the module that is never saved). One not in use is not in the plan at all, and costs nothing.

One in use is two bodies more of its module (docs/engine/planning.md, section 1; the planner's `Body`, the reference's `Placed`): before it, with `Half::MixerIn`, the minimixer's input; after it, with `Half::MixerOut`, the rest. Each is per voice where the half of the module it joins is, built from a spec of the minimixer's own (`Shape::spec`) and carried from plan to plan by the module's number and its half. `body_ports` lays them out (`Shape::ports`):

* The body before takes the module's first input for sound, by the module's own index, so every connection to that input arrives there, then the minimixer's input gains. It gives the sound gained and the dry, by hidden connections, and where there is a dry, the input's gain, for static auto gain.
* The module's own body keeps its first input and output for sound in their places, with no index of the module's: they are fed and heard by hidden connections.
* A shaper that reckons its own static auto gain (`Shape::reckons`) has a hidden input more, the input's gain, and a hidden output more, its makeup, each after its own ports.
* The body after hears the module's sound, the dry, the input's gain, and a shaper's makeup by hidden connections, then the rest of the minimixer's inputs, and gives the module's first output for sound, by the module's own index, so every connection from that output, and a tap on it, starts there.

The hidden connections (`RingKey::Mixer`) are joined as a module of two halves' link is, adding, undelayed: from the body before into the module, the dry from it into the body after, and the module's output into that; and the input's gain from the body before into the body after and into a shaper, and the shaper's makeup into the body after. The dry goes beside the module, so the planner pads it to arrive with the module's latency (section 3 of planning.md), as it pads any connection, and a late module's dry and wet line up.

The voice sum's minimixer is the one case with a rule of its own. The sum is where the voices are added: what leaves it is one signal, and a connection from it is the sum of its voices (`ModuleSpec::sums_voices`). With its minimixer in use its sound leaves by the body after it, so that body is then where the voices are summed, and the hidden connection from the sum's own body into it carries each voice's sound to that voice, as every other hidden connection does. Until 10 December 2026 the sum's own body was still taken for where they are summed: every voice of the body after heard all the voices, and those were then summed again, so a chord of n notes was n times as loud again, sixteen times one note for four (Rory heard it as clicks and "an extra sum somewhere" under a sampler whose velocity went to the sum's input; testing/tests/voices.rs, `a_chord_is_the_sum_of_its_notes_with_the_sums_minimixer_in_use`). The planner and the reference both had it, so they agreed.

A bypassed module's sound goes past its minimixer too, as its first input for sound is joined to where its first output for sound went (docs/engine/graph.md, section 6).

### 4.1. Set while playing

A rest set while playing builds no plan, and the engine has no body for a minimixer not in use. So the plugin, before it sets a rest on one (`Editing::ready_minimixer`, from the controller's knob or the host's automation), has it played and sends a plan built with its rests where they were, then the rest, which glides there over 5 ms as any rest does (docs/engine/state.md, section 4). Turned back to where it started, it is played on until the patch is loaded again, the same to the bit.

## 5. Elsewhere

* **Tidying** (tidy.md) folds a patch's gains, pans, and dry wets into the minimixers of the modules they trim; the imports end with it.
* **Saving:** a minimixer's input is saved only where it is moved (patchfile/src/lib.rs), as every module has up to eleven; the sprawl stress patch's file doubled to 714 KB before this.
* **Randomize** leaves them alone (`Input::rolls`): they are the player's mix, not the sound's design.
* **The book's module reference** says which of them a module has and describes them once (book/generate.py).
* **What it costs:** inputs() makes the minimixer's inputs each time it is asked. The sprawl stress patch, 971 modules all with minimixers at rest, planned in 38.2 ms against 34.8 before, saved in 7.1 ms against 2.0, and loaded in 9.3 ms against 7.0; it played in 112.6 percent of real time against 111.9, within a run's noise.

## 6. Tests

testing/tests/minimixer.rs: at rest, played or not, the module to the bit (a filter, a driven distortion, a filter per voice, a linear-phase filter table, an oscillator); every input moved and the output amplitude modulated, the same bits in any blocks and as the reference, for all voices and per voice; the dry alone, upside down, against the sound straight past a filter table of 21 ms, silence; auto gain holding a distortion driven 24 dB within 0.2 dB of its input, where unheld it is 2.8 dB louder; auto gain a choice whose values are the nearest option, a saved 0.5 measured; static auto gain bringing a sine at the reference back within 0.06 dB through the soft, hard, and lopsided shapes driven 24 to 48 dB, and the fold 0.7 dB at 36 and 3.4 at 48, the shaper table, the pickup, and the bit crusher within 0.5 dB, a filter driven 18 dB the filter at rest within a hundred-thousandth; static played as the reference plays it and the same in any blocks, for every shaper and a filter, all voices and per voice, with the input's gain and the module's drive each swept by an LFO; a rest set on a minimixer not yet played, after the plan that plays it, the same bits as a rest played at that sample; a multiband compressor's bands from three to five and to two carrying a minimixer's rest and connection; a bypass passing a minimixer by; the filter wheel and every Airwindows kind having one, and modulators, logic, notes, flows, debugging, additive, and the sample interleaver none. plugin/src/editing.rs: a rest set on one not yet played sends the plan first and the rest after, and the next the rest alone. The random patches set a minimixer's input of a random module (testing/src/patches.rs, `Edit::SetMinimixer`), so the scheduler's, the shards', and saving's tests play them.

Found while they were written: a minimixer with no dry looked up the inputs it lacks and found the body's first, the module's sound, which it then multiplied by itself twice; the at-rest test caught it on the oscillator.

## 7. Open

* The modules with a mix or dry and wet of their own keep them: the distortion's mix, the scream's dry and wet, the supertap's dry, the multiband compressor's input and output gain. Those the minimixer can stand for could be moved into it, a patch's rests going with them; the distortion's dry is mixed in at the oversampled rate, so that it and the wet pass the same filters, which the minimixer's cannot.
* The additive render has no minimixer: a chain of partials would have to play its member's bodies, or the render's output part be worked inside the chain.
* The minimixer's bodies do not tick, so a cycle through a module with one in use runs the general step a sample at a time (planning.md, section 6.1).
