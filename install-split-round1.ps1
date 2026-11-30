# panel-split 1.16 (round 1 polish): bar reopen tick instead of the 1.5 s rule (a quick close now parks),
# first open of a bar part placed on its clip, Quick Settings keeps the bar's drop, logging behind a setting.
# Run elevated. No Explorer kill, no service restart. By default no host is stopped either: Windhawk should
# reload the mod in ShellExperienceHost/ShellHost when LibraryFileName changes (not yet seen for this mod).
# -RestartHosts: also stop ShellExperienceHost and ShellHost (Windows restarts them, like install-split.ps1 did);
# the panel's first open after that is a cold one.
# The bar must also be rebuilt and installed (panels.inc changed; bar-core's install-bar-round1.ps1).
# Undo: reg import D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-panel-split-round1.reg
param([switch]$RestartHosts)
$ErrorActionPreference = 'Stop'
$s = $PSScriptRoot
$out = "$s\install-split-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
try {
  $id = 'local@panel-split'; $ver = '1.16'; $serial = '400020'; $dll = "$($id)_$($ver)_$serial.dll"
  $key = "HKLM:\SOFTWARE\Windhawk\Engine\Mods\$id"
  $src = "$s\build\64\$dll"
  $dst = "C:\ProgramData\Windhawk\Engine\Mods\64\$dll"
  if (-not (Test-Path $key)) { throw "registry key missing: $key" }
  if (-not (Test-Path $src)) { throw "missing $src (run build-split.ps1)" }
  $backup = 'D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-panel-split-round1.reg'
  if (-not (Test-Path $backup)) {  # Keep the first one: the state before this install.
    reg export "HKLM\SOFTWARE\Windhawk" $backup /y | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  }
  Copy-Item $src $dst -Force
  if (-not (Test-Path $dst) -or (Get-Item $dst).Length -ne (Get-Item $src).Length) { throw "DLL copy not in place: $dst" }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  Set-ItemProperty $key -Name LibraryFileName -Value $dll -Type String
  Set-ItemProperty $key -Name Version -Value $ver -Type String
  Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord
  $log.Add("installed $dll")
  if ($RestartHosts) {
    Stop-Process -Name ShellExperienceHost -Force -ErrorAction SilentlyContinue
    Stop-Process -Name ShellHost -Force -ErrorAction SilentlyContinue
    $log.Add("stopped ShellExperienceHost and ShellHost (Windows restarts them)")
    Start-Sleep -Seconds 4
  } else {
    Start-Sleep -Seconds 3
  }
  # Confirm 1.16 is loaded in the hosts (listing their modules needs elevation).
  function Get-SplitModules([string]$pattern) {
    @(Get-Process ShellExperienceHost, ShellHost -ErrorAction SilentlyContinue | ForEach-Object {
        try { $_.Modules | Where-Object { $_.ModuleName -like $pattern } | ForEach-Object { "$($_.ModuleName) in pid $($_.Id)" } } catch {} })
  }
  $new = Get-SplitModules '*panel-split_1.16*'
  $old = Get-SplitModules '*panel-split_1.15*'
  $log.Add("hosts with 1.16 loaded: $($new.Count); still on 1.15: $($old.Count)")
  if ($new.Count -eq 0) {
    $log.Add("1.16 not seen in the hosts yet: open the panel once and re-check, or re-run with -RestartHosts")
  }
  $log.Add("ok")
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
$log
