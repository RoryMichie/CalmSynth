# The DX7's voices in sysex

What a Yamaha DX7 sends and takes as system exclusive messages for its voices, as .syx files hold them, and as Dexed reads them (github.com/asb2m10/dexed, source/core/Cartridge.cpp and source/parameter/Model.h). This is an account of the format, not of what CalmSynth does with it; dx7/src/lib.rs reads it, and docs/cli/import-dx7.md says what is made.

## 1. The messages

Every message is F0, Yamaha's 43, a byte whose low four bits are the MIDI channel less 1 (the high four 0, a dump), the format number, two bytes of length (seven bits each, high first), the data, a checksum, and F7. The checksum makes the sum of the data's bytes a whole number of 128s: `(-sum) & 0x7F`.

* **A single voice (VCED):** format 0, length 01 1B (155), 163 bytes in all. The voice's 155 parameters, one a byte, section 2.
* **A bank of 32 voices (VMEM):** format 9, length 20 00 (4096), 4104 bytes in all. Each voice packed into 128 bytes, section 3, in order.

A .syx file may hold one message, several, or other messages besides (the DX7's function data, a TX802's performances); a file of 4096 bytes with no F0 is a bank's data alone, and one of 155 a voice's. Some banks from the time have bytes above their parameters' ranges, or set bit 7 where the format leaves it free; Dexed takes the low seven bits of every byte, scales a pitch envelope's value above 99 into its range by value / 255 * 99, and passes the rest on as they come.

## 2. A voice, unpacked

155 bytes: 21 for each operator, operator 6 first and operator 1 last (bytes 0 to 125), then 19 for the voice and 10 for its name.

An operator's 21, by its place from 0:

* 0 to 3: EG rates 1 to 4, 0 to 99. 4 to 7: EG levels 1 to 4, 0 to 99.
* 8: keyboard level scaling break point, 0 to 99 (0 is A-1, 39 is C3, 99 is C8).
* 9, 10: left and right depth, 0 to 99. 11, 12: left and right curve, 0 to 3 (-LIN, -EXP, +EXP, +LIN).
* 13: keyboard rate scaling, 0 to 7. 14: amplitude modulation sensitivity, 0 to 3. 15: key velocity sensitivity, 0 to 7.
* 16: output level, 0 to 99. 17: oscillator mode, 0 ratio, 1 fixed. 18: frequency coarse, 0 to 31. 19: frequency fine, 0 to 99. 20: detune, 0 to 14, 7 the middle.

The voice's, from byte 126:

* 126 to 129: pitch EG rates 1 to 4; 130 to 133: pitch EG levels 1 to 4; 0 to 99, 50 the pitch as played.
* 134: algorithm, 0 to 31 for 1 to 32. 135: feedback, 0 to 7. 136: oscillator key sync, 0 or 1.
* 137: LFO speed; 138: LFO delay; 139: LFO pitch modulation depth; 140: LFO amplitude modulation depth; each 0 to 99. 141: LFO key sync, 0 or 1. 142: LFO wave, 0 to 5 (triangle, saw down, saw up, square, sine, sample and hold). 143: LFO pitch modulation sensitivity, 0 to 7.
* 144: transpose, 0 to 48, 24 being C3 as written: 12 an octave down.
* 145 to 154: the name, ten ASCII letters, padded with spaces.

Nothing else the DX7 does is in a voice: the pitch wheel's range and step, the modulation wheel's, foot controller's, breath controller's, and aftertouch's ranges and assignments, portamento, and mono or poly are the instrument's function data, and an operator's on or off is the panel's.

## 3. A voice, packed into a bank

128 bytes. For each operator, operator 6 first, 17 bytes at 17 times its place:

* 0 to 10: as the unpacked 0 to 10.
* 11: left curve in bits 0 and 1, right curve in bits 2 and 3.
* 12: rate scaling in bits 0 to 2, detune in bits 3 to 6.
* 13: amplitude modulation sensitivity in bits 0 and 1, velocity sensitivity in bits 2 to 4.
* 14: output level. 15: oscillator mode in bit 0, frequency coarse in bits 1 to 5. 16: frequency fine.

Then:

* 102 to 109: the pitch EG's rates and levels. 110: algorithm, bits 0 to 4.
* 111: feedback in bits 0 to 2, oscillator key sync in bit 3.
* 112 to 115: LFO speed, delay, pitch modulation depth, amplitude modulation depth.
* 116: LFO key sync in bit 0, wave in bits 1 to 3, pitch modulation sensitivity in bits 4 to 6.
* 117: transpose. 118 to 127: the name.
