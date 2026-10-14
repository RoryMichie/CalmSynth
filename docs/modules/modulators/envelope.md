# Envelope

## 1. What it is

An envelope of attack, decay, sustain, and release, from 0 to 1. It opens when its gate opens, rises through its attack, falls through its decay towards the sustain level, and falls to nothing through its release when its gate closes. Its mode can make it play through once whatever the gate does, or loop while the gate is open. The decay and release are each timed, lasting exactly their time along a curve; exponential, their time a fall of 60 dB; or timed from full, their time a fall from full, of which a shorter fall lasts its share. Code: `Envelope` in engine/src/modules.rs; the stages in dsp/src/envelope.rs.

Per voice by default; it may be global or follow (docs/engine/voices.md). A per-voice envelope holds its voice until it comes to rest, so its release is what ends a voice (`Voice::holds`). Short name "env".

## 2. Ports and settings

Inputs:

* gate: a gate (docs/engine/graph.md), resting at 1, what is connected multiplying. The gate the envelope follows is this input open and the key held, together. With nothing connected it follows the key. With a rhythm connected, such as a square LFO, it follows the rhythm while the key is held and closes with the key, so no gate can keep a released voice sounding.
* attack, decay, release: seconds, adding, held to 0 to 60 when heard. A new modulation runs 0 to 0.1; a nudge is 0.01.
* sustain: the level held, 0 to 1, adding. A new modulation runs 0 to 0.25; a nudge is 0.05.
* hold: seconds the level stays at full after the attack before the decay begins, adding, rests at 0 (straight to the decay), held to 0 to 60 when heard. The last input, so that the others keep their numbers. Serum's envelopes have it (docs/cli/import.md).
* attack halfway, decay halfway, release halfway: each stage's curve, as a share from 0 to 1 (section 3.3), 0.5 a straight line, adding. A new modulation runs 0 to 0.25; a nudge is 0.05. The decay and release halfways are in use only while their stage is timed, so the controller and the command line show them only then; the attack's always is.

Outputs, both mono and sound:

* level: 0 to 1.
* end: 1 for the one sample at which the release comes to rest, otherwise 0: a trigger for a one-shot envelope after it.

Settings:

* mode: gated, one-shot, or looping (section 3.1). Default gated.
* retrigger: every note or first note. Default every note (section 3.2).
* retrigger on glide: a switch. On, a note gliding to another key (legato) begins the envelope again as a new note would, whatever retrigger says. Default off.
* decay shape, release shape: timed, exponential, or timed from full (section 3.4). Default timed for both.

A new envelope: attack 0.005 s, decay 0.3 s, sustain 0.7, release 0.3 s, every halfway 0.5. Timed is the default because exponential times, measured as a fall of 60 dB, are routinely taken for a fault by new players: a "0.3 s" exponential release is audible for far less than 0.3 s.

The setting names attack, decay, sustain, and release are still accepted, as the rests of those inputs, so that a patch saved when they were settings loads.

## 3. How it works

### 3.1. Stages and modes

```text
rest -> attack -> decay -> (mode) ...
gated:     decay goes on towards the sustain level until the gate closes
one-shot:  at the decay's end, release; closing the gate is ignored
looping:   at the decay's end, attack again from where the level is, while the gate is open
gate closes (not one-shot): release from wherever the level is
release ends: level 0, rest, end output 1 for that sample
```

The decay's end is its time: for a timed decay, its last sample, at the sustain level; for an exponential one, after its time in samples, when it is 60 dB of the way to the sustain level. In gated mode the decay simply continues.

Every stage lasts at least one sample. An attack always runs from the level where it begins, so opening again partway does not jump.

### 3.2. Gate and retrigger

Each sample: the gate input is heard through a gate (opens at 0.5, closes below 0.45), and `gate = key held and input open`. A rising edge of `gate` opens the envelope (begins the attack). A falling edge closes it (begins the release), except in one-shot mode.

A note beginning on the voice sets a flag to begin again where retrigger says: every note always, first note only for a note played with no key held before it. The flag opens the envelope at the next sample where the gate is open: at once, or when the gate opens. Retrigger matters for a global envelope, which hears every key, and for a voice taken for a new note while its gate is still open; a fresh voice opens on its gate's rising edge regardless. A global envelope's gate is open while any key is held.

### 3.3. Timed stages and their curves

A timed stage's progress p over the fraction x of its time is

```text
p(x) = (e^(k x) - 1) / (e^k - 1)        straight line where |k| < 1e-6
```

The curve is given as the stage's level halfway through, h, a share of the stage's height, held to 1e-40 to 1 - 1e-15 (not a number counts as 0.5), so k reaches about -184 for a stage that falls at once and 69 for one that rises at once; Serum's sharpest decay is k = -180:

```text
rising (attack):            p(1/2) = h            ->  k = 2 ln((1 - h) / h)
falling (decay, release):   1 - p(1/2) = h        ->  k = 2 ln(h / (1 - h))
level = from + (to - from) * p
```

So for a falling stage, h near 1 holds high and falls late; near 0 falls early and trails. For the attack, h near 1 rises early and eases in.

The stage keeps `e^(k x)` by one multiplication a sample in 64 bits, so a timed stage costs what an exponential one does, and counts its samples, so it ends exactly on its last: a timed release at nothing, a timed decay at the sustain level. A timed stage takes its time, curve, and starting level when it begins, so moving a time or halfway mid-stage cannot make the level jump. The decay's target is the sustain as it is now: a sustain moved during a timed decay is followed there, and after the decay a moved sustain is approached as an exponential decay approaches it.

An attack opened again partway continues along its curve from the current level, starting at the progress whose level that is:

```text
x0 = ln(1 + level * (e^k - 1)) / k         (x0 = level when straight)
samples left = round((1 - x0) * attack samples)
```

### 3.4. Timed from full

A stage timed from full is timed (section 3.3), its time that of a fall from full to nothing, as an analog envelope's times are set for a full swing and its rate holds whatever the height. Its samples are taken when it begins:

```text
decay samples   = round(max(T * rate * clamp(level - sustain, 0, 1), 1))
release samples = round(max(T * rate * clamp(level, 0, 1), 1))
```

with `level` where the stage begins. A release from half the level lasts half its time; a decay to a sustain of 0.7 lasts three tenths of it. A patch rebuilding an analog envelope otherwise feeds the level back into the release, a sample late, times the time; that plays the same samples, to the bit, but puts the envelope on a cycle, so it runs a sample at a time, and remakes its shape every sample as its release input moves.

### 3.5. Exponential stages

A time T in seconds is a fall of 60 dB, a factor of 1000, spread evenly over its samples:

```text
c = exp(-ln(1000) / max(T * rate, 1))
decay:   level = sustain + (level - sustain) * c
release: level = level * c, and at rest once level < 1e-4 (80 dB down)
```

### 3.6. Inputs moving

The times, sustain, and halfways are inputs, so they may be modulated, for example velocity on the decay. Each sample the module compares them with what its shape was made from, and remakes the shape where any changed; where all of them stand still through the span, once, at its first sample. Exponential stages take the new coefficients at once; timed stages keep what they began with (section 3.3).

### 3.7. Holding

Gated, in its decay, with no timed run under way, an envelope comes to a level its decay's next step leaves exactly as it is (`Envelope::holding`): its sustain, or a few steps of rounding above or below it, where the distance times the decay rounds away. From there, while its stages and its gate input stand still through the span and no note waits to begin it again, every sample is that one, and the module fills the rest of the span with it (`Envelope::hold` counts the samples on), the same bits as working each out. An envelope held at its sustain, most of what a held chord is, costs a sample a span.

## 4. Tests

* dsp/src/envelope.rs: rest until opened; a straight attack of the length asked; an exponential decay 60 dB of the way in its time; each timed stage at its halfway level halfway through within 1e-4 for several halfways; a straight timed release; a timed release at nothing on its last sample and keeping the time it began with; a timed decay at the sustain on its last sample, then one-shot releasing; a release from full lasting its share of its time from three levels, and a decay from full its share; an attack opened again following its curve.
* testing/tests/envelope.rs: a sustain moved mid-note gone to from where the level is; holding its sustain, through a sustain turned and the release, the same bits in any blocks and as the reference; velocity on the decay giving each note its own; times saved as settings loading as rests; a new envelope's shapes and rests; which halfways are in use; a timed release through the engine and the release halfway bending it; a release timed from full let go at half lasting half its time, and playing what a timed release fed its own level plays, to the bit.
* testing/tests/modulators.rs: one-shot plays attack, decay, and release however short the gate, with the end output 1 at the one sample of rest; gated holds at the sustain; looping attacks again every decay while open.
* testing/tests/logic.rs: the gate input connected straight, not by a modulation; nothing at the gate follows the key; a connected gate followed while the key is held, closing with the key; a retriggering note waiting for its gate to open.
* Random patches include envelopes with timed stages and halfways, so the scheduler, saving, and allocation tests cover them (docs/testing.md).
