# The classic FM kit

A kit is a module that holds a whole way of making sound a player already understands, done in one loop in Rust, with the player's handles on it as ports. This is the first. Rory, 1 October 2026: "It would be super fun to just add an FM module, where you select the number of operators--sort of like a chunk of a dx7. Then you do feedback yourself and you don't have to remember the algorithms - you just set the ratios, the depths, and it does pm for you." The name is Rory's. Not built yet; everything below but Rory's words is Claude's design, 1 October 2026, for Rory to accept or cut.

## 1. Why one module and not a patch

The DX7's chip ran its operators in a fixed order, top down, in one loop, and only the feedback path read a delayed value. A patch of oscillators and gains that wires operators together puts every feedback loop on a cycle, and a module on a cycle costs 60 to 70 ns a sample a voice against about 1 ns off one (tests.md). As one module, nothing is on a cycle: operator N runs first, its output scaled by its level goes into operator N-1's phase, and so on down, and feedback is a one-sample delay inside the loop, free. About 3 ns an operator a sample: an eight-operator stack is near 0.1 percent of a core a voice, and sixteen voices of it about 2 percent.

## 2. The operators

The number of operators is a setting from 1 up, as the splitter's bands are, with the same rule: it cannot fall while a connection uses a port that would go. One operator with feedback is already a useful oscillator. Rory: up to eight "just for fun, like the band splitter does--or more!"

For each operator:

* **Ratio**, a multiplier of the module's pitch, in times, with a fixed-frequency switch for the DX7's fixed mode. Ratio is the unit FM players think in; a pitch in semitones is 12 log2 of it.
* **Level**, one number with one meaning: the amplitude of the operator's output. Heard as phase by the operator below, it is in cycles of deviation. Heard at the module's output, it is full-scale gain. It rests at 0, and an envelope adds to it, as the gain rule in decided.md says.
* **Feeds**, a setting: an operator below it, or the output. Every non-feedback path on the DX7 runs from a higher-numbered operator to a lower, so this alone covers most of the 32 algorithms.
* **Feedback**, an amount in cycles, into itself or back to an operator above it. The DX7 averaged the last two samples of the operator before feeding them back, which keeps it civil when high; copy that. Algorithms 4 and 6, the two whose loop runs through more than one operator, are a stack with its loop closed.
* **Shape**: sine, and the TX81Z's eight waves.
* **A phase input and an output of its own**, the output post-level. This is what makes the kit a chunk rather than a closed box: an operator feeding two targets, or two kits joining, is a connection between modules, chunked and never a cycle while it goes one way.

Envelopes stay outside, one per operator adding into its level, so the kit is about sound alone and the DX7's rate and level scaling are only what is connected to those envelopes, if ever wanted.

## 3. Ports, and the tree

An operator is five or six ports and two settings, so eight operators are fifty lines in a module. Rory, 1 October 2026: "we could add support for parameter categories in the controller." Each operator's ports and settings are in a category named for it, "operator 3", which the tree shows as one node with them inside, spoken without the category's name where a port's name begins with it: "operator 3 ratio" is heard as "ratio" inside "operator 3". The module's own ports, its pitch and its output, and the operators setting, stay at the module's level.

## 4. Open

* Whether the levels of modulators and carriers should be one input or two, as the DX7's operator level is one number but its scale is heard differently in each place.
* Whether a kit should hold its own envelopes after all, for the DX7's rate scaling, or whether an envelope kit is a better home for that.
* What other kits there are to make. Rory has ideas for waveguide kits.
