# The patch file

A patch as a file, `.calmsynth`: the crate calmsynth-patchfile, patchfile/src/lib.rs and patchfile/src/migrate.rs. The same JSON is what the host keeps in its project (inside the plugin's state, docs/plugin/clap.md, section 11), what the controller opens and saves, and what the command line works on. A patch file is passed on whole: wavetables and, where chosen, samples are inside it.

## 1. The format

JSON, pretty-printed, in the words the controller speaks. `SavedPatch`:

* `calmsynth`: the format's number, `FORMAT`, now 8 (section 4).
* `name`: what the player called the instance, or null.
* `author` and `author_tag`: who made the patch in full, "Rory A. Michie (CalmComputers)", and the short tag their patch files end with, "CC"; each left out where the patch has none, so they needed no new format, and an older CalmSynth passes over them. `save` credits no one; the plugin and the command line, which keep the author beside the instance's name, add it (`SavedPatch::with_about`). A patch file loaded brings its author.
* `description`: what the patch is, its lines parted by newlines, written by the player or an import's report; left out where the patch has none, so it needed no new format. It travels with the author (`About`): saved with the patch, and brought by a patch file loaded, or cleared by one without. `About::kept_description` tidies it as it is set: newlines alone, no spaces at a line's end, no blank lines before or after.
* Before format 7, how the notes became voices was the patch's own: `voices`, 1 to 64; `mono`, "glide" or "retrigger", left out for poly; `glide`, `{by: "time" | "rate", time, rate, halfway, always}`, `halfway` from 0 to 1 left out at 0.5, a straight line, and `always` left out when off (docs/engine/voices.md, sections 3.3 and 3.4), so a patch saved before either loads as it played; `held`, the most notes held, left out for all; `release_hold`, seconds, left out at 0; `old_notes`, "ring out" or "fade out", left out where the patch follows its polyphony (a mono patch fades, a poly patch rings); `spares`, 1 to 32, left out at 8; `fade_time`, seconds, left out at 0.003; `poly_glide`, `{mode: "retarget" | "nearest" | "from last", window}`, the window kept but not used from the last note, left out when off. They are read from such a file and never written: format 7 keeps them on the note module, as its settings in the category "polyphony" (docs/ideas.md, section 2.6), where the migration moves them.
* `modules`: each `SavedModule`:
  * `kind`, as the engine names it, "VA oscillator", "wavetable oscillator";
  * `name`;
  * `voicing`, "per_voice", "global", or "follow";
  * `settings` by name: a number, a whole number, the words of the option chosen (so a list of options can grow without a saved patch changing its meaning), true or false, a key as a number, a formula's text, words (a control's label, category, or description) as a string, a table as `{name, table}` (its name and its index in `tables`), a sample as `{name, sample}` (the index in `samples` left out where the module has no sample yet);
  * `rests` by input name, in the input's own units: every parameter's, an input for sound's only where it does not rest at silence, and a minimixer's only where it is moved (docs/engine/minimixer.md);
  * `muted`, `soloed`, and `bypassed`, written only where true;
  * `pinned`, whether it is pinned whole against Randomize, written only where true; and `pins`, each input or setting by name the player has pinned (true) or unpinned (false) unlike its default (docs/engine/randomize.md, section 2), written only where there are any, a pin on a part the module no longer has let go as it loads. Being left out where there are none, they needed no new format;
  * `tempo_sync`, whether it follows the host's tempo (docs/engine/tempo.md), written only where true, so a patch from before it reads as it did; a module whose kind has no time refuses it.
  * `flow`, the name of the flow that holds it (docs/engine/flows.md), left out for a module of the patch itself, so a patch with no flows needed no new format. Each module is put into its flow once every module is made, so a flow may come after what it holds.
* `macros`, left out where there are none: each macro a module reads, as `{number, value}`, its number from 1 and its value from 0 to 1 as the host has it (so a macro from -1 to 1 gives out 2 value - 1). `save` writes none, as the document does not hold them: the plugin's save to a file adds where the host has them, the command line keeps a file's own, and the importer writes the preset's (`SavedPatch::with_macros`). A file opened in the plugin moves the host's macros to its values, and the host is told; a file without them, saved before they were kept, leaves the host's where they are. The host's own state keeps its macros apart (docs/plugin/clap.md, section 11), and its patch has none. Being left out where there are none, they needed no new format.
* `connections`: each by the names of the modules and ports at its ends, `from: [module, output]`, `to: [module, input]`; `side`, "left" or "right", left out for both; `delayed`; `combines`, "adds" or "multiplies".
* `tables`: each wavetable once, however many modules play it (shared by pointer), exactly as kept: `Wavetable::to_saved` (the spectrum of every frame), compressed with zlib at its fastest level (flate2), in base64. A table saved before compression begins with the bytes "cswt", which zlib never does, and still loads.
* `samples`, left out where there are none: each `SavedSample` has `name`, `absolute` (the file's path), `relative` (its path within the controller's sample folder), `hash` (of its audio, 16 hex digits), and `audio` where any module that plays it embeds it: `{rate, channels, data}`, each channel's 32-bit floats in turn, little-endian, zlib, base64. A sample is saved once for all the modules that play it, known by its hash where it has one.

Every module is what its kind, settings, and rests say, and nothing more; that is why a modulation's lowest and highest are settings of their own. Loading a module makes it as its kind is first made (`blank`, through engine/src/kinds.rs) and puts the settings and rests on it.

A flow file, `.calmflow` by custom, is a patch file: the flow, everything within it, and the note, the voice sum, and the output, with the connections among them (docs/engine/flows.md, section 4).

## 2. Saving

`save(document, name)` walks the document: each module's settings and rests as above, each connection, then the tables and samples gathered on the way. `to_text` writes it pretty. serde_json reads numbers back exactly only with its `float_roundtrip` feature, which the round-trip test found. An f32 setting is written as its shortest decimal, 1.6 and not 1.600000023841858.

Compression: at zlib's fastest, on the plugin's old starting table (64 frames of every harmonic), 3.2 ms and 71.7 percent of the table, against 66 ms and 71.1 percent at its best; the host saves often, so the fast level is used. What a table takes, base64 included, against its kept size, by patchfile/tests/compression.rs's ignored `sizes`: tables from Surge's files 5 to 46 percent (FMT Pulse 5, Vocal O 7, Glissy 15, Saw ATC 31, Sine HQ 46); a dense table about 89 percent, as dense spectra give deflate little to find. Gathering each byte of the floats together before deflating (Blosc's shuffle) was tried and gained nothing overall: a few points on some tables, ten lost on Sine HQ.

## 3. Loading

`load(saved)` (or `load_with` for tests' own kinds, `load_finding` with a way to find samples):

1. A patch from a newer format is refused, "this patch is from a newer CalmSynth, format 9; this one reads format 8". One from an older format is migrated first (section 4), so the loader reads one format.
2. Tables are decoded; samples are decoded where embedded, or found at their absolute path as WAV files (`sample_at_path`). A sample not found leaves its module silent, knowing where it was, for the controller to supply (docs/controller/tree.md, section 9).
3. The polyphony is set.
4. Each module in turn. Two modules of one name, or two outputs, are refused. The output is the document's own, renamed to the saved name. For any other module, settings are set in the order its kind lists them, not the file's alphabetical order, as that order makes sense of them (an instrument kit's "preset" first, which starts it afresh, then what the file changed). A setting the module does not offer yet, or a choice naming an option not yet offered, is put off to a second pass after the others: an FM kit's "operator 1 feedback from" naming operator 3 comes before "operators" alphabetically. Only in the second pass is one not offered an error; it goes in the order the module now lists them, choices last, as a choice may name what the others make (a flow's wavetable control's "chosen" names its tables). Then voicing, mute, solo, and every rest.
5. Connections in their saved order, each one's delay set at once, so every cycle is delayed where it was when saved; then its combining.

Every refusal says what and where in words, "VA1: there is no input called pitch2", "a connection names lfo3, which is not in the patch".

### 3.1. Older reads kept in the loader

Older than the format numbers, these stay as reads in the loader rather than steps:

* kinds renamed: "oscillator" is the VA oscillator, "follower" the level follower;
* settings renamed: an oscillator's "runs free" switch and an envelope's "begins again" are "retrigger"; the instrument kit's "instrument" is "preset", and "modes" and "aspect" are "soundboard modes" and "soundboard aspect"; the wavetable oscillator's "warp" and "spectral warp" choices are "warp mode" and "spectral warp mode";
* ports renamed (`RENAMED_PORTS`): a sample and hold's "random" output is "audio"; a sampler's "start offset" is "start point" (the offset added to the start point); the instrument kit's soundboard inputs carry its name, "soundboard frequency", "soundboard decay", "soundboard top decay", "soundboard strike point", "soundboard pickup point", "soundboard level", "soundboard strings level". A rest or connection under the old name is found;
* settings that became inputs (`SETTINGS_NOW_INPUTS`): an envelope's attack, decay, sustain, and release; a sampler's start point, end point, loop start, loop end, and crossfade. The saved value becomes the rest;
* inputs gone (`GONE_INPUTS`): a string's "brightness"; a multiband compressor's shared ratio, upward ratio, attack, and release, whose saved rest is given to every band ("band 2 ratio") and whose connections are lost;
* an oscillator with key tracking 0 saved before it had a frequency input plays the frequency its pitch was, 440 * 2^(pitch / 12).

## 4. Formats and migration

A patch's format number goes up whenever what a saved name or number means changes, and migrate.rs gets a step from the format before. Patches are migrated as a database is: each step takes the file as the format before wrote it to what the next reads, on the JSON before anything is made of it, and `migrated` runs every step since the patch's own. A host's project and a file opened in the controller are brought over when loaded; the file itself changes only when next saved, or by `calmsynth migrate`.

* **1 to 2.** A gain's and the summed voices' "gain" is their "amplitude", the rest and the connections to it. A ladder filter's and a distortion's drive is in dB, 20 log10 of the multiplier it was (a distortion that does not say had been made with 2; nothing or less becomes as far down as dB go). What multiplied a drive still multiplies it, exactly; what added to one now adds dB and is left, as no dB say the same. An envelope's halfways are shares, 10^(dB / 20), a halfway above 0 dB having been 0 and the straight line's -6.0206 exactly 0.5; an envelope that does not say its decay or release shape was exponential.
* **2 to 3.** A name the synthesizer made loses the space before its number and takes its kind's short name now: "VA 1" and "osc 1" become "VA1", "wavetable 2" "WT2", "K35 1" "korg1", "free wavetable 2" "free WT2". `STEMS` freezes the short names each kind has had, so the step does not change when a short name next does; a kind not listed was and is named by its whole name. Where the new name is another module's (the player's, or one renamed before it), the module takes the first number free, after every module that could take its own has. A name a player gave, including one with a space and a number that is not its kind's short name, is left. Connections follow.
* **3 to 4.** An instrument kit's "sympathetic level" is in dB beside its strings, 0 where the bank under the pedal is as loud as they are; it was the dB of the bank's modes, of which -44.5 was that loud. So 44.5 dB is added; a kit that does not say its level had the preset's of the time, -50, and is given -50 + 44.5.
* **4 to 5.** The output is called "master" (typing m finds it, where too many kinds begin "out"). An output named "output" becomes "master", with its connections, unless another module is called "master", when it is left. Its kind is still "output".
* **5 to 6.** The wavetable oscillator's detune laws are named for what they do: "Vital's" is "by the detune curve", "Serum's super" "super", "Serum's exp" "towards the middle", "Serum's inv" "towards the edges", and "Serum's random" "scattered"; and its blend laws, "Vital's" "even" and "Serum's" "rising". Whose each is lives in the settings' descriptions.
* **6 to 7.** How the notes become voices moves from the patch onto its note module (docs/ideas.md, section 2.6), the first module of kind "note", as its settings: "polyphony" ("mono with glide", "mono retriggering", "1 voice", or "N voices"), "notes held" ("all" or a number), "smart glide" ("off", "retargeting", "nearest", "from the last note"), "chord window", "release hold", and "fade time" in milliseconds, the seconds they were times 1000, "glide by", "glide time", "glide rate", "glide halfway", "glide always", "old notes" ("as the polyphony suits", "ring out", "fade out"), and "spares". A patch with no note is given one, named "note" or the first "noteN" free, where it said anything but what a new note has; one that said nothing is left with none.
* **7 to 8.** Every patch has MIDI notes (engine/src/modules/core/midi_notes.rs): one is given to a patch that has none, named "MIDI notes" or the first "MIDI notesN" free, connected to nothing.

What the host keeps by name beside a patch, the plugin's slots (docs/plugin/clap.md, section 4.7), is brought over by `input_now` (a format 1 gain's "gain" is "amplitude") and `module_now` (the format 3 renames and the master). A host's lane on a drive is not rescaled: a slot's place in its range is the host's, and the drive's range changed from a multiplier to dB. A host's lane on a renamed instrument kit input is not carried over.

### 4.1. `calmsynth migrate`

`calmsynth migrate <file or folder>...` brings each file named, and every .calmsynth file directly in each folder named (not in folders inside it), to this format by loading and saving it. The file as it was is kept beside it with ".before" after its name; one whose ".before" is there already is refused and left; one in this format already is left. It writes the patch as loading and saving it gives, not the old file with the step's changes alone, crediting the author the file did (cli/src/app.rs, `a_migrated_patch_keeps_its_author`).

## 5. Tests

* patchfile/tests/migrate.rs: how the notes became voices moves onto the note, every part of it, the note keeping its own bend range, and saved again it is there alone and loads the same; a patch with no note is given one only where it said anything; a detune or blend law named for Vital or Serum takes the name of what it does; a gain's gain is its amplitude and no other module's; a drive is the dB its multiplier was, a multiplying connection kept; an envelope's halfways are shares and its stages exponential unless they say; a format 1 patch loads and saves in this format, nothing done twice; format 2 names lose their space and the player's are left; a taken name gives way to the first number free; a format 1 file through every step, its slot found by `input_now` and then `module_now`; the output called master unless another module is.
* patchfile/tests/renamed.rs: "runs free" and "begins again" read as retrigger; a follower as a level follower; an oscillator saved before it had a frequency plays its old pitch; a string's brightness passed over.
* patchfile/tests/compression.rs: a table saved before compression still loads, a damaged one is refused; the ignored `sizes` survey.
* testing/tests/saving.rs: a property test saves and loads every random patch the other tests make, giving the same file again and the same sound to the bit; with the combining or the delay left out of loading, it fails. A multiband compressor saved with shared times and ratios gives them to every band.
* testing/tests/fm.rs: a kit whose feedback names a later operator saved and loaded to the same file and bits. testing/tests/kit.rs: the instrument kit saved with its old names loads as it was (`a_kit_saved_with_the_names_it_had_loads_as_it_was`).
* plugin/src/editing.rs: the author saved with the patch and taken from a patch loaded; the description likewise, tidied as it is set, a patch loaded without one clearing it (`the_description_is_saved_with_the_patch_and_a_patch_loaded_brings_its_own_or_none`); a patch saved keeps the macros it reads where the host had them, a patch opened puts them back and tells the host, and one without them leaves the host's alone (`a_patch_file_keeps_where_the_host_had_its_macros_and_puts_them_back`).
* cli/src/session.rs: a patch file keeps its macros through edits and a batch abandoned, and only those it reads.

## 6. Open

* A readable text format for patches, as preset format, test fixture, and editing surface, beyond the JSON; not built.
* The older reads (section 3.1) could be steps of their own, were format 1 split at the days they changed; they were not moved.
