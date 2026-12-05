# The .ccm file

A code module as a file of its own, `.ccm`: patchfile/src/ccm.rs, which reads and writes it, and editing/src/lib.rs, which loads one into a module (`load_code`) and saves one (`save_code`). It is the module's code as it is typed, with what the module is said above it in lines beginning `#!`. The code takes any line beginning `#` for a comment, so a whole .ccm file is code too, and may be pasted into a module's code as it is.

A folder of them is a library: a file of functions alone is lent to any code that names it in a `#! use` line (section 3).

## 1. The format

Text, a line at a time:

```
#! calmsynth code 1
#! oversampling 2 times
#! input f: hz, given in semitones
#! state ph: phase
#! input width: rest 0.25
#! output y
#! use polyblep
dt = f / sr
ph = ph + dt
y = if(ph < width, 1, -1) + blep(ph, dt) - blep(frac(ph - width + 1), dt)
```

* `#! calmsynth code 1`: that it is a .ccm file, and of which version of the format, now 1. A newer version is refused, saying so.
* `#! input`, `#! state`, or `#! output`, a name, and, after a colon, what the variable is, separated by commas:
  * its type and its unit, alone: `phase`, `hz`, `delay line`, `metres per second`;
  * any of its settings by the name the module shows it by and a value, in the words of its option where it is a choice: `time 0.05`, `given in semitones`, `interpolation cubic`, `elements phase`;
  * for an input, `rest` and where it rests, in its units;
  * for an input with no unit or a gain, `takes sound on` or `off`. Where no line in the file says, the first such input takes sound and the others do not;
  * `values` and an array's values, last, taking the rest of the line, commas and all.

  The variables are in the order of their lines.
* `#!`, one of the module's own settings, and its value: `oversampling`, `channels`, `seed`, `reset`, `window`, `overlap`, `sections`, and `bands per octave`.
* `#! spectrum` alone: what follows is the spectrum's code.
* `#! use`, and one or more names separated by commas: the code's own (section 3), kept with the code or the spectrum it is in.
* Anything else beginning `#!` is refused, by its line.

What a file does not say is as a new code module has it. A file is written saying only what is not, a variable's settings only those its type uses, and its rests only those that are not 0.

## 2. Loading and saving

Loaded into a code module, a file is a new code module put in its place (`Command::LoadCode`): its connections and rests follow the variables by their names, wherever the file puts them, a rest the file says over the one the patch had. A connection to or from a name the file does not have is let go, and said. Code that does not compile is loaded, and kept saying why, as code a change to the variables breaks is. Saved (`Command::SaveCode`), nothing in the patch changes.

The command line's `code save <module> <file>` and `code load <module> <file>`; the controller's are on a code module (docs/controller).

## 3. The library

`#! use name` lends the code the functions of the file `name.ccm` in the library, through folders as `filters/ladder`, alike whatever its case; and of the files that file uses in turn. A file used holds functions alone, which read their values and their own names and nothing of the module's; what is wrong in one is said by its name and its line there (calmsynth_wavetables::code::compile_using).

A used file is looked for in two places, the first that has it taken: beside the .ccm file the code is loaded from, where it comes from one, and then in the library folder; the folders above them are not looked in (Rory, 4 November 2026). Code typed into the module has only the library folder. The files a used file uses are looked for in the same two places. The library folder is the controller's, chosen with Choose library folder, which it tells the plugin (`SetFolders`'s `code`), and the command line's `CALMSYNTH_CODE_FOLDER`. Code is sent with the files it uses as they are there (`SettingChange::Code`'s `library`). The module keeps a copy of each it uses, and of each those use, in a hidden setting, `library`, saved with the patch, so that it plays where the files are not; a file not in the folder is read from the copy. A copy is replaced only when the code is sent again; one no longer used is let go.
