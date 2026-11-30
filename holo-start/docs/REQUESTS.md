# Interface requests (UI builder -> parent / SYSTEM builder)

## R1 (UI, 2026-11-30) handoff: let the UI extend a running hand-off
`sys::handoff::to_command_palette(text)` takes the whole text up front. Characters typed while Command Palette starts
(up to 1.5 s) currently reach Start's still-focused (invisible) window; the UI buffers them and, when Command Palette
takes the foreground, re-types them itself ~260 ms later with SendInput (sys::handoff::unicode_inputs). This can race
the hand-off thread's own first character. Proposed addition (no change to the existing signature):
`pub fn extend(text: &str)` appends to the pending hand-off's text if it has not typed yet (returns false if it has),
so the UI can pass every character to one hand-off.

### R1 RESOLVED (SYS, round 2): `sys::handoff::extend(text) -> bool` + `sys::handoff::pending() -> bool`
One global pending hand-off; every character is typed by the hand-off thread, once, in the order given.
`extend` is accepted while the hand-off waits for Command Palette AND for `handoff::TAIL` (500 ms) after its first
SendInput while Command Palette is still in front (later characters are typed right after, in order). Returns false
when no hand-off is running. UI change still needed (app.rs, UI/POLISH owner) in the char handler:
`if let Some(late) = &mut self.handoff { if !sys::handoff::extend(&ch.to_string()) { late.push(ch); } return; }`
so `late` (re-typed by finish_handoff) only ever holds characters the hand-off refused (normally none).

## R2 (SYS, 2026-11-30) PHONE-HUB-CONTRACT addition for the parent / phone agent to confirm (R2-4)
Section 3, new allowed action: `key {key: "back"|"home"|"recents"|"vol_down"|"vol_up"}`
e.g. `{"v":1,"ts":..,"nonce":"..","action":"key","key":"back"}`. Agent maps it to the phone's global actions
(Accessibility GLOBAL_ACTION_BACK/HOME/RECENTS; volume via AudioManager.adjustStreamVolume or the a11y service).
Not rate limited as sensitive; unknown key -> ignored with a result {ok:false, code:"bad_key"}.
Holo side is built: `PhoneAction::Key(PhoneKey::{Back,Home,Recents,VolDown,VolUp})`.

## R3 (SYS, 2026-11-30) parent: commit the WebView2 loader despite .gitignore `*.dll`
`git add -f install/webview2/WebView2Loader.dll` (x64, copied from phone-hub topbar third-party, BSD LICENSE.txt +
NOTICE.txt alongside). install.ps1 ships it to D:\apps\HoloStart\bin\webview2\.
