//! Polish (R2-6c): a UI Automation provider for Start's window and the floating phone's window.
//! Everything is custom-drawn, so each window publishes a flat list of elements (name, control type, screen bounds,
//! focus) from the UI thread; UIA reads that snapshot from its own threads. Invoke / SetFocus are posted back to the
//! UI thread (WM_A11Y) and run through the same code paths as the keyboard.
use std::collections::HashMap;
use std::sync::Mutex;

use windows::core::{implement, IUnknown, Interface, Result, BSTR, VARIANT};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_APP};

/// Posted to a window when a UIA client invoked or focused one of its elements.
pub const WM_A11Y: u32 = WM_APP + 40;

pub const BUTTON: i32 = UIA_ButtonControlTypeId.0;
pub const LIST_ITEM: i32 = UIA_ListItemControlTypeId.0;
pub const TAB_ITEM: i32 = UIA_TabItemControlTypeId.0;
pub const MENU_ITEM: i32 = UIA_MenuItemControlTypeId.0;
pub const EDIT: i32 = UIA_EditControlTypeId.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Elem {
    /// Stable identity ("tile:<app id>", "ph:Dnd", "rail:S", "menu:2", "f:Top", ...).
    pub key: String,
    pub name: String,
    pub role: i32,
    /// Screen pixels: left, top, width, height.
    pub rect: [f64; 4],
    pub offscreen: bool,
    /// Tooltip / extra description (HelpText).
    pub help: String,
    /// Edit fields: their text.
    pub value: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act { Invoke, Focus }

#[derive(Default)]
struct Tree {
    name: String,
    elems: Vec<Elem>,
    focus: Option<String>,
    ids: HashMap<String, i32>,
    next: i32,
}

static TREES: Mutex<Vec<(isize, Tree)>> = Mutex::new(Vec::new());
static ACTS: Mutex<Vec<(isize, String, Act)>> = Mutex::new(Vec::new());

fn with_tree<R>(hwnd: isize, f: impl FnOnce(&mut Tree) -> R) -> R {
    let mut g = TREES.lock().unwrap();
    if !g.iter().any(|(h, _)| *h == hwnd) {
        g.push((hwnd, Tree { next: 1, ..Default::default() }));
    }
    let t = &mut g.iter_mut().find(|(h, _)| *h == hwnd).unwrap().1;
    f(t)
}

/// Whether any UIA client (Narrator, Inspect, ...) is listening; the UI skips publishing when none is.
pub fn listening() -> bool { unsafe { UiaClientsAreListening().as_bool() } }

/// Publish a window's elements (UI thread). Raises a focus-changed event when the focused element changed (`raise`:
/// never while answering WM_GETOBJECT: the client that sent it is blocked until we return, the event would wait on it).
pub fn publish(hwnd: HWND, name: &str, elems: Vec<Elem>, focus: Option<String>, raise: bool) {
    let h = hwnd.0 as isize;
    let changed = with_tree(h, |t| {
        t.name = name.to_string();
        for e in &elems {
            if !t.ids.contains_key(&e.key) {
                t.ids.insert(e.key.clone(), t.next);
                t.next += 1;
            }
        }
        let focus = focus.filter(|f| elems.iter().any(|e| e.key == *f));
        t.elems = elems;
        let ch = focus != t.focus;
        t.focus = focus.clone();
        if ch { focus } else { None }
    });
    if let (Some(k), true) = (changed, raise) {
        // outside the lock: UIA may call back into the snapshot from its own threads while raising
        let p: IRawElementProviderSimple = Frag { hwnd: h, key: k }.into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&p, UIA_AutomationFocusChangedEventId);
        }
    }
}

/// WM_GETOBJECT with UiaRootObjectId: hand UIA the window's root provider.
pub fn reply(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let root: IRawElementProviderSimple = Root { hwnd: hwnd.0 as isize }.into();
    unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &root) }
}

/// Invoke / focus requests UIA made for this window since the last call (UI thread, on WM_A11Y).
pub fn take_acts(hwnd: HWND) -> Vec<(String, Act)> {
    let h = hwnd.0 as isize;
    let mut g = ACTS.lock().unwrap();
    let (mine, rest): (Vec<_>, Vec<_>) = g.drain(..).partition(|(w, _, _)| *w == h);
    *g = rest;
    mine.into_iter().map(|(_, k, a)| (k, a)).collect()
}

fn request(hwnd: isize, key: &str, a: Act) -> Result<()> {
    if !with_tree(hwnd, |t| t.elems.iter().any(|e| e.key == key)) {
        return Err(gone());
    }
    ACTS.lock().unwrap().push((hwnd, key.to_string(), a));
    unsafe { PostMessageW(HWND(hwnd as _), WM_A11Y, WPARAM(0), LPARAM(0)) }
}

fn elem(hwnd: isize, key: &str) -> Result<(Elem, usize, usize, bool, i32)> {
    with_tree(hwnd, |t| {
        let i = t.elems.iter().position(|e| e.key == key).ok_or_else(gone)?;
        Ok((t.elems[i].clone(), i, t.elems.len(), t.focus.as_deref() == Some(key), *t.ids.get(key).unwrap_or(&0)))
    })
}

fn frag_at(hwnd: isize, i: usize) -> Result<IRawElementProviderFragment> {
    let key = with_tree(hwnd, |t| t.elems.get(i).map(|e| e.key.clone()));
    match key {
        Some(k) => Ok(Frag { hwnd, key: k }.into()),
        None => none(),
    }
}

/// The element went away (UIA_E_ELEMENTNOTAVAILABLE).
fn gone() -> windows::core::Error { windows::core::Error::from(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)) }

/// "No element": S_OK with a null result.
fn none<T: Interface>() -> Result<T> { Err(windows::core::Error::empty()) }

// ---------------------------------------------------------------- the window root

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    hwnd: isize,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, _id: UIA_PATTERN_ID) -> Result<IUnknown> { none() }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let name = with_tree(self.hwnd, |t| t.name.clone());
        Ok(match id {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(name)),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(if name == "Start" { "HoloStart" } else { "HoloPhone" })),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd as _)) } }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let n = with_tree(self.hwnd, |t| t.elems.len());
        match d {
            NavigateDirection_FirstChild if n > 0 => frag_at(self.hwnd, 0),
            NavigateDirection_LastChild if n > 0 => frag_at(self.hwnd, n - 1),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(HWND(self.hwnd as _), &mut r)? };
        Ok(UiaRect { left: r.left as f64, top: r.top as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> { Ok(()) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Root { hwnd: self.hwnd }.into()) }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        // the smallest element under the point
        let k = with_tree(self.hwnd, |t| {
            t.elems
                .iter()
                .filter(|e| !e.offscreen && x >= e.rect[0] && y >= e.rect[1] && x < e.rect[0] + e.rect[2] && y < e.rect[1] + e.rect[3])
                .min_by(|a, b| (a.rect[2] * a.rect[3]).total_cmp(&(b.rect[2] * b.rect[3])))
                .map(|e| e.key.clone())
        });
        match k {
            Some(key) => Ok(Frag { hwnd: self.hwnd, key }.into()),
            None => Ok(Root { hwnd: self.hwnd }.into()),
        }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match with_tree(self.hwnd, |t| t.focus.clone()) {
            Some(key) => Ok(Frag { hwnd: self.hwnd, key }.into()),
            None => none(),
        }
    }
}

// ---------------------------------------------------------------- one element

#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct Frag {
    hwnd: isize,
    key: String,
}

#[implement(IInvokeProvider)]
struct Invoker {
    hwnd: isize,
    key: String,
}

impl IInvokeProvider_Impl for Invoker_Impl {
    fn Invoke(&self) -> Result<()> { request(self.hwnd, &self.key, Act::Invoke) }
}

impl IRawElementProviderSimple_Impl for Frag_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider) }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let (e, ..) = elem(self.hwnd, &self.key)?;
        if id == UIA_InvokePatternId && e.role != EDIT {
            let i: IInvokeProvider = Invoker { hwnd: self.hwnd, key: self.key.clone() }.into();
            return i.cast();
        }
        none()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (e, _, _, focused, _) = elem(self.hwnd, &self.key)?;
        Ok(match id {
            UIA_NamePropertyId => VARIANT::from(BSTR::from(e.name.as_str())),
            UIA_ControlTypePropertyId => VARIANT::from(e.role),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(e.key.as_str())),
            UIA_HelpTextPropertyId if !e.help.is_empty() => VARIANT::from(BSTR::from(e.help.as_str())),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focused),
            UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(e.offscreen),
            UIA_IsContentElementPropertyId | UIA_IsControlElementPropertyId => VARIANT::from(true),
            UIA_ValueValuePropertyId if e.value.is_some() => VARIANT::from(BSTR::from(e.value.unwrap_or_default())),
            UIA_FrameworkIdPropertyId => VARIANT::from(BSTR::from("HoloStart")),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { none() }
}

impl IRawElementProviderFragment_Impl for Frag_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (_, i, n, _, _) = elem(self.hwnd, &self.key)?;
        match d {
            NavigateDirection_Parent => Ok(Root { hwnd: self.hwnd }.into()),
            NavigateDirection_NextSibling if i + 1 < n => frag_at(self.hwnd, i + 1),
            NavigateDirection_PreviousSibling if i > 0 => frag_at(self.hwnd, i - 1),
            _ => none(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let (.., id) = elem(self.hwnd, &self.key)?;
        unsafe {
            let sa = SafeArrayCreateVector(VT_I4, 0, 2);
            if sa.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            for (i, v) in [UiaAppendRuntimeId as i32, id].iter().enumerate() {
                let ix = i as i32;
                SafeArrayPutElement(sa, &ix, v as *const i32 as *const _)?;
            }
            Ok(sa)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (e, ..) = elem(self.hwnd, &self.key)?;
        if e.offscreen {
            return Ok(UiaRect::default());
        }
        Ok(UiaRect { left: e.rect[0], top: e.rect[1], width: e.rect[2], height: e.rect[3] })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> { request(self.hwnd, &self.key, Act::Focus) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { Ok(Root { hwnd: self.hwnd }.into()) }
}

/// The bounding box (screen px) of a projected quad given in some local space, via `to_screen`.
pub fn bounds(pts: &[(f32, f32)], to_screen: impl Fn(f32, f32) -> (f64, f64)) -> [f64; 4] {
    let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in pts {
        let (sx, sy) = to_screen(x, y);
        l = l.min(sx);
        t = t.min(sy);
        r = r.max(sx);
        b = b.max(sy);
    }
    if l > r {
        return [0.0; 4];
    }
    [l.floor(), t.floor(), (r - l).ceil(), (b - t).ceil()]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publish_assigns_stable_ids_and_tracks_focus() {
        let h = HWND(0x1234 as _);
        let e = |k: &str| Elem { key: k.into(), name: k.into(), role: BUTTON, rect: [0.0, 0.0, 10.0, 10.0], offscreen: false, help: String::new(), value: None };
        publish(h, "Start", vec![e("a"), e("b")], Some("zz".into()), false); // unknown focus is dropped
        let (_, i, n, f, id_b) = elem(0x1234, "b").unwrap();
        assert_eq!((i, n, f), (1, 2, false));
        publish(h, "Start", vec![e("b"), e("c")], None, false);
        let (_, i, _, _, id_b2) = elem(0x1234, "b").unwrap();
        assert_eq!((i, id_b2), (0, id_b));
        assert!(elem(0x1234, "a").is_err());
        assert_eq!(bounds(&[(1.0, 2.0), (5.5, 9.0)], |x, y| (x as f64 * 2.0, y as f64)), [2.0, 2.0, 9.0, 7.0]);
    }
}
