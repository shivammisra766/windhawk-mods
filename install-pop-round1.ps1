# Round 1: start-menu-pop 2.6 (serial 200020): Start pop and Search ease on the shared open/close curves.
# Run elevated. No Explorer restart, no service restart: Windhawk loads the new DLL into
# StartMenuExperienceHost/SearchHost the next time each host starts (or reloads it in place on the
# LibraryFileName change). Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-pop-round1.reg
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-pop-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-pop-round1.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $id = 'local@start-menu-pop'; $ver = '2.6'; $serial = '200020'; $dll = "$($id)_$($ver)_$serial.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll" }
  Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
