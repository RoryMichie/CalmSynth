# Control

## 1. What it is

One of a flow's ports: a pass-through, one side of which is outside the flow and the other within. Outside, the flow shows it by its label, under its category, said by its description (docs/engine/flows.md, section 6). A control in no flow is only a pass-through. Code: `Control` in engine/src/modules/flow.rs. Voicing: follows its inputs.

Its type says what it carries and which way it faces:

* **number:** a number in a range and a unit, set and modulated from outside, heard within. The output is the input held to the range, so a panel's knob stops at its ends however far a modulation pushes it; every modulation made from it maps its lowest and highest.
* **choice:** one of a list of options, set from outside. Within, the option's number, and for each option a level, 1 while it is chosen and 0 otherwise, so that each option's modules are multiplied by its level: a variant, an arrangement of modules chosen whole.
* **sound in:** sound from outside into the flow.
* **out:** sound, or any signal, from within out of the flow.
* **exposed:** a part of a module within the flow shown outside as it is, by the control's label: an input, with its own unit and range, nudges and connections; a setting, a wavetable oscillator's table or an oscillator's shape; or with no part named, the whole module, an MSEG's points and all, with the module's own gestures. It has no ports and passes nothing; what is set on its line is set on the module.
* **section:** a category of the flow, the one its own category setting names, with a description said on the category and a condition that hides everything in it. It has no ports.
* **wavetable:** a choice of whole wavetables its maker gave it, with custom last, for a wavetable oscillator within the flow that it names: choosing one puts that table into the oscillator, whole, so its frames can be swept; custom leaves the oscillator's own table, which the player loads or draws. A table chosen rebuilds the oscillator, so it can click on a held note, and it is a setting, not modulated. Choosing a table after custom replaces the player's own.

## 2. Ports and settings

By type:

* number: input value, mono, in the control's unit, resting at its lowest, the host's lane over its range, a new modulation a tenth of the range either way; output value, mono, sound, its range the control's.
* choice: input choice, mono, the option's number from 1, resting at 1, nudged by 1, the host's lane over 1 to the count, a new modulation over all of them; set while playing, it is heard at once (`Input::steps`), not in a line through the options between. Outputs choice, the option's number, then option 1 to option n, each 0 to 1, all mono and sound.
* sound in and out: input audio, stereo; output audio, stereo.
* exposed, wavetable, and section: no ports.

Settings, in this order, which is the order a patch file sets them in:

* type: number, choice, sound in, out, exposed, wavetable, section.
* label: text, what the control is called outside; the module's own name where empty.
* category: text; categories within categories separated by commas, "Oscillators, Oscillator 2".
* description: text, with formulas in braces (docs/engine/flows.md, section 6).
* shown by and shown on: text; the label of a choice control of the same flow, and its options separated by commas. The control, or a section's whole category, is shown only while that choice rests on one of them; hidden, it keeps its value, its connections, and its host parameter, and is only left out of the tree. Empty, or naming no choice, it is always shown.
* For a number: unit, of none, Hz, seconds, milliseconds, semitones, dB, cycles, octaves, times; lowest, default 0; highest, default 1, in the unit. A lowest above the highest is taken as the range between them.
* For a choice: options, text, separated by commas, at most 16; empty ones are passed over; none is one option, "option 1". Default "off, on".
* For an exposed control: exposes, text, the name of a module within the flow (or a flow within it); part, text, the name of one of its inputs or settings, or empty for the whole module. One that names no module within the flow shows nothing.
* For a wavetable control: exposes, the wavetable oscillator it chooses for; tables, 1 to 16, how many it holds, a new one a sine; table 1 to table n, each a wavetable with its name, loaded from a file (`load_table_into`) and saved in the patch and the flow file as any table is; chosen, the tables' names and then custom.

* For a number, a choice, or a wavetable control, how Randomize rolls it (docs/engine/flows.md, section 7): randomized, a switch, on for a new number or choice and off for a new wavetable control; pinned, the player's, which keeps it through every Randomize. Where randomized, for a number: distribution, uniform or normal; random lowest and random highest, the control's own until set; and for a normal, mean (0.5) and sigma (0.25), shares of the random range in its space. For a choice or a wavetable control: weights, one an option separated by commas, 1 where left out and a wavetable control's custom 0.

Changing the type or the count of options changes the ports; one with something connected to a port it would lose is refused, as any setting is.

## 3. How it works

A number: `out = clamp(value, lowest, highest)`, a value that is not a number passed as it is, so that it is found and told of.

A choice, each sample, with `count` options and a fade of `F` samples (5 ms, `CHOICE_FADE_SECONDS`, 240 at 48 kHz):

    chosen = clamp(round(value), 1, count)            not a number chooses 1
    for each option k:
        level[k] += clamp((1 if k = target else 0) - level[k], -1/F, 1/F)
    choice = chosen

where `target` is the option chosen at the last sample before the chunk began: the levels turn only where a chunk of 32 samples begins, so a choice is heard to change up to 32 samples (0.7 ms at 48 kHz) after it is made, and its number at once. So whether an option is silent is known for the whole of a chunk before it is run, and what only a silent option hears stands still (docs/engine/planning.md, section 9). A voice takes the choice at once at its first sample, the chosen at 1 and the rest at 0, so a note never fades in from another option; at a later note in the same voice, or any note of a choice for all voices, the levels are set at once to the target. A change while fading moves every level towards its new target from where it is, so the levels stay between 0 and 1 and a single change keeps them summing to 1. Linear and not equal-power, because two options of a flow are often much the same sound, where equal power would bump by 3 dB; over 5 ms the dip of two different ones is not heard.

## 4. Measured

testing/tests/flows.rs: held to its range at 12 and at -1; a choice from 1 to 3 fades three in a straight line to 1e-5 over 240 samples while one falls, the two summing to 1, option two 0 throughout, the choice 3 from the sample it is set; the same bits in blocks of 7, 100, 33, 1, and the rest, with an LFO through its choice.

## 5. Open

* An option's modules stand still only where the choice plays for all voices (docs/engine/planning.md, section 9); a choice per voice, modulated by a voice's own modulator, runs every option.
