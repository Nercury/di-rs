param(
    [int]$Passes = 4,
    [string]$Tag = "c1",
    [string[]]$Modes = @("--sys", "--pool"),
    [string[]]$Sides = @("after", "before", "components"),
    [string[]]$Only = @(),
    [string]$Affinity = "80",
    [double]$QuietBelow = 15,
    [int]$MaxWaitSeconds = 120,
    [switch]$Build
)
# The uniform harness of the audit (..\audit\common\common.rs, adapter ..\final-audit\harness),
# run the way ..\final-audit\campaign.ps1 runs it, on three executables in one session:
#
#   after       the adapter built now against the build under test (-Build puts it in .\target\audit)
#   before      the same adapter as the auditor built it before the fixes were made:
#               ..\final-audit\target\layout-1-attach\release\audit-attach.exe. It cannot be built
#               again (the sources it was built from are gone); the side is skipped if the file is.
#   components  the adapter of attach-components (-Build puts it in .\target\audit-components)
#
# `after` against `before` shows whether the fixes changed a timing; `after` against `components`
# is the comparison the use-time target was set on, by a harness that is not the build's own.
# Every run is a fresh process started through `cmd /c start`, at high priority and pinned to one
# logical processor (default 7, one of the fast cores). Before every run the script waits until
# the total CPU load is below -QuietBelow percent (at most -MaxWaitSeconds) and writes what it
# then sampled as a LOAD line. The log of each side is .\target\logs\campaign-<tag>-<side>.txt, in
# the format ..\final-audit\tabulate.py reads:
#
#   pwsh -File campaign.ps1 -Build -Passes 4 -Tag c1
#   python ..\final-audit\tabulate.py target\logs\campaign-c1-after.txt --max-load 30
$ErrorActionPreference = "Stop"
$Sides = @($Sides | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Modes = @($Modes | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$here = $PSScriptRoot
$logs = Join-Path $here "target\logs"
New-Item -ItemType Directory -Force $logs | Out-Null
$counter = '\Processor(_Total)\% Processor Time'

if ($Build) {
    Push-Location $here
    cargo +stable build --release --locked --manifest-path "..\final-audit\Cargo.toml" -p audit-attach --target-dir "target\audit"
    cargo +stable build --release --locked --manifest-path "..\audit\audit-components\Cargo.toml" --target-dir "target\audit-components" --bin audit-components
    Pop-Location
}

$exes = @{
    after      = Join-Path $here "target\audit\release\audit-attach.exe"
    before     = Join-Path $here "..\final-audit\target\layout-1-attach\release\audit-attach.exe"
    components = Join-Path $here "target\audit-components\release\audit-components.exe"
}
$Sides = @($Sides | Where-Object {
        if (Test-Path $exes[$_]) { $true } else { Write-Output "side $_ is skipped: $($exes[$_]) is missing"; $false }
    })
foreach ($side in $Sides) {
    "START $Tag side=$side at $(Get-Date -Format HH:mm:ss) affinity=$Affinity" | Set-Content (Join-Path $logs "campaign-$Tag-$side.txt")
}

$primings = @(48, 40, 64, 56, 36, 72, 44, 52)
$n = $Sides.Length
for ($pass = 0; $pass -lt $Passes; $pass++) {
    # rotate the order so that no side is always first
    $order = @(); for ($i = 0; $i -lt $n; $i++) { $order += $Sides[($i + $pass) % $n] }
    foreach ($side in $order) {
        $out = Join-Path $logs "campaign-$Tag-$side.txt"
        foreach ($mode in $Modes) {
            for ($try = 0; $try -lt 4; $try++) {
                $priming = $primings[($pass + 3 * $try) % $primings.Length]
                $waited = 0
                do {
                    $samples = Get-Counter $counter -SampleInterval 1 -MaxSamples 2 | ForEach-Object { $_.CounterSamples[0].CookedValue }
                    $load = [math]::Round(($samples | Measure-Object -Maximum).Maximum, 1)
                    $waited += 2
                } while ($load -ge $QuietBelow -and $waited -lt $MaxWaitSeconds)
                "RUN pass=$pass candidate=$side mode=$mode priming=$priming try=$try affinity=$Affinity waited_s=$waited at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
                "LOAD pass=$pass candidate=$side mode=$mode cpu_total_percent=$load" | Add-Content $out
                $aborted = $false
                cmd /c start "" /b /wait /high /affinity $Affinity $exes[$side] $mode --priming $priming @Only | ForEach-Object {
                    $_ | Add-Content $out
                    if ($_ -like "AUDITABORT*") { $aborted = $true }
                }
                if (-not $aborted) { break }
            }
        }
        Write-Output "pass=$pass side=$side done at $(Get-Date -Format HH:mm:ss)"
    }
}
foreach ($side in $Sides) { "DONE at $(Get-Date -Format HH:mm:ss)" | Add-Content (Join-Path $logs "campaign-$Tag-$side.txt") }
