use coverglow::media::{Command, Gsmtc, Media, Source};
use coverglow::player::Reading;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

#[derive(Clone, Default)]
struct Fake {
    polls: Arc<AtomicU32>,
    commands: Arc<Mutex<Vec<Command>>>,
    /// Clones alive, the worker's included.
    alive: Arc<()>,
}

impl Source for Fake {
    fn read(&mut self) -> Result<Option<Reading>, String> {
        self.polls.fetch_add(1, SeqCst);
        Ok(Some(Reading { title: "Song".into(), ..Reading::default() }))
    }

    fn cover(&mut self) -> Option<Vec<u8>> {
        Some(vec![1])
    }

    fn run(&mut self, c: Command) -> Result<(), String> {
        self.commands.lock().unwrap().push(c);
        if c == Command::Next { Err("refused".into()) } else { Ok(()) }
    }
}

fn start(fake: &Fake) -> Media {
    let source = fake.clone();
    Media::start(move || Box::new(source))
}

fn ms(ms: u64) {
    sleep(Duration::from_millis(ms));
}

#[test]
fn a_command_is_followed_by_quick_polls() {
    let fake = Fake::default();
    let media = start(&fake);
    ms(500);
    assert_eq!(fake.polls.load(SeqCst), 1); // then once a second
    assert!(media.snapshot().ok && media.snapshot().title == "Song");
    media.send(Command::Seek(12.5));
    ms(1000);
    assert_eq!(*fake.commands.lock().unwrap(), [Command::Seek(12.5)]);
    let polls = fake.polls.load(SeqCst);
    assert!((5..=11).contains(&polls), "{polls}"); // every 0.1 s after the command
}

#[test]
fn a_failed_command_is_logged_and_polling_goes_on() {
    let fake = Fake::default();
    let media = start(&fake);
    media.send(Command::Next);
    media.send(Command::Toggle);
    ms(900);
    assert_eq!(*fake.commands.lock().unwrap(), [Command::Next, Command::Toggle]);
    assert!(fake.polls.load(SeqCst) >= 3 && media.snapshot().ok);
}

#[test]
fn the_worker_stops_with_its_owner() {
    let fake = Fake::default();
    let media = start(&fake);
    ms(100);
    assert_eq!(Arc::strong_count(&fake.alive), 2);
    drop(media);
    ms(400);
    assert_eq!(Arc::strong_count(&fake.alive), 1);
}

/// Only reads what plays on this PC (or that nothing does); sends no command.
#[test]
fn the_media_service_answers() {
    let answer = std::thread::spawn(|| {
        let mut s = Gsmtc::new();
        s.read().map(|r| r.map(|r| (r.pos <= r.end || r.end == 0.0, s.cover().is_none_or(|c| c.len() > 100))))
    });
    match answer.join().unwrap() {
        Ok(None) => println!("Spotify is closed"),
        Ok(Some(good)) => assert_eq!(good, (true, true)),
        Err(e) => assert!(!e.is_empty()),
    }
}

#[test]
fn a_skip_goes_on_song_by_song() {
    let fake = Fake::default();
    let media = start(&fake);
    ms(100);
    media.send(Command::Skip(1)); // this Spotify refuses
    ms(400);
    assert_eq!(*fake.commands.lock().unwrap(), [Command::Next]);
    media.send(Command::Skip(3));
    media.send(Command::Pause);
    ms(400);
    assert_eq!(fake.commands.lock().unwrap().len(), 3); // it ended with the first refusal
    assert_eq!(fake.commands.lock().unwrap()[2], Command::Pause);
}
