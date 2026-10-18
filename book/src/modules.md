# 12. Modules

This part of the book lists every kind of module, with all of its inputs, outputs and settings. Each one is described as Alt+Space describes it in the controller. The reference is generated from the engine, so it matches the release it was built from.

Some modules can be inserted under several names. Each name is a different starting point. For example, saw and square are both the VA oscillator, with a different shape chosen. These modules are described once, under the module's own name.

Each input rests at a value, in its own units. Connections to the input add to that value or multiply it. Each output gives out a signal, usually within the range shown.

Any module with a rate or a time, in hertz, seconds or milliseconds, has a tempo sync setting. When it is on, the module follows the host's tempo. Its numbers are read as if the tempo were 120 BPM. For example, at 120 BPM, one cycle of a 2 Hz LFO lasts a quarter note. At 60 BPM, it slows down to half that speed.
