# Run elevated. Upgrades local@file-explorer-styler to 1.7.2.2 / 950004 (WinUI 3.2 test-hooks IID: the leak fix
# actually releases now). Close every File Explorer window first: reloading the mod while a frame is open crashed
# Explorer once (upstream ApplyBackgroundTranslucentEffect on reload). No Explorer kill, no service restart.
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-explorer-styler-1.7.2.2-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  $id = 'local@file-explorer-styler'; $ver = '1.7.2.2'; $serial = '950004'; $dll = "$($id)_$($ver)_$serial.dll"
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll" }
  $backup = 'D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-styler-1.7.2.2.reg'
  if (-not (Test-Path $backup)) { & reg.exe export 'HKLM\SOFTWARE\Windhawk' $backup /y | Out-Null }
  $to = "C:\ProgramData\Windhawk\Engine\Mods\64\$dll"
  if (-not (Test-Path $to)) { Copy-Item "$s\build\64\$dll" $to }
  if (-not (Test-Path $to)) { throw 'copy failed' }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  $k = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  $log.Add('was ' + (Get-ItemProperty $k).LibraryFileName)
  Set-ItemProperty $k Version $ver
  Set-ItemProperty $k LibraryFileName $dll
  $log.Add("installed $dll"); $log.Add('ok')
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Set-Content $out -Encoding UTF8
