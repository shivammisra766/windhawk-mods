# One-off source edit of radial\lookup.inc (2026-11-27, after edit-lookup-elemrect.py): keep chatting.
# Once the local model's first answer is in, the popover ends in an "Ask a follow-up..." field. Clicking it
# lets the popover take the keyboard (it is otherwise never activated); Enter sends the question to the local
# model (follow-ups always use the larger vision model; a picture is sent again with them) through /api/chat, with what was looked up and the
# first answer as the start of the conversation. Replies stream in. Esc or clicking elsewhere closes as before.
import os
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'lookup.inc')
s = open(p, encoding='utf-8').read()


def rep(a, b, count=1):
    global s
    n = s.count(a)
    assert n == count, (n, a[:80])
    s = s.replace(a, b)


rep('enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai };',
    'enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai, ChatPartial, ChatDone };')
rep('''    std::string jpeg;  // Image
};''', '''    std::string jpeg;  // Image
    std::string body;  // chat: the /api/chat request
};''')

# Streaming: any endpoint, any field, any message kind.
rep('''static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text) {
    HINTERNET ses''', '''static bool LkOllamaStreamAt(UINT gen, const wchar_t* path, const char* key, LkKind kind,
                             const std::string& body, std::wstring& text) {
    HINTERNET ses''')
rep('''    HINTERNET req = con ? WinHttpOpenRequest(con, L"POST", L"/api/generate", nullptr,
                                             WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, 0)
                        : nullptr;
    bool ok = false;''', '''    HINTERNET req = con ? WinHttpOpenRequest(con, L"POST", path, nullptr,
                                             WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, 0)
                        : nullptr;
    bool ok = false;''')
rep('if (LkJsonStr(line, "response", piece) && !piece.empty()) {',
    'if (LkJsonStr(line, key, piece) && !piece.empty()) {')
rep('auto* m = new LkMsg{gen, LkKind::AiPartial};', 'auto* m = new LkMsg{gen, kind};')
rep('''static DWORD WINAPI LkVisionThread(LPVOID p) {''', '''static bool LkOllamaStream(UINT gen, const std::string& body, std::wstring& text) {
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

static DWORD WINAPI LkVisionThread(LPVOID p) {''')

# Popover state.
rep('''enum class LkState { Pending, None, Done };

static struct {''', '''enum class LkState { Pending, None, Done };

struct LkTurn {
    bool user = false;
    std::wstring text;
};

static struct {''')
rep('''    LkMode mode = LkMode::Word;
    RECT wikiHit{};  // window-local
} g_pop;''', '''    LkMode mode = LkMode::Word;
    RECT wikiHit{};  // window-local
    // Follow-up chat, offered once the first answer is in.
    bool chatReady = false, chatBusy = false, typing = false;
    std::vector<LkTurn> chat;
    std::wstring input;
    std::string jpeg;  // Image: sent again with each follow-up
    RECT inputHit{};   // window-local
} g_pop;''')

# A hidden popover gives the keyboard back and is never activated by a click again.
rep('''static void LkHideNow() {
    g_lkClosing = g_lkAnim = g_lkRunning = false;''', '''static void LkHideNow() {
    g_pop.typing = false;
    if (g_popHwnd) {
        LONG_PTR ex = GetWindowLongPtrW(g_popHwnd, GWL_EXSTYLE);
        if (!(ex & WS_EX_NOACTIVATE)) SetWindowLongPtrW(g_popHwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
    }
    g_lkClosing = g_lkAnim = g_lkRunning = false;''')
rep('''static void CALLBACK LkForegroundProc(HWINEVENTHOOK, DWORD, HWND, LONG, LONG, DWORD,
                                      DWORD) {
    if (g_lookupVisible && GetTickCount64() - g_popShownAt > 200) {''', '''static void CALLBACK LkForegroundProc(HWINEVENTHOOK, DWORD, HWND fg, LONG, LONG, DWORD,
                                      DWORD) {
    if (fg && fg == g_popHwnd) return;  // typing a follow-up
    if (g_lookupVisible && GetTickCount64() - g_popShownAt > 200) {''')

# Layout.
rep('''// Cards: 0 dictionary, 1 Wikipedia, 2 and 3 the local model.
static float g_lkCardTop[4], g_lkCardBottom[4];  // from the measuring pass''',
    '''// Cards: 0 dictionary, 1 Wikipedia, 2 and 3 the local model, 4 the follow-up chat.
static float g_lkCardTop[6], g_lkCardBottom[6];  // from the measuring pass''')
rep('''    auto label = [&](const wchar_t* t) {
        y += text(t, LkFont(t, 11 * s, gp::FontStyleRegular, true), kLkMuted, x0, cw, 1) +
             6 * s;
    };
''', '''    auto label = [&](const wchar_t* t) {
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
                    std::wstring r = waiting ? std::wstring(L"Thinking\\x2026") : t.text;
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
                             : empty      ? std::wstring(L"Ask a follow-up\\x2026")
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
            shown = L"\\x2026" + shown.substr(std::min<size_t>(shown.size(), 7));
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
''')
rep('''                  g_pop.ai == LkState::Pending ? kLkMuted : kLkFg, x0, cw, L.aiLines + 4);
        cardEnd(2);
        return y + outer;''', '''                  g_pop.ai == LkState::Pending ? kLkMuted : kLkFg, x0, cw, L.aiLines + 4);
        cardEnd(2);
        chatSection();
        return y + outer;''')
rep('''            aiCard(i++, L"Explanation \\x00B7 local model", g_pop.aiMeaning, true, L.aiLines * 2);
        }
    }

    return y + outer;''', '''            aiCard(i++, L"Explanation \\x00B7 local model", g_pop.aiMeaning, true, L.aiLines * 2);
        }
    }
    chatSection();

    return y + outer;''')

# Sending, typing and the window's input.
rep('''static LRESULT CALLBACK LkPopProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
        case WM_MOUSEACTIVATE:
            return MA_NOACTIVATE;''', '''static void LkRender(bool firstShow);

// The whole conversation as an /api/chat request: what was looked up and the first
// answer, then the follow-ups.
static std::string LkChatBody() {
    const bool img = g_pop.mode == LkMode::Image;
    const bool ctx = LkHasContext(g_pop.word, g_pop.context);
    std::wstring first;
    if (img) {
        first = L"Here is a picture from my screen. What does it show?";
    } else if (g_pop.mode == LkMode::Word) {
        first = L"What does \\"" + g_pop.word + L"\\" mean";
        if (ctx) first += L" in this sentence: \\"" + g_pop.context + L"\\"";
        first += L"?";
    } else {
        first = L"Explain this text: \\"" + g_pop.word + L"\\"";
        if (ctx && g_pop.context.size() > g_pop.word.size() + 20) {
            first += L"\\nIt comes from this passage: \\"" + g_pop.context + L"\\"";
        }
    }
    std::wstring answer;
    if (g_pop.mode == LkMode::Word) {
        int n = 0;
        for (const auto& sn : g_pop.senses) {
            if (n++ >= 3) break;
            answer += L"Dictionary (" + sn.pos + L"): " + sn.def + L"\\n";
        }
    }
    for (const std::wstring* t : {&g_pop.aiTranslation, &g_pop.aiMeaning, &g_pop.aiText}) {
        if (t->empty()) continue;
        if (!answer.empty() && answer.back() != L'\\n') answer += L"\\n";
        answer += *t;
    }
    const std::wstring sys =
        L"You are a helpful assistant (Qwen, running locally on this PC). The user looked something "
        L"up on their screen; the first exchange below shows what. Answer their follow-up questions "
        L"in plain English, briefly (one to four sentences unless they ask for more). If a question "
        L"is not about what they looked up, just answer it normally. No preamble.";
    auto msgJson = [](const char* role, const std::wstring& content) {
        return std::string("{\\"role\\":\\"") + role + "\\",\\"content\\":\\"" + LkJsonEscape(content) +
               "\\"}";
    };
    std::string msgs = msgJson("system", sys) + ",";
    std::string u = msgJson("user", first);
    if (img && !g_pop.jpeg.empty()) {
        u.pop_back();
        u += ",\\"images\\":[\\"" + LkBase64(g_pop.jpeg) + "\\"]}";
    }
    msgs += u + "," + msgJson("assistant", answer);
    for (const LkTurn& t : g_pop.chat) {
        if (!t.user && t.text.empty()) continue;  // the reply being asked for
        msgs += "," + msgJson(t.user ? "user" : "assistant", t.text);
    }
    return std::string("{\\"model\\":\\"") + kLookupVisionModel +
           "\\",\\"messages\\":[" + msgs + "],\\"stream\\":true,\\"think\\":false,\\"keep_alive\\":" +
           kLookupKeepAlive +
           ",\\"options\\":{\\"num_thread\\":8,\\"num_ctx\\":4096,\\"num_predict\\":320,"
           "\\"temperature\\":0.5}}";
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
                if (c == L'\\r' || c == L'\\n' || c == L'\\t') c = L' ';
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
            if (c == L'\\r') {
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
        }''')
rep('''            SetCursor(LoadCursorW(nullptr, PtInRect(&g_pop.wikiHit, p) && !g_pop.wikiUrl.empty()
                                               ? IDC_HAND
                                               : IDC_ARROW));''', '''            SetCursor(LoadCursorW(nullptr, PtInRect(&g_pop.inputHit, p) ? IDC_IBEAM
                                           : PtInRect(&g_pop.wikiHit, p) && !g_pop.wikiUrl.empty()
                                               ? IDC_HAND
                                               : IDC_ARROW));''')

# Results.
rep('''            g_pop.mode = m->mode;
            if (g_pop.mode == LkMode::Phrase) g_pop.wiki = LkState::None;  // not looked up''',
    '''            g_pop.mode = m->mode;
            g_pop.chatReady = g_pop.chatBusy = g_pop.typing = false;
            g_pop.chat.clear();
            g_pop.input.clear();
            g_pop.jpeg = m->mode == LkMode::Image ? m->bytes : std::string();
            g_pop.inputHit = {};
            if (g_pop.mode == LkMode::Phrase) g_pop.wiki = LkState::None;  // not looked up''')
rep('''            g_pop.aiTranslation = m->c;
            break;
    }''', '''            g_pop.aiTranslation = m->c;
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
    }''')
rep('''    g_pop.thumb.reset();
    g_pop.picture.reset();
    LkWnClose();''', '''    g_pop.thumb.reset();
    g_pop.picture.reset();
    g_pop.jpeg.clear();
    g_pop.chat.clear();
    LkWnClose();''')

open(p, 'w', encoding='utf-8', newline='').write(s)
print('edited lookup.inc (chat)')
