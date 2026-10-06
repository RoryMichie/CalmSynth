# Convolver

## 1. What it is

The sound convolved with an impulse response, a WAV file: a room's, a cabinet's, or anything's, at no latency. A response of one channel is heard on both sides; of two, each side its own. It is brought to the engine's rate, and with normalize on scaled so that white noise comes out about as loud as it went in. A cabinet wants a mix of 1; a reverb about 0.3.

Code: engine/src/modules/convolver.rs (Convolver), over dsp/src/convolve.rs and dsp/src/fft.rs.

## 2. Ports and settings

* **audio** in, stereo.
* **gain**, dB, adds. Default 0. On what is convolved.
* **mix**, adds, 0 to 1. Default 1.
* **audio** out, stereo.
* **sample**, a setting: the impulse response, chosen, found, and saved as a sampler's sample is, so `calmsynth sample`, the controller's file dialog, a missing or changed file, and embedding all work for it unchanged. With none, what is convolved is silence, and the module gives out the sound times one less the mix.
* **normalize**, a switch, default on: scales the response so that the mean of its channels' energies (sums of squares) is 1.
* **embedded**, a switch: the response saved inside the patch.

Global when made: per voice, each voice carries the whole response's state. Latency 0.

## 3. How it works

### 3.1. Preparing the response

Done once for each engine rate, in a cache the module's clones share; a new response or a change of normalize makes it afresh. The response's first two channels are taken (a four-channel true-stereo response is not); each is brought to the rate by a sinc under a Blackman window, 32 zero crossings either side, cut off at the lower rate's half less 5 percent, its kernel tabled at 512 points a crossing and read between them in a line; then cut at 30 seconds, and normalized. The partitions' spectra, the inverse transform's division already in them, are shared by every voice.

### 3.2. Convolving

The response is cut into three parts, each done the cheapest way that is still in time:

```
taps 0 to 31        a direct FIR, a sample at a time
taps 32 to 2047     overlap-save over blocks of 32, transforms of 64
taps 2048 onward    overlap-save over blocks of 1024, transforms of 2048
```

Overlap-save over blocks of B gives a block's output a block late, so taps from B on can be done by it with nothing late, their own delay covering it. The large blocks begin at tap 2048, twice their size, so a block's output is wanted a whole block after its input is in: its work, a transform each way and every partition's multiply, is spread over its 32 small blocks, the partitions in 31 shares and the inverse transform in the last, so no host block has all of it. Each part's partitions are a frequency-domain delay line (Wefers, Partitioned convolution algorithms for real-time auralization, 2015; Gardner, 1995, for parts of growing size).

Both channels go through one complex transform, the left as the real part and the right as the imaginary:

```
L[k] = (Z[k] + conj Z[N - k]) / 2
R[k] = (Z[k] - conj Z[N - k]) / 2i
```

each multiplied by its own channel's response, and the two outputs, both real, go back through one inverse transform as Y = YL + i YR.

The parts' sizes are where the cost, about 4 x 1024 / 32 + 2N / 1024 multiply-adds a sample for N taps, is least for a response of a second or two. Everything is counted in samples, so it is the same whatever the host's blocks.

Then

```
out = x (1 - mix) + wet * 10^(gain / 20) * mix
```

## 4. Measured

Cost, a saw through a stereo response, less the saw alone: a 1-second response 8.2 ms a second, 170 ns a sample; 2 seconds 10.0 ms, 208 ns; 10 seconds 36.4 ms, 758 ns. At 30 seconds a voice's state is about 47 MB.

## 5. Tests

* dsp/src/convolve.rs: `it_is_the_direct_convolution_at_every_length_and_with_no_latency`, responses of 1, 5, 32, 33, 100, 2047, 2048, 2049, 3000, 5000, and 9000 taps, two channels, against the direct sum in double precision, within 2e-5 of the peak at every sample from the first; `one_channel_is_both_and_normalizing_makes_its_energy_one`, the sides alike to 1e-6 (not to the bit, as they pass the real and imaginary parts); `a_response_at_another_rate_keeps_its_length_in_seconds_and_its_level`.
* testing/tests/convolver.rs: `an_impulse_through_it_is_its_response_on_each_side_with_nothing_late`, to 1e-5, past every part's edge; `normalized_its_response_has_an_energy_of_one_and_gain_and_mix_are_as_said`, from 44.1 kHz its energy 1 to 2 percent, 6.02 dB of gain four times the energy, a mix of 0 the sound to the bit; `with_no_response_it_is_silent_and_the_same_whatever_the_blocks`, a saw through a 30000-tap response the same to the bit in blocks of 1, 7, 31, 32, 100, 1023, and 1025; `an_embedded_response_is_saved_and_loaded_whole`.
* testing/tests/allocation.rs holds two convolvers to their declared memory, one at 44.1 kHz.

## 6. Open

* A fourth part of larger blocks would make responses past ten seconds cheaper.
* True-stereo responses of four channels, each input side heard through both outputs.
* A voice's state is not cleared when a note begins, so per voice the last note's tail carries into the next; clearing at once would be a spike of the whole state's size on the audio thread.
