// ============================================================================
// Lookup (tool process): three-finger tap -> macOS-style word popover
// ============================================================================
//
// A three-finger tap looks up the text under the pointer: the selection if
// the pointer is on it, otherwise the word. The word comes from UI Automation
// (the app's own text), or from OCR of the screen around the pointer when the
// app doesn't expose its text. The popover shows WordNet (offline), a
// Wikipedia summary, and what the word means in its sentence from the local
// model (ollama, started on demand, model unloaded after every answer).
//
// Work runs on worker threads that hold a reference to this DLL, so an unload
// in the middle of a lookup can't pull the code out from under them. Results
// come back to the UI thread as WM_RS_LOOKUP_RESULT; stale ones (an older
// generation) are dropped.

constexpr wchar_t kLookupWordNet[] = L"D:\\lookup\\wordnet.tsv";
constexpr wchar_t kLookupOllamaExe[] = L"D:\\ai\\bin\\ollama\\ollama.exe";
constexpr char kLookupModel[] = "qwen3:1.7b";
// Pictures: a small vision model, same on-demand load and unload as the text model.
constexpr char kLookupVisionModel[] = "qwen3.5:4b";
// Seconds a model stays loaded after a lookup: the next one within that time skips the load.
constexpr char kLookupKeepAlive[] = "\"45s\"";
constexpr int kLookupImageSide = 384;  // longest side sent to the vision model, px
constexpr wchar_t kLookupClassName[] = L"RadialLookupPopover";

constexpr ULONGLONG kTapMaxMs = 280;   // all three fingers down and up within
constexpr double kTapMaxMove = 0.03;   // of the pad width, while three touch

static std::atomic<bool> g_lookupQuit{false};

// A short log at D:\lookup\lookup.log: one start and one result line per lookup, and errors.
static void LkLog(const wchar_t* fmt, ...) {
    wchar_t buf[1024];
    va_list ap;
    va_start(ap, fmt);
    _vsnwprintf(buf, ARRAYSIZE(buf) - 1, fmt, ap);
    va_end(ap);
    buf[ARRAYSIZE(buf) - 1] = 0;
    SYSTEMTIME t;
    GetLocalTime(&t);
    wchar_t line[1100];
    int n = _snwprintf(line, ARRAYSIZE(line) - 1, L"%02d:%02d:%02d.%03d %s\r\n", t.wHour,
                       t.wMinute, t.wSecond, t.wMilliseconds, buf);
    if (n < 0) return;
    std::string u;
    int m = WideCharToMultiByte(CP_UTF8, 0, line, n, nullptr, 0, nullptr, nullptr);
    u.resize(m);
    WideCharToMultiByte(CP_UTF8, 0, line, n, u.data(), m, nullptr, nullptr);
    static std::mutex lock;
    std::lock_guard<std::mutex> g(lock);
    HANDLE f = CreateFileW(L"D:\\lookup\\lookup.log", FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE,
                           nullptr, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return;
    LARGE_INTEGER sz{};
    if (GetFileSizeEx(f, &sz) && sz.QuadPart > 512 * 1024) {
        CloseHandle(f);  // keep it small: start over
        f = CreateFileW(L"D:\\lookup\\lookup.log", GENERIC_WRITE, FILE_SHARE_READ, nullptr,
                        CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
        if (f == INVALID_HANDLE_VALUE) return;
    }
    DWORD w = 0;
    WriteFile(f, u.data(), (DWORD)u.size(), &w, nullptr);
    CloseHandle(f);
}

static std::wstring LkUtf8ToWide(std::string_view s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

static std::string LkWideToUtf8(std::wstring_view w) {
    if (w.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0,
                                nullptr, nullptr);
    std::string s(n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), s.data(), n,
                        nullptr, nullptr);
    return s;
}

static bool LkIsDevanagari(wchar_t c) { return c >= 0x0900 && c <= 0x097F; }

static bool LkHasDevanagari(const std::wstring& s) {
    for (wchar_t c : s) {
        if (LkIsDevanagari(c)) return true;
    }
    return false;
}

// A letter outside the Latin script (punctuation, symbols and emoji don't count).
static bool LkIsNonLatinLetter(wchar_t c) {
    if (c < 0x0370) return false;
    if (c >= 0x2000 && c <= 0x2BFF) return false;  // punctuation, symbols, arrows
    if (c >= 0x3000 && c <= 0x303F) return false;  // CJK punctuation
    if (c >= 0xD800 && c <= 0xDFFF) return false;  // surrogates (emoji)
    if (c >= 0xFE00 && c <= 0xFE6F) return false;  // variation selectors, small forms
    if (c >= 0xE000 && c <= 0xF8FF) return false;  // private use: icon fonts
    if (c >= 0xFFF0) return false;                 // specials: U+FFFC object, U+FFFD
    if (c >= 0xFF00 && c <= 0xFF0F) return false;
    if (c == 0x0964 || c == 0x0965) return false;  // Devanagari danda
    return true;
}

static bool LkHasNonLatin(const std::wstring& s) {
    for (wchar_t c : s) {
        if (LkIsNonLatinLetter(c)) return true;
    }
    return false;
}

static int LkWordCount(const std::wstring& s) {
    int n = 0;
    bool in = false;
    for (wchar_t c : s) {
        bool sp = iswspace(c) || c == 0xA0;
        if (!sp && !in) n++;
        in = !sp;
    }
    return n;
}

// What the local model is asked, chosen from the text that was found:
// Word: an English (Latin-script) word or short phrase, "in this sentence".
// Native: a Hindi (Devanagari) word or short phrase, its English meaning plus
//         "in this sentence".
// Phrase: more than 4 words, or another script: an English translation (when
//         it isn't English) and an explanation. No dictionary or Wikipedia.
// Image: a picture under the pointer, described by the vision model.
enum class LkMode { Word, Native, Phrase, Image };

static LkMode LkModeFor(const std::wstring& t) {
    if (LkWordCount(t) > 4) return LkMode::Phrase;
    if (!LkHasNonLatin(t)) return LkMode::Word;
    bool other = false;
    for (wchar_t c : t) {
        if (LkIsNonLatinLetter(c) && !LkIsDevanagari(c)) other = true;
    }
    return other ? LkMode::Phrase : LkMode::Native;
}

static bool LkWordChar(wchar_t c) {
    return iswalnum(c) || LkIsDevanagari(c) || c == L'\'' || c == L'-' ||
           c == 0x2019 || (c >= 0x00C0 && c <= 0x024F);
}

static std::wstring LkCollapseSpace(const std::wstring& s) {
    std::wstring o;
    bool sp = false;
    for (wchar_t c : s) {
        if (iswspace(c) || c == 0xA0) {
            sp = true;
            continue;
        }
        if (sp && !o.empty()) o += L' ';
        sp = false;
        o += c;
    }
    return o;
}

// Trims punctuation and quotes around a word or phrase, and a possessive 's.
static std::wstring LkCleanWord(std::wstring w) {
    w = LkCollapseSpace(w);
    size_t a = 0, b = w.size();
    auto keep = [](wchar_t c) {
        return iswalnum(c) || LkIsNonLatinLetter(c) || (c >= 0x00C0 && c <= 0x024F);
    };
    while (a < b && !keep(w[a])) a++;
    while (b > a && !keep(w[b - 1])) b--;
    w = w.substr(a, b - a);
    if (w.size() > 2) {
        size_t n = w.size();
        if ((w[n - 2] == L'\'' || w[n - 2] == 0x2019) &&
            (w[n - 1] == L's' || w[n - 1] == L'S')) {
            w.resize(n - 2);
        }
    }
    return w;
}

// The sentence around [off, off+len) in a paragraph.
static std::wstring LkSentenceAround(const std::wstring& p, size_t off,
                                     size_t len) {
    if (off > p.size()) off = p.size();
    auto isEnd = [](wchar_t c) {
        return c == L'.' || c == L'!' || c == L'?' || c == 0x0964 ||
               c == L'\n' || c == L'\r';
    };
    size_t a = off;
    while (a > 0 && !isEnd(p[a - 1]) && off - a < 300) a--;
    size_t b = std::min(p.size(), off + len);
    while (b < p.size() && !isEnd(p[b]) && b - off < 300) b++;
    if (b < p.size()) b++;
    return LkCollapseSpace(p.substr(a, b - a));
}

// ---------------------------------------------------------------------------
// Finding the word: UI Automation
// ---------------------------------------------------------------------------

// Why the last lookup on this thread found no word: goes on its result line.
static thread_local wchar_t g_lkWhy[200];

static void LkWhy(const wchar_t* fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    _vsnwprintf(g_lkWhy, ARRAYSIZE(g_lkWhy) - 1, fmt, ap);
    va_end(ap);
    g_lkWhy[ARRAYSIZE(g_lkWhy) - 1] = 0;
}

struct LkHit {
    std::wstring word, context;
    RECT rect{};
    bool fromSelection = false;
    bool isImage = false;  // rect = the picture
    bool isObject = false;  // isImage: an icon, image or control (or the spot) rather than a picture
};

// `r` grown about its centre to at least minW x minH, inside the monitor.
static RECT LkAtLeast(RECT r, int minW, int minH) {
    int cx = (r.left + r.right) / 2, cy = (r.top + r.bottom) / 2;
    int w = std::max<int>(r.right - r.left, minW), h = std::max<int>(r.bottom - r.top, minH);
    RECT o{cx - w / 2, cy - h / 2, cx - w / 2 + w, cy - h / 2 + h};
    MONITORINFO mi{sizeof(mi)};
    POINT c{cx, cy};
    if (GetMonitorInfoW(MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST), &mi)) {
        const RECT& m = mi.rcMonitor;
        if (o.left < m.left) OffsetRect(&o, m.left - o.left, 0);
        if (o.right > m.right) OffsetRect(&o, m.right - o.right, 0);
        if (o.top < m.top) OffsetRect(&o, 0, m.top - o.top);
        if (o.bottom > m.bottom) OffsetRect(&o, 0, m.bottom - o.bottom);
        IntersectRect(&o, &o, &m);
    }
    return o;
}

static const CLSID kLkClsidCUIAutomation = {
    0xff48dba4, 0x60ef, 0x4201, {0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e}};
static const IID kLkIidIUIAutomation = {
    0x30cbe57d, 0xd9d0, 0x452a, {0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee}};
static const IID kLkIidIUIAutomation2 = {
    0x34723aff, 0x0c9d, 0x49d0, {0x98, 0x96, 0x7a, 0xb5, 0x2d, 0xf8, 0xcd, 0x8a}};
static const IID kLkIidTextPattern = {
    0x32eba289, 0x3583, 0x42c9, {0x9c, 0x59, 0x3b, 0x6d, 0x9a, 0x1e, 0x9b, 0x6a}};
constexpr PATTERNID kLkTextPatternId = 10014;

static std::wstring LkBstr(BSTR b) {
    std::wstring s = b ? std::wstring(b, SysStringLen(b)) : std::wstring();
    if (b) SysFreeString(b);
    return s;
}

// True if a rectangle in the array (x, y, w, h groups) contains the point;
// `out` receives the union of all of them.
static bool LkRectsContain(SAFEARRAY* sa, POINT pt, int tol, RECT* out) {
    if (!sa) return false;
    LONG lb = 0, ub = -1;
    SafeArrayGetLBound(sa, 1, &lb);
    SafeArrayGetUBound(sa, 1, &ub);
    LONG n = ub - lb + 1;
    double* d = nullptr;
    bool hit = false;
    if (n >= 4 && SUCCEEDED(SafeArrayAccessData(sa, (void**)&d))) {
        RECT u{};
        bool any = false;
        for (LONG i = 0; i + 3 < n; i += 4) {
            RECT r{(LONG)d[i], (LONG)d[i + 1], (LONG)(d[i] + d[i + 2]),
                   (LONG)(d[i + 1] + d[i + 3])};
            if (r.right <= r.left || r.bottom <= r.top) continue;
            if (!any) {
                u = r;
                any = true;
            } else {
                UnionRect(&u, &u, &r);
            }
            if (pt.x >= r.left - tol && pt.x <= r.right + tol &&
                pt.y >= r.top - tol && pt.y <= r.bottom + tol) {
                hit = true;
            }
        }
        SafeArrayUnaccessData(sa);
        if (hit && out) *out = u;
    }
    SafeArrayDestroy(sa);
    return hit;
}

static std::wstring LkParagraphContext(IUIAutomationTextRange* r) {
    winrt::com_ptr<IUIAutomationTextRange> para, pre;
    if (FAILED(r->Clone(para.put())) || !para) return {};
    para->ExpandToEnclosingUnit(TextUnit_Paragraph);
    BSTR b = nullptr;
    para->GetText(4000, &b);
    std::wstring ptext = LkBstr(b);
    if (ptext.empty()) return {};
    size_t off = 0;
    if (SUCCEEDED(para->Clone(pre.put())) && pre &&
        SUCCEEDED(pre->MoveEndpointByRange(TextPatternRangeEndpoint_End, r,
                                           TextPatternRangeEndpoint_Start))) {
        BSTR pb = nullptr;
        pre->GetText(4000, &pb);
        off = LkBstr(pb).size();
    }
    BSTR wb = nullptr;
    r->GetText(400, &wb);
    size_t len = LkBstr(wb).size();
    return LkSentenceAround(ptext, off, len);
}

// True for a window of a Chromium browser or app (Edge, Chrome, Electron).
static bool LkIsChromium(POINT pt) {
    HWND w = WindowFromPoint(pt);
    if (!w) return false;
    wchar_t cls[64]{};
    GetClassNameW(w, cls, ARRAYSIZE(cls));
    if (wcsncmp(cls, L"Chrome_", 7) == 0) return true;
    HWND root = GetAncestor(w, GA_ROOT);
    cls[0] = 0;
    if (root) GetClassNameW(root, cls, ARRAYSIZE(cls));
    return wcsncmp(cls, L"Chrome_", 7) == 0;
}

// A picture at least 48 px on each side among the element and its first
// ancestors (a link or a thumbnail frame often wraps the image).
static bool LkUiaImageAt(IUIAutomationTreeWalker* walker, IUIAutomationElement* start, POINT pt,
                         RECT& out) {
    winrt::com_ptr<IUIAutomationElement> el;
    el.copy_from(start);
    for (int i = 0; i < 4 && el; i++) {
        CONTROLTYPEID ct = 0;
        RECT r{};
        if (SUCCEEDED(el->get_CurrentControlType(&ct)) && ct == UIA_ImageControlTypeId &&
            SUCCEEDED(el->get_CurrentBoundingRectangle(&r)) && r.right - r.left >= 48 &&
            r.bottom - r.top >= 48 && PtInRect(&r, pt)) {
            out = r;
            return true;
        }
        if (!walker) break;
        winrt::com_ptr<IUIAutomationElement> parent;
        if (FAILED(walker->GetParentElement(el.get(), parent.put()))) break;
        el = parent;
    }
    return false;
}

// The UI element under the pointer, when it is picture-sized: where a picture
// most likely is when the app doesn't call it an image.
static thread_local RECT g_lkElemRect;

// The embedded object (U+FFFC) in `r` under the pointer, as a picture to read.
static bool LkUiaObjectAt(IUIAutomationTextRange* r, POINT pt, LkHit& hit) {
    RECT best{};
    std::wstring name;
    winrt::com_ptr<IUIAutomationElementArray> kids;
    if (SUCCEEDED(r->GetChildren(kids.put())) && kids) {
        int n = 0;
        kids->get_Length(&n);
        for (int i = 0; i < n && i < 8; i++) {
            winrt::com_ptr<IUIAutomationElement> e;
            if (FAILED(kids->GetElement(i, e.put())) || !e) continue;
            RECT er{};
            if (FAILED(e->get_CurrentBoundingRectangle(&er)) || er.right - er.left < 8 ||
                er.bottom - er.top < 8) {
                continue;
            }
            RECT pad = er;
            InflateRect(&pad, 6, 6);
            if (!PtInRect(&pad, pt)) continue;
            best = er;
            BSTR nb = nullptr;
            if (SUCCEEDED(e->get_CurrentName(&nb))) name = LkCollapseSpace(LkBstr(nb));
            break;
        }
    }
    if (IsRectEmpty(&best)) {
        SAFEARRAY* sa = nullptr;
        RECT rc{};
        if (SUCCEEDED(r->GetBoundingRectangles(&sa)) && LkRectsContain(sa, pt, 6, &rc)) best = rc;
    }
    if (IsRectEmpty(&best)) return false;
    hit = {};
    hit.isImage = true;
    hit.isObject = true;
    hit.rect = LkAtLeast(best, 200, 140);
    hit.context = name.substr(0, 200);
    return true;
}

static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    g_lkElemRect = {};
    winrt::com_ptr<IUIAutomation> uia;
    if (FAILED(CoCreateInstance(kLkClsidCUIAutomation, nullptr,
                                CLSCTX_INPROC_SERVER, kLkIidIUIAutomation,
                                uia.put_void())) ||
        !uia) {
        return false;
    }
    winrt::com_ptr<IUIAutomation2> uia2;
    if (SUCCEEDED(uia->QueryInterface(kLkIidIUIAutomation2, uia2.put_void())) &&
        uia2) {
        uia2->put_ConnectionTimeout(1500);
        uia2->put_TransactionTimeout(2000);
    }
    winrt::com_ptr<IUIAutomationElement> el;
    if (FAILED(uia->ElementFromPoint(pt, el.put())) || !el) return false;
    int pid = 0;
    el->get_CurrentProcessId(&pid);
    if ((DWORD)pid == GetCurrentProcessId()) return false;

    winrt::com_ptr<IUIAutomationTreeWalker> walker;
    uia->get_ControlViewWalker(walker.put());
    RECT imageRect{};
    const bool onImage = LkUiaImageAt(walker.get(), el.get(), pt, imageRect);
    {
        RECT er{};
        if (SUCCEEDED(el->get_CurrentBoundingRectangle(&er)) && PtInRect(&er, pt)) {
            int w = er.right - er.left, h = er.bottom - er.top;
            HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            MONITORINFO mi{sizeof(mi)};
            GetMonitorInfoW(mon, &mi);
            double screen = double(mi.rcMonitor.right - mi.rcMonitor.left) *
                            (mi.rcMonitor.bottom - mi.rcMonitor.top);
            if (w >= 64 && h >= 64 && double(w) * h <= 0.45 * screen) g_lkElemRect = er;
        }
    }
    // Web pages nest text deeply: climb far enough to reach the document.
    auto findText = [&](winrt::com_ptr<IUIAutomationElement> e) {
        winrt::com_ptr<IUIAutomationTextPattern> found;
        for (int i = 0; i < 40 && e; i++) {
            if (SUCCEEDED(e->GetCurrentPatternAs(kLkTextPatternId, kLkIidTextPattern,
                                                 found.put_void())) &&
                found) {
                break;
            }
            found = nullptr;
            if (!walker) break;
            winrt::com_ptr<IUIAutomationElement> parent;
            if (FAILED(walker->GetParentElement(e.get(), parent.put()))) break;
            e = parent;
        }
        el = e;
        return found;
    };
    winrt::com_ptr<IUIAutomationElement> start = el;
    winrt::com_ptr<IUIAutomationTextPattern> tp = findText(start);
    if (!tp && !onImage && LkIsChromium(pt)) {
        // Chromium builds its accessibility tree on the first UIA request: ask again.
        Sleep(250);
        winrt::com_ptr<IUIAutomationElement> again;
        if (SUCCEEDED(uia->ElementFromPoint(pt, again.put())) && again) {
            start = again;
            tp = findText(start);
        }
    }
    auto asImage = [&]() {
        hit = {};
        hit.isImage = true;
        hit.rect = imageRect;
        return true;
    };
    if (!tp && onImage) return asImage();
    if (!tp) {
        BSTR cb = nullptr;
        std::wstring cls;
        if (el && SUCCEEDED(el->get_CurrentClassName(&cb))) cls = LkBstr(cb);
        LkWhy(L"UIA: no text pattern (pid %d, class '%s')", pid, cls.c_str());
        return false;
    }

    // The selection, if the pointer is on it.
    winrt::com_ptr<IUIAutomationTextRangeArray> sel;
    if (SUCCEEDED(tp->GetSelection(sel.put())) && sel) {
        int n = 0;
        sel->get_Length(&n);
        for (int i = 0; i < n && i < 4; i++) {
            winrt::com_ptr<IUIAutomationTextRange> r;
            if (FAILED(sel->GetElement(i, r.put())) || !r) continue;
            BSTR b = nullptr;
            r->GetText(1200, &b);
            std::wstring t = LkCleanWord(LkBstr(b));
            if (t.empty() || t.size() > 1000) continue;  // phrases get a translation
            SAFEARRAY* sa = nullptr;
            RECT rc{};
            if (SUCCEEDED(r->GetBoundingRectangles(&sa)) &&
                LkRectsContain(sa, pt, 14, &rc)) {
                hit.word = t;
                hit.rect = rc;
                hit.fromSelection = true;
                hit.context = LkParagraphContext(r.get());
                return true;
            }
        }
    }

    if (onImage) return asImage();  // a picture: not the text near it

    winrt::com_ptr<IUIAutomationTextRange> r;
    if (FAILED(tp->RangeFromPoint(pt, r.put())) || !r) return false;
    if (FAILED(r->ExpandToEnclosingUnit(TextUnit_Word))) return false;
    BSTR b = nullptr;
    r->GetText(120, &b);
    std::wstring raw = LkBstr(b);
    std::wstring t = LkCleanWord(raw);
    if (t.empty()) {
        if (raw.find(L'\xFFFC') != std::wstring::npos && LkUiaObjectAt(r.get(), pt, hit)) {
            return true;
        }
        LkWhy(L"UIA: no word under the pointer, only an object or symbols");
        return false;
    }
    SAFEARRAY* sa = nullptr;
    RECT rc{};
    // RangeFromPoint returns the nearest text even far from the pointer.
    if (FAILED(r->GetBoundingRectangles(&sa)) ||
        !LkRectsContain(sa, pt, 3, &rc)) {
        LkWhy(L"UIA: nearest text '%s' is not under the pointer", t.substr(0, 40).c_str());
        return false;
    }
    hit.word = t;
    hit.rect = rc;
    hit.context = LkParagraphContext(r.get());
    return true;
}

// ---------------------------------------------------------------------------
// Finding the word: OCR of the screen around the pointer
// ---------------------------------------------------------------------------

namespace lkw {
using namespace winrt::Windows::Media::Ocr;
using namespace winrt::Windows::Graphics::Imaging;
using winrt::Windows::Globalization::Language;
using winrt::Windows::Storage::Streams::DataWriter;
}  // namespace lkw

static bool LkOcrPick(const lkw::OcrResult& res, float ix, float iy, float k,
                      LONG ox, LONG oy, LkHit& out, int* count = nullptr) {
    float best = 1e9f;
    bool found = false;
    for (const auto& line : res.Lines()) {
        for (const auto& w : line.Words()) {
            if (count) (*count)++;
            auto r = w.BoundingRect();
            float dx = std::max({r.X - ix, 0.f, ix - (r.X + r.Width)});
            float dy = std::max({r.Y - iy, 0.f, iy - (r.Y + r.Height)});
            float d = std::sqrt(dx * dx + dy * dy);
            if (d < best && d <= 6 * k) {
                best = d;
                found = true;
                out.word = std::wstring(w.Text());
                out.context = std::wstring(line.Text());
                out.rect = {ox + LONG(r.X / k), oy + LONG(r.Y / k),
                            ox + LONG((r.X + r.Width) / k),
                            oy + LONG((r.Y + r.Height) / k)};
            }
        }
    }
    return found;
}

static bool LkOcrWordAt(POINT pt, LkHit& hit, int* wordsRead = nullptr) {
    RECT vs{GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN),
            0, 0};
    vs.right = vs.left + GetSystemMetrics(SM_CXVIRTUALSCREEN);
    vs.bottom = vs.top + GetSystemMetrics(SM_CYVIRTUALSCREEN);
    RECT cap{pt.x - 360, pt.y - 70, pt.x + 360, pt.y + 70};
    IntersectRect(&cap, &cap, &vs);
    int w = cap.right - cap.left, h = cap.bottom - cap.top;
    if (w < 16 || h < 16) return false;
    // Small UI text reads much better enlarged.
    float scale = GetMonitorScale(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST));
    int k = scale < 1.5f ? 2 : 1;
    int W = w * k, H = h * k;

    BITMAPINFO bi{};
    bi.bmiHeader.biSize = sizeof(bi.bmiHeader);
    bi.bmiHeader.biWidth = W;
    bi.bmiHeader.biHeight = -H;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    void* bits = nullptr;
    HDC screen = GetDC(nullptr);
    HDC mem = CreateCompatibleDC(screen);
    HBITMAP dib = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (!dib) {
        DeleteDC(mem);
        ReleaseDC(nullptr, screen);
        return false;
    }
    HGDIOBJ old = SelectObject(mem, dib);
    SetStretchBltMode(mem, HALFTONE);
    StretchBlt(mem, 0, 0, W, H, screen, cap.left, cap.top, w, h,
               SRCCOPY | CAPTUREBLT);
    GdiFlush();
    auto* px = static_cast<uint8_t*>(bits);
    for (int i = 0; i < W * H; i++) px[i * 4 + 3] = 255;

    bool ok = false;
    try {
        lkw::SoftwareBitmap bmp(lkw::BitmapPixelFormat::Bgra8, W, H,
                                lkw::BitmapAlphaMode::Premultiplied);
        lkw::DataWriter dw;
        dw.WriteBytes(winrt::array_view<const uint8_t>(px, px + W * H * 4));
        bmp.CopyFromBuffer(dw.DetachBuffer());
        float ix = float(pt.x - cap.left) * k, iy = float(pt.y - cap.top) * k;

        LkHit en, hi;
        bool haveEn = false, haveHi = false;
        int nEn = -1;
        if (auto eng = lkw::OcrEngine::TryCreateFromLanguage(lkw::Language(L"en-US"))) {
            nEn = 0;
            haveEn = LkOcrPick(eng.RecognizeAsync(bmp).get(), ix, iy, (float)k,
                               cap.left, cap.top, en, &nEn);
        }
        if (auto eng = lkw::OcrEngine::TryCreateFromLanguage(lkw::Language(L"hi-IN"))) {
            haveHi = LkOcrPick(eng.RecognizeAsync(bmp).get(), ix, iy, (float)k,
                               cap.left, cap.top, hi) &&
                     LkHasDevanagari(hi.word);
        }
        if (wordsRead) *wordsRead = nEn;
        if (haveHi) {
            hit = hi;
            ok = true;
        } else if (haveEn) {
            hit = en;
            ok = true;
        } else {
            LkWhy(L"OCR: %d words read around the pointer, none under it%s", nEn,
                  nEn < 0 ? L" (no English OCR engine)" : L"");
        }
    } catch (...) {
        LkLog(L"OCR failed");
        ok = false;
    }
    SelectObject(mem, old);
    DeleteObject(dib);
    DeleteDC(mem);
    ReleaseDC(nullptr, screen);
    if (ok) hit.word = LkCleanWord(hit.word);
    return ok && !hit.word.empty();
}

// ---------------------------------------------------------------------------
// WordNet (D:\lookup\wordnet.tsv, sorted by key bytes; see build-wordnet.py)
// ---------------------------------------------------------------------------

struct LkSense {
    std::wstring lemma, pos, def, example, syns;
};

static std::mutex g_wnLock;
static HANDLE g_wnFile = INVALID_HANDLE_VALUE, g_wnMap = nullptr;
static const char* g_wnData = nullptr;
static size_t g_wnSize = 0;

static bool LkWnOpen() {
    if (g_wnData) return true;
    g_wnFile = CreateFileW(kLookupWordNet, GENERIC_READ, FILE_SHARE_READ, nullptr,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (g_wnFile == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER sz{};
    GetFileSizeEx(g_wnFile, &sz);
    g_wnMap = CreateFileMappingW(g_wnFile, nullptr, PAGE_READONLY, 0, 0, nullptr);
    if (g_wnMap) g_wnData = (const char*)MapViewOfFile(g_wnMap, FILE_MAP_READ, 0, 0, 0);
    if (!g_wnData) {
        if (g_wnMap) CloseHandle(g_wnMap);
        CloseHandle(g_wnFile);
        g_wnMap = nullptr;
        g_wnFile = INVALID_HANDLE_VALUE;
        return false;
    }
    g_wnSize = (size_t)sz.QuadPart;
    return true;
}

static void LkWnClose() {
    std::lock_guard<std::mutex> lock(g_wnLock);
    if (g_wnData) UnmapViewOfFile(g_wnData);
    if (g_wnMap) CloseHandle(g_wnMap);
    if (g_wnFile != INVALID_HANDLE_VALUE) CloseHandle(g_wnFile);
    g_wnData = nullptr;
    g_wnMap = nullptr;
    g_wnFile = INVALID_HANDLE_VALUE;
}

static size_t LkWnLineEnd(size_t s) {
    const void* e = memchr(g_wnData + s, '\n', g_wnSize - s);
    return e ? (size_t)((const char*)e - g_wnData) : g_wnSize;
}

static std::string_view LkWnKey(size_t s) {
    size_t e = LkWnLineEnd(s);
    const void* t = memchr(g_wnData + s, '\t', e - s);
    size_t k = t ? (size_t)((const char*)t - g_wnData) : e;
    return std::string_view(g_wnData + s, k - s);
}

// All lines whose key is exactly `key`.
static std::vector<std::string_view> LkWnLines(std::string_view key) {
    std::vector<std::string_view> out;
    size_t lo = 0, hi = g_wnSize;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        size_t s = mid;
        while (s > lo && g_wnData[s - 1] != '\n') s--;
        if (LkWnKey(s) < key) {
            lo = LkWnLineEnd(s) + 1;
        } else {
            hi = s;
        }
    }
    for (size_t s = lo; s < g_wnSize;) {
        if (LkWnKey(s) != key) break;
        size_t e = LkWnLineEnd(s);
        out.emplace_back(g_wnData + s, e - s);
        s = e + 1;
    }
    return out;
}

static std::vector<std::string_view> LkSplitTabs(std::string_view l) {
    std::vector<std::string_view> f;
    size_t a = 0;
    for (size_t i = 0; i <= l.size(); i++) {
        if (i == l.size() || l[i] == '\t') {
            f.push_back(l.substr(a, i - a));
            a = i + 1;
        }
    }
    return f;
}

static std::vector<LkSense> LkDictionary(const std::wstring& word) {
    std::vector<LkSense> out;
    std::wstring lw = word;
    for (auto& c : lw) c = towlower(c);
    std::lock_guard<std::mutex> lock(g_wnLock);
    if (!LkWnOpen()) return out;

    std::vector<std::string> cands{LkWideToUtf8(lw)};
    for (auto l : LkWnLines(cands[0])) {
        auto f = LkSplitTabs(l);
        if (f.size() >= 3 && f[1] == "=") cands.emplace_back(f[2]);
    }
    // WordNet's morphy rules, plus doubled consonants (running, stopped).
    static const char* rules[][2] = {
        {"s", ""},     {"ses", "s"}, {"xes", "x"}, {"zes", "z"}, {"ches", "ch"},
        {"shes", "sh"}, {"men", "man"}, {"ies", "y"}, {"es", "e"}, {"es", ""},
        {"ed", "e"},   {"ed", ""},   {"ing", "e"}, {"ing", ""},  {"er", ""},
        {"est", ""},   {"er", "e"},  {"est", "e"}, {"ly", ""},   {"ily", "y"}};
    std::string w8 = cands[0];
    for (auto& r : rules) {
        size_t n = strlen(r[0]);
        if (w8.size() > n + 1 && w8.compare(w8.size() - n, n, r[0]) == 0) {
            std::string base = w8.substr(0, w8.size() - n) + r[1];
            cands.push_back(base);
            size_t b = base.size();
            if (!*r[1] && b >= 3 && base[b - 1] == base[b - 2]) {
                cands.push_back(base.substr(0, b - 1));
            }
        }
    }

    std::vector<std::string> seen;
    std::vector<std::string> posTaken;
    for (const auto& c : cands) {
        if (std::find(seen.begin(), seen.end(), c) != seen.end()) continue;
        seen.push_back(c);
        for (auto l : LkWnLines(c)) {
            auto f = LkSplitTabs(l);
            if (f.size() < 5 || f[1] == "=") continue;
            std::string pos(f[1]);
            // A part of speech comes from the closest form only.
            bool taken = std::find(posTaken.begin(), posTaken.end(), pos + "|" + c) ==
                             posTaken.end() &&
                         std::any_of(posTaken.begin(), posTaken.end(),
                                     [&](const std::string& p) {
                                         return p.compare(0, pos.size() + 1, pos + "|") == 0;
                                     });
            if (taken) continue;
            posTaken.push_back(pos + "|" + c);
            LkSense s;
            s.lemma = LkUtf8ToWide(f[0]);
            s.pos = pos == "n" ? L"noun" : pos == "v" ? L"verb" : pos == "a" ? L"adjective" : L"adverb";
            s.def = LkUtf8ToWide(f[2]);
            s.example = LkUtf8ToWide(f[3]);
            s.syns = LkUtf8ToWide(f[4]);
            out.push_back(std::move(s));
        }
    }
    return out;
}

// ---------------------------------------------------------------------------
// HTTP (WinHTTP) and a minimal JSON string reader
// ---------------------------------------------------------------------------

static bool LkHttp(const std::wstring& host, INTERNET_PORT port, bool https,
                   const wchar_t* verb, const std::wstring& path,
                   const std::string& body, DWORD timeoutMs, std::string& out,
                   DWORD& status) {
    out.clear();
    status = 0;
    HINTERNET ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                                WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    if (!ses) {
        ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                          WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    }
    if (!ses) return false;
    WinHttpSetTimeouts(ses, timeoutMs, timeoutMs, timeoutMs, timeoutMs);
    bool ok = false;
    HINTERNET con = WinHttpConnect(ses, host.c_str(), port, 0);
    HINTERNET req = con ? WinHttpOpenRequest(con, verb, path.c_str(), nullptr,
                                             WINHTTP_NO_REFERER,
                                             WINHTTP_DEFAULT_ACCEPT_TYPES,
                                             https ? WINHTTP_FLAG_SECURE : 0)
                        : nullptr;
    if (req) {
        const wchar_t* hdr = body.empty() ? WINHTTP_NO_ADDITIONAL_HEADERS
                                          : L"Content-Type: application/json\r\n";
        if (WinHttpSendRequest(req, hdr, body.empty() ? 0 : (DWORD)-1L,
                               (LPVOID)(body.empty() ? nullptr : body.data()),
                               (DWORD)body.size(), (DWORD)body.size(), 0) &&
            WinHttpReceiveResponse(req, nullptr)) {
            DWORD sz = sizeof(status);
            WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                                WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz,
                                WINHTTP_NO_HEADER_INDEX);
            ok = true;
            for (;;) {
                DWORD avail = 0;
                if (!WinHttpQueryDataAvailable(req, &avail) || !avail) break;
                size_t at = out.size();
                out.resize(at + avail);
                DWORD got = 0;
                if (!WinHttpReadData(req, out.data() + at, avail, &got)) {
                    ok = false;
                    break;
                }
                out.resize(at + got);
                if (out.size() > 8 * 1024 * 1024) break;
            }
        }
        WinHttpCloseHandle(req);
    }
    if (con) WinHttpCloseHandle(con);
    WinHttpCloseHandle(ses);
    return ok;
}

static bool LkHttpUrl(const std::wstring& url, DWORD timeoutMs, std::string& out) {
    URL_COMPONENTS uc{sizeof(uc)};
    wchar_t host[256], path[2048];
    uc.lpszHostName = host;
    uc.dwHostNameLength = ARRAYSIZE(host);
    uc.lpszUrlPath = path;
    uc.dwUrlPathLength = ARRAYSIZE(path);
    if (!WinHttpCrackUrl(url.c_str(), 0, 0, &uc)) return false;
    DWORD st = 0;
    return LkHttp(host, uc.nPort, uc.nScheme == INTERNET_SCHEME_HTTPS, L"GET", path,
                  "", timeoutMs, out, st) &&
           st == 200;
}

static void LkAppendUtf8(std::string& s, uint32_t cp) {
    if (cp < 0x80) {
        s += (char)cp;
    } else if (cp < 0x800) {
        s += (char)(0xC0 | (cp >> 6));
        s += (char)(0x80 | (cp & 0x3F));
    } else if (cp < 0x10000) {
        s += (char)(0xE0 | (cp >> 12));
        s += (char)(0x80 | ((cp >> 6) & 0x3F));
        s += (char)(0x80 | (cp & 0x3F));
    } else {
        s += (char)(0xF0 | (cp >> 18));
        s += (char)(0x80 | ((cp >> 12) & 0x3F));
        s += (char)(0x80 | ((cp >> 6) & 0x3F));
        s += (char)(0x80 | (cp & 0x3F));
    }
}

// The JSON string literal whose opening quote is at j[q].
static bool LkJsonStrAt(const std::string& j, size_t q, std::wstring& out,
                        size_t* endPos = nullptr) {
    if (q >= j.size() || j[q] != '"') return false;
    q++;
    std::string s;
    while (q < j.size() && j[q] != '"') {
        char c = j[q++];
        if (c != '\\') {
            s += c;
            continue;
        }
        if (q >= j.size()) break;
        char e = j[q++];
        switch (e) {
            case 'n': s += '\n'; break;
            case 't': s += '\t'; break;
            case 'r': break;
            case 'b': case 'f': break;
            case 'u': {
                if (q + 4 > j.size()) break;
                uint32_t cp = strtoul(j.substr(q, 4).c_str(), nullptr, 16);
                q += 4;
                if (cp >= 0xD800 && cp < 0xDC00 && q + 6 <= j.size() &&
                    j[q] == '\\' && j[q + 1] == 'u') {
                    uint32_t lo = strtoul(j.substr(q + 2, 4).c_str(), nullptr, 16);
                    q += 6;
                    cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                }
                LkAppendUtf8(s, cp);
                break;
            }
            default: s += e; break;
        }
    }
    out = LkUtf8ToWide(s);
    if (endPos) *endPos = q;
    return true;
}

// The string value of the first "key" at or after `from`. Not a full parser:
// enough for the flat fields read from Wikipedia and ollama.
static bool LkJsonStr(const std::string& j, const char* key, std::wstring& out,
                      size_t from = 0, size_t* endPos = nullptr) {
    std::string k = std::string("\"") + key + "\"";
    size_t p = j.find(k, from);
    while (p != std::string::npos) {
        size_t q = p + k.size();
        while (q < j.size() && isspace((unsigned char)j[q])) q++;
        if (q < j.size() && j[q] == ':') {
            q++;
            while (q < j.size() && isspace((unsigned char)j[q])) q++;
            return LkJsonStrAt(j, q, out, endPos);
        }
        p = j.find(k, p + 1);
    }
    return false;
}

static std::string LkJsonEscape(const std::wstring& w) {
    std::string s = LkWideToUtf8(w), o;
    for (unsigned char c : s) {
        if (c == '"' || c == '\\') {
            o += '\\';
            o += (char)c;
        } else if (c == '\n') {
            o += "\\n";
        } else if (c < 0x20) {
            o += ' ';
        } else {
            o += (char)c;
        }
    }
    return o;
}

static std::wstring LkUrlEncode(const std::wstring& w) {
    std::string s = LkWideToUtf8(w);
    std::wstring o;
    for (unsigned char c : s) {
        if (isalnum(c) || c == '-' || c == '_' || c == '.' || c == '~') {
            o += (wchar_t)c;
        } else {
            wchar_t b[4];
            swprintf(b, 4, L"%%%02X", c);
            o += b;
        }
    }
    return o;
}

// ---------------------------------------------------------------------------
// Wikipedia
// ---------------------------------------------------------------------------

struct LkWiki {
    std::wstring title, extract, url, thumbUrl;
};

static bool LkWikiSummary(const std::wstring& host, std::wstring title, LkWiki& w) {
    for (auto& c : title) {
        if (c == L' ') c = L'_';
    }
    std::string body;
    DWORD st = 0;
    if (!LkHttp(host, 443, true, L"GET",
                L"/api/rest_v1/page/summary/" + LkUrlEncode(title), "", 5000, body,
                st) ||
        st != 200) {
        return false;
    }
    std::wstring type;
    LkJsonStr(body, "type", type);
    if (type == L"disambiguation") return false;
    LkJsonStr(body, "title", w.title);
    LkJsonStr(body, "extract", w.extract);
    size_t t = body.find("\"thumbnail\"");
    if (t != std::string::npos) LkJsonStr(body, "source", w.thumbUrl, t);
    size_t d = body.find("\"desktop\"");
    if (d != std::string::npos) LkJsonStr(body, "page", w.url, d);
    return !w.extract.empty();
}

static bool LkWikipedia(const std::wstring& word, LkWiki& w) {
    std::wstring host = LkHasDevanagari(word) ? L"hi.wikipedia.org" : L"en.wikipedia.org";
    if (LkWikiSummary(host, word, w)) return true;
    // Not an exact title: take the best search match.
    std::string body;
    DWORD st = 0;
    if (!LkHttp(host, 443, true, L"GET",
                L"/w/api.php?action=opensearch&limit=1&namespace=0&format=json&search=" +
                    LkUrlEncode(word),
                "", 5000, body, st) ||
        st != 200) {
        return false;
    }
    // ["query",["Title"],...]: skip the query string (which may hold commas,
    // brackets or escaped quotes), then read the first title.
    std::wstring query, title;
    size_t end = 0;
    size_t q0 = body.find('"');
    if (q0 == std::string::npos || !LkJsonStrAt(body, q0, query, &end)) return false;
    size_t a = body.find('[', end);
    if (a == std::string::npos) return false;
    a++;
    while (a < body.size() && isspace((unsigned char)body[a])) a++;
    if (!LkJsonStrAt(body, a, title)) return false;  // [] = no match
    return !title.empty() && LkWikiSummary(host, title, w);
}

// ---------------------------------------------------------------------------
// Local model (ollama)
// ---------------------------------------------------------------------------

static bool LkOllamaUp() {
    std::string b;
    DWORD st = 0;
    return LkHttp(L"127.0.0.1", 11434, false, L"GET", L"/api/version", "", 500, b,
                  st) &&
           st == 200;
}

// Starts `ollama serve` with the user's OLLAMA_* settings (models on D:).
static bool LkOllamaStart() {
    HKEY key;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Environment", 0, KEY_READ, &key) == ERROR_SUCCESS) {
        for (DWORD i = 0;; i++) {
            wchar_t name[128];
            DWORD nameLen = ARRAYSIZE(name), type = 0;
            BYTE data[2048];
            DWORD dataLen = sizeof(data) - 2;
            LONG r = RegEnumValueW(key, i, name, &nameLen, nullptr, &type, data, &dataLen);
            if (r == ERROR_NO_MORE_ITEMS) break;
            if (r != ERROR_SUCCESS || _wcsnicmp(name, L"OLLAMA_", 7) != 0) continue;
            if (type != REG_SZ && type != REG_EXPAND_SZ) continue;
            data[dataLen] = data[dataLen + 1] = 0;
            wchar_t expanded[2048];
            ExpandEnvironmentStringsW((wchar_t*)data, expanded, ARRAYSIZE(expanded));
            SetEnvironmentVariableW(name, expanded);
        }
        RegCloseKey(key);
    }
    std::wstring cmd = std::wstring(L"\"") + kLookupOllamaExe + L"\" serve";
    std::wstring dir = kLookupOllamaExe;
    dir.resize(dir.rfind(L'\\'));
    STARTUPINFOW si{sizeof(si)};
    si.dwFlags = STARTF_USESHOWWINDOW;
    si.wShowWindow = SW_HIDE;
    PROCESS_INFORMATION pi{};
    if (!CreateProcessW(kLookupOllamaExe, cmd.data(), nullptr, nullptr, FALSE,
                        CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP, nullptr,
                        dir.c_str(), &si, &pi)) {
        LkLog(L"starting ollama failed: %u", GetLastError());
        return false;
    }
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    for (int i = 0; i < 80 && !g_lookupQuit; i++) {
        Sleep(250);
        if (LkOllamaUp()) return true;
    }
    return false;
}

// ---------------------------------------------------------------------------
// Pictures: the screen area as a JPEG, described by the vision model
// ---------------------------------------------------------------------------

static std::string LkBase64(const std::string& in) {
    static const char* k = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    std::string o;
    o.reserve((in.size() + 2) / 3 * 4);
    size_t i = 0;
    for (; i + 2 < in.size(); i += 3) {
        uint32_t v = ((uint8_t)in[i] << 16) | ((uint8_t)in[i + 1] << 8) | (uint8_t)in[i + 2];
        o += k[v >> 18], o += k[(v >> 12) & 63], o += k[(v >> 6) & 63], o += k[v & 63];
    }
    if (i < in.size()) {
        uint32_t v = (uint8_t)in[i] << 16;
        if (i + 1 < in.size()) v |= (uint8_t)in[i + 1] << 8;
        o += k[v >> 18], o += k[(v >> 12) & 63];
        o += i + 1 < in.size() ? k[(v >> 6) & 63] : '=';
        o += '=';
    }
    return o;
}

// Copies a screen rectangle (physical px), scaled so its longest side is at
// most `side`, as JPEG bytes.
static bool LkCaptureEnc(RECT r, int side, std::string& jpeg, bool png) {
    RECT vs{GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), 0, 0};
    vs.right = vs.left + GetSystemMetrics(SM_CXVIRTUALSCREEN);
    vs.bottom = vs.top + GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if (!IntersectRect(&r, &r, &vs)) return false;
    int w = r.right - r.left, h = r.bottom - r.top;
    if (w < 16 || h < 16) return false;
    double k = std::min(1.0, (double)side / std::max(w, h));
    int W = std::max(1, (int)std::lround(w * k)), H = std::max(1, (int)std::lround(h * k));
    BITMAPINFO bi{};
    bi.bmiHeader.biSize = sizeof(bi.bmiHeader);
    bi.bmiHeader.biWidth = W;
    bi.bmiHeader.biHeight = -H;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    void* bits = nullptr;
    HDC screen = GetDC(nullptr);
    HDC mem = CreateCompatibleDC(screen);
    HBITMAP dib = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &bits, nullptr, 0);
    bool ok = false;
    if (dib) {
        HGDIOBJ old = SelectObject(mem, dib);
        SetStretchBltMode(mem, HALFTONE);
        SetBrushOrgEx(mem, 0, 0, nullptr);
        StretchBlt(mem, 0, 0, W, H, screen, r.left, r.top, w, h, SRCCOPY | CAPTUREBLT);
        GdiFlush();
        SelectObject(mem, old);
        {
            gp::Bitmap bmp(W, H, W * 4, PixelFormat32bppRGB, (BYTE*)bits);
            // image/jpeg encoder
            static const CLSID kJpeg = {0x557cf401, 0x1a04, 0x11d3,
                                        {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
            gp::EncoderParameters ep{};
            ULONG quality = 85;
            ep.Count = 1;
            ep.Parameter[0].Guid = {0x1d5be4b5, 0xfa4a, 0x452d,
                                    {0x9c, 0xdd, 0x5d, 0xb3, 0x51, 0x05, 0xe7, 0xeb}};  // EncoderQuality
            ep.Parameter[0].Type = gp::EncoderParameterValueTypeLong;
            ep.Parameter[0].NumberOfValues = 1;
            ep.Parameter[0].Value = &quality;
            if (IStream* st = SHCreateMemStream(nullptr, 0)) {
                static const CLSID kPng = {0x557cf406, 0x1a04, 0x11d3,
                                           {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
                if (bmp.Save(st, png ? &kPng : &kJpeg, png ? nullptr : &ep) == gp::Ok) {
                    STATSTG ss{};
                    LARGE_INTEGER zero{};
                    if (SUCCEEDED(st->Stat(&ss, STATFLAG_NONAME)) && ss.cbSize.QuadPart > 0 &&
                        ss.cbSize.QuadPart < 16 * 1024 * 1024 &&
                        SUCCEEDED(st->Seek(zero, STREAM_SEEK_SET, nullptr))) {
                        jpeg.resize((size_t)ss.cbSize.QuadPart);
                        ULONG got = 0;
                        ok = SUCCEEDED(st->Read(jpeg.data(), (ULONG)jpeg.size(), &got)) &&
                             got == jpeg.size();
                    }
                }
                st->Release();
            }
        }
        DeleteObject(dib);
    }
    DeleteDC(mem);
    ReleaseDC(nullptr, screen);
    if (!ok) jpeg.clear();
    return ok;
}

static bool LkCaptureJpeg(RECT r, int side, std::string& jpeg) {
    return LkCaptureEnc(r, side, jpeg, false);
}

// The area around the pointer when no app says where the picture is: up to
// 640 x 480 px, inside the window under the pointer.
static RECT LkAreaAround(POINT pt) {
    RECT r{pt.x - 320, pt.y - 240, pt.x + 320, pt.y + 240};
    if (HWND w = WindowFromPoint(pt)) {
        HWND root = GetAncestor(w, GA_ROOT);
        RECT wr{};
        if (root && SUCCEEDED(DwmGetWindowAttribute(root, DWMWA_EXTENDED_FRAME_BOUNDS, &wr,
                                                    sizeof(wr))) &&
            !IsRectEmpty(&wr)) {
            // Keep the size: slide the area inside the window where it can.
            if (r.left < wr.left) OffsetRect(&r, wr.left - r.left, 0);
            if (r.right > wr.right) OffsetRect(&r, wr.right - r.right, 0);
            if (r.top < wr.top) OffsetRect(&r, 0, wr.top - r.top);
            if (r.bottom > wr.bottom) OffsetRect(&r, 0, wr.bottom - r.bottom);
            IntersectRect(&r, &r, &wr);
        }
    }
    return r;
}

// What the model said. Word: note ("in this sentence"). Native: meaning and
// note. Phrase: translation (empty when the text is already English) and meaning.
struct LkAnswer {
    std::wstring note, meaning, translation;
};

static bool LkHasContext(const std::wstring& word, const std::wstring& context) {
    return !context.empty() && context != word;
}

// Letters and digits only, lower case: to tell a translation from an echo.
static std::wstring LkFold(const std::wstring& s) {
    std::wstring o;
    for (wchar_t c : s) {
        if (iswalnum(c) || LkIsNonLatinLetter(c)) o += towlower(c);
    }
    return o;
}

// One model call per lookup. Native and Phrase ask for a small JSON object
// (ollama's "format":"json" keeps a 1.7B model to it).
static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text);

static bool LkOllamaAsk(UINT gen, LkMode mode, const std::wstring& word, const std::wstring& context,
                        LkAnswer& ans) {
    std::wstring prompt;
    // English (Latin-script) sentences are explained in plain text, which streams;
    // other scripts still get a JSON translation + meaning.
    const bool ocrImage = mode == LkMode::Image;  // text read from a picture
    const bool plainPhrase = (mode == LkMode::Phrase || ocrImage) && !LkHasNonLatin(word);
    bool json = mode != LkMode::Word && !plainPhrase;
    int predict = 110;
    if (mode == LkMode::Word) {
        if (LkHasContext(word, context)) {
            prompt = L"Sentence: \"" + context + L"\"\nIn one or two short sentences, explain what \"" +
                     word + L"\" means in this sentence. Answer in English, plain text, no preamble.";
        } else {
            prompt = L"In one or two short sentences, explain what \"" + word +
                     L"\" means. Answer in English, plain text, no preamble.";
        }
    } else if (mode == LkMode::Native) {
        if (LkHasContext(word, context)) {
            prompt = L"Hindi word: \"" + word + L"\"\nSentence: \"" + context +
                     L"\"\nReply with JSON only, in English: {\"meaning\": \"<the word's English "
                     L"meaning, a few words>\", \"context\": \"<one short sentence: what the word "
                     L"means in this sentence>\"}";
            predict = 120;
        } else {
            prompt = L"Hindi word: \"" + word +
                     L"\"\nReply with JSON only, in English: {\"meaning\": \"<the word's English "
                     L"meaning, a few words>\"}";
            predict = 60;
        }
    } else if (ocrImage) {
        prompt = L"This text was read by OCR (so it may contain small mistakes) from a picture on the user's "
                 L"screen:\n\"" + word + L"\"\nIn two to four short sentences of plain English, say what the "
                 L"picture seems to be and what the text says and means, including any jargon or hard word in "
                 L"it. No preamble.";
        predict = std::clamp(150 + (int)word.size() / 3, 150, 400);
    } else if (plainPhrase) {
        prompt = L"Text: \"" + word + L"\"\n";
        if (LkHasContext(word, context) && context.size() > word.size() + 20) {
            prompt += L"It comes from this passage: \"" + context + L"\"\n";
        }
        prompt += L"In two to four short sentences of plain English, explain what this text says and "
                  L"means, including any idiom, jargon or hard word in it. If it is not English, start "
                  L"with its English translation. No preamble.";
        predict = std::clamp(160 + (int)word.size(), 160, 520);
    } else {
        prompt = L"Text: \"" + word + L"\"\n";
        if (LkHasContext(word, context) && context.size() > word.size() + 20) {
            prompt += L"It comes from this passage: \"" + context + L"\"\n";
        }
        prompt += L"Reply with JSON only: {\"translation\": \"<the English translation of the "
                  L"text, or the text itself if it is already English>\", \"meaning\": \"<two to "
                  L"four short sentences in plain English: what the text says and means, and any "
                  L"idiom, jargon or hard word in it>\"}";
        predict = std::clamp(160 + (int)word.size(), 160, 520);
    }
    std::string body = std::string("{\"model\":\"") + kLookupModel + "\",\"prompt\":\"" +
                       LkJsonEscape(prompt) + "\",\"stream\":" + (json ? "false" : "true") +
                       ",\"think\":false,\"keep_alive\":" + kLookupKeepAlive + "," +
                       (json ? "\"format\":\"json\"," : "") +
                       "\"options\":{\"num_thread\":8,\"num_predict\":" + std::to_string(predict) +
                       ",\"temperature\":0.3}}";
    if (!json) {
        std::wstring text;
        if (!LkOllamaStream(gen, body, text)) return false;
        if (plainPhrase) {
            ans.meaning = text;
        } else {
            ans.note = text;
        }
        return !text.empty();
    }
    std::string out;
    std::wstring answer;
    DWORD st = 0;
    if (!LkHttp(L"127.0.0.1", 11434, false, L"POST", L"/api/generate", body, 60000, out,
                st) ||
        st != 200 || !LkJsonStr(out, "response", answer)) {
        return false;
    }
    size_t t = answer.find(L"</think>");
    if (t != std::wstring::npos) answer = answer.substr(t + 8);
    if (!json) {
        ans.note = LkCollapseSpace(answer);
        return !ans.note.empty();
    }
    std::string a8 = LkWideToUtf8(answer);
    if (mode == LkMode::Native) {
        LkJsonStr(a8, "meaning", ans.meaning);
        LkJsonStr(a8, "context", ans.note);
    } else {
        LkJsonStr(a8, "translation", ans.translation);
        LkJsonStr(a8, "meaning", ans.meaning);
        // An English text comes back as itself: not a translation.
        if (LkFold(ans.translation) == LkFold(word)) ans.translation.clear();
    }
    ans.note = LkCollapseSpace(ans.note);
    ans.meaning = LkCollapseSpace(ans.meaning);
    ans.translation = LkCollapseSpace(ans.translation);
    if (ans.note.empty() && ans.meaning.empty() && ans.translation.empty() &&
        answer.find(L'{') == std::wstring::npos) {
        ans.meaning = LkCollapseSpace(answer);  // not JSON after all: show it as it is
    }
    return !(ans.note.empty() && ans.meaning.empty() && ans.translation.empty());
}

// ---------------------------------------------------------------------------
// Workers
// ---------------------------------------------------------------------------

enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai, ChatPartial, ChatDone, OcrText };

struct LkMsg {
    UINT gen = 0;
    LkKind kind = LkKind::NotFound;
    std::wstring a, b, c;
    RECT rect{};
    std::vector<LkSense> senses;
    std::string bytes;
    bool ok = false;
    LkMode mode = LkMode::Word;
};

static void LkPost(LkMsg* m) {
    HWND h = g_hwnd;
    if (!h || g_lookupQuit || !PostMessageW(h, WM_RS_LOOKUP_RESULT, 0, (LPARAM)m)) {
        delete m;
    }
}

static bool LkCurrent(UINT gen) { return !g_lookupQuit && gen == g_lookupGen; }

struct LkJob {
    UINT gen = 0;
    POINT pt{};
    std::wstring word, context;
    HMODULE self = nullptr;
    LkMode mode = LkMode::Word;
    std::string jpeg;  // Image
    std::string body;  // chat: the /api/chat request
    RECT rect{};       // Image: where the picture is on screen
};

static bool LkStartThread(LPTHREAD_START_ROUTINE fn, LkJob* job) {
    // The thread keeps the DLL loaded until it ends (FreeLibraryAndExitThread).
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                       reinterpret_cast<LPCWSTR>(&LkStartThread), &job->self);
    HANDLE t = CreateThread(nullptr, 0, fn, job, 0, nullptr);
    if (!t) {
        if (job->self) FreeLibrary(job->self);
        delete job;
        return false;
    }
    CloseHandle(t);
    return true;
}

static void LkRunAi(const LkJob& job) {
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
    } catch (...) {
    }
    if (!LkOllamaUp()) {
        auto* m = new LkMsg{job.gen, LkKind::AiStatus};
        m->a = L"Starting the local model\x2026";
        LkPost(m);
        if (!LkOllamaStart()) {
            auto* f = new LkMsg{job.gen, LkKind::Ai};
            f->a = L"Couldn't start the local model.";
            LkPost(f);
            return;
        }
    }
    if (!LkCurrent(job.gen)) return;
    LkAnswer ans;
    auto* m = new LkMsg{job.gen, LkKind::Ai};
    m->ok = LkOllamaAsk(job.gen, job.mode, job.word, job.context, ans);
    if (m->ok) {
        m->a = ans.note;
        m->b = ans.meaning;
        m->c = ans.translation;
    } else {
        m->a = L"The local model didn't answer.";
    }
    if (!m->ok) LkLog(L"lookup %u: the local model didn't answer", job.gen);
    LkPost(m);
}

// Streams the vision model's description, posting the text so far as it grows.
// Closing the popover (a new generation) drops the connection, which stops ollama.
static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text);

static void LkRunVision(const LkJob& job, const std::string& jpeg) {
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
    } catch (...) {
    }
    if (!LkOllamaUp()) {
        auto* m = new LkMsg{job.gen, LkKind::AiStatus};
        m->a = L"Starting the local model\x2026";
        LkPost(m);
        if (!LkOllamaStart()) {
            auto* f = new LkMsg{job.gen, LkKind::Ai};
            f->a = L"Couldn't start the local model.";
            LkPost(f);
            return;
        }
    }
    if (!LkCurrent(job.gen)) return;
    std::wstring text;
    bool ok = LkOllamaDescribe(job, jpeg, text);
    if (!LkCurrent(job.gen)) return;
    auto* m = new LkMsg{job.gen, LkKind::Ai};
    m->ok = ok && !text.empty();
    m->a = m->ok ? text : std::wstring(L"The local model didn't answer.");
    if (!m->ok) LkLog(L"lookup %u: the vision model didn't answer", job.gen);
    LkPost(m);
}

static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text);

static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text) {
    std::wstring prompt =
        job.word == L"object"
            ? L"This is the part of the user's screen they pointed at; what they pointed at is in "
              L"the middle (an icon, button, image or other element). Say what it is and what it is "
              L"for, in one to three short sentences of plain English. If it contains text, quote "
              L"it. No preamble."
            : L"Describe what this picture shows in two or three short sentences, in plain English. "
              L"If it contains important text, quote it. No preamble.";
    if (!job.context.empty()) prompt += L" The app labels it \"" + job.context + L"\".";
    std::string body = std::string("{\"model\":\"") + kLookupVisionModel + "\",\"prompt\":\"" +
                       LkJsonEscape(prompt) + "\",\"images\":[\"" + LkBase64(jpeg) +
                       "\"],\"stream\":true,\"think\":false,\"keep_alive\":" + kLookupKeepAlive + ","
                       "\"options\":{\"num_thread\":8,\"num_ctx\":4096,\"num_predict\":140,"
                       "\"temperature\":0.3}}";
    return LkOllamaStream(job.gen, body, text);
}

// POSTs a streaming /api/generate and posts the text so far (LkKind::AiPartial) as
// it grows. A newer generation (popover closed or a new tap) drops the connection,
// which stops ollama.
static bool LkOllamaStreamAt(UINT gen, const wchar_t* path, const char* key, LkKind kind,
                             const std::string& body, std::wstring& text) {
    HINTERNET ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_NO_PROXY,
                                WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    if (!ses) return false;
    // Loading the model and reading the picture take ~20 s on this CPU before the first word.
    WinHttpSetTimeouts(ses, 2000, 5000, 30000, 120000);
    HINTERNET con = WinHttpConnect(ses, L"127.0.0.1", 11434, 0);
    HINTERNET req = con ? WinHttpOpenRequest(con, L"POST", path, nullptr,
                                             WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, 0)
                        : nullptr;
    bool ok = false;
    if (req && WinHttpSendRequest(req, L"Content-Type: application/json\r\n", (DWORD)-1L,
                                  (LPVOID)body.data(), (DWORD)body.size(), (DWORD)body.size(), 0) &&
        WinHttpReceiveResponse(req, nullptr)) {
        DWORD status = 0, sz = sizeof(status);
        WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX);
        ok = status == 200;
        std::string buf;
        std::wstring all;
        ULONGLONG lastPost = 0;
        bool done = false;
        while (ok && !done && LkCurrent(gen)) {
            DWORD avail = 0;
            if (!WinHttpQueryDataAvailable(req, &avail) || !avail) break;
            size_t at = buf.size();
            buf.resize(at + avail);
            DWORD got = 0;
            if (!WinHttpReadData(req, buf.data() + at, avail, &got)) {
                ok = false;
                break;
            }
            buf.resize(at + got);
            size_t nl;
            bool grew = false;
            while ((nl = buf.find('\n')) != std::string::npos) {
                std::string line = buf.substr(0, nl);
                buf.erase(0, nl + 1);
                std::wstring piece;
                if (LkJsonStr(line, key, piece) && !piece.empty()) {
                    all += piece;
                    grew = true;
                }
                if (line.find("\"done\":true") != std::string::npos) done = true;
            }
            ULONGLONG now = GetTickCount64();
            if (grew && now - lastPost >= 80 && LkCurrent(gen)) {
                lastPost = now;
                auto* m = new LkMsg{gen, kind};
                m->a = LkCollapseSpace(all);
                LkPost(m);
            }
        }
        text = LkCollapseSpace(all);
        ok = ok && !text.empty();
    }
    if (req) WinHttpCloseHandle(req);
    if (con) WinHttpCloseHandle(con);
    WinHttpCloseHandle(ses);
    return ok;
}

static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text) {
    return LkOllamaStreamAt(gen, L"/api/generate", "response", LkKind::AiPartial, body, text);
}

// One follow-up question (job->body is the whole conversation), streamed as ChatPartial.
static DWORD WINAPI LkChatThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    std::wstring text;
    bool ok = false;
    if (LkCurrent(job->gen) && (LkOllamaUp() || LkOllamaStart())) {
        ok = LkOllamaStreamAt(job->gen, L"/api/chat", "content", LkKind::ChatPartial, job->body,
                              text);
    }
    if (LkCurrent(job->gen)) {
        auto* m = new LkMsg{job->gen, LkKind::ChatDone};
        m->ok = ok && !text.empty();
        m->a = text;
        if (!m->ok) LkLog(L"lookup %u: no answer to the follow-up", job->gen);
        LkPost(m);
    }
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

static DWORD WINAPI LkVisionThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    LkRunVision(*job, job->jpeg);
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

#include <sddl.h>

// ---------------------------------------------------------------------------
// Pictures: read the text first (sandboxed OCR helper), explain it with the text model
// ---------------------------------------------------------------------------
//
// The helper (D:\lookup\ocr, see radial\install-ocr.ps1) is python + OCRia-nano-1 in an AppContainer: no
// network, no capabilities, read-only D:\lookup\ocr. This side owns the pipe (ACL: this user and that
// AppContainer only), the job object around the helper, and every timeout. Any failure here means the vision
// path runs as it always did; the reason is logged.

constexpr wchar_t kOcrRoot[] = L"D:\\lookup\\ocr";
constexpr wchar_t kOcrPython[] = L"D:\\lookup\\ocr\\venv\\Scripts\\python.exe";
constexpr wchar_t kOcrScript[] = L"D:\\lookup\\ocr\\helper\\ocr_helper.py";
constexpr wchar_t kOcrModels[] = L"D:\\lookup\\ocr\\models";
constexpr wchar_t kOcrHashes[] = L"D:\\lookup\\ocr\\model.sha256";
constexpr wchar_t kOcrAppContainerName[] = L"RadialLookupOcr";  // install-ocr.ps1 derives the same SID
constexpr int kOcrSide = 1280;                  // longest side of the picture sent to OCR, px
constexpr size_t kOcrMaxPng = 3584 * 1024;      // helper refuses > 4 MiB
constexpr DWORD kOcrStartMs = 30000;            // python + model hash check + model load
constexpr DWORD kOcrRequestMs = 15000;          // one picture
constexpr ULONGLONG kOcrRetryAfterMs = 120000;  // after a failed start, go straight to vision for this long

#ifndef PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES
#define PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES 0x00020009
#endif
struct LkSecCaps {
    PSID AppContainerSid;
    PVOID Capabilities;  // none
    DWORD CapabilityCount;
    DWORD Reserved;
};

struct LkOcrResult {
    bool ok = false;
    int words = 0, ms = 0;
    bool nonlatin = false;
    std::wstring text, error;
};

struct LkOcrHelper {
    std::mutex mu;                  // one picture at a time; also guards pipe/proc
    HANDLE pipe = nullptr;          // our end of the named pipe
    HANDLE proc = nullptr;          // the helper (venv launcher)
    std::atomic<HANDLE> job{nullptr};
    ULONGLONG failedAt = 0;         // last failed start (0: none)
    bool loggedMissing = false;
};
static LkOcrHelper g_ocr;

static bool LkFileExists(const wchar_t* p) { return GetFileAttributesW(p) != INVALID_FILE_ATTRIBUTES; }

// Ends the helper: closing the job kills both its processes. Safe from any thread.
static void LkOcrKill() {
    if (HANDLE j = g_ocr.job.exchange(nullptr)) CloseHandle(j);
}

// Caller holds g_ocr.mu.
static void LkOcrStopLocked() {
    LkOcrKill();
    if (g_ocr.pipe) CloseHandle(g_ocr.pipe);
    if (g_ocr.proc) CloseHandle(g_ocr.proc);
    g_ocr.pipe = g_ocr.proc = nullptr;
}

// Reads or writes the whole buffer on an overlapped handle, giving up after timeoutMs.
static bool LkOcrIo(HANDLE h, bool write, void* buf, DWORD n, DWORD timeoutMs) {
    char* p = static_cast<char*>(buf);
    const ULONGLONG deadline = GetTickCount64() + timeoutMs;
    while (n) {
        OVERLAPPED ov{};
        ov.hEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        if (!ov.hEvent) return false;
        BOOL ok = write ? WriteFile(h, p, n, nullptr, &ov) : ReadFile(h, p, n, nullptr, &ov);
        if (!ok && GetLastError() != ERROR_IO_PENDING) {
            CloseHandle(ov.hEvent);
            return false;
        }
        const ULONGLONG now = GetTickCount64();
        DWORD done = 0;
        bool good = WaitForSingleObject(ov.hEvent, now >= deadline ? 0 : (DWORD)(deadline - now)) ==
                    WAIT_OBJECT_0;
        if (!good) {
            CancelIoEx(h, &ov);
            GetOverlappedResult(h, &ov, &done, TRUE);
        } else {
            good = GetOverlappedResult(h, &ov, &done, FALSE) && done > 0;
        }
        CloseHandle(ov.hEvent);
        if (!good) return false;
        p += done;
        n -= done;
    }
    return true;
}

static std::wstring LkSidString(PSID sid) {
    LPWSTR s = nullptr;
    std::wstring r;
    if (ConvertSidToStringSidW(sid, &s)) {
        r = s;
        LocalFree(s);
    }
    return r;
}

static std::wstring LkUserSidString() {
    std::wstring r;
    HANDLE tok = nullptr;
    if (OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &tok)) {
        DWORD n = 0;
        GetTokenInformation(tok, TokenUser, nullptr, 0, &n);
        std::vector<BYTE> buf(n);
        if (n && GetTokenInformation(tok, TokenUser, buf.data(), n, &n)) {
            r = LkSidString(reinterpret_cast<TOKEN_USER*>(buf.data())->User.Sid);
        }
        CloseHandle(tok);
    }
    return r;
}

// The AppContainer's SID. The profile (an HKCU entry and a folder under %LOCALAPPDATA%\Packages) has to exist
// for CreateProcess to accept the SID; creating it is idempotent and needs no elevation.
static PSID LkOcrAppContainerSid() {
    HMODULE ue = LoadLibraryW(L"userenv.dll");
    if (!ue) return nullptr;
    using CreateFn = HRESULT(WINAPI*)(PCWSTR, PCWSTR, PCWSTR, PSID_AND_ATTRIBUTES, DWORD, PSID*);
    using DeriveFn = HRESULT(WINAPI*)(PCWSTR, PSID*);
    auto create = reinterpret_cast<CreateFn>(GetProcAddress(ue, "CreateAppContainerProfile"));
    auto derive = reinterpret_cast<DeriveFn>(GetProcAddress(ue, "DeriveAppContainerSidFromAppContainerName"));
    PSID sid = nullptr;
    if (create) {
        HRESULT hr = create(kOcrAppContainerName, L"Lookup OCR", L"Reads the text in pictures for Lookup",
                            nullptr, 0, &sid);
        if (hr == HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)) {
            sid = nullptr;
        } else if (FAILED(hr)) {
            LkLog(L"OCR: CreateAppContainerProfile failed 0x%08X", (unsigned)hr);
            sid = nullptr;
        }
    }
    if (!sid && derive && FAILED(derive(kOcrAppContainerName, &sid))) sid = nullptr;
    return sid;
}

static const wchar_t* LkOcrExitMeaning(DWORD code) {
    switch (code) {
        case 2: return L"model files don't match model.sha256";
        case 3: return L"model or model.sha256 missing";
        case 4: return L"python packages failed to load";
        case 5: return L"pipe / server check failed";
        case 6: return L"warm-up failed";
        default: return L"";
    }
}

// Starts the helper and waits for it to connect. Caller holds g_ocr.mu.
static bool LkOcrStartLocked() {
    LkOcrStopLocked();
    if (!LkFileExists(kOcrPython) || !LkFileExists(kOcrScript) || !LkFileExists(kOcrHashes)) {
        if (!g_ocr.loggedMissing) LkLog(L"OCR: helper not installed (run radial\\install-ocr.ps1)");
        g_ocr.loggedMissing = true;
        return false;
    }
    PSID ac = LkOcrAppContainerSid();
    if (!ac) {
        LkLog(L"OCR: no AppContainer SID");
        return false;
    }
    struct FreeSidOnExit {
        PSID s;
        ~FreeSidOnExit() { FreeSid(s); }
    } freeSid{ac};

    // Random pipe name, DACL: this user and the AppContainer, read/write, nobody else.
    BYTE rnd[16];
    using RandFn = BOOLEAN(WINAPI*)(PVOID, ULONG);
    auto rtlGenRandom = reinterpret_cast<RandFn>(
        GetProcAddress(LoadLibraryW(L"advapi32.dll"), "SystemFunction036"));
    if (!rtlGenRandom || !rtlGenRandom(rnd, sizeof(rnd))) return false;
    std::wstring name = L"lookup-ocr-";
    for (BYTE b : rnd) {
        wchar_t h[3];
        _snwprintf(h, 3, L"%02x", b);
        name += h;
    }
    std::wstring sddl = L"D:(A;;GRGW;;;" + LkUserSidString() + L")(A;;GRGW;;;" + LkSidString(ac) + L")";
    PSECURITY_DESCRIPTOR sd = nullptr;
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.c_str(), SDDL_REVISION_1, &sd, nullptr)) {
        LkLog(L"OCR: pipe ACL failed %u", GetLastError());
        return false;
    }
    SECURITY_ATTRIBUTES sa{sizeof(sa), sd, FALSE};
    g_ocr.pipe = CreateNamedPipeW((L"\\\\.\\pipe\\" + name).c_str(),
                                  PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                                  PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1,
                                  1 << 16, 1 << 16, 0, &sa);
    LocalFree(sd);
    if (g_ocr.pipe == INVALID_HANDLE_VALUE) {
        g_ocr.pipe = nullptr;
        LkLog(L"OCR: CreateNamedPipe failed %u", GetLastError());
        return false;
    }

    // The process: AppContainer without capabilities, suspended until it is in its job.
    LkSecCaps caps{ac, nullptr, 0, 0};
    SIZE_T asz = 0;
    InitializeProcThreadAttributeList(nullptr, 1, 0, &asz);
    std::vector<BYTE> abuf(asz);
    auto* al = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(abuf.data());
    if (!InitializeProcThreadAttributeList(al, 1, 0, &asz) ||
        !UpdateProcThreadAttribute(al, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &caps, sizeof(caps),
                                   nullptr, nullptr)) {
        LkLog(L"OCR: process attributes failed %u", GetLastError());
        LkOcrStopLocked();
        return false;
    }
    // A minimal environment (LOCALAPPDATA is required: CreateProcess fails with 203 without it).
    wchar_t sysRoot[MAX_PATH] = L"C:\\Windows", localApp[MAX_PATH] = L"";
    GetEnvironmentVariableW(L"SystemRoot", sysRoot, MAX_PATH);
    GetEnvironmentVariableW(L"LOCALAPPDATA", localApp, MAX_PATH);
    std::wstring env;
    auto add = [&](const wchar_t* k, const std::wstring& v) { env += std::wstring(k) + L"=" + v + L'\0'; };
    add(L"SystemRoot", sysRoot);
    add(L"windir", sysRoot);
    add(L"SystemDrive", L"C:");
    add(L"PATH", std::wstring(sysRoot) + L"\\System32");
    add(L"LOCALAPPDATA", localApp);
    add(L"PYTHONNOUSERSITE", L"1");
    add(L"PYTHONDONTWRITEBYTECODE", L"1");
    env += L'\0';
    const int idle = std::clamp(g_settings.ocrIdleSeconds, 10, 3600);
    std::wstring cmd = std::wstring(L"\"") + kOcrPython + L"\" -I \"" + kOcrScript + L"\" --pipe " + name +
                       L" --server-pid " + std::to_wstring(GetCurrentProcessId()) + L" --model-dir \"" +
                       kOcrModels + L"\" --hashes \"" + kOcrHashes + L"\" --idle-seconds " + std::to_wstring(idle);
    STARTUPINFOEXW si{};
    si.StartupInfo.cb = sizeof(si);
    si.lpAttributeList = al;
    PROCESS_INFORMATION pi{};
    BOOL started = CreateProcessW(kOcrPython, cmd.data(), nullptr, nullptr, FALSE,
                                  EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW |
                                      CREATE_UNICODE_ENVIRONMENT,
                                  env.data(), kOcrRoot, &si.StartupInfo, &pi);
    DeleteProcThreadAttributeList(al);
    if (!started) {
        LkLog(L"OCR: starting the helper failed (%u)", GetLastError());
        LkOcrStopLocked();
        return false;
    }
    // Job: killed when we let go of it (also if this process dies), at most the venv launcher + interpreter,
    // 2 GB each, no access to the desktop, clipboard, other windows.
    HANDLE job = CreateJobObjectW(nullptr, nullptr);
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION lim{};
    lim.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS |
                                           JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    lim.BasicLimitInformation.ActiveProcessLimit = 2;
    lim.ProcessMemoryLimit = (SIZE_T)2 << 30;
    JOBOBJECT_BASIC_UI_RESTRICTIONS ui{JOB_OBJECT_UILIMIT_ALL};
    if (!job || !SetInformationJobObject(job, JobObjectExtendedLimitInformation, &lim, sizeof(lim)) ||
        !SetInformationJobObject(job, JobObjectBasicUIRestrictions, &ui, sizeof(ui)) ||
        !AssignProcessToJobObject(job, pi.hProcess)) {
        LkLog(L"OCR: job object failed %u", GetLastError());
        TerminateProcess(pi.hProcess, 1);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        if (job) CloseHandle(job);
        LkOcrStopLocked();
        return false;
    }
    g_ocr.job = job;
    g_ocr.proc = pi.hProcess;
    ResumeThread(pi.hThread);
    CloseHandle(pi.hThread);

    // Wait for the helper to connect (or die: its exit code says why).
    OVERLAPPED ov{};
    ov.hEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    BOOL c = ConnectNamedPipe(g_ocr.pipe, &ov);
    DWORD err = c ? 0 : GetLastError();
    bool connected = err == ERROR_PIPE_CONNECTED;
    if (!c && err == ERROR_IO_PENDING) {
        HANDLE hs[2] = {ov.hEvent, g_ocr.proc};
        DWORD w = WaitForMultipleObjects(2, hs, FALSE, kOcrStartMs);
        if (w == WAIT_OBJECT_0) {
            DWORD got = 0;
            connected = GetOverlappedResult(g_ocr.pipe, &ov, &got, FALSE);
        } else {
            CancelIoEx(g_ocr.pipe, &ov);
            DWORD got = 0;
            GetOverlappedResult(g_ocr.pipe, &ov, &got, TRUE);
            DWORD code = 0;
            if (w == WAIT_OBJECT_0 + 1 && GetExitCodeProcess(g_ocr.proc, &code)) {
                LkLog(L"OCR: helper exited with code %u (%s)", (unsigned)code, LkOcrExitMeaning(code));
            } else {
                LkLog(L"OCR: helper didn't connect within %u ms", (unsigned)kOcrStartMs);
            }
        }
    }
    CloseHandle(ov.hEvent);
    if (!connected) {
        LkOcrStopLocked();
        return false;
    }
    // Only a process inside our job may be on the other end.
    ULONG cpid = 0;
    BOOL inJob = FALSE;
    if (GetNamedPipeClientProcessId(g_ocr.pipe, &cpid)) {
        if (HANDLE cp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, cpid)) {
            IsProcessInJob(cp, job, &inJob);
            CloseHandle(cp);
        }
    }
    if (!inJob) {
        LkLog(L"OCR: the pipe client (pid %lu) is not the helper", cpid);
        LkOcrStopLocked();
        return false;
    }
    DWORD len = 0;
    char ready[256];
    if (!LkOcrIo(g_ocr.pipe, false, &len, 4, 10000) || len == 0 || len >= sizeof(ready) ||
        !LkOcrIo(g_ocr.pipe, false, ready, len, 10000) || !strstr(std::string(ready, len).c_str(), "\"ready\"")) {
        LkLog(L"OCR: no ready message from the helper");
        LkOcrStopLocked();
        return false;
    }
    return true;
}

static int LkJsonInt(const std::string& j, const char* key, int def) {
    size_t p = j.find(std::string("\"") + key + "\":");
    if (p == std::string::npos) return def;
    return atoi(j.c_str() + p + strlen(key) + 3);
}

// One picture through the helper. Starts it if needed, once more if an idle one is gone.
static bool LkOcrRun(UINT gen, const std::string& png, LkOcrResult& r) {
    std::lock_guard<std::mutex> lock(g_ocr.mu);
    if (!LkCurrent(gen)) return false;
    if (g_ocr.failedAt && GetTickCount64() - g_ocr.failedAt < kOcrRetryAfterMs) {
        r.error = L"helper failed to start a moment ago";
        return false;
    }
    for (int attempt = 0; attempt < 2; attempt++) {
        bool fresh = false;
        if (!g_ocr.pipe) {
            if (!LkOcrStartLocked()) {
                g_ocr.failedAt = GetTickCount64();
                r.error = L"helper didn't start";
                return false;
            }
            g_ocr.failedAt = 0;
            fresh = true;
        }
        if (!LkCurrent(gen)) return false;
        std::string req = "OCR1";
        const uint32_t n = (uint32_t)png.size();
        req.append(reinterpret_cast<const char*>(&n), 4);
        req += png;
        DWORD len = 0;
        std::string body;
        bool ok = LkOcrIo(g_ocr.pipe, true, req.data(), (DWORD)req.size(), 5000) &&
                  LkOcrIo(g_ocr.pipe, false, &len, 4, kOcrRequestMs) && len > 0 && len <= (1u << 20);
        if (ok) {
            body.resize(len);
            ok = LkOcrIo(g_ocr.pipe, false, body.data(), len, 5000);
        }
        if (!ok) {
            LkOcrStopLocked();  // idle exit, crash or timeout: a fresh helper for the retry
            if (fresh) {
                r.error = L"no answer from the helper";
                return false;
            }
            continue;
        }
        size_t tp = body.find("\"text\":");
        const std::string head = body.substr(0, tp == std::string::npos ? body.size() : tp);
        r.ok = head.find("\"ok\":true") != std::string::npos;
        r.words = LkJsonInt(head, "words", 0);
        r.ms = LkJsonInt(head, "ms", 0);
        r.nonlatin = head.find("\"nonlatin\":true") != std::string::npos;
        if (r.ok) {
            LkJsonStr(body, "text", r.text, tp == std::string::npos ? 0 : tp);
        } else {
            LkJsonStr(body, "error", r.error);
            LkOcrStopLocked();  // after a rejection the helper drops the connection
        }
        return true;
    }
    return false;
}

// The text model explains the OCR'd text (plain text, streamed as the partial "AiPartial" messages).
static void LkRunOcrAi(const LkJob& job) {
    if (!LkOllamaUp()) {
        auto* m = new LkMsg{job.gen, LkKind::AiStatus};
        m->a = L"Starting the local model\x2026";
        LkPost(m);
        if (!LkOllamaStart()) {
            auto* f = new LkMsg{job.gen, LkKind::Ai};
            f->a = L"Couldn't start the local model.";
            LkPost(f);
            return;
        }
    }
    if (!LkCurrent(job.gen)) return;
    LkAnswer ans;
    auto* m = new LkMsg{job.gen, LkKind::Ai};
    m->ok = LkOllamaAsk(job.gen, LkMode::Image, job.word, L"", ans) && !ans.meaning.empty();
    m->a = m->ok ? ans.meaning : std::wstring(L"The local model didn't answer.");
    if (!m->ok) LkLog(L"lookup %u: the local model didn't answer", job.gen);
    LkPost(m);
}

// A picture: OCR first, the vision model when there is little or no (Latin) text or anything fails.
static void LkRunPicture(const LkJob& job) {
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
    } catch (...) {
    }
    if (g_settings.ocrEnabled) {
        auto* st = new LkMsg{job.gen, LkKind::AiStatus};
        st->a = L"Reading the picture\x2026";
        LkPost(st);
        const ULONGLONG t0 = GetTickCount64();
        std::string png;
        bool tried = false;
        if (!LkCaptureEnc(job.rect, kOcrSide, png, true)) {
            LkLog(L"lookup %u: OCR skipped (capture failed)", job.gen);
        } else if (png.size() > kOcrMaxPng) {
            LkLog(L"lookup %u: OCR skipped (PNG %u bytes: a photo, not text)", job.gen, (unsigned)png.size());
        } else {
            LkOcrResult r;
            tried = true;
            bool got = LkOcrRun(job.gen, png, r);
            if (!LkCurrent(job.gen)) return;
            const int minWords = std::clamp(g_settings.ocrMinWords, 1, 50);
            std::wstring text = LkCollapseSpace(r.text);
            if (text.size() > 1500) {
                text.resize(1500);
                while (!text.empty() && text.back() != L' ') text.pop_back();
            }
            if (!got || !r.ok) {
                LkLog(L"lookup %u: OCR failed (%s), using the vision model", job.gen,
                      r.error.empty() ? L"?" : r.error.c_str());
            } else if (r.nonlatin || LkHasNonLatin(text)) {
                LkLog(L"lookup %u: OCR text is not Latin script (%d words, %d ms), using the vision model",
                      job.gen, r.words, (int)(GetTickCount64() - t0));
            } else if (r.words < minWords) {
                LkLog(L"lookup %u: OCR found %d words (< %d, %d ms), using the vision model", job.gen, r.words,
                      minWords, (int)(GetTickCount64() - t0));
            } else {
                LkLog(L"lookup %u: OCR read %d words in %d ms (helper %d ms): '%s'", job.gen, r.words,
                      (int)(GetTickCount64() - t0), r.ms, text.substr(0, 60).c_str());
                auto* om = new LkMsg{job.gen, LkKind::OcrText};
                om->a = text;
                LkPost(om);
                LkJob tj;
                tj.gen = job.gen;
                tj.pt = job.pt;
                tj.word = text;
                tj.mode = LkMode::Image;
                LkRunOcrAi(tj);
                return;
            }
        }
        (void)tried;
        auto* vs = new LkMsg{job.gen, LkKind::AiStatus};
        vs->a = L"Looking at the picture\x2026";
        LkPost(vs);
    }
    LkRunVision(job, job.jpeg);
}

static DWORD WINAPI LkPictureThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    LkRunPicture(*job);
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

static DWORD WINAPI LkAiThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    LkRunAi(*job);
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

// Loads the text model (an empty prompt only loads it), starting ollama first if needed.
static DWORD WINAPI LkWarmThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    if (LkOllamaUp() || LkOllamaStart()) {
        std::string body = std::string("{\"model\":\"") + kLookupModel +
                           "\",\"keep_alive\":" + kLookupKeepAlive + "}";
        std::string out;
        DWORD st = 0;
        LkHttp(L"127.0.0.1", 11434, false, L"POST", L"/api/generate", body, 30000, out, st);
    }
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

static void LkRunLookup(const LkJob& job) {
    LkStartThread(LkWarmThread, new LkJob{job.gen, job.pt});
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
    } catch (...) {
    }
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    LkHit hit;
    bool ok = false;
    const wchar_t* via = L"UIA";
    g_lkWhy[0] = 0;
    try {
        ok = LkUiaWordAt(job.pt, hit);
    } catch (...) {
        ok = false;
    }
    int ocrWords = -1;
    if (!ok && LkCurrent(job.gen)) {
        std::wstring uiaWhy = g_lkWhy;
        hit = {};
        via = L"OCR";
        ok = LkOcrWordAt(job.pt, hit, &ocrWords);
        if (!ok && !uiaWhy.empty()) {
            std::wstring both = uiaWhy + (g_lkWhy[0] ? L"; " : L"") + g_lkWhy;
            LkWhy(L"%s", both.c_str());
        }
    }
    if (!LkCurrent(job.gen)) return;  // superseded by a newer tap
    // No word, and next to no text around the pointer: most likely a picture.
    if (!ok) {
        hit = {};
        hit.isImage = true;
        if (!IsRectEmpty(&g_lkElemRect)) {
            hit.rect = g_lkElemRect;
            via = L"element";
        } else if (ocrWords <= 3) {
            hit.rect = LkAreaAround(job.pt);
            via = L"area";
        } else {
            // Text around, none under the pointer: an icon or control among text.
            RECT at{job.pt.x, job.pt.y, job.pt.x, job.pt.y};
            hit.rect = LkAtLeast(at, 320, 220);
            hit.isObject = true;
            via = L"spot";
        }
        ok = true;
    } else if (hit.isObject) {
        via = L"object";
    }
    if (ok && hit.isImage) {
        std::string jpeg;
        if (!LkCaptureJpeg(hit.rect, kLookupImageSide, jpeg)) {
            LkLog(L"lookup %u: picture capture failed", job.gen);
            LkPost(new LkMsg{job.gen, LkKind::NotFound});
            return;
        }
        LkLog(L"lookup %u: picture %dx%d via %s (%u bytes)", job.gen,
              (int)(hit.rect.right - hit.rect.left), (int)(hit.rect.bottom - hit.rect.top), via,
              (unsigned)jpeg.size());
        auto* wm = new LkMsg{job.gen, LkKind::Word};
        wm->a = L"Picture";
        wm->rect = hit.rect;
        wm->mode = LkMode::Image;
        wm->bytes = jpeg;
        LkPost(wm);
        auto* vj = new LkJob{job.gen, job.pt};
        vj->mode = LkMode::Image;
        vj->jpeg = std::move(jpeg);
        if (hit.isObject) vj->word = L"object";
        vj->context = hit.context;
        vj->rect = hit.rect;
        LkStartThread(LkPictureThread, vj);
        return;
    }
    if (!ok || hit.word.empty()) {
        LkLog(L"lookup %u: no word (%s)", job.gen, g_lkWhy[0] ? g_lkWhy : L"nothing readable");
        LkPost(new LkMsg{job.gen, LkKind::NotFound});
        return;
    }
    if (hit.context.size() > 400) hit.context.resize(400);
    LkLog(L"lookup %u: '%s' via %s (context %u chars)", job.gen, hit.word.substr(0, 80).c_str(), via,
          (unsigned)hit.context.size());

    const LkMode mode = LkModeFor(hit.word);
    auto* wm = new LkMsg{job.gen, LkKind::Word};
    wm->a = hit.word;
    wm->b = hit.context;
    wm->rect = hit.rect;
    wm->mode = mode;
    LkPost(wm);

    auto* ai = new LkJob{job.gen, job.pt, hit.word, hit.context};
    ai->mode = mode;
    LkStartThread(LkAiThread, ai);

    // The dictionary is English only; a phrase gets neither it nor Wikipedia.
    if (mode == LkMode::Word) {
        auto* dm = new LkMsg{job.gen, LkKind::Dict};
        dm->senses = LkDictionary(hit.word);
        LkPost(dm);
    }
    if (mode == LkMode::Phrase || !LkCurrent(job.gen)) return;
    LkWiki w;
    auto* km = new LkMsg{job.gen, LkKind::Wiki};
    km->ok = LkWikipedia(hit.word, w);
    if (km->ok) {
        km->a = w.title;
        km->b = w.extract;
        km->c = w.url;
        if (!w.thumbUrl.empty() && LkCurrent(job.gen)) {
            LkHttpUrl(w.thumbUrl, 5000, km->bytes);
        }
    }
    LkPost(km);
}

static DWORD WINAPI LkLookupThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    LkRunLookup(*job);
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

// ---------------------------------------------------------------------------
// Popover (UI thread)
// ---------------------------------------------------------------------------

enum class LkState { Pending, None, Done };

struct LkTurn {
    bool user = false;
    std::wstring text;
};

static struct {
    UINT gen = 0;
    std::wstring word, context;
    RECT anchor{};
    bool above = false;
    float scale = 1;
    LkState dict = LkState::Pending;
    std::vector<LkSense> senses;
    LkState wiki = LkState::Pending;
    std::wstring wikiTitle, wikiText, wikiUrl;
    std::unique_ptr<gp::Bitmap> thumb;
    std::unique_ptr<gp::Bitmap> picture;  // Image: the captured picture
    LkState ai = LkState::Pending;
    std::wstring aiText = L"Thinking\x2026";   // status, then the note ("in this sentence")
    std::wstring aiMeaning, aiTranslation;     // Native and Phrase answers
    std::wstring ocrText;                      // Image: the text OCR read in the picture
    LkMode mode = LkMode::Word;
    RECT wikiHit{};  // window-local
    // Follow-up chat, offered once the first answer is in.
    bool chatReady = false, chatBusy = false, typing = false;
    std::vector<LkTurn> chat;
    std::wstring input;
    std::string jpeg;  // Image: sent again with each follow-up
    RECT inputHit{};   // window-local
} g_pop;

static HWND g_popHwnd = nullptr;
static HDC g_popMem = nullptr;
static HBITMAP g_popDib = nullptr;
static HGDIOBJ g_popOld = nullptr;
static int g_popW = 0, g_popH = 0;
static POINT g_lookupPt{};
static HWINEVENTHOOK g_popFgHook = nullptr;
static ULONGLONG g_popShownAt = 0;
static std::atomic<LONG> g_popL{0}, g_popT{0}, g_popR{0}, g_popB{0};
static HHOOK g_lookupMouseHook = nullptr;  // hook thread

struct LkDpiScope {
    DPI_AWARENESS_CONTEXT old;
    LkDpiScope() { old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
    ~LkDpiScope() {
        if (old) SetThreadDpiAwarenessContext(old);
    }
};

static void LookupMouseHookCtl(bool on);

static LRESULT CALLBACK LookupMouseProc(int code, WPARAM wp, LPARAM lp) {
    if (code == HC_ACTION && g_lookupVisible &&
        (wp == WM_LBUTTONDOWN || wp == WM_RBUTTONDOWN || wp == WM_MBUTTONDOWN)) {
        auto* m = reinterpret_cast<MSLLHOOKSTRUCT*>(lp);
        RECT r{g_popL, g_popT, g_popR, g_popB};
        if (!PtInRect(&r, m->pt)) {
            if (HWND h = g_hwnd) PostMessageW(h, WM_RS_LOOKUP_CLOSE, 0, 0);
        }
    }
    return CallNextHookEx(nullptr, code, wp, lp);
}

// Runs on the hook thread (its message loop is what keeps a LL hook alive).
static void LookupMouseHookCtl(bool on) {
    if (on && !g_lookupMouseHook) {
        g_lookupMouseHook = SetWindowsHookExW(WH_MOUSE_LL, LookupMouseProc, g_hInst, 0);
    } else if (!on && g_lookupMouseHook) {
        UnhookWindowsHookEx(g_lookupMouseHook);
        g_lookupMouseHook = nullptr;
    }
}

// Popover motion (round 1 shared spec). The content (cards and text) is drawn
// into g_lkContent once per change; every frame composes the surface and the
// content at the current height (MOVE spring), scale and opacity (open curve
// and fade in, close curve out). The frame clock is the switcher's vsync pump
// and runs only while something moves.
static std::unique_ptr<gp::Bitmap> g_lkContent;
static int g_lkW = 0, g_lkX = 0;
static float g_lkH = 0, g_lkHv = 0, g_lkHt = 0;  // surface height: now, velocity, target
static float g_lkFrom = 0, g_lkAlpha = 0;         // opacity at open/close start, now
static ULONGLONG g_lkOpenAt = 0, g_lkCloseAt = 0;
static bool g_lkShown = false, g_lkClosing = false, g_lkAnim = false, g_lkRunning = false;
static double g_lkLast = 0;

static void LkHideNow() {
    g_pop.typing = false;
    if (g_popHwnd) {
        LONG_PTR ex = GetWindowLongPtrW(g_popHwnd, GWL_EXSTYLE);
        if (!(ex & WS_EX_NOACTIVATE)) SetWindowLongPtrW(g_popHwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
    }
    g_lkClosing = g_lkAnim = g_lkRunning = false;
    g_lkShown = false;
    g_lkAlpha = 0;
    if (g_popHwnd) {
        ShowWindow(g_popHwnd, SW_HIDE);
        RsClickThrough(g_popHwnd, false);
    }
    g_lkContent.reset();
}

static void LookupClose(const wchar_t* why = L"", bool now = false) {
    (void)why;
    if (g_lookupVisible) {
        g_lookupVisible = false;
        if (g_hookThreadId) PostThreadMessageW(g_hookThreadId, WM_RS_LOOKUP_MHOOK, 0, 0);
    }
    g_lookupGen++;  // workers stop, late results are dropped
    if (g_popFgHook) {
        UnhookWinEvent(g_popFgHook);
        g_popFgHook = nullptr;
    }
    if (g_lkShown && !now && g_settings.animate && g_lkContent && g_popHwnd) {
        if (!g_lkClosing) {
            g_lkClosing = true;
            g_lkFrom = g_lkAlpha;
            g_lkCloseAt = RsTickMs();
            g_lkAnim = true;
            RsClickThrough(g_popHwnd, true);  // a fading popover takes no clicks
            RsKick();
        }
    } else {
        LkHideNow();
    }
    g_pop.thumb.reset();
    g_pop.senses.clear();
}

static void CALLBACK LkForegroundProc(HWINEVENTHOOK, DWORD, HWND fg, LONG, LONG, DWORD,
                                      DWORD) {
    if (fg && fg == g_popHwnd) return;  // typing a follow-up
    if (g_lookupVisible && GetTickCount64() - g_popShownAt > 200) {
        LookupClose(L"app switch");
    }
}

// The look of the other mods (top bar, island, panels): Start's theme. Black
// at 77% with no blur, #1F1F1F tiles for cards, white text with secondary text
// at lower alpha, a faint white hairline, Segoe UI Variable Text, 14 px panels.
static const gp::Color kLkSurface(0xC4, 0, 0, 0);
static const gp::Color kLkTile(0xFF, 0x1F, 0x1F, 0x1F);
static const gp::Color kLkHairline(26, 255, 255, 255);
static const gp::Color kLkFg(255, 255, 255, 255);
static const gp::Color kLkMuted(153, 228, 228, 228);
static const gp::Color kLkFaint(110, 228, 228, 228);

static const wchar_t* LkFamily(bool semibold) {
    static std::wstring regular, semi;
    if (regular.empty()) {
        auto has = [](const wchar_t* name) {
            gp::FontFamily f(name);
            return f.GetLastStatus() == gp::Ok && f.IsAvailable();
        };
        regular = has(L"Segoe UI Variable Text") ? L"Segoe UI Variable Text" : L"Segoe UI";
        semi = has(L"Segoe UI Variable Text Semibold") ? L"Segoe UI Variable Text Semibold"
                                                       : L"Segoe UI Semibold";
    }
    return semibold ? semi.c_str() : regular.c_str();
}

static gp::Font* LkFont(const std::wstring& text, float px, int style, bool semibold = false) {
    const wchar_t* fam = LkHasDevanagari(text) ? L"Nirmala UI" : LkFamily(semibold);
    return new gp::Font(fam, px, style, gp::UnitPixel);
}

// How much the popover keeps when space runs short: 0 everything, 1 fewer
// senses and shorter Wikipedia text, 2 the minimum. The local model's
// section is always kept.
struct LkLevel {
    int perPos, total, wikiLines, aiLines;
    bool examples, syns;
};
static const LkLevel kLkLevels[] = {
    {2, 5, 6, 6, true, true},
    {1, 3, 4, 5, true, false},
    {1, 2, 3, 4, false, false},
};

// Cards: 0 dictionary, 1 Wikipedia, 2 and 3 the local model, 4 the follow-up chat.
static float g_lkCardTop[6], g_lkCardBottom[6];  // from the measuring pass

// Lays the popover out, and draws it when `draw`. Returns the content height.
static float LkLayout(gp::Graphics& g, bool draw, float W, float H, int level) {
    const LkLevel& L = kLkLevels[level];
    const float s = g_pop.scale;
    const float outer = 10 * s;       // surface edge to card
    const float pad = 12 * s;         // card edge to text
    const float x0 = outer + pad;
    const float cw = W - 2 * x0;
    float y = 14 * s;
    (void)H;  // the surface itself is drawn per frame by LkCompose

    gp::StringFormat fmt(gp::StringFormat::GenericTypographic());
    fmt.SetFormatFlags(fmt.GetFormatFlags() | gp::StringFormatFlagsLineLimit);
    fmt.SetTrimming(gp::StringTrimmingEllipsisWord);

    auto text = [&](const std::wstring& t, gp::Font* f, const gp::Color& c, float x,
                    float w, int maxLines) -> float {
        if (t.empty()) {
            delete f;
            return 0;
        }
        float lh = f->GetHeight(&g);
        gp::RectF lay(x, y, w, maxLines > 0 ? lh * maxLines + 0.5f : 100000.f);
        gp::RectF box;
        g.MeasureString(t.c_str(), (INT)t.size(), f, lay, &fmt, &box);
        float h = std::min(box.Height, lay.Height);
        if (draw) {
            gp::SolidBrush br(c);
            gp::RectF dr(x, y, w, h + 1);
            g.DrawString(t.c_str(), (INT)t.size(), f, dr, &fmt, &br);
        }
        delete f;
        return h;
    };
    auto cardBegin = [&](int i) {
        y += 8 * s;
        if (draw && g_lkCardBottom[i] > g_lkCardTop[i]) {
            // Snapped to device pixels: no half-pixel blurry card edges.
            float l = std::round(outer), t = std::round(g_lkCardTop[i]);
            float r = std::round(W - outer), b = std::round(g_lkCardBottom[i]);
            gp::GraphicsPath path;
            AddRoundRect(path, gp::RectF(l, t, r - l, b - t), std::round(10 * s));
            gp::SolidBrush tile(kLkTile);
            g.FillPath(&tile, &path);
        }
        if (!draw) g_lkCardTop[i] = y;
        y += pad - 1 * s;
    };
    auto cardEnd = [&](int i) {
        y += pad;
        if (!draw) g_lkCardBottom[i] = y;
    };
    auto label = [&](const wchar_t* t) {
        y += text(t, LkFont(t, 11 * s, gp::FontStyleRegular, true), kLkMuted, x0, cw, 1) +
             6 * s;
    };

    // The follow-up chat: the turns so far in one card, then the question field.
    auto chatSection = [&]() {
        g_pop.inputHit = {};
        if (!g_pop.chatReady) return;
        static const int kReplyLines[] = {12, 8, 6};
        size_t from = g_pop.chat.size() > 6 ? g_pop.chat.size() - 6 : 0;
        if (from < g_pop.chat.size()) {
            cardBegin(4);
            for (size_t i = from; i < g_pop.chat.size(); i++) {
                const LkTurn& t = g_pop.chat[i];
                if (i > from) y += 8 * s;
                if (t.user) {
                    y += text(t.text, LkFont(t.text, 13 * s, gp::FontStyleRegular, true), kLkMuted,
                              x0, cw, 3);
                } else {
                    const bool waiting = t.text.empty();
                    std::wstring r = waiting ? std::wstring(L"Thinking\x2026") : t.text;
                    y += text(r, LkFont(r, 13.5f * s, gp::FontStyleRegular),
                              waiting ? kLkMuted : kLkFg, x0, cw, kReplyLines[level]);
                }
            }
            cardEnd(4);
        }
        y += 8 * s;
        const float ipad = 9 * s;
        const bool empty = g_pop.input.empty();
        std::wstring shown = g_pop.typing ? g_pop.input + L"|"
                             : empty      ? std::wstring(L"Ask a follow-up\x2026")
                                          : g_pop.input;
        gp::Font* f = LkFont(shown, 13.5f * s, gp::FontStyleRegular);
        const float lh = f->GetHeight(&g);
        auto measure = [&](const std::wstring& t) {
            gp::RectF lay(0, 0, cw, 100000.f), box;
            g.MeasureString(t.c_str(), (INT)t.size(), f, lay, &fmt, &box);
            return box.Height;
        };
        // A long question keeps its end (where the caret is) in view: at most three lines.
        for (int guard = 0; guard < 400 && shown.size() > 12 && measure(shown) > lh * 3 + 1; guard++) {
            shown = L"\x2026" + shown.substr(std::min<size_t>(shown.size(), 7));
        }
        const float th = std::clamp(measure(shown), lh, lh * 3);
        const float ph = std::round(th + 2 * ipad);
        gp::RectF pill(std::round(outer), std::round(y), std::round(W - 2 * outer), ph);
        if (draw) {
            gp::GraphicsPath path;
            AddRoundRect(path, pill, std::round(std::min(ph / 2, 17 * s)));
            gp::SolidBrush tile(kLkTile);
            g.FillPath(&tile, &path);
            gp::Pen pen(g_pop.typing ? gp::Color(90, 255, 255, 255) : kLkHairline, 1);
            g.DrawPath(&pen, &path);
            gp::SolidBrush br(g_pop.typing || !empty ? kLkFg : kLkFaint);
            gp::RectF dr(x0, std::round(y + ipad), cw, th + 1);
            g.DrawString(shown.c_str(), (INT)shown.size(), f, dr, &fmt, &br);
        }
        delete f;
        g_pop.inputHit = {(LONG)pill.X, (LONG)pill.Y, (LONG)(pill.X + pill.Width),
                          (LONG)(pill.Y + pill.Height)};
        y += ph;
    };

    // A picture: the picture itself, then what the vision model sees in it.
    if (g_pop.mode == LkMode::Image) {
        y += 2 * s;
        if (g_pop.picture) {
            float pw = (float)g_pop.picture->GetWidth(), ph = (float)g_pop.picture->GetHeight();
            float maxW = W - 2 * outer, maxH = 200 * s;
            float k = std::min(maxW / pw, maxH / ph);
            float dw = std::round(pw * k), dh = std::round(ph * k);
            gp::RectF r(std::round((W - dw) / 2), std::round(y), dw, dh);
            if (draw) {
                gp::GraphicsPath path;
                AddRoundRect(path, r, std::round(10 * s));
                gp::TextureBrush tb(g_pop.picture.get());
                gp::Matrix m;
                m.Translate(r.X, r.Y);
                m.Scale(dw / pw, dh / ph);
                tb.SetTransform(&m);
                g.FillPath(&tb, &path);
            }
            y += dh;
        }
        if (!g_pop.ocrText.empty()) {
            cardBegin(1);
            label(L"Text in picture \x00B7 OCRia");
            const std::wstring& o = g_pop.ocrText;
            y += text(o, LkFont(o, 13 * s, gp::FontStyleRegular), kLkFg, x0, cw, 6);
            cardEnd(1);
        }
        cardBegin(2);
        label(g_pop.ocrText.empty() ? L"What it shows \x00B7 local model"
                                    : L"Explanation \x00B7 local model");
        const std::wstring& t = g_pop.aiText;
        y += text(t, LkFont(t, 13.5f * s, gp::FontStyleRegular),
                  g_pop.ai == LkState::Pending ? kLkMuted : kLkFg, x0, cw, L.aiLines + 4);
        cardEnd(2);
        chatSection();
        return y + outer;
    }

    // Header: the word, on the surface itself (a phrase smaller, on more lines).
    const bool phrase = g_pop.mode == LkMode::Phrase;
    y += text(g_pop.word, LkFont(g_pop.word, (phrase ? 15 : 20) * s, gp::FontStyleRegular, true),
              kLkFg, outer + 4 * s, W - 2 * outer - 8 * s, phrase ? 3 : 2) +
         2 * s;

    // Dictionary (English words only).
    if (g_pop.mode == LkMode::Word) {
        cardBegin(0);
        label(L"Dictionary");
        if (g_pop.dict == LkState::Pending) {
            y += text(L"Looking up\x2026", LkFont(L"", 13 * s, gp::FontStyleRegular), kLkMuted,
                      x0, cw, 1);
        } else if (g_pop.senses.empty()) {
            y += text(L"No entry in the dictionary.", LkFont(L"", 13 * s, gp::FontStyleRegular),
                      kLkMuted, x0, cw, 1);
        } else {
            std::wstring lastHead;
            int shown = 0, perPos = 0;
            std::wstring lw = g_pop.word;
            for (auto& c : lw) c = towlower(c);
            for (const auto& sn : g_pop.senses) {
                std::wstring head = sn.lemma != lw ? sn.lemma + L"  \x00B7  " + sn.pos : sn.pos;
                if (head != lastHead) {
                    if (shown >= L.total) break;
                    if (!lastHead.empty()) y += 6 * s;
                    y += text(head, LkFont(head, 12.5f * s, gp::FontStyleItalic), kLkMuted, x0, cw,
                              1) +
                         3 * s;
                    lastHead = head;
                    perPos = 0;
                }
                if (perPos >= L.perPos || shown >= L.total) continue;
                perPos++;
                shown++;
                std::wstring num = std::to_wstring(perPos);
                float ind = 16 * s;
                text(num, LkFont(num, 13.5f * s, gp::FontStyleRegular), kLkMuted, x0, ind, 1);
                y += text(sn.def, LkFont(sn.def, 13.5f * s, gp::FontStyleRegular), kLkFg, x0 + ind,
                          cw - ind, 3) +
                     2 * s;
                if (L.examples && !sn.example.empty()) {
                    std::wstring ex = L"\x201C" + sn.example + L"\x201D";
                    y += text(ex, LkFont(ex, 12.5f * s, gp::FontStyleItalic), kLkMuted, x0 + ind,
                              cw - ind, 2) +
                         2 * s;
                }
                if (L.syns && perPos == 1 && !sn.syns.empty()) {
                    std::wstring sy = L"Synonyms: " + sn.syns;
                    y += text(sy, LkFont(sy, 12 * s, gp::FontStyleRegular), kLkFaint, x0 + ind,
                              cw - ind, 1) +
                         2 * s;
                }
                y += 3 * s;
            }
            y -= 3 * s;
        }
        cardEnd(0);
    }

    // Wikipedia (the whole card opens the article).
    g_pop.wikiHit = {};
    if (g_pop.wiki != LkState::None) {
        cardBegin(1);
        float top = y;
        label(L"Wikipedia");
        if (g_pop.wiki == LkState::Pending) {
            y += text(L"Searching\x2026", LkFont(L"", 13 * s, gp::FontStyleRegular), kLkMuted, x0,
                      cw, 1);
        } else {
            float th = g_pop.thumb ? 60 * s : 0;
            float tw = g_pop.thumb ? cw - th - 12 * s : cw;
            float ty = y;
            y += text(g_pop.wikiTitle,
                      LkFont(g_pop.wikiTitle, 14.5f * s, gp::FontStyleRegular, true), kLkFg, x0,
                      tw, 2) +
                 3 * s;
            y += text(g_pop.wikiText, LkFont(g_pop.wikiText, 13 * s, gp::FontStyleRegular),
                      kLkMuted, x0, tw, L.wikiLines);
            if (g_pop.thumb) {
                gp::RectF r(std::round(W - x0 - th), std::round(ty), std::round(th), std::round(th));
                if (draw) {
                    gp::GraphicsPath path;
                    AddRoundRect(path, r, 8 * s);
                    gp::TextureBrush tb(g_pop.thumb.get());
                    gp::Matrix m;
                    m.Translate(r.X, r.Y);
                    m.Scale(th / g_pop.thumb->GetWidth(), th / g_pop.thumb->GetHeight());
                    tb.SetTransform(&m);
                    g.FillPath(&tb, &path);
                }
                y = std::max(y, ty + th);
            }
            g_pop.wikiHit = {(LONG)outer, (LONG)(top - pad), (LONG)(W - outer), (LONG)(y + pad)};
        }
        cardEnd(1);
    }

    // The local model: one card while it works, then one or two with its answer.
    const bool hasContext = LkHasContext(g_pop.word, g_pop.context);
    const wchar_t* kNoteLabel = hasContext ? L"In this sentence \x00B7 local model"
                                           : L"Meaning \x00B7 local model";
    auto aiCard = [&](int i, const wchar_t* lbl, const std::wstring& t, bool done, int lines) {
        cardBegin(i);
        label(lbl);
        y += text(t, LkFont(t, 13.5f * s, gp::FontStyleRegular), done ? kLkFg : kLkMuted, x0, cw,
                  lines);
        cardEnd(i);
    };
    if (g_pop.ai != LkState::Done) {
        const wchar_t* lbl = g_pop.mode == LkMode::Word     ? kNoteLabel
                             : g_pop.mode == LkMode::Native ? L"Meaning \x00B7 local model"
                                                            : L"Explanation \x00B7 local model";
        aiCard(2, lbl, g_pop.aiText, false, L.aiLines);
    } else if (g_pop.mode == LkMode::Word) {
        aiCard(2, kNoteLabel, g_pop.aiText, true, L.aiLines);
    } else if (g_pop.mode == LkMode::Native) {
        int i = 2;
        if (!g_pop.aiMeaning.empty()) {
            aiCard(i++, L"Meaning \x00B7 local model", g_pop.aiMeaning, true, 3);
        }
        if (!g_pop.aiText.empty() && hasContext) {
            aiCard(i++, L"In this sentence \x00B7 local model", g_pop.aiText, true, L.aiLines);
        }
    } else {
        int i = 2;
        if (!g_pop.aiTranslation.empty()) {
            aiCard(i++, L"Translation \x00B7 local model", g_pop.aiTranslation, true,
                   L.aiLines * 2);
        }
        if (!g_pop.aiMeaning.empty()) {
            aiCard(i++, L"Explanation \x00B7 local model", g_pop.aiMeaning, true, L.aiLines * 2);
        }
    }
    chatSection();

    return y + outer;
}

static void LkFreeSurface() {
    if (g_popMem) {
        SelectObject(g_popMem, g_popOld);
        DeleteDC(g_popMem);
        g_popMem = nullptr;
    }
    if (g_popDib) {
        DeleteObject(g_popDib);
        g_popDib = nullptr;
    }
}

// msedge.exe from App Paths (64-bit view first: this process may be 32-bit),
// else the usual install folders. Empty if Edge isn't there.
static std::wstring LkEdgePath() {
    const REGSAM views[] = {KEY_WOW64_64KEY, KEY_WOW64_32KEY};
    const HKEY hives[] = {HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER};
    for (HKEY hive : hives) {
        for (REGSAM v : views) {
            HKEY k;
            if (RegOpenKeyExW(hive,
                              L"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\msedge.exe",
                              0, KEY_READ | v, &k) != ERROR_SUCCESS) {
                continue;
            }
            wchar_t buf[MAX_PATH * 2] = {};
            DWORD sz = sizeof(buf) - sizeof(wchar_t), type = 0;
            LONG r = RegQueryValueExW(k, nullptr, nullptr, &type, (BYTE*)buf, &sz);
            RegCloseKey(k);
            if (r != ERROR_SUCCESS || (type != REG_SZ && type != REG_EXPAND_SZ)) continue;
            std::wstring p = buf;
            if (p.size() > 1 && p.front() == L'"') p = p.substr(1, p.find(L'"', 1) - 1);
            wchar_t ex[MAX_PATH * 2];
            if (ExpandEnvironmentStringsW(p.c_str(), ex, ARRAYSIZE(ex))) p = ex;
            if (GetFileAttributesW(p.c_str()) != INVALID_FILE_ATTRIBUTES) return p;
        }
    }
    const wchar_t* guesses[] = {
        L"%ProgramFiles(x86)%\\Microsoft\\Edge\\Application\\msedge.exe",
        L"%ProgramW6432%\\Microsoft\\Edge\\Application\\msedge.exe",
    };
    for (const wchar_t* gs : guesses) {
        wchar_t ex[MAX_PATH * 2];
        if (ExpandEnvironmentStringsW(gs, ex, ARRAYSIZE(ex)) &&
            GetFileAttributesW(ex) != INVALID_FILE_ATTRIBUTES) {
            return ex;
        }
    }
    return {};
}

// Opens a Wikipedia article in a compact Edge app window where the popover
// was (no tabs or toolbar), or in the default browser without Edge.
static void LkOpenArticle(const std::wstring& url, RECT pop, float scale) {
    // Only a plain https link: it goes on a command line inside quotes.
    if (url.rfind(L"https://", 0) != 0 || url.find_first_of(L"\" \t\r\n") != std::wstring::npos) {
        LkLog(L"not opening odd link");
        return;
    }
    std::wstring edge = LkEdgePath();
    if (!edge.empty()) {
        if (scale <= 0) scale = 1;
        MONITORINFO mi{sizeof(mi)};
        GetMonitorInfoW(MonitorFromRect(&pop, MONITOR_DEFAULTTONEAREST), &mi);
        const RECT& wa = mi.rcWork;
        int w = (int)std::lround(480 * scale), h = (int)std::lround(680 * scale);
        w = std::min(w, (int)(wa.right - wa.left));
        h = std::min(h, (int)(wa.bottom - wa.top));
        int x = std::clamp((int)pop.left, (int)wa.left, std::max((int)wa.left, (int)wa.right - w));
        int y = std::clamp((int)pop.top, (int)wa.top, std::max((int)wa.top, (int)wa.bottom - h));
        // Chromium reads these switches in DIPs.
        wchar_t args[2400];
        _snwprintf(args, ARRAYSIZE(args) - 1, L"--app=\"%s\" --window-size=%d,%d --window-position=%d,%d",
                   url.c_str(), (int)std::lround(w / scale), (int)std::lround(h / scale),
                   (int)std::lround(x / scale), (int)std::lround(y / scale));
        args[ARRAYSIZE(args) - 1] = 0;
        if ((INT_PTR)ShellExecuteW(nullptr, L"open", edge.c_str(), args, nullptr, SW_SHOWNORMAL) > 32) {
            return;
        }
        LkLog(L"Edge app window failed (%u), using the default browser", GetLastError());
    }
    ShellExecuteW(nullptr, L"open", url.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
}

static void LkRender(bool firstShow);

// The whole conversation as an /api/chat request: what was looked up and the first
// answer, then the follow-ups.
static std::string LkChatBody() {
    const bool img = g_pop.mode == LkMode::Image;
    const bool ctx = LkHasContext(g_pop.word, g_pop.context);
    std::wstring first;
    const bool ocr = img && !g_pop.ocrText.empty();
    if (ocr) {
        first = L"Here is text that OCR read from a picture on my screen (it may contain small mistakes):\n\"" +
                g_pop.ocrText + L"\"\nWhat is it, and what does it say?";
    } else if (img) {
        first = L"Here is a picture from my screen. What does it show?";
    } else if (g_pop.mode == LkMode::Word) {
        first = L"What does \"" + g_pop.word + L"\" mean";
        if (ctx) first += L" in this sentence: \"" + g_pop.context + L"\"";
        first += L"?";
    } else {
        first = L"Explain this text: \"" + g_pop.word + L"\"";
        if (ctx && g_pop.context.size() > g_pop.word.size() + 20) {
            first += L"\nIt comes from this passage: \"" + g_pop.context + L"\"";
        }
    }
    std::wstring answer;
    if (g_pop.mode == LkMode::Word) {
        int n = 0;
        for (const auto& sn : g_pop.senses) {
            if (n++ >= 3) break;
            answer += L"Dictionary (" + sn.pos + L"): " + sn.def + L"\n";
        }
    }
    for (const std::wstring* t : {&g_pop.aiTranslation, &g_pop.aiMeaning, &g_pop.aiText}) {
        if (t->empty()) continue;
        if (!answer.empty() && answer.back() != L'\n') answer += L"\n";
        answer += *t;
    }
    const std::wstring sys =
        L"You are a helpful assistant (Qwen, running locally on this PC). The user looked something "
        L"up on their screen; the first exchange below shows what. Answer their follow-up questions "
        L"in plain English, briefly (one to four sentences unless they ask for more). If a question "
        L"is not about what they looked up, just answer it normally. No preamble.";
    auto msgJson = [](const char* role, const std::wstring& content) {
        return std::string("{\"role\":\"") + role + "\",\"content\":\"" + LkJsonEscape(content) +
               "\"}";
    };
    std::string msgs = msgJson("system", sys) + ",";
    std::string u = msgJson("user", first);
    if (img && !ocr && !g_pop.jpeg.empty()) {
        u.pop_back();
        u += ",\"images\":[\"" + LkBase64(g_pop.jpeg) + "\"]}";
    }
    msgs += u + "," + msgJson("assistant", answer);
    for (const LkTurn& t : g_pop.chat) {
        if (!t.user && t.text.empty()) continue;  // the reply being asked for
        msgs += "," + msgJson(t.user ? "user" : "assistant", t.text);
    }
    return std::string("{\"model\":\"") + (ocr ? kLookupModel : kLookupVisionModel) +
           "\",\"messages\":[" + msgs + "],\"stream\":true,\"think\":false,\"keep_alive\":" +
           kLookupKeepAlive +
           ",\"options\":{\"num_thread\":8,\"num_ctx\":4096,\"num_predict\":320,"
           "\"temperature\":0.5}}";
}

static void LkChatSend() {
    std::wstring q = LkCollapseSpace(g_pop.input);
    if (q.empty() || g_pop.chatBusy || !g_lookupVisible) return;
    g_pop.chat.push_back({true, q});
    g_pop.chat.push_back({false, L""});
    g_pop.chatBusy = true;
    g_pop.input.clear();
    auto* job = new LkJob{g_pop.gen, g_lookupPt};
    job->mode = g_pop.mode;
    job->body = LkChatBody();
    LkLog(L"lookup %u: follow-up (%u chars)", g_pop.gen, (unsigned)q.size());
    if (!LkStartThread(LkChatThread, job)) {
        g_pop.chatBusy = false;
        g_pop.chat.back().text = L"Couldn't ask the local model.";
    }
    LkRender(false);
}

// The popover is never activated by clicks, except on the question field: then it
// takes the keyboard until it closes or loses it.
static void LkStartTyping(HWND h) {
    LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    if (ex & WS_EX_NOACTIVATE) SetWindowLongPtrW(h, GWL_EXSTYLE, ex & ~WS_EX_NOACTIVATE);
    SetForegroundWindow(h);
    SetFocus(h);
    if (!g_pop.typing) {
        g_pop.typing = true;
        LkRender(false);
    }
}

static void LkPasteInto(HWND h) {
    if (!OpenClipboard(h)) return;
    if (HANDLE d = GetClipboardData(CF_UNICODETEXT)) {
        if (auto* t = static_cast<const wchar_t*>(GlobalLock(d))) {
            std::wstring w = t;
            GlobalUnlock(d);
            for (auto& c : w) {
                if (c == L'\r' || c == L'\n' || c == L'\t') c = L' ';
            }
            g_pop.input += w.substr(0, 2000 - std::min<size_t>(2000, g_pop.input.size()));
        }
    }
    CloseClipboard();
}

static LRESULT CALLBACK LkPopProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
        case WM_MOUSEACTIVATE: {
            POINT p;
            GetCursorPos(&p);
            ScreenToClient(h, &p);
            return PtInRect(&g_pop.inputHit, p) || g_pop.typing ? MA_ACTIVATE : MA_NOACTIVATE;
        }
        case WM_LBUTTONDOWN: {
            POINT p{(short)LOWORD(lp), (short)HIWORD(lp)};
            if (g_lookupVisible && !g_lkClosing && PtInRect(&g_pop.inputHit, p)) LkStartTyping(h);
            return 0;
        }
        case WM_KILLFOCUS:
            if (g_pop.typing) {
                g_pop.typing = false;
                if (g_lookupVisible && !g_lkClosing) LkRender(false);
            }
            return 0;
        case WM_CHAR: {
            if (!g_pop.typing || !g_lookupVisible || g_lkClosing) return 0;
            wchar_t c = (wchar_t)wp;
            if (c == L'\r') {
                LkChatSend();
                return 0;
            }
            if (c == 27) {
                LookupClose(L"esc");
                return 0;
            }
            if (c == 8) {
                if (!g_pop.input.empty()) g_pop.input.pop_back();
            } else if (c == 0x7F) {  // Ctrl+Backspace: the last word
                while (!g_pop.input.empty() && g_pop.input.back() == L' ') g_pop.input.pop_back();
                while (!g_pop.input.empty() && g_pop.input.back() != L' ') g_pop.input.pop_back();
            } else if (c == 0x16) {  // Ctrl+V
                LkPasteInto(h);
            } else if (c >= 32 && g_pop.input.size() < 2000) {
                g_pop.input += c;
            } else {
                return 0;
            }
            LkRender(false);
            return 0;
        }
        case WM_NCHITTEST:
            return HTCLIENT;
        case WM_SETCURSOR: {
            POINT p;
            GetCursorPos(&p);
            ScreenToClient(h, &p);
            SetCursor(LoadCursorW(nullptr, PtInRect(&g_pop.inputHit, p) ? IDC_IBEAM
                                           : PtInRect(&g_pop.wikiHit, p) && !g_pop.wikiUrl.empty()
                                               ? IDC_HAND
                                               : IDC_ARROW));
            return TRUE;
        }
        case WM_LBUTTONUP: {
            POINT p{(short)LOWORD(lp), (short)HIWORD(lp)};
            if (g_lookupVisible && !g_lkClosing && PtInRect(&g_pop.wikiHit, p) &&
                !g_pop.wikiUrl.empty()) {
                std::wstring url = g_pop.wikiUrl;
                RECT pop{g_popL, g_popT, g_popR, g_popB};
                float scale = g_pop.scale;
                LookupClose(L"opened Wikipedia");
                LkOpenArticle(url, pop, scale);
            }
            return 0;
        }
    }
    return DefWindowProcW(h, msg, wp, lp);
}

static bool LkEnsureWindow() {
    if (g_popHwnd) return true;
    LkDpiScope dpi;
    WNDCLASSEXW wc{sizeof(wc)};
    wc.lpfnWndProc = LkPopProc;
    wc.hInstance = g_hInst;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = kLookupClassName;
    RegisterClassExW(&wc);
    // Layered and drawn by us with per-pixel alpha, like the bar's panels.
    g_popHwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                                kLookupClassName, L"Lookup", WS_POPUP, 0, 0, 1, 1,
                                nullptr, nullptr, g_hInst, nullptr);
    return g_popHwnd != nullptr;
}

// The window's DIB, kept while its size fits (it only ever grows).
static void* g_popBits = nullptr;

static bool LkEnsureDib(int W, int H) {
    if (g_popDib && g_popW == W && g_popH >= H) return true;
    LkFreeSurface();
    BITMAPINFO bi{};
    bi.bmiHeader.biSize = sizeof(bi.bmiHeader);
    bi.bmiHeader.biWidth = W;
    bi.bmiHeader.biHeight = -H;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    HDC screen = GetDC(nullptr);
    g_popDib = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &g_popBits, nullptr, 0);
    if (g_popDib) {
        g_popMem = CreateCompatibleDC(screen);
        g_popOld = SelectObject(g_popMem, g_popDib);
        g_popW = W;
        g_popH = H;
    }
    ReleaseDC(nullptr, screen);
    return g_popDib != nullptr;
}

// Draws one frame: surface at the current height, content clipped to it,
// scaled 0.97 -> 1 about the edge next to the word, at the current opacity.
// Returns true while anything still moves.
static bool LkCompose() {
    if (!g_popHwnd || !g_lkContent || g_lkW <= 0) return false;
    LkDpiScope dpi;
    const float s = g_pop.scale;
    const bool anim = g_settings.animate;
    const double now = RsNow();
    const float dt = g_lkRunning ? (float)std::clamp(now - g_lkLast, 0.0, 0.032) : 0.f;
    g_lkLast = now;

    bool moving = false;
    float p;  // openness, for the scale
    if (g_lkClosing) {
        float t = anim ? AnimMs(g_lkCloseAt) / kRsCloseMs : 1.f;
        if (t >= 1.f) {
            LkHideNow();
            return false;
        }
        p = g_lkFrom * (1.f - RsCloseCurve(t));
        g_lkAlpha = p;
        moving = true;
    } else {
        float ms = AnimMs(g_lkOpenAt);
        p = g_lkFrom + (1.f - g_lkFrom) * RsOpenCurve(ms / kRsOpenMs);
        g_lkAlpha = g_lkFrom + (1.f - g_lkFrom) * RsFadeCurve(ms / kRsFadeInMs);
        moving = ms < kRsOpenMs;
    }
    if (anim) {
        moving |= RsStep(g_lkH, g_lkHv, g_lkHt, dt, kRsMoveK, kRsMoveC, 0.5f);
    } else {
        g_lkH = g_lkHt;
        g_lkHv = 0;
    }

    const int W = g_lkW;
    const int H = std::max(1, (int)std::lround(g_lkH));
    const int contentH = (int)g_lkContent->GetHeight();
    if (!LkEnsureDib(W, std::max(H, contentH))) return false;

    MONITORINFO mi{sizeof(mi)};
    GetMonitorInfoW(MonitorFromRect(&g_pop.anchor, MONITOR_DEFAULTTONEAREST), &mi);
    const RECT& wa = mi.rcWork;
    const int gap = (int)std::lround(8 * s);
    int y = g_pop.above ? g_pop.anchor.top - gap - H : g_pop.anchor.bottom + gap;
    y = std::clamp(y, (int)wa.top + gap, std::max((int)wa.top + gap, (int)wa.bottom - gap - H));
    const int x = g_lkX;
    g_popL = x, g_popT = y, g_popR = x + W, g_popB = y + H;

    {
        gp::Bitmap surf(W, g_popH, W * 4, PixelFormat32bppPARGB, (BYTE*)g_popBits);
        gp::Graphics g(&surf);
        g.Clear(gp::Color(0, 0, 0, 0));
        g.SetSmoothingMode(gp::SmoothingModeAntiAlias);
        const float sc = 0.97f + 0.03f * Clamp01(p);
        const bool scaled = sc < 0.9995f;
        if (scaled) {
            const float px = W / 2.f, py = g_pop.above ? (float)H : 0.f;
            g.TranslateTransform(px, py);
            g.ScaleTransform(sc, sc);
            g.TranslateTransform(-px, -py);
        }
        gp::GraphicsPath path;
        AddRoundRect(path, gp::RectF(0.5f, 0.5f, W - 1.f, H - 1.f), 14 * s);
        gp::SolidBrush bg(kLkSurface);
        g.FillPath(&bg, &path);
        g.SetClip(&path, gp::CombineModeReplace);
        // At rest the content is copied 1:1 (crisp); scaled, it is filtered.
        g.SetInterpolationMode(scaled ? gp::InterpolationModeBilinear
                                      : gp::InterpolationModeNearestNeighbor);
        g.SetPixelOffsetMode(gp::PixelOffsetModeHalf);
        g.DrawImage(g_lkContent.get(), gp::Rect(0, 0, W, contentH), 0, 0, W, contentH,
                    gp::UnitPixel);
        g.ResetClip();
        g.SetPixelOffsetMode(gp::PixelOffsetModeDefault);
        gp::Pen pen(kLkHairline, 1);
        g.DrawPath(&pen, &path);
    }
    GdiFlush();

    HDC screen = GetDC(nullptr);
    POINT pos{x, y}, src{0, 0};
    SIZE size{W, H};
    BLENDFUNCTION bf{AC_SRC_OVER, 0, (BYTE)std::lround(255 * Clamp01(g_lkAlpha)), AC_SRC_ALPHA};
    UpdateLayeredWindow(g_popHwnd, screen, &pos, &size, g_popMem, &src, 0, &bf, ULW_ALPHA);
    ReleaseDC(nullptr, screen);
    return moving;
}

// Redraws the popover's content; the height change animates.
static void LkRender(bool firstShow) {
    if (!LkEnsureWindow()) return;
    LkDpiScope dpi;
    const float s = g_pop.scale;
    const int W = (int)std::lround(372 * s);

    // The side of the word with more room, chosen once per lookup so the
    // popover doesn't jump while results arrive.
    MONITORINFO mi{sizeof(mi)};
    GetMonitorInfoW(MonitorFromRect(&g_pop.anchor, MONITOR_DEFAULTTONEAREST), &mi);
    const RECT& wa = mi.rcWork;
    const int gap = (int)std::lround(8 * s);
    const int below = wa.bottom - gap - (g_pop.anchor.bottom + gap);
    const int aboveRoom = (g_pop.anchor.top - gap) - (wa.top + gap);
    if (firstShow) g_pop.above = below < (int)std::lround(460 * s) && aboveRoom > below;
    const int maxH = std::min((int)std::lround(680 * s), std::max(g_pop.above ? aboveRoom : below,
                                                                   (int)std::lround(160 * s)));

    float h = 0;
    int level = 0;
    {
        gp::Bitmap probe(1, 1, PixelFormat32bppPARGB);
        gp::Graphics g(&probe);
        g.SetTextRenderingHint(gp::TextRenderingHintAntiAlias);
        for (level = 0; level < 3; level++) {
            h = LkLayout(g, false, (float)W, 0, level);
            if (h <= maxH) break;
        }
        if (level == 3) level = 2;
    }
    // Still too tall at the smallest level: rather than cut the last card
    // off, let it grow over the word, up to the work area.
    const int H = std::min((int)std::ceil(h),
                           std::max(maxH, (int)(wa.bottom - wa.top) - 2 * gap));

    // The content (no surface) at its full height; frames compose it.
    auto content = std::make_unique<gp::Bitmap>(W, std::max(1, H), PixelFormat32bppPARGB);
    if (!content || content->GetLastStatus() != gp::Ok) return;
    {
        gp::Graphics g(content.get());
        g.Clear(gp::Color(0, 0, 0, 0));
        g.SetSmoothingMode(gp::SmoothingModeAntiAlias);
        g.SetTextRenderingHint(gp::TextRenderingHintAntiAlias);
        g.SetInterpolationMode(gp::InterpolationModeHighQualityBicubic);
        LkLayout(g, true, (float)W, (float)H, level);
    }
    g_lkContent = std::move(content);
    g_lkW = W;
    int x = g_pop.anchor.left - (int)std::lround(22 * s);
    g_lkX = std::clamp(x, (int)wa.left + gap, std::max((int)wa.left + gap, (int)wa.right - gap - W));
    g_lkHt = (float)H;

    const bool wasShown = g_lkShown;
    if (firstShow) {
        // A new word opens at its own size; only later results animate the height.
        // Reopened while the old one fades out: continue from its opacity.
        g_lkFrom = wasShown && g_settings.animate ? g_lkAlpha : 0.f;
        g_lkH = (float)H;
        g_lkHv = 0;
        g_lkClosing = false;
        g_lkOpenAt = RsTickMs();
        RsClickThrough(g_popHwnd, false);
    }
    g_lkRunning = g_lkRunning && g_lkAnim;  // dt is 0 on the first frame after a rest
    g_lkAnim = true;
    g_lkAnim = LkCompose();  // drawn before it is shown: no first-frame flash
    g_lkRunning = g_lkAnim;
    if (g_lkAnim) RsKick();
    if (firstShow || !wasShown) {
        SetWindowPos(g_popHwnd, HWND_TOPMOST, 0, 0, 0, 0,
                     SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER);
        g_lkShown = true;
    }
}

// One frame of the popover's motion, from the switcher's frame pump.
static bool LkAnimFrame() {
    if (!g_lkAnim) return false;
    g_lkAnim = LkCompose();
    g_lkRunning = g_lkAnim;
    return g_lkAnim;
}

static std::unique_ptr<gp::Bitmap> LkDecodeThumb(const std::string& bytes, int px) {
    if (bytes.empty()) return nullptr;
    IStream* st = SHCreateMemStream((const BYTE*)bytes.data(), (UINT)bytes.size());
    if (!st) return nullptr;
    std::unique_ptr<gp::Bitmap> out;
    {
        gp::Bitmap src(st);
        if (src.GetLastStatus() == gp::Ok && src.GetWidth() && src.GetHeight()) {
            out = std::make_unique<gp::Bitmap>(px, px, PixelFormat32bppPARGB);
            gp::Graphics g(out.get());
            g.SetInterpolationMode(gp::InterpolationModeHighQualityBicubic);
            float sw = (float)src.GetWidth(), sh = (float)src.GetHeight();
            float side = std::min(sw, sh);  // centre square crop
            g.DrawImage(&src, gp::RectF(0, 0, (float)px, (float)px), (sw - side) / 2,
                        (sh - side) / 4, side, side, gp::UnitPixel);
        }
    }
    st->Release();
    return out;
}

// The captured picture at its own aspect, at most `maxW` x `maxH` px.
static std::unique_ptr<gp::Bitmap> LkDecodeFit(const std::string& bytes, int maxW, int maxH) {
    if (bytes.empty()) return nullptr;
    IStream* st = SHCreateMemStream((const BYTE*)bytes.data(), (UINT)bytes.size());
    if (!st) return nullptr;
    std::unique_ptr<gp::Bitmap> out;
    {
        gp::Bitmap src(st);
        if (src.GetLastStatus() == gp::Ok && src.GetWidth() && src.GetHeight()) {
            float sw = (float)src.GetWidth(), sh = (float)src.GetHeight();
            float k = std::min({1.f, maxW / sw, maxH / sh});
            int w = std::max(1, (int)std::lround(sw * k)), h = std::max(1, (int)std::lround(sh * k));
            out = std::make_unique<gp::Bitmap>(w, h, PixelFormat32bppPARGB);
            gp::Graphics g(out.get());
            g.SetInterpolationMode(gp::InterpolationModeHighQualityBicubic);
            g.SetPixelOffsetMode(gp::PixelOffsetModeHighQuality);
            g.DrawImage(&src, gp::RectF(0, 0, (float)w, (float)h), 0, 0, sw, sh, gp::UnitPixel);
        }
    }
    st->Release();
    return out;
}

static void OnLookupResult(LkMsg* m) {
    std::unique_ptr<LkMsg> own(m);
    if (m->gen != g_lookupGen) return;
    switch (m->kind) {
        case LkKind::NotFound:
            return;
        case LkKind::Word: {
            g_pop.gen = m->gen;
            g_pop.word = m->a;
            g_pop.context = m->b;
            g_pop.anchor = m->rect;
            if (IsRectEmpty(&g_pop.anchor)) {
                g_pop.anchor = {g_lookupPt.x, g_lookupPt.y, g_lookupPt.x + 1, g_lookupPt.y + 12};
            }
            g_pop.scale = GetMonitorScale(MonitorFromRect(&g_pop.anchor, MONITOR_DEFAULTTONEAREST));
            g_pop.dict = LkState::Pending;
            g_pop.senses.clear();
            g_pop.wiki = LkState::Pending;
            g_pop.wikiTitle.clear();
            g_pop.wikiText.clear();
            g_pop.wikiUrl.clear();
            g_pop.thumb.reset();
            g_pop.ai = LkState::Pending;
            g_pop.aiText = L"Thinking\x2026";
            g_pop.aiMeaning.clear();
            g_pop.aiTranslation.clear();
            g_pop.mode = m->mode;
            g_pop.chatReady = g_pop.chatBusy = g_pop.typing = false;
            g_pop.chat.clear();
            g_pop.input.clear();
            g_pop.jpeg = m->mode == LkMode::Image ? m->bytes : std::string();
            g_pop.inputHit = {};
            if (g_pop.mode == LkMode::Phrase) g_pop.wiki = LkState::None;  // not looked up
            g_pop.picture.reset();
            g_pop.ocrText.clear();
            if (g_pop.mode == LkMode::Image) {
                g_pop.wiki = LkState::None;
                g_pop.dict = LkState::None;
                g_pop.aiText = L"Looking at the picture\x2026";
                g_pop.picture = LkDecodeFit(m->bytes, (int)std::lround(352 * g_pop.scale),
                                            (int)std::lround(200 * g_pop.scale));
            }
            LkRender(true);
            g_popShownAt = GetTickCount64();
            if (!g_lookupVisible) {
                g_lookupVisible = true;
                if (g_hookThreadId) PostThreadMessageW(g_hookThreadId, WM_RS_LOOKUP_MHOOK, 1, 0);
            }
            if (!g_popFgHook) {
                g_popFgHook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND,
                                              nullptr, LkForegroundProc, 0, 0,
                                              WINEVENT_OUTOFCONTEXT);
            }
            return;
        }
        case LkKind::Dict:
            g_pop.senses = std::move(m->senses);
            g_pop.dict = LkState::Done;
            break;
        case LkKind::Wiki:
            if (m->ok) {
                g_pop.wiki = LkState::Done;
                g_pop.wikiTitle = m->a;
                g_pop.wikiText = m->b;
                g_pop.wikiUrl = m->c;
                g_pop.thumb = LkDecodeThumb(m->bytes, (int)std::lround(128 * g_pop.scale));
            } else {
                g_pop.wiki = LkState::None;
            }
            break;
        case LkKind::AiStatus:
            if (g_pop.ai == LkState::Pending) g_pop.aiText = m->a;
            break;
        case LkKind::OcrText:  // the picture has text: show it, the explanation follows
            g_pop.ocrText = m->a;
            if (g_pop.ai == LkState::Pending) g_pop.aiText = L"Thinking\x2026";
            break;
        case LkKind::AiPartial:  // the model's text so far
            g_pop.ai = LkState::Done;
            if (g_pop.mode == LkMode::Phrase) {
                g_pop.aiMeaning = m->a;
            } else {
                g_pop.aiText = m->a;
            }
            break;
        case LkKind::Ai:
            g_pop.ai = m->ok ? LkState::Done : LkState::None;
            g_pop.aiText = m->a;
            g_pop.aiMeaning = m->b;
            g_pop.aiTranslation = m->c;
            g_pop.chatReady = m->ok;
            break;
        case LkKind::ChatPartial:
            if (!g_pop.chat.empty() && !g_pop.chat.back().user) g_pop.chat.back().text = m->a;
            break;
        case LkKind::ChatDone:
            g_pop.chatBusy = false;
            if (!g_pop.chat.empty() && !g_pop.chat.back().user) {
                g_pop.chat.back().text = m->ok ? m->a : std::wstring(L"The local model didn't answer.");
            }
            break;
    }
    if (g_lookupVisible) LkRender(false);
}

// A tap, or a test request with a point (wp = 1, lp = x, y).
static void OnLookupTap(WPARAM wp, LPARAM lp) {
    if (g_visible || g_pending) return;  // the ring is open
    POINT pt{};
    if (wp == 1) {
        pt = {(short)LOWORD(lp), (short)HIWORD(lp)};
    } else {
        GetPhysicalCursorPos(&pt);
    }
    if (g_lookupVisible) {
        bool sameSpot = std::abs(pt.x - g_lookupPt.x) < 24 && std::abs(pt.y - g_lookupPt.y) < 24;
        LookupClose(L"tap");
        if (sameSpot) return;  // the same tap again closes it
    }
    g_lookupPt = pt;
    LkLog(L"lookup %u at %d,%d (%s)", g_lookupGen + 1, pt.x, pt.y, wp == 1 ? L"test" : L"tap");
    auto* job = new LkJob{++g_lookupGen, pt};
    LkStartThread(LkLookupThread, job);
}

// Tap detection, fed with every touchpad frame (see OnTouchFrame).
static struct {
    bool down = false, candidate = false, seen3 = false;
    int maxFingers = 0;
    ULONGLONG start = 0;
    double x3 = 0, y3 = 0;
} g_tap;

static void LookupTapFrame(int fingers, double x, double y) {
    auto& t = g_tap;
    if (!g_settings.lookupTap) return;
    if (fingers > 0) {
        if (!t.down) {
            t = {};
            t.down = true;
            t.candidate = true;
            t.start = GetTickCount64();
        }
        t.maxFingers = std::max(t.maxFingers, fingers);
        if (fingers > 3 || GetTickCount64() - t.start > kTapMaxMs) t.candidate = false;
        if (fingers == 3) {
            if (!t.seen3) {
                t.seen3 = true;
                t.x3 = x, t.y3 = y;
            } else if (std::fabs(x - t.x3) > kTapMaxMove || std::fabs(y - t.y3) > kTapMaxMove) {
                t.candidate = false;
            }
        }
        return;
    }
    if (t.down && t.candidate && t.maxFingers == 3 && t.seen3 &&
        GetTickCount64() - t.start <= kTapMaxMs) {
        if (HWND h = g_hwnd) PostMessageW(h, WM_RS_LOOKUP_TAP, 0, 0);
    }
    t = {};
}

static void LookupShutdownUi() {
    g_lookupQuit = true;
    LkOcrKill();
    LookupClose(L"", true);
    LkFreeSurface();
    if (g_popHwnd) {
        DestroyWindow(g_popHwnd);
        g_popHwnd = nullptr;
    }
    UnregisterClassW(kLookupClassName, g_hInst);
    g_pop.thumb.reset();
    g_pop.picture.reset();
    g_pop.jpeg.clear();
    g_pop.chat.clear();
    LkWnClose();
}

