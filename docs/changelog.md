# Changelog

What each release brought, for the players who test it. A release's heading is its name; the newest is first.

## 1. Since Alpha1

* **The filter clasp,** a new one of Rory's Specials: a low pass and a high pass, each with its own cutoff, that both move to a shared midpoint as you turn up its morph. Side by side, the band between them is removed, and it closes to a notch at 12 dB or to the plain sound at 6 and 24 dB. In a row, it opens from near silence to a band pass that rings at the midpoint. It has a downsampler after the filters, whose rate is a multiple of the note's pitch: at a whole multiple, what folds down lands on the note's harmonics, so the removed band fills with pitched sound where a plain downsampler would fill it with noise. With the downsampler on, put an oversampler on the clasp to make bright sounds land more exactly.
* **Patches load much faster,** most of all ones with an object-based kit: one that took 80 milliseconds takes 6. A project with many of them opens accordingly.
* **Editing a patch with a sound script, a superfilter or an FM kit in it is quicker:** every change you made was slowed by each of them, a sound script most, and with several in a patch the tree fell behind your keys.
* **Closing a project no longer waits** a tenth of a second for each instance of CalmSynth in it.
* **Two notes on one key end separately** where the host numbers its notes, as CLAP hosts can: ending one note lets go that note and leaves another on the same key sounding. Before, the first to end cut both. A mono patch still plays the key, held while any note holds it. Hosts that send plain MIDI are as they were.
* **Fixed:** with the voice sum's own minimixer in use, a chord was far too loud: four notes together came out sixteen times as loud as one, where they should be four times. It showed as clipping and clicks under chords. Any patch that moved or modulated the voice sum's minimixer was affected, and now sounds quieter under chords, as it should.
* **The host input has an output for every input of the plugin:** main, sidechain 1, 2 and 3, and channels 1 and 2. One host input now gives a patch its sound and its sidechains, where you needed a module for each. Its port setting is gone. Patches saved before are converted as they load and sound as they did. A patch saved now is format 15, which earlier versions do not read.
* **Sidechains on the multiband and three-band compressors:** each has a sidechain setting and a sidechain input, as the compressor has. Each band is turned down by the same band of the sidechain, so a kick ducks the lows and leaves the highs alone. Quiet bands are still brought up by their own level.
* **The safety dialog is on Alt+Shift+L**, where it was Alt+L.
* **Fixed:** Shift+Tab out of the tree from a setting said "Settings can't be modulated." That is now said when you release Shift in the tree, so not when Shift was for Shift+Tab. Shift+Tab into the tree could also finish a connection begun there earlier, or refuse one; it no longer does.
* **Samples are previewed** in the dialog where you choose one, as patches are in Open patch: each audio file plays as you move onto it, through the instance's track. Ctrl+Up and Ctrl+Down set the level, which starts at off and is shared with the patch preview. The wavetable editor's dialogs for choosing a recording do the same.
* **The plugin tells its host when the patch has changed.** After you change a patch in the controller, the host knows its project has something to save: REAPER marks the project as changed.
* **An instance takes its track's name.** Where the host says what its track is called, a new instance is named after it, and renamed when the track is. An instance you have named yourself keeps its name.
* **The mid side processor:** its process setting has a third choice, both. Every module it applies to is copied: the original works on the mid, the copy on the side, and the two are added together. In this mode it has an output, side, which is 0 for the mid and 1 for the side. Connect it to a parameter of one of the modules, and the modulation's minimum is what the mid gets and its maximum what the side gets.
* **Wavetables:** a WAV file that is a single cycle of a wave now opens as a wavetable of one frame, whatever its length. The 600-sample cycles of the Adventure Kid collection open, where they were refused before.
* **The sound script kit:** sounds of things happening, a knock, something dropped, a ball rolling, a creak, a ratchet, a motor, water, wind, a shot. You say what happens and when: each part has a row of points, each at a time from the start of the note, that sets one of its values or triggers it. Set up like the MSEG, with a count of parts and a count of points for each. Heard in a studio, in the open, or in a wood. A script has a length, where it ends, and can loop: forward, backward, or back and forth, until the key is released, for a number of loops, or for a time, with each loop's random details new or the same. In the tree, a point's line says its time, its action, and its curve. A part can be given a name, which its category is then listed by.
* **Sound script blueprints:** the kit's new blueprint setting writes a whole script for you, 86 of them: fire, steam and air with valves, explosions and guns, engines from a lawnmower to a helicopter, electric machines, clocks and ratchets, doors and footsteps, things struck, dropped and rolled, and water. Choose one and change anything in it. Sounds that go on loop while you hold the key. Every blueprint is balanced to about the same loudness.
* **Sound script:** a new kind of part, the engine: a combustion engine heard through its exhaust, with its cylinders, pipe length, silencer, throttle, and uneven firing.
* **Sound script:** a motor is now about as loud at every speed, and has a loudness growth to say how much louder it gets as it speeds up. Before, it was balanced at one speed and could be 40 dB louder or quieter at another, over full scale at worst. It also has flutter, a small wavering of its speed. Patches with a motor part will sound different in level.
* **Sound script, fixed:** a trigger at certain times, such as 0.01 seconds, never happened. Liquid with bubbles of a few centimetres grew louder without end. Dense crackling was far louder than sparse crackling. Parts in a housing are balanced with the housing's panels. A new rubbing part creaks, where it was silent on most bodies.
* **The object-based kit:** an object can be given a name, which its category is then listed by.
* **Fixed:** inserting an oscillator, from the list or from a patch, or moving one, before a connected input for sound was refused. A bow or breath so inserted no longer takes the sound there into itself.
* **Fixed:** a chorus with rate spread had moments where all its copies came together and it sounded like one late copy of the sound. Each copy's rate is now unrelated to the others', so four or more copies rarely or never do. A patch using rate spread sounds as it did in character, but not sample for sample.
* **An autostack says its chain** after its mode: what its stack comes to as it is played.
* **Copy, cut, and paste** modules with Ctrl+C, Ctrl+X, and Ctrl+V, within a patch, between instances, or as files to share. Duplicate, which Ctrl+C was, is in the command palette.
* **DSP code** can be inserted into a path of sound and bypassed: its inputs have a "takes sound" switch, on for x. Patches from before have it on for the first input that can take sound. A patch saved now is format 14, which Alpha1 does not read.
* **Spectral echo and spectral dispersion** can follow one another: each hears the partials in both halves of the list the other gives.
* **Fixed:** Replace, swapping, moving, duplicating, Insert Beside, and inserting from a patch connected only a band splitter's first band; every band now goes on, as with Insert Before. A splitter given more bands connects them where its top band goes, and can be given fewer without disconnecting bands that go where the new top does.
* **Fixed:** a follower modulating the chain of partials it reads crashed (it now runs with its loop delayed), and a resynthesis with a noise density above 12 crashed.

## 2. Alpha1

The engine is stable: hours in REAPER with many instances, and no crash reported.

* **Flows:** a patch within the patch, played as one module behind controls its maker names, with morphs between snapshots. Make, save, insert, and update flows; open one as its own tree. The factory has a Minimoog Model D, a DX7, and nine analog classics as flows: the Juno-106, Prophet-5, MS-20, TB-303, OB-Xa, Jupiter-8, CS-80, ARP Odyssey, and SH-101, each with three patches.
* **The Serum import,** refined until most presets sound close to Serum, with the report as the patch's description. DX7 sysex imports too, a voice or a bank.
* **Notes as signals:** MIDI notes, groups of voices, the arpeggiator, the step sequencer, the polyphonic sequencer with Import MIDI clip, the stack, and the transport. Oscillators, envelopes, and samplers can be begun by a trigger.
* **Randomize:** a module or the whole patch, with pins and undo, each roll checked so that it is neither silent nor far louder.
* **Speed:** large patches take far less processor; RMPx's flow, once too heavy to play, now plays sixteen held notes on one thread.

## 3. Pre2

Rapid expansion on the testers' suggestions, towards the breadth needed to make music, and the command line, by which a language model can build and measure sounds.

## 4. Pre1

The first version shared with testers, around the arrival of the granular oscillator.
