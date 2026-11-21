param([switch]$CheckOnly)
# Builds local@file-explorer-styler, the leak-fix fork of windows-11-file-explorer-styler 1.7.2 (64-bit only:
# it loads into explorer.exe). Regenerate the source first with: python -I explorer-styler\patch.py
# The source @id is the bare id (file-explorer-styler); files and the registry key keep local@.
# Run through D:\build-rounds\windhawk\tools\locked.ps1. -CheckOnly stops at a syntax check and writes no DLL.
$s = $PSScriptRoot
$id = 'local@file-explorer-styler'; $ver = '1.7.2.1'; $serial = '950001'
$utf8 = New-Object Text.UTF8Encoding($false)
$t = [IO.File]::ReadAllText("$s\$id.wh.cpp", $utf8)
if ($t -notmatch '(?m)^// @id\s+file-explorer-styler\s*$') { throw 'source @id must be file-explorer-styler' }
if ($t -notmatch "(?m)^// @version\s+$([regex]::Escape($ver))\s*$") { throw "source @version must be $ver" }
# Libraries come from the mod's own @compilerOptions line, as Windhawk would use them.
$opts = [regex]::Match($t, '(?m)^// @compilerOptions\s+(.+?)\s*$').Groups[1].Value
$libs = @($opts -split '\s+' | Where-Object { $_ }) + @('-luser32', '-lwindowsapp')

$comp = 'C:\Program Files\Windhawk\Compiler'
$outDir = "$s\build\64"
New-Item -ItemType Directory -Force $outDir | Out-Null
$lib = 'C:\Program Files\Windhawk\Engine\1.7.3\64\windhawk.lib'
$dll = "$outDir\$($id)_$($ver)_$serial.dll"
if (-not $CheckOnly -and (Test-Path $dll)) { Remove-Item $dll }
$cargs = @('-std=c++23','-O2','-DUNICODE','-D_UNICODE','-DWINVER=0x0A00','-D_WIN32_WINNT=0x0A00','-D_WIN32_IE=0x0A00','-DNTDDI_VERSION=0x0A000008','-D__USE_MINGW_ANSI_STDIO=0','-DWH_MOD',
  ('"-DWH_MOD_ID=L\"' + $id + '\""'), ('"-DWH_MOD_VERSION=L\"' + $ver + '\""'),
  $(if ($CheckOnly) { '' } else { '-shared "' + $lib + '"' }),
  '-x','c++','-','-include','windhawk_api.h','-target','x86_64-w64-mingw32')
if ($CheckOnly) { $cargs += '-fsyntax-only' }
else { $cargs += @('-Wl,--export-all-symbols', '-o', ('"' + $dll + '"')) + $libs }
$psi = New-Object Diagnostics.ProcessStartInfo
$psi.FileName = "$comp\bin\clang++.exe"; $psi.Arguments = ($cargs -join ' '); $psi.WorkingDirectory = $comp
$psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardOutput = $true
$p = [Diagnostics.Process]::Start($psi)
$errTask = $p.StandardError.ReadToEndAsync(); $outTask = $p.StandardOutput.ReadToEndAsync()
$bytes = $utf8.GetBytes($t); $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length); $p.StandardInput.Close()
$p.WaitForExit()
"64-bit clang exit: $($p.ExitCode)"
$e = $errTask.Result; if ($e) { $e.Substring(0, [Math]::Min(6000, $e.Length)) }
if ($CheckOnly) { 'check only, nothing written' } elseif (Test-Path $dll) { "built: $([math]::Round((Get-Item $dll).Length/1KB)) KB" } else { 'no dll produced' }
if ($p.ExitCode -ne 0) { exit 1 }
