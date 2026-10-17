# 7. Instruments built from parts

These modules model what an instrument is made of, and you wire them as the instrument is built. Every number is physical: a hardness in hertz, a decay in seconds to fall 60 dB, a place along a string from 0 to 1.

## 7.1. The parts

* Mallet (oscillators): one blow for each note, a pulse as long as the mallet is in touch with what it strikes. Hardness is in hertz: 200 is soft felt, 1000 rubber, 5000 wood, and the blow drives what it strikes fully up to about half that frequency. Louder notes are struck harder and brighter by the dynamics (in dB) and stiffening (in octaves) inputs. There is a noise share, a bounce time and bounciness for a mallet left to fall, and a trigger gate that strikes too.
* Resonator (filters): a part of an instrument as its modes. Its kind is a bar, a tine (a bar held at one end, an electric piano's), a membrane (a drum skin), a plate, a string, a closed tube, or a formula of n, the mode's number, that says where the modes are. Decay and top decay in seconds; strike point and pickup point from 0 to 1 along the part, which drive and hear each mode by how far it moves there, so a string struck a seventh of the way along has no seventh partial; a damper that comes down with the key, with its own decay and point. With key tracking off it is a body at a fixed frequency: put one after the voice sum for a soundboard every note shares.
* String (filters): a Karplus-Strong string made stiff, with decay, top decay, inharmonicity, strike point and pickup point (0 for none), and a unison of up to 8 strings a detune apart, as a piano has three.
* Pickup (distortion): an electric piano's pickup. Distance is how far off it is (nearer bends the sound more, into a bark of harmonics), offset how far to one side the sound rests: at 0 the note comes out an octave up, like a bell.
* Tube (filters): a clarinet's or a flute's bore. Its mouth setting is closed (odd harmonics) or open (every harmonic); its decay says how readily it speaks and its bell how bright it is. It has two outputs: audio, the sound at the bell, and back, what returns to the mouth.
* Breath (oscillators): a reed or a jet. It blows while the key is held at its pressure, starting and stopping over 15 ms as a tongue does. A reed plays from a pressure of about 0.5 and overblows past 1.5; a jet speaks from 0.6 and chokes from 0.9, and its jet input, the travel share, picks the register: 0.3 plays the octave.
* Bow (oscillators): velocity and force. A bow sings at about a half of each; slower whistles on a harmonic, faster slips and falls silent.

## 7.2. Wiring them

Struck and plucked instruments are one-way chains and need no envelope, because a string or a resonator holds its voice while it rings on after the key:

* Mallet into resonator into voice sum: a marimba, a bell, a drum.
* Mallet into string into voice sum, with a resonator body after the voice sum: a piano in outline.
* Mallet into resonator (tine) into pickup into voice sum: an electric piano.

Blown and bowed instruments push back, so they are a loop of two modules:

* Breath audio into tube audio, tube audio into voice sum, and the tube's back output into the breath's back input. That last connection closes a cycle and is made delayed by itself.
* Bow audio into string audio, string audio into voice sum, and the string's output into the bow's string input.

Blow or bow too hard and the instrument does what a real one does: it overblows, squeals or chokes. Finding where the limits are is part of the point.

Example patches ship with the repository: marimba, electric piano, clarinet, flute and bowed string.
