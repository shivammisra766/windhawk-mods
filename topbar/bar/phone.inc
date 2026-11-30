// ---- Phone: the island's native Phone page and the collapsed phone indicator (round PH, PH1/PH2) ----
// The PCTracker agent writes %LOCALAPPDATA%\PCTracker\status\island.json while phone link runs (contract 1,
// "phone" object). A worker waits on a change notification for that folder (nothing polls) and hands each
// changed file to the UI thread, the same way transfers.inc does with transfers.tsv.
// Page: battery and charging, Do-not-disturb switch, unread count, the latest notification line, the call
// card (Answer/Reject while it rings, End while it is on), and "Open phone".
// Collapsed: nothing unless there is something: a ringing call owns the pill; unread notifications add a small
// phone glyph and the count next to the clock (setting phoneIndicator).
// Actions (contract 3) are small files in %LOCALAPPDATA%\PCTracker\control\phone\ written atomically; the agent
// allow-lists, validates and deletes them. "Open phone" calls OpenPhonePanel (the island-panel unit's
// topbar/bar/phonepanel.inc), which writes the panel_open request itself.

void OpenPhonePanel(const wchar_t* view, const wchar_t* pkg);  // topbar/bar/phonepanel.inc / phonepanel.h

// ---- A small JSON reader: only what island.json needs. Depth and size are capped; garbage reads as null. ----
struct JV {
    char t = 'n';  // n null, b bool, d number, s string, o object, a array
    bool b = false;
    double d = 0;
    std::string s;
    std::vector<std::string> keys;  // objects: keys[i] names vals[i]
    std::vector<JV> vals;           // objects and arrays
    const JV* Get(const char* key) const {
        if (t != 'o') return nullptr;
        for (size_t i = 0; i < keys.size(); i++) if (keys[i] == key) return &vals[i];
        return nullptr;
    }
};

struct JsonReader {
    const std::string& in;
    size_t at = 0;
    bool bad = false;
    explicit JsonReader(const std::string& s) : in(s) {}
    void Ws() { while (at < in.size() && (in[at] == ' ' || in[at] == '\t' || in[at] == '\r' || in[at] == '\n')) at++; }
    static void Utf8Add(std::string& o, unsigned cp) {
        if (cp < 0x80) o += (char)cp;
        else if (cp < 0x800) { o += (char)(0xC0 | (cp >> 6)); o += (char)(0x80 | (cp & 0x3F)); }
        else if (cp < 0x10000) { o += (char)(0xE0 | (cp >> 12)); o += (char)(0x80 | ((cp >> 6) & 0x3F)); o += (char)(0x80 | (cp & 0x3F)); }
        else { o += (char)(0xF0 | (cp >> 18)); o += (char)(0x80 | ((cp >> 12) & 0x3F)); o += (char)(0x80 | ((cp >> 6) & 0x3F)); o += (char)(0x80 | (cp & 0x3F)); }
    }
    bool Hex4(unsigned& v) {
        if (at + 4 > in.size()) return false;
        v = 0;
        for (int i = 0; i < 4; i++) {
            const char c = in[at + i];
            v <<= 4;
            if (c >= '0' && c <= '9') v |= c - '0';
            else if (c >= 'a' && c <= 'f') v |= c - 'a' + 10;
            else if (c >= 'A' && c <= 'F') v |= c - 'A' + 10;
            else return false;
        }
        at += 4;
        return true;
    }
    bool Str(std::string& out) {  // at is on the opening quote
        out.clear();
        at++;
        while (at < in.size()) {
            const char c = in[at++];
            if (c == '"') return true;
            if (out.size() > 4096) { bad = true; return false; }
            if (c != '\\') { out += c; continue; }
            if (at >= in.size()) break;
            const char e = in[at++];
            switch (e) {
                case 'n': out += '\n'; break;
                case 't': out += '\t'; break;
                case 'r': out += '\r'; break;
                case 'b': out += '\b'; break;
                case 'f': out += '\f'; break;
                case 'u': {
                    unsigned cp = 0;
                    if (!Hex4(cp)) { bad = true; return false; }
                    if (cp >= 0xD800 && cp < 0xDC00 && at + 1 < in.size() && in[at] == '\\' && in[at + 1] == 'u') {
                        const size_t save = at;
                        at += 2;
                        unsigned lo = 0;
                        if (Hex4(lo) && lo >= 0xDC00 && lo < 0xE000) cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                        else at = save;
                    }
                    Utf8Add(out, cp);
                    break;
                }
                default: out += e; break;  // " \ /
            }
        }
        bad = true;
        return false;
    }
    bool Value(JV& v, int depth) {
        Ws();
        if (at >= in.size() || depth > 12) { bad = true; return false; }
        const char c = in[at];
        if (c == '{' || c == '[') {
            const bool obj = c == '{';
            v.t = obj ? 'o' : 'a';
            at++;
            Ws();
            if (at < in.size() && in[at] == (obj ? '}' : ']')) { at++; return true; }
            for (;;) {
                Ws();
                std::string key;
                if (obj) {
                    if (at >= in.size() || in[at] != '"' || !Str(key)) { bad = true; return false; }
                    Ws();
                    if (at >= in.size() || in[at] != ':') { bad = true; return false; }
                    at++;
                }
                JV child;
                if (!Value(child, depth + 1)) return false;
                if (v.vals.size() >= 256) { bad = true; return false; }
                if (obj) v.keys.push_back(std::move(key));
                v.vals.push_back(std::move(child));
                Ws();
                if (at < in.size() && in[at] == ',') { at++; continue; }
                if (at < in.size() && in[at] == (obj ? '}' : ']')) { at++; return true; }
                bad = true;
                return false;
            }
        }
        if (c == '"') { v.t = 's'; return Str(v.s); }
        if (!in.compare(at, 4, "true")) { v.t = 'b'; v.b = true; at += 4; return true; }
        if (!in.compare(at, 5, "false")) { v.t = 'b'; v.b = false; at += 5; return true; }
        if (!in.compare(at, 4, "null")) { v.t = 'n'; at += 4; return true; }
        char* end = nullptr;
        const double d = strtod(in.c_str() + at, &end);
        if (end == in.c_str() + at) { bad = true; return false; }
        v.t = 'd';
        v.d = d;
        at = (size_t)(end - in.c_str());
        return true;
    }
};

// ---- What the page shows ----
enum PhoneCall { PC_Idle, PC_Ringing, PC_Active, PC_Dialing };
struct PhoneSnap {
    bool have = false;        // the file has a "phone" object
    ULONGLONG ts = 0;         // the file's own heartbeat, wall ms
    bool connected = false, charging = false, dnd = false, mirror = false;
    int battery = -1;         // 0..100, -1 unknown
    int unread = 0;
    std::wstring latestApp, latestTitle;
    int call = PC_Idle;
    std::wstring callName;
};

bool ReadIslandFile(std::string& out) {
    out.clear();
    const std::wstring path = XferDir() + L"\\island.json";
    HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                           nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER sz{};
    bool ok = GetFileSizeEx(f, &sz) && sz.QuadPart <= (1 << 20);
    if (ok) {
        out.resize((size_t)sz.QuadPart);
        DWORD n = 0;
        ok = ReadFile(f, out.empty() ? nullptr : &out[0], (DWORD)out.size(), &n, nullptr) && n == out.size();
    }
    CloseHandle(f);
    return ok;
}

static bool JBool(const JV* v, bool def = false) { return v && v->t == 'b' ? v->b : def; }
static std::wstring JText(const JV* v, size_t cap) {
    if (!v || v->t != 's') return {};
    std::wstring w = Wide(v->s);
    if (w.size() > cap) w.resize(cap);
    for (wchar_t& ch : w) if (ch < 32) ch = L' ';
    return w;
}

PhoneSnap ParseIsland(const std::string& data) {
    PhoneSnap s;
    if (data.empty()) return s;
    JsonReader r(data);
    JV root;
    if (!r.Value(root, 0) || r.bad || root.t != 'o') return s;
    const JV* v = root.Get("v");
    if (v && v->t == 'd' && v->d >= 2) return s;  // A format this bar does not know: show nothing.
    const JV* ts = root.Get("ts");
    if (ts && ts->t == 'd' && ts->d > 0) s.ts = (ULONGLONG)ts->d;
    const JV* ph = root.Get("phone");
    if (!ph || ph->t != 'o') return s;  // Absent: no phone data.
    s.have = true;
    s.connected = JBool(ph->Get("connected"));
    const JV* bat = ph->Get("battery");
    s.battery = bat && bat->t == 'd' ? std::clamp((int)bat->d, 0, 100) : -1;
    s.charging = JBool(ph->Get("charging"));
    s.dnd = JBool(ph->Get("dnd"));
    s.mirror = JBool(ph->Get("mirror"));
    const JV* un = ph->Get("unread");
    s.unread = un && un->t == 'd' ? std::clamp((int)un->d, 0, 999) : 0;
    if (const JV* l = ph->Get("latest")) {
        s.latestApp = JText(l->Get("app"), 40);
        s.latestTitle = JText(l->Get("title"), 80);
    }
    if (const JV* c = ph->Get("call")) {
        const JV* st = c->Get("state");
        if (st && st->t == 's') {
            s.call = st->s == "ringing" ? PC_Ringing : st->s == "active" ? PC_Active : st->s == "dialing" ? PC_Dialing : PC_Idle;
        }
        s.callName = JText(c->Get("name"), 60);
    }
    return s;
}

// ---- Actions (contract 3): control\phone\<random>.json = {"v":1,"ts":ms,"nonce":hex,"action":...} ----
bool PhoneRandomHex(char* out, int bytes) {
    typedef BOOLEAN(WINAPI * RandFn)(PVOID, ULONG);
    static RandFn fn = (RandFn)GetProcAddress(GetModuleHandleW(L"advapi32.dll"), "SystemFunction036");  // RtlGenRandom
    unsigned char b[32] = {};
    if (!fn || bytes > 32 || !fn(b, (ULONG)bytes)) return false;
    for (int i = 0; i < bytes; i++) sprintf_s(out + i * 2, 3, "%02x", b[i]);
    return true;
}

// `extra` is already-valid JSON members without the braces, e.g. "\"on\": true", or empty.
bool PhoneAction(const char* action, const std::string& extra = {}) {
    char nonce[33] = {};
    if (!PhoneRandomHex(nonce, 16)) return false;  // Never a guessable nonce.
    const std::wstring dir = XferBase() + L"\\control\\phone";
    SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
    std::string json = "{\"v\": 1, \"ts\": " + std::to_string(WallMs()) + ", \"nonce\": \"" + nonce + "\", \"action\": \"" + action + "\"";
    if (!extra.empty()) json += ", " + extra;
    json += "}";
    return WriteFileAtomic(dir + L"\\" + Wide(nonce) + L".json", json);
}

HANDLE g_phStop = nullptr;
DWORD WINAPI PhoneThread(void*);

// A phone glyph: a rounded body and a home bar. cx, cy is its centre in DIP; k scales it (1 = 8x13).
void DrawPhoneGlyph(const Pg& p, float cx, float cy, D2D1_COLOR_F col, float k = 1.0f, float a = 1.0f) {
    p.Outline(cx - 4 * k, cy - 6.5f * k, cx + 4 * k, cy + 6.5f * k, 2.2f * k, 1.4f, col, a);
    p.Line(cx - 1.4f * k, cy + 4.2f * k, cx + 1.4f * k, cy + 4.2f * k, 1.2f, col, a);
}

constexpr float kPhoneRingPillW = 250.0f;
constexpr ULONGLONG kPhoneSentMs = 2500;  // A pressed button waits this long for the agent's answer to show.

class PhoneModule : public PageBase {
public:
    const wchar_t* Id() const override { return L"page-phone"; }
    int DashboardOrder() const override { return 15; }
    bool HasDashboard() const override { return live_ && g_settings.phonePage; }
    // A ringing call beats media (10) and shows in a pill; unread notifications only add a glyph beside the clock.
    int PillPriority() const override {
        if (!live_) return 0;
        if (snap_.call == PC_Ringing) return 70;
        return g_settings.phoneIndicator && snap_.unread > 0 ? 8 : 0;
    }
    Size2 Measure(View v) override {
        if (v != View::Pill) return {kPageW, kPageH};
        if (snap_.call == PC_Ringing) return {kPhoneRingPillW, kNotchH};
        const float size = g_settings.dateAbove ? g_text.DefaultSize() * 0.85f : 0.0f;
        const float clockW = ToDip(StableWidth(ClockText(), size)) + 2 * kPillPadX + AlertsDotsReserve();
        return {clockW + IndicatorW(), kNotchH};
    }

    void Start(Services& s) override {
        sv_ = &s;
        g_phStop = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        thread_ = CreateThread(nullptr, 0, PhoneThread, nullptr, 0, nullptr);
    }
    void Stop() override {
        if (sv_) sv_->KillTimer(this);
        if (g_phStop) SetEvent(g_phStop);
        if (thread_) {
            WaitForSingleObject(thread_, 3000);
            CloseHandle(thread_);
            thread_ = nullptr;
        }
        if (g_phStop) CloseHandle(g_phStop);
        g_phStop = nullptr;
    }
    void OnSettings(const Settings&) override { Update(); }

    // UI thread: a changed island.json from the worker.
    void Apply(PhoneSnap snap) {
        const bool wasRinging = live_ && snap_.call == PC_Ringing;
        snap_ = std::move(snap);
        if (pendingDnd_ && snap_.dnd == dndWant_) pendingDnd_ = false;
        Update();
        if (live_ && snap_.call == PC_Ringing && !wasRinging) RingOpen();
    }

    bool OnPointer(const PointerEvent& e, View v) override {
        if (v == View::Dashboard) return PageBase::OnPointer(e, v);
        if (!e.left) return false;
        if (e.kind == PointerEvent::Leave) { down_ = 0; return false; }
        const float x = e.pt.x / Scale();
        const float w = Measure(View::Pill).w;
        const bool onPhone = snap_.call == PC_Ringing || (IndicatorW() > 0 && x >= w - IndicatorW());
        if (e.kind == PointerEvent::Down) { down_ = onPhone ? 2 : 1; return true; }
        if (e.kind == PointerEvent::Up && down_) {
            const int was = down_;
            down_ = 0;
            if (was == 2 && onPhone && sv_) sv_->Expand(this, 6000);
            else if (was == 1 && !onPhone) IslandOpenCalendar();
        }
        return true;
    }

    void Draw(const DrawCtx& c) override {
        if (!live_) return;
        if (c.view == View::Pill) DrawPill(c);
        else DrawPage(c);
    }

protected:
    void Click(int id) override {
        const ULONGLONG now = GetTickCount64();
        if (now < lastAct_ + 400) return;  // Not a double press.
        lastAct_ = now;
        switch (id) {
            case 1:  // Do not disturb
                if (!snap_.connected) return;
                dndWant_ = !snap_.dnd;
                if (PhoneAction("dnd", std::string("\"on\": ") + (dndWant_ ? "true" : "false"))) {
                    pendingDnd_ = true;
                    dndAt_ = now;
                }
                break;
            case 2: OpenPhonePanel(L"hub", nullptr); break;
            case 3: if (PhoneAction("call_answer")) callSent_ = now; break;
            case 4: if (PhoneAction("call_reject")) callSent_ = now; break;
            case 5: if (PhoneAction("call_end")) callSent_ = now; break;
        }
        if (sv_) sv_->Invalidate();
        if (sv_) sv_->SetTimer(this, 1000, [this] { Update(); });  // Lets the pending states lapse.
    }

private:
    bool DndShown() const { return pendingDnd_ && GetTickCount64() < dndAt_ + 4000 ? dndWant_ : snap_.dnd; }
    bool CallPending() const { return GetTickCount64() < callSent_ + kPhoneSentMs; }

    // Width of the indicator beside the clock (DIP, 0 when it does not show).
    float IndicatorW() const {
        if (!live_ || snap_.call == PC_Ringing || !g_settings.phoneIndicator || snap_.unread <= 0) return 0;
        return 12.0f + 8.0f + 4.0f + TextWidth(std::to_wstring(snap_.unread), 12, 600) + 2.0f;
    }

    void DrawPill(const DrawCtx& c) {
        Pg p(c);
        const float h = (c.rect.bottom - c.rect.top) / c.scale;
        if (snap_.call == PC_Ringing) {
            const float w = (c.rect.right - c.rect.left) / c.scale;
            DrawPhoneGlyph(p, 20.0f, h / 2, kXferGreen, 1.0f);
            const std::wstring right = Loc(L"phone.ringing");
            const float rw = TextWidth(right, 12, 600) + 2.0f;
            const std::wstring who = snap_.callName.empty() ? std::wstring(Loc(L"phone.title")) : snap_.callName;
            p.Text(who, 36, 0, w - 14 - rw - 8, h, 13, kFg, TF_Ellipsis, 600);
            p.Text(right, w - 14 - rw, 0, w - 12, h, 12, kXferGreen, TF_Right, 600);
            return;
        }
        const float iw = IndicatorW();
        DrawCtx left = c;
        left.rect.right -= iw * c.scale;
        const float size = g_settings.dateAbove ? g_text.DefaultSize() * 0.85f : 0.0f;
        DrawCentredText(left, ClockText(), left.rect, size);
        if (iw > 0) {
            const float w = (c.rect.right - c.rect.left) / c.scale;
            const float x0 = w - iw;
            DrawPhoneGlyph(p, x0 + 6.0f, h / 2, kFg, 0.85f, 0.9f);
            p.Text(std::to_wstring(snap_.unread), x0 + 20.0f, 0, w - 4, h, 12, kFg, 0, 600);
        }
    }

    // A pill-shaped button; returns nothing, registers its hit rect unless disabled.
    void Button(const Pg& p, float l, float t, float r, float b, int id, const std::wstring& label, D2D1_COLOR_F base, bool enabled, D2D1_COLOR_F ink) {
        const bool hot = enabled && hover_ == id;
        const float a = enabled ? 1.0f : 0.4f;
        p.Fill(l, t, r, b, (b - t) / 2, hot ? kTileRaised : base, a);
        p.Text(label, l + 8, t, r - 8, b, 12.5f, ink, TF_Center | TF_Ellipsis, 600);
        if (enabled) Hit(l, t, r, b, id);
    }

    void DrawPage(const DrawCtx& c) {
        Pg p(c);
        hits_.clear();
        const float left = 20.0f, right = kPageW - 24.0f;
        const bool conn = snap_.connected;
        p.Text(Loc(L"phone.title"), left, 12, 140, 32, 13.5f, kFg, TF_Ellipsis, 600);
        // Header, right: battery (with a bolt while charging), or that the phone is not connected.
        if (conn && snap_.battery >= 0) {
            wchar_t line[16];
            swprintf_s(line, L"%d%%", snap_.battery);
            const float tw = TextWidth(line, 12, 600) + 2.0f;
            const bool low = !snap_.charging && snap_.battery <= 20;
            const IconId icon = snap_.charging ? I_bolt : snap_.battery >= 90 ? I_batfull : snap_.battery >= 60 ? I_bathigh : snap_.battery >= 35 ? I_batmed : snap_.battery >= 15 ? I_batlow : I_batwarn;
            p.Col(low ? kRed : kFg);
            g_icons.Draw(c.rt, c.brush, icon, p.X(right - tw - 10), p.Y(22), 14.0f * c.scale);
            p.Text(line, right - tw, 12, right, 32, 12, low ? kRed : kMuted, TF_Right, 600);
        } else {
            p.Text(conn ? Loc(L"phone.connected") : Loc(L"phone.notconnected"), 150, 12, right, 32, 12, kMuted, TF_Right | TF_Ellipsis, 600);
        }

        // Card: the call while there is one, else the latest notification.
        const float ct = 42.0f, cb = 106.0f;
        p.Fill(left - 8, ct, right, cb, 10, kTile);
        const float tx = left + 4;
        const bool ringing = snap_.call == PC_Ringing, onCall = snap_.call == PC_Active || snap_.call == PC_Dialing;
        if (ringing || onCall) {
            const bool en = !CallPending();
            const std::wstring who = snap_.callName.empty() ? std::wstring(Loc(L"phone.title")) : snap_.callName;
            DrawPhoneGlyph(p, tx + 6, ct + 21, ringing ? kXferGreen : kFg, 0.9f);
            p.Text(ringing ? Loc(L"phone.ringing") : snap_.call == PC_Dialing ? Loc(L"phone.dialing") : Loc(L"phone.active"),
                   tx + 22, ct + 8, right - 12, ct + 26, 11, ringing ? kXferGreen : kMuted, TF_Ellipsis, 600);
            if (ringing) {
                const float by = ct + 20, bb = cb - 12;
                const float aw = 76, gap = 6;
                Button(p, right - 10 - aw, by, right - 10, bb, 3, Loc(L"phone.answer"), kXferGreen, en, kInk);
                Button(p, right - 10 - 2 * aw - gap, by, right - 10 - aw - gap, bb, 4, Loc(L"phone.reject"), kRed, en, kInk);
                p.Text(who, tx, ct + 28, right - 10 - 2 * aw - gap - 8, cb - 8, 15, kFg, TF_Ellipsis, 600);
            } else {
                const float aw = 84;
                Button(p, right - 10 - aw, ct + 20, right - 10, cb - 12, 5, Loc(L"phone.end"), kRed, en, kInk);
                p.Text(who, tx, ct + 28, right - 10 - aw - 8, cb - 8, 15, kFg, TF_Ellipsis, 600);
            }
        } else if (snap_.unread > 0 || !snap_.latestTitle.empty()) {
            p.Text(snap_.latestApp, tx, ct + 8, right - 100, ct + 26, 11, kMuted, TF_Ellipsis, 600);
            if (snap_.unread > 0) {
                p.Text(std::to_wstring(snap_.unread) + L" " + Loc(L"phone.unread"), right - 100, ct + 8, right - 10, ct + 26, 11, kMuted, TF_Right, 600);
            }
            p.Text(snap_.latestTitle, tx, ct + 28, right - 10, cb - 8, 15, kFg, TF_Ellipsis | TF_Wrap, 600);
        } else {
            p.Text(Loc(L"phone.nonew"), tx, ct, right - 10, cb, 13, kMuted, TF_Ellipsis);
        }

        // Bottom row: Do not disturb (a switch) and Open phone.
        const float rt = 118.0f, rb = 150.0f, dndR = 196.0f;
        const bool dnd = DndShown();
        const bool dndEn = conn;
        const bool dhot = dndEn && hover_ == 1;
        p.Fill(left - 8, rt, dndR, rb, 16, dhot ? kTileRaised : kTileHover, dndEn ? 1.0f : 0.4f);
        p.Text(Loc(L"phone.dnd"), left + 6, rt, dndR - 48, rb, 12.5f, kFg, TF_Ellipsis, 600);
        const float sx = dndR - 12 - 30, sy = (rt + rb) / 2;
        p.Fill(sx, sy - 8, sx + 30, sy + 8, 8, dnd ? kAccent : kTileRaised, dndEn ? 1.0f : 0.4f);
        p.Dot(dnd ? sx + 22 : sx + 8, sy, 6, dnd ? kInk : kMuted, dndEn ? 1.0f : 0.4f);
        if (dndEn) Hit(left - 8, rt, dndR, rb, 1);
        const float oL = dndR + 12;
        const bool ohot = hover_ == 2;
        p.Fill(oL, rt, right, rb, 16, ohot ? kTileRaised : kTileHover);
        p.Text(Loc(L"phone.open"), oL + 8, rt, right - 8, rb, 12.5f, kFg, TF_Center | TF_Ellipsis, 600);
        Hit(oL, rt, right, rb, 2);
    }

    void RingOpen() {
        if (g_settings.phoneRingExpand && g_settings.phonePage && sv_) sv_->Expand(this, 12000);
    }

    // Recomputes what shows: fresh data, the page, the pill. Cheap: runs on a change and every 15 s while live.
    void Update() {
        const ULONGLONG now = WallMs();
        const ULONGLONG stale = (ULONGLONG)g_settings.phoneStaleSecs * 1000ULL;
        const bool fresh = snap_.have && snap_.ts && now < snap_.ts + stale && now + 600000ULL > snap_.ts;
        const bool wasLive = live_;
        const int wasPill = PillPriority(), wasUnread = shownUnread_, wasCall = shownCall_;
        const bool wasPage = HasDashboard();
        live_ = fresh;
        shownUnread_ = live_ ? snap_.unread : 0;
        shownCall_ = live_ ? snap_.call : PC_Idle;
        if (!sv_) return;
        const bool pending = (pendingDnd_ && GetTickCount64() < dndAt_ + 4000) || CallPending();
        if (live_) sv_->SetTimer(this, pending ? 1000 : 15000, [this] { Update(); });  // Staleness; pending states lapsing.
        else sv_->KillTimer(this);
        if (live_ != wasLive || PillPriority() != wasPill || HasDashboard() != wasPage || shownUnread_ != wasUnread || shownCall_ != wasCall) sv_->Refresh();
        else if (live_) sv_->Invalidate();
    }

    HANDLE thread_ = nullptr;
    PhoneSnap snap_;
    bool live_ = false;
    int shownUnread_ = 0, shownCall_ = PC_Idle;
    bool pendingDnd_ = false, dndWant_ = false;
    ULONGLONG dndAt_ = 0, callSent_ = 0, lastAct_ = 0;
    // down_ (PageBase): on the pill, 1 is a press on the clock part, 2 on the phone part.
};

PhoneModule g_phoneModule;
IModule* PhoneModuleInstance() { return &g_phoneModule; }

// Contract 6: status\phone_open.json {v, ts, view, pkg?} asks the bar to open its panel (hotkey, tray, Start's Mirror /
// app tiles / Reply). Read once and deleted; a request older than 30 s is dropped; then the panel runs its own nonce handshake.
void PhoneCheckOpenRequest() {
    if (FindWindowW(L"HoloStart.Main", nullptr)) return;  // Holo Start (4.17) consumes it (its floating phone)
    const std::wstring path = XferDir() + L"\\phone_open.json";
    std::string txt;
    if (!PpReadSmall(path, txt)) return;
    DeleteFileW(path.c_str());
    std::string ts, view, pkg;
    if (!PpJsonField(txt, "ts", ts)) return;
    ULONGLONG t = (ULONGLONG)_strtoui64(ts.c_str(), nullptr, 10);
    if (t && t < 100000000000ULL) t *= 1000;  // Seconds, not milliseconds.
    const ULONGLONG now = WallMs();
    if (!t || t + 30000 < now || t > now + 30000) return;
    PpJsonField(txt, "view", view);
    PpJsonField(txt, "pkg", pkg);
    const std::wstring v = view == "mirror" ? L"mirror" : L"hub", p = Wide(pkg);  // PpOpen validates the package name.
    g_services.Post([v, p] { OpenPhonePanel(v.c_str(), p.empty() ? nullptr : p.c_str()); });
}

// Worker: re-reads island.json whenever the status folder changes and hands changed contents to the UI thread.
// Until the folder exists (no PCTracker yet) it looks again every 30 s.
DWORD WINAPI PhoneThread(void*) {
    std::string last = "";  // Never equal to a real read, so the first one always posts.
    auto readAndPost = [&] {
        std::string data;
        PhoneCheckOpenRequest();
        ReadIslandFile(data);  // A missing file reads as empty: no phone data.
        if (data == last) return;
        last = data;
        PhoneSnap snap = ParseIsland(data);
        g_services.Post([snap = std::move(snap)]() mutable { g_phoneModule.Apply(std::move(snap)); });
    };
    for (;;) {
        HANDLE watch = FindFirstChangeNotificationW(XferDir().c_str(), FALSE,
                                                    FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME);
        if (watch == INVALID_HANDLE_VALUE) {
            if (WaitForSingleObject(g_phStop, 30000) == WAIT_OBJECT_0) return 0;
            continue;
        }
        readAndPost();
        HANDLE h[2] = {g_phStop, watch};
        bool stop = false, lost = false;
        while (!stop && !lost) {
            const DWORD w = WaitForMultipleObjects(2, h, FALSE, INFINITE);
            if (w == WAIT_OBJECT_0 || w == WAIT_FAILED) stop = true;
            else {
                // os.replace is a delete plus a rename: let it land before reading.
                if (WaitForSingleObject(g_phStop, 30) == WAIT_OBJECT_0) stop = true;
                else {
                    readAndPost();
                    lost = !FindNextChangeNotification(watch);  // The folder was deleted: watch it again.
                }
            }
        }
        FindCloseChangeNotification(watch);
        if (stop) return 0;
    }
}
