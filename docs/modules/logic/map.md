# Map

## 1. What it is

A signal in, looked up in a table of entries, a value out: a table for steps, where the function (function.md) is a formula for curves. Each entry is an `in` and an `out`, both inputs, so a macro or a sequencer can move an entry while the patch plays. Code: `Map` in engine/src/modules/mapping.rs.

Uses:

* A pitch quantizer: a pitch in semitones in, entries at the notes of a scale, lookup nearest.
* Velocity layers and key splits: entries at velocities or keys, lookup step.
* A curve of a few points: lookup linear.
* A drum map: entries at drum keys, their outs a sampler's start points.

## 2. Ports and settings

* in: the signal looked up, two channels, taken straight (docs/engine/graph.md), adding, rest 0.
* entry N in, entry N out: for each entry, two mono inputs in the category "entry N", adding. A host's automation of a rest reaches -1 to 1; a new modulation runs 0 to 1; a nudge is 0.1.
* out: two channels, sound. It declares the lowest and highest of the entries' outs as they rest in the patch (`ModuleSpec::output_range`), so a modulation made from it takes those as its ends, and the patch message says them.
* entries: 1 to 1024, default 2. An entry added is one past the last, in and out each 1 more; one taken away is the last, forgotten. Entries are not split or removed by place.
* lookup: nearest, step, or linear. Default nearest.

A new map has two entries, 0 to 0 and 1 to 1. Voicing follow by default.

## 3. How it works

Each lookup is a scan of the entries, with no sorting, so entries need no order and may be typed in any order and moved freely:

```text
nearest: the entry whose in is nearest x; a tie goes to the first entry
step:    the entry with the greatest in at or below x
linear:  between that entry (b) and the one with the least in above x (a):
           out(b) + (out(a) - out(b)) * (x - in(b)) / (in(a) - in(b))
beyond:  below every entry, step and linear give the lowest entry's out;
         above every entry, linear gives the highest's
one entry alone is given for everything
```

Where no entry input moves within a span, the entries are gathered once for the span, and an `in` that stands still is looked up once (`module::steady`); where one moves, they are gathered every sample. Reading every entry's input at every sample, several times over in the scan, was most of what a map cost: 51 ns a sample a voice for 16 still entries, about 11 points of the piano patch's load, before this (docs/engine/performance.md). Where the two sides of `in` are the same, the right is copied from the left.

## 4. Tests

testing/tests/modulators.rs:

* `a_map_looks_its_input_up_by_nearest_step_or_line`: a major scale typed out of order as a quantizer, ends held; ties to the first entry typed; velocity layers by step, held below; three points by line, held beyond; one entry alone.
* `a_maps_entries_are_a_setting_that_adds_at_the_end`: inputs named by entry, one past the last added, taken from the end, no fewer than 1.
* `a_maps_range_is_its_entries_outs_as_they_rest_and_a_modulation_takes_it`: the declared range follows the rests, a modulation made from it takes it, and the patch message says it.

## 5. Open

* Splitting and removing entries by place, as the MSEG's points have (`split-point`, `remove-point`), is not built; with nearest lookup, where order does not matter, adding and taking from the end has been enough.
