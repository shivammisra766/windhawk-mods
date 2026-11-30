# 2026-11-29: local@taskbar-dock-seelen-wave 1.9.6 (100012) -> 1.9.7 (100013): the dock hides the system tray itself
# (Width 0, MaxWidth 0, Opacity 0, no hit testing), so the empty black block at its right end no longer depends on
# the taskbar styler winning a race at logon. Run elevated. No Explorer restart: Windhawk reloads the mod in place
# on the LibraryFileName change. Build first: build-wave.ps1.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-dock-tray-fix.reg (elevated), or rerun
# install-lookup-chat-dock-1.9.6.ps1's dock part (DLL 100012 is still in Engine\Mods\64).
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-dock-tray-fix-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-dock-tray-fix.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $stamp = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
  $id = 'local@taskbar-dock-seelen-wave'; $ver = '1.9.7-seelenwave'; $dll = "$($id)_$($ver)_100013.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll" }
  Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value $stamp -Type DWord
  $log.Add("installed $dll")
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
