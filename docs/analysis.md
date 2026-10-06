# CalmSynth: Analysis

The command line's tools for measuring sound: what they are for, what is planned, and in what order. Begun 6 October 2026, when Rory asked Claude what analysis Claude would want for sound design, and gave it a doc of its own because proposed.md had grown too large. What is built is recorded in built.md as ever; this file holds the plan and the reasons.

## 1. Why

Claude cannot hear, so every measure stands in for an ear. What `analyze` and `compare` gave on 6 October 2026: level, envelope, pitch, one snapshot of the harmonics at the loudest moment, third-octave bands, brightness at the envelope's checkpoints, one stereo figure, and for a comparison one distance over all times and frequencies. That is the shape of a sound. It misses three things:

* **Fine change over time.** A growl, an FM bell, or a plucked string is mostly movement, and one snapshot of the harmonics cannot tell it from a static sound voiced alike.
* **Where two sounds differ.** A single distance says how far, not which times and frequencies, so it does not say which parameter to turn.
* **What happens inside the patch.** The engine is deterministic and computes every module's output, yet Claude reads modulators only through the audio they end up shaping.

## 2. What Rory said

Rory, 6 October 2026, paraphrased:

* **The order is Claude's:** probes first, then partial tracking and the comparison by region.
* **The mathematics is Claude's.** Rory said plainly that their maths is high-school trigonometry and a little calculus, and that where earlier docs imply Rory helps decide mathematical questions, they should not be read so. Rory's ground is ten years of practical music production and the accessible interface; brainstorming and confirming are welcome, but Rory claims no authority here. Mathematical choices are recorded as Claude's.
* **The region list is for Rory too,** as a way into spectrograms, so it is worded for a person and not only for Claude.
* **The analysis tools belong in the controller as well,** in a later session (section 4). Until then Rory asks Claude for the outputs.
* **The fitter is wanted without reservation:** Rory sees sound design as a science, and a fitter as a means to design a sound outright, not only to close the last few dB. It does not take a sound out of anyone's head; it makes deconstructing other sounds precise, as a pianist slows down until they make no mistakes, so that no bad habit forms.

## 3. The plan, in order

Each is Claude's design, unconfirmed in its details.

### 3.1. Taps: built, 6 October 2026

Called probes when proposed; Rory took the name taps, as the probe module already exists (built.md, probes and reports) and reads summaries at intervals from within the patch. `render --tap "<module> <port>"` (and `compare`) records an input as its module hears it, or an output, every sample, without touching the patch, and says its range, where it was at checkpoints, and its rate where it repeats, a line a note; `--tap-wav` writes the traces for `analyze`. built.md has it in full. It catches the commonest mistake, a modulation that does not do what was meant, directly rather than through the sound, and did so in its first use.

### 3.2. Partial tracking: built, 6 October 2026

`calmsynth partials <file.wav>`; built.md has it in full, and what it found on the piano. The noise is measured as the power between the partials' main lobes rather than by resynthesis and subtraction, which would need each partial's phase followed exactly. What was planned:

```
for each STFT frame:
    find the spectral peaks
    refine each by a parabola through the three bins about it
        (a frequency between bins, and the true amplitude)
link each peak to the nearest of the frame before, within a tolerance
    -> tracks, each a list of (time, frequency, amplitude)
for each track: onset, peak level, time to fall 60 dB, drift in cents
```

From the tracks: each mode's decay, which is the resonator's `decay` and `top decay`; inharmonicity, fitting `f_n = n * f0 * sqrt(1 + B * n^2)`, the piano's B; and the noise left when the tracks are resynthesised and subtracted, its level and colour over time, which tells a hammer's thump, a breath, or a bow's scrape from the tone.

### 3.3. The comparison by region: built, 6 October 2026

In `compare`, and `calmsynth differ` for two files; built.md has it in full. Rory, the same day: word it for Claude, and Rory will learn it; Rory knows peaks, RMS, and LUFS from mastering, and is a secondary user, with their ears and DT 1990s. Built in dB SPL per ERB band, each no lower than what would hide it, rather than sones, so that its numbers are a mix engineer's. What was planned: compare in ERB bands and loudness (sones) rather than linear magnitudes, so that a difference far down at 15 kHz weighs as little as it is heard; and report the differences as regions, ranked:

```
D[t][band] = loudness of the patch - loudness of the target
keep the cells where |D| passes a threshold, join neighbours into regions
rank the regions by area times mean |D|
```

So: "1: from 0.2 to 0.5 seconds, 800 Hz to 2 kHz, the patch 4 dB louder." The difference spectrogram, in words.

### 3.4. The modulation spectrum: built, 6 October 2026

`calmsynth movement <file.wav>`; built.md has it in full. A unison's detune is found from how each harmonic's beating rate grows with its number. What was planned: for each band, the Fourier transform of its loudness over time; its peaks are the rates the band moves at:

```
env[band][t] = the band's smoothed magnitude over time
M[band][rate] = |FFT(env[band] - its mean)|
```

So: "1 to 2 kHz moves at 4 Hz, 12 dB deep". LFO wobbles, tremolo, and beating, which gives a target's unison detune, as detuned copies beat at the difference of their frequencies. Vibrato is the same taken over the pitch.

### 3.5. Sweeps, then the fitter

**One note only** (Rory, 6 October 2026): the fitter fits a patch to a target of one note, which is far easier to reason about. Rory has more ideas for it, to be written down before it is built. Before it, LUFS for `compare`'s levelling, Claude's suggestion, taken by Rory: the fitter compares thousands of renders with a target, and levelling by RMS lets a few loud peaks decide it, where LUFS weighs as the ear does.

**The fitter was built on 6 October 2026,** as `calmsynth fit --param "<module> <input or setting> <from>..<to>" --target <note>=<file.wav>`, each given again for more (built.md has it in full): CMA-ES alone, as Claude chose, it working from one parameter up and the roughness favouring a cloud over Nelder-Mead's simplex.

**Only the parameters named** (Rory, 6 October 2026, after sweeps): the player, or Claude, builds the patch with the modules they judge will bring it close, from a model of the sound that the fitter does not have, and names which parameters the fitter may change; the fitter changes nothing else. Rory expects most fits to name 5 to 50 parameters, so CMA-ES is the optimiser to build first, Nelder-Mead for a few. Rory's other thoughts were on evolution strategies, which CMA-ES is.

**Which notes, the player's choice** (Rory, the same day): each target is one note, as decided, but a fit may be given several, each a recording of the note it is played at, such as C2 and C6 for a keys patch, where a growl needs one. Rory's reason: the extremes show a patch's sharp edges, which tend to come with tight values, as in FM. Claude's addition, agreed to by Rory, the maths left to Claude: one note cannot tell a value from how it follows the key, as a cutoff of 1000 Hz untracked and one of 500 Hz tracked sound alike at the one note, so anything following the key or velocity needs two notes or more to be fitted at all; and each note's distance is divided by its distance at the start before they are added, so that no one note, the loudest or the brightest, decides the fit; minimising the worst note instead is fairer but rougher for CMA-ES, an option and not the default.

Sweeps were built on 6 October 2026, as `sweep <module> <input or setting> <from>..<to> --steps n --measure <measures>` (built.md has them in full): each value rendered on a copy of the patch and measured, each measure's shape said, and against a target where the distance is lowest and how many dips it has. What the first sweeps found for the fitter, Claude's reading, unconfirmed: along a cutoff both distances had one dip; along pitch the spectral convergence had one dip within 2 semitones and the heard distance six, jagged by half a dB from step to step. So the fitter should search with a smooth distance and report with the heard one, and should measure pitch and set it rather than search for it, as Turian and Henry (2020, "I'm Sorry for Your Loss: Spectrally-Based Audio Distances Are Bad at Pitch") found of spectral distances in general. Then the fitter: a set of parameters and a target, and an optimiser (CMA-ES, or Nelder-Mead for few parameters) minimising the distance of 3.3. Spectral distance is rough along pitch and detune, where harmonics slide past one another, so the fitter starts from a patch Claude builds and fits its continuous parameters, not its structure. A multi-resolution distance and fitting coarse to fine smooth the roughness.

### 3.5.1. Fitting a wavetable: built, 6 October 2026

Built as designed below, `fit --table <module>` (built.md has it in full), with what the building taught: the probe that hears the patch must be shaped as the target is, as a saturating filter hears a spike otherwise; and a pull toward nothing where the patch silences a harmonic, or the table fills with noise there.

**What Rory wants** (6 October 2026): give the fitter a recording, and let a wavetable be one of the parameters it is given, where the patch has one. Copying the recording into the table matches the sound perfectly and is not what is wanted. The note may be told; Claude's view: the pitch is found by YIN as `table slice` finds it, and a note given is checked against it, as an octave mistake would ruin every frame.

**Claude's design, unconfirmed.** The table enters the sound linearly, and the curve through it does not, so by variable projection (Golub and Pereyra) CMA-ES searches the curve and the patch's other named parameters, and for each candidate the best table is solved exactly by least squares, harmonic by harmonic, its phases taken relative to the fundamental's so that neighbouring frames crossfade without hollowing; the approach of Horner, Beauchamp, and Haken's multiple wavetable synthesis (1993). The copy is kept out by limiting what the table can hold, so that it carries the timbre and its morph and leaves the rest to the modules meant for it:

* **Few frames:** 8 or 16, not a frame a period; added only while each lowers the heard distance by a set amount, as a model's order is chosen by an information criterion.
* **A curve of few points** through the table, so the table cannot follow the recording period by period.
* **Smooth from frame to frame:** a penalty on the difference between neighbouring frames, added to the least squares, which keeps the solve linear (Tikhonov's regularisation).
* **Frames of one power,** so that the loudness over time must come from an envelope and not the table.
* **Several notes:** a table copied from one note carries that note's formants and is wrong at another, where a fixed filter is right; fitting C2 and C6 at once, or fitting at one and checking at another, tells a copy from a model.

### 3.6. Smaller

* Built, 6 October 2026 (built.md): loudness by EBU R128 (BS.1770's K-weighting), integrated, momentary, short-term, range, and true peak, and `compare`'s levelling by it. Not yet: and psychoacoustic sharpness, which follows "bright" better than the centroid does.
* The attack: 10 to 90 percent rise time, and how the first 20 ms differ from the body (next.md's known want of an onset measure).
* Stereo by band, width and correlation in each: whether the bass is mono and the top wide.
* Aliasing: on a sweep of pitch, a partial moving against the pitch is an alias.
* Maps over the keyboard and velocity: loudness and brightness for evenness, as the listening set does in part.

### 3.7. A listening log

Rory's verdicts on a render ("too nasal", "attack too soft") kept beside its measures, so that in time it is known which measures foretell what Rory hears.

**The first entry, 6 October 2026,** patches/note fit.calmsynth against note.wav, the fit's 5.85 dB heard. Rory, paraphrased: pretty close to the ear; it would not use the reverb, and used the chorus for two things at once; where it strayed was telling, as the sound has vinyl noise, and an LFO pulsing and wobbling something like a filter as it fades; and with no filter to reach for, it made an FM-like table that a single voice could be spread from, and that part it did perfectly. What the measures had said of the same: the energy between the harmonics at 315, 400, and 630 Hz, 30 dB short, which Claude took for distortion of the chorus's copies and is more likely the vinyl noise; and the level dipping every half second in the tail, `movement`'s 1.86 Hz, and the presence and air moving at 0.96 Hz, which is Rory's LFO on a filter, the chorus's depth driven to its range's edge to stand in for it. So the region list and `movement` had named both; what was missing was structure in the patch for them, a noise and a filter under an LFO.

**The second entry, 6 October 2026,** note fit 2 against note fit 3 (4.92 dB heard, against 5.46 for note fit 2). Rory prefers note fit 2: note fit 3 is out of tune, the chorus too deep. The depth was the same in both, 7.3 ms; the rate was not, 0.62 Hz against 2.82. A chorus's copy is a delay moving as D + A sin(2 pi f t), and so its pitch moves by a ratio of up to 2 pi f A: 0.028 in note fit 2, some 48 cents, and 0.13 in note fit 3, some two semitones (half each, were the depth taken from peak to peak). Nothing measured it: the heard distance, the spectral measures, and YIN's pitch, 1.5 and 1.1 cents astray, all follow the dry sound, which outweighs the copy, and smear the copy's partials as the target's own noise and chorus smear them. What foretells "out of tune" here is a copy's pitch swing, which the fitter must be told: Claude's suggestion, unconfirmed, a chorus fitted by its swing in cents and its rate rather than its depth, or the swing bounded. Rory, the same day: not the fitter's fault; a vibrato envelope would likely mend it, or the chorus's rate held lower, which Rory will try in the controller.


## 4. Later: the tools in the controller

**The fitter in the controller** (Rory, 6 October 2026, to try the fit themselves). Rory's design: Space in the patch tree selects a parameter for fitting, each with options where they make sense for the algorithm, such as its allowed range, an expected value, and a confidence; Ctrl+A starts a fit, through a dialog of the fit's own settings; the fit is non-destructive while it runs, and says what it is doing, which parameters it favours or is searching, and the distance it estimates; two buttons stop it early, one discarding and one keeping it in the patch. Rory asked what else the plan must hold.

Claude's proposal, unconfirmed:

* **Range, expected, and confidence are CMA-ES's own:** the range its bounds, the expected value its starting mean (the parameter's value now, unless given), and the confidence its starting spread along that parameter, low, middle, or high a share of the range such as 0.35, 0.15, or 0.05. The optimiser takes one spread for all today; one each is a small change.
* **What it favours, said from the cloud:** each parameter's mean, where the fit now thinks it belongs, and the cloud's spread along it, how sure it is; and how much the score follows it among a generation's candidates, which tells a parameter not yet settled from one that makes little difference. In words: settled near a value, still searching, or makes little difference. The estimated distance is the heard distance of the best so far, worked out every few generations as it costs a rendering, with the time left.
* **Where it runs:** the controller starts the command line's fit on the instance, as `--live` does, reading a line of JSON a generation, and tells it to stop by its input; the mathematics stays in one place, in Rust. Not in the plugin, which shares the host's audio threads.
* **The host's audio comes first:** a fit takes every thread it can; in the controller it takes all but two, at a low priority, so that REAPER does not drop out.
* **The target:** a WAV file and a note for each, its length suggested from the target's level, as note.wav taught; its pitch measured and said, with the oscillator's to set first; a rate the instance does not run at is fine, the fit rendering at the target's.
* **What can be selected:** an input's rest, a setting that is a number, a macro; a modulation's minimum and maximum, its depth, which fitting depends on and which the tree shows as a connection; a setting of options, each option allowed or not; and a wavetable oscillator's table, with the table's own options, frames, smoothing, levels, and until, and a warning where nothing moves its frame.
* **The dialog's settings:** the targets; how long, in minutes rather than evaluations, the evaluations worked out from the first generation's time; the notes' mean or the worst; levelling, off to fit a level; the seed.
* **Non-destructive, and after:** the fit plays a copy; the player may go on playing and editing; keeping writes only the fitted parameters, and asks where the player changed one of them while it ran; kept as one step that can be undone, if the controller has undo. Then a summary and the region list, the controller's first analysis tool (above).
* **Hearing the best before keeping it:** the plan's largest open question. Either the best put into the instance while auditioned and taken back after, or rendered and played by the controller, with the target beside it.
* **Speech:** a fit runs for minutes, so it speaks only at its start, at each quarter, at a large improvement, and at its end; the rest is in the dialog's list, read when the player moves to it, and in its key help.
* **A fit's setup is kept,** the selections and their options with the patch, so that after changing the patch's structure the same fit is one keystroke away.
* **Ctrl+A in the tree only,** as in a text box it selects all.

Rory's answers, the same day: Lightspeed plays audio well through SRUI, so the best is heard by rendering it and playing it in the controller, never by touching the instance; and as it works, the fit plays the patch it has come to whenever there is a large change, with a volume slider in the setup dialog and the running one, starting at 25 percent. The confidence presets, low, middle, and high, are taken.

Rory, the same day, once built: Ctrl+Space and not Space, which typeahead uses; Rory had forgotten it, typeahead being instinct.

Rory, 6 October 2026: the analysis wanted in the controller, for a later session. Its outputs are already worded for a person; the region list of 3.3 is the first Rory wants.

## 5. A note on the docs

Rory, 6 October 2026: CalmSynth began as a simple accessible alternative to Serum and has gone much further, and the docs' first structure (decided, proposed, open, built) will not scale. This file is the first of its own subject. How the rest are divided is open.
