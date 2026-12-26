//! Reads the game's window once a second, on a thread of its own, for as long as this exists. The
//! icons are only in memory meanwhile.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use deadlock_detector::capture::watch_while;
use deadlock_detector::{Detector, State, Tracker};

#[derive(Clone, Debug, PartialEq)]
pub struct Hero {
    pub id: u32,
    pub name: String,
}

#[derive(Default)]
pub struct Seen {
    pub state: Option<State>,
    /// The hero in it.
    pub hero: Option<Hero>,
    /// The window isn't 16:9: nothing can be read.
    pub wrong_shape: bool,
    pub problem: Option<String>,
}

pub struct Reader {
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
}

impl Reader {
    /// `data`: the folder with snapshot.json and the icons.
    pub fn start(title: &'static str, data: PathBuf) -> Reader {
        let reader = Reader { stop: Arc::default(), seen: Arc::default() };
        let (stop, seen) = (reader.stop.clone(), reader.seen.clone());
        std::thread::spawn(move || {
            let detector = match Detector::load(&data) {
                Ok(detector) => Arc::new(detector),
                Err(why) => return open(&seen).problem = Some(why),
            };
            while !stop.load(Ordering::Relaxed) {
                let watched = watch_while(title, Duration::from_secs(1), {
                    let (stop, seen, detector) = (stop.clone(), seen.clone(), detector.clone());
                    let mut tracker = Tracker::default();
                    move |picture| {
                        if stop.load(Ordering::Relaxed) {
                            return false;
                        }
                        let state = picture.as_ref().and_then(|picture| tracker.update(detector.read(picture).as_ref()));
                        let mut seen = open(&seen);
                        seen.wrong_shape = picture.is_none();
                        seen.problem = None;
                        if let Some(state) = state {
                            seen.hero = state.hero.map(|id| Hero { id, name: detector.hero_name(id).into() });
                            seen.state = Some(state);
                        }
                        true
                    }
                });
                if let Err(why) = watched {
                    open(&seen).problem = Some(why);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        reader
    }

    pub fn seen(&self) -> MutexGuard<'_, Seen> {
        open(&self.seen)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn open(seen: &Mutex<Seen>) -> MutexGuard<'_, Seen> {
    seen.lock().unwrap_or_else(PoisonError::into_inner)
}
