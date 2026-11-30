# Settings round 1. Run ELEVATED. Backs up HKLM\SOFTWARE\Windhawk first, then sets values.
$ErrorActionPreference = 'Stop'
$backup = 'D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-settings-round1.reg'
$resultFile = Join-Path $PSScriptRoot 'apply-result.txt'
$log = New-Object System.Collections.Generic.List[string]
function Say($m){ $log.Add($m); Write-Host $m }

$id = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Say 'ABORT: not elevated'; $log | Set-Content $resultFile; exit 1 }

if (Test-Path $backup) { Remove-Item $backup -Force }
& reg.exe export 'HKLM\SOFTWARE\Windhawk' $backup /y | Out-Null
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $backup) -or (Get-Item $backup).Length -lt 1024) {
    Say "ABORT: backup export failed ($backup)"; $log | Set-Content $resultFile; exit 1 }
Say "Backup OK: $backup"

$base = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods'
$now = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$changed = @{}

# mod, where ('Settings' or 'Mod'), name, value, type
$changes = @(
  @('windows-animations','Settings','minimize_restore.duration_ms',270,'DWord'),
  @('windows-animations','Settings','close.duration_ms',200,'DWord'),
  @('windows-animations','Settings','window_switch.duration_ms',160,'DWord'),
  @('local@hot-corners','Mod','LoggingEnabled',0,'DWord'),
  @('local@panel-split','Mod','LoggingEnabled',0,'DWord'),
  @('local@tray-bridge','Mod','LoggingEnabled',0,'DWord'),
  @('radial-window-switcher','Mod','LoggingEnabled',0,'DWord')
)
foreach ($c in $changes) {
    $mod,$where,$name,$val,$type = $c
    $key = if ($where -eq 'Settings') { "$base\$mod\Settings" } else { "$base\$mod" }
    if (-not (Test-Path $key)) { Say "SKIP $mod (key missing)"; continue }
    $old = (Get-ItemProperty $key -Name $name -ErrorAction SilentlyContinue).$name
    Set-ItemProperty -Path $key -Name $name -Value $val -Type $type
    Say "$mod  $name  $old -> $val"
    $changed[$mod] = $true
}
foreach ($mod in $changed.Keys) {
    Set-ItemProperty -Path "$base\$mod" -Name 'SettingsChangeTime' -Value $now -Type DWord
    Say "$mod SettingsChangeTime = $now"
}
Say 'Done.'
$log | Set-Content $resultFile -Encoding UTF8
