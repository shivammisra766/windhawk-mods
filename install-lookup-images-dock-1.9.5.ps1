# 2026-11-27: radial-window-switcher 685943 -> 685944 (Lookup: pictures via qwen3.5:4b, sentences/selection in web
# pages, explanation card) and local@taskbar-dock-seelen-wave 1.9.4 (100009) -> 1.9.5 (100010) (writes the taskbar
# layout to %TEMP%\dock-layout.txt once per load, to find the empty slot on the dock's right).
# Run elevated. No Explorer restart: Windhawk reloads both mods in place on the LibraryFileName change.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-lookup-images-dock-1.9.5.reg
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-lookup-images-dock-1.9.5-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-lookup-images-dock-1.9.5.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $stamp = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()

  # Dock
  $id = 'local@taskbar-dock-seelen-wave'; $ver = '1.9.5-seelenwave'; $dll = "$($id)_$($ver)_100010.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll" }
  Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value $stamp -Type DWord
  $log.Add("installed $dll")

  # Radial switcher + Lookup
  $id = 'radial-window-switcher'; $ver = '1.0.0'; $dll = "$($id)_$($ver)_685944.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  foreach ($a in '32', '64') { if (-not (Test-Path "$s\build\$a\$dll")) { throw "missing build\$a\$dll" } }
  foreach ($a in '32', '64') { Copy-Item "$s\build\$a\$dll" "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll" -Force }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value $stamp -Type DWord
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
