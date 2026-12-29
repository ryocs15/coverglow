//! One test: windows belong to the thread that made them, and handle counts are the program's.

use coverglow::draw::image::{Image, Rgba};
use coverglow::win::window::{Event, LayeredWindow, next_event};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::*;

fn picture(w: usize, h: usize, seed: usize) -> Rgba {
    Image { w, h, data: (0..w * h * 4).map(|i| ((i * 31 + seed) % 256) as u8).collect() }
}

fn events(until: Duration) -> Vec<Event> {
    let end = Instant::now() + until;
    let all = std::iter::from_fn(|| next_event(end).map(|(_, e)| e));
    all.filter(|e| !matches!(e, Event::Move { .. })).collect() // the real mouse may be moving
}

fn handles() -> [u32; 2] {
    // SAFETY: the current process' own handle is always valid.
    [GR_GDIOBJECTS, GR_USEROBJECTS].map(|kind| unsafe { GetGuiResources(GetCurrentProcess(), kind) })
}

#[test]
fn the_window_works() {
    let mut w = LayeredWindow::new("CoverglowTest", 60, 40).unwrap();

    // it shows what was drawn: the upper rows, and nothing where the picture before was taller
    w.show(&picture(60, 40, 1), 40, Some((200, 150)));
    let (img, part) = (picture(60, 40, 2), picture(20, 5, 3));
    w.show(&img, 30, None);
    w.show_part(&part, 7, 11);
    let mut want = Rgba::new(60, 40, [0; 4]);
    want.paste(&img.crop(0, 0, 60, 30), 0, 0);
    want.paste(&part, 7, 11);
    assert!(w.pixels() == want.premultiplied_bgra());
    w.show_part(&part, 50, -2); // partly outside: cut off
    want.paste(&part, 50, -2);
    assert!(w.pixels() == want.premultiplied_bgra());
    assert_eq!(w.position(), (200, 150));
    w.move_to(-40, 90);
    assert_eq!(w.position(), (-40, 90));
    w.alpha = 120;
    w.apply_alpha();
    events(Duration::from_millis(50));

    // mouse messages become events
    let send = |msg, wp: usize, x: i32, y: i32| {
        let lp = LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as i32 as isize);
        // SAFETY: a message to our own window.
        unsafe { PostMessageW(Some(w.hwnd()), msg, WPARAM(wp), lp) }.unwrap();
    };
    send(WM_LBUTTONDOWN, 1, 5, 6);
    send(WM_LBUTTONUP, 0, -3, -4); // released outside: the window still hears it
    send(WM_LBUTTONDBLCLK, 1, 5, 6);
    send(WM_LBUTTONUP, 0, 5, 6);
    send(WM_RBUTTONUP, 0, 9, 8);
    send(WM_MOUSELEAVE, 0, 0, 0);
    let got = events(Duration::from_millis(100));
    let at = |x, y| (x, y, (x - 40, y + 90));
    let press = |e: &Event, (x, y, screen)| matches!(*e, Event::Press { x: a, y: b, screen: s } if (a, b, s) == (x, y, screen));
    assert!(press(&got[0], at(5, 6)), "{got:?}");
    assert_eq!(got[1..], [
        Event::Release { x: -3, y: -4 },
        Event::DoubleClick { x: 5, y: 6, screen: (-35, 96) },
        Event::Release { x: 5, y: 6 },
        Event::RightClick { screen: (-31, 98) },
        Event::Leave,
    ]);
    // the wheel's position is on the screen, and Ctrl comes with it
    send(WM_MOUSEWHEEL, 120 << 16 | 8, -30, 100);
    send(WM_MOUSEWHEEL, (-120i32 as u32 & 0xFFFF_0000) as usize, -30, 100);
    send(WM_CLOSE, 0, 0, 0);
    assert_eq!(events(Duration::from_millis(100)), [
        Event::Wheel { x: 10, y: 10, up: true, ctrl: true },
        Event::Wheel { x: 10, y: 10, up: false, ctrl: false },
        Event::Close,
    ]);

    // waiting ends on time
    let start = Instant::now();
    assert!(next_event(start + Duration::from_millis(60)).is_none());
    assert!((50..200).contains(&start.elapsed().as_millis()));

    // windows give back everything they took
    drop(w);
    let before = handles();
    for _ in 0..50 {
        let mut w = LayeredWindow::new("CoverglowTest", 200, 100).unwrap();
        w.show(&picture(200, 100, 5), 100, None);
    }
    assert_eq!(handles(), before);
}
