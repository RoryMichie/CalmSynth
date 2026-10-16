# Multiband compressor

## 1. What it is

OTT's way of working, with as many bands as the band splitter: the sound, raised by the input gain, is split as the splitter splits it, and each band is compressed down above its threshold and up below its upward threshold by the compressor's curves, raised by its own gain, and the bands added up again. Its rests, three bands, are fitted to OTT at its defaults. Heavy multiband compression of this kind is also the cure for a wavetable resampled over and over until it is tinny. Short name "multiband".

Unlike the compressor, which smooths its gain, each band follows its level and reads its gain from the curves there, as OTT was measured to: a note out of silence is raised only while its level is rising, for a few milliseconds, and a level that falls is recovered from in a straight line in dB.

Code: engine/src/modules/multiband.rs (Multiband), over the splitter's Splitting (engine/src/modules/filters/splitter.rs, dsp/src/crossover.rs), the compressor's curves (engine/src/modules/dynamics.rs), and dsp/src/hilbert.rs.

## 2. Ports and settings

Shared inputs:

* **audio** in, stereo.
* **input gain**, dB, adds. Default 0.
* **output gain**, dB, adds. Default 0.
* **depth**, adds, 0 to 1. Default 1. Mixes each compressed band with itself as it was: at 0 the bands add up to what the split adds up to.
* **time**, multiplies, at least 0. Default 1. Multiplies every band's attack and release, as OTT's time knob.
* **downward**, adds. Default 1. How much of the downward curve is used, as OTT's knob.
* **upward**, adds. Default 1. Likewise for the upward curve.
* **upward limit**, dB, adds. Default 36. Its automation reaches 0 to 60.
* **knee**, dB, adds, at least 0. Default 12.

Then band by band, each under the category "band k", so that a band added or taken away is ports at the end:

* **band k from**, Hz, adds, for every band but the first: where the band begins.
* **band k threshold**, dB; **band k ratio**, at least 1; **band k upward threshold**, dB; **band k upward ratio**, at least 1; **band k attack** and **band k release**, seconds to go 60 dB of the way; **band k gain**, dB, on what is compressed.

The rests of the three bands, fitted to OTT:

* band 1, from 0 Hz: threshold -38.5 dB, ratio 44, upward threshold -45.9 dB, upward ratio 3.7, attack 0.0025 s, release 0.3 s, gain 14.7 dB.
* band 2, from 88 Hz: -33.3, 56, -49.2, 11.2, 0.028, 0.33, 9.0.
* band 3, from 2500 Hz: -39.3, 39, -44.6, 4.3, 0.034, 0.16, 13.8.

Out: **audio**, stereo.

Settings:

* **bands**, 2 to 1024, default 3. A band added begins two octaves above the one below (from at least 250 Hz, at most 20 kHz) and takes that band's rests. Fewer bands are refused while a connection uses a port that would go.
* **sum**, as the splitter's: exact, Linkwitz-Riley, or linear phase. Default Linkwitz-Riley.
* **latency**, seconds, offered with linear phase only, as the splitter's. Declared to the plan, which pads the rest of the patch by it; the other sums have none.

It follows what feeds it. A patch saved by the first design, whose ratio, upward ratio, attack, and release were shared, gives each band those values on loading (patchfile), and loses a connection to one.

## 3. How it works

Per sample, after splitting each channel into bands:

```
for each band:
    size     = max over the sides of amplitude(side)
    amplitude(s) = max(sqrt(i^2 + q^2), |s|)          i, q the Hilbert transformer's quadrature pair
    followed = size + (followed - size) * c             the follower: attack rising, release falling, each times `time`
    level    = dB(max(followed, size * 0.1778))         never more than 15 dB under the size as it is
    change   = upward * raised(level, Tu, Ru, knee, limit) - downward * (level - compressed(level, T, R, knee))
    scale    = (1 - depth) + depth * 10^((gain + change) / 20)
    sum     += band * scale
out = sum * 10^(output gain / 20)
```

compressed and raised are the compressor's curves (docs/modules/effects/compressor.md, section 3). Decibels are worked by log2 and exp2, cheaper than log10 and powf.

Why each piece:

* **The amplitude, by a Hilbert transformer.** A sine is read as its amplitude, not its size from moment to moment; followed as its size it read nearer its mean, and the module came out 2 to 4 dB loud.
* **Never less than the size as it is.** The transformer's quadrature twin lags at an onset, so the first samples read as nothing and were raised by the whole limit.
* **Never more than 15 dB under it.** Rising from silence, the follower still left the first half millisecond 10 to 15 dB over OTT. Of 6, 10, 13, 15, 17, and 20 dB tried, 15 came closest over the first 16 ms of every onset: 1.76 dB on average, where 6 gave 4.06 and 20 gave 2.31.

## 4. Measured

Against two recordings of OTT at its defaults: a saw of the wavetable oscillator (16 voices of unison at random phase, Serum's Basic Shapes at frame 0.1429, C4); and a test signal, for each of 60 Hz, 1 kHz, and 8 kHz a sine climbing from -66 to 0 dB in steps of 6 a second each, then out of a second of silence -30, -6, and -30 dB.

What OTT does: above about -36 dB in, every band is held near -18 dB out (-22 at 8 kHz); below about -42 it is raised 1 dB in 4; at -66 dB in it raises by 28 to 32 dB. A note out of silence is raised by only about 3 dB for some 15 ms at 1 kHz, and a falling level is recovered from in a straight line in dB, about 100 dB a second.

Fitted to the sines alone, the first 60 ms after every change weighed, a followed level came within 0.66 dB of OTT at 1 kHz and 0.73 at 8 kHz, where a smoothed gain came 1.14 and 0.95, unable to have both OTT's edge out of silence and its overshoot on a jump. The module was then fitted as a whole, crossovers included, by rendering the test signal at 44.1 kHz and comparing every band's envelope every 2 ms (the first 60 ms after each change counted three times), by Nelder and Mead's method a band at a time in two rounds: from 3.3, 2.8, and 1.7 dB apart to 0.56, 0.50, and 0.31. The crossovers mattered: a 60 Hz sine is -15 dB in the middle band, which raised it.

On the saw: every harmonic from the 2nd to the 16th within 1.5 dB of OTT's, most within 1, the third octaves within 2 dB; the onset's peak 2 dB further above the body than OTT's. The whole was 3.7 dB under OTT, which may be the level the saw went in at, not known. Following power instead of amplitude was tried for it: no closer in level, and the onsets further, 2.19 dB.

Cost, one voice, Linkwitz-Riley: 3 bands 6.0 ms a second, 41.9 ns a band a sample (9.0 with log10 and powf); 32 bands 52.0 ms, the splitter's allpasses growing as the square of the bands.

## 5. Tests

testing/tests/effects.rs:

* `a_multiband_compressor_of_no_depth_adds_up_to_the_sound`: exact bands, to 1e-5.
* `a_multiband_compressor_holds_a_steady_band_to_the_compressors_curves`: a 200 Hz sine, the curves, the downward and upward amounts, and the input, band, and output gains, to a tenth of a dB.
* `a_multiband_compressor_follows_a_note_out_of_silence_as_ott_does`.
* `a_multiband_compressors_bands_come_and_go_at_the_end_of_its_ports`.

## 6. Open

* OTT's insides are not known; its curves and times here are a fit. The crossovers are taken as Linkwitz-Riley at 88 and 2500 Hz, which may not be OTT's; a sweep through OTT would say.
* No sidechain, and no outputs of each band or its gain change; either could be added.
* Its cost with the Hilbert transformers has not been measured again since they were added.
