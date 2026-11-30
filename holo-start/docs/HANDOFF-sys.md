# HANDOFF: SYSTEM builder (round 1 + round 2, 2026-11-30)

Crate `D:\Computer_Science\projects\windhawk-mods\holo-start`. Contract signatures unchanged (additions only). Builds
clean with `CARGO_TARGET_DIR=target-sys`. Round-1 version of this file: `tools\sys2\HANDOFF-sys.round1.md`.

## File map
- src/sys/mod.rs: module list (+ private `util`). R2: `pub mod mirror`.
- src/sys/util.rs: wide strings, per-thread STA COM init, CSPRNG, SHA-256, atomic write, WinRT image decode.
- src/sys/paths.rs: data_dir / pctracker_dir + `set_data_dir`, `set_pctracker_dir` overrides (QA/tests).
- src/sys/apps.rs: AppsFolder enumerate / icon / launch (runas) / open_location; `image_file(path, px)`.
- src/sys/pins.rs: settings.json `pins`; first run = zero pins; start2.bin is encrypted (not importable).
- src/sys/hook.rs: WH_KEYBOARD_LL Win-tap state machine, masks lone Win (VK 0xE8), posts WM_HOLO_TOGGLE.
- src/sys/life.rs: single instance, restart, crash log + safe_mode, session/power, places, bar island, user info.
- src/sys/handoff.rs: x-cmdpal: hand-off. R2 (REQUESTS R1): ONE global pending hand-off; `extend(text) -> bool`
  appends while it waits for Command Palette and for `TAIL` (500 ms) after its first SendInput (still typed by the
  same thread, once, in order; never into a non-CmdPal window); `pending()`. A new to_command_palette abandons the old.
- src/sys/phone.rs: island.json watcher + actions (round 1). R2 additions:
  `PhoneAction::Key(PhoneKey::{Back,Home,Recents,VolDown,VolUp})` -> `{"action":"key","key":"back|..|vol_up"}`
  (proposed contract addition: REQUESTS.md R2); `PanelView {Hub, Mirror}`, `PhoneOpen {view, pkg}`, `PanelTicket`;
  `PhoneHub::request_panel(view, pkg, done)` = contract 3/4 handshake on a worker thread: panel_open {view, pkg} with
  our own nonce (NO "show") -> polls status\phone_panel.json (100 ms, 10 s) for that nonce, ignores other nonces,
  deletes ours -> done(Ok("http://127.0.0.1:<port>/open?t=<ticket>[&view=mirror][&pkg=..]")) or Err(msg).
  `PhoneHub::on_open(cb)` = R2-5: from then on the watcher consumes status\phone_open.json (deleted always; stale >30 s
  or >5 s future ignored) and calls cb(PhoneOpen) on a background thread. Before on_open the file is left alone.
  Pure helpers: write_panel_open, parse_panel_ticket (port 1..65535, URL-safe ticket, exp), panel_url,
  wait_panel_ticket, parse_phone_open, take_phone_open.
- src/sys/mirror.rs (R2-3): WebView2 host, hand-declared COM vtables (no new crate, no Cargo.toml change).
  `Mirror::create(parent, rect)` (child HWND class HoloStart.Mirror, async start), `on_event(cb)` (Ready,
  Navigated{ok,url}, Blocked(url), ProcessFailed, Failed), `hwnd`, `set_bounds`, `parent_moved`, `show`/`hide`
  (transient), `focus`, `navigate(url)` (only about:blank or http://127.0.0.1:<port>; that origin becomes the only
  one allowed for main frame + iframes; popups refused), `capture_png(done)`, `capture_to_clipboard(done)` ("PNG" +
  CF_DIB), `state`, `browser_pid`, `destroy` (= drop: Close + release env; browser exits ~0.3 s later).
  Free fns: `available()`, `runtime_version()`, `local_origin`, `is_allowed`, `png_to_dib`, `set_clipboard_png`,
  `loader_candidates()` (exe\webview2\, exe\bin\webview2\, debug only: crate install\webview2\). UDF data_dir\webview2.
  Settings: devtools/context menu/status bar/zoom/host objects off; background black. UI-thread (STA + msg loop) only.
- install/install.ps1: + step 2b copies install\webview2\{WebView2Loader.dll, LICENSE.txt, NOTICE.txt} to
  D:\apps\HoloStart\bin\webview2\ (uninstall -RemoveFiles already removes bin recursively).
- install/webview2/: WebView2Loader.dll x64 + BSD LICENSE.txt + NOTICE.txt (from phone-hub topbar third-party).
  `.gitignore` has `*.dll`: parent must `git add -f` it (REQUESTS R3).
- tests/: phone_parse, hook_logic, sys_misc (round 1); R2 phone_panel.rs (8 tests: ticket/URL, phone_open, key
  JSON, handshake with a fake agent + foreign nonce, hub request_panel + timeout, on_open consume rules, mirror
  origin rules, handoff idle) with fixtures phone_panel*.json, phone_open-*.json; mirror_probe.rs (ignored).

## How to run
```
export RUSTUP_HOME='D:\dev-cache\rustup' CARGO_HOME='D:\dev-cache\cargo' PATH="/d/dev-cache/cargo/bin:$PATH" CARGO_TARGET_DIR=target-sys
cargo test -q --test phone_panel --test phone_parse --test hook_logic --test sys_misc        # 37 tests
cargo test -q --test mirror_probe -- --ignored --nocapture --test-threads=1   # WebView2 off-screen probe
```
Probe (2026-11-30, runtime 158.0.4370.45): ready 488 ms; about:blank + local page load; foreign iframe and JS
redirect Blocked; CapturePreview PNG 400x800; browser process exited 272 ms after destroy; nothing on screen.

## For the FLOAT/UI side
- Mirror flow: hub.request_panel(Mirror, pkg, done) -> post URL to UI thread -> Mirror::create(float_hwnd, rect),
  on_event, navigate(url). Destroy on leaving Mirror view. Show the Mirror button only if `mirror::available()`.
- R2-5: call hub.on_open(cb posting a message) at startup; open the floating phone on view/pkg. Start's phone-app
  tiles may keep act(OpenApp(pkg)) (agent launches the app and writes phone_open.json {mirror, pkg} -> on_open) or
  open the float directly; Mirror button should open the float directly (act(Mirror) round-trips via the agent).
- If the float draws with a DesktopWindowTarget isTopmost=true it will cover the child HWND: use false there.
- Handoff: apply the 1-line app.rs change in REQUESTS.md "R1 RESOLVED" (not done by SYS: app.rs is UI-owned).

## Known gaps
- Hook not re-installed if Windows drops a slow LL hook; runas loses .lnk args; Offline-on-heartbeat-stop is lazy.
- Mirror: no ProcessFailed auto-retry (UI recreates); permission prompts (mic/camera) use WebView2 defaults.
- The `key` action is unconfirmed by the agent side (REQUESTS R2); the bar still consumes phone_open.json until the
  parent edits it (both may race for the file meanwhile).
