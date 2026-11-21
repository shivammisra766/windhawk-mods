"""Builds local@file-explorer-styler.wh.cpp from an upstream windows-11-file-explorer-styler.wh.cpp.

Usage (from the worktree root):
    python -I explorer-styler/patch.py [upstream.wh.cpp] [out.wh.cpp]
Defaults: explorer-styler/windows-11-file-explorer-styler.orig.wh.cpp -> local@file-explorer-styler.wh.cpp

After a store update of the styler: copy the new upstream source over the .orig file (or pass it as the first
argument), run this, bump VERSION/SERIAL below and in build-explorer-styler.ps1 / install-explorer-styler-round1.ps1,
then build. Every replacement must match exactly once; if upstream moved code, the script stops and names the
anchor that no longer matches, so nothing half-patched is ever written.

The fix (Explorer memory leak): XAML diagnostics keep a reference to every element they report. Upstream hands back
only elements it records nothing for; a styled element (and the last burst of reports on a thread that went quiet)
stays held for good, and with it everything below it. A File Explorer window's tree is discarded whole when the
window closes, which reports no removals, so every closed window left its styled subtrees (the details view, the
home view, the command bar buttons...) alive in Explorer's heap. The fork tears the thread's styling state down
when its last File Explorer window is destroyed (the same teardown upstream runs on a settings change) and then
hands every reference the diagnostics still hold for that thread back, so the closed tree can be freed.
"""
import sys
from pathlib import Path

VERSION = '1.7.2.2'
HERE = Path(__file__).resolve().parent
src = Path(sys.argv[1]) if len(sys.argv) > 1 else HERE / 'windows-11-file-explorer-styler.orig.wh.cpp'
dst = Path(sys.argv[2]) if len(sys.argv) > 2 else HERE.parent / 'local@file-explorer-styler.wh.cpp'

raw = src.read_bytes().decode('utf-8')
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')


def sub(old, new, name):
    global text
    n = text.count(old)
    if n != 1:
        sys.exit(f'patch.py: anchor "{name}" matched {n} times (expected 1); upstream changed, update the patch')
    text = text.replace(old, new)


# 1. Header: bare @id (files and registry keep local@), fork name, version.
sub('// @id              windows-11-file-explorer-styler\n',
    '// @id              file-explorer-styler\n', 'header id')
sub('// @name            Windows 11 File Explorer Styler\n',
    '// @name            Windows 11 File Explorer Styler (leak-fix fork)\n', 'header name')
sub('// @description     Customize the File Explorer with themes contributed by others or create your own\n',
    '// @description     Local fork of windows-11-file-explorer-styler 1.7.2: frees closed windows\' XAML trees (Explorer memory leak)\n',
    'header description')
old_ver = text.split('// @version', 1)[1].split('\n', 1)[0].strip()
sub(f'// @version         {old_ver}\n', f'// @version         {VERSION}\n', 'header version')

sub('# Windows 11 File Explorer Styler\n\n',
    '# Windows 11 File Explorer Styler\n\n'
    '**Local fork** (local@file-explorer-styler) of the store mod ' + old_ver + '. Styling is unchanged. When the\n'
    'last File Explorer window of a thread closes, the fork drops the styling state of that thread and hands back\n'
    'every XAML diagnostics reference it still holds, so the closed window\'s XAML tree is freed instead of staying\n'
    'in Explorer\'s memory. Regenerate with explorer-styler/patch.py after a store update.\n\n',
    'readme note')

# 2. The window-close teardown keeps Application-level resource variables: they are not per window, and
#    restoring them while other windows live would unstyle those.
sub('void UninitializeForCurrentThread() {\n',
    'void UninitializeForCurrentThread(bool keepResourceVariables = false) {\n', 'uninit signature')
sub('    ResetThreadLocal(g_elementsCustomizationRules);\n\n    UninitializeResourceVariables();\n',
    '    ResetThreadLocal(g_elementsCustomizationRules);\n\n'
    '    if (!keepResourceVariables) {\n'
    '        UninitializeResourceVariables();\n'
    '    }\n', 'uninit resources')

# 2b. Per-thread fork state, declared next to upstream's thread flag (used by OnVisualTreeChange below).
sub('thread_local bool g_initializedForThread;\n',
    'thread_local bool g_initializedForThread;\n'
    '// local@file-explorer-styler fork: set once a closed window tore this thread\n'
    '// down (ReleaseClosedWindowTree), until the thread is styled again.\n'
    'thread_local bool g_tornDownByWindowClose;\n'
    'thread_local size_t g_reportsAfterWindowClose;\n'
    'thread_local bool g_colorRefreshDisarmedByWindowClose;\n'
    '// Successful UnregisterInstance calls, so the close log counts real releases.\n'
    'thread_local size_t g_unregisterSucceededCount;\n'
    '// Late reports queued past this are left to the diagnostics (bounded memory).\n'
    'constexpr size_t kMaxReportsAfterWindowClose = 50000;\n'
    '// Nonzero while this thread is inside OnVisualTreeChange (XAML\'s own walk)\n'
    '// or inside a DestroyWindow call: the close teardown runs only outside both.\n'
    'thread_local int g_inVisualTreeChangeDepth;\n'
    'thread_local int g_destroyWindowDepth;\n'
    'struct ForkDepthScope {\n'
    '    int& depth;\n'
    '    explicit ForkDepthScope(int& d) : depth(d) { ++depth; }\n'
    '    ~ForkDepthScope() { --depth; }\n'
    '    ForkDepthScope(const ForkDepthScope&) = delete;\n'
    '    ForkDepthScope& operator=(const ForkDepthScope&) = delete;\n'
    '};\n', 'fork thread flags')

# 2b2. Count real releases; mark the report callback so nothing of the fork's teardown runs inside it.
sub('        Wh_Log(L"UnregisterInstance failed with error %08X", hr);\n'
    '        return false;\n'
    '    }\n',
    '        Wh_Log(L"UnregisterInstance failed with error %08X", hr);\n'
    '        return false;\n'
    '    }\n'
    '    g_unregisterSucceededCount++;\n', 'count unregister')
sub('HRESULT VisualTreeWatcher::OnVisualTreeChange(ParentChildRelation relation, VisualElement element, VisualMutationType mutationType) try\n'
    '{\n',
    'HRESULT VisualTreeWatcher::OnVisualTreeChange(ParentChildRelation relation, VisualElement element, VisualMutationType mutationType) try\n'
    '{\n'
    '    ForkDepthScope forkReportScope(g_inVisualTreeChangeDepth);\n', 'report scope')

# 2c. Reports on a torn-down thread are queued for release instead of dropped (the diagnostics would pin them).
#     Never released here (this runs inside XAML's own walk), and never from DestroyWindow either: XAML's island
#     close can still be walking (or continue on the dispatcher) when DestroyWindow returns. They are handed back
#     only by upstream's normal, dispatcher-driven drain once the thread is styled again by a new window (reuse).
#     A thread that never gets a new window keeps them held: a little retained memory, never a use-after-free.
#     Capped at kMaxReportsAfterWindowClose reports; past that, reports are left to the diagnostics.
sub('    if (!g_initializedForThread)\n'
    '    {\n'
    '        Wh_Log(L"Not initialized for thread %u", GetCurrentThreadId());\n'
    '        return S_OK;\n'
    '    }\n',
    '    if (!g_initializedForThread)\n'
    '    {\n'
    '        Wh_Log(L"Not initialized for thread %u", GetCurrentThreadId());\n'
    '        if (g_tornDownByWindowClose)\n'
    '        {\n'
    '            if (g_reportsAfterWindowClose++ < kMaxReportsAfterWindowClose)\n'
    '            {\n'
    '                QueueDiagnosticsRelease(element.Handle);\n'
    '                if (mutationType == Add)\n'
    '                {\n'
    '                    QueueDiagnosticsRelease(relation.Parent);\n'
    '                }\n'
    '            }\n'
    '            else if (g_reportsAfterWindowClose == kMaxReportsAfterWindowClose + 1)\n'
    '            {\n'
    '                Wh_Log(L"Late report cap reached, further reports stay held");\n'
    '            }\n'
    '        }\n'
    '        return S_OK;\n'
    '    }\n', 'report after close')

# 2d. Re-styling a thread that a closed window tore down: clear the flag and re-register the colour handler the
#     close path unregistered (resource variables were kept, so MergeResourceVariables does not run again).
sub('void InitializeForCurrentThread() {\n'
    '    if (g_initializedForThread) {\n'
    '        return;\n'
    '    }\n\n'
    '    ProcessAllStylesFromSettings();\n',
    'void RearmColorRefreshAfterWindowClose() {\n'
    '    if (!g_colorRefreshDisarmedByWindowClose) {\n'
    '        return;\n'
    '    }\n\n'
    '    g_colorRefreshDisarmedByWindowClose = false;\n\n'
    '    if (!g_resourceVariablesThemeDict || g_colorValuesChangedToken) {\n'
    '        return;\n'
    '    }\n\n'
    '    bool hasThemeResourceReferences = false;\n'
    '    for (const auto& entry : g_resourceVariables) {\n'
    '        if (entry.type == ResourceVariableType::ThemeResourceReference) {\n'
    '            hasThemeResourceReferences = true;\n'
    '            break;\n'
    '        }\n'
    '    }\n\n'
    '    if (!hasThemeResourceReferences) {\n'
    '        return;\n'
    '    }\n\n'
    '    try {\n'
    '        g_uiSettings = winrt::Windows::UI::ViewManagement::UISettings();\n'
    '        auto dispatcherQueue = winrt::Microsoft::UI::Dispatching::\n'
    '            DispatcherQueue::GetForCurrentThread();\n'
    '        g_colorValuesChangedToken =\n'
    '            g_uiSettings.ColorValuesChanged([dispatcherQueue](auto&&, auto&&) {\n'
    '                dispatcherQueue.TryEnqueue(RefreshThemeResourceEntries);\n'
    '            });\n'
    '    } catch (...) {\n'
    '        Wh_Log(L"Error %08X", winrt::to_hresult());\n'
    '    }\n'
    '}\n\n'
    'void InitializeForCurrentThread() {\n'
    '    if (g_initializedForThread) {\n'
    '        return;\n'
    '    }\n\n'
    '    ProcessAllStylesFromSettings();\n\n'
    '    if (g_tornDownByWindowClose) {\n'
    '        // The late reports are in g_pendingDiagnosticsRelease, which the\n'
    '        // normal drain hands back from the dispatcher.\n'
    '        Wh_Log(L"Thread styled again: %zu late reports left to the drain",\n'
    '               g_reportsAfterWindowClose);\n'
    '    }\n'
    '    g_tornDownByWindowClose = false;\n'
    '    g_reportsAfterWindowClose = 0;\n'
    '    RearmColorRefreshAfterWindowClose();\n', 'reinit after close')

# 3. The release on window close.
RELEASE = r'''// local@file-explorer-styler fork: release a closed window's XAML tree.
//
// The diagnostics hold every element they report until the mod hands the
// reference back (see g_pendingDiagnosticsRelease). Upstream hands back only
// elements it records nothing for, so a styled element stays held, and with it
// everything below it; so does the last burst of reports on a thread that went
// quiet. A window's tree is discarded whole when the window closes, which
// reports no removals, so each closed File Explorer window left its styled
// subtrees alive in Explorer's heap for good.
//
// When the last target window of a thread is destroyed, the thread's styling
// state is torn down the way a settings change does it (callbacks unregistered,
// values restored while the tree is still intact and before anything renders
// again), and then every reference the diagnostics still hold for elements this
// thread reported is handed back. The tree itself still holds its elements
// until the window is gone, so nothing is destroyed under XAML's feet here. A
// thread that hosts another target window is left alone, so a live window never
// loses its styles; the thread is initialized again when it creates a new one.
thread_local bool g_releasingClosedWindowTree;

bool HasOtherTargetWindowOnCurrentThread(HWND hWnd) {
    struct Param {
        HWND self;
        bool found;
    } param{hWnd, false};

    EnumThreadWindows(
        GetCurrentThreadId(),
        [](HWND hWndIter, LPARAM lParam) -> BOOL {
            auto& param = *reinterpret_cast<Param*>(lParam);
            if (hWndIter != param.self &&
                GetTargetWindowType(hWndIter) != TargetWindowType::None) {
                param.found = true;
                return FALSE;
            }
            return TRUE;
        },
        reinterpret_cast<LPARAM>(&param));

    return param.found;
}

void ReleaseClosedWindowTree(HWND hWnd) {
    if (!g_initializedForThread || g_releasingClosedWindowTree) {
        return;
    }

    // Only from the outermost DestroyWindow of the thread, and never from
    // inside a report callback (XAML's own walk): a frame destroyed from
    // inside either is left as upstream leaves it.
    if (g_inVisualTreeChangeDepth > 0 || g_destroyWindowDepth > 0) {
        return;
    }

    // DestroyWindow only destroys windows of the calling thread; a call for
    // another thread's window fails and must not tear down this thread.
    if (GetWindowThreadProcessId(hWnd, nullptr) != GetCurrentThreadId() ||
        GetTargetWindowType(hWnd) != TargetWindowType::FileExplorer) {
        return;
    }

    if (HasOtherTargetWindowOnCurrentThread(hWnd)) {
        Wh_Log(L"Window %08X closed, thread hosts another target window",
               (DWORD)(ULONG_PTR)hWnd);
        return;
    }

    g_releasingClosedWindowTree = true;

    size_t handleCount = 0;
    size_t destroyedCount = 0;

    try {
        // Collected before the teardown resets g_elementIds. Only handles whose
        // element is still the one recorded: a dead entry's address may name a
        // different element by now.
        std::vector<InstanceHandle> handles;
        handles.reserve(g_elementIds.size() +
                        g_pendingDiagnosticsRelease.size());
        for (const auto& [handle, entry] : g_elementIds) {
            if (entry.element.get()) {
                handles.push_back(handle);
            }
        }

        for (InstanceHandle handle : g_pendingDiagnosticsRelease) {
            auto it = g_elementIds.find(handle);
            if (it != g_elementIds.end() && !it->second.element.get()) {
                continue;
            }
            handles.push_back(handle);
        }

        // Cleared first, so that a report which restoring a value causes takes
        // the early return in OnVisualTreeChange (queued for release below)
        // instead of re-entering ApplyCustomizations into the state being torn
        // down. UninitializeForCurrentThread doesn't test the flag.
        g_initializedForThread = false;
        g_tornDownByWindowClose = true;
        g_reportsAfterWindowClose = 0;

        UninitializeForCurrentThread(/*keepResourceVariables=*/true);

        // The resource variables stay merged (Application-level), but their
        // colour handler calls into this module, and Wh_ModUninit never reaches
        // a thread without a target window: unregistered here, re-registered by
        // InitializeForCurrentThread if the thread is styled again.
        if (g_colorValuesChangedToken) {
            try {
                g_uiSettings.ColorValuesChanged(g_colorValuesChangedToken);
            } catch (...) {
                Wh_Log(L"Error %08X", winrt::to_hresult());
            }
            g_colorValuesChangedToken = {};
            g_uiSettings = nullptr;
            g_colorRefreshDisarmedByWindowClose = true;
        }

        // Reports which restoring a value caused while tearing down. Their
        // walks have returned by now (the restores are synchronous calls made
        // from here, outside any report), so they are released with the rest.
        handles.insert(handles.end(), g_pendingDiagnosticsRelease.begin(),
                       g_pendingDiagnosticsRelease.end());
        StopDiagnosticsReleases();
        g_reportsAfterWindowClose = 0;

        std::sort(handles.begin(), handles.end());
        handles.erase(std::unique(handles.begin(), handles.end()),
                      handles.end());
        handleCount = handles.size();
        g_unregisterSucceededCount = 0;

        if (auto visualTreeWatcher = GetVisualTreeWatcher()) {
            for (InstanceHandle handle : handles) {
                if (!handle) {
                    continue;
                }

                try {
                    if (visualTreeWatcher->ReleaseDiagnosticsReference(
                            handle)) {
                        destroyedCount++;
                    }
                } catch (...) {
                    Wh_Log(L"Error %08X", winrt::to_hresult());
                }
            }
        }
    } catch (...) {
        Wh_Log(L"Error %08X", winrt::to_hresult());
    }

    g_releasingClosedWindowTree = false;

    Wh_Log(L"Window %08X closed: released %zu references (%zu attempted), "
           L"%zu freed at once",
           (DWORD)(ULONG_PTR)hWnd, g_unregisterSucceededCount, handleCount,
           destroyedCount);
}

// Reports which arrive on a torn-down thread later (while XAML closes the
// island inside DestroyWindow, or afterwards on the dispatcher) are only
// queued by OnVisualTreeChange. Nothing here releases them: no point of
// DestroyWindow is known to be past XAML's close walk. Upstream's drain hands
// them back from the dispatcher once a new window styles the thread again.

using DestroyWindow_t = decltype(&DestroyWindow);
DestroyWindow_t DestroyWindow_Original;
BOOL WINAPI DestroyWindow_Hook(HWND hWnd) {
    // Cheap for every other window of Explorer: only threads which host a
    // styled File Explorer window have g_initializedForThread set.
    if (g_initializedForThread && hWnd) {
        ReleaseClosedWindowTree(hWnd);
    }

    ForkDepthScope destroyWindowScope(g_destroyWindowDepth);
    return DestroyWindow_Original(hWnd);
}

using CreateWindowExW_t = decltype(&CreateWindowExW);
'''
sub('using CreateWindowExW_t = decltype(&CreateWindowExW);\n', RELEASE, 'release code')

sub('    WindhawkUtils::SetFunctionHook(CreateWindowExW, CreateWindowExW_Hook,\n'
    '                                   &CreateWindowExW_Original);\n',
    '    WindhawkUtils::SetFunctionHook(CreateWindowExW, CreateWindowExW_Hook,\n'
    '                                   &CreateWindowExW_Original);\n\n'
    '    WindhawkUtils::SetFunctionHook(DestroyWindow, DestroyWindow_Hook,\n'
    '                                   &DestroyWindow_Original);\n', 'destroy hook')

# 4. The root cause on this machine (found 2026-11-21): WinUI 3.2 (Windows App Runtime CBS 2, Microsoft.UI.Xaml.dll
#    3.2.1.2605) gave IXamlDiagnosticsTestHooks a new IID. The upstream IID {735941A2-...} is only in the system
#    UWP Windows.UI.Xaml.dll now, so the QueryInterface failed with E_NOINTERFACE and NO reference was ever handed
#    back (upstream logs "elements will be leaked"; the fork's close path counted 0 released of ~1650). The new IID
#    {7776037B-CBBE-4DE1-AD6F-0DBF1D5817B4} was confirmed with Microsoft's public PDB for that DLL: on the
#    XamlDiagnostics object its vtable slot 3 is XamlDiagnostics::UnregisterInstance(unsigned __int64) and slot 4
#    TryGetDispatcherQueueForObject, the same layout as the struct above. Try upstream's IID first, then this one.
sub('''    HRESULT hr = m_XamlDiagnostics->QueryInterface(IID_IXamlDiagnosticsTestHooks, m_XamlDiagnosticsTestHooks.put_void());
    if (FAILED(hr)) {
''', '''    HRESULT hr = m_XamlDiagnostics->QueryInterface(IID_IXamlDiagnosticsTestHooks, m_XamlDiagnosticsTestHooks.put_void());
    if (FAILED(hr)) {
        // local@file-explorer-styler fork: WinUI 3.2 moved the interface to a new IID (same methods and order).
        static constexpr GUID IID_IXamlDiagnosticsTestHooks_WinUI32 =
            {0x7776037b, 0xcbbe, 0x4de1, {0xad, 0x6f, 0x0d, 0xbf, 0x1d, 0x58, 0x17, 0xb4}};
        hr = m_XamlDiagnostics->QueryInterface(IID_IXamlDiagnosticsTestHooks_WinUI32, m_XamlDiagnosticsTestHooks.put_void());
        if (SUCCEEDED(hr)) {
            Wh_Log(L"IXamlDiagnosticsTestHooks found under the WinUI 3.2 IID");
        }
    }
    if (FAILED(hr)) {
''', 'test hooks iid')

out = text.replace('\n', '\r\n') if crlf else text
dst.write_bytes(out.encode('utf-8'))
print(f'patch.py: wrote {dst} ({VERSION}, from upstream {old_ver})')
