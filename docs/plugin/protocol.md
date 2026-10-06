# The controller protocol

protocol/PROTOCOL.md is the specification of what passes between a plugin instance and the controller, and between the controller and its clients. This file is an overview; where the two differ, PROTOCOL.md and the code are right.

## 1. Shape

* The controller listens on a Unix domain socket, `%LOCALAPPDATA%\CalmSynth\controller.sock`, while its task is open. Each plugin instance connects to it and tries again once a second while it cannot (docs/plugin/clap.md, section 8). Windows has had Unix domain sockets since Windows 10 1803: .NET reaches them through `UnixDomainSocketEndPoint`, Rust through the uds_windows crate.
* Framing: four bytes of length, unsigned 32-bit little-endian, then that much UTF-8 JSON, one object. A frame over 256 MiB (`MOST_FRAME`) ends the connection; a sample's audio goes in one frame.
* The plugin sends `hello` once (with the protocol version and the catalogue of kinds), the whole `patch` after every change, `info` once a second, `reading` for each probe reading, `rests` when the host has moved rests, and a `reply` to each request.
* The controller sends `request`s, each with an `id` its reply carries back and a `command`: the gestures of the tree, table edits, loading and saving, rendering, playing keys, folders, and so on.
* The plugin owns the patch; the controller is a view of it. A project loads and plays with no controller running.
* Clients, such as the command line's `--live`, reach instances through the controller on a second socket, `client.sock`, beside the first (PROTOCOL.md, section 6). The controller relays a client's request under a number of its own from 2^48 up, far from its trees' own, holds the reply until the patch after it has come, and says nothing of it to the player.

## 2. Version

The version is `calmsynth_protocol::PROTOCOL`, 25. A controller that finds a different version in a hello says so and closes the connection; a client of another version is refused. Every change to a message's shape is a new version and a new fixture. PROTOCOL.md's opening paragraph lists what each version added.

## 3. The two sides

* Rust: the crate calmsynth-protocol, protocol/src/lib.rs, with its tests in protocol/src/tests.rs.
* C#: controller/CalmSynth/Protocol.cs, which mirrors it.
* protocol/fixtures holds a sample of every message, one JSON file each. The Rust tests write them when run with `CALMSYNTH_RECORD=1` and otherwise check against them; the controller's tests read the same files and write each back, so neither side can drift from the other unseen.

## 4. Open

* PROTOCOL.md, section 7, leaves for later: presets loaded and saved through the protocol, the plugin's window in the host bringing its tree to the front, and meters.
* PROTOCOL.md's description of `hello` still says the version is 24; the code is 25.
