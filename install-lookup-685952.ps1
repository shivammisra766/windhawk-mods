# 2026-11-27: radial-window-switcher 685946 -> 685952 (Lookup: model warm-up at tap, streamed answers, 45 s keep-alive,
# 384 px pictures). Run elevated. Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-lookup-snappy-685952.reg
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-lookup-snappy-685952-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-lookup-snappy-685952.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $stamp = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()

  # Radial switcher + Lookup
  $id = 'radial-window-switcher'; $ver = '1.0.0'; $dll = "$($id)_$($ver)_685952.dll"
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




