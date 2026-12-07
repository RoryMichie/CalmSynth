# 3. A first patch: a filtered pluck

A new instance starts with the simplest patch that makes a sound, until you set an init patch of your own. A wavetable oscillator, WT1, plays a sine straight into the voice sum. The voice sum is the end of each voice. Everything after it is heard once, for all voices together.

This chapter turns that patch into a pluck, with a filter and an envelope that closes it.

1. A filter needs harmonics to work on, and a sine has none. Put the cursor on WT1, press Ctrl+R (Replace) and choose saw. It becomes waves1, a saw oscillator.
2. Put the cursor on the voice sum. Press Ctrl+B (Insert Before) and choose low pass. The filter, filter1, is now between waves1 and the voice sum.
3. Open the filter with right arrow. Press Enter on its cutoff and set it to 2000 Hz.
4. With the cursor still on the cutoff, press Ctrl+B again and choose envelope. A dialog opens for the modulation's depth. Set the minimum to 0 and the maximum to 1, and set the operator to multiplies.
5. Open the envelope, env1, and set its sustain to 0.

Play a note. The envelope multiplies the cutoff by a number from 0 to 1. So the filter opens to 2000 Hz when you press the key, and then closes to nothing while you hold it. That is a pluck: bright at the start, then darker and quieter until it is gone.

Save the patch with Ctrl+S.

Every parameter has a description, on Alt+Space. Its units are always spoken after the number.
