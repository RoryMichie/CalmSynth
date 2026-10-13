# DX7 LFO

## 1. What it is

The Yamaha DX7's LFO: one for the whole instrument, as the DX7 has it, so that every note of a chord moves together and a key pressed while others are held does not start it again. It gives out its wave and how far it has faded in after its delay, for a classic FM kit under the DX7's laws (docs/modules/kits/classic-fm.md, section 4), whose LFO and LFO fade inputs take them; the depths and sensitivities are the kit's, as each voice's are on the DX7. Global by its nature, and cannot be told otherwise. Engine name "DX7 LFO", key "dx7 lfo", short name "LFO", category modulators. Code: `Dx7Lfo` and `Lfo` in engine/src/modules/dx7.rs, ported from msfa's lfo.cc (CREDITS.md, section 5).

It is a module of its own rather than a part of each kit's voice because the DX7's is one: a voice cannot know when another voice's key went down, and a patch's voices may be split among threads, so only a global module hears every key.

## 2. Ports

Inputs, each a whole number heard at once when set, a nudge a step:

* **speed**, 0 to 99, rest 35.
* **delay**, 0 to 99, rest 0.
* **key sync**, 0 or 1, rest 1.
* **wave**, 0 to 5, rest 0: triangle, saw down, saw up, square, sine, sample and hold.

Outputs, as sound:

* **LFO**, -1 to 1: the wave, 0 the middle of its swing.
* **fade**, 0 to 1: how far it has faded in after its delay.

## 3. How it works

Every 64 samples from when the module began, at any sample rate, the inputs are read and, as msfa's Lfo does:

```
delta = speed_hertz[speed] * (4437500000 * 64 / rate)        2^32nds of a cycle a block
a = 99 - delay
first, second = unit * (16 + (a & 15)) << (1 + (a >> 4)),  unit * max(0x80, that & 0xff80)
                (both the most there is at a delay of 0)    unit = 64 * 25190424 / rate
on a key pressed after silence: phase = 2^31 - 1 where synced; delay state = 0
phase += delta
wave  = triangle, saw down, saw up, square, sine, or sample and hold of the phase, 0 to 2^24;
        the sample and hold draws (state * 179 + 17) mod 256 each time the phase wraps
delay state += first until it is half way, second after; fade = 0 until half way, then the
        state's top bits rising to 1, and 1 once it would overflow
LFO = (wave - 2^23) / 2^23,  fade = fade / 2^24
```

The speeds in hertz are Dexed's table, measured from a DX7: about 0.065 Hz at 0, 5.8 at 35, 10.5 at 63, and 50.9 at 99, with its ratio of 4437500000 to 2^32. The values are exact in single precision, so a kit reading them back has the integers msfa has. A key pressed after silence is heard at the next block, as in Dexed.

## 4. Tests

testing/tests/dx7.rs, `the_lfo_steps_as_dexeds_does`: every wave at speeds 0, 35, 70, and 99, delays 0, 1, 50, 98, and 99, synced and not, for 3000 blocks from a key, to the checksum Dexed's own lfo.cc gives. The kit's tests play it into a kit (docs/modules/kits/classic-fm.md, section 6), and the random patches add one bending a DX7 kit.

## 5. Open

* Its blocks are counted from when the module began, not from Dexed's; a key is heard up to 64 samples late, as in Dexed.
