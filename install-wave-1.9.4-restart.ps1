# Run elevated. Installs dock 1.9.4 (install-wave-1.9.4.ps1), then at once stops the shell Explorer (the owner of
# Shell_TrayWnd) so no click can reach a handler the unloading 1.9.3 left behind. Winlogon restarts the shell
# unelevated by itself (AutoRestartShell=1). Other explorer.exe processes are not touched.
$s = $PSScriptRoot
Add-Type -Namespace W -Name U -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, IntPtr w);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
'@
$tray = [W.U]::FindWindow('Shell_TrayWnd', [IntPtr]::Zero); $shellPid = 0
if ($tray -ne [IntPtr]::Zero) { [void][W.U]::GetWindowThreadProcessId($tray, [ref]$shellPid) }
& "$s\install-wave-1.9.4.ps1" | Out-Null
$r = Get-Content "$s\install-wave-1.9.4-result.txt"
if ($shellPid -and ($r -contains 'ok')) { Stop-Process -Id $shellPid -Force; Add-Content "$s\install-wave-1.9.4-result.txt" "shell $shellPid stopped for a clean reload" }
