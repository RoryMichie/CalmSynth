# Additive synthesis

Draft. Not in the book's contents yet, so its sections are numbered from 1 for now.

Additive synthesis builds a sound up from parts. CalmSynth has three ways to do it. They differ in how much you decide and how much the synthesizer decides for you.

## 1. The three ways

| Way | You decide | It decides | Good for |
|---|---|---|---|
| Partials | Every sine wave: its frequency, level, pan and envelope | Nothing | Sounds you can describe exactly, clean control of one band, effects that are impossible on sound |
| Modal synthesis | The object, and where it is struck | Which frequencies ring, and how loud each one is | Bells, bars, drums, plates, tines, anything struck |
| Strings, tubes, bows and breath | The object, and how it is excited | The whole sound, as it happens | Bowed and blown instruments, plucked strings, sounds that react to how hard you play |

Going down the table you give up control and gain life. With partials nothing happens that you did not ask for. With a bowed string you set up the instrument, excite it, and it speaks by itself.

## 2. Partials

A partial is one sine wave. The partials modules pass lists of partials to each other instead of sound, so each module can work on every sine wave separately.

### 2.1. The chain

Every chain has the same three parts:

1. A source makes the partials.
2. Any number of modules change them.
3. A render turns them into sound. Every chain ends with one.

The render leaves out every partial above half the sample rate, so additive sound never aliases, however bright it is. The CPU cost follows the highest partial that sounds.

### 2.2. A first additive patch

Start from a new patch.

1. Put the cursor on WT1, press Ctrl+R (Replace) and choose harmonics. It makes the harmonics of a saw by default. It is no longer connected to the voice sum, because it outputs partials, not sound.
2. Put the cursor on the voice sum, press Ctrl+B (Insert Before) and choose render.
3. Hold Shift on the harmonics module's partials output, move to the render's partials input and release Shift. Play a note: a saw.
4. Put the cursor on that connection, press Ctrl+T (Insert Between) and choose envelopes.

Play a note. It is a pluck, and the high partials die away before the low ones, as they do in anything struck or plucked. One module did that. On sound, it takes a filter and an envelope.

### 2.3. Sources

| Source | What it makes |
|---|---|
| harmonics | The harmonics of a sine, saw, square, triangle or pulse, or any spectrum you write as a formula |
| wavetable (additive) | The harmonics of one frame of a wavetable |
| modes | The modes of a struck object (section 3) |
| sync | Hard sync, with no aliasing as the ratio sweeps |
| FM synth | A four-operator FM synthesizer, like a DX7 |
| resynthesis | A recording, analysed into the sine waves it is made of |
| live resynthesis | The same, for sound coming in |

### 2.4. Modules that change partials

| Job | Modules |
|---|---|
| Shape the levels | filter (additive), tilt, notches, level, loudest, compressor (additive) |
| Move the frequencies | inharmonicity, pitch changer, magnet, intervals |
| Change over time | envelopes, lag, flutter, spectral echo, spectral dispersion |
| Add partials | FM, stack (additive), saturator |
| Place in stereo | spread |
| Combine two lists | mix, morph (additive), auto morph, vocoder (additive) |
| Other | phase, which changes the waveform but not the spectrum, and follower, which turns partials into control signals |

Most of them have a choose setting. It limits the module to some of the partials: all of them, the ones whose numbers you list, or the ones between two frequencies. That is how you thicken only the top of a sound, or put an envelope on partials 2 to 5 and leave the rest alone.

### 2.5. When to use partials

* You know which frequencies you want.
* You want to change one band and be sure nothing else moves.
* You want something that sound can't do: a different envelope for every harmonic, a morph between two timbres partial by partial, a spectrum snapped onto a chord, or distortion that never aliases.
* You want to take a recording apart and rebuild it differently.

## 3. Modal synthesis

A struck object rings at a fixed set of frequencies, called its modes. Modal synthesis plays those modes, so it is additive synthesis where physics chooses the partials. You choose the object: a bar, a tine, a drum skin, a plate, a string, a closed tube, or ratios from your own formula.

There are two modules, and they hold the same objects.

* **The resonator** works on sound. It is silent until something excites it. Strike it with a mallet, scrape it with noise, or play any sound through it. Use it when you want an instrument: mallet into resonator into the voice sum is a marimba, a bell or a drum.
* **The modes module** is a partials source. It gives you the object's modes as a list, and nothing decays until you add an envelopes module after it. Use it when you want to do things a real object can't: stretch the body, filter it, or morph a bar into a plate.

In both, where you strike the object and where you listen change the tone, as they do on a real instrument.

Use modal synthesis for anything that is hit and then left to ring.

## 4. Strings, tubes, bows and breath

These model how an instrument is built, not which frequencies it makes. The string and the tube are the bodies. The mallet, the bow and the breath excite them. You connect them the way the instrument is put together, and Instruments built from parts (chapter 7) describes each part and how to wire them.

You don't tell these what to say. A tube blown harder jumps an octave by itself. A bow that is too light whistles on a harmonic. That behaviour is what makes them sound played, and it is also why they are harder to steer towards one exact sound.

Use them when the sound should respond to the player: bowed and blown instruments, plucked strings, and anything where playing harder should change the tone and not only the level.

## 5. Choosing between them

1. If you are copying a sound and need it exact, use partials.
2. If the sound is something being hit, use modal synthesis: the resonator for an instrument, the modes module if you want to reshape it afterwards.
3. If the sound is bowed, blown or plucked and should feel alive, use the string or the tube with a bow, a breath or a mallet.
4. If it is none of these, start with partials from the harmonics module. It is the most general of the three.

Whichever you choose, this is the first stage. Once the sound is close, the filters, EQ and envelopes of the workflow chapter take it the rest of the way.
