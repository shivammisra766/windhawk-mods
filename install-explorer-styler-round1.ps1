# Installs local@file-explorer-styler 1.7.2.1 (leak-fix fork of windows-11-file-explorer-styler 1.7.2) with the
# CURRENT settings of the store mod, and disables the store mod in the same step. Run elevated, 64-bit PowerShell.
# No Explorer kill, no service restart: Windhawk unloads/loads mods in place when the registry changes.
# Order: the store mod is disabled first and the script waits until its DLL has left explorer.exe (only one XAML
# diagnostics consumer can be active; the store mod would show its "XAML diagnostics" alert for the fork). Then the
# fork is enabled and the script checks for up to 15 s that the main Explorer (owner of Shell_TrayWnd) loaded it.
# If it did not (a NEW mod may only load on an Explorer restart), the script rolls back by itself: fork Disabled=1,
# store mod Disabled=0, so the user is never left without a styler.
# Undo: run undo-explorer-styler-round1.ps1 (disables the fork, waits for it to leave Explorer, re-enables the store
# mod). Do NOT reg import the backup as the undo: the fork key did not exist then, so import leaves both mods enabled;
# and the full-HKLM backup would also revert every unit installed after this one.
$s = $PSScriptRoot
$out = "$s\install-explorer-styler-round1-result.txt"
$log = New-Object System.Collections.Generic.List[string]
$storeDisabled = $false

Add-Type -Namespace WhEsf -Name U -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string w);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
'@
function MainExplorerPid {
  $h = [WhEsf.U]::FindWindow('Shell_TrayWnd', $null); $p = [uint32]0
  if ($h -ne [IntPtr]::Zero) { [void][WhEsf.U]::GetWindowThreadProcessId($h, [ref]$p) }
  [int]$p
}
# 'yes' / 'no' / 'unknown' (module list unreadable: never treated as 'no').
function DllState([int]$procId, [string]$like) {
  try {
    $p = Get-Process -Id $procId -ErrorAction Stop
    if (@($p.Modules | Where-Object { $_.ModuleName -like $like }).Count -gt 0) { 'yes' } else { 'no' }
  } catch { 'unknown' }
}
# 'yes' if any explorer.exe has it, 'unknown' if any was unreadable, else 'no'.
function DllInAnyExplorer([string]$like) {
  $r = 'no'
  foreach ($p in @(Get-Process explorer -ErrorAction SilentlyContinue)) {
    $st = DllState $p.Id $like
    if ($st -eq 'yes') { return 'yes' }
    if ($st -eq 'unknown') { $r = 'unknown' }
  }
  $r
}
function Stamp($key) { $key.SetValue('SettingsChangeTime', [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds(), 'DWord') }

try {
  if (-not [Environment]::Is64BitProcess) { throw 'run from 64-bit PowerShell (Explorer module lists are unreadable from 32-bit)' }
  reg export "HKLM\SOFTWARE\Windhawk" "D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-explorer-styler-round1.reg" /y | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
  $id = 'local@file-explorer-styler'; $ver = '1.7.2.1'; $serial = '950001'; $dll = "$($id)_$($ver)_$serial.dll"
  $orig = 'windows-11-file-explorer-styler'
  $base = 'SOFTWARE\Windhawk\Engine\Mods'
  $hklm = [Microsoft.Win32.Registry]::LocalMachine
  if (-not (Test-Path "$s\build\64\$dll")) { throw "missing build\64\$dll" }
  if ((MainExplorerPid) -eq 0) { throw 'no Shell_TrayWnd: Explorer is not running, nothing changed' }

  # 1. Copy the DLL (an installed serial never changes, so never overwrite) and the source.
  $to = "C:\ProgramData\Windhawk\Engine\Mods\64\$dll"
  if (-not (Test-Path $to)) { Copy-Item "$s\build\64\$dll" $to -Force }
  Copy-Item "$s\$id.wh.cpp" "C:\ProgramData\Windhawk\ModsSource\$id.wh.cpp" -Force
  $log.Add("copied $dll")

  # 2. Copy every current setting of the store mod with its registry type; the fork stays disabled meanwhile.
  $src = $hklm.OpenSubKey("$base\$orig\Settings")
  if (-not $src) { throw "no settings for $orig" }
  $key = $hklm.CreateSubKey("$base\$id")
  $key.SetValue('Disabled', 1, 'DWord')
  $dst = $hklm.CreateSubKey("$base\$id\Settings")
  foreach ($n in $dst.GetValueNames()) { $dst.DeleteValue($n) }  # a rerun must not keep stale array entries
  foreach ($n in $src.GetValueNames()) {
    $dst.SetValue($n, $src.GetValue($n, $null, 'DoNotExpandEnvironmentNames'), $src.GetValueKind($n))
  }
  $copied = $src.GetValueNames().Count
  $src.Close(); $dst.Close()
  $key.SetValue('LibraryFileName', $dll, 'String')
  $key.SetValue('Include', 'explorer.exe', 'String')
  $key.SetValue('Exclude', '', 'String')
  $key.SetValue('Architecture', 'x86-64', 'String')
  $key.SetValue('Version', $ver, 'String')
  $key.SetValue('LoggingEnabled', 0, 'DWord')
  $log.Add("settings copied=$copied")

  # 3. Disable the store mod; wait (max 30 s) until no explorer.exe has its DLL loaded. Read-only check.
  #    A timeout is not necessarily a conflict (diagnostics can keep an uninitialized TAP DLL mapped).
  $o = $hklm.OpenSubKey("$base\$orig", $true)
  $o.SetValue('Disabled', 1, 'DWord'); Stamp $o
  $storeDisabled = $true
  $st = 'yes'
  for ($i = 0; $i -lt 30 -and $st -ne 'no'; $i++) { Start-Sleep -Seconds 1; $st = DllInAnyExplorer "$orig*.dll" }
  $log.Add("store mod disabled; its DLL in explorer after ${i}s: $st")

  # 4. Enable the fork and check it loaded in the main Explorer (max 15 s).
  $key.SetValue('Disabled', 0, 'DWord'); Stamp $key
  $st = 'no'
  for ($i = 0; $i -lt 15 -and $st -ne 'yes'; $i++) { Start-Sleep -Seconds 1; $st = DllState (MainExplorerPid) $dll }
  $log.Add("fork enabled; in main Explorer (pid $(MainExplorerPid)) after ${i}s: $st")

  if ($st -ne 'yes') {
    # 5. Roll back: fork off first, give it a moment to leave, then the store mod back on.
    # The store mod comes back only once the fork DLL is gone (never two stylers / an XAML-diagnostics alert).
    $key.SetValue('Disabled', 1, 'DWord'); Stamp $key
    $fs = 'yes'
    for ($j = 0; $j -lt 30 -and $fs -ne 'no'; $j++) { Start-Sleep -Seconds 1; $fs = DllInAnyExplorer $dll }
    if ($fs -eq 'no') {
      $o.SetValue('Disabled', 0, 'DWord'); Stamp $o
      $log.Add("ROLLED BACK: fork did not load in place (state: $st): needs an Explorer restart or sign-in; store mod restored")
    } else {
      $log.Add("ROLLED BACK PARTLY: fork disabled but its DLL is still '$fs' in explorer after ${j}s; store mod LEFT DISABLED: after the next sign-in or Explorer restart run undo-explorer-styler-round1.ps1")
    }
  } else {
    $log.Add('ok')
  }
  $storeDisabled = $false  # outcome is final and logged above
  $o.Close(); $key.Close()
} catch {
  $log.Add("ERROR: $($_.Exception.Message)")
  # Failed after the store mod was disabled: put it back unless the fork runs in the main Explorer.
  if ($storeDisabled) {
    try {
      $forkState = 'unknown'
      try { $forkState = DllState (MainExplorerPid) 'local@file-explorer-styler_*.dll' } catch {}
      if ($forkState -ne 'yes') {
        $hk = [Microsoft.Win32.Registry]::LocalMachine
        $fk = $hk.OpenSubKey('SOFTWARE\Windhawk\Engine\Mods\local@file-explorer-styler', $true)
        if ($fk) { $fk.SetValue('Disabled', 1, 'DWord'); Stamp $fk; $fk.Close() }
        $sk = $hk.OpenSubKey('SOFTWARE\Windhawk\Engine\Mods\windows-11-file-explorer-styler', $true)
        $sk.SetValue('Disabled', 0, 'DWord'); Stamp $sk; $sk.Close()
        $log.Add("recovered: fork disabled, store mod re-enabled (fork state was '$forkState')")
      } else { $log.Add('fork is running in the main Explorer: store mod left disabled') }
    } catch { $log.Add("RECOVERY FAILED: $($_.Exception.Message); run undo-explorer-styler-round1.ps1") }
  }
}
$log | Out-File $out
