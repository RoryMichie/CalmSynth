# Ideas

Designs not built that have no module or area of their own yet. An idea that extends an existing module is in that module's file, under Open; one that extends an area (the engine, the plugin, the controller, the command line, the files) is in that area's Open section.

## 1. Modules not yet made

A survey of what the catalogue lacks, in a suggested order. None is built.

### 1.1. Mid and side as routing

One module turning left and right into mid and side, and the same module with its switch the other way turning them back, so every module between works on the mid or the side alone:

    m = (l + r) / 2,  s = (l - r) / 2
    l = m + s,        r = m - s

### 1.2. A widener that survives mono

The sides a quarter of a cycle apart at every frequency, by the frequency shifter's Hilbert pair:

    R = cos(theta) x + sin(theta) H(x)

The mono sum's size, |1 + e^(-i pi/2)| = sqrt(2), is the same at every frequency, where a Haas delay's sum combs, |1 + e^(-i w tau)|. Haas as a choice beside it.

### 1.3. Placing a sound for headphones

Brown and Duda's structural model: Woodworth's interaural time difference, (a / c)(theta + sin theta), a the head's radius and c the speed of sound; a one-pole, one-zero head shadow each side; a few echoes for the pinna; azimuth and elevation in degrees.

### 1.4. Early reflections from a shoebox room

Allen and Berkley's image sources: the room's size and where the sound and the listener are, in metres; each image a tap of delay distance / c and gain reflectivity^bounces / distance, feeding the reverb's network. Each tap could take its own interaural time (section 1.3), so the room is heard with its shape.

### 1.5. Filters

* OB-Xd's 2-pole filter, low pass, notch, and high pass on one morph; and its 4-pole with a slope from 6 to 24 dB an octave continuously, as Surge has them.
* Surge's tri-pole.
* A spectral filter whose gain is a formula over frequency or harmonic, by the spectral compressor's transform and the wavetables' formula language (docs/files/wavetables.md, section 3), which would also give freeze, blur, and shift.

### 1.6. Smaller effects and utilities

* A correlation output, for mono safety.
* An ensemble.
* A transient shaper.
* Tape saturation and wow (ChowTape is GPL, so it could be ported).
* A tape stop.
* A reverser.
* A slew limiter.

### 1.7. A crackle

Vinyl crackle and similar sparse noise: impulses at random times and sizes, filtered. No module makes it; fitting a recording with vinyl noise in it needs one (docs/cli/analysis.md, section 10.2).
