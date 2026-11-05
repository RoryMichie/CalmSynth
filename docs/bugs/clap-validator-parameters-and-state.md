# clap-validator fails five checks of the parameters and state

`clap-validator validate build\CalmSynth.clap` fails five checks, alike for the instrument and the effect. Found 6 November 2026, while adding the effect; the instrument alone failed the same five on the commit before (28224cc7), so it came earlier. docs/plugin/clap.md, section 13, says when first run none failed.

## What fails

* `param-set-wrong-namespace`
* `param-conversions`
* `state-reproducibility-basic`, `state-reproducibility-buffered`, and `state-reproducibility-binary`: after the state is saved and reloaded, every free slot of the pool ("unused 1", ID 1073741824, onwards, 1024 of them) reads 0 where the validator had set a random value, "unused 1 - 0.0000 vs 0.9888".

## Cause

Not looked into. The state checks point at the slot pool (docs/plugin/clap.md, section 4.3): a free slot holds no rest or setting, so a value the host sets on it is not part of the patch, and is not saved.
