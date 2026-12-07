# 3. A first patch

A new instance starts with the simplest patch that makes a sound, until you set an init patch of your own. A wavetable oscillator, WT1, plays a sine straight into the voice sum. The voice sum is the end of each voice. Everything after it is heard once, for all voices together.

This chapter adds a filter, and an envelope that opens and closes it.

1. Put the cursor on the voice sum. Press Ctrl+B (Insert Before) and choose low pass. The filter, filter1, is now between WT1 and the voice sum.
2. Open the filter with right arrow. Press Enter on its cutoff and set it to 2000 Hz.
3. With the cursor still on the cutoff, press Ctrl+B again and choose envelope. A dialog opens for the modulation's depth. Set the minimum to 0 and the maximum to 1, and set the operator to multiplies.

Play a note. The envelope multiplies the cutoff by a number from 0 to 1. So the filter opens to 2000 Hz when you press the key, and closes to nothing when you release it. The note fades out instead of stopping at once.

Save the patch with Ctrl+S.

Every parameter has a description, on Alt+Space. Its units are always spoken after the number.
