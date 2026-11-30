# PREREQUISITE: run widen-start-for-phone.ps1 first (elevated). It widens Start's frame to 1416 so the panel has its
# own right column; without it the panel stays hidden.
# Round PH: installs local@start-phone 1.0 (serial 900200) for StartMenuExperienceHost.exe and DISABLES the spike
# local@start-phone-spike. NOT RUN by the agent that wrote it. Run elevated. No Explorer/Start host kill: Windhawk
# loads the new DLL on the LibraryFileName change (or the next time the Start host starts).
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-start-phone.reg
#       or .\install-start-phone.ps1 -Remove   (disables local@start-phone, re-enables nothing)
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-start-phone-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-start-phone.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $now = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
  $id = 'local@start-phone'; $ver = '1.0.1'; $serial = '900201'; $dll = "$($id)_$($ver)_$serial.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  $spike = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\local@start-phone-spike"
  if ($Remove) {
    if (Test-Path $key) {
      Set-ItemProperty $key -Name Disabled -Value 1 -Type DWord
      Set-ItemProperty $key -Name SettingsChangeTime -Value $now -Type DWord
    }
    $log.Add("ok: $id disabled")
  } else {
    if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll (run build-start-phone.ps1)" }
    # 1. the spike goes first, so two panels never coexist
    if (Test-Path $spike) {
      Set-ItemProperty $spike -Name Disabled -Value 1 -Type DWord
      Set-ItemProperty $spike -Name SettingsChangeTime -Value $now -Type DWord
      $log.Add("disabled local@start-phone-spike")
    }
    # 2. the mod
    Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
    Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
    New-Item "$key\Settings" -Force | Out-Null
    foreach ($kv in @(@('panelWidth',360),@('panelGap',8),@('maxNotifs',5),@('showApps',1),@('maxApps',24),@('refreshSec',3))) {
      Set-ItemProperty "$key\Settings" -Name $kv[0] -Value $kv[1] -Type DWord
    }
    Set-ItemProperty $key -Name Include -Value 'StartMenuExperienceHost.exe' -Type String
    Set-ItemProperty $key -Name Exclude -Value '' -Type String
    Set-ItemProperty $key -Name Architecture -Value 'x86-64' -Type String
    Set-ItemProperty $key -Name Version -Value $ver -Type String
    Set-ItemProperty $key -Name LoggingEnabled -Value 1 -Type DWord
    Set-ItemProperty $key -Name Disabled -Value 0 -Type DWord
    Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
    Set-ItemProperty $key -Name SettingsChangeTime -Value $now -Type DWord
    $log.Add("installed $dll")
  }
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
