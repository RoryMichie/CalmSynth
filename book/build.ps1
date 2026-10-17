# Builds the book: the command line it reads the modules from, the generated pages, then mdbook.
# -Publish mirrors the built book into the website's books/calmsynth, to be committed there.
param([switch]$Publish)
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

cargo build --release -p calmsynth-cli
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python generate.py
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
mdbook build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if ($Publish) {
    $site = Join-Path $PSScriptRoot "..\..\..\website\books\calmsynth"
    robocopy build $site /MIR /NFL /NDL /NJH /NJS /NP | Out-Null
    # Robocopy's codes below 8 are success.
    if ($LASTEXITCODE -ge 8) { exit $LASTEXITCODE }
    Write-Output "Published to $((Resolve-Path $site).Path)."
}
exit 0
