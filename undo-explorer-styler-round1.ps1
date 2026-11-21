# Undo for install-explorer-styler-round1.ps1. Run elevated, 64-bit PowerShell. No Explorer kill, no service restart.
# Disables local@file-explorer-styler, waits (max 30 s) until its DLL has left every explorer.exe, then re-enables the
# store mod windows-11-file-explorer-styler. The fork key and its settings are kept (Disabled=1) for a later retry.
# Do not use reg import of the round-1 backup instead: it leaves the fork enabled next to the store mod, and reverts
# every unit installed after it.
$s = $PSScriptRoot
$out = "$s\undo-explorer-styler-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
function DllInAnyExplorer([string]$like) {
  $r = 'no'
  foreach ($p in @(Get-Process explorer -ErrorAction SilentlyContinue)) {
    try { if (@($p.Modules | Where-Object { $_.ModuleName -like $like }).Count -gt 0) { return 'yes' } }
    catch { $r = 'unknown' }
  }
  $r
}
function Stamp($key) { $key.SetValue('SettingsChangeTime', [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds(), 'DWord') }
try {
  if (-not [Environment]::Is64BitProcess) { throw 'run from 64-bit PowerShell' }
  $id = 'local@file-explorer-styler'; $orig = 'windows-11-file-explorer-styler'
  $base = 'SOFTWARE\Windhawk\Engine\Mods'
  $hklm = [Microsoft.Win32.Registry]::LocalMachine
  $o = $hklm.OpenSubKey("$base\$orig", $true)
  if (-not $o) { throw "no key for $orig" }
  $key = $hklm.OpenSubKey("$base\$id", $true)
  if ($key) {
    $key.SetValue('Disabled', 1, 'DWord'); Stamp $key; $key.Close()
    $st = 'yes'
    for ($i = 0; $i -lt 30 -and $st -ne 'no'; $i++) { Start-Sleep -Seconds 1; $st = DllInAnyExplorer "$id*.dll" }
    $log.Add("fork disabled; its DLL in explorer after ${i}s: $st")
  } else { $log.Add('fork key absent') }
  $o.SetValue('Disabled', 0, 'DWord'); Stamp $o; $o.Close()
  $log.Add('store mod re-enabled')
  $log.Add('ok')
} catch { $log.Add("ERROR: $($_.Exception.Message)") }
$log | Out-File $out
