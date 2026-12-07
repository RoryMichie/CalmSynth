# The foley parts

Sounds of things happening, each made as what happens says and none by a world working it out (Rory and Claude, 7 December 2026). "Foley" is the name of the code in calmsynth_dsp; the kit that plays it is the sound script kit (Rory), section 10.

The object-based kit (docs/object-based-kit.md) is a room of things that move, meet, and break, and its sounds are whatever follows. That is true to life and hard to direct: the sound wanted is not easily said as sizes, places, and throws, and how loud it comes out is whatever the physics makes it. Here it is the other way round (Rory: a kit more like a director). What happens is said, when, and how; each kind of happening is a small model of its own; and what it sounds like is the thing it happens in. Nothing collides, moves, or breaks unless it is said to. So a sound is the same every time it is asked for, costs what its own modes cost, and cannot run away.

Built: the sound, in calmsynth_dsp::foley (dsp/src/foley/, a file for each part), tested there; scenes that play it (dsp/examples/foley.rs); the kit, an engine module (engine/src/modules/kits/sound_script.rs); and its blueprints, scripts written already (engine/src/modules/kits/blueprints.rs, section 11). Not built: an editor of its own in the controller.

## 1. Three bodies and a place

A sound passes through up to three things on its way out (Rory: a body for the sound, one for the larger body all the sound is going on in, and then the room):

* **The part's own body** (section 2): what rings where the thing happens. A ratchet's frame, a casing, a board a ball rolls on. Every part that pushes has one, as without it a ratchet is only clicks. Rubbing works its body from within, so it can have no other.
* **The housing** (section 6): the case a machine's parts are in. Its panels ring by what is bolted to them, and its walls muffle what is given out inside. One for a group of parts, and often none.
* **The room** (section 7): the object-based kit's own air, a studio to begin with, or the open, with what stands about answering.

The last two only take sound in and give it out, so they could as well be modules of their own.

## 2. The body

body.rs. The object-based kit's body with its world taken away: a shape, a size, a thickness, and a material (calmsynth_dsp::shape and material, the kit's ten shapes and fifteen materials), which does not move, meets nothing, and cannot break. Newtons go in and the pressure a metre off comes out. Its lowest mode is where the shape's law puts it for its size and material, the others at the shape's ratios, and each dies as the material loses it, 60 dB in 2.2 / (loss * f) seconds.

Most of what a thing is made of is heard in how its modes die; its size, in where they are; its shape, in how they are spaced. The settings follow that:

* **Pitch,** in semitones on every mode; **ring,** a multiplier on how long they last; **decay,** the lowest mode's seconds, 0 for the material's own.
* **Held,** how many times a second every mode falls 60 dB beside its own losses: 0 hanging free, 25 in a hand.
* **Place,** where it is pushed, 0 to 1 along it, which says which modes ring.
* **Knock,** 0 to 1: how much of its sudden stop as a whole is heard, for a thing that is itself dropped. A steel ball rings far above hearing and is heard by its knock alone.
* **Flaw,** 0 to 1 (section 2.2).
* **Level,** in dB; and the first eight modes' own levels and pitches.

### 2.1. More modes than can be counted

A shape's modes are counted out up to 32, which is all there is to hear of a bar or a small tube. A board has thousands: a table top's first 32 end near a kilohertz. Left at that, whatever rolls or rattles on it sounds as if heard through a wall (the rolling ball's first render had nothing above 1.2 kHz). But the ear does not count them either: past a few to each of its own bands it hears only how much is there and how long it lasts. So above the counted modes a plate or a box is filled in: its true modes are listed to 18 kHz, and in each of the ear's bands (Glasberg and Moore's) that holds more than three, three are kept, each louder by the root of how many it stands for. They are real modes of the plate with their real shapes, so the place still matters. Each gives out with a sign of its own, by chance: all alike, they were all in step for a blow near a corner, where every one moves the same way, and a ball rolled there clicked 8 dB over one at the far corner. A body rings by 128 modes at most.

### 2.2. Pairs

Every mode of a thing round about an axis, a tube, a bowl, a shell, is two, the same wave round it a quarter of a wave apart. In a perfect thing they are one pitch. Nothing is perfect, and by its flaw each pair is up to a percent apart and beats: the shimmer of a struck bowl, the warble of a dropped casing. Where it is struck says how much of each rings, so the same thing struck elsewhere beats otherwise.

## 3. What pushes a body

### 3.1. A blow

blow.rs. Two things meeting, by Hertz's law, the push going as the overlap to the power 1.5, or steeper for what hardens as it is pressed, felt's 2.5. What strikes has a mass, a radius where it touches, and a material, and from those and the speed the blow's length follows:

    deepest = ((p + 1) m v^2 / (2 K))^(1 / (p + 1)),   K = (4/3) E* sqrt(R)
    contact = c(p) * deepest / v,   c(1.5) = 2.94
    impulse = (1 + e) m v

Twice as fast is a contact 0.87 times as long; four times as heavy, 1.74 times. A steel ball of 12.7 mm on oak from a metre up is in touch for some 80 microseconds, as the object-based kit has it. The push is a half sine to that power, each sample its mean over the sample, so a blow shorter than a sample is its whole impulse in the sample or two it falls in. The body does not push back: a blow is said once, as it begins.

### 3.2. When blows fall

events.rs. The pattern in time says what is happening more than any one blow does.

* **Bouncing.** Let fall from a height, a thing lands at sqrt(2 g h), leaves with what the pair give back of that, less as it slows, and is in the air 2 v / g: the bounces come closer, softer, and duller, and end. What is not round tumbles, by its tumble, 0 to 1: its other end may land after the first, what it leaves with is less by chance, and where it is struck moves. A casing or a spoon is told from a ball by this alone.
* **Ticking.** Hits at a pace, in hertz, which may be moved at any time: a ratchet, a gear, a clock. Each tick's time and strength wander by its unevenness; a wheel off centre swells and fades once a turn, by its teeth and its eccentricity; and every other tick may be weaker, a tick and a tock.
* **Crackling.** Hits at random, so many a second, their energies by a power law between a least and a most: many small and few large, as what is crushed, torn, or burning gives way.

### 3.3. Rolling and sliding

roll.rs. The object-based kit's rolling (its section 3.12), with all motion left out but the roller's rise and fall. The surface is a random height in the distance gone, by the two materials' roughness; at a speed v its bumps go by at v / length hertz, so faster is brighter; and what is finer than the contact's patch is bridged. The roller rides it on the spring of its contact, as a mass:

    m y'' = F - m g,   F = K d^1.5 + c d' where that is above 0,   d = height - y

damped as much as stops it ringing, as so slow a blow gives back nothing. Where the surface falls away faster than it can fall, it leaves it and lands: the chatter of a thing rolled fast, with nothing added. Over any while it pushes what it weighs and no more. Sliding is three times as rough. Its lumps swell the height once a turn. And by how patchy the surface is, its height is more or less than itself from one stretch of some 12 cm to the next, up to twice or half (Rory: the noise changes timbre as a ball goes on its way, as though it meets slightly different surfaces). The larger part of that change is the body's, not the rolling's: where the ball is on a board is where the board is pushed, so which of its modes ring changes as it goes, and the five rolling scenes move the body's place with the ball.

Four things went wrong on the way, each now held and said in the file: a height made as high as the surface as it came out of its filters, and not as it went in, stepped whenever the speed changed, and a slide begun again thumped at random (Rory: as though someone is tapping forcefully on the clock); a push held to no less than its weight, with no motion, rumbled 50 dB too loud; a height made as high as the surface after the patch had smoothed it had a steel ball on glass in the air nine tenths of the time; and a contact damped lightly rang on itself and was as loud at every speed.

### 3.4. Rubbing

rub.rs. The object-based kit's rubbing hand (its section 4.6): Karnopp's friction, stuck while the push that takes is within static friction and slipping past it, friction falling with the slip. It is the one part that works a body from within, sample by sample, as what the push is depends on how the surface is moving under it. What rubs is a mass on a spring, drawn along at a speed. Stuck, the spring winds up until it pulls harder than friction holds, the mass lets go, catches, and winds up again:

    pace = stiffness * speed / (2 (grip - sliding grip) * press),   about

A creak, whose pace follows the push; faster, a groan, and then a squeal as the pace comes up to one of the body's modes. With no spring it is held rigidly, as a bow, and the body sings at its own pitch: a brass bowl rubbed at 0.1 m/s comes up over a second or two. Friction must fall over a few millimetres a second for a creak and over a quarter of a metre a second for singing. On a spring, each catch grips a little more or less than the last, by its unevenness: evenly apart and alike, the jolts were a pulse wave, every overtone of their pace in a row, and the creak sounded as through a comb (Rory).

### 3.5. A motor

motor.rs. A push for a body, by what its turning does over and over: its poles, a short push each, so many a turn, the whine; no two poles alike, the buzz at the turns themselves; its weight off centre, pulling once a turn as the square of the speed; its rubbing, noise louder as each pole passes; and its flutter, its speed wandering by a part in a hundred or less, a few times a second. Its speed is the caller's to move. How loud it is, is section 5.1.

## 4. What gives sound of itself

These are in the air already and go to no body.

* **Liquid** (liquid.rs): its bubbles, as van den Doel has them. A bubble of radius r rings at 3 / r hertz, r in metres, 1 kHz at 3 mm, and dies as e^(-d t), d = 0.13 / r + 0.0072 r^(-3/2); near the surface its pitch rises as it dies, the plink of a drip. Liquid is how many a second, how large by a power law, and how deep. Up to 48 ring at once.
* **A blast** (blast.rs): Friedlander's wave, peak * (1 - t / T) * e^(-b t / T), T the size of the thing, half a millisecond for a pistol's muzzle and tens for a great charge; and a shock's N, for what goes faster than sound. Each sample is the wave's mean over it, from its integral.
* **Air moving** (wind.rs): noise through a band at 0.2 * speed / size hertz, from a roar two octaves wide to a whistle, louder with the speed as steeply as asked, up to a jet's fourth power in amplitude; its speed wanders by its gusts.
* **An engine** (combustion.rs): one that burns, heard by its exhaust. Each cylinder fires once in two turns, so its note is its cylinders times half its turns a second, 30 Hz for a four at 900 turns a minute. A firing is the cylinder's gas let go into the pipe, a flow up in a fraction of a millisecond and away over a few, and what is heard is that flow's rate of change: a blast in small. No two cylinders are alike, nor two firings, which is the lumpiness under the note; they may fire unevenly round the cycle, a V-twin's burble. The pipe is closed at the valve and open at its end, and rings at the odd quarter waves of its length in gas where sound goes 500 m/s, 83 Hz and its odd multiples for a metre and a half; a silencer takes the top off and stops the ringing. Under that, its valve gear and intake, noise swelling with each firing. Its speed and its throttle are the caller's to move.

## 5. Loudness

Physics puts a struck bar and a dropped bead tens of decibels apart, and a blast far over both. Here a thing can be even: made as loud as any other, so that what it is says how it sounds and no longer how loud it is, and a scene is balanced by its levels alone. Even is -24 dB, as the root of the mean square.

* **A blow** is measured with what strikes it: this striker's blow on this body at a metre a second is made to begin at -24 dB, over its first 5 ms. Over 5 ms a bare click is weighed far below a ring of its height, as the ear weighs it, so a click's peak comes out a few dB under full scale and a ringing thing's some 12. How much louder a faster blow then is, is by `follows`: 1 as a real blow's, 0 not at all, speed then being how hard it sounds and the level how loud.
* **A push that goes on,** rolling, is measured by taking half a second of it and hearing what the body would give, as a thing that hops is not to be summed up otherwise. Rubbing is played for three seconds on a body of its own and measured by its loudest half second, where what it gives is within 40 dB of what was looked for; a board that neither creaks nor sings is left as quiet as it is.
* **A motor** is even at every speed (section 5.1).
* **Blows that run together,** crackling so thick that many fall within one another's first 5 ms, are as loud together as the root of how many, and each is made that much less: five thousand a second was 14 dB over thirty.
* **Liquid, a blast, air, and an engine** each say how loud they are. A liquid is measured at the most its script has of it, in bubbles a second and in their size, and an engine at the fastest its script has it go, so each is as loud as its level at its height.

A first rule measured every body by one blow half a millisecond long. A casing's first mode is far above what that rings, so it was measured as nearly silent and came out 30 dB over full scale.

### 5.1. A motor, speed by speed

Rory, 8 December 2026: the motor will randomly get much louder than everything else, which makes it peak over full scale. A motor was measured at one speed, a hundred turns a second or its own where faster. Its push is all but a row of pure tones, at its turns a second and their multiples, and a body answers a pure tone by where it falls among its modes, on one many times louder than between two; and its pull off centre grows as the square of its speed. So at any other speed it was whatever chance made it. Measured: on the kit's oak board, from 45 dB under full scale to full scale between 20 and 400 turns a second, 4 dB over at 318 where the pull met the board's lowest mode; on a steel plate 36 dB from quietest to loudest; in a plastic case 34 dB.

Now `motor::Loudness` says how loud a motor is through its body at every speed, 12 steps to the octave from 2 to 1024 turns a second, broadly: what the body would give were each of its modes a twelfth of an octave wide, which keeps how much is there and lets go of where exactly. It is worked out and not played. A mode that rings at r for each newton second and dies as e^(-d t) gives r^2 / (4 d) for each newton squared a hertz put in at its pitch (`Body::answers`), and the tones of a motor's turn are known from its poles, their width, and their unlikeness (the top of motor.rs has the sum). It is held to what playing finds, taken over many speeds together, within 5 dB.

A motor is then made even by that at whatever speed it goes (`Part::read`), and its level is how loud it is at the fastest its script has it go. How much louder it is as it goes faster is its loudness growth, 0 not at all to 1 as it is, 0.3 as it rests. Below a quarter of its fastest it is made no louder, so it dies away as it runs down. After: the same three bodies swept from 20 to 400 turns a second peak under -8 dB and are heard throughout (testing/tests/sound_script.rs).

What is left is true to the body: a tone on a mode is louder than one between two, by more the longer the body rings. Flutter and damping are what a real motor has against that.

### 5.2. What else was uneven

Found while the blueprints were measured, the same day:

* **A point that triggers a hair under a reading's end never fired.** Values are read every 16 samples. A point whose time was just under a reading's end, as 0.01 s is as a single-precision number, which is how the kit has it, was taken up a reading early by its time, due at the first sample of the next, and forgotten as that reading began. It is taken up by its sample now.
* **A large bubble grew without end.** A bubble's turn is itself turned every sample as it rises, and in single precision what rounding added to its size each time came, over a bubble of centimetres' long ring, to more than the bubble lost: 100 dB over full scale in seconds. It is in double precision.
* **A housing's panels** were pushed as hard as each part's own body, though a part made even is even through its own body and the panels are another: now each part's push on them is such that the panels give as much as its own body does, and its coupling, 0 to 1, is a share of that.
* **A part beyond the studio's wall or under its floor is all but silent,** which is as the air has it and is easy to do: the studio is 5 by 4 by 3 m, the listener 1.2 m from the wall behind and 1.3 m up, and a distance may be 100 m. The kit's help says so; nothing stops it.

Nothing here limits. What keeps a scene in bounds is that each part is even and that the scene is the same every time, so one gain for the whole of it can be found before it is played. `Scene::loudest` finds it (section 8).

## 6. The housing

housing.rs. A box of a size, a wall, and a material.

* **Its panels** are a body, pushed by its parts' pushes times their mount, 0 to 1.
* **Its walls** let through what is given out inside by their mass alone, 6 dB less every octave from 224 / (density * thickness) hertz, which is below hearing for anything but paper: a muffle. The air inside rings at a box's eight lowest pitches, dying as fast as the walls take it.
* **Open,** from 0, all through the wall, to 1, the lid off.

2 mm of steel loses 37 dB at a kilohertz, which would leave nothing to balance, so what comes through is made up to be as loud at 300 Hz as it went in.

## 7. The place

The room is calmsynth_dsp::air unchanged: each part a body of its, straight to a pair of microphones and off each surface, with the tail. Its default is the kit's studio, an oak floor under acoustic panels. `towards` puts a part by its direction, elevation, and distance from the listener, the direction by the compass, 90 to the right, or by the unit circle, 90 ahead; at no distance it is where the listener is.

Outside (outdoors.rs) there are no walls. What stands about, so many to the hectare between a near and a far distance, sends back a little each, late by twice its distance. The nearest are few and apart, they come thicker with distance, and their power falls as the inverse cube of the time, not as a room's e^(-t): fast at first and then hanging, a long thin tail under a dry sound. It is one delay line read at up to 96 places, each an echo of its own direction; where there are more trees than echoes each stands for its share; and the far ones are duller, by four filters and not one an echo.

## 8. The scene

scene.rs. What the kit will play: parts, each with a row of points that say what it does and when, played from the start (Rory: set up like an MSEG, but where an MSEG's points each have a length, a point here has a time, from the beginning, in seconds; and a row to each part, not points that name their parts).

### 8.1. Length and looping

A scene may have a length, in seconds (`SceneSpec::length`). With none it is as it was first built: as long as its last point, and nothing ends it. With a length:

* **It ends there.** A firing at or after the length does not happen. A point that sets a value after the length is still where its curve heads.
* **What goes on stops.** Eight kinds go on by their values with nothing fired (`Kind::goes_on`): ticking, crackling, rolling, rubbing, a motor, liquid, wind, and an engine. The first of each one's own values is what drives it, a rate or a speed. When the script is over, that value is brought to 0 over 50 ms, so the excitation stops and the body rings out. Wind has no body, so its gain is brought down as well.
* **It can loop** (`Looping`): forward, backward, or back and forth. Only the script's clock goes back. The bodies, the housing and the air keep ringing through the loop point. Going backward, values are read at the mirrored time and a firing happens as the clock passes its time, so the firings come in reverse order. The script's start is not fired twice at a turn.
* **A loop ends** (`Ends`) at the end of the pass the key is released in, which is the default; as the key is released; after a number of passes, each direction of back and forth counting as one; or after a time, wherever in a pass that is.
* **Each pass's chances** are new, going on from the last pass's, or the first pass's again (`Looping::same`): every maker's random stream is put back to its seed at the turn and nothing else of it is touched. Either way a scene is the same every time it is played.

A pass is exactly as many samples as its length, whatever the readings: where a pass ends inside a reading of 16 samples, the reading is split in two stretches (`Pass`), and firings of the new pass are found from the sample it begins at. A pass is never shorter than two readings. The length is read at the start of each pass, so moving it is heard from the next.

Each kind that goes on is made sounding: ticking at 8 Hz, crackling at 30 a second, rolling at 0.5 m/s, rubbing at 0.02 m/s on a spring, a creak, a motor at 60 turns a second, liquid at 50 bubbles a second, wind at 12 m/s, and an engine at 15 turns a second. (Rubbing rested held rigidly, which sings only on what rings for long: on the kit's board it was silent.) They were made still, so a part changed to one of them was silent until its value was found; with a length to end them, they need not be.

### 8.2. Parts and points

A part is one of eleven kinds: struck, dropped, ticking, crackling, rolling, rubbing, a motor, liquid, a blast, wind, or an engine. The first seven happen in a body of the part's own. It is made with what does not change as it plays: its body's build and tuning, what meets the body (a material, a mass, a radius), whether it is even, whether it is in the housing, and its seed. And it has up to twelve values, each a number with a name and a unit: its level in dB, its direction, elevation, and distance, and its kind's own, a ball's speed and slip, a ratchet's pace, a wind's speed (`Kind::values` names them).

A point does one of two things at its time:

* **Sets** one of the part's values, with a curve: how the value goes from there to the next point that sets the same value. Before its first point a value is what the part was made with; after its last, where that left it. A ball rolled and let run down is three points on its speed, 0 at 0 s, 1.2 at 0.2 s, 0 at 4.5 s, and moving one moves nothing else.
* **Fires** the part: what of it happens at a moment, by its values as they stand then. A struck body is hit; a dropped one let fall; ticking begins its count again; rubbing lets go; liquid makes one bubble; a blast goes off. Firing does nothing to crackling, rolling, a motor, wind, or an engine, which go on by their values.

The curves: held; straight; even in ratio, as a pace or a pitch is heard to go evenly; and eased, slow away and slow to arrive.

Values are read every 16 samples, counted from the scene's start, and a firing falls on its own sample, so a scene is the same samples whatever the host's blocks; and every part's chances are from its own seed, so it is the same every time. That is what lets `Scene::loudest` play it through once before it is heard and say how high it goes, for the one gain that keeps it under a ceiling with nothing limiting it as it goes.

A rolling or rubbed part's place along its body is one of its values, and moving it moves where the body is pushed (`Body::push_at`, a tenth of the cost of tuning the body again). A rolling part's flaw is another: the share of its turns on which a flat or a seam comes round, to tap or to skid.

A scene is made off the audio thread and asks nothing of the allocator after, played or begun again: each part keeps what made its sound as it was made, plain numbers, and takes it back, and its body is tuned again where it was and stilled. Begun again it is the scene it was when made, to the bit (testing/tests/foley.rs). Played by a voice it is that voice's own, as the voicing setting has it (Rory: unlike the object-based kit, whose objects are meant to meet across voices). Its air is the object-based kit's, a 100 m line to each part, some 57 KB each at 48 kHz, so a scene of four parts is about half a megabyte a voice.

## 9. The scenes played

`cargo run --release -p calmsynth-dsp --example foley -- <folder> [name]` writes each as a stereo WAV: a ball on a board, a casing, a ratchet, a clock, a rolling ball, crackling, water, wind, a creak, a singing bowl, a drill, and a pistol. And five of rolling to and fro, slower and faster twice over, from 0.15 to 1.3 m/s: a steel ball of 4 cm on oak, glass, concrete, and a steel sheet, and a glass marble on oak. And three of softer balls, which stay down and rumble (Rory: a tamer, quieter sound, like a rumble, with the occasional tap or rub from friction if the ball wasn't perfectly round): a billiard ball on glass, a wooden ball on oak, and a rubber ball on oak, each with a flaw that comes round to the surface on three turns in ten, by chance, and taps or rubs. The rubber ball's sound is centred near 380 Hz where the steel ball's on glass is near 2.6 kHz. They are turned down 4 to 8 dB from even by guess: even hides that a rumble is quieter than a clatter.

The clock's beat is an escapement's (Rory: a real clock has a kind of sliding thunk as it ticks): a tooth slides along the pallet's face for 25 ms, quickening, then the next lands with the train's weight behind it, on the case and, more quietly, on the brass plates of the works.

The pistol is the measure of the idea: a hammer on a steel frame; 4 ms on, the muzzle's blast, 0.6 ms long; the gases after it, air at the speed of sound slowing over 40 ms; the slide stopped at the back and home again, two blows on the frame; and its casing thrown out, landing a metre down and bouncing. Seven events, in a wood, each a line of what happened. It is there twice: wired by hand, and as a scene of four parts and their rows, which is the same sound under the one gain that puts its loudest at -3 dB. All twelve, a minute of sound, render in about a second.

## 10. The sound script kit

engine/src/modules/kits/sound_script.rs. The module a player inserts: "sound script", among the kits. It holds a scene for each voice.

### 10.1. Set up as the MSEG is

Rory: you select the number of parts and each row appears; each part has a box for its number of points.

* **Blueprint,** a setting: a script written already (section 11).
* **Parts,** a setting, 1 to 16. Each part is a category, "part 2", with its settings: its kind; its body's shape, material, size in centimetres, thickness in millimetres, modes, ring, decay, damping, knock, and beating; the striker's material, mass in grams, and radius in millimetres; normalize, speed to loudness, in housing, a motor's poles, an engine's cylinders, and its seed. What its kind does not use is not shown.
* **Name,** a setting of each part, words of the player's or nothing (Rory: parts could have names, set from a parameter inside). The controller's tree says a named part's category by its name, "boom" for "part 2"; the rule there is any category's, by its setting "<category> name" (`PatchView.cs`, `Under`). The part's inputs and settings are named by its number all the same, which is how a patch and the command line know them.
* **Points,** a setting of each part, 0 to 256 (Rory: 32 seemed an unnecessarily low cap). Each point is a category, "part 2 point 3", with two settings, its action (trigger, or one of the part's values by name) and its curve (hold, linear, exponential, smooth), and two inputs, its time in seconds and the value it sets its value to.
* **Length,** an input, in seconds, 2 to begin with; **loop time,** an input, in seconds; and the loop settings: loop (off, forward, backward, back and forth), loop ends, loop count, and loop randomness (section 8.1).
* **Tempo sync** (docs/engine/tempo.md) is offered as to any module with an input in seconds (Rory: no points in beats, just tempo sync, as everywhere else). On, the length, the loop time, every point's time, and a ticking part's rate follow the host's tempo: at 120 beats a minute half a second is a beat. A blast's duration, in milliseconds, is a size and not a time, and stays as set (`sized`).
* **Every value of a part is an input** as well, "part 2 speed": what the value is before any point has set it. So an envelope may drive a ball's speed with no points at all, and a point's time or value may be modulated alone.
* **Pitch,** one input, in semitones on every body.
* **The surroundings:** studio, open, or wood, with the ground's material, a wood's trees, and how loud its echoes are, in dB beside what trunks really send back, 30 to begin with; the angle convention, compass or unit circle; and the housing, a switch, with its material, size, wall, openness, coupling, and resonance.

In the controller's tree a part's points are inside the part, after its values and settings (Rory: the points should go inside their parts; `PatchView.cs`, where a module's categories are added). A point's line says "point 3" there and not "part 2 point 3", as a flow's category within a category is said by its own name; the node is known by its key, which has all of it (`CategoryOf`). After its number the line says what the point does, "point 3, 0.2 seconds, speed 1.2 metres a second, linear" or "point 1, 0 seconds, trigger", so that going down a part's points reads its script (`ScriptPoint`).

Two things were both called "place" on the kit's first day, where the script is heard and where along its body a part is pushed, and Rory could not tell what the option did. The first is the surroundings; the second a struck part's strike point, and a rolling or rubbed part's contact point. A patch saved before loads (patchfile/src/lib.rs). And a wood was not to be told from open ground: what trunks send back of a knock is some 40 dB under anything else heard, which is true to trunks and of no use, so the echoes are 30 dB over that unless set otherwise.

On its second day the kit's names were made plainer (Rory: they sound a bit stilted and archaic). The names had been held to the manual's plain words where a synthesizer's usual word was the plainer one: "meets" is the striker, "held" is damping, "even" is normalize, "fires" is trigger. Two pairs that shared a name were told apart: a body's flaw is its beating and a rolling part's its flat spots; a blast's length is its duration. `script_setting` and `script_value` in patchfile/src/lib.rs have every old name, and a patch saved under them loads. A wind's "speed to loudness" would have been the name of a setting too, so it is "loudness growth". Units are as the rest of the synthesizer says them.

A new kit is one part, a board struck, with one point that triggers it at once: a key gives a knock.

A point is split and taken out by the MSEG's gestures, Ctrl+L and Delete on the point's line in the controller (controller/CalmSynth/PatchView.cs, `PointAndPrefixOf`), counted through every part's row in turn. Split, the new point does what the first does, halfway to the next after it in time that does the same, or half a second on where there is none. A part given more or fewer points moves the points of the parts after it, and their rests and connections go with them. A part made another kind takes that kind's values as they rest, and a point that set a value the new kind has not, or fired what does not fire, sets its level.

### 10.2. Playing

Per voice to begin with, and as the patch's voicing has it (Rory: it depends on the voicing setting, like most other modules; the object-based kit is special because its objects are meant to meet across voices). A note begins the script again for its voice. The voice is held until the script is over: its length reached, or its looping ended. Then it is held while anything begun is still going on that silence does not show, a thing in the air between bounces, a blow or a blast; and after that until it has been quiet a quarter of a second, though no longer than ten seconds past the script's end. The key's release is told to the scene, which ends a loop that waits for it; it does nothing to a script that does not loop, which plays to its length whatever the key does. Held by its quiet alone, a casing thrown out was let go while it was in the air and never landed.

Velocity and the key do nothing of themselves: a part's level is an input, and so is the pitch.

### 10.3. The engine's side

The inputs are the pitch, the length, and the loop time; then twelve for each of the sixteen parts there may be, whether there are so many or not, so that a part's values keep their numbers whatever the others are; then two for each point. What is found once for a script, its bodies' modes and what makes each part even, is found the first time a module of the spec is built, at that rate, and kept by the spec; so a build takes the memory it declares, a scene's for each voice, and frees nothing. A setting changed is a new spec, which finds its own.

The values and the points' inputs are read where the scene reads its values, every 16 samples of its own count, so a note is the same in any blocks.

Tested in testing/tests/sound_script.rs: a note is the scene played alone, to the bit, and so is the next; a voice held while its casing is in the air; a point's rest moved; points counted, split, and taken out with the others' rests kept; and a part made another kind. And by what every kind is held to (docs/testing.md, section 2).

## 11. Blueprints

engine/src/modules/kits/blueprints.rs. Rory, 8 December 2026: fire, air, hisses and puffs, from a machine as well so with valves opening, explosions, engines, anything for which the physics is well understood; it does not matter if they are only combinations of smaller ones.

A blueprint is a script written already, and "blueprint" is the kit's first setting, a choice of 86 and none. Choosing one writes the whole script: its parts, each named, their points, its length, how it loops, its surroundings, and its housing. Anything of it may be changed after, as the instrument kit's preset has it; the setting goes on saying which it was written from. None leaves the script as it is. Whatever moved the old script's values and points is let go, as they are no longer the same things; what moves the pitch is kept (`with_setting_moving`). A patch's settings are set in the order the kit lists them, so a loaded patch writes its blueprint first and then what was changed of it.

* **What goes on loops while its key is held** and stops as it is released: a fire, an engine at idle, rain, a fan.
* **What happens plays once:** a shot, a door, an engine started and stopped, a kettle coming to the boil.
* **Each is as loud as the others.** Every blueprint has a trim, in dB, on all its parts' levels, found by playing it: so much that its peak is at -6 dB or its loudest 400 ms at -20 dB, whichever asks for less. `cargo run --release -p calmsynth-testing --example blueprints -- <folder>` plays every one to a WAV and says both measures and the trim; with `trims` for the folder it prints the table the file keeps. Most of a trim is distance: a helicopter 35 m off is 30 dB under one at a metre.
* **They are places to begin.** Each is said in sizes, materials, and speeds as handbooks have them, and none was tuned by ear before it was first heard.

They are made of smaller pieces, each a function: a flame, whose roar puffs at 1.5 / sqrt(its width in metres) times a second (Cetegen and Ahmed's law for a pool of fire); gas hissing out of what burns; wood snapping; a jet from a nozzle; a valve's plunger on its seat; a blast and the gases behind it; debris coming down; a casing; an engine; a motor in its can; a fan; a floor.

The blueprints:

* **Fire:** campfire, fireplace, torch, blowtorch, match.
* **Air:** steam hiss, air puff, pneumatic valve, air brake, spray can, tyre deflating, steam locomotive, kettle, wind in wires, gale.
* **Blasts:** firecracker, grenade, explosion, firework, thunder, balloon pop, whip crack, cork pop, sparks.
* **Guns:** pistol, rifle, shotgun, machine gun.
* **Engines:** car idling, car starting, car passing, race car, muscle car, motorcycle, lorry, tractor, lawnmower, chainsaw, outboard motor, propeller plane, helicopter, jet engine.
* **Electric machines:** drill, electric fan, vacuum cleaner, hair dryer, blender, transformer hum, servo, dentist's drill.
* **Mechanisms:** clock, ratchet, wind-up toy, typewriter, geiger counter.
* **Doors, floors, and tools:** door, knock at the door, squeaky hinge, creaking floorboard, footsteps on wood, on concrete, and on gravel, hammering, sawing.
* **Things struck, dropped, and rolled:** ball bouncing, ping-pong ball, coin, casing, glass breaking, bell, gong, wind chimes, anvil, sword, marble rolling, bowling.
* **Things rubbed:** singing bowl, wine glass.
* **Water:** dripping tap, stream, pouring, rain, rain on a roof, boiling, frying, underwater.

Some are said by a part that is not what they are, where the part's law is the thing's: a helicopter's blades and a propeller are engines, each blade a slap of air as a firing is; a transformer's core is a motor of two poles at the mains' 50 turns a second; a glass filling is a whistle whose pitch rises.

What a blueprint cannot do: one speed for several parts. An engine and its fan are two parts, each with its own speed's points, and revving one does not rev the other; from outside the kit one modulator may move both, each value being an input.

Tested in testing/tests/sound_script.rs: every blueprint's values and points are ones its parts' kinds have and within what they may be; no part is beyond the studio's walls or under the ground; each plays as numbers and peaks between -24 and -3 dB; and one chosen is the blueprint played alone, to the bit, every input resting where it has it, and saved and loaded is the same patch.

## 12. Not built

* **In the kit:** an editor of its own in the controller, as the object-based kit's room has, for a script's rows; several parts' values following one, an engine's fan its engine; a room of the player's own sizes and surfaces; the body's tuning as inputs, which are settings now; and the one gain for a script (`Scene::loudest`), which the kit does not yet use.
* **In the body:** a tube's second family of modes, some tenth above each ring mode; modes a caller gives by formula; metal yielding under a hard blow; and the body pushing back on what strikes it, so nothing chatters.
* **Parts:** an engine's pipe as a tube with its own reflections, where it is eight modes; a two-stroke, which is said now as a four-stroke at twice the turns; pouring into a vessel, whose air sounds higher as it fills, said now by a whistle; breaking as such.
* **A plate's filled-in modes under a tone.** Three to each of the ear's bands stand for all of a plate's, which is right for a blow and for noise. A tone finds them few and far apart where a real plate's modes overlap, so a motor on a board swells and dips more with its speed than a real one does.
* **Outside:** what stands about is taken as round the listener; echoes of echoes; and ground of soil or grass, the wood's being carpet.
* **A measure of the cost** in render/benches.

## 13. Open

* Whether a hard ball on a rough floor should hop as much as it does. By the materials' roughness a steel ball on oak leaves the board from about 0.3 m/s, and above that is nearly as loud at every speed. The arithmetic is checked; the roughness numbers are the object-based kit's and were never tuned by ear for this.
* Whether even should be by the first 5 ms, or by something nearer how loud a sound is heard to be over its length: a bell and a thud that begin alike are not heard alike.
