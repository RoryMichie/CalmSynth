# State and handovers

The plan holds no state (docs/principles.md, section 7). This file is where state is instead, how it passes from plan to plan, and how a rest set while playing reaches the audio thread.

## 1. Two sides

* **The editing side** holds the document and a planner, and may allocate. In the plugin it is behind a lock that the host's main thread and the link to the controller take; the audio thread never does (docs/plugin/clap.md).
* **The audio side** holds the engine, and never allocates, frees, locks, or waits.

What passes from the one to the other is a **handover** (`Handover`, engine/src/plan.rs):

* the plan;
* scratch buffers for it, its own, as nothing is read from a buffer that was not written earlier in the same span (but for constant inputs, docs/engine/planning.md, section 5.3);
* the state of what the edit added: modules built and rings made;
* where the state of everything else is to be found in the handover before (`Carried`);
* where each input rests (section 4).

## 2. Installing

`Engine::install` moves into the new handover the state it carries from the one running (`carry_from`), tells every whole half where its inputs rest (section 5), and gives the old handover back. What the old one still holds by then is the state of what the edit removed; it is dropped on the editing side. A planner therefore belongs to one engine, and every handover it builds must be installed, in the order built.

Notes sounding go on sounding through an install, unless the patch now runs a different number of voices or has gone from poly to mono or back, in which case every note is cut off. From one mono to the other does not cut.

## 3. What carries over

State is of two kinds: the modules themselves, which are boxed and so never move, and the delay rings on connections. Each is built once, when what it belongs to is added, from what its spec says it starts as (a phase offset, a seed), and from then on passes from handover to handover.

* **A module** is carried by its number and its half, `(ModuleId, Half)`, where it has as many voices in each shard as before, the patch runs as many voices, its voicing is unchanged (or there is one shard), and its spec has not been replaced (its generation is unchanged). Otherwise it is built anew, and whatever it held while playing is lost. A setting changed is a replaced spec. A sampler's audio changed is not, where it is taken while playing (section 10).
* **A ring** is carried by what it is known by: the document's connection (`RingKey::Connection`), a connection played past the voice sum with the sum's own connection it follows (`RingKey::Past`), or the hidden link of a module of two halves (`RingKey::Link`); where its channels and voices, its delay, whether it is for every voice, the patch's voices, and what it does about voices are all unchanged. Padding is a ring with a longer delay, so when an edit changes a latency the padding is new and the edit is heard for as long as it takes to fill.
* **Only within a lineage.** The planner keeps the lineage it last planned, and for a document of another lineage carries nothing, modules or rings. A patch loaded from a file is a new document numbered from 0, as the one before was; carried by number, each module of the patch loaded would take up the state of whichever module of the patch before had its number, of whatever kind, and read inputs laid out for another kind.

A module added under a held note joins it: its state is as new, and it hears the note as it is, so a new envelope finds the gate open and begins its attack.

## 4. Rests

Where each input rests is state: kept in the handover beside the modules, place for place with the plan's ports (`Handover::rests`), and carried to the next handover as it is, moving or not, unless the edit set the rest elsewhere, in which case the plan's value is heard at once. The plan's own rest is only where one starts.

A rest set while playing builds no plan. The editing side sets it in the document and sends it to the audio thread in the same queue plans go by, so a plan carries every rest set before it was built and a rest set after it reaches the audio thread after it. The audio thread takes it up at the block's first sample (`Engine::set_rest`), or at its sample as `Played::Rest`, as a macro is, for tests and the renderer.

A rest set moves there in a straight line over 5 ms (`REST_GLIDE_SECONDS`, 240 samples at 48 kHz; at least one), so turning a knob does not click (`module::Rest`):

    heard(k) = from + (to - from) * k / length     for k < length
             = to                                  from k = length on

where k counts samples since it was set. Set again on its way, it sets off from where it is. An input that steps (`Input::steps`, a flow's choice) is heard at its new rest from the next sample, a line of one sample. The engine and the reference both hear it by `Rest::ahead`, so they agree to the bit.

An input that hears its rest and nothing else has its buffers filled for the whole chunk every span while its rest moves, and once more when it has arrived (`settle`), and is otherwise never touched. One that hears more takes its rest a sample at a time only while it moves.

## 5. Rests told to the whole half

`Module::rest_moved(port, value)` tells a body that plays for all voices where one of its module's inputs rests, by the module's own number for the input: when a rest is set while playing, and for every input as a plan begins. It is the target that is told, not the rest on its way, and never what is connected. It exists for the whole half of a module of two halves, which does not hear its voice half's inputs: an instrument kit's sympathetic strings are tuned by its strings' decays, and follow a knob as it is turned. The reference scheduler tells it likewise.

## 6. Buffers and memory

There is one buffer of 32 samples to a channel of a port and a voice, inputs and outputs apart, a shard's for a per-voice module and the audio thread's for a global one. Their layout (`Layout`): for each port in turn, for each channel in turn, one buffer for each voice.

A plan's memory is what its modules declare (`ModuleSpec::memory`, sized for the most any parameter can reach, times the shards for a per-voice module), its rings, and its buffers. testing/tests/allocation.rs holds every kind to what it declares.

## 7. Not a number

Nothing resets a module's state in place but forgetting (docs/engine/planning.md, section 9), which a module is told only when it is heard again after standing still, so a module whose state has become not a number, as a filter after the voice sum fed a runaway feedback does, would give out nothing finite for good: the instance silent until the patch was loaded again, with no word of why. Instead the module is found, told of, and built anew.

* **Found.** After every module's step of a span, the engine looks at the last sample of each buffer of each of its outputs, for each voice sounding (`sound_at`, engine/src/plan.rs). One sample a buffer is enough, as a state that is not a number stays so and shows at once; the cost is a float read a buffer a span. The samples are not touched, so the stream is the same whatever the blocks, and the reference scheduler is not concerned.
* **Told of.** A module so found is given by `Engine::take_unsound`, in room of 64 made with the engine, and tells the player by a reading that reads "not a number" with no numbers (`UNSOUND`). It is told of once, and not again within a second of the stream (`UNSOUND_HOLD_SECONDS`), whether or not it is built anew: the sample it was told of at is kept with its slot (`Handover::unsound_at`) and carried to the next handover for the same module and half even where the module is built anew (`Carried::told`), so one that blows up again at once is not told of every block. One nobody builds anew is told of once a second.
* **Built anew.** `Planner::renew(module)` has the next plan build the module anew, with every ring at its ports, whatever they held: a ring left as it was would feed the new module what the old one gave out, and a one-sample ring on a cycle would poison it again at once. The document is not changed, so the controller is told nothing of the patch. Every module downstream that carried the poison is found in the same block, so one plan cures the chain, rings included; the plugin's link thread (`Shared::renew_unsound`, `Editing::renew`) and the renderers (`calmsynth_render::renew_unsound`) do this after each block. Where the plugin's queue of plans is full, nothing is done, and the engine tells again in a second.

Such a module is hard to make by playing; it has been made only by abusing bugs. What it costs is the one float read a buffer a span, and nothing when every module is sound.

## 8. Tests

* testing/tests/edits.rs: an edit elsewhere in the patch is not heard; an edit to a connection is heard and builds nothing; an edit builds only what it added; what an edit removed is handed back to be dropped; a change of rest is heard and builds nothing; a patch loaded in place of another, with the numbers crossed, keeps nothing of it, to the bit of the same patch on an engine that never had the other; a replaced module is built anew and keeps its name and connections.
* testing/tests/rests.rs: the line to the bit and its arrival; a rest set again on its way; blocks of any size against the reference; a rest on its way carried through a new plan to the bit; an edit's own rest heard at once; inputs a patch lacks left alone. Filling no buffers, carrying no rests, and moving none on are each caught.
* testing/tests/allocation.rs: running and installing never allocate or free, on any random patch, whatever is played, after any run of edits; a module takes the memory it declares, for 1, 5, and 64 voices.
* testing/tests/voices.rs: a module added under a held note joins it; a change in the number of voices cuts every note off.
* Deliberate breakages caught: rings carried whatever their delay, modules rebuilt on every plan, the handover before dropped on the audio side.

* testing/tests/unsound.rs: a saw through a gain that overflows into a low pass: both are found and told of, the readings say so, the filter gives out nothing finite after the gain is mended, and built anew it plays; a module is told of once a second; built anew and unsound again at once it is not told of again; the rings at a module built anew are new, by a cycle through the blown gain that plays on afterwards.

## 9. Open

* Buffers are not shared between ports whose lives do not overlap; sharing would save 128 bytes a buffer.

## 10. A sample taken while playing

A sampler's audio can be put in place of what it is playing with no new plan (Rory, 11 December 2026, for audio edited as it is heard: "otherwise it's going to make all the notes stop whenever there is an edit"). It goes the way a rest set while playing goes (section 4), and for the same reason.

* **The editing side** (`calmsynth_editing::supply_while_playing`) takes a `SupplySample` that is not newly chosen, for a module that has a sample already. The spec makes itself again with the new audio and prepares it (`ModuleSpec::with_sample_playing`; only the sampler answers), and the document takes that spec with the module's generation as it was (`Document::replace_playing`), so no plan builds the module anew, then or after. A sample newly chosen, whose points start again, and a module's first sample, are settings changed as they always were, and a plan.
* **The audio side** is sent the prepared sample in the queue plans and rests go by (`ToAudio::Sample`), and gives it to every body of the module (`Engine::set_sample`, `Module::take_sample`, which a module that wraps another passes on). Each voice of a sampler takes it between blocks: it reads on from the time it was at, which in a sample of another rate is another frame, held within the new sample as its points are held as it plays, so the new sample may be longer or shorter. Its speed and random start are worked out again for the new sample's rate.
* **Nothing is freed on the audio thread.** Every reference a voice held to the sample before is handed back, and the one that was sent after them, in the queue finished plans go back by (`Finished`), which has room for 4096 of them beside the plans; the editing side drops them. Were the editing side to stop emptying it, a reference is kept rather than freed, as a plan is.

A plan built afterwards has the sample from the document, which is the same one, and carries the module as it plays. The patch then has the audio as it was given: it is not told of as a file found changed.

Not yet: a sampler inside a stack or a zone of copies is known to the plan by other numbers than the document's, and is not reached; the granular oscillator, the convolvers and the resynthesis, which hold a sample the same way, are still built anew for a new one; in the controller a sample chosen is newly chosen, and the one asker is a program the controller is built into, by `EmbeddedController.SupplyPlaying` (docs/controller/embedded.md), as Music Editor does for a sample its audio editor has edited; `EmbeddedController.SamplerSamples` lists a patch's samplers for it.

Tested by `a_sample_supplied_while_one_plays_is_read_on_from_where_the_note_was` (testing/tests/sampler.rs: a held note, given another sample part way, is from there on the bits of a patch that had it all along, through a plan built after too) and `a_sample_for_a_sampler_that_plays_one_goes_to_the_audio_thread_with_no_plan` (plugin/src/editing.rs).
