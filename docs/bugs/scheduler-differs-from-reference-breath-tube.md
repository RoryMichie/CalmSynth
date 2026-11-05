# A patch with a breath and a tube plays otherwise than the reference scheduler

testing/tests/scheduler.rs, `any_patch_matches_the_reference`, found a random patch the engine plays otherwise than the reference does, from sample 315 of 400: -0.67 where the reference has -5.46, and other runs of it -8.22 against -7.22. Found on 5 November 2026 while testing the rename of kinds to shortnames, and the same on the commit before that rename (052178b8), so it is not the rename's.

## How to make it happen

The case is the last line of testing/tests/scheduler.proptest-regressions, which proptest replays first on every run: `cargo test -p calmsynth-testing --test scheduler any_patch_matches_the_reference`.

Its patch, shrunk, holds a VA oscillator (now basic waves), a pan, note signals, a modulation, a step sequencer, a breath blowing a reed, and a tube, with presses and releases and a tempo change within the 400 samples.

## Cause

Not known. The breath and the tube are a feedback pair (the breath hears the wave the tube sends back), so where the engine and the reference order or delay that loop differently, the two would part; that is the first place to look, not a finding.
