# Function

## 1. What it is

A signal in, `x`, and a typed formula of it out. A modulation from the keyboard or a velocity is a straight line, and many of an instrument's numbers bend: a piano's inharmonicity is about 0.0001 in the bass and 0.01 at the top, a hundredfold, and its decays and hammers bend likewise. The function is how to bend them. A memory lets the formula hear its own last value, or keep the highest or lowest it has given. Code: `Function` in engine/src/modules/mapping.rs; the table in wavetables/src/curve.rs (`function`); the program in dsp/src/program.rs. Short name "fn".

## 2. Ports and settings

Inputs, two channels, taken straight (docs/engine/graph.md), adding, rest 0:

* x: what the formula is of.
* reset: forgets the memory when it rises through 0.5 (from at or below to above; not a gate, there is no hysteresis). Used only where the memory is on and reset is "reset input". Only the left channel is heard.

Output: out, two channels, sound. It declares the formula's lowest and highest over the range (section 3.1), so a modulation made from it knows its ends.

Settings:

* formula: the formula of `x` (and `m`), in the language of docs/files/wavetables.md (numbers, arithmetic, comparisons, `if`, the functions, `pi`, `tau`, `e`, `rand`), with two names of its own: `x`, the input, and `m`, the memory. A formula that cannot be read, or is not a number anywhere from -1 to 1, is refused in words: "there is no t in a function formula; it has x, m, and the numbers pi, tau, and e", "the formula is not a number anywhere from -1 to 1". Default `x`.
* range: -1 to 1, 0 to 1, or any. Default 0 to 1, since the first uses are a key or a velocity brought there by a modulation.
* memory: off, max, min, or formula. Default off.
* reset: each note, all notes released, or reset input. Offered only where there is a memory, but kept and settable whatever the memory, so a patch file loads in any order. Default each note.

Voicing follow by default.

To bring the note's key, -69 to 58, to 0 to 1, modulate x with a minimum of 0 and a maximum of 1: a modulation maps a modulator's declared ends onto its minimum and maximum (docs/engine/modulation.md).

The controller offers snippets beside the formula's box (controller/CalmSynth/snippets.json, the `function` list): `x`, `1 - x`, the velocity curves `x ^ 2` and `sqrt(x)`, a switch `if(x < 0.5, 0, 1)`, a piano's inharmonicity `0.0001 * 100 ^ x` and decay `10 * 0.1 ^ x` over the keyboard, `100 ^ x`, `sin(pi * x)`, `x * abs(x)`, `x ^ 3`, `tanh(2 * x) / tanh(2)`, `floor(x * 16) / 16`; with a memory, `max(x, m)`, `min(x, m)`, a falling peak `max(abs(x), m * 0.9995)`, a smoother `m + (x - m) * 0.01`, a counter `m + x`; over any range, a key as hertz `440 * 2 ^ (x / 12)`. A snippet does not set the memory or range setting.

## 3. How it works

### 3.1. The table

When the formula is typed, it is worked out in double precision into a table of 2049 places evenly from -1 to 1 (1024 places to a unit, as a curve has), whatever the range: the engine knows no formulas, and the range is applied by the module. A place where the formula is not a number, as `sqrt(x)` is below 0, is kept so, and plays as 0. A `rand` is drawn once for each place, from a fixed seed, so the same formula gives the same table every time.

Playing it is a read between two places:

```text
x = clamp(x, low, high)              low, high = -1, 1 (range -1 to 1 or any) or 0, 1 (range 0 to 1)
place = (x + 1) * 1024
i = min(floor(place), 2047);  t = place - i
out = T[i] + (T[i+1] - T[i]) * t     a place that is not finite read as 0
```

An x that stands still over a span is read once, and where the two sides are the same, the right is copied from the left.

The declared range is the lowest and highest of the table over the range's places, counting non-finite places as 0. For range any, it is the table's over -1 to 1, there being no other to declare.

A new function is `x` over 0 to 1, its table made by the module place by place as the formula `x` would make it, to the bit, so a patch saved and loaded plays the same.

### 3.2. The program

Two things a table cannot do: a range of any, where x is whatever comes in, and a formula that hears `m`. For these the formula is run as it is typed, on the audio thread, as a program (`Formula::program` in wavetables/src/formula.rs, `Program` in dsp/src/program.rs). The patch file and the edits hand the module the program beside its table (`SettingChange::Program`, by `patchfile::formula_change`).

A program is a flat list of operations, each giving one number a sample into a register of its own and reading earlier registers: no stack and no jumps, run an operation at a time over a span of up to 32 samples. `if` is a choice between two registers, both worked out. Constants are folded when the program is made, and a square is a multiplication. The operations that hear `m` are moved after those that do not; since a sample's `m` is not known until the sample before is done, those alone are run a sample at a time, each sample through all of them. A formula with no `m` pays nothing for it. Numbers are single precision, with libm's functions, so a formula gives the same samples on every machine. The registers are allocated when the module is built.

An x that stands still over a span, as a control's or a key's does, settles: a sample that leaves the memory as it found it is followed by the same sample, its inputs the same to the bit, so the rest of the span is filled with it. With no memory the first sample settles; with one, two samples are tried, and a memory still moving after them, a counter or a slow approach, runs the span as ever. The samples are the same bits as a sample at a time. A flow's controls into chains of functions, pitches in volts turned into hertz and filter coefficients, are most of what functions do in a flow, and this, with two to a power taken by exp2f (section 3.2, cost), took the RMPx flow from 491 to 259 percent of a block with sixteen voices held on one thread.

The program is run where it exists and the range is any or the memory is formula. Otherwise the table is read, and a function with neither is the table read, to the bit.

`rand` cannot be in a program: it would be drawn afresh every sample. A formula with `rand` has no program and plays from its table, so its range of any is -1 to 1, held, and a memory of formula hears nothing.

Cost, dsp's ignored `survey_program_cost`, 32-sample spans on one thread: a table read 3.0 ns a sample; `0.5 * x * x + 1` 4.0; `sin(tau * x) * 0.5 + 0.5` 6.0; `max(abs(x), m * 0.5)`, half of it run a sample at a time, 8.3; `0.0001 * 100 ^ x` 33.8, which is libm's power. Two to a power, a pitch in octaves, is taken by libm's exp2f, 2.3 ns against the power's 28 and within an ulp of it, so `440 * 2 ^ (x - 5)` costs about what a table does. So a function over any range costs about what its table does unless it raises another number to a power, and a memory about twice that.

### 3.3. The memory

The memory is after the formula: what is remembered is the formula's result.

```text
off:     out = f(x);            m is 0 at every sample
max:     kept = max(kept, f(x)); out = kept
min:     kept = min(kept, f(x)); out = kept
formula: out = f(x, m), m = the out of the sample before
```

Max and min run by the table or the program, as the range says; formula always runs the program. Before anything is given, max holds below every number and min above every number, so the first value is kept; a formula's `m` starts at 0. A result that is not a finite number is kept and given as 0, by the table and the program alike. Max and min are kept as modes beside the formula `max(x, m)` because they need no `m` to write and run by the table.

The memory is forgotten as reset says:

* each note: when a note begins on this voice. A voice let go gives nothing to hear a reset by, so "after the voice is released" is taken at the next note's beginning.
* all notes released: when a note begins with no key held before it, so a phrase played joined up shares one memory.
* reset input: at the sample the input rises through 0.5. The span is run in pieces between such samples.

## 4. Tests

* testing/tests/modulators.rs: `a_function_is_its_formula_of_x_held_to_its_range` (formulas within 1e-4, a straight line between places, ends held outside the range, 0 where not a number, a switch sharp to within a place); `a_function_declares_its_lowest_and_highest_over_its_range` (counting non-finite places as 0; a new one is `x` to the bit; a table of the wrong length refused); `a_function_over_any_range_is_its_formula_of_whatever_comes_in` (`x ^ 2` of 5 is 25, a key as hertz, `m` 0 with no memory, the reset input and setting there only with a memory); `a_function_remembers_and_forgets` (max and min by table and program, `m + x` reset each note and at all notes released, the reset input, and the same bits as the reference scheduler in any blocks); `a_function_on_a_steady_x_gives_what_it_gives_a_sample_at_a_time` (formulas that settle at once, after a sample, slowly, and never, with every memory, on an x stepping every hundred samples, the same bits in spans of 64, 7, and 1; filling after the first sample whatever the memory is caught); `a_function_with_a_memory_is_saved_and_loaded_as_it_was`.
* wavetables/src/curve.rs: the table is the formula from -1 to 1, not-a-number places kept, `rand` repeatable, the refusals in their words. wavetables/src/formula.rs, `a_program_is_the_formula`.
* dsp/src/program.rs: a span is the formula of each sample however spans are cut; what hears the memory is the same in any spans; highest and lowest kept and not-a-number as 0; a program out of order refused.
* testing/tests/snippets.rs: every function snippet is a number over 0 to 1, and those named for what they reach reach it.
