# HANDOFF: POLISH builder, round 2 (2026-12-01): R2-6 b/c/d + call guard (nothing committed)
Crate as before; build with `CARGO_TARGET_DIR=target-polish`. All 6 test binaries pass (`cargo test`, 43 tests + 3 ignored).
QA tools: `qa\polish\shots.sh <dir> [debug|release] [states]` and `python qa\polish\diff.py A B` (pixel diff).

## New files
- ui/drag.rs: pinned-tile drag (R2-6b). Tile lifts after 6 px as a flat 2D ghost (same atlas brush, x1.06, shadow); pinned
  cells slide frame-stepped to the previewed slots (the gap opens where it lands); a library tile rolls the favourites back in
  and pins at the slot (only when at least one pin exists). Drop -> App::set_pins -> sys::pins::save + build_flow. Esc / lost
  capture / hide = cancel.
- ui/a11y.rs: UIA provider (R2-6c). Per-window flat snapshot (name, control type, screen rect, focus, help, value) behind a
  Mutex; Root (Simple+Fragment+FragmentRoot) and Frag (Simple+Fragment, Invoke via Invoker); Invoke/SetFocus posted back as
  WM_A11Y (WM_APP+40). Focus-changed events raised on publish, never while answering WM_GETOBJECT (deadlocks the client).
- ui/access.rs: element lists for Start (tiles `pin:`/`tile:<id>` keys, phone controls, notifications, tabs, rail, console,
  menu items) and the float (controls rows + its face), names (ph_label), tooltips (500 ms, instant within 800 ms of the last
  one; Start: places, Power, notification x, Answer/Decline/End; float: pin, size, put back, nav keys, rotate, shot).
## Changed files
- app.rs: press_at + drag wiring, Alt+Shift+Arrow (move_pin, grid_target split out of arrow), set_pins (menu Pin/Unpin too),
  qa_mods, tips, a11y hooks (a11y_message first in on_message; a11y_after in wndproc), T_TIP, T_TRIM (1.5 s after hide:
  Scene::release_hidden = Gfx::trim), call guard in refresh/tick/End/Reject/CallDismiss.
- gfx.rs: D3D flag PREVENT_INTERNAL_THREADING_OPTIMIZATIONS; trim(); in-place redraws (redraw/redraw_brush/draw_into);
  measure_with (one scratch surface); sprite_at; text_scale (UISettings.TextScaleFactor, QA override HOLO_TEXT_SCALE) applied
  in layout (not to icon glyphs); fit_layout (text in fixed boxes grows only as far as the box holds it); fit_size.
  Fixed a leak: PushLayer params (ManuallyDrop mask/brush) were never released -> every face redraw kept its target alive.
- scene.rs: nine-grid shape, 1/4-res glows + gloss, slices 1-6 share a surface, tight atlas packing (overlays as children
  on the PAD frame), persistent atlas redrawn in place, tooltip sprite, drag/slides fields. phone.rs: unknown-call card,
  date placed after the link word, notification pills fit their card. menu.rs: dynamic width. wings.rs: label box to the tile
  bottom when scaled. model.rs: CallGuard (+3 tests). float/: tip sprite + hooks, `float-tip` QA state. Cargo: UI_ViewManagement,
  Win32_UI_Accessibility.

## Memory (release QA, 1536x864, backdrop dropped; `--qa-shot mem x.png`, HOLO_MEM_OP=face|rail|...)
Before: installed app 186.6 MB private while hidden (layer leak, +71 MB per 240 face redraws); QA open 91-129 MB.
After: open 90 MB, after a burst of use 99 MB, hidden (after T_TRIM) 67 MB. Reopen is instant (surfaces kept). Releasing the
atlas while hidden was tried: no further private saving and 45-100 ms rebuild, so dropped. Floor: D3D+D2D devices ~28 MB.

## QA (never normal mode)
States added: drag-pin drag-lib tip float-tip call-dismissed call-unknown mem. --qa-keys steps: down:x;y move:x;y up:x;y
mods:N (1 Ctrl 2 Shift 4 Alt) uia[:automation id] (a real UIA client on another thread walks the window and invokes).
Results: 100% shots identical to round-2 baseline (max channel diff <=16 on <0.01% px; drag-stretch differs only in clock/date);
probe 0 mismatches; uia: 165 elements all named, Invoke rail:S jumps; 150% text: no clipped text (qa\polish\ts150).
## Known gaps
- Not verified live: Narrator, real drag feel, Alt+Shift (also the input-language hotkey) on the user's machine.
- At 150% dense phone-face/tile text grows only partly (fit-to-box); dates may ellipsize. Float UIA not client-tested (QA has
  no float window); its element list is the same code path.
- Text scale is read at Gfx creation (rebuilds on DPI change); a live Settings change needs a restart of the app.
