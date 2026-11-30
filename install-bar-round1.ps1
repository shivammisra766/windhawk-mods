# Polish round 1: top bar 4.13 (300053). Run elevated. Installs the bar only (both architectures: windhawk.exe is
# 32-bit, so the tool process loads Mods\32), then restarts ONLY the bar's tool process, unelevated, through a
# one-shot scheduled task. No Explorer restart, no Windhawk service restart.
# The bar build also carries the island, alerts/media and panels.inc work of this round: build it once, after
# every bar unit is done (build-bar.ps1, full build), then run this.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-bar-round1.reg, then restart the bar the
# same way (the 4.12 DLL stays in Engine\Mods\32|64).
$s = $PSScriptRoot
$out = "$s\install-bar-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  $ErrorActionPreference = 'Stop'
  $id = 'local@top-bar'; $ver = '4.13'; $serial = '300053'; $dll = "$($id)_$($ver)_$serial.dll"
  foreach ($a in '32', '64') { if (-not (Test-Path "$s\build\$a\$dll")) { throw "missing build\${a}\${dll} (run build-bar.ps1 first)" } }

  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-bar-round1.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $log.Add("backup: windhawk-hklm-before-bar-round1.reg")

  $base = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path $base)) { throw "$base not found" }
  $log.Add("was: $((Get-ItemProperty $base).LibraryFileName)")
  foreach ($a in '32', '64') { Copy-Item "$s\build\$a\$dll" "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll" -Force }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $base -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $base -Name Version -Value $ver -Type String
  Set-ItemProperty $base -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")

  # Restart only the bar's tool process, as the logged-on user (an elevated bar refuses drops from normal apps).
  $bar = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match '-tool-mod\s+"?local@top-bar"?\s*$' })
  foreach ($p in $bar) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  $user = (Get-CimInstance Win32_ComputerSystem).UserName
  $task = 'WindhawkTopBarLaunch'
  Register-ScheduledTask -TaskName $task -Force `
    -Action (New-ScheduledTaskAction -Execute 'C:\Program Files\Windhawk\windhawk.exe' -Argument '-tool-mod "local@top-bar"') `
    -Principal (New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited) | Out-Null
  Start-ScheduledTask -TaskName $task
  Start-Sleep -Seconds 3
  Unregister-ScheduledTask -TaskName $task -Confirm:$false
  $now2 = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'local@top-bar' })
  $log.Add("bar: stopped $($bar.Count), running now $($now2.Count)")
  if ($now2.Count -lt 1) { throw "bar is not running after the restart" }
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
$log
