param(
    [int]$Passes = 3,
    [string]$Tag = "a1",
    [string[]]$Modes = @("--sys", "--pool"),
    [string[]]$Layouts = @("plain", "pad16", "pad40"),
    [string[]]$Builds = @("crate", "research"),
    [string[]]$Only = @(),
    [string]$Affinity = "80",
    [int]$Sibling = -1,
    [string[]]$Extra = @(),
    [double]$QuietBelow = 12,
    [int]$MaxWaitSeconds = 180,
    [switch]$Build
)
# The timing campaign of the crate audit: the uniform harness of the earlier audits
# (..\audit\common\common.rs) on two builds in one session,
#
#   crate      the `di` crate at the repository root, through the adapter .\harness
#   research   research\attach, through its unchanged adapter ..\final-audit\harness
#
# each linked in several layouts, because the earlier audits saw one source give times that
# differ by nanoseconds between two link layouts:
#
#   plain      the default
#   pad<N>     RUSTFLAGS=-C link-arg=/FUNCTIONPADMIN:<N>, which moves every function
#
#   pwsh -File campaign.ps1 -Build -Passes 3 -Tag a1     builds the six executables, then runs
#   python tools\compare.py target\logs\campaign-a1.txt --max-load 30
#
# The numbers the audit reports: -Passes 3 -Tag q1 -Affinity 2 -Sibling 0 -QuietBelow 15
# -MaxWaitSeconds 60 (processor 1: its core was the quietest of the fast ones while other work
# ran on the machine), read once as they are and once with --max-load 25 --max-sibling 5.
#
# Every run is a fresh process started through `cmd /c start`, at high priority and pinned to one
# logical processor: -Affinity is the mask in hexadecimal (default 80, processor 7, one of the
# fast cores; `-Affinity C0 -Extra --spin` pins to both processors of that core and keeps the
# other one busy with a pause loop, which makes every time about half as long again). Never two
# at once. The order of the executables rotates from pass to pass.
#
# What a run is worth depends on what else the machine did, so the log says it:
#   LOAD     the total CPU load sampled before the run; the script first waits until it is below
#            -QuietBelow percent, at most -MaxWaitSeconds.
#   DURING   the mean and the maximum of the total load while the program ran, sampled every two
#            seconds (the pinned program itself is one of 24 logical processors, about 4
#            percent), and with -Sibling N the same for logical processor N: the other processor
#            of the core the program is pinned to, which should be idle (2n and 2n+1 share a
#            core).
# A process that reports a slow allocator (AUDITABORT) is started again with another priming, up
# to four times.
#
# Nothing is written outside .\target; nothing is built outside it either (the research adapter
# is built with --locked into .\target\harness).
$ErrorActionPreference = "Stop"
$Modes = @($Modes | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Layouts = @($Layouts | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Builds = @($Builds | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Extra = @($Extra | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$here = $PSScriptRoot
$logs = Join-Path $here "target\logs"
New-Item -ItemType Directory -Force $logs | Out-Null
$counter = '\Processor(_Total)\% Processor Time'

function Exe([string]$which, [string]$layout) {
    $name = if ($which -eq "crate") { "audit-crate.exe" } else { "audit-attach.exe" }
    return Join-Path $here "target\harness\$which-$layout\release\$name"
}

if ($Build) {
    Push-Location $here
    foreach ($layout in $Layouts) {
        $env:RUSTFLAGS = if ($layout -match '^pad(\d+)$') { "-C link-arg=/FUNCTIONPADMIN:$($Matches[1])" } else { "" }
        cargo +stable build --release -p audit-crate --target-dir "target\harness\crate-$layout"
        cargo +stable build --release --locked --manifest-path "..\final-audit\Cargo.toml" -p audit-attach --target-dir "target\harness\research-$layout"
    }
    Remove-Item Env:\RUSTFLAGS
    Pop-Location
}

$sides = @()
foreach ($layout in $Layouts) { foreach ($which in $Builds) { $sides += , @($which, $layout) } }
foreach ($side in $sides) {
    if (-not (Test-Path (Exe $side[0] $side[1]))) { throw "missing $(Exe $side[0] $side[1]): run with -Build" }
}

$primings = @(48, 40, 64, 56, 36, 72, 44, 52)
$out = Join-Path $logs "campaign-$Tag.txt"
"START $Tag at $(Get-Date -Format HH:mm:ss) affinity=$Affinity sibling=$Sibling extra=$Extra passes=$Passes" | Set-Content $out
$n = $sides.Length
for ($pass = 0; $pass -lt $Passes; $pass++) {
    # rotate the order so that no executable is always first
    $order = @(); for ($i = 0; $i -lt $n; $i++) { $order += , $sides[($i + $pass) % $n] }
    foreach ($side in $order) {
        $which = $side[0]; $layout = $side[1]
        $exe = Exe $which $layout
        foreach ($mode in $Modes) {
            for ($try = 0; $try -lt 4; $try++) {
                $priming = $primings[($pass + 3 * $try) % $primings.Length]
                $waited = 0
                do {
                    $samples = Get-Counter $counter -SampleInterval 1 -MaxSamples 2 | ForEach-Object { $_.CounterSamples[0].CookedValue }
                    $load = [math]::Round(($samples | Measure-Object -Maximum).Maximum, 1)
                    $waited += 2
                } while ($load -ge $QuietBelow -and $waited -lt $MaxWaitSeconds)
                "RUN pass=$pass build=$which layout=$layout mode=$mode priming=$priming try=$try affinity=$Affinity waited_s=$waited at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
                "LOAD pass=$pass build=$which layout=$layout mode=$mode cpu_total_percent=$load" | Add-Content $out
                $sampler = Start-Job -ArgumentList $Sibling -ScriptBlock {
                    param($sibling)
                    $paths = @('\Processor(_Total)\% Processor Time')
                    if ($sibling -ge 0) { $paths += "\Processor($sibling)\% Processor Time" }
                    Get-Counter $paths -SampleInterval 2 -Continuous | ForEach-Object {
                        ($_.CounterSamples | ForEach-Object { $_.CookedValue.ToString('F1', [cultureinfo]::InvariantCulture) }) -join ' '
                    }
                }
                $aborted = $false
                cmd /c start "" /b /wait /high /affinity $Affinity $exe $mode --priming $priming @Extra @Only | ForEach-Object {
                    $_ | Add-Content $out
                    if ($_ -like "AUDITABORT*") { $aborted = $true }
                }
                Stop-Job $sampler
                $during = @(Receive-Job $sampler)
                Remove-Job $sampler -Force
                if ($during.Length -gt 0) {
                    $totals = $during | ForEach-Object { [double]::Parse(($_ -split ' ')[0], [cultureinfo]::InvariantCulture) } | Measure-Object -Average -Maximum
                    $line = "DURING pass=$pass build=$which layout=$layout mode=$mode samples=$($during.Length) cpu_total_mean=$([math]::Round($totals.Average, 1)) cpu_total_max=$([math]::Round($totals.Maximum, 1))"
                    if ($Sibling -ge 0) {
                        $siblings = $during | ForEach-Object { [double]::Parse(($_ -split ' ')[1], [cultureinfo]::InvariantCulture) } | Measure-Object -Average -Maximum
                        $line += " sibling_mean=$([math]::Round($siblings.Average, 1)) sibling_max=$([math]::Round($siblings.Maximum, 1))"
                    }
                    $line | Add-Content $out
                }
                if (-not $aborted) { break }
            }
        }
        Write-Output "pass=$pass $which-$layout done at $(Get-Date -Format HH:mm:ss)"
    }
}
"DONE at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
