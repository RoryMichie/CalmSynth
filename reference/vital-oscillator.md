# Vital's oscillator, as its code has it

Read from Vital's source (GPL 3, github.com/mtytel/vital, cloned at C:\CalmComputersCentral\repos\vital) on 28 September 2026 by an agent of Claude's, for CalmSynth's wavetable oscillator. It is an account of what Vital's code does, with its uncertainties stated, not of what CalmSynth does; The header of CalmSynth's engine/src/modules/oscillators/wavetable.rs says where it differs. Files are under src/synthesis unless said otherwise.

Notation: `u` is the unsigned phase in cycles, [0,1); `s = u - 0.5` is the signed phase, [-0.5,0.5); `X[h]` is the complex spectrum of harmonic h; `a` is the raw amount parameter, 0 to 1.

Correction, 29 September 2026, from reading `synth_oscillator.cpp` itself: the phase distortion functions take the phase as a signed 32-bit number, so their phase runs from -0.5 to 0.5 with 0 at the cycle's **start**, not its middle. Sync and formant first add half a cycle (`phase + kHalfPhase`), which is why their formulas below come out in `s = u - 0.5`; quantize, bend, squeeze, and pulse width work on the phase centred on the cycle's start, less the distortion phase where they use it. The distortion phase `dp` is added back after every one of them when the wave is read. CalmSynth's dsp/src/warp.rs follows the code.

## 1. Data

- **Frame size and count.** Each frame is N = 2048 samples (`WaveFrame::kWaveformBits = 11`). There are at most 257 frames (`kNumOscillatorWaveFrames`, synth_constants.h). The 257 frames are rendered up front by `WavetableCreator::render` from keyframes. Keyframe interpolation happens there, not in the oscillator. In frequency mode (`WaveSourceKeyframe::linearFrequencyInterpolate`) it works per harmonic:
  - amplitude: `amp = lerp(sqrt|A|, sqrt|B|, t)^2`
  - phase: `arg(A) + t * arg(conj(A) * B)`
  - A cubic variant also exists.
- **What `Wavetable::WavetableData` stores per frame** (lookups/wavetable.h, .cpp):
  - `wave_data`: time domain, 2048 floats. The oscillator never reads this.
  - `frequency_amplitudes`: `|X[h]|` for h = 0..1024, each value stored twice (the re slot and the im slot), so a SIMD multiply works directly.
  - `normalized_frequencies`: the unit phasor `X[h]/|X[h]|`, as interleaved re, im.
  - `phases`: `arg X[h]`, also duplicated. Only used by shepard.
  - The rebuilt spectrum is `amp * phasor` (`loadFrequencyAmplitudes`, `loadNormalizedFrequencies`).
- **`Wavetable::postProcess`** does two things:
  - Optional normalise: multiply everything by `2 / max_peak_to_peak`.
  - For each harmonic, frames where `amp <= 0.1` get their phasor replaced by a linear interpolation of the phasors from the nearest frames with `amp > 0.1`. This smooths phase across frames for quiet bins.
- **FFT convention** (common/fourier_transform.h): the forward transform is unnormalised; the inverse scales by 1/N. The spectrum layout is interleaved re, im for bins 0..N/2, with the Nyquist real value at float index N.
- **Between frames, the oscillator does not interpolate at all.** In `setFourierWaveBuffers` the frame is chosen as `wave_index = toInt(clamp(frame, 0, 256))`, which rounds to the nearest frame. Smoothness when sweeping frames comes only from the 7 ms buffer crossfade in section 2. The one exception is spectral morph Skew, which interpolates between adjacent frames per harmonic (section 4).

## 2. Band-limiting

**No mipmaps.** Vital builds a band-limited single-cycle wave per voice at render time: pick the harmonics, apply the spectral morph, then run a 2048-point real inverse FFT (`computeSpectralWaveBufferPair`, then `spectralMorph`, then `transformAndWrapBuffer`).

**How many harmonics** (`computeSpectralWaveBufferPair`):

```text
inc     = freq / engine_sr                       // cycles per sample, last sample of the block
adj     = 2^floor(log2(floor(engine_sr/44100)))  // getPhaseIncAdjustment: 1, 2, 4...
inc_v   = inc * detune_ratio[pair] * fm          // fm = 16*distortion_value for sync/formant, else 1
bin     = log2(1 / (inc_v * adj))
last_harmonic = clamp(floor(2048 * 2^(bin - 12)), 0, 1024)   // = floor(0.5 / (inc_v * adj))
```

So harmonics are kept up to the Nyquist frequency of a 44.1/48 kHz-class rate, whatever the engine rate is. Oversampling defaults to 2x. `SoundEngine::setOversamplingAmount` lowers the factor when the host rate is already high, so the engine runs at about 88 to 96 kHz. At that rate `adj = 2` and waves are limited to about 22 kHz, leaving an octave of headroom for phase-distortion and FM sidebands before the decimator.

- **Granularity.** Passthrough and most morphs fill whole SIMD vectors, each holding 2 harmonics, so they can include one harmonic past `last_harmonic`.
- **How often.** One `setWaveBuffers` per voice every `num_buffer_samples = 0.007 * engine_sr` samples (7 ms), and on note reset or retrigger (`processOscillators`). Within those 7 ms the new buffer is crossfaded in from the previous one. As soon as the fade finishes, the next buffer is computed, so in practice a voice is always crossfading. The frequency used is the phase increment of the **last sample of the current block**.
- **Per lane.** Each voice has two SIMD lanes (section 5). `computeSpectralWaveBufferPair` loops over both. If the second lane has the same morph amount and frame index, it reuses the first lane's buffer, with the harmonic count from the first lane's increment.
- **Spectral unison** (`setFourierWaveBuffers`) is on only when the `spectral_unison` switch is on and there is a morph spread, a frame spread, or the morph is Vocode. Only then does each unison pair get its own inverse FFT, band-limited with its own `detunings_[v]`. Otherwise pairs 1..7 copy pair 0's buffer pointers. As read, a stack style such as octave (x2) or harmonic series (x8) without spectral unison plays a buffer band-limited for pair 0's pitch, which would alias; whether that is intended is not clear.
- **Buffer layout** (`transformAndWrapBuffer`): `[last 4 samples][2048 samples][first 4 samples]`, with the read pointer at wave start minus 1, so the 4-tap read wraps without branches.
- **Reading within a wave** (`interpolateBuffers`): Catmull-Rom on 4 taps.

```text
idx = phase >> 21                     // top 11 bits
t   = (phase & (2^21 - 1)) / 2^21
y   = catmull(w[idx-1], w[idx], w[idx+1], w[idx+2], t)
```

The weights (poly_utils.h, `getCatmullInterpolationMatrix`):

```text
p_-1 : -t/2 + t^2 - t^3/2
p0   : 1 - 5t^2/2 + 3t^3/2
p1   : t/2 + 2t^2 - 3t^3/2
p2   : -t^2/2 + t^3/2
```

- **Old and new buffers** are `last_buffers_` and `wave_buffers_`, double-buffered in `fourier_frames1_` and `fourier_frames2_`. `interpolateMultipleBuffers` lerps the four taps of the old and new buffers with `bt`, then applies Catmull-Rom:

```text
bt = (current_buffer_sample + 1) / num_buffer_samples    // advances by 1/num_buffer_samples a sample
```

That is a linear time-domain crossfade over 7 ms.

## 3. Phase

- **Representation.** Each lane's phase is a `uint32`, 2^32 per cycle, wrapping naturally.
- **Increment** (`setPhaseIncBufferSnap`), per sample:

```text
midi = note (linear ramp across the block) + transpose[i] (optional scale snap) + tune[i]
freq = base_freq * 2^((midi - base_midi)/12)
inc_f[i] = freq * 2^32 / engine_sr             // zeroed before trigger_offset in a reset block
phase += toInt(inc_f[i] * mult)                 // processDetuned / processCenter
```

`mult` is the unison or stack ratio, ramped linearly across the block. If midi tracking is off, the note is 48.

- **Phase offset.** Audio-rate, added at read time, not accumulated: `off[i] = toInt((phase_param[i] - 0.5) * 2^32)`, `p_read = phase + off[i]`. The default of 0.5 is an offset of 0.
- **Phase randomisation** (`reset(mask)`). On note reset each lane (every unison pair, L and R) gets `phase = uint32(rand(-1..1) * random_amount * INT_MAX)`, uniform over about ±0.5·amount cycles; the default amount is 1. With an odd unison count, pair 0's left phase is copied from its right, so the centre voice is the same in both channels.
- **Distortion phase** (`processOscillators`): `dp = toInt((distortion_phase_param - 0.5) * 2^32)`, ramped per block, used by sync, formant, quantize, bend, squeeze and pulse width. The wave is read at `distort(p_read, amount, dp) + dp`.
- **FM** (`fmPhase`): `phase_out = p_read + toInt(mod[i] * d * 2^32/8) * 48` with `d = a^2`: a deviation of `6 * a^2 * mod` cycles. The /8 then ×48 keeps the conversion in range for |mod·d| < 4. The modulator is the other oscillator's `kRaw` output (after stereo blend, before level and pan), or the sampler. Whether a modulator later in the chain arrives a block late was not checked.

## 4. Warp modes

Amount smoothing: `distortion_values_` is ramped linearly per sample across the block. Spectral-morph values are only sampled when a buffer is built, and the 7 ms crossfade smooths them. With unison spread (`setDistortionValues`, `setSpectralMorphValues`): `value_v = clamp(a + (2v/(max(2,P)-1)) * spread, 0, 1)` for P pairs, one-sided: pair 0 gets `a`, the last `a + 2·spread`.

### 4.1 Phase distortion

- **Sync** (`syncPhase`). `m = 2^(8a-4)`: 1/16 at a=0, 1 at a=0.5 (identity), 16 at a=1. `out = frac(m*s + 0.5)`: the slave is centred on the middle of the master cycle and resets at its wrap. Band-limit harmonics are divided by m. No window, so the reset step aliases.
- **Formant.** Sync's phase, times the window `w = sin(pi*u)` (`halfSinWindow`), which goes to 0 at the reset. Same band-limit adjustment.
- **Quantize** (`quantizePhase`). `q = 2^(0.85*32*(1-a)^3 + 1)`: about 2^28 steps at a=0, 2 at a=1. `read = (R(q*s + dp) - dp)/q`, where R rounds to nearest. No anti-aliasing (a staircase).
- **Bend** (`bendPhase`). With `x = s - dp + 0.5` and `o = 2(a - a^2)`, a cubic Bezier from 0 to 1 with control points `a - o/3` and `a + o/3`: `new = x^3 + (3a+o)(x^2 - x^3) + (3a-o)(x - 2x^2 + x^3)`. `x^3` at a=0, identity at a=0.5, `1-(1-x)^3` at a=1. No anti-aliasing.
- **Squeeze** (`squeezePhase`). `k = 0.05 + 1.9a`, identity at a=0.5. On `|f|`, `f = s - dp`, sign restored after: `|f| <= k/4: new = |f|/k`, otherwise `new = 1/2 - (1/2 - |f|)/(2-k)`. The quarter-cycle point moves to k/4. No anti-aliasing.
- **Pulse width** (`pulseWidthPhase`). `w = 1/max(1-a, 2^-32)`, `clamp(s*w, -0.5, +0.5)`: the whole wave plays in the middle 1/w of the cycle; `pulseWidthWindow` silences the clamped ends. No band-limit adjustment, so it aliases as a nears 1.
- **FM A / FM B / FM sample.** Section 3; amount `a^2`; no anti-aliasing beyond oversampling.
- **RM A / RM B / RM sample** (`rmWindow`). `out *= lerp(1, mod[i], a)`: full ring modulation at a=1. There is no separate AM mode.

### 4.2 Spectral morph (spectral_morph.h)

- **Vocode** (`evenOddVocodeMorph`, `formant_shift = true`). `sh = 2^(1-2a)`, 2 to 0.5, 1 at a=0.5; multiplied by `engine_sr / table_sr * table_frequency_ratio` and by `inc_v * 2048`, so formants stay fixed in Hz as pitch changes. Forces spectral unison. For h = 1..min(last_harmonic, 1024/sh): `x = max(1, h*sh); k = floor(x); k -= (h + k) mod 2; t = (x - k)/2; Y[h] = sh * lerp(X[k], X[k+2], t)`. DC kept; odd and even structure kept.
- **Formant scale.** The same, `formant_shift = false`, `sh = 2^(2-4a)` (4 to 1/4).
- **Harmonic stretch** (`harmonicScaleMorph`). `sh = 2^(8a-4)`. For h = 1..min(1025, (last_harmonic-1)/sh + 1): `d = max(1, (h-1)*sh + 1)`; bin floor(d) gets `(1 - frac d) * X[h]` and bin floor(d)+1 gets `frac d * X[h]`. The fundamental stays; the spacing scales.
- **Inharmonic stretch** (`inharmonicScaleMorph`). `M = 2^(24a-12)`, `d(h) = max(1, 1 + (h-1) * M^(log2(h)/10))`, deposited with the same split; stops when `floor(d) > 2*last_harmonic`, which is safe at the 2x rate and would alias at 1x. As read, deposits past bin 1023 fall outside the FFT input and may overwrite scratch after it; not verified.
- **Smear** (`smearMorph`). `S = 1 - (1-a)^3`. Per SIMD vector i, holding harmonics 2i and 2i+1, so two chains, even and odd: `A = amp[0]*(1-S)`; for i >= 1: `A = lerp(amp[i], A, S); Y = A * phasor; A *= (i + 0.25)/i`. A one-pole smoothing along the spectrum with a slight upward tilt. At S = 1 exactly the output seems to be silence.
- **Random amplitudes** (`randomAmplitudeMorph`). `r = 15a`; a table of 17 × 1025 uniform values in [-1,1], fixed seed 4 (`RandomValues`). Stages `j = min(floor r, 14)` and j+1, `t = r - j`: `g_k = (1+r) * max((1-r) - r*rho_k, 0)`, `Y[h] = min(lerp(g_j, g_j+1, t) * amp[h], 1024) * phasor`. Unchanged at a=0; larger values keep fewer, louder harmonics.
- **Low pass** (`lowPassMorph`). `c = 2^(10a) + 1`: harmonics below floor(c) kept, floor(c) scaled by frac(c), the rest zeroed.
- **High pass** (`highPassMorph`). `c = 2^(10a) * 1026/1025`: harmonics below floor(c) zeroed, floor(c) scaled by 1 - frac(c), the rest kept. At a=0 only DC is removed.
- **Phase disperse** (`phaseMorph`). `p = (1 - 2a) * 0.05`, 0 at a=0.5: `Y[h] = X[h] * e^(i * p * ((h-24)^2 - 23^2))` in radians. The fundamental is unchanged; the phase is quadratic in h about harmonic 24, a chirp.
- **Skew** (`wavetableSkewMorph`). `k = 16a^2`. Per harmonic h >= 1: `pos = frame/256 + k*log2(h)/11`, folded into [0,1] by `1 - |1 - 2*frac(pos/2)|`, `f = q*256`; amplitude and phasor each lerped between frames floor(f) and floor(f)+1. DC from the current frame; with one frame, passthrough.
- **Shepard** (`shepardMorph`, `setupShepardWrap`, `doShepardWrap`). `v = frac(0.99a)/0.99`, `sh = 1 - v`. Odd harmonics are `X[h]*(1-sh)`. Even harmonic h has amplitude `lerp(|X[h]|, |X[h/2]|, sh)`, its phase interpolated if the two amplitudes are within 2:1, otherwise its phasor lerped. Pitch is multiplied by `2^-v`. When v jumps by more than 0.6 between blocks, the increment is doubled or halved at the next buffer boundary, the phase shifted to match, and `interpolateShepardBuffers` reads the old buffer at 2× or 0.5× the index. Whether the glide is seamless was not checked.

## 5. Unison

- **Voice count.** 1 to 16. The engine computes `active = n + (n mod 2)` oscillators as `active/2` pairs. Each pair is one SIMD vector per voice: **the L lane and the R lane are two different unison oscillators**, which is what hard-pans them.
- **Detune** (`setPhaseIncMults`):

```text
cents = detune_range * unison_detune      // unison_detune squared by SynthModule (quadratic);
                                          // defaults 2 and 20: 40 cents at the outer voice
bump  = (n even) ? 1 : 0
t_i   = (2i + bump) / max(1, n-1)         // pair i = 0..P-1, evenly on [0,1]
t'    = (e^(p*t_i) - 1)/(e^p - 1)         // futils::powerScale, p = detune_power (default 1.5);
                                          // identity if |p| < 0.005
up    = 2^(t' * cents / 1200)
down  = 1/up
```

The lanes alternate per pair: pair 0 L flat and R sharp, pair 1 the reverse, and so on. Each pair is also multiplied by `kStackMultipliers[style][i]` (octave, power chord, harmonic series and similar). With odd n, pair 0 has t = 0, the centre voice.

- **Summing** (`processChunk`, `setAmplitude`): pairs 1..P-1 accumulated first (`processDetuned`), then pair 0: `out = cA * y0 + dA * sum` (`processCenter`), cA and dA ramped across the block. With 2 or fewer voices, cA = 1 and dA = 0. Otherwise, with blend b (default 0.8):

```text
c   = lerp(1, 0.4, b)
d   = lerp(0.6, 0, (1-b)^2)
g   = 1/sqrt(c^2 + d^2*(P-1))
cA  = g*c
dA  = g*d
```

Power normalisation per channel, taking the voices as uncorrelated. The centre is pair 0, which with even n is the innermost detuned pair.

- **Stereo spread** (`stereoBlend`), per sample and ramped: `x = 0.5 + 0.5*spread; out = v*sin(pi*x/2) + swapLR(v)*cos(pi*x/2)`. spread = 1 leaves the lanes as they are; 0 is an equal-power mono sum.
- **Frame spread.** Frame per pair is `frame + (v/(P-1)) * frame_spread`; only effective with spectral unison.
- **Buffer sharing.** Without spectral unison, all pairs share pair 0's buffers. With it, each pair gets its own inverse FFT, and the L and R lanes of a pair share one buffer.
- **SIMD packing** (`loadVoiceBlock`, `convertVoiceChannels`). When only one poly voice is active in a SIMD group, the unused voice slot carries extra unison pairs, summed at the end. Purely an optimisation.

## 6. Level, pan and DC

- Two outputs: `kRaw` (after stereo blend) and `kLevelled = raw * pan_gain * max(level[i], 0)^2`. Level is audio-rate and squared; the default 0.7071 is a gain of 0.5.
- Pan, ramped per block (`futils::panAmplitude`): `L = sqrt2 * sin(pi/4 * (1 - pan))`, `R = sqrt2 * sin(pi/4 * (1 + pan))`. Pan 0 is unity on both sides; hard pan is sqrt2 on one.
- **DC.** No DC blocking in the oscillator. DC (bin 0) passes through passthrough and most morphs; smear scales it by (1-S) and high pass removes it. DC removal is an optional table-creation step (`WaveFrame::removedDc`, `remove_all_dc_`).

## 7. Where the cost is

- **Per sample, per voice, per unison pair** (one 4-lane SIMD vector): the phase increment (multiply, then to int), the distortion function, two 4-tap unaligned gathers (old and new buffer), their lerp, Catmull-Rom, and the window. Roughly proportional to voices × ceil(n/2).
- **Per sample, per voice, once:** an exp2 for pitch in `setPhaseIncBufferSnap`; stereo blend; level and pan.
- **Every 7 ms per voice, plus note-on:** for each lane buffer, a spectral morph pass over up to 1025 bins and one 2048-point real inverse FFT: usually 1 per voice, 2 if the lanes differ, up to 8 with spectral unison. Skew, inharmonic, vocode and shepard are the heavier morphs.
- **Per block:** `setPhaseIncMults`, one pow per pair; `setAmplitude`, a sqrt; morph and distortion value mapping, pow and exp2 per pair; shepard wrap bookkeeping.
