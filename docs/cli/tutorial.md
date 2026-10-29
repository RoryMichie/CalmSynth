# Guided tutorials

A factory tutorial (CalmSynth-Factory's tutorials/, the book's tutorials) played along with in the controller: its lines read one at a time, and the player's patch checked against the tutorial's at each step, what is left to do said a line to each thing. The command line does the reading and the checking, so the controller asks it, as it asks it for a fit; the controller's side is docs/controller/dialogs.md, section 12.

Code: cli/src/tutorial.rs.

## 1. Lines and steps

`tutorial steps <tutorial.md>`, with `--json` for the controller, says the tutorial's lines in order: each heading, each paragraph, each item of a list. Markdown's marks are taken out. A line followed by a `calmsynth` block is the text of a step, numbered from 1 in the order of the blocks; a heading with no paragraph under it is one so. A block straight after another's has a line made for it, "Step 2." The rest are lines between steps, which Ctrl+Enter only moves past.

The JSON: `{"title": ..., "steps": n, "lines": [{"text": ..., "heading": bool, "step": n, "starts": bool}]}`, the step left out of a line that is no step's, and `starts` but where the step's first command is `new` or `load`: the step starts afresh or from a shipped patch, which `tutorial begin` puts in place (section 2).

## 2. The tutorial's patches

The tutorial's commands are replayed, a command at a time, on a patch as `new` makes it, as the factory's tools/tutorial.py replays them: `new` starts afresh, and may name no file; `load` starts from a shipped patch, its path from the factory's folder; `save`, and every command that changes nothing, is passed over. Every other file a command names is found from the factory's folder, wherever the command line runs. After each command, what it changed is kept, by the module's number in the tutorial's patch: a module made, renamed, or taken away, a rest, a setting, a connection, a table. So for each step there is the patch as it begins and as it ends, and for each thing in them the last command that changed it.

A step begins where the step before ended, or, where it starts afresh or loads a shipped patch before any edit, there: a family's variation begins at its parent. `tutorial begin <tutorial.md> <step>` puts the patch as the step begins in place of the session's, and `tutorial end <tutorial.md> <step>` the patch as it ends, which is skipping it. Each loads it, as `load` does: the instance keeps its name.

## 3. Checking

`tutorial check <tutorial.md> <step>`, on a file or a live instance, with `--json` for the controller: the player's patch against the tutorial's as the step ends. Every hint is a line whole in itself, its value last with nothing after it, in the units the controller shows ("Set filter's cutoff, in Hz, to 250"), so that a number can be selected and copied out; where nothing is left, "Step 3 is done." The JSON: `{"step": n, "done": bool, "hints": [...], "renames": [{"from": ..., "to": ...}]}`.

### 3.1. Which module is which

The player names their modules as they please, and makes them in their own order, so the tutorial's modules are found in their patch by what they are, not by number:

1. The core modules by their kinds.
2. A module of the same name and kind.
3. Then, over and over until nothing more is found: a modulation by its ends, what feeds it and the input it goes into, once both are found; and a module by its kind, where one alone of the tutorial's and one of the player's are not yet found, or where one of the player's has more of the module's links than any other, a link being a plain connection or a modulation from what feeds it to its input, to modules already found.

A module found under another name has a hint to rename it, and is in `renames`, so that the controller can name it for the player. A modulation the tutorial left with the name it was made with, "mod2", is not renamed.

### 3.2. What is said

For a module of the tutorial's not yet found, how to make it, from the command that made it: "Insert a diode ladder 24 dB before voice sum's audio, and name it filter", "Replace WT1 with a saw", "Modulate filter's cutoff from filter env's level, and name it env mod"; a module of the player's of the same name and another kind is to be replaced. Then what the tutorial set on it after making it, and a modulation's depths always, in the units of the input it goes into, or of the modulation whose depth it modulates. What the command that made it connected, or took away, as an insert into a connection takes it, is the making's to say.

For a module found: its name, mute, bypass, solo, and voicing; every setting and rest in use as the tutorial's patch has them; and its table, by what each frame measures, its hint the tutorial's table commands. Then the tutorial's connections the player's patch lacks, or has reaching another side, combining otherwise, or delayed otherwise; and the player's connections and modules the tutorial's patch lacks, to be taken away.

Numbers are the same within a hundred-thousandth of the larger, for rounding: no more, as a ratio or a synced time a little off is heard, and the player can type the number. Formulas are the same but for spaces.

The hints are in the order the tutorial changed what they are about, by the last command to change it; making a module goes by the command that made it. What the tutorial never changed, the player's own changes and extras, comes last. So the first hint is the next thing to do, and a step done its own way is checked by what it makes.

## 4. Testing

`tutorial test <tutorial.md>...`: for every step of each, the hints for the patch as the step begins, and whether the patch as it ends checks as done. Exits 1 where a step's own patch does not, or where a step changes the patch and the check sees nothing to do, or where a tutorial cannot be replayed. Over the factory's 165 tutorials, 1,206 steps, all check (29 October 2026).

The unit tests (cli/src/tutorial.rs): the lines and steps read from markdown; numbers the same but for rounding; a player's envelopes, made the other way round under the names they were made with, found by what they modulate; what is not there yet said in the tutorial's order, a split connection left to the insert; and a step's own patch done, a rest a little off and an extra module said, last.
