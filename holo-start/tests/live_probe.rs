//! Read-only probes of the real system (no hook, no launch, no writes outside a temp folder).
//! Ignored by default; run: cargo test --test live_probe -- --ignored --nocapture
#[path = "../src/sys/mod.rs"]
#[allow(unused)]
mod sys;

#[test]
#[ignore]
fn apps_and_icons() {
    let t = std::time::Instant::now();
    let apps = sys::apps::enumerate();
    println!("enumerate: {} apps in {:?}", apps.len(), t.elapsed());
    assert!(apps.len() > 20);
    let packaged = apps.iter().filter(|a| a.packaged).count();
    let with_target = apps.iter().filter(|a| a.target.is_some()).count();
    println!("packaged {packaged}, desktop with file target {with_target}");
    for a in apps.iter().take(5) {
        println!("  {:?}", a);
    }
    let t = std::time::Instant::now();
    let mut ok = 0;
    for a in &apps {
        for px in [16u32, 32, 48, 96] {
            if let Some(b) = sys::apps::icon(a, px) {
                assert_eq!((b.width, b.height, b.bgra.len()), (px, px, (px * px * 4) as usize));
                assert!(b.bgra.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "premultiplied: {}", a.name);
                ok += 1;
            }
        }
    }
    println!("icons: {ok}/{} in {:?}", apps.len() * 4, t.elapsed());
    let tmp = std::env::temp_dir().join(format!("holo-sys-probe-{}", std::process::id()));
    sys::paths::set_data_dir(tmp.clone());
    println!("first-run pins: {:?}", sys::pins::load(&apps));
    let _ = std::fs::remove_dir_all(tmp);
}

#[test]
#[ignore]
fn user_and_phone() {
    let t = std::time::Instant::now();
    println!("display name: {:?} ({:?})", sys::life::user_display_name(), t.elapsed());
    let t = std::time::Instant::now();
    let p = sys::life::user_picture(96);
    println!("picture: {:?} ({:?})", p.as_ref().map(|b| (b.width, b.height, b.bgra.len())), t.elapsed());
    println!("bar island rect: {:?}", sys::life::bar_island_rect());
    let hub = sys::phone::PhoneHub::start(Box::new(|| {}));
    let s = hub.state();
    println!("phone: {} {:?} battery {:?} notifs {} last_seen {:?}", s.name, s.link, s.battery, s.notifs.len(), s.last_seen_ms);
    println!("phone apps: {}", hub.apps().len());
}
