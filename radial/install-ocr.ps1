# Sets up the sandboxed OCR helper for Lookup pictures (radial switcher mod, edit-lookup-ocr.py).
#
#   .\install-ocr.ps1 -DryRun                          show every step, change nothing
#   .\install-ocr.ps1 -AcceptModelLicense              everything except the firewall rule (no elevation)
#   .\install-ocr.ps1 -AcceptModelLicense  (elevated)  also adds the Windows Firewall outbound block rules
#
# Result, all under $Root (D:\lookup\ocr), a user-space folder that survives a reformat of C:
#   py\        private copy of CPython 3.11 (the AppContainer cannot read your user profile)
#   venv\      the helper's virtualenv, packages installed with --require-hashes from requirements.lock
#   models\    OCRia-nano-1 weights (+ ONNX Runtime), pulled with liteparse; every file's SHA-256 in model.sha256
#   helper\    the installed copy of ocr_helper.py (the mod runs this one, not the repo copy)
# The helper verifies model.sha256 at every start and refuses to run on any mismatch.
#
# Steps: 1 python copy, 2 venv, 3 pinned wheels, 4 helper script, 5 model + hashes, 6 read ACLs for the
# AppContainer, 7 firewall block (needs elevation). Nothing here touches HKLM, Windhawk or explorer.
param(
    [switch]$DryRun,
    [switch]$AcceptModelLicense,
    [switch]$SkipAcl,
    [switch]$SkipFirewall,
    [switch]$ResetHashes,                 # accept a changed model (re-record model.sha256)
    [string]$Root = 'D:\lookup\ocr',
    [string]$BasePython = ''              # folder of a CPython 3.11 x64 install; found automatically
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$acName = 'RadialLookupOcr'               # must match kOcrAppContainerName in edit-lookup-ocr.py
$fwName = 'Lookup OCR helper - block outbound'

function Step($n, $t) { Write-Host ''; Write-Host "[$n] $t" -ForegroundColor Cyan }
function Act($what, [scriptblock]$act) {
    if ($DryRun) { Write-Host "  (dry run) $what" -ForegroundColor DarkGray } else { Write-Host "  $what"; & $act }
}

Write-Host "OCR helper install -> $Root$(if ($DryRun) { '   [DRY RUN: nothing will change]' })"

# ---- 0. base Python 3.11 --------------------------------------------------------------------------
if (-not $BasePython) {
    $cands = @()
    try { $cands += (& py -3.11 -c 'import sys;print(sys.base_prefix)' 2>$null) } catch {}
    try { $cands += (& python -c 'import sys;print(sys.base_prefix)' 2>$null) } catch {}
    $BasePython = $cands | Where-Object { $_ -and (Test-Path "$_\python.exe") } | Select-Object -First 1
}
if (-not $BasePython -or -not (Test-Path "$BasePython\python.exe")) { throw 'No CPython 3.11 x64 found; pass -BasePython <folder>.' }
$ok = & "$BasePython\python.exe" -c 'import sys,struct;print(sys.version_info[:2]==(3,11) and struct.calcsize(chr(80))==8)'
if ($ok -ne 'True') { throw "The pinned wheels are for CPython 3.11 64-bit; $BasePython is not." }
Write-Host "base Python: $BasePython (3.11, 64-bit)"

$py = "$Root\py"; $venv = "$Root\venv"; $vpy = "$venv\Scripts\python.exe"
$models = "$Root\models"; $pkg = "$models\ocria-nano"; $hashFile = "$Root\model.sha256"

# ---- 1. private Python ----------------------------------------------------------------------------
Step 1 "private copy of Python (not under your user profile, so the AppContainer can read it)"
if (Test-Path "$py\python.exe") { Write-Host '  already there' } else {
    Act "robocopy $BasePython -> $py (no site-packages, tests, tkinter, docs)" {
        New-Item -ItemType Directory -Force $py | Out-Null
        $xd = @('Lib\site-packages', 'Lib\test', 'Lib\tests', 'Lib\tkinter', 'Lib\idlelib', 'Lib\turtledemo', 'Doc', 'Tools', 'tcl', 'include', 'libs', 'Scripts') | ForEach-Object { "$BasePython\$_" }
        robocopy $BasePython $py /E /XD @xd '__pycache__' /XF '*.pyc' 'NEWS.txt' /NFL /NDL /NJH /NJS /NP | Out-Null
        if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
        $global:LASTEXITCODE = 0
    }
}

# ---- 2. venv --------------------------------------------------------------------------------------
Step 2 "virtualenv"
if (Test-Path $vpy) { Write-Host '  already there' } else {
    Act "$py\python.exe -I -m venv $venv" { & "$py\python.exe" -I -m venv $venv; if ($LASTEXITCODE) { throw 'venv failed' } }
}

# ---- 3. pinned wheels -----------------------------------------------------------------------------
Step 3 "wheels, pinned and hash-checked (requirements.lock)"
Act "pip install --only-binary :all: --require-hashes --no-deps -r requirements.lock" {
    & $vpy -I -m pip install --disable-pip-version-check --only-binary ':all:' --require-hashes --no-deps -r "$here\ocr-helper\requirements.lock"
    if ($LASTEXITCODE) { throw 'pip install failed (hash mismatch or no network)' }
}

# ---- 4. helper script -----------------------------------------------------------------------------
Step 4 "helper script"
Act "copy ocr_helper.py -> $Root\helper\" {
    New-Item -ItemType Directory -Force "$Root\helper" | Out-Null
    Copy-Item "$here\ocr-helper\ocr_helper.py" "$Root\helper\ocr_helper.py" -Force
}

# ---- 5. model + hashes ----------------------------------------------------------------------------
Step 5 "OCRia-nano-1 model, then its SHA-256 list"
if (-not (Test-Path "$pkg\manifest.json")) {
    if (-not $AcceptModelLicense -and -not $DryRun) {
        throw 'The model has its own licence (OpenRAIL-M style, personal use is fine; see OCR-HANDOFF.md). Re-run with -AcceptModelLicense to download it.'
    }
    Act "lit models pull ocria-nano into $models (LITEPARSE_MODEL_DIR)" {
        $env:LITEPARSE_MODEL_DIR = $models
        & $vpy -I -c "from liteparse import models; print(models.pull('ocria-nano', quiet=True))"
        if ($LASTEXITCODE) { throw 'model pull failed' }
    }
} else { Write-Host '  model already there' }
Act "write $hashFile (sha256 of every model file, relative paths)" {
    $lines = Get-ChildItem $pkg -Recurse -File | Sort-Object FullName | ForEach-Object {
        $rel = $_.FullName.Substring($pkg.Length + 1)
        '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $rel
    }
    if ((Test-Path $hashFile) -and -not $ResetHashes) {
        $old = (Get-Content $hashFile | Where-Object { $_ -and -not $_.StartsWith('#') }) -join "`n"
        if ($old -ne ($lines -join "`n")) { throw "$hashFile exists and the model files differ from it. Investigate, or re-run with -ResetHashes if you updated the model on purpose." }
        Write-Host '  hashes unchanged'
    } else {
        $hdr = "# SHA-256 of every file in models\ocria-nano, recorded $(Get-Date -Format s). ocr_helper.py checks all of them at every start."
        [IO.File]::WriteAllLines($hashFile, @($hdr) + $lines, (New-Object Text.UTF8Encoding($false)))
        Write-Host "  recorded $($lines.Count) files"
    }
}

# ---- 6. read ACLs for the AppContainer --------------------------------------------------------------
Step 6 "read-only access for the AppContainer '$acName' (no write anywhere, no network)"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class AcSid {
  [DllImport("userenv.dll", CharSet = CharSet.Unicode)] static extern int DeriveAppContainerSidFromAppContainerName(string name, out IntPtr sid);
  [DllImport("advapi32.dll", CharSet = CharSet.Unicode)] static extern bool ConvertSidToStringSid(IntPtr sid, out string str);
  [DllImport("advapi32.dll")] static extern IntPtr FreeSid(IntPtr sid);
  public static string Get(string name) {
    IntPtr sid; if (DeriveAppContainerSidFromAppContainerName(name, out sid) != 0) throw new Exception("derive failed");
    string s; ConvertSidToStringSid(sid, out s); FreeSid(sid); return s;
  }
}
'@
$acSid = [AcSid]::Get($acName)
Write-Host "  AppContainer SID (derived, no profile is created): $acSid"
if ($SkipAcl) { Write-Host '  skipped (-SkipAcl)' } else {
    Act "icacls $Root /grant *${acSid}:(OI)(CI)(RX)" {
        icacls $Root /grant "*${acSid}:(OI)(CI)(RX)" | Out-Null
        if ($LASTEXITCODE) { throw 'icacls failed' }
    }
}

# ---- 7. firewall ----------------------------------------------------------------------------------
Step 7 "Windows Firewall: block outbound for the helper's python (defence in depth; the AppContainer has no network anyway)"
$progs = @($vpy, "$py\python.exe", "$py\pythonw.exe", "$venv\Scripts\pythonw.exe")
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if ($SkipFirewall) { Write-Host '  skipped (-SkipFirewall)' }
elseif (-not $isAdmin -and -not $DryRun) {
    Write-Host '  NOT elevated: skipped. Re-run this script from an elevated PowerShell to add the rules (steps 1-6 are idempotent).' -ForegroundColor Yellow
} else {
    foreach ($p in $progs) {
        $n = "$fwName ($([IO.Path]::GetFileName([IO.Path]::GetDirectoryName($p)))\$([IO.Path]::GetFileName($p)))"
        Act "New-NetFirewallRule -DisplayName '$n' -Direction Outbound -Action Block -Program $p -Profile Any" {
            if (-not (Get-NetFirewallRule -DisplayName $n -ErrorAction SilentlyContinue)) {
                New-NetFirewallRule -DisplayName $n -Direction Outbound -Action Block -Program $p -Profile Any | Out-Null
            } else { Write-Host '    rule exists' }
        }
    }
}

Write-Host ''
Write-Host $(if ($DryRun) { 'Dry run finished: nothing was changed.' } else { 'Done. Rebuild + install the mod as usual; the helper starts on the first picture lookup.' }) -ForegroundColor Green
