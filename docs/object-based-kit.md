# The object-based kit

Objects in a room (Rory and Claude, 20 October 2026): struck, thrown, bouncing off the floor, the walls, and one another, breaking, and leaving the room through whatever is open, each sounding by its own modes and heard by a pair of microphones standing in it. It grew out of wanting a kalimba struck harder than a hand can, and takes in the shoebox room's early reflections that docs/ideas.md, section 1.1, once proposed. The kit is named for its objects rather than its room, so that typing r in the module list does not offer it among the reverbs (Rory).

Built: the engine (engine/src/modules/kits/objects.rs over calmsynth_dsp's material.rs, shape.rs, world (dsp/src/world/, a file for each part), and air.rs), the room editor in the controller (controller/CalmSynth/RoomEditor.cs), and twenty-six patches in testing/patches/objects. Section 11 says what is not built.

The idea is not new to research: van den Doel, Kry, and Pai's FoleyAutomatic (2001), O'Brien, Shen, and Gatchalian's sounds from rigid-body simulation (2002), Raghuvanshi and Lin's large scenes (2006), Zheng and James's fracture sounds (2010). It is new as an instrument.

## 1. The three things

* **Objects:** a shape, a size, and a material (section 2). Their modes, how they bounce, and how they break follow. A tine, a striker, a thrown ball, a broken piece, and the room's surfaces are all bodies of one kind.
* **Contacts:** where two bodies meet. One law for every meeting (section 3): a strike, a bounce, a stick's chatter, a lid buzzing on its rim.
* **Air:** what each body gives out, carried to the microphones directly, off the surfaces, and through a closed wall (sections 5 to 7).

## 2. Objects

### 2.1. What the player chooses

The kit has six objects, each by its settings:

* **Name,** words of the player's, or nothing (Rory, 8 December 2026). The controller's tree says a named object's category by its name, "bowl" for "object 2". Its inputs and settings are named by its number all the same, which is how a patch and the command line know them. The room editor says it by its name too, in its list of things, as it is picked up and put down, and in what has happened: "bowl at C 4 hit the floor", "a piece of bowl hit the west wall" (`KitLog.Names`, `KitLog.Called`). A line of the log keeps the name its object had when it happened.

* **Role:** off; placed, once, at its place; loose, once at its place but free, hanging there until struck and going home as its returns setting says (section 3.9); one for each key, made in the room the first time its key is struck, each spacing apart along the width; launched only, made when a launcher throws it or strikes with it; or inside an object, so many of it, its count, 1 to 16, inside another object's placed body, its in setting saying which (section 3.8).
* **Shape:** ball, shell (a closed hollow ball), tube (open, twice as long as it is across, its end as solid as its end input says), bowl (half a shell, open at its rim, which faces a way: section 3.7), bar, tine, rod, plate, box (a piece of furniture whose panels ring), or formula.
* **Material:** one of fifteen (section 2.2).
* **Presence:** heard; silent, meeting everything and giving out nothing; or invisible, giving out nothing and meeting only what is inside it (section 3.10).
* **Modes:** 1 to 32.
* **Breaks:** as its material does, or dents, cracks, shatters, or never, whatever it is made of (section 8).
* **Tuned:** its lowest mode at the key that strikes or throws it, or at A 440 for a placed one, its size found from the pitch; or its size its own, setting its pitch. A free body is held to half the room's least measure and to the kit's heaviest input, 40 kg to begin with (section 3.4), keeping a tuned pitch; one sized by hand rings as the size it is held to.
* **Loudness:** as it is, or even (section 6.5).
* **Ratio formula** (the formula shape's) and **level formula,** of n, the mode's number from 1, as the resonator's are.

And its inputs, each in natural units: x, y, z in metres; size and thickness in centimetres; pitch in semitones on every mode; level in dB, which changes what is heard and not how it moves; knock in dB beside the level, how loud its sudden stops are as a whole (section 6.4); shards, how many pieces each mode it loses becomes, 1 to 8 (section 8); decay and top decay in seconds, 0 for the material's own; spacing in centimetres; strength in metres a second, 0 for the material's own; density, stiffness, and friction, plain multipliers of its material's, resting at 1, and bounce, a multiplier of the restitution of every blow it is in, the lesser of the two materials', held to 1 (Rory: steel as light as balsa); glide, drive, wobble, wobble rate, wobble quickening, bend, rattle, coupling, and spin (section 8); roundness, 1 a sphere that rolls to 0 a grain that will not (section 3.6); for a bowl, its mouth's elevation and direction in degrees (section 3.7); and for each of the first eight modes a level, a plain multiplier resting at 1, and a pitch in semitones. Placed and keyed objects do not move: in a contact their mass is infinite. Furniture is a placed box (Rory: it needs nothing more).

Its preset sets at once what a thing is (engine/src/modules/kits/presets.rs; Rory: presets, with the empty casings of a nine-millimetre bullet and a twelve-gauge shotgun shell among them): its shape, material, modes, and tuning, and its size, thickness, solidity, roundness, end, and density, and for what fills another object its count of beads and its grains; the patch forgets its own rests of those inputs for the preset's (`ModuleSpec::forgets_rests`). Bars, a tine, and a tubular bell tuned to the keys; a singing bowl of brass 16 cm across, a coconut's half, a tin can, a tube of aluminium 7 cm across and 0.3 mm thick, a glass jar, a tube with a base 0.3 of it, an egg shaker, a wooden block; a steel ball bearing, a glass marble, a ping-pong ball a fiftieth solid, a tennis ball of rubber 6.7 cm across a tenth solid, mallet heads of felt and rubber, a rubber ball; the empty casing of a 9 mm round, a brass tube a centimetre across with a wall of 0.3 mm, ringing first near 5.4 kHz, its thick base 0.6 of it, and of a twelve-gauge shell, a plastic hull 2 cm across with a wall of 0.62 mm, ringing at E flat 6 (Rory: from D 6 to F sharp 6, as one dropped is remembered), its brass head 0.65 of it, each 0.4 round, bouncing six to eight times, where once heavier by their density it rang 9.5 semitones low and hardly left the floor, rolling one way and tumbling the other, tossed onto concrete by testing/patches/objects/objects spent casings.calmsynth; and shaker beads, rice, dried seeds, steel shot, and sand, 3000 grains of glass half a millimetre across. Tested in testing/tests/objects.rs.

### 2.2. What a material sets

calmsynth_dsp::material:

| Material | E (GPa) | Density (kg/m^3) | Loss | Restitution | Struck too hard | Strength (m/s) |
|---|---|---|---|---|---|---|
| Steel | 200 | 7850 | 0.0002 | 0.9 | dents | 12 |
| Brass | 100 | 8500 | 0.0004 | 0.85 | dents | 8 |
| Aluminium | 70 | 2700 | 0.0005 | 0.85 | dents | 6 |
| Glass | 70 | 2500 | 0.001 | 0.9 | shatters | 3 |
| Oak | 11 | 700 | 0.008 | 0.55 | cracks | 6 |
| Bamboo | 20 | 700 | 0.006 | 0.6 | cracks | 8 |
| Plastic | 2.5 | 1100 | 0.02 | 0.7 | cracks | 10 |
| Rubber | 0.02 | 1100 | 0.1 | 0.8 | never | |
| Felt | 0.005 | 300 | 0.3 | 0.3 | never | |
| Brick | 15 | 1900 | 0.01 | 0.5 | cracks | 5 |
| Concrete | 30 | 2400 | 0.01 | 0.5 | cracks | 8 |
| Plaster | 5 | 1000 | 0.02 | 0.5 | cracks | 3 |
| Carpet | 0.002 | 300 | 0.5 | 0.2 | never | |
| Foam | 0.0002 | 30 | 0.4 | 0.2 | never | |
| Acoustic panel | 0.0001 | 100 | 0.6 | 0.1 | never | |

Loss is the loss factor: a mode at f hertz falls 60 dB in 2.2 / (loss * f) seconds, so steel's 1 kHz mode rings 11 seconds and oak's a quarter of one. Each also has a Poisson's ratio, for Hertz's law; and, as a surface of the room, its absorption below about 500 Hz and above 2 kHz and its thickness. The numbers are handbook values, rounded: what a sound designer hears of a material. Two are for treating a room (Rory): foam, 5 cm of it, takes 0.3 of what meets it below 500 Hz and 0.9 above 2 kHz, so a room of it still keeps its low mids a while, as felt does; an acoustic panel, 10 cm of mineral wool behind fabric, takes 0.8 and 0.95, and a room of them is dead through the low mids too. Both are soft enough that what is thrown into them sinks in and stops.

### 2.3. Modes from shape and material

calmsynth_dsp::shape. The lowest mode goes as the material's speed of sound, c = sqrt(E / density), and inversely as the size, to the first power for a solid ball and the second for whatever bends:

    solid ball, radius a:                f1 = 0.42 * shear speed / a          (Lamb's 0S2, ka = 2.64)
    hollow ball, its wall solidity * a:  f1 = f_thin + (f_solid - f_thin at a wall of a) * solidity^2,  f_thin the shell's
    free bar, thickness h, length L:     f1 = 1.028 * c * h / L^2             (beta L = 4.730)
    tine, held at one end:               f1 = 0.1615 * c * h / L^2            (beta L = 1.875)
    rod, diameter d:                     f1 = 0.890 * c * d / L^2
    plate, L by 1.5 L:                   f1 = (pi / 2) * h * c / sqrt(12 (1 - v^2)) * (1 / L^2 + 1 / (1.5 L)^2)
    bowl, radius a, wall h:              f1 = 0.1233 * c * h / a^2            (Rayleigh's ring, n = 2)
    tube, radius a, wall h:              f1 = 0.1233 * c * h / (a^2 sqrt(1 - v^2))
    shell, radius a, wall h:             f1 = W2 * cp / (2 pi a),  cp = c / sqrt(1 - v^2)

What is open, a ring, a bowl, a bell, a tube, bends into an oval without stretching, and rings low, by its wall's bending. A closed sphere cannot: no closed surface bends without stretching somewhere, and a sphere's lowest modes stretch its whole skin, near the speed of sound over its size whatever its wall. Its mode n is W_n times cp / (2 pi a), its membrane's lower branch (Baker, 1961) with its bending added as a plate-stiff ring's, the stiffnesses together:

    W_m^2 = ((1 + 3v + L) - sqrt((1 + 3v + L)^2 - 4 (1 - v^2) (L - 2))) / 2,   L = n (n + 1)
    W_b   = (h / a) n (n^2 - 1) / sqrt(12 (n^2 + 1))
    W_n^2 = W_m^2 + W_b^2

0 at n = 1, the sphere moving whole; near 0.67 at n = 2 for v = 0.37, and those above crowding up toward sqrt(1 - v^2), spread as the wall thickens. So a plastic egg shaker 5 cm across rings first near 7 kHz, not 450 Hz, and a ping-pong ball near 8.7 kHz (Rory: the egg shaker too low, its size always retuned). Until 22 October 2026 a shell rang as a ring, which made a tuned hollow steel ball hand-sized; at middle C a closed one is 4.5 m across, and the bouncing and hammered balls are tubes. A tube is a ring along its length, stiffer by 1 / sqrt(1 - v^2) for being held straight by the rest of it; its length is twice its width, for its mass, surface, and how it tumbles, m (a^2 / 2 + L^2 / 12) across it. Its end (0 to 0.9) is the share of its mass in a solid end: heavier by it, its wall ringing as before, and its modes pushing back on a blow by 1 - end of what they would, as a ball's by 1 - solidity, the end taking that share of its blows, which does not give. A thin open tube landing dents its wall, rings, and hardly leaves the floor: a 2 cm one of plastic, its lowest mode slower than its blow, comes back at a tenth of its speed, where at 3.5 kHz it comes back at four fifths.

A ball's solidity (Rory), 0 a skin as thin as can be, 2 percent of its radius, to 1 solid through, makes its wall that share of its radius: its mass is a hollow ball's, 4/3 pi (a^3 - (a - wall)^3) times its density; its pitch goes from a thin closed shell's to Lamb's smoothly, as above, and its modes' ratios with it; and its modes push back on what meets it as a shell's do by 1 - solidity, not at all solid. A solid steel ball a centimetre across rings first at some 270 kHz, heard only by its knock, a click as long as its blow, 2.94 times its deepest squeeze over its speed (section 3.2): 1.27 cm of steel dropped a metre onto oak meets it for some 78 microseconds and clicks up to some 12 kHz, 5 cm for some 310 and up to some 3 kHz, the softer of the two setting the squeeze, so that steel, brass, and brick balls click alike on oak and differ in their bounces (Andrew Gillespie took the click's top for a ring); a twentieth solid, near 110 kHz, as a closed shell: a hollow ball rings by its skin. A hollow ball can hold an object inside it. A bar's, a tine's, a rod's, a plate's, and a box's upper modes and their shapes along the body are the modal bank's (calmsynth_dsp::modal); a ball's are Lamb's 0S_n by the Rayleigh wave's approximation, (n + 0.5) / 2.5 of the lowest; a bowl's and a tube's Rayleigh's ring, n (n^2 - 1) / sqrt(n^2 + 1) over the lowest's, a singing bowl's ratios, shaped around the rim as cos(n pi x); a shell's W_n / W_2, and a hollow ball's going from those to Lamb's as it fills. Tuning inverts the law and finds the size, the thickness kept. Every mode is normalized to move 1 where it moves most, and has a quarter of the body's mass.

Where a body is struck says which modes ring only on a bar, a tine, a rod, a plate, or a box. Every mode of a ring, a tube, a bowl, or a shell is a pair, cos n theta and sin n theta around it (a shell's, 2n + 1), which a blow anywhere meets at the most of one, their squares together 1 wherever it lands; so each mode moves as 1 wherever it is met, as a ball's do. Until 25 October 2026 they went as cos n pi x alone, and a tube struck at the middle of its range lost every odd mode (Andrew Gillespie: only 5.4, 12.8, and 23 times the lowest rang).

A straight bar is bright and high: oak 40 cm long and 2 cm thick is about 510 Hz, its modes at 1, 2.76, 5.40. A marimba's bars are cut away beneath to sound lower and put their modes at 1, 4, and 10, which testing/patches/objects/objects marimba.calmsynth does by the formula shape, n^2 + (n - 1)(n - 2) / 2.

## 3. Contacts

calmsynth_dsp::world.

### 3.1. One law

Two bodies meet when the spheres or boxes they collide as overlap. What does not move, a placed or keyed object, lies in the room as a slab (`Shape::half_slab`): a plate flat, a bar, tine, rod, or formula's bar along the room's depth, so that bars spaced by key along its width lie side by side as a marimba's do, and a box as a box; a ball or a shell is its own sphere. What is free is a sphere, 1.5 times a bar's thickness, a rod's own radius, or a box as a box. Where a slab with places along it is met says which of its modes ring, as a strike point does: a ball landing on a bar's middle loses the modes still there. The room's surfaces are planes, each the size of its face. The overlap is the rigid one plus how far each surface's modes have moved it toward the other, and the force is Hertz's law with Flores and others' damping (2011):

    F = K * overlap^1.5 * max(0.2, 1 + lambda * closing speed)
    K = (4/3) * E* * sqrt(R*),   1 / E* = (1 - v1^2) / E1 + (1 - v2^2) / E2
    lambda = 8 (1 - e) / (5 e v0)

A soft material pushes harder as it is pressed further than Hertz's law has a solid push, its push going as overlap^1.5 (overlap / depth)^h (calmsynth_dsp::material, `hardening`): felt's h 1 at half a millimetre, as a piano hammer's felt is measured to go as overlap to the 2.5 or more; carpet's, foam's, and a panel's 0.8 at 2 mm; rubber's 0.3 at 0.3 mm; the softer of the two's taken. So a soft mallet struck hard meets for shorter, and is brighter as well as louder, as an ordinary blow's is as it was (tested in dsp/src/world/tests/breaking.rs: a felt ball's blow on an aluminium bar is more than twice as long at 0.5 m/s as at 4, where by Hertz alone it was 1.4). e is the lesser restitution of the two, times v0^2 / (v0^2 + 0.3^2), so that a blow met slowly gives back less and less, as rough real surfaces do (`LIVELY`: at every speed alike, a bead in an egg bounced smaller and smaller for a second, a zip; Rory: real beads stop after one click and maybe one tiny bounce); v0 the speed they met at, no less than 0.2 m/s; friction the geometric mean of the two materials' coefficients, steel on steel 0.15, rubber on concrete 0.63, as handbooks take a pair. Flores's damping keeps a low restitution where Hunt and Crossley's own, 1.5 (1 - e) / v0, gives back far more than e of the speed: rubber dropped on oak keeps about 0.52 of its speed. The damping follows the bodies coming together, not their surfaces ringing, and never takes the push below a fifth (section 3.4). Friction takes from the speed along the surfaces that share of the push.

The force pushes the bodies apart and rings each body's modes: mode k, z = q - i q'/w, is given

    z += i * phi_k * F * dt / (m_k * w_k)

where phi_k is its shape where it is struck. A solid ball's modes are rung and heard but do not push back, its squash being Hertz's law's already; every other shape's do, which is how a hard striker on a ringing bar is thrown off and meets it again, chatter, with nothing added.

### 3.2. What speed and mass do

For a body of mass m meeting another at v:

    deepest overlap  = (5 * m * v^2 / (4 * K))^(2/5)
    peak force       ∝ m^(3/5) * v^(6/5)
    contact time     ≈ 2.94 * deepest overlap / v  ∝ m^(2/5) * v^(-1/5)

Twice as fast is 2.3 times the force and a contact 0.87 times as long, brighter by a fifth of an octave; four times as heavy at the same speed is 2.3 times the force and 1.74 times as long, darker by 0.8 octave. There is no ceiling: a launcher may strike at 1000 m/s.

Metal yields (Thornton, 1997). Its surface bears no more than its limiting pressure p, near its hardness: hard steel 5 GPa, brass 1.5, aluminium 1 (`Properties::yields`). Hertz's law holds to the overlap where its peak pressure reaches p, d_y = R (pi p / (2 E*))^2; pressed further, the push grows only as the overlap, F = F_y + pi p R (d - d_y); and coming back it unloads elastically as a patch flattened to a larger radius, R_p = 4 E* / (3 F_m) ((2 F_m + F_y) / (2 pi p))^1.5, to nothing at the dent's depth, giving back less than it took. A blow begins to yield from v_y = 1.56 sqrt(p^5 / (E*^4 rho)): a steel ball on steel from some 2.6 m/s, brass and aluminium from about half a metre a second, a steel striker on glass from some 15. Past it a blow meets for longer and pushes less than Hertz alone has it, its click duller, and a steel ball off a steel wall keeps 0.80 of its speed at 2 m/s, 0.75 at 6, and 0.61 at 20, as Goldsmith measured hard steel; a steel striker cracking a glass jar at 20 to 40 m/s peaks 4 dB lower than by Hertz. A contact is worked by its true overlap, found from Hertz's push at the true stiffness, so a softened one yields as it would. Glass breaks rather than yields; wood, stone, and the soft do not yield, as by their crushing strengths every tap on them would, where quick small contacts on them are far stiffer.

### 3.3. Working a contact

A contact is a stiff spring on whatever moves where it touches: each body's rigid mass and every one of its modes that pushes back, all at once,

    1 / m = sum over both bodies of (1 / M + sum over modes of phi_k^2 / (M / 4))

which is often far lighter than either body. It rings at w = sqrt(1.5 K sqrt(depth) / m), and is timed again every sample from its depth: a sample with a contact that would turn more than 0.4 radians in it, or that began short, is worked in 64 steps, its bodies' modes turned a 64th at a time. A contact ringing faster than 2 radians a sample, so shorter than about a sample and a half, is softened until it is not: shorter, it gives out only what is above half the rate, and comes out a single sample's spike, a digital tick, where it keeps its push softened. A contact begins where the surfaces meet, its modes' reach included: any overlap already there is pushed from, not against. A contact settled, 20 ms old and its bodies coming together or apart slower than 2 cm/s, as what rests or is pressed on something, is softened until a sample holds it and worked once: it rings only far above anything heard, and two coconut halves pressed rim on rim were worked 64 times a sample for as long as the key was held (Rory: the instance fell 13 ms behind). So is a gentle contact, its surfaces met slower than 0.5 m/s, from its start, softened by the depth its blow will reach: a rim rattling and rolling on what it lay on began a contact every few samples, each worked 64 times a sample (Rory: a coconut's half let fall spiked the processor). Its knock is foretold. A steel marble's clack lasts some 35 microseconds; softened to be worked once it lasts some 160, and heard as it went, its knock was a twentieth and 0 dB beads were not heard (Rory: marbles are louder than that, I can hear them in my hand). Its whole change of speed is known as it begins, (1 + e) times the speed it met at shared by the masses, and a blow shorter than a sample is heard as one sample's: each body is knocked by it then, all at once, and the softened contact's own pushes are left out of its knock. Marbles met just under 0.5 m/s knock 0.66 as loud as just over, where they were 0.06. (Worked in 8 steps at their own stiffness instead, marbles clacked, but rims and beads rattled on in them, and a thin lid sliding on concrete on one contact for seconds swung its modes as far as they may go and sank through the floor.) Each contact is worked in as many steps as it needs, 64 or one, and each body in as many as its finest contact: all worked in the finest, every body touching anything was turned 64 times a sample for one hard blow anywhere, and 16 marbles shaken in a box fell behind (Rory); and a body's modes are worked only up to the last that rings, so a steel marble's, all far above hearing, are not worked at all. The worst 10 ms of 16 marbles shaken in a box take some 5 ms. A settled contact, worked once and ringing at a few kilohertz where a real one rings far above hearing, is damped critically, c = 2 sqrt(k m), k its stiffness at its depth: undamped, steel marbles lying on one another chattered at some 2 kHz in bursts, a pulse wave as they settled (Rory). What sleeps is held still by what only rests on it, met at under 5 cm/s, as a pile settles from the bottom up, and only a bump wakes it.

A gentle contact is damped from its start, not only once settled, by as much as gives back its restitution, zeta = -ln e / sqrt(pi^2 + ln^2 e), critically as e goes to nothing, keeping a fifth of its push: by Flores's law, its speed held to 0.2 m/s, a gentle blow gave back nearly all it met, and a bead rolling round the curve of its egg hopped off the wall and met it again every 2 to 4 ms for half a second, each a new blow with its own knock, never 20 ms old and so never settled: the zip (Rory). A drop of a shaker went from some 1700 contacts to 140. And a softened blow rings its bodies' modes as its true blow would: softened, every gentle tap lasted some 160 microseconds, a steel bead's as a plastic one's, and rang nothing above a few kilohertz, so that a shaker's beads' material hardly mattered (Rory). Each mode is given, as the blow begins, J (H(tau) - H(softened)), H(t) = 1 / sqrt(1 + (w t / pi)^4) a half sine's spectrum, tau Hertz's time at its own stiffness, 2.94 * deepest / v, and the softened half its period; the softened pushes ring the modes as before, which push back on it. Rung all at once and the pushes then left out, a thin lid's modes pushed it off the floor with nothing to take it from them, and it rose faster than it fell. A steel bead now rings a small plate's upper modes far more than a plastic one, where without it the softened tap rang them not at all (`a_gentle_tap_rings_as_bright_as_its_blow_is_short`); steel beads drive a shaker 15 to 20 dB harder than plastic ones.

### 3.4. Nine things that went wrong, and what holds them

Each was found as a body thrown off at hundreds of metres a second, and each has a test in dsp/src/world/tests.

* **Pieces born inside one another.** A shattered body's pieces are put just clear of it, along the way each flies, and pieces of one blow pass through one another for their first tenth of a second. A contact between two free bodies begins only from an overlap a sample or two of coming together makes; against a surface or a fixed body, from any.
* **A contact timed by the body's mass alone.** A thin shell landing bends a long way, its modes far lighter at the rim than the shell: timed by the shell, the contact rang faster than it was worked. Hence the mass of section 3.3.
* **Damping that took the push away.** For a body drifting off faster than it met, 1 + lambda * closing speed goes below 0; clamped there, a buzzing lid's rim sank into the floor unresisted, and met the whole of Hertz's force at once when it turned. Hence the floor of a fifth.
* **Gaining speed.** Whatever its arithmetic did, a contact parts its bodies no faster than they met.
* **Sinking through the floor.** A thin rubber shell's lowest mode, linear, bends further than the shell is wide; driven into the floor at 9 m/s its centre sank past the floor's plane, where the floor, taking it for something below, pushed it on down for good (Rory: the tennis ball was never heard to bounce). A body now knows whether it has left the room, which it does only through an open face, and until it has the closed faces hold it in however deep it sinks; and what the modes add to an overlap against a surface is held to half the body's radius. Between two bodies it is held smoothly, as a tanh, to half the larger's: a kalimba's tine, a millimetre thick, swings its tip some 16 mm from a thumb's pluck, and held to half its own radius and clipped, its surface flipped from one end of a millimetre to the other as it swung, and every pluck of a ringing tine clicked (Rory). Freer, a hard thumb chatters on the tine's quick modes in its pluck, so the kalimbas' thumbs are 1.2 cm, where 1.8 was as bright as before only because the tine could not move.
* **The wrong body lifted.** A pair of free bodies is held in the order they were found, and a hand lifted the first of the two, which for a ball struck from above was the ball: the racket flew on into the floor. The hand now acts on whichever of the two it holds.
* **Half the speed lost off a wall.** In a sample worked in steps a contact changed its bodies' speeds a step at a time, but they were moved once, at the sample's end, by the speed they ended with: a ball turned about in a contact jumped, and a steel ball kept 0.56 of its speed off a steel wall at 6 m/s, though 0.91 at 1.8, where it was worked whole (Rory: the ball would not bounce merrily). Bodies in a contact now move a step at a time. And a contact is no longer softened as it deepens unless its steps cannot hold it, as a spring softened while pressed gives back less than it took.
* **Contacts that never parted.** A stick lifted away stops where it is and rings on, and its light modes swung its surface further than the gap it had left, so the contact, which parts when the gap is wider than the surfaces reach, never did: it pushed a little sound in forever, at -57 dB, and was worked 64 times a sample, sixteen of them after a minute's hammering on the dented bells (Rory: the processor went up and stayed). A striker taken away now leaves every contact it is in, and no contact outlasts a rigid gap of a centimetre.
* **Balls bigger than the room.** A tuned body's size is found from its pitch, and a solid steel ball rings as low as middle C only at ten metres across, 4000 tonnes; the lowest keys made it 100 m. Thrown into a room of 5 by 4 by 3, every wall pressed on it at once, peaking 80 dB over full scale (Rory: the ball shape is completely messed up). Held to the room it was still 14 tonnes, and bent the floor's thin oak a metre down and lay asleep in it, the contact humming on for good. A free body is now held to half the room's least measure and to 40 kg, its size made smaller by the power its mass goes as; a tuned one keeps its pitch, so the steel ball at middle C is 21 cm across and lies on the floor as it should.

### 3.5. Coming to rest

A free body that has touched something below it that does not fall, in the last 20 ms, and has gone under half a metre a second for 0.15 s, that speed going down with gravity (a twentieth of it weightless, so that a ball drifting off a floor it touched is still flying), is put to sleep: it stops moving and rings on, eight times shorter than it would free, as what lies on something is damped by it. A ringing piece on a floor rattles where it lies until then. So does a thin tube landing hard, which puts nearly all it had into ringing (a shell, until a closed one rang as it does: section 2.3): a 7.5 cm steel shell a millimetre thick, landing at 5.8 m/s, rings with 2.1 J of its 2.2 and hops on the floor five times at some 0.55 m/s, every 110 ms, as a pot lid dropped dances, a contact only pushing so that a surface ringing against the floor kicks the body up. Each hop is paid for by its ringing: what it has, moving and ringing, never grows between contacts and is less at every landing (tested in dsp/src/world/tests/regressions.rs). A round body rolling as it goes, a ball or a shell of roundness over a half, its turning at its speed, is not put to sleep while it rolls faster than 5 cm/s, but rolls on slowed by its rolling: by the half metre a second alone, a ball rolled across the floor at that speed stopped dead in a sixth of a second. A body asleep is woken by anything that strikes it. A free body is taken away once asleep and silent, silent by how its modes ring or by how loud it has lately been heard, its loudest falling with a time of some 40 ms, under some 150 dB below full scale: pressed still by its own weight, a rubber ball's modes are bent and give out nothing, but measured by how far they are moved it was never silent, and was never taken away, nor sent home where loose, 40 m from the listener, or, for a striker that never arrives, after four seconds.

### 3.6. Turning

A free body turns (Rory). Each has a turning, radians a second about each axis, and a moment of inertia the same about every axis: a solid ball's 2/5 m r^2, a shell's 2/3 m r^2, a tube's m (a^2 / 2 + L^2 / 12), a bar's, rod's, or tine's m L^2 / 12, a plate's of its two sides, a box's of a cube. Its place on the surface where it touches moves by its speed and w x r, r from its centre to the touch, and friction works on what slides there, taking no more than stops it, by the mass the touch has along the surfaces,

    1 / (1/ma + ra^2/Ia + 1/mb + rb^2/Ib)

pushing each body's speed and, by r x the push, its turning. So a ball slid along the floor skids, grips, and rolls at 5/7 of its speed; one landing with backspin leaves at (5 v - 2 r w) / 7, back toward the thrower where the spin is enough; and topspin kicks it on. Rolling is slowed by a share of the push, 0.02 (1 - the lesser restitution), at least 0.002, a soft ball giving way ahead of where it touches, and by its friction times 1 - its object's roundness: a grain, seeds, rice, a shaker's beads, does not roll, and tumbles and slides to a stop, where steel marbles rolled round inside a shaken box for 6 to 8 seconds as marbles in a bowl do, at a roundness of 0.5 rested within 1.5 s and at 0 within 1 (Rory: beads in a shaker roll a little, never on and on); turning about the normal, as a top's on the floor, is rubbed down by its friction at a tenth of its reach. In the air, its drag, 1/2 rho Cd A v^2 against its way, a sphere's Cd of 0.47 on the circle it shows, slows it, so that a ping-pong ball falls no faster than some 8.6 m/s and a steel ball all but as in a vacuum, and nothing light lands as hard as it was thrown (tested in dsp/src/world/tests/falling.rs: dropped 29 m, a ping-pong ball is under 10 m/s at two seconds, a steel ball over 19); what is inside something is not dragged, its air going with it. And Magnus's force, rho pi r^3 / 2 (w x v), curves it: a ping-pong ball of 2 g spun at 50 turns a second and thrown at 10 m/s curves round 5.7 m; a steel ball hardly. A body that turns is not still until its surface stops, and asleep it stops turning. Its turning sets no sound of its own. Before it turned, friction took away all a ball's sliding at every bounce, and balls settled within seconds; now a ball keeps 5/7 of it through a gripping bounce, as real ones do, and bounces about longer: testing/patches/objects/objects merry bounces.calmsynth has up to 10 steel balls moving at once where it had 8, and takes some 26 percent of a core where it took 13.5.

Not built: where a body faces, but for a bowl (section 3.7). Other bodies meet as spheres and as boxes square to the room, so a bar spins but does not tumble, and a superball's spring along its surface, which bounces it back further, is left out. Tested in dsp/src/world/tests/turning.rs: rolling at 5/7, the backspin bounce at -0.71 m/s, and a curve; and in testing/tests/objects.rs, sidespin meeting the east or west wall of a room 4 m wide, as the air slows the ball and tightens its curve.

### 3.7. Bowls

A bowl is half a shell, open at its rim: a bowl, a bell, a lid, a coconut's half (Rory: a bowl dropped right way up clunks and settles; upside down it spins its way down as a lid does, sounding lower as it comes to rest). Its modes are a shell's; it knows which way its mouth faces, an axis turned as it turns, set by its object's mouth elevation and direction, 90 degrees up to begin with; and one struck with leads with its mouth, as a coconut's half held by its back does.

Its place is its centre of mass, half its radius behind its rim toward its dome, so gravity needs nothing of its own. It meets things by where it reaches furthest toward them (`Body::arm`): its dome, a sphere about its rim's centre, where that faces them, and the nearest point of its rim where its mouth does. Within 3 degrees of level its rim meets along much of its length, and the push is drawn toward the rim's middle, so a bowl landing flat lands flat. The push is where it touches, off its centre, so it turns the bowl: a bowl on its dome rocks, its centre of mass below the dome's, and one on its rim tips flat. A rim is as sharp to Hertz's law as it is thick, a dome as round as itself, so a rim clicks and a dome thuds; and met on its dome near the pole a bowl hardly rings, a mode of n waves round the rim going as sin(theta)^n from it. A bowl turns more easily about a diameter, 5/12 m a^2 through its centre of mass, than about its axis, 2/3 m a^2, and keeps its angular momentum as its axis turns, so a bowl spun on its rim precesses and rolls round as Euler's disk does. With one moment of inertia for every way it leaned further over and turned mouth up. It settles only lying level, mouth up or down: one put to sleep leaning on its rim would lie leaning for good. Two bowls mouth to mouth meet rim on rim, the other's rim a plane met where this one reaches furthest toward it, so pressed together off true they rock shut; met centre to centre, a half coming down along its own axis was pushed through its middle and stayed tilted on one side of its rim for good.

Met near its pole its modes hardly move, so the contact meets little more than its rigid mass: taking every mode for moving there, a rocking bowl's contact rang far faster than it does and was worked 64 times a sample for as long as it rocked, and a few notes of testing/patches/objects/objects dropped bowl.calmsynth were more than a core (Rory). Tested in dsp/src/world/tests/bowls.rs: dropped mouth up, tipped 5 degrees, and mouth down, it lies 4 cm up either way; rocking, it is worked once a sample; rocking on its dome it settles in some 4 seconds; spun mouth down it rolls on its rim for seconds and ends flat, the slit under its rim closing from open to under 5 mm. testing/patches/objects/objects dropped bowl.calmsynth and objects coconuts.calmsynth play them.

### 3.8. Inside, and moved

Rory: an egg shaker, beads bouncing about inside a hollow ball. An object inside an object is its count of free bodies within another object's body, scattered through it and falling: within its placed body from the start, or within each body of it launched, thrown or struck with, made with it, moving as it does, and taken away with it, a rattle thrown about the room (Rory). As many as there are fill no more than half what is within, n r^3 <= R^3 / 2, as spheres poured in fill at most 0.64 of it: bigger, they are made smaller until they do, and made again as they say when there is room again (Rory: beads that could not fit, and could not break, overloaded the processor). An object made smaller than it says, to fit, to half the room's least measure, or to the kit's heaviest, is reported, "held", and the controller says it: "objects: object 2 held to 0.62 centimetres across, so that they fit inside object 1". Inside a free body, a bead's hits push it too. Shattered whole, a body is gone, nothing meeting it, until repaired, a thrown one taken away, and by its object's when shattered setting lets go of what was inside it, to fall and roll free, or holds on, a shell no one can hear with its beads still rattling in it as it is moved (Rory: a shaker shattered still holding its beads was so much fun). Beads follow their object as it is changed, where they lie, its material, decay, and level; but what changes their size, shape, thickness, modes, or a tuned one's pitch, or the room within what they are in, makes them all anew, scattered where each is clear of the others in one of 16 tries: grown where they lay, they would lie in one another and in the wall, and be thrown apart at once (Rory). Their modes' pitches move them without. Jolted hard, beads run round inside their egg as a roulette ball does, pressed to the wall, and roll to rest in the bottom. Each meets the inner wall of what it is in, the way out from the middle through it, and what is left of the room within, the shell's radius less its thickness and its own: and it meets nothing else but the others inside with it, neither the room nor anything outside. One shaken through the wall in a sample, deeper than a tenth of its radius, further than any contact presses, is put back and its way out stopped. Put back at its first touch and its way out turned back in, every bead bounced off the wall as hard as it came and never rolled, and steel marbles in a still box ran round it for good, a hiss that never ended (Rory: it might be gravity). Its contact with the wall pushes it out of any overlap it began with over some 5 ms: kept, as any other contact keeps its own, a marble sunk half a millimetre into the wall as its box was shaken was pushed by nothing there, and so rubbed by nothing, and ran round inside the wall at 0.6 m/s long after the rest had settled, until it struck them and they all clicked (Rory). Each is made clear of the wall, and of the others where one of 16 tries is, or else where it is clearest. A body inside stays when it falls asleep, as what is free is otherwise taken away, and wakes when what it is in moves. And what holds anything still moving is not taken away, asleep and silent though it is: an egg dropped, asleep on the floor and its shell, damped by a hand, quiet within milliseconds, was taken away with its beads still running round inside it (Rory: I dropped it and heard no beads).

A placed or keyed object moved by its inputs moves there over the retuning at the speed that takes, so that what it meets feels it move, no faster than a hand, 4 m/s, and within a micrometre is there: a modulation that steps, as a new note's envelope beginning from nothing, threw the egg 3 cm in a third of a millisecond and its beads at each other at 8 m/s, and rounding's last micrometre woke the beads every retuning. Moved half a metre or more at once, it is put there. testing/patches/objects/objects egg shaker.calmsynth shakes a plastic egg 5 cm across, held in a hand that damps it to 0.04 s, with five 4 mm plastic beads, by an envelope on its x: 3 cm east as a key goes down, back as it comes up. Tested in dsp/src/world/tests/inside.rs: five beads settle, stay in through six strokes, rattle, the egg no faster than a hand, and settle again within a few seconds, one rolling to and fro in the bottom of the egg as a marble in a bowl.

### 3.9. Loose

dsp/src/world/loose.rs. A loose object is one free body of it at its place, its damage its object's as a placed one's is, kept until repaired (Rory: struck objects that bounce or roll away rather than staying where they are). Made, it hangs there asleep, as on a shelf no one can see, and a bump wakes it; nothing inside it does, as its beads' settling would let it fall. Struck, it flies, bounces, and rolls as anything thrown does, and goes home, asleep, its beads moved with it, as its returns setting says:

* **Once at rest:** once it has come to rest and gone quiet.
* **At the next note:** as any launcher's next note is played, so each note finds it where it was put and sounds as the last.
* **Stays:** where it ends up.

Whichever, one that leaves the room goes home at once, and one shattered whole is gone until repaired, waiting at home. Asleep at home, it follows its object's place as its inputs move it. A loose body is free, and held as a free one is to half the room's least measure and to the heaviest; its pitch, tuned, is A 440 as a placed one's is, and it does not follow a note's pitch. Tested in dsp/src/world/tests/hands.rs: a rubber ball hangs where it is put, struck by a 300 g block flies off more than 30 cm, and is home asleep ten seconds on where it returns once at rest, or lies on the floor until the next note brings it home, or stays there. testing/patches/objects/objects knocked can.calmsynth knocks a thin aluminium can off its shelf with every note, home again at the next.

### 3.10. Heard, silent, invisible

Each object's presence (Rory: an invisible object was only to be had by shattering a shaker that held on, and would be useful in general):

* **Heard:** as anything is.
* **Silent:** it rings, pushes, and is pushed as it would, and gives out nothing, its bowl's air with it; its hits and breaks are told at its outputs as ever. A wall, a shelf, a ramp; a striker object no one hears.
* **Invisible:** silent, and meets only what is inside it: a cupped hand holding beads near the microphones, a box keeping a rattle from rolling away, moved by a hand as anything is. Nothing else meets it, and a throw short of what it hits passes it over.

A launcher's striker sound, heard or silent, does the same for a ball or a stick of its own: only what it strikes is heard. Tested in dsp/src/world/tests/hands.rs: a rubber ball dropped on an oak box holding three marbles lands on it heard, or silent with its hit told and nothing given out, or falls through an invisible one to the floor; the marbles stay in each.

### 3.11. Grains

dsp/src/world/grains.rs. An object inside another has, beside its count of bodies worked one by one, 0 to 16, its grains, up to 5000, worked together as a cloud, in the manner of Cook's PhISEM (1997) but driven by the world's own motion (Rory: the real "shhh" of a shaker, which a handful of beads never make). Their size, material, and roundness are the object's; too many to fill no more than 0.6 of what holds them, they are made smaller.

* **The cloud** moves as one, under gravity, free within a little of its container, (room - grain) (1 - 0.8 fill^(1/3)), the less the fuller. Meeting the wall, it is stopped as a lump, as a bag of sand thrown at a wall is, and all it had across the wall stirs the grains: their agitation, a mean square speed. Along the wall, friction takes from its sliding no more than its share of the push, as Coulomb has it, the less as the grains roll. So falling freely the grains are silent, landing they chick, and shaken they are thrown from wall to wall. Its push turns back what holds it where that is free.
* **Every grain of a lump arrives at the wall,** one after another as the cloud piles against it, over as long as its way across takes, each a grain's sharp blow on the container's modes at a place drawn at random, as long as Hertz's law has it: the "ch".
* **The agitation dies** by the grains' collisions, each grain meeting another at its speed over its free path or, slower than gravity lets it fly so far, landing again within s^2 / 2g, whichever is sooner, keeping e^2 of what it meets with, sooner as the grains are less round. Collisions come by chance at that rate; a share of them, the grains at the wall, strike it; every one is a grain's click, a small sphere stopped, heard by its jerk as a body's knock is, by the grains' own level and knock and presence. However many in a sample, they are given as one of as many times the power, so ten thousand grains cost what ten do.
* **What holds them** is damped by them, by their mass over its own, as a can of rice is dull.

Four things that went wrong on the way, each now held: dragged to the wall's speed along it at once, the grains went with a shaker however hard it was shaken and rode up its curve, meeting its far wall at a tenth of a metre a second; turned back from the wall with their own restitution, the cloud sloshed out of time with the hand, and two strokes in three were silent; a lump's meeting with the wall given as one blow as long as the cloud's way across rang nothing above some 30 Hz; and a grain's blow given beside a blow of no length rang nothing at all, as did a holding hand's knocks, all of a shaker heard being its grains' clicks. And by their free path alone they cooled as a gas does, as 1 / t^2, and hissed on for a second after the hand stopped. Tested in dsp/src/world/tests/grains.rs: still and settled, silent; shaken, heard, and quiet within half a second of the hand's last stroke; falling a metre, never stirred, and landing heard; their shell most of what is heard, their clicks beside; steel shot ringing a shaker harder than seeds. testing/patches/objects/objects rice shaker.calmsynth plays 300 grains of plastic for rice stroke by stroke; objects shot shaker on and on.calmsynth 200 of steel shot in sixteenths.

### 3.12. Rolling and sliding

What rolls or slides is heard by the roughness of what it goes over (`World::rough` in contacts.rs), as van den Doel and others' rolling model has it. Each material has a surface roughness, as it is usually finished (calmsynth_dsp::material): an rms height and how far along it its bumps go on, polished steel and brass 0.8 micrometres over 50, glass 0.02 over 20, planed oak 10 over half a millimetre, concrete 80 over a millimetre. A contact whose bodies go along one another faster than a millimetre a second goes over the two together, the rms of their heights and the mean of their lengths:

* **The profile** is a random one in the distance gone, so that faster is brighter, smoothed over the contact's own patch, sqrt(R* overlap), as a ball feels nothing smaller than where it touches, and smoothed twice, so that it has a slope.
* **The bodies ride it** through the contact's own spring, Hertz's at the depth their push presses them to, unsoftened, damped a little, as van den Doel's contact filter has it: slower than the spring rings, a few hundred hertz for a ball of steel, they follow the bumps, and faster, the bumps only press them. What the spring pushes beyond their resting push rings both bodies' modes and moves neither; and it never pulls, so where the profile falls away faster than they can follow, it lets go, as a ball rolled fast over bumps leaves the floor.
* **Sliding** is rougher by the share of its speed that slips, three times at a full slide, as scraping is noisier than rolling.

Pushed by the bodies' reduced mass times the profile's change of speed, with no spring between, a steel ball rolled on glass was asked to follow at a hundred and sixty times gravity. The room's surfaces have 16 modes, all low, and carry no rumble of a kilohertz, so what rolls on an object of higher modes, a plate or a bowl, is heard better than on the floor. Tested in dsp/src/world/tests/rolling.rs: a 4 cm steel ball set rolling on oak at half a metre a second is heard a hundred times over lying still, and at 2 m/s more than twice over that.

## 4. Playing

### 4.1. Every note is a launch

The kit has four launchers, each by its settings: off, strike, or throw; its lowest and highest keys; the object it strikes or throws; its striker, a ball, a stick (a rod a thirtieth as thick as it is long, struck by its tip, which rings at its own pitch), or an object; the striker's material; and its hand. Its inputs: the slowest and fastest speeds, in metres a second; the distance, the strike point, the striker's size in centimetres and mass in grams (0 for what its size and material make it); where a throw starts; its direction, elevation, and spread in degrees; and its topspin and sidespin in turns a second, given to what it throws or to its striker (section 3.6), which a spinning striker passes on by friction.

A note between its keys launches. A strike is a launch at a target from close by: a placed object where it stands, a key's at its key's place, and a launched-only object made at the launcher's place, at rest, and struck away, as a hammer hits a ball, flying from the side the striker comes from (testing/patches/objects/objects hammered balls.calmsynth). A striker meets no key of its target's object but its target's own: bars spaced closer than they are wide, 3 times their thickness, overlap, and a key's stick rang its neighbours (Rory). A thrown thing meets whichever it lands on. from a distance of 0 the striker begins already touching, moving at its speed, so the key and the sound are at the same sample; from further, it flies there, held by the hand against gravity, and arrives distance / speed later (Rory's point). The speed goes between the slowest and the fastest by the velocity, evenly in ratio where both are above 0, as a hand's speeds are heard: from 1 to 60 m/s, half velocity is 7.7. A throw begins at the launcher's place, or, where its throw starts setting is short of what it hits, the distance short of the first closed surface or placed or keyed object it would meet going straight that way, so that at a distance of 0 it meets it at once, already moving (Rory: a ball bounced off the floor the moment its key goes down; testing/patches/objects/objects bouncing balls at once.calmsynth). The kit's variation, 0 to 1, a quarter to begin with, is how much each note differs from the last of its key, as a hand's do: by up to a tenth of its speed and a tenth of the way along where it strikes at 1, by the note's own random values, beside all the room draws by chance; at 0, the world's chances are drawn afresh from the key at every note, so every note of a key sounds as the last of it, and a pattern the same every time round (tested in testing/tests/objects.rs: an oak bar struck twice at no variation is alike to a ten-thousandth, and at full differs). A launch reads its inputs at the sample it is launched, so the mod wheel or a key-tracked modulation aims it as it stands then. A launcher aimed at an object that is off launches nothing, and is not aimed elsewhere for the player: the kit tells of it ("launcher 1 throws object 2, which is off"), as it tells of an object held smaller than it says (Andrew Gillespie; Rory).

### 4.2. Held and thrown

A thrown object is free from the start. A striker is held on its way, and after it meets what it strikes its hand:

* **Lifts:** takes it away once it has struck, as soon as it pushes no more against what is fixed, or against what is free once they come apart too, as a block drives a ball through the chatter of its blow. It moves no more and meets nothing, and rings on. Waiting for them to part, a ringing tine swinging back into the thumb kept it there, buzzing; a hard stick on a ringing bar so lifted chatters no more within its blow.
* **Presses:** leans on it at five times gravity until the key is let go, a dead stroke, and lets go over 20 ms: let go at once, what it pressed on sprang back from its bending and knocked (Rory: lifting makes almost no sound).
* **Lets fall:** lets it go, to bounce on what it struck and roll off.
* **Holds:** takes hold of what it strikes, and makes no striker (section 4.4).
* **Rolls:** strikes again and again while the key is held (section 4.5).
* **Rubs:** presses a stick on it and draws it along while the key is held, setting it singing (section 4.6).
* **Damps:** rests on it while the key is held, making no sound and making no striker, and its modes die twenty times as fast, as a hand on a cymbal or a palm on a bar does; lifted, it rings on as it would. Tested in dsp/src/world/tests/hands.rs: an aluminium bar struck and then rested on is a hundred times quieter half a second on than one left ringing.

### 4.3. One module for all voices

Every object is the world's, none a voice's (Rory): the kit is one module for all voices, which reads the patch's sounding voices and their notes where each span begins, which is where notes begin. A note is known by its two random draws, which no two notes share; one the kit has not seen, after the engine has said a note began, is a new note. What a note launched follows that note's pitch while its voice plays it, a glide or a bend heard in it, and holds where it was after; a pressing hand lifts when the key is let go. A key's object struck again while it rings is struck where it is, still moving.

The design had the kit as two halves, a voice half handing each voice's modulations to the whole half. A module's whole half hears its voice half only summed over the voices, and a slot for each voice of each modulated input would be thousands of channels, so the voices are read as notes instead. A per-voice modulator into the kit is heard as the newest voice's value (docs/principles.md, principle 6): an envelope on a mode's level shapes every object alike, as the newest note's envelope stands. What follows each note on its own is the note's: its pitch, velocity, key, and gate.

What follows, follows at three rates: a body's place and speed every sample; a mode's level every retuning, each 16 samples, as a multiplier on what is heard; a mode's pitch every retuning, so that a glide or a vibrato is whole and FM is stepped (Rory).

### 4.4. Hands that hold

dsp/src/world/grip.rs. A launcher that strikes with a hand that holds takes hold of its target as a key goes down, with no striker, and moves it along the launcher's direction and elevation (Rory: an egg shaker shaken, as a hand does, not struck; shaking needs a hand that pulls as well as pushes, as a blow only pushes). Its motion, a setting:

* **There and back:** a stroke out as the key goes down, eased as a wrist moves, half a cosine, lasting the stroke over the speed the velocity gives between the slowest and the fastest; and back as the key comes up, from wherever it is. Pressed again on its way back, it goes out again from there. So a shaker is played stroke by stroke, as the egg shaker's envelope on its x once played it.
* **On and on:** back and forth for as long as the key is held, a cosine of so many strokes a second, each way one, the hand rate, an input in hertz, so that with tempo sync on 8 at 120 beats a minute are sixteenths; the stroke is the velocity's share of the whole. Let go, it finishes the way it was going and the stroke back, and is home.

Its inputs: stroke, in centimetres; hand rate; and grip play, in millimetres. What it holds:

* **Placed or keyed:** put where the hand is, sample by sample, its speed the hand's, so that what is inside it feels its wall move; its place input is not followed while it is held. Done, it is at its place.
* **Free,** loose or launched only, made at the launcher's place: pulled after the hand by a spring of 30 Hz damped critically every way, sagging a third of a millimetre under its own weight. With play, it is held so only across the stroke, and along it slides freely half the play each way and is stopped at either end, resting there against the palm, or knocking against the fingers where it arrives faster than 5 cm/s: turned back as a blow of the hand's material, the striker material, gives back, its modes rung by the blow as long as Hertz's law has it, heard by its knock, and told as a hit. Its play first a ball about the hand, it sagged into the bottom of it and rolled up its side at each turn, as in a bowl, and knocked a few times in a second. A loose one done is put back to sleep, hanging where it hung; one launched only is let go, to fall.

Tested in dsp/src/world/tests/hands.rs: a placed egg goes out its 3 cm and is exactly home after, its beads in it; on and on at 8 strokes a second turns 7 or 8 times in a second and is home within two strokes of the key let go; a loose egg held firmly never knocks and goes no further than its stroke, and held with a centimetre's play in an oak hand, shaken 6 cm 12 times a second, knocks at every turn and once more as it bounces, some 24 times. testing/patches/objects/objects egg shaker.calmsynth holds its egg there and back; objects egg shaker held loosely.calmsynth, its egg loose, in an oak hand with a centimetre's play, a shaker and castanets at once; objects egg shaker on and on.calmsynth shakes it 10 cm in sixteenths: a hand's cosine of 3 cm at 8 strokes a second turns at about 1 g, and hardly lifts the beads from the wall.

### 4.5. Hands that roll

dsp/src/world/rolls.rs. A launcher that strikes with a hand that rolls strikes again and again while its key is held, at its hand rate, an input in hertz shared with a holding hand's on and on, so that tempo sync follows the host: a marimba's tremolo, a snare's roll, castanets. Each stroke is a strike whose hand lifts. As two sticks do, its strokes fall by turns 0.04 either side of the strike point, and as hands do, a little apart in time, 4 percent of a stroke, and in force, 8 percent of the speed, so a roll is not a machine's. Its key let go, it strikes no more. Tested in dsp/src/world/tests/hands.rs: an oak bar rolled at 12 strokes a second is struck 11 to 13 times in the second its key is held, none after, never twice alike apart. testing/patches/objects/objects marimba tremolo.calmsynth rolls the marimba at 14.

### 4.6. Hands that rub

dsp/src/world/rub.rs. A launcher that strikes with a hand that rubs presses a stick of the striker material on its target with its pressure, in newtons, and draws it along at the speed the velocity gives, for as long as the key is held: round the rim of a bowl or a shell, its point of contact going round, or in place on anything else, as a bow (Rory: another hand mode, for singing bowls). Its friction is Karnopp's, as a bowed string's is worked: each sample the stick sticks, the surface where it presses going with it, while the push that takes is within static friction, 1.4 times the two materials' coefficient times the pressing force; past that it slips, its friction falling with the slip's speed to 0.4 of static over some 0.25 m/s, as wood on metal loses its grip (Stribeck). The surface there is its modes', each by its shape along the way the stick goes: round a rim, a ring mode of n waves moves along it a 1/n share of how far it moves out, a quarter of a wave round, sin(n theta) / n; elsewhere, its shape where it is struck.

Friction falling with the slip feeds the ring as negative damping, and at first a ring grows slowly, then the rim comes to move as fast as the stick, and sticking and slipping take it each cycle: a bowl comes up over a second or two and sings on. Drawn slowly and pressed firmly, it comes up; drawn fast, its friction hardly falls where the stick goes, and too lightly, what little it feeds is less than the bowl loses, and it never comes up, as a real bowl rubbed so does not. Falling over 5 cm/s, the friction where a stick goes at 0.3 m/s fed a brass bowl's ring at 0.15 a second where brass loses it at 0.4, and a bowl rubbed only died away. The kit's ring modes are one of each n, not the pair of a true ring, so the stick going round passes their nodes and the song swells and fades as it goes, as a bowl's does by another way. Not built: the stick's pressing damping what it presses on; the pull of the friction on a free body's motion.

Tested in dsp/src/world/tests/hands.rs: a brass bowl 16 cm across rubbed by an oak stick at 10 N and 0.1 m/s sings, more in its third second than its first, and let go, rings on at its lowest mode's pitch. testing/patches/objects/objects singing bowl.calmsynth rubs a brass bowl below C 5 and strikes it with a felt mallet above.

## 5. The room's surfaces

Six: the floor, the ceiling, and the north, east, south, and west walls, each a material or open, a studio's to begin with, an oak floor under walls and a ceiling of acoustic panels (Rory: a material for a studio, the kit's own); and the room's width, depth, and height, in metres, from 1 to 30. A surface is a reflector of sound (section 6.3) and a body that can be struck: a plate of its material's thickness the size of its face, 16 modes, its mass the face's, ringing ten times shorter than its material alone would, as the building that holds it takes its sound; a plasterboard wall's lowest modes are near 15 Hz and would boom for seconds after every ball. A brick wall's modes hardly move; a wooden floor's thud. An open surface is no surface: what falls through an open floor falls forever.

Each surface can be tuned as an object is (Rory: the walls as tunable objects). Its tuned setting puts its lowest mode at A 440, or leaves it its plate's; its pitch input moves it, in semitones, so a macro plays the floor; its decay input, in seconds, sets how long its lowest mode rings, the rest falling as its material's do, in place of the building's damping, so a wall can ring freely; and its level, in dB, how loud it rings, not how it meets what hits it (`World::set_tuning`, `Tuning`). Tested: a tuned floor is at 440 Hz, and given 3 s holds 47 dB more of a felt ball's landing 0.6 s on. Each surface gives out a hit, 1 for a millisecond whenever something hits it, and the speed of its last hit, held (section 9.3).

## 6. The listener

### 6.1. Three dimensions, edited in two

The room is worked in three dimensions and edited in a plan (section 9). Gravity is vertical; the floor's reflection is the strongest early one in most rooms, and with an object and the listener both 1.2 m up and 3 m apart it makes a comb whose first notch is at 204 Hz; and height moves that comb, so a bouncing ball sweeps its own notches up and down.

### 6.2. A pair of microphones

calmsynth_dsp::air. The listener is two microphones at a place, facing a way, in degrees from north toward east:

* **Spaced:** two omnis, the microphone spacing apart (0.5 m to begin with).
* **Coincident:** two cardioids at one point, 45 degrees either side of the facing.
* **ORTF:** two cardioids 17 cm apart, 55 degrees either side.

Binaural is not built (section 11).

### 6.3. Paths

Each body's pressure, at a metre, goes into a delay line of its own, 100 m long, and is read for each path to each microphone: straight, and off each closed surface by Allen and Berkley's image sources of the first order. A path is a delay of distance / 343 seconds and a gain of 1 / distance, times the microphone's pattern toward where it arrives from and, off a surface, sqrt(1 - absorption) below about 800 Hz and above, by a one-pole between. The delays are found every 16 samples and slide there sample by sample, so a body moving is heard to move, Doppler and all; the gains glide to theirs with a time of 10 ms, so that a path that comes or goes, as the reflections do when a body leaves through an open wall, is never a step. A body taken away while it rings, as one 40 m off is, fades out by its paths before they are let go, and a new body's line is cleared, so that it never sounds what the last body in its place gave. The reflections input scales the reflections.

Two inputs bend the air from what it is, for playing the kit as an instrument (Rory: notes as loud as one another, wherever they land):

* **Distance falloff,** 100 percent as in air. All a body gives, its paths and what it sends the tail alike, is scaled by its distance from the listener to the power 1 - falloff, at most 100 times, so at 0 every body is as loud as at a metre, near or far, and is still heard near or far by its delay and its reflections and reverb beside it.
* **Doppler,** 1 as in air. Each tap's delay is followed slowly, by a one-pole of 0.3 s at the retunings, and the delay heard is delay + (amount - 1) * (delay - followed): a high pass on the path's length. A change of motion, a fly-by or a bounce, swoops the amount as far, and a body coming steadily closer settles back to its own pitch over about 0.3 s, so that the room keeps its size and its lines their 100 m. At 0, a body is heard where it was a moment ago, without a bend. A body's paths are found again until its followed delays have caught up, after it stops.

Doppler itself is nothing added: a path's delay is its length, and a length changing reads its line faster or slower, by 1 - r' / c (Rory heard a ball thrown into the stratosphere swoop past the microphones at every bounce).

The tail is eight delays in a Householder feedback (Jot's), fed by every body through four allpasses in a row, Schroeder's diffusers of 1.3, 2.9, 4.7, and 7.1 ms feeding back 0.65, so that a click goes in as a short dense burst: fed straight in, each came back as eight clicks before the tail thickened, harsh on every hard blow (Rory), and bouncing balls had 211 samples sharp enough to click in four notes where they now have 138, the rest the reflections' and the knock's, each falling as Sabine's formula has the room fall, 0.161 * volume / (sum of area * absorption), an open face absorbing all, below a kilohertz and above; and as loud beside the direct sound as the diffuse field is, 16 pi (1 - mean absorption) / (area * mean absorption) of it in energy at a metre. The reverb input scales it.

### 6.4. What a body gives out

Or, by its object's sound setting, what is put into the object's audio input, an input of each object's own (Rory): carried, the input given out in place of its modes from wherever it is, 20 Pa at a metre for full scale, so that a thrown object carries a sound past the listener, Doppler and all; by its hits, the input as loud as its modes would ring, opening in a millisecond and closing in fifty, so that each blow opens it and it dies as they do; or through its modes, the input a force on its modes where it is struck, of 100 times its mass for full scale, its modes heard. A body made from an object hears that object's input, every one of a keyed object's keys alike; a piece, a striker, or a surface hears none. Of its modes:

At a metre:

    p = rho_air / (4 pi) * A / 4 * d/dt LP(sum of level_k * q_k')  +  rho_air * 3 V / (8 pi c) * d/dt LP(acceleration toward the listener)

The first is the modes, by the change in their speed: not -w^2 q, which leaves out the jump in speed a blow gives, so that what is heard would not come back to nothing and every blow would leave a thump of offset. The second is the knock, the body's sudden stop as a whole, a dipole heard by its jerk (Morse and Ingard's small sphere), times the object's knock input: a 6 cm steel ball landing at 5 m/s on oak stops in about 30 microseconds and ticks some 16 dB above its ringing, which is what it does, and which testing/patches/objects/objects bouncing balls.calmsynth takes down 15 dB. Each goes through a one-pole at the frequency where ka = 1 first, a the size it gives out across (a ball's, shell's, plate's, or box's half size, a bar's or tine's half width, a rod's radius): small beside its sound a body is heard by its acceleration, and large, by its speed, as a piston. Then 1 Pa is -26 dBFS, so 94 dB SPL at the microphones is -26 dB.

The levels are physical, and so far apart: a rubber mallet on a marimba bar at 1.5 m is near -30 dBFS, an aluminium lid on concrete near +10. Each patch sets the kit's level for its objects.

### 6.5. Even loudness

An even object is as loud whatever its size, material, and pitch (Rory: notes as loud as one another). Its sound, modes and knock, is multiplied by what makes a reference blow peak at 5 Pa at a metre, -12 dBFS before its level and the kit's: at 3 m/s, by its own mass where it is free, as a thrown thing lands, and by the kit's own striker, a 3 cm rubber ball of 15.5 g, where it is struck. The peak is worked out, not heard, at each retuning: an impulse J where it is struck starts each mode at phi * J / (modal mass * w), heard at first by its speed's change through the one-pole of ka = 1, and the modes starting together peak as their sum,

    peak = J * sum over modes of radiate * w * phi * push * w / sqrt(1 + (w / corner)^2) * 1 / sqrt(1 + (w tau / pi)^4)
    J = (1 + restitution) * mass * 3 m/s,  tau = 2.87 (mass^2 / (radius E*^2 3 m/s))^(1/5)

the last factor a half sine's spectrum falling past its length, Hertz's time of the blow: a free body's against its own material, tuned, as much longer as its periods are, so that it sets only how loud; and the striker's against a struck object's, as long at every key, so that a high key's modes ring less. A free body's knock adds its own, its speed's step through the same one-pole. Tested (`an_even_object_peaks_alike_at_every_key_and_one_as_it_is_does_not`): a tuned oak bar struck from C 2 to C 6 is within 3.3 dB, as it is 14 apart; a tuned rubber ball thrown from C 4 to C 7 within 0.7, 17 apart. What it lands on or is struck by is not made even: a heavy ball still rings the floor, and the floor is the room's.

### 6.5b. Postprocessing

calmsynth_dsp::limiter. What the microphones hear, after the kit's level, may be done to as a recording engineer does to a hard hit (Rory: extreme settings auditorily extreme without actually being loud): none; its peaks limited at -1 dB of full scale; or that and its highs softened from 16 kHz, a two-pole Butterworth, as a microphone's capsule rolls off. Loudness is heard over some 100 ms and a click shorter than a millisecond adds next to nothing to it, so a peak taken down is hardly heard to go. The limiter looks a millisecond ahead, which is the kit's latency, both channels by one gain:

    r[n]    = min(1, ceiling / peak[n])
    held[n] = least of r[n - L] .. r[n]
    g[n]    = mean of held[n - L + 1] .. held[n], coming back with a time of 50 ms
    out[n]  = x[n - L] g[n]

Every held value the mean takes covers the sample going out, so the gain is down to what it needs as it goes, a ramp over the lookahead with no step, and nothing is over. It holds to full scale, not to the sound's own level: a hit's level is in the ring after it, tens of milliseconds, too far to look ahead and still be played; taken from the sound before, every hit out of silence was held down. So the level sets how far under the ceiling ordinary hits sit. A new kit limits and softens; a patch saved before there was a choice does neither, and plays as it did. A steel ball cracking a glass jar at 40 m/s, 25 dB over full scale as the room gives it, is held to -1 dB.

### 6.6. The air in a bowl

A bowl's mouth closed in by what it faces, a surface, a slab's face, or another bowl's mouth, is a Helmholtz resonator whose neck is the slit between its rim and that (`Body::cavity_sound`). Averaged round the rim, the slit is as wide as the rim's centre is from what it faces, so its area is 2 pi a times that, no more than the mouth's, and

    w = c sqrt(A / (V L)),  V = 2/3 pi a^3, twice that mouth to mouth,  L = rim + 1.7 sqrt(A / pi)
    1 / Q = 1 / (2 pi sqrt(V (L / A)^3)) + 2 delta / gap,  delta = sqrt(2 nu / w)

what goes out through the opening and what rubs in the slit's boundary layers. An aluminium bowl 16 cm across sounds near 640 Hz open, 450 a centimetre off a floor, 300 at 2 mm, and sealed is dead: spinning down on its rim, it sounds lower as it lowers itself flat (Rory). A mouth faces something wholly within 30 degrees, and not at all past 45, fading between; another bowl's mouth closes it wholly within half its radius of true, fading out by a whole one, and however far its rim is pressed into this one's, until it is half a radius past, as one bowl sits within another. Fading from a twentieth of a radius past, a coconut's half pressed by a hand of 0.9 kg or more pressed its oak rim 3 mm into the other's, and the air between flew open and slammed shut, the clop 20 dB louder than a lighter hand's (Andrew Gillespie: the hand's mass a switch). A bowl's rim gap, in millimetres, is how far its rim stays open however it is pressed, as a rough rim never mates: its air leaks out through slit and roughness both, so a pressed bowl closes, and its air sounds no lower than so open. Two coconut halves 11 cm across, their air together, sound near 300 Hz sealed and 590 Hz at a rim gap of 20 mm, and can go no higher than 640 Hz, open as they are.

It is driven by what the bowl sweeps, pi a^2 times the gap, and gives out as a monopole by how the air within is squeezed, the swept less what has gone out through the slit:

    squeezed = swept - out,  p = rho / (4 pi) * d^2(squeezed) / dt^2

The air the bowl sweeps out coming down and the air drawn through the slit all but cancel outside where they are slow, so two halves drawn apart are all but silent (Rory: lifting makes almost no sound, a whoosh at most), and only what the slit cannot keep up with is heard: a mouth slapped down whumps and rings, the coconut's clop. Heard by the flow through the slit alone, as it first was, halves pulled apart at 3 m/s knocked louder than they met. The air follows the gap through two one-poles at 500 Hz, as fast as so much air in so small a bowl answers: the rims' places tremble at their contact's kilohertz, which their modes and knock give out already, and heard by the second change every tremble was a click, its sharpest 500 times the air's whole, as shells a few millimetres thin (Rory: lots of tiny little clicks). Heard so, the gap must move smoothly to the last too: it is held to four radii, each distance faded and not clipped, eased under the radius as a tanh, the other bowl's air shared as the square of how near, and a lifting hand comes up to its speed over 30 ms, every corner in it a knock. What is squeezed in pushes back, rho c^2 times the share of its volume pressed in, over the mouth: an air cushion, as the air hisses out under the rim. A lifted striker's rim draws away at its launcher's lifting speed as the air knows it, though it moves no more. A bowl's air begins at rest as the gap stands whenever it begins again, made, struck from touching, or woken from still, its first two samples silent while it finds how fast it is squeezed. Three things that went wrong, each a step in the gap, pushing all the air between in a sample, as much as 1900 Pa at a metre: a mouth coming to face the floor as a bowl tipped, another bowl's mouth found or lost, and a lifted half taken away from the half it lay on two seconds later. The facing fades, and the gap moves no faster than 10 m/s whatever the geometry says; but a bowl made this sample, or what its mouth closes on, as a striker begins already touching, begins with its air at rest as the gap stands: slid shut, the coconuts' every clap but the first pushed out air no blow had (tested: three claps alike within 5 percent).

## 7. Outside

* **Through a closed surface:** by the mass law, the loss rising 6 dB an octave from 224 / (density * thickness) hertz, a one-pole. A heavy wall lets the bass through: the party next door. A body outside has no reflections, and fills the room's tail by what comes in through the face between, S / (4 pi r^2 + 2 S) of its power, S the face's area and r how far it is from it: half against the face and its share of the sphere far off, through the same one-pole. Fed all it gave from wherever it was, a bar 1 m and 4 m outside a wall of panels were heard alike, by the tail alone (Andrew Gillespie); now 6 dB apart.
* **Through an open surface:** straight, as if nothing were there; diffraction at the opening's edges is not built.
* **What leaves** goes into a void (Rory): nothing out there to land on.

## 8. Hard hits

Each body's strength is a speed of blow, its material's or the object's own, and how it fails is its material's or the object's breaks setting. Past it, by how far past, past = speed / strength - 1:

* **Dents** (metal): each mode out of tune by a random step, 0.3 * past semitones at its spread.
* **Cracks** (wood, plastic, brick, concrete, plaster): the body's losses times 1 + 0.4 * past, and a chance of 0.35 * past that a mode breaks off.
* **Shatters** (glass): 1.5 * past modes break off, and all of them past twice the strength or once half have gone.

A mode broken off is silent from then on, and becomes a piece, or as many as the object's shards, each apart in pitch and way, at most 32 from one blow, each taking a place among the most objects: a small free bar of the same material and 0.7 of the thickness, its lowest mode the lost mode's times 1.3 to 2.2, thrown off the blow at 0.35 of its speed plus a metre a second, up and away. A piece is far stronger for its size than what it broke from, and does not break again; a piece of glass or metal spins down (section 8.6). A placed object's or a key's dents and breaks are kept, by object and key, until the repair gate rises, or its rest is set past 0.5 from below, which mends at once though the rest slides there over 5 ms: the controller's Repair objects, Ctrl+Shift+M on the kit, sets it to 1 and straight back to 0, so a macro on the input works as before. A thrown body's are its own.

### 8.1. Glide

A body bent far is stiffer, and its modes rise while it moves most, as Duffing's oscillator has it: a hard hit starts sharp and falls to pitch as it dies. Each mode's rise is

    raw       = glide * (amplitude / reach)^2 * (1 + 0.2 * a spread of its own)
    semitones = 12 * tanh(raw / 12)

reach being how far the shape must move to stiffen (`Shape::glide_reach`). A plate, a shell, or a box's panels stretch as they bend, which goes as their movement over their thickness; a bar, a tine, or a rod bends without stretching, its ends free to come in, and stiffens only as its curve grows beside its length; a ball goes by its radius. Below 0 it starts flat. Every mode goes the same way, a little apart, and no further than an octave, which it nears smoothly.

Until 21 October 2026 every shape went by its thickness, up to 36 semitones, each mode by a half of its own either way. A kalimba's tine is 1.2 mm thick and 6 cm long, and plucked hard its tip swings many times its thickness, so its glide reached three octaves, each mode its own way: the smashed kalimba's pitch spanned octaves and drove its clipper 10 to 20 dB harder than its plucks (Rory: very distorted and wibbly wobbly). Tested in dsp/src/world/tests/glide.rs: a steel tine with a glide of 1, struck by a rubber ball, is 0.03 semitones sharp at 3 m/s and 4.6 at 30.

### 8.2. Modes caught

Past its strength, each mode has a chance of rattle * min(1, past) of being caught at a random time within 0.3 s, and from then falls in 30 ms, as a rattling part catches it.

### 8.3. Coupling

Modes in pairs, the first and second, the third and fourth, trade what they hold at coupling hertz, one fading as the other swells. It is the pair's energy that is traded, each mode keeping its own phase: their amplitudes, w |z|, are E cos theta and E sin theta, and theta goes from 0 to a quarter turn and back, half a turn in all each 1 / coupling seconds. Until 25 October 2026 the pair's complex states were turned into each other, as a linear coupling does; between modes hundreds of hertz apart, each retuning's trade met the other at a phase spun on by their difference, the trades cancelled, and a plate coupled at 10 Hz rang as one at none (Andrew Gillespie). What a cymbal or a gong trades is through its nonlinearity, which the energy's swing stands for. The cascade into wave turbulence is not built.

### 8.4. Wobble

Every blow sets the body's pitch wobbling by wobble * speed / 3 semitones, at the wobble rate, settling as its lowest mode does: a thunder sheet's, a flexed saw's, and at superhuman speeds a cartoon's. With wobble quickening, it goes at The wobble is a swing, A sin theta, and a blow kicks its speed: it adds wobble * speed / 3 to the phasor A e^(i theta), in step with the swing or out of it, so that from rest it begins at nothing and rises. Added to its depth alone, every blow built it higher whenever it came, and a rolling hand on a thin steel plate with a wobble of 2 swung its modes many semitones and into noise, 21 dB louder than with none (Andrew Gillespie); kicked, a roll swings it no further than a blow or two do.

    rate = wobble rate / (1 + depth / quickening)

as a softening spring does, slower the further it swings: a hard blow sets it swinging slowly, and it quickens to its rate as it settles (Rory: a vibrato that speeds up over time). Tested in dsp/src/world/tests/glide.rs: a wobble at 20 Hz with a quickening of 3, struck at 20 m/s, crosses its pitch more often four seconds on than at first, and with none as often.

### 8.5. Bend

Bend raises every mode by so many semitones, and fades the modes above the first by (1 - min(0.9, |bend| / 24))^k, as a bent sheet traps its sound until it sings nearly as a sine: the flexatone and the musical saw (Shankar and Mahadevan's trapping).

### 8.6. Spinning down

A free body with a spin that comes to rest spins down for so many seconds as Euler's disk does: ticking on its rim where it touches the floor, the place going round, and on the floor under it, each tick weaker as its tilt, (time left / T)^(1/3), its wobble going round with it; then it stops dead. While it spins it is not damped as a body lying flat is. Moffatt (2000) has Euler's disk going round as (time left)^(-1/6), which over seconds hardly moves and rises only in its last microseconds, so that a lid spinning down so is heard to tick at one pace and stop; the kit has it go as the square root, 6 Hz * (T / time left)^(1/2), at most 150, which the ear hears speed up as a spun coin or lid is heard to (Rory: the lid did not seem to spin).

### 8.7. Drive

A thin body bent further than its thickness stretches as well as bends, and the stretching couples its modes: what was struck spills into what was not, upward, sums and differences of all it holds, so a hard blow fills in and its sound goes squarer, as a clipper's does, and clears again as it dies (von Karman's plate; in the extreme, wave turbulence). A cymbal's or a dropped copper bowl's crash is this; acoustics calls it brassiness, from the trombone's loud notes, which fill in alike for another reason (Rory heard it in things dropped and broken; the kit calls it drive). It is a hardening spring where the body is struck:

    x = sum over modes of phi_k q_k,  s = x / reach,  u = s^2
    F = -drive * (modal mass * w0^2 * reach) * s * u / (1 + u / 4)

given back to every mode by its phi_k as a contact's push is (`Body::driven`). At a movement of its reach (section 8.1's) it is drive times as stiff as its lowest mode, and it stiffens no further than about 4.5 times that, nor past what a sample can follow. A spring gives back what it takes: tested in dsp/src/world/tests/glide.rs, a steel tine plucked at its tip by 8 g at 2.4, 15, and 30 m/s, ringing for good, holds no more than it was given, its modes and the spring together, and at 15 m/s holds more in its upper modes than without, a sixth more since a rubber thumb hardens as it is pressed and a plain pluck so hard is bright of itself, where it held three times as much before.

What it took to be so: the glide (section 8.1) followed how far the body swung at each retuning, and a drive's spring takes and gives back within each cycle, so that swing rippled at twice the pitch; a glide following it stiffened the body at twice its pitch, which pumps a swing as a child pumps one, and the tine grew 23 dB in half a second (60 J to 2544). The glide now follows the swing's envelope, rising at once and falling over four of its lowest periods, by all the body holds, its spring's energy too, and keeps a mode's energy as it glides it, its movement smaller as its pitch is higher.

testing/patches/objects/objects kalimba smash.calmsynth plays it at 1, where it had a soft clipper after the kit: its tines ring 5 seconds, as a kalimba's bridge damps them, so the brassiness is around the pluck, and a compressor and a soft clipper at full scale catch only the superhuman blows, 20 dB louder at 30 m/s than at 3.

## 9. Interface

### 9.1. In the tree

One module, its inputs in categories: the room, the listener, each object, each launcher; an object's or a launcher's not shown while it is off, nor what its role or mode does not use. Each object's first eight modes' levels and pitches are a grid, by object or by mode (docs/controller/tree.md, section 4.1). There are 265 inputs; the design's idea of exposing only those wanted, as a flow's controls, was not needed once the unused ones were hidden.

### 9.2. The room editor

Alt+E on the kit, controller/CalmSynth/RoomEditor.cs. A dialog, "Room of <kit>, <width> by <depth> metres, <height> high", of two lists:

* **Plan,** one line, where the cursor is in metres from the south-west corner at the floor, and what is there: "2.5, 2.5, 0.8, object 1". W, A, X, and D move it north, west, south, and east, and R and F up and down (screen-reader guidelines, section 8.3), a tenth of a metre a press or a metre with Shift; Home takes it to the floor. S says it in full, from the corner and from the listener: "3.5 metres east, 2.6 north, 0.8 up; 1.89 metres away, 32 degrees right, 0.4 below". Enter picks up what is within 30 cm of the cursor, which the cursor then carries, setting its x, y, and z as it goes, and Enter puts it down. L moves the listener to the cursor, K the cursor to the listener, and O and Shift+O go to the next and last thing.
* **Things,** each placed or keyed object, the listener, and each throwing launcher, with what it is, how broken where it is (Rory), and where from the listener: "object 1, bar of oak, 3 keys broken, the worst A 4 at 90 percent, 1.5 metres away, ahead"; Enter takes the plan's cursor there.
* **Recent,** what has happened in the room, as the kit tells it (Rory): first how many pieces are about and how many things are moving, and each object that is broken, "object 2 40 percent broken", then the latest sixty hits and breaks, oldest first and numbered, "12: a piece of object 3 hit the floor at 1.5 metres a second", "13: object 3 at C 5 shattered at 15 metres a second, 4 pieces off". A line added is not said; End goes to the latest. The controller keeps each kit's log whether its room is open or not.

The kit tells the controller by its readings (`Module::report`), which it gives though no voice sounds, as a ball bounces long after its key is let go (`Report::always`): "hit" for two bodies meeting at 0.3 m/s or more, "dented", "cracked", or "shattered" for a body failing, each with codes for who (calmsynth_dsp's `World::code`: 1 to 6 an object, 101 to 106 a piece of one, 201 a ball striker, 202 a stick, 301 to 306 the floor, ceiling, and north, east, south, and west walls), the speed, and a key's object's key; every quarter of a second where it has changed, "room", how many pieces are about and how many bodies are moving; and where an object's damage has changed, "damage", the object's number and how broken it is at its worst, and how many of its keys are broken and the worst of them (section 9.3). The controller says them in words (controller/CalmSynth/RoomEditor.cs, `KitLog`) and does not announce them.

A move is a rest set, an edit as any other. Key help (F1) says the keys. Not built: pinging the cursor through the room, anchors other than the floor, aiming a launcher on the plan, and the keys made rebindable.

### 9.3. Outputs

Beside its sound, the kit gives out five signals for each object, for patches that play the kit beside oscillators and envelopes (Rory):

* **Damage,** how broken it is at its worst, 0 whole to 1 all gone, held until repaired. A body's damage is 1 - (1 - the share of its modes gone) (1 - 1 / its deadness) (1 - its mean detuning / 2 semitones), any one alone breaking it as much; a keyed object's is its worst key's, and one launched only, the worst of its bodies about the room (`World::damage_of`). It is worked out again as anything fails, at a repair, and every quarter second.
* **Hit,** 1 for a millisecond whenever it hits or is hit, its pieces aside, for a retrigger; **hit speed,** the speed of its last hit, held.
* **Broke,** 1 for a millisecond as it dents, cracks, or shatters; **shards,** as pieces come off it.

And each surface its hit and hit speed (section 5).

The world marks each sample what happened to each object (`World::events`), and the kit, working 64 samples at a time, writes the outputs that anything hears after each 64. The kit plays for all voices, so every voice hears a pulse: a key's hit retriggers every voice's envelope, not its own voice's alone (section 11).

## 10. The engine

### 10.1. Time and sameness

Everything is worked a sample at a time; the modes are retuned and the air's paths found again every 16 samples, counted from the module's making, where the kit also reads its inputs; a note's launch is at the first sample of its span. So the same samples come whatever the host's blocks (principle 8; testing/tests/objects.rs, `the_kit_is_the_same_in_any_blocks`). Every random draw is from the world's own stream, in a fixed order.

### 10.2. Memory and cost

Nothing allocates on the audio thread (principle 7). The bodies are a pool, "most objects" of them, 12 to 64, 32 to begin with, the surfaces among them; a launch with the pool full takes the quietest free or keyed body, never one made at the same sample or a striker on its way: each is silent and so the quietest, and a strike's striker took its own target's place, and each note of a chord the last's, so that after some 26 keys played every new key was silent (Rory: not all the notes play). Keys' bodies stay once made, the instrument's own. Each body has its 100 m delay line, about 57 KB at 48 kHz, so the kit is about 2.5 MB. The object shapes are made in the spec and shared; a striker's, a piece's, and a surface's are made once for good.

Most of a room is still most of the time, and a still thing costs next to nothing:

* **A still body** is one that has rung down to silence, rests, is touched by nothing, and is fed no sound: it is neither turned, heard, nor tuned until something strikes it, and keeps its last tuning for that blow. Its object changed, or the kit repaired, it is tuned again first, as what a blow puts into each mode is found at the retuning.
* **A silent line** is not read: once a body has given nothing for longer than its delay line is long, its paths are passed over.
* **The air's paths** are found again only where the body has moved or the room, the listener, or the levels have changed.
* **The contacts** are not looked through where none is live.

Rendering on the workstation, 13 seconds of the same chords and runs, start-up taken off: the marimba about 3.5 percent of a core, where it was 9.5 before the skipping; the dented bells 6.6, from 12.2; tennis 9.1, from 13.1; the glass shelf 7.2, from 12.6; merry bounces, its balls always moving, 13.5, from 16. A minute of one held marimba note is about 3.3, and the kit doing nothing about 1.5 more than a patch without it. A pair of bodies is looked at for a new contact by its distance first, which is cheap and rarely near, and only then for whether it is met already, which goes through every contact: the other way round, a shattering of 64 bodies was more than a core. A body turns only its own modes; no mode of a sounding body is culled yet.

Measured again on 22 October 2026, the workstation otherwise idle, each patch rendering some 13 seconds of chords and runs by the command line, the best of three, start-up taken off, as a share of a core. The kit as it was before the night's work and as it is after, playing the patches as they were:

| Patch | Before | After |
|---|---|---|
| marimba | 5.3 | 5.5 |
| claves | 5.7 | 5.9 |
| bouncing balls | 8.2 | 8.8 |
| egg shaker | 8.5 | 13.5 |
| kalimba | 9.4 | 9.7 |
| glass shelf | 10.8 | 12.8 |
| bouncing balls at once | 12.4 | 13.3 |
| flexatone | 13.4 | 16.6 |
| coconuts | 13.5 | 13.9 |
| dented bells | 16.8 | 20.6 |
| spinning lid | 21.7 | 30.1 |
| tennis | 25.2 | 33.8 |
| hammered balls | 26.5 | 33.2 |
| merry bounces | 31.5 | 33.9 |
| dropped bowl | 58.9 | 62.1 |
| rattle ball | 61.7 | 73.6 |

Most cost a few percent more; those whose round things roll, tennis, the spinning lid, the egg shaker's beads, a third or so more, as they roll on where they were put to sleep at half a metre a second (section 3.5), and so are worked. The roughness of what rolls cost nothing that showed, once its draw was uniform and not a normal's. The patches of the night: the rice shaker 5.9, the shot shaker on and on 4.3, the singing bowl 4.3, the marimba tremolo 7.2, the knocked can 6.6, the egg shaker on and on 13.9 and held loosely 13.7: grains cost alike whether 10 or 5000.

## 11. Not built

* **The shared layer in the resonator and the mallet:** glide and modes caught in the resonator, and the mallet with mass and speed beside its hardness and amplitude. The kit has them; the modules do not.
* **Binaural,** which needs the binaural pan's pinna echoes for above and behind (engine/src/modules/mixing/binaural_pan.rs, Open).
* **Diffraction** through an opening, and second-order reflections.
* **Wave turbulence** past coupling and drive (section 8.7), and the flexatone's beaters on spring wires.
* **Per-voice modulation** of an object (section 4.3), and per-voice outputs, a key's hit retriggering its own voice alone (section 9.3).
* **Culling** quiet modes, and a benchmark in render/benches.
* **In the room editor:** the ping, anchors, aiming, rebinding.

## 12. Open

* Whether a body at rest should keep a spin of its own past a launcher's throw, so a struck bowl could be set spinning.
* Whether the levels, physical and so far apart, want a kit-wide loudness that follows the objects, as the instrument kit evens its keys.
