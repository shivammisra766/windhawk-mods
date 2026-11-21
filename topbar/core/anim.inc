
// ---- Motion: the shared spec (ROUND1.md), springs and the frame clock ----
// Every animation in the bar takes its numbers from here, so everything moves alike. Nothing else.

// Springs, mass 1: x'' = k (target - x) - c x'.
// MOVE: opening, closing, anything that travels or resizes (response about 0.35 s, damping ratio about 0.86).
constexpr float kMoveK = 320.0f, kMoveC = 31.0f;
// QUICK: hover grow and shrink, highlights, small sliders (about 0.28 s, ratio about 0.94).
constexpr float kQuickK = 520.0f, kQuickC = 43.0f;
// Settled when this close AND this slow; then the frame clock stops.
constexpr float kSettlePx = 0.5f, kSettlePxV = 6.0f;          // pixel values (positions, sizes)
constexpr float kSettleUnit = 0.002f, kSettleUnitV = 0.03f;   // 0..1 values (fades, mixes, fractions)
// Longest step the springs take in one frame: a stall must not make anything jump.
constexpr double kMaxFrameDt = 0.032;

// Timed curves, where a spring does not fit (fades, fixed drops). Cubic Bezier control points x1, y1, x2, y2.
constexpr int kOpenMs = 260;                                   // open / enter
constexpr float kOpenCurve[4] = {0.2f, 0.9f, 0.25f, 1.0f};
constexpr int kCloseMs = 160;                                  // close / exit: faster than entries
constexpr float kCloseCurve[4] = {0.4f, 0.0f, 1.0f, 1.0f};
constexpr int kFadeInMs = 120, kFadeOutMs = 90;                // fade only
constexpr float kFadeCurve[4] = {0.0f, 0.0f, 0.58f, 1.0f};
constexpr float kDropDip = 10.0f;                              // a panel drops this far as it opens
constexpr float kScaleInFrom = 0.97f;                          // scale-in start; never below kScaleMin
constexpr float kScaleMin = 0.95f;

// CSS cubic-bezier(x1, y1, x2, y2) at progress t (0..1): solves x(u) = t by Newton, then bisection, returns y(u).
float CubicBezier(const float (&p)[4], float t) {
    if (t <= 0.0f) return 0.0f;
    if (t >= 1.0f) return 1.0f;
    auto bez = [](float a, float b, float u) {  // 1D cubic with end points 0 and 1
        const float v = 1.0f - u;
        return 3.0f * v * v * u * a + 3.0f * v * u * u * b + u * u * u;
    };
    auto dbez = [](float a, float b, float u) {
        const float v = 1.0f - u;
        return 3.0f * v * v * a + 6.0f * v * u * (b - a) + 3.0f * u * u * (1.0f - b);
    };
    float u = t;
    for (int i = 0; i < 6; i++) {
        const float d = dbez(p[0], p[2], u);
        if (fabsf(d) < 1e-5f) break;
        const float e = bez(p[0], p[2], u) - t;
        if (fabsf(e) < 1e-5f) return bez(p[1], p[3], u);
        u -= e / d;
        if (u < 0.0f || u > 1.0f) break;
    }
    if (u < 0.0f || u > 1.0f || fabsf(bez(p[0], p[2], u) - t) > 1e-4f) {
        float lo = 0.0f, hi = 1.0f;
        u = t;
        for (int i = 0; i < 24; i++) {
            const float x = bez(p[0], p[2], u);
            if (fabsf(x - t) < 1e-5f) break;
            (x < t ? lo : hi) = u;
            u = (lo + hi) / 2.0f;
        }
    }
    return bez(p[1], p[3], u);
}
float Clamp01(float v);  // 0..1 clamp; defined in bar/island.inc, declared here so every part can use it.
float EaseOpen(float t) { return CubicBezier(kOpenCurve, t); }
float EaseClose(float t) { return CubicBezier(kCloseCurve, t); }
float EaseFade(float t) { return CubicBezier(kFadeCurve, t); }

// Damped spring in fixed 2 ms steps. Aim retargets from the current value and velocity, so an
// interrupted animation never restarts. Defaults: the MOVE spring, settling as a 0..1 value.
struct Spring {
    float x = 0, v = 0, target = 0;
    float k = kMoveK, c = kMoveC;
    float eps = kSettleUnit, epsV = kSettleUnitV;
    void Aim(float t, float stiffness, float damping) { target = t; k = stiffness; c = damping; }
    void Move(float t) { Aim(t, kMoveK, kMoveC); }    // the MOVE spring
    void Quick(float t) { Aim(t, kQuickK, kQuickC); }  // the QUICK spring
    Spring& Pixels() { eps = kSettlePx; epsV = kSettlePxV; return *this; }    // settles at half a pixel
    Spring& Unit() { eps = kSettleUnit; epsV = kSettleUnitV; return *this; }  // settles at 0.002
    void Snap(float t) { x = target = t; v = 0; }
    bool Settled() const { return fabsf(x - target) < eps && fabsf(v) < epsV; }
    void Step(double dt) {
        if (dt > kMaxFrameDt) dt = kMaxFrameDt;
        while (dt > 0) {
            const double h = dt < 0.002 ? dt : 0.002;
            const double a = k * (target - x) - c * v;
            v += (float)(a * h);
            x += (float)(v * h);
            dt -= h;
        }
        if (Settled()) Snap(target);
    }
};

// Older names, kept so existing call sites compile: both are the MOVE spring now (the spec has one).
constexpr float kSpringExpandK = kMoveK, kSpringExpandC = kMoveC;
constexpr float kSpringCollapseK = kMoveK, kSpringCollapseC = kMoveC;

double QpcSeconds() {
    static LARGE_INTEGER freq = [] { LARGE_INTEGER f; QueryPerformanceFrequency(&f); return f; }();
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    return (double)now.QuadPart / (double)freq.QuadPart;
}

// A thread that wakes only while something animates: it waits for the display's next frame
// and posts one message per frame, never more than one unanswered. The UI thread never blocks.
class FrameClock {
public:
    void Start(HWND hwnd, UINT message) {
        hwnd_ = hwnd;
        message_ = message;
        event_ = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        thread_ = CreateThread(nullptr, 0, Run, this, 0, nullptr);
    }
    void Stop() {
        stop_ = true;
        if (event_) SetEvent(event_);
        if (thread_) {
            WaitForSingleObject(thread_, 2000);
            CloseHandle(thread_);
            thread_ = nullptr;
        }
        if (event_) { CloseHandle(event_); event_ = nullptr; }
    }
    void Wake() {  // Start posting frames. Counted: the island repaints on every frame after one of these.
        wakes_++;
        WakeQuiet();
    }
    void WakeQuiet() {  // Frames for the bar's own hover only: the island is not repainted for them.
        active_ = true;
        if (event_) SetEvent(event_);
    }
    unsigned Wakes() const { return wakes_; }
    void Sleep() { active_ = false; }  // Called from the UI thread when nothing is animating.
    void Acked() { pending_ = false; }
    bool Active() const { return active_; }
private:
    static DWORD WINAPI Run(void* self) {
        auto* c = static_cast<FrameClock*>(self);
        while (!c->stop_) {
            WaitForSingleObject(c->event_, INFINITE);
            while (c->active_ && !c->stop_) {
                const double t0 = QpcSeconds();
                const HRESULT hr = DwmFlush();
                // DwmFlush paces frames on vsync. It can fail or return at once (lock screen, no composition):
                // then, and only then, wait one frame's time instead, so this never spins.
                if (FAILED(hr) || QpcSeconds() - t0 < 0.002) ::Sleep(16);
                if (!c->pending_.exchange(true)) PostMessageW(c->hwnd_, c->message_, 0, 0);
            }
        }
        return 0;
    }
    HWND hwnd_ = nullptr;
    UINT message_ = 0;
    HANDLE event_ = nullptr;
    HANDLE thread_ = nullptr;
    std::atomic<bool> active_{false};
    std::atomic<bool> pending_{false};
    std::atomic<bool> stop_{false};
    std::atomic<unsigned> wakes_{0};
};
