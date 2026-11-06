# Planning and running

The planner (engine/src/plan.rs, `Planner`) turns a document into a plan on the editing side; the engine (engine/src/engine.rs, `Engine`) runs it on the audio side. This file is the schedule: the order, latency, chunks, what a connection brings, cycles, and shards. What carries over from plan to plan is docs/engine/state.md.

## 1. The plan

A plan is the schedule and nothing else, and does not change once built. It holds:

* **Slots,** one for each body (a module, or one half of a module of two halves, docs/engine/graph.md, section 5, or one of the two bodies of a minimixer in use, docs/engine/minimixer.md, section 4), in run order, each per voice or global, with where its ports' buffers are.
* **Groups:** runs of slots scheduled together, each either a span at a time or, for a cycle, a sample at a time.
* **Phases:** runs of groups, each run on the audio thread or by every shard side by side (section 7).
* **Ports, sources, and feeds:** each input's rest and map and the connections arriving at it, the adding ones first in the order made and then the multiplying ones; and for each module, the delayed connections it writes into.
* **Live ports:** each slot's inputs that are not constant (section 5.3), all that a module's step goes through.
* The patch's polyphony, glide, held count, release hold, smart glide, shard count, sample rate, latency, and memory.

A patch with an oversampled flow is planned as `Document::with_zones` gives it, a crossing standing in every connection between two rates, and each body within such a flow is laid out with each port's channels as many times over as the flow's factor, every sample of the host's carrying the flow's within it, and built at the flow's rate (docs/engine/flows.md, section 9). Everything in this file then holds as written, sample for sample of the host's; a connection's channels are joined phase by phase (section 5.1), and a module within a flow is never on a cycle's program (section 6.1).

Every edit is a new plan, a change of what a connection does included; a rest set while playing is not (docs/engine/state.md, section 4). Planning the sprawl stress patch, 971 modules, takes 12.7 ms.

## 2. The run order

The bodies and every connection played (`Document::connections_played`, which leaves out what mutes and solos silence and plays sound of one signal past the voice sum, docs/engine/voices.md, section 5), plus the hidden links of modules of two halves, make a graph.

1. Its strongly connected components are found by Tarjan's algorithm, with a stack of its own rather than recursion so a long chain of modules cannot overflow the thread's. They come out in reverse topological order and are taken last first, so each comes after everything that reaches it.
2. A component of more than one body, or of one body connected to itself, is a cycle: a group run a sample at a time. Every other body is a group of one run a span at a time.
3. Within a cycle, the members are ordered so each comes after the members that reach it undelayed (the rule of cycles guarantees this is possible); of members ready at once, the oldest goes first.

## 3. Latency

A module declares its latency (`ModuleSpec::latency`), fixed for its life; a setting that changes it is a new spec. The run order puts every body after what reaches it undelayed, so one pass finds the longest path to each:

    arrival(b)   = max over undelayed connections a -> b of departure(a), or 0
    departure(b) = arrival(b) + latency(b)

A connection's delay is then:

    delay = 1                                   if the connection is delayed
          = arrival(to) - departure(from)       otherwise

so a connection arriving early is padded to arrive with the latest, and a delayed connection carries its one sample and no padding. A module with latency L on a cycle makes that loop L + 1 samples long and the output no later. The plan's latency, which the host is told, is the arrival at the output.

A connection with a delay has a ring (dsp/src/delay.rs, `DelayRing`): storage of a power of two at least the delay plus a chunk, whose writer and reader each count their own samples from the start of the stream. So the writer may put a whole span in before the reader takes any of it, and, where the delay is at least one sample, the reader may take a sample before the matching one is written, which is what lets a connection close a cycle. What is read before the stream is `delay` samples old is silence; a read gives back what was written to the bit, the sign of a zero included, since a multiplying connection carries that sign on.

There is a ring for each channel of the input the connection reaches, and for each voice as well where the connection carries a signal for every voice along its length (both ends per voice, the source not the voice sum). The module the connection starts from writes the ring after it runs; the module it ends at reads before it runs. On a cycle the read comes first, which a delay of one allows. A voice's rings start afresh with its note.

## 4. Chunks and spans

Time is cut into chunks of 32 samples (`CHUNK`) counted from the start of the stream, whatever the host's block sizes. The engine runs spans: a span never crosses from one chunk into the next, nor past something played, nor past a held-back release falling due. So everything a module sees is cut at the same samples whatever the host does, and a module given a span of 32 and 32 spans of 1 must give the same bits (section 8).

At any one sample, in order:

1. If the sample begins a chunk: voices that have finished are let go and their modules told (docs/engine/voices.md, section 4); glides move on; smart glide's waiting notes are started where their chord has arrived.
2. Releases held back and due now, in the order of their keys.
3. What was played at that sample (keys, macros, rests set, the pedal), in the order given.
4. The span is made.

An event timed past the end of its block is the caller's mistake; it is played at the end of the block, late, and not lost.

### 4.1. Groups that play their cables' notes

Where a group plays the notes its cables bring (docs/engine/voices.md, section 2.2), the plan is cut in two (`Plan::cabled`, `split_phase`): the run order puts every body its voices reach, by any connection, after every other, a cycle never crossing the cut, and a phase begins at it. A span is then run in parts: what is before the cut over the whole span (`Handover::run_before`); then, after the notes at step 3, each held note taking its cable's pitch where a chunk begins, what is after the cut in pieces (`run_after`), each ending at the next sample where a cable's gate is not as last heard, the notes heard there and the next piece begun; and last, the rests moved on (`end_span`). A module gives the same samples however its spans are cut, so the pieces cost nothing in sound. The span itself is not cut at gates: they are known only once what is before the cut has run.

## 5. What a connection brings, and what an input hears

### 5.1. Three steps

The signal a connection brings to one channel of its input is made in three steps, in this order, and the order is part of what a patch means:

1. **Channels,** for each voice of the module it starts from: the same channel of the output where both ends have as many; its one channel where the output has one; the mean of the two where the input has one. Ports of more than two channels, an oscillator's copies (engine/src/modules/oscillators/wavetable.rs, `WavetableOscillator::COPIES_OUT`) and the hidden link of a module of two halves, join only ports of as many, which the document holds to (`EditError::Copies`). A connection to one side brings this to that channel and nothing to the other.
2. **Voices.** From a signal for every voice to a module with one (`Across::Summed`), the sounding voices are added in the order of their numbers, starting from nothing, each fading voice first brought down its line (docs/engine/voices.md, section 3). From one signal to a per-voice module (`Across::Spread`), every voice hears the same. From the voice sum to a per-voice module, or from one group's voices to another group's per-voice module (`Across::SummedAndSpread`), every voice hears the sum, of the group the connection starts from; from a modulation of one group's voices to another's (`Across::NewestAndSpread`), every voice hears that group's newest. A module that hears its own voices as one (`ModuleSpec::hears_its_voices_as_one`), the arpeggiator, whose every channel works out every channel from what its first hears, hears its own group's voices so too, as from another group's, so that every channel, in whatever shard, hears the same. From what is copied for a source's notes to a group's voices (`Across::ByNote`; docs/engine/voices.md, section 2.3), each voice hears its note's channel, made ready for each voice on the audio thread, as a voice's channel may be another shard's; a delayed one has a ring for each voice there, written as the source finishes, or, where it runs from before a group that plays its cables' notes to after it (section 4.1), as each voice takes it up, a voice begun within a span having had none of the span before. From what is copied for a source's notes into a stack's block for that source, at once (`Across::Block`; engine/src/modules/notes/stack.rs), each of the stack's channels carrying a note of the block hears the source's channel it carries, made ready for each channel on the audio thread, and every other nothing. Otherwise (`Across::Level`) each voice hears its own, within one group.
3. **Delay,** where the connection has one.

### 5.2. Taking it up

The input then hears, for each channel and voice:

    heard = map(rest + s1 + s2 + ...) * t1 * t2 * ...

the rest first (moving, where it was set while playing), then every connection that adds in the order made, then the input's map, then every connection that multiplies in the order made. docs/engine/modulation.md has what the map is and why.

### 5.3. Short ways through, the same bits

* **A constant input,** with nothing connected and no map, has its buffers filled with its rest when the handover is built and never touched again, unless its rest is set while playing (docs/engine/state.md, section 4).
* **Only live inputs are visited:** the plan lists each slot's inputs that are not constant, and a step goes through those alone. A module may have thousands of inputs at rest, an MSEG's points.
* **A connection with no delay and no voices to sum is taken up straight** from the output's buffer into the input's, with no buffer between; the same arithmetic in the same order.
* **One connection into a still rest,** adding, voice for voice, straight from where it was made, with no map, no pace, and nothing multiplying, is taken up in one pass, rest + brought, where otherwise the rest is filled in and the connection added to it: the same arithmetic in the same order, and half the passes over a port's buffers, which for a port of partials' 81 channels is most of what taking it up costs.
* **The map is taken once a span** for each voice where nothing adds and the rest is still.
* **A steady input:** `VoiceInputs::steady(port)` gives the one value a mono input holds for the whole span, compared bit for bit, so a module may work out once a span what it would otherwise work out every sample.

### 5.4. What stands still through a span

Most of what a voice hears stands still between notes: a key, a velocity, a control, and everything a modulation or a function makes of them. The engine finds it, and works it out once, or not at all.

* **Beside every output buffer** is the one value it holds through the span, where it is known to hold one, and whether that is not what it held the span before (`Made`: a shard's or the audio thread's `steady` and `changed`; for what is made ready from beyond a voice, `prepared_steady` and `prepared_changed`). A buffer said to stand still holds its value in every sample of the chunk, filled when it is found so, so that whatever reads it reads it as any other buffer; only the engine's choice of what to run looks at what stands still. Whether a buffer that holds nothing has changed is never asked.
* **Which are asked:** the outputs of a pure module, and of any module a pure module hears (`Slot::watched`), compared bit for bit after it runs (`settle`). Where the asking finds nothing standing still, the module is not asked again for 1, 3, 7, and then 15 spans (`Asking`), which costs nothing but speed. Every other output is never said to stand still, and its marks are never written. Not one a tap listens at, as a tap reads the block's samples before the span; nothing on a cycle, said once as the span begins; nothing a module standing still (section 9) gives.
* **A pure module** (`ModuleSpec::pure`: each output sample worked out from the inputs at that sample and nothing before it: the modulation, the gain, the dry wet, the constant, and the function without memory whose formula does not hear `m`), for a voice whose every connection brings one value through a span of more than one sample, none through a ring and no rest of it moving, has each input worked out once, as one sample, by the same arithmetic in the same order as section 5.2 (`take_input`), written at the span's first sample alone, and is run for that sample alone; its outputs then hold it. Not on a cycle; not while a tap listens at it; not while it stands still. Where no voice of it stood so when last asked, it is asked again after the same waits (`Slot::trying`). Every other voice is taken a port at a time, as ever (`take_ports`).
* **Kept:** where, besides, every connection into the voice brings the one value it brought the span before, and every output it gives that something hears stood still the span before, the module is not run for that voice at all, and its buffers hold what they held (`standing`, `keep`). Not a module with an input that follows the pitch or the tempo, which move unseen (`Slot::settles`). A new note in a voice says of every output of its modules that it holds nothing, as what comes from beyond the voice may have changed while it was silent.
* **A module is run with no voice sounding,** as one may keep its own time (the arpeggiator does); a pure one need not be.

The reference, a sample at a time, never takes these ways, and the suite holds the engine to it (testing/tests/steady.rs; the random patches of scheduler.rs and shards.rs). docs/engine/performance.md, section 9, has what it saves.

## 6. Cycles

A group on a cycle advances a sample at a time, as it must: each member's input from within the cycle depends on the sample before. What reaches it from outside the cycle is complete for the whole span before the cycle begins, the groups being in topological order, and an input is filled sample by sample whichever way it is cut. So when the plan is made, each port of a module on a cycle is marked (`Port::inside`) for whether any connection into it starts within the cycle, and running the group is:

    for each member: take every unmarked port over the whole span           (Step::FromOutside)
    for each sample of the span:
        for each member: take the marked ports for this sample, advance it  (Step::WithinCycle)

The same bits as taking every port every sample. For the piano's hammer and string, two inputs of about twenty were marked. What is left of a cycle's cost is calling each module a voice and a sample at a time (docs/engine/performance.md, section 4).

### 6.1. Programs

The general step, for a span of one sample, costs some 80 nanoseconds a module however little the module does: it goes through the ports, the kinds of connection, the layout of buffers, and the checks after, every sample. A gain's own work is a multiply. So a cycle whose every member ticks (`ModuleSpec::ticks`: advanced a sample at a time by `Module::tick`, from and into plain values, the same bits as `process` over one sample; the gain, the dry wet, the modulation, and the delay) is made, when the plan is made, into a program (`Tick`, `program_member`): for each member in order, for each channel of each input in the module's order, where its value comes from, every place found then, and then the member advanced and its delayed connections written.

* An input taken over the span from outside the cycle, or constant, is its buffer at the sample (`Tick::Taken`).
* An input taken within the cycle is made as section 5.2 has it, a step at a time: its rest; each connection in order, straight from an output on the same side (`Tick::Straight`, one buffer or two halved), through a ring (`Tick::Ring`), or, into a member for all voices, from the voices added together, added up over the span before the program runs (`Tick::Ready`, `ready_sums`), the same sum sample by sample; its map and its pace where it has them.
* A member hearing from another voice within the cycle, or by note or from a stack's block, has no program, nor its cycle; a delayed connection from a per-voice member into another voice or the voices added is written after the span, as ever (`finish`).

Running it (`run_ticks`): the sounding voices up to eight at a time side by side (`LANES`), and for each sample the steps in order, each taken for all of them; each step that makes an input says which of the member's it makes, so a value is made in its place and never copied there, and a member is advanced for all of them at once (`Module::tick_lanes`), reading its lane of each input in place (`Voice::tick`). A cycle is within voices (section 7) or all for all voices, else it has no program. One a tap listens at runs the general step, which writes what a tap reads. The cycle's ports are still taken from outside over the span first, and its outputs said to hold nothing (section 5.4); after, each member's outputs are checked for soundness at the span's end. The reference, a general step a sample at a time, keeps it honest (testing/tests/programs.rs; the random patches).

## 7. Voices side by side

A planner made with `Planner::with_tasks(config, n)` splits the voices among n shards, never more than the patch runs voices: voice v is shard (v mod n)'s voice (v div n). The plugin runs every voice on the audio thread unless `CALMSYNTH_THREADS` asks for more tasks and the host offers a thread pool (docs/plugin/clap.md).

* Each shard has every per-voice module, built for as many voices as the fullest shard has, with their buffers and the rings that are for every voice. Global modules, and the other rings and buffers, are the audio thread's.
* A group whose members are all per voice and none of which hears another across voices within the group can run within the shards. The run order is cut into phases: runs of such groups, run by every shard side by side through the `Parallel` the engine is given (`Engine::process_with`; `Serial`, one shard after another, for `Engine::process`), and runs of other groups, run on the audio thread, a per-voice module there being run shard by shard. A phase is cut where a member hears across voices from a module earlier in the same run, which has to be finished first.
* What a per-voice module hears from beyond its voice, from a global module or the voices added together, is made ready on the audio thread before its phase (`prepare`); what it gives beyond its voice into a ring is added up after (`finish`).
* A side-by-side phase goes to the host's threads only where more than one shard has a voice sounding; otherwise the shards are worked in turn on the audio thread, alike, so the samples are the same. Waking the host's threads every chunk cost most of a block with nothing sounding (docs/engine/performance.md, section 5).

Voices are added in the order of their numbers whatever the shards, and a module is built with a `Numbering` (the patch's number for each of its voices: first, stride, count, and the patch's voices), from which anything that differs from voice to voice, a random seed or a stagger, is worked out. So a patch gives the same samples to the bit however its voices are split.

## 8. The rules a module keeps

`Module::process` advances the sounding voices by a span of 1 to 32 samples, and every module is held to four rules:

* The samples do not depend on how the stream is cut into spans.
* Nor on which voices are advanced together.
* Every sample of every channel of every output that something hears, of every sounding voice, is written; buffers hold leftovers from earlier spans. (The engine may run a pure module over a span's first sample alone, and then knows its outputs hold that sample: section 5.4.) An output is heard where a connection starts from it or a tap listens at it: the plan marks each output a connection hears (`Plan::connected`), and the engine marks those its taps hear on top, every block while the controller listens and once more when it stops (`Handover::listen`), as a new handover knows only its connections. A module asks `Outputs::heard` or `VoiceOutputs::heard` and may leave the rest unwritten, so that an output with nothing connected costs nothing; what it writes is the same bits whatever is heard. The check for what is not a number passes over what is not heard, which may hold anything a module last left there.
* An input at rest is worked from once a span where a module can: `VoiceInputs::steady` says, exactly, whether an input holds one value through the span, so coefficients worked out from it (a cutoff's tangent, a level's exponential) are worked out once. The plan does not tell a module which inputs are constant, as a rest set while playing glides through spans (docs/engine/state.md, section 4) and the comparison costs a few nanoseconds a span.
* Nothing is allocated, freed, locked, or waited for.

A module is handed all its sounding voices at once so it may compute several together; one with no use for that is written as a `Voice` and wrapped in `Each`. A global module is a module with one voice. Voices a per-voice module is not asked to advance stand still. A module may keep its own time where working every sample would cost too much, provided it is counted so as to fall at the same samples however the stream is cut: the resonator looks at its inputs every 16 samples, counted from when the voice was built, and at once at a note's start and a key let go, both of which fall where spans are cut anyway.

## 9. Standing still

What nothing hears for a whole chunk is not run: an option of a flow's choice not chosen, which is the case it was made for (engine/src/modules/flows/control.rs), so a choice of ten filters costs one.

### 9.1. Gates

A module whose spec says so silences a sound with a level (`ModuleSpec::silences`): while the level hears exactly 0, every output is 0 whatever the sound. A gain's amplitude silences its audio. A gate is a level that is known before a chunk to be 0 throughout it. The plan finds them, a connection at a time:

* a connection with no delay into a level that silences a sound of the same body, which multiplies the level, or adds to it where nothing else adds to it and the engine maps nothing of it (a gain's amplitude, not its dB);
* from a modulation whose minimum and maximum nothing is connected to, and whose signal is one connection, adding with no delay;
* from an option of a choice control that plays for all voices.

A choice's levels turn towards the option chosen only where a chunk begins (engine/src/modules/flows/control.rs, `ControlVoice::process`), so the choice knows, as the chunk begins, which options hold for the whole of it and at what (`Module::held`): 0 where it is at 0 and not turned to, 1 where it is at 1 and turned to. Where the option holds, the modulation's minimum and maximum are not moving, and the modulation gives exactly 0 at the level held, worked out by the arithmetic it runs with (`Modulation::gives`), the gate is closed for the chunk; where it adds, the level must also rest at exactly 0 and not be moving. The level then hears 0 times whatever multiplies it. So an option from 0 to 1 shuts its sound when another is chosen, the same option from 1 to 0 shuts it when it is chosen itself, which is how "every option but this one" is written, and either may multiply the level or be added to a level resting at 0.

### 9.2. What stands still

A slot may stand still where it is on no cycle, is not the output, and something is connected to it; the plan lists those whose every connection goes into a sound a gate silences or into another that may, last in the run order first, each with where its connections go. Where a chunk begins, before the voices are let go (`Handover::begin_chunk`):

1. The modules that ask are told the chunk begins (`ModuleSpec::chunked`, `Module::chunk_begins`): the choices turn.
2. Each gate is closed or open.
3. Each slot that may, last in the run order first, stands still for the chunk where every connection from it goes into a sound a closed gate silences or into a slot standing still. Later slots are settled first, so one pass settles all.

A slot standing still takes its inputs as ever, so that the rings it reads stay in step, and is not run: its outputs are 0, which its rings carry on. It holds no voice (`Handover::holds`). A module standing still is told of notes, voices ended, and rests as any is; it does not move otherwise. When it is heard again it forgets what it held (`Module::forget`), which for a module of voices is what each voice forgets when it is let go (`Voice::ended`): a reverb chosen again starts from silence, as a pedal switched on does, and its tail from before is not heard. A new plan begins with nothing standing still, and a module carried into it that stood still forgets likewise.

Standing still changes what a module holds, so the samples are not those of a patch run whole; they are the same whatever the blocks, among shards, and as the reference, which finds the gates and what stands still afresh (testing/src/reference.rs). What is heard is the same to the bit while nothing changes: an option standing still sounds as its modules muted.

### 9.3. What it costs

Nothing for a patch with no gates: no slot may stand still, and only the choices are told where chunks begin. With gates, a pass over the slots that may and the gates once a chunk. Whatever stands still costs the taking of its inputs.

## 10. Tests

* testing/tests/scheduler.rs: any random patch, whatever is played, gives the same bits in blocks of any size and the same bits as the reference; a patch with a cycle likewise.
* testing/tests/taps.rs: a tapped output nothing is connected to is written, the same bits as connected (it fails with taps left unmarked).
* testing/tests/latency.rs: a late path and a straight one cancel to exact silence for delays of 0 to 1000 samples, and again after an edit that changes the latency; a patch late without saying so does not cancel; a parameter is held back as sound is; the output is as late as the engine says; a late module on a cycle makes the cycle longer and the output no later.
* testing/tests/shards.rs: random patches and playing split among 2 to 8 shards on threads of their own, random edits while playing, and every stress patch split eight ways, all to the bit; the host's threads asked only where two shards have voices.
* engine/src/plan.rs's own: Tarjan on a chain and a cycle, a chain of 200,000 not overflowing the stack, the order within a group.
* The deliberate breakages each caught: cycles run a span at a time, no padding, sums made in the opposite order, voices added in the order of their shards, shards' modules built with their own numbers.
* testing/tests/standing.rs: an option not chosen stands still, wired as its own option multiplying, another option from 1 to 0 multiplying, or its own added to an amplitude resting at 0; its filter alone as its gain is heard, and sounds to the bit as its modules muted; a modulation whose minimum rests anywhere but 0 silences nothing, nor an option added to a level resting above 0 or added to beside something else; a choice moved while notes play, inside chunks and across them, the same bits in blocks of 1 to 4096, among 2 and 5 shards, threaded and in turn, and as the reference; a delay's echo turned off as it plays and on again with nothing played since gives nothing of what its line held. The random patches have gains whose amplitude an option multiplies, often fed by an oscillator of their own, so that about an eighth of them have something standing still, held to the reference and the shards with everything else. Deliberate breakages caught: every gate taken as closed; a global module heard again not told to forget; an added level's rest not asked; another connection adding to it not counted.
* testing/tests/forgetting.rs: every kind that takes sound in, run on a rough noise, told to forget, and given silence, gives what one built afresh gives, to the bit.

## 11. Open

* A cycle through a delay could run a chunk at a time: a delay promising a chunk of latency could stand for the cycle's delayed connection, so that loops of one's own are cheap.
* A per-sample way in for a module on a cycle, tighter than the general step, would take most of what a cycle still costs.
* A modulation could be fused into the input it feeds, saving a module and a buffer for each; the reference would keep it honest.
* `steady` compares a whole span; a port known constant from the plan would not need to. Measured under 1 percent for the map's 32 ports, so not done. The engine now knows, for every input of a pure module, whether it stands still (section 5.4), and could tell any module so.
* A module that is not pure is run whole even where it hears nothing new; one whose state settles, an envelope at its sustain, a filter of silence, could say so.
* A module hears which of its outputs anything hears (section 8); the supertap and the copies use it. Other modules with costly outputs nothing hears, and coefficients worked out every sample from inputs at rest, where `steady` would do, are yet to be gone through.
