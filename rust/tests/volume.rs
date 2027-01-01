use coverglow::volume::{AppVolume, AudioSession, CoreAudio, Mixer};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A made-up program with sound: name, volume, peak; `gone` once its device is unplugged.
#[derive(Clone)]
struct Fake {
    name: &'static str,
    volume: Rc<Cell<f32>>,
    peak: f32,
    asked: Rc<Cell<u32>>,
    gone: Rc<Cell<bool>>,
}

fn fake(name: &'static str, volume: f32, peak: f32) -> Fake {
    Fake { name, volume: Rc::new(Cell::new(volume)), peak, asked: Rc::default(), gone: Rc::default() }
}

impl AudioSession for Fake {
    fn process(&self) -> &str {
        self.name
    }

    fn volume(&self) -> Option<f32> {
        (!self.gone.get()).then(|| self.volume.get())
    }

    fn set_volume(&self, v: f32) -> bool {
        self.volume.set(v);
        !self.gone.get()
    }

    fn peak(&self) -> Option<f32> {
        self.asked.set(self.asked.get() + 1);
        (!self.gone.get()).then_some(self.peak)
    }
}

#[derive(Clone, Default)]
struct Programs(Rc<RefCell<Vec<Fake>>>, Rc<Cell<u32>>);

impl Mixer for Programs {
    fn sessions(&mut self) -> Vec<Box<dyn AudioSession>> {
        self.1.set(self.1.get() + 1);
        self.0.borrow().iter().map(|f| Box::new(f.clone()) as Box<dyn AudioSession>).collect()
    }
}

fn volume(programs: Vec<Fake>) -> (AppVolume<Programs>, Programs) {
    let p = Programs(Rc::new(RefCell::new(programs)), Rc::default());
    (AppVolume::new(p.clone()), p)
}

#[test]
fn volume_is_clamped_and_set_everywhere() {
    let (a, b, other) = (fake("spotify.exe", 0.5, 0.0), fake("spotify.exe", 0.4, 0.0), fake("game.exe", 0.9, 0.0));
    let (mut v, _) = volume(vec![other.clone(), a.clone(), b.clone()]);
    assert_eq!(v.get(0.0), Some(0.5));
    assert_eq!(v.set(0.0, 1.7), 1.0);
    assert_eq!((a.volume.get(), b.volume.get(), other.volume.get()), (1.0, 1.0, 0.9));
    assert_eq!(v.set(0.0, -1.0), 0.0);
}

#[test]
fn no_session_means_no_volume() {
    let (mut v, programs) = volume(vec![fake("game.exe", 0.9, 0.8)]);
    assert_eq!((v.get(0.0), v.peak(0.0, &["spotify.exe"])), (None, 0.0));
    programs.0.borrow_mut().push(fake("spotify.exe", 0.3, 0.7)); // Spotify starts to play
    assert_eq!(v.get(0.1), Some(0.3_f32 as f64));
    assert_eq!(v.peak(8.1, &["spotify.exe"]), 0.7_f32 as f64);
    assert_eq!(v.peak(8.1, &["spotify.exe", "game.exe"]), 0.8_f32 as f64);
}

#[test]
fn sessions_are_not_listed_every_frame() {
    let (mut v, programs) = volume(vec![fake("spotify.exe", 0.5, 0.5)]);
    for i in 0..120 {
        v.peak(i as f64 / 60.0, &["spotify.exe"]);
        v.get(i as f64 / 60.0);
    }
    assert_eq!(programs.1.get(), 2); // once for the volume, once for the peaks
    v.get(3.1);
    v.peak(3.1, &["spotify.exe"]);
    assert_eq!(programs.1.get(), 3); // the volume's list is older than 3 s, the peaks' not 8 s
}

/// Every question costs Windows a quarter of a millisecond.
#[test]
fn the_loudness_is_asked_20_times_a_second() {
    let (spotify, other) = (fake("spotify.exe", 0.5, 0.5), fake("game.exe", 0.5, 0.9));
    let (mut v, _) = volume(vec![spotify.clone(), other.clone()]);
    for i in 0..64 {
        assert_eq!(v.peak(i as f64 / 64.0, &["spotify.exe"]), 0.5);
    }
    assert!((20..=23).contains(&spotify.asked.get()) && other.asked.get() == 0, "{}", spotify.asked.get());
}

#[test]
fn lost_sessions_are_looked_up_again() {
    let old = fake("spotify.exe", 0.5, 0.5);
    let (mut v, programs) = volume(vec![old.clone()]);
    v.get(0.0);
    v.peak(0.0, &["spotify.exe"]);
    old.gone.set(true); // headphones pulled out
    *programs.0.borrow_mut() = vec![fake("spotify.exe", 0.2, 0.9)];
    assert_eq!(v.get(0.1), Some(0.2_f32 as f64));
    v.peak(0.1, &["spotify.exe"]); // notices it...
    assert_eq!(v.peak(0.2, &["spotify.exe"]), 0.9_f32 as f64); // ...and has the new one next time
}

/// Only reads: whatever plays on this PC stays as it is.
#[test]
fn the_real_mixer_answers() {
    for s in CoreAudio.sessions() {
        assert!(s.process().ends_with(".exe") && s.process() == s.process().to_lowercase());
        assert!(s.volume().is_none_or(|v| (0.0..=1.0).contains(&v)));
        assert!(s.peak().is_none_or(|p| p >= 0.0));
    }
}
