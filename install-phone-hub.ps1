# Phone hub round PH: the top bar with the phone panel (WebView2). NOT RUN by the build agents. Run elevated.
# Installs local@top-bar (version and serial are read from build-bar.ps1, both architectures: windhawk.exe is
# 32-bit, so the tool process loads Mods\32), copies the vendored WebView2Loader.dll (BSD-3-Clause, notice kept) next to
# the mod DLL and into the bar's data folder, writes the phonePanel settings that are not stored yet, then restarts ONLY
# the bar's tool process, unelevated, through a one-shot scheduled task. No Explorer restart, no Windhawk service restart.
# Run build-bar.ps1 (full build) first, after every bar unit is done.
# Needs: the WebView2 Evergreen runtime (preinstalled on Windows 11) and the PCTracker agent from the same round.
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-phone-hub.reg, then restart the bar the same way
# (the previous DLL stays in Engine\Mods\32|64; the loader folder can stay, nothing else reads it).
$s = $PSScriptRoot
# The running bar keeps WebView2Loader.dll open: copy only files that differ, so an unchanged loader stays in place.
function CopyChanged($from, $to) {
  foreach ($f in Get-ChildItem $from -File) {
    $t = Join-Path $to $f.Name
    if ((Test-Path $t) -and (Get-FileHash $t).Hash -eq (Get-FileHash $f.FullName).Hash) { continue }
    Copy-Item $f.FullName $t -Force
  }
}
$out = "$s\install-phone-hub-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  $ErrorActionPreference = 'Stop'
  $line = Select-String -Path "$s\build-bar.ps1" -Pattern '^\$id = ' | Select-Object -First 1
  if ($line.Line -notmatch "\`$ver = '([^']+)'; \`$serial = '(\d+)'") { throw 'cannot read version and serial from build-bar.ps1' }
  $id = 'local@top-bar'; $ver = $Matches[1]; $serial = $Matches[2]; $dll = "$($id)_$($ver)_$serial.dll"
  foreach ($a in '32', '64') {
    if (-not (Test-Path "$s\build\$a\$dll")) { throw "missing build\${a}\${dll} (run build-bar.ps1 first)" }
    if (-not (Test-Path "$s\build\$a\local@top-bar-webview2\WebView2Loader.dll")) { throw "missing build\${a}\local@top-bar-webview2\WebView2Loader.dll" }
  }
  if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'run this elevated' }

  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-phone-hub.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $log.Add("backup: windhawk-hklm-before-phone-hub.reg")

  $base = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  if (-not (Test-Path $base)) { throw "$base not found" }
  $log.Add("was: $((Get-ItemProperty $base).LibraryFileName)")
  foreach ($a in '32', '64') {
    Copy-Item "$s\build\$a\$dll" "C:\ProgramData\Windhawk\Engine\Mods\$a\$dll" -Force
    # The loader sits in an admin-only folder beside the DLL; the mod looks there first (topbar\bar\phonepanel.inc PpFindLoader).
    $ld = "C:\ProgramData\Windhawk\Engine\Mods\$a\local@top-bar-webview2"
    New-Item -ItemType Directory -Force $ld | Out-Null
    CopyChanged "$s\build\$a\local@top-bar-webview2" $ld
  }
  # Fallback copy in the bar's data folder (survives a Windhawk clean-up of the mods folder).
  $data = if (Test-Path 'D:\windhawk-data\top-bar') { 'D:\windhawk-data\top-bar' } else { "$env:LOCALAPPDATA\top-bar" }
  foreach ($pair in @(@('x86', '32'), @('x64', '64'))) {
    $fd = "$data\webview2\$($pair[0])"
    New-Item -ItemType Directory -Force $fd | Out-Null
    CopyChanged "$s\build\$($pair[1])\local@top-bar-webview2" $fd
  }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  $log.Add("copied $dll and the WebView2 loader (both architectures)")

  # Settings: Windhawk reads an unset value as 0 or empty, which would turn the panel and its protections off. Write the defaults once.
  $sk = "$base\Settings"
  if (-not (Test-Path $sk)) { New-Item $sk -Force | Out-Null }
  $have = (Get-Item $sk).Property
  $defaults = [ordered]@{
    phonePanel = 1; phonePanelWidth = 400; phonePanelHeight = 860; phonePanelGap = 6; phonePanelAnimMs = 220
    phonePanelTicketWaitMs = 4000; phonePanelGraceSec = 90; phonePanelCloseOnLeave = 1; phonePanelLeaveMs = 900
    phonePanelDisableGpu = 0; phonePanelBlockExternal = 1
  }
  foreach ($k in $defaults.Keys) {
    if ($have -notcontains $k) { Set-ItemProperty $sk -Name $k -Value ([int]$defaults[$k]) -Type DWord; $log.Add("setting $k = $($defaults[$k])") }
  }
  if ($have -notcontains 'phonePanelLoaderDir') { Set-ItemProperty $sk -Name phonePanelLoaderDir -Value '' -Type String }

  Set-ItemProperty $base -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $base -Name Version -Value $ver -Type String
  Set-ItemProperty $base -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")

  # Restart only the bar's tool process, as the logged-on user (an elevated bar refuses drops from normal apps).
  $bar = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match '-tool-mod\s+"?local@top-bar"?\s*$' })
  foreach ($p in $bar) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  $user = (Get-CimInstance Win32_ComputerSystem).UserName
  $task = 'WindhawkTopBarLaunch'
  Register-ScheduledTask -TaskName $task -Force `
    -Action (New-ScheduledTaskAction -Execute 'C:\Program Files\Windhawk\windhawk.exe' -Argument '-tool-mod "local@top-bar"') `
    -Principal (New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited) | Out-Null
  Start-ScheduledTask -TaskName $task
  Start-Sleep -Seconds 3
  Unregister-ScheduledTask -TaskName $task -Confirm:$false
  $now2 = @(Get-CimInstance Win32_Process -Filter "Name='windhawk.exe'" | Where-Object { $_.CommandLine -match 'local@top-bar' })
  $log.Add("bar: stopped $($bar.Count), running now $($now2.Count)")
  if ($now2.Count -lt 1) { throw "bar is not running after the restart" }
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
$log
