param(
    [int]$Count = 3,
    [string]$Tag = "l1",
    [string[]]$Candidates = @("attach", "components"),
    [string[]]$Modes = @("--sys", "--pool"),
    [string]$Affinity = "80",
    [string[]]$Only = @("floor", "floor-use", "m2", "m4", "plain", "plain-resize", "di-resize", "plain-render", "di-render", "plain-use", "di-use")
)
# The same harness binaries linked at other addresses: how far a timing moves when nothing in
# the source changes. The build under test reports that this alone moved single rows by 10 to
# 17% (research\attach\measure\src\bin\layouts.rs); this script takes the same kind of draw
# for the uniform harness, for the new build and for one candidate next to it.
#
# Each binary is built $Count more times, with RUSTFLAGS=--cfg layout_<n>. No code reads that
# name: it changes the hash in every symbol name and with it the order in which the linker
# places the functions. Every layout is then run once per allocator mode, pinned like
# campaign.ps1 does, and the lines go to target\logs\layouts-<tag>.txt, where tabulate.py reads
# them like a campaign (the candidate name carries the layout: `attach` stays `attach`, so the
# range column shows the spread over layouts).
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$target = Join-Path $here "target"
$logs = Join-Path $target "logs"
New-Item -ItemType Directory -Force $logs | Out-Null
$out = Join-Path $logs "layouts-$Tag.txt"
"START layouts $Tag at $(Get-Date -Format HH:mm:ss) affinity=$Affinity" | Set-Content $out

Push-Location $here
$exes = @()
for ($layout = 1; $layout -le $Count; $layout++) {
    $env:RUSTFLAGS = "--cfg layout_$layout"
    foreach ($c in $Candidates) {
        $dir = "target\layout-$layout-$c"
        if ($c -eq "attach") {
            cargo +stable build --release -p audit-attach --target-dir $dir 2>&1 | Out-Null
            $exes += , @($c, $layout, (Join-Path $here "$dir\release\audit-attach.exe"))
        } else {
            cargo +stable build --release --locked --manifest-path "..\audit\audit-$c\Cargo.toml" --target-dir $dir --bin "audit-$c" 2>&1 | Out-Null
            $exes += , @($c, $layout, (Join-Path $here "$dir\release\audit-$c.exe"))
        }
    }
}
Remove-Item Env:RUSTFLAGS
Pop-Location

foreach ($entry in $exes) {
    $c, $layout, $exe = $entry
    foreach ($mode in $Modes) {
        $load = [math]::Round((Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 1 -MaxSamples 1).CounterSamples[0].CookedValue, 1)
        "RUN layout=$layout candidate=$c mode=$mode at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
        "LOAD layout=$layout candidate=$c mode=$mode cpu_total_percent=$load" | Add-Content $out
        cmd /c start "" /b /wait /high /affinity $Affinity $exe $mode --priming 48 @Only | ForEach-Object { $_ | Add-Content $out }
    }
}
"DONE at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
