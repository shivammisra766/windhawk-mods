# Round 2 brief: futuristic Start concepts (shared by all concept builders)

## Who and what
One person's own Windows 11 laptop (1440p-class screen, touchpad + keyboard, developer, heavy customiser).
We are replacing Windows' Start menu with our own native app (later in Rust, GPU-drawn with wgpu, so 3D transforms,
blur, gradients, glow and shaders are all buildable; video and web pages inside are not). Windows' Start and Start
search are already disabled on this machine.

Round 1 offered four conventional-to-moderate panels (`index.html`, see `proto.css` classes c-lake, c-index, c-stand,
c-std). The user rejected all of them: "suggest futuristic designs, diverse things, a total reimagination if needed".
The ONE thing they liked: in "The stand" the phone hub was drawn as an actual phone device (clock, alerts, tabs).
So: be bold, futuristic and genuinely new in how Start is shaped and navigated, and make the phone a hero object.
Do not ship another rounded panel with a grid and a list.

Look of the laptop: wallpaper `wallpaper.jpg` (cobalt and violet silk folds with one bright ridge line), a dark flat
top bar with a centre "island" pill at the top, a dark dock at the bottom. Dark scene, used day and night indoors.

## Must carry (every concept)
- Pinned apps: `SK.S.pinned` (18 names). All 111 installed apps reachable fast (`SK.APPS`, `SK.groups` A-Z,
  `SK.category(name)` gives one of `SK.CATS` = AI, Code, Chat, Web, Media, Office, System).
- Phone hub with FULL control (sample data in `SK.S.phone`): name, battery, charging, link state
  (connected / reconnecting / offline), call (ringing: answer/decline; active: timer + end), Do not disturb, Ring phone,
  Mirror, notifications (dismiss, Reply inline, Open on phone, Clear all), phone apps. Use the kit fragments
  `SK.phCall() SK.phActs() SK.phNotifs() SK.phNotif(n) SK.phApps() SK.bat() SK.linkWord()` or write your own markup
  that uses the SAME `data-act` names (dnd, ring, mirror, dismiss, clear, reply, open-notif, phone-app, answer, reject,
  end) with `data-id` where the kit uses it; reply uses `<form class="replybox" data-id>` with one input. Phone styling
  hooks are CSS custom properties `--ph-card --ph-card-hi --ph-dim --ph-text2 --ph-accent --ph-call` set on your root.
  Label phone content as sample data somewhere small.
- Power (sleep/restart/shut down) via `SK.powerBtn()`, account (lock/sign out) via `SK.me()`, places
  (Settings, File Explorer, Downloads, Documents) via `SK.places(true|false)` (elements with `data-place`).
- No search box. Typing any letter while Start is open hands off to Command Palette: the kit already does this.
- Keyboard: arrow keys move focus geometrically among visible `.app`, `[data-act]`, `[data-place]` elements (kit),
  Enter opens, Ctrl+Shift+Enter / right-click / Shift+F10 = Run as administrator (kit, needs `.app[data-app]`).

## How the kit works (do not edit proto.js, proto.css, futures.html, index.html)
- `futures.html` loads `concepts/<id>.css` and `concepts/<id>.js` before `proto.js`.
- Register: `window.CONCEPTS = window.CONCEPTS || {}; window.CONCEPTS.<id> = { host, render, after, teardown };`
  - `host`: "" (panel centred above the dock, bottom 84px), "full" (#start covers the whole viewport; dock stays on
    top at z 30) or "top" (centred at top: 8px).
  - `render()` returns an HTML string; it is called again on EVERY state change (phone actions etc.), so keep it pure
    and re-apply transient visual state in `after(hostEl)`. `teardown(hostEl)` runs when Start closes or the concept
    changes: undo anything you did outside #start (e.g. hiding the top bar island) and stop timers / rAF loops.
  - Your own concept state: keep it in a module-level object; call `SK.render()` to redraw.
  - Launchable apps MUST be `<button class="app" data-app="Exact Name">` (kit handles click, keys, context menu).
  - Other kit helpers: `SK.ic(name)` icons (power lock out gear down doc folder bolt phone hang moon ring mirror x send
    restart sleep grid shield pin back win), `SK.esc`, `SK.appImg(app, px)`, `SK.byName`, `SK.toast(msg)`,
    `SK.launch(name)`, `SK.closeStart()`, `SK.host()`.
  - Clicks outside #start close Start; with host "full" every click is inside, so give an obvious way out:
    clicking empty backdrop should call `SK.closeStart()` (Esc already closes).
- Scope ALL CSS under `.c-<id>` (and `#start.<host>` only if needed). Write ONLY `concepts/<id>.js` and
  `concepts/<id>.css`. If the kit blocks you, work around it inside your files and say so in your report.

## Craft rules
- Read `C:\Users\shiva\.claude\skills\impeccable\reference\craft-floor.md` before writing UI.
- Futuristic is the brief, but it must stay a working tool: everything readable (text >= 12px, contrast >= 4.5:1),
  the job doable in seconds, no costume chrome (fake HUD brackets, scanlines, glitch, Orbitron, monospace as
  decoration, emoji icons). Icons: real app icons (`icons/*.png` via `SK.appImg`) and kit SVGs.
- Font: Segoe UI Variable (`var(--font)`, `var(--font-display)`), it is what the native app will use.
- Motion (Emil Kowalski rules): opening by keyboard is instant; pointer opening may play ONE choreographed entrance
  <= 320ms using `#start.anim` (the kit adds class `anim` only for pointer opens); hover/focus feedback <= 200ms with
  ease-out `cubic-bezier(0.23,1,0.32,1)`; never animate from scale(0); ambient motion subtle, transform/opacity/filter
  only, paused under `prefers-reduced-motion`; press feedback scale(0.96-0.97).
- Performance: one rAF loop at most, stopped in teardown; no layout thrash per frame.

## Verify (required)
Capture with:
`C:/Users/shiva/.claude/skills/impeccable/scripts/impeccable shot "file:///D:/Computer_Science/projects/windhawk-mods/holo-start/design/futures.html?c=<id>" --viewport 1536x864 --out "D:/Computer_Science/projects/windhawk-mods/holo-start/design/.impeccable/review/v2/<id>"`
(Start opens automatically on load.) Read the PNG, fix what is wrong (clipping, overlap, unreadable text, empty or
broken regions), recapture. Max 4 capture rounds. Also check the JS parses: `node --check concepts/<id>.js` if node
exists. Do not open a browser for the user, do not touch anything outside `concepts/<id>.*` and your review folder.

## Report back (short)
1. One paragraph: the concept's idea and how each required job is done in it.
2. The final screenshot path.
3. Honest weaknesses / anything not working.
