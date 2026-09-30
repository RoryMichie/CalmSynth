# The CalmSynth controller protocol

What passes between a CalmSynth plugin and its controller, the Lightspeed program that is its interface. Version 11, 30 September 2026; version 10, the same day, had no clients, no macros in `info`, and no `play`; version 9, the same day, had no descriptions of inputs, outputs, and settings; version 8, the same day, had no `reading`; version 7, the same day, had no smart glide, version 6 no release hold, version 5 no notes held, and version 4, the day before, no `info`; version 3, the same day, had no mono or glide, version 2 no categories or descriptions, and version 1 no names, settings, catalogue, or gestures. The Rust side is this crate; the controller's C# side mirrors it; the fixtures directory holds a sample of every message, which the tests of both sides read, so that neither can drift from the other unseen.

## 1. Who listens

The controller listens; each plugin instance connects. The controller listens only while its task is open. A plugin tries to connect once a second from when the host first initializes it, not while the host is only scanning it, and goes back to trying whenever the connection ends; so opening the controller brings every running instance in within a second, and closing it costs nothing.

## 2. Where

A Unix domain socket at `%LOCALAPPDATA%\CalmSynth\controller.sock`. Windows has had these since Windows 10 1803: .NET reaches them through `UnixDomainSocketEndPoint`, and Rust, whose standard library has them only on Unix, through the `uds_windows` crate. The controller removes a socket file left behind before listening.

## 3. Framing

Every message is a frame: four bytes giving the length of what follows, an unsigned 32-bit little-endian number, and then that many bytes of UTF-8 JSON, one object. A frame longer than 16 MiB ends the connection. Either side may send at any time; nothing waits on anything but the replies described below.

## 4. Messages from a plugin

Each is an object whose `type` says which.

* **`hello`**, first and once: `protocol`, this version, 11; `synth`, "CalmSynth"; `version`, the plugin's; `instance`, a string naming this instance for as long as it lives; `name`, what the host calls it, such as its track, or null where the host does not say; and `catalogue`, the kinds of module that can be inserted, each a `key` a request names it by, a `title` to speak, a `category` the player's list puts it under, such as "oscillators", or a path of branches within one with a slash between each, such as "filters/ladder", and a `description` of what it is, for a player who asks; the kinds of a category come together, and the categories in the order the list has them. A controller that finds a different `protocol` says so and closes the connection.
* **`patch`**, after the hello and after every change to the patch, whoever made it: `revision`, a count of changes from 0, and `patch`, the whole of it, as below. Patches are a few kilobytes, so the whole is sent rather than what changed.
* **`info`**, once a second, how the instance is running: `host`, the host's name and version as it gives them, empty where it gives none; `sample_rate`; `largest_block`, the most samples the host said it would ask for at once; `latency`, in samples; `thread_pool`, whether the host has one, and `tasks`, how many the voices are split among; `voices`, how many notes the patch can sound, and `sounding`, how many are; `memory`, bytes the patch's state and scratch take as its modules declare; and since the last `info`, `blocks`, how many were made, and `load` and `worst_load`, the time they took as a share of the time they sounded for, the mean and the worst block's, 1 being all of it; and `macros`, every macro not at 0, each a `number` from 1 and a `value` from 0 to 1.
* **`reading`**, as soon as the plugin has one, what a module told the player, such as a probe's reading: `module`, the module it is from; `voice`, the patch's number for the voice it is about, from 0, or null where the module is global; `time`, the sample of the stream it was made at, counted from when the engine began; `reads`, what it measured, in the words of the module's setting: "value", "mean", "range", "peak", "RMS", "note", or "frequency"; and `left` and `right`, what each channel measured, one number, or for a range the lowest and highest, a null being a number that is infinite or not a number. A peak and an RMS are sizes, not decibels, and a note is semitones from the A at 440 Hz: saying them is the controller's. Readings made while no controller listens are dropped, not kept for the next.
* **`reply`**, one to every request: `id`, the request's; `revision`, the patch's after it, the same as before where nothing changed; `error`, null where the request was done, or why it was refused, in words to be spoken; and `made`, the module an insert made, or null.

A patch is `name`, what the player called the instance, which is saved with the patch, or null until they have; `voices`, how many notes it can sound at once, 1 where it is mono; `mono`, null where the patch is poly, or "glide", legato, a key pressed while another is held gliding to it and retriggering nothing, or "retrigger", each key played afresh; `glide`, how a mono patch with glide glides, `by` "time" or "rate", with `time` in seconds and `rate` in semitones a second, both kept whichever is used; `held`, the most notes of a poly patch held at once, a note beyond them releasing the one held longest, or null for all; `release_hold`, seconds a key's release is held back before the patch hears it, 0 for none; `poly_glide`, smart poly glide, `mode` "off", "retarget", or "nearest", and `window`, the seconds a chord stays open to notes after its first, a poly patch's notes taking the voices of the chord before and gliding them by the patch's `glide`; `modules`; and `connections`.

* A module is `id`, a number that names it for the life of the patch and is never reused; `name`, what the player calls it, such as "osc 1"; `kind`, such as "wavetable oscillator"; `description`, what its kind is, for a player who asks; `core`, whether it is one of the modules every patch has exactly one of, the output, the voice sum, and the note, which are never deleted or inserted; `modulation`, whether it is a modulation, made and deleted with the connections through it; `voicing`, "per_voice", "global", or "follow", and `voicing_fixed`, whether that is its nature; `inputs`; `outputs`; and `settings`.
* An input is `name`; `stereo`, whether it has two channels; `audio`, whether it is for sound, or a parameter; `rest`, what it hears with nothing connected, in its own units; `unit`, those units as spoken after a number, such as "semitones", or empty where it is a plain number; `nudge`, how far the controller moves the rest in one small step, or 0 where it does not; `used`, whether the module listens to it as it is set now, an oscillator's pitch not being used with no key tracking and its frequency only then, one not used keeping its rest and connections and not being shown; `usually`, "adds" or "multiplies", what a new connection to it does; and `description`, what it is, for a player who asks, empty where it is not yet written.
* An output is `name`, `stereo`, `audio`, `lowest` and `highest`, where its signal usually lies, and `description`.
* A setting is `name`, `description`, and `value`, an object whose `kind` says which: `number`, with `value` and `unit`, empty where there is none; `whole`, with `value`, `least`, and `most`; `choice`, with `chosen`, from 0, and `options`; `switch`, with `on`; or `table`, a wavetable, with the `name` it was given.
* A connection is `id`, a number that names it for the life of the patch; `from` and `to`, each a `module` and a `port`, the output's number among its module's outputs and the input's among its inputs, from 0; `delayed`, whether it carries a sample of latency; and `combines`, "adds" or "multiplies".

## 5. Messages from a controller

* **`request`**: `id`, a number the controller chooses and the reply carries back, and `command`, an object whose `kind` says which. Most are the gestures of CalmSynth's docs/decided.md. A probe's settings are `reads`, a choice; `when`, "once", "every interval", or "at trigger"; `windup` and `interval`, numbers in seconds; and `voices`, "latest note" or "every voice".
  * `connect`: `from` and `to`, each a module and a port. From sound to sound it is a plain connection; anything else is made by way of a new modulation, starting at the depth the input declares and adding or multiplying as the input usually has it. One that would close a cycle is made delayed.
  * `modulate`: `from` and `to`, and `minimum` and `maximum`: a new modulation between them, with its depth given.
  * `remove_connection`: `connection`. One to or from a modulation deletes the modulation. One of sound that leaves its source feeding nothing joins the source to wherever the module it fed sent its sound.
  * `remove_module`: `module`. Whatever fed its sound is joined to wherever its sound went. A core module is refused.
  * `insert`: `place` and `module_kind`, a key from the catalogue. `place` is an object whose `kind` says where: `between`, a `connection`, which the new module is threaded into; `before`, a `module` and `port`, an input: one for sound has its every connection go to the new module instead, and the new module to it, or where the new module has no input for sound keeps its connections and gains the new module's, while a parameter keeps its connections and is modulated by the new module, made as for `free` though not named so, and joined as `connect` joins; `beside`, a `module`, whose every connection out the new module gets too; or `free`, connected to nothing and named with "free" before its kind. The reply's `made` is the new module.
  * `replace`: `module` and `module_kind`, a key from the catalogue: a new module of that kind in its place, with every connection kept where the new one has a port of the same name, and failing a name, sound kept to sound; the rests of inputs of the same name; and the voicing. A modulation left doing nothing is deleted. The name is kept where the player gave it, and made for the new kind where it was made for the old. A core module is refused. The reply's `made` is the new module.
  * `rename`: `module` and `name`, which must have something in it and be no other module's.
  * `rename_instance`: `name`, which must have something in it: what the instance is called, saved with its patch.
  * `set_rest`: `module`, `port`, an input, and `value`, in the input's units. Nothing is built anew and no new plan is made: the input moves to the value in a straight line over 5 ms from the audio thread's next block, and a note sounding goes on sounding.
  * `set_setting`: `module`, `setting`, its name, and `value`, an object whose `kind` says which: `number` with `value`, `whole` with `value`, `choice` with `chosen`, or `switch` with `on`. The module is built anew.
  * `load_wavetable`: `module` and `path`, a WAV or .wt file as Serum or Surge writes it, read into the module's table, which is named after the file.
  * `save_patch`: `path`, where the patch is written, wavetables and all, as calmsynth-patchfile has it; nothing in the patch changes.
  * `load_patch`: `path`, a patch file whose patch replaces this one; the instance keeps its name.
  * `set_combines`: `connection`, and `combines`.
  * `set_delayed`: `connection`, and `delayed`. Taking the delay off one that closes a cycle is refused.
  * `set_voicing`: `module`, and `voicing`. Refused where it is fixed.
  * `set_voices`: `voices`, from 1 to 64, and the patch poly. Every note sounding is cut off.
  * `set_mono`: `mono`, "glide" or "retrigger", and the patch one voice. Going from poly to mono or back cuts every note off; from one mono to the other does not.
  * `set_glide`: `glide`, as a patch has it; a time or rate below nothing is refused.
  * `set_held`: `held`, the most notes held at once, or null for all; none is refused.
  * `set_release_hold`: `seconds`; below nothing is refused.
  * `set_poly_glide`: `poly_glide`, as a patch has it; a window below nothing is refused.
  * `play`: `notes`, each a `seconds`, a `key` as MIDI numbers it, and a `velocity` from 0 to 1, or null for the key's release: played on the instance as the host's notes are, each so many seconds after the audio thread takes the request up, which it does at its next block. Nothing in the patch changes. More than 8192 waiting at once is refused. A host that is not running the plugin plays them when it next does.
  * `stop_notes`: forgets what `play` has yet to play, and releases every key it holds down.

## 6. Clients

A client, such as the command line (cli in the repository), reaches the instances through the controller, which listens for clients at `%LOCALAPPDATA%\CalmSynth\client.sock` while its task is open, beside its socket for plugins, with the same framing. The controller says nothing of what a client does: the tree shows a client's edits as it shows any patch that arrives.

* **`client_hello`**, from the client, first: `protocol`, this version. The controller answers **`instances`**: `instances`, every instance that has sent its patch, each an `instance`, the name its hello gave it; a `name`, what the controller calls it; its latest `patch` message; and its latest `info`, or null before it has sent one. A client of another protocol is answered with **`refused`**, an `error` in words.
* **`request`**, from the client: `instance`, which, by its hello's name; `id`, the client's; and `command`, any a controller sends. The controller sends it on under a number of its own, far above any its trees use, and when the reply has come and the patch after it, answers **`reply`**: `instance`; `reply`, the plugin's, carrying the client's `id`; and `patch`, the patch message after it. A request for an instance not connected, or one that goes before it replies, is answered with `refused`.

## 7. What version 2 leaves for later

Loading and saving presets; the plugin's window in the host bringing its tab to the front; and meters. Each will be a new message or command, and a new fixture.
