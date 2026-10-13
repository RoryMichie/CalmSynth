# Wavetable oscillator

## 1. What it is

An oscillator that plays a wavetable, after Vital's: a table of frames, each one cycle, and a frame input choosing where in the table it plays. It has Vital's unison of up to 16 copies, its phase warps and spectral warps, a choice of how the wave between two frames is made, and a sync input with a phase output to feed another's. A new one plays a table of one frame, a sine, named "sine", to be written on in the wavetable editor (docs/controller/wavetable-editor.md). Like the VA oscillator it serves as a sound or, inserted free, as a 2 Hz LFO running free for all voices. Its short name is "WT".

Code: engine/src/modules/wavetable.rs and unison.rs, over dsp/src/wavetable.rs (tables, waves, mipmaps, interpolation), dsp/src/warp.rs (phase warps), dsp/src/spectral.rs (spectral warps), dsp/src/fft.rs. Vital's own code, as read, is in reference/vital-oscillator.md. How tables are made, read from files, and saved is in docs/files/wavetables.md.

## 2. Ports and settings

### 2.1. Pitch, phase, and frame

Settings: table (its name; chosen by file or made in the editor); key tracking (1; as the VA oscillator's, va.md section 2); retrigger (free running, every note, first note, every trigger; every note). Every trigger restarts the voice whenever its trigger input (a gate, resting at 0, used only then) opens, and never for a note (docs/engine/voices.md, section 6.3); the restart is a note's, its phases drawn again and its wave built afresh.

Inputs, each resting where shown, connections adding:

* pitch: semitones, stereo, 0. Used where key tracking is not 0.
* phase: cycles, stereo, 0. Phase modulation.
* frequency: hertz, stereo, 440. Used where key tracking is 0.
* frame: 0 at the first frame to 1 at the last, mono, 0. Held to 0..1.

### 2.2. Unison

Settings, in the category "unison":

* unison: copies, 1 to 16, 1.
* detune curve: Vital's power p, 1.5. 0 spaces the copies' pitches evenly; more bunches them towards the middle.
* random phase: 0 to 1, 0. How much of a cycle each copy's phase is drawn from at a note's start; only where the note retriggers the wave.
* random seed: by note (each voice's own series, going on note after note) or by time (the voice's seed mixed with the sample the note begins at and with the engine's time seed, which a plugin draws from the clock as it starts and each resample draws afresh, so a pre-roll, a session, or a resample changes the draws; a time seed of 0, a rendering's where none is given, adds nothing). By time, as Serum draws a unison's phases afresh at every note and every resample; a patch saved before the choice existed loads by note, as it played. By note, every resample of a patch draws the same phases, so a table resampled over and over is multiplied pass after pass by the same sum of copies at each harmonic: a square of 8 copies 0.04 semitones out under a falling 2-bar ramp, resampled five times, had its fundamental 20 dB up and its third harmonic 8 dB down against the fifth to fifteenth, the study's 38 dB between them. By time, over four sets of seeds, the fundamental wandered from 3 to 19 dB down by the fifth pass and the third from 12 down to 5 up, with no direction shared but the fundamental's fall, which a random sum's mean in dB being below its mean power gives every low harmonic.
* seed: 0 to 1,000,000, whole, XORed into each voice's series turned 32 bits, so another seed draws other phases and 0 those there were before seeds. 0.
* spread mode: sides (Vital's, which is Serum's too: Serum's copies go in pairs panned hard to alternate sides, measured) or spaced; section 3.4. Sides.
* blend law: even (Vital's, one power shared at every blend) or rising (Serum's, louder as the blend rises), how the blend sets the copies' levels; section 3.4. Even.
* detune law: how the copies are placed in pitch: by the detune curve (Vital's), or super, towards the middle, towards the edges, or scattered (Serum's super, exp, inv, and random); section 3.4. By the detune curve. The options are named for what they do and the description says whose each is.
* spread law: where the warp spread and frame spread move the copies: by place, or Serum's; section 3.10. By place.

Inputs, mono: detune (semitones from the note to the outermost copies, 0 to 12, rests at 0.2); blend (0, the middle pair alone, to 1, the rest alone; 0.8); spread (0, both channels the same, to 1; 1); frame spread (-1 to 1, rests at 0; how far the copies' frames move from the frame, used only with the audio-rate crossfade and more than one copy; section 3.10).

### 2.3. Warps

* warp mode (category "warp"): none, sync, formant, quantize, bend, squeeze, pulse width, and Serum's, half curves, midpoint, mirror, front pulse, steps, flip, sync at start, sync tapered, sync windowed, remap once, remap twice, remap three times, remap four times (section 3.11). Inputs warp (the amount, 0 to 1), warp phase (cycles, where the warp sits), and warp spread (-1 to 1, rests at 0; how far the copies' amounts move from the warp, used with a warp and more than one copy; section 3.10). Choosing a mode sets the warp input's rest to the mode's neutral amount, where it leaves the phase as it is.
* spectral warp mode (category "spectral warp"): none, vocode, formant scale, harmonic stretch, inharmonic stretch, smear, random amplitudes, low pass, high pass, phase disperse, skew. Input spectral warp (0 to 1), its rest set to the mode's neutral amount when chosen.

### 2.4. Quality and interpolation

* quality: how finely the number of harmonics a wave keeps follows the pitch. Exact, sixteenth octave steps, eighth octave steps (to begin with), quarter octave steps, or aliased (every harmonic the table has, whatever the pitch, folding back).
* interpolation: how the wave between two frames is made. Crossfade (to begin with), audio-rate crossfade, smoothed step, instant step, spectral, sweep (section 3.3), or audio-rate step, the nearest frame read from the mipmaps as the audio-rate crossfade reads them, rounded as the instant step rounds, so that the frame spread may give each copy a frame of its own (section 3.10). The audio-rate crossfade reads the table's mipmaps sample by sample (section 3.8), so the frame may move at any speed; with it the spectral warp does nothing, and its input is shown as not used. Crossfade begins because Serum and Vital play a table so, and a table resampled over and over through its own oscillator takes its sound from it: the crossfade between frames whose harmonics' phases differ hollows those harmonics, which loses a resampled table about a dB at the top each pass as Serum's does, and which a chain in the resample (a compressor, a clipper) is there to make up. Spectral never hollows a harmonic whose phase differs from frame to frame: on a hypergrowl's table, crossfade measured about 1 dB duller above 3 kHz than spectral, for a tenth less of a ten-copy oscillator's cost. A patch saved before the choice existed loads as crossfade, as it played; one saved spectral, as new oscillators were for a while, loads spectral. Sweep has an input, sweep, -1 to 1, resting at 0.5, used only in that mode.
* rebuild time: milliseconds, any number above 0, 3 to begin with, which follows a frame or spectral warp moved at up to about 67 Hz cleanly, for about twice the building of 7, the time before; a patch saved before the setting existed loads at 7, as it played. How often a wave is looked at and how long the fade to a new one takes (section 3.1). It has no lower bound: a time shorter than a sample is a sample. In the audio-rate crossfade it is only how quickly the level of the mipmaps follows the pitch.

### 2.5. Sync

* sync: off, hard, reverse, or window. Off to begin with.
* sync smoothing: smooth or none; shown only with the sync on. Smooth.
* Input sync: mono, taken straight (never through a modulation's mapping), used only with the sync on. A rise through 0 resets the wave.
* Input sync window: 0 to 1, resting at 0.5, used only in window mode.

### 2.6. Copy FM

In the category "FM":

* Input copy FM: 16 channels, another wavetable oscillator's copies output and nothing else (section 3.9). Heard as it comes, never through a modulation.
* Input copy FM depth: cycles, resting at 0.25, adds. How far a copy at 1 moves its copy's phase.

### 2.7. Outputs

* audio: stereo.
* phase: stereo, -0.5 to 0.5, rising through 0 at the start of each cycle. The note's own phase, without the unison's detune, with the phase input's offset added, and not delayed. Fed into another's sync input it hard-syncs it.
* copies: 16 channels, each copy's wave alone, before its level and pan (section 3.9). It joins only a copy FM input, and is worked out only where something hears it.

Voicing, by default: per voice with key tracking, global without.

## 3. How it works

### 3.1. Tables and waves

A table is one or more frames of 2048 samples, kept as spectra: bins 0 to 1024 of an unscaled forward transform. It is built once and shared by every module that plays it.

Each voice plays a wave it builds for itself, as Vital does: the spectrum where the frame is (section 3.3), warped (section 3.6), with every harmonic above a limit left out, made into one cycle of 2048 samples by our own inverse transform. The limit is what the fastest lane can play without passing half the sample rate:

```text
fastest   = max(|left hertz|, |right hertz|) / rate * sharpest copy's ratio * warp speed
harmonics = min(floor(0.5 / fastest), 1024)       // 1024 where aliased
with n steps an octave: harmonics rounded down to the nearest floor(2^(k / n)), k = 0 .. 10n
```

The steps are worked by our own exp2 so every machine has the same ones. With 8 steps an octave the highest harmonic kept may be as low as 2^(-1/8) of the limit, 22 kHz in place of 24 at 48 kHz; the saving is that a moving pitch, detune, or sync builds a new wave only when it crosses a step.

A wave is looked at at the note's first sample and then every rebuild time, T, 3 ms to begin with (round(T * rate) samples, at least one), counted in samples from the note's start, from the inputs at that sample, so when it is built does not depend on the host's blocks. After the first, each voice's looks are staggered through T by its number among the patch's voices, so a chord struck at once does not build all its waves in one block: 32 notes of three oscillators had made a worst block of 90 percent of the budget, and with the stagger make 32. A wave is built only if what it is built from has changed: the position to the bit, the number of harmonics, the spectral warp's amount, for vocode the pitch, and for sweep its amount. The first wave since a note is played at once; any after is faded to linearly over the next T (the instant step excepted, section 3.3).

So a moving frame, or spectral warp, is heard as its value at each look joined by straight lines a look late: sampled at R = 1 / T and passed through a first-order hold, whose response is sinc^2(f / R), with sinc(x) = sin(pi x) / (pi x). A movement below R / 2 comes through at sinc^2(f / R) of its depth, with faint images at k R +- f; one above R / 2 folds back to |f - k R|, the nearest. At 3 ms, R is 333.3 Hz: a 200 Hz movement, past R / 2, is heard as a wobble at 133.3 Hz; at 7 ms, R is 142.9 Hz, and it is a wobble at 57.1 Hz. At 1 ms a 200 Hz movement keeps 0.875 of its depth. About R / 5 is the fastest movement that comes through cleanly, 200 / T in hertz for T in milliseconds. Shorter times build more waves, about 6.7 microseconds a voice each.

A built wave keeps, for each of its samples, the four coefficients of the Catmull-Rom cubic from it to the next, as Vital reads its waves:

```text
for each n, with a, b, c, d the samples n-1, n, n+1, n+2 round the cycle:
  c0 = b
  c1 = (c - a) / 2
  c2 = a - 2.5 b + 2c - d / 2
  c3 = (d - a) / 2 + 1.5 (b - c)
read at a phase: index = top 11 bits, t = next 24 bits as 0..1
  out = ((c3 t + c2) t + c1) t + c0
```

A read is one 16-byte load and three steps of Horner's rule. `read_many` reads eight phases side by side.

### 3.2. Phases

Phases are the VA oscillator's 64-bit ones (va.md, section 3). Each copy is a pair of lanes, one left and one right; a left lane follows the left channel of the pitch and phase, a right lane the right. Every lane's step is worked out again only when the pitch, detune, or direction changes. One copy whose two channels hear alike is made once and copied.

### 3.3. Between frames

```text
along = frame * (frames - 1); below = floor(along); share = along - below
crossfade:      bin = lerp(below's, above's, share)         // the two waves crossfaded
audio-rate crossfade: the same, by the frame at each sample, from the mipmaps (section 3.8)
smoothed step:  the nearer frame, faded to over the rebuild time any new wave is
instant step:   the nearer frame; a new wave is looked at the sample the nearest frame changes,
                and played with no fade (it clicks where the frames differ, as it should)
spectral:       size = lerp(|a|, |b|, share); angle turned from a's to b's the shorter way,
                by share of atan2(cross(a, b), dot(a, b)); bins 0 and 1024, which are real,
                crossfaded. No harmonic both frames have dips between them.
sweep (s):      harmonic k (k >= 2) starts at |s| * (s >= 0 ? log2(k) / 10 : 1 - log2(k) / 10)
                of the way and takes 1 - |s| of it:
                bin = lerp(a, b, clamp((share - starts) / max(1 - |s|, 1e-6), 0, 1))
                above 0 the low harmonics go over first, as a filter opening into the next frame;
                below 0 the high; 0 is the crossfade; 1 or -1 steps each harmonic at its own point.
```

The interpolation applies wherever the table is read, the skew warp's reads included.

### 3.4. Unison

Vital's formulas (reference/vital-oscillator.md, section 5). The copies go in P = ceil(copies / 2) pairs; with an odd number, pair 0 is the middle copy at no detune, its two lanes given the same starting phase.

```text
bump  = 1 if copies even, else 0
t_p   = (2p + bump) / max(1, copies - 1)                     // pair p, 0 .. P-1
t'_p  = (e^(power t_p) - 1) / (e^power - 1)                  // t_p itself where |power| < 0.005
up_p  = 2^(t'_p * detune / 12)
pair p even: left lane at 1 / up_p, right at up_p; pair p odd: the reverse

gains, more than two copies, blend b held to 0..1:
  c = 1 - 0.6 b
  d = 0.6 (1 - (1 - b)^2)
  g = 1 / sqrt(c^2 + d^2 (P - 1))
  pair 0's lanes at g c, the rest at g d
two copies or fewer: every lane at 1
```

Under the rising blend law or any of Serum's detune laws, the sides go Serum's way instead, from the outermost pair in: pair P - 1's sharp lane on the left, pair P - 2's flat lane, and so on, alternating. Measured on Serum's renders with a wavetable of one harmonic, its spread full and its pan hard left, in each of its four detune modes at 2 to 8 copies; with two copies the sharp copy is on the left.

Serum's blend law, the option rising, read from Serum's code and copied from the running plugin (reference/serum-unison.md): each copy's gain in each channel, with w the blend squared and s the spread,

```text
whole  = 0.5 * 10^(-copies / 80)                          // a quarter of a dB less a copy
middle = whole * 0.95795 (0.99785 - 0.55366 w)
rest   = whole * 0.95795 (0.04437 + 1.2841 w - 0.73764 w^2)
two copies: each whole * 0.67817; one: as it is
a copy to the right by s: (1 + s)(1 + 0.26109 s) in its side, (1 - s)(1 - 0.26109 s) in the other
```

The middle is the middle copy where the copies are odd, which is not panned: its two lanes, one wave, are divided by the pan's sum, so that it is whole in each channel at its gain, as a lone copy is. Where even, the inner pair is the middle and is panned as the rest. Serum's pan is not of equal power: at no spread a copy is whole in both channels, and at full 2.52 times in its own; it is used with the spread mode sides. On one wavetable at a detune of 0.3, 2 to 9 copies come within 0.0 to 0.5 dB of Serum's level at spreads of 0, a half, and full and blends of 0 and full.

Serum's detune laws, measured from the copies of a sine apart in Serum's spectrum at full detune, place pair p's lanes at t = (2p + bump) / (copies - 1) of the way out, bent, the left flat and the right sharp for an even pair and the other way for an odd, as Vital's: Serum's linear is t, Vital's curve at 0; super tan(t) / tan(1) ("super"); exp t^2 ("towards the middle"); inv sin(pi t / 2) ("towards the edges"), each within half a cent. Random is "scattered". Serum's random places every lane at a share of its own, the same at every note and render but different for each number of copies, a table of the 15 counts measured (engine/src/modules/wavetable.rs, `SERUM_RANDOM`); the middle pair of an even number is the pair Serum's blend treats as the middle. With a detune law other than Vital's the detune curve is not used. Every law imported comes within 0.02 to 0.24 dB heard of Serum at 4, 7, and 16 copies.

So Serum keeps no power: its unison grows louder with the blend and falls a quarter of a dB a copy. Made so, an imported unison of two to seven copies is within 0.1 LU of Serum's at every blend measured (docs/cli/import.md).

Spread, mode sides: each lane is hard on its side, and the two summed channels are then narrowed together:

```text
x = (1 + spread) / 2
left'  = left sin(pi x / 2) + right cos(pi x / 2)
right' = right sin(pi x / 2) + left cos(pi x / 2)
```

so 1 leaves them as they are (exactly, not by cos(pi / 2) in floating point) and 0 makes both the same. Spaced, from four copies up: the copies are spaced evenly across the field, the most detuned outermost, each pair's lanes panned by equal power to its own place w:

```text
w_p = (2p + 1) / (copies - 1)    for an even number of copies
w_p = 2p / (copies - 1)          for an odd number, but w_0 = 1 for the middle copy
each lane: stays on its side at sin(pi (1 + spread w_p) / 4), crosses at cos(pi (1 + spread w_p) / 4)
```

which is the sides' own spread applied pair by pair, so at a spread of 0 the two modes agree to within rounding, and up to three copies they are the same and are worked as sides, which costs less. The middle copy keeps the whole spread, as with sides: it is two lanes alike but for the stereo of the pitch and phase. The detune curve bunches pitches, not places. Spaced costs one more multiply and add a lane a sample, and only where some lane crosses. The reason for spaced: a copy between the sides need not choose one channel of a stereo pitch or phase.

At a note that retriggers, each lane's phase is drawn uniformly within half the random phase of a cycle either way (the middle copy once for both lanes); the draws come from the voice's seeded stream (engine/src/modules/random.rs), so they are the same whatever the host's blocks.

All the copies play one wave, built for the sharpest of them, so none folds back; Vital builds for the middle and its sharpest copies may fold a little. With four lanes or more they are read eight at a time, the last group filled with lanes at no gain.

### 3.5. Phase warps

Vital's phase distortions (reference/vital-oscillator.md, section 4.1), applied to each lane's phase before the wave is read: each gives where to read and how loud. u is the phase as 0..1, s as -0.5..0.5, d the warp phase, a the amount held to 0..1.

```text
sync:        m = 2^(8a - 4)  (1/16 to 16, 1 at a half);  read at frac(m (u - 0.5) + 0.5) + d
formant:     as sync, loudness sin(pi u), so each restart is at silence
quantize:    q = 2^(0.85 * 32 (1 - a)^3 + 1);  read at (round(s q + d) - d) / q
             (about 2^28 steps at a = 0, none to hear; 2 steps at a = 1)
bend:        o = 2(a - a^2); x = s(at - d) + 0.5
             read at x^3 + (3a + o)(x^2 - x^3) + (3a - o)(x - 2x^2 + x^3) - 0.5, plus d
             (towards the cycle's end at 0, straight at a half, towards its start at 1)
squeeze:     k = 0.05 + 1.9a; f = s(at - d)
             |f| <= k / 4:  |f| / k;   else 0.5 - (0.5 - |f|) / (2 - k);  sign of f, plus d
pulse width: v = s / (1 - a); |v| >= 0.5: silence; else read at v + d
             (the whole wave in the middle 1 - a of the cycle, round its start)
neutral amounts: none, quantize, pulse width 0; sync, formant, bend, squeeze 0.5
```

Serum's phase warps, as its code has them (reference/serum-warps.md), p the phase as 0..1 less d, and d added back after:

```text
half curves: x = 2p, k = 1 - 1/a below a half;  x = 2(p - 0.5), k = 1 - 1/(1 - a), plus 0.5, above;
             read at 0.5 x / (x + k (x - 1))          (Serum's Bend +, Bend -, Bend +/-)
midpoint:    p < a: p / 2a;  else 0.5 + 0.5 (p - a) / (1 - a)      (Serum's Asym)
mirror:      v = 2 min(p, 1 - p), then midpoint of v               (forwards, then backwards)
front pulse: p < 1 - a: p / (1 - a);  else 0, the wave's start held  (Serum's PWM)
steps:       n = 1022 (1 - a) + 2;  read at floor(n p + 0.5) / n     (Serum's quantize)
flip:        b = 2a;  turned upside down where p < b (b < 1) or p > b - 1 (b >= 1); read at p
neutral amounts: front pulse, steps (1024 steps), flip 0; half curves, midpoint 0.5; mirror always folds
```

Sync and formant play the wave up to m times faster than the phase goes, so the harmonics kept are divided by m (the warp's speed); the other warps have corners of their own that no band limit removes. Vital's FM and RM warps are not here: a modulation into the phase input is FM, and a multiplying connection RM. Our arithmetic is double precision, so quantize at small amounts steps more finely than Vital's.

### 3.6. Spectral warps

Vital's spectral morphs (reference/vital-oscillator.md, section 4.2), done to the spectrum when a wave is built, with the amount at that sample; the fade to the next wave smooths changes. X[h] is the table's spectrum at the frame, a the amount held to 0..1, and nothing is written above the voice's limit. A value put at a fractional bin d is shared between the bins either side.

```text
vocode:            s = 2^(1 - 2a) * voice hertz / (88200 / 2048)
formant scale:     s = 2^(2 - 4a)
  both:            out[h] = s * lerp(X[k], X[k + 2], (h s - k) / 2), k the bin of h's evenness at or
                   below h s; vocode keeps formants fixed in hertz as the pitch moves, an octave
                   either way; formant scale moves them two octaves either way, with the pitch
harmonic stretch:  X[h] put at (h - 1) 2^(8a - 4) + 1
inharmonic stretch: X[h] put at (h - 1) 2^((24a - 12) log2(h) / 10) + 1
smear:             S = 1 - (1 - a)^3; two chains, even and odd harmonics; along each,
                   level = |X[h]| + (level - |X[h]|) S, in X[h]'s direction (or the chain's last
                   where X[h] is nothing); after each odd harmonic both levels times (i + 0.25) / i,
                   i = h / 2. At a = 1 it is silence, as in Vital.
random amplitudes: r = 15a, stage = min(floor r, 14); gain(stage, h) = (1 + r) max(0, 1 - r - r rand(stage, h));
                   out[h] = X[h] * lerp(gain(stage), gain(stage + 1), frac r), level held to 1024;
                   larger amounts keep fewer, louder harmonics
low pass:          cut = 2^(10a) + 1; harmonics below floor(cut) kept, the one at it scaled by frac(cut)
high pass:         cut = 2^(10a) * 1026 / 1025; harmonics below it gone, the one at it scaled by 1 - frac(cut)
phase disperse:    p = 0.05 (1 - 2a); harmonic h turned by p ((h - 24)^2 - 23^2) radians,
                   by recurrence in double precision (a chirp about the 24th; the fundamental stays)
skew:              harmonic h read from position + 16 a^2 log2(h) / 11 of the table, folded back at its ends
neutral amounts:   none, smear, random amplitudes, high pass, skew 0; low pass 1; the rest 0.5
```

High pass at 0 still takes off the constant and a thousandth of the first harmonic. rand(stage, h) is a fixed hash, the same every time. Where these differ from Vital: nothing is put above the harmonics the pitch allows (Vital, at twice the host's rate, puts some an octave above); nothing is read or written past the spectrum's end, which Vital's inharmonic stretch does; skew's reach is a share of the table's own length, where Vital's always counts 257 frames; random amplitudes draw from a hash of our own, so their detail differs; a harmonic with no level takes its neighbour's direction under smear, which Vital's tables have from their making; and the arithmetic is double precision. Inharmonic stretch at small amounts piles harmonics on one another and comes out louder (1.63 in the example where the others stay under 1).

### 3.7. Sync

A rise through 0 at the sync input, before <= 0 < now, falls f = before / (before - now) of the way between the two samples. The reset is put the same share of the way between this sample and the next, a sample late, so this sample is the one before the reset and can still be smoothed, and the sound itself is not late. After the first reset a hard-synced wave depends only on when the resets fall, so this sounds as delaying the sound by a sample would; the resets land 21 microseconds late at 48 kHz.

* hard: every lane goes back to where it started with its note, random phase kept, so a reset unison stays as thick as its start; all reset together, so their beating stops.
* reverse: every step turns round, so the wave plays backwards until the next rise.
* window: as hard, only where the note's phase at the reset is at least 1 - window through its cycle.

Smoothing, for a jump J and a bend D in the slope per sample summed over the lanes with their gains and spread:

```text
the sample before the reset:  + J (1 - f)^2 / 2 + D (1 - f)^3 / 6     // polyBLEP + polyBLAMP
the sample after:             - J f^2 / 2 + D f^3 / 6
slope at a phase: the wave's difference across 2^-16 of a cycle, times the step
hard: J = wave(start) - wave(then), D = slope(start) - slope(then);  reverse: J = 0, D = -2 slope(then)
```

The bend is smoothed as well as the jump because a band-limited wave is smooth, so its slope changes at a reset nearly as much as its value. The sync input is mono: one signal resets both channels. The loop is compiled four times, with the sync and without, and reading built waves or mipmaps, so an oscillator not synced runs none of the sync's work and each way of reading is its own loop.

### 3.8. Mipmaps and the audio-rate crossfade

The audio-rate crossfade builds no wave. A crossfade is linear in the spectrum, and the inverse transform is linear, so the wave between two frames is the mix of the two frames' waves, each limited to the same harmonics. The mix can then be made at every sample:

```text
along = frame(n) * (frames - 1); below = floor(along); above = min(below + 1, frames - 1)
out(n) = lerp(copy(below, level)(phase), copy(above, level)(phase), along - below)
```

The copies are the table's mipmaps (dsp/src/wavetable.rs, `Mipmaps`), made once for a table, the first time an oscillator is built to play it this way, off the audio thread, and shared by every module that plays it. Each frame has 64 levels: 0 harmonics and then floor(2^(k / 8)) for k = 0 .. 80, the eighth-octave steps of the quality setting. A level of h harmonics is kept in N = 16 h samples, rounded up to a power of two from 16 to 2048, by an inverse transform of N with each bin scaled by N / 2048:

```text
Catmull-Rom's worst error on a sinusoid r of the way to its copy's rate, as a share of its level:
  r = 1/4: 0.116    r = 1/8: 0.0092    r = 1/16: 0.0010    r = 1/32: 0.00012     // about r^3
```

so the highest harmonic of a level up to 128 harmonics is out by about a thousandth (-60 dB) of its own level, and lower ones by less. Above 128 harmonics N stops at 2048 and the copy is the wave a crossfade builds; the top level reads to the bit as the built wave. Each copy is kept padded round, [x(N-1), x(0) .. x(N-1), x(0), x(1)], so a read is four loads in a row and never wraps. The read is the built wave's Catmull-Rom cubic, worked from the four samples at each read. The cubic is linear in its samples, and both frames' copies at one level are as long, so a phase falls at the same index and t in each: the two frames' four samples are mixed first and one cubic is worked from the mix, the mix of the two cubics but for rounding.

```text
mix_k = a_k + (b_k - a_k) share, k = 0 .. 3      // a below's four samples, b above's
out   = cubic(mix, t)
```

That is one cubic in place of two, and the index and t worked out once: about 20 operations a lane in place of 33. A share of 0 reads one frame alone. That is 314 KB a frame: 79 MB for a table of 256 frames, 20 MB for 64, 314 MB for the most, 1024. The module's memory counts the mipmaps, once for each module that plays the table this way.

A look chooses the level, from the same limit as a built wave (section 3.1), rounded down to the levels' steps whatever the quality but aliased, which takes the top level. A new level is faded to over the rebuild time as a new wave is, reading both levels during the fade. The quality's other steps do not apply, and the spectral warp is not done, as the mipmaps hold the table as it is. Phase warps and sync read the mipmaps as they read a wave.

Moving the frame with a sine at f between a frame and silence makes sidebands at f either side of each harmonic, each a quarter of it, with nothing folded back; a crossfade with any rebuild time folds a movement above half its look rate (section 3.1).

### 3.9. Copy FM

Each copy has a rank, its place in pitch among the copies, the flattest 0: the lanes' signed places out (section 3.4), sorted, an odd number's middle copy one copy in its two lanes, ties by lane. It is fixed when the oscillator is built, as the laws place the lanes the same way at any detune. The copies output carries the copy of rank r mod the count in channel r, for r from 0 to 15, so that it is always 16 channels whatever the count; each copy is its wave as read, warped, before its level and pan, at unit amplitude.

Copy FM moves each lane's phase by what arrives in the channel of its copy's rank:

```
phase[lane] += offset(depth * copy_fm[rank(lane)])      cycles, beside the phase input's offset
```

So copy i of the carrier hears copy i mod n of a source of n copies: one source copy moves every copy alike, which with a depth of 1 is the phase input fed the source's sound, to the bit; equal counts pair each copy with the one of the same place, the flattest with the flattest. This is Serum's FM from the other oscillator with unison, measured from the sidebands of sines (docs/cli/import.md, section 2): each detuned copy carries sidebands of its own, at its pitch and its pair's, where every copy heard by the summed copies would carry every pair's.

Where every channel that arrives holds 0 for the span, as with nothing connected, nothing is added; the sync's smoothing estimates its jumps without the copy FM. A connection between two copies ports is carried channel for channel (docs/engine/planning.md, section 5.1); an oscillator's copies into its own copy FM close a cycle, a sample late, and it runs a sample at a time.

### 3.10. Spreading the warp and frame over the copies

Each lane has a weight for the warp spread and one for the frame spread, fixed when the oscillator is built; its warp amount and its frame are the oscillator's moved by the spread times the weight, held to 0..1:

```
amount[lane] = clamp(warp + warp spread * w_warp[lane], 0, 1)
frame[lane]  = clamp(frame + frame spread * w_frame[lane], 0, 1)
```

By place, both weights are the lane's signed place out (section 3.4), from -1 for the flattest to 1 for the sharpest, 0 for a middle copy, so the spread follows the pitch: flat copies one way, sharp the other. Serum's, read from its code (reference/serum-warps.md, section 4), the weights go by the copy's rank r in pitch, the flattest 0 (section 3.9):

```
w_warp(r)  = 0 for r = 0,  else +-2^-ceil(r / 2)          minus for an odd rank
w_frame(r) = 0 for r = 0,  else +-2^-ceil((r + 1) / 2)
```

so the flattest copy keeps the warp and the frame, and the rest alternate either side by halves: Serum's Uni Warp and Uni WTPos, the spread 2u - 1 of their knob u. Serum spreads each copy's knob and maps it by the mode's law; here the amount is spread, the same for a law that is a line.

A lane's warp is worked out when the warp or its spread changes, and the wave is built for the fastest of them, as for the sharpest copy. The frame spread reads each lane's two frames from the mipmaps (section 3.8) as the audio-rate crossfade reads the one frame, one lane at a time rather than eight; a built wave is one frame for every lane, so the frame spread is used only with the audio-rate crossfade and the audio-rate step, and the controller does not show it there. With either spread at 0 the oscillator is the same bits as without them.

### 3.11. The remap curve

The remap warps read the phase through the oscillator's own curve, drawn as an MSEG's points are and made by the same code (engine/src/modules/mseg.rs, `PointSet`): each point a category "remap point n" with inputs start (a place in the wave, 0 to 1), length (a share of the curve's width), and halfway, and settings for its curve, treads, and formula; the setting "remap points", 2 to 256, in the category "warp". Its points and settings are shown while a remap is the warp, and kept whatever it is. Split point and Remove point work on them as on an MSEG's, the curve taken as a oneshot whose last point's length is not used.

The curve R is the points' segments over their width, the lengths of all but the last point added up and made 1, at 1,025 places, each voice's worked out again at the sample a point's value changes, so that it is the same whatever the host's blocks. A remap of n parts reads the wave, at the phase u and x from 0 to 1 within part floor(n u), at

```
b(x) = a R(x) + (1 - a) x                  a the warp's amount
read = b(x)                                 one part, or any but the last of several
read = 1 - b(1 - x)                         the last of two or more, mirrored, so the parts join
```

So a straight curve plays the wave n times a cycle at any amount, as Serum's does; at no amount the curve does nothing but the parts. The warp's speed is n, the wave built for n times its pitch. A point moved every sample works the curve out every sample, a thousand evaluations a voice: a remap point is not for moving at audio rate.

## 4. Differences from Vital

* The wave is built on a grid of samples counted from the note, from the inputs at that sample, where Vital takes the pitch at the end of whatever block the host gave; and staggered by voice (section 3.1).
* No wave is built where nothing it is built from has changed, so a held note on a still frame costs its reading alone.
* Between frames is a straight line bin by bin (or the chosen interpolation), where Vital rounds to the nearest frame and leaves the fade to hide the steps.
* Our own Fourier transform, as the usual crates choose their arithmetic by the processor and so do not promise the same bits on every machine.
* The unison's wave is built for the sharpest copy; the detune is the outermost copies' distance in semitones, where Vital's is a range in cents times its control squared.
* Vital runs at twice the host's rate and limits its waves to a 44.1 or 48 kHz Nyquist, leaving an octave for the sidebands of phase modulation and warps; this runs at the host's rate, so those sidebands fold back unless the host oversamples.

## 5. Measured

* A wave builds in 6.7 microseconds plain, 7 to 17 with a spectral warp.
* The audio-rate wall (the unison wall read from mipmaps, each frame moved at about 200 Hz; docs/engine/performance.md) on the laptop: about 297 percent with every voice held, against the unison wall's 235 to 253 in the same runs, about 1.25 times. Reading each frame's cubic and then mixing the two had made it 331 against 209, 1.6 times. Making the mipmaps of the default table and planning took 28 ms against 10.
* A frame moved at 150 Hz from a sine to silence at 1 kHz: sidebands at 850 and 1150 Hz of 0.25 to a thousandth and nothing at 950 or 1050 by the audio-rate crossfade; rebuilt every 5 ms, 950 and 1050 at 0.25 sinc^2(1/4) = 0.2026 and 850 and 1150 at 0.25 sinc^2(3/4) = 0.0225, each within 1 percent, as section 3.1 predicts.
* Each copy costs about 3.3 ns a sample.
* The plain case, one copy read from a built wave with no sync, warp, remap, or copy FM and its copies not heard, runs by a loop of its own, the same samples to the bit: the detune, blend, spread, and warps brought up to date once a span where they stand still, the pitch only where it moves, the nearest frame of an instant step looked for once where the frame stands still, and the phase output written only where it is heard. Nine such oscillators in each of sixteen voices went from 21.8 to 9.9 percent of a block, about 30 to 14 ns a sample each. Copy FM is looked for only in the channels of the ranks there are, one for a lone copy, where all sixteen were compared.
* Folding from a saw at 2700 Hz hard-synced to 1010 Hz, summed power between its harmonics: below 2 kHz 5.6e-5 raw and 2.0e-7 smoothed (24 dB less); below 12 kHz 3.9e-4 and 4.7e-6; over everything 1.8e-3 and 4.1e-4. A Python model gave the same figures to six places. Reverse sync folds little even raw, 1.6e-7 below 2 kHz; smoothed, 1.0e-7.
* Tried and taken out: smoothing the jump alone by polyBLEP, which took only 3.6 dB off below 2 kHz; smoothing only after the reset and on time, which folded more than none (7.6e-5 below 2 kHz).
* Optimisations kept: the cubics kept per sample, the largest saving (sixteen copies from 48.7 to 33.5 on the stress bench); eight lanes side by side; the sharpest copy found by halves rather than a chain of sixteen maxima; exp2 for eight at once. Tried and taken out: converting doubles to and from 64-bit phases side by side exactly, which made the unison stress patch slower (184 to 210 percent), as the processor converts one double in one instruction. AVX2 (x86-64-v3) gave 5 to 10 percent with the same bits, and is not used, so processors without it still run it.
* docs/engine/performance.md has the stress patches.

## 6. Tests

testing/tests/wavetable.rs: a table of one sine plays as the VA sine does; a saw near half the sample rate folds back almost nothing; sweeping the frame never jumps more than the frames do; a jump in the frame is faded over from the next wave, to the bit; random phases by note are the same whenever the note, by time not; copies not detuned add up by the blend, and by Serum's blend law and pan as read from Serum, its middle copy whole and a lone copy as it is at any spread; detuned copies sound where they should (three copies: the middle in both channels, sharp on the left, flat on the right); no spread makes the channels the same to the bit; spaced copies at their places, the modes the same up to three copies and at no spread, and a synced spaced unison at no spread the synced sides; random phases take copies apart; the sharpest copy folds nothing back; sync at twice plays a sine an octave up and builds its wave for the speed it reads at; pulse width silent between pulses; vocode keeps a formant in hertz; a jump in the spectral warp is heard; eighth-octave quality keeps 98 harmonics where exact keeps 101; smoothed step, instant step, spectral interpolation of a harmonic whose phase turns over (1 halfway, where the crossfade is silent), and the sweep at 1, -1, and 0; aliased keeps a saw's fifth harmonic folded to 23 kHz; the phase output is the ramp to a millionth; hard sync repeats at the leader's 160 samples to 1e-5 and reverse at 320; a window of 0 never syncs and of 1 always does, to the bit; smoothing folds back less, is on time, and changes nothing without a reset; reverse sync is smoothed where it turns; the unison and warps are in their categories; the audio-rate crossfade follows a frame moved at 150 Hz, on a still frame plays as the crossfade does (within 1e-5 at 110 Hz, 2e-4 at 2 kHz), folds back almost nothing at 5 kHz, and does no spectral warp; a frame moved past half the rebuild rate folds back as predicted; a rebuild time of 1 ms follows 200 Hz; and the rebuild time takes any finite time above 0; copy FM from one copy is the phase input fed its sound, to the bit, on one copy or four; equal counts pair the copies, the first sidebands at twice each copy's pitch and nothing at twice the note, and a lone copy hears the flattest; copies join only copy FM, and into themselves are delayed; copy FM is the same in any blocks and as the reference has it (which caught the straight take-up averaging two channels); a frame spread by place plays each copy at its own frame (the flat copy the first frame, the sharp the second), Serum's law keeps the flattest copy's frame and moves the next half the spread, a warp spread by place warps each copy as a lone oscillator at its pitch and amount does, within 2e-3, and the spreads under each law swung by a sine are the same in any blocks and as the reference has it; the audio-rate step plays the nearest frame as the instant step does, within 1e-3; a straight remap twice plays an octave up at any amount and once at no amount is the wave; a flat curve reads one place, and two straight segments of 3 and 1 are one line; a remap point split and removed as an MSEG's, its rests moving with it; a remap with a point swung by a sine the same in any blocks and as the reference has it; and a plain oscillator plays what the whole loop plays, to the bit, still and with its pitch, phase, frame, and detune swung, at the instant step, crossfade, and smoothed step (which caught pitch left unfollowed where the rest stood still).

dsp: wavetable.rs (one sine plays a sine, harmonics above the limit left out, between two frames their mix, the read wraps, a saved table reads back to the bit; the top mipmap reads as the built wave to the bit, each level is the saw to its harmonics within the cubic's error, read and read_many the same and between two frames their mix, and the levels are the eighth-octave steps at 314 KB a frame); warp.rs (each warp straight at its neutral amount, sync reaching sixteen times, formant silent at the restart, quantize to two steps, bend and squeeze on their curves, pulse width silent outside its pulse, the offset moving the warp); spectral.rs (each neutral, nothing above the limit at any amount, low pass cutting where it says, harmonic stretch at twice to the odd bins, smear at 1 silent, phase disperse keeping levels, skew, random amplitudes keeping fewer as the amount grows). It is in the random patches with every warp, the audio-rate crossfade, and rebuild times from 0.2 to 20 ms.

## 7. Open

* Leaving vocode's pitch out of what a wave is built from is not caught by a test: it matters only where the pitch moves too little to change the number of harmonics, and then the stale wave differs in one harmonic's level by under a hundredth.
* A sample-late sound, as a sync smoothing choice, for a sync fed by a gate that must land exactly.
* Not built: Vital's shepard tone; spreading a warp's amount over the unison; a level and pan inside the oscillator; more frames than a table is given (Vital renders 257 from keyframes); a phase output and sync on the VA and FM oscillators.
* The audio-rate crossfade's read works its cubic's coefficients from four samples at every read, where a built wave keeps them. Keeping them for the 32 levels shorter than a frame would take a frame's mipmaps from 314 KB to 489, and help only notes above about 190 Hz, as lower ones read the full-length levels; not worth it as it stands. Not profiled apart from the warps the audio-rate wall also does.
* Audio-rate spectral or sweep interpolation: not linear in the share, so not a mix of copies; a short rebuild time is the way to them, at its cost.
* The mipmaps of a table stay as long as the table, though nothing may play it that way any more.
* Left in cost, largest first: the phase warps worked a lane at a time in doubles; a wave built and faded to at every look while the frame or a spectral warp moves; every lane's step worked out again each sample the detune or pitch moves.
