//! One piece of work on a thread of its own, and its result.

use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

/// Dropped before it is done: the work goes on, its result goes nowhere.
pub struct Job<T>(Receiver<T>);

impl<T: Send + 'static> Job<T> {
    pub fn start(work: impl FnOnce() -> T + Send + 'static) -> Job<T> {
        let (to, from) = channel();
        thread::spawn(move || _ = to.send(work()));
        Job(from)
    }

    /// None: not done yet. Some(None): it ended with a panic.
    pub fn take(&self) -> Option<Option<T>> {
        match self.0.try_recv() {
            Ok(result) => Some(Some(result)),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        }
    }
}
