# Round 1 (windows-misc): installs edge-fullscreen-zoom 1.3, tray-bridge 1.13 and parallax-wallpaper-idle 0.9.2.2.
# Run elevated. Each step is independent, has its own full HKLM\SOFTWARE\Windhawk backup and its own result line;
# a failing step does not stop the others. Pick steps with -Only, e.g. -Only zoom  or  -Only bridge,parallax.
# No Explorer kill, no service restart: Windhawk reloads in-process mods in place when LibraryFileName changes.
# Only the parallax tool process (windhawk.exe -tool-mod local@parallax-wallpaper-idle) is restarted.
# Undo a step: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-<mod>-round1.reg (then, for parallax,
# restart its tool process the same way this script does).
param([string[]]$Only = @('zoom', 'bridge', 'parallax'))
$s = $PSScriptRoot
$out = "$s\install-misc-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
$base = 'SOFTWARE\Windhawk\Engine\Mods'
$hklm = [Microsoft.Win32.Registry]::LocalMachine
$Only = @($Only | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim().ToLower() } | Where-Object { $_ })
$bad = @($Only | Where-Object { $_ -notin 'zoom', 'bridge', 'parallax' })
if ($bad.Count) { "ERROR: unknown -Only value(s): $($bad -join ', ') (use zoom, bridge, parallax)" | Out-File $out; exit 1 }

function Backup($name) {
  $file = "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-$name-round1.reg"
  reg export "HKLM\SOFTWARE\Windhawk" $file /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
}

# Copies DLLs (only if absent: an installed serial is locked) and source, then points the mod at the new DLL.
function InstallMod($id, $ver, $serial, [string[]]$archs) {
  $dll = "$($id)_$($ver)_$serial.dll"
  foreach ($a in $archs) {
    $from = "$s\build\$a\$dll"
    if (-not (Test-Path $from)) { throw "missing $from (run its build script)" }
    $to = "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll"
    if (-not (Test-Path $to)) { Copy-Item $from $to -Force -ErrorAction Stop }
    if (-not (Test-Path $to)) { throw "copy to $to failed" }
  }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force -ErrorAction Stop
  $key = $hklm.OpenSubKey("$base\$id", $true)
  if (-not $key) { throw "$id is not installed" }
  $key.SetValue('LibraryFileName', $dll, 'String')
  $key.SetValue('Version', $ver, 'String')
  $key.SetValue('SettingsChangeTime', [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds(), 'DWord')
  $key.Close()
  return $dll
}

function SetSetting($id, $name, $value) {
  $k = $hklm.CreateSubKey("$base\$id\Settings")
  $k.SetValue($name, $value, 'DWord')
  $k.Close()
}

# ---- edge-fullscreen-zoom 1.3 (msedge.exe, 64-bit): shared open/close curves, enterMs 260 / leaveMs 160 ----
if ($Only -contains 'zoom') {
  try {
    Backup 'edge-fullscreen-zoom'
    $id = 'local@edge-fullscreen-zoom'
    # The new settings first (1.2's single "duration" is no longer read and is left as is).
    SetSetting $id 'enterMs' 260
    SetSetting $id 'leaveMs' 160
    $dll = InstallMod $id '1.3' '500004' @('64')
    $log.Add("zoom: ok, $dll")
  } catch { $log.Add("zoom: ERROR $($_.Exception.Message)") }
}

# ---- tray-bridge 1.13 (explorer.exe, 64-bit): per-event log lines only with verboseLog=1 ----
if ($Only -contains 'bridge') {
  try {
    Backup 'tray-bridge'
    $id = 'local@tray-bridge'
    SetSetting $id 'verboseLog' 0
    $dll = InstallMod $id '1.13' '500014' @('64')
    $log.Add("bridge: ok, $dll (LoggingEnabled left as is; settings-round1 turns it off)")
  } catch { $log.Add("bridge: ERROR $($_.Exception.Message)") }
}

# ---- parallax-wallpaper-idle 0.9.2.2 (tool mod, 32 and 64-bit): settling 750/850 -> 450 ms ----
if ($Only -contains 'parallax') {
  try {
    Backup 'parallax-wallpaper-idle'
    $id = 'local@parallax-wallpaper-idle'
    # The user's preset is "depth" (now 450 ms in code). The manual values are unused while manualMotion=0; keep them
    # consistent with the new default only where they still hold the old default.
    $k = $hklm.OpenSubKey("$base\$id\Settings", $true)
    if ($k) {
      foreach ($n in 'responseMs', 'monitors[0].responseMs') { if ($k.GetValue($n) -eq 750) { $k.SetValue($n, 450, 'DWord') } }
      $k.Close()
    }
    $dll = InstallMod $id '0.9.2.2' '800002' @('32', '64')
    # Restart only this tool process, unelevated as the signed-in user (one-shot task, like install-osd-levels.ps1).
    function ToolProcs($name) {
      @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match ('-tool-mod\s+"?' + [regex]::Escape($name) + '"?\s*$') })
    }
    $old = ToolProcs $id
    foreach ($p in $old) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
    if (@($old | Where-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }).Count) { throw "old parallax process did not stop" }
    Start-Sleep -Seconds 2
    if ((ToolProcs $id).Count -eq 0) {
      $user = (Get-CimInstance Win32_ComputerSystem).UserName
      $task = 'WindhawkParallaxIdleLaunch'
      Register-ScheduledTask -TaskName $task -Force `
        -Action (New-ScheduledTaskAction -Execute 'C:\Program Files\Windhawk\windhawk.exe' -Argument "-tool-mod `"$id`"") `
        -Principal (New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited) | Out-Null
      Start-ScheduledTask -TaskName $task
      Start-Sleep -Seconds 3
      Unregister-ScheduledTask -TaskName $task -Confirm:$false
    }
    $log.Add("parallax: ok, $dll; tool stopped $($old.Count), running now $((ToolProcs $id).Count)")
  } catch { $log.Add("parallax: ERROR $($_.Exception.Message)") }
}

$log | Out-File $out
$log
