//! One test: windows belong to the thread that made them, and handle counts are the program's.

use coverglow::draw::image::{Image, Rgba};
use coverglow::dialog::{Field, FieldFont};
use coverglow::draw::painter::Ui;
use coverglow::win::desktop::{Monitor, Rect};
use coverglow::win::dialog::{DialogWindow, fit, grown};
use coverglow::win::hotkeys::{Keys, Shortcut, register, unregister};
use coverglow::win::window::{Event, Key, Kind, LayeredWindow, next_event};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows::Win32::System::Threading::{GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetKeyboardState, VK_CONTROL, VK_MENU, MOD_ALT, MOD_CONTROL, MOD_SHIFT};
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
    // a move up or down together with a new picture: the window itself stays, since Windows shows
    // its move one frame apart from the picture
    let hwnd = w.hwnd();
    let real = || {
        let mut r = RECT::default();
        // SAFETY: our own window, and a valid place for the result.
        unsafe { GetWindowRect(hwnd, &mut r) }.unwrap();
        (r.left, r.top)
    };
    // small changes, also none: whatever is sent to Windows, all of the picture is there
    for (x, y) in [(3, 0), (59, 29), (0, 14), (0, 14)] {
        let mut changed = img.clone();
        changed.paste(&picture(1, 1, 99), x, y);
        w.show(&changed, 30, None);
        assert!(w.pixels()[..60 * 30 * 4] == changed.crop(0, 0, 60, 30).premultiplied_bgra());
    }
    let before = real();
    for y in [110, 160, 150] {
        w.show(&img, 30, Some((200, y)));
        assert_eq!((w.position(), real()), ((200, y), before));
        assert!(w.pixels()[..60 * 30 * 4] == img.crop(0, 0, 60, 30).premultiplied_bgra());
        assert!(w.pixels()[60 * 30 * 4..].iter().all(|v| *v == 0), "the old picture is gone");
    }
    w.show(&img, 30, Some((200, 900))); // too far: now it has to move
    assert!(w.position() == (200, 900) && real() != before);
    w.show(&img, 30, Some((210, 900)));
    assert_eq!(w.position(), (210, 900));
    w.move_to(-40, 90);
    assert_eq!(w.position(), (-40, 90));
    w.alpha = 120;
    w.apply_alpha();
    events(Duration::from_millis(50));

    // mouse messages become events
    let send = |msg, wp: usize, x: i32, y: i32| {
        let y = y + 40; // the picture starts below as many empty rows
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
    // SAFETY: a message to our own window.
    let may_end = unsafe { SendMessageW(w.hwnd(), WM_QUERYENDSESSION, None, None) };
    assert_eq!((may_end.0, events(Duration::ZERO)), (1, vec![Event::SessionEnds]));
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
    send(WM_MOUSEWHEEL, 120 << 16 | 8, -30, 60);
    send(WM_MOUSEWHEEL, wheel(-120), -30, 60);
    send(WM_CLOSE, 0, 0, 0);
    assert_eq!(events(Duration::from_millis(100)), [
        Event::Wheel { x: 10, y: 10, up: true, ctrl: true },
        Event::Wheel { x: 10, y: 10, up: false, ctrl: false },
        Event::Close,
    ]);

    // touchpads send a step in many small parts
    for delta in [15; 9].iter().chain(&[-60, 50, -120, -120]) {
        send(WM_MOUSEWHEEL, wheel(*delta), -30, 60);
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
        (popup.hwnd(), WM_KEYDOWN, 0x41), // without Ctrl or Alt it is no shortcut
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
    // with Ctrl and Alt held (only for this thread)
    let mut state = [0u8; 256];
    (state[VK_CONTROL.0 as usize], state[VK_MENU.0 as usize]) = (0x80, 0x80);
    // SAFETY: a whole keyboard state, and a message to our own window.
    unsafe {
        SetKeyboardState(&state).unwrap();
        PostMessageW(Some(p), WM_KEYDOWN, WPARAM(0x4E), LPARAM(0)).unwrap();
    }
    let got = events(Duration::from_millis(50));
    unsafe { SetKeyboardState(&[0; 256]) }.unwrap();
    assert!(got.contains(&Event::Keys(Keys::parse("Ctrl+Alt+N").unwrap())), "{got:?}");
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
    // SAFETY: as above.
    assert_ne!(unsafe { GetClassLongPtrW(dialog.hwnd(), GCLP_HICONSM) }, 0, "the app's icon in the title bar");
    events(Duration::from_millis(50));
    // SAFETY: as above.
    let _ = unsafe { windows::Win32::Graphics::Gdi::InvalidateRect(Some(dialog.hwnd()), None, false) };
    let end = Instant::now() + Duration::from_millis(300);
    let asks = std::iter::from_fn(|| next_event(end)).filter(|e| *e == (dialog.hwnd(), Event::Paint)).count();
    assert_eq!(asks, 1);
    // Alt tapped alone, as when Spotify is brought to the front, must not start Windows' menu mode: it holds the thread
    let window = dialog.hwnd().0 as usize;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        // SAFETY: only a message; it ends the menu mode, so that a failing test ends too.
        let _ = unsafe { PostMessageW(Some(windows::Win32::Foundation::HWND(window as *mut _)), WM_CANCELMODE, WPARAM(0), LPARAM(0)) };
    });
    let at = Instant::now();
    // SAFETY: our own window.
    unsafe { SendMessageW(dialog.hwnd(), WM_SYSCOMMAND, Some(WPARAM(SC_KEYMENU as usize)), Some(LPARAM(0))) };
    assert!(at.elapsed() < Duration::from_millis(200), "{:?}", at.elapsed());
    events(Duration::from_millis(450));
    // a field that is put there says nothing: nobody typed
    for text in ["", "ab"] {
        let mut d = DialogWindow::new("Test", (320, 200), ([20, 30, 40], [255; 3])).unwrap();
        let field = Field { area: [30, 40, 290, 84], font: FieldFont::Mono, font_size: 16, ink: [250; 3], back: [40, 50, 60] };
        d.place_field(&field, text).unwrap();
        assert_eq!(d.field_text(), text);
        assert!(!events(Duration::from_millis(50)).contains(&Event::Typed), "{text:?}");
    }
    drop(dialog);

    the_text_field_works();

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

/// The text field of a dialog; the window is never shown.
fn the_text_field_works() {
    let post = |hwnd, msg, wp: usize| {
        // SAFETY: a message to our own window.
        unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wp), LPARAM(0)) }.unwrap()
    };
    let mut before = [0; 2];
    for (i, font) in [FieldFont::Mono, FieldFont::Text(Ui::Neu), FieldFont::Text(Ui::Shadcn)].into_iter().enumerate() {
        let mut d = DialogWindow::new("Test", (320, 200), ([20, 30, 40], [255; 3])).unwrap();
        let field = Field { area: [30, 40, 290, 84], font, font_size: 16, ink: [250; 3], back: [40, 50, 60] };
        d.place_field(&field, "ab").unwrap();
        assert_eq!(d.field_text(), "ab");
        // SAFETY: our own window; the field is its only child.
        let edit = unsafe { GetWindow(d.hwnd(), GW_CHILD) }.unwrap();
        events(Duration::from_millis(30));
        for c in "ş夜".encode_utf16() {
            post(edit, WM_CHAR, c as usize);
        }
        assert_eq!(events(Duration::from_millis(60)), [Event::Typed, Event::Typed]);
        let mut typed: Vec<char> = d.field_text().chars().collect();
        typed.sort();
        assert_eq!(typed, ['a', 'b', 'ş', '夜']); // wherever the caret was
        // Enter, Tab and Escape are the window's; nothing of them is written
        for key in [0x0D, 0x09, 0x1B] {
            post(edit, WM_KEYDOWN, key);
            post(edit, WM_CHAR, key);
        }
        let keys = [Key::Enter, Key::Tab { back: false }, Key::Escape].map(Event::Key);
        let got: Vec<Event> = events(Duration::from_millis(60)).into_iter().filter(|e| *e != Event::Typed).collect();
        assert_eq!(got, keys);
        assert_eq!(d.field_text().chars().count(), 4);
        // its mouse pointer is its own: the window doesn't answer for it
        // SAFETY: our own windows.
        let own = unsafe { SendMessageW(d.hwnd(), WM_SETCURSOR, Some(WPARAM(d.hwnd().0 as usize)), Some(LPARAM(HTCLIENT as isize))) };
        let fields = unsafe { SendMessageW(d.hwnd(), WM_SETCURSOR, Some(WPARAM(edit.0 as usize)), Some(LPARAM(HTCLIENT as isize))) };
        assert_eq!((own.0, fields.0), (1, 0));
        drop(d);
        events(Duration::from_millis(30));
        if i == 0 {
            before = handles();
        }
    }
    let after = handles();
    assert!((0..2).all(|i| after[i] <= before[i]), "{before:?} {after:?}");
}

#[test]
fn a_grown_window_stays_on_the_screen() {
    let work = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
    let at = |left, top, w, h| fit(Rect { left, top, right: left + w, bottom: top + h }, work);
    assert_eq!(at(300, 200, 500, 400), (300, 200));
    assert_eq!(at(300, 700, 500, 600), (300, 440));
    assert_eq!(at(-20, 900, 500, 1200), (0, 0)); // higher than the screen: the title bar stays reachable
    assert_eq!(at(1800, 10, 500, 100), (1420, 10));
}

#[test]
fn a_window_grows_on_the_monitor_that_holds_its_middle() {
    let monitor = |left, right| Rect { left, top: 0, right, bottom: 1040 };
    let all = [monitor(0, 1920), monitor(1920, 3840)].map(|r| Monitor { full: r, work: r });
    let window = |left| Rect { left, top: 300, right: left + 500, bottom: 500 };
    assert_eq!(grown(window(1910), (500, 400), &all), (1920, 300)); // 10 pixels are on the left one
    assert_eq!(grown(window(1500), (500, 400), &all), (1420, 300));
}
