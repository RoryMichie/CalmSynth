# Analysis

The command line's tools for measuring sound, in cli/src: what each measures and how, what it has found, and what is planned. The commands themselves are listed in docs/cli/commands.md, section 8.

Claude cannot hear, so every measure stands in for an ear, and every report is worded for a person as well: a player reads the same words, and the region list is meant as a way into spectrograms for one who cannot see them. Three things a single snapshot of a sound misses, and which the later tools answer: fine change over time (a growl, an FM bell, or a plucked string is mostly movement); where two sounds differ, not only how far, so that the report says which parameter to turn; and what happens inside the patch, which the engine computes exactly but which the sound shows only through what it shapes.

The fitter's purpose is to design a sound outright, not only to close the last few dB: it makes deconstructing other sounds precise.

## 1. Reading and writing sound

A WAV is read (hound) as whole numbers of 8 to 32 bits or 32-bit floats; one channel is heard alike on both sides, and more than two are read as the first two (analysis.rs, `Sound`). Renderings are written as two channels of 32-bit floats. Transforms are our own (dsp/src/fft.rs), real input, power-of-two lengths.

### 1.1. Spectrograms

`--png <file>` on `analyze`, `compare`, and `render` writes a spectrogram (picture.rs, png crate): time left to right, frequency up the picture, loudness as colour over 100 dB. The picture is at least 960 columns wide, the hop shortened for a short sound, and at most 1600; one column per 256 samples drew half a second as a strip 93 pixels wide. The axis is logarithmic from 20 Hz at the bottom to half the rate at the top, with faint lines at 50, 200, 500 Hz and so on and brighter ones at 100 Hz, 1 kHz, and 10 kHz; `--linear` makes it linear from 0 to half the rate, with a faint line at each kilohertz and a brighter one at each five, where a harmonic series, FM sidebands, and aliasing products are evenly spaced. Time is marked at 1, 2, or 5 of a power of ten seconds, the finest step leaving at most 12 lines, brighter at each fifth: half a second is marked every 50 ms. `compare` adds the difference: red where the patch is louder, blue where the target is. It draws the pair too, `<stem>.pair.png`, the picture to read first: the target on the left and the patch on the right, 780 columns each over the same moments (the shorter with silence after it), a white line between, on one colour scale, with both sides under both mids where either sound has a side. Two pictures drawn alone are each scaled to their own loudest, and a width or a part that one has and the other lacks had to be found across two files; beside each other, the same rows across and the same moments down, a sound that matches looks the same in both halves.

Each panel is 480 rows. Where a sound's channels differ, its side, half their difference, is drawn as a second panel under the mid, below a white line three pixels high, on the same colour scale, so a width, a stereo delay, or a chorus shows; a side 60 dB or more under the mid by peak is left out, and a mono sound is one panel. The difference compares the sides too where either sound has one.

Each row is drawn from the smallest transform of 256 to 8192 points whose bins are no wider than `--resolution` allows, and never finer than the row itself:

* `balanced`, the default: an eighth of the row's frequency, about two semitones. At 48 kHz, 8192 points (170 ms) below about 95 Hz, halving each octave up, 256 points (5 ms) from about 1.5 kHz.
* `time`: half the row's frequency. 2048 points (43 ms) at 50 Hz, 256 from about 375 Hz: onsets, a kick's drop, and a formant's sweep show, harmonics blur together.
* `frequency`: the row's own width, a quarter-tone on the log axis, which was the only choice before. A low note's harmonics stand apart, but every row below 730 Hz is drawn from 8192 points and below 1.5 kHz from 4096, so anything faster than 85 to 170 ms is smeared there; on a half-second bass with a 25 ms formant sweep and a kick at 40 ms it showed neither.

A Hann window of each size is run at every column, and powers are divided by the window's sum squared so that a steady tone reads the same level from every size; noise reads 3 dB higher for each halving of the size, so a noise floor rises with frequency on the log axis, as in a constant-Q picture, a wider band gathering more of it. On the linear axis every row is as wide, 50 Hz at 48 kHz, which `balanced` keeps up to about 400 Hz and shortens above. A row spanning bins takes the loudest; a row narrower than a bin reads the parabola in dB through the three bins about its middle, a Hann window's peak in dB being near a parabola, so rows sharing a bin rise and fall smoothly rather than in steps.

### 1.2. How a report is said

Every report is a tree (cli/src/said.rs, `Said`): a line with the lines under it, a branch such as the envelope holding its three lines, a list such as the checkpoints holding an item a line. Printed, a branch's lines are indented two spaces under it and a list is one line, its items after a colon joined by commas. `--tree` on `analyze`, `compare`, `differ`, `partials`, and `movement` prints the same tree as JSON, an array of nodes each its `text` and its `children`, which the controller shows as a tree view and saves as a report (docs/controller/dialogs.md, section 11); `--json` prints the measurements themselves instead, and the two exclude each other.

## 2. Taps

cli/src/tap.rs; in the engine, `Engine::process_tapped`. `render --tap "<module> <port>"`, `compare`, and `analyze` given no file (`partials` and `movement` too) listen to a module's input as the module hears it (its rest, every connection, its map taken, so a pitch is said in hertz and an input in dB as the gain its dB are), or to its output, through the rendering, without touching the patch. The port is named after the module; where an input and an output share the name, the output is taken unless "in" or "out" follows: "filter1 cutoff", "lfo1 out", "voice sum audio in". A module's name may have spaces, every split being tried; a last word of "in" or "out" is the side unless no port is found that way and it is the port's own name, as a function's output "out" is ("free fn1 out"; the controller always adds the side, "free fn1 out out"). A name that begins no module says so and lists the modules there are.

In the engine, `process_tapped` hands a listener each tapped port's buffers after every span: a per-voice module's for each voice sounding, with its key and which press its note was (`TapHeard`, `TapVoice`, `Tapped`). A module of two halves is tapped by its own port numbering (`document_outputs`). The plugin does not use it; `process_with` is `process_tapped` with nothing tapped. calmsynth-render's `notes::render` takes the taps and gives `Rendered::traces`, lined up with the sound, the latency taken off.

Each tap is said a line for each note of a per-voice module, from the span its voice began to sound in until it stopped, or one line for a global module:

* its range, mean, and where it was lowest and highest;
* its value at 0, 5, 10, 20, 50 ms and on to 100 s, and at its end;
* whether it repeats: at a pitch, by the analysis's YIN; or else slowly, by YIN over the whole trace smoothed by a millisecond's mean taken three times and sampled once a millisecond, the longest period half the trace (without the smoothing, a saw at C3 read a false 26 Hz folded down by the sampling).

Notes that say the same are said once, "Alike for 2 more", with the others named. A number a millionth of the signal's size is said as 0. `--tap-wav <folder>` writes each trace as a WAV of 32-bit floats, its numbers as they are, for `analyze`.

A tap catches the commonest mistake, a modulation that does not do what was meant, directly: in its first use, a cutoff meant to be multiplied 1 to 4 by an LFO had been made adding, as a cutoff's connections add, and the tap said the cutoff moved by 1 to 4 Hz and did not repeat, where the sound alone would only have lacked its wobble.

## 3. `analyze`

cli/src/analysis.rs. Of one WAV, or, given no file, of what the patch plays, with `--notes` or `--midi` and the rest of what `render` takes, what the taps heard said first, then how long it played; a file and notes together are refused. `partials` and `movement` play the patch the same way. Of the sound:

* **Level**: peak and RMS; then loudness (section 5).
* **Envelope**: power in 10 ms frames every 5 ms, from the mid. The onset is the first sample within 60 dB of the loudest, on either side. Then the time to the loudest moment and its level; levels at checkpoints from 10 ms to 20 s (0.01, 0.02, 0.05, 0.1, 0.2, 0.3, 0.5, 0.75, 1, 1.5, 2, 3, 5, 7.5, 10, 15, 20 s) in dB from the peak; the length until it has fallen for good 60 dB below its peak; and the last fall as a rate in dB a second, from where it last passes 20 dB down to where it last passes 50, said as the time to fall 60 dB.
* **Pitch** by YIN, the difference function computed by correlation through our own transform, over frames of twice the longest period of 30 Hz, over at most two seconds from where the sound is first within 3 dB of its loudest (for a pluck, its peak; for a held note, its start; for a swell, from 0.7 of a straight attack). Measuring from the loudest moment itself failed on a held note with no envelope, loudest wherever wave and frames lined up, even in its last 40 ms with no room for a frame. Said as a note with cents, its spread in cents, and its periodicity, 0 to 1.
* **Harmonics** (16 by default, `--harmonics`) over the same stretch, by Welch's power spectrum (Hann windows, half overlapping): the energy of the window's main lobe about the loudest bin within a quarter of the fundamental of each harmonic's place, so a harmonic between bins is not heard quieter (a test caught half a dB of scalloping). Each in dB from the first. The last window ends where the stretch does, and a stretch shorter than a window has one of its own length: the last window once ran past the stretch, filled out with nothing, a step where the window was still a hundredth open, which leaks as a step does, at 6 dB an octave, and read a pure sine's harmonics at -92.5, -98.6, and down to -114.9 at the sixteenth (Rory: harmonics at -88 on a sine); whole, they read -155 and below. Each harmonic also has the analyser's floor there, `harmonic_floor`: what a pure sine at the pitch, as long, half of full scale, measures, the window's own leakage. A harmonic within 3 dB of it, or under -140 dB, past 32-bit samples' rounding, is said as under the analyser's floor, a run of them once ("4 to 16 under the analyser's floor"), and `compare` makes no difference of one. The floor is of a steady sine: a sound that moves within the stretch spreads about its partials, and that spread is the sound's, not under the floor.
* **Spectrum**: third-octave bands from 25 Hz in dB from the loudest; the centroid; the 85 percent rolloff; the flatness, 0 a pure tone to 1 white noise; and the centroid at each checkpoint.
* **Stereo**: correlation, -1 to 1, and how far the sides are below the middle in dB.

`--json` gives all of it.

## 4. `compare` and the distance

cli/src/compare.rs. `compare` renders the patch at the target's own rate, so nothing is resampled, then:

1. **Lines up** (`line_up`): moves the patch to begin where the target does, each onset being the first sample within 60 dB of its own peak (`--no-align` leaves them).
2. **Levels**: brings the patch to the target's integrated loudness (section 5), by RMS where either is too short or quiet to be gated, and says how many LU or dB the patch was against the target before (`--no-level` leaves them).
3. **Measures** the distance (section 4.1), every `analyze` measure side by side as the patch against the target, and the regions where they would be heard to differ (section 6). `-o` writes the patch's rendering as compared.

`differ <file> --against <target>` does all of it for two files of one rate, the first called the patch.

### 4.1. The distance

At each of five transform sizes, 256 to 4096 (a multi-resolution spectral distance), over magnitude spectrograms:

    convergence = || |S_patch| - |S_target| || / || |S_target| ||        Frobenius norms
    mean dB     = mean over bins where either is within 80 dB of the loudest
                  of | dB(patch) - dB(target) |

and, moment by moment, every moment counting alike however quiet, over the moments where either is within 80 dB of its loudest moment:

    shape dB    = mean | dB difference | of each moment's spectrum taken against
                  its own loudness, over the bins within 60 dB of that moment's loudest
    level dB    = mean | difference of the moments' loudness in dB |

each the mean over the five sizes. The first two weigh every bin against one floor 80 dB under the loudest moment, so a fade 40 dB down sits mostly on the floor and its differences vanish: a saw whose second half is a sine 40 dB down reads 0.008 in convergence and 2.4 dB in the mean, but 8.9 dB in shape. The moment-by-moment pair lets a fade be measured and fitted as the ear follows it. `compare` says all four.

## 5. Loudness

cli/src/loudness.rs, ITU-R BS.1770-4 and EBU R128:

* K-weighting's two stages derived at any rate from their analogue prototypes by the bilinear transform, as libebur128 does; at 48 kHz they are the standard's own coefficients.
* Integrated loudness over 400 ms blocks every 100 ms, gated at -70 LUFS and then 10 LU under the first pass; none for silence. A sound shorter than a block is one block of itself.
* The most momentary (400 ms) and short-term (3 s).
* The loudness range by EBU Tech 3342: short-term blocks gated at -70 and 20 LU under, the 10th to the 95th percentile.
* True peak, four times oversampled by a Blackman-windowed sinc of 64 taps, in dBTP.

`analyze` and `render` say it after the level. Levelling by loudness in place of RMS matters for the fitter: it compares thousands of renders with a target, and RMS lets a few loud peaks decide. A short decaying note may read its short-term maximum under its integrated loudness, which is right: every 3 s window holds its tail, which the gate leaves out of the integrated.

## 6. The comparison by region

cli/src/regions.rs; in `compare` after its distance, and in `differ`. Where and when two sounds would be heard to differ, as a mix engineer would say it:

    bands: one ERB wide (Glasberg and Moore's ERB-rate), from 50 Hz to 16 kHz
           or 0.45 of the rate, about 38
    frames: about 85 ms (a power of two), every eighth of that
    cell level: the band's mean square by Parseval, as dB SPL with full scale 100 dB
    floor:  each cell no lower than what would hide it: the threshold of hearing
            (Terhardt's fit to ISO 226), or the most the other bands mask it,
            15 dB under a band, and 8 dB more for each ERB above it, 20 below
    smoothed over three frames
    cells apart by 3 dB or more, joined to their four neighbours alike,
          into regions of four cells or more
    rank by the sum over cells of (dB apart * seconds)

Working in dB SPL per ERB band, each no lower than what would hide it, rather than in sones, keeps the numbers a mix engineer's. Each region is said with its times, its edges in hertz, the parts of the spectrum it spans (sub below 60 Hz, bass, low mids from 250 Hz, mids from 500, upper mids from 2 kHz, presence from 4 kHz, air from 6 kHz), how much louder or quieter on average and at most, and where; a region spanning several parts is said part by part too, each line whole in itself. Over all: the mean apart where either is heard, and the shares louder and quieter. `--json` has them.

On patches/piano.calmsynth at C2 against the same without its unison's detune: the detuned 9.5 dB quieter over 117 Hz to 11.8 kHz, the presence and air only in the first 0.19 s, the upper mids to 0.85 s, below that through the note, the order its harmonics drain in.

## 7. Partial tracking

cli/src/partials.rs, `partials <file.wav>`: each sinusoid of a sound followed through time, after McAulay and Quatieri.

    spacing  the closest partials to tell apart: the sound's pitch by YIN,
             --hertz, or 100 Hz
    frames   six periods of the spacing (256 to 65536 samples), a quarter of a
             frame apart, under a 4-term Blackman-Harris window (sidelobes 92 dB
             down), padded to at least twice the frame
    peaks    local maxima 12 dB over the frame's median and within 85 dB of its
             loudest (deeper, the sidelobes carried a track born of the first
             click on through the sound), placed by a parabola through three
             bins in dB
    linking  frame to frame, nearest first, within max(3 percent, a bin), at
             most 0.4 of the spacing; a track sleeps through two frames;
             then a track joins one beginning within a quarter second of its
             end at its frequency, as a partial of strings in unison beats away
             at the bottom of a beat

Of each track of four frames or more: its frequency weighted by amplitude and its peak, both from frames wholly within the sound (a falling note is loudest in the frames half before it, which read it quieter and pull its frequency); its fall to 60 dB, as the slope over its first 15 dB from its peak and as the slope after; and its drift in cents between the medians of its first and last three loud frames.

**Harmonic series.** A search over the first partial (60 cents about the pitch) and B (0, and 1e-6 to 1e-2) for the most loud partials within 15 cents of

    f(n) = n * f1 * sqrt((1 + B n^2) / (1 + B))

the string module's law; then a fit by least squares in n^2 weighted by amplitude, taken only where three harmonics hold three quarters of the partials by loudness. Otherwise each partial is a ratio to the lowest loud one, as a bell's. Said: f1, B, and the spread of the harmonics from the fit in cents.

**Noise**: the power between the peaks' main lobes, made up for the bins the lobes take, beside the partials', over stretches from the onset (0 to 30 ms, 30 to 100 ms, and on), with its centroid, from frames ending within the sound. The noise is measured this way rather than by resynthesis and subtraction, which would need each partial's phase followed exactly.

`--count` the loudest to say (24), `--json`.

Mistakes found and mended in making it, each held by a test: the lobe taken as 8 padded bins where padding was two to four times, leaving half each lobe as noise (a pure stiff tone read 25 dB of noise); the fit numbering a stretched series by division from the pitch, so piano partial 16 was called 17 and B came out nothing; and the fit unweighted, which let the faint top partials, n^2 pulling hundreds of times harder and beyond the 24th that the string fits its allpasses to, take B to 2.9e-4.

On patches/piano.calmsynth at C2 held 3 s: B 3.715e-4 against the 3.69e-4 its function of the key asks for; the first partial 65.47 Hz; 32 harmonics within 1.6 cents of the fit by loudness; the hammer's noise 47 dB under the partials and centred at 12 kHz in the first 30 ms, the strings ringing 70 dB over it, and the dampers 37.5 dB under from the key's release; harmonics 13 to 15 falling 60 dB in 0.3 to 0.5 s early and 2.9 s after. The first partial drifts down 27 cents, which is the unison: with the strings' detune at 0 it drifts 2.3 cents.

## 8. The movement within a sound

cli/src/movement.rs, `movement <file.wav>`: the modulation spectrum, how the sound's level, each part of its spectrum (the region list's names, those within 40 dB of the loudest part), its brightness (the centroid in octaves), and its pitch (in cents) move, over where it is within 50 dB of its loudest.

    levels   frames of about 43 ms every 5 ms: five periods of a note at
             120 Hz (20 ms frames saw a different slice of each period of a
             130 Hz saw and flickered into a false 31 Hz)
    pitch    YIN every 10 ms; a frame more than 300 cents from the middle is
             taken for an octave or fifth mistake (which had read a piano's
             pitch moving 1250 cents)
    each series: the best parabola taken out (a decay, steady or bending)
             range = its 5th to 95th percentile
             spectrum: Hann-windowed, padded four times, between
                 max(0.2 Hz, four periods of the stretch) and 25 Hz
             rate = the strongest peak, or the lowest of which it is the
                 2nd or 3rd multiple where that holds 0.3 of it, placed by
                 a parabola in log power
             share = power at the rate and its first eight multiples, a bin
                 either side, beyond what so many bins hold by chance
             a rate is said only where share >= 0.3, range >= 0.5 dB, and it
                 truly repeats: the series less its mean over a period is like
                 itself a period later and unlike itself half a period later,
                 the one correlation over the other by 0.6 (a sine gives 2,
                 a saw 1.5)

Without the chance and the repeat test, a 3 s piano read its decay's bend as a rate at 0.66 Hz holding all its movement, and a note changing at 1 s read as 1.76 Hz.

**A unison's beating.** Each harmonic of the pitch's level every 10 ms, in a transform of six periods that keeps harmonics apart but not a unison's copies of each; its rate as above; the rates fitted as n times one rate through nought, weighted by share, three times keeping those within a quarter of the fit; said as the cents between the closest copies, 1200 log2(1 + r / f0), where three or more harmonics and half of those that beat agree.

Found: on the piano's C2, copies 2.6 cents apart, 5 of 6 harmonics agreeing, its strings set 2.5 cents apart. On a sine at 4 Hz multiplying a cutoff: presence and air moving 12 and 20 dB at 4.00 Hz, brightness 0.78 octaves at 3.97 Hz. On a wobble bass (a saw of 16 copies at random phases through a low pass resting at 8 kHz, a 2 Hz sine multiplying its cutoff from 0.05 to 1, C2 held 4 s): the wobble heard at 2.00 Hz from the upper mids up, moving 30 to 47 dB, at 1.97 in the mids and 2.01 in the brightness; the bass and sub, below the lowest the cutoff reaches, moved 7 to 14 dB at no steady rate, the copies' beating; no unison's beating found, as each harmonic beats at many rates at once; and the pitch moved 23 cents at 2.01 Hz, partly real (a moving filter's phase is a moving delay, so a bend) and partly YIN among 16 copies.

So: a wobble of 10 dB or more is heard through a unison's flicker; four periods are needed, 2 s at 2 Hz; a wobble changing its rate is said at its strongest rate or none, and following it would want the analysis in windows; a detune is read from two or three copies on a steadyish tone, and a hypersaw's by rendering it with two.

## 9. Sweeps

cli/src/sweep.rs, `sweep <module> <input or setting> <from>..<to>`: the patch played at each of `--steps` values (9), each on a copy edited by calmsynth-editing as a file session edits, so neither a file nor a live instance is touched; the steps play as many at once as there are threads. An input is swept by its rest, a number setting by its value, a whole one by values rounded and kept in bounds, and `macro <n>` by the macro. Values joined by commas may be given instead; a choice or a switch with none given goes through every option. Values are spread by ratio where the unit is hertz or seconds and both ends are above 0, evenly otherwise; `--spacing` overrules.

Measures (`--measure`, by default loudness, pitch, and brightness, and heard first against a target): loudness (integrated, by RMS where it cannot be gated), peak (true peak), pitch, brightness (the centroid), rolloff, flatness, attack (onset to peak), length, decay (60 dB at the last fall's rate), width (the sides below the middle), harmonic2 to harmonic32; and against a target, `--against`, each step lined up and levelled as `compare` does: heard (the region comparison's mean dB apart) and distance (the multi-resolution convergence).

Said step by step, then each measure's shape: a zigzag that turns only where it comes back by about the least change heard (1 LU or dB, 5 cents, 5 percent of a frequency, 10 percent of a time, 0.02 of flatness: rough figures from the literature on just-noticeable differences); its rises and falls between turns or, past four, how many turns and where highest and lowest; where it moves most from one step to the next; and runs of three steps or more over which it changes less than is heard, where the parameter does nothing an ear would know. Against a target: where the distance is lowest, between the steps by a parabola through the lowest and its neighbours (in octaves where spacing is by ratio), and its dips, any of which a fitter could settle in, a dip being a turn by 0.25 dB heard or 0.01 of convergence. A choice has no order, so its shape is its highest and lowest only.

Found: a saw through the ladder at C3 against a target with its cutoff at 1500 Hz and pitch 0.3 semitones up; the cutoff swept 200 to 8000 Hz found the lowest at 1496 Hz, 1513 between steps, one dip, by both measures. The pitch swept -2 to 2 semitones in 41 steps found one dip by convergence and six by heard, the region measure jagged by half a dB step to step, its 3 dB cells and masking thresholds being steps of their own. So heard is the measure to read and convergence the one to search with; and pitch is to be measured and set, not searched, as Turian and Henry (2020, "I'm Sorry for Your Loss: Spectrally-Based Audio Distances Are Bad at Pitch") found of spectral distances generally.

## 10. The fitter

cli/src/fit.rs over cli/src/cmaes.rs: `fit --param "<module> <part> <from>..<to>" --target <note>=<file.wav>`, each given again for more, turns only the parameters named, each within its range, until the patch is as close as it comes to each target, a recording of one note. The player (or Claude) builds the patch with the modules they judge will bring it close, from a model of the sound the fitter does not have, and names what may change; the fitter changes nothing else, and fits continuous parameters, not structure. A parameter is an input's rest, a number setting, or a macro (cli/src/knob.rs, shared with the sweep).

**Notes.** Each target is one note and its recording ("C3=target.wav", "C2:2=low.wav" held 2 s; `--length` otherwise, 1 s; `--velocity` 0.8), and a fit may have several, such as C2 and C6 for a keys patch, where the extremes show the sharp edges of tight values, as in FM. One note cannot tell a value from how it follows the key (a cutoff of 1000 Hz untracked and 500 Hz tracked sound alike at one note), so anything following the key or velocity needs two notes or more.

**The search.** CMA-ES as Hansen's tutorial (2016) gives it, with its default constants:

    n parameters, each searched from 0 to 1 across its range,
        in octaves for hertz and seconds where the range is above 0
    lambda = 4 + floor(3 ln n) candidates a generation (--population)
    the mean moved toward the best half by log weights
    the step size by the length of its evolution path,
        chi_n = sqrt(n) (1 - 1/(4n) + 1/(21 n^2))
    the covariance by rank-one and rank-mu updates,
        taken apart each generation by Jacobi's rotations
    first spread 0.25 of each range (--spread), or one per parameter
    random numbers by SplitMix64 and Box-Muller, so one --seed (1) fits
        the same on every machine whatever its threads
    a candidate beyond its range is played at the edge and costs
        4 * (how far beyond)^2 more
    stop: the budget (--budget, 100 + 150 n evaluations); the cloud under
        1e-4 of the ranges across; the best of a generation unmoved for
        10 + ceil(30 n / lambda) generations; or an exact match

CMA-ES alone, not Nelder-Mead: it works from one parameter up, most fits name 5 to 50, and the heard distance's roughness favours a cloud over a simplex.

A generation's candidates are played at every note at once on as many threads as there are (`fit::THREADS`, or all), each rendering as long as its target, lined up and levelled as `compare` does (`--no-align`; `--no-level`, for fitting a level). The target's spectra are worked out once (`compare::spectra`, `distance_between`).

**The score.** Each note's distance is the mean of four, each over what it was at the start, so 1 is where the fit began and no one note or measure decides: the spectral convergence (which the loud moments rule), the mean dB apart, and moment by moment the spectra's shapes and the levels (so a fade steers the fit). A measure all but nothing at the start, as the shape of two sounds differing only in level, is left out of that note's mean, where dividing by it misread a level found exactly. The notes' mean is minimised, or with `--worst` the worst note, which is fairer but rougher for CMA-ES. A fit measures its start too and keeps it where nothing beat it, since the cloud's candidates never include the start.

**Choices.** `--choice "<module> <setting>"` (every option) or `"<module> <setting>=<a>,<b>"`, again for more, at most 64 combinations: each combination is fitted briefly from the same start (`--choice-budget`, a quarter of the budget), every one measured against the patch as it stood, and the best fitted in full from where its brief fit came to.

**What it says.** A line every ten generations; then each parameter from where it began to where it went, warning at a range's edge; each note's heard distance, convergence, and dB apart, before and after; and the commands that keep it, or with `--keep` keeps it, a macro said for the host to set. A parameter in semitones is warned of, pitch being measured and set, not fitted. A fit that cannot play its result says which step failed. A best that the fit's own measure, of spectra, ranks nearer but that is heard further from the targets, by the mean of their heard distances, does not replace the start: the fit says so, with both distances, and the patch stays where it began. With `--table` the start's table is solved afresh, so even a fit that keeps to its start can end heard further off than the patch as it stood with its own table; then `--keep` keeps nothing, and says so with both distances.

Found: a saw through the ladder at C2 and C5 against its own render at cutoff 2200 Hz, Q 2, drive 3 dB, from 1000 Hz, 0.71, 0 dB: 2200, 2, and 2.999 in 504 evaluations, 3 s, heard 0.00 dB apart from 10.7 and 12.7. Against the state-variable low pass at 1800 Hz and Q 1.5, which a 24 dB ladder cannot be: 2498 Hz, Q 0.85, drive at the -12 dB edge, heard 2.0 and 2.8 dB apart from 14.6 and 17.0, in 3 s. A saw against a target made with a square, the shape a choice and the cutoff fitted: the square at 0.003 of where it began against 0.67 for the triangle, then the cutoff exact, in 2.5 s.

### 10.1. Fitting a wavetable

cli/src/tablefit.rs, `fit --table <module>`: a wavetable oscillator's table fitted among the parameters, or alone. Copying the recording into the table would match perfectly and is not what is wanted; the table is to carry the timbre and its morph and leave the rest to the modules meant for it.

The table enters the sound linearly and the curve through it does not, so by variable projection (Golub and Pereyra) CMA-ES searches the curve and the other parameters, and for each candidate the best table is solved, after Horner, Beauchamp, and Haken's multiple wavetable synthesis (1993):

1. Every frame shares one set of phases, the target's own at the loudest period of its first note, each harmonic's relative to the fundamental's, so between frames each harmonic's size moves in a straight line whatever the oscillator's interpolation and nothing hollows. (Vital's file import gets the same by overriding every frame's phases, vital/src/common/wavetable/file_source.cpp.)
2. Each target is cut into periods about 10 ms apart from a period after its onset, its pitch searched within half an octave of the note written, so no octave is mistaken. That search, YIN on one period in the middle, is then refined to the pitch within 3 percent whose first 200 harmonics gather the most of the spectrum from the onset on, the square root of each harmonic's magnitude summed, in steps of a cent and between them by a parabola: a buzz whose periods wander by a percent or two has its mean and not one period's. One period of such a buzz read 43.10 Hz where the note held 43.88, which put its 400th harmonic eight harmonics off; a lag over the whole note does no better, its dip a flat floor two percent wide.
3. Each candidate is played first with a probe: every frame alike, shaped as the targets are on average, every harmonic at least 40 dB under the loudest, at a saw's power (0.64), so a saturating filter meets something like the sound. A flat probe in one phase is a spike ten times a saw's height, and through the ladder read the top 5.6 dB loud. A tap on the frame input says where along the table each period was, and each harmonic out over each harmonic in is what the patch does to it, H.
4. Each harmonic's sizes in the frames are a least-squares solve:

        minimise over a[0..F], for each harmonic k:
            sum over times j of (H[j][k] * ((1 - s[j]) a[f[j]] + s[j] a[f[j] + 1]) - T[j][k])^2
          + smooth * (sum over j of H[j][k]^2) / F * sum over f of (a[f + 1] - a[f])^2
          + a pull toward 0 at 40 dB under what the patch hears of an average harmonic
        the frame input at time j is f[j] + s[j] frames along; T the target's harmonic

   a tridiagonal system, solved by Thomas's algorithm, from the notes whose half rate the harmonic is under. The pull leaves out a harmonic the patch silences, as above a cutoff, rather than making it of noise. Sizes below 0 become 0.
5. Each frame is brought to a saw's power unless `--table-levels`, so loudness over time comes from an envelope and not the table. `--table-frames` 8, `--table-smooth` 0.1, `--table-harmonics` 256. `--table-until <seconds>` solves from only the start of each target, since a reverb's tail is made of earlier frames and breaks the solve's assumption that each moment comes from the table at that moment; the reverb is then fitted with everything else.
6. The candidate is played with its table and measured as before.

Kept from copying by few frames, a curve through them that is the patch's own frame input and what modulates it, the smoothing, frames of one power, and fitting more than one note: a table copied from one note carries that note's formants and is wrong at another, where a fixed filter is right.

It says each frame's brightness, and `--keep` writes the table to a WAV in the temporary folder and loads it.

Found: a wavetable oscillator whose frame an envelope sweeps over 0.6 s through the ladder at 3 kHz, the target's table a saw then a square, the start a sine: solved alone at C3 and C5 in 0.6 s, heard 0.54 and 0.69 dB apart from 35.5 and 22.3, its frames from a saw (second harmonic 0.45 of the first, against 0.5) through 0.27 three sevenths along (0.29) to a square. With the attack started at 0.2 s and the cutoff among the parameters: attack 0.615 s, cutoff 2869 Hz against 3000, the table taking a little of the filter's slope, 252 evaluations, 11 s.

### 10.2. On a real recording

A note with distortion, a reverb, and a light chorus before them (note.wav in the knowledge base's root): C4 less 5 cents, flat at -14 dB until about 0.95 s, then a steady fall of 12.6 dB a second dipping every half second, correlation 0.26. What it taught:

* The note's length matters: a guess of 0.8 s left the fit 7 dB heard from the target with the release at its range's edge standing in for the tail; at 0.95 s the release came out 4.9 s, as the level said.
* Effects' order matters: distortion after the chorus brought the drive from 0 to 12 dB, distortion intermodulating the chorus's copies into the energy between harmonics the target has.
* A reverb breaks the table's solve, hence `--table-until`.
* Structure the patch lacks cannot be fitted: the energy between harmonics was 30 dB short (vinyl noise in the recording) and the fade wobbled at 1.86 Hz in level and 0.96 Hz in presence and air (an LFO on a filter), which the region list and `movement` had both named. With pink noise and a low pass under a 1.86 Hz sine added (patches/note fit 2.calmsynth, fifteen parameters and the table, 2340 evaluations, 2 min 53 s), 5.46 dB heard. A sweep of the LFO's rate from 0.5 to 4 Hz then found no dip, because the old distance weighed each moment by how loud it was and the wobble is 20 to 50 dB down; the moment-by-moment measures were added for that, and with the distortion's shape and the noise's colour as choices the fit reached 4.92 dB heard (patches/note fit 3.calmsynth). The structure is near what it can do at 4.9 to 5.4 dB, and at that nearness the fitter's measure and the ear agree only loosely.
* A chorus's copy is a delay moving as D + A sin(2 pi f t), so its pitch moves by a ratio of up to 2 pi f A: at 7.3 ms depth, 0.62 Hz gives some 48 cents and 2.82 Hz some two semitones, which is heard as out of tune. Nothing measured it: the distances, the spectral measures, and YIN all follow the dry sound, which outweighs the copy.

### 10.3. The fitter as the controller runs it

cli/src/fitjob.rs, `fit --setup <file.json>`: the whole fit from a JSON file, said a line of JSON at a time, keeping nothing (the controller writes the result, or does not; docs/controller/dialogs.md, section 10). The setup: targets (a note and a file each); parameters (module, input or setting or a macro's number, range, an expected value it starts from, its value now unless given, and a confidence, low, middle, or high, its first spread 0.35, 0.15, or 0.05 of the range, `cmaes` taking one spread per coordinate); choices (every option, or those named); a table and its options; the minutes it may take (3); the notes' mean or worst; levelling and aligning (on); the seed; the threads (0 for all); the note's length and velocity; and a folder for the best.

The lines: `started`, with the evaluations the minutes allow (one evaluation timed, a generation played side by side on the threads); each combination of choices as it ends; each `generation`, with the fit's measure of the best, its heard distance worked out every fifth generation and whenever the best comes a tenth nearer, and for each parameter the cloud's middle and the best, the cloud's spread along it as a share of the range, and how far the score follows it among the candidates (the magnitude of Pearson's correlation, smoothed as 0.7 old plus 0.3 new each generation), and in words: settled (spread under 0.03), little difference (from the fifth generation, following under 0.15), or searching; `listen`, the best written as a WAV to be heard, when it has come a tenth nearer and three seconds have passed since the last; and `done`, with each parameter's value and the command that sets it, the choices made, the table's file, and each note's heard distance before and after; or `error`. `stop` on its input stops it at the end of the generation it is in, as the time running out does; the optimiser can be stopped from outside and says its middle, spreads, best, and candidates each generation.

Found: the ladder at C2 and C5, stopped after 4 s: cutoff 2211 Hz, Q 1.91, drive 3.05 dB, against 2200, 2, and 3.

## 11. Tests

The command line's own (`cargo test -p calmsynth-cli`):

* taps: numbers to four figures, keys named, a 4 Hz sine heard repeating every 0.25 s, a saw at C3 heard at its pitch and not also slowly, a fall heard not to repeat. testing/tests/taps.rs: the master's input tapped is the sound to the bit, as is the sine feeding it, in blocks of 333; each note of a per-voice module its own trace with its key, which press, and its start on its press's sample; a gain's amplitude resting at 0.5 and multiplied by a sine's modulation from 1 to 3 heard from 0.5 to 1.5 to the bit; a module of two halves tapped by its own numbering; a tap on a port the patch has none of passed over.
* partials, seven: three partials falling 60 dB in 1, 0.5, and 0.25 s found within 0.5 Hz, their falls within a tenth, their peaks within 0.3 dB, numbered 1 to 3 of 200 Hz with no stretch; a stiff string of 15 partials, f1 110 Hz and B 4e-4, found within 0.05 Hz and 5 percent, its tenth 33.6 cents sharp within a cent; noise 20 dB under a sine measured within 1.5 dB and centred within a tenth of 12 kHz; a stiff tone of 20 partials with no noise leaving none within 50 dB, every partial numbered and B found; two sines 1 Hz apart beating to nothing every second, one partial; a sine rising 20 cents heard to drift so within 2; a bar's three modes, no harmonic series, their ratios within 0.2 percent.
* regions, four: a sound against itself differs nowhere; a 4 kHz tone 30 dB down added from 0.5 to 1 s found there within 60 ms, louder, its worst within a sixth of an octave of 4 kHz, said part by part, the clicks of its start heard as a region under 1 kHz, and the other way about quieter; a tone at 15 kHz at 40 dB SPL (below hearing) and one at 1.1 kHz 44 dB under a 1 kHz tone (masked) make no region where the same at 4 kHz does; the bands one ERB, about 35 Hz at 100 Hz and 133 at 1 kHz.
* movement, eight: a tremolo 6 dB either way at 4 Hz heard at 4 Hz within 2 percent, moving 11.4 dB within a tenth; a wobble falling 20 dB each third of a second heard at 3 Hz and not a multiple; a steady fall, no movement and no beating; a note 10 dB louder from halfway, no rate; a tremolo beside such a step still at 4 Hz; vibrato 30 cents either way at 5.5 Hz, moving 59 cents within a tenth; a cutoff moving from the 2nd harmonic to the 10th twice a second heard in the brightness at 2 Hz; two saws of ten harmonics 6 cents apart found 6 cents apart within a tenth.
* loudness, five, of EBU's own test signals: a stereo sine at 1 kHz and -23 dBFS reads -23.0 LUFS within 0.1, integrated, momentary, and short-term, at 48 and 44.1 kHz; -36, -23, and -36 dBFS for 10, 60, and 10 s reads -23.0 by the gate, and silence none; 20 s at -20 and 20 at -30 has a range of 10 LU within 1; a sine at a quarter of the rate turned an eighth, whose samples peak at -3 dB, has a true peak within 0.3 dB of full scale; the K-weighting counts 30 Hz far less than 1 kHz and 4 kHz about 3.6 dB more.
* sweeps, six: values by ratio from 100 to 1600 Hz in 5 steps an octave apart; a parabola through (x - 1.3)^2 finds 1.3, and through a peak finds no dip; a zigzag does not turn at a wobble under the least heard; numbers to four figures; the voice sum swept -12 to 0 dB in three steps louder by 6.0 LU each within 0.1; the pitch swept -1 to 1 semitone by quarters against a render at 0.5 has distance under 0.001 there and over 0.1 elsewhere.
* the fitter, seven: Jacobi's rotations to 1e-10; CMA-ES finds a bowl of five to 1e-4 and stops settled, follows Rosenbrock's valley in four to 1e-8 in fewer than 20000 evaluations, one seed finding the same; a range by ratio searched in octaves (400 Hz the middle of 100 to 1600) and held at its edge; a module with spaces in its name found; the saw patch's level set at -7 dB in targets at C3 and C5 found from 0 within 0.05 dB. A live instance's copy, numbered otherwise than the instance, reached by name.
* fitting a table, two: Thomas's algorithm to 1e-12; a table of four frames solved alone from C3 and C5 against a saw-then-square target, each note's convergence under a tenth of its start, the second harmonic 0.35 of the first within 0.03 at 0.3 of the way.
* the fade and choices, two: a saw whose second half is a sine 40 dB down reads over 7 dB apart in shape and over three times its mean dB while the convergence is under 0.02, and a sound against itself is 0 in both; a choice reads every option or those named, and refuses one not there.
* the setup, three: a coordinate given a tenth of the spread starts a tenth as wide; Pearson's correlation 1, -1, and 0; a setup read with its defaults.
* said, two: a branch indents its lines and a list runs on after a colon; the JSON has text and children only.
* pictures, eight: a row takes the smallest transform whose bin fits it, by the row alone 8192 points at the bottom of the log axis and 256 at the top; the resolution widens the bins by the row's frequency (balanced 512 points at 1 kHz and 8192 at 50 Hz, time 2048 at 50 Hz); a 1 kHz tone and one at 10 kHz read within 1.5 dB of each other and of their amplitude on either axis at every resolution; the linear axis spaces rows evenly and the log axis by ratio; half a second is 960 columns and a minute 1600; a mono sound is one panel, a wide one two, a side 60 dB down none, and the difference compares sides where either has one; time lines every 50 ms on half a second; the log axis marked at 1, 2, and 5.

## 12. Open

* **In the controller.** The measures run from the controller (docs/controller/dialogs.md, section 11); sweeps and the fitter's summary do not yet. After a fit, a summary and the region list.
* **The fitter, next.** Fitting a sound with vinyl crackle wants a crackle, which no module makes. Whether brief fits of choices want a narrower spread from a patch already fitted. A small pull toward where a fit began, if fits wander where a parameter does nothing. A chorus fitted by its swing in cents (2 pi f A) and its rate rather than its depth, or the swing bounded, as nothing measured says "out of tune" (section 10.2). A fit's setup kept with the patch.
* **Smaller measures.** Psychoacoustic sharpness, which follows "bright" better than the centroid. The attack: 10 to 90 percent rise time, and how the first 20 ms differ from the body. Stereo by band, width and correlation in each: whether the bass is mono and the top wide. Aliasing: on a sweep of pitch, a partial moving against the pitch is an alias. Maps over the keyboard and velocity, loudness and brightness, for evenness. A measure of pitch over a note's whole ring, as a short dying note reads up to 8 cents out.
* **A spectrogram in ERB bands,** with masking, would agree with the region report, which is what a player reads while Claude reads the picture; the raw picture and the masked regions can disagree about what matters.
* **Partials' noise before the onset.** A stretch where the partials are silent reads as hundreds of dB of noise above them ("0 to 30 ms, 328.4 dB from the partials" on the bowed string); a stretch before the partials begin wants leaving out, or the ratio capping.
* **Movement** that follows a wobble changing its rate, by analysing in windows.
* **A listening log**: a player's verdicts on renders ("too nasal", "attack too soft") kept beside their measures, so that in time it is known which measures foretell what is heard.
* The piano's first partial drifting 27 cents at C2 comes from its unison's detune; whether that is wanted is the piano's question (engine/src/modules/kits/instrument.rs, `InstrumentKit::piano`).
* **Partials of one note in polyphony.** `partials` fits one harmonic series to everything sounding, so on a recording of a piece under the pedal it read every excerpt as one stiff string on the chord's common root (37 Hz for a D major piece) and found nothing of any note. What served instead, as Python in demos/ (docs/cli/commands.md, section 13): the new peaks at an onset (the power after it less the power before, which names the notes that began); one named note followed through the rest, its first partial searched within 40 cents and B on a log grid and then fitted by least squares in n^2, each partial's level read in a band the unison's beating wide and fitted for its early and later falls, with a mark where another note disturbed it; and one note's harmonics tabulated at every onset where it recurs, which on a repeated note gives the hammer's velocity curve from a performance. `partials` wants the same: `--note D4 --at 3.15`, and the velocity table over `--at` several times. Found on the way: a spectral-flux onset is about 50 ms early, the flux peaking once a frame holds the onset; the band level in 2 ms frames gives it to a few ms, and a cut that starts before the onset misleads `compare`'s line-up, which takes the rumble for the attack.
