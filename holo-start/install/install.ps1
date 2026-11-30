# Holo Start: install / update (run by the parent, not by builders).
#   powershell -NoProfile -ExecutionPolicy Bypass -File install\install.ps1 [-Source <exe>] [-NoStart]
# Copies the release build to D:\apps\HoloStart\bin and registers a per-user Scheduled Task "HoloStart" that starts
# the app at logon (as the user, not elevated; not a service). Safe to re-run: it stops the running copy first,
# swaps the exe (keeping holo-start.exe.old for rollback), re-registers the task and starts it.
# If Register-ScheduledTask says "Access is denied" (logon triggers can need admin), re-run from an elevated
# PowerShell: the task still runs as the current user with limited rights.
param(
    [string]$Source = (Join-Path $PSScriptRoot '..\target\release\holo-start.exe'),
    [string]$Dest = 'D:\apps\HoloStart\bin',
    [switch]$NoStart
)
$ErrorActionPreference = 'Stop'
$TaskName = 'HoloStart'
$Exe = Join-Path $Dest 'holo-start.exe'

if (-not (Test-Path -LiteralPath $Source)) { throw "Release build not found: $Source (cargo build --release first)" }
$Source = (Resolve-Path -LiteralPath $Source).Path
$user = "$env:USERDOMAIN\$env:USERNAME"

# 1. Stop the running copy (task first, then any holo-start.exe started from $Dest).
$task = Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue
if ($task) { Stop-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue }
$procs = @(Get-Process -Name 'holo-start' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -like "$Dest\*" })
foreach ($p in $procs) {
    Write-Host "Stopping holo-start (pid $($p.Id))"
    if (-not $p.CloseMainWindow()) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }  # hidden window: no WM_CLOSE target
}
foreach ($p in $procs) {
    if (-not $p.WaitForExit(3000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; $null = $p.WaitForExit(5000) }
}

# 2. Copy: stage next to the target, then swap (keeps the previous exe as .old).
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
New-Item -ItemType Directory -Force -Path 'D:\apps\HoloStart\data' | Out-Null
$staged = "$Exe.new"
Copy-Item -LiteralPath $Source -Destination $staged -Force
if (Test-Path -LiteralPath $Exe) { Move-Item -LiteralPath $Exe -Destination "$Exe.old" -Force }
Move-Item -LiteralPath $staged -Destination $Exe -Force
$pdb = [IO.Path]::ChangeExtension($Source, '.pdb')
if (Test-Path -LiteralPath $pdb) { Copy-Item -LiteralPath $pdb -Destination $Dest -Force }
Write-Host "Installed $Exe"

# 2b. WebView2 loader for phone mirroring (R2-3): bin\webview2\WebView2Loader.dll (x64) + its BSD licence/notice.
#     The app loads it by full path only while Mirror is shown; without it Mirror reports "not available".
$wvSrc = Join-Path $PSScriptRoot 'webview2'
$wvDest = Join-Path $Dest 'webview2'
if (Test-Path -LiteralPath (Join-Path $wvSrc 'WebView2Loader.dll')) {
    New-Item -ItemType Directory -Force -Path $wvDest | Out-Null
    foreach ($f in 'WebView2Loader.dll', 'LICENSE.txt', 'NOTICE.txt') {
        $p = Join-Path $wvSrc $f
        if (Test-Path -LiteralPath $p) { Copy-Item -LiteralPath $p -Destination $wvDest -Force }
    }
    Write-Host "Installed $wvDest\WebView2Loader.dll"
} else {
    Write-Warning "install\webview2\WebView2Loader.dll missing: phone mirroring will be unavailable"
}

# 3. Per-user logon task (re-registered every time so changes here take effect).
$action = New-ScheduledTaskAction -Execute $Exe -WorkingDirectory $Dest
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew `
    -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -Priority 4
Register-ScheduledTask -TaskName $TaskName -TaskPath '\' -Action $action -Trigger $trigger -Principal $principal `
    -Settings $settings -Description 'Holo Start (Start replacement) for the signed-in user' -Force | Out-Null
Write-Host "Scheduled task '$TaskName' registered (at logon of $user)"

# 4. Start it now.
if (-not $NoStart) {
    Start-ScheduledTask -TaskName $TaskName
    Start-Sleep -Milliseconds 1500
    $running = @(Get-Process -Name 'holo-start' -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dest\*" })
    if ($running.Count -gt 0) { Write-Host "Running (pid $($running[0].Id))" } else { Write-Warning "Not running; see D:\apps\HoloStart\data\crash.log" }
}
