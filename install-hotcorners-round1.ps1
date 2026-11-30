# Round 1: local@hot-corners 1.1 serial 900002: the per-fire Wh_Log line removed and Windhawk logging set off
# Run elevated. No Explorer kill, no service restart; only the hot-corners tool process is restarted.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-hot-corners-round1.reg, then
# restart the hot-corners tool process the same way.
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-hotcorners-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-hot-corners-round1.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $id = 'local@hot-corners'; $ver = '1.1'; $serial = '900002'; $dll = "$($id)_$($ver)_$serial.dll"
  foreach ($a in '32', '64') { if (-not (Test-Path "$s\build\$a\$dll")) { throw "missing build\$a\$dll" } }
  foreach ($a in '32', '64') { Copy-Item "$s\build\$a\$dll" "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll" -Force }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  Set-ItemProperty $key -Name LoggingEnabled -Value 0 -Type DWord
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")
  Start-Sleep -Seconds 3
  # Restart only the hot-corners tool process (as the user, not elevated).
  $tool = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match '-tool-mod\s+"?local@hot-corners"?\s*$' })
  foreach ($p in $tool) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  $again = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'local@hot-corners' })
  if ($again.Count -eq 0) {
    $user = (Get-CimInstance Win32_ComputerSystem).UserName
    $task = 'WindhawkHotCornersLaunch'
    Register-ScheduledTask -TaskName $task -Force `
      -Action (New-ScheduledTaskAction -Execute 'C:\Program Files\Windhawk\windhawk.exe' -Argument '-tool-mod "local@hot-corners"') `
      -Principal (New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited) | Out-Null
    Start-ScheduledTask -TaskName $task
    Start-Sleep -Seconds 3
    Unregister-ScheduledTask -TaskName $task -Confirm:$false
  }
  $now2 = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'local@hot-corners' })
  $log.Add("tool: stopped $($tool.Count), running now $($now2.Count)")
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
