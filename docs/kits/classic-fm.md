# The classic FM kit

A kit is a module that holds a whole way of making sound a player already understands, done in one loop in Rust, with the player's handles on it as ports. This is the first. Rory's idea, 1 October 2026: an FM module with a chosen number of operators, a chunk of a DX7, where the player sets the ratios and depths and wires feedback themselves, and the module does the phase modulation, so nobody need remember the 32 algorithms. The name is Rory's. Not built yet; everything below but the idea is Claude's design, 1 October 2026, for Rory to accept or cut.

## 1. Why one module and not a patch

The DX7's chip ran its operators in a fixed order, top down, in one loop, and only the feedback path read a delayed value. A patch of oscillators and gains that wires operators together puts every feedback loop on a cycle, and a module on a cycle costs 60 to 70 ns a sample a voice against about 1 ns off one (tests.md). As one module, nothing is on a cycle: operator N runs first, its output scaled by its level goes into operator N-1's phase, and so on down, and feedback is a one-sample delay inside the loop, free. About 3 ns an operator a sample: an eight-operator stack is near 0.1 percent of a core a voice, and sixteen voices of it about 2 percent.

## 2. The operators

The number of operators is a setting from 1 up, as the splitter's bands are, with the same rule: it cannot fall while a connection uses a port that would go. One operator with feedback is already a useful oscillator. Rory asked for eight or more, as the splitter has bands.

Rory's design, 1 October 2026, and Claude's merged, Rory agreeing the merger the same day: each operator is three knobs, a ratio, an index, and a feedback whose source is itself or another operator, with a fixed-frequency mode in which the ratio knob becomes a frequency in hertz; and each operator has a phase input and an output of its own, so that anything the knobs do not reach is a connection. Rory had first thought anything more complex than one chain would be several kits; the ports make that a choice rather than a need.

For each operator, five ports:

* **Ratio**, a multiplier of the module's pitch, in times, used in ratio mode; or **frequency**, in hertz, used in fixed mode. One is used at a time and the tree shows only that one, as the oscillator's pitch and frequency already are.
* **Index**, the amplitude of the operator's output, one number as the DX7's output level is one number for every operator. Rory, 1 October 2026: not "level", which collides with the gain module's and would be taken for decibels, and which typeahead already shares with left and others; "index" is what the phase modulation literature calls it. Where the operator feeds another it is the modulation index; where it feeds the output it is the gain. It rests at 0, and an envelope adds to it, as the gain rule in decided.md says. A plain number, the peak phase deviation in radians, as the literature's index is, so that an index of 1 gives about two significant sidebands either side; a carrier's index of 1 is full scale. Rory confirmed radians, 1 October 2026, recalling the mathematics in radians, and asked that the description give the conversion to cycles: cycles are radians divided by 2 pi, so 6.28 is one whole cycle of deviation.
* **Feedback**, an amount in cycles, of the signal the feedback source gives.
* **A phase input**, in cycles, which anything may be connected to.
* **An output**, post-level, which may be connected anywhere.

And for each operator, settings:

* **Fixed**, a switch: ratio mode or fixed frequency.
* **Destination**: an operator below it, or the output; the one below to begin with, so a new kit is a stack. Built as "feeds" and renamed by Rory, 1 October 2026: "feeds" sat too near "feedback" to be told from it, and "destination" is clearer. Every non-feedback path on the DX7 runs from a higher-numbered operator to a lower, so this covers every algorithm's modulation paths but the few where one operator modulates two, algorithms 19 and 20 among them; for those, a second operator with the same ratio and level costs 3 ns and is what a player would reason about anyway, or the operator's output is connected onward by a port (section 3).
* **Feedback source**: itself, or another operator, whose last two samples are averaged and fed in, as the DX7 did, which keeps feedback civil when high. This is what makes the two odd algorithms plain: algorithm 4 is a chain 6, 5, 4 with operator 6 fed back from operator 4, and algorithm 6 is 6, 5 with operator 6 fed back from 5. On the DX7 every algorithm has exactly one feedback path; here every operator may have one.
* **Shape**: sine, and the TX81Z's eight waves.

Envelopes stay outside, one per operator adding into its level, so the kit is about sound alone and the DX7's rate and level scaling are only what is connected to those envelopes, if ever wanted.

## 3. Ports, the tree, and one trap

An operator is five ports and four settings, so eight operators are over seventy lines in a module. Each operator's ports and settings are in a category named for it, "operator 3", which the tree shows as one node with them inside, spoken without the category's name: "operator 3 ratio" is heard as "ratio" inside "operator 3" (built.md, categories). The module's own ports, its pitch and its audio output, and the operators setting, stay at the module's level.

The trap: a connection from one of the kit's operator outputs into one of its own phase inputs is a connection from the module to itself, which is a cycle, and the planner then runs the kit a sample at a time, at the cycle's price, 60 to 70 ns a sample a voice rather than 3 ns an operator, and asks for the connection to be delayed. It works, and for one module the price is bearable, about 0.3 percent of a core a voice, but it is what the destination and feedback source settings are for: routing within the kit is free only when the kit does it. Connections between two kits, or from a kit to anything else, are chunked as any other while they go one way.

## 4. Built

Built on 1 October 2026 as designed above; built.md has every part and test. What Claude chose in building it, each Rory's to overrule:

* An operator reads its wave where its phase is and then steps, as the VA oscillator does, so one operator at an index of 1 is the sine oscillator to within rounding.
* The pitch input's key tracking is 1 and not a setting: an operator that is to ignore the keyboard is fixed instead.
* A new kit has two operators at an index of 1 each, the second feeding the first, so it sounds at once; a new operator added by the setting likewise. The gain rule, an index resting at 0 for an envelope to add to, is for patches to follow.
* The waves are the TX81Z's eight as Claude remembers them: sine; sine squared keeping its sign; the first half of the sine, and that squared; the sine at twice the rate over the first half of the cycle, silent over the second, and that squared keeping its sign; the same with its second bump turned up, and that squared. To be checked against a reference when one is to hand.
* The operators setting refuses more than 1024, as the splitter's bands do, a guard and not a bound.
* Feedback from an operator's own output is of its output after its index, as the DX7's is after its level, so an operator at an index of 0 feeds nothing back.

## 5. Open

* Whether a kit should hold its own envelopes after all, for the DX7's rate scaling, or whether an envelope kit is a better home for that.
* What other kits there are to make. Rory's idea of 2 October 2026, instruments built from parts, is to be separate modules first and kits afterwards (decided.md).
