# Installs local@file-hover-info 1.1.2.1 (event-driven fork) and disables the store mod file-hover-info.
# Run elevated. No Explorer kill, no service restart.
# NOTE: Windhawk may load a NEW mod into Explorer only at the next Explorer restart or sign-in. The store card mod
# unloads at once, so until then there may be no hover card at all. Check whether the fork loaded:
#   Get-Process explorer | ForEach-Object { $_.Modules } | Where-Object ModuleName -like 'local@file-hover-info*'
# (prints a module line when loaded; nothing = not loaded yet -> restart Explorer / sign out when convenient).
# Undo: undo-hover-info-round1.ps1 (re-enables the store mod, disables the fork).
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-hover-info-result.txt"
try {
  $id = 'local@file-hover-info'; $ver = '1.1.2.1'; $serial = '960001'; $dll = "$($id)_$($ver)_$serial.dll"
  $backup = 'D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-hover-info-round1.reg'
  reg export "HKLM\SOFTWARE\Windhawk" $backup /y | Out-Null
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path $backup)) { throw 'registry backup failed' }
  if (-not (Test-Path "$s\build\64\$dll")) { throw "dll missing: $s\build\64\$dll" }
  if (-not (Test-Path "$s\$id.wh.cpp")) { throw 'source missing' }
  $mods = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods'
  $old = "$mods\file-hover-info"; $key = "$mods\$id"
  if (-not (Test-Path $old)) { throw 'store mod key not found' }
  Copy-Item "$s\build\64\$dll" "C:\ProgramData\Windhawk\Engine\Mods\64\$dll" -Force
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  # disable the store mod first so two copies never run together
  Set-ItemProperty $old -Name Disabled -Value 1 -Type DWord
  Set-ItemProperty $old -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  New-Item $key -Force | Out-Null
  New-Item "$key\Settings" -Force | Out-Null
  Set-ItemProperty $key -Name Disabled -Value 1 -Type DWord
  $src = Get-Item "$old\Settings"
  foreach ($n in $src.GetValueNames()) {
    New-ItemProperty -LiteralPath "$key\Settings" -Name $n -Value $src.GetValue($n) -PropertyType $src.GetValueKind($n) -Force | Out-Null
  }
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Include -Value 'explorer.exe' -Type String
  Set-ItemProperty $key -Name Exclude -Value '' -Type String
  Set-ItemProperty $key -Name Architecture -Value 'x86-64' -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name LoggingEnabled -Value 0 -Type DWord
  Set-ItemProperty $key -Name Disabled -Value 0 -Type DWord
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  "ok" | Out-File $out
} catch { "ERROR: $($_.Exception.Message)" | Out-File $out }
