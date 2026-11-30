# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(Prototypes are HTML; the shipped product is a native Windows 11 app written in Rust that replaces the Windows Start menu. Designs must be buildable with a GPU-drawn Rust UI toolkit.)

## Stack

Prototypes: static HTML/CSS/JS. Product: Rust, own window, GPU-drawn UI (egui / iced / Slint, decided at build time).

## Users

One person, the laptop's owner: a developer who heavily customises Windows (Windhawk mods, a custom top bar + island, a bottom dock, a radial app switcher, hot corners). Uses a touchpad and keyboard on a 1440p-class laptop screen.

## Product Purpose

Replace Windows' Start menu and Start search completely. Windows' StartMenuExperienceHost and SearchHost are blocked from running; this app is the only Start. Success: pressing Win or the dock's Start button opens it instantly, every daily job is faster than in Windows' Start, and nothing of Windows' Start remains.

## Positioning

A personal Start, not a general product: it knows this laptop's apps and is the home of the user's phone (PCTracker phone hub), which Windows' Start could never hold at full size.

## Operating Context

- Opened by the Win key or the dock's Start button, many times a day.
- Typing hands off to PowerToys Command Palette: the first typed key opens Command Palette with that character entered. Start has no search of its own.
- Daily jobs, all confirmed: launch a few favourites (mouse/touchpad); browse for rarer apps in the full list (Event Viewer, Registry Editor ...); keyboard-first use; check the phone and status.
- Sits alongside the user's top bar + island (top of screen) and bottom dock.

## Capabilities and Constraints

- Content: pinned apps; all apps (111 installed today); phone hub; power (sleep, restart, shut down); account (lock, sign out, profile); shortcuts to Settings, Downloads, Documents, File Explorer.
- Dropped by choice: recent files / Recommended, Start search.
- Phone hub = full control: battery, charging, connection, DND, ring, call state with answer / reject / end, notifications (app, title, text, time, dismiss), reply to messages, launch phone apps (label + icon), open the mirror view. Data comes from the PCTracker agent (%LOCALAPPDATA%\PCTracker status files); actions are queued to it.
- Must open instantly (resident hidden window), idle at a few MB, never crash-loop; restarted by Windows' crash restart + a watchdog.
- Run as administrator for apps stays reachable (Command Palette has it; Start should offer it on apps too).

## Brand Commitments

The laptop's established look, used across the top bar and island: dark, flat, Windows-Start greys; terminal-black translucent windows with traffic-light buttons; wallpaper is a cobalt-violet macOS-Tahoe-style image (D:\wallpapers\tahoe-dark-1440p.jpg). The user rejects restyles of the familiar and asks for genuinely new concepts.

## Evidence on Hand

Real app list (Get-StartApps), real phone hub fields (local@start-phone mod). Phone contents in prototypes are synthetic and labelled as such.

## Product Principles

1. Instant: zero waiting, keyboard actions never animate.
2. Personal over general: shaped around this user's apps and phone.
3. One home for the phone: full control, not a widget.
4. No search here: typing belongs to Command Palette.
5. Crash-proof and invisible when closed.
