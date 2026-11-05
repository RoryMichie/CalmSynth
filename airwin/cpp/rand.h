// Included before every file of Airwindows' (airwin/build.rs), so that their rand() is ours: each
// effect seeds its dither from rand() when it is made, and TapeDust draws on it as it plays, and
// the C library's rand() is one state for the whole process, so two instances made or played in
// another order would sound otherwise. Ours is a state for each instance (cpp/shim.cpp), so an
// instance sounds the same however many others there are, and in whatever order they run.
#pragma once
#include <cstdlib>
#include <stdlib.h>

extern "C" int calmsynth_airwin_rand(void);
#define rand calmsynth_airwin_rand

// Five effects (ButterComp2, DeEss, DubSub, VariMu, uLawEncode) keep their hiss's counters,
// noisesourceL and noisesourceR, as static variables in their processing, one pair for every
// instance in the process; airwin/build.rs makes them this instead, the instance's own pair.
int &calmsynth_airwin_noise(int which);
