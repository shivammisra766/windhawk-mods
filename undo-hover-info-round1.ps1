# Undo for install-hover-info-round1.ps1: disables the fork, re-enables the store mod file-hover-info. Run elevated.
# (Registry values only; the fork's key and DLL stay in place, disabled.)
$ErrorActionPreference = 'Stop'
$out = "$PSScriptRoot\undo-hover-info-result.txt"
try {
  $mods = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods'
  $t = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
  if (Test-Path "$mods\local@file-hover-info") {
    Set-ItemProperty "$mods\local@file-hover-info" -Name Disabled -Value 1 -Type DWord
    Set-ItemProperty "$mods\local@file-hover-info" -Name SettingsChangeTime -Value $t -Type DWord
  }
  Set-ItemProperty "$mods\file-hover-info" -Name Disabled -Value 0 -Type DWord
  Set-ItemProperty "$mods\file-hover-info" -Name SettingsChangeTime -Value $t -Type DWord
  "ok" | Out-File $out
} catch { "ERROR: $($_.Exception.Message)" | Out-File $out }
