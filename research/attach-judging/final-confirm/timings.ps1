param(
    [int]$Passes = 3,
    [string]$Tag = "t1",
    [string[]]$Programs = @("measure", "versus"),
    [string[]]$Rows = @(),
    [double]$QuietBelow = 10,
    [int]$MaxWaitSeconds = 240
)
# The timing programs of the build under test, started the way its docs ask for: the built
# executable itself, which starts itself again at high priority and pinned to one fast core.
# The executables are the ones `build-checks.sh` built from clean into .\target.
#
#   pwsh -File timings.ps1 -Passes 5 -Tag t1                      measure.exe and versus.exe, five times each
#   pwsh -File timings.ps1 -Programs versus -Rows use -Tag u1    one row of one program
#   pwsh -File timings.ps1 -Programs variants,positions -Passes 1
#   pwsh -File timings.ps1 -Programs versus-order -Rows theirs-first
#   pwsh -File timings.ps1 -Programs versus-pad-16,pad-16,versus-ids-1,ids-1 -Rows use   (after relink.sh)
#
# What a run is worth depends on what else the machine did. Before every run this waits until
# three samples of the total CPU load, one second apart, are all below -QuietBelow percent (at
# most -MaxWaitSeconds), and it samples the load of every logical processor every two seconds
# while the program runs. Both go into the log: `load_before`, `load_during_mean` and
# `load_during_max` of the whole machine (the program itself is one of 24 logical processors,
# about 4 percent), and the mean per processor, where the processor the program pinned itself
# to shows as 100 and its sibling (the same core: 2n and 2n+1) should show as idle. Nothing is
# written outside .\target.
$ErrorActionPreference = "Stop"
# `pwsh -File` passes `a,b` as one string: split the lists here.
$Programs = @($Programs | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$Rows = @($Rows | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$here = $PSScriptRoot
$logs = Join-Path $here "target\logs\timings"
New-Item -ItemType Directory -Force $logs | Out-Null
$total = '\Processor(_Total)\% Processor Time'

function Exe([string]$program) {
    switch ($program) {
        "measure" { return Join-Path $here "target\attach\release\measure.exe" }
        "variants" { return Join-Path $here "target\attach\release\variants.exe" }
        "versus" { return Join-Path $here "target\versus\release\versus.exe" }
        "positions" { return Join-Path $here "target\versus\release\positions.exe" }
        # The comparison of this directory (versus-order); `-Rows theirs-first` reverses its order.
        "versus-order" { return Join-Path $here "target\release\versus-order.exe" }
        default {
            # The two comparisons as relink.sh builds them again: with every function at another
            # address (versus-pad-<bytes>, pad-<bytes>) and with other type ids (versus-ids-<n>,
            # ids-<n>). `versus-..` is the build's versus, the other one versus-order.
            if ($program -match '^versus-(pad|ids)-\d+$') { return Join-Path $here "target\$program\release\versus.exe" }
            if ($program -match '^(pad|ids)-\d+$') { return Join-Path $here "target\$program\release\versus-order.exe" }
            throw "unknown program $program"
        }
    }
}

for ($pass = 1; $pass -le $Passes; $pass++) {
    foreach ($program in $Programs) {
        $exe = Exe $program
        $waited = 0
        do {
            $samples = Get-Counter $total -SampleInterval 1 -MaxSamples 3 | ForEach-Object { $_.CounterSamples[0].CookedValue }
            $before = [math]::Round(($samples | Measure-Object -Maximum).Maximum, 1)
            $waited += 3
        } while ($before -ge $QuietBelow -and $waited -lt $MaxWaitSeconds)
        $out = Join-Path $logs "$Tag-$program-$pass.txt"
        "RUN $program rows=[$Rows] pass=$pass at $(Get-Date -Format HH:mm:ss) load_before=$before waited_s=$waited" | Set-Content $out
        $sampler = Start-Job -ScriptBlock {
            Get-Counter '\Processor(*)\% Processor Time' -SampleInterval 2 -Continuous | ForEach-Object {
                ($_.CounterSamples | ForEach-Object { "{0}={1}" -f $_.InstanceName, [int]$_.CookedValue }) -join ' '
            }
        }
        $start = Get-Date
        & $exe @Rows 2>&1 | ForEach-Object { "$_" } | Add-Content $out
        $status = $LASTEXITCODE
        $seconds = [int]((Get-Date) - $start).TotalSeconds
        Stop-Job $sampler
        $lines = @(Receive-Job $sampler)
        Remove-Job $sampler -Force
        $sums = @{}
        $totals = @()
        foreach ($line in $lines) {
            foreach ($pair in "$line".Split(' ')) {
                $name, $value = $pair.Split('=')
                if ($name -eq '_total') { $totals += [double]$value } else { $sums[$name] = [double]$sums[$name] + [double]$value }
            }
        }
        $count = [math]::Max($lines.Count, 1)
        $stats = $totals | Measure-Object -Average -Maximum
        $mean = if ($totals.Count -gt 0) { [math]::Round($stats.Average, 1) } else { -1 }
        $max = if ($totals.Count -gt 0) { [math]::Round($stats.Maximum, 1) } else { -1 }
        $each = ($sums.Keys | Sort-Object { [int]$_ } | ForEach-Object { "{0}:{1}" -f $_, [int]($sums[$_] / $count) }) -join ' '
        "DONE $program pass=$pass exit=$status seconds=$seconds load_before=$before load_during_mean=$mean load_during_max=$max samples=$($lines.Count)" | Add-Content $out
        "LOAD mean per logical processor during the run: $each" | Add-Content $out
        Write-Output "$program pass=$pass exit=$status seconds=$seconds load_before=$before load_during_mean=$mean max=$max"
    }
}
