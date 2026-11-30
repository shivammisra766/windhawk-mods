// ---- Phone panel (round PH, PH3): the public face of bar\phonepanel.inc ----
// A separate rounded top-level window that drops from the island and hosts WebView2, showing the page the PCTracker
// agent serves on 127.0.0.1. Everything here runs on the bar's UI thread. Nothing is created until the first open,
// and the browser tree is closed again a while after the panel is hidden (settings phonePanelGraceSec).
// Other bar files call only these functions; they are cheap while the panel was never opened.

enum class PhonePanelState { Idle, Opening, Open, Unavailable };

// view: L"hub" (default, nullptr too) or L"mirror"; pkg: an Android package name for the mirror view, or nullptr.
// Writes the panel_open request, waits (without blocking) for the agent's ticket, then drops the panel.
void OpenPhonePanel(const wchar_t* view, const wchar_t* pkg);
// Closes the panel when it is showing the same view, otherwise opens it. For the island's "Open phone" control.
void TogglePhonePanel(const wchar_t* view, const wchar_t* pkg);
void ClosePhonePanel();
// True from the click until the panel has been hidden again: the island should stay expanded meanwhile.
bool PhonePanelVisible();
PhonePanelState PhonePanelStatus();
// When the last open failed (agent silent, WebView2 or loader missing): set for a few seconds so the island can
// show a short note. The tick is GetTickCount64 at the failure; the text is plain English.
ULONGLONG PhonePanelUnavailableTick();
const wchar_t* PhonePanelUnavailableText();
// Closes the browser and the windows. UI thread, after the message loop ends and before the DLL can unload.
void PhonePanelShutdown();
