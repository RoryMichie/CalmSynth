# The CalmSynth controller protocol

What passes between a CalmSynth plugin and its controller, the Lightspeed program that is its interface. Version 1, begun 29 September 2026. The Rust side is this crate; the controller's C# side mirrors it; the fixtures directory holds a sample of every message, which the tests of both sides read, so that neither can drift from the other unseen.

## 1. Who listens

The controller listens; each plugin instance connects. The controller listens only while its task is open. A plugin tries to connect once a second from when the host first initializes it, not while the host is only scanning it, and goes back to trying whenever the connection ends; so opening the controller brings every running instance in within a second, and closing it costs nothing.

## 2. Where

A Unix domain socket at `%LOCALAPPDATA%\CalmSynth\controller.sock`. Windows has had these since Windows 10 1803: .NET reaches them through `UnixDomainSocketEndPoint`, and Rust, whose standard library has them only on Unix, through the `uds_windows` crate. The controller removes a socket file left behind before listening.

## 3. Framing

Every message is a frame: four bytes giving the length of what follows, an unsigned 32-bit little-endian number, and then that many bytes of UTF-8 JSON, one object. A frame longer than 16 MiB ends the connection. Either side may send at any time; nothing waits on anything but the replies described below.

## 4. Messages from a plugin

Each is an object whose `type` says which.

* **`hello`**, first and once: `protocol`, this version, 1; `synth`, "CalmSynth"; `version`, the plugin's; `instance`, a string naming this instance for as long as it lives; and `name`, what the host calls it, such as its track, or null where the host does not say. A controller that finds a different `protocol` says so and closes the connection.
* **`patch`**, after the hello and after every change to the patch, whoever made it: `revision`, a count of changes from 0, and `patch`, the whole of it, as below. Patches are a few kilobytes, so the whole is sent rather than what changed.
* **`reply`**, one to every request: `id`, the request's; `revision`, the patch's after it, the same as before where nothing changed; and `error`, null where the request was done, or why it was refused, in words to be spoken.

A patch is `voices`, how many notes it can sound at once; `modules`; and `connections`.

* A module is `id`, a number that names it for the life of the patch and is never reused; `name`, its kind, such as "wavetable oscillator"; `voicing`, "per_voice", "global", or "follow"; `inputs`; and `outputs`.
* An input is `name`; `stereo`, whether it has two channels; `rest`, what it hears with nothing connected, in its own units; and `usually`, "adds" or "multiplies", what a new connection to it does.
* An output is `name`, `stereo`, and `lowest` and `highest`, where its signal usually lies.
* A connection is `id`, a number that names it for the life of the patch; `from` and `to`, each a `module` and a `port`, the output's number among its module's outputs and the input's among its inputs, from 0; `delayed`, whether it carries a sample of latency; and `combines`, "adds" or "multiplies".

## 5. Messages from a controller

* **`request`**: `id`, a number the controller chooses and the reply carries back, and `command`, an object whose `kind` says which:
  * `connect`: `from` and `to`, each a module and a port. One that would close a cycle is made delayed.
  * `disconnect`: `connection`.
  * `modulate`: `from` and `to`, and `minimum` and `maximum`: a new modulation module between them, heard as `minimum` where the output is at its lowest and `maximum` where it is at its highest.
  * `remove`: `module`, with every connection to or from it.
  * `set_combines`: `connection`, and `combines`.
  * `set_delayed`: `connection`, and `delayed`. Taking the delay off one that closes a cycle is refused.
  * `set_voices`: `voices`, from 1 to 64. Every note sounding is cut off.

## 6. What version 1 leaves for later

Adding modules and changing their settings, which want a catalogue of the kinds a plugin knows and their settings; loading wavetables and presets by path; the plugin's window in the host bringing its tab to the front; and meters. Each will be a new message or command, and a new fixture.
