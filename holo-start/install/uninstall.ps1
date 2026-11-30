# Holo Start: uninstall (run by the parent).
#   powershell -NoProfile -ExecutionPolicy Bypass -File install\uninstall.ps1 [-RemoveFiles]
# Stops the app and removes the "HoloStart" Scheduled Task. Nothing else is restored or changed: Windows' own Start
# stays blocked (its deny-execute ACLs are not ours to undo), the top-bar/dock mods are untouched, and
# D:\apps\HoloStart (bin + data: pins, crash.log) is kept unless -RemoveFiles is given (that removes bin only).
param([switch]$RemoveFiles, [string]$Dest = 'D:\apps\HoloStart\bin')
$ErrorActionPreference = 'Stop'
$TaskName = 'HoloStart'

$task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if ($task) { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue }

$procs = @(Get-Process -Name 'holo-start' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like "$Dest\*" })
foreach ($p in $procs) { if (-not $p.CloseMainWindow()) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } }  # hidden window: kill
foreach ($p in $procs) {
    if (-not $p.WaitForExit(3000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $null = $p.WaitForExit(5000) }
}

if ($task) {
    Unregister-ScheduledTask -TaskName $TaskName -Confirm:$false
    Write-Host "Scheduled task '$TaskName' removed"
} else {
    Write-Host "Scheduled task '$TaskName' was not registered"
}

if ($RemoveFiles -and (Test-Path -LiteralPath $Dest)) {
    Remove-Item -LiteralPath $Dest -Recurse -Force
    Write-Host "Removed $Dest (data folder kept)"
}
