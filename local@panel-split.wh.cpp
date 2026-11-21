// ==WindhawkMod==
// @id              panel-split
// @name            Panel split
// @description     Lets the top bar open the native notifications or calendar on their own, hides toasts for the bar's island, and hides a cold first panel open
// @version         1.16
// @author          local
// @include         ShellExperienceHost.exe
// @include         ShellHost.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lruntimeobject -lshcore -lwindowsapp -luser32 -lgdi32
// ==/WindhawkMod==

// ==WindhawkModSettings==
/*
- log: false
  $name: Diagnostic log
  $description: Write what the mod does to the Windhawk log. The state is always readable as the panel window's PanelSplitState property.
*/
// ==/WindhawkModSettings==

// Both are parts of one native panel. The top bar sends a mode just before opening it,
// and this collapses the other part. Windows re-clips the panel to what is left.
// The calendar opens from the island and hangs under it; the notifications open from the bar's
// bell and hang under it, at the top right. While the bar runs, opening the panel any other way
// (Win+N) shows the notifications alone at their native place above the dock; without the bar,
// both parts show as usual.
// Event driven: nothing runs here until the panel opens or the bar sends a mode.
//
// These hosts also get "no client area animation" reported to them alone, which removes
// the native slide up from the bottom of the screen. It suits a panel above a bottom
// taskbar, not one hanging from a top bar. Other apps keep their animations.

#include <windows.h>
#undef GetCurrentTime
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Numerics.h>
#include <winrt/Windows.UI.Core.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <atomic>
#include <cmath>
#include <mutex>
#include <vector>

using namespace winrt::Windows::UI::Xaml;

namespace {

constexpr WPARAM kModeBoth = 0;
constexpr WPARAM kModeNotifications = 1;
constexpr WPARAM kModeCalendar = 2;
constexpr WPARAM kModeNative = 3;  // Internal: what kModeBoth becomes while the bar runs.
constexpr WPARAM kAttach = 10;
constexpr WPARAM kDetach = 11;
constexpr WPARAM kOpened = 12;  // From the setup thread: the panel was uncloaked (opened).
constexpr WPARAM kClosed = 13;  // Cloaked (closed). Window.VisibilityChanged stopped firing for it.

UINT g_message = 0;
std::atomic<bool> g_log{false};  // Quiet unless the setting asks for it.
#define SPLIT_LOG(...) \
    do {                \
        if (g_log) Wh_Log(__VA_ARGS__); \
    } while (0)
HANDLE g_setupThread = nullptr;
HANDLE g_stopEvent = nullptr;
std::atomic<WPARAM> g_mode{kModeBoth};
constexpr float kNotificationsLift = -28.0f;

using SystemParametersInfoW_t = decltype(&SystemParametersInfoW);
SystemParametersInfoW_t g_originalSpi = nullptr;

BOOL WINAPI SystemParametersInfoW_Hook(UINT action, UINT param, PVOID value, UINT flags) {
    if (action == SPI_GETCLIENTAREAANIMATION && value) {
        *static_cast<BOOL*>(value) = FALSE;
        return TRUE;
    }
    return g_originalSpi(action, param, value, flags);
}

// Quick Settings positions and shows itself in one SetWindowPos call on every open.
// Moving it from outside would show it at that position first, so the top bar's
// position goes straight into the call. The bar then finishes the drop into place.
constexpr float kPanelGap = 8.0f;
constexpr float kPanelEdge = 8.0f;
constexpr float kPanelDrop = 10.0f;
constexpr DWORD kPanelAnchorMs = 1500;
// The bar's drop runs 260 ms (the shared open curve) from when the panel takes focus, a little after
// the show. While it can still be running, a move by the host or a new clip keeps the drop where it
// has got to instead of lifting the panel again.
constexpr DWORD kPanelOpeningMs = 400;

bool IsQuickSettings(HWND hwnd) {
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    return !wcscmp(cls, L"ControlCenterWindow");
}

DWORD g_quickShowTick = 0;  // When Quick Settings last opened.

// Works out the position under the bar from the panel's clip region. The anchor is what
// the bar left on its window when an icon was clicked.
//
// The lift that starts the bar's drop is only for an opening: a clip that changes later (a page,
// a list filling in) used to lift the panel again for good. And the top never goes above the work
// area, under the bar: the lift is taller than the gap, and Quick Settings sizes its content and
// clip to the room it has, which is the likely cause of its cut-off tiles.
// keepFrom: the clip the window is placed by now. Given during an opening, the lift is what is left
// of the bar's drop (measured from the window), not a fresh full lift that would jump it back up.
bool QuickSettingsPosition(HWND hwnd, const RECT& box, int* x, int* y, const RECT* keepFrom = nullptr) {
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar || !IsWindowVisible(bar)) {
        return false;
    }
    RECT barRect;
    GetWindowRect(bar, &barRect);
    const float s = GetDpiForWindow(bar) / 96.0f;
    MONITORINFO mi{sizeof(mi)};
    GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY), &mi);
    const bool opening = GetTickCount() - g_quickShowTick < kPanelOpeningMs;
    const int contentTop = barRect.bottom + (int)(kPanelGap * s + 0.5f);  // Where its clip's top ends up.
    const int fullLift = (int)lroundf(kPanelDrop * s);
    int lift = opening ? fullLift : 0;
    RECT now;
    if (opening && keepFrom && GetWindowRect(hwnd, &now)) {
        lift = contentTop - (now.top + keepFrom->top);
        lift = lift < 0 ? 0 : lift > fullLift ? fullLift : lift;
    }
    *y = contentTop - lift - box.top;
    if (*y + box.top < mi.rcWork.top) *y = mi.rcWork.top - box.top;
    const DWORD tick = (DWORD)(UINT_PTR)GetPropW(bar, L"TopBarAnchorTick");
    if (GetTickCount() - tick < kPanelAnchorMs) {
        const int edge = (int)(kPanelEdge * s + 0.5f);
        int px = (int)(INT_PTR)GetPropW(bar, L"TopBarAnchorX") - (box.left + box.right) / 2;
        if (px + box.right > mi.rcMonitor.right - edge) px = mi.rcMonitor.right - edge - box.right;
        if (px + box.left < mi.rcMonitor.left + edge) px = mi.rcMonitor.left + edge - box.left;
        *x = px;
    }
    return true;
}

// ---- Toasts: island only ----
// A toast is a CoreWindow in this host whose title says "New notification". While the bar is alive,
// answering, flagged TopBarToastsOk and refreshing TopBarToastsTick, the toast is placed off screen
// (it keeps its life cycle: timeout, sound, move to the bell) and the bar is told with a registered
// message so it reads the new notification. Any doubt shows the toast normally: no bar, a hung bar,
// a stale tick, the flag cleared (fullscreen, or no listener permission).
const wchar_t* const kToastTitles[] = {
    L"New notification", L"Neue Benachrichtigung", L"Nouvelle notification", L"Nueva notificaci",
    L"Nuova notifica", L"Nova notifica", L"Nieuwe melding", L"Nowe powiadomienie", L"Yeni bildirim",
    L"ÐÐ¾Ð²Ð¾Ðµ ÑƒÐ²ÐµÐ´Ð¾Ð¼Ð»ÐµÐ½Ð¸Ðµ", L"ÐÐ¾Ð²Ðµ ÑÐ¿Ð¾Ð²Ñ–Ñ‰ÐµÐ½Ð½Ñ", L"æ–°ã—ã„é€šçŸ¥", L"æ–°é€šçŸ¥", L"ìƒˆ ì•Œë¦¼", L"Ø¥Ø¹Ù„Ø§Ù… Ø¬Ø¯ÙŠØ¯", L"à¤¨à¤ˆ à¤¸à¥‚à¤šà¤¨à¤¾",
    L"Ny avisering", L"Ny meddelelse", L"Uusi ilmoitus", L"NovÃ¡ oznÃ¡menÃ­", L"Ãšj Ã©rtesÃ­tÃ©s", L"Notificare nouÄƒ",
};
constexpr DWORD kToastTickMaxMs = 45000;
UINT g_toastMessage = 0;

bool IsToastWindow(HWND hwnd) {
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    if (wcscmp(cls, L"Windows.UI.Core.CoreWindow")) return false;
    wchar_t title[128] = {};
    GetWindowTextW(hwnd, title, 128);
    if (!title[0]) return false;
    for (const wchar_t* t : kToastTitles) {
        if (wcsstr(title, t)) return true;
    }
    return false;
}

bool BarWantsToastsHidden(HWND bar) {
    if (!bar || IsHungAppWindow(bar)) return false;
    if (!GetPropW(bar, L"TopBarToastsOk")) return false;
    const DWORD tick = (DWORD)(UINT_PTR)GetPropW(bar, L"TopBarToastsTick");
    return GetTickCount() - tick < kToastTickMaxMs;
}

// ---- Cold first open of the panel ----
// The bar sets TopBarPanelHideTick before a first open (host not yet warm) and clears it when it
// reopens. Until then the panel's clip is replaced by an empty one, so the first cycle is not seen.
constexpr DWORD kPanelHideMaxMs = 2500;
bool PanelHiddenByBar(HWND hwnd) {
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    if (wcscmp(cls, L"Windows.UI.Core.CoreWindow")) return false;
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar) return false;
    const DWORD tick = (DWORD)(UINT_PTR)GetPropW(bar, L"TopBarPanelHideTick");
    if (!tick) return false;
    if (GetTickCount() - tick >= kPanelHideMaxMs) return false;
    return !IsToastWindow(hwnd);
}

using SetWindowPos_t = decltype(&SetWindowPos);
SetWindowPos_t g_originalSetWindowPos = nullptr;

BOOL WINAPI SetWindowPos_Hook(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags) {
    if (!(flags & SWP_HIDEWINDOW) && IsToastWindow(hwnd)) {
        HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
        const bool hide = BarWantsToastsHidden(bar);
        if (hide) {
            x = -32000;
            y = -32000;
            flags &= ~SWP_NOMOVE;
        }
        if (HWND alerts = FindWindowW(L"WindhawkTopBarAlerts", nullptr)) PostMessageW(alerts, g_toastMessage, 0, 0);
        return g_originalSetWindowPos(hwnd, after, x, y, cx, cy, flags);
    }
    if (!(flags & SWP_NOMOVE) && IsQuickSettings(hwnd)) {
        const bool show = (flags & SWP_SHOWWINDOW) || !IsWindowVisible(hwnd);
        if (show) {
            g_quickShowTick = GetTickCount();
        }
        RECT box;
        const int kind = GetWindowRgnBox(hwnd, &box);
        if (kind != ERROR && kind != NULLREGION) {
            QuickSettingsPosition(hwnd, box, &x, &y, show ? nullptr : &box);  // A show starts a fresh drop.
        }
    }
    return g_originalSetWindowPos(hwnd, after, x, y, cx, cy, flags);
}

using SetWindowRgn_t = decltype(&SetWindowRgn);
SetWindowRgn_t g_originalSetWindowRgn = nullptr;

void PlaceBarPart(HWND hwnd, const RECT* oldBox);

// The clip arrives just after the show. If its size changed, the position has to follow.
int WINAPI SetWindowRgn_Hook(HWND hwnd, HRGN region, BOOL redraw) {
    if (region && PanelHiddenByBar(hwnd)) {
        if (HRGN empty = CreateRectRgn(0, 0, 0, 0)) {
            DeleteObject(region);
            region = empty;
            return g_originalSetWindowRgn(hwnd, region, redraw);
        }
    }
    const bool quick = region && IsQuickSettings(hwnd);
    RECT oldBox;
    const int oldKind = region ? GetWindowRgnBox(hwnd, &oldBox) : ERROR;
    const bool hadBox = oldKind != ERROR && oldKind != NULLREGION;
    const int result = g_originalSetWindowRgn(hwnd, region, redraw);
    if (result && quick) {
        RECT box, r;
        const int kind = GetWindowRgnBox(hwnd, &box);
        if (kind != ERROR && kind != NULLREGION && GetWindowRect(hwnd, &r)) {
            int x = r.left, y = r.top;
            if (QuickSettingsPosition(hwnd, box, &x, &y, hadBox ? &oldBox : nullptr) && (x != r.left || y != r.top)) {
                g_originalSetWindowPos(hwnd, nullptr, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    } else if (result && region) {
        try {
            PlaceBarPart(hwnd, hadBox ? &oldBox : nullptr);
        } catch (...) {
        }
    }
    return result;
}

struct HookedThread {
    DWORD thread;
    HWND window;
    HHOOK hook;
};
std::mutex g_hooksLock;
std::vector<HookedThread> g_hooks;

thread_local bool t_attached = false;
thread_local winrt::event_token t_visibilityToken{};

FrameworkElement FindNamed(FrameworkElement const& root, PCWSTR name) {
    if (!root) {
        return nullptr;
    }
    if (root.Name() == name) {
        return root;
    }
    int count = Media::VisualTreeHelper::GetChildrenCount(root);
    for (int i = 0; i < count; i++) {
        auto child = Media::VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
        if (auto found = FindNamed(child, name)) {
            return found;
        }
    }
    return nullptr;
}

// The room between the bar and the bottom of the screen, in XAML's units.
double NotificationsMaxHeight(FrameworkElement const& root) {
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar || !root) return 0;
    RECT r;
    GetWindowRect(bar, &r);
    MONITORINFO mi{sizeof(mi)};
    GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY), &mi);
    const double s = GetDpiForWindow(bar) / 96.0;
    const double room = (mi.rcMonitor.bottom - r.bottom) / s - kPanelGap - kPanelEdge;
    // Its top and the lift must stay inside the window, or they get cut off.
    const double inWindow = root.ActualHeight() + 2.0 * kNotificationsLift;
    return inWindow > 0 && inWindow < room ? inWindow : room;
}

// While the bar runs, the calendar opens only from the island and the bar's bell sends its own
// mode, so a panel opened any other way (Win+N) is the notifications alone, at their native place.
bool BarAlive() {
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    return bar && !IsHungAppWindow(bar);
}

// The notification panel opens wherever its window was left (the window never hides, it is only
// cloaked), and the bar moves it under the island for the calendar. Moving it back once the panel
// opened made it show in the wrong place first and then jump, or stay there when the bar's
// move-back didn't run. So the moment it closes, while nothing is shown, it goes back to its
// native place at the bottom right. The bar's calendar open moves it again before opening.
std::atomic<DWORD> g_modeTick{0};           // When the bar last sent a part (it may close and reopen).
thread_local HWND t_hwnd = nullptr;          // This thread's panel window.
thread_local DWORD t_uncloakTick = 0;        // When this thread's panel was last opened (uncloaked).
thread_local bool t_isNotifications = false;  // It holds the notification part.

// State readable from outside (the host is sandboxed, so its log doesn't reach a debugger):
// GetProp(panel, L"PanelSplitState"): 1 attached, 2 holds the notifications, 4 bar found, 8 parked,
// 16 layout ran, 32 native mode, 64 notifications found, 512 calendar found, 128 shown, 256 closed,
// 1024 a bar part placed on its clip (first open of the part), 2048 a close kept for the bar's reopen.
void SetState(int bits) {
    if (!t_hwnd) return;
    UINT_PTR v = (UINT_PTR)GetPropW(t_hwnd, L"PanelSplitState") | (UINT_PTR)bits;
    SetPropW(t_hwnd, L"PanelSplitState", (HANDLE)v);
}

// A close the bar makes itself, to reopen the panel with another part (or after a hidden cold first
// open), keeps its place and part. Each tick covers one close; any other close parks, however soon
// after the bar sent a part (1.15 kept the panel under the island for 1.5 s after any part, so a
// quick close left the calendar there for the next Win+N).
// The same close can be reported twice (cloak event and, on older builds, VisibilityChanged).
DWORD g_reopenSeen = 0;
DWORD g_reopenSeenAt = 0;
bool BarReopening() {
    if (!t_isNotifications) return false;  // Only the notification panel's close is the bar's to keep.
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar) return false;
    const DWORD tick = (DWORD)(UINT_PTR)GetPropW(bar, L"TopBarPanelReopenTick");
    const DWORD now = GetTickCount();
    if (!tick || now - tick > 2500) return false;
    if (tick == g_reopenSeen) return now - g_reopenSeenAt < 500;  // That close again, not a new one.
    g_reopenSeen = tick;
    g_reopenSeenAt = now;
    return true;
}

// The notification panel in one of the bar's parts, with a new clip: if it is not hanging from the
// bar, put it there now, in the same call, before the clip shows. That is a first open of the part
// since the bar started, when the bar had no clip to place it by beforehand; it used to show at the
// native place first and then jump under the bar. A panel the bar already holds is left alone.
void PlaceBarPart(HWND hwnd, const RECT* oldBox) {
    const WPARAM mode = g_mode;
    if ((mode != kModeCalendar && mode != kModeNotifications) || hwnd != t_hwnd || !t_isNotifications) return;
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar || !IsWindowVisible(bar) || IsHungAppWindow(bar)) return;
    RECT box, r, barRect;
    const int kind = GetWindowRgnBox(hwnd, &box);
    if (kind == ERROR || kind == NULLREGION || !GetWindowRect(hwnd, &r) || !GetWindowRect(bar, &barRect)) return;
    const float s = GetDpiForWindow(bar) / 96.0f;
    const int contentTop = barRect.bottom + (int)(kPanelGap * s + 0.5f);
    const int fullLift = (int)lroundf(kPanelDrop * s);
    const int slack = (int)(2.0f * s + 0.5f);
    const int top = r.top + box.top;
    if (top >= contentTop - fullLift - slack && top <= contentTop + slack) return;  // The bar has it.
    MONITORINFO mi{sizeof(mi)};
    GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY), &mi);
    // A fresh first placement (still at the native place where it was parked, opening right now)
    // starts lifted, for the bar's drop to come. Any other new clip (an agenda or a list filling in
    // after the bar's follow has stopped) keeps the lift the window has against its old clip, so a
    // panel in place stays in place and one mid-drop stays mid-drop.
    const DWORD nowTick = GetTickCount();
    const int nativeSlack = (int)(4.0f * s + 0.5f);
    const bool atNative = abs(r.right - mi.rcWork.right) <= nativeSlack && abs(r.bottom - mi.rcWork.bottom) <= nativeSlack;
    const bool fresh = nowTick - t_uncloakTick < 150 || nowTick - g_modeTick < 1000;
    int lift = 0;
    if (atNative && fresh) {
        lift = fullLift;
    } else if (oldBox) {
        lift = contentTop - (r.top + oldBox->top);
        lift = lift < 0 ? 0 : lift > fullLift ? fullLift : lift;
    }
    const int y = contentTop - lift - box.top;
    int x = r.left;
    const DWORD tick = (DWORD)(UINT_PTR)GetPropW(bar, L"TopBarAnchorTick");
    if (GetTickCount() - tick < kPanelAnchorMs) {
        const int right = (int)(INT_PTR)GetPropW(bar, L"TopBarPanelRight");
        if (mode == kModeCalendar) {
            x = (int)(INT_PTR)GetPropW(bar, L"TopBarAnchorX") - (box.left + box.right) / 2;  // Under the island.
        } else if (right) {
            x = right - box.right;  // Ends where the bell's bubble ends.
        }
        const int edge = (int)(kPanelEdge * s + 0.5f);
        if (x + box.right > mi.rcMonitor.right - edge) x = mi.rcMonitor.right - edge - box.right;
        if (x + box.left < mi.rcMonitor.left + edge) x = mi.rcMonitor.left + edge - box.left;
    }
    g_originalSetWindowPos(hwnd, nullptr, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    SetState(1024);
    SPLIT_LOG(L"Bar part placed at %d,%d (was %d,%d)", x, y, r.left, r.top);
}

// Runs on the XAML thread that owns the current window.
void ApplyMode(WPARAM mode, bool forBar = true) {
    auto window = Window::Current();
    if (!window) {
        return;
    }
    if ((mode == kModeCalendar || mode == kModeNotifications) && !BarAlive()) {
        mode = kModeBoth;  // The bar died between its close and its reopen: Windows' own layout.
        g_mode = kModeBoth;
    }
    if (mode == kModeBoth && forBar && BarAlive()) {
        mode = kModeNative;
    }
    auto root = window.Content().try_as<FrameworkElement>();
    auto notifications = FindNamed(root, L"NotificationCenterGrid");
    auto calendar = FindNamed(root, L"CalendarCenterGrid");
    if (notifications) t_isNotifications = true;
    SetState(16 | (mode == kModeNative ? 32 : 0) | (notifications ? 64 : 0) | (calendar ? 512 : 0));
    if (notifications) {
        notifications.Visibility(mode == kModeCalendar ? Visibility::Collapsed : Visibility::Visible);
        if (mode == kModeNative) {
            // Native place: the window's bottom is above the dock, so keep the card there at its
            // content's height instead of stretching over the calendar's room. No lift, no cap.
            notifications.VerticalAlignment(VerticalAlignment::Bottom);
            notifications.ClearValue(FrameworkElement::MaxHeightProperty());
            notifications.Translation({0.0f, 0.0f, 0.0f});
            if (calendar) calendar.Visibility(Visibility::Collapsed);
            return;
        }
        // Alone, the card would stretch over the calendar's room and past the screen's bottom.
        // Windows works out the clip from the window's bottom up, so the card stays at the bottom,
        // where it fits its content and scrolls once it fills the room under the bar.
        // Alone, it also has a constant empty strip above it, leaving a gap under the bar.
        // Sliding it up through that strip stays inside the clip.
        if (mode == kModeNotifications) {
            notifications.VerticalAlignment(VerticalAlignment::Bottom);
            if (const double height = NotificationsMaxHeight(root); height > 0) notifications.MaxHeight(height);
        } else {
            notifications.ClearValue(FrameworkElement::VerticalAlignmentProperty());
            notifications.ClearValue(FrameworkElement::MaxHeightProperty());
        }
        notifications.Translation({0.0f, mode == kModeNotifications ? kNotificationsLift : 0.0f, 0.0f});
    }
    if (calendar) {
        calendar.Visibility(mode == kModeNotifications || mode == kModeNative ? Visibility::Collapsed : Visibility::Visible);
    }
}

void ParkNative() {
    if (!t_isNotifications) {  // Attached before its content existed: look again.
        if (auto w = Window::Current())
            t_isNotifications = (bool)FindNamed(w.Content().try_as<FrameworkElement>(), L"NotificationCenterGrid");
    }
    if (!t_isNotifications || !t_hwnd || !IsWindow(t_hwnd)) return;
    HWND bar = FindWindowW(L"WindhawkTopBar", nullptr);
    if (!bar || IsHungAppWindow(bar)) return;
    SetState(4);  // Without the bar nothing moves it, so nothing to undo.
    RECT r;
    if (!GetWindowRect(t_hwnd, &r)) return;
    MONITORINFO mi{sizeof(mi)};
    if (!GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTOPRIMARY), &mi)) return;
    // Exactly where Windows puts it (flush right, ending at the work area's bottom), which is also
    // where the bar puts it back: two places would make it jump between them.
    const int x = mi.rcWork.right - (r.right - r.left);
    const int y = mi.rcWork.bottom - (r.bottom - r.top);
    if (x != r.left || y != r.top) {
        g_originalSetWindowPos(t_hwnd, nullptr, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        SetState(8);
        SPLIT_LOG(L"Notification panel parked at %d,%d (was %d,%d)", x, y, r.left, r.top);
    }
}

void Attach(HWND hwnd) {
    if (t_attached) {
        return;
    }
    auto window = Window::Current();
    if (!window) {
        return;
    }
    t_hwnd = hwnd;
    t_isNotifications = (bool)FindNamed(window.Content().try_as<FrameworkElement>(), L"NotificationCenterGrid");
    SetState(1 | (t_isNotifications ? 2 : 0));
    t_visibilityToken = window.VisibilityChanged(
        [](winrt::Windows::Foundation::IInspectable const&,
           winrt::Windows::UI::Core::VisibilityChangedEventArgs const& args) {
            try {
                SetState(args.Visible() ? 128 : 256);
                if (!args.Visible()) {
                    // Closed: the next open is both parts unless the bar says otherwise.
                    // Activation can't be used for this, since it also changes while open.
                    g_mode = kModeBoth;
                    // Not during the bar's own close-and-reopen of a part it just asked for.
                    if (!BarReopening()) ParkNative();
                }
                ApplyMode(g_mode);
            } catch (...) {
            }
        });
    t_attached = true;
    // Hooked while already open (a first open from the dock): lay it out now, not at the next open.
    if (window.Visible()) {
        ApplyMode(g_mode);
    } else {
        ParkNative();  // Left under the island by an earlier calendar open.
    }
}

void Detach() {
    if (!t_attached) {
        return;
    }
    if (auto window = Window::Current()) {
        window.VisibilityChanged(t_visibilityToken);
    }
    ApplyMode(kModeBoth, false);  // Unloading: back to Windows' own layout.
    t_attached = false;
}

// The panel never hides: Windows cloaks it when closed. Recent builds no longer raise
// Window.VisibilityChanged for it, so the setup thread watches cloaking and sends this here.
// Closed: back to the native layout (calendar collapsed) and the native place, while nothing is
// shown, so the next Win+N opens right at once. Not during the bar's own close-and-reopen of a
// part it asked for a moment ago. Opened: lay out again, in case a mode came in meanwhile.
void OnCloak(bool closed) {
    SetState(closed ? 256 : 128);
    if (closed) {
        if (BarReopening()) {
            SetState(2048);
        } else {
            g_mode = kModeBoth;
            ApplyMode(g_mode);
            ParkNative();
        }
        return;
    }
    t_uncloakTick = GetTickCount();
    ApplyMode(g_mode);  // A bar part without the bar falls back to both parts here.
}

LRESULT CALLBACK CallWndProc(int code, WPARAM wParam, LPARAM lParam) {
    if (code == HC_ACTION) {
        auto msg = reinterpret_cast<const CWPSTRUCT*>(lParam);
        if (msg->message == g_message) {
            try {
                if (msg->wParam == kAttach) {
                    Attach(msg->hwnd);
                } else if (msg->wParam == kDetach) {
                    Detach();
                } else if (msg->wParam == kOpened || msg->wParam == kClosed) {
                    Attach(msg->hwnd);
                    OnCloak(msg->wParam == kClosed);
                } else {
                    g_mode = msg->wParam;
                    g_modeTick = GetTickCount();
                    Attach(msg->hwnd);
                    ApplyMode(msg->wParam);
                }
            } catch (...) {
            }
        }
    }
    return CallNextHookEx(nullptr, code, wParam, lParam);
}

BOOL CALLBACK HookOwnWindow(HWND hwnd, LPARAM) {
    wchar_t cls[64] = {};
    GetClassNameW(hwnd, cls, 64);
    if (wcscmp(cls, L"Windows.UI.Core.CoreWindow")) {
        return TRUE;
    }
    DWORD pid = 0;
    DWORD thread = GetWindowThreadProcessId(hwnd, &pid);
    if (pid != GetCurrentProcessId() || !thread) {
        return TRUE;
    }
    {
        std::lock_guard lock(g_hooksLock);
        for (const auto& h : g_hooks) {
            if (h.thread == thread) {
                return TRUE;
            }
        }
    }
    HHOOK hook = SetWindowsHookExW(WH_CALLWNDPROC, CallWndProc, nullptr, thread);
    if (!hook) {
        return TRUE;
    }
    // Without this, Windows drops the bar's message before it reaches the hook.
    ChangeWindowMessageFilterEx(hwnd, g_message, MSGFLT_ALLOW, nullptr);
    {
        std::lock_guard lock(g_hooksLock);
        g_hooks.push_back({thread, hwnd, hook});
    }
    DWORD_PTR result = 0;
    SendMessageTimeoutW(hwnd, g_message, kAttach, 0, SMTO_BLOCK, 3000, &result);
    return TRUE;
}

void CALLBACK OnOwnWindowEvent(HWINEVENTHOOK, DWORD event, HWND hwnd, LONG object, LONG, DWORD, DWORD) {
    if (object != OBJID_WINDOW || !hwnd) {
        return;
    }
    HookOwnWindow(hwnd, 0);
    if (event == EVENT_OBJECT_CLOAKED || event == EVENT_OBJECT_UNCLOAKED) {
        wchar_t cls[64] = {};
        GetClassNameW(hwnd, cls, 64);
        if (!wcscmp(cls, L"Windows.UI.Core.CoreWindow") && !IsToastWindow(hwnd)) {
            SendNotifyMessageW(hwnd, g_message, event == EVENT_OBJECT_CLOAKED ? kClosed : kOpened, 0);
        }
    }
}

DWORD WINAPI SetupThread(void*) {
    // The host only creates the panel's window on first use, which can be any time after it
    // starts. Hook what exists now, then sleep until this process creates or shows a window.
    EnumWindows(HookOwnWindow, 0);
    const DWORD pid = GetCurrentProcessId();
    HWINEVENTHOOK created = SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, nullptr, OnOwnWindowEvent, pid, 0,
                                            WINEVENT_OUTOFCONTEXT);
    HWINEVENTHOOK foreground = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, nullptr,
                                               OnOwnWindowEvent, pid, 0, WINEVENT_OUTOFCONTEXT);
    HWINEVENTHOOK cloak = SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, nullptr, OnOwnWindowEvent, pid,
                                          0, WINEVENT_OUTOFCONTEXT);
    for (;;) {
        const DWORD wait = MsgWaitForMultipleObjects(1, &g_stopEvent, FALSE, INFINITE, QS_ALLINPUT);
        if (wait != WAIT_OBJECT_0 + 1) {
            break;
        }
        MSG msg;
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) {
            DispatchMessageW(&msg);
        }
    }
    if (created) UnhookWinEvent(created);
    if (foreground) UnhookWinEvent(foreground);
    if (cloak) UnhookWinEvent(cloak);
    return 0;
}

}  // namespace

BOOL Wh_ModInit() {
    g_log = Wh_GetIntSetting(L"log") != 0;
    Wh_SetFunctionHook(reinterpret_cast<void*>(SystemParametersInfoW),
                       reinterpret_cast<void*>(SystemParametersInfoW_Hook),
                       reinterpret_cast<void**>(&g_originalSpi));
    Wh_SetFunctionHook(reinterpret_cast<void*>(SetWindowPos), reinterpret_cast<void*>(SetWindowPos_Hook),
                       reinterpret_cast<void**>(&g_originalSetWindowPos));
    Wh_SetFunctionHook(reinterpret_cast<void*>(SetWindowRgn), reinterpret_cast<void*>(SetWindowRgn_Hook),
                       reinterpret_cast<void**>(&g_originalSetWindowRgn));
    g_message = RegisterWindowMessageW(L"Windhawk_TopBar_PanelMode");
    g_toastMessage = RegisterWindowMessageW(L"Windhawk_TopBar_ToastShown");
    g_stopEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_setupThread = CreateThread(nullptr, 0, SetupThread, nullptr, 0, nullptr);
    return TRUE;
}

void Wh_ModSettingsChanged() {
    g_log = Wh_GetIntSetting(L"log") != 0;
}

void Wh_ModUninit() {
    if (g_stopEvent) {
        SetEvent(g_stopEvent);
    }
    if (g_setupThread) {
        WaitForSingleObject(g_setupThread, 5000);
        CloseHandle(g_setupThread);
        g_setupThread = nullptr;
    }
    std::vector<HookedThread> hooks;
    {
        std::lock_guard lock(g_hooksLock);
        hooks.swap(g_hooks);
    }
    for (const auto& h : hooks) {
        DWORD_PTR result = 0;
        SendMessageTimeoutW(h.window, g_message, kDetach, 0, SMTO_BLOCK, 3000, &result);
        UnhookWindowsHookEx(h.hook);
    }
    if (g_stopEvent) {
        CloseHandle(g_stopEvent);
        g_stopEvent = nullptr;
    }
}
