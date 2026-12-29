# CPU time, memory, handles and threads of the running Coverglow widgets (Python and Rust), over
# one minute. Only reads. Run it with both playing the same song:
#     powershell -ExecutionPolicy Bypass -File rust\tools\compare.ps1
param([int]$Seconds = 60)

function Get-Widgets {
    Get-Process Coverglow, Coverglow-Rust -ErrorAction SilentlyContinue | ForEach-Object {
        $kind = if ($_.Path -like '*\rust*') { 'Rust' } else { 'Python' }
        [pscustomobject]@{ Id = $_.Id; Kind = $kind; Cpu = $_.CPU; Memory = $_.PrivateMemorySize64
                           Handles = $_.HandleCount; Threads = $_.Threads.Count }
    }
}

$before = @(Get-Widgets)
if (-not $before) { 'No Coverglow is running.'; exit }
Start-Sleep -Seconds $Seconds
$after = @(Get-Widgets)
# the Python exe is two processes: a launcher and the app
$after | Group-Object Kind | ForEach-Object {
    $ids = $_.Group.Id
    $start = ($before | Where-Object { $_.Id -in $ids } | Measure-Object Cpu -Sum).Sum
    $sum = { param($name) ($_.Group | Measure-Object $name -Sum).Sum }
    [pscustomobject]@{
        App         = $_.Name
        'CPU %'     = [math]::Round(100 * ((& $sum Cpu) - $start) / $Seconds, 2)
        'Memory MB' = [math]::Round((& $sum Memory) / 1MB, 1)
        Handles     = & $sum Handles
        Threads     = & $sum Threads
    }
} | Format-Table -AutoSize
