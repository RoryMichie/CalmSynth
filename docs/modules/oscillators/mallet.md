# Mallet

## 1. What it is

A mallet gives one blow for each note: a short pulse of force, as long as the mallet is in touch with what it strikes, to be put into a resonator, a string, or a tube (engine/src/modules/filters/resonator.rs, string.rs, tube.rs). The note's velocity is in the blow of itself, with nothing connected: a softer note is struck more softly and with a softer mallet. A mallet let fall bounces. A gate at its trigger input strikes again. With the felt blow, it feels the string it strikes, through a connection back from the string.

It is per voice, in the oscillators category (there is no category for parts of instruments). Its output is mono, the same on both sides.

## 2. Ports and settings

Setting:

* blow: round (default) or felt. Round is a raised cosine hump; felt is the pulse of a hammer of felt, a hardening spring, which can feel the string.

Inputs (every one is read at the sample a blow begins, and held for that blow):

* amplitude: plain multiplier, rest 1, connections multiply. A blow of amplitude 1 at a hardness of 1000 Hz peaks at full scale.
* hardness: Hz, rest 1000. The blow lasts 1 / hardness, drives what it strikes fully up to about half the hardness, by half (-6 dB) at it, and not at all from twice it (round blow). Felt on a low string is about 250 Hz (4 ms); a hard stick on a bar about 5 kHz (0.2 ms).
* dynamics: dB, 0 to 60, rest 12. How much softer the softest note is than the hardest.
* stiffening: octaves, 0 to 4, rest 1. How much less hard the softest note is, as felt that is not pressed far.
* noise: share of the blow that is noise, 0 to 1 (held there), rest 0. The rasp of felt or click of wood; makes no two blows alike.
* bounce time: seconds, 0 to 1, rest 0 (no bounce). When the first bounce comes after the blow of a note at full velocity.
* bounciness: 0 to 0.95 (held there), rest 0.5. What each bounce keeps of the one before, in strength and in the time to the next.
* trigger: a gate, rest 0. Opening strikes a blow at the velocity of the note being played, and starts its bounces anew.
* string (felt only): audio, what the struck string is doing where it is struck; the left side is heard. Wired from the string's "struck" output; the connection closes a cycle and is delayed by a sample.
* give (felt only): 0 to 4, rest 1. How far the string, where it is struck, moves the felt; 0 is a string that does not move.

## 3. How it works

dsp/src/mallet.rs (the blow), engine/src/modules/instrument.rs (the module).

### 3.1. A blow

A blow begins at the note's first sample, or where the trigger opens. From the note's velocity v (0 to 1) and the share s of the note's blow it is (1 for the note's own blow, less for a bounce):

```
softer   = gain_from_dB(-dynamics * (1 - v))
duller   = stiffening * (1 - v * s)                  octaves
hard     = hardness * 2^(-duller)
length   = clamp(rate / max(hard, 2), 2, rate / 2)   samples in touch
height   = (rate / length) / 1000
peak     = amplitude * softer * s * height
```

The height makes the blow's area the same however hard it is, so a harder mallet rings the low modes of what it strikes as loud and only adds brightness above. (The other choice, equal energy, would quieten the low modes 3 dB for each octave harder.) A blow begun while another is being given takes its place.

Round blow, read at the middle of each sample so it is symmetric:

```
along = (n + 0.5) / length
pulse = 0.5 - 0.5 cos(2 pi along)
out   = peak * pulse * ((1 - noise) + noise * sqrt(3) * r)
```

where r is a uniform draw from -1 to 1 from the voice's own random stream, one for each sample of a blow whether noise is used or not, so that the noise input does not move where the voice is in its stream. sqrt(3) * r has a root mean square of 1, so noise is as loud as the pulse it replaces, under the same hump.

The hump's spectrum is level to about half of 1 / length, 6 dB down at it, nothing at twice it, and falls at 18 dB an octave beyond.

### 3.2. The felt blow

Felt is a hardening spring: force = K c^p with p = 2.5, c the compression. The blow is a mass on that spring:

```
M c'' = -K c^p,   c(0) = 0,   c'(0) = v0
```

The equation with K = M = v0 = 1 is integrated once per program (leapfrog, dt = 1e-4) for its contact time T_p and peak force f_p. A blow scales it so that, against a string that does not move, it lasts `length` and peaks at `peak`:

```
beta = T_p / length
K = peak / f_p,   M = K / beta^2,   v0 = beta
```

Each sample is taken in 4 steps:

```
compression = position - give * string
force = compression > 0 ? K * compression^2.5 : 0
velocity -= force / M * dt
position += velocity * dt
```

The blow ends when the compression is back to nothing with the hammer going away, or after 4 contact lengths, so a string moving away cannot hold it for ever. Noise is applied as for the round blow.

The felt pulse rises steeply and peaks sharply; its spectrum falls at nearer 12 dB an octave above the hardness, where a real treble's second and third partials are. A string that gives way under the hammer lengthens and softens the blow; one coming back at it shortens and hardens it. In the treble the string's returning wave arrives several times within one contact and chops the force into bumps that reach far above the hump's corner, as a real hammer's does.

The instrument kit uses a further form, the hammer and string as two bodies (`Blow::next_against`); the mallet module uses the form above. docs/modules/kits/instrument-kit.md has the kit's.

### 3.3. Bounces

A ball's bounces, from one number. With bounce time t and bounciness k (held to 0.95):

```
gap   = t * v * rate                 samples to the first bounce (sooner for a softer note, as from a lower drop)
share = k
each bounce: strike with that share; gap *= k; share *= k
```

Bounces stop when one would be under a thousandth of the note's blow, or would come before the blow before it was over. No bounces are set if the first gap is not longer than the blow. A bounce is struck with `share` in both the peak and the stiffening, so later bounces are softer and duller.

### 3.4. The voice

The mallet holds its voice while a blow is pending or being given or a bounce is still to come, so a tapped key bounces on. A voice let go forgets its blow and its bounces.

## 4. Measured

* patches/marimba.calmsynth, a mallet into a resonator with modes at 1, 4, and 10: at A3, 220.00 Hz, fourth harmonic 12 dB down, tenth 62.
* patches/electric piano.calmsynth, a hammer into a tine into a pickup; its hammer's hardness follows the key, 300 Hz at the bottom to 3000 at the top, stiffening 0.6 octaves.

## 5. Tests

* dsp/src/mallet.rs: a blow lasts its contact and peaks at full scale at 1000 Hz, symmetric; the same area at any hardness; 6 dB down at the hardness and next to nothing at twice it; noise under the same hump at about the same power; the felt blow lasts its contact, peaks at its height, and is sharper (five times more at twice the hardness); the felt blow feels the string (giving lengthens and softens, pushing shortens and hardens, running away still ends); out-of-range inputs held finite.
* testing/tests/instrument.rs: one blow a note, 48 samples at full velocity, 68 and 6 dB softer at half velocity, and alike for every velocity with dynamics and stiffening at 0; bounces at 100, 4900, 7300, 8500, ... samples each half the last, sooner for a softer note, and the voice held until the last; a gate at the trigger strikes and noise makes no two blows alike; a felt hammer fed back from a string at C7 has its second partial over 3 dB stronger than one with no give, and the cycle matches the reference scheduler bit for bit.

## 6. Open

* Bounces take one number for both strength and time; Pianoteq has four, and more could be given if one is not enough.
