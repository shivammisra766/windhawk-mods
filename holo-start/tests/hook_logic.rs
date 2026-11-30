//! Win-key state machine fed with synthetic events (D12: the real hook is never installed by a test).
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

use sys::hook::{Decision, KeyEvent, WinTap, MASK_TAG, MASK_VK};

const LWIN: u32 = 0x5B;
const RWIN: u32 = 0x5C;

fn ev(vk: u32, down: bool) -> KeyEvent {
    KeyEvent { vk, down, ours: false, mods_held: false }
}
fn run(t: &mut WinTap, evs: &[KeyEvent]) -> Vec<Decision> {
    evs.iter().map(|e| t.feed(*e)).collect()
}
use Decision::*;

#[test]
fn lone_tap_toggles_and_is_masked() {
    let mut t = WinTap::new();
    assert_eq!(run(&mut t, &[ev(LWIN, true), ev(LWIN, false)]), [PassAndMask, Toggle]);
    assert!(!t.win_held());
    let mut t = WinTap::new();
    assert_eq!(run(&mut t, &[ev(RWIN, true), ev(RWIN, false)]), [PassAndMask, Toggle]);
}

#[test]
fn our_mask_key_does_not_break_the_tap() {
    let mut t = WinTap::new();
    let mask = |down| KeyEvent { vk: MASK_VK as u32, down, ours: true, mods_held: false };
    assert_eq!(run(&mut t, &[ev(LWIN, true), mask(true), mask(false), ev(LWIN, false)]), [PassAndMask, Pass, Pass, Toggle]);
}

#[test]
fn combos_never_toggle() {
    for other in [0x45u32 /*E*/, 0x58 /*X*/, 0x44 /*D*/, 0x4C /*L*/, 0x25 /*Left*/, 0x10 /*Shift*/, 0xA2 /*LCtrl*/, 0x09 /*Tab*/] {
        let mut t = WinTap::new();
        let d = run(&mut t, &[ev(LWIN, true), ev(other, true), ev(other, false), ev(LWIN, false)]);
        assert_eq!(d, [PassAndMask, Pass, Pass, Pass], "Win+{other:#x}");
    }
    // other key released after Win
    let mut t = WinTap::new();
    assert_eq!(run(&mut t, &[ev(LWIN, true), ev(0x45, true), ev(LWIN, false), ev(0x45, false)]), [PassAndMask, Pass, Pass, Pass]);
}

#[test]
fn modifier_held_before_win_is_a_combo() {
    let mut t = WinTap::new();
    let d = run(&mut t, &[KeyEvent { vk: LWIN, down: true, ours: false, mods_held: true }, ev(LWIN, false)]);
    assert_eq!(d, [PassAndMask, Pass]);
}

#[test]
fn autorepeat_masks_once_and_still_toggles() {
    let mut t = WinTap::new();
    let d = run(&mut t, &[ev(LWIN, true), ev(LWIN, true), ev(LWIN, true), ev(LWIN, false)]);
    assert_eq!(d, [PassAndMask, Pass, Pass, Toggle]);
}

#[test]
fn both_win_keys_do_not_toggle() {
    let mut t = WinTap::new();
    let d = run(&mut t, &[ev(LWIN, true), ev(RWIN, true), ev(RWIN, false), ev(LWIN, false)]);
    assert_eq!(d, [PassAndMask, Pass, Pass, Pass]);
}

#[test]
fn state_resets_between_presses() {
    let mut t = WinTap::new();
    run(&mut t, &[ev(LWIN, true), ev(0x45, true), ev(0x45, false), ev(LWIN, false)]);
    assert_eq!(run(&mut t, &[ev(LWIN, true), ev(LWIN, false)]), [PassAndMask, Toggle]);
    // stray up without down (e.g. hook installed while Win was held)
    let mut t = WinTap::new();
    assert_eq!(run(&mut t, &[ev(LWIN, false)]), [Pass]);
    assert_eq!(run(&mut t, &[ev(0x41, true), ev(0x41, false)]), [Pass, Pass]);
}

#[test]
fn mask_inputs_are_tagged_vk_e8() {
    let i = sys::hook::mask_inputs();
    unsafe {
        assert_eq!(i[0].Anonymous.ki.wVk.0, 0xE8);
        assert_eq!(i[0].Anonymous.ki.dwFlags.0, 0);
        assert_eq!(i[1].Anonymous.ki.dwFlags.0, 2); // KEYUP
        assert_eq!(i[0].Anonymous.ki.dwExtraInfo, MASK_TAG);
        assert_eq!(i[1].Anonymous.ki.dwExtraInfo, MASK_TAG);
    }
}
