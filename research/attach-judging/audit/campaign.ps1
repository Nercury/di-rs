param(
    [int]$Passes = 3,
    [string]$Tag = "c1",
    [string[]]$Modes = @("--sys", "--pool"),
    [string[]]$Candidates = @("lean", "components", "slot", "static"),
    [string[]]$Only = @(),
    [string]$Affinity = "FF",
    [string[]]$Extra = @()
)
# Runs the uniform audit harness of the four candidates one after another, never two at once:
# every run is a fresh process started through `cmd /c start`, at high priority, pinned to the
# fast cores (logical processors 0-7). A process that reports a slow allocator (AUDITABORT) is
# started again with another priming, up to four times.
$S = "research/attach-judging/audit"
$primings = @(48, 40, 64, 56, 36, 72, 44, 52)
$out = "$S\logs\campaign-$Tag.txt"
"START $Tag at $(Get-Date -Format HH:mm:ss)" | Set-Content $out
$n = $Candidates.Length
for ($pass = 0; $pass -lt $Passes; $pass++) {
    # rotate the order so that no candidate is always first
    $order = @(); for ($i = 0; $i -lt $n; $i++) { $order += $Candidates[($i + $pass) % $n] }
    foreach ($c in $order) {
        foreach ($mode in $Modes) {
            $exe = "$S\audit-$c\target\release\audit-$c.exe"
            for ($try = 0; $try -lt 4; $try++) {
                $priming = $primings[($pass + 3 * $try) % $primings.Length]
                "RUN pass=$pass candidate=$c mode=$mode priming=$priming try=$try affinity=$Affinity extra=$Extra at $(Get-Date -Format HH:mm:ss)" | Add-Content $out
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
