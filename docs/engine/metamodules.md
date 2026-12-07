# Metamodules

A metamodule changes how other modules are played, and gives no signal a player connects (Rory, 29 November 2026: "like HTML tags... everything in between them, something happens to it"). There are six: the time multiplier, engine/src/modules/meta/time_multiplier.rs, the oversampler and the undersampler, engine/src/modules/meta/rate.rs, the compander, engine/src/modules/meta/compander.rs, the autostack, engine/src/modules/meta/stacker.rs, and the mid side processor, engine/src/modules/meta/mid_side.rs. This file is what they are, how the patch holds them, and how one is played.

## 1. Two kinds

* **A builder** does what it does when the patch is planned: it changes what the modules it governs are built as. The oversampler and the undersampler; a voicing, a seed, a repeat. Its amounts are settings, as a change builds modules anew.
* **A warper** does what it does while the patch plays: it is shorthand for modules and connections a player could have made by hand. The time multiplier is a multiplying modulation onto every rate and its reciprocal onto every time. Its amounts are inputs, modulated as any input is.

Apart from that, a metamodule either wraps a stretch of the patch, doing one thing where sound enters and undoing it where sound leaves (an oversampler, a compander, a mid/side wrapper), or changes how each module it governs reads its own inputs (the time multiplier, a transpose). The first kind must nest or sit apart; the second overlaps freely.

## 2. Meta connections

A metamodule has a meta output, and a module it governs a meta input. A governing joins the one to the other (`Document::govern`, `Governing` in engine/src/document.rs). It carries membership and never a value.

* It is numbered among the connections, so the same commands delete it and set its delay.
* Only a metamodule governs (`ModuleSpec::governs`), and only a module with something it changes (`NothingToGovern`): for a time multiplier, an input that is a time; for an oversampler, a module whose rate may change (`Document::may_change_rate`: not one every patch has, a flow, a source of notes, nor one of partials); for an undersampler, such a module of one half that is not a modulation, the voice sum, nor told where chunks begin (`slowed::may_slow`). A metamodule is not governed. The same two are joined once.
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

## 5. The builders

Builders: the planner and the reference are given a patch whose builders' governings are still in it (`with_metas` takes only the warpers' away), and what is built is found by them.

### 5.1. The oversampler

Its setting is "oversampling", 2x, 4x, or 8x. A module it governs is in a zone of that factor (`Document::zone_factor`), exactly as a module within an oversampled flow is, and everything in docs/engine/flows.md, section 9, holds as written: the modules it governs that are joined to one another run as one stretch, a crossing stands in each connection between two rates, and a module that oversamples itself does only what is left. A module within an oversampled flow as well takes the higher factor; governed by two oversamplers, the higher. The same modules made a flow oversampled as much play the same bits.

### 5.2. The undersampler

Its settings are "divide by", a whole number from 2 to 64, and "antialiasing", off, gentle, steep, or brickwall, off at first (Rory, 29 November 2026: "you should get to choose whether there is antialiasing on the undersampler or not"). A module it governs is built in the module's place as `Slowed` (engine/src/slowed.rs) by `spec_to_build`, which the planner and the reference both build from, as a stacked module is; stacked as well, it is the row that is undersampled. Its ports stay at the host's rate, so nothing in the plan is laid out otherwise and no crossing is needed.

* It is built with the host's rate over the divisor as its sample rate, so its pitches and times are as they are set.
* It is run at the samples of the stream whose number divides by the divisor, counted from the stream's start, and what it gives is held until the next. So it is the same however the stream is cut, and every module of one divisor runs at the same samples: what one gives another is taken at the sample it was made, and a stretch of them plays as it would at the lower rate. An oscillator divided by 4 at 48 kHz is the oscillator at 12 kHz, each sample four times over, to the bit.
* A note begun between two such samples gives nothing until the next, fewer samples than the divisor.
* It is neither pure nor on a cycle's program, whatever the module is, as what it gives at a sample is what it made when it last ran.
* Its latency is its own, in its own samples, times the divisor.
* **Without antialiasing** sound is taken and held as it stands: what is above half the lower rate folds back, and the held steps ring above it. 9 kHz through a gain divided by 4 is heard at 3 kHz, above -12 dB.
* **With antialiasing** each input for sound that hears anything from outside the modules undersampled alike is low-passed at the host's rate before it is taken, and each output for sound that goes to anything outside them after it is held (`slowed::shape`). Sound between two modules of one divisor is not filtered, so a stretch is filtered at its edges alone. What is not sound is never filtered. The filters are not counted as latency, as a zone's halfbands are not.
* **Which low pass** is the setting's (Rory, 29 November 2026: "a more harsher filter for antialiasing... It may even be useful to have different modes"), `Antialiasing`: each is Zavalishin's trapezoidal state variable sections in a row, one for each pair of the analog filter's poles, `g = w0 tan(pi cutoff / rate)`.
  * gentle: a Butterworth of order 8 at 0.7 of half the lower rate. Half the lower rate is 25 dB down and what would fold onto the cutoff 43. No ripple and the least ringing; the top third is dulled.
  * steep: a Chebyshev (type I) of order 12 with 0.1 dB of ripple at 0.8. 50 dB and 78 dB.
  * brickwall: a Chebyshev of order 16 with 0.5 dB of ripple at 0.9. 50 dB and 76 dB, keeping the most below and ringing the most at its edge, its sharpest poles having a Q near 46.
  * A Chebyshev of even order has its ripple below 1, so its gain is `1 / sqrt(1 + eps^2)` at nothing.
  * Undersampled by 4 at 48 kHz, 6.5 kHz folds to 5.5 kHz above -12 dB with none, more than 20 dB lower by gentle, and more than 20 lower again by steep and by brickwall; 5 kHz is kept more by each, within 5 dB by brickwall, the hold's own droop there being 2.6; 1 kHz is within a dB by all.
  * Saved on its first day as a switch: true loads as gentle and false as off (patchfile's `change`).
* The greatest divisor of the undersamplers that govern a module is taken. A module in a zone, by a flow or an oversampler, is not undersampled.
* A change of the divisor, of the antialiasing, or of which ports are filtered builds the module anew (`Shape::stamp`, added to its generation as the planner asks).

Why not a zone of a factor below 1: a zone lays out each port with the zone's samples within each of the host's, which a fraction has not. A module wrapped keeps one layout, and costs a copy of its ports.

### 5.3. The compander

Its settings are "ratio", from 1 to 8, 2 at first, and "attack" and "release", time constants in seconds, 1 ms and 50 ms at first (docs/principles.md, section 1). A module it applies to is built as `Companded` (engine/src/companded.rs), around whatever else it is built as, the undersampled module or the row. It was to be a warper; it is a builder for now, its amounts settings, as amounts that are signals would have to reach every edge.

* An input for sound that hears anything from outside the compander's modules is compressed, and an output for sound that goes to anything outside them is expanded (`companded::shape`); sound between two of its modules is neither, so a stretch is companded at its edges alone, as an undersampled stretch is filtered.
* Each edge follows the level of what it hears, the greatest of its channels without its sign, for each voice:

      level += (heard - level) * (1 - exp(-1 / (tau * rate)))     tau the attack rising, the release falling
      compressed = heard * max(level, 0.0001) ^ (1 / ratio - 1)
      expanded   = heard * max(level, 0.0001) ^ (ratio - 1)

* The expander follows what reaches it, as a tape machine's decoder does, and not the compressor's gain. A steady sound at level L is L^(1 / ratio) between and L again after: at 2, a sine at -12 dB is at -6 between and -12 after, within half a dB at -26, -12, and -2. What the modules between do to the level is expanded too: 6 dB down between is 12 down after. At a ratio of 1 nothing changes, within a hundredth of a dB.
* Below -80 dB the gains stop growing. A level of 1 is where neither changes anything.
* The first compander made of those that apply to a module is the one that does. Neither pure nor on a cycle's program; no latency of its own; a change of its settings or of which ports are edges builds the module anew.

### 5.4. The autostack

Its settings are "count", from 1 to 64, 2 at first, "mode": serial, alternating serial, parallel, or parallel average (Rory, 29 November 2026), and "outside hears": first copy, total, or average, first copy at first (Rory, 3 December 2026). The patch as played, by `Document::with_stacks` after `with_metas` and before the chains of partials, has every copy as a module (Rory, 3 December 2026: "autostack works at the planner level anyway"; engine/src/grouped.rs): the module itself is the first, and each other a hidden module beside it, with its rests, its flags, its flow, and what else governs it. So a stack is what the player would have made by hand, and the planner and the reference play it knowing nothing of stacks. Until then a stack was one hidden module that ran its copies itself, and neither a minimixer nor a modulator stacked with what it moved could be played by it.

* **Names.** A module's and a connection's number are 64 bits within the engine, the 32 a patch's own document gives below (`ModuleId::number`, as written down and sent): a copy is named by its original's number with the copy's, from 1, in six bits above, and so is each connection and governing made again for it. A sum (below) is the module's number with the output's in the copy's place, and a link from copy to copy the number of the module it goes into. Every name is the same from plan to plan, so a copy's state is carried as any module's is. `ModuleId::copy` says which copy a module is.
* **Rows.** In serial, every module with a first input and a first output for sound is a row of its own: each copy hears the one before at its first input for sound, by a hidden connection. In alternating serial, modules the autostack applies to that are joined first sound output to first sound input, by a connection that is played and not delayed, with the same voices and in the same flow, are a run, and the run is the row: each copy's last module into the next copy's first. One module in a row plays the same bits as its own autostack setting, which is kept as the shorthand, unless it draws at random or its minimixer is in use (below); a gain of 2 and a clipper, three each, the same bits as six modules, the gains first in serial and a gain and a clipper three times in alternating serial. Side by side there are no rows.
* **Within a stack, copy to copy.** Every connection played between two modules of one stack is made for each copy, from that copy to that copy: a run side by side is the run for each copy, and a modulator stacked with what it moves moves the first copy by its first and the second by its second. A modulation that hears a module of the stack, straight or through another such modulation, and whose every connection goes to a module of the stack, is copied with them unasked, as a player never governs one. The exception is a row's first input for sound, which hears what is not of its row at its first copy alone.
* **From outside,** every copy hears alike, a time multiplier's connections among them, but at a row's first input for sound, where the first copy alone does.
* **To outside,** and from a module of the stack into another row's first input for sound: a row gives its last copy's. Any other module's sound, into an input for sound that is not a modulation's, is the copies added in parallel and their mean in parallel average; and whatever else it gives, a modulator's signal, or its sound in serial and alternating serial, is what "outside hears" says: the first copy's, as if it were not stacked, the copies added, or their mean. Added or their mean, every copy's output goes into a hidden module (`grouped::Sum`, "stack sum"), one for an output, and the connection is made from that.
* **A loop the patch has not** is delayed: a connection out of a stack that reaches back into it, a row's last copy heard through something outside by a later module's first copy, would close one, and is given a sample's delay as a connection made by the player is.
* **What governs a module governs its copies:** an undersampler, a compander, a mid side processor, and an oversampler, which until now was not followed. Its own autostack setting, tempo sync, mute, and solo are each copy's too.
* **Minimixers.** A copy's minimixer is played as the module's is, each copy with its own, and a function may multiply one of its inputs. In a row that is a level at every stage, where the module's own autostack setting has one around the whole row.
* **Seeds.** A copy is built with its number (`Numbering::copy`), and what it draws at random it seeds by `Numbering::seed`, 1024 apart from copy to copy, and by the time seed mixed with its number (`Numbering::time_seed`): noise side by side is so many noises, and a Lorenz system starts three tenths apart in each. The first copy draws as the module alone does.
* **Told of:** a rest set while playing is sent to every copy (`Document::copies`), and a hidden copy's reports are not handed on, the module itself telling for all.
* Not stacked: a module bypassed, and one whose autostack counts 1. The first autostack made of those that apply to a module is the one that does. An autostack applies to any module that gives anything and may be undersampled (`grouped::may_stack`), so to a modulator as to an effect.
* **The chain said** (Rory, 6 December 2026): after its mode the controller has a line "chain ...", what the stack comes to as it is played now, worded by the engine (`Document::stack_chain`, engine/src/document/stack_chain.rs) from the same decisions the patch is played by (document/stacking.rs): "filter1 x3 into drive1 into gain1 x3" in a row, "(filter1, gain1) x3" in turn, "side by side" for copies that do not hear one another, followed by "added", "averaged", or "first copy" as they are heard, or "copy to copy into"; chains that part are said one after another, and a module governed but not stacked is named "bypassed" or "not stacked here", or the whole "nothing stacked".
* **Functions** (Rory, 29 November 2026: "a weird kind of output from one of its 'functions' (you could choose how many of them there were, starting at 0). You would enter a formula for the function, where k is the copy from 1 to however-many, and m is which module this is if there are more than one, in the order of signal flow"). The setting "functions", from 0 to 8, gives the autostack so many formula settings, "function 1 formula", and outputs, "function 1". A formula is of `k`, the copy, and `m`, the member, each from 1, and of `n`, how many copies there are, the autostack's count (Rory, 3 December 2026: "let's add n, and keep m and k the same"), so that a spread may be even whatever the count: `(k - 1) / (n - 1)` is 0 at the first copy and 1 at the last. `k` begins again at 1 in each member, and how far along the whole run a copy is played, in turn, is `(k - 1) * members + m`, with the members counted by hand. It is worked out off the audio thread (`calmsynth_wavetables::copies`, `About::Copies`) for every count up to 64, every member up to 16, and every copy up to 64, 65,536 values a function, as the engine knows no formulas (`FormulaAbout::Copies`), and a count changed reads another part of the table, nothing worked out again. One that is not a number at a copy there is, at some count, is refused, with where; at a count of 1, which stacks nothing, and at a copy past the count, neither ever played, 1 is kept instead. `rand` draws the same for a copy at every count. An output connected to an input of a module the autostack stacks is connected straight and multiplying, by no modulation (`gestures::connect_side`), and in the patch as played is a connection for each copy, from an output of the autostack as played (`grouped::Factors`) that gives the function's value at that copy and at the member's place in its run, which it keeps in a row too: so it multiplies after the input's map, as any connection that multiplies does, and may be made to a copied modulation's minimum or maximum or to a minimixer's input. Two functions on one input both multiply it. Connected to anything else the output gives 1. Four gains at a quarter side by side with their amplitude times `k` are ten quarters.

### 5.5. The mid side processor

Its setting is "process", mid, side, or both, mid at first (Rory, 2 December 2026: "it would just do the thing, and it would let you select which you wanted to process"; both, section 5.5.1). A module it applies to is built as `MidSided` (engine/src/mid_sided.rs), around whatever else it is built as, companded included, and works on that part of the sound alone, the other going by it untouched.

      mid = (left + right) / 2        side = (left - right) / 2
      left = mid + side               right = mid - side

* It has no edges to work out, where the compander has. Every module is wrapped whole, and as the mid and side of a sound put together from them are those again, modules in a row each wrapped are the row wrapped once: two gains at a half leave the mid at a quarter and the side whole.
* Each input for sound of two channels hears the part on both channels. Each output of sound of two channels gives the mean of the module's two channels as the part anew. So a module that widens the sound within, a chorus, is narrowed to one channel, as the part it works on is one.
* The other part is that of the module's first input for sound that it listens to, and is put back at its first output of sound alone, so that a band splitter's bands still add up. It is kept as many samples as the module says it is late, so the two parts stay together: a linear-phase splitter so wrapped, its bands added, is the sound a latency late.
* A module with no input for sound, an oscillator, has no other part: its sound is all mid, or all side.
* What may be so processed is what may be companded. The first mid side processor made of those that apply to a module is the one that does. Neither pure nor on a cycle's program; the module's latency its own; a change of the part builds the module anew (`Shape::stamp`).

#### 5.5.1. Both parts

"process" at both (Rory, 8 December 2026: "double mid side mode. It makes two instances, split, mid to one and side to the other, join, yada yada. It also has an output in this mode, like the autostack does; if this is the mid instance, it outputs 0, and if it is the side instance, it outputs 1"). The processor governs by `Governs::Parts` and is a stack as well (`as_stacker`): two copies side by side, their sound added, so everything in section 5.4 about copies holds, names, rests, seeds, and what else governs them.

* The module itself works on the mid and its copy on the side (`mid_sided::shape`, by `ModuleId::copy`, in the patch as played). Each is wrapped as above but alone (`Shape::alone`): the other part is not put back, as the other copy gives it. The two added are the mid and the side put together again, so a gain of 1 changes nothing and two gains at a half in a row leave a quarter of each.
* `with_stacks` keeps the processor's governings, where an autostack's are taken away, and makes them again for the copies, so that each is found as wrapped. One to a module the processor does not stack, bypassed or stacked by an autostack made before it, is taken away: that module is not processed.
* **The output, "side".** A modulation from it whose every connection goes to modules the processor stacks is copied with them (document/stacking.rs), and hears 0 where it moves the mid's copy and 1 where it moves the side's, from the processor as played (`grouped::Factors`, which keeps what it governs by). So the modulation's minimum is the mid's and its maximum the side's. It is connected by a modulation, as any output is, where an autostack's function is connected straight (`gestures::connect_side`). Anything else hears 0.
* The setting changed to one part while the output is connected is refused, as any change that loses a port in use is.
* An output of one channel, which is no part, is given by both copies: into sound outside the stack it is twice what it was.

## 6. In the controller and the command line

docs/controller/tree.md, sections 4 and 8.2: a metamodule has a "meta out" line and every module one might govern a "meta in" line, last in the module, each with its connections inside; Shift from a module to a metamodule, in either order, governs. Insert before on a meta port makes a new module joined by a meta connection. The command line: `connect <metamodule> meta <module> meta`, `insert <kind> meta <module>`, and `disconnect` and `delay` by the number `show` gives or "<metamodule> to <module>".

## 7. Tests

testing/tests/metamodules.rs: a governed rate multiplied, the same bits as an oscillator at that rate; a governed time divided and a pitch left alone; two multipliers multiplying; a multiplier of 1, and one governing nothing, the same bits as none; the multiplier held to its range; a multiplier moved for each voice by the velocity, an LFO that moves the multiplier that governs it, with the governing or the modulation delayed as each was made last, and a governed envelope and LFO within a 2x flow, each the same bits in blocks of 1 to 4096, among 2 and 5 shards on threads and in turn, and as the reference; tempo sync on the multiplier syncing what it governs, once; what may govern what, and governings gone with either module; saved and loaded, a loop delayed where it was, and nothing written where nothing governs. An oversampler's modules a zone, the same bits as the same modules in a flow oversampled as much, and the higher factor within a flow oversampled less; an undersampled oscillator the oscillator at the lower rate with each sample held, to the bit; an undersampled patch, per voice, with antialiasing and without, and one with all three metamodules, the same bits however played and as the reference, and another divisor another sound; antialiasing taking a folded tone down 40 dB and leaving 1 kHz within one; each antialiasing cutting harder and keeping more than the one before, and sound at every divisor; one saved as a switch loading as off or gentle; a stretch filtered at its edges alone, a parameter never; the greater divisor taken, and an oversampled module not undersampled; what a builder may govern, saved and loaded. A compander's sound at its level after and at the root of it between, a level changed between expanded, a ratio of 1 changing nothing, its edges alone compressed and expanded, and a companded patch, with an undersampler besides, however played and saved. An autostack in a row the same bits as each module so many times over by hand and as the module's own setting, in turn as the run so many times over, side by side its copies added or their mean, a run side by side, a rest set while playing reaching every copy, and a stacked patch per voice, with an oscillator side by side and a time multiplier and an undersampler on what is stacked, however played and saved. A modulator stacked with what it moves moving copy by copy, side by side and in a row, the modulation copied; one stacked alone giving what is outside its first copy, its copies added, or their mean; a stacked module's minimixer each copy's, a function on it, and its rest set while playing; and stacked noise and a stacked Lorenz system drawing apart in each copy, the first as the module alone. A function multiplying an input for each copy, by the copy, by the member in turn and in a row, two on one input, saved and loaded, connected straight and multiplying, changing nothing connected elsewhere, and a formula refused that names anything but k, m, and n or is not a number at some copy there is; a function of the count, the count changed, and an even spread. A mid side processor silencing the mid and leaving the side, and the other way; a gain of 1 changing nothing; two modules in a row as the row; a late module's other part as late and put back once; the part changed another module built; and such a patch, with a compander and an undersampler besides, however played and saved. On both parts: a gain of 1 changing nothing, two gains in a row a quarter of each, a modulation from its output giving the mid its minimum and the side its maximum, saved and loaded and however played, and the setting refused while the output is connected. controller/CalmSynth.Tests: Shift from a module to a metamodule and back sending `govern`; a governing shown at both ends, Right leading across, Delete removing it, and a meta port refused an ordinary one. protocol/src/tests.rs: the patch's `governings`, a module's `governs`, and `govern`.

## 8. Open

* **Antialiasing by connection.** A port is filtered whole where any of its connections crosses the edge; a low pass in each crossing connection, as a zone has a crossing in each, would leave the others untouched.
* **An elliptic low pass** would cut as hard as the brickwall from nearer half the lower rate, and one of linear phase would not smear a transient, at a latency.
* **An undersampled module within a zone,** and a divisor that is not whole.
* **Functions that add,** as a detune in semitones wants, where these multiply. And how many members the run has, in a formula.
* **Snippets for an autostack's formulas** in the controller.
* **More builders.** Autostack for a set with one way in and one way out, the module's own setting kept as the shorthand for one. Voicing.
* **Copies nothing hears.** A module stacked whose other copies reach nothing, a modulator in a stack with "outside hears" at first copy and nothing of the stack to move, is still played so many times.
* **A stack's cost.** Every copy is a module of the plan, with its own buffers, where the hidden module before shared one set among them: 64 copies of a long run plan and play as that many modules would.
* **The compander's amounts as inputs,** a warper's; and a sidechain.
* **The mid side processor keeping a module's width:** what a module makes of the part on its two channels is brought to one. On both parts, an output of one channel is doubled, and an autostack on the same modules is not played.
* **More warpers.** An emphasis, a drive, and a band, each two modules at a set's edges with paired settings; a transpose, the time multiplier's sibling for pitches.
* **A start and an end as a gesture:** Shift from the first module to the last, governing everything on a path between.
* The host's parameter for the multiplier is its rest, from a sixteenth to 16, in a straight line; equal ratios would suit it better.
* What a multiplier per voice brings a module for all voices while no voice sounds is not tested.
