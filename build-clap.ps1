# Builds the plugin and puts it in .\build as CalmSynth.clap, for a host that looks there.
# REAPER holds the file open while the plugin is loaded, and often after the last instance is
# gone, until REAPER itself is closed; so close REAPER before building again.
$ErrorActionPreference = "Stop"
cargo build --release -p calmsynth-plugin
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$folder = Join-Path $PSScriptRoot "build"
New-Item -ItemType Directory -Force $folder | Out-Null
try {
    Copy-Item (Join-Path $PSScriptRoot "target\release\calmsynth_plugin.dll") (Join-Path $folder "CalmSynth.clap") -Force
} catch {
    Write-Output "Built, but could not replace build\CalmSynth.clap: something holds it open. Close REAPER and run this again."
    exit 1
}
Write-Output "Built $(Join-Path $folder 'CalmSynth.clap')."
