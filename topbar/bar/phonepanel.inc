// ---- Phone panel (round PH, PH3): WebView2 in a window that drops from the island ----
// Flow: OpenPhonePanel writes control\phone\<random>.json {action:"panel_open", nonce}, starts WebView2 in the
// background, and waits for status\phone_panel.json with the same nonce (a ticket for the agent's 127.0.0.1 server,
// single use). Then it navigates to http://127.0.0.1:<port>/open?t=<ticket> and drops the panel. Every other
// navigation, new window and sub-resource is refused. The panel is a plain (not layered) topmost popup that does not
// take focus until the user clicks into it (SPIKE-PHONE-ISLAND section 3). Hidden for phonePanelGraceSec the browser
// stays suspended; after that the controller is closed and the window destroyed, so a closed panel costs no RAM.
// Lifetime rules (windhawk-mod-traps): every WebView2 callback checks g_pp.gen, handlers are removed before Close(),
// and PhonePanelShutdown waits for an in-flight creation before the DLL can unload.

constexpr wchar_t kPpClass[] = L"WH_TopBar_PhonePanel";
constexpr wchar_t kPpHostClass[] = L"WH_TopBar_PhonePanelHost";
constexpr UINT_PTR kPpPollTimer = 1;
constexpr UINT_PTR kPpAnimTimer = 2;
constexpr UINT_PTR kPpTicketTimer = 3;
constexpr UINT_PTR kPpGraceTimer = 4;
constexpr UINT kPpPollMs = 80;
constexpr UINT kPpAnimFrameMs = 15;
constexpr UINT kPpTicketPollMs = 100;
constexpr ULONGLONG kPpControllerWaitMs = 10000;  // From the ticket to a ready browser, or give up.
constexpr ULONGLONG kPpIgnoreForegroundMs = 300;  // A focus change queued just before the open must not close it.
constexpr UINT WM_PP_ESC = WM_APP + 41;
constexpr float kPpRadiusDip = 12.0f;
constexpr COREWEBVIEW2_COLOR kPpBg = {255, 20, 20, 20};  // The page paints over this; it only shows before the first frame.

struct PpSettings {
    bool enabled = true;
    int widthDip = 400, heightDip = 860, gapDip = 6, animMs = 220, ticketWaitMs = 4000, graceSec = 90, leaveMs = 900;
    bool closeOnLeave = true, disableGpu = false, blockExternal = true;
    std::wstring loaderDir;
};

PpSettings PpReadSettings() {
    PpSettings s;
    auto num = [](PCWSTR name, int def, int lo, int hi) {
        const int v = Wh_GetIntSetting(name);
        return v >= lo && v <= hi ? v : def;
    };
    s.enabled = Wh_GetIntSetting(L"phonePanel") != 0;
    s.widthDip = num(L"phonePanelWidth", 400, 280, 900);
    s.heightDip = num(L"phonePanelHeight", 860, 400, 1600);
    s.gapDip = num(L"phonePanelGap", 6, 0, 60);
    s.animMs = num(L"phonePanelAnimMs", 220, 0, 1000);
    s.ticketWaitMs = num(L"phonePanelTicketWaitMs", 4000, 500, 30000);
    s.graceSec = num(L"phonePanelGraceSec", 90, 0, 3600);
    s.leaveMs = num(L"phonePanelLeaveMs", 900, 100, 10000);
    s.closeOnLeave = Wh_GetIntSetting(L"phonePanelCloseOnLeave") != 0;
    s.disableGpu = Wh_GetIntSetting(L"phonePanelDisableGpu") != 0;
    s.blockExternal = Wh_GetIntSetting(L"phonePanelBlockExternal") != 0;
    if (PCWSTR v = Wh_GetStringSetting(L"phonePanelLoaderDir")) { s.loaderDir = v; Wh_FreeStringSetting(v); }
    return s;
}

// A refcounted COM callback around a lambda. WebView2 owns it after the add_/Create call; it frees itself.
template <class I, class... A>
struct PpCb final : I {
    std::function<HRESULT(A...)> fn;
    const IID* iid;
    LONG rc = 1;
    PpCb(const IID& i, std::function<HRESULT(A...)> f) : fn(std::move(f)), iid(&i) {}
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID r, void** o) override {
        if (r == IID_IUnknown || r == *iid) { *o = static_cast<I*>(this); AddRef(); return S_OK; }
        *o = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&rc); }
    ULONG STDMETHODCALLTYPE Release() override {
        const LONG n = InterlockedDecrement(&rc);
        if (!n) delete this;
        return n;
    }
    HRESULT STDMETHODCALLTYPE Invoke(A... a) override { return fn ? fn(a...) : S_OK; }
};

// The environment options: only the browser arguments are used (GPU off on request).
struct PpEnvOptions final : ICoreWebView2EnvironmentOptions {
    std::wstring args;
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID r, void** o) override {
        if (r == IID_IUnknown || r == IID_ICoreWebView2EnvironmentOptions) { *o = static_cast<ICoreWebView2EnvironmentOptions*>(this); return S_OK; }
        *o = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return 2; }  // One static object (g_ppOptions), never freed.
    ULONG STDMETHODCALLTYPE Release() override { return 1; }
    static HRESULT Str(const std::wstring& s, LPWSTR* out) {
        *out = (LPWSTR)CoTaskMemAlloc((s.size() + 1) * sizeof(wchar_t));
        if (!*out) return E_OUTOFMEMORY;
        memcpy(*out, s.c_str(), (s.size() + 1) * sizeof(wchar_t));
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE get_AdditionalBrowserArguments(LPWSTR* v) override { return Str(args, v); }
    HRESULT STDMETHODCALLTYPE put_AdditionalBrowserArguments(LPCWSTR) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE get_Language(LPWSTR* v) override { return Str(L"", v); }
    HRESULT STDMETHODCALLTYPE put_Language(LPCWSTR) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE get_TargetCompatibleBrowserVersion(LPWSTR* v) override { return Str(L"86.0.616.0", v); }  // Must be a valid version: an empty one makes WebView2 refuse to start (live 2026-11-30).
    HRESULT STDMETHODCALLTYPE put_TargetCompatibleBrowserVersion(LPCWSTR) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE get_AllowSingleSignOnUsingOSPrimaryAccount(BOOL* v) override { *v = FALSE; return S_OK; }
    HRESULT STDMETHODCALLTYPE put_AllowSingleSignOnUsingOSPrimaryAccount(BOOL) override { return S_OK; }
};
PpEnvOptions g_ppOptions;

typedef HRESULT(STDAPICALLTYPE* PpCreateEnvFn)(PCWSTR, PCWSTR, ICoreWebView2EnvironmentOptions*,
                                               ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler*);

struct PhonePanel {
    PpSettings cfg;
    HWND wnd = nullptr, host = nullptr;
    bool classes = false;
    HMODULE loader = nullptr;
    PpCreateEnvFn createEnv = nullptr;
    ICoreWebView2Environment* env = nullptr;
    ICoreWebView2Controller* ctl = nullptr;
    ICoreWebView2* wv = nullptr;
    EventRegistrationToken tokStart{}, tokNewWin{}, tokDone{}, tokProc{}, tokRes{}, tokKey{};
    bool tokenSet = false;
    bool envPending = false, ctlPending = false, ctlReady = false;
    uint32_t gen = 1;
    PhonePanelState state = PhonePanelState::Idle;
    std::wstring view = L"hub", pkg, nonce, url, origin, wsOrigin;
    bool haveUrl = false, retried = false;
    ULONGLONG waitDeadline = 0, urlTick = 0, shownTick = 0;
    bool shown = false;     // The window is on screen (also while it closes).
    bool closing = false;
    bool engaged = false;   // The user clicked in: the panel owns the keyboard until it closes.
    HWND prevFg = nullptr;
    RECT mon{};
    int x = 0, y = 0, w = 0, h = 0;
    float animFrom = 0, animTo = 0, reveal = 0;
    ULONGLONG animStart = 0;
    ULONGLONG leaveSince = 0;
    HWINEVENTHOOK fgHook = nullptr;
    std::wstring unavailText;
    ULONGLONG unavailTick = 0;
};
PhonePanel g_pp;

// ---- small helpers ----
ULONGLONG PpNow() { return GetTickCount64(); }

std::wstring PpRandomHex(int bytes) {
    BYTE b[32] = {};
    if (bytes > 32) bytes = 32;
    if (!SystemFunction036(b, (ULONG)bytes)) {
        // Never fall back to a weak value silently: mix what the clock offers, it is only a replay guard.
        LARGE_INTEGER c; QueryPerformanceCounter(&c);
        for (int i = 0; i < bytes; i++) b[i] = (BYTE)((c.QuadPart >> (i % 8)) ^ (WallMs() >> (i % 7)) ^ (i * 131));
    }
    static const wchar_t* hex = L"0123456789abcdef";
    std::wstring s;
    for (int i = 0; i < bytes; i++) { s += hex[b[i] >> 4]; s += hex[b[i] & 15]; }
    return s;
}

bool PpSafeToken(const std::wstring& s, size_t lo, size_t hi, bool allowDot) {
    if (s.size() < lo || s.size() > hi) return false;
    for (wchar_t c : s) {
        const bool ok = (c >= L'a' && c <= L'z') || (c >= L'A' && c <= L'Z') || (c >= L'0' && c <= L'9') || c == L'-' || c == L'_' ||
                        (allowDot && (c == L'.' || c == L'~'));
        if (!ok) return false;
    }
    return true;
}

// The pieces of the agent's tiny JSON that the panel needs. Values with escapes are refused.
bool PpJsonField(const std::string& t, const char* key, std::string& out) {
    const std::string k = std::string("\"") + key + "\"";
    size_t p = t.find(k);
    if (p == std::string::npos) return false;
    p += k.size();
    while (p < t.size() && (t[p] == ' ' || t[p] == '\t' || t[p] == '\r' || t[p] == '\n')) p++;
    if (p >= t.size() || t[p] != ':') return false;
    p++;
    while (p < t.size() && (t[p] == ' ' || t[p] == '\t' || t[p] == '\r' || t[p] == '\n')) p++;
    if (p >= t.size()) return false;
    if (t[p] == '"') {
        const size_t e = t.find('"', p + 1);
        if (e == std::string::npos) return false;
        out = t.substr(p + 1, e - p - 1);
        return out.find('\\') == std::string::npos;
    }
    size_t e = p;
    while (e < t.size() && (isdigit((unsigned char)t[e]) || t[e] == '-' || t[e] == '.')) e++;
    out = t.substr(p, e - p);
    return !out.empty();
}

// The agent replaces the file (os.replace): share delete, or a read could block its write.
bool PpReadSmall(const std::wstring& path, std::string& out) {
    out.clear();
    HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr,
                           OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER sz{};
    bool ok = GetFileSizeEx(f, &sz) && sz.QuadPart <= 16384;
    if (ok) {
        out.resize((size_t)sz.QuadPart);
        DWORD n = 0;
        ok = ReadFile(f, out.empty() ? nullptr : &out[0], (DWORD)out.size(), &n, nullptr) && n == out.size();
    }
    CloseHandle(f);
    return ok;
}

bool PpPidDead(DWORD pid) {
    if (!pid) return false;
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!h) return GetLastError() == ERROR_INVALID_PARAMETER;  // Access denied: it exists (another integrity level).
    const bool dead = WaitForSingleObject(h, 0) == WAIT_OBJECT_0;
    CloseHandle(h);
    return dead;
}

bool PpPrefix(const std::wstring& s, const std::wstring& p) {
    return s.size() >= p.size() && _wcsnicmp(s.c_str(), p.c_str(), p.size()) == 0;
}

// Exactly the agent's origin, followed by nothing or a path/query/fragment (not "...:5000.evil.com", not "...@host").
bool PpOriginUri(const std::wstring& uri, const std::wstring& origin) {
    if (origin.empty() || !PpPrefix(uri, origin)) return false;
    if (uri.size() == origin.size()) return true;
    const wchar_t c = uri[origin.size()];
    return c == L'/' || c == L'?' || c == L'#';
}

bool PpAllowedNavigation(const std::wstring& uri) {
    if (!_wcsicmp(uri.c_str(), L"about:blank")) return true;
    return PpOriginUri(uri, g_pp.origin);
}

bool PpAllowedResource(const std::wstring& uri) {
    return PpAllowedNavigation(uri) || PpOriginUri(uri, g_pp.wsOrigin) || PpPrefix(uri, L"data:") || PpPrefix(uri, L"blob:");
}

std::wstring PpUserDataDir() {
    wchar_t buf[MAX_PATH] = {};
    GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
    return std::wstring(buf) + L"\\PCTracker\\webview2";
}

// Where WebView2Loader.dll is looked for, in this order: the setting, next to the mod DLL (written by the
// admin-run install script, so not user-writable), then the bar's data folder. The architecture is the host's.
std::wstring PpFindLoader() {
    auto exists = [](const std::wstring& p) {
        const DWORD a = GetFileAttributesW(p.c_str());
        return a != INVALID_FILE_ATTRIBUTES && !(a & FILE_ATTRIBUTE_DIRECTORY);
    };
    if (!g_pp.cfg.loaderDir.empty()) {
        std::wstring p = g_pp.cfg.loaderDir + L"\\WebView2Loader.dll";
        if (exists(p)) return p;
    }
    HMODULE self = nullptr;
    if (GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           reinterpret_cast<LPCWSTR>(&PpFindLoader), &self)) {
        wchar_t path[MAX_PATH] = {};
        if (GetModuleFileNameW(self, path, MAX_PATH)) {
            std::wstring d = path;
            const size_t cut = d.rfind(L'\\');
            if (cut != std::wstring::npos) {
                std::wstring p = d.substr(0, cut) + L"\\local@top-bar-webview2\\WebView2Loader.dll";
                if (exists(p)) return p;
            }
        }
    }
    std::wstring p = DataRoot() + (sizeof(void*) == 4 ? L"\\webview2\\x86\\" : L"\\webview2\\x64\\") + L"WebView2Loader.dll";
    return exists(p) ? p : std::wstring();
}

void PpSetUnavailable(const wchar_t* why);
void PpOpen(const wchar_t* view, const wchar_t* pkg, bool retry);
void PpHide(bool restoreFocus);
void PpTryProceed();
void PpDestroyWebView();
void PpDestroyWindow();
void PpEngage();
void PpShowNow();

// ---- the WebView2 side ----
void PpConfigure() {
    ICoreWebView2Settings* st = nullptr;
    if (SUCCEEDED(g_pp.wv->get_Settings(&st)) && st) {
        st->put_AreDevToolsEnabled(FALSE);
        st->put_AreDefaultContextMenusEnabled(FALSE);
        st->put_IsStatusBarEnabled(FALSE);
        st->put_IsZoomControlEnabled(FALSE);
        st->put_IsBuiltInErrorPageEnabled(FALSE);
        st->put_AreHostObjectsAllowed(FALSE);
        st->put_IsWebMessageEnabled(FALSE);
        ICoreWebView2Settings3* s3 = nullptr;
        if (SUCCEEDED(st->QueryInterface(IID_ICoreWebView2Settings3, (void**)&s3)) && s3) { s3->put_AreBrowserAcceleratorKeysEnabled(FALSE); s3->Release(); }
        ICoreWebView2Settings4* s4 = nullptr;
        if (SUCCEEDED(st->QueryInterface(IID_ICoreWebView2Settings4, (void**)&s4)) && s4) { s4->put_IsPasswordAutosaveEnabled(FALSE); s4->put_IsGeneralAutofillEnabled(FALSE); s4->Release(); }
        ICoreWebView2Settings5* s5 = nullptr;
        if (SUCCEEDED(st->QueryInterface(IID_ICoreWebView2Settings5, (void**)&s5)) && s5) { s5->put_IsPinchZoomEnabled(FALSE); s5->Release(); }
        ICoreWebView2Settings6* s6 = nullptr;
        if (SUCCEEDED(st->QueryInterface(IID_ICoreWebView2Settings6, (void**)&s6)) && s6) { s6->put_IsSwipeNavigationEnabled(FALSE); s6->Release(); }
        st->Release();
    }
    ICoreWebView2Controller2* c2 = nullptr;
    if (SUCCEEDED(g_pp.ctl->QueryInterface(IID_ICoreWebView2Controller2, (void**)&c2)) && c2) { c2->put_DefaultBackgroundColor(kPpBg); c2->Release(); }

    const uint32_t gen = g_pp.gen;
    using StartCb = PpCb<ICoreWebView2NavigationStartingEventHandler, ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs*>;
    g_pp.wv->add_NavigationStarting(new StartCb(IID_ICoreWebView2NavigationStartingEventHandler,
        [gen](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* a) -> HRESULT {
            if (gen != g_pp.gen || !a) return S_OK;
            LPWSTR uri = nullptr;
            if (SUCCEEDED(a->get_Uri(&uri)) && uri) {
                if (!PpAllowedNavigation(uri)) a->put_Cancel(TRUE);
                CoTaskMemFree(uri);
            } else {
                a->put_Cancel(TRUE);
            }
            return S_OK;
        }), &g_pp.tokStart);
    using WinCb = PpCb<ICoreWebView2NewWindowRequestedEventHandler, ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs*>;
    g_pp.wv->add_NewWindowRequested(new WinCb(IID_ICoreWebView2NewWindowRequestedEventHandler,
        [gen](ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs* a) -> HRESULT {
            if (a) a->put_Handled(TRUE);  // Never a second window.
            return S_OK;
        }), &g_pp.tokNewWin);
    using DoneCb = PpCb<ICoreWebView2NavigationCompletedEventHandler, ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs*>;
    g_pp.wv->add_NavigationCompleted(new DoneCb(IID_ICoreWebView2NavigationCompletedEventHandler,
        [gen](ICoreWebView2*, ICoreWebView2NavigationCompletedEventArgs* a) -> HRESULT {
            if (gen != g_pp.gen || !a || !g_pp.haveUrl) return S_OK;
            BOOL ok = TRUE;
            a->get_IsSuccess(&ok);
            if (ok) return S_OK;
            COREWEBVIEW2_WEB_ERROR_STATUS es = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
            a->get_WebErrorStatus(&es);
            if (es == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED) return S_OK;  // A blocked navigation or about:blank.
            Wh_Log(L"Phone panel: navigation failed (%d)", (int)es);
            PostMessageW(g_pp.wnd, WM_APP + 42, 0, 0);  // Retry once, from the message loop (not inside the callback).
            return S_OK;
        }), &g_pp.tokDone);
    using ProcCb = PpCb<ICoreWebView2ProcessFailedEventHandler, ICoreWebView2*, ICoreWebView2ProcessFailedEventArgs*>;
    g_pp.wv->add_ProcessFailed(new ProcCb(IID_ICoreWebView2ProcessFailedEventHandler,
        [gen](ICoreWebView2*, ICoreWebView2ProcessFailedEventArgs*) -> HRESULT {
            if (gen != g_pp.gen) return S_OK;
            Wh_Log(L"Phone panel: browser process failed");
            PostMessageW(g_pp.wnd, WM_APP + 42, 0, 0);
            return S_OK;
        }), &g_pp.tokProc);
    if (g_pp.cfg.blockExternal) {
        g_pp.wv->AddWebResourceRequestedFilter(L"*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        using ResCb = PpCb<ICoreWebView2WebResourceRequestedEventHandler, ICoreWebView2*, ICoreWebView2WebResourceRequestedEventArgs*>;
        g_pp.wv->add_WebResourceRequested(new ResCb(IID_ICoreWebView2WebResourceRequestedEventHandler,
            [gen](ICoreWebView2*, ICoreWebView2WebResourceRequestedEventArgs* a) -> HRESULT {
                if (gen != g_pp.gen || !a || !g_pp.env) return S_OK;
                ICoreWebView2WebResourceRequest* rq = nullptr;
                bool allow = false;
                if (SUCCEEDED(a->get_Request(&rq)) && rq) {
                    LPWSTR uri = nullptr;
                    if (SUCCEEDED(rq->get_Uri(&uri)) && uri) { allow = PpAllowedResource(uri); CoTaskMemFree(uri); }
                    rq->Release();
                }
                if (!allow) {
                    ICoreWebView2WebResourceResponse* rsp = nullptr;
                    if (SUCCEEDED(g_pp.env->CreateWebResourceResponse(nullptr, 403, L"Blocked", L"", &rsp)) && rsp) {
                        a->put_Response(rsp);
                        rsp->Release();
                    }
                }
                return S_OK;
            }), &g_pp.tokRes);
    }
    using KeyCb = PpCb<ICoreWebView2AcceleratorKeyPressedEventHandler, ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs*>;
    g_pp.ctl->add_AcceleratorKeyPressed(new KeyCb(IID_ICoreWebView2AcceleratorKeyPressedEventHandler,
        [gen](ICoreWebView2Controller*, ICoreWebView2AcceleratorKeyPressedEventArgs* a) -> HRESULT {
            if (gen != g_pp.gen || !a) return S_OK;
            COREWEBVIEW2_KEY_EVENT_KIND k{};
            UINT vk = 0;
            a->get_KeyEventKind(&k);
            a->get_VirtualKey(&vk);
            if (vk == VK_ESCAPE && (k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || k == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)) {
                a->put_Handled(TRUE);
                PostMessageW(g_pp.wnd, WM_PP_ESC, 0, 0);
            }
            return S_OK;
        }), &g_pp.tokKey);
    g_pp.tokenSet = true;
}

void PpStartController() {
    if (g_pp.ctl || g_pp.envPending || g_pp.ctlPending) return;
    if (!g_pp.loader) {
        const std::wstring lp = PpFindLoader();
        if (lp.empty()) { PpSetUnavailable(L"Phone panel unavailable: WebView2Loader.dll is missing"); return; }
        g_pp.loader = LoadLibraryExW(lp.c_str(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
        if (g_pp.loader) g_pp.createEnv = reinterpret_cast<PpCreateEnvFn>(GetProcAddress(g_pp.loader, "CreateCoreWebView2EnvironmentWithOptions"));
        if (!g_pp.createEnv) { PpSetUnavailable(L"Phone panel unavailable: WebView2Loader.dll cannot be loaded"); return; }
    }
    const std::wstring ud = PpUserDataDir();
    SHCreateDirectoryExW(nullptr, ud.c_str(), nullptr);
    g_ppOptions.args = g_pp.cfg.disableGpu ? L"--disable-gpu" : L"";
    const uint32_t gen = g_pp.gen;
    g_pp.envPending = true;
    using EnvCb = PpCb<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, HRESULT, ICoreWebView2Environment*>;
    auto* cb = new EnvCb(IID_ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler,
        [gen](HRESULT hr, ICoreWebView2Environment* e) -> HRESULT {
            g_pp.envPending = false;
            if (gen != g_pp.gen) return S_OK;  // Torn down while it was starting.
            if (FAILED(hr) || !e) {
                Wh_Log(L"Phone panel: WebView2 environment failed 0x%08lx", (unsigned long)hr);
                PpSetUnavailable(L"Phone panel unavailable: WebView2 runtime not found");
                return S_OK;
            }
            e->AddRef();
            g_pp.env = e;
            g_pp.ctlPending = true;
            using CtlCb = PpCb<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler, HRESULT, ICoreWebView2Controller*>;
            auto* cc = new CtlCb(IID_ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
                [gen](HRESULT hr2, ICoreWebView2Controller* c) -> HRESULT {
                    g_pp.ctlPending = false;
                    if (gen != g_pp.gen) {
                        if (SUCCEEDED(hr2) && c) c->Close();  // Nobody wants it any more.
                        return S_OK;
                    }
                    if (FAILED(hr2) || !c) {
                        Wh_Log(L"Phone panel: WebView2 controller failed 0x%08lx", (unsigned long)hr2);
                        PpSetUnavailable(L"Phone panel unavailable: WebView2 could not start");
                        return S_OK;
                    }
                    c->AddRef();
                    g_pp.ctl = c;
                    c->get_CoreWebView2(&g_pp.wv);
                    if (!g_pp.wv) { PpSetUnavailable(L"Phone panel unavailable: WebView2 could not start"); return S_OK; }
                    PpConfigure();
                    RECT rc;
                    GetClientRect(g_pp.host, &rc);
                    c->put_Bounds(rc);
                    c->put_IsVisible(FALSE);
                    g_pp.ctlReady = true;
                    PpTryProceed();
                    return S_OK;
                });
            const HRESULT r = g_pp.env->CreateCoreWebView2Controller(g_pp.host, cc);
            cc->Release();
            if (FAILED(r)) {
                g_pp.ctlPending = false;
                PpSetUnavailable(L"Phone panel unavailable: WebView2 could not start");
            }
            return S_OK;
        });
    const HRESULT hr = g_pp.createEnv(nullptr, ud.c_str(), &g_ppOptions, cb);
    cb->Release();
    if (FAILED(hr)) {
        g_pp.envPending = false;
        Wh_Log(L"Phone panel: CreateCoreWebView2EnvironmentWithOptions 0x%08lx", (unsigned long)hr);
        PpSetUnavailable(L"Phone panel unavailable: WebView2 runtime not found");
    }
}

// Drops every handler, then closes the controller (which ends the browser tree). Safe to call at any time.
void PpDestroyWebView() {
    g_pp.gen++;  // Late callbacks (a creation still in flight) now ignore themselves.
    if (g_pp.wv && g_pp.tokenSet) {
        g_pp.wv->remove_NavigationStarting(g_pp.tokStart);
        g_pp.wv->remove_NewWindowRequested(g_pp.tokNewWin);
        g_pp.wv->remove_NavigationCompleted(g_pp.tokDone);
        g_pp.wv->remove_ProcessFailed(g_pp.tokProc);
        if (g_pp.cfg.blockExternal) g_pp.wv->remove_WebResourceRequested(g_pp.tokRes);
    }
    if (g_pp.ctl && g_pp.tokenSet) g_pp.ctl->remove_AcceleratorKeyPressed(g_pp.tokKey);
    g_pp.tokenSet = false;
    if (g_pp.ctl) g_pp.ctl->Close();
    if (g_pp.wv) { g_pp.wv->Release(); g_pp.wv = nullptr; }
    if (g_pp.ctl) { g_pp.ctl->Release(); g_pp.ctl = nullptr; }
    if (g_pp.env) { g_pp.env->Release(); g_pp.env = nullptr; }
    g_pp.ctlReady = false;
}

// ---- the window ----
float PpEase(float t) {  // Ease out.
    t = t < 0 ? 0 : t > 1 ? 1 : t;
    const float u = 1.0f - t;
    return 1.0f - u * u * u;
}

void PpApplyReveal() {
    if (!g_pp.wnd) return;
    const int rev = std::max(1, (int)(g_pp.h * g_pp.reveal + 0.5f));
    const int rad = (int)(kPpRadiusDip * Scale() + 0.5f);
    HRGN rgn = CreateRoundRectRgn(0, 0, g_pp.w + 1, rev + 1, rad * 2, rad * 2);
    if (!SetWindowRgn(g_pp.wnd, rgn, TRUE)) DeleteObject(rgn);  // On success the system owns it.
    // The content moves with the edge instead of being uncovered: slide the host up by what is not revealed yet.
    SetWindowPos(g_pp.host, nullptr, 0, -(g_pp.h - rev), g_pp.w, g_pp.h, SWP_NOZORDER | SWP_NOACTIVATE);
}

void PpArmAnim(float to) {
    g_pp.animFrom = g_pp.reveal;
    g_pp.animTo = to;
    g_pp.animStart = PpNow();
    if (g_pp.cfg.animMs <= 0) {
        g_pp.reveal = to;
        PpApplyReveal();
        PostMessageW(g_pp.wnd, WM_TIMER, kPpAnimTimer, 0);  // Settle through the same path.
        return;
    }
    SetTimer(g_pp.wnd, kPpAnimTimer, kPpAnimFrameMs, nullptr);
}

void PpAfterHidden() {
    g_pp.shown = false;
    g_pp.closing = false;
    ShowWindow(g_pp.wnd, SW_HIDE);
    KillTimer(g_pp.wnd, kPpPollTimer);
    KillTimer(g_pp.wnd, kPpAnimTimer);
    if (g_pp.fgHook) { UnhookWinEvent(g_pp.fgHook); g_pp.fgHook = nullptr; }
    if (g_pp.ctl) g_pp.ctl->put_IsVisible(FALSE);
    if (g_pp.wv) {
        g_pp.haveUrl = false;
        g_pp.wv->Navigate(L"about:blank");  // Drops the agent session's page and its connections while hidden.
        ICoreWebView2_3* w3 = nullptr;
        if (SUCCEEDED(g_pp.wv->QueryInterface(IID_ICoreWebView2_3, (void**)&w3)) && w3) {
            using SuspCb = PpCb<ICoreWebView2TrySuspendCompletedHandler, HRESULT, BOOL>;
            auto* cb = new SuspCb(IID_ICoreWebView2TrySuspendCompletedHandler, [](HRESULT, BOOL) -> HRESULT { return S_OK; });
            w3->TrySuspend(cb);
            cb->Release();
            w3->Release();
        }
    }
    if (g_pp.state == PhonePanelState::Open) g_pp.state = PhonePanelState::Idle;
    SetTimer(g_pp.wnd, kPpGraceTimer, (UINT)std::max(1, g_pp.cfg.graceSec) * 1000u, nullptr);
    if (g_pp.cfg.graceSec <= 0) PostMessageW(g_pp.wnd, WM_TIMER, kPpGraceTimer, 0);
}

void CALLBACK PpForegroundProc(HWINEVENTHOOK, DWORD, HWND hwnd, LONG, LONG, DWORD, DWORD) {
    if (!g_pp.shown || !hwnd || g_pp.closing) return;
    if (hwnd == g_pp.wnd || GetAncestor(hwnd, GA_ROOT) == g_pp.wnd || hwnd == g_hwnd || hwnd == g_isHwnd) return;
    if (PpNow() - g_pp.shownTick < kPpIgnoreForegroundMs) return;
    PpHide(false);  // Another window took over: click-away. Do not pull the focus back.
}

void PpPlace() {
    g_pp.mon = g_isMon;
    const float s = Scale();
    const int maxH = (int)((g_isMon.bottom - g_isMon.top) - 12 * s);
    g_pp.w = (int)(g_pp.cfg.widthDip * s + 0.5f);
    g_pp.h = std::min((int)(g_pp.cfg.heightDip * s + 0.5f), maxH);
    const int cx = (g_isBody.left + g_isBody.right) / 2;
    const int margin = (int)(8 * s);
    g_pp.x = std::max((int)g_isMon.left + margin, std::min(cx - g_pp.w / 2, (int)g_isMon.right - g_pp.w - margin));
    g_pp.y = std::max((int)g_isBody.bottom, (int)(g_isMon.top + kBarH * s + 0.5f)) + (int)(g_pp.cfg.gapDip * s + 0.5f);
    const int room = (int)g_isMon.bottom - g_pp.y - margin;
    if (g_pp.h > room) g_pp.h = std::max(room, (int)(200 * s));
}

LRESULT CALLBACK PpWndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    switch (m) {
        case WM_MOUSEACTIVATE: return g_pp.engaged ? MA_ACTIVATE : MA_NOACTIVATE;
        case WM_PARENTNOTIFY:
            if (LOWORD(w) == WM_LBUTTONDOWN || LOWORD(w) == WM_RBUTTONDOWN) PpEngage();
            break;
        case WM_LBUTTONDOWN: PpEngage(); break;
        case WM_ACTIVATE:
            // Lost activation to a window that is not ours while the user owned the panel: click-away.
            if (LOWORD(w) == WA_INACTIVE && g_pp.engaged && !g_pp.closing) {
                HWND to = (HWND)l;
                if (!to || (to != h && GetAncestor(to, GA_ROOT) != h)) PpHide(false);
            }
            break;
        case WM_PP_ESC: PpHide(true); return 0;
        case WM_APP + 42: {  // Navigation or browser failure: once more with a new ticket, then give up.
            if (!g_pp.shown && g_pp.state != PhonePanelState::Opening) return 0;
            if (g_pp.retried) { PpHide(false); PpSetUnavailable(L"Phone panel unavailable: the page could not be loaded"); return 0; }
            const std::wstring view = g_pp.view, pkg = g_pp.pkg;
            PpDestroyWebView();
            PpOpen(view.c_str(), pkg.empty() ? nullptr : pkg.c_str(), true);
            return 0;
        }
        case WM_DISPLAYCHANGE:
        case WM_DPICHANGED: PpHide(false); return 0;
        case WM_ERASEBKGND: {
            HDC dc = (HDC)w;
            RECT rc;
            GetClientRect(h, &rc);
            HBRUSH b = CreateSolidBrush(RGB(kPpBg.R, kPpBg.G, kPpBg.B));
            FillRect(dc, &rc, b);
            DeleteObject(b);
            return 1;
        }
        case WM_TIMER:
            switch (w) {
                case kPpAnimTimer: {
                    const float t = g_pp.cfg.animMs <= 0 ? 1.0f : (float)(PpNow() - g_pp.animStart) / (float)g_pp.cfg.animMs;
                    if (g_pp.cfg.animMs > 0) g_pp.reveal = g_pp.animFrom + (g_pp.animTo - g_pp.animFrom) * PpEase(t);
                    PpApplyReveal();
                    if (t >= 1.0f) {
                        KillTimer(h, kPpAnimTimer);
                        g_pp.reveal = g_pp.animTo;
                        if (g_pp.ctl) g_pp.ctl->NotifyParentWindowPositionChanged();
                        if (g_pp.closing) PpAfterHidden();
                    }
                    return 0;
                }
                case kPpPollTimer: {
                    if (!g_pp.shown) { KillTimer(h, kPpPollTimer); return 0; }
                    POINT pt;
                    GetCursorPos(&pt);
                    if (g_fullscreen || g_hidden || !g_isHwnd || !EqualRect(&g_isMon, &g_pp.mon)) { PpHide(false); return 0; }
                    if (!g_pp.closing) {
                        // Just under the island: the bar keeps asserting itself, so does the panel.
                        if (GetWindow(h, GW_HWNDPREV) != g_isHwnd)
                            SetWindowPos(h, g_isHwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                        RECT pr{g_pp.x, g_pp.y, g_pp.x + g_pp.w, g_pp.y + (int)(g_pp.h * g_pp.reveal)};
                        const bool down = (GetAsyncKeyState(VK_LBUTTON) & 0x8000) || (GetAsyncKeyState(VK_RBUTTON) & 0x8000);
                        if (!g_pp.engaged && down && PtInRect(&pr, pt)) PpEngage();  // Backs up WM_PARENTNOTIFY.
                        if (g_pp.engaged) {
                            HWND fg = GetForegroundWindow();
                            if (fg && fg != h && GetAncestor(fg, GA_ROOT) != h && PpNow() - g_pp.shownTick > kPpIgnoreForegroundMs) PpHide(false);
                        } else if (g_pp.cfg.closeOnLeave) {
                            RECT zone;
                            UnionRect(&zone, &g_isBody, &pr);
                            InflateRect(&zone, (int)(8 * Scale()), (int)(8 * Scale()));
                            if (PtInRect(&zone, pt) || down) g_pp.leaveSince = 0;
                            else if (!g_pp.leaveSince) g_pp.leaveSince = PpNow();
                            else if (PpNow() - g_pp.leaveSince >= (ULONGLONG)g_pp.cfg.leaveMs) PpHide(false);
                        }
                    }
                    return 0;
                }
                case kPpTicketTimer: {
                    if (g_pp.state != PhonePanelState::Opening) { KillTimer(h, kPpTicketTimer); return 0; }
                    if (!g_pp.haveUrl) {
                        std::string txt;
                        const std::wstring path = XferBase() + L"\\status\\phone_panel.json";
                        if (PpReadSmall(path, txt)) {
                            std::string nonce, ticket, port, exp, pid;
                            PpJsonField(txt, "nonce", nonce);
                            if (Wide(nonce) == g_pp.nonce) {  // Someone else's or an old file: leave it and keep waiting.
                                const bool okT = PpJsonField(txt, "ticket", ticket) && PpJsonField(txt, "port", port);
                                PpJsonField(txt, "exp", exp);
                                PpJsonField(txt, "pid", pid);
                                const int p = okT ? atoi(port.c_str()) : 0;
                                ULONGLONG e = exp.empty() ? 0 : (ULONGLONG)_strtoui64(exp.c_str(), nullptr, 10);
                                if (e && e < 100000000000ULL) e *= 1000;  // Seconds, not milliseconds.
                                const std::wstring wt = Wide(ticket);
                                DeleteFileW(path.c_str());  // Read once; the ticket is single-use anyway.
                                if (!okT || p < 1 || p > 65535 || !PpSafeToken(wt, 8, 256, true) || (e && WallMs() > e) ||
                                    PpPidDead((DWORD)atoi(pid.c_str()))) {
                                    KillTimer(h, kPpTicketTimer);
                                    PpSetUnavailable(L"Phone panel unavailable: the agent gave no valid ticket");
                                    return 0;
                                }
                                wchar_t o[64];
                                swprintf(o, 64, L"http://127.0.0.1:%d", p);
                                g_pp.origin = o;
                                swprintf(o, 64, L"ws://127.0.0.1:%d", p);
                                g_pp.wsOrigin = o;
                                g_pp.url = g_pp.origin + L"/open?t=" + wt;
                                if (g_pp.view == L"mirror") {
                                    g_pp.url += L"&view=mirror";
                                    if (!g_pp.pkg.empty()) g_pp.url += L"&pkg=" + g_pp.pkg;
                                }
                                g_pp.haveUrl = true;
                                g_pp.urlTick = PpNow();
                            }
                        }
                        if (!g_pp.haveUrl && PpNow() > g_pp.waitDeadline) {
                            KillTimer(h, kPpTicketTimer);
                            PpSetUnavailable(L"Phone panel unavailable: the agent did not answer");
                            return 0;
                        }
                    } else if (!g_pp.ctlReady && PpNow() - g_pp.urlTick > kPpControllerWaitMs) {
                        KillTimer(h, kPpTicketTimer);
                        PpSetUnavailable(L"Phone panel unavailable: WebView2 took too long to start");
                        return 0;
                    }
                    if (g_pp.haveUrl) {
                        PpTryProceed();
                        if (g_pp.ctlReady) KillTimer(h, kPpTicketTimer);  // Else keep watching the start-up deadline.
                    }
                    return 0;
                }
                case kPpGraceTimer:
                    KillTimer(h, kPpGraceTimer);
                    if (!g_pp.shown && g_pp.state != PhonePanelState::Opening) {
                        PpDestroyWebView();  // The browser tree exits: a closed panel costs no RAM.
                        PpDestroyWindow();
                    }
                    return 0;
            }
            break;
    }
    return DefWindowProcW(h, m, w, l);
}

void PpEnsureWindow() {
    if (g_pp.wnd) return;
    HINSTANCE inst = GetModuleHandleW(nullptr);
    if (!g_pp.classes) {
        WNDCLASSW wc{};
        wc.lpfnWndProc = PpWndProc;
        wc.hInstance = inst;
        wc.lpszClassName = kPpClass;
        wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        wc.hbrBackground = nullptr;
        RegisterClassW(&wc);
        WNDCLASSW hc{};
        hc.lpfnWndProc = DefWindowProcW;  // Passes WM_PARENTNOTIFY up to the panel.
        hc.hInstance = inst;
        hc.lpszClassName = kPpHostClass;
        hc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        RegisterClassW(&hc);
        g_pp.classes = true;
    }
    PpPlace();
    g_pp.wnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, kPpClass, L"Phone", WS_POPUP, g_pp.x, g_pp.y,
                               g_pp.w, g_pp.h, nullptr, nullptr, inst, nullptr);
    if (!g_pp.wnd) return;
    g_pp.host = CreateWindowExW(0, kPpHostClass, L"", WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, g_pp.w, g_pp.h,
                                g_pp.wnd, nullptr, inst, nullptr);
    // The region draws the 12 px corners: keep Windows from rounding (and outlining) the window a second time.
    const DWORD noRound = 1;  // DWMWCP_DONOTROUND
    DwmSetWindowAttribute(g_pp.wnd, 33, &noRound, sizeof(noRound));  // DWMWA_WINDOW_CORNER_PREFERENCE
    const DWORD noBorder = 0xFFFFFFFE;  // DWMWA_COLOR_NONE
    DwmSetWindowAttribute(g_pp.wnd, 34, &noBorder, sizeof(noBorder));  // DWMWA_BORDER_COLOR
}

void PpDestroyWindow() {
    if (g_pp.host) { DestroyWindow(g_pp.host); g_pp.host = nullptr; }
    if (g_pp.wnd) { DestroyWindow(g_pp.wnd); g_pp.wnd = nullptr; }
    g_pp.shown = g_pp.closing = g_pp.engaged = false;
}

void PpSetUnavailable(const wchar_t* why) {
    Wh_Log(L"%s", why);
    g_pp.unavailText = why;
    g_pp.unavailTick = PpNow();
    if (g_pp.shown) { g_pp.state = PhonePanelState::Unavailable; PpHide(false); }
    g_pp.state = PhonePanelState::Unavailable;
    g_pp.haveUrl = false;
    if (g_pp.wnd) {
        KillTimer(g_pp.wnd, kPpTicketTimer);
        if (!g_pp.shown) SetTimer(g_pp.wnd, kPpGraceTimer, 1000, nullptr);  // Tear it all down soon; nothing to show.
    }
}

// Takes the keyboard: only after the user clicked into the panel (never on hover, open or a remote update).
void PpEngage() {
    if (g_pp.engaged || !g_pp.shown || g_pp.closing || !g_pp.wnd) return;
    g_pp.engaged = true;
    g_pp.leaveSince = 0;
    LONG_PTR ex = GetWindowLongPtrW(g_pp.wnd, GWL_EXSTYLE);
    SetWindowLongPtrW(g_pp.wnd, GWL_EXSTYLE, ex & ~(LONG_PTR)WS_EX_NOACTIVATE);
    AllowSetForegroundWindow(GetCurrentProcessId());
    SetForegroundWindow(g_pp.wnd);
    if (GetForegroundWindow() != g_pp.wnd) {
        // Windows refused: borrow the foreground thread's input for the call, the usual remedy.
        HWND fg = GetForegroundWindow();
        const DWORD ft = fg ? GetWindowThreadProcessId(fg, nullptr) : 0, me = GetCurrentThreadId();
        if (ft && ft != me && AttachThreadInput(ft, me, TRUE)) {
            SetForegroundWindow(g_pp.wnd);
            AttachThreadInput(ft, me, FALSE);
        }
    }
    if (GetForegroundWindow() != g_pp.wnd) {  // Could not take the foreground: stay open and unengaged.
        g_pp.engaged = false;
        SetWindowLongPtrW(g_pp.wnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
        return;
    }
    if (g_pp.ctl) g_pp.ctl->MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
}

void PpHide(bool restoreFocus) {
    if (!g_pp.wnd || !g_pp.shown || g_pp.closing) return;
    g_pp.closing = true;
    if (g_pp.engaged) {
        HWND prev = g_pp.prevFg;
        const bool mine = GetForegroundWindow() == g_pp.wnd;
        g_pp.engaged = false;
        LONG_PTR ex = GetWindowLongPtrW(g_pp.wnd, GWL_EXSTYLE);
        SetWindowLongPtrW(g_pp.wnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE);
        if (restoreFocus && mine && prev && IsWindow(prev) && IsWindowVisible(prev) && !IsIconic(prev) && prev != g_hwnd && prev != g_isHwnd)
            SetForegroundWindow(prev);
    }
    g_pp.prevFg = nullptr;
    if (g_pp.state == PhonePanelState::Open || g_pp.state == PhonePanelState::Opening) g_pp.state = PhonePanelState::Idle;
    KillTimer(g_pp.wnd, kPpTicketTimer);
    PpArmAnim(0.0f);
}

// The window appears: first frame is one pixel tall, then it grows from the island's bottom edge.
void PpShowNow() {
    if (g_pp.closing) { g_pp.closing = false; PpArmAnim(1.0f); return; }
    if (g_pp.shown) return;
    KillTimer(g_pp.wnd, kPpGraceTimer);
    PpPlace();
    g_pp.reveal = 0;
    g_pp.leaveSince = 0;
    g_pp.shownTick = PpNow();
    SetWindowPos(g_pp.wnd, g_isHwnd ? g_isHwnd : HWND_TOPMOST, g_pp.x, g_pp.y, g_pp.w, g_pp.h, SWP_NOACTIVATE);
    PpApplyReveal();
    if (g_pp.ctl) {
        RECT rc{0, 0, g_pp.w, g_pp.h};
        g_pp.ctl->put_Bounds(rc);
        g_pp.ctl->put_IsVisible(TRUE);
        g_pp.ctl->NotifyParentWindowPositionChanged();
    }
    ICoreWebView2_3* w3 = nullptr;
    if (g_pp.wv && SUCCEEDED(g_pp.wv->QueryInterface(IID_ICoreWebView2_3, (void**)&w3)) && w3) { w3->Resume(); w3->Release(); }
    ShowWindow(g_pp.wnd, SW_SHOWNOACTIVATE);
    g_pp.shown = true;
    g_pp.fgHook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, nullptr, PpForegroundProc, 0, 0, WINEVENT_OUTOFCONTEXT);
    SetTimer(g_pp.wnd, kPpPollTimer, kPpPollMs, nullptr);
    PpArmAnim(1.0f);
}

// The ticket and the browser are both ready (in either order): go.
void PpTryProceed() {
    if (g_pp.state != PhonePanelState::Opening || !g_pp.haveUrl || !g_pp.ctlReady || !g_pp.wnd) return;
    if (g_pp.wv) {
        ICoreWebView2_3* w3 = nullptr;
        if (SUCCEEDED(g_pp.wv->QueryInterface(IID_ICoreWebView2_3, (void**)&w3)) && w3) { w3->Resume(); w3->Release(); }
        g_pp.wv->Navigate(g_pp.url.c_str());
    }
    if (g_pp.shown && g_pp.ctl) {  // A retry under a panel that is already up: the new browser starts hidden.
        RECT rc{0, 0, g_pp.w, g_pp.h};
        g_pp.ctl->put_Bounds(rc);
        g_pp.ctl->put_IsVisible(TRUE);
    }
    g_pp.state = PhonePanelState::Open;
    PpShowNow();
}

// ---- public API ----
// Holo Start (4.17): while Holo Start runs, its floating phone replaces this panel. Requests go to it through
// status\phone_open.json (contract 6), which Holo consumes (PhoneCheckOpenRequest leaves the file alone then).
static bool HoloPhoneRedirect(const wchar_t* view, const wchar_t* pkg) {
    if (!FindWindowW(L"HoloStart.Main", nullptr)) return false;
    std::string p;
    for (const wchar_t* c = pkg; c && *c && p.size() < 200; c++) {
        if ((*c >= L'a' && *c <= L'z') || (*c >= L'A' && *c <= L'Z') || (*c >= L'0' && *c <= L'9') || *c == L'.' || *c == L'_') p += (char)*c;
    }
    const bool mirror = view && !wcscmp(view, L"mirror");
    char json[400];
    snprintf(json, sizeof(json), "{\"v\":1,\"ts\":%llu,\"view\":\"%s\"%s%s%s}", (unsigned long long)WallMs(),
             mirror ? "mirror" : "hub", p.empty() ? "" : ",\"pkg\":\"", p.c_str(), p.empty() ? "" : "\"");
    const std::wstring dst = XferDir() + L"\\phone_open.json", tmp = dst + L".holo.tmp";
    HANDLE h = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) return false;
    DWORD wrote = 0;
    const BOOL ok = WriteFile(h, json, (DWORD)strlen(json), &wrote, nullptr);
    CloseHandle(h);
    if (!ok || !MoveFileExW(tmp.c_str(), dst.c_str(), MOVEFILE_REPLACE_EXISTING)) {
        DeleteFileW(tmp.c_str());
        return false;
    }
    return true;
}

void OpenPhonePanel(const wchar_t* view, const wchar_t* pkg) {
    if (HoloPhoneRedirect(view, pkg)) return;
    PpOpen(view, pkg, false);
}

void PpOpen(const wchar_t* view, const wchar_t* pkg, bool retry) {
    g_pp.retried = retry;
    g_pp.cfg = PpReadSettings();
    if (!g_pp.cfg.enabled || g_fullscreen || g_hidden || !g_isHwnd) return;
    if (g_pp.state == PhonePanelState::Opening) return;  // A request is already waiting for its ticket.
    const bool mirror = view && !wcscmp(view, L"mirror");
    std::wstring p = pkg ? pkg : L"";
    if (!mirror || !PpSafeToken(p, 1, 200, true)) p.clear();  // Package names are letters, digits, dots, underscores.
    if (p.find(L'~') != std::wstring::npos || p.find(L'-') != std::wstring::npos) p.clear();
    g_pp.view = mirror ? L"mirror" : L"hub";
    g_pp.pkg = p;
    g_pp.state = PhonePanelState::Opening;
    g_pp.haveUrl = false;
    g_pp.unavailText.clear();
    g_pp.unavailTick = 0;

    PpEnsureWindow();
    if (!g_pp.wnd) { PpSetUnavailable(L"Phone panel unavailable: no window"); return; }
    KillTimer(g_pp.wnd, kPpGraceTimer);
    if (!g_pp.shown) {
        HWND fg = GetForegroundWindow();
        g_pp.prevFg = (fg && fg != g_hwnd && fg != g_isHwnd && fg != g_pp.wnd) ? fg : nullptr;
    }

    // The request first, so the agent starts its server while the browser starts.
    g_pp.nonce = PpRandomHex(16);
    std::wstring body = L"{\"v\":1,\"ts\":" + std::to_wstring(WallMs()) + L",\"nonce\":\"" + g_pp.nonce +
                        L"\",\"action\":\"panel_open\",\"view\":\"" + g_pp.view + L"\"";
    if (!g_pp.pkg.empty()) body += L",\"pkg\":\"" + g_pp.pkg + L"\"";
    body += L"}";
    const std::wstring dir = XferBase() + L"\\control\\phone";
    SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
    const std::wstring file = dir + L"\\" + PpRandomHex(8) + L".json";
    if (!WriteFileAtomic(file, Utf8(body))) { PpSetUnavailable(L"Phone panel unavailable: cannot write the request"); return; }

    g_pp.waitDeadline = PpNow() + (ULONGLONG)g_pp.cfg.ticketWaitMs;
    SetTimer(g_pp.wnd, kPpTicketTimer, kPpTicketPollMs, nullptr);
    PpStartController();
}

void ClosePhonePanel() {
    if (!g_pp.wnd) return;
    if (g_pp.shown) PpHide(true);
    else if (g_pp.state == PhonePanelState::Opening) {  // Still waiting: give up quietly.
        KillTimer(g_pp.wnd, kPpTicketTimer);
        g_pp.state = PhonePanelState::Idle;
        SetTimer(g_pp.wnd, kPpGraceTimer, (UINT)std::max(1, g_pp.cfg.graceSec) * 1000u, nullptr);
    }
}

void TogglePhonePanel(const wchar_t* view, const wchar_t* pkg) {
    if (HoloPhoneRedirect(view, pkg)) return;
    const bool mirror = view && !wcscmp(view, L"mirror");
    const std::wstring want = mirror ? L"mirror" : L"hub";
    if (g_pp.wnd && (g_pp.shown || g_pp.state == PhonePanelState::Opening) && !g_pp.closing && g_pp.view == want) {
        ClosePhonePanel();
        return;
    }
    OpenPhonePanel(view, pkg);
}

bool PhonePanelVisible() { return g_pp.wnd && (g_pp.shown || g_pp.state == PhonePanelState::Opening); }
PhonePanelState PhonePanelStatus() { return g_pp.state; }
ULONGLONG PhonePanelUnavailableTick() { return g_pp.state == PhonePanelState::Unavailable ? g_pp.unavailTick : 0; }
const wchar_t* PhonePanelUnavailableText() { return g_pp.unavailText.c_str(); }

void PhonePanelShutdown() {
    if (g_pp.fgHook) { UnhookWinEvent(g_pp.fgHook); g_pp.fgHook = nullptr; }
    if (g_pp.wnd) {
        KillTimer(g_pp.wnd, kPpPollTimer);
        KillTimer(g_pp.wnd, kPpAnimTimer);
        KillTimer(g_pp.wnd, kPpTicketTimer);
        KillTimer(g_pp.wnd, kPpGraceTimer);
        ShowWindow(g_pp.wnd, SW_HIDE);
    }
    g_pp.state = PhonePanelState::Idle;
    g_pp.shown = g_pp.closing = g_pp.engaged = false;
    PpDestroyWebView();
    // A creation still in flight calls back once (and closes what it gets): pump until it has, never longer than 2 s.
    const ULONGLONG until = PpNow() + 2000;
    while ((g_pp.envPending || g_pp.ctlPending) && PpNow() < until) {
        MSG m;
        while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Sleep(10);
    }
    PpDestroyWindow();
    if (g_pp.classes) {
        UnregisterClassW(kPpClass, GetModuleHandleW(nullptr));
        UnregisterClassW(kPpHostClass, GetModuleHandleW(nullptr));
        g_pp.classes = false;
    }
    if (g_pp.loader && !g_pp.envPending && !g_pp.ctlPending) { FreeLibrary(g_pp.loader); g_pp.loader = nullptr; }
}
