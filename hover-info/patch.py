# Builds local@file-hover-info.wh.cpp from the store source of file-hover-info (1.1.2).
# Re-run after a store update:  python hover-info\patch.py [path-to-store-source]
# Change: the 40 ms poll timer no longer runs forever. A dedicated WH_MOUSE_LL thread only posts a
# message to the worker; the worker polls only while a hover is pending or the card is visible.
import os, sys, re
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
src = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, 'installed', 'sources', 'file-hover-info.wh.cpp')
s = open(src, encoding='utf-8').read()


def rep(a, b):
    global s
    assert s.count(a) == 1, 'anchor not found exactly once: ' + a[:70]
    s = s.replace(a, b)


rep('// @id              file-hover-info\n// @name            File Hover Info\n',
    '// @id              local@file-hover-info\n// @name            File Hover Info (event-driven fork)\n')
m = re.search(r'// @version\s+(\S+)\n', s)
assert m, 'no @version line'
newver = m.group(1) + '.1'
s = s[:m.start()] + '// @version         ' + newver + '\n' + s[m.end():]
print('fork version:', newver, '(keep build/install $ver and serial in step with this)')

rep('#define TIMER_POLL 1\n', '#define WM_APP_MOUSE (WM_APP + 4)\n#define TIMER_POLL 1\n')

rep('static bool g_busy, g_reloadPending;\n', '''static bool g_busy, g_reloadPending;
// Event-driven polling (fork). g_pollMs is the interval of the poll timer, 0 = timer off.
static UINT g_pollMs;
static bool g_pollAlways;  // mouse hook unavailable: old behaviour, poll every 40 ms
static ULONGLONG g_lastTickAt;
static std::atomic<bool> g_mousePosted;
static std::atomic<bool> g_buttonSeen;  // a button-down went through the hook
static bool g_cursorFail;
static HANDLE g_hookThread;
static std::atomic<DWORD> g_hookThreadId;
static HANDLE g_hookReady;
static bool g_hookOk;
''')

rep('static void Tick() {\n    if (g_busy)\n        return;\n    POINT pt;\n    if (!GetCursorPos(&pt))\n        return;\n',
    'static void TickInner() {\n    if (g_busy)\n        return;\n    g_cursorFail = false;\n    POINT pt;\n    if (!GetCursorPos(&pt)) {\n        g_cursorFail = true;\n        return;\n    }\n')
rep("""    bool button = (GetAsyncKeyState(VK_LBUTTON) | GetAsyncKeyState(VK_RBUTTON) |
                   GetAsyncKeyState(VK_MBUTTON)) &
                  0x8000;""", """    // The hook runs before Windows updates the async key state, so a button-down seen by the
    // hook counts as a button even if GetAsyncKeyState has not caught up yet.
    bool seen = g_buttonSeen.exchange(false);
    bool button = seen || ((GetAsyncKeyState(VK_LBUTTON) | GetAsyncKeyState(VK_RBUTTON) |
                            GetAsyncKeyState(VK_MBUTTON)) &
                           0x8000);""")

rep('''static void ReloadSettingsNow() {
    if (!g_hideNative)''', '''static void SetPoll(UINT ms) {
    if (!g_msgWnd || ms == g_pollMs)
        return;
    if (ms)
        SetTimer(g_msgWnd, TIMER_POLL, ms, nullptr);
    else
        KillTimer(g_msgWnd, TIMER_POLL);
    g_pollMs = ms;
}

// Runs one check, then leaves the timer on only while it is needed: 40 ms while a hover is
// pending (the delay is running), 300 ms to re-verify a visible card, off otherwise.
static void Tick() {
    TickInner();
    g_lastTickAt = GetTickCount64();
    if (g_pollAlways)
        return;
    if (g_busy)
        return;
    if (g_cursorFail) {  // locked / secure desktop: nothing to poll
        SetPoll(0);
        return;
    }
    {   // movement that happened while the check was busy
        POINT p;
        if (!g_visible && GetCursorPos(&p) && (p.x != g_lastPt.x || p.y != g_lastPt.y)) {
            SetPoll(40);
            return;
        }
    }
    if (g_visible)
        SetPoll(300);
    else if (!g_evaluated)
        SetPoll(40);
    else
        SetPoll(0);
}

static void OnMouseActivity() {
    g_mousePosted = false;
    if (g_pollAlways)
        return;
    if (g_buttonSeen || GetTickCount64() - g_lastTickAt >= 25) {
        Tick();
        // one more check 40 ms later re-reads a cursor/key state that was not updated yet
        if (!g_pollMs && !g_cursorFail)
            SetPoll(40);
    } else if (!g_pollMs || g_pollMs > 40)
        SetPoll(40);
}

static void ReloadSettingsNow() {
    if (!g_hideNative)''')

rep('''        case WM_APP_RELOAD:
            if (g_busy)''', '''        case WM_APP_MOUSE:
            OnMouseActivity();
            return 0;
        case WM_APP_RELOAD:
            if (g_busy)''')

rep('''static DWORD WINAPI WorkerThread(LPVOID) {''', '''// Any mouse message wakes the worker (at most one pending post). The hook runs on its own thread
// so a slow shell call in the worker can never stall it.
static LRESULT CALLBACK MouseHookProc(int code, WPARAM wp, LPARAM lp) {
    bool down = code >= 0 && (wp == WM_LBUTTONDOWN || wp == WM_RBUTTONDOWN ||
                              wp == WM_MBUTTONDOWN || wp == WM_XBUTTONDOWN);
    if (down)
        g_buttonSeen = true;
    if (code >= 0 && (!g_mousePosted.exchange(true) || down)) {
        g_mousePosted = true;
        HWND w = g_msgWnd;
        if (!w || !PostMessageW(w, WM_APP_MOUSE, 0, 0))
            g_mousePosted = false;
    }
    return CallNextHookEx(nullptr, code, wp, lp);
}

static DWORD WINAPI HookThread(LPVOID) {
    MSG msg;
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    PeekMessageW(&msg, nullptr, WM_USER, WM_USER, PM_NOREMOVE);  // create the queue
    HHOOK hk = SetWindowsHookExW(WH_MOUSE_LL, MouseHookProc, g_hInst, 0);
    g_hookOk = hk != nullptr;
    g_hookThreadId = GetCurrentThreadId();
    SetEvent(g_hookReady);
    if (hk) {
        while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
        }
        UnhookWindowsHookEx(hk);
    }
    return 0;
}

static void StartMouseHook() {
    g_hookReady = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_hookThread = CreateThread(nullptr, 0, HookThread, nullptr, 0, nullptr);
    if (g_hookThread && g_hookReady)
        WaitForSingleObject(g_hookReady, 3000);
    if (!g_hookOk)
        g_pollAlways = true;
}

static void StopMouseHook() {
    if (g_hookThread) {
        DWORD id = g_hookThreadId;
        if (id)
            PostThreadMessageW(id, WM_QUIT, 0, 0);
        WaitForSingleObject(g_hookThread, INFINITE);
        CloseHandle(g_hookThread);
        g_hookThread = nullptr;
    }
    if (g_hookReady) {
        CloseHandle(g_hookReady);
        g_hookReady = nullptr;
    }
    g_hookThreadId = 0;
}

static DWORD WINAPI WorkerThread(LPVOID) {''')

rep('''        CreateCardWindow();
        SetTimer(g_msgWnd, TIMER_POLL, 40, nullptr);
        MSG msg;''', '''        CreateCardWindow();
        StartMouseHook();
        if (g_pollAlways)
            SetPoll(40);
        MSG msg;''')

rep('''    CancelFolderSize(true);
    RestoreNativeTips();''', '''    StopMouseHook();
    CancelFolderSize(true);
    RestoreNativeTips();''')

open(os.path.join(root, 'local@file-hover-info.wh.cpp'), 'w', encoding='utf-8', newline='\n').write(s)
print('wrote local@file-hover-info.wh.cpp')
