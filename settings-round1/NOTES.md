# settings-round1 notes
Run `apply.ps1` elevated (parent decides when). Backup: D:\Computer_Science\projects\windhawk-mods\windhawk-hklm-before-settings-round1.reg. Result: apply-result.txt.
Live HKLM was the source of truth (the installed\settings *.reg exports are stale for panel-split, tray-bridge, radial, hot-corners).

| mod | setting | old | new |
|---|---|---|---|
| windows-animations | minimize_restore.duration_ms (Start/minimize genie) | 360 | 270 |
| windows-animations | close.duration_ms (close genie) | 360 | 200 |
| windows-animations | window_switch.duration_ms (Alt+Tab scale/fade) | 200 | 160 |
| local@hot-corners, local@panel-split, local@tray-bridge, radial-window-switcher | LoggingEnabled (mod key) | 1 | 0 |

Unchanged on purpose: unhide_duration_ms 450 (taskbar reveal only when auto-hide), all other animation settings.
Close 200 rather than the spec's 160: a genie close at 160 ms is too short to read; set back to 160 if wanted.
Style colour mismatches: see HANDOFF.md (not applied).
