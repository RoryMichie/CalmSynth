# Spectral compressor

## 1. What it is

A compressor on each of the thousands of bins of a short-time Fourier transform, downward above a threshold and upward below one, as OTT is on three bands. Each bin's thresholds lie on a curve over frequency; with the curve sloping as pink noise does, heavy compression brings anything toward pink noise. With a sidechain, either the sidechain's spectrum lifts the thresholds, bringing the sound toward that spectrum, or the sidechain's levels are followed instead of the sound's, ducking it bin by bin. Short name "spectral".

Code: engine/src/modules/spectral.rs (SpectralCompressor), over dsp/src/spectral_compressor.rs and dsp/src/fft.rs. Ported from Robbert van der Helm's Spectral Compressor in NIH-plug (plugins/spectral_compressor, GPL-3.0-or-later; CREDITS.md): its compressor bank, threshold curve, ratio rolloff, sidechain modes and channel link, and the settling of its levels; the short-time transform is CalmSynth's own.

## 2. Ports and settings

* **audio** in, stereo.
* **sidechain**, audio in, stereo; used in the sidechain modes.
* **threshold**, dB, adds. Default 0. The curve's level at its centre.
* **centre**, Hz, multiplies. Default 420.
* **slope**, dB an octave, adds. Default -3 (pink noise) in curve mode, 0 in the sidechain modes. Where the slope rests as one mode's rest and the mode changes, it moves to the new mode's rest; a slope moved stays.
* **curve**, dB an octave squared, adds. Default 0.
* **attack** and **release**, seconds to go 60 dB of the way, adds. Default 1 and 2 (NIH-plug's 150 and 300 ms time constants are 1.04 and 2.07 s so).
* **output gain**, dB, adds. Default 0. On the compressed sound.
* **mix**, adds, -1 to 1. Default 1. From 0 to 1 a mix of the sound and the compressed; below 0 the compressed is taken away from the sound, so that -1 leaves only what compressing changed (in sidechain compress mode, the sound at the frequencies where the sidechain is loud).
* **link**, adds, 0 to 1. Default 0.8; used in the sidechain modes. How much of the other side's sidechain each side hears; at 1 both hear the mean.
* Under "upward": **upward from**, Hz, multiplies, default 20: below it nothing is raised, the bins a steady offset spreads into.
* Under "downward" and "upward", each way's **threshold**, dB from the curve, default 0; **ratio**, at least 1, default 2; **rolloff**, 0 to 1, default 0 down and 0.75 up; **knee**, dB, default 6.
* **audio** out, stereo.

Settings:

* **window**, 64 to 32768 samples, powers of two. Default 2048.
* **overlap**, 4, 8, 16, or 32. Default 16.
* **mode**: curve, sidechain match, or sidechain compress. Default curve.

Global when made: per voice, each voice pays for a whole compressor. A voice let go is cleared. Latency, declared, is the window and a hop less a sample: 2175 samples at the defaults.

## 3. How it works

Windows of N samples, a new one every hop H = N / overlap, each weighed by a periodic Hann window and transformed. Both channels go through one complex transform, left real and right imaginary, separated by symmetry (as the convolver does, docs/modules/effects/convolver.md) and joined again for the one inverse transform.

For each bin k, at o octaves from the centre:

```
curve      = threshold + slope o + curve o^2
size       = |X[k]| / sqrt(3N / 8)                        white noise of RMS 1 reads 1 in every bin, whatever N and overlap
level      = size + (level - size) * c                    once a window, c = 10^(-3 / (seconds * windows a second)),
                                                          attack rising, release falling
             (in sidechain compress, the sidechain's size, each side mixed with link/2 of the other's)
x          = dB(level), -100 at and below 1e-5
lifted     = dB(the sidechain's size in this window, not followed) in sidechain match, else 0
r'         = 1 / ((1/r)(1 - s) + s),  s = rolloff * log2(f) / log2(22050)   a ratio taken toward 1 up the spectrum
lowered    = x - compressed(x, curve + down threshold + lifted, r'_down, down knee)
raised     = raised(x, curve + up threshold + lifted, r'_up, up knee)  only from `upward from` up, above -100 dB
gain       = 10^((raised - lowered) / 20)
```

compressed and raised are the compressor's curves (docs/modules/effects/compressor.md, section 3), without the upward limit; a threshold is held at -100 dB at least. Each side's bin is scaled by its gain, the phase kept. The window goes back, weighed by the window again; the square of a periodic Hann window overlapped four or more times adds up to 3/8 of the overlap at every sample, so with nothing compressed the sound comes out as it went in, late. For the first 0.15 s the attack and release are scaled from nothing up to their own, so that a compressor just begun does not open on a jump.

The output is

```
mix >= 0:   dry (1 - mix) + wet * gain * mix
mix <  0:   dry + wet * gain * mix
```

the dry sound being as late as the wet.

A window's work (two transforms, three with a sidechain, every bin, and the adding up) is cut into shares, of 256 samples, 512 butterflies, or 16 bins, and spread evenly over the hop after the window is in, by dsp/src/fft.rs's `pass_part`, so no host block has all of it; hence the hop in the latency. Everything is counted in samples, so it is the same whatever the host's blocks.

### 3.1. Where it differs from NIH-plug

* A bin's level reads white noise as its RMS whatever the window and overlap. NIH-plug's reads it 12 dB lower at its default overlap of 16, and 3 dB more or less for each halving or doubling, so a threshold meant different things at different overlaps. Its global threshold of -12 dB is 0 here, which sounds the same at the default overlap.
* The slope is per octave, as it is named. NIH-plug's curve is in the natural logarithm of the frequency, so its "dB/oct" is per 1.44 octaves, and its unseen pink-noise offset of -3 was a slope of -2.1 dB an octave. Here the slope's rest is pink noise's -3 dB an octave itself, shown, and the curve is per octave squared.
* Its ratios rest at 2 each way, where NIH-plug's rest at 1, which does nothing.
* Late by the window and a hop less a sample, where NIH-plug's is late by the window, as the work is spread over the hop.
* `upward from`, NIH-plug's fixed 20 Hz, is an input; its -100 dB floor is kept fixed.
* The mix goes below 0.
* Not ported: its automatic makeup gain, which it has switched off itself, and its analyser.

### 3.2. As a spectral gate

A spectral gate, a bin below its threshold cut to nothing, is a setting of this module and needs no module of its own: upward ratio 1 (nothing raised), downward ratio 500, both knees 0, attack and release 0, slope 0 so the threshold is flat over frequency, mix -1, and the threshold and window set by ear. The downward ratio alone limits each bin to the threshold, which is the opposite of a gate: two sines 30 dB apart, at a threshold of -20, come out 1.3 dB apart. The mix of -1 takes the limited sound from the sound itself (section 2), so a bin under the threshold, which the limiting leaves as it was, cancels to nothing, and a bin far over it keeps nearly all of itself, losing only the threshold's worth: at a threshold of -10 the quiet sine falls to -103 dB and the loud one is unchanged. A bin just over the threshold is turned down by what the limiting kept, a knee of its own. The window changes the sound more than anything else: at 2048 and above the gate is clean, and under 512 it is gritty. This is the lo-fi sparkle of modern keys when the threshold is just under the sound's quiet partials, and a lossy encoder's smear when it is higher. CalmSynth-Factory's tutorials/key/Watery FM Keys.md builds it.

## 4. Measured

Cost after the voice sum of 16 held saws, less the saws alone: window 2048 at overlap 16, 3.9 percent of a block, its 99th percentile block 10.3; with a sidechain 4.8; 32768 at 4, 1.3; 32768 at 32, 9.4, 99th percentile 24.0; 64 at 4, 1.0. Before the transforms' stages were cut into shares of 512 butterflies, the 99th percentile at 32768 and 32 was 37.7.

## 5. Tests

* dsp/src/spectral_compressor.rs: `a_transform_in_passes_is_the_transform_whole`, by passes and parts of passes in any order, to the bit; `with_nothing_compressed_the_sound_comes_out_as_it_went_in_late`, noise at windows of 64 to 32768 and overlaps 4 to 32, within 2e-5; `white_noise_reads_its_root_mean_square_in_every_bin`.
* testing/tests/spectral.rs: `compressing_nothing_it_is_the_sound_held_back_as_late_as_it_says`, a saw at ratios of 1, upside down, and straight cancel to 3e-7 at three windows and overlaps; `a_loud_sine_is_turned_down_and_a_quiet_one_up`, a full-scale 1 kHz sine at a ratio of 10 down 20.4 dB, one at -60 dB at an upward ratio of 4 up 27.9 dB; `matching_a_sidechain_brings_noise_to_its_spectrum`, white noise matched to a 1 kHz sine, 92 percent of it then at 1 kHz; `it_is_the_same_whatever_the_blocks_in_every_mode`; `a_slope_at_rest_follows_the_mode_and_one_moved_stays`; `a_mix_of_minus_one_takes_the_compressed_away_and_leaves_what_compressing_changed`.

## 6. Open

* The transform is CalmSynth's own radix-2 complex one, so as to give the same bits on every machine; a split-radix or real-to-complex one would be cheaper.
