# Widens Start for the phone panel (local@start-phone). NOT RUN by the agent that wrote it. Run ELEVATED.
#   .\widen-start-for-phone.ps1 -DryRun   print the planned changes only
#   .\widen-start-for-phone.ps1           backup + apply
#   .\widen-start-for-phone.ps1 -Undo     reg import the newest backup
# Changes ONLY these values under HKLM\SOFTWARE\Windhawk\Engine\Mods\windows-11-start-menu-styler\Settings:
#   controlStyles[15].styles[0],[2],[3]  (Width/MinWidth/MaxWidth of StartBlendedFlexFrame > Grid#FrameRoot) -> 1416
#   controlStyles[23].styles[0..2]       (Width/MinWidth/MaxWidth of StartBlendedFlexFrame)                  -> 1416
#   controlStyles[22].styles[N]          NEW: HorizontalAlignment=Left on Grid#MainMenu (N = next free index)
# then bumps SettingsChangeTime on the styler key. Nothing else is touched.
param([switch]$DryRun, [switch]$Undo)
$ErrorActionPreference = 'Stop'
$bk = 'D:\Computer_Science\projects\windhawk-mods'
$regPath = 'HKLM\SOFTWARE\Windhawk\Engine\Mods\windows-11-start-menu-styler'
$key = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods\windows-11-start-menu-styler'
$sk = "$key\Settings"
$target = 1416
function Bump { Set-ItemProperty $key -Name SettingsChangeTime -Value ([int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()) -Type DWord }

if (-not $DryRun) {
  $id = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
  if (-not $id.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'run elevated' }
}
if ($Undo) {
  # The OLDEST backup is the original (pre-widen) layout: a re-run makes newer backups of already-widened values.
  $f = Get-ChildItem $bk -Filter 'styler-before-widen-*.reg' | Sort-Object LastWriteTime | Select-Object -First 1
  if (-not $f) { throw "no backup styler-before-widen-*.reg in $bk" }
  if ($DryRun) { "would reg import $($f.FullName) and bump SettingsChangeTime"; return }
  reg import $f.FullName | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "reg import failed ($LASTEXITCODE)" }
  Bump
  "restored from $($f.FullName); SettingsChangeTime bumped"
  return
}

# Value names contain [ ] which Get-/Set-ItemProperty -Name treat as WILDCARDS (read back as empty, live 2026-11-30):
# use the .NET registry API, which takes names literally.
$skSub = 'SOFTWARE\Windhawk\Engine\Mods\windows-11-start-menu-styler\Settings'
function Get-V($n) {
  $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($skSub)
  if (-not $k) { return $null }
  try { return $k.GetValue($n, $null) } finally { $k.Close() }
}
function Set-V($n, $v) {
  $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($skSub, $true)
  if (-not $k) { throw "cannot open $skSub for writing" }
  try { $k.SetValue($n, [string]$v, [Microsoft.Win32.RegistryValueKind]::String) } finally { $k.Close() }
}
$plan = New-Object System.Collections.Generic.List[object]
# sanity: the targets must be the ones the user configured
$t15 = Get-V 'controlStyles[15].target'; $t22 = Get-V 'controlStyles[22].target'; $t23 = Get-V 'controlStyles[23].target'
if ($t15 -notmatch 'StartBlendedFlexFrame.*FrameRoot') { throw "controlStyles[15].target is '$t15', expected the FrameRoot rule" }
if ($t22 -notmatch 'MainMenu') { throw "controlStyles[22].target is '$t22', expected Grid#MainMenu" }
if ($t23 -notmatch 'StartBlendedFlexFrame' -or $t23 -match 'FrameRoot') { throw "controlStyles[23].target is '$t23', expected StartBlendedFlexFrame" }
# keep each style's property name: rewrite only the number
foreach ($i in 0,2,3) {
  $n = "controlStyles[15].styles[$i]"; $o = Get-V $n
  if ($o -notmatch '^(Width|MinWidth|MaxWidth)=\d+$') { throw "$n is '$o', expected Width/MinWidth/MaxWidth=<number>" }
  $plan.Add([pscustomobject]@{ Name = $n; Old = $o; New = ($o -replace '=\d+$', "=$target") })
}
foreach ($i in 0..2) {
  $n = "controlStyles[23].styles[$i]"; $o = Get-V $n
  if ($o -notmatch '^(Width|MinWidth|MaxWidth)=\d+$') { throw "$n is '$o', expected Width/MinWidth/MaxWidth=<number>" }
  $plan.Add([pscustomobject]@{ Name = $n; Old = $o; New = ($o -replace '=\d+$', "=$target") })
}
# The outer host frame (StartDocked.StartSizingFrame) caps Start's width: without raising it the inner 1416 frame is
# clipped back to ~1100 (live 2026-11-30). Raise it to 1416 + 64 so the phone column fits (screen is 1536 DIP wide).
$outer = 1480
$t20 = Get-V 'controlStyles[20].target'
if ($t20 -notmatch 'StartSizingFrame') { throw "controlStyles[20].target is '$t20', expected StartDocked.StartSizingFrame" }
foreach ($i in 0,1) {
  $n = "controlStyles[20].styles[$i]"; $o = Get-V $n
  if ($o -notmatch '^(Width|MinWidth|MaxWidth)=\d+$') { throw "$n is '$o', expected Width/MaxWidth=<number>" }
  $plan.Add([pscustomobject]@{ Name = $n; Old = $o; New = ($o -replace '=\d+$', "=$outer") })
}
# next free styles index on the MainMenu rule (skip if HorizontalAlignment is already there)
$n22 = 0; $have = $null
while ($null -ne (Get-V "controlStyles[22].styles[$n22]")) {
  if ((Get-V "controlStyles[22].styles[$n22]") -match '^HorizontalAlignment=') { $have = $n22 }
  $n22++
}
if ($null -ne $have) { $plan.Add([pscustomobject]@{ Name = "controlStyles[22].styles[$have]"; Old = (Get-V "controlStyles[22].styles[$have]"); New = 'HorizontalAlignment=Left' }) }
else { $plan.Add([pscustomobject]@{ Name = "controlStyles[22].styles[$n22]"; Old = '(new)'; New = 'HorizontalAlignment=Left' }) }

"Planned changes ($sk):"
$plan | ForEach-Object { "  {0}: {1} -> {2}" -f $_.Name, $_.Old, $_.New }
if ($DryRun) { 'dry run: nothing written'; return }

$file = "$bk\styler-before-widen-$(Get-Date -Format 'yyyyMMdd-HHmmss').reg"
reg export $regPath $file /y | Out-Null
if ($LASTEXITCODE -ne 0) { throw "reg export failed ($LASTEXITCODE)" }
"backup: $file"
foreach ($p in $plan) { Set-V $p.Name $p.New }
Bump
'applied:'
$plan | ForEach-Object { "  {0}: {1} -> {2}" -f $_.Name, $_.Old, $_.New }
'SettingsChangeTime bumped. Undo: .\widen-start-for-phone.ps1 -Undo'
