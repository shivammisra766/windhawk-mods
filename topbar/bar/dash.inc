// ---- Dashboards (P6c): shared drawing helpers, page base, idle, hardware (the phone page is in phone.inc) ----
// Pages are modules with HasDashboard(). The island owns switching, the dot column and the slide;
// a page does work only between OnVisibility(Dashboard, true) and (…, false).

// Fixed look (specs/dashboards.md section 2). Cards are the theme's tiles (kTile, kTileHover in types.inc).
const D2D1_COLOR_F kHairline = Rgb(255, 255, 255, 26);
const D2D1_COLOR_F kMuted = Rgb(228, 228, 228, 153);
const D2D1_COLOR_F kAccent = Rgb(228, 228, 228);
const D2D1_COLOR_F kAmber = Rgb(255, 176, 33);
const D2D1_COLOR_F kRed = Rgb(255, 89, 82);
const D2D1_COLOR_F kInk = Rgb(16, 16, 16);

constexpr float kPageW = 380.0f, kPageH = 184.0f;
// One content frame for every page: 24 DIP at the left, 20 top and bottom, and 28 at the right, where the
// page dots hang (island.inc, 10 DIP from the edge). Cards are the theme's 10 DIP radius, buttons full pills.
constexpr float kPadL = 24.0f, kPadT = 20.0f;
constexpr float kContentR = kPageW - 28.0f, kContentB = kPageH - 20.0f;
constexpr float kCardRadius = 10.0f;

D2D1_COLOR_F MixColor(D2D1_COLOR_F a, D2D1_COLOR_F b, float t) {
    t = t < 0 ? 0 : (t > 1 ? 1 : t);
    return D2D1::ColorF(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t);
}
enum TextFlag { TF_Center = 1, TF_Right = 2, TF_Ellipsis = 4, TF_Wrap = 8 };

std::string Utf8(const std::wstring& w) {
    if (w.empty()) return {};
    std::string out(WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr), 0);
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), &out[0], (int)out.size(), nullptr, nullptr);
    return out;
}

std::wstring Wide(const std::string& s) {
    if (s.empty()) return {};
    std::wstring out(MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0), 0);
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), &out[0], (int)out.size());
    return out;
}

// Where the bar keeps content that must survive a reformat: D: when it is a fixed disk, else the user profile.
// Never the Windhawk mod storage, which every process can write.
const std::wstring& DataRoot() {
    static std::wstring root;
    if (root.empty()) {
        auto usable = [](const std::wstring& p) {
            SHCreateDirectoryExW(nullptr, p.c_str(), nullptr);
            const DWORD a = GetFileAttributesW(p.c_str());
            return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
        };
        if (GetDriveTypeW(L"D:\\") == DRIVE_FIXED && usable(L"D:\\windhawk-data\\top-bar")) {
            root = L"D:\\windhawk-data\\top-bar";
        } else {
            wchar_t buf[MAX_PATH] = {};
            GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
            root = std::wstring(buf) + L"\\top-bar";
            usable(root);
        }
    }
    return root;
}

bool WriteFileAtomic(const std::wstring& path, const std::string& data) {
    const std::wstring tmp = path + L".tmp";
    HANDLE f = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    DWORD n = 0;
    bool ok = WriteFile(f, data.data(), (DWORD)data.size(), &n, nullptr) && n == data.size() && FlushFileBuffers(f);
    CloseHandle(f);
    if (ok) ok = MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != FALSE;
    if (!ok) DeleteFileW(tmp.c_str());
    return ok;
}

bool ReadWholeFile(const std::wstring& path, std::string& out, DWORD cap = 16u << 20) {
    HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER sz{};
    bool ok = GetFileSizeEx(f, &sz) && sz.QuadPart <= cap;
    if (ok) {
        out.resize((size_t)sz.QuadPart);
        DWORD n = 0;
        ok = ReadFile(f, out.empty() ? nullptr : &out[0], (DWORD)out.size(), &n, nullptr) && n == out.size();
    }
    CloseHandle(f);
    return ok;
}

ULONGLONG WallSeconds() {
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    return (((ULONGLONG)ft.dwHighDateTime << 32) | ft.dwLowDateTime) / 10000000ULL;
}

// Drawing in DIP relative to the page's top left; everything scales and fades with the DrawCtx.
struct Pg {
    const DrawCtx& c;
    float s;
    explicit Pg(const DrawCtx& ctx) : c(ctx), s(ctx.scale) {}
    D2D1_RECT_F R(float l, float t, float r, float b) const {
        return D2D1::RectF(c.rect.left + l * s, c.rect.top + t * s, c.rect.left + r * s, c.rect.top + b * s);
    }
    float X(float x) const { return c.rect.left + x * s; }
    float Y(float y) const { return c.rect.top + y * s; }
    void Col(D2D1_COLOR_F k, float a = 1.0f) const {
        k.a *= c.alpha * a;
        c.brush->SetColor(k);
    }
    void Fill(float l, float t, float r, float b, float rad, D2D1_COLOR_F k, float a = 1.0f) const {
        Col(k, a);
        c.rt->FillRoundedRectangle(D2D1::RoundedRect(R(l, t, r, b), rad * s, rad * s), c.brush);
    }
    void Outline(float l, float t, float r, float b, float rad, float w, D2D1_COLOR_F k, float a = 1.0f,
                 ID2D1StrokeStyle* style = nullptr) const {
        Col(k, a);
        c.rt->DrawRoundedRectangle(D2D1::RoundedRect(R(l, t, r, b), rad * s, rad * s), c.brush, w * s, style);
    }
    void Dot(float cx, float cy, float r, D2D1_COLOR_F k, float a = 1.0f) const {
        Col(k, a);
        c.rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(X(cx), Y(cy)), r * s, r * s), c.brush);
    }
    void Ring(float cx, float cy, float r, float w, D2D1_COLOR_F k, float a = 1.0f) const {
        Col(k, a);
        c.rt->DrawEllipse(D2D1::Ellipse(D2D1::Point2F(X(cx), Y(cy)), r * s, r * s), c.brush, w * s);
    }
    void Line(float x1, float y1, float x2, float y2, float w, D2D1_COLOR_F k, float a = 1.0f) const {
        Col(k, a);
        c.rt->DrawLine(D2D1::Point2F(X(x1), Y(y1)), D2D1::Point2F(X(x2), Y(y2)), c.brush, w * s);
    }
    void Text(const std::wstring& t, float l, float tp, float r, float b, float size, D2D1_COLOR_F k, int flags = 0,
              int weight = 400) const {
        if (t.empty()) return;
        Col(k);
        TextOpts o;
        o.size = size * s;
        o.maxW = (r - l) * s;
        o.maxH = (b - tp) * s;
        o.center = flags & TF_Center;
        o.right = flags & TF_Right;
        o.ellipsis = flags & TF_Ellipsis;
        o.wrap = flags & TF_Wrap;
        o.weight = weight;
        g_text.Draw(c.rt, t, X(l), Y(tp), c.brush, o);
    }
};

// Width in DIP of a text at a size and weight.
float TextWidth(const std::wstring& t, float size, int weight = 400) {
    TextOpts o;
    o.size = size * Scale();
    o.weight = weight;
    Com<IDWriteTextLayout> layout = g_text.Layout(t, o);
    if (!layout) return 0;
    DWRITE_TEXT_METRICS m{};
    layout->GetMetrics(&m);
    return m.widthIncludingTrailingWhitespace / Scale();
}

// Arc from 12 o'clock, clockwise, `frac` of a turn. Round caps.
void DrawArcFrac(const Pg& p, float cx, float cy, float r, float frac, float w, D2D1_COLOR_F k) {
    if (frac <= 0.002f) return;
    static Com<ID2D1StrokeStyle> round;
    if (!round) {
        D2D1_STROKE_STYLE_PROPERTIES sp = D2D1::StrokeStyleProperties(D2D1_CAP_STYLE_ROUND, D2D1_CAP_STYLE_ROUND);
        g_factory->CreateStrokeStyle(sp, nullptr, 0, round.Put());
    }
    p.Col(k);
    if (frac >= 0.999f) {
        p.c.rt->DrawEllipse(D2D1::Ellipse(D2D1::Point2F(p.X(cx), p.Y(cy)), r * p.s, r * p.s), p.c.brush, w * p.s);
        return;
    }
    const float a = frac * 6.2831853f;
    Com<ID2D1PathGeometry> geo;
    Com<ID2D1GeometrySink> sink;
    if (FAILED(g_factory->CreatePathGeometry(geo.Put())) || FAILED(geo->Open(sink.Put()))) return;
    const float R = r * p.s;
    sink->BeginFigure(D2D1::Point2F(p.X(cx), p.Y(cy) - R), D2D1_FIGURE_BEGIN_HOLLOW);
    sink->AddArc(D2D1::ArcSegment(D2D1::Point2F(p.X(cx) + R * sinf(a), p.Y(cy) - R * cosf(a)), D2D1::SizeF(R, R), 0,
                                  D2D1_SWEEP_DIRECTION_CLOCKWISE, frac > 0.5f ? D2D1_ARC_SIZE_LARGE : D2D1_ARC_SIZE_SMALL));
    sink->EndFigure(D2D1_FIGURE_END_OPEN);
    sink->Close();
    p.c.rt->DrawGeometry(geo.Get(), p.c.brush, w * p.s, round.Get());
}

// ---- Page base: pointer hit rects in DIP, rebuilt by each Draw ----
struct HitRect {
    float l, t, r, b;
    int id;
};

class PageBase : public IModule {
public:
    bool HasDashboard() const override { return true; }
    Size2 Measure(View) override { return {kPageW, kPageH}; }
    void Start(Services& s) override { sv_ = &s; }
    void Stop() override { if (sv_) sv_->KillTimer(this); }
    void OnVisibility(View v, bool shown) override {
        if (v != View::Dashboard || shown == shown_) return;
        shown_ = shown;
        ResetHover();
        hover_ = down_ = 0;
        if (shown) Shown(); else Hidden();
    }
    bool OnPointer(const PointerEvent& e, View) override {
        const float x = e.pt.x / Scale(), y = e.pt.y / Scale();
        int id = 0;
        if (e.kind != PointerEvent::Leave) {
            for (const HitRect& h : hits_) if (x >= h.l && x < h.r && y >= h.t && y < h.b) id = h.id;
        }
        if (e.kind == PointerEvent::Down) down_ = id;
        bool changed = id != hover_;
        if (changed && hoverFades_) HoverChanged(hover_, id);
        hover_ = id;
        if (e.kind == PointerEvent::Up) {
            const int was = down_;
            down_ = 0;
            if (was && was == id) { Click(id); changed = true; }
        }
        if (e.kind == PointerEvent::Leave) down_ = 0;
        if (changed && sv_) sv_->Invalidate();
        return id != 0;
    }
    bool Animating(View v) const override { return v == View::Dashboard && hoverFades_ && !hoverIn_.Settled(); }
protected:
    virtual void Shown() {}
    virtual void Hidden() {}
    virtual void Click(int) {}
    void Hit(float l, float t, float r, float b, int id) { hits_.push_back({l, t, r, b, id}); }
    // How lit a hover target is, 0..1: the new one rises while the old one fades, both on the QUICK spring.
    // Pages that set hoverFades_ call it from Draw, which is where the spring steps.
    float HoverAmt(int id, double now) {
        if (!hoverIn_.Settled()) hoverIn_.Step(IslStepDt(hoverAt_, now));
        else hoverAt_ = 0;
        return HoverAmtNow(id);
    }
    void ResetHover() {  // Shown or hidden: nothing stays lit from before.
        hoverIn_.Snap(1.0f);
        prevHover_ = 0;
        prevAmt_ = 0;
        hoverAt_ = 0;
    }
    Services* sv_ = nullptr;
    bool shown_ = false;
    bool hoverFades_ = false;
    int hover_ = 0, down_ = 0;
    std::vector<HitRect> hits_;
private:
    float HoverAmtNow(int id) const {
        if (!id) return 0.0f;
        const float in = std::min(std::max(hoverIn_.x, 0.0f), 1.0f);
        float a = 0;
        if (id == hover_) a += in;
        if (id == prevHover_) a += prevAmt_ * (1.0f - in);
        return std::min(a, 1.0f);
    }
    void HoverChanged(int from, int to) {
        const float fromAmt = HoverAmtNow(from), toAmt = HoverAmtNow(to);
        prevHover_ = from;
        prevAmt_ = fromAmt;
        hoverIn_.eps = kIslEpsUnit;
        hoverIn_.x = to ? toAmt : 0.0f;  // Retarget from what shows now.
        hoverIn_.v = 0;
        hoverIn_.Aim(1.0f, kIslQuickK, kIslQuickC);
        hoverAt_ = 0;
        if (sv_) sv_->WakeAnimation();
    }
    Spring hoverIn_;
    double hoverAt_ = 0;
    int prevHover_ = 0;
    float prevAmt_ = 0;
};

// ---- Idle ----
class IdlePage : public PageBase {
public:
    const wchar_t* Id() const override { return L"page-idle"; }
    int DashboardOrder() const override { return 10; }
    void Draw(const DrawCtx& c) override {
        Pg p(c);
        hits_.clear();
        Hit(0, 0, kPageW, kPageH, 1);  // The whole page: a click opens the calendar.
        wchar_t tm[40] = {}, dt[64] = {};
        GetTimeFormatEx(LOCALE_NAME_USER_DEFAULT, TIME_NOSECONDS, nullptr, nullptr, tm, 40);
        GetDateFormatEx(LOCALE_NAME_USER_DEFAULT, 0, nullptr, L"dddd, MMMM d", dt, 64, nullptr);
        const float mid = (kPadL + kContentR) / 2.0f;
        p.Text(tm, kPadL, 36, kContentR, 104, 56, kFg, TF_Center, 700);
        p.Text(dt, kPadL, 106, kContentR, 130, 16, kMuted, TF_Center, 600);
        if (g_battery >= 0) {
            wchar_t line[64];
            if (!g_charging && life_ != 0xFFFFFFFFu && life_ > 0) {
                swprintf_s(line, L"%d%%   %uh %02um left", g_battery, life_ / 3600, (life_ / 60) % 60);
            } else {
                swprintf_s(line, L"%d%%", g_battery);
            }
            const float tw = TextWidth(line, 11);
            const float x0 = floorf(mid - (tw + 22.0f) / 2.0f + 0.5f);
            const bool low = !g_charging && g_battery <= 20;
            IconId icon = g_charging ? I_bolt : g_battery >= 90 ? I_batfull : g_battery >= 60 ? I_bathigh : g_battery >= 35 ? I_batmed : g_battery >= 15 ? I_batlow : I_batwarn;
            p.Col(low ? kRed : kFg);
            g_icons.Draw(c.rt, c.brush, icon, p.X(x0 + 7), p.Y(152), 14.0f * c.scale);
            p.Text(line, x0 + 22, 142, x0 + 22 + tw + 4, 162, 11, low ? kRed : kMuted);
        }
    }
protected:
    void Click(int) override { IslandOpenCalendar(); }
    void Shown() override {
        SYSTEM_POWER_STATUS st{};
        life_ = GetSystemPowerStatus(&st) ? st.BatteryLifeTime : 0xFFFFFFFFu;
    }
private:
    DWORD life_ = 0xFFFFFFFFu;
};

// ---- Hardware ----
// CPU, RAM and disk are cheap and sampled on the bar thread at 1 Hz. GPU and network come from PDH: the
// first PDH use blocks for about half a second, so a worker owns it and only runs while the page shows.
struct HwShared {
    std::atomic<int> gpu{-1};          // percent, -1 unavailable
    std::atomic<long long> up{-1};     // bytes per second
    std::atomic<long long> down{-1};
    std::atomic<bool> run{false};
    std::atomic<bool> alive{false};
    Services* sv = nullptr;
};
HwShared g_hw;
HANDLE g_hwEvent = nullptr;
PDH_HQUERY g_pdhQuery = nullptr;
PDH_HCOUNTER g_pdhGpu = nullptr, g_pdhUp = nullptr, g_pdhDown = nullptr;

// Sum of every item that matches `filter`, grouped by `keyOf`; mode 0 = max of the groups, 1 = sum.
double PdhArray(PDH_HCOUNTER counter, bool gpu) {
    DWORD bytes = 0, count = 0;
    if (PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &bytes, &count, nullptr) != (PDH_STATUS)PDH_MORE_DATA) return -1;
    std::vector<BYTE> buf(bytes + 64);
    auto* items = reinterpret_cast<PDH_FMT_COUNTERVALUE_ITEM_W*>(buf.data());
    if (PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &bytes, &count, items) != ERROR_SUCCESS) return -1;
    std::unordered_map<std::wstring, double> groups;
    double sum = 0;
    for (DWORD i = 0; i < count; i++) {
        if (items[i].FmtValue.CStatus != PDH_CSTATUS_VALID_DATA && items[i].FmtValue.CStatus != PDH_CSTATUS_NEW_DATA) continue;
        const std::wstring name = items[i].szName;
        const double v = items[i].FmtValue.doubleValue;
        if (gpu) {  // per engine, summed over processes; the busiest engine is the load
            const size_t at = name.find(L"_luid_");
            groups[at == std::wstring::npos ? name : name.substr(at)] += v;
        } else {
            if (name.find(L"Loopback") != std::wstring::npos || name.find(L"vEthernet") != std::wstring::npos ||
                name.find(L"isatap") != std::wstring::npos || name.find(L"Teredo") != std::wstring::npos) continue;
            sum += v;
        }
    }
    if (!gpu) return sum;
    double best = 0;
    for (auto& g : groups) best = std::max(best, g.second);
    return best;
}

DWORD WINAPI HwWorker(void*) {
    for (;;) {
        if (!g_pdhQuery && PdhOpenQueryW(nullptr, 0, &g_pdhQuery) == ERROR_SUCCESS) {
            PdhAddEnglishCounterW(g_pdhQuery, L"\\GPU Engine(*engtype_3D)\\Utilization Percentage", 0, &g_pdhGpu);
            PdhAddEnglishCounterW(g_pdhQuery, L"\\Network Interface(*)\\Bytes Sent/sec", 0, &g_pdhUp);
            PdhAddEnglishCounterW(g_pdhQuery, L"\\Network Interface(*)\\Bytes Received/sec", 0, &g_pdhDown);
        }
        if (g_pdhQuery) {
            PdhCollectQueryData(g_pdhQuery);  // Baseline: rates need two samples.
            while (g_hw.run) {
                WaitForSingleObject(g_hwEvent, 1000);
                if (!g_hw.run) break;
                if (PdhCollectQueryData(g_pdhQuery) != ERROR_SUCCESS) continue;
                if (g_pdhGpu) {
                    const double v = PdhArray(g_pdhGpu, true);
                    g_hw.gpu = v < 0 ? -1 : (int)(std::min(v, 100.0) + 0.5);
                }
                if (g_pdhUp) g_hw.up = (long long)std::max(PdhArray(g_pdhUp, false), -1.0);
                if (g_pdhDown) g_hw.down = (long long)std::max(PdhArray(g_pdhDown, false), -1.0);
                if (g_hw.sv) g_hw.sv->Post([] { if (g_hw.sv) g_hw.sv->Invalidate(); });
            }
        } else {
            g_hw.run = false;
        }
        g_hw.alive = false;
        if (!(g_hw.run && !g_hw.alive.exchange(true))) break;
    }
    return 0;
}

class HardwarePage : public PageBase {
public:
    const wchar_t* Id() const override { return L"page-hardware"; }
    int DashboardOrder() const override { return 40; }
    void Draw(const DrawCtx& c) override {
        Pg p(c);
        struct Card { const wchar_t* label; std::wstring value; float frac; int glyph; };
        wchar_t b[48];
        Card cards[6];
        swprintf_s(b, L"%d%%", cpu_);
        cards[0] = {L"CPU", cpu_ < 0 ? L"--" : b, cpu_ < 0 ? -1.0f : cpu_ / 100.0f, 0};
        wchar_t ram[48];
        swprintf_s(ram, L"%.1f / %.1f GB", ramUsed_, ramTotal_);
        cards[1] = {L"RAM", ramTotal_ > 0.1 ? ram : L"--", ramTotal_ > 0.1 ? (float)(ramUsed_ / ramTotal_) : -1.0f, 1};
        wchar_t gp[16];
        swprintf_s(gp, L"%d%%", g_hw.gpu.load());
        cards[2] = {L"GPU", g_hw.gpu < 0 ? L"--" : gp, g_hw.gpu < 0 ? -1.0f : g_hw.gpu / 100.0f, 2};
        wchar_t nu[32], nd[32];
        swprintf_s(nu, L"%.1f Mbps", g_hw.up.load() * 8.0 / 1e6);
        swprintf_s(nd, L"%.1f Mbps", g_hw.down.load() * 8.0 / 1e6);
        cards[3] = {L"NET UP", g_hw.up < 0 ? L"--" : nu, -1.0f, 3};
        cards[4] = {L"NET DOWN", g_hw.down < 0 ? L"--" : nd, -1.0f, 4};
        wchar_t dk[48];
        swprintf_s(dk, L"%.0f / %.0f GB", diskUsed_, diskTotal_);
        cards[5] = {L"DISK C:", diskTotal_ > 0.1 ? dk : L"--", diskTotal_ > 0.1 ? (float)(diskUsed_ / diskTotal_) : -1.0f, 5};
        // Reading order: CPU, NET UP / RAM, NET DOWN / GPU, DISK.
        static const int order[6] = {0, 3, 1, 4, 2, 5};
        // Two columns of three cards fill the content frame; label and value sit on the same lines in every
        // card of a row (cards without a meter keep the meter's space empty).
        const float gapX = 8, gapY = 9, ch = 42;
        const float cw = (kContentR - kPadL - gapX) / 2.0f;
        for (int i = 0; i < 6; i++) {
            const Card& k = cards[order[i]];
            const float l = kPadL + (i % 2) * (cw + gapX), t = kPadT + (i / 2) * (ch + gapY), r = l + cw, bt = t + ch;
            p.Fill(l, t, r, bt, kCardRadius, kTile);
            D2D1_COLOR_F tint = k.frac >= 0.90f ? kRed : k.frac >= 0.75f ? kAmber : kAccent;
            Glyph(p, k.glyph, l + 16, t + ch / 2, tint);
            p.Text(k.label, l + 30, t + 4, r - 10, t + 18, 11, kMuted);
            p.Text(k.value, l + 30, t + 16, r - 10, t + 32, 13.5f, kFg, TF_Ellipsis, 600);
            if (k.frac >= 0) {
                p.Fill(l + 30, bt - 8, r - 10, bt - 5.5f, 1.25f, kHairline);
                const float w = (r - 10 - l - 30) * std::min(k.frac, 1.0f);
                if (w > 0.5f) p.Fill(l + 30, bt - 8, l + 30 + w, bt - 5.5f, 1.25f, tint);
            }
        }
    }
protected:
    void Shown() override {
        cpu_ = -1;
        kPrev_ = 0;
        g_hw.gpu = -1;
        g_hw.up = g_hw.down = -1;
        g_hw.sv = sv_;
        tick_ = 0;
        Sample();
        sv_->SetTimer(this, 1000, [this] { Sample(); });
        if (!g_hwEvent) g_hwEvent = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        g_hw.run = true;
        if (!g_hw.alive.exchange(true)) {
            if (HANDLE h = CreateThread(nullptr, 0, HwWorker, nullptr, 0, nullptr)) CloseHandle(h);
            else g_hw.alive = false;
        }
    }
    void Hidden() override {
        sv_->KillTimer(this);
        g_hw.run = false;
        if (g_hwEvent) SetEvent(g_hwEvent);
    }
private:
    void Sample() {
        FILETIME idle, kern, user;
        if (GetSystemTimes(&idle, &kern, &user)) {
            auto u = [](FILETIME f) { return ((ULONGLONG)f.dwHighDateTime << 32) | f.dwLowDateTime; };
            const ULONGLONG i = u(idle), k = u(kern) + u(user);  // kernel time includes idle
            if (kPrev_) {
                const ULONGLONG dk = k - kPrev_, di = i - iPrev_;
                if (dk > 0) cpu_ = (int)(100.0 * (double)(dk - std::min(di, dk)) / (double)dk + 0.5);
            }
            kPrev_ = k;
            iPrev_ = i;
        }
        MEMORYSTATUSEX m{sizeof(m)};
        if (GlobalMemoryStatusEx(&m)) {
            ramTotal_ = m.ullTotalPhys / 1073741824.0;
            ramUsed_ = (m.ullTotalPhys - m.ullAvailPhys) / 1073741824.0;
        }
        if (tick_++ % 30 == 0) {
            ULARGE_INTEGER avail{}, total{}, freeB{};
            if (GetDiskFreeSpaceExW(L"C:\\", &avail, &total, &freeB) && total.QuadPart) {
                diskTotal_ = total.QuadPart / 1073741824.0;
                diskUsed_ = (total.QuadPart - freeB.QuadPart) / 1073741824.0;
            }
        }
        sv_->Invalidate();
    }
    static void Glyph(const Pg& p, int id, float x, float y, D2D1_COLOR_F k) {
        switch (id) {
            case 0: p.Outline(x - 6, y - 6, x + 6, y + 6, 2, 1.3f, k); p.Fill(x - 2.5f, y - 2.5f, x + 2.5f, y + 2.5f, 1, k); break;
            case 1: for (int i = -1; i <= 1; i++) p.Fill(x + i * 4.5f - 1.5f, y - 6, x + i * 4.5f + 1.5f, y + 6, 1, k); break;
            case 2: p.Outline(x - 7, y - 5, x + 7, y + 5, 2, 1.3f, k); p.Ring(x, y, 2.5f, 1.3f, k); break;
            case 3: p.Line(x, y + 6, x, y - 5, 1.6f, k); p.Line(x - 4, y - 1, x, y - 5, 1.6f, k); p.Line(x + 4, y - 1, x, y - 5, 1.6f, k); break;
            case 4: p.Line(x, y - 6, x, y + 5, 1.6f, k); p.Line(x - 4, y + 1, x, y + 5, 1.6f, k); p.Line(x + 4, y + 1, x, y + 5, 1.6f, k); break;
            default: p.Outline(x - 7, y - 4, x + 7, y + 4, 2.5f, 1.3f, k); p.Dot(x + 3.5f, y, 1.2f, k); break;
        }
    }
    int cpu_ = -1, tick_ = 0;
    ULONGLONG kPrev_ = 0, iPrev_ = 0;
    double ramUsed_ = 0, ramTotal_ = 0, diskUsed_ = 0, diskTotal_ = 0;
};


IdlePage g_idlePage;
HardwarePage g_hardwarePage;
