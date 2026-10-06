# Lorenz

## 1. What it is

The Lorenz attractor, run in real time: three outputs that wander smoothly without ever repeating and without ever running away. Slow, it is an LFO that never loops, for drift; fast, a chaotic buzzing tone. Code: `Lorenz` in engine/src/modules/chaos.rs.

Global by default. Per voice, every voice wanders its own way.

## 2. Ports

* speed: how many of the system's units of time pass each second, rest 1, what is connected multiplying. At 1, x swings from one lobe to the other about once a second, never quite regularly. A host's automation of the rest reaches 0 to 10. Negative speeds are taken as 0: backwards in time the system runs away.
* x, y, z: mono, sound, each declared -1 to 1. x swings between two sides, lingering on each before crossing; y moves much like x, a little ahead of it; z rises and falls in loops without crossing sides.

No settings.

## 3. How it works

Lorenz's system with his values:

```text
dx/dt = sigma (y - x)          sigma = 10
dy/dt = x (rho - z) - y        rho = 28
dz/dt = x y - beta z           beta = 8/3
```

followed by Heun's method, one step a sample, in 64 bits:

```text
dt = min(max(speed, 0) / sample_rate, 0.01)
k1 = f(s);  k2 = f(s + dt k1);  s = s + dt (k1 + k2) / 2
```

Beyond a step of 0.01 Heun's method is no longer close enough to stay on the attractor, so speeds above 0.01 times the sample rate (480 at 48 kHz) are capped there. Should the state ever stop being finite, it starts again where it began.

The outputs are brought to about -1 to 1 by the attractor's extent: x within about 20 of nothing, y within about 27, z between about 0 and 50.

```text
x out = x / 20;   y out = y / 27;   z out = (z - 25) / 25
```

Each voice starts near the attractor at (-8 + 0.01 n, 8, 27), n its voice number: a hundredth apart, which chaos soon makes as far apart as anything. Notes do not restart it.

## 4. Tests

testing/tests/modulators.rs: over ten seconds at speed 4 each output stays within 1.3 and covers most of its range, and x crosses between lobes more than ten times at irregular gaps; at speed 0 it stands still; per voice, two voices wander apart. The stress patches run it as the depth of every modulation in the modulation tower, and with its speed swept by a million, finite throughout (docs/testing.md).
