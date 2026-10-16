# allocation.rs fails now and then inside proptest

testing/tests/allocation.rs failed once in five runs, inside proptest's own float sampler rather than in CalmSynth's code. Not reproduced since. If it comes back, keep the seed proptest prints.
