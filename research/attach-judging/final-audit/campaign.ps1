param(
    [int]$Passes = 3,
    [string]$Tag = "q1",
    [string[]]$Modes = @("--sys", "--pool"),
    [string[]]$Candidates = @("attach", "slot", "static", "components", "lean"),
    [string[]]$Only = @(),
    [string]$Affinity = "80",
    [string[]]$Extra = @(),
    [switch]$Build
)
# The timing campaign of the final audit: the uniform harness of the earlier audit
# (..\audit\common\common.rs) on the consolidated build (research\attach, adapter in .\harness)
# and, in the same session, on the four candidates through their unchanged adapters
# (..\audit\audit-*), so that the new numbers sit beside comparable ones.
#
#   pwsh -File campaign.ps1 -Build          builds the five harness binaries (release), then runs
#   pwsh -File campaign.ps1 -Tag q2         runs again; the log is target\logs\campaign-q2.txt
#   python ..\audit\parse_campaign.py ...   does not know the candidate "attach"; use tabulate.py
#
# Every run is a fresh process started through `cmd /c start`, at high priority and pinned
# (default: logical processor 7, one of the fast cores; `-Affinity C0 -Extra --spin` is what the
# earlier audit used when the machine was shared). Never two at once. A process that reports a
# slow allocator (AUDITABORT) is started again with another priming, up to four times. The total
# CPU load of the machine is sampled before every run and written to the log as LOAD: a run that
# started on a busy machine is to be read with suspicion.
#
# Nothing is written outside .\target.
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$target = Join-Path $here "target"
$logs = Join-Path $target "logs"
New-Item -ItemType Directory -Force $logs | Out-Null

function Exe([string]$candidate) {
    if ($candidate -eq "attach") { return Join-Path $target "release\audit-attach.exe" }
    return Join-Path $target "audit-$candidate\release\audit-$candidate.exe"
}

if ($Build) {
    Push-Location $here
    cargo +stable build --release -p audit-attach
    foreach ($c in @("slot", "static", "components", "lean")) {
        cargo +stable build --release --locked --manifest-path "..\audit\audit-$c\Cargo.toml" --target-dir "target\audit-$c" --bin "audit-$c"
    }
    Pop-Location
}

$primings = @(48, 40, 64, 56, 36, 72, 44, 52)
$out = Join-Path $logs "campaign-$Tag.txt"
"START $Tag at $(Get-Date -Format HH:mm:ss) affinity=$Affinity extra=$Extra" | Set-Content $out
$n = $Candidates.Length
for ($pass = 0; $pass -lt $Passes; $pass++) {
    # rotate the order so that no candidate is always first
    $order = @(); for ($i = 0; $i -lt $n; $i++) { $order += $Candidates[($i + $pass) % $n] }
    foreach ($c in $order) {
        foreach ($mode in $Modes) {
            $exe = Exe $c
            for ($try = 0; $try -lt 4; $try++) {
                $priming = $primings[($pass + 3 * $try) % $primings.Length]
                $load = [math]::Round((Get-Counter '\Processor(_Total)\% Processor Time' -SampleInterval 1 -MaxSamples 1).CounterSamples[0].CookedValue, 1)
                "RUN pass=$pass candidate=$c mode=$mode priming=$priming try=$try affinity=$Affinity extra=$Extra at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
                "LOAD pass=$pass candidate=$c mode=$mode cpu_total_percent=$load" | Add-Content $out
                $aborted = $false
                cmd /c start "" /b /wait /high /affinity $Affinity $exe $mode --priming $priming @Extra @Only | ForEach-Object {
                    $_ | Add-Content $out
                    if ($_ -like "AUDITABORT*") { $aborted = $true }
                }
                if (-not $aborted) { break }
            }
        }
    }
}
"DONE at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
