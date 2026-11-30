# Compile one Windhawk mod source into DLLs with Windhawk's bundled clang (same flags as src\build-bar.ps1).
param([Parameter(Mandatory)][string]$Src, [Parameter(Mandatory)][string]$Id, [Parameter(Mandatory)][string]$Ver,
      [Parameter(Mandatory)][string]$Serial, [string[]]$Archs = @("32","64"), [Parameter(Mandatory)][string]$OutDir, [string]$Include = "")
$utf8 = New-Object Text.UTF8Encoding($false)
$t = [IO.File]::ReadAllText($Src, $utf8)
$m = [regex]::Match($t, '(?m)^// @compilerOptions (.*)$')
$libs = if ($m.Success) { $m.Groups[1].Value.Trim() -split '\s+' } else { @() }
$comp = 'C:\Program Files\Windhawk\Compiler'
$targets = @{ '32' = 'i686-w64-mingw32'; '64' = 'x86_64-w64-mingw32' }
$failed = $false
foreach ($a in $Archs) {
  $dir = Join-Path $OutDir $a
  New-Item -ItemType Directory -Force $dir | Out-Null
  $lib = "C:\Program Files\Windhawk\Engine\1.7.3\$a\windhawk.lib"
  $dll = Join-Path $dir "$($Id)_$($Ver)_$Serial.dll"
  if (Test-Path $dll) { Remove-Item $dll }
  $cargs = @('-std=c++23','-O2','-DUNICODE','-D_UNICODE','-DWINVER=0x0A00','-D_WIN32_WINNT=0x0A00','-D_WIN32_IE=0x0A00','-DNTDDI_VERSION=0x0A000008','-D__USE_MINGW_ANSI_STDIO=0','-DWH_MOD',
    ('"-DWH_MOD_ID=L\"' + $Id + '\""'), ('"-DWH_MOD_VERSION=L\"' + $Ver + '\""'), ('-shared "' + $lib + '"'),
    $(if ($Include) { '-I"' + $Include + '"' } else { '' }), '-x','c++','-','-include','windhawk_api.h','-target',$targets[$a],'-Wl,--export-all-symbols','-o',('"' + $dll + '"')) + $libs
  $psi = New-Object Diagnostics.ProcessStartInfo
  $psi.FileName = "$comp\bin\clang++.exe"; $psi.Arguments = ($cargs -join ' '); $psi.WorkingDirectory = $comp
  $psi.UseShellExecute = $false; $psi.RedirectStandardInput = $true; $psi.RedirectStandardError = $true; $psi.RedirectStandardOutput = $true
  $p = [Diagnostics.Process]::Start($psi)
  $errTask = $p.StandardError.ReadToEndAsync(); $null = $p.StandardOutput.ReadToEndAsync()
  $bytes = $utf8.GetBytes($t); $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length); $p.StandardInput.Close()
  $p.WaitForExit()
  $e = $errTask.Result
  "$Id $a-bit: exit $($p.ExitCode)" + $(if (Test-Path $dll) { ", $([math]::Round((Get-Item $dll).Length/1KB)) KB" } else { ', no dll' })
  if ($p.ExitCode -ne 0) { $failed = $true; ($e -split "`n" | Select-String -Pattern 'error' | Select-Object -First 15) -join "`n" }
}
if ($failed) { exit 1 }
