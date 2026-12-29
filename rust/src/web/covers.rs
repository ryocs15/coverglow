//! Small covers for the lists: in memory, else on disk, else from the internet.

use super::Web;
use crate::draw::image::Rgb;
use crate::log::monotonic;
use crate::net::{Request, read};
use crate::picture::decode;
use crate::store::{cache_file, cache_trim, cache_write};
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime};

#[derive(Default)]
pub(super) struct Covers(Mutex<Known>);

#[derive(Default)]
struct Known {
    /// None: there is no usable picture at this address.
    pictures: HashMap<String, Option<Arc<Rgb>>>,
    /// When a cover was last asked for by `want_covers`.
    asked: HashMap<String, f64>,
}

impl Covers {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Web {
    /// A cover if it is loaded.
    pub fn cover(&self, url: &str) -> Option<Arc<Rgb>> {
        self.covers.known().pictures.get(url).cloned().flatten()
    }

    /// Load the covers on the screen that are missing; one try per 30 s.
    pub fn want_covers(self: &Arc<Self>, urls: &[&str]) {
        let now = monotonic();
        let missing: Vec<String> = {
            let mut k = self.covers.known();
            let old = |t: &f64| now - t <= 30.0;
            let missing: Vec<_> = urls
                .iter()
                .filter(|u| !k.pictures.contains_key(**u) && !k.asked.get(**u).is_some_and(old))
                .map(|u| u.to_string())
                .collect();
            k.asked.retain(|_, t| old(t));
            k.asked.extend(missing.iter().map(|u| (u.clone(), now)));
            missing
        };
        self.load_covers(missing);
    }

    /// Load covers on other threads, 4 at a time; each one counts as a change.
    pub(super) fn load_covers(self: &Arc<Self>, mut urls: Vec<String>) {
        urls.sort();
        urls.dedup(); // an album's songs share one cover
        {
            let k = self.covers.known();
            urls.retain(|u| !k.pictures.contains_key(u));
        }
        if urls.is_empty() {
            return;
        }
        let web = self.clone();
        thread::spawn(move || {
            let left = Mutex::new(urls);
            let next = || left.lock().unwrap_or_else(|e| e.into_inner()).pop();
            thread::scope(|s| {
                for _ in 0..4 {
                    s.spawn(|| {
                        while let Some(url) = next() {
                            web.load_cover(&url);
                            web.changed();
                        }
                    });
                }
            });
            cache_trim(&web.cache, "covers", 400);
        });
    }

    /// A small cover, now: this takes a while.
    pub(super) fn cover_now(&self, url: &str) -> Option<Arc<Rgb>> {
        if !self.covers.known().pictures.contains_key(url) {
            self.load_cover(url);
        }
        self.cover(url)
    }

    fn load_cover(&self, url: &str) {
        let path = cache_file(&self.cache, "covers", url);
        let saved = fs::read(&path).ok().and_then(|data| decode(&data));
        let picture = if saved.is_some() {
            // reading counts as use: cache_trim deletes the oldest
            let touch = |f: fs::File| f.set_modified(SystemTime::now());
            let _ = fs::OpenOptions::new().write(true).open(&path).and_then(touch);
            saved
        } else {
            let request = Request { timeout: Duration::from_secs(10), ..Request::get(url.into()) };
            match read(&*self.http, &request) {
                Ok(data) => {
                    let picture = decode(&data);
                    if picture.is_some() {
                        cache_write(&path, &data);
                    }
                    picture
                }
                Err(e) if e.is_transient() => return, // try again later
                Err(_) => None,
            }
        };
        let mut k = self.covers.known();
        if k.pictures.len() > 60 {
            k.pictures.clear(); // those still needed come back from the disk
        }
        k.pictures.insert(url.into(), picture.map(Arc::new));
    }
}
