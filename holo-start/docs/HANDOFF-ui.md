# HANDOFF: UI builder, round 1 (2026-11-30)

Crate `D:\Computer_Science\projects\windhawk-mods\holo-start` (nothing committed). UI = `src/main.rs`, `src/ui/*` (~4.5k
lines). Cargo.toml: added feature `Win32_System_SystemInformation` only. Builds clean (debug + release, `CARGO_TARGET_DIR=target`).

## File map (src/ui)
- mod.rs: entry; per-monitor DPI v2 + COM STA; `--qa-*` -> qa.rs, else app.rs.
- host.rs: window class/creation (WS_EX_NOREDIRECTIONBITMAP|TOOLWINDOW|TOPMOST, no taskbar button), DispatcherQueue, DesktopWindowTarget; off-screen origin for QA.
- gfx.rs: D3D11/D2D/DWrite devices, CompositionGraphicsDevice, `sprite/surface_at` (rasterised at device scale), Painter (text, icons, gradients, CSS-like box-shadow, layers; per-draw brush caches).
- math.rs: CSS-convention 4x4 matrices (`M4`), project/unproject for hit testing, cubic-bezier(0.23,1,0.32,1).
- model.rs: Model (apps, pins, phone, tab, reply state), Target/Ph ids, prototype sample phone, app colours.
- wings.rs: drum layout/paint ported 1:1 from mixa.js (layout, paintFlow, gate, railSync), tile/chip/header/hover/focus drawing. No pins -> drum starts at "All apps" with "Right-click one to pin it".
- phone.rs: phone face (bg once, content on change), island pill, slices, gloss; returns hit rects.
- scene.rs: the Composition tree (shape+DropShadow, clipped stage, perspective world, phone rig with 7 slices, wings in ONE atlas surface, rail, console, menus), hover/focus overlays, tilt spring + drum scroll step, entrance_at(t), hit testing.
- menu.rs: app / account / power menus.
- app.rs: resident App: WM_HOLO_TOGGLE (keyboard open, instant) / HoloStart.Toggle (pointer open, entrance <= 320 ms), close on focus loss/Esc/launch, keyboard model (arrows drum-grid then geometric, Enter, Ctrl+Shift+Enter, Shift+F10/Menu, PgUp/PgDn/Home/End, Tab, Esc innermost), inline reply, typing hand-off (buffers late chars), vsync frame thread (DwmFlush, parked when idle), icons + launches on worker threads, phone hub refresh, safe_mode -> no hook, bar_island_rect centring, working-set trim on hide, panics caught per message -> crash.log.
- capture.rs: Windows.Graphics.Capture `CreateFromVisual` -> staging texture -> PNG (WIC); image loader.
- qa.rs: QA modes (below).

## How to run (never the normal mode while the user works: it takes the Win key)
```
export RUSTUP_HOME='D:\dev-cache\rustup' CARGO_HOME='D:\dev-cache\cargo' PATH="/d/dev-cache/cargo/bin:$PATH" CARGO_TARGET_DIR=target
cargo build -q
D:\Computer_Science\projects\windhawk-mods\holo-start\docs\qa\ui\shots.sh [state...]     # all states -> qa\ui\<state>.png (1536x864, prototype wallpaper)
target\debug\holo-start.exe --qa-shot <state> <out.png> [WxH] [--qa-phone island.json] [--qa-pctracker dir] [--qa-pins none|a,b] [--qa-wallpaper img]
target\debug\holo-start.exe --qa-shot keys out.png --qa-keys "open,Right,Down,click:605;341,c:hi,Enter,rclick:320;200,Down,Enter,Esc"
```
States: home library jump-S end keys call-ringing call-live dnd-on offline reconnecting morph-mid pointer-open apps menu power
account reply sent empty hover probe. `probe` (also library/keys) self-checks hit testing (every focusable's centre hits itself)
and prints memory; `HOLO_MEM=1` prints memory per build stage. `--qa-keys` drives the real App (keyboard model, clicks,
actions) off-screen; side effects (launch, phone actions, pins save, session, hand-off) are logged, never performed.
Nothing appears on screen: QA window is outside every monitor, WS_EX_NOACTIVATE, class HoloStart.QA.

## Known gaps / differs from the prototype
- Not verified live (D12): real Win-key open/close, foreground activation from the hook message (AttachThreadInput fallback),
  WA_INACTIVE close, wheel/touchpad feel, hand-off timing, DPI change between monitors, frame pacing.
- Memory: QA process ~126 MB working set / ~95 MB private (D3D device alone ~32 MB). Real app trims its working set on hide;
  private bytes stay ~90-100 MB, above the 80 MB target if counted as private.
- Hover transitions: tiles fade (180 ms); phone/console/rail hover is an instant redraw. Icon lift on hover not done.
- Box shadows are stacked-ring approximations; the shape/phone shadows use DropShadow (no negative spread).
- Island ring pulse/glow breathe are Composition loops while ringing (stopped on close).
- No UI Automation (screen-reader names), no tooltips for icon-only console buttons, no Windows text scaling, no pin drag
  reorder (spec 6.4), no IME in the reply box, no Ctrl+Shift+P / floating phone (round 2).
- Device-lost (GPU reset) is not handled (scene would need a rebuild).
- Typing hand-off: late characters are re-typed by the UI via SendInput ~260 ms after Command Palette takes the
  foreground (race with sys hand-off); request R1 in REQUESTS.md for `handoff::extend`.
- QA renders with a wallpaper backdrop only (no top bar/dock); bloom centred on screen (live: on the bar's pill rect).
