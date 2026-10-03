CalmSynth Alpha
User Manual

Last updated 2026-10-03 by Rory A. Michie

# 1. Introduction
Note to sighted users: unfortunately, it is not usable from a GUI. I am blind and unable to add this functionality, and I figure you have other similar options if you want a plugin like this anyway. For free alternatives, you can try Surge XT, VCVRack (likely the closest relative to CalmSynth) and Vital for a modern serum-like.
CalmSynth is a screen-reader-friendly modular synthesizer, in the manner of PhasePlant or Eurorack.
It is a powerful synth in its own right, with lots of modern oscillators, filters and effects to choose from, packaged with a bespoke accessible interface that helps you stay in flow. No more losing your spot in the UI because you went to play the VMK!
Some of its standout offerings include a sampler, wavetable editor, MSEG, and infinite modulation possibilities. Any parameter is modulatable. There is no concept of an LFO because you simply use any oscillator you want. This is how a synth really works at the lowest level, and to be clear it's technology the sighted have had access to for decades in a DAW. Modular architectures have been around since the sixties, if we're talking about physical examples.

## 1.1. Feature Lists
<module list>
<others>

# 2. Getting Started
By this point, you should have installed the CalmSynth controller in Lightspeed. CalmSynth.clap should be placed wherever you store your CLAP plugins, which on Windows is here by default:

C:\Program Files\Common Files\CLAP

This chapter will explain the basics of the user interface. If you are not familiar with modular synths, don't worry - the next one includes a small tutorial.

Once you open the Calmsynth controller, instances of the plugin will connect to it automatically. If you accidentally close it or open instances before the controller is active, fear not: Calmsynth instances are rather hardy, and will repeatedly try connecting until they find a controller. If their connection is severed, they will go back to retrying.

Note that you can use Calmsynth without a controller connected, but it's not usually recommended. If you need to play live or use a project and you don't have Lightspeed, then automation and such will still function properly.

Pressing tab moves between instances, and pressing f3 renames an instance. Use control+s to save a patch, control+o to load one, and control+r to render the patch as a wav file.

Your modules are in a tree view. Each module has a spot on the root level.

Pressing the right arrow opens up a module, and shows its parameters and ports. Some modules also have submodules, so pressing right arrow opens them up.

If you hear a bracketed number after something, it means there are items inside. Press right arrow to access them.

Pressing alt space on a module or parameter reads its description. Pressing enter on a parameter allows you to change its value precisely. Pressing control+up or down arrow allows you to nudge a parameter's value.

IF a port or parameter has a bracketed number, it means something is connected to it. The tree of modules is effectively endless because you can press right arrow to jump "through" a conection.

To sever a connection or delete a module, press delete. The graph will be reconstituted automatically for you.

For example: you have osc>filter>voice sum. We therefore have a transitive edge between osc and voice sum; deleting filter will directly connect osc to voice sum, so osc is not lonely.

To create a new connection, hold down shift on the starting port. Then navigate, using multiletter nav or with the arrow keys, to the target point, and release shift.

If it is a direct audio connection (voltage), you will immediately hear the numbre of connections to the input port increase by 1. Or, if the input port is a parameter, you will be placed in a dialog box where you can set the depth of the modulation.

If you want to modify the depth of modulations later, you can press enter on a connection.

There are a few ways to insert new modules, each serving slightly different functions. They are accessible from the command palette or with shortcuts:
* Insert Before (control+b) is used when the cursor is on an input port i. Connections to i are rerouted through the new module.
* Insert Between (control+t) is similar, but is used on a connection rather than a whole input port. The sister connections will be unaffected.
* Insert Beside (control+e) is used to create sister modules. Place your cursor on a module m; the connections running to m's ports will be duplicated on the ports of the new module.
* Insert Free (control+f) creates a module with no connections at all. It often initializes them with different starting settings, like giving oscillators frequencies and turning off their keytracking - preparing them to be used to modulate other things, rather than output as sound.

Finally, f2 renames a module.
