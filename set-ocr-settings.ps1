# Writes the OCR settings defaults for radial-window-switcher (a registry install does not add new settings). Run elevated.
$k = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods\radial-window-switcher'
$log = 'D:\Computer_Science\projects\windhawk-mods\wt\ocr\set-ocr-settings.log'
New-ItemProperty -Path "$k\Settings" -Name 'ocrEnabled' -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path "$k\Settings" -Name 'ocrMinWords' -Value 4 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path "$k\Settings" -Name 'ocrIdleSeconds' -Value 120 -PropertyType DWord -Force | Out-Null
$now = [int][DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
Set-ItemProperty -Path $k -Name 'SettingsChangeTime' -Value $now -Type DWord
"$(Get-Date -Format s) ocr settings written, SettingsChangeTime=$now" | Out-File $log -Append -Encoding ascii
