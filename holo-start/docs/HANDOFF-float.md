# HANDOFF: FLOAT builder, round 2 (2026-11-30): floating phone, liquid drag-out, hang/dock (R2-1, R2-2, R2-5)

Crate `D:\Computer_Science\projects\windhawk-mods\holo-start` (nothing committed). Builds clean with `CARGO_TARGET_DIR=target-float`
(only round-1 warnings left). `cargo test --bin holo-start float` = 2 geometry tests.

## New files (src/ui/float)
- mod.rs: `Float` state (Saved {mode,x,y,land,top,size,hung,open} in data_dir\settings.json key "float", other keys kept),
  layout (chrome 1x, screen 264x540 zoomed by S/M/L 0.86/1/1.16, landscape 540x264), Composition tree (goo ShapeVisual,
  magnet glow, phone: body+DropShadow / chrome / clipped screen / island pill + ring pulse, magnet outline), hit test.
- liquid.rs: neck / tongue / silhouette / edge / edgeR ported 1:1 from _overlay.js; `to_path` = D2D path geometry ->
  CompositionPath via an `#[implement]` IGeometrySource2DInterop.
- engine.rs: the drag engine 1:1 (out of Start, snap + spring recoil, cancel = neck pulls it home, magnet -> dock, pull
  springs back < 130 px / tears free, floating -> dock, tweens, wobble). Side effects queued as `Ev`.
- draw.rs: Island-bloom look (.po-*): body (hung = concave fillets into the top edge), top row (dot, name, live pill,
  battery), controls row (Hub/Mirror, pin, S/M/L, put back), mirror nav row (Back Home Recents | Vol- Vol+ Rotate Shot),
  Hub screen = Start's face via `phone::draw_face_h`, Mirror placeholder (status pill: connecting / live / failed).
- glue.rs: `impl App`: the float window (class HoloStart.Phone, same thread, same Compositor, wndproc = app::wndproc,
  DesktopWindowTarget isTopmost=false so the WebView2 child shows), compact window around the phone, whole-monitor
  window only while liquid is on screen, input/keyboard (Tab/Enter/Esc, reply typing, Ctrl+Shift+P = put back),
  Start->float hand-over (press on Ph::Face, 10 px, capture moves to the float window), bar pill sync, mirror lifetime
  (sys::mirror::Mirror + hub.request_panel, destroyed when Mirror is not shown, hidden during drags), phone_open.json
  (hub.on_open -> WM_APP+10), ringing call raises a non-topmost phone.
- mirror.rs: MState (placeholder status), rounded clip region for the WebView child. qa.rs: the QA states below.

## Hooks in existing files (all marked "round 2")
- app.rs: `pub float` field; float_init() after startup; on_message -> float_route first; WM_FRAME also steps the float;
  WM_MOUSEMOVE/LBUTTONDOWN/UP drag-out press hooks; Ctrl+Shift+P pops out; Ph::Mirror / Ph::App open the floating
  phone (R2-5, no more panel_open show:true); hide() keeps the bar pill hidden while the phone hangs; refresh_phone ->
  float_refresh; pub(super) on wndproc/show/hide/kick/act/effect/phone_action/send_reply/tick_quiet/pressed.
  Also R1 (coordinator request): on_char passes late characters to `sys::handoff::extend` (late = refused only).
- phone.rs: `draw_face_h(.., sh)` (draw_face = draw_face_h(SH)). ui/mod.rs: `mod float`. qa.rs: setup pub(super), float states.
- Cargo.toml: `windows-core = "0.58"` (needed by #[implement]), feature `Win32_System_WinRT_Graphics_Direct2D`.

## Run (never normal mode)
```
export RUSTUP_HOME='D:\dev-cache\rustup' CARGO_HOME='D:\dev-cache\cargo' PATH="/d/dev-cache/cargo/bin:$PATH" CARGO_TARGET_DIR=target-float
cargo build -q && D:\Computer_Science\projects\windhawk-mods\holo-start\docs\qa\float\shots.sh [state...]   # -> qa\float\<state>.png
```
States: drag-stretch drag-snapped drag-cancel float-hub float-mirror float-land float-small float-large float-hung
float-hung-ringing float-pull float-magnet float-reduced. They drive the real engine + App glue with synthetic pointer
input on a fixed clock; the float tree is rendered into the QA root; a stand-in bar pill is drawn at the default spot.
`--qa-keys "open,click:738;140"` = Start's Mirror button opens the floating phone (logged effects only).

## Known gaps
- Not verified live (D12): real window placement/z-order, capture hand-over from Start, activation, DPI across monitors,
  WebView2 mirror (needs the agent's panel page), phone_open.json, bar pill hide/show while hung.
- The parent must still stop the top bar consuming status\phone_open.json (R2-5) and confirm the `key` action (REQUESTS R2).
- The phone stays on the monitor it was opened/dragged on (the overlay is one monitor); no cross-monitor drag.
- Compact window margins (28/16/48 px) swallow clicks right around the phone (needed for the fillets + shadow).
- Start does not yet show an "On desktop, bring back" cradle while the phone is out (7.2); its phone still works.
- Rotate is instant (no 220 ms frame animation); typing focus hint for the mirror not shown; no UIA names on the float
  (POLISH R2-6c); S size ellipsizes the name in the top row (as the prototype).
- Mirror button hidden only in the float when WebView2 is missing; Start's face still shows it (falls back to Hub).
