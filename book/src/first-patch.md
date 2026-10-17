# 3. A small tutorial: a filtered pluck

Until you set an init patch of your own, a new instance starts with the barest patch that makes a sound: a wavetable oscillator playing a sine, WT1, straight into the voice sum, with no envelope, so a note sounds while its key is held. The voice sum is the end of each voice; everything after it is heard once for all voices together.

1. A filter needs harmonics to work on, and a sine has none, so put the cursor on WT1, press Ctrl+R, Replace, and choose saw. It becomes VA1, a saw oscillator. Open it with the right arrow and listen to its parameters: pitch, in semitones from the note you play; phase; and its shape setting. Press Enter on the shape to make it a square if you like.
2. Open the voice sum. Its amplitude is a plain multiplier, resting at 0.25 so that four notes together cannot pass full scale. Put the cursor on amplitude and press Ctrl+B, Insert Before, then choose envelope. The envelope is now connected to the amplitude. Set the amplitude to 0 by pressing Enter on it and typing 0: the envelope alone now opens the voice, which is the right way round. In CalmSynth an envelope adds to a multiplier that rests at nothing; it does not multiply one that rests at full.
3. Open the envelope and set its decay to 0.5 seconds and its sustain to 0. Play a note: a pluck.
4. Go back to the connection from VA1 to the voice sum, press Ctrl+T, Insert Between, and choose low pass. Set its cutoff to 800 Hz.
5. Put the cursor on the filter's cutoff and press Ctrl+B to insert a second envelope before it. The dialog that opens is the modulation's depth: set the maximum to 3000, so the envelope opens the filter by up to 3000 Hz above its cutoff. Shorten this envelope's decay to 0.2 seconds for a snappy attack.
6. For movement, press Ctrl+F, Insert Free, and choose sine. It arrives as a 2 Hz sine for all voices, ready to modulate. Hold Shift on its audio output, go to the filter's cutoff, and release Shift; give the modulation a minimum of -200 and a maximum of 200.
7. Save the patch with Ctrl+S.

Every module's description, on Alt+Space, says what each parameter is in these terms, and the units are always said after the number.
