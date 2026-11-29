# Source edit of radial\lookup.inc (2026-11-29, after edit-lookup-objects.py): read the text in a picture with a
# sandboxed OCR helper BEFORE asking the vision model.
#
# A picture used to go to the vision model (qwen3.5:4b on the CPU, 24-30 s). Now:
#   1. the picture is captured as a PNG (up to 1280 px) and sent over a named pipe to radial\ocr-helper\ocr_helper.py
#      (OCRia-nano-1 through liteparse), which runs in an AppContainer with no capabilities (no network, no files
#      but D:\lookup\ocr read-only), inside a job object (kill on close, 2 processes, 2 GB), started lazily on the
#      first picture and gone after "ocrIdleSeconds" without one. The pipe's ACL is this user + that AppContainer.
#   2. enough text (>= "ocrMinWords", Latin script only): popover shows a "Text in picture" card and the
#      text model (the one sentences use, plain text, streamed) explains it in an "Explanation" card.
#   3. little or no text, a non-Latin script (Hindi), the helper missing / failing / too slow: the vision path as
#      before; the reason goes to D:\lookup\lookup.log.
# Also edits patch-lookup.py (settings: ocrEnabled, ocrMinWords, ocrIdleSeconds).
# Idempotent: a second run changes nothing.
import os

here = os.path.dirname(os.path.abspath(__file__))
MARK = 'LkOcrHelper'


def edit(path, fn):
    s = open(path, encoding='utf-8').read()
    if fn.__name__ == 'inc' and MARK in s:
        print('lookup.inc: already applied')
        return
    if fn.__name__ == 'patch' and 'ocrEnabled' in s:
        print('patch-lookup.py: already applied')
        return
    s = fn(s)
    open(path, 'w', encoding='utf-8', newline='').write(s)
    print(os.path.basename(path), ': edited')


def rep_in(s, a, b, count=1):
    n = s.count(a)
    assert n == count, (n, a[:90])
    return s.replace(a, b)


# ----------------------------------------------------------------------------------------------------------
OCR_BLOCK = r'''#include <sddl.h>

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

'''


def inc(s):
    # 1. the picture's rectangle travels with the job
    s = rep_in(s, '    std::string body;  // chat: the /api/chat request\n};',
               '    std::string body;  // chat: the /api/chat request\n    RECT rect{};       // Image: where the picture is on screen\n};')
    # 2. capture as PNG too
    s = rep_in(s, 'static bool LkCaptureJpeg(RECT r, int side, std::string& jpeg) {',
               'static bool LkCaptureEnc(RECT r, int side, std::string& jpeg, bool png) {')
    s = rep_in(s, '''                if (bmp.Save(st, &kJpeg, &ep) == gp::Ok) {''',
               '''                static const CLSID kPng = {0x557cf406, 0x1a04, 0x11d3,
                                           {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
                if (bmp.Save(st, png ? &kPng : &kJpeg, png ? nullptr : &ep) == gp::Ok) {''')
    s = rep_in(s, '''    if (!ok) jpeg.clear();
    return ok;
}
''', '''    if (!ok) jpeg.clear();
    return ok;
}

static bool LkCaptureJpeg(RECT r, int side, std::string& jpeg) {
    return LkCaptureEnc(r, side, jpeg, false);
}
''')
    # 3. message kind
    s = rep_in(s, 'enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai, ChatPartial, ChatDone };',
               'enum class LkKind { NotFound, Word, Dict, Wiki, AiStatus, AiPartial, Ai, ChatPartial, ChatDone, OcrText };')
    # 4. the text prompt for OCR'd text
    s = rep_in(s, '''    const bool plainPhrase = mode == LkMode::Phrase && !LkHasNonLatin(word);''',
               '''    const bool ocrImage = mode == LkMode::Image;  // text read from a picture
    const bool plainPhrase = (mode == LkMode::Phrase || ocrImage) && !LkHasNonLatin(word);''')
    s = rep_in(s, '''    } else if (plainPhrase) {
        prompt = L"Text: \\"" + word + L"\\"\\n";''', '''    } else if (ocrImage) {
        prompt = L"This text was read by OCR (so it may contain small mistakes) from a picture on the user's "
                 L"screen:\\n\\"" + word + L"\\"\\nIn two to four short sentences of plain English, say what the "
                 L"picture seems to be and what the text says and means, including any jargon or hard word in "
                 L"it. No preamble.";
        predict = std::clamp(150 + (int)word.size() / 3, 150, 400);
    } else if (plainPhrase) {
        prompt = L"Text: \\"" + word + L"\\"\\n";''')
    # 5. the OCR block, before the Ai thread
    s = rep_in(s, 'static DWORD WINAPI LkAiThread(LPVOID p) {', OCR_BLOCK + 'static DWORD WINAPI LkAiThread(LPVOID p) {')
    # 6. the picture branch of the lookup
    s = rep_in(s, '''        vj->context = hit.context;
        LkStartThread(LkVisionThread, vj);
        return;''', '''        vj->context = hit.context;
        vj->rect = hit.rect;
        LkStartThread(LkPictureThread, vj);
        return;''')
    # 7. popover state, messages, drawing, follow-up chat
    s = rep_in(s, '    std::wstring aiMeaning, aiTranslation;     // Native and Phrase answers\n',
               '    std::wstring aiMeaning, aiTranslation;     // Native and Phrase answers\n'
               '    std::wstring ocrText;                      // Image: the text OCR read in the picture\n')
    s = rep_in(s, '            g_pop.picture.reset();\n            if (g_pop.mode == LkMode::Image) {',
               '            g_pop.picture.reset();\n            g_pop.ocrText.clear();\n            if (g_pop.mode == LkMode::Image) {')
    s = rep_in(s, '        case LkKind::AiStatus:\n            if (g_pop.ai == LkState::Pending) g_pop.aiText = m->a;\n            break;',
               '        case LkKind::AiStatus:\n            if (g_pop.ai == LkState::Pending) g_pop.aiText = m->a;\n            break;\n'
               '        case LkKind::OcrText:  // the picture has text: show it, the explanation follows\n'
               '            g_pop.ocrText = m->a;\n'
               '            if (g_pop.ai == LkState::Pending) g_pop.aiText = L"Thinking\\x2026";\n'
               '            break;')
    s = rep_in(s, '''        cardBegin(2);
        label(L"What it shows \\x00B7 local model");
        const std::wstring& t = g_pop.aiText;''', '''        if (!g_pop.ocrText.empty()) {
            cardBegin(1);
            label(L"Text in picture \\x00B7 OCRia");
            const std::wstring& o = g_pop.ocrText;
            y += text(o, LkFont(o, 13 * s, gp::FontStyleRegular), kLkFg, x0, cw, 6);
            cardEnd(1);
        }
        cardBegin(2);
        label(g_pop.ocrText.empty() ? L"What it shows \\x00B7 local model"
                                    : L"Explanation \\x00B7 local model");
        const std::wstring& t = g_pop.aiText;''')
    # follow-up chat: text-only with the text model when the picture was read by OCR
    s = rep_in(s, '''    if (img) {
        first = L"Here is a picture from my screen. What does it show?";''', '''    const bool ocr = img && !g_pop.ocrText.empty();
    if (ocr) {
        first = L"Here is text that OCR read from a picture on my screen (it may contain small mistakes):\\n\\"" +
                g_pop.ocrText + L"\\"\\nWhat is it, and what does it say?";
    } else if (img) {
        first = L"Here is a picture from my screen. What does it show?";''')
    s = rep_in(s, '    if (img && !g_pop.jpeg.empty()) {\n        u.pop_back();',
               '    if (img && !ocr && !g_pop.jpeg.empty()) {\n        u.pop_back();')
    s = rep_in(s, '''    return std::string("{\\"model\\":\\"") + kLookupVisionModel +
           "\\",\\"messages\\":[" + msgs''', '''    return std::string("{\\"model\\":\\"") + (ocr ? kLookupModel : kLookupVisionModel) +
           "\\",\\"messages\\":[" + msgs''')
    # 8. unload: kill the helper
    s = rep_in(s, 'static void LookupShutdownUi() {\n    g_lookupQuit = true;\n',
               'static void LookupShutdownUi() {\n    g_lookupQuit = true;\n    LkOcrKill();\n')
    return s


def patch(s):
    s = rep_in(s, '''  $description: Like macOS Lookup - tap with three fingers on a word (or a selection) for the dictionary, Wikipedia and the local model. Set the Windows three-finger tap to "Nothing"
*/''', '''  $description: Like macOS Lookup - tap with three fingers on a word (or a selection) for the dictionary, Wikipedia and the local model. Set the Windows three-finger tap to "Nothing"
- ocrEnabled: true
  $name: Lookup reads the text in a picture first
  $description: A sandboxed OCR helper (OCRia-nano-1, no network) reads the picture; if it finds text the fast text model explains it, otherwise the slower vision model describes the picture. Needs install-ocr.ps1 (in the radial folder) to have been run
- ocrMinWords: 4
  $name: Words of text that count as "text in the picture"
  $description: Fewer words than this and the picture goes to the vision model instead (1-50)
- ocrIdleSeconds: 120
  $name: OCR helper stops after this many idle seconds
  $description: The helper starts on the first picture lookup and keeps the OCR model in memory (about 150 MB) until this long after the last one (10-3600)
*/''')
    s = rep_in(s, '    bool touchpadGesture = true;\\n    bool lookupTap = true;\\n};',
               # fields before lookupTap: patch-spotlight.py anchors on "lookupTap = true;\n};"
               '    bool touchpadGesture = true;\\n    bool ocrEnabled = true;\\n'
               '    int ocrMinWords = 4;\\n    int ocrIdleSeconds = 120;\\n    bool lookupTap = true;\\n};')
    s = rep_in(s, '''    "    s.lookupTap = Wh_GetIntSetting(L\\"lookupTap\\") != 0;\\n")''',
               '''    "    s.lookupTap = Wh_GetIntSetting(L\\"lookupTap\\") != 0;\\n"
    "    s.ocrEnabled = Wh_GetIntSetting(L\\"ocrEnabled\\") != 0;\\n"
    "    s.ocrMinWords = std::clamp(Wh_GetIntSetting(L\\"ocrMinWords\\"), 1, 50);\\n"
    "    s.ocrIdleSeconds = std::clamp(Wh_GetIntSetting(L\\"ocrIdleSeconds\\"), 10, 3600);\\n")''')
    return s


edit(os.path.join(here, 'lookup.inc'), inc)
edit(os.path.join(here, 'patch-lookup.py'), patch)
