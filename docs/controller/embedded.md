# The controller built into another program

A program that hosts instances of CalmSynth itself can show their patch trees in its own window, with every command the controller has (Rory, 9 December 2026, for Music Editor, kb/repos/musiceditor, which has an instance on every track). It does so by referencing the controller's assembly, not by a controller of its own: `EmbeddedController` (controller/CalmSynth/EmbeddedController.cs) is the one public class it uses.

## 1. What is shared, and what is not

The program's build references controller/CalmSynth/Lightspeed.CalmSynth.csproj privately, so its package carries a copy of the controller's assembly and, as the controller's build carries them, the plugin (clap\CalmSynth.clap) and the command line (calmsynth.exe). `EmbeddedController.PluginPath` is that plugin, and is the one the program should load: the trees and the instances they show are then one build, and speak one protocol, whatever CalmSynth is installed beside it. A program built against an older CalmSynth keeps working, with that CalmSynth, until it is built again.

The copy is loaded in the program's own load context, apart from the controller proper's. Nothing is shared between them at run time:

* It listens on a socket of its own, which the program names. Its instances are told of it, and each told what to call itself, by the environment (docs/plugin/clap.md, section 8): `EmbeddedController.Expect(name)` just before each instance is made. No instance of the program's reaches the controller proper, so none is listed there or reached by the command line's `--live`, and none of a host's, such as REAPER's, reaches the program.
* Its settings are a document of the program's, under a key the program gives: the shell keeps one object for each key, and the controller proper's is of its own assembly's type. So the folders and choices set in the controller are set again here. The shell drops a program's own settings document when it reloads the program, and not this one, whose key it does not know: the built-in controller drops it itself when the program's instance closes, and drops and reads again one it finds left by an assembly since replaced. Without that, a new version of the program fails to start, on a cast from the old assembly's type to its own.
* It serves no clients.

## 1.1. What a program asks of an instance

Beside showing trees, a program can ask two things of an instance it has made, each false until the instance has connected and its patch has arrived, to be asked again then (Rory, 10 December 2026, for the instruments Music Editor makes a track as):

* `MakeMono(name)` sets the note's polyphony to mono with glide (`set_setting`), and is true with nothing sent where it is that already.
* `ChooseSample(name, findRoot)` opens the file dialog of the first sampler's sample, as Enter on it does, previewing the file under its cursor (docs/controller/dialogs.md, section 7). With `findRoot`, a file that does not say its root key in a `smpl` chunk has it looked for (`Samples.FindRoot`): in its name, the last note written as a word of its own, "Piano C3", "Rhodes_F#2_soft", middle C being C 4, a lone letter being no key; and otherwise in its sound (`Samples.Pitch`), which is Yin over a fifth of a second taken a tenth of a second past the loudest tenth, both channels added, from 30 to 2000 Hz, a pitch being the first period whose normalised difference dips under 0.15. A drum or a noise has none, and the root stays where it was. It is asked for and not done for every sample chosen: a kick's 50 Hz would put a key-tracked sampler's root at G 1.

A program that makes a new instance under a name an older one had, as Music Editor does when a track is given another instrument, has both connected for a moment: the new one arrives before the old is heard to go. Everything asked by name is asked of the newest, and showing its tree takes away the older one's. `Connection(name)` is which connection that is, a number no other has had, so the program can tell the new instance from the old: Music Editor shows a tree again when the number changes, and asks of a new instrument only once it does (Rory, 11 December 2026: the Instrument tree was sometimes missing until the track was left and come back to, the old instance's tree having been shown and then gone with it; and a first drum track waited a second and a half for its file dialog, which was how long the program waited to be sure).

## 1.2. Instances that have one patch between them

`Mirror(name, others)` has every request that changes the instance's patch, from its tree or a flow's, sent to the instances named as well, each under a number of its own from 2^52 up, whose reply is dropped (Rory, 11 December 2026, for Music Editor's tracks that are the same instrument: "all the controller's messages can just be spoofed" to the other instance, where giving it the first one's whole saved state after every change would start its sounding notes afresh each time). What is not sent on is what changes no patch or is the instance's own: reading and saving files, rendering, previews, keys played, the folders, the init patch, the instance's name, its velocity add, and the safety (`CalmSynthProgram.Instance.Mirrored`). A list of none ends it.

A request names its modules and connections by number, so it means the same in two instances only where their patches were loaded from the same saved state, which numbers a patch's modules in the order of the file. That is the program's to see to: Music Editor gives every instance of a group the one state when the group is made, the instance it came from too, and again whenever it finds their patches no longer the same. Randomize is sent on: it draws from the seed in the request.

## 2. Where the trees are

The controller proper makes a tree for an instance as it arrives. Built in (`Instance`'s `embedded`), an instance arrives with none, and the program says where each goes: `Show(name, container, treeName)` makes the instance's tree in a container, the window or a dialog, taking it from wherever it was, and after it the trees of the flows opened from it; `Hide(name)` takes them away and leaves the instance connected. A tree keeps the line its cursor was on through both (`PatchView.MoveTree`, `_leftOn`). The name given to `Show` is the tree's name whatever its patch is called (`PatchView.TreeName`), where the controller proper names a tree for its patch: Music Editor's are "Instrument" and "Effect". A flow opened from a tree opens beside it, in the same container.

A tree's commands are the tree's own (`PatchTree.Commands`), so they answer only while a tree is where the player is, ahead of any of the program's on the same keys.

A widget made in a window while a dialog is open is made in the dialog's layer and goes with it, so a program moving a tree back to its window does so once the dialog has closed.

## 3. Tests

The controller's own suite covers the controller proper, which this leaves as it was. Music Editor's `CalmSynthsTreeIsATabAway` goes the whole way: CalmDAW with no device, the plugin, the socket, and the tree read in the window, in a dialog, and in the window again.
