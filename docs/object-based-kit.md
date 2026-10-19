# The object-based kit

A design, not built (Rory and Claude, 20 October 2026). The kit is named for its objects rather than its room, so that typing r in the module list does not offer it among the reverbs (Rory). Objects in a room: struck, thrown, bouncing off the floor, the walls, and one another, breaking, and leaving the room through whatever is open, each sounding by its own modes and heard from where the listener stands. It grew out of wanting a kalimba struck harder than a hand can (section 8), and takes in docs/ideas.md, section 1.1, the shoebox room's early reflections.

The idea is not new to research: van den Doel, Kry, and Pai's FoleyAutomatic (2001), O'Brien, Shen, and Gatchalian's sounds from rigid-body simulation (2002), Raghuvanshi and Lin's large scenes (2006), Zheng and James's fracture sounds (2010). It is new as an instrument.

## 1. The three things

* **Objects:** a shape, a size, and a material (section 2). Their modes, how they bounce, and how they break follow. A tine, a stick, a tuned ball, a broken piece, and a wall are all objects.
* **Contacts:** where two objects meet. One law for every meeting (section 3): a strike, a bounce, a stick's chatter, an object resting on another.
* **Air:** what each object's modes give out, carried to the listener directly, off the surfaces, and through walls and openings (sections 5 to 7).

## 2. Objects

### 2.1. What the player chooses

* **Shape:** ball, bar, plate, rod, bowl, and a box for the room's furniture. Collision shapes are spheres, boxes, and capsules, which keeps contact detection cheap; a bowl collides as its box.
* **Size:** in centimetres; a bar or plate also its thickness.
* **Material:** one choice, from which every number in section 2.2 follows.
* **Tuned to the key,** where wanted: the size is solved from the note, so that a keyboard of steel balls is balls of every size.
* **Fixed,** or free. A fixed object resonates and is struck but is not moved, as if too heavy and too strong to be: in a contact its mass is infinite. Furniture is a fixed box (Rory: it needs nothing more), and so is a key's object (section 4.4) unless it is set free.

Every derived number may be pinned by hand, as a place to leave physics on purpose. So an object is four choices at the surface and as deep as wanted below.

### 2.2. What a material sets

Starting values, to be checked by ear and against the literature before they are built:

| Material | Stiffness, E (GPa) | Density (kg/m^3) | Loss | Restitution | When struck too hard |
|---|---|---|---|---|---|
| Steel | 200 | 7850 | 0.0002 | 0.9 | dents |
| Brass | 100 | 8500 | 0.0005 | 0.85 | dents |
| Aluminium | 70 | 2700 | 0.0005 | 0.85 | dents |
| Glass | 70 | 2500 | 0.001 | 0.9 | shatters |
| Oak | 11 | 700 | 0.01 | 0.55 | cracks |
| Bamboo | 20 | 700 | 0.008 | 0.6 | splits |
| Rubber | 0.05 | 1100 | 0.1 | 0.8 | never |
| Brick | 15 | 1900 | 0.01 | 0.5 | chips |
| Concrete | 30 | 2400 | 0.01 | 0.5 | chips |

Loss is the loss factor: a mode at f hertz falls 60 dB in about 2.2 / (loss * f) seconds, so steel's 1 kHz mode rings 11 seconds and oak's a fifth of one. Also from the material: friction, the Hertz stiffness of section 3, and, for a surface, absorption by octave (section 5).

### 2.3. Modes from shape and material

The modes are the resonator's (calmsynth_dsp::modal): a bar's, a tine's, a plate's, and so on, placed by the shape. The fundamental follows from the size and the material's speed of sound, c = sqrt(E / density):

    bar or plate, thickness h, length L:  f1 = shape constant * c * h / L^2
    ball, radius r:                       f1 = shape constant * c / r

The shape constants are the textbook ones. A free bar of rectangular section has 1.028, from beta_1 * L = 4.730: f1 = (4.730^2 / (2 * pi)) * (h / sqrt(12)) * c / L^2. A ball's comes from its lowest spheroidal mode, and is worked out when it is built.

Tuning to the key inverts these: a bar keeps its thickness and takes L = sqrt(shape constant * c * h / f1); a ball takes r = shape constant * c / f1.

## 3. Contacts

### 3.1. One law

Hertz's: two curved bodies pressed together by an overlap delta push apart with

    force = K * max(0, delta)^1.5,   K = (4/3) * E_both * sqrt(R_both)

E_both and R_both are the two materials' and curvatures' combined values. Both bodies' modes move their surfaces, and so move delta: the force rings what it strikes and what strikes it, and each feels the other.

### 3.2. What speed and mass do

For a body of mass m meeting another at speed v, with K as above:

    deepest overlap  = (5 * m * v^2 / (4 * K))^(2/5)
    peak force       ∝ m^(3/5) * v^(6/5)
    contact time     ≈ 2.94 * deepest overlap / v  ∝ m^(2/5) * v^(-1/5)

* Twice as fast: 2.3 times the force, and the contact 0.87 times as long, brighter by about a fifth of an octave. This is the mallet's stiffening (engine/src/modules/oscillators/mallet.rs) arrived at from physics; felt is softer than Hertz's law and stiffens more.
* Four times as heavy at the same speed: 2.3 times the force, the contact 1.74 times as long, darker by 0.8 octave. A light fast blow and a heavy slow one differ, which a pulse with a hardness and an amplitude cannot say.
* There is no ceiling. A ball at 300 m/s is a choice like any other.

### 3.3. Chatter

A hard striker on a ringing body touches, is thrown off by the body's own motion, and touches again, several times in a few milliseconds. It falls out of section 3.1 with nothing added, and is much of why a hard strike sounds hard.

### 3.4. Contacts at the rate of sound

Free flight is worked at a fixed step (section 10.2), but a contact, once begun, at every sample, as the mallet's blow is now: it is short, its force is what is heard, and it must begin on the sample its note does. A contact lasts from a tenth of a millisecond to a few, so at most a handful are being worked at once.

## 4. Playing

### 4.1. Every note is a launch

A note launches an object: from a place, toward a target or in a direction, at a speed from its velocity. A strike is a launch at a target from close by. Launched from 0 metres, the striker begins already touching, moving at its speed, so there is no delay between the key and the sound; from further, the striker flies, and arrives distance / speed later. How hard, and from how far, are then two numbers of the same launch (Rory's point).

A launcher holds:

* **What:** an object, as section 2 makes one, or the same scaled to the key.
* **From where and toward what:** a place in the room, and a target object or a direction.
* **How fast:** a speed at the softest note and one at the hardest, in metres a second, the line between them by velocity.
* **How far:** 0 for at once; more for a throw.
* **After contact:** what the hand does, below.

A launch reads its inputs at the sample it is launched, as the mallet reads its blow's, and holds them for its flight. Every input is a stream at the rate of sound (docs/principles.md, principle 4), so a launcher's direction from the mod wheel needs nothing of its own: the wheel throws left or right as it stands when the key goes down (Rory).

### 4.2. Held and thrown

A thrown object is free after contact: it rebounds and falls, and what it does next is section 3's and gravity's. A held striker has a hand behind it, which does one of:

* **Lifts:** the striker leaves after the rebound and is not heard again. The mallet as it is now.
* **Presses:** the striker stays on, pressed in, damping what it struck: a marimba's dead stroke.
* **Lets fall:** the hand lets go, and the striker bounces under gravity. The mallet's bounce time and bounciness become a height and a restitution: a striker leaving at v is back in 2 * v / g seconds, 0.2 s at 1 m/s.

### 4.3. Where launched objects go

A launched object outlives its note: it bounces until it is still, and is then taken away (section 10.3). So the room is played as the kit's whole half is (engine/src/modules/kits/instrument.rs), notes going into it as events, and a key let go does not stop what it threw. A launcher may instead hold what it launched to its voice, so that letting go silences it.

Every object is the world's, none a voice's (Rory). A voice is the kit's only nominally, so that the note's inputs are read: it lasts as its note does, and what it launched rings on after it. The kit's sound is bounded by the pool of objects, not by the polyphony.

While its voice lasts, what a voice launched follows the voice's inputs as they move: a glide is heard in it, an envelope on a mode's level shapes it, the mod wheel bends it. When the voice ends, each of those inputs holds where it last was. So a shape meant to outlast the note is the object's own, a decay, and not a modulator's. The voice half hands its inputs to the whole half by a slot a voice in the hidden link, not as the newest voice's value (principle 6), so that two voices' objects each follow their own.

What follows, follows at three rates. Where an object is and how fast it goes, at the physics step (section 10.2), which is faster than anything physical moves. A mode's level, at every sample, since it is a multiplier on what is heard: an LFO at the rate of sound on it is a mode's own AM. A mode's pitch, at the resonator's retuning, every third of a millisecond: a glide or a vibrato is whole, and FM is stepped, as the resonator's is. FM on the modes is left to the instrument kit and the oscillators (Rory).

### 4.4. Objects for keys

An object or a launcher may have a lowest and a highest key (Rory). An object with keys is one for each key between them, a tuned bar for each key as the instrument kit's part is, made in the world the first time its key is struck and taken away when it falls silent. Struck again while it rings, it is struck where it is, still moving, as a bar is, and as the instrument kit's notes are with "reuse old voice if key is played again" on. Anything about it may follow the note as section 4.3 says: its size by the key, its strike speed by the velocity, any part by an envelope while the voice lasts.

Its modes are set two ways, as the resonator's are, and the second over the first:

* **Shortcuts:** a ratio formula and a level formula over the mode's number, a decay, and a top decay, for when that much depth is enough.
* **Each mode:** a pitch in semitones, added to the ratio formula's, and a level, a plain multiplier resting at 1, times the level formula's (principle 2). Each is an input only once exposed (section 9.1).

A mode's level is how much of it is heard, as the pickup point's share is, not how much it moves: an envelope on it gives that mode any attack, swell, or ringing the player likes without changing the physics, and an LFO a tremolo of that mode alone. How a mode moves, and so how it strikes back at what strikes it, is its decay's.

A key's object is placed in the room like any other, heard through the air (sections 6 and 7), and struck by anything that meets it.

## 5. The room's surfaces

Six: the floor, the ceiling, and four walls, named north, east, south, and west, each a material or open. A room's size is three numbers in metres.

A surface is two things at once:

* **A reflector** of sound (section 6.2), by its absorption: brick reflects nearly all, a curtain little above 500 Hz.
* **An object** that can be struck. A wall is a plate too big to work mode by mode: its modes are thousands, packed closer than they can be told apart, and they are drawn from statistics, as the kit's soundboard is ("statistics, not a measured board"). A ball hitting the floor thuds for what the board costs.

An open surface is a portal (section 7). An open floor is a fall forever, and the room editor says so.

## 6. The listener

### 6.1. Three dimensions, edited in two

The room is worked in three dimensions and edited in a plan (section 9). Flattening the room itself would lose more than it saves:

* **Gravity.** Bouncing is vertical. A plan has no up.
* **The floor's reflection,** the strongest early reflection in most rooms. With an object and the listener both 1.2 m up and 3 m apart, it arrives 2.45 ms after the direct sound, and the two make a comb whose first notch is at 204 Hz and the next every 408 Hz. That comb is much of what makes a sound in a room rather than in space.
* **Height, heard.** Stereo cannot place a sound above or below, but height moves that comb. A ball at 0.2 m, with the listener as above, has its first notch at about 1.15 kHz; rising to 1.2 m it slides down to 204 Hz. A bouncing ball sweeps its own notches up and down: a flanger played by gravity.

Three coordinates rather than two cost next to nothing in the simulation. The difficulty of three dimensions is the editing, and section 9 keeps that in a plan.

### 6.2. A pair of microphones

The listener is two microphones, placed in the room, so that stereo comes from the room's geometry rather than from a pan afterwards. The pairings a producer already knows:

* **Spaced (AB):** two omnis apart, 0.5 m by default. Width from time differences.
* **Coincident (XY):** two cardioids at one point, 90 degrees apart. Width from level differences alone; mono-safe.
* **ORTF:** cardioids 17 cm apart at 110 degrees. Between the two.
* **Binaural,** later: a head, for headphones. engine/src/modules/mixing/binaural_pan.rs is Brown and Duda's structural model in the horizontal plane alone: the time round the head and the head's shadow, -90 to 90 degrees. The same model's pinna echoes, in that file's Open, would give it above and below and front from behind; with them it is the head here.

Every path to a microphone is a delay of distance / 343 seconds and a gain of 1 / distance, times the pattern's gain toward where the sound comes from. A pair in stereo hears in front and behind alike.

### 6.3. Reflections

Allen and Berkley's image sources, of the first order: each surface mirrors each sounding object, six images, each a path to each microphone as in section 6.2, through the surface's absorption. The second order is 18 more, and may be offered. The tail is a reverb's: the room's size and absorption set the decay by Sabine's formula,

    decay (s) = 0.161 * volume (m^3) / sum over surfaces of (area * absorption)

and feed one of the existing reverbs' networks.

### 6.4. Doppler, for nothing

Each path is a delay line read at its distance. An object moving moves the reading point, and the pitch shifts by itself: a ball flying past is heard to pass. The delay is read with fractional interpolation, and its line is as long as the furthest an object may be before it is taken away (section 10.3): 50 m is 146 ms.

## 7. Outside

* **Through an opening:** sound from outside reaches the listener through the portal, as from a source in the opening, filtered by the opening's size: low frequencies bend through, and above the frequency whose wavelength is the opening's width, it is heard only in line with it.
* **Through a closed surface:** by the mass law. A wall's loss of sound rises about 6 dB for each octave of frequency, and about 6 dB for each doubling of its mass a square metre. A heavy wall lets the bass through: the party next door.
* **What leaves** goes into a void (Rory): nothing out there to strike, so it flies off into the distance, heard through the portal or the walls as it goes, and is taken away when it is too far to hear (section 10.3). No neighbouring rooms, and no outside with objects of its own.

## 8. Hard hits

Everything here is off for ordinary playing and comes in past a material's threshold, by a share of each that grows with how far past it a hit is, drawn from the note's random number so that no two hard hits are alike.

### 8.1. Pitch glide

A body bent far is stiffer, and its modes rise while it is moving most: a hardening body (drums, most gongs) starts sharp and falls to its pitch as it dies; a softening one (some gongs) starts flat and rises. One mode, as Duffing's oscillator:

    x'' + 2 * zeta * omega * x' + omega^2 * x + beta * x^3 = force
    omega at amplitude A ≈ omega * (1 + 3 * beta * A^2 / (8 * omega^2))

For a string or a membrane, all modes move together by the energy of the whole (Kirchhoff and Carrier's tension). The modal bank holds every mode's amplitude, so the glide is a sum and a multiply per block: each mode's frequency times (1 + glide * energy). For randomness, each mode has a glide of its own, some up, some down, and they cross and beat as they pass.

### 8.2. Modes cut short

A mode may be caught: by a rattling part, a crack, a hand. Above the threshold, each mode has a chance, by how far past it the hit is, of being caught at a random time and given a short decay from then. Changing a decay changes how fast the amplitude falls and not the amplitude, so this cannot click.

### 8.3. Energy traded

Two modes near 1 to 2 or 1 to 3 couple: energy passes from one to the other and back, one fading as the other swells. A coupling term for each pair chosen at random. Past a further threshold, in plates and shells, the passing becomes a cascade upward into a dense band: wave turbulence, a crash cymbal's bloom.

### 8.4. Flex and wobble

A body may have a slow flex mode, a few hertz, struck with the rest, which while it rings bends the body and moves every other mode's frequency: the wobble of a thunder sheet or a wobble board. Struck hard, a deep vibrato, settling as it dies.

### 8.5. Bend, and the flexatone

A plate or bar with a bend input: bending raises every mode, and past a point traps the vibration in a small region, which loses less to its edges and excites little else, so it sounds nearly as a sine. That is the flexatone and the musical saw (Shankar and Mahadevan worked out the saw's trapping). The flexatone's beaters are two balls on spring wires, a launcher of two held strikers alternating at the rate of a shake, the shake also wobbling the bend.

### 8.6. Spinning down

An object left spinning on its edge (a lid, a coin, a broken piece) settles as Euler's disk, worked out by Moffatt (2000): its tilt shrinks and the contact point goes round faster without limit,

    tilt(t)          ∝ (t_end - t)^(1/3)
    rate round(t)    ∝ (t_end - t)^(-1/6)

then stops dead. The rate is capped. The cartoon rattle that speeds up is this.

### 8.7. Breaking

Past its threshold a material does as section 2.2 says. Dented metal is out of tune from then on, until the note ends or the room is reset, which is a setting. Glass shatters, wood cracks: a mode is taken from the body, which goes deader for it, and becomes a fragment, a small free object whose fundamental is the mode's, its modes above as a free bar's (1, 2.756, 5.404, 8.933), thrown off at a share of the impact's speed. Each time it lands it is struck at a random point, so each landing sounds its modes in another mix, as real debris does, and it spins down as section 8.6 says.

## 9. Interface

### 9.1. In the tree

The object-based kit is one module, as the instrument kit is, because every object in it meets every other: they cannot be modules joined by connections, which carry sound one way. Its objects, launchers, surfaces, and microphones are its own, held in the patch with it, and its tree node opens the room editor.

What is modulated from outside is exposed, as a flow's controls are (docs/engine/flows.md): a launcher's speed, a microphone pair's place, a surface's absorption, each exposed by the player becoming an input of the room, named "<object> <part>". Nothing is an input until it is exposed, so the room is as few inputs as the player wants.

Outputs: the audio; and, it may be, the direct sound and the reflections apart, for mixing.

### 9.2. The room editor

A custom SRUI widget, since bare keys belong to typeahead in the tree. It is a plan: the room seen from above, with a cursor on the floor.

* **The cursor:** W, A, X, and D move it north, west, south, and east, and S says what is there and where (screen-reader guidelines, section 8.3); R and F move it up and down. A step is 10 cm; with Shift, 1 m. On an object, the cursor stops, and says it.
* **Carrying:** Enter picks up the object under the cursor, and the same keys carry it; Enter puts it down, on whatever is below.
* **Anchors,** for the usual places, so that most objects never need a number: on the floor, on another object, against a wall, at the microphones' height.
* **Where things are,** spoken from the microphones: "steel ball, 2 metres ahead, 30 degrees left, on the floor". The microphones face north unless turned, so ahead is north until then.
* **Hearing where:** a key pings the cursor, a soft click from that place through the room as built. The room's own sound is its best display.
* **Listening from here:** a key moves the microphones to the cursor.
* **Lists:** the objects, the launchers, and the surfaces, each a list, for what a plan does badly.

The keys are a first draft, to be checked against the controller's existing ones and made rebindable (screen-reader guidelines, section 8.5).

## 10. The engine

### 10.1. Two halves

As the kit: a voice half, per voice, turns notes into launches and hands on its inputs while it lasts (section 4.3); a whole half, once, works every object, the world, and the air. Nothing physical is in the voice half, so nothing is on a cycle between the halves. Principle 6 (docs/principles.md) holds: the room's output into the voice sum is added once.

### 10.2. Steps and sameness

Free flight at a fixed step, 2 kHz, counted from the start of the stream, so the same samples come whatever the host's blocks (principle 8); contacts at every sample (section 3.4). Every random draw is from the note's seed or the room's, so a hit is the same each time it is played from the same state. Collisions are worked in a fixed order, as connections are summed in one.

### 10.3. Memory and cost

Nothing allocates on the audio thread (principle 7): objects come from a pool made at full size, a setting, 64 by default; a launch with the pool full takes the quietest. An object is taken away when it is still and silent, or further than the delay lines reach.

Modes too quiet to hear are not worked (Raghuvanshi and Lin's culling), so a hundred balls cost what their audible modes cost. The air costs, for each sounding object, two direct paths and twelve first-order reflections, each a fractionally read delay. Measured before anything else is built (principle 12).

## 11. Order of building

1. **The shared layer in calmsynth_dsp:** materials; modes from shape and material; Hertz contact; glide and modes cut short in the modal bank. The resonator and the kit gain these at once, which is worth doing if nothing else is.
2. **The mallet with mass and speed** (section 3.2) in place of hardness and amplitude, or beside them.
3. **A room of still objects struck by notes:** surfaces as reflectors, the microphone pair, the room editor.
4. **Moving objects:** launches, bounces, surfaces as objects, Doppler.
5. **Outside:** portals, the mass law, the ground.
6. **Hard hits:** energy traded, flex, bend, spinning down, breaking.

## 12. Open

* Aiming a launcher in the room editor, beside its direction by numbers.
* Binaural, with the pinna echoes (section 6.2).
