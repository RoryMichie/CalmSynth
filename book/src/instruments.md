# 7. Instruments built from parts

These modules model the parts that an instrument is made of. You connect them in the same way that the real instrument is built.

Every number is physical. For example, a hardness is in hertz, a decay is the time in seconds to fall by 60 dB, and a place along a string goes from 0 at one end to 1 at the other.

## 7.1. The parts

### 7.1.1. Mallet

The mallet is in the oscillators category. It strikes once for each note. Each strike is a pulse that lasts as long as the mallet touches what it hits.

Hardness is in hertz. 200 is soft felt, 1000 is rubber, and 5000 is wood. A strike fully drives what it hits up to about half of this frequency.

Louder notes strike harder and brighter. Two inputs control how much: dynamics, in dB, and stiffening, in octaves.

The mallet also has:

* a noise share
* a bounce time and a bounciness, for a mallet that is dropped and left to bounce
* a trigger gate, which also strikes.

### 7.1.2. Resonator

The resonator is in the filters category. It is one part of an instrument, made of its modes.

Its kind says where the modes lie. The kinds are:

* a bar
* a tine, which is a bar held at one end, as in an electric piano
* a membrane, such as a drum skin
* a plate
* a string
* a closed tube
* a formula of n, the mode's number.

Decay and top decay are in seconds.

Strike point and pickup point go from 0 to 1 along the part. Each mode is driven and heard according to how much it moves at that point. For example, a string struck a seventh of the way along has no seventh partial.

A damper comes down when you let go of the key. It has its own decay and point.

With key tracking off, the resonator has a fixed frequency, so it works as a body. If you put it after the voice sum, it works as a soundboard that every note shares.

### 7.1.3. String

The string is in the filters category. It is a stiffened Karplus-Strong string. It has:

* decay and top decay
* inharmonicity
* a strike point and a pickup point; 0 means none
* a unison of up to 8 strings, each a little detuned from the others, as a piano has three strings for each note.

### 7.1.4. Pickup

The pickup is in the distortion category. It is an electric piano's pickup.

* Distance is how far away the pickup is. The nearer it is, the more it bends the sound, into a bark of harmonics.
* Offset is how far to one side the sound rests. At 0, the note comes out an octave up, and sounds like a bell.

### 7.1.5. Tube

The tube is in the filters category. It is the bore of a clarinet or a flute.

* Its mouth is either closed, which gives odd harmonics only, or open, which gives every harmonic.
* Its decay sets how easily it speaks.
* Its bell sets how bright it is.

It has two outputs. Audio is the sound at the bell. Back is the sound that returns to the mouth.

### 7.1.6. Breath

The breath is in the oscillators category. It is either a reed or a jet. While the key is held, it blows at its pressure. It takes 15 ms to start and to stop, as a tongue does.

* A reed starts to speak at a pressure of about 0.5. Past 1.5, it overblows.
* A jet starts to speak at 0.6, and chokes from 0.9. Its jet input, the travel share, chooses the register. 0.3 plays the octave.

### 7.1.7. Bow

The bow is in the oscillators category. It has a velocity and a force. A bow sings at about half of each. Slower than that, it whistles on a harmonic. Faster, it slips and goes silent.

## 7.2. Wiring them

### 7.2.1. Struck and plucked instruments

A struck or plucked instrument is a chain that goes one way. It needs no envelope, because the string or resonator keeps its voice while it rings on after you let go of the key.

* Mallet into resonator into voice sum: a marimba, a bell, or a drum.
* Mallet into string into voice sum, with a resonator after the voice sum as the body: the outline of a piano.
* Mallet into resonator (tine) into pickup into voice sum: an electric piano.

### 7.2.2. Blown and bowed instruments

A blown or bowed instrument pushes back on the player. So it is a loop of two modules.

For a blown instrument:

1. Connect the breath's audio output to the tube's audio input.
2. Connect the tube's audio output to the voice sum.
3. Connect the tube's back output to the breath's back input. This closes the loop, so the connection is delayed automatically (section 2.2.4).

For a bowed instrument:

1. Connect the bow's audio output to the string's audio input.
2. Connect the string's audio output to the voice sum.
3. Connect the string's output to the bow's string input.

If you blow or bow too hard, the instrument does what a real one does. It overblows, squeals or chokes.

The physical folder of the factory library (chapter 10) has worked examples, from a marimba and a clarinet to timpani and a solo violin.
