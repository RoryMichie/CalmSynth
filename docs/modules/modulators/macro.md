# Macro

## 1. What it is

One of the host's 1024 macros, as a signal: the value the host has set it to, from 0 to 1, or from -1 to 1 with 0 in the middle of the host's travel, gliding to each new value so that turning it does not click. Connect it, by way of a modulation, to whatever it is to move. How the macros reach the host as parameters, their IDs, and how a macro is named in the host after the module that reads it, are in docs/plugin/clap.md. Code: `Macro` in engine/src/modules.rs.

Always global, and its voicing cannot be changed.

## 2. Ports and settings

* No inputs.
* Output: value, mono, sound, 0 to 1, or -1 to 1 where its range says.
* Setting: macro, which macro it reads, 1 to 1024, default 1. Two macro modules on the same number move together.
* Setting: range, "0 to 1" (the default) or "-1 to 1", which the function and the MSEG call the same.

Its value is set in the host, or in the controller, on the module's "value" line (docs/controller/tree.md, section 4), or by `--macro` on the command line, in the module's own range (docs/cli/commands.md). A patch file keeps where the host had it when saved, and opening the file puts it there again; offline, the command line plays a file's macros as it keeps them (docs/files/patchfile.md, section 1).

## 3. How it works

The host's values reach the engine as played events timed to a sample, as notes do; the module reads the macro's current value at each span (`Voices::macro_value`) and moves to it in a straight line over 5 ms, by the same `Rest` a resting value set while the patch plays uses (`REST_GLIDE_SECONDS` in engine/src/module.rs), so a macro and a rest turned alike move alike. A new value set while it is still moving starts a fresh line from where it is. Its first sample takes the value at once, so a patch does not glide up from 0 when it starts.

### 3.1. The range

The host's parameter runs from 0 to 1 whatever the range, so that the range is a setting and changes nothing the host must restart for. From -1 to 1 the module gives out

```text
heard = 2 v - 1        v the host's value, 0 to 1
```

and declares -1 to 1, so a modulation made from it maps the whole of the host's travel onto its minimum and maximum, as from an LFO. The host is told a default of 0.5 for such a macro, and shows its value as the module gives it out (docs/plugin/clap.md, section 4.2).

Changing the range keeps every modulation's line as a function of what the macro gives out. Each modulation from it takes the new ends, and the minimum and maximum its line reaches at them (`Document::follow_range`, for any module whose spec's `modulations_follow_range` says so):

```text
line(s)  = minimum + (maximum - minimum) * (s - lowest) / (highest - lowest)
minimum' = line(lowest'),  maximum' = line(highest')
```

So "adds 0 to 0.1875" becomes "adds -0.1875 to 0.1875": the middle of the new range gives what 0 gave, the top what the top gave, and the bottom goes on as far below. Turned back, the line is as it was.

A range changed puts the macro where the patch is as designed, the middle of -1 to 1 or 0 of 0 to 1, and tells the host. A patch loaded whose macros' ranges differ from those before moves those macros so too; a host's state loaded keeps the values it saved. An offline render (docs/cli/commands.md) plays a macro from -1 to 1 that it is not given at its middle.

## 4. Tests

testing/tests/signals.rs, `a_macro_from_minus_1_to_1_gives_out_twice_the_host_s_value_less_1`, and `a_macro_s_range_changed_keeps_what_each_modulation_from_it_gives_at_each_value`: at the host's 0.5, 0.75, and 1, what 0, 0.5, and 1 gave before, to 1e-6; the bottom 0.1875 below; and turned back, the modulation's ends exactly as they were.

testing/tests/signals.rs, `a_macro_glides_to_what_the_host_sets_it_to`: a value set at the first sample is taken at once; a new one is not jumped to, is halfway at 2.5 ms, and arrives exactly at 5 ms. plugin/src/params.rs holds the host's side.

## 5. Open

* Inserting a macro does not yet say whether its number is already in use elsewhere in the patch, nor keep a number chosen for it.
