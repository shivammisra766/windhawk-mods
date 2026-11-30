# Holo Start: build brief (round 1). Read this whole file once; it is short on purpose.

## What
A native Windows 11 Start replacement in Rust that looks and behaves like the prototype concept **"Holo in bloom"**:
Start blooms out of the top bar's island as one near-black liquid shape; inside it Holo's 3D phone hangs from the
island, flanked by curved glass-tile wings that hold the favourites and the whole A-Z library. Windows' own Start and
Start search are already disabled on this machine (deny-execute ACLs); this app is the only Start.

## Spec (the source of truth, read only what your part needs)
- Prototype code: `D:\Computer_Science\projects\windhawk-mods\holo-start\design\concepts\mixa.js` (373 lines) and `mixa.css` (218 lines).
  Kit helpers it calls (phone fragments, icons, menus, keyboard model): `design\proto.js` (443 lines; read by line
  range via grep, not whole).
- Reference screenshots at 1536x864 logical: `design\.impeccable\review\v2\mixa\home.png, library-scrolled.png,
  jump-S.png, end.png, keys.png, call-ringing.png, call-live.png, dnd-on.png, morph-mid.png, pointer-open.png`
  (+ `s720-*` at 1280x720). Look at an image only when you need it; each costs context.
- UI rules (behaviour, keyboard map, motion, accessibility, visual language): `design\START-UI-DESIGN.md`,
  sections 6, 7.1, 8, 9, 10. Sections 7.2/7.3 (drag-out, floating phone, mirroring) are ROUND 2: not now.
- Phone data contract: `D:\build-rounds\windhawk\PHONE-HUB-CONTRACT.md` (64 lines).

## Decisions (user-approved, do not reopen)
- D1 Design = Holo in bloom (`mixa`). Match its structure, proportions, colours, motion. Native look must reach the
  screenshots' quality; where CSS did something the compositor cannot, get as close as possible and note it.
- D2 Rust 1.100 GNU toolchain. **windows crate pinned to 0.58** (newer ones need a full MinGW dlltool that is not
  installed). Env for every cargo command (bash):
  `export RUSTUP_HOME='D:\dev-cache\rustup' CARGO_HOME='D:\dev-cache\cargo' PATH="/d/dev-cache/cargo/bin:$PATH"`
- D3 Rendering = **Windows.UI.Composition** visual layer (DesktopWindowTarget on our own Win32 window), true 3D via
  visual TransformMatrix + perspective on a container, shapes via CompositionPathGeometry/ShapeVisual, text and
  icons drawn with Direct2D/DirectWrite into CompositionDrawingSurfaces (CompositionGraphicsDevice on a D2D device),
  blur/shadows via Composition effects/DropShadow where available. No WebView2, no web content in round 1.
- D4 One resident process. Window created hidden at start and kept; opening = show + (pointer only) entrance.
  Idle when hidden: 0% CPU (no timers/rAF), working set target < 80 MB.
- D5 Win key: low-level keyboard hook (sys::hook). Win tapped alone toggles Start; Win+X/E/D/L/arrows etc. keep
  working; Explorer must not see a lone Win press (mask it).
- D6 The dock's Start button and the top bar's island are Windhawk mods the PARENT will edit later. The app only
  accepts the registered message `HoloStart.Toggle` on its main window (class `HoloStart.Main`) and sends
  `HoloStart.Island` (hide/show the bar's pill). Meanwhile Start draws its own island pill exactly over the bar's
  pill (about 150x34 at top 8, centred: find the real rect at runtime if a top-bar window exists, else that default).
- D7 No search box. A printable key while Start is open closes Start and hands the character(s) to PowerToys
  Command Palette (sys::handoff: open `x-cmdpal:`, wait for its window, re-type).
- D8 Apps = the shell:AppsFolder list (same as Get-StartApps, 111 today), real icons, launch, Run as administrator
  (Ctrl+Shift+Enter, app menu; not for packaged apps), Open file location, Pin/Unpin.
- D9 Pins imported from Windows' own Start pins on first run if decodable
  (`%LOCALAPPDATA%\Packages\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\LocalState\start2.bin`);
  otherwise sys::pins::FALLBACK. Data folder `D:\apps\HoloStart\data` (sys::paths).
  **UPDATE 2026-11-30 (user):** no fallback list. First run = NO pins (empty); the user pins apps himself. start2.bin
  is encrypted (not importable). The UI needs an empty-favourites state: the wings start directly with the A-Z
  library, plus one quiet hint ("Right-click an app to pin it").
- D10 Phone hub per the contract: status\island.json (phone + drives sections), actions to control\phone\. The app
  name for the phone comes from the contract fields. "Mirror" and phone-app tiles send `panel_open {view, show:true}`
  / `app_launch` (the island's existing panel shows them in round 1).
- D11 Crash-proof: single instance; RegisterApplicationRestart; panics caught at the message-loop/frame boundary and
  logged to data_dir\crash.log; never a crash loop (if it crashed 3x in 60 s, start hidden and log, do not hook).
- D12 **Never disturb the user's desktop while testing.** The user is working on this PC right now.
  - Never run the app in its normal mode (it would grab the Win key). Tests use `--qa-*` modes only.
  - `--qa-shot <state> <out.png> [WxH]` must render the scene and save a PNG WITHOUT anything appearing on screen
    (e.g. Windows.Graphics.Capture of the root visual via GraphicsCaptureItem::CreateFromVisual, or a window placed
    outside every monitor and captured with CreateForWindow). States at least: home, library (scrolled),
    jump-S, call-ringing, call-live, dnd-on, offline. Phone states come from a `--qa-phone <file.json>` fixture.
  - Do not install anything, do not edit the registry, do not touch Windhawk, Explorer or PCTracker, do not write
    to %LOCALAPPDATA%\PCTracker except under a fixture copy you point the app at with `--qa-pctracker <dir>`.
- D13 Repo: `D:\Computer_Science\projects\windhawk-mods\holo-start` (branch feat/holo-start of the Windhawk mods
  repo). **Never commit, stash, reset or checkout**; the parent commits.

## Interface (the contract between the two builders)
`src/sys/*` is the system API (bodies are stubs now). Its public signatures are fixed; to change one, write the
request in `D:\Computer_Science\projects\windhawk-mods\holo-start\docs\REQUESTS.md` and keep compiling against the current one.
The UI calls only `crate::sys::*`. Messages: `sys::hook::WM_HOLO_TOGGLE`, registered `HoloStart.Toggle`.

## Ownership
- UI builder: `src/main.rs`, `src/ui/**`, `Cargo.toml` (only it adds dependencies/features), `assets/**`.
- SYSTEM builder: `src/sys/**`, `install/**`, `tests/**` (sys tests).
- Keep the crate compiling after every change you leave behind (the other builder builds the same crate). Use your
  own target dir to avoid lock waits: UI `CARGO_TARGET_DIR=target`, SYSTEM `CARGO_TARGET_DIR=target-sys`.

## Efficiency (tokens are expensive)
Read files by range; grep before reading; do not re-read files you wrote; look at images only to compare a state;
build with `cargo build -q 2>&1 | grep -E "^(error|warning: unused)" | head -40`. Never end your turn while a
command you started is still running.

## Done = report back (short)
What works, what does not, exact commands to reproduce your checks, screenshots paths (UI), anything the parent must
do (installs, mod edits), and open issues. Also write `D:\Computer_Science\projects\windhawk-mods\holo-start\docs\HANDOFF-<ui|sys>.md` (<= 60
lines: file map with one line per file, how to run, known gaps).

# ROUND 2 (2026-11-30). Round 1 is installed, committed (4e2d539) and passed the user's live test. D1-D13 still apply.
## Spec
- Floating phone + drag-out: `design\concepts\_overlay.js` (515 lines) + `_overlay.css` (143), and START-UI-DESIGN.md
  section 7.2 + 7.3 (now in scope). Island-bloom phone look (`design\concepts\bloom.css`, the `.phone`/island pill rules).
  Reference frames: `design\.impeccable\review\v2\drag2\*.png` (01-24 drag-out/hang/pull/cancel, 40-42 states).
## Decisions
- R2-1 Drag-out exactly as the prototype: liquid neck (path geometry, concave fillets, thins with distance, snaps with a
  spring), cancel by dropping back on Start, magnet zone around the island -> hangs from the top edge (its own island
  pill replaces the bar's via HoloStart.Island), short pull springs back, long pull tears free, floating -> island
  docks. Ctrl+Shift+P pops out. Reduced motion: no liquid, simple fades.
- R2-2 The floating phone is a separate top-level window of the SAME process (no new process except WebView2 while
  mirroring), and works with Start closed. Controls row: grip, name, battery, Hub/Mirror, always on top, S/M/L, put back.
  Hub = same content/actions as Start's phone. Remembers position/size/mode/hung in data_dir\settings.json.
- R2-3 Mirroring = WebView2 hosting the PCTracker agent's page, created ONLY while Mirror is shown and destroyed when it
  is hidden (no WebView2 processes otherwise). Handshake per PHONE-HUB-CONTRACT.md 3/4: panel_open {view:"mirror",
  nonce} -> status\phone_panel.json {nonce, port, ticket} -> navigate http://127.0.0.1:<port>/open?t=<ticket>&view=mirror
  [&pkg=..]; block every other origin; delete phone_panel.json after reading. WebView2Loader.dll x64 is at
  `D:\Computer_Science\projects\windhawk-mods\wt\phone-hub\topbar\third-party\webview2\x64\` (load it dynamically; ship it next to
  the exe under bin\webview2\; BSD licence file alongside). User data folder under data_dir\webview2.
- R2-4 FULL CONTROL mirroring: the phone side (Accessibility, input injection) is being built by ANOTHER agent. Our job:
  the page handles pointer input itself; our controls row buttons Back/Home/Recents/Vol-/Vol+ send control\phone
  actions `{"action":"key","key":"back|home|recents|vol_down|vol_up"}` (proposed contract addition, write it into
  REQUESTS.md for the parent to confirm), Rotate is local (frame swaps portrait/landscape), Screenshot = WebView2
  CapturePreview to clipboard (local).
- R2-5 The floating phone REPLACES the island's Ctrl+Alt+P panel: Holo consumes status\phone_open.json (contract 6:
  ts <= 30 s, delete after reading) and opens the floating phone on the requested view/pkg; Start's Mirror button and
  phone-app tiles open the floating phone (no longer panel_open show:true to the island). The parent edits the top bar
  to stop consuming phone_open.json.
- R2-6 Leftovers: (a) REQUESTS.md R1 typing hand-off order (handoff::extend or equivalent, characters never reordered
  or lost); (b) drag to reorder pinned tiles (and keyboard: Alt+Shift+arrows); (c) UI Automation names for every
  control, tooltips on icon-only buttons, Windows text scaling; (d) lower private memory toward 60-70 MB (measure with
  HOLO_MEM=1; the D3D device, atlas and drawing surfaces are the suspects).
## Ownership in round 2
- FLOAT builder: new `src/ui/float/**` (floating phone window, liquid drag-out, hang/dock), plus the minimal hooks it
  needs in existing ui files (note each in HANDOFF), Cargo.toml.
- SYS builder: `src/sys/**` (new `sys/mirror.rs` WebView2 host as a child HWND API the float window embeds,
  `sys/phone.rs` phone_open + panel ticket + key actions, handoff fix), install/** (ship WebView2Loader).
- POLISH builder (starts after FLOAT): R2-6 b/c/d in existing ui files.
- Same rules as round 1: never run normal mode (the app is INSTALLED and running now: use --qa-* only, and never
  kill or replace the installed D:\apps\HoloStart copy; the parent reinstalls).
