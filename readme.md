# CalmSynth
This is an accessible semimodular synthesizer. It is designed as a CLAP plugin and can be used in REAPER.

It is a hybrid synthesizer, which for the purposes of this readme means roughly "everything". Wavetables, FM, physical modeling, sampling, additive, and an ungodly number of effects are included. There is also a mini programming language so you can code your own modules, if you so desire.

It has its own preset format, and also imports Serum and surge XT presets. Serum2 is not supported. DX7 SysEx files are also directly loadable.

You'll need [Lightspeed](https://github.com/CalmComputers/LSCS) to use this. Once it is installed, do:
* git submodule init --update for the Airwindows stuff
* powershell ./build-clap.ps1
* cargo build --release -p calmsynth-cli for the command line, which the controller packages alongside itself
* dotnet build controller

If your Lightspeed is set up correctly then you will get an automatic install, otherwise you may have to run the LSI yourself.

The final step is to download the collection of [factory patches](https://github.com/RoryMichie/CalmSynth-Factory) if you would like them. Operation instructions are available in this repository under book/.

Good luck and have fun sound designing!