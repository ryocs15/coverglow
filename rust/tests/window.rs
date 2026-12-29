//! One test: windows belong to the thread that made them, and handle counts are the program's.

use coverglow::draw::image::{Image, Rgba};
use coverglow::win::dialog::DialogWindow;
use coverglow::win::hotkeys::{Shortcut, register, unregister};
use coverglow::win::window::{Event, Key, Kind, LayeredWindow, next_event};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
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
    let mut w = LayeredWindow::new("CoverglowTest", Kind::Desktop, 60, 40).unwrap();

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
    let wheel = |delta: i32| (delta << 16) as u32 as usize;
    // the wheel's position is on the screen, and Ctrl comes with it
    send(WM_MOUSEWHEEL, 120 << 16 | 8, -30, 100);
    send(WM_MOUSEWHEEL, wheel(-120), -30, 100);
    send(WM_CLOSE, 0, 0, 0);
    assert_eq!(events(Duration::from_millis(100)), [
        Event::Wheel { x: 10, y: 10, up: true, ctrl: true },
        Event::Wheel { x: 10, y: 10, up: false, ctrl: false },
        Event::Close,
    ]);

    // touchpads send a step in many small parts
    for delta in [15; 9].iter().chain(&[-60, 50, -120, -120]) {
        send(WM_MOUSEWHEEL, wheel(*delta), -30, 100);
    }
    let ups: Vec<bool> = events(Duration::from_millis(100))
        .iter()
        .map(|e| matches!(e, Event::Wheel { up: true, .. }))
        .collect();
    assert_eq!(ups, [true, false, false]);

    // messages that are sent, not posted, are noticed at once too
    let hwnd = w.hwnd().0 as usize;
    let sender = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        let hwnd = windows::Win32::Foundation::HWND(hwnd as *mut _);
        // SAFETY: the window lives until the end of the test, which waits for this thread.
        unsafe { SendMessageW(hwnd, WM_DISPLAYCHANGE, None, None) };
    });
    let start = Instant::now();
    let got = std::iter::from_fn(|| next_event(start + Duration::from_secs(2))).find(|(_, e)| *e == Event::DisplayChange);
    assert!(got.is_some() && start.elapsed().as_millis() < 300, "{:?}", start.elapsed());
    sender.join().unwrap();

    // two windows don't mix their events, and keys arrive
    let popup = LayeredWindow::new("CoverglowTest", Kind::Popup, 30, 30).unwrap();
    events(Duration::from_millis(50));
    for (hwnd, msg, wp) in [
        (popup.hwnd(), WM_KEYDOWN, 0x1B),
        (w.hwnd(), WM_MOUSELEAVE, 0),
        (popup.hwnd(), WM_KEYDOWN, 0x08),
        (popup.hwnd(), WM_KEYDOWN, 0x41),
        (popup.hwnd(), WM_ACTIVATE, 0),
    ] {
        // SAFETY: messages to our own windows.
        unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wp), LPARAM(0)) }.unwrap();
    }
    let end = Instant::now() + Duration::from_millis(100);
    let got: Vec<_> = std::iter::from_fn(|| next_event(end)).filter(|(_, e)| !matches!(e, Event::Move { .. })).collect();
    let (p, own) = (popup.hwnd(), w.hwnd());
    assert_eq!(got, [
        (p, Event::Key(Key::Escape)),
        (own, Event::Leave),
        (p, Event::Key(Key::Back)),
        (p, Event::FocusLost),
    ]);
    drop(popup);

    // a shortcut nobody uses: Windows gives it, once, and takes it back
    let (keys, f24) = (MOD_CONTROL | MOD_ALT | MOD_SHIFT, 0x87);
    if register(w.hwnd(), 77, keys, f24) {
        assert!(!register(w.hwnd(), 78, keys, f24));
        unregister(w.hwnd(), 77);
        assert!(register(w.hwnd(), 77, keys, f24));
        unregister(w.hwnd(), 77);
    }
    send(WM_HOTKEY, 2, 0, 0);
    send(WM_HOTKEY, 99, 0, 0);
    assert_eq!(events(Duration::from_millis(50)), [Event::Shortcut(Shortcut::Next)]);

    // an overlay can let the mouse through
    let toast = LayeredWindow::new("CoverglowTest", Kind::Overlay, 30, 30).unwrap();
    // SAFETY: our own window.
    let through = || unsafe { GetWindowLongPtrW(toast.hwnd(), GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 != 0;
    toast.raise_to((300, 300));
    assert!(toast.position() == (300, 300) && !through());
    for on in [true, false] {
        toast.click_through(on);
        assert_eq!(through(), on);
    }
    drop(toast);

    // a normal window: its inside has the size asked for, and it asks to be drawn again
    let mut dialog = DialogWindow::new("Test", (320, 200), ([20, 30, 40], [255; 3])).unwrap();
    dialog.show(&Rgba::new(320, 200, [20, 30, 40, 255]));
    let mut inner = windows::Win32::Foundation::RECT::default();
    // SAFETY: our own window.
    unsafe { GetClientRect(dialog.hwnd(), &mut inner) }.unwrap();
    assert_eq!((inner.right, inner.bottom), (320, 200));
    events(Duration::from_millis(50));
    // SAFETY: as above.
    let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(Some(dialog.hwnd()), None, false) };
    let end = Instant::now() + Duration::from_millis(300);
    let asks = std::iter::from_fn(|| next_event(end)).filter(|e| *e == (dialog.hwnd(), Event::Paint)).count();
    assert_eq!(asks, 1);
    drop(dialog);

    // waiting ends on time
    let start = Instant::now();
    assert!(next_event(start + Duration::from_millis(60)).is_none());
    assert!((50..200).contains(&start.elapsed().as_millis()));

    // windows give back everything they took
    drop(w);
    let before = handles();
    for _ in 0..50 {
        let mut w = LayeredWindow::new("CoverglowTest", Kind::Desktop, 200, 100).unwrap();
        w.show(&picture(200, 100, 5), 100, None);
    }
    assert_eq!(handles(), before);
}
