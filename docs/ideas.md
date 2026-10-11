# Ideas

Designs not built that have no module or area of their own yet. An idea that extends an existing module is in that module's file, under Open; one that extends an area (the engine, the plugin, the controller, the command line, the files) is in that area's Open section.

## 1. Modules not yet made

A survey of what the catalogue lacks, in a suggested order. None is built.

### 1.1. A widener that survives mono

The sides a quarter of a cycle apart at every frequency, by the frequency shifter's Hilbert pair:

    R = cos(theta) x + sin(theta) H(x)

The mono sum's size, |1 + e^(-i pi/2)| = sqrt(2), is the same at every frequency, where a Haas delay's sum combs, |1 + e^(-i w tau)|. Haas as a choice beside it.

### 1.2. Placing a sound for headphones

Brown and Duda's structural model: Woodworth's interaural time difference, (a / c)(theta + sin theta), a the head's radius and c the speed of sound; a one-pole, one-zero head shadow each side; a few echoes for the pinna; azimuth and elevation in degrees.

### 1.3. Early reflections from a shoebox room

Allen and Berkley's image sources: the room's size and where the sound and the listener are, in metres; each image a tap of delay distance / c and gain reflectivity^bounces / distance, feeding the reverb's network. Each tap could take its own interaural time (section 1.2), so the room is heard with its shape.

### 1.4. Filters

* OB-Xd's 2-pole filter, low pass, notch, and high pass on one morph; and its 4-pole with a slope from 6 to 24 dB an octave continuously, as Surge has them.
* Surge's tri-pole.
* A spectral filter whose gain is a formula over frequency or harmonic, by the spectral compressor's transform and the wavetables' formula language (docs/files/wavetables.md, section 3), which would also give freeze, blur, and shift.

### 1.5. Smaller effects and utilities

* A correlation output, for mono safety.
* An ensemble.
* A transient shaper.
* Tape saturation and wow (ChowTape is GPL, so it could be ported).
* A tape stop.
* A reverser.
* A slew limiter.

### 1.6. A crackle

Vinyl crackle and similar sparse noise: impulses at random times and sizes, filtered. No module makes it; fitting a recording with vinyl noise in it needs one (docs/cli/analysis.md, section 10.2).

## 2. Flows

A flow is a patch with a player's interface on its front, played as one module: a way to make an emulation of a whole synth (a Minimoog laid out as its panel is), or a workflow of one's own (a growl with one knob), whose inside is modules and whose outside is controls named, ranged, and described by its author. Nothing of it is built.

### 2.1. What the engine does with one

A flow is expanded before planning: its modules join the patch's graph as if placed by hand, its controls become pass-throughs, and the tree hides the inside. Planning, cycles, voicing, and the pruning of outputs nothing hears (docs/engine/planning.md, section 8) are as for any patch, so a flow costs what its modules cost. Each module inside keeps its own voicing, so a flow is per voice and after the voice sum at once without a module of two halves. A flow inside a flow is expanded the same way; a flow that contains itself is refused.

A kit is not a flow: the instrument kit is one compiled loop that measures itself to even its keys, which composition cannot do. A flow may contain a kit.

### 2.2. Controls

A control is a module kind placed inside the flow. Inside, it is a signal, as a macro is; outside, it is an input of the flow, so an LFO into "filter movement" is an ordinary modulation. A control has:

* a name, an order, and a category. A category may have subcategories, written with commas, "Oscillators,Oscillator 2", and the tree nests them;
* a description, said by Alt+Space, which is a template (section 2.3);
* a type: number, switch, choice, wavetable choice (a list of tables with "Custom..." last, which opens the wavetable editor), variant (section 2.4), morph (section 2.5), or an exposed part of a module inside (section 2.6);
* for a number, its range and unit, which may be the panel's (a Minimoog's 0 to 10) rather than natural.

A control reaches what it moves through modulations, each with its own curve, so one control moves many things at different rates:

    linear:       out = lo + (hi - lo) * x
    exponential:  out = lo * (hi / lo) ^ x                  (frequencies, times)
    S-curve:      out = lo + (hi - lo) * x*x*(3 - 2x)
    late:         out = lo + (hi - lo) * max(0, (x - k) / (1 - k))

all made of the function module, or drawn as an MSEG's points.

A flow's controls take host slots, named "<flow> <control>". Rests inside a flow take none, as they are the flow's design and not the player's.

### 2.3. Descriptions as templates

A control's number may be in the panel's units, so its description says what it is in natural ones: a template whose braces hold a formula in the formula language (docs/files/wavetables.md, section 2.1), over the flow's controls and the inputs inside, evaluated when said. "Cutoff, from 0 to 10. {cutoff} is {hz(filter.cutoff)}: each step of 1 is an octave." This is the one place a number a player meets may be in other than natural units, and the natural value is always a keypress away.

### 2.4. Variants

A choice between whole arrangements of modules: a filter type that is a bank of filters assembled and voiced by the author. Every variant's modules are made and keep their state; only the chosen one is connected, and pruning skips the others at no cost. Choosing is an edit that builds a new plan, with a crossfade of a few milliseconds so a choice made while a note sounds does not click. A variant cannot be modulated smoothly; a morph is the smooth kind.

### 2.5. Morphs

A knob between snapshots: the author keeps several whole states of the flow's inside, each at a place on the knob, and the knob moves between them. Each parameter goes between its two neighbouring snapshots in its own space, so equal turns are heard as equal steps:

    find i with p[i] <= t <= p[i+1];  u = (t - p[i]) / (p[i+1] - p[i])
    hertz, seconds, multipliers:  v = exp(lerp(log a, log b, u))
    dB, semitones:                v = lerp(a, b, u)
    settings and choices:         b once u >= 0.5

### 2.6. Exposing a part of a module

Some of a module's parameters are not one number but a list of grouped ones: an MSEG's points, a wavetable's remap points, a map's entries, a supertap's taps. A control may expose such a list from a module inside, whole, with the module's own gestures for adding and editing its items, limited by the author to a count or to some of each item's fields. Each exposed field of each item takes a slot while it exists, as a rest in use does.

### 2.7. Files, copies, and stepping inside

A patch holds a copy of each flow it uses, with the flow's name and version, so a patch is the same however the flow's file changes. "Update flow", in the palette, replaces the copy from the file and says what changed; a small change to a dynamic flow can change a sound a great deal, so it is never done unasked.

A player may open a flow, which appears in the tree as an instance beside the one that holds it, named for it, its inside a patch like any other. Editing it edits the copy, and the flow is then marked as changed from its source. A flow inside it opens as another instance beside those, to any depth.

### 2.8. Order of building

1. The control module, number controls, and expansion before planning.
2. Switches, choices, wavetable choices, subcategories, and description templates.
3. Variants, with the crossfade.
4. Morphs.
5. Exposed lists.
6. A Minimoog flow as the first real one.

The Serum import is not a flow: it makes as near a CalmSynth patch as it can.
