mod common;

use coverglow::win::desktop::{Monitor, Rect, behind, keep_visible, monitors, small_wallpaper, system_prefers_light};
use coverglow::win::spotify::search_links;

fn monitor([left, top, right, bottom]: [i32; 4]) -> Monitor {
    let full = Rect { left, top, right, bottom };
    Monitor { full, work: full }
}

#[test]
fn saved_position_on_a_second_monitor_is_kept() {
    let mut all = vec![[0, 0, 1920, 1080], [1920, 0, 3840, 1080], [-1280, 0, 0, 1024]].into_iter().map(monitor).collect::<Vec<_>>();
    for pos in [(100, 100), (2500, 200), (-1000, 50)] {
        assert_eq!(keep_visible(pos, (380, 80), 30, &all), pos);
    }
    all.remove(1); // monitor unplugged
    let (x, y) = keep_visible((2500, 200), (380, 80), 30, &all);
    assert!((0..=1920 - 380).contains(&x) && y == 200, "{x} {y}");
    assert_eq!(keep_visible((-9000, 5000), (380, 80), 30, &all), (-1280, 1024 - 80)); // the nearest one
    assert_eq!(keep_visible((5, 5), (380, 80), 30, &[]), (5, 5)); // no monitor at all (remote session)
}

#[test]
fn a_moved_taskbar_does_not_hide_the_widget() {
    let full = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };
    let all = [Monitor { full, work: Rect { left: 60, top: 40, ..full } }];
    assert_eq!(keep_visible((-5000, -5000), (380, 268), 30, &all), (60, 40));
}

#[test]
fn glass_matches_python() {
    let f = common::fixture("glass");
    for c in &f.cases {
        let rect = |k: &str| {
            let [left, top, right, bottom]: [i32; 4] = serde_json::from_value(c[k].clone()).unwrap();
            Rect { left, top, right, bottom }
        };
        let small = small_wallpaper(&f.image(&c["src"]), rect("monitor"), c["stretch"] == true);
        assert_eq!(f.diff(&behind(&small, rect("monitor"), rect("area")), &c["out"]), None, "{c}");
    }
}

#[test]
fn search_links_match_python() {
    for c in &common::fixture("links").cases {
        let (uri, web) = search_links(c[0].as_str().unwrap());
        assert_eq!((uri.as_str(), web.as_str()), (c[1].as_str().unwrap(), c[2].as_str().unwrap()));
    }
}

#[test]
fn this_pc_has_a_monitor() {
    let all = monitors();
    assert!(!all.is_empty());
    for m in all {
        assert!(m.full.right > m.full.left && m.work.bottom > m.work.top && m.work.top >= m.full.top);
    }
    system_prefers_light(); // reads the registry
}
