# Buffer glitch

## 1. What it is

When a note begins, one period of the sound at the note's pitch is caught, heard as it is caught, and then played over and over, so that the note is the sound at that moment made a wave: in tune, a CD skipping on the note, and played as an instrument, a synthesizer whose wave is whatever was sounding. The second time round, a crossfade blends the sound still coming in into the start of what was caught, equal in power, so the loop does not click.

Each time round the loop may also fade (the feedback), darken (the tone), and take in more of the sound (the input), so that with the feedback under 1 and the tone low it is a plucked string, Karplus and Strong's, struck by what was caught. At its rests it is Buffr Glitch, sample for sample. Short name "glitch".

Code: engine/src/modules/glitch.rs (BufferGlitch), over dsp/src/line.rs. Ported from Robbert van der Helm's Buffr Glitch in NIH-plug (plugins/buffr_glitch, GPL-3.0-or-later; CREDITS.md): its catch of a period, crossfade, and envelope.

## 2. Ports and settings

* **audio** in, stereo.
* **pitch**, semitones from the note, stereo, adds. Default 0. Followed as it moves.
* **crossfade**, seconds, adds. Default 0.002. Held to the period caught.
* **attack** and **release**, seconds to go 60 dB of the way, adds. Default 0.0138 each: Buffr Glitch's 2 ms time constants, as times to go 60 dB.
* **feedback**, adds, -1 to 1. Default 1. What each time round keeps.
* **tone**, Hz, multiplies. Default 20000. A one-pole low pass in the loop; at or above 20 kHz, none.
* **input**, adds. Default 0. How much of the sound coming in is added each time round, after the catch.
* **audio** out, stereo, times the envelope.
* **envelope** out, mono, 0 to 1: the module's own envelope, to duck the dry sound with.
* **tuning**, a setting: whole samples (the period rounded up, as Buffr Glitch's) or exact (read between samples by the cubic). Default whole samples.
* **lowest**, a setting, Hz, 1 to 1000. Default 2 (Buffr Glitch's MIDI note 0, two octaves down): half a second caught, 96 kB a voice at 48 kHz. It sizes the loop.

Per voice when made: Buffr Glitch's eight voices are CalmSynth's voices. Latency 0.

## 3. How it works

Per voice, when a note begins, the count of samples since starts again, and the envelope and low pass are cleared. Per sample:

```
envelope  -> 1 in the attack while the key is down, -> 0 in the release after
period    = clamp(rate / pitch, 3, longest - 1)                 samples
at the note's first sample:
    caught  = ceil(period)
    blended = min(ceil(crossfade * rate), caught)
if tone < 20 kHz:
    a       = 1 - exp(-2 pi tone / rate)
    w       = 2 pi / period
    period -= atan2((1 - a) sin w, 1 - (1 - a) cos w) / w      the low pass's phase delay at the loop's pitch, taken off
whole samples: period = ceil(period)
if since < caught:          y = x                                the catch, heard as it comes
else:
    back   = line.read(period - 1)                               the cubic
    low    = low + a (back - low)                                (back itself with no tone)
    looped = feedback * low + input * x
    t      = (since - caught) / (max(blended, 2) - 1)
    y      = x sqrt(1 - t) + looped sqrt(t)   while t < 1, else looped
line.push(y)
out = y * envelope
```

The voice is held while the envelope is above 0.001 (60 dB down), so the release is heard. The catch is the period when the note began; the loop's length follows the pitch as it moves.

### 3.1. Where it differs from Buffr Glitch

* Buffr Glitch multiplies its crossfade's milliseconds by the sample rate without dividing by 1000, so any crossfade is held to the whole period: from 2 ms on, it always blends the whole second time round. Here 2 ms is 2 ms; a crossfade as long as the period, 0.5 s or more, is Buffr Glitch as it sounds.
* Its dry level and velocity sensitivity are not kept: the patch has its own gains, and the envelope output is there to duck the dry sound.
* The feedback, tone, input, and exact tuning are new, resting where it is Buffr Glitch. The feedback is a share each time round, not a decay time as the comb's is, as Buffr Glitch's loop is for ever.
* Its pitch is followed as it moves, where Buffr Glitch's is fixed when the key goes down.

## 4. Measured

C6, 1046.5 Hz: whole samples 3.02 Hz flat, as Buffr Glitch is; exact 0.012 Hz; through the tone at 15 kHz, 0.010 Hz, where without the period shortened by the low pass's phase delay it was 3.70 Hz flat.

## 5. Tests

testing/tests/glitch.rs: `at_its_rests_it_is_buffr_glitch_sample_for_sample`, against Buffr Glitch's ring buffer copied line for line, to the bit; `exact_it_holds_a_high_note_that_whole_samples_leave_flat`, the measurements above; `feedback_fades_it_and_its_release_holds_the_voice`, a feedback of 0.5 gone within 4000 samples, the release holding the voice and then letting it go.
