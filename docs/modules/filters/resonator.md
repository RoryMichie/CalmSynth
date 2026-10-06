# Resonator

## 1. What it is

A part of an instrument as its modes, rung by the sound put into it: a bar, a tine, a membrane (a drum's skin), a plate, a string, a closed tube, or modes placed by a formula. A mallet (docs/modules/oscillators/mallet.md) strikes it, a burst of noise scrapes it, and any sound at all is heard through it as through a body.

Its lowest mode is at its pitch, which follows the note, or with key tracking off is a frequency in hertz: a body that every note shares, placed after the summed voices. It falls 60 dB in its decay at its lowest mode and in its top decay at 4 kHz, and sooner still above. The strike point is where along it the sound goes in and the pickup point where it is heard: a mode is driven by how far it moves at the one and heard by how far it moves at the other, so a string struck a seventh of the way along has no seventh partial. A damper, where it has one, comes down when the key is let go.

A new resonator is a bar of 24 modes, following the note, decay 2 seconds, top decay 0.5, struck at 0.3 and heard at 0.75, where every kind sounds and none is at its plainest.

Code: engine/src/modules/instrument.rs (`Resonator`) over dsp/src/modal.rs. The instrument kit's parts of modes are the same dsp arithmetic (docs/modules/kits/instrument-kit.md).

## 2. Ports and settings

Inputs:

* audio.
* pitch: semitones from the note, two channels, rests at 0, what is connected adds. Used with key tracking on.
* frequency: hertz, two channels, rests at 440, what is connected adds. Used with key tracking off.
* decay: seconds to fall 60 dB at the lowest mode, rests at 2, what is connected adds; a new modulation reaches 0 to 1, a nudge is 0.1. Held from 0.001 to 1000.
* top decay: seconds to fall 60 dB at 4 kHz, or at twice the lowest mode where that is higher (held under 0.45 of the rate); rests at 0.5; a new modulation reaches 0 to 0.5, a nudge is 0.05. Held from 0.001 to the decay.
* strike point, pickup point: 0 to 1 along the part, rest at 0.3 and 0.75, what is connected adds; a new modulation reaches 0 to 0.1, a nudge is 0.01. Not used by the formula kind, which has no places.
* inharmonicity: B, rests at 0, held from 0 to 0.1; a new modulation reaches 0 to 0.001, a nudge is 0.0001. Used by the string kind.
* damped decay: seconds, rests at 0.2, held from 0.001 to the decay. Used with the damper on.
* damper point: 0 to 1, rests at 0.5. Used with the damper on and a kind that has places.

Settings:

* kind: bar, tine, membrane, plate, string, closed tube, formula.
* modes: 1 to 1024, 24 to begin with. 1024 is a guard against a slip of the keyboard, not a bound of the bank's own.
* key tracking: a switch, on.
* damper: a switch, off.
* aspect: a plate's length over its width, 1 to 16, 1.5 to begin with; offered for the plate only, kept and settable whatever the kind.
* ratio formula: where each mode is, as a multiple of the pitch, `n` to begin with; offered for the formula kind only, kept whatever the kind.
* level formula: how strongly each mode sounds, as a multiplier, `1` to begin with; every kind.

Output: audio. Voicing: with key tracking on it is a part of each note, per voice; with it off it follows its inputs.

## 3. The kinds

Each kind gives its modes' frequencies as ratios of the lowest, how readily each is moved (its weight), and each mode's shape along the part (dsp/src/modal.rs, `Modes`). The modes are found when a setting that says what they are is set, off the audio thread; a membrane of many modes takes milliseconds.

* bar, free at both ends (a marimba's, a chime's): the roots b_n of cos b cosh b = 1, ratios (b_n / b_1)^2, 1, 2.76, 5.40, 8.93, and on as the squares of odd numbers. Places run from one end to the other.
* tine, a bar held at one end (an electric piano's tine, a kalimba's key): cos b cosh b = -1, ratios 1, 6.27, 17.55, 34.39. Places run from the held end, 0, to the tip, 1.
* membrane, a round skin held at its edge: the zeros j_(m,n) of the Bessel functions, ratios 1, 1.59, 2.14, 2.30, 2.65, 2.92 and on. Places run from the centre, 0, to the edge, 1. Each mode's weight is the lowest mode's mass over its own, mass going as J_(m+1)(j)^2, halved where m > 0.
* plate, resting on its edges: m^2 + (n / aspect)^2 for every pair, sorted, over the lowest. Places run along the diagonal from one corner, 0, through the middle to the far corner, 1: one number standing for two.
* string: the whole multiples, made sharp by the inharmonicity as the string module's are, n sqrt((1 + B n^2) / (1 + B)), so the lowest stays where it is.
* closed tube, closed at one end (a clarinet's): the odd multiples, 2n - 1. Places run from the closed end.
* formula: where the ratio formula puts them; no shapes, every place alike.

Shapes, as a share of the most the mode moves anywhere:

```text
string        sin(n pi x)
closed tube   cos((2n - 1) pi x / 2)
plate         sin(m pi x) sin(n pi x)
bar           (cosh b x + cos b x - s (sinh b x + sin b x)) / 2
tine          (cosh b x - cos b x - s (sinh b x - sin b x)) / 2
              the growing part written by its two decaying parts, so that the two-hundredth mode
              is as exact as the first:
              cosh b x - s sinh b x = (1 + s)/2 e^(-b x) + E e^(-b (1 - x)),  E = (1 - s) e^b / 2,
              s and E worked from e^(-b), which never grows
membrane      J_m(j_(m,n) x)
```

The bar's, tine's, and membrane's shapes are tables of 257 places read between by straight lines. The bar's and tine's roots are found by Newton's method from odd multiples of a quarter turn; the Bessel functions by Miller's recurrence downward, normalised by J_0 + 2 (J_2 + J_4 + ...) = 1; the membrane's zeros by walking outward a quarter at a time and halving on each change of sign.

## 4. The formulas

Both formula settings are in the formula language the wavetable editor uses (wavetables/src/formula.rs), with one name of their own, `n`, the mode's number from 1.

* The ratio formula gives where mode n is, as a multiple of the pitch. `n` is the whole multiples; `2 * n - 1` the odd ones; `(3 * n ^ 2 - 3 * n + 2) / 2` gives 1, 4, 10, and on, as a marimba's bar is tuned; `n ^ 1.5` spreads the modes wider, like a bell. The pitch is the lowest mode's, so a formula giving 2 for the first mode plays an octave up. A mode whose ratio is 0 or below, or is not a finite number, is left out.
* The level formula multiplies each mode's drive, after the places: `1` leaves them as they are, `1 / n` makes the higher ones quieter by 6 dB an octave, `n % 2` keeps the odd-numbered modes only, `n != 3` takes out the third. Held within 1000 either way; a value that is not a number is 0.

The language in brief: numbers, `+ - * / % ^` and brackets in school order, a power binding tighter than a minus before it and stacking from the right; comparisons `< > <= >= == !=` giving 1 or 0, joined by `and`, `or`, `not`; `if(test, then, otherwise)`; the functions `sin cos tan asin acos atan atan2 sinh cosh tanh exp ln log2 log10 sqrt pow abs sign floor ceil round frac mod min max clamp lerp db`; the names `pi`, `tau`, `e`, and `rand` (a draw from -1 to 1, the same each time the formula is worked out). Multiplying must be written, and there is no `log`.

Each formula is worked out when typed, off the audio thread, into a table for all 1024 modes there could be, whatever the modes setting, so the number of modes can change without the formula. So a formula cannot name how many modes there are. One that is not a number for some mode, as `sqrt(3 - n)` from the fourth, is refused, saying at which n; one that grows past any number, as `2 ^ n` by the 128th mode, is kept, and the modes it cannot place are left out. The controller offers snippets of each beside its box.

## 5. How it plays

A mode is one complex number turned and shrunk every sample, so nothing grows however its frequency and loss are moved while it rings, which a filter kept as two coefficients does not promise; and its frequency is as exact at 20 Hz as at 14 kHz, where 2 r cos w in single precision is out by cents. What is heard is the real part:

```text
z' = (c + i s) z + (ar + i ai) x,    c = r cos w,  s = r sin w
out = sum over modes of heard_k * Re z_k
```

with w the mode's frequency in radians a sample and r what it keeps of itself each sample. The sound goes in along (s, 1 - c), normalised, which puts the response's zero at no frequency at all:

```text
H(z) = |u| (cos p - r cos(w - p) z^-1) / (1 - 2 c z^-1 + r^2 z^-2),   tan p = (1 - c) / s
```

a band pass about each mode with nothing at 0 Hz, so many modes together pass no offset and add no rumble under the lowest. A single sample of 1 rings a mode at |u|, so a short pulse rings it by the pulse's area whatever its shape: a harder mallet is brighter and no louder below.

Tuning a mode k, from the inputs:

```text
f_k      = pitch * ratio_k
loss(f)  = 1/decay + slope * max(f^2 - f_1^2, 0),   slope = (1/top - 1/decay) / (f_top^2 - f_1^2)
falls_k  = (loss(f_k) + pressed * damping_k) / rate                  (60 dB falls a sample)
r_k      = min(10^(-3 falls_k), 1 - 2^-21)
drive_k  = shape_k(strike) * weight_k * level_k * 500 / rate
heard_k  = shape_k(pickup) * clamp((0.49 - f_k / rate) * 25, 0, 1)
pressed  = 1/damped - 1/decay   with the damper on and the key up, else 0
damping_k = min(shape_k(damper point)^2 * weight_k, 1)
```

* The loss is the same for every mode plus a part growing with the square of the frequency, as air and the stuff of a bar or a string take their sound (Chaigne and Askenfelt; Bilbao). The two times are the string module's, so one idea serves both; above 4 kHz a resonator's modes die faster than the string module's partials, whose loss is a one-pole filter through the same two points.
* The drive: a pulse of full scale half a millisecond long, a mallet's, rings a mode at a quarter. A chosen scale, nothing physical: several modes together come to about full scale.
* The damper makes each mode fall faster by how far it moves under the damper, so a mode still at the damper point rings on in the decay. With no places (formula kind) every mode is damped fully.
* A mode from 0.45 of the rate fades, and from 0.49 is not played, so one moved past it does not click.
* The most a mode keeps of itself, 1 - 2^-21, is a fall of 60 dB in about 300 seconds at 48 kHz, less at higher rates; nearer 1, rounding could make the turn a growth.

Running:

* The modes are retuned every 16 samples where an input has moved, counted from when the voice was built, and at once where a note begins or its key is let go. A pitch moved at audio rate is heard in steps of a third of a millisecond. Retuning costs about 6 to 7 ns a mode, so every sample would be a hundred times a mode's ringing.
* Modes are kept four to a lane and worked four at once; summed lane by lane and the lanes in a fixed order, so the same on every machine.
* With silence put in, the modes ring on by a loop that leaves out the input term: two thirds of the work, and the same bits.
* Every 256 samples, modes whose summed squares are under 1e-30 are put at rest; a part at rest with silence put in works nothing out.
* The two sides are worked once and copied while what goes in and the pitch are alike on both to the bit; the first time they differ, the right takes up the left's ringing. The sides share their places and decays.
* It holds its voice after the key while it rings: until it is 90 dB under full scale by what is heard of its modes, and for no longer than one and a half of its decay after the key, so that sound that never stops going into it does not hold the voice for good. A voice let go is stilled: its modes are put at rest, so its next note begins clean (docs/engine/voices.md).

## 6. Measured

render/benches/instrument.rs, 32 voices, ns a sample a voice:

* A mode costs 0.65 ns while sound goes in and 0.30 while it rings on; the part about 7 ns before its first mode. A bar of 24 modes fed noise is 19.7 ns, of 1024 is 700 ns (32 voices of it 1.4 times real time on one thread). The kind costs nothing.
* Two sides that differ cost twice the modes.
* A moved pitch costs about 0.4 ns a sample a mode for retuning; a moved place more, 31 ns for 24 modes, as three shapes a mode are read again.
* 64 modes at rest, nothing put in: 3.4 ns.
* Memory: 68 bytes a mode a voice, and a table of about 1 KB a mode, once, for a bar's, tine's, or membrane's shapes.

## 7. Tests

* dsp/src/modal.rs (13): a mode rings where it is tuned within a tenth of a cent from 27.5 Hz to 14 kHz and falls 60 dB in its decay; a pulse rings it by its area; a steady offset goes through as nothing; nothing grows with every mode retuned at random every sample for 200,000 samples at the longest decay; ringing on is running on silence to the bit; a mode past half the rate, or tuned to no number, is still, and sound that is no number goes in as silence; a bar's and a tine's ratios are the textbook's to a thousandth and their shapes 1 at a free end, nothing at a held one, never above 1 to the two-hundredth mode, still at 0.2242 of a free bar; the Bessel functions are the tables' to nine places; a membrane's first twelve ratios are the zeros' to a thousandth, its edge still, its centre moving in the first, fourth, and ninth modes only, 300 modes found in order; a plate's, a string's, and a closed tube's ratios and still points; the loss at its two decays, between, and above.
* testing/tests/instrument.rs: a struck bar, tine, and closed tube ring at their modes within a cent, the lowest at a quarter of full scale from a mallet of full scale, the tube with nothing at its second harmonic; a membrane's modes within a cent and a half, its second mode 50 dB down struck at the centre; an oblong plate's modes; a string kind struck a seventh along has its seventh partial 60 dB under its neighbours, and stiff, a stiff string's partials; the lowest mode falls 15 dB in half a second of a decay of 2, 4 kHz falls 12 dB in a twentieth of a second of a top decay of a quarter, and 2 kHz as the loss between says; a part at a frequency of its own is at it whatever the key; a part rings on after its key and is let go between 0.6 and 0.76 seconds for a decay of half a second, silent to the bit after; fed a saw without end it lets its voice go after one and a half decays; a voice taken while it rings is stilled; a damper stills what moves under it and leaves the rest ringing; a formula puts the modes at n ^ 1.5 and silences the second, is refused in the language's words, and is saved and loaded to the same bits; the two sides give the same bits alike and ring apart when struck differently.
* testing/tests/snippets.rs: every ratio and level snippet is a number for all 1024 modes, the first mode at the pitch, and the bars where their names say.

## 8. Open

* A membrane's places run along a line from its centre, so only modes the same either side of that line are ever rung; a plate's along its diagonal. A second number for each would be two more inputs.
* Two pickup points, one a side, would give width at no cost. Not built.
* Shapes from polygons, blooming, and parts joined both ways (a string through a bridge to a body and back) are not built.
