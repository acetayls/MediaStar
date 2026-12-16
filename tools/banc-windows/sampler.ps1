# Relevé système du banc Windows : une ligne JSON par échantillon (environ une par seconde).
#
#   pwsh -NoProfile -File sampler.ps1 -RootPid <pid du lecteur>
#
# Pour chaque échantillon :
#   t      : horloge monotone (secondes)
#   gpu    : { "<nom>": { "<type de moteur>": % } } pour le lecteur (lui et ses enfants) et dwm.exe,
#            compteurs « GPU Engine(*)\Utilization Percentage » (ceux du Gestionnaire des tâches)
#   total  : { "<type de moteur>": % } somme de tous les processus
#   cpu    : { "<nom>": secondes de CPU cumulées } pour les mêmes processus
param(
    [int]$RootPid = 0
)
$ErrorActionPreference = 'SilentlyContinue'
$clock = [System.Diagnostics.Stopwatch]::StartNew()

function Get-Descendants($all, [int]$root) {
    if ($root -le 0) { return @() }
    $found = @($root)
    $queue = @($root)
    while ($queue.Count -gt 0) {
        $p = $queue[0]
        $queue = $queue[1..($queue.Count)]
        foreach ($c in ($all | Where-Object { $_.ParentProcessId -eq $p })) {
            if ($found -notcontains $c.ProcessId) { $found += $c.ProcessId; $queue += $c.ProcessId }
        }
    }
    return $found
}

while ($true) {
    # Win32_Process : temps CPU lisible même pour dwm.exe (processus protégé).
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, KernelModeTime, UserModeTime)
    $app = @(Get-Descendants $all $RootPid)
    $dwm = @($all | Where-Object { $_.Name -eq 'dwm.exe' } | ForEach-Object { $_.ProcessId })
    $samples = (Get-Counter '\GPU Engine(*)\Utilization Percentage').CounterSamples
    $gpu = @{ app = @{}; dwm = @{} }
    $total = @{}
    foreach ($s in $samples) {
        if ($s.InstanceName -notmatch '^pid_(\d+)_.*_engtype_(.+)$') { continue }
        $procId = [int]$Matches[1]
        $type = $Matches[2].ToLower()
        $total[$type] = [double]$total[$type] + $s.CookedValue
        $slot = if ($app -contains $procId) { 'app' } elseif ($dwm -contains $procId) { 'dwm' } else { $null }
        if ($slot) { $gpu[$slot][$type] = [double]$gpu[$slot][$type] + $s.CookedValue }
    }
    $cpu = @{ app = 0.0; dwm = 0.0 }
    foreach ($p in $all) {
        $sec = ([double]$p.KernelModeTime + [double]$p.UserModeTime) / 1e7
        if ($app -contains $p.ProcessId) { $cpu.app += $sec }
        elseif ($dwm -contains $p.ProcessId) { $cpu.dwm += $sec }
    }
    [pscustomobject]@{
        t = $clock.Elapsed.TotalSeconds; gpu = $gpu; total = $total; cpu = $cpu
    } | ConvertTo-Json -Compress -Depth 4
    [Console]::Out.Flush()
}
