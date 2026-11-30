# Round 1: radial-window-switcher 1.0.0 serial 685943 (local build: shared springs + vsync pump, ring fade-out,
# preview fade/scale, Lookup popover fade+scale-in and animated height, quiet Lookup log, decision 9 directional
# selection). Run elevated. No Explorer kill, no service restart: Windhawk reloads the Explorer part in place on the
# LibraryFileName change; only the switcher's own tool process is restarted.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-radial-window-switcher-round1.reg, then
# restart the switcher tool process the same way.
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-radial-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-radial-window-switcher-round1.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $id = 'radial-window-switcher'; $ver = '1.0.0'; $serial = '685943'; $dll = "$($id)_$($ver)_$serial.dll"
  foreach ($a in '32', '64') { if (-not (Test-Path "$s\build\$a\$dll")) { throw "missing build\$a\$dll" } }
  foreach ($a in '32', '64') { Copy-Item "$s\build\$a\$dll" "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll" -Force }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  # Preview host mode (1 layered = default; 0 = glass host + thumbnail fade). Set only if absent, so a choice made
  # in Windhawk's settings survives a re-install (unset settings read as 0 for this locally installed mod).
  if ($null -eq (Get-ItemProperty "$key\Settings" -Name previewLayeredHost -ErrorAction SilentlyContinue)) {
    Set-ItemProperty "$key\Settings" -Name previewLayeredHost -Value 1 -Type DWord
  }
  Set-ItemProperty $key -Name LoggingEnabled -Value 0 -Type DWord
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")
  Start-Sleep -Seconds 3
  # Restart only the switcher's tool process (as the user, not elevated).
  $tool = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match '-tool-mod\s+"?radial-window-switcher"?\s*$' })
  foreach ($p in $tool) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  $again = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'radial-window-switcher' })
  if ($again.Count -eq 0) {
    $user = (Get-CimInstance Win32_ComputerSystem).UserName
    $task = 'WindhawkRadialLaunch'
    Register-ScheduledTask -TaskName $task -Force `
      -Action (New-ScheduledTaskAction -Execute 'C:\Program Files\Windhawk\windhawk.exe' -Argument '-tool-mod "radial-window-switcher"') `
      -Principal (New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited) | Out-Null
    Start-ScheduledTask -TaskName $task
    Start-Sleep -Seconds 3
    Unregister-ScheduledTask -TaskName $task -Confirm:$false
  }
  $now2 = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'radial-window-switcher' })
  $log.Add("tool: stopped $($tool.Count), running now $($now2.Count)")
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
