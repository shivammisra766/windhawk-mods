# Round 1 polish, applied LAST (after patch-lookup.py and patch-spotlight.py):
# - one shared motion set (ROUND1.md decision 3): springs on real elapsed time (QPC),
#   timed curves for fades, frames paced by DWM (DwmFlush on a pump thread that sleeps
#   on an event while nothing moves); the ring fades out instead of vanishing; the
#   preview scales 0.97 -> 1 and fades in; interrupted motion continues from where it is.
# - decision 9: directional selection. Once a sideways three-finger swipe has opened the
#   ring, the direction of the fingers from where it opened picks the sector at that
#   angle (dead zone, hysteresis), lift switches. Arrow keys pick the sector nearest
#   their direction; Tab/Shift+Tab still step.
# Chain: radial-window-switcher.pre-lookup.wh.cpp -> patch-lookup.py -> patch-spotlight.py
#        -> patch-polish.py   (python radial/regen.py runs the chain)
import os
os.chdir(os.environ.get('RS_ROOT') or os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
p = 'radial-window-switcher.wh.cpp'
s = open(p, encoding='utf-8').read()
assert 'RsPumpProc' not in s, 'already patched'
assert 'altSpaceSearch' in s, 'apply patch-spotlight.py first'


def rep(a, b, count=1):
    global s
    assert s.count(a) == count, (s.count(a), a[:70])
    s = s.replace(a, b)


# --- readme ----------------------------------------------------------------------
rep("  previous one. Arrow keys also work.\n",
    "  previous one. The arrow keys pick the window in that direction.\n")
rep("- Touchpad: swipe three fingers left/right to open the ring and move, lift to\n  switch.",
    "- Touchpad: swipe three fingers left/right to open the ring, then move them\n"
    "  toward any sector to select it, lift to switch.")

# --- messages --------------------------------------------------------------------
rep("constexpr UINT WM_RS_SEARCH = WM_APP + 34;         // Alt+Space\n",
    "constexpr UINT WM_RS_SEARCH = WM_APP + 34;         // Alt+Space\n"
    "constexpr UINT WM_RS_FRAME = WM_APP + 35;          // frame pump: one vsync\n"
    "constexpr UINT WM_RS_DIR = WM_APP + 36;            // wp = degrees*10 + 36000, lp = 1: no hysteresis\n")

# --- motion helpers and the frame pump ---------------------------------------------
rep("static float Clamp01(float v) { return std::clamp(v, 0.f, 1.f); }\n",
    r'''static float Clamp01(float v) { return std::clamp(v, 0.f, 1.f); }

// ---------------------------------------------------------------------------
// Motion: the shared round-1 set. Springs x'' = k(to - x) - c x' on real
// elapsed time; timed curves for fades; frames paced by DWM.
// ---------------------------------------------------------------------------
constexpr float kRsMoveK = 320.f, kRsMoveC = 31.f;    // open / move
constexpr float kRsQuickK = 520.f, kRsQuickC = 43.f;  // hover, highlight
constexpr float kRsOpenMs = 260.f, kRsCloseMs = 160.f, kRsFadeInMs = 120.f;  // exits use the close curve

static double RsNow() {
    static LARGE_INTEGER f{};
    if (!f.QuadPart) QueryPerformanceFrequency(&f);
    LARGE_INTEGER c;
    QueryPerformanceCounter(&c);
    return (double)c.QuadPart / (double)f.QuadPart;
}

static ULONGLONG RsTickMs() { return (ULONGLONG)(RsNow() * 1000.0); }

// One spring step; dt in seconds (callers clamp it to 32 ms). Returns true
// while it still moves; snaps to the target once settled.
static bool RsStep(float& x, float& v, float to, float dt, float k, float c, float eps) {
    if (dt > 0.f) {
        int n = std::max(1, (int)std::ceil(dt / 0.004f));
        float h = dt / n;
        for (int i = 0; i < n; i++) {
            v += (k * (to - x) - c * v) * h;
            x += v * h;
        }
    }
    if (std::fabs(to - x) < eps && std::fabs(v) < eps * 20.f) {
        x = to;
        v = 0.f;
        return false;
    }
    return true;
}

static float RsBezier(float x1, float y1, float x2, float y2, float t) {
    t = Clamp01(t);
    if (t <= 0.f || t >= 1.f) return t;
    auto bz = [](float a, float b, float u) {
        float iu = 1.f - u;
        return 3.f * iu * iu * u * a + 3.f * iu * u * u * b + u * u * u;
    };
    float lo = 0.f, hi = 1.f, u = t;
    for (int i = 0; i < 22; i++) {
        u = (lo + hi) / 2.f;
        if (bz(x1, x2, u) < t) lo = u; else hi = u;
    }
    return bz(y1, y2, u);
}
static float RsOpenCurve(float t) { return RsBezier(0.2f, 0.9f, 0.25f, 1.f, t); }
static float RsCloseCurve(float t) { return RsBezier(0.4f, 0.f, 1.f, 1.f, t); }
static float RsFadeCurve(float t) { return RsBezier(0.f, 0.f, 0.58f, 1.f, t); }

// A fading window lets clicks through to what is under it.
static void RsClickThrough(HWND h, bool on) {
    if (!h) return;
    LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    LONG_PTR want = on ? (ex | WS_EX_TRANSPARENT) : (ex & ~(LONG_PTR)WS_EX_TRANSPARENT);
    if (want != ex) SetWindowLongPtrW(h, GWL_EXSTYLE, want);
}

// Frame pump: while something moves, one WM_RS_FRAME per DWM frame; while
// nothing moves the thread sleeps on an event (no timers, no wakeups).
static HANDLE g_pumpThread = nullptr, g_pumpWake = nullptr, g_pumpDone = nullptr;
static std::atomic<bool> g_pumpOn{false}, g_pumpQuit{false};

static DWORD WINAPI RsPumpProc(LPVOID) {
    while (WaitForSingleObject(g_pumpWake, INFINITE) == WAIT_OBJECT_0 && !g_pumpQuit) {
        while (g_pumpOn && !g_pumpQuit) {
            double a = RsNow();
            HRESULT hr = DwmFlush();
            if (FAILED(hr) || RsNow() - a < 0.0005) {
                Sleep(10);  // no composition to wait for: don't spin
            }
            HWND h = g_hwnd;
            if (!h || g_pumpQuit || !g_pumpOn) break;
            if (PostMessageW(h, WM_RS_FRAME, 0, 0)) {
                WaitForSingleObject(g_pumpDone, 250);  // one frame in flight at a time
            }
        }
    }
    return 0;
}

static void RsKick() {
    if (!g_pumpWake) return;
    if (!g_pumpOn.exchange(true)) SetEvent(g_pumpWake);
}

static void RsPumpStart() {
    g_pumpQuit = false;
    g_pumpWake = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    g_pumpDone = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (g_pumpWake && g_pumpDone) {
        g_pumpThread = CreateThread(nullptr, 0, RsPumpProc, nullptr, 0, nullptr);
    }
}

static void RsPumpStop() {
    g_pumpQuit = true;
    g_pumpOn = false;
    if (g_pumpWake) SetEvent(g_pumpWake);
    if (g_pumpDone) SetEvent(g_pumpDone);
    if (g_pumpThread) {
        WaitForSingleObject(g_pumpThread, INFINITE);  // quit signals both events: it exits within a frame
        CloseHandle(g_pumpThread);
        g_pumpThread = nullptr;
    }
    if (g_pumpWake) CloseHandle(g_pumpWake);
    if (g_pumpDone) CloseHandle(g_pumpDone);
    g_pumpWake = g_pumpDone = nullptr;
}
''')

rep("    return (float)(GetTickCount64() - since);\n", "    return (float)(RsTickMs() - since);\n")

# --- animation state -----------------------------------------------------------------
rep("static std::vector<float> g_hover;  // 0..1 highlight per sector\nstatic float g_pointerAngle = -90.f;\n",
    "static std::vector<float> g_hover;  // 0..1 highlight per sector\n"
    "static std::vector<float> g_hoverV;  // and its spring velocity\n"
    "static std::vector<float> g_secX, g_secV, g_secTo;  // per sector open spring\n"
    "static float g_ringX = 0, g_ringV = 0, g_discX = 0, g_discV = 0, g_discTo = 0;\n"
    "static float g_pointerAngle = -90.f;\n"
    "static float g_pointerV = 0;\n"
    "static float g_alpha = 0, g_alphaFrom = 0;    // the ring's opacity\n"
    "static bool g_closing = false;               // fading out after a switch or cancel\n"
    "static float g_closeFrom = 0;\n"
    "static ULONGLONG g_closeAt = 0;\n"
    "static double g_rsLast = 0;\n"
    "static bool g_rsRunning = false;             // the clock ran last frame (else dt = 0)\n"
    "static float g_previewAlpha = 0;\n")

# --- preview: open curve, 0.97 -> 1, 10 DIP drift, fade in -----------------------------
rep('''    float s = g_lay.scale;
    float t = Clamp01(AnimMs(g_previewAt) / 240.f);
    float e = EaseOutCubic(t);
    float sc = 0.78f + 0.22f * EaseOutBack(t);
''', '''    float s = g_lay.scale;
    float ms = AnimMs(g_previewAt);
    float t = Clamp01(ms / kRsOpenMs);
    float e = RsOpenCurve(t);
    float sc = 0.97f + 0.03f * e;
    g_previewAlpha = RsFadeCurve(ms / kRsFadeInMs);
''')
rep("    float slide = (1.f - e) * 40.f * s;\n", "    float slide = (1.f - e) * 10.f * s;\n")
rep('''    props.opacity = (BYTE)std::lround(255 * (0.35f + 0.65f * e));
    props.fSourceClientAreaOnly = FALSE;
    DwmUpdateThumbnailProperties(g_thumb, &props);
''', '''    // Layered host: the host fades, the thumbnail stays opaque. Glass host:
    // the thumbnail fades over a transparent host.
    const BYTE fadeByte = (BYTE)std::lround(255 * Clamp01(g_previewAlpha * g_alpha));
    props.opacity = g_previewMode == 1 ? 255 : fadeByte;
    props.fSourceClientAreaOnly = FALSE;
    DwmUpdateThumbnailProperties(g_thumb, &props);
    if (g_previewMode == 1) SetLayeredWindowAttributes(g_previewHwnd, 0, fadeByte, LWA_ALPHA);
''')
rep("static bool UpdatePreviewAnim() {\n", r'''// How the preview host fades (setting previewLayeredHost, applied while the
// preview is hidden): 1 = layered window with constant alpha (default);
// 0 = plain window whose client area is DWM glass (black composes as
// transparent) and the thumbnail's own opacity fades.
static int g_previewMode = -1;

static void RsPreviewMode() {
    const int want = g_settings.previewLayeredHost ? 1 : 0;
    if (!g_previewHwnd || want == g_previewMode) return;
    g_previewMode = want;
    LONG_PTR ex = GetWindowLongPtrW(g_previewHwnd, GWL_EXSTYLE);
    if (want) {
        MARGINS m{0, 0, 0, 0};
        DwmExtendFrameIntoClientArea(g_previewHwnd, &m);
        SetWindowLongPtrW(g_previewHwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
        SetLayeredWindowAttributes(g_previewHwnd, 0, 0, LWA_ALPHA);
    } else {
        SetWindowLongPtrW(g_previewHwnd, GWL_EXSTYLE, ex & ~(LONG_PTR)WS_EX_LAYERED);
        MARGINS m{-1, -1, -1, -1};
        DwmExtendFrameIntoClientArea(g_previewHwnd, &m);
    }
}

static void RsPreviewAlpha(float a) {
    const BYTE b = (BYTE)std::lround(255 * Clamp01(a));
    if (g_previewMode == 1) {
        SetLayeredWindowAttributes(g_previewHwnd, 0, b, LWA_ALPHA);
    } else if (g_thumb) {
        DWM_THUMBNAIL_PROPERTIES p{};
        p.dwFlags = DWM_TNP_OPACITY;
        p.opacity = b;
        DwmUpdateThumbnailProperties(g_thumb, &p);
    }
}

static bool UpdatePreviewAnim() {
''')
rep('''    ClosePreview();
    if (!g_settings.showPreview || !g_previewHwnd''', '''    ClosePreview();
    RsPreviewMode();
    if (!g_settings.showPreview || !g_previewHwnd''')

# --- setting: preview host mode (no rebuild needed to switch) ------------------------
rep("*/\n// ==/WindhawkModSettings==", """- previewLayeredHost: true
  $name: Fade the preview with a layered window
  $description: Off fades the preview thumbnail itself over a transparent window instead (try it if previews pop in or show black)
*/
// ==/WindhawkModSettings==""")
rep("    bool altSpaceSearch = true;\n};", "    bool altSpaceSearch = true;\n    bool previewLayeredHost = true;\n};")
rep("    g_altSpaceSearch = s.altSpaceSearch;\n",
    "    g_altSpaceSearch = s.altSpaceSearch;\n"
    "    s.previewLayeredHost = Wh_GetIntSetting(L\"previewLayeredHost\") != 0;\n")
rep("    g_previewAt = GetTickCount64();\n", "    g_previewAt = RsTickMs();\n")

# --- Render: springs instead of per-frame lerps and back-easing --------------------------
rep("static bool Render() {\n", "static bool Render(float dt) {\n")
rep('''    const float step = n > 0 ? 360.f / n : 360.f;
    bool animating = ms < 700.f;

    // Smoothly follow the selection.
    if ((int)g_hover.size() != n) {
        g_hover.assign(n, 0.f);
    }
    for (int i = 0; i < n; i++) {
        float target = (i == g_sel) ? 1.f : 0.f;
        float& h = g_hover[i];
        if (!g_settings.animate) {
            h = target;
        } else {
            h += (target - h) * 0.3f;
            if (fabsf(target - h) < 0.005f) {
                h = target;
            } else {
                animating = true;
            }
        }
    }
    if (n > 0) {
        float target = -90.f + g_sel * step;
        float diff = NormalizeAngle(target - g_pointerAngle);
        if (!g_settings.animate || fabsf(diff) < 0.2f) {
            g_pointerAngle = target;
        } else {
            g_pointerAngle += diff * 0.3f;
            animating = true;
        }
    }
    if (g_textIndex != g_sel) {
        g_textIndex = g_sel;
        g_textChangeAt = GetTickCount64();
    }
    float textT = Clamp01(AnimMs(g_textChangeAt) / 200.f);
    if (textT < 1.f) {
        animating = true;
    }

    float fade = EaseOutCubic(ms / 160.f);
''', '''    const float step = n > 0 ? 360.f / n : 360.f;
    const bool anim = g_settings.animate;
    bool animating = false;

    // Open: the sectors spring out one after another, the ring turns in and
    // the centre disc grows, all on the MOVE spring. Selection: QUICK spring
    // per sector and on the pointer. Everything continues from where it is.
    if ((int)g_hover.size() != n) g_hover.assign(n, 0.f);
    if ((int)g_hoverV.size() != n) g_hoverV.assign(n, 0.f);
    if ((int)g_secX.size() != n) {
        g_secX.assign(n, anim ? 0.f : 1.f);
        g_secV.assign(n, 0.f);
        g_secTo.assign(n, 0.f);
    }
    const float openStagger = n > 0 ? std::min(22.f, 180.f / n) : 0.f;
    for (int i = 0; i < n; i++) {
        if (!anim || ms >= 30.f + i * openStagger) g_secTo[i] = 1.f;
        float target = (i == g_sel) ? 1.f : 0.f;
        if (!anim) {
            g_secX[i] = 1.f, g_secV[i] = 0.f;
            g_hover[i] = target, g_hoverV[i] = 0.f;
            continue;
        }
        if (g_secTo[i] < 1.f) animating = true;
        animating |= RsStep(g_secX[i], g_secV[i], g_secTo[i], dt, kRsMoveK, kRsMoveC, 0.002f);
        animating |= RsStep(g_hover[i], g_hoverV[i], target, dt, kRsQuickK, kRsQuickC, 0.002f);
    }
    if (!anim || ms >= 40.f) g_discTo = 1.f;
    if (!anim) {
        g_ringX = g_discX = 1.f, g_ringV = g_discV = 0.f;
    } else {
        if (g_discTo < 1.f) animating = true;
        animating |= RsStep(g_ringX, g_ringV, 1.f, dt, kRsMoveK, kRsMoveC, 0.002f);
        animating |= RsStep(g_discX, g_discV, g_discTo, dt, kRsMoveK, kRsMoveC, 0.002f);
    }
    if (n > 0) {
        float target = -90.f + g_sel * step;
        float to = g_pointerAngle + NormalizeAngle(target - g_pointerAngle);
        if (!anim) {
            g_pointerAngle = target, g_pointerV = 0.f;
        } else if (RsStep(g_pointerAngle, g_pointerV, to, dt, kRsQuickK, kRsQuickC, 0.2f)) {
            animating = true;
        } else {
            g_pointerAngle = NormalizeAngle(g_pointerAngle);
        }
    }
    if (g_textIndex != g_sel) {
        g_textIndex = g_sel;
        g_textChangeAt = RsTickMs();
    }
    const float textMs = AnimMs(g_textChangeAt);
    float textT = Clamp01(textMs / kRsFadeInMs);
    if (textMs < kRsOpenMs) {
        animating = true;
    }

    // The ring fades in (from where a fade-out left it, if it was reopened).
    const float fadeT = ms / kRsFadeInMs;
    g_alpha = g_alphaFrom + (1.f - g_alphaFrom) * RsFadeCurve(fadeT);
    if (fadeT < 1.f) animating = true;
    float fade = g_alpha;
''')
rep('''                gp::SolidBrush sb(gp::Color(22, 0, 0, 0));''',
    '''                gp::SolidBrush sb(gp::Color((BYTE)std::lround(22 * g_previewAlpha), 0, 0, 0));''')
rep('''            gp::Pen framePen(GetAccentColor(200), 2.f * s);''',
    '''            gp::Pen framePen(GetAccentColor((BYTE)std::lround(200 * g_previewAlpha)), 2.f * s);''')
rep("        float ringRot = -40.f * (1.f - EaseOutCubic(ms / 450.f));\n",
    "        float ringRot = -24.f * (1.f - g_ringX);\n")
rep("            float stagger = std::min(28.f, 220.f / n);\n", "")
rep('''                    float local = Clamp01((ms - 40.f - i * stagger) / 260.f);
                    if (local <= 0.f) continue;
                    float pop = EaseOutBack(local);
                    float appear = EaseOutCubic(local);
''', '''                    float pop = g_secX[i];
                    if (pop <= 0.001f) continue;
                    float appear = Clamp01(pop);
''')
rep("                    float k = 0.55f + 0.45f * pop;\n", "                    float k = 0.8f + 0.2f * pop;\n")
rep("        float cpop = EaseOutBack((ms - 60.f) / 300.f);\n", "        float cpop = g_discX;\n")
rep("(0.6f + 0.4f * cpop)", "(0.85f + 0.15f * cpop)", 3)
rep('''            float te = EaseOutCubic(textT);
            float tw = cr * 1.6f;
            float yOff = (1.f - te) * 10 * s;
''', '''            float te = RsFadeCurve(textT);
            float tw = cr * 1.6f;
            float yOff = std::round((1.f - RsOpenCurve(textMs / kRsOpenMs)) * 6 * s);
''')

# --- Frame, fade-out on hide -------------------------------------------------------------
rep('''static void Frame() {
    bool a = UpdatePreviewAnim();
    bool b = Render();
    g_needFrame = a || b;
    g_dirty = false;
}
''', '''static void PushLayer(float alpha) {
    const Layout& L = g_lay;
    BLENDFUNCTION bf{AC_SRC_OVER, 0, (BYTE)std::lround(255 * Clamp01(alpha)), AC_SRC_ALPHA};
    POINT dst{L.mon.left, L.mon.top};
    SIZE size{L.width, L.height};
    POINT src{0, 0};
    UpdateLayeredWindow(g_hwnd, nullptr, &dst, &size, g_memDC, &src, 0, &bf, ULW_ALPHA);
}

static void FinishHide();

static void Frame() {
    const double now = RsNow();
    const float dt = g_rsRunning ? (float)std::clamp(now - g_rsLast, 0.0, 0.032) : 0.f;
    g_rsLast = now;
    if (g_closing) {
        // Fade out on the close curve; the ring isn't redrawn, only its opacity.
        float t = AnimMs(g_closeAt) / kRsCloseMs;
        if (t >= 1.f || !g_bits) {
            FinishHide();
            return;
        }
        g_alpha = g_closeFrom * (1.f - RsCloseCurve(t));
        PushLayer(g_alpha);
        if (g_previewShown && g_previewHwnd) {
            RsPreviewAlpha(g_alpha * g_previewAlpha);
        }
        g_needFrame = g_rsRunning = true;
        RsKick();
        return;
    }
    bool a = UpdatePreviewAnim();
    bool b = Render(dt);
    g_needFrame = a || b;
    g_dirty = false;
    g_rsRunning = g_needFrame;
    if (g_needFrame) RsKick();
}
''')

rep('''static void HideSwitcher() {
    g_visible = false;
    g_gestureActive = false;
    g_sticky = false;
    g_pending = false;
    ClosePreview();
    if (g_hwnd) {
        KillTimer(g_hwnd, kTimerId);
        ShowWindow(g_hwnd, SW_HIDE);
    }
    FreeDib();
}
''', '''static void FinishHide() {
    g_closing = false;
    g_needFrame = g_rsRunning = false;
    g_alpha = 0.f;
    ClosePreview();
    if (g_hwnd) {
        ShowWindow(g_hwnd, SW_HIDE);
        RsClickThrough(g_hwnd, false);
    }
    RsClickThrough(g_previewHwnd, false);
    FreeDib();
}

// Hides the ring: a short fade-out (click-through meanwhile), or at once.
static void HideSwitcher() {
    const bool shown = g_visible && g_hwnd && g_bits && IsWindowVisible(g_hwnd);
    g_visible = false;
    g_gestureActive = false;
    g_sticky = false;
    g_pending = false;
    if (g_hwnd) {
        KillTimer(g_hwnd, kTimerId);
    }
    if (shown && g_settings.animate) {
        if (!g_closing) {
            g_closing = true;
            g_closeFrom = g_alpha;
            g_closeAt = RsTickMs();
            RsClickThrough(g_hwnd, true);
            RsClickThrough(g_previewHwnd, true);
            g_rsRunning = false;
            RsKick();
        }
        return;
    }
    FinishHide();
}
''')

rep('''    if (!EnsureDib(g_lay.width, g_lay.height)) {
        Wh_Log(L"Failed to allocate DIB");
        g_pending = false;
        return;
    }

    g_visible = true;
    g_pending = false;
    g_animStart = GetTickCount64();
    GetCursorPos(&g_showCursor);
    g_mouseMoved = false;
    g_hover.assign(n, 0.f);
    g_pointerAngle = n > 0 ? -90.f + g_sel * 360.f / n : -90.f;
    g_textIndex = -1;
    ClosePreview();
''', '''    // Reopened while fading out: continue from the current opacity and keep
    // the sectors out; otherwise everything starts closed.
    const bool wasClosing = g_closing;
    if (g_closing) {
        g_closing = false;
        RsClickThrough(g_hwnd, false);
        RsClickThrough(g_previewHwnd, false);
    }
    if (!EnsureDib(g_lay.width, g_lay.height)) {
        Wh_Log(L"Failed to allocate DIB");
        g_pending = false;
        if (wasClosing) FinishHide();
        return;
    }

    g_visible = true;
    g_pending = false;
    g_animStart = RsTickMs();
    GetCursorPos(&g_showCursor);
    g_mouseMoved = false;
    g_alphaFrom = wasClosing ? g_alpha : 0.f;
    g_rsRunning = false;
    if (!wasClosing || (int)g_secX.size() != n) {
        g_hover.assign(n, 0.f);
        g_hoverV.assign(n, 0.f);
        g_secX.assign(n, 0.f);
        g_secV.assign(n, 0.f);
        g_secTo.assign(n, 0.f);
        g_ringX = g_ringV = g_discX = g_discV = g_discTo = 0.f;
        g_pointerAngle = n > 0 ? -90.f + g_sel * 360.f / n : -90.f;
        g_pointerV = 0.f;
    } else {
        std::fill(g_secTo.begin(), g_secTo.end(), 1.f);
        g_discTo = 1.f;
    }
    g_textIndex = -1;
    ClosePreview();
''')
rep("    SetTimer(g_hwnd, kTimerId, 10, nullptr);\n",
    "    SetTimer(g_hwnd, kTimerId, 20, nullptr);  // Alt-up / lift safety net only; frames come from the pump\n")

rep('''    g_hover.assign(g_items.size(), 0.f);
    g_textIndex = -1;''', '''    g_hover.assign(g_items.size(), 0.f);
    g_hoverV.assign(g_items.size(), 0.f);
    g_secX.assign(g_items.size(), 1.f);
    g_secV.assign(g_items.size(), 0.f);
    g_secTo.assign(g_items.size(), 1.f);
    g_textIndex = -1;''')

rep('''    // Requires Alt to be up on several checks in a row (~60 ms), so a single''',
    '''    // Requires Alt to be up on three 20 ms checks in a row (~60 ms), so a single''')
rep('''        GetTickCount64() - g_animStart > 250 && altUpTicks >= 6) {''',
    '''        RsTickMs() - g_animStart > 250 && altUpTicks >= 3) {''')
rep('''    if (g_needFrame || g_dirty) {
        Frame();
    }''', '''    if (g_dirty) {
        Frame();  // frames in motion come from the pump
    }''')

# --- decision 9: arrows pick by direction ------------------------------------------------
rep('''        } else if (vk == VK_RIGHT || vk == VK_DOWN) {
            PostMessageW(hwnd, WM_RS_NEXT, 0, 0);
        } else if (vk == VK_LEFT || vk == VK_UP) {
            PostMessageW(hwnd, WM_RS_PREV, 0, 0);''', '''        } else if (vk == VK_RIGHT || vk == VK_DOWN || vk == VK_LEFT || vk == VK_UP) {
            // The sector nearest that direction (0 = right, 90 = down).
            int deg = vk == VK_RIGHT ? 0 : vk == VK_DOWN ? 90 : vk == VK_LEFT ? 180 : -90;
            PostMessageW(hwnd, WM_RS_DIR, (WPARAM)(deg * 10 + 36000), 1);''')

# --- decision 9: the swipe picks by direction ----------------------------------------------
rep("    double startX = 0, startY = 0, anchorX = 0;\n",
    "    double startX = 0, startY = 0, anchorX = 0, anchorY = 0;\n"
    "    int lastDir = 1 << 30;  // last direction sent, whole degrees\n"
    "    int openSign = 1;       // +1 the ring opened on a swipe right, -1 left\n"
    "    bool free = false;      // left the opening flick: angle selection from now on\n")
rep("constexpr double kSwipeStep = 0.15;    // of the pad width, per window\n",
    "constexpr double kSwipeStep = 0.15;    // of the pad width, per window\n"
    "constexpr double kSwipeDeadZone = 0.04;  // of the pad width: no direction yet\n")
rep('''                s.state = SwipeState::Active;
                s.anchorX = x;
''', '''                s.state = SwipeState::Active;
                s.anchorX = x;
                s.anchorY = y;
                s.lastDir = 1 << 30;
                s.openSign = x >= s.startX ? 1 : -1;
                s.free = false;
''')
rep('''        case SwipeState::Active:
            while (x - s.anchorX >= kSwipeStep) {
                s.anchorX += kSwipeStep;
                PostMessageW(hwnd, WM_RS_NEXT, 0, 0);
            }
            while (s.anchorX - x >= kSwipeStep) {
                s.anchorX -= kSwipeStep;
                PostMessageW(hwnd, WM_RS_PREV, 0, 0);
            }
            break;
''', '''        case SwipeState::Active: {
            // The fingers' direction from where the ring opened picks the
            // sector at that angle; inside the dead zone the selection stays.
            // A plain flick (within 45 degrees of the opening direction and
            // shorter than one step) keeps the default selection, the previous
            // app; once the fingers go further or turn away, the angle decides
            // until they lift.
            double dx = x - s.anchorX, dy = y - s.anchorY;  // pad Y grows downwards, like the screen
            double len = std::hypot(dx, dy);
            if (!s.free) {
                double along = dx * s.openSign;
                bool onAxis = along > 0 && std::fabs(dy) <= along;
                if (len < kSwipeDeadZone || (onAxis && len < kSwipeStep)) {
                    break;
                }
                s.free = true;
            }
            if (len >= kSwipeDeadZone) {
                int deg = (int)std::lround(std::atan2(dy, dx) * 180.0 / 3.14159265358979);
                if (deg != s.lastDir) {
                    s.lastDir = deg;
                    PostMessageW(hwnd, WM_RS_DIR, (WPARAM)(deg * 10 + 36000), 0);
                }
            }
            break;
        }
''')

rep('''static void OnGestureStart() {''', '''// Decision 9: select the sector at an angle (degrees, 0 = right, clockwise).
// With hysteresis the selection only moves once the angle is clearly inside
// another sector, so it doesn't flicker between neighbours.
static void SelectTowards(float angle, bool hysteresis) {
    const int n = (int)g_items.size();
    if (!g_visible || n == 0) {
        return;
    }
    const float step = 360.f / n;
    if (hysteresis && g_sel >= 0 && g_sel < n) {
        float cur = -90.f + g_sel * step;
        float margin = std::min(step * 0.2f, 8.f);
        if (std::fabs(NormalizeAngle(angle - cur)) <= step / 2 + margin) {
            return;
        }
    }
    int idx = (int)std::lround(NormalizeAngle(angle + 90.f) / step);
    const int before = g_sel;
    SetSelection(((idx % n) + n) % n);
    if (g_sel != before) Frame();
}

static void OnGestureStart() {''')

# --- window procedure ----------------------------------------------------------------------
rep('''        case WM_RS_SEARCH:
            OpenSearchFromAltSpace();
            return 0;''', '''        case WM_RS_SEARCH:
            OpenSearchFromAltSpace();
            return 0;
        case WM_RS_DIR:
            SelectTowards(((int)wp - 36000) / 10.f, lp == 0);
            return 0;
        case WM_RS_FRAME: {
            bool more = false;
            if ((g_visible || g_closing) && (g_needFrame || g_dirty || g_closing)) {
                Frame();
                more = g_needFrame || g_closing;
            }
            if (LkAnimFrame()) more = true;
            if (!more) g_pumpOn = false;
            if (g_pumpDone) SetEvent(g_pumpDone);
            return 0;
        }''')
rep('''        case WM_RS_QUIT:
            HideSwitcher();
            LookupClose();''', '''        case WM_RS_QUIT:
            HideSwitcher();
            FinishHide();
            LookupClose(L"", true);''')

# --- thread: layered preview host, the pump ------------------------------------------------
rep('''        g_previewHwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,''', '''        g_previewHwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,''')
rep('''        if (g_previewHwnd) {
            DWM_WINDOW_CORNER_PREFERENCE corner = DWMWCP_ROUND;''', '''        if (g_previewHwnd) {
            SetLayeredWindowAttributes(g_previewHwnd, 0, 0, LWA_ALPHA);  // faded in per frame
            DWM_WINDOW_CORNER_PREFERENCE corner = DWMWCP_ROUND;''')
rep('''        RegisterTouchpad(g_hwnd);
''', '''        RegisterTouchpad(g_hwnd);
        RsPumpStart();
''')
rep('''    if (g_hookThread) {
        PostThreadMessageW(g_hookThreadId, WM_QUIT, 0, 0);''', '''    RsPumpStop();
    if (g_hookThread) {
        PostThreadMessageW(g_hookThreadId, WM_QUIT, 0, 0);''')

open(p, 'w', encoding='utf-8', newline='').write(s)
print('patched polish')
