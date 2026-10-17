# 7. Instruments built from parts

These modules model what an instrument is made of, and are wired as the instrument is built. Every number is physical: a hardness in hertz, a decay in seconds to fall 60 dB, a place along a string from 0 to 1.

## 7.1. The parts

* Mallet (oscillators): one blow per note, a pulse as long as the mallet stays in contact with what it strikes. Hardness is in hertz: 200 is soft felt, 1000 rubber, 5000 wood, and the blow drives what it strikes fully up to about half that frequency. Louder notes strike harder and brighter, by the dynamics (in dB) and stiffening (in octaves) inputs. There is a noise share, a bounce time and bounciness for a mallet left to fall, and a trigger gate that also strikes.
* Resonator (filters): one part of an instrument, as its modes. Its kind is a bar, a tine (a bar held at one end, as in an electric piano), a membrane (a drum skin), a plate, a string, a closed tube, or a formula of n, the mode's number, giving where the modes lie. Decay and top decay are in seconds. Strike point and pickup point, from 0 to 1 along the part, drive and hear each mode by how far it moves there, so a string struck a seventh of the way along has no seventh partial. A damper comes down with the key, with its own decay and point. With key tracking off it is a body at a fixed frequency; placed after the voice sum, it is a soundboard every note shares.
* String (filters): a stiffened Karplus-Strong string, with decay, top decay, inharmonicity, strike point and pickup point (0 for none), and a unison of up to 8 strings a detune apart, as a piano has three.
* Pickup (distortion): an electric piano's pickup. Distance is how far away it sits (nearer bends the sound more, into a bark of harmonics), and offset how far to one side the sound rests; at 0 the note comes out an octave up, bell-like.
* Tube (filters): a clarinet's or flute's bore. Its mouth is closed (odd harmonics) or open (every harmonic); its decay sets how readily it speaks, and its bell how bright it is. It has two outputs: audio, the sound at the bell, and back, what returns to the mouth.
* Breath (oscillators): a reed or a jet. It blows at its pressure while the key is held, starting and stopping over 15 ms as a tongue does. A reed speaks from a pressure of about 0.5 and overblows past 1.5; a jet speaks from 0.6 and chokes from 0.9, and its jet input, the travel share, selects the register: 0.3 plays the octave.
* Bow (oscillators): velocity and force. A bow sings at about half of each; slower whistles on a harmonic, and faster slips and falls silent.

## 7.2. Wiring them

Struck and plucked instruments are one-way chains and need no envelope, as a string or resonator holds its voice while it rings on after the key:

* Mallet into resonator into voice sum: a marimba, a bell, a drum.
* Mallet into string into voice sum, with a resonator body after the voice sum: a piano in outline.
* Mallet into resonator (tine) into pickup into voice sum: an electric piano.

Blown and bowed instruments push back, so they are a loop of two modules:

* Breath audio into tube audio, tube audio into voice sum, and the tube's back output into the breath's back input. That last connection closes a cycle and is made delayed automatically.
* Bow audio into string audio, string audio into voice sum, and the string's output into the bow's string input.

Blown or bowed too hard, the instrument behaves as a real one does: it overblows, squeals or chokes.

The physical folder of the factory library (chapter 10) holds worked examples, from a marimba and a clarinet to timpani and a solo violin.
