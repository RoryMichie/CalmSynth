# Master

## 1. What it is

The patch's output: what arrives at its input is what the engine gives the host. Every document has exactly one, made with the document (`Document::new`), and it cannot be removed, inserted, or replaced. Code: `Output` in engine/src/modules.rs.

Its kind is "output", as a patch file has it; its name and short name are "master", so that typing m finds it in the tree, where many kinds begin "out".

## 2. Ports

* audio: one stereo sound input. Everything connected adds.

No outputs, no settings. Voicing is global and fixed. A per-voice module connected straight to it is summed over the voices, as for any global module (docs/engine/voices.md).

## 3. Patch files

Patch file format 5 renames an output named "output" to "master", with its connections, unless another module is already called "master" (patchfile/src/migrate.rs, `to_format_5`; docs/files/patchfile.md).

## 4. Tests

* testing/tests/document.rs: `the_output_and_the_summed_voices_are_what_they_are`, its voicing cannot be changed and it is not per voice.
* patchfile/tests/migrate.rs: `the_output_is_called_master_unless_another_module_is`.
