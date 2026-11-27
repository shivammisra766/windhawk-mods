# One-off source edit of radial\lookup.inc (2026-11-27): images and sentences.
# - Images: a tap on a picture (a UIA Image element, or an area where OCR reads almost no text) shows the picture
#   and a streamed description from the local vision model (qwen3.5:4b, loaded on demand, unloaded after).
# - Sentences: UIA climbs to the text pattern through deep web pages (10 -> 40 parents), retries once while
#   Chromium wakes its accessibility tree, and takes the selection when the pointer is on or near it. A selection
#   of 5+ words is explained (Explanation card), plus a translation when it isn't English.
import os
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'lookup.inc')
s = open(p, encoding='utf-8').read()


def rep(a, b, count=1):
    global s
    n = s.count(a)
    assert n == count, (n, a[:80])
    s = s.replace(a, b)


# --- constants ---------------------------------------------------------------
rep('constexpr char kLookupModel[] = "qwen3:1.7b";\n',
    'constexpr char kLookupModel[] = "qwen3:1.7b";\n'
    '// Pictures: a small vision model, same on-demand load and unload as the text model.\n'
    'constexpr char kLookupVisionModel[] = "qwen3.5:4b";\n'
    'constexpr int kLookupImageSide = 512;  // longest side sent to the vision model, px\n')

# --- modes -------------------------------------------------------------------
rep('''// Phrase: more than 4 words, or another script: an English translation and
//         what it means. No dictionary or Wikipedia for these.
enum class LkMode { Word, Native, Phrase };''',
    '''// Phrase: more than 4 words, or another script: an English translation (when
//         it isn't English) and an explanation. No dictionary or Wikipedia.
// Image: a picture under the pointer, described by the vision model.
enum class LkMode { Word, Native, Phrase, Image };''')

# --- hit ---------------------------------------------------------------------
rep('''struct LkHit {
    std::wstring word, context;
    RECT rect{};
    bool fromSelection = false;
};''', '''struct LkHit {
    std::wstring word, context;
    RECT rect{};
    bool fromSelection = false;
    bool isImage = false;  // rect = the picture
};''')

# --- UIA ---------------------------------------------------------------------
rep('''static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    winrt::com_ptr<IUIAutomation> uia;''', '''// True for a window of a Chromium browser or app (Edge, Chrome, Electron).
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

static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    winrt::com_ptr<IUIAutomation> uia;''')

rep('''    winrt::com_ptr<IUIAutomationTreeWalker> walker;
    uia->get_ControlViewWalker(walker.put());
    winrt::com_ptr<IUIAutomationTextPattern> tp;
    for (int i = 0; i < 10 && el; i++) {
        if (SUCCEEDED(el->GetCurrentPatternAs(kLkTextPatternId, kLkIidTextPattern,
                                              tp.put_void())) &&
            tp) {
            break;
        }
        tp = nullptr;
        if (!walker) break;
        winrt::com_ptr<IUIAutomationElement> parent;
        if (FAILED(walker->GetParentElement(el.get(), parent.put()))) break;
        el = parent;
    }
    if (!tp) {''', '''    winrt::com_ptr<IUIAutomationTreeWalker> walker;
    uia->get_ControlViewWalker(walker.put());
    RECT imageRect{};
    const bool onImage = LkUiaImageAt(walker.get(), el.get(), pt, imageRect);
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
    if (!tp) {''')

# selection: on it or within a few px of it (the pointer often rests just past the last letter)
rep('''            SAFEARRAY* sa = nullptr;
            RECT rc{};
            if (SUCCEEDED(r->GetBoundingRectangles(&sa)) &&
                LkRectsContain(sa, pt, 3, &rc)) {
                hit.word = t;''', '''            SAFEARRAY* sa = nullptr;
            RECT rc{};
            if (SUCCEEDED(r->GetBoundingRectangles(&sa)) &&
                LkRectsContain(sa, pt, 14, &rc)) {
                hit.word = t;''')

rep('''    winrt::com_ptr<IUIAutomationTextRange> r;
    if (FAILED(tp->RangeFromPoint(pt, r.put())) || !r) return false;
    if (FAILED(r->ExpandToEnclosingUnit(TextUnit_Word))) return false;''',
    '''    if (onImage) return asImage();  // a picture: not the text near it

    winrt::com_ptr<IUIAutomationTextRange> r;
    if (FAILED(tp->RangeFromPoint(pt, r.put())) || !r) return false;
    if (FAILED(r->ExpandToEnclosingUnit(TextUnit_Word))) return false;''')

# --- OCR word count out -----------------------------------------------------
rep('static bool LkOcrWordAt(POINT pt, LkHit& hit) {',
    'static bool LkOcrWordAt(POINT pt, LkHit& hit, int* wordsRead = nullptr) {')
rep('''        if (haveHi) {
            hit = hi;''', '''        if (wordsRead) *wordsRead = nEn;
        if (haveHi) {
            hit = hi;''')

# --- vision: capture, encode, stream ---------------------------------------
rep('''// What the model said. Word: note ("in this sentence"). Native: meaning and''',
    '''// ---------------------------------------------------------------------------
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
static bool LkCaptureJpeg(RECT r, int side, std::string& jpeg) {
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
                if (bmp.Save(st, &kJpeg, &ep) == gp::Ok) {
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

// What the model said. Word: note ("in this sentence"). Native: meaning and''')

# Phrase prompt: explain, not just translate
rep('''        prompt = L"Text: \\"" + word +
                 L"\\"\\nReply with JSON only: {\\"translation\\": \\"<the English translation of the "
                 L"text>\\", \\"meaning\\": \\"<one short sentence on what it means>\\"}";
        predict = std::clamp(80 + (int)word.size(), 80, 420);''',
    '''        prompt = L"Text: \\"" + word + L"\\"\\n";
        if (LkHasContext(word, context) && context.size() > word.size() + 20) {
            prompt += L"It comes from this passage: \\"" + context + L"\\"\\n";
        }
        prompt += L"Reply with JSON only: {\\"translation\\": \\"<the English translation of the "
                  L"text, or the text itself if it is already English>\\", \\"meaning\\": \\"<two to "
                  L"four short sentences in plain English: what the text says and means, and any "
                  L"idiom, jargon or hard word in it>\\"}";
        predict = std::clamp(160 + (int)word.size(), 160, 520);''')

# --- worker: image job ---------------------------------------------------------
rep('''static DWORD WINAPI LkAiThread(LPVOID p) {''', '''// Streams the vision model's description, posting the text so far as it grows.
// Closing the popover (a new generation) drops the connection, which stops ollama.
static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text);

static void LkRunVision(const LkJob& job, const std::string& jpeg) {
    try {
        winrt::init_apartment(winrt::apartment_type::multi_threaded);
    } catch (...) {
    }
    if (!LkOllamaUp()) {
        auto* m = new LkMsg{job.gen, LkKind::AiStatus};
        m->a = L"Starting the local model\\x2026";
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

static bool LkOllamaDescribe(const LkJob& job, const std::string& jpeg, std::wstring& text) {
    std::wstring prompt =
        L"Describe what this picture shows in two or three short sentences, in plain English. "
        L"If it contains important text, quote it. No preamble.";
    std::string body = std::string("{\\"model\\":\\"") + kLookupVisionModel + "\\",\\"prompt\\":\\"" +
                       LkJsonEscape(prompt) + "\\",\\"images\\":[\\"" + LkBase64(jpeg) +
                       "\\"],\\"stream\\":true,\\"think\\":false,\\"keep_alive\\":0,"
                       "\\"options\\":{\\"num_thread\\":8,\\"num_ctx\\":4096,\\"num_predict\\":140,"
                       "\\"temperature\\":0.3}}";
    HINTERNET ses = WinHttpOpen(L"WindowsLookup/1.0", WINHTTP_ACCESS_TYPE_NO_PROXY,
                                WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    if (!ses) return false;
    // Loading the model and reading the picture take ~20 s on this CPU before the first word.
    WinHttpSetTimeouts(ses, 2000, 5000, 30000, 120000);
    HINTERNET con = WinHttpConnect(ses, L"127.0.0.1", 11434, 0);
    HINTERNET req = con ? WinHttpOpenRequest(con, L"POST", L"/api/generate", nullptr,
                                             WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, 0)
                        : nullptr;
    bool ok = false;
    if (req && WinHttpSendRequest(req, L"Content-Type: application/json\\r\\n", (DWORD)-1L,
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
        while (ok && !done && LkCurrent(job.gen)) {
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
            while ((nl = buf.find('\\n')) != std::string::npos) {
                std::string line = buf.substr(0, nl);
                buf.erase(0, nl + 1);
                std::wstring piece;
                if (LkJsonStr(line, "response", piece) && !piece.empty()) {
                    all += piece;
                    grew = true;
                }
                if (line.find("\\"done\\":true") != std::string::npos) done = true;
            }
            ULONGLONG now = GetTickCount64();
            if (grew && now - lastPost >= 120 && LkCurrent(job.gen)) {
                lastPost = now;
                auto* m = new LkMsg{job.gen, LkKind::AiPartial};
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

static DWORD WINAPI LkVisionThread(LPVOID p) {
    auto* job = static_cast<LkJob*>(p);
    HMODULE self = job->self;
    LkRunVision(*job, job->jpeg);
    delete job;
    FreeLibraryAndExitThread(self, 0);
}

static DWORD WINAPI LkAiThread(LPVOID p) {''')

rep('enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, Ai };',
    'enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai };')
rep('''    std::wstring word, context;
    HMODULE self = nullptr;
    LkMode mode = LkMode::Word;
};''', '''    std::wstring word, context;
    HMODULE self = nullptr;
    LkMode mode = LkMode::Word;
    std::string jpeg;  // Image
};''')

# lookup flow
rep('''    if (!ok && LkCurrent(job.gen)) {
        std::wstring uiaWhy = g_lkWhy;
        hit = {};
        via = L"OCR";
        ok = LkOcrWordAt(job.pt, hit);''', '''    int ocrWords = -1;
    if (!ok && LkCurrent(job.gen)) {
        std::wstring uiaWhy = g_lkWhy;
        hit = {};
        via = L"OCR";
        ok = LkOcrWordAt(job.pt, hit, &ocrWords);''')
rep('''    if (!LkCurrent(job.gen)) return;  // superseded by a newer tap
    if (!ok || hit.word.empty()) {''', '''    if (!LkCurrent(job.gen)) return;  // superseded by a newer tap
    // No word, and next to no text around the pointer: most likely a picture.
    if (!ok && ocrWords >= 0 && ocrWords <= 3) {
        hit = {};
        hit.isImage = true;
        hit.rect = LkAreaAround(job.pt);
        via = L"area";
        ok = true;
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
        LkStartThread(LkVisionThread, vj);
        return;
    }
    if (!ok || hit.word.empty()) {''')

# --- popover state & layout ---------------------------------------------------
rep('''    std::unique_ptr<gp::Bitmap> thumb;
    LkState ai = LkState::Pending;''', '''    std::unique_ptr<gp::Bitmap> thumb;
    std::unique_ptr<gp::Bitmap> picture;  // Image: the captured picture
    LkState ai = LkState::Pending;''')

rep('''    // Header: the word, on the surface itself (a phrase smaller, on more lines).
    const bool phrase = g_pop.mode == LkMode::Phrase;''', '''    // A picture: the picture itself, then what the vision model sees in it.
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
        cardBegin(2);
        label(L"What it shows \\x00B7 local model");
        const std::wstring& t = g_pop.aiText;
        y += text(t, LkFont(t, 13.5f * s, gp::FontStyleRegular),
                  g_pop.ai == LkState::Pending ? kLkMuted : kLkFg, x0, cw, L.aiLines + 4);
        cardEnd(2);
        return y + outer;
    }

    // Header: the word, on the surface itself (a phrase smaller, on more lines).
    const bool phrase = g_pop.mode == LkMode::Phrase;''')

rep('''        const wchar_t* lbl = g_pop.mode == LkMode::Word     ? kNoteLabel
                             : g_pop.mode == LkMode::Native ? L"Meaning \\x00B7 local model"
                                                            : L"Translation \\x00B7 local model";''',
    '''        const wchar_t* lbl = g_pop.mode == LkMode::Word     ? kNoteLabel
                             : g_pop.mode == LkMode::Native ? L"Meaning \\x00B7 local model"
                                                            : L"Explanation \\x00B7 local model";''')
rep('''        if (!g_pop.aiMeaning.empty()) {
            aiCard(i++, L"Meaning \\x00B7 local model", g_pop.aiMeaning, true, L.aiLines);
        }
    }''', '''        if (!g_pop.aiMeaning.empty()) {
            aiCard(i++, L"Explanation \\x00B7 local model", g_pop.aiMeaning, true, L.aiLines * 2);
        }
    }''')

# --- results --------------------------------------------------------------------
rep('''static void OnLookupResult(LkMsg* m) {''', '''// The captured picture at its own aspect, at most `maxW` x `maxH` px.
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

static void OnLookupResult(LkMsg* m) {''')

rep('''            g_pop.mode = m->mode;
            if (g_pop.mode == LkMode::Phrase) g_pop.wiki = LkState::None;  // not looked up''',
    '''            g_pop.mode = m->mode;
            if (g_pop.mode == LkMode::Phrase) g_pop.wiki = LkState::None;  // not looked up
            g_pop.picture.reset();
            if (g_pop.mode == LkMode::Image) {
                g_pop.wiki = LkState::None;
                g_pop.dict = LkState::None;
                g_pop.aiText = L"Looking at the picture\\x2026";
                g_pop.picture = LkDecodeFit(m->bytes, (int)std::lround(352 * g_pop.scale),
                                            (int)std::lround(200 * g_pop.scale));
            }''')

rep('''        case LkKind::AiStatus:
            if (g_pop.ai == LkState::Pending) g_pop.aiText = m->a;
            break;''', '''        case LkKind::AiStatus:
            if (g_pop.ai == LkState::Pending) g_pop.aiText = m->a;
            break;
        case LkKind::AiPartial:  // the vision model's text so far
            g_pop.ai = LkState::Done;
            g_pop.aiText = m->a;
            break;''')

rep('''    g_pop.thumb.reset();
    LkWnClose();''', '''    g_pop.thumb.reset();
    g_pop.picture.reset();
    LkWnClose();''')

open(p, 'w', encoding='utf-8', newline='').write(s)
print('edited lookup.inc')
