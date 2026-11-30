# Dock round 1 polish: local@taskbar-dock-seelen-wave 1.9.3-seelenwave (100008) -> 1.9.4-seelenwave (100009): click handler really removed on unload.
# Run elevated. No Explorer restart, no service restart: Windhawk reloads the mod in explorer.exe in place when
# LibraryFileName changes. Settings are untouched.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-wave-1.9.4.reg (puts LibraryFileName back to
# the 1.9.3 DLL, which stays in ProgramData), then restore the 1.9.3 source from git if wanted.
$s = $PSScriptRoot
$out = "$s\install-wave-1.9.4-result.txt"
$log = New-Object System.Collections.Generic.List[string]
$ErrorActionPreference = 'Stop'   # any failed copy or registry write stops the script (caught and logged below)
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-wave-1.9.4.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }

  $id = 'local@taskbar-dock-seelen-wave'; $ver = '1.9.4-seelenwave'; $serial = '100009'; $dll = "$($id)_$($ver)_$serial.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll (run build-wave.ps1)" }
  if (-not (Test-Path $key)) { throw "mod key missing: $key" }
  $log.Add("was: $((Get-ItemProperty $key).LibraryFileName)")
  Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
$log

