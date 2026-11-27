# One-off source edit of radial\lookup.inc (2026-11-27, after edit-lookup-chat.py): read objects.
# In web pages and apps an image, icon or control inside text reaches UI Automation as U+FFFC ("object"),
# and icon fonts use private-use characters; Lookup took those as the word and asked the model about "".
# - Neither counts as a letter any more, so they never become the word.
# - An object under the pointer is cropped (at least 200 x 140 px around it) and sent to the vision model,
#   with the name the app gives it, and asked what it is and what it is for.
# - A tap that finds no word at all no longer gives up: the picture-sized element, or the area around the
#   pointer (640 x 480 when there is next to no text, else 320 x 220 centred on the pointer, asked as an
#   object) goes to the vision model.
import os
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'lookup.inc')
s = open(p, encoding='utf-8').read()


def rep(a, b, count=1):
    global s
    n = s.count(a)
    assert n == count, (n, a[:80])
    s = s.replace(a, b)


rep('''    if (c >= 0xFE00 && c <= 0xFE6F) return false;  // variation selectors, small forms''',
    '''    if (c >= 0xFE00 && c <= 0xFE6F) return false;  // variation selectors, small forms
    if (c >= 0xE000 && c <= 0xF8FF) return false;  // private use: icon fonts
    if (c >= 0xFFF0) return false;                 // specials: U+FFFC object, U+FFFD''')

rep('''    bool isImage = false;  // rect = the picture
};''', '''    bool isImage = false;  // rect = the picture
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
}''')

# The object inside the text range under the pointer.
rep('''static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    g_lkElemRect = {};''', '''// The embedded object (U+FFFC) in `r` under the pointer, as a picture to read.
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
    g_lkElemRect = {};''')
rep('''    r->GetText(120, &b);
    std::wstring t = LkCleanWord(LkBstr(b));
    if (t.empty()) return false;''', '''    r->GetText(120, &b);
    std::wstring raw = LkBstr(b);
    std::wstring t = LkCleanWord(raw);
    if (t.empty()) {
        if (raw.find(L'\\xFFFC') != std::wstring::npos && LkUiaObjectAt(r.get(), pt, hit)) {
            return true;
        }
        LkWhy(L"UIA: no word under the pointer, only an object or symbols");
        return false;
    }''')

# No word anywhere: read the spot instead of giving up.
rep('''    if (!ok && (!IsRectEmpty(&g_lkElemRect) || (ocrWords >= 0 && ocrWords <= 3))) {
        hit = {};
        hit.isImage = true;
        if (!IsRectEmpty(&g_lkElemRect)) {
            hit.rect = g_lkElemRect;
            via = L"element";
        } else {
            hit.rect = LkAreaAround(job.pt);
            via = L"area";
        }
        ok = true;
    }''', '''    if (!ok) {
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
    }''')
rep('''        vj->jpeg = std::move(jpeg);''', '''        vj->jpeg = std::move(jpeg);
        if (hit.isObject) vj->word = L"object";
        vj->context = hit.context;''')
rep('''    std::wstring prompt =
        L"Describe what this picture shows in two or three short sentences, in plain English. "
        L"If it contains important text, quote it. No preamble.";''', '''    std::wstring prompt =
        job.word == L"object"
            ? L"This is the part of the user's screen they pointed at; what they pointed at is in "
              L"the middle (an icon, button, image or other element). Say what it is and what it is "
              L"for, in one to three short sentences of plain English. If it contains text, quote "
              L"it. No preamble."
            : L"Describe what this picture shows in two or three short sentences, in plain English. "
              L"If it contains important text, quote it. No preamble.";
    if (!job.context.empty()) prompt += L" The app labels it \\"" + job.context + L"\\".";''')

open(p, 'w', encoding='utf-8', newline='').write(s)
print('edited lookup.inc (objects)')
