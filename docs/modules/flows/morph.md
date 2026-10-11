# Morph

## 1. What it is

One position that moves many things, each along a path of its own: each target holds a value for each of several snapshots, spaced evenly along the position from the first at 0 to the last at 1, and the morph gives out each target's value at the position, straight into whatever the target is connected to, in that input's units. Modulate the position to sweep the whole set at once: a growl's one knob moving a filter, a drive, and a warp, each as its maker drew it. Code: `Morph` in engine/src/modules/flow.rs. Voicing: follows its inputs.

## 2. Ports and settings

* Input: position, mono, 0 to 1, resting at 0, a new modulation over the whole of it.
* Outputs: target 1 to target n, mono, sound, each its lowest and highest snapshot, and each in the units of what it goes to (`Output::in_units`).
* Setting: snapshots, 2 to 8, default 2.
* Setting: targets, 1 to 16, default 1. Fewer is refused while something is connected to a target that would go.
* Each target is a category, "target 3", holding: target 3 snapshot 1 to snapshot n, numbers in its unit; target 3 space, straight or exponential; target 3 unit, of the control's units (control.md, section 2), which is only for saying the numbers.

## 3. Connecting a target

A target connected to a parameter is joined straight, adding, never by way of a modulation. The first connection from a target takes up the input as it stands: every snapshot is set to the input's rest, the unit to the input's, and the space to exponential for hertz, seconds, milliseconds, and times, straight otherwise; and the input then rests at 0, so the sum is what it was and nothing is heard to change until a snapshot is (`take_up` in engine/src/gestures.rs). A second connection from the same target takes nothing up, so one target can move two inputs alike.

## 4. How it works

With n snapshots and the position p, for each target:

    along = clamp(p, 0, 1) * (n - 1)
    i = min(floor(along), n - 2);  u = along - i
    a = at[i];  b = at[i + 1]
    exponential, a > 0 and b > 0:  value = a * (b / a) ^ u
    otherwise:                     value = a + (b - a) * u

Exponential is interpolation of the logarithms, exp(lerp(ln a, ln b, u)), so equal turns of the position are equal ratios: from 100 Hz to 1600 Hz, a quarter of the way is 200 Hz and halfway 400 Hz, where a straight line would spend most of the turn in the top octave. Between values not both above 0 it goes straight. Only the targets something hears are worked out.

## 5. Measured

testing/tests/flows.rs: three snapshots, at positions 0, 0.25, 0.5, 0.75, 1, and 1.5, a straight target 0, 5, 10, 7, 4, 4 and an exponential one 100, 400, 1600, 800, 400, 400; connected to a cutoff, every snapshot 800 Hz, exponential, the cutoff resting at 0, and the patch the same to the bit; the same bits in any blocks.

## 6. Open

* Snapshots are evenly spaced; places of the player's own would need a place setting for each.
* A snapshot is typed number by number. "Take snapshot", setting every target of one snapshot from where its input would be without the morph, would let a player tune the patch by ear and keep it.
