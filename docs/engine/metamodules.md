# Metamodules

A metamodule changes how other modules are played, and gives no signal a player connects (Rory, 29 November 2026: "like HTML tags... everything in between them, something happens to it"). The first is the time multiplier, engine/src/modules/meta/time_multiplier.rs. This file is what they are, how the patch holds them, and how one is played.

## 1. Two kinds

* **A builder** does what it does when the patch is planned: it changes what the modules it governs are built as. An oversampler, an undersampler, a voicing, a seed, a repeat. Its amounts are settings, as a change builds modules anew. None is built yet.
* **A warper** does what it does while the patch plays: it is shorthand for modules and connections a player could have made by hand. The time multiplier is a multiplying modulation onto every rate and its reciprocal onto every time. Its amounts are inputs, modulated as any input is.

Apart from that, a metamodule either wraps a stretch of the patch, doing one thing where sound enters and undoing it where sound leaves (an oversampler, a compander, a mid/side wrapper), or changes how each module it governs reads its own inputs (the time multiplier, a transpose). The first kind must nest or sit apart; the second overlaps freely.

## 2. Meta connections

A metamodule has a meta output, and a module it governs a meta input. A governing joins the one to the other (`Document::govern`, `Governing` in engine/src/document.rs). It carries membership and never a value.

* It is numbered among the connections, so the same commands delete it and set its delay.
* Only a metamodule governs (`ModuleSpec::governs`), and only a module with something it changes: for a time multiplier, an input that is a time (`NothingToGovern`). A metamodule is not governed. The same two are joined once.
* The rule of cycles counts it: a metamodule reaches what it governs, as the connections it is played by do. A governing that would close a loop, the metamodule moved by what it governs, is made delayed, as a connection is; a connection that would close one through a governing likewise. Its delay is taken off only where something else in the loop has one.
* A module that follows its inputs follows a metamodule that governs it: a time multiplier moved for each voice makes an envelope that follows per voice.
* Removing either module removes the governing. A module replaced by one that is no metamodule governs nothing. Duplicating a module copies its governings, a copy governed as its original is and a metamodule's copy governing what it does; a flow duplicated, saved, inserted, or updated keeps them, across its edge by the names within.
* Saved as the patch's `governs` (docs/files/patchfile.md), written only where there are any, so there is no new patch format.

## 3. How a warper is played

The planner and the reference know nothing of metamodules. Both play the patch as `Document::with_metas` gives it, before chains of partials and oversampled flows are worked out:

* Each time multiplier that governs anything is the module as played (`TimeMultiplier::played`), which has two outputs the player's has not: the multiplier, and one over it.
* Each input of a governed module in hertz hears the first, and each in seconds, milliseconds, or beats the second, by a multiplying connection, delayed where the governing is. A multiplying connection is taken after the input's map (docs/engine/planning.md, section 5.2), where tempo sync's pace is taken, so the two commute.
* The connection is named by the governing's number and the input's with the second highest bit set: after every connection of the player's, so the order of what multiplies is the patch's own and then the warpers', and the same from plan to plan.
* Into a module for all voices, a multiplier per voice brings the newest voice's, as a modulation does, and not the voices added.

So blocks, voices, shards, zones, loops, mutes, and latency are what they are for any connection. A muted time multiplier's connections are not played, and what it governs keeps its own time.

    heard = (map(rest + what adds) * what multiplies) * m1 * m2 ... * pace factor
    m = the multiplier for hertz, 1 / the multiplier for seconds, milliseconds, and beats

## 4. The time multiplier

* **multiplier,** an input resting at 1: how many times as fast. Held from a 1024th to 1024 as it is taken, and 1 where it is not a number, so no time is divided by nothing.
* **tempo sync,** the patch's setting (docs/engine/tempo.md): on, every module it governs is synced, as if its own tempo sync were on. One sync, however many say so.
* What is a time is what tempo sync says is: an input's unit, a pitch in hertz excepted (`Input::pitched`). An input in beats is divided too. A setting that sizes memory is not changed, so a delay slowed past its longest is held there.
* Two multipliers on one module multiply.
* At a multiplier of 1 a governed module plays the same bits as ungoverned.

## 5. In the controller and the command line

docs/controller/tree.md, sections 4 and 8.2: a metamodule has a "meta out" line and a governed module a "meta in" line, each with its connections inside; Shift from a module to a metamodule, in either order, governs. The command line: `connect <metamodule> meta <module> meta`, and `disconnect` and `delay` by the number `show` gives or "<metamodule> to <module>".

## 6. Tests

testing/tests/metamodules.rs: a governed rate multiplied, the same bits as an oscillator at that rate; a governed time divided and a pitch left alone; two multipliers multiplying; a multiplier of 1, and one governing nothing, the same bits as none; the multiplier held to its range; a multiplier moved for each voice by the velocity, an LFO that moves the multiplier that governs it, with the governing or the modulation delayed as each was made last, and a governed envelope and LFO within a 2x flow, each the same bits in blocks of 1 to 4096, among 2 and 5 shards on threads and in turn, and as the reference; tempo sync on the multiplier syncing what it governs, once; what may govern what, and governings gone with either module; saved and loaded, a loop delayed where it was, and nothing written where nothing governs. controller/CalmSynth.Tests: Shift from a module to a metamodule and back sending `govern`; a governing shown at both ends, Right leading across, Delete removing it, and a meta port refused an ordinary one. protocol/src/tests.rs: the patch's `governings`, a module's `governs`, and `govern`.

## 7. Open

* **Builders.** The oversampler and the undersampler, governing a set whose edges are where a sound connection enters or leaves it, as a zone's are (docs/engine/flows.md, section 9); the higher factor where a flow says one too. The undersampler needs a factor below 1, which the zone layout does not have. Autostack for a set with one way in and one way out, the module's own setting kept as the shorthand for one. Voicing and seed.
* **More warpers.** A compander, an emphasis, a drive, a mid/side wrapper, and a band, each two modules at a set's edges with paired settings; a transpose, the time multiplier's sibling for pitches.
* **A start and an end as a gesture:** Shift from the first module to the last, governing everything on a path between.
* The host's parameter for the multiplier is its rest, from a sixteenth to 16, in a straight line; equal ratios would suit it better.
* What a multiplier per voice brings a module for all voices while no voice sounds is not tested.
