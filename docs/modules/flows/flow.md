# Flow

## 1. What it is

A patch within the patch, played as one module: the modules it holds are inside it, and outside it shows only its controls (control.md). How the patch holds a flow's modules, and the gestures and files of flows, are docs/engine/flows.md. Code: `Flow` in engine/src/modules/flow.rs.

It has no ports and does nothing itself: its modules play as any module of the patch does. Global, and its voicing cannot be changed; it builds a module of no state.

## 2. Ports and settings

* No inputs, no outputs.
* Setting: description, text, what the flow is, as its maker describes it.
* Setting: version, a whole number from 0 to 1,000,000, which its maker counts up; Update flow says the version it came from and the one it goes to.
* Setting: file, text, the flow file it was saved to or inserted from, which Update flow reads again.
* Setting: voicing, as its modules, all voices, or its own voices, default as its modules: whether everything within it plays as its own voicing says; for all voices, global whatever it says (docs/engine/flows.md, section 1); or with voices of its own, a group, whose notes become voices as a note within it says, made when this is chosen (docs/engine/voices.md, section 2.1).

Its settings take no host slot.

## 3. Open

* Nothing.
