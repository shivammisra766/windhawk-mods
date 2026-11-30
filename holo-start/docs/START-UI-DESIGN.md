# Start, reimagined: UI design brief

This document is everything a UI designer needs to design our new Start. It covers only what the user sees and
touches. How it is built is out of scope.

## 1. What we are designing

A brand-new Start for one person's Windows 11 laptop. It fully replaces Windows' own Start menu and Start search:
pressing the Windows key or the Start button opens **our** Start, and nothing of Windows' Start ever appears.

Start does four jobs:
1. **Launch apps:** the person's favourites in one move, and any of the 111 installed apps within seconds.
2. **Be the home of the phone:** see and fully control the person's Android phone (calls, notifications, replies,
   phone apps, screen mirroring).
3. **Account and power:** lock, sign out, sleep, restart, shut down.
4. **Places:** Settings, File Explorer, Downloads, Documents.

Start has **no search box**. Typing while Start is open hands the typed character to PowerToys Command Palette, which
opens with that character already entered and does all searching (see 6.3).

## 2. The person and their setting

- One user: a developer who customises their desktop heavily and has strong visual taste. They reject restyles of
  the familiar and want genuinely new ideas ("futuristic designs, diverse things, a total reimagination if needed").
- Laptop with a 1440p-class display, used with a touchpad and a keyboard. Design at **1536 x 864 logical pixels**,
  and check 1280 x 720 and 1920 x 1080.
- Mostly a dark, indoor scene, day and night.
- The rest of their desktop, which Start must sit with:
  - **Wallpaper:** cobalt and violet silk folds with one bright ridge line running across
    (`wallpaper.jpg`, about #1A1A8C deep indigo, #3B4FD8 cobalt, #6B54D8 violet, #C9D2FF ridge highlight).
  - **Top bar:** three dark pills across the top (0 to about 48 px). The centre pill is the "island": a
    Dynamic-Island-like pill with the time, music, alerts and the phone. Bar colour about #1C1C1C, flat, no blur.
  - **Dock:** at the bottom centre, about 62 px tall, dark #1C1C1C at 88%, with app icons and the Start button.
    Start must never cover the dock.
  - **Alt+Tab:** a radial wheel app switcher (ring of windows around a centre).
  - **App windows:** near-black translucent, with traffic-light buttons.

## 3. What success looks like

- **Instant.** Opening feels immediate. Keyboard opening never animates. Pointer opening may play one short entrance.
- **Favourites in one glance**, with no scrolling.
- **Any app in 2 to 3 moves** without typing (letter jump, category, scroll), or by typing (Command Palette).
- **The phone feels like an object, not a widget.** The one thing the person loved in early concepts was the phone
  drawn as an actual phone device (clock, alerts, tabs on its screen). Keep that idea at the heart of the design.
- **Unmistakably theirs:** futuristic and distinctive, not a re-skinned Windows or macOS menu.

## 4. Out of scope

- No search inside Start (Command Palette owns search).
- No "Recommended", recent files, ads, news, web content or tips.
- No settings app inside Start (only a shortcut to Settings).

## 5. Content inventory (real data)

### 5.1 Pinned apps (18, user-ordered, user can pin and unpin)
File Explorer, Brave, Microsoft Edge, Terminal, Visual Studio Code, Cursor, Claude, ChatGPT, PF Chat,
Telegram Desktop, Discord, Docker Desktop, Postman, Steam, Stremio, VLC media player, Word, Excel.
Design for 6 to 30 pinned apps.

### 5.2 All apps (111 today)
The real list, with icons, is in `data.js` and `icons/`. The names span `#` (7-Zip) and B to W.
- **Longest names:** "Windows Defender Firewall with Advanced Security", "VLC media player - reset preferences and
  cache files" and "Install Additional Tools for Node.js". Names must be truncated gracefully, with the full name
  available on hover or focus.
- **Categories** (auto-assigned, usable as an alternative way to browse): AI 2, Code 28, Chat 5, Web 8, Media 12,
  Office 15, System 41. System is large, so it needs a dense treatment.
- **Many look-alike icons:** several black console icons (Terminal, Command Prompt, PowerShell x4, WSL) and several
  Edge-style web shortcuts. Labels matter.

### 5.3 Places
Settings, File Explorer, Downloads, Documents.

### 5.4 Account and power
- **Account:** profile picture or initial, and the name. Menu: Lock, Sign out, Account settings.
- **Power:** Sleep, Restart, Shut down.

### 5.5 Phone hub (one Android phone)

| Data | Values / range |
|---|---|
| Phone name | "Pixel 8" |
| Battery | 0 to 100 %, charging yes/no |
| Link to the laptop | connected / reconnecting / offline ("Last seen 12 min ago") |
| Do not disturb | on / off |
| Ring phone (find my phone) | ringing / not ringing |
| Call | none / incoming (caller name) / active (caller, running timer) |
| Notifications | 0 to many. Each has: app name and colour, title, text (1 to 3 lines), age ("now", "2 min", "3 h"), can-reply yes/no |
| Phone apps | 12+ apps with real icons and labels |

Actions:
- Answer, decline or end a call.
- Toggle Do not disturb.
- Ring the phone or stop ringing.
- Mirror the phone's screen.
- For a notification: reply inline, open it on the phone, dismiss it, or clear all.
- Launch a phone app.

## 6. Behaviour

### 6.1 Opening and closing
- **Opens with:** the Windows key, or a click on the Start button in the dock.
- **Closes with:**
  - Esc, the Windows key again, or a click outside Start.
  - Launching anything (app, place, power action).
  - Starting to type (Command Palette takes over).
- **Opening motion:**
  - By keyboard: instant, no animation (it is used many times a day).
  - By pointer: at most one entrance of up to 320 ms that shows where Start came from.
  - Closing is quick: 160 ms at most, or instant.
- **Focus on open:** the first favourite is focused, so arrows and Enter work at once.
- **Monitors:** Start opens on the monitor that holds the pointer.

### 6.2 Keyboard (must all work; the touchpad is secondary)
| Key | Action |
|---|---|
| Arrow keys | Move focus between items by their position on screen |
| Enter | Open the focused item |
| Ctrl+Shift+Enter | Run the focused app as administrator |
| Shift+F10 / Menu key / right-click | App menu: Open, Run as administrator, Open file location, Pin/Unpin |
| Page Up / Page Down | Jump by letter or page in the app library |
| Esc | Close the innermost open thing first (reply box, phone, then Start) |
| Any letter, digit or symbol | Hand off to Command Palette with that character |
| Ctrl+Shift+P | Pop the phone out of Start onto the desktop (see 7.2) |

Focus must always be visible: a clear ring or glow that reads on every surface.

### 6.3 Typing hands off to Command Palette
- The first typed character closes Start, and Command Palette opens with that character in its box.
- Design the moment of hand-off so it feels like one continuous motion, not two apps.
- Command Palette is a separate tool, and its own look is not ours to design.

### 6.4 App menu and administrator
- Right-click or the menu key opens a small menu: **Open**, **Run as administrator** (with its shortcut shown),
  **Open file location**, then **Pin to Start / Unpin from Start**.
- Running as administrator triggers the Windows permission prompt. Start should indicate which action is about to
  happen.
- **Pinned order:** drag to reorder pinned apps (or arrow keys + a modifier). Design the drag state.

## 7. The phone (the hero)

### 7.1 Inside Start
- Draw the phone as a **device object** (rounded body, screen, status bar), not as a list or card stack.
- Its screen shows live state: time, battery, link, a call, notifications. It can switch between **Alerts**,
  **Apps** and **Controls** (or an equivalent structure).
- A ringing call must be unmissable: the phone comes forward or grows, with clear Answer and Decline.
- The link state must read at a glance, without colour alone:
  - **connected:** normal;
  - **reconnecting:** visibly "trying";
  - **offline:** dimmed or eclipsed, with "Last seen ...".
- Reply happens inline: a single text field on the notification, with Enter to send and Esc to cancel. After
  sending, show what was sent ("Sent: ...").
- Label sample content honestly in prototypes.

### 7.2 Drag the phone out: the floating phone
The phone can leave Start and live on the desktop, the Island bloom way (the person's explicit choice).
- **Liquid pull-out:**
  - Press on the phone's body (not on a control) and drag. The full-size phone follows the pointer.
  - A near-black "socket" stays where it was in Start and stretches into a liquid neck that thins with distance.
    The neck has concave fillets where it meets each body.
  - Once the pointer leaves Start (or the neck gets too long) the neck snaps. Both halves spring back with a small
    wobble, and the phone is free. Start dims while dragging.
  - Dropping back on Start cancels: the neck pulls the phone home.
  - Keyboard equivalent: Ctrl+Shift+P.
- **Hanging from the island:**
  - Dropping near the top bar's island docks the phone hanging from the top edge of the screen. It becomes one
    near-black shape fused to the edge with concave fillets.
  - The bar's island pill is replaced by the phone's own island pill, in exactly the same spot, showing the time,
    Do not disturb and ring icons, "<caller> calling" with a pulse, or the call timer.
  - While the pointer is in the magnet zone, show a preview: the island glows, an outline shows the hung shape and
    the phone is pulled toward it.
  - Pull the hung phone down: a short pull springs back; past about 130 px the neck snaps and it floats.
  - Drag a floating phone back into the zone to hang it again.
- **Look everywhere it floats:** Island bloom's phone: a near-black device whose top row carries its own live
  island pill, with capsule controls.
- **Controls row of the floating phone:**
  - a drag grip;
  - phone name and battery;
  - a **Hub / Mirror** switch;
  - **Always on top** (pin): on = above all windows; off = behaves like a normal window;
  - **Size** S / M / L;
  - **Put back** (returns it to Start).
- **Hub mode:** the same full control as in Start: call, tabs, notifications, replies, controls and phone apps.
- **Mirror mode:** see 7.3.
- **Moving and remembering:** the floating phone can be moved by its title bar, stays inside the screen edges, and
  remembers its position, size and mode.
- **While it is out:** Start should show that the phone is "out" (for example an empty cradle with "On desktop,
  bring back").
- **Calls:** an incoming call while the floating phone is hidden behind windows must still surface (in the island
  and on the floating phone).

### 7.3 Screen mirroring
The phone's real screen, live, inside the phone frame.
- **Where:** in the floating phone (primary), and optionally inside Start's phone device (switch the screen to
  Mirror).
- **Input:**
  - a click is a tap, with a small ripple to confirm;
  - drag is a swipe;
  - the scroll wheel scrolls;
  - typing goes to the phone while the mirror has focus. Show this, because it must not be confused with the
    Start/Command Palette hand-off.
- **Controls under the screen:** Back, Home, Recent apps | Volume down, Volume up, Rotate, Screenshot to clipboard.
  Optional: full screen, and keep the phone screen off while mirroring.
- **Rotation:** portrait 9:19.5 and landscape 19.5:9 (videos, games). The frame animates between them.
- **States:**
  - connecting (with progress);
  - live (a small red "live" dot);
  - paused (window hidden or minimised, so the stream stops; show the last frame dimmed with "Paused");
  - phone locked or screen off ("Unlock your phone");
  - permission needed on the phone ("Allow screen sharing on the phone");
  - lost connection (retry);
  - slow link (lower quality, say so quietly).
- **Privacy:** while mirroring, the island shows a small indicator.

## 8. Visual language

- **Scene:** dark, in harmony with the cobalt and violet wallpaper and the flat #1C1C1C shell. Futuristic means
  light, depth, precision and motion, not costume. Avoid fake HUD brackets, scanlines, glitch effects, sci-fi fonts,
  monospace as decoration and emoji.
- **Colour:**
  - Neutrals tinted from the wallpaper (indigo and blue greys), never flat grey on colour.
  - Accents are taken from the wallpaper (cobalt, violet, ridge highlight).
  - State colours carry meaning only: green for answer and connected, red for decline, end and live, amber for
    reconnecting and low battery.
  - Glow is used for state and focus, not decoration.
- **Type:** Segoe UI Variable (Text for UI, Display for large numerals such as the clock).
  - Minimum 12 px for anything the person must read.
  - App labels 12 to 13.5 px; headings 15 to 22 px; the clock 40 to 60 px.
  - Use tabular figures for times and percentages.
- **Icons:**
  - App icons are the real ones, at whole-pixel sizes only (16, 20, 24, 32, 40, 48) so they stay crisp.
  - Control icons are one line set, about 1.7 px stroke, rounded caps.
- **Materials:**
  - Blur and translucency are allowed where they explain depth (Start over the desktop, the phone over Start).
  - Elevation uses soft, offset shadows, declared once (border or shadow, not both).
  - Card radii 12 to 16 px, pills for small controls, device corners about 36 to 40 px.
- **Phone device:** believable but quiet. Thin bezel, subtle rim highlight, real screen content. It is the most
  crafted object on screen.

## 9. Motion

| Moment | Duration | Easing / rule |
|---|---|---|
| Keyboard open | 0 ms | never animate |
| Pointer open entrance | up to 320 ms | strong ease-out `cubic-bezier(0.23,1,0.32,1)`, one orchestrated move |
| Close | 0 to 160 ms | ease-out |
| Hover / focus feedback | 120 to 200 ms | ease-out; hover effects only on devices with a real pointer |
| Press | 100 to 160 ms | scale to 0.96 to 0.97 |
| Phone comes forward / expands | 200 to 280 ms | spring-like, interruptible |
| Phone drag ghost | follows pointer 1:1 | grows when leaving Start |
| Mirror rotate | about 220 ms | ease-out on the frame size |

- Nothing appears from scale 0 (start at 0.9 or more, with opacity).
- Exits are faster than entrances.
- Ambient motion (tilt, drift, twinkle) is subtle and stops when idle.
- With "reduce motion" on, keep only fades.

## 10. Accessibility

- Text contrast at least 4.5:1 (3:1 for large text), including over blur and the wallpaper.
- Everything reachable and operable by keyboard, with a visible focus.
- Every icon-only control has a name (tooltip and screen-reader label). Pinned icons without visible labels must
  show the name on hover and focus.
- Respect Windows text scaling (100 to 150 %) and "reduce motion".
- State is never shown by colour alone (link state, call state, Do not disturb).

## 11. Layout constraints and edge cases

**Keep clear of:**
- the top bar (top 48 px) and the dock (bottom 84 px);
- the island in the top centre, unless Start deliberately grows out of it.

**Edge cases to design:**
- Notifications: 0 and 20+. A notification with very long text, or with no text.
- Phone offline while a reply is being typed.
- Call arriving while Start is closed, and while the phone is floating.
- Battery at 5 % and not charging.
- 6 pinned apps, and 30 pinned apps.
- Very long app names, and look-alike icons.
- Start opened on a 1280 x 720 screen.
- The phone floating and Start opened at the same time (is the phone hidden in Start, or a cradle?).
- Mirroring while the floating phone is small (S) and in landscape.
- First run with no phone linked: invite the person to link their phone.

## 12. What has been explored (and the verdicts)

Interactive prototypes, using the person's real 111 apps and icons, are in this folder.

**Round 1 (`index.html`), rejected as a whole: "not futuristic, not new enough".**
- Waterline: pinned apps above a glowing ridge line, all apps "sinking" below it, a phone column.
- Thumb index: a book with A-Z tabs.
- The stand: a wide sheet with the phone drawn as a real phone. **The phone device is the one part that was loved.**
- Standard: the familiar Windows-style layout.

**Round 2 (`futures.html`), futuristic directions, awaiting the person's choice.** Every round-2 phone can be
dragged out into the floating phone (Hub and Mirror).
| Concept | Idea | Strength | Weak spot |
|---|---|---|---|
| Island bloom | Start grows out of the top bar's island as one liquid black shape; the phone drops from its centre; pinned apps in capsule rails; categories or A-Z on the right | Fits their shell; fast to scan | Pinned names only on hover |
| Orbit | Clock core, pinned apps on a ring, category arcs fan their apps out; the phone is a satellite that comes forward | Same family as their radial Alt+Tab; all apps reachable without scrolling | Reading names around a circle |
| Holo phone | A large 3D phone tilting toward the cursor, pinned apps on curved glass wings; the library as stacked A-Z planes | Most spectacular phone | Library one plane at a time |
| Horizon | Everything on one curved, magnifying band across the screen; an A-Z scrubber; the phone on a pedestal like a sun | Fluid, dock-like | About 25 apps visible at once |
| Constellation | Categories as constellations, apps as stars; the phone is a moon with notification satellites; a List view rearranges the stars A-Z | Most original | Hard to find rare apps without List |

**Round 3: the chosen direction.** The person chose **Holo phone**, with two changes:
- **The library uses the favourites' glass tiles.** It is no longer stacked letter planes. All 111 apps are the same
  glass tiles as the favourites, scrolling smoothly through both curved wings while the phone stays centre stage.
  - Rows read left wing to right wing across the phone, like a two-page spread.
  - Letter tiles ("G, 4 apps") start each letter.
  - The A-Z rail jumps and follows the scroll.
- **The phone drag-out works the Island bloom way** (7.2).

The person also likes Island bloom and asked for a mix. Three mixes are prototyped (`futures.html`), awaiting their
choice:
| Mix | Idea |
|---|---|
| Holo in bloom (`mixa`) | Start blooms out of the island as Island bloom's liquid black shape (1300 x 700); Holo's 3D phone hangs from the island inside it, with the glass-tile wings and library inside the shape |
| Holo + island phone (`mixb`) | Holo's full-screen 3D space and wings unchanged; the phone is Island bloom's phone, hanging from the top-bar island on a liquid neck, swaying gently like a pendant |
| Bloom then holo (`mixc`) | A two-stage entrance (about 430 ms): the island blooms down, then flows out into Holo's full scene while the phone stays hanging from the island; closing collapses it back into the island |

## 13. What the designer should deliver

1. **A chosen direction** (one of round 2, a blend, or a new one), with a one-line idea.
2. **Screens, at 1536 x 864:**
   - Start home;
   - library browsing (letter jump, and category if used);
   - the app menu;
   - the account and power menus;
   - the typing hand-off moment.
3. **Phone in Start:**
   - connected, reconnecting and offline;
   - incoming call and active call;
   - Do not disturb on, and ringing;
   - 0, 3 and 20 notifications;
   - reply in progress, and reply sent;
   - Apps and Controls views.
4. **Phone drag-out:** grab, ghost inside Start, ghost outside, drop, and the cradle in Start while the phone is out.
5. **Floating phone:**
   - Hub and Mirror, portrait and landscape, sizes S/M/L;
   - always on top on and off;
   - every mirror state from 7.3.
6. **Specs:** a token sheet (colours, type scale, spacing, radii, elevation, icon sizes) and redlines for the main
   screens.
7. **Motion:** the pointer-open entrance, the phone coming forward, the drag-out, and the mirror rotation (video or
   frame-by-frame, with durations and curves).
8. **Accessibility:** focus states and contrast checks for every surface.

## 14. Files in this folder

| File | What it is |
|---|---|
| `futures.html` | Round 2 prototypes (open in a Chromium browser; switch concepts in the top-left bar; "Simulate call" and "Phone link" change phone states; drag a phone out of Start) |
| `index.html` | Round 1 prototypes |
| `concepts/` | Each round 2 concept's code, plus `_overlay.*` (floating phone) and `BRIEF.md` |
| `data.js`, `icons/` | The real app list and icons |
| `wallpaper.jpg` | The desktop wallpaper |
| `.impeccable/review/` | Screenshots of every concept and state |

Prototype review shortcuts: `futures.html?c=<bloom|orbit|holo|horizon|constellation>` opens a concept, and
`&po=hub|mirror|land` opens the floating phone.
