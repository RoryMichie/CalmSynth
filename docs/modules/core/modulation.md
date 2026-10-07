# Modulation

## 1. What it is

A modulation maps a modulator onto an input along a straight line. Where the modulator is at its lowest it gives out its minimum, and where the modulator is at its highest, its maximum. It is made whenever a modulator is connected to a parameter; a player never inserts one. Its short name is "mod". Code: `Modulation` in engine/src/modules.rs.

Why modulation works this way (natural units, adding and multiplying, resting at 0 or at the top) is in docs/engine/modulation.md. This file describes the module only.

## 2. Ports and settings

Inputs:

* signal: the modulator, stereo.
* minimum: a parameter, in the units of the input it modulates, what it gives out where the modulator is at its lowest. What is connected adds.
* maximum: the same, where the modulator is at its highest. What is connected adds.

The minimum and maximum may be modulated in their turn, through modulations of their own.

Output:

* modulation: stereo. Its declared range is from the smaller of the minimum and maximum to the larger, so a modulation made from a modulation takes those as its ends.

Settings:

* lowest, highest: plain numbers, where the modulator usually lies. Taken from the modulator's output when the modulation is made and kept; a saved patch keeps them. Any finite number is accepted. A macro whose range changes gives every modulation from it its new ends, with the minimum and maximum its line reaches there, so the line is what it was (docs/modules/modulators/macro.md, section 3.1); for any other modulator they stay as made.

Voicing: follow.

## 3. How it works

When made by `Document::modulate`, the modulation takes `(lowest, highest)` from the source output's `output_range` given where the source's inputs rest, and connects source to signal and modulation to the target. The connection into the target adds or multiplies as the target input usually does (`Input::usually`); the patch may change that per connection. A connection that would close a cycle is made delayed, as any connection is.

The gestures (engine/src/gestures.rs, `connect`) connect an output to an input straight where both are sound, or where the input takes its signal straight (a gate or trigger); otherwise they make a modulation whose minimum and maximum start at the input's declared depth (`Input::depth`, in the input's units, audible and modest; for an oscillator's pitch, -1 to 1 semitones).

Per sample:

    scale = 1 / (highest - lowest), or 0 if highest == lowest
    along = (signal - lowest) * scale
    out   = minimum + (maximum - minimum) * along

The line extends beyond the ends: a modulator past its highest gives out past the maximum. With lowest equal to highest the output is the minimum throughout.

Left and right are mapped separately. Where the two channels of the signal are bit for bit the same over the span, only the left is computed and copied to the right.

Deleting a modulation (gestures::remove_module) puts nothing back, and deletes with it any modulation of its minimum or maximum that is left moving nothing. A modulation is also deleted when the module at either end goes.

## 4. Tests

* testing/tests/document.rs: a modulation knows its modulator's ends and does what the input usually does; one that closes a cycle is delayed where it arrives; one to a missing port is refused and adds nothing.
* testing/tests/signals.rs: a modulation runs from its minimum to its maximum; one from nothing to nothing changes nothing; a modulation may itself be modulated.
* testing/tests/gestures.rs: a connection to a parameter makes a modulation at the input's depth; deleting a connection through a modulation deletes the modulation; a modulation's maximum is modulated as any parameter is and goes with it.
* testing/tests/silence.rs: a muted modulator takes its modulation with it.

## 5. Open

* **A source's range is taken when the modulation is made and not again.** A function's output declares its lowest and highest over its range setting; a modulation made from it keeps that pair, so a range changed afterwards (0 to 1 made -1 to 1 and back) leaves the modulation mapping the old pair, and a stretch meant to add 0.005 semitones added 0.47. The cure is to disconnect and modulate again; the fix is for an edit that changes a source's declared range to tell its modulations, as the macro's range change already does.
