// ==WindhawkMod==
// @id              start-phone
// @name            Start phone panel
// @description     The phone hub inside Start: status, quick actions, newest phone notifications and the phone's apps, driven by the PCTracker agent
// @version         1.0
// @author          local
// @include         StartMenuExperienceHost.exe
// @architecture    x86-64
// @compilerOptions -lole32 -loleaut32 -lruntimeobject -lshcore -lwindowsapp -luser32 -lshell32 -lbcrypt
// ==/WindhawkMod==

// ==WindhawkModSettings==
/*
- placement: auto
  $name: Where the panel sits
  $description: >-
    auto = beside Start (right, then left) when the host window has room there, otherwise over the left (pinned)
    column. The panel never covers the All apps list in the side-by-side layout. right / left force one side
    (it may be clipped if Start's host window has no room), pinned always uses the left column.
  $options:
  - auto: Automatic
  - right: Right of Start
  - left: Left of Start
  - pinned: Over the pinned column
- panelWidth: 356
  $name: Panel width (DIP, 280 to 520)
- panelGap: 8
  $name: Gap between Start and the panel (DIP, 0 to 40)
- maxNotifs: 5
  $name: Notifications shown (0 to 8)
- showApps: true
  $name: Show the phone's apps
- maxApps: 24
  $name: Apps shown (4 to 60)
- refreshSec: 3
  $name: Refresh interval while Start is open (seconds, 1 to 30)
*/
// ==/WindhawkModSettings==

// Replaces local@start-phone-spike. Same attach pattern (proven by 20 Start open/close cycles + 3 Explorer
// restarts, SPIKE-START-PHONE.md): one worker thread waits for this process's CoreWindow, a short WH_CALLWNDPROC
// hook + one SendMessageTimeout(3 s) runs HookOnUiThread on the UI thread, then the hook is removed. No hook stays,
// nothing in Explorer, no SendMessage inside a hook. We only Append our own Grid#WhPhonePanel as the LAST child of
// Grid#AnimationRoot and RemoveAt it on unload. Nothing system is collapsed, moved, restyled or reparented.
//
// Placement (the spike overlapped the right edge, which is the All apps column in this machine's side-by-side
// layout: Grid#SideBySidePinnedWrapper = 620* pinned | 380* All apps, FrameRoot 1040 wide): the panel is OUR own
// element and is only moved with its own HorizontalAlignment / Margin / RenderTransform. "auto" tries beside the
// frame (right, then left) and checks with TransformToVisual that it lies inside the enclosing ScrollViewer's
// viewport; if there is no room it falls back to the left (pinned) column, never the All apps column.
//
// Data in : %LOCALAPPDATA%\PCTracker\status\island.json ("phone" object, contract 1), status\phone_actions.json
//           (results, contract 3), phone_window\apps\apps.json + icons\<sha256(pkg)[:32]>.png (contract 2)
// Data out: control\phone\<nonce>.json = {"v":1,"ts":ms,"nonce":hex,"action":...} (contract 3), temp + rename.

#include <windows.h>
#include <bcrypt.h>
#include <shlobj.h>
#undef GetCurrentTime
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.UI.h>
#include <winrt/Windows.UI.Core.h>
#include <winrt/Windows.UI.Xaml.h>
#include <winrt/Windows.UI.Xaml.Controls.h>
#include <winrt/Windows.UI.Xaml.Controls.Primitives.h>
#include <winrt/Windows.UI.Xaml.Markup.h>
#include <winrt/Windows.UI.Xaml.Media.h>
#include <winrt/Windows.UI.Xaml.Media.Imaging.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <functional>
#include <string>
#include <vector>

using namespace winrt::Windows::UI::Xaml;

namespace {

constexpr wchar_t kPanelName[] = L"WhPhonePanel";

struct Settings {
    int placement = 0;  // 0 auto, 1 right, 2 left, 3 pinned
    int panelWidth = 356, panelGap = 8, maxNotifs = 5, showApps = 1, maxApps = 24, refreshSec = 3;
} g_set;

HANDLE g_setupThread = nullptr;
HANDLE g_stopEvent = nullptr;
HWND g_coreWindow = nullptr;
UINT g_runMessage = 0;

bool g_hooked = false;
winrt::event_token g_visibilityToken{};
winrt::event_token g_activatedToken{};
DispatcherTimer g_timer{nullptr};
bool g_visible = false;

std::string g_lastNonce;       // last action sent, to show its result from phone_actions.json
ULONGLONG g_noteUntil = 0;     // wall ms until which the note line stays
std::wstring g_notifSig;
std::string g_appsSig;
std::atomic<bool> g_resetSigs{false};  // set by Wh_ModSettingsChanged, consumed on the UI thread
bool g_ringOn = false, g_hotspotOn = false;  // no status for these in island.json: local toggle memory

int ClampInt(int v, int lo, int hi) { return v < lo ? lo : (v > hi ? hi : v); }

void LoadSettings() {
    Settings s;
    PCWSTR p = Wh_GetStringSetting(L"placement");
    if (p) {
        if (!wcscmp(p, L"right")) s.placement = 1;
        else if (!wcscmp(p, L"left")) s.placement = 2;
        else if (!wcscmp(p, L"pinned")) s.placement = 3;
        Wh_FreeStringSetting(p);
    }
    s.panelWidth = ClampInt(Wh_GetIntSetting(L"panelWidth") ? Wh_GetIntSetting(L"panelWidth") : 356, 280, 520);
    s.panelGap = ClampInt(Wh_GetIntSetting(L"panelGap"), 0, 40);
    s.maxNotifs = ClampInt(Wh_GetIntSetting(L"maxNotifs"), 0, 8);
    s.showApps = Wh_GetIntSetting(L"showApps") ? 1 : 0;
    s.maxApps = ClampInt(Wh_GetIntSetting(L"maxApps") ? Wh_GetIntSetting(L"maxApps") : 24, 4, 60);
    s.refreshSec = ClampInt(Wh_GetIntSetting(L"refreshSec") ? Wh_GetIntSetting(L"refreshSec") : 3, 1, 30);
    g_set = s;
}

// ---------------------------------------------------------------- helpers

std::wstring Wide(const std::string& s) {
    if (s.empty()) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

std::wstring LocalAppData() {
    wchar_t buf[MAX_PATH] = {};
    GetEnvironmentVariableW(L"LOCALAPPDATA", buf, MAX_PATH);
    return buf;
}

std::wstring AgentPath(const wchar_t* rel) { return LocalAppData() + L"\\PCTracker\\" + rel; }

bool ReadFileBytes(const std::wstring& path, std::string& out, DWORD maxBytes, bool quiet = false) {
    HANDLE h = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                           nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) {
        if (!quiet) Wh_Log(L"read failed (%lu): %s", GetLastError(), path.c_str());
        return false;
    }
    LARGE_INTEGER size{};
    if (!GetFileSizeEx(h, &size) || size.QuadPart > maxBytes) {
        CloseHandle(h);
        return false;
    }
    out.resize((size_t)size.QuadPart);
    DWORD got = 0;
    bool ok = out.empty() || (ReadFile(h, out.data(), (DWORD)out.size(), &got, nullptr) && got == out.size());
    CloseHandle(h);
    return ok;
}

ULONGLONG WallMs() {
    FILETIME ft;
    GetSystemTimeAsFileTime(&ft);
    return ((((ULONGLONG)ft.dwHighDateTime << 32) | ft.dwLowDateTime) - 116444736000000000ULL) / 10000ULL;
}

// ---- tolerant scanners for the agent's own JSON (not a parser: "key" : value, objects found by brace matching)

// Position of the value after "key" ':' (only a real key: must be followed by a colon), or npos.
size_t FindKey(const std::string& s, const char* key, size_t from = 0, size_t to = std::string::npos) {
    std::string k = std::string("\"") + key + "\"";
    if (to > s.size()) to = s.size();
    while (true) {
        size_t at = s.find(k, from);
        if (at == std::string::npos || at >= to) return std::string::npos;
        size_t p = at + k.size();
        while (p < s.size() && (s[p] == ' ' || s[p] == '\t' || s[p] == '\r' || s[p] == '\n')) p++;
        if (p < s.size() && s[p] == ':') {
            p++;
            while (p < s.size() && (s[p] == ' ' || s[p] == '\t' || s[p] == '\r' || s[p] == '\n')) p++;
            return p;
        }
        from = at + k.size();
    }
}

int JsonInt(const std::string& s, const char* key, int dflt) {  // null or missing -> dflt
    size_t at = FindKey(s, key);
    if (at == std::string::npos || at >= s.size()) return dflt;
    if (s[at] < '0' || s[at] > '9') return dflt;
    return atoi(s.c_str() + at);
}

long long JsonLL(const std::string& s, const char* key) {
    size_t at = FindKey(s, key);
    if (at == std::string::npos || at >= s.size() || s[at] < '0' || s[at] > '9') return 0;
    return _atoi64(s.c_str() + at);
}

int JsonBool(const std::string& s, const char* key, int dflt) {  // 1 / 0 / dflt for null or missing
    size_t at = FindKey(s, key);
    if (at == std::string::npos) return dflt;
    if (s.compare(at, 4, "true") == 0) return 1;
    if (s.compare(at, 5, "false") == 0) return 0;
    return dflt;
}

void AppendUtf8(std::string& out, unsigned cp) {
    if (cp < 0x80) out += (char)cp;
    else if (cp < 0x800) { out += (char)(0xC0 | (cp >> 6)); out += (char)(0x80 | (cp & 0x3F)); }
    else if (cp < 0x10000) { out += (char)(0xE0 | (cp >> 12)); out += (char)(0x80 | ((cp >> 6) & 0x3F)); out += (char)(0x80 | (cp & 0x3F)); }
    else { out += (char)(0xF0 | (cp >> 18)); out += (char)(0x80 | ((cp >> 12) & 0x3F)); out += (char)(0x80 | ((cp >> 6) & 0x3F)); out += (char)(0x80 | (cp & 0x3F)); }
}

// String value at `at` (a '"'), escapes decoded, as UTF-8.
std::string JsonStrAt(const std::string& s, size_t at, size_t* end = nullptr) {
    std::string out;
    if (at >= s.size() || s[at] != '"') return out;
    for (size_t i = at + 1; i < s.size(); i++) {
        char c = s[i];
        if (c == '\\' && i + 1 < s.size()) {
            char e = s[++i];
            switch (e) {
                case 'n': out += '\n'; break;
                case 't': out += ' '; break;
                case 'r': break;
                case 'b': case 'f': break;
                case 'u': {
                    if (i + 4 < s.size()) {
                        unsigned cp = (unsigned)strtoul(s.substr(i + 1, 4).c_str(), nullptr, 16);
                        i += 4;
                        if (cp >= 0xD800 && cp < 0xDC00 && i + 6 < s.size() && s[i + 1] == '\\' && s[i + 2] == 'u') {
                            unsigned lo = (unsigned)strtoul(s.substr(i + 3, 4).c_str(), nullptr, 16);
                            if (lo >= 0xDC00 && lo < 0xE000) { cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00); i += 6; }
                        }
                        AppendUtf8(out, cp);
                    }
                    break;
                }
                default: out += e;
            }
            continue;
        }
        if (c == '"') { if (end) *end = i + 1; return out; }
        out += c;
    }
    return out;
}

std::string JsonStr(const std::string& s, const char* key) {
    size_t at = FindKey(s, key);
    return at == std::string::npos ? std::string() : JsonStrAt(s, at);
}

// The balanced {...} or [...] starting at `at` (strings skipped). Empty when unbalanced.
std::string BalancedAt(const std::string& s, size_t at, size_t* end = nullptr) {
    if (at >= s.size() || (s[at] != '{' && s[at] != '[')) return "";
    int depth = 0;
    for (size_t i = at; i < s.size(); i++) {
        char c = s[i];
        if (c == '"') {
            for (i++; i < s.size() && s[i] != '"'; i++) if (s[i] == '\\') i++;
            continue;
        }
        if (c == '{' || c == '[') depth++;
        else if (c == '}' || c == ']') {
            if (--depth == 0) { if (end) *end = i + 1; return s.substr(at, i + 1 - at); }
        }
    }
    return "";
}

std::string JsonEscape(const std::string& s) {
    std::string o;
    for (unsigned char c : s) {
        if (c == '"') o += "\\\"";
        else if (c == '\\') o += "\\\\";
        else if (c < 0x20) o += ' ';
        else o += (char)c;
    }
    return o;
}

std::string Sha256Hex32(const std::string& s) {  // first 32 hex chars of sha256 (the agent's icon file name)
    BCRYPT_ALG_HANDLE alg = nullptr;
    if (BCryptOpenAlgorithmProvider(&alg, BCRYPT_SHA256_ALGORITHM, nullptr, 0) != 0) return "";
    UCHAR dig[32] = {};
    NTSTATUS st = BCryptHash(alg, nullptr, 0, (PUCHAR)s.data(), (ULONG)s.size(), dig, 32);
    BCryptCloseAlgorithmProvider(alg, 0);
    if (st != 0) return "";
    static const char* hex = "0123456789abcdef";
    std::string o;
    for (int i = 0; i < 16; i++) { o += hex[dig[i] >> 4]; o += hex[dig[i] & 15]; }
    return o;
}

// ---------------------------------------------------------------- data

struct Notif {
    std::string key;
    std::wstring app, title, text;
    long long ts = 0;
    bool canReply = false;
};

struct PhoneData {
    bool have = false;      // "phone" object present
    int connected = 0, battery = -1, charging = 0, dnd = 0, unread = 0;
    std::wstring latestApp, latestTitle, callState, callName;
    std::vector<Notif> notifs;
};

PhoneData ReadPhone() {
    PhoneData d;
    std::string json;
    if (!ReadFileBytes(AgentPath(L"status\\island.json"), json, 512 * 1024, true)) return d;
    size_t p = FindKey(json, "phone");
    if (p == std::string::npos) return d;
    std::string ph = BalancedAt(json, p);
    if (ph.empty()) return d;
    d.have = true;
    d.connected = JsonBool(ph, "connected", 0);
    d.battery = JsonInt(ph, "battery", -1);
    d.charging = JsonBool(ph, "charging", 0);
    d.dnd = JsonBool(ph, "dnd", 0);
    d.unread = JsonInt(ph, "unread", 0);
    size_t l = FindKey(ph, "latest");
    if (l != std::string::npos) {
        std::string o = BalancedAt(ph, l);
        d.latestApp = Wide(JsonStr(o, "app"));
        d.latestTitle = Wide(JsonStr(o, "title"));
    }
    size_t c = FindKey(ph, "call");
    if (c != std::string::npos) {
        std::string o = BalancedAt(ph, c);
        d.callState = Wide(JsonStr(o, "state"));
        d.callName = Wide(JsonStr(o, "name"));
    }
    size_t n = FindKey(ph, "notifs");
    if (n != std::string::npos && n < ph.size() && ph[n] == '[') {
        std::string arr = BalancedAt(ph, n);
        size_t at = 1;
        while ((int)d.notifs.size() < g_set.maxNotifs && at < arr.size()) {
            size_t b = arr.find('{', at);
            if (b == std::string::npos) break;
            size_t end = b;
            std::string o = BalancedAt(arr, b, &end);
            if (o.empty()) break;
            at = end;
            Notif nt;
            nt.key = JsonStr(o, "key");
            if (nt.key.empty() || nt.key.size() > 200) continue;
            nt.app = Wide(JsonStr(o, "app"));
            nt.title = Wide(JsonStr(o, "title"));
            nt.text = Wide(JsonStr(o, "text"));
            nt.ts = JsonLL(o, "ts");
            nt.canReply = JsonBool(o, "canReply", 0) != 0;
            d.notifs.push_back(std::move(nt));
        }
    }
    return d;
}

struct AppTile {
    std::string pkg;
    std::wstring label;
    std::wstring iconPath;  // empty -> letter fallback
};

bool PkgOk(const std::string& pkg) {  // only a dotted Android package name
    if (pkg.empty() || pkg.size() > 200) return false;
    for (char c : pkg) {
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '.' || c == '_')) return false;
    }
    return true;
}

std::vector<AppTile> ReadApps() {
    std::vector<AppTile> out;
    const std::wstring root = AgentPath(L"phone_window\\apps\\");
    std::string json;
    if (!ReadFileBytes(root + L"apps.json", json, 2 * 1024 * 1024, true)) return out;
    size_t at = 0;
    {   // agent shape {"v":1,"stamp":..,"apps":[...]}: scan inside the array; a bare list still works
        size_t k = json.find("\"apps\"");
        if (k != std::string::npos) {
            size_t lb = json.find('[', k);
            if (lb != std::string::npos) at = lb + 1;
        }
    }
    while ((int)out.size() < g_set.maxApps) {
        size_t b = json.find('{', at);
        if (b == std::string::npos) break;
        size_t end = b;
        std::string o = BalancedAt(json, b, &end);
        if (o.empty()) break;
        at = end;
        AppTile t;
        t.pkg = JsonStr(o, "pkg");
        t.label = Wide(JsonStr(o, "label"));
        if (!PkgOk(t.pkg) || t.label.empty()) continue;
        if (JsonBool(o, "icon", 0)) {
            std::string h = Sha256Hex32(t.pkg);
            if (!h.empty()) t.iconPath = root + L"icons\\" + Wide(h) + L".png";
        }
        out.push_back(std::move(t));
    }
    return out;
}

std::string FileStamp(const std::wstring& path) {
    WIN32_FILE_ATTRIBUTE_DATA a{};
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &a)) return "-";
    return std::to_string(a.nFileSizeLow) + ":" + std::to_string(a.ftLastWriteTime.dwLowDateTime);
}

// ---------------------------------------------------------------- actions (contract 3)

// Spools one request. `extra` is already JSON ("\"on\":true" or ""). Returns the nonce, empty on failure.
std::string SendAction(const char* action, const std::string& extra) {
    unsigned char rnd[16] = {};
    if (BCryptGenRandom(nullptr, rnd, 16, BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0) return "";
    static const char* hex = "0123456789abcdef";
    std::string nonce;
    for (int i = 0; i < 16; i++) { nonce += hex[rnd[i] >> 4]; nonce += hex[rnd[i] & 15]; }
    const std::wstring dir = AgentPath(L"control\\phone");
    SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
    std::string json = "{\"v\":1,\"ts\":" + std::to_string(WallMs()) + ",\"nonce\":\"" + nonce + "\",\"action\":\"" +
                       action + "\"" + (extra.empty() ? "" : "," + extra) + "}";
    const std::wstring name = Wide(nonce);
    const std::wstring tmp = dir + L"\\" + name + L".tmp", fin = dir + L"\\" + name + L".json";
    HANDLE h = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (h == INVALID_HANDLE_VALUE) {
        Wh_Log(L"action write failed (%lu)", GetLastError());
        return "";
    }
    DWORD wrote = 0;
    bool ok = WriteFile(h, json.data(), (DWORD)json.size(), &wrote, nullptr) != 0 && wrote == json.size();
    CloseHandle(h);
    if (!ok || !MoveFileExW(tmp.c_str(), fin.c_str(), MOVEFILE_REPLACE_EXISTING)) {
        DeleteFileW(tmp.c_str());
        return "";
    }
    Wh_Log(L"queued %S", action);  // privacy (D64): action name only, never titles or text
    return nonce;
}

// ---------------------------------------------------------------- XAML

FrameworkElement FindNamed(FrameworkElement const& root, PCWSTR name) {
    if (!root) return nullptr;
    if (root.Name() == name) return root;
    int count = Media::VisualTreeHelper::GetChildrenCount(root);
    for (int i = 0; i < count; i++) {
        auto child = Media::VisualTreeHelper::GetChild(root, i).try_as<FrameworkElement>();
        if (auto found = FindNamed(child, name)) return found;
    }
    return nullptr;
}

Controls::Grid GetAnimationRoot() {
    auto window = Window::Current();
    if (!window) return nullptr;
    return FindNamed(window.Content().try_as<FrameworkElement>(), L"AnimationRoot").try_as<Controls::Grid>();
}

Controls::Grid FindPanel(Controls::Grid const& animationRoot) {
    for (auto const& child : animationRoot.Children()) {
        if (auto fe = child.try_as<FrameworkElement>()) {
            if (fe.Name() == kPanelName) return fe.try_as<Controls::Grid>();
        }
    }
    return nullptr;
}

// PH6: dark, flat, Start's colours: surface black 77%, tiles #1F1F1F, text white / muted, hairline white 10%, 12 px radius.
const wchar_t* kPanelXaml = LR"XAML(
<Grid xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
      xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
      x:Name="WhPhonePanel" Width="356" HorizontalAlignment="Right" VerticalAlignment="Stretch"
      Padding="14" CornerRadius="12" Canvas.ZIndex="50"
      Background="#C4000000" BorderBrush="#1AFFFFFF" BorderThickness="1">
  <Grid.RowDefinitions>
    <RowDefinition Height="Auto"/><RowDefinition Height="Auto"/><RowDefinition Height="Auto"/>
    <RowDefinition Height="*"/><RowDefinition Height="Auto"/><RowDefinition Height="Auto"/>
  </Grid.RowDefinitions>
  <Grid Grid.Row="0" Margin="0,0,0,10">
    <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
    <StackPanel>
      <TextBlock x:Name="PhTitle" Text="Phone" Foreground="White" FontSize="16" FontWeight="SemiBold"
                 FontFamily="Segoe UI Variable Text"/>
      <TextBlock x:Name="PhSub" Text="" Foreground="#99E4E4E4" FontSize="12" TextWrapping="Wrap" Margin="0,2,0,0"/>
    </StackPanel>
    <StackPanel Grid.Column="1" HorizontalAlignment="Right" VerticalAlignment="Center">
      <TextBlock x:Name="PhBatText" Text="" Foreground="White" FontSize="13" HorizontalAlignment="Right"/>
      <ProgressBar x:Name="PhBat" Width="64" Height="4" Minimum="0" Maximum="100" Value="0" Margin="0,4,0,0"
                   Foreground="#E4E4E4" Background="#33FFFFFF"/>
    </StackPanel>
  </Grid>
  <Grid Grid.Row="1" Margin="0,0,0,10">
    <Grid.ColumnDefinitions>
      <ColumnDefinition Width="*"/><ColumnDefinition Width="*"/><ColumnDefinition Width="*"/><ColumnDefinition Width="*"/>
    </Grid.ColumnDefinitions>
    <Button x:Name="PhDnd" Grid.Column="0" Content="DND" HorizontalAlignment="Stretch" Margin="0,0,6,0"
            Background="#1F1F1F" Foreground="White" BorderThickness="0" CornerRadius="8" Padding="4,8" FontSize="12"/>
    <Button x:Name="PhRing" Grid.Column="1" Content="Ring" HorizontalAlignment="Stretch" Margin="0,0,6,0"
            Background="#1F1F1F" Foreground="White" BorderThickness="0" CornerRadius="8" Padding="4,8" FontSize="12"/>
    <Button x:Name="PhHotspot" Grid.Column="2" Content="Hotspot" HorizontalAlignment="Stretch" Margin="0,0,6,0"
            Background="#1F1F1F" Foreground="White" BorderThickness="0" CornerRadius="8" Padding="4,8" FontSize="12"/>
    <Button x:Name="PhMirror" Grid.Column="3" Content="Mirror" HorizontalAlignment="Stretch"
            Background="#1F1F1F" Foreground="White" BorderThickness="0" CornerRadius="8" Padding="4,8" FontSize="12"/>
  </Grid>
  <Border x:Name="PhCall" Grid.Row="2" Visibility="Collapsed" Background="#1F1F1F" CornerRadius="10" Padding="12" Margin="0,0,0,10">
    <StackPanel>
      <TextBlock x:Name="PhCallText" Foreground="White" FontSize="13" TextWrapping="Wrap"/>
      <StackPanel Orientation="Horizontal" Margin="0,8,0,0">
        <Button x:Name="PhAnswer" Content="Answer" Background="#E4E4E4" Foreground="#000000" BorderThickness="0"
                CornerRadius="8" Padding="14,6" FontSize="12" Margin="0,0,8,0"/>
        <Button x:Name="PhReject" Content="Reject" Background="#3A3A3A" Foreground="White" BorderThickness="0"
                CornerRadius="8" Padding="14,6" FontSize="12" Margin="0,0,8,0"/>
        <Button x:Name="PhEnd" Content="End call" Background="#3A3A3A" Foreground="White" BorderThickness="0"
                CornerRadius="8" Padding="14,6" FontSize="12"/>
      </StackPanel>
    </StackPanel>
  </Border>
  <ScrollViewer x:Name="PhNotifScroll" Grid.Row="3" VerticalScrollBarVisibility="Auto" VerticalScrollMode="Auto"
                HorizontalScrollBarVisibility="Disabled">
    <StackPanel>
      <StackPanel x:Name="PhNotifs"/>
      <TextBlock x:Name="PhEmpty" Text="No notifications" Foreground="#99E4E4E4" FontSize="12" Margin="2,6,0,6"/>
    </StackPanel>
  </ScrollViewer>
  <StackPanel x:Name="PhAppsBox" Grid.Row="4" Margin="0,8,0,0">
    <TextBlock Text="Apps" Foreground="#99E4E4E4" FontSize="12" Margin="2,0,0,4"/>
    <GridView x:Name="PhTiles" SelectionMode="None" IsItemClickEnabled="True" MaxHeight="172"
              ScrollViewer.VerticalScrollBarVisibility="Auto"/>
  </StackPanel>
  <TextBlock x:Name="PhNote" Grid.Row="5" Text="" Foreground="#99E4E4E4" FontSize="11" TextWrapping="Wrap" Margin="2,6,0,0"/>
</Grid>)XAML";

const wchar_t* kNotifXaml = LR"XAML(
<Border xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Background="#1F1F1F" CornerRadius="10" Padding="10" Margin="0,0,0,6">
  <StackPanel>
    <Grid>
      <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
      <TextBlock x:Name="NApp" Foreground="#99E4E4E4" FontSize="11" TextTrimming="CharacterEllipsis"/>
      <TextBlock x:Name="NTime" Grid.Column="1" Foreground="#99E4E4E4" FontSize="11" Margin="8,0,0,0"/>
    </Grid>
    <TextBlock x:Name="NTitle" Foreground="White" FontSize="13" FontWeight="SemiBold" TextTrimming="CharacterEllipsis" Margin="0,2,0,0"/>
    <TextBlock x:Name="NText" Foreground="#E6E4E4E4" FontSize="12" TextWrapping="Wrap" MaxLines="2"
               TextTrimming="CharacterEllipsis" Margin="0,2,0,0"/>
    <StackPanel Orientation="Horizontal" HorizontalAlignment="Right" Margin="0,8,0,0">
      <Button x:Name="NDismiss" Content="Dismiss" Background="#3A3A3A" Foreground="White" BorderThickness="0"
              CornerRadius="8" Padding="12,4" FontSize="12" Margin="0,0,6,0"/>
      <Button x:Name="NReply" Content="Reply" Background="#E4E4E4" Foreground="#000000" BorderThickness="0"
              CornerRadius="8" Padding="12,4" FontSize="12"/>
    </StackPanel>
  </StackPanel>
</Border>)XAML";

const wchar_t* kTileXaml = LR"XAML(
<StackPanel xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
            xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Width="72" Height="76">
  <Border Width="40" Height="40" CornerRadius="10" Background="#1F1F1F" HorizontalAlignment="Center">
    <Grid>
      <TextBlock x:Name="TLetter" Foreground="White" FontSize="20" HorizontalAlignment="Center" VerticalAlignment="Center"/>
      <Image x:Name="TIcon" Stretch="Uniform"/>
    </Grid>
  </Border>
  <TextBlock x:Name="TLabel" Foreground="White" FontSize="11" Margin="0,4,0,0" TextTrimming="CharacterEllipsis"
             HorizontalAlignment="Center" MaxWidth="70"/>
</StackPanel>)XAML";

template <class T>
T Part(FrameworkElement const& root, PCWSTR name) {
    return root.FindName(name).try_as<T>();
}

void SetText(FrameworkElement const& root, PCWSTR name, std::wstring const& text) {
    if (auto tb = Part<Controls::TextBlock>(root, name)) {
        if (tb.Text() != text) tb.Text(text);
    }
}

std::wstring Ago(long long tsMs) {
    if (tsMs <= 0) return L"";
    long long s = ((long long)WallMs() - tsMs) / 1000;
    if (s < 60) return L"now";
    if (s < 3600) return std::to_wstring(s / 60) + L"m";
    if (s < 86400) return std::to_wstring(s / 3600) + L"h";
    return std::to_wstring(s / 86400) + L"d";
}

void ShowNote(const std::wstring& text) {
    try {
        auto root = GetAnimationRoot();
        if (!root) return;
        if (auto p = FindPanel(root)) SetText(p, L"PhNote", text);
        g_noteUntil = WallMs() + 6000;
    } catch (...) {}
}

// Click helper: sends `action` (+ extra JSON) and shows what happened.
void Fire(const char* action, const std::string& extra, const wchar_t* label) {
    std::string nonce = SendAction(action, extra);
    if (nonce.empty()) {
        ShowNote(std::wstring(label) + L": could not send");
    } else {
        g_lastNonce = nonce;
        ShowNote(std::wstring(label) + L": sent");
    }
}

void OnClick(Controls::Primitives::ButtonBase const& b, std::function<void()> fn) {
    b.Click([fn](winrt::Windows::Foundation::IInspectable const&, RoutedEventArgs const&) {
        try { fn(); } catch (...) {}
    });
}

void WireStatic(Controls::Grid const& panel) {
    auto hook = [&](PCWSTR name, std::function<void()> fn) {
        if (auto b = Part<Controls::Primitives::ButtonBase>(panel, name)) OnClick(b, std::move(fn));
    };
    hook(L"PhDnd", [] {
        PhoneData d = ReadPhone();  // toggle from the live state
        Fire("dnd", std::string("\"on\":") + (d.dnd ? "false" : "true"), L"Do not disturb");
    });
    hook(L"PhRing", [] {
        g_ringOn = !g_ringOn;
        Fire("ring", std::string("\"on\":") + (g_ringOn ? "true" : "false"), g_ringOn ? L"Ring" : L"Stop ringing");
    });
    hook(L"PhHotspot", [] {
        g_hotspotOn = !g_hotspotOn;
        Fire("hotspot", std::string("\"on\":") + (g_hotspotOn ? "true" : "false"), g_hotspotOn ? L"Hotspot on" : L"Hotspot off");
    });
    hook(L"PhMirror", [] { Fire("panel_open", "\"view\":\"mirror\",\"show\":true", L"Mirror"); });
    hook(L"PhAnswer", [] { Fire("call_answer", "", L"Answer"); });
    hook(L"PhReject", [] { Fire("call_reject", "", L"Reject"); });
    hook(L"PhEnd", [] { Fire("call_end", "", L"End call"); });
    if (auto tiles = Part<Controls::GridView>(panel, L"PhTiles")) {
        tiles.ItemClick([](winrt::Windows::Foundation::IInspectable const&, Controls::ItemClickEventArgs const& args) {
            try {
                auto fe = args.ClickedItem().try_as<FrameworkElement>();
                if (!fe) return;
                std::string pkg = winrt::to_string(winrt::unbox_value_or<winrt::hstring>(fe.Tag(), L""));
                if (!PkgOk(pkg)) return;
                Fire("app_launch", "\"pkg\":\"" + pkg + "\"", L"Opening app");
            } catch (...) {}
        });
    }
}

UIElement MakeTile(const AppTile& t) {
    auto el = Markup::XamlReader::Load(kTileXaml).as<FrameworkElement>();
    el.Tag(winrt::box_value(winrt::to_hstring(t.pkg)));
    SetText(el, L"TLetter", t.label.empty() ? L"?" : std::wstring(1, t.label[0]));
    SetText(el, L"TLabel", t.label);
    if (!t.iconPath.empty()) {
        std::string png;
        if (ReadFileBytes(t.iconPath, png, 64 * 1024, true) && !png.empty()) {
            winrt::Windows::Storage::Streams::InMemoryRandomAccessStream stream;
            winrt::Windows::Storage::Streams::DataWriter w(stream);
            w.WriteBytes(winrt::array_view<const uint8_t>((const uint8_t*)png.data(), (const uint8_t*)png.data() + png.size()));
            w.StoreAsync();  // in-memory: completes synchronously
            w.DetachStream();
            stream.Seek(0);
            Media::Imaging::BitmapImage bmp;
            bmp.SetSourceAsync(stream);  // fire and forget; the Image shows it when decoded
            if (auto img = Part<Controls::Image>(el, L"TIcon")) img.Source(bmp);
        }
    }
    return el;
}

UIElement MakeNotif(const Notif& n, bool connected) {
    auto el = Markup::XamlReader::Load(kNotifXaml).as<FrameworkElement>();
    SetText(el, L"NApp", n.app);
    SetText(el, L"NTime", Ago(n.ts));
    SetText(el, L"NTitle", n.title);
    SetText(el, L"NText", n.text);
    if (n.text.empty()) { if (auto t = Part<Controls::TextBlock>(el, L"NText")) t.Visibility(Visibility::Collapsed); }
    std::string key = n.key;
    if (auto b = Part<Controls::Primitives::ButtonBase>(el, L"NDismiss")) {
        if (!connected) b.IsEnabled(false);
        // No strong refs to the button/card inside the delegate (a Click delegate is invisible to XAML's
        // reference tracker, so that would be a cycle): take the button from the sender, the card weakly.
        winrt::weak_ref<FrameworkElement> wel{el};
        b.Click([key, wel](winrt::Windows::Foundation::IInspectable const& sender, RoutedEventArgs const&) {
          try {
            if (auto sb = sender.try_as<Controls::Primitives::ButtonBase>()) sb.IsEnabled(false);
            if (auto e = wel.get()) e.Opacity(0.5);  // optimistic: the agent removes it from island.json on its next write
            Fire("notif_dismiss", "\"key\":\"" + JsonEscape(key) + "\"", L"Dismiss");
          } catch (...) {}
        });
    }
    if (auto b = Part<Controls::Primitives::ButtonBase>(el, L"NReply")) {
        if (!n.canReply || !connected) b.Visibility(Visibility::Collapsed);
        // Reply opens the phone panel in the island (contract 3 panel_open); typing happens there, not in Start.
        OnClick(b, [] { Fire("panel_open", "\"view\":\"hub\",\"show\":true", L"Reply"); });
    }
    return el;
}

void SetButtonOn(Controls::Button const& b, bool on) {
    if (!b) return;
    b.Background(Media::SolidColorBrush(winrt::Windows::UI::ColorHelper::FromArgb(255, on ? 0xE4 : 0x1F, on ? 0xE4 : 0x1F, on ? 0xE4 : 0x1F)));
    b.Foreground(Media::SolidColorBrush(on ? winrt::Windows::UI::Colors::Black() : winrt::Windows::UI::Colors::White()));
}

void Refresh(Controls::Grid const& panel) {
    PhoneData d = ReadPhone();
    bool live = d.have && d.connected;

    // header
    std::wstring sub;
    if (!d.have) sub = L"No data (agent not running or phone link off)";
    else if (!d.connected) sub = L"Disconnected";
    else {
        sub = L"Connected";
        if (d.charging) sub += L", charging";
        if (d.dnd) sub += L", do not disturb";
        sub += L", " + std::to_wstring(d.unread) + L" unread";
    }
    SetText(panel, L"PhSub", sub);
    SetText(panel, L"PhBatText", live && d.battery >= 0 ? std::to_wstring(d.battery) + L"%" : L"");
    if (auto bar = Part<Controls::ProgressBar>(panel, L"PhBat")) {
        bar.Value(d.battery >= 0 ? d.battery : 0);
        bar.Visibility(live && d.battery >= 0 ? Visibility::Visible : Visibility::Collapsed);
    }

    // quick actions: disabled while the phone is not connected
    for (PCWSTR n : {L"PhDnd", L"PhRing", L"PhHotspot", L"PhMirror"}) {
        if (auto b = Part<Controls::Button>(panel, n)) b.IsEnabled(live);
    }
    SetButtonOn(Part<Controls::Button>(panel, L"PhDnd"), live && d.dnd);
    SetButtonOn(Part<Controls::Button>(panel, L"PhRing"), live && g_ringOn);
    SetButtonOn(Part<Controls::Button>(panel, L"PhHotspot"), live && g_hotspotOn);

    // call card
    bool inCall = live && !d.callState.empty() && d.callState != L"idle";
    bool ringing = inCall && d.callState == L"ringing";
    if (auto card = Part<FrameworkElement>(panel, L"PhCall")) {
        card.Visibility(inCall ? Visibility::Visible : Visibility::Collapsed);
    }
    if (inCall) {
        std::wstring who = d.callName.empty() ? L"Unknown caller" : d.callName;
        SetText(panel, L"PhCallText", (ringing ? L"Incoming call: " : L"Call (" + d.callState + L"): ") + who);
        auto vis = [&](PCWSTR n, bool v) { if (auto b = Part<FrameworkElement>(panel, n)) b.Visibility(v ? Visibility::Visible : Visibility::Collapsed); };
        vis(L"PhAnswer", ringing);
        vis(L"PhReject", ringing);
        vis(L"PhEnd", !ringing);
    }

    // notifications (rebuilt only when their content changes)
    if (g_resetSigs.exchange(false)) { g_notifSig.clear(); g_appsSig.clear(); }
    std::wstring sig = live ? L"1" : L"0";
    for (auto& n : d.notifs) sig += L"|" + Wide(n.key) + L"" + n.title + L"" + n.text + L"" + std::to_wstring(n.ts / 60000);
    if (auto list = Part<Controls::StackPanel>(panel, L"PhNotifs")) {
        if (sig != g_notifSig) {
            g_notifSig = sig;
            list.Children().Clear();
            for (auto& n : d.notifs) {
                try { list.Children().Append(MakeNotif(n, live)); } catch (...) {}
            }
        }
        if (auto empty = Part<FrameworkElement>(panel, L"PhEmpty")) {
            empty.Visibility(d.notifs.empty() ? Visibility::Visible : Visibility::Collapsed);
        }
    }
    if (auto sc = Part<FrameworkElement>(panel, L"PhNotifScroll")) {
        sc.Visibility(g_set.maxNotifs > 0 ? Visibility::Visible : Visibility::Collapsed);
    }

    // apps (rebuilt when apps.json or the settings change)
    if (auto box = Part<FrameworkElement>(panel, L"PhAppsBox")) {
        if (!g_set.showApps) {
            box.Visibility(Visibility::Collapsed);
        } else if (auto tiles = Part<Controls::GridView>(panel, L"PhTiles")) {
            std::string asig = FileStamp(AgentPath(L"phone_window\\apps\\apps.json")) + ":" + std::to_string(g_set.maxApps);
            if (asig != g_appsSig) {
                g_appsSig = asig;
                tiles.Items().Clear();
                for (auto& a : ReadApps()) {
                    try { tiles.Items().Append(MakeTile(a)); } catch (...) {}
                }
            }
            box.Visibility(tiles.Items().Size() > 0 ? Visibility::Visible : Visibility::Collapsed);
        }
    }

    // result of the last action (contract 3: status\phone_actions.json)
    if (!g_lastNonce.empty()) {
        std::string res;
        if (ReadFileBytes(AgentPath(L"status\\phone_actions.json"), res, 64 * 1024, true)) {
            size_t at = res.find("\"" + g_lastNonce + "\"");
            if (at != std::string::npos) {
                size_t b = res.rfind('{', at);
                std::string o = b == std::string::npos ? "" : BalancedAt(res, b);
                if (!o.empty()) {
                    bool ok = JsonBool(o, "ok", 0) != 0;
                    std::string msg = JsonStr(o, "msg");
                    SetText(panel, L"PhNote", ok ? L"Done" : L"Failed: " + Wide(msg.empty() ? JsonStr(o, "code") : msg));
                    g_noteUntil = WallMs() + 6000;
                    g_lastNonce.clear();
                }
            }
        }
    } else if (g_noteUntil && WallMs() > g_noteUntil) {
        SetText(panel, L"PhNote", L"");
        g_noteUntil = 0;
    }
}

// ---------------------------------------------------------------- placement

// The enclosing ScrollViewer (the Start host's own viewport) or null.
FrameworkElement ViewportOf(FrameworkElement const& from) {
    FrameworkElement cur = from;
    for (int i = 0; i < 16 && cur; i++) {
        auto parent = Media::VisualTreeHelper::GetParent(cur).try_as<FrameworkElement>();
        if (!parent) return nullptr;
        if (parent.try_as<Controls::ScrollViewer>()) return parent;
        cur = parent;
    }
    return nullptr;
}

// Does the panel (slot rect + dx) lie inside the viewport horizontally? Vertical position is ignored: the user's
// styler already shifts the whole frame down, which would clip the bottom of every candidate alike.
bool FitsHorizontally(Controls::Grid const& panel, FrameworkElement const& vp, double dx) {
    try {
        panel.RenderTransform(nullptr);
        panel.UpdateLayout();
        double w = panel.ActualWidth();
        if (!vp || vp.ActualWidth() < 1 || w < 1) return false;
        auto r = panel.TransformToVisual(vp).TransformBounds(winrt::Windows::Foundation::Rect{0, 0, (float)w, (float)panel.ActualHeight()});
        const double tol = 12;
        return r.X + dx >= -tol && r.X + dx + r.Width <= vp.ActualWidth() + tol;
    } catch (...) {
        return false;
    }
}

void SetOffset(Controls::Grid const& panel, double dx) {
    if (dx == 0) { panel.RenderTransform(nullptr); return; }
    Media::TranslateTransform t;
    t.X(dx);
    panel.RenderTransform(t);
}

void ApplyPlacement(Controls::Grid const& panel, Controls::Grid const& root) {
    double w = g_set.panelWidth, gap = g_set.panelGap;
    panel.Width(w);
    panel.VerticalAlignment(VerticalAlignment::Stretch);
    auto vp = ViewportOf(root);
    int mode = g_set.placement;
    const wchar_t* chosen = L"pinned";

    auto outside = [&](bool right) {
        panel.HorizontalAlignment(right ? HorizontalAlignment::Right : HorizontalAlignment::Left);
        panel.Margin(ThicknessHelper::FromLengths(0, 0, 0, 0));
        double dx = right ? (w + gap) : -(w + gap);
        // the slot lies at the frame's edge; the offset moves it just beyond that edge
        return dx;
    };
    bool done = false;
    if (mode == 0 || mode == 1) {
        double dx = outside(true);
        if (mode == 1 || FitsHorizontally(panel, vp, dx)) { SetOffset(panel, dx); chosen = L"right"; done = true; }
    }
    if (!done && (mode == 0 || mode == 2)) {
        double dx = outside(false);
        if (mode == 2 || FitsHorizontally(panel, vp, dx)) { SetOffset(panel, dx); chosen = L"left"; done = true; }
    }
    if (!done) {
        // The left column is the pinned list; All apps is the right column of Grid#SideBySidePinnedWrapper.
        panel.HorizontalAlignment(HorizontalAlignment::Left);
        panel.Width(std::min(w, 580.0));
        panel.Margin(ThicknessHelper::FromLengths(20, 72, 0, 64));
        SetOffset(panel, 0);
    }
    static const wchar_t* last = nullptr;
    if (last != chosen) { last = chosen; Wh_Log(L"placement: %s", chosen); }
}

// Idempotent: adds the panel once, refreshes it otherwise.
void EnsurePanel() {
    try {
        auto root = GetAnimationRoot();
        if (!root) {
            Wh_Log(L"AnimationRoot not found: doing nothing");
            return;
        }
        if (auto existing = FindPanel(root)) {
            ApplyPlacement(existing, root);
            Refresh(existing);
            return;
        }
        auto panel = Markup::XamlReader::Load(kPanelXaml).try_as<Controls::Grid>();
        if (!panel) return;
        int cols = (int)root.ColumnDefinitions().Size(), rows = (int)root.RowDefinitions().Size();
        Controls::Grid::SetColumn(panel, 0);
        Controls::Grid::SetRow(panel, 0);
        Controls::Grid::SetColumnSpan(panel, cols > 0 ? cols : 1);
        Controls::Grid::SetRowSpan(panel, rows > 0 ? rows : 1);
        WireStatic(panel);
        g_notifSig.clear();
        g_appsSig.clear();
        root.Children().Append(panel);  // last child: no sibling index shifts
        ApplyPlacement(panel, root);
        Refresh(panel);
        Wh_Log(L"panel added (AnimationRoot cols=%d rows=%d children=%u)", cols, rows, root.Children().Size());
    } catch (winrt::hresult_error const& e) {
        Wh_Log(L"EnsurePanel failed: %08X", (unsigned)e.code());
    } catch (...) {
    }
}

void RemovePanel() {
    try {
        if (auto root = GetAnimationRoot()) {
            if (auto p = FindPanel(root)) {
                uint32_t idx = 0;
                if (root.Children().IndexOf(p, idx)) root.Children().RemoveAt(idx);
            }
        }
    } catch (...) {
    }
}

void StartTimer() {
    if (g_timer) return;
    g_timer = DispatcherTimer();
    g_timer.Interval(std::chrono::seconds(g_set.refreshSec));
    g_timer.Tick([](auto const&, auto const&) {
        try {
            if (!g_visible) return;
            if (auto root = GetAnimationRoot()) {
                if (auto p = FindPanel(root)) Refresh(p);
            }
        } catch (...) {
        }
    });
    g_timer.Start();
}

void StopTimer() {
    if (g_timer) {
        g_timer.Stop();
        g_timer = nullptr;
    }
}

void OnState(bool visible) {
    g_visible = visible;
    if (visible) {
        EnsurePanel();
        StartTimer();
    } else {
        StopTimer();
    }
}

// ---------------------------------------------------------------- hosting (same as start-menu-pop / the spike)

void HookOnUiThread() {
    if (g_hooked) return;
    auto window = Window::Current();
    if (!window) return;
    g_visibilityToken = window.VisibilityChanged(
        [](winrt::Windows::Foundation::IInspectable const&,
           winrt::Windows::UI::Core::VisibilityChangedEventArgs const& args) {
            try { OnState(args.Visible()); } catch (...) {}
        });
    g_activatedToken = window.Activated(
        [](winrt::Windows::Foundation::IInspectable const&,
           winrt::Windows::UI::Core::WindowActivatedEventArgs const& args) {
            try {
                OnState(args.WindowActivationState() != winrt::Windows::UI::Core::CoreWindowActivationState::Deactivated);
            } catch (...) {}
        });
    g_hooked = true;
    // Do not touch the tree from inside the hook message: add it on the dispatcher's next turn.
    window.Dispatcher().RunAsync(winrt::Windows::UI::Core::CoreDispatcherPriority::Low, [] {
        try { if (Window::Current() && Window::Current().Visible()) OnState(true); } catch (...) {}
    });
}

void UnhookOnUiThread() {
    if (!g_hooked) return;
    StopTimer();
    if (auto window = Window::Current()) {
        window.VisibilityChanged(g_visibilityToken);
        window.Activated(g_activatedToken);
    }
    RemovePanel();
    g_hooked = false;
}

LRESULT CALLBACK CallWndProc(int code, WPARAM wParam, LPARAM lParam) {
    if (code == HC_ACTION) {
        auto msg = reinterpret_cast<const CWPSTRUCT*>(lParam);
        if (msg->message == g_runMessage && msg->hwnd == g_coreWindow) {
            try {
                if (msg->wParam == 1) HookOnUiThread(); else UnhookOnUiThread();
            } catch (...) {
            }
        }
    }
    return CallNextHookEx(nullptr, code, wParam, lParam);
}

void RunOnUiThread(WPARAM action) {
    if (!g_coreWindow) return;
    DWORD thread = GetWindowThreadProcessId(g_coreWindow, nullptr);
    if (!thread) return;
    HHOOK hook = SetWindowsHookExW(WH_CALLWNDPROC, CallWndProc, nullptr, thread);
    if (!hook) return;
    DWORD_PTR result = 0;
    SendMessageTimeoutW(g_coreWindow, g_runMessage, action, 0, SMTO_BLOCK, 3000, &result);
    UnhookWindowsHookEx(hook);
}

HWND FindOwnCoreWindow() {
    const DWORD self = GetCurrentProcessId();
    HWND candidate = nullptr;
    while ((candidate = FindWindowExW(nullptr, candidate, L"Windows.UI.Core.CoreWindow", nullptr))) {
        DWORD pid = 0;
        GetWindowThreadProcessId(candidate, &pid);
        if (pid == self) return candidate;
    }
    return nullptr;
}

DWORD WINAPI SetupThread(void*) {
    for (int i = 0; i < 240; i++) {
        if (WaitForSingleObject(g_stopEvent, 500) == WAIT_OBJECT_0) return 0;
        g_coreWindow = FindOwnCoreWindow();
        if (g_coreWindow) {
            RunOnUiThread(1);
            return 0;
        }
    }
    return 0;
}

}  // namespace

BOOL Wh_ModInit() {
    LoadSettings();
    g_runMessage = RegisterWindowMessageW(L"Windhawk_StartPhone_Run");
    g_stopEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    g_setupThread = CreateThread(nullptr, 0, SetupThread, nullptr, 0, nullptr);
    return TRUE;
}

// Applied on the next Start open (placement, size, counts); the refresh interval on the next open too.
void Wh_ModSettingsChanged() {
    LoadSettings();
    g_resetSigs = true;
}

void Wh_ModUninit() {
    if (g_stopEvent) SetEvent(g_stopEvent);
    if (g_setupThread) {
        WaitForSingleObject(g_setupThread, 5000);
        CloseHandle(g_setupThread);
        g_setupThread = nullptr;
    }
    RunOnUiThread(0);
    if (g_stopEvent) {
        CloseHandle(g_stopEvent);
        g_stopEvent = nullptr;
    }
}
