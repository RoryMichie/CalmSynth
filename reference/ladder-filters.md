# Ladder filters in Surge XT and Vital, as their code has them

Read from Surge XT's source (GPL 3, cloned at C:\CalmComputersCentral\repos\surge, with its filter library sst-filters at libs\sst\sst-filters) and Vital's (GPL 3, C:\CalmComputersCentral\repos\vital) on 29 September 2026 by an agent of Claude's, for CalmSynth's filters. It is an account of what the two synthesizers' code does, with its uncertainties stated, not of what CalmSynth does or should do; section 7 is the one place with recommendations, and they are Claude's, not decisions.

Where the files are:

- sst-filters headers are under `libs/sst/sst-filters/include/sst/filters/` in the Surge checkout; they are named by file only below.
- Surge's own code is under `src/common/`.
- The fast maths the filters call (`fasttan`, `fasttanhSSE`, `fastexpSSE`, `softclip_ps`) is in sst-basic-blocks, a submodule that is **not checked out** in repos\surge. It was read from a clone of github.com/surge-synthesizer/sst-basic-blocks at the commit Surge pins, a32b8aec, in the agent's scratchpad; paths are `include/sst/basic-blocks/dsp/FastMath.h` and `Clippers.h` in that repository.
- Vital's files are under `src/synthesis/` unless said otherwise.

Notation: `fs` is the rate the filter runs at, which in both synthesizers is twice the host's by default (section 2 and 4); `x` is the filter's input sample, `s1..s4` the stage states, `k` the resonance feedback gain, `g = tan(pi * fc / fs)` the bilinear-transform integrator gain, and `G = g / (1 + g)` the gain of a zero-delay (TPT, topology-preserving transform) one-pole. The TPT one-pole used everywhere below is:

```text
v = G * (in - s)
y = v + s
s = y + v          // the state for the next sample
```

Hand counts of operations are the agent's, from the code, and are marked as such.

## 1. Surge's ladders and their relatives

All of Surge's filters have one signature: a function taking a `QuadFilterUnitState` (four voices' coefficients and registers, section 5) and one SSE vector of input, returning one vector of output, called once per sample at Surge's internal rate. Each begins by adding its coefficient deltas, `C[i] += dC[i]`, so coefficients move in a straight line across the block (section 5.2).

### 1.1 Legacy ladder (`LPMOOGquad`, the "Legacy Ladder" type)

QuadFilterUnit_Impl.h lines 550 to 570; coefficients in `Coeff_LP4L`, FilterCoefficientMaker_Impl.h lines 743 to 760. The original 2004 Surge filter: four explicit one-poles with the feedback taken from past output, no zero-delay solve.

Per block (the cutoff `f` in cycles per sample at Surge's internal rate):

```text
gg = clamp(f, 0, 0.187)
b1 = 1 - exp(-2 * pi * gg)                  // impulse-invariant one-pole coefficient
q  = min(2.15 * clamp(reso, 0, 1), 0.5 / b1^4)
c0 = 3 / (3 - q)                            // input gain compensation
```

Per sample, with `y4_1` and `y4_2` the last two values of the fourth stage:

```text
s1 = softclip8(s1 + b1 * (c0*x - q*(y4_1 + y4_2) - s1))
s2 = s2 + b1 * (s1 - s2)
s3 = s3 + b1 * (s2 - s3)
y4_2 = y4_1
s4 = s4 + b1 * (s3 - s4);  y4_1 = s4
out = s[subtype]            // 6, 12, 18 or 24 dB taken from stage 1, 2, 3 or 4
```

- The feedback is the sum of the last two outputs, so the loop has a delay of one and a half samples on average. Nothing is solved.
- The one nonlinearity is on the first stage: `softclip8(x) = x - (4/27 / 8^3) * x^3` with x clamped to ±12 (Clippers.h lines 57 to 76). Its own comment says the constant is probably not what was meant. It is a cubic, not a tanh.
- Cost: about 14 multiplies and adds and one cubic per vector of four voices, no division. The cheapest ladder here.

### 1.2 Vintage Ladder type 1, "RK" (`VintageLadder::RK`)

VintageLadders.h lines 48 to 278, adapted from ddiakopoulos/MoogLadders `RKSimulationModel`, originally Miller Puckette's. It integrates Huovilainen's differential equations with a Runge-Kutta step:

```text
y1' = w * (S(x - r*(y4 - gc*x)) - S(y1))
y2' = w * (S(y1) - S(y2))
y3' = w * (S(y2) - S(y3))
y4' = w * (S(y3) - S(y4))
```

- Coefficients per block (lines 122 to 142): `w = 2 * pi * f` in radians per second, f clamped to 5 Hz to 0.3·fs; `r = 4.5 * clamp(reso, 0, 1)`; `gc = 0.666` when gain compensation is chosen, else 0.
- Saturation `S` (`clip`, lines 149 to 159) is a clamped cubic, with `sat = 3`:

```text
v = clamp(x / 3, -1, 1)
S(x) = 3 * (v - v^3 / 3)          // levels off at ±2 for |x| >= 3
```

- Five `S` evaluations per derivative evaluation (four states and the input sum).
- **Its own oversampling.** Each call runs 4 sub-steps (`extraOversample = 4`, line 115) of step `h = 1 / (4 * fs)`, advancing the coefficients by a quarter of `dC` each time. The input is **zero-stuffed**: the real sample is used in the first sub-step and 0 in the other three (line 244).
- Each sub-step evaluates the derivatives four times. As read, all three intermediate states use a **half** step (`halfStepSize`, lines 215, 221 and 227), where classic RK4 takes the fourth evaluation at a full step; the combination `(d1 + 2 d2 + 2 d3 + d4) / 6` is RK4's. Whether this is inherited from the original or a slip was not checked.
- The four sub-step outputs are combined into one sample by fixed weights `-0.0637, 0, 0.5732, 1`, times 1.5 (lines 258 to 270). The comment calls them Lanczos factors and says plainly that it is "a bit of a hack" and not a proper decimation filter.
- Inferred, not measured: because the input is present in only one sub-step of four, the drive the saturation sees is about a quarter of what a sample-and-hold input would give; the "compensated" variant is scaled by 1.994 at the function-pointer level (QuadFilterUnit_Impl.h line 815).
- Cost, hand count: 4 sub-steps × 4 derivative evaluations × (5 cubics of about 7 operations + about 12 more) plus the state updates, about **900 vector operations per sample, no division**. By far the heaviest filter here.

### 1.3 Vintage Ladder type 2, "Huovilainen" (`VintageLadder::Huov`)

VintageLadders.h lines 280 to 433, after Victor Lazzarini's Csound port of Huovilainen's 2004 model: five tanh per sample, one-sample delays between stages (no zero-delay solve), and a half-sample averaging on the output.

Per block (lines 323 to 349): `fc = f / fs`, f clamped to 5 Hz to 0.3·fs; resonance clamped to 0.9925, and further below `0.994 - co - gctrim`, where `co = max(f - fs/3, 0) * 0.1 / fs` is an "ear tuned" reduction at high cutoffs and `gctrim` is 0.05 with gain compensation.

Per sample, run twice (its own 2x, lines 365 to 425), with `thermal = 1/70`:

```text
fr   = fc / 2                                     // cutoff at the doubled rate
fcr  = 1.8730 fc^3 + 0.4955 fc^2 - 0.6490 fc + 0.9988     // tuning correction polynomial
acr  = -3.9364 fc^2 + 1.8409 fc + 0.9968                  // resonance correction polynomial
tune = (1 - fastexp(-2 pi * fr * fcr)) * 70
rq   = 4 * res * acr

u  = x - rq * (d5 - gc * x)                       // d5: the half-sample-averaged last output
s1 = s1 + tune * (tanh(u / 70) - t1)
t1 = tanh(s1 / 70);  s2 = s2 + tune * (t1 - t2)
t2 = tanh(s2 / 70);  s3 = s3 + tune * (t2 - t3)
t3 = tanh(s3 / 70);  s4 = s4 + tune * (t3 - tanh(s4 / 70))
d5 = (s4 + d4) / 2;  d4 = s4
```

- `tanh` here is `fasttanhSSEclamped` (section 1.9). The factor 70 makes it very soft: a signal at ±1 is at 1/70 of the curve's knee, so at normal levels this filter is close to linear. That is an inference from the constants; the stages' `tanh` of the stored state is carried from one stage to the next (`t1..t3`) so each is computed once.
- The 2x inside is crude: the same input sample is fed to both sub-steps (sample and hold), and the **second** sub-step's output is returned (line 427), the first thrown away. There is no anti-imaging or anti-aliasing filter.
- As read, the tuning polynomials are computed from the coefficients **before** each half-step's `C += 0.5 * dC`; harmless.
- Cost, hand count: 2 × (5 tanh of about 14 operations and a division each, one fastexp with a division, about 25 more) ≈ **210 operations and 12 divisions per sample**.

### 1.4 Vintage Ladder type 3, "Huovilainen 2010" (`VintageLadder::Huov2010`)

VintageLadders.h lines 435 to 520. The namespace says 2010; the structure (a one-pole with a zero at z = -0.3, and polynomial corrections for gain and resonance) is, as I recall it, Välimäki and Huovilainen's "Oscillator and filter algorithms for virtual analog synthesis", Computer Music Journal 2006. Not checked against the paper.

Per block (lines 452 to 465), `w = 2 pi f / fs`:

```text
gres = 4.5 * reso * (1.0029 + 0.0526 w - 0.0926 w^2 + 0.0218 w^3)
g    = 0.9892 w - 0.4342 w^2 + 0.1381 w^3 - 0.0202 w^4
gc   = -0.5 with gain compensation, else 0
```

Per sample (lines 495 to 514):

```text
X    = 4 * x                                   // driveFactor 4
fb   = gres * (y4_prev + gc * X)
u    = 70 * tanh((X - fb) / 70)                 // one tanh, at the input only
for each stage i:
    n = (0.3 * in_prev_i + in) / 1.3           // the zero at z = -0.3
    out_i = out_i + g * (n - out_i)
y4_prev = out_4
return out_4 * 0.5 / 4
```

- One tanh per sample, one-sample feedback delay, no internal oversampling, and the coefficients advance by a whole `dC` per sample (unlike the others, the increment is at the end, line 509).
- Cost, hand count: about **46 operations and 1 division** per sample. The cheapest of Surge's nonlinear ladders.

### 1.5 Diode ladder (`DiodeLadderFilter`)

DiodeLadder.h, adapted from Odin 2's DiodeFilter (itself Will Pirkle's diode ladder after Zavalishin). It is a **linear** zero-delay-feedback diode ladder: there is no saturation anywhere in the code. Four coupled TPT one-poles, each feeding half of its state back to the stage before.

Per block (lines 92 to 123), with f clamped to 5 Hz to 0.3·fs:

```text
g  = tan(pi * f / fs)               // via fasttan; written as wa * T/2 with wa = (2/T) tan(wd T/2)
G4 = 0.5 g / (1 + g)
G3 = 0.5 g / (1 + g - 0.5 g G4)
G2 = 0.5 g / (1 + g - 0.5 g G3)
G1 = g / (1 + g - g G2)
gamma = G1 G2 G3 G4
alpha = g / (1 + g)
km = clamp(16 * reso, 0, 16)
```

These eight fill all of Surge's eight coefficient slots, so the rest is recomputed every sample (the comment at line 67 says so).

Per sample (lines 125 to 215):

```text
beta1 = 1/(1 + g - g G2);  beta2 = 1/(1 + g - 0.5 g G3)
beta3 = 1/(1 + g - 0.5 g G4);  beta4 = 1/(1 + g)          // approximate reciprocals, rcp_ps
fb3 = beta4 * z4
fb2 = beta3 * (0.5 g * fb3_prev + z3)
fb1 = beta2 * (0.5 g * fb2_prev + z2)
sigma = G4 G3 G2 * beta1 (g fb1 + z1) + G4 G3 * beta2 (0.5 g fb2 + z2)
      + G4 * beta3 (0.5 g fb3 + z3) + beta4 * z4
u = ((1 + 0.3 km) * x - km * sigma) / (1 + km * gamma)    // the zero-delay solve, one division
then four TPT stages, each taking (gamma_i * in + fb_i + G_{i+1} * FO_i)
```

- The loop is solved exactly for the linear system: `u` is the input the loop would have if it settled instantly. That is the one true division; the four `beta` use `rcp_ps`, the SSE approximate reciprocal of about 12 bits.
- The feedback terms `fb3_prev`, `fb2_prev` are the previous sample's; as read, that makes the stage-to-stage coupling semi-explicit, but I did not work through whether Pirkle's derivation intends exactly that.
- Outputs: stage 1 × 0.125, stage 2 × 0.3, stage 3 × 0.6, stage 4 × 1.2 for 6 to 24 dB.
- Cost, hand count: about **45 operations, 1 division and 4 approximate reciprocals** per sample.

### 1.6 OB-Xd (`OBXDFilter`)

OBXDFilter.h, adapted from OB-Xd's Filter.h. The functions are named `NewtonRaphson12dB` and `NewtonRaphson24dB` but **neither iterates**: each is one closed-form linear solve of the zero-delay loop, with any nonlinear element evaluated at the previous sample's state.

Coefficients per block (lines 84 to 172): `g = tanf(pi * f / fs)` (the library `tanf`, not the fast one), f capped at 22 kHz.

**Two-pole** (lines 193 to 255), a state-variable-like pair of TPT integrators, with `R = 1 - reso`:

```text
d   = diodePair(s1 * 0.0876) - 1          // or - 1.035 in the "self-oscillation push" subtypes
      diodePair(x) = 1 + 0.05x + 0.185x^2 + 0.00921x^3 + 0.01036x^4   // "Taylor approximation of a
                                                                       // slightly mismatched diode pair"
v   = (x - 2 s1 (R + d) - g s1 - s2) / (1 + g (2 (R + d) + g))       // one division
y1  = v g + s1;  s1 = v g + y1
y2  = y1 g + s2; s2 = y1 g + y2
out = mix of y2, y1 and v by subtype, times 0.74
```

So the damping depends on the first integrator's last state through a quartic polynomial: a nonlinearity of resistance, not of signal, and evaluated one sample late.

**Four-pole** (lines 257 to 486), the standard linear zero-delay ladder solve:

```text
lpc = g / (1 + g)                        // G
S   = (lpc^3 s1 + lpc^2 s2 + lpc s3 + s4) / (1 + g)
y0  = (x - R24 * S) / (1 + R24 * lpc^4)  // R24 = 3.5 * reso
y1  = TPT(y0);  then  s1 = atan(s1 * rc) / rc      // rc = (970/44000) * sqrt(44000 / fs)
y2  = TPT(y1);  y3 = TPT(y2);  y4 = TPT(y3)
out = pole mix * (1 + 0.45 R24) * 0.6
```

- The only nonlinearity is the `atan` "damping" on the first stage's stored state, after the solve. It is computed with scalar `atan` on each active lane (lines 350 to 363), storing the vector to memory and loading it back: the one place in these filters that leaves SIMD.
- The outputs of all four stages and the input are available, so the Xpander modes are fixed integer mixes of `y0..y4` (for example high-pass 3-pole is `y0 - 3y1 + 3y2 - y3`, band-pass 4-pole `2y2 - 4y3 + 2y4`), and a morph mode blends adjacent stage outputs with coefficients that are themselves ramped.
- Cost, hand count: four-pole about **40 operations, 6 divisions** (each `tptpc` divides by `1 + g`, which could have been hoisted) **and 4 scalar atan**; two-pole about 35 operations and 1 division.

### 1.7 K35 (`K35Filter`)

K35Filter.h, adapted from Odin 2's Korg35Filter (Pirkle). A linear zero-delay solve, then one tanh on the solved loop signal, blended with the clean signal:

```text
per block:  g = tan(pi f / fs) (fasttan);  G = g / (1 + g)
            mk = clamp(1.96 * reso, 0.01, 1.96)
            alpha = 1 / (1 - mk G + mk G^2)
per sample (low-pass):
    y1 = TPT_LP(x)
    s35 = lb * z_lp2 + hb * z_hp1
    u  = alpha * (y1 + s35)
    u  = (1 - b) * u + b * tanh(sat * u)          // b = min(sat, 1)
    y  = mk * TPT_LP2(u);  TPT_HP1(y)
    out = y / mk
```

This is the "solve the linear loop, then saturate the solved signal once" pattern, which Vital's Sallen-Key also uses (section 3.3). Cost: about 20 operations, one tanh, and one division (`y / mk`, which could be a per-block reciprocal).

### 1.8 Where the tanh and tan come from

FastMath.h in sst-basic-blocks, all rational functions with one division:

```text
fasttan(x)  = x (-135135 + 17325 x^2 - 378 x^4 + x^6) / (-135135 + 62370 x^2 - 3150 x^4 + 28 x^6)
              // lines 177 to 183, valid on (-pi/2, pi/2)
fasttanh(x) = x (135135 + 17325 x^2 + 378 x^4 + x^6) / (135135 + 62370 x^2 + 3150 x^4 + 28 x^6)
              // lines 208 to 233; the "clamped" form clamps x to ±5 first (lines 235 to 239)
fastexp(x)  = (1680 + 840 x + 180 x^2 + 20 x^3 + x^4) / (1680 - 840 x + 180 x^2 - 20 x^3 + x^4)
              // lines 251 onwards, valid on -6 to 4
```

These are truncations of Lambert's continued fractions, the same family for tan and tanh. Checked numerically by the agent: `fasttan(pi f)` is within 1e-9 relative of `tan` for f up to 0.45 and 1e-6 at 0.499; clamped `fasttanh` is within **1e-4** of `tanh` everywhere, the worst being at the clamp, where it gives 1.00001 against tanh(5) = 0.99991. Cost of each: about 7 multiplies and adds and 1 division per vector.

## 2. How Surge oversamples

- **The whole scene runs at twice the host's rate.** `OSC_OVERSAMPLING = 2` and `BLOCK_SIZE_OS = 2 * BLOCK_SIZE` (src/common/globals.h lines 52 to 54); `BLOCK_SIZE` is a compile-time constant, 32 by default (src/CMakeLists.txt line 18). `dsamplerate_os = dsamplerate * 2` (SurgeStorage.cpp line 3040). Oscillators generate at that rate, so there is **no upsampler before the filters**.
- **Filters are given the doubled rate.** Each voice's coefficient makers are set up with `dsamplerate_os` and `BLOCK_SIZE_OS` (SurgeVoice.cpp line 924); the comment in FilterCoefficientMaker.h line 45 says the same. So a block is 64 samples at 88.2 or 96 kHz, and coefficients are made once per block.
- **The voices are summed at the doubled rate, then decimated once per scene.** SurgeSynthesizer.cpp lines 5140 to 5150 run the quad filter chains into `sceneout`, which is 64 samples long; lines 5200 and 5219 then call `halfbandA.process_block_D2` and `halfbandB.process_block_D2` on the stereo scene output, after the optional scene hard clip. The comment at line 5222 marks the boundary: above it everything is oversampled, below it (effects) the host's rate. The decimators are made as `HalfRateFilter(6, true)` (line 57). So the cost of decimation is **one stereo filter per scene**, independent of the number of voices.
- **Filter-local oversampling on top**: only the two older vintage ladders do it, RK at 4x (so 8x the host) and Huovilainen at 2x (4x the host), both without proper resampling filters (sections 1.2 and 1.3).
- Several effects (Combulator, Resonator, Ring modulator, Distortion) upsample their own input with `process_block_U2` and decimate with `process_block_D2`, and the audio input is upsampled the same way; these are not in the voice path.

### 2.1 HalfRateFilter

HalfRateFilter.h. A polyphase halfband made of two branches, A and B, each a cascade of M allpass sections, which is the classic design of Laurent de Soras's HIIR and of the old musicdsp "polyphase filters" (the source's commented-out lines quote the latter: `output = (filter_a.process(input) + oldout) * 0.5; oldout = filter_b.process(input)`).

Each section runs at the **doubled** rate as an allpass in z to the minus 2 (lines 213 to 254):

```text
y[n] = x[n-2] + a * (x[n] - y[n-2])        // H(z) = (a + z^-2) / (1 + a z^-2)
```

Decimation (`process_block_D2`, lines 162 to 384):

```text
A_out = cascade of M sections with coefficients a_1..a_M, over every input sample
B_out = cascade of M sections with coefficients b_1..b_M, over every input sample
out[i] = 0.5 * (A_out[2i + 1] + B_out[2i])
```

- The SIMD layout is one vector holding branch A left, branch B left, branch A right, branch B right: one vector operation advances both branches of both channels. The lane order was read from `set_ps(cB, cA, cB, cA)` (line 781), which puts `a` in lane 0; the long comment at lines 266 to 341 has them the other way round and says itself that it may be confused. Which branch gets the half-sample offset does not change the response's magnitude.
- **It does about twice the necessary work** (an inference from the structure): a section in z^-2 at the high rate is two interleaved first-order allpasses, and half of each branch's outputs are thrown away at the end. The polyphase form Vital uses (section 4.1) splits the input into even and odd samples first and runs each branch once, at the low rate. By the noble identity the same coefficients serve both forms.
- Cost at M = 6: per high-rate sample, 6 sections × (subtract, multiply, add) on one vector, **18 vector operations for stereo**, plus shuffles to interleave and deinterleave. Per scene, not per voice.
- Coefficients (lines 641 to 775), with the rejection and transition figures from the code's comments; transition band is presumably a fraction of the doubled rate, as in HIIR (not stated):

| M (order 2M) | Steep: rejection, transition | Soft: rejection, transition |
|---|---|---|
| 6 (12) | 104 dB, 0.01 | 150 dB, 0.05 |
| 5 (10) | 86 dB, 0.01 | 133 dB, 0.05 |
| 4 (8) | 69 dB, 0.01 | 106 dB, 0.05 |
| 3 (6) | 51 dB, 0.01 | 80 dB, 0.05 |
| 2 (4) | 53 dB, 0.05 | 70 dB, 0.1 |
| 1 (2) | 36 dB, 0.1 | 36 dB, 0.1 |

Surge's scene decimator is the steep order 12: 104 dB with a transition band of 0.01. If that 0.01 is of the doubled rate, at a host rate of 48 kHz the passband reaches about 23 kHz; inferred.

- Upsampling (`process_block_U2`, lines 386 to 515) zero-stuffs and runs the same cascade; its default form halves the amplitude, a historical quirk the code keeps for compatibility and offers `_fullscale` to avoid.
- The phase response is not linear (it is an IIR allpass pair), and there is no latency to report beyond the group delay.

## 3. Vital's ladder and diode filters

All Vital filters are `Processor`s that run a block at a time over `poly_float` vectors (section 5.3). The pattern common to them:

- **Per block** (`setupFilter`): resonance, drive, output gain and mode blend weights are computed from the parameters, and each is ramped linearly from its old to its new value across the block.
- **Per sample**: the cutoff. The cutoff arrives as an audio-rate buffer of MIDI note numbers (`midi_cutoff_buffer`), and each sample computes

```text
f_ratio = min(freq(last note of the block) * exp2((note[i] - last note) / 12), f_max) / fs
G       = cubic_lookup(f_ratio)       // Catmull-Rom over a 2048-entry table
```

  `exp2` is Vital's polynomial approximation (framework/futils.h line 37 onwards), so the per-sample cost is a polynomial and a table read, not a `pow` and a `tan`.
- The table (filters/synth_filter.h lines 29 to 37, read through `OneDimLookup`, lookups/lookup_table.h lines 24 to 55) holds

```text
G(r) = tan(min(0.499 pi, s / (s + 1))),   s = pi * r,   for r in [0, 1]
```

  This is not `g / (1 + g)` with `g = tan(s)`, but agrees with it to second order in s and saturates smoothly towards tan(1) = 1.56 as r grows. The agent's arithmetic: at r = 0.05 the two differ by 0.1 percent, at 0.1 by 0.6 percent, at 0.227 (the ladder's 20 kHz cap at 88.2 kHz) by 4.7 percent, at 0.3 by 9 percent. So Vital's cutoffs run slightly flat near the top, presumably tuned away by ear.
- Vital's one-pole (filters/one_pole_filter.h) is the TPT one-pole written as `delta = G (in - s); s += delta; y = s; s += delta` (`tickBasic`, lines 40 to 46). A second form, `tick` (lines 48 to 55), saturates the state:

```text
delta = G * (in - sat_s)
s = s + delta;  y = sat(s)
s = s + delta;  sat_s = sat(s)        // stored, and used as this stage's state next sample
```

  So each saturated stage costs two evaluations of `sat` a sample, and its saturated state is kept for the next sample's feedback sum, not recomputed.

### 3.1 Ladder (`LadderFilter`)

filters/ladder_filter.cpp, header ladder_filter.h. Four one-poles, each saturated with `algebraicSat` (header line 65), a tanh on the input, and the feedback estimated from the stages' saturated states **without** a zero-delay solve.

Per sample (`tick`, lines 191 to 208), with `c = 1.66 * G` (`kResonanceTuning`):

```text
S  = sat_s4 + c*sat_s3 + c^2*sat_s2 + c^3*sat_s1    // Horner form, lines 197 to 199
u  = tanh(drive * x - res * S)                      // futils::tanh
y1 = stage1.tick(u, G);  y2 = stage2.tick(y1, G);  y3 = stage3.tick(y2, G);  y4 = stage4.tick(y3, G)
out = (m0*u + m1*y1 + m2*y2 + m3*y3 + m4*y4) * post_gain
```

- Compared with the exact linear solve (as in OB-Xd's four-pole, section 1.6), the state sum has the same shape but lacks the factor `1 - G`, lacks the instantaneous term `G^4 * u` (so there is no division by `1 + k G^4`), and uses `1.66 G` for `G`. So the loop is **explicit**: the feedback uses only the stages' states from the previous sample, and the 1.66 is an empirical correction to put the resonant peak near the cutoff. This reading of intent is the agent's.
- Resonance per block (lines 103 to 113): `res = lerp(0.001, 4.1, r')` with `r' = r` or `sin(r * pi/2)` depending on style, plus `drive_percent * r * 5` so drive pushes resonance.
- Modes are mixes of the input and four stage outputs (lines 115 to 189), the same idea as the Xpander: 24 dB low-pass `(0,0,0,0,1)`, band-pass `(0,0,-1,2,-1)`, high-pass `(1,-4,6,-4,1)`; 12 dB forms from stages 2 and below; and notch and peak styles blended by `pass_blend`. The weights and the drive are ramped per sample.
- Cutoff cap: 20 kHz (`kMaxCutoff`, header line 37) as a fraction of the running rate.
- The saturators (framework/futils.h):

```text
futils::tanh(x) = x (2.4555 + 2.4555|x| + x^2 (0.8932 + 0.8212|x|))
                  / (2.4451 + (2.4451 + x^2) * |x + 0.8146 x |x||)          // lines 262 to 273
algebraicSat(x) = x - 0.9 x^3 / (x^2 + 3)                                 // lines 222 to 225
```

  Checked numerically by the agent: `futils::tanh` is within 2.7e-3 of tanh and tends to **1.008** as x grows, so it overshoots 1 slightly; no clamp is needed. `algebraicSat` has slope 1 at 0, rises to 0.980 at x = sqrt 6, falls to 0.968 at x = sqrt 15, and then grows as 0.1x: it is not monotonic and does not level off, which its comment half says ("doesn't clamp at infinity but grows slowly").
- Cost, hand count: exp2 and a Catmull-Rom lookup (four unaligned loads and about 16 operations), one tanh (1 division), eight `algebraicSat` (8 divisions), the four one-poles and the mix: about **110 operations and 9 divisions per vector** (two voices in stereo on SSE).

### 3.2 Diode (`DiodeFilter`)

filters/diode_filter.cpp, header diode_filter.h. Four one-poles coupled as in a diode ladder, but **explicitly**, through the neighbours' previous states, with a high-pass before and a 20 Hz high-pass in the feedback.

Per block (lines 98 to 119):

```text
r3  = clamp(reso, 0, 1)^3
res = lerp(0.7, 17, r3)
drive_in = (res/2 + 1) * drive;   post = 1 / sqrt(drive)
high-pass ratio and amount from pass_blend and style
```

Per sample (`tick`, lines 121 to 153):

```text
hp  = a two-pole high-pass of x, cutoff = cutoff * hp_ratio, solved with its own normaliser (one division)
u   = tanh((drive * hp - res * clamp(s4_prev, -1, 1)) / 2)
fin = u + s2_prev
fb  = onepole_20Hz(fin)                      // removes DC from the loop
s1.tick(fin - fb, G)                         // stage 1 saturated with tanh
s2.tick((y1 + s3_prev) / 2, G)               // stages 2 and 3 linear
s3.tick((y2 + s4_prev) / 2, G)
s4.tick(y3, G)                               // stage 4 clamped to ±1
out = y4 * post
```

- The "diode" part is the averaging with the next stage's previous state, `(y_i + s_{i+1}) / 2`, one sample late. There is no zero-delay solve of the main loop.
- As read, `reset` does not reset `high_pass_feedback_`, the 20 Hz one-pole; probably harmless.
- Cost, hand count: about 100 operations and 4 divisions per vector.

### 3.3 The others, for contrast

- **Sallen-Key (`SallenKeyFilter`, "Analog")**: filters/sallen_key_filter.cpp. A true zero-delay solve of a two-pole loop, with one tanh on the solved input: `u = tanh((drive * x - res * fb) * N)` with `N = 1 / (1 + res (G^2 - G))` computed per sample (line 123 in `process12`, and `tick` at lines 320 to 330). The 24 dB form puts a second linear two-pole before it (`tick24`, lines 297 to 318). This is the same pattern as Surge's K35.
- **Digital (`DigitalSvf`)**: Andrew Simper's SVF with exactly the equations of section 6, coefficients from its own lookup table of `tan(min(0.499, r) * pi)` (digital_svf.h lines 33 to 37), one division per sample for `1 / (1 + g (g + k))`, and a `hardTanh` (linear to ±0.66, tanh beyond) on the output only, outside the loop (digital_svf.cpp lines 320 to 340). The 24 dB form is two SVFs with a `hardTanh` between them.
- **Dirty (`DirtyFilter`)**: filters/dirty_filter.cpp lines 358 to 380. A linear two-pole into a loop of two saturated one-poles with a tanh on the loop input, the feedback estimated from saturated previous states and a per-sample normaliser; no iteration.
- **Formant and comb** were not read in detail; neither is a ladder.

No Vital filter iterates. None has its own oversampling.

## 4. How Vital oversamples

- **A per-patch setting, default 2x.** The parameter `oversampling` runs 0 to 3, default 1 (src/common/synth_parameters.cpp line 339), meaning 1x, 2x, 4x or 8x (`1 << value`, synth_engine/sound_engine.cpp line 220). `kMaxOversample = 8` (framework/common.h line 51).
- **Reduced at high host rates.** `setOversamplingAmount` (sound_engine.cpp lines 226 to 240) halves the factor once for each doubling of the host rate above 44.1 kHz, so the engine runs at about 88 to 96 kHz at the default whatever the host gives, up to a factor of 1.
- **The whole voice and the whole effect chain run at the raised rate.** The factor is set on the voice handler, the effect chain and the output sum (lines 235 to 237); each `Processor` then reports `sample_rate * oversample` (framework/processor.h lines 161 to 172). Oscillators generate at that rate; there is no upsampler in the synthesizer. (`filters/upsampler.cpp`, a sample-repeating zero-order hold, is used only by the effects-only engine in effects_engine.)
- **One decimator at the very end**, after the effects: `Decimator(3)` on the output sum (sound_engine.cpp lines 105 to 107), a cascade of up to three halfband stages, as many as the factor needs.

### 4.1 IirHalfbandDecimator

filters/iir_halfband_decimator.cpp, taps at lines 20 to 32, process at lines 38 to 61. The same polyphase allpass-pair halfband as Surge's, but in the **efficient** polyphase form, running at the low rate:

```text
for each output sample i:
    v = [L[2i], L[2i+1], R[2i], R[2i+1]]            // consolidateAudio: even and odd side by side
    for each section j:
        y_j = x_prev_j + a_j * (v - y_prev_j)        // first-order allpass, lanes use (a, b, a, b)
        x_prev_j = v;  y_prev_j = y_j;  v = y_j
    out_L = 0.5 * (lane 0 + lane 1);  out_R = 0.5 * (lane 2 + lane 3)
```

- Coefficients are stored as `poly_float(a, b)`, which fills the lanes `a, b, a, b` (framework/poly_values.h lines 797 to 800), so even samples go through branch A and odd samples through branch B in one vector.
- Two coefficient sets: 2 sections per branch ("9", used for all but the last stage of a cascade) and 6 per branch ("25", `setSharpCutoff`, used for the last stage, where the output's Nyquist is near the audio band). At the default 2x there is one stage, the sharp one. The code gives no rejection figures; the names suggest the equivalent FIR lengths. Whether Vital's 6-section set is one of HIIR's standard designs was not checked.
- Cost: per output sample, 6 sections × (subtract, multiply-add) on one vector for stereo, **about 12 vector operations per host sample**, once for the whole synthesizer. About half of Surge's for the same order, as section 2.1 says.

## 5. SIMD layout

### 5.1 Surge: four voices in the four lanes

- `QuadFilterUnitState` (QuadFilterUnit.h lines 29 to 54) is `C[8]`, `dC[8]` and `R[16]`, each an SSE vector: eight coefficients, their per-sample increments, and sixteen registers of state, **one voice per lane**. It also carries `active[4]`, a mask of which lanes hold a voice, delay-line pointers for the comb filter, and the sample rate.
- `QuadFilterChainState` (src/common/dsp/QuadFilterChain.h lines 128 to 142) holds four of those (filter A and B, and their right-channel copies for stereo configurations), two waveshaper states, the gain, feedback, mix and drive with their deltas, the output pan gains with deltas, and the input block `DL[BLOCK_SIZE_OS]`, `DR[...]`, all vectors of four voices.
- The filter **type** is the same for every voice in a scene, so one function pointer serves all quads (SurgeSynthesizer.cpp lines 5108 to 5138). Lanes with no voice are computed anyway, masked only where it matters (the OB-Xd atan loop skips them).
- Voices are assigned a quad and a lane (`FBentry >> 2` and `& 3`). Every block, each voice writes its lane: `SetQFB` (SurgeVoice.cpp lines 1380 to 1507) makes its coefficients in scalar code and **copies its sixteen registers into the lane**; after the quads run, `GetQFB` (lines 1509 onwards) copies them back out, together with the coefficients reached. So a voice's state lives in the voice between blocks, and the gather and scatter happen once a block, not once a sample. That lets voices come and go and change lanes freely.
- A stereo filter configuration uses FU[2] and FU[3] for the right channel, so stereo costs twice mono; a lane is a voice-channel, not a voice.

### 5.2 Surge: coefficients per block, ramped, and smoothed

- One `FilterCoefficientMaker` per voice per filter computes the coefficients in scalar code from the block's modulated cutoff and resonance (`MakeCoeffs`, dispatched by type at FilterCoefficientMaker_Impl.h lines 201 onwards).
- `FromDirect` (lines 839 to 858) does two things. It **low-pass filters the targets across blocks**, `tC = 0.8 tC + 0.2 N` (`smooth = 0.2`, line 28), a one-pole of about 4.5 blocks' time constant; and it sets the per-sample increment `dC = (tC - C) / BLOCK_SIZE_OS`, so within a block each coefficient moves in a straight line. On the first block it snaps.
- `updateState` (lines 137 to 158) writes `C` and `dC` into the voice's lane.
- So Surge's cutoff modulation is at block rate, 32 host samples, with coefficient-domain linear interpolation. It cannot follow audio-rate cutoff modulation. Interpolating the coefficients linearly is not the same as interpolating the cutoff; for small per-block changes the difference is small, and the smoothing makes it smaller still.

### 5.3 Vital: two voices in stereo per SSE vector

- A `poly_float` is 4 floats with SSE or NEON and 8 with AVX2 (framework/poly_values.h lines 439 to 450). The lanes are voice-and-channel: `kParallelVoices = poly_float::kSize / 2` (framework/voice_handler.cpp line 25), so on SSE one vector is **voice A left, voice A right, voice B left, voice B right**.
- Every processor, filters included, is written once over `poly_float`, with state as `poly_float` members (for the ladder: four one-poles of three vectors each, the input, and the ramped parameters). Parameters have two channels too, which is what lets modulations differ by channel.
- Coefficients are per lane and per sample (the cutoff), or per lane and per block with a linear ramp (everything else). Nothing is copied in and out per block; a voice's state stays in its lanes.
- `mulAdd(a, b, c) = a + b * c` (poly_values.h lines 552 to 556) is a fused multiply-add on AVX2 and two operations on SSE.

## 6. CytomicSVF (Andrew Simper's SVF) in sst-filters

CytomicSVF.h (a stereo-lanes struct, which the header says Andy Simper made available for MIT use) and CytomicSVFQuadForm.h (the same filter in Surge's four-voice form). An implementation of Simper's "Solving the continuous SVF equations using trapezoidal integration and equivalent currents" (SvfLinearTrapOptimised2.pdf). Linear; no saturation anywhere.

Coefficients (CytomicSVF.h lines 107 to 121 and 143 to 210):

```text
g  = fasttan(pi * clamp(f / fs, 0, 0.499))
k  = 2 - 2 * clamp(res, 0, 0.98)          // 0.99 in the quad form; k is 1/Q, so Q runs 0.5 to 25
if bell: k = k / A                          // A is the linear amplitude, supplied by the caller
a1 = 1 / (1 + g (g + k))
a2 = g * a1
a3 = g * a2
```

Per sample (`stepSSE`, lines 238 to 257):

```text
v3 = x - ic2
v1 = a1 * ic1 + a2 * v3         // band-pass
v2 = ic2 + a2 * ic1 + a3 * v3   // low-pass
ic1 = 2 v1 - ic1
ic2 = 2 v2 - ic2
out = m0 * x + m1 * v1 + m2 * v2
```

Modes, by `(m0, m1, m2)`:

| Mode | m0 | m1 | m2 |
|---|---|---|---|
| Low-pass | 0 | 0 | 1 |
| Band-pass | 0 | 1 | 0 |
| High-pass | 1 | -k | -1 |
| Notch | 1 | -k | 0 |
| Peak | 1 | -k | -2 |
| All-pass | 1 | -2k | 0 |
| Bell | 1 | k (A^2 - 1) | 0 |
| Low shelf | 1 | k (A - 1) | A^2 - 1 |
| High shelf | A^2 | A k (1 - A) | 1 - A^2 |

- `tan` is the rational `fasttan` of section 1.8, computed once per coefficient update; one division makes `a1`.
- **Cutoff modulation.** `setCoeffForBlock<blockSize>` (lines 266 to 315) computes the new `a1, a2, a3, m0, m1, m2` for the end of the block and ramps each **linearly per sample** from the previous block's values (`processBlockStep`, lines 375 to 396). Nothing is smoothed across blocks; the first block snaps. The quad form does the same through Surge's `FromDirect`, so it also gets the cross-block smoothing of section 5.2. It has a low-pass-only version that skips the mix (`CytomicQuad<true>`, CytomicSVFQuadForm.h lines 137 to 173).
- The state `ic1, ic2` is the trapezoidal integrators' equivalent currents; that the filter stays well behaved when its coefficients move is the reason Simper gives for the form. Not verified here.
- Uncertain, from memory of Simper's paper, not re-read: for the shelves the paper also scales `g`, by `1 / sqrt(A)` for the low shelf and `sqrt(A)` for the high, so that the corner stays put as the gain changes. `setCoeff` does not; `CytomicSVFGainAt` (lines 443 to 550), the function that draws the response, does include `sqrt(A)` for the shelves. If the memory is right, the drawn and the heard shelves differ.
- Cost: about 10 operations per sample, no division; the coefficient update is one `fasttan` and one division.

## 7. Paths to cheap oversampled nonlinear ladders, for CalmSynth

What the two synthesizers do to keep the cost down, and the agent's assessment of each for CalmSynth. CalmSynth's decisions as its CLAUDE.md has them on 29 September 2026 frame this: the engine runs at the rate the host gives, with no oversampler of its own until it leaves REAPER; every signal is audio rate, a filter's cutoff included; and computing voices side by side was tried for oscillators and was slower, with the note that it should pay "where the work for each sample is heavy and alike across voices". A ladder filter is that case.

### 7.1 Relative cost, per vector of lanes, per sample at the filter's own rate

Hand counts, approximate; a division costs several multiplies on current x86 (roughly 3 to 5 times the throughput cost of a multiply, from general knowledge, not measured here).

| Filter | Operations | Divisions | Other | Internal rate over host (Surge at its 2x) |
|---|---|---|---|---|
| Surge Legacy ladder | 14 | 0 | 1 cubic | 2 |
| Surge Huovilainen 2010 | 46 | 1 | | 2 |
| Surge K35 | 20 | 2 | | 2 |
| Surge diode (linear) | 45 | 1 | 4 approximate reciprocals | 2 |
| Surge OB-Xd 4-pole | 40 | 6 | 4 scalar atan | 2 |
| Surge Huovilainen 2004 | 210 | 12 | | 4 |
| Surge RK | 900 | 0 | | 8 |
| Surge Cytomic SVF | 10 | 0 | | 2 |
| Vital ladder | 110 | 9 | lookup (4 unaligned loads) | 2 by default |
| Vital diode | 100 | 4 | lookup | 2 by default |

The halfband decimators are cheap by comparison: 12 to 18 vector operations per host sample, **once for the whole mix**.

### 7.2 What they do, and whether to take it

1. **Oversample the voice, not the filter, and decimate the mix once.** Both synthesizers generate oscillators at the raised rate and decimate the sum of all voices a single time, so resampling costs nothing per voice. This is the largest saving either makes. It is also what CalmSynth's host-rate decision already gets from REAPER's oversampling, which resamples the whole plugin once. Worth keeping as the model: an oversampler of CalmSynth's own, when it comes, should be engine-wide as section 2 of CLAUDE.md proposes, not per filter.

2. **Filter-local oversampling.** Only Surge's two older vintage ladders do it, and both do it crudely: sample-and-hold or zero-stuffing in, dropping or four fixed weights out, with no real anti-imaging or anti-aliasing filters. If CalmSynth ever wants a filter-local 2x (for a driven ladder at the host's rate), the proper version is a pair of polyphase halfbands per voice-channel, and with Vital's 2-section-per-branch set that is about 8 first-order allpasses up and 8 down, some 30 operations per host sample: less than a third of a Vital-class ladder run at 2x. Assessment: possible and not ruinous, but it is a new decision against "the host's oversampling" and should be Rory's. Not recommended as a first step.

3. **Solve the linear loop exactly, then saturate once.** Surge's OB-Xd four-pole and K35 and Vital's Sallen-Key all compute the zero-delay feedback solution as if the loop were linear, one division, and then put a single tanh (or atan) on the solved signal. Nobody iterates: OB-Xd's "Newton-Raphson" functions are one linear solve with the nonlinearity frozen at the last sample. Assessment: **take this**. For a four-pole ladder of TPT stages, where each stage gives `y = G in + (1 - G) s`, it is:

```text
S = (1 - G) * (G^3 s1 + G^2 s2 + G s3 + s4)     // the loop output's part that is already known
u = (drive * x - k * S) / (1 + k * G^4)          // the linear zero-delay solve, one division
u = tanh(u)                                      // saturate the solved input once
then the four TPT stages from u
```

  One division and one tanh a sample (plus the stage saturations of item 4, if wanted). A single Newton step on top (evaluating tanh and its derivative once more, and one more division) would tighten the loop at high drive and resonance; worth trying only if the one-shot version is heard to misbehave there.

4. **Saturate the stages cheaply, and only once each.** Vital's `tick` saturates each stage's state once per update and keeps the saturated value for the next sample's feedback sum, so four saturated stages cost eight evaluations, not more. Surge's Huovilainen carries each stage's tanh forward to the next stage the same way. Assessment: take the carrying. For the saturator itself, prefer Surge's clamped `fasttanh` (within 1e-4 of tanh, one division) over Vital's `algebraicSat`, which is not monotonic between x = 2.45 and 3.87 and does not level off. Vital's `futils::tanh` needs no clamp but is ten times less accurate (2.7e-3) and overshoots to 1.008; same cost.

5. **Per-sample cutoff cheaply.** CalmSynth needs a coefficient every sample, as Vital does. Vital pays an `exp2` polynomial plus a 2048-entry Catmull-Rom table read. The table read is four unaligned gathers per vector, and gathers are what cost CalmSynth's side-by-side oscillators their gain. An alternative with no memory access: `g = fasttan(pi f / fs)` is one rational function, and since `g = n / d`, `G = g / (1 + g) = n / (n + d)` needs **only one division** for both. Assessment: take the rational form, and skip it entirely when a chunk's cutoff input is constant (compute once, reuse), which is most of the time. Surge's alternative, per-block coefficients ramped linearly, does not fit "every signal is audio rate".

6. **Coefficient smoothing.** Surge low-passes coefficient targets across blocks (0.2 per block) and ramps within the block; the Cytomic struct only ramps. With every CalmSynth signal already audio rate, a cutoff input is as smooth as whatever drives it, and a smoothing inside the filter would hide the user's own modulation. Assessment: do not take; zipper noise should be the modulator's business.

7. **SIMD across voices.** Surge puts four voices in four lanes and copies each voice's sixteen registers in and out once per block; Vital puts two voices' two channels in four lanes (four voices with AVX2) and never moves them. For CalmSynth, where parameters have two channels as in Vital, a ladder's per-sample work (about 100 operations and a few divisions) is heavy and identical across lanes, which is exactly where the oscillator notes said side by side should pay. Assessment: **take it**, as structure of arrays: for each stage, one vector of states across lanes; coefficients likewise; the gather of a voice's input and the scatter of its output done once per chunk, as Surge does per block, never per sample. Whether lanes are voice-channels (Vital) or voices with a second pass for the right channel (Surge) should follow how CalmSynth's voices are already laid out; Vital's matches two-channel parameters directly.

8. **Halfband design for the day an oversampler is built.** Both synthesizers use the same kind of filter, a pair of allpass cascades (minimum-phase-like, no reported latency). Vital's polyphase form is about half the work of Surge's for the same order, and by the noble identity Surge's coefficient tables, which carry their rejection and transition figures, can be used in Vital's structure unchanged. Assessment: when the IIR option of CLAUDE.md's proposed oversampler is built, use Vital's structure with Surge's steep order-12 set (104 dB) for the last stage and a soft low-order set for earlier stages of a cascade, as Vital does. The linear-phase option is a separate design.

9. **Approximate reciprocals.** Surge's diode uses `rcp_ps`, about 12 bits, for four of its five divisions. Assessment: not worth copying; Rust has no stable portable equivalent without intrinsics, and 12 bits inside a resonant loop is a risk for a small saving.

10. **Not in either synthesizer, offered as a musing.** Antiderivative antialiasing (ADAA) reduces the aliasing of a memoryless saturator at the base rate for about one extra evaluation and a division, and would suit the input tanh of item 3 at the host's rate. Inside a zero-delay loop it is awkward, because first-order ADAA adds half a sample of delay that the solve would have to account for. Worth knowing about if a driven ladder at 1x aliases audibly and the oversampling decision stays as it is; not worth building first.

## 8. Uncertainties, collected

- sst-basic-blocks was read from a fresh clone at Surge's pinned commit, not from repos\surge, where the submodule is empty.
- The RK ladder's half steps where RK4 has a full step: not checked against the original.
- The attribution of Huovilainen 2010's structure to the 2006 Computer Music Journal paper is from memory.
- The Surge diode ladder's use of the previous sample's feedback terms: not traced through Pirkle's derivation.
- HalfRateFilter's transition-band figure is assumed to be a fraction of the doubled rate; the passband edge given for 48 kHz follows from that assumption.
- Vital's halfband coefficient sets carry no stated rejection; their names were read as equivalent FIR lengths.
- Cytomic shelves and the missing `sqrt(A)` warp of g: from memory of Simper's paper.
- Hand counts of operations are approximate and from reading; nothing here was benchmarked.
