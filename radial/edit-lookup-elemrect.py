# One-off edit of radial\lookup.inc (2026-11-27, after edit-lookup-snappy.py): a picture found by the "next to no
# text" fallback is cropped to the UI element under the pointer when that element is picture-sized (YouTube's
# thumbnails are plain groups, not UIA images), else to the 640 x 480 area around the pointer.
import os
p = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'lookup.inc')
s = open(p, encoding='utf-8').read()
def rep(a, b):
    global s
    assert s.count(a) == 1, a[:80]
    s = s.replace(a, b)
rep('''static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    winrt::com_ptr<IUIAutomation> uia;''', '''// The UI element under the pointer, when it is picture-sized: where a picture
// most likely is when the app doesn't call it an image.
static thread_local RECT g_lkElemRect;

static bool LkUiaWordAt(POINT pt, LkHit& hit) {
    g_lkElemRect = {};
    winrt::com_ptr<IUIAutomation> uia;''')
rep('''    RECT imageRect{};
    const bool onImage = LkUiaImageAt(walker.get(), el.get(), pt, imageRect);''', '''    RECT imageRect{};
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
    }''')
rep('''        hit.rect = LkAreaAround(job.pt);
        via = L"area";''', '''        if (!IsRectEmpty(&g_lkElemRect)) {
            hit.rect = g_lkElemRect;
            via = L"element";
        } else {
            hit.rect = LkAreaAround(job.pt);
            via = L"area";
        }''')
# No word under the pointer and a picture-sized element there: a picture, even when OCR reads its lettering
# (thumbnails carry big titles). Without such an element, only "next to no text" counts.
rep('''    if (!ok && ocrWords >= 0 && ocrWords <= 3) {''',
    '''    if (!ok && (!IsRectEmpty(&g_lkElemRect) || (ocrWords >= 0 && ocrWords <= 3))) {''')
open(p, 'w', encoding='utf-8', newline='').write(s)
print('edited lookup.inc (element rect)')
