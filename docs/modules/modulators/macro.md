# Macro

## 1. What it is

One of the host's 1024 macros, as a signal: the value the host has set it to, from 0 to 1, gliding to each new value so that turning it does not click. Connect it, by way of a modulation, to whatever it is to move. How the macros reach the host as parameters, their IDs, and how a macro is named in the host after the module that reads it, are in docs/plugin/clap.md. Code: `Macro` in engine/src/modules.rs.

Always global, and its voicing cannot be changed.

## 2. Ports and settings

* No inputs.
* Output: value, mono, sound, 0 to 1.
* Setting: macro, which macro it reads, 1 to 1024, default 1. Two macro modules on the same number move together.

## 3. How it works

The host's values reach the engine as played events timed to a sample, as notes do; the module reads the macro's current value at each span (`Voices::macro_value`) and glides to it by a one-pole:

```text
rate = 1 - exp(-1 / (0.005 * sample_rate))
each sample: value = value + (target - value) * rate
```

so it comes 1 - 1/e of the way to a new value in 5 ms. Its first sample takes the value at once, so a patch does not glide up from 0 when it starts. The same 5 ms is the glide of a resting value set while the patch plays (`REST_GLIDE_SECONDS` in engine/src/module.rs).

## 4. Tests

testing/tests/signals.rs, `a_macro_glides_to_what_the_host_sets_it_to`: a value set at the first sample is taken at once; a new one is not jumped to, is 1 - 1/e of the way there within 0.01 at 5 ms, and is reached. plugin/src/params.rs holds the host's side.

## 5. Open

* Inserting a macro does not yet say whether its number is already in use elsewhere in the patch, nor keep a number chosen for it.
