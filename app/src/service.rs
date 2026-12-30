//! The work, on a thread of its own: sleeps until there's a game and the channel is live, then reads
//! the HUD and sends it to the viewers. Asleep it only asks Windows for the game's window now and then.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use deadlock_detector::{EVENT_SLOTS, SLOTS, State};

use crate::reader::{Hero, Reader};
use crate::store::Store;
use crate::twitch::{Login, Pass, Refused, Twitch};
use crate::update::{Update, Updates, Version};
use crate::{TEST_BUILD, win};

/// The game's own window, also in custom games. Not Hyperline's app, which is always open.
const GAME_WINDOW: &str = "Deadlock";
/// Between looks for the game.
const ASLEEP: Duration = Duration::from_secs(5);
/// Between looks for something new to send. Twitch takes 100 messages a minute per channel.
const TICK: Duration = Duration::from_secs(1);
/// The state is repeated this often: a viewer who just joined has nothing until the next message, and
/// the extension hides its zones after 35 s without one (its delay.ts).
const REPEAT: Duration = Duration::from_secs(10);
/// Between asking Twitch whether the channel is live.
const LIVE_EVERY: Duration = Duration::from_secs(60);
/// After something went wrong.
const RETRY: Duration = Duration::from_secs(15);
/// Between looks for a new version, when the last one worked and when it didn't.
const UPDATES_EVERY: Duration = Duration::from_secs(24 * 3600);
const UPDATES_RETRY: Duration = Duration::from_secs(3600);
/// Between asking whether the stream is over, with an update waiting for it.
const STREAM_OVER: Duration = Duration::from_secs(600);

pub enum Command {
    Connect,
    Disconnect,
    Pause(bool),
    /// From the thread that waits for the streamer to approve the login.
    LoggedIn(Result<Login, String>),
    UpdateByItself(bool),
    /// From the thread that looks for a new version: which, and whether it's downloaded.
    Looked(Result<Option<(Version, bool)>, String>),
    /// It couldn't be installed.
    UpdateFailed(Version),
    /// Ends the service.
    Stop,
}

/// A version newer than this one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Newer {
    /// The streamer has to get it.
    Out(Version),
    /// Downloaded and checked. `now`: nobody is playing or streaming, so it can be installed.
    Ready { version: Version, now: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    NotConnected,
    /// Waiting for the streamer to approve it in the browser.
    Connecting,
    Paused,
    NoGame,
    NotLive,
    /// The game isn't 16:9.
    WrongShape,
    Sending,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub what: What,
    pub account: Option<String>,
    pub problem: Option<String>,
    pub paused: bool,
    /// Whose skills viewers can hover now.
    pub hero: Option<Hero>,
    pub newer: Option<Newer>,
}

pub struct Service {
    twitch: Arc<Twitch>,
    store: Store,
    to_self: Sender<Command>,
    login: Option<Login>,
    /// Twitch's page, while the login waits to be approved.
    connecting: Option<String>,
    paused: bool,
    /// Also when the channel isn't live: to try the app without streaming (TOOLTIPS_OFFLINE=1).
    offline_too: bool,
    /// Whether the channel was live, and when to ask again.
    live: Option<(bool, Instant)>,
    pass: Option<Pass>,
    reader: Option<Reader>,
    /// In the picture now.
    hero: Option<Hero>,
    /// What viewers have, and since when.
    sent: Option<(State, Instant)>,
    problem: Option<String>,
    /// Nothing is sent before this.
    not_before: Instant,
    updates: Arc<Updates>,
    update_by_itself: bool,
    /// Didn't start before.
    failed_update: Option<Version>,
    newer: Option<Newer>,
    /// When to do the next thing about updates.
    update_at: Instant,
    /// The thread for it is running.
    looking: bool,
}

impl Service {
    pub fn new(twitch: Twitch, updates: Updates, store: Store, to_self: Sender<Command>) -> Service {
        let settings = store.settings();
        Service {
            twitch: Arc::new(twitch),
            login: store.login(),
            paused: settings.paused,
            offline_too: std::env::var_os("TOOLTIPS_OFFLINE").is_some(),
            store,
            to_self,
            connecting: None,
            live: None,
            pass: None,
            reader: None,
            hero: None,
            sent: None,
            problem: None,
            not_before: Instant::now(),
            updates: Arc::new(updates),
            // A build from this repo isn't an installed app.
            update_by_itself: settings.update_by_itself && !TEST_BUILD,
            failed_update: settings.failed_update.as_deref().and_then(Version::parse),
            newer: None,
            // Not while Windows is still starting everything.
            update_at: Instant::now() + LIVE_EVERY,
            looking: false,
        }
    }

    /// Until the app ends. `report` hears of every change.
    pub fn run(mut self, commands: Receiver<Command>, report: impl Fn(Status)) {
        let mut told = None;
        loop {
            let game = win::window_open(GAME_WINDOW);
            let what = self.step(game);
            self.update(game);
            let account = self.login.as_ref().map(|login| login.account.clone());
            let hero = self.shown().cloned();
            let status = Status { what, account, problem: self.problem.clone(), paused: self.paused, hero, newer: self.newer };
            if told.as_ref() != Some(&status) {
                report(status.clone());
                told = Some(status);
            }
            match commands.recv_timeout(if self.reader.is_some() { TICK } else { ASLEEP }) {
                Ok(Command::Stop) => return self.stop(),
                Ok(command) => self.obey(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// The hero whose skills viewers have. Not when they aren't on screen or don't get there.
    fn shown(&self) -> Option<&Hero> {
        let there = matches!(&self.sent, Some((State { bar: Some(_), .. }, _)));
        self.hero.as_ref().filter(|_| there && self.problem.is_none())
    }

    fn step(&mut self, game: bool) -> What {
        let what = self.now(game);
        if what != What::Sending {
            self.stop();
            return what;
        }
        let reader = self.reader.get_or_insert_with(|| Reader::start(GAME_WINDOW));
        let seen = reader.seen();
        let (state, wrong_shape, problem) = (seen.state.clone(), seen.wrong_shape, seen.problem.clone());
        self.hero = seen.hero.clone();
        drop(seen);
        if let Some(why) = problem {
            self.problem = Some(format!("Can't read the game: {why}"));
        } else if wrong_shape {
            return What::WrongShape;
        } else if let Some(state) = state {
            self.send(state);
        }
        What::Sending
    }

    /// What to be doing. Asks Twitch only once there's a game.
    fn now(&mut self, game: bool) -> What {
        if self.connecting.is_some() {
            return What::Connecting;
        }
        if self.login.is_none() {
            return What::NotConnected;
        }
        if self.paused {
            return What::Paused;
        }
        if !game {
            // Asked afresh for the next game.
            self.live = None;
            return What::NoGame;
        }
        match self.is_live() {
            _ if self.login.is_none() => What::NotConnected,
            true => What::Sending,
            false => What::NotLive,
        }
    }

    fn is_live(&mut self) -> bool {
        if self.offline_too {
            return true;
        }
        if let Some((live, until)) = self.live && Instant::now() < until {
            return live;
        }
        let (live, again) = match self.ask(Twitch::live) {
            Ok(live) => {
                self.problem = None;
                (live, LIVE_EVERY)
            }
            Err(why) => {
                self.problem = Some(why);
                // As it was: the internet being gone for a moment doesn't end the stream.
                (self.live.is_some_and(|(live, _)| live), RETRY)
            }
        };
        self.live = Some((live, Instant::now() + again));
        live
    }

    /// Asks something that needs the login, which only works for a few hours: renews it if needed.
    fn ask<T>(&mut self, question: impl Fn(&Twitch, &Login) -> Result<T, Refused>) -> Result<T, String> {
        let login = self.login.as_ref().ok_or("not connected")?;
        match question(&self.twitch, login) {
            Err(Refused::Answer(401, _)) => {}
            answer => return answer.map_err(Refused::text),
        }
        match self.twitch.renew(login) {
            Ok(new) => {
                let saved = self.store.save_login(Some(&new));
                let answer = question(&self.twitch, &new).map_err(Refused::text);
                self.login = Some(new);
                saved.and(answer)
            }
            // Disconnected on Twitch's site, or not used for a month.
            Err(Refused::Answer(400 | 401, _)) => {
                self.forget();
                Err("Twitch wants you to connect again".into())
            }
            Err(refused) => Err(refused.text()),
        }
    }

    /// Looks for a new version now and then, and says when it can be installed. Never during a game or
    /// a stream, also one of another game.
    fn update(&mut self, game: bool) {
        if game && let Some(Newer::Ready { now, .. }) = &mut self.newer {
            *now = false;
        }
        if game || self.looking || self.connecting.is_some() || Instant::now() < self.update_at {
            return;
        }
        let over = self.stream_over();
        if let Some(Newer::Ready { now, .. }) = &mut self.newer {
            *now = over;
        }
        if !over || matches!(self.newer, Some(Newer::Ready { .. })) {
            self.update_at = Instant::now() + STREAM_OVER;
            return;
        }
        self.looking = true;
        let (updates, to_self, by_itself, failed) =
            (self.updates.clone(), self.to_self.clone(), self.update_by_itself, self.failed_update);
        std::thread::spawn(move || {
            let ready = |update: Update| {
                let wanted = by_itself && failed != Some(update.version);
                // Without the download the streamer is still told about it.
                (update.version, wanted && updates.download(&update).is_ok())
            };
            let looked = updates.look().map(|update| update.map(ready));
            to_self.send(Command::Looked(looked))
        });
    }

    fn stream_over(&mut self) -> bool {
        if self.offline_too || self.login.is_none() {
            return true;
        }
        // An app that only sleeps also keeps its login this way: Twitch drops one that isn't used for a month.
        match self.ask(Twitch::live) {
            Ok(live) => !live,
            Err(why) => {
                if self.login.is_none() {
                    self.problem = Some(why);
                }
                false
            }
        }
    }

    fn send(&mut self, state: State) {
        let now = Instant::now();
        if now < self.not_before || !due(self.sent.as_ref(), &state, now) {
            return;
        }
        match self.try_to_send(&state) {
            Ok(()) => {
                self.problem = None;
                self.sent = Some((state, now));
            }
            Err(why) => {
                self.problem = Some(why);
                self.pass = None;
                self.not_before = now + RETRY;
            }
        }
    }

    fn try_to_send(&mut self, state: &State) -> Result<(), String> {
        let soon = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() + 300;
        let pass = match self.pass.take().filter(|pass| pass.expires_at > soon) {
            Some(pass) => pass,
            None => self.ask(Twitch::pass)?,
        };
        let sent = self.twitch.send(&pass, state).map_err(Refused::text);
        self.pass = Some(pass);
        sent
    }

    /// Stops reading, and takes back what viewers can still hover.
    fn stop(&mut self) {
        (self.reader, self.hero) = (None, None);
        if let (Some((state, _)), Some(pass)) = (self.sent.take(), &self.pass)
            && hoverable(&state)
        {
            // If it fails, the extension hides them by itself a little later.
            let _ = self.twitch.send(pass, &nothing());
        }
    }

    fn forget(&mut self) {
        self.stop();
        (self.login, self.pass, self.live) = (None, None, None);
        let _ = self.store.save_login(None);
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::Connect => self.connect(),
            Command::Disconnect => {
                self.forget();
                self.problem = None;
            }
            Command::Pause(paused) => self.paused = paused,
            Command::UpdateByItself(on) => {
                self.update_by_itself = on && !TEST_BUILD;
                (self.newer, self.update_at) = (None, Instant::now());
            }
            Command::Looked(looked) => {
                self.looking = false;
                let now = Instant::now();
                let failed = match &looked {
                    Ok(Some((version, false))) => self.update_by_itself && self.failed_update != Some(*version),
                    looked => looked.is_err(),
                };
                let again = if failed { UPDATES_RETRY } else { UPDATES_EVERY };
                self.update_at = now + again;
                match looked {
                    Ok(Some((version, true))) if self.update_by_itself => {
                        self.newer = Some(Newer::Ready { version, now: false });
                        self.update_at = now;
                    }
                    Ok(newer) => self.newer = newer.map(|(version, _)| Newer::Out(version)),
                    // Nobody has to know: it's tried again.
                    Err(_) => {}
                }
            }
            Command::UpdateFailed(version) => {
                self.failed_update = Some(version);
                self.newer = Some(Newer::Out(version));
            }
            // `run` does it.
            Command::Stop => {}
            Command::LoggedIn(login) => {
                self.connecting = None;
                self.problem = match login {
                    Ok(login) => {
                        let saved = self.store.save_login(Some(&login));
                        self.login = Some(login);
                        saved.err()
                    }
                    Err(why) => Some(why),
                };
            }
        }
    }

    fn connect(&mut self) {
        // Still waiting: they may have closed the page.
        if let Some(address) = &self.connecting {
            self.problem = win::open(address).err();
            return;
        }
        let started = self.twitch.start().and_then(|started| win::open(&started.address).map(|()| started));
        match started {
            Ok(started) => {
                self.problem = None;
                self.connecting = Some(started.address.clone());
                let (twitch, to_self) = (self.twitch.clone(), self.to_self.clone());
                std::thread::spawn(move || to_self.send(Command::LoggedIn(twitch.wait(&started))));
            }
            Err(why) => self.problem = Some(why),
        }
    }
}

fn due(sent: Option<&(State, Instant)>, state: &State, now: Instant) -> bool {
    match sent {
        // Nothing sent yet: there has to be something to hover first.
        None => hoverable(state),
        Some((last, at)) => last != state || now.duration_since(*at) >= REPEAT,
    }
}

/// Whether viewers can hover something: the loading screen has skills but no item grid.
fn hoverable(state: &State) -> bool {
    state.layout.is_some() || state.bar.is_some()
}

/// Nothing to hover.
pub fn nothing() -> State {
    State { v: 1, layout: None, hero: None, bar: None, alternate: false, items: [None; SLOTS], event: [None; EVENT_SLOTS] }
}

#[cfg(test)]
mod tests {
    use deadlock_detector::Layout;

    use super::*;
    use crate::store::temporary;
    use crate::twitch::tests::{fake, login};

    fn service(name: &str, answers: &[(u16, &str)]) -> (Service, Receiver<String>) {
        let (twitch, got) = fake(answers);
        let store = temporary(name);
        store.save_login(Some(&login())).unwrap();
        (Service::new(twitch, Updates::new(None).unwrap(), store, std::sync::mpsc::channel().0), got)
    }

    fn playing() -> State {
        State { layout: Some(Layout::Match), ..nothing() }
    }

    const LIVE: &str = r#"{"data":[{"type":"live"}]}"#;
    const OFFLINE: &str = r#"{"data":[]}"#;
    const PASS: &str = r#"{"channel":"42","pass":"signed","expires_at":99999999999}"#;

    /// One that looks for updates at the same fake server as for Twitch, and does so now.
    fn updating(name: &str, answers: &[(u16, &str)]) -> (Service, Receiver<Command>, Receiver<String>) {
        let (twitch, got) = fake(answers);
        let updates = crate::update::tests::updates(twitch.address());
        let store = temporary(name);
        store.save_login(Some(&login())).unwrap();
        let (to_self, inbox) = std::sync::mpsc::channel();
        let mut service = Service::new(twitch, updates, store, to_self);
        (service.update_by_itself, service.update_at) = (true, Instant::now());
        (service, inbox, got)
    }

    fn looked(service: &mut Service, inbox: &Receiver<Command>) {
        service.obey(inbox.recv_timeout(Duration::from_secs(5)).unwrap());
    }

    #[test]
    fn updates_only_between_games_and_streams() {
        let newer = crate::update::tests::signed("999.0.0", "exe");
        let answers = [(200, LIVE), (200, OFFLINE), (200, &*newer), (200, "exe"), (200, LIVE), (200, OFFLINE)];
        let (mut service, inbox, got) = updating("updates", &answers);
        let version = Version::parse("999.0.0").unwrap();
        // Doesn't even look during a game, or a stream of another one.
        service.update(true);
        assert!(got.try_recv().is_err());
        service.update(false);
        assert!(!service.looking && service.update_at > Instant::now());
        service.update_at = Instant::now();
        service.update(false);
        looked(&mut service, &inbox);
        assert_eq!(std::fs::read_to_string(&service.updates.file).unwrap(), "exe");
        // Went live meanwhile.
        service.update(false);
        assert_eq!(service.newer, Some(Newer::Ready { version, now: false }));
        service.update_at = Instant::now();
        service.update(false);
        assert_eq!(service.newer, Some(Newer::Ready { version, now: true }));
        service.update(true);
        assert_eq!(service.newer, Some(Newer::Ready { version, now: false }));
    }

    #[test]
    fn only_tells_about_updates_it_may_not_or_could_not_install() {
        let newer = crate::update::tests::signed("999.0.0", "exe");
        let version = Version::parse("999.0.0").unwrap();
        let (mut service, inbox, _got) = updating("tells", &[(200, &*newer), (200, &*newer), (404, "")]);
        service.offline_too = true;
        service.update_by_itself = false;
        service.update(false);
        looked(&mut service, &inbox);
        assert_eq!(service.newer, Some(Newer::Out(version)));
        (service.update_by_itself, service.update_at) = (true, Instant::now());
        service.obey(Command::UpdateFailed(version));
        service.update(false);
        looked(&mut service, &inbox);
        assert!(service.newer == Some(Newer::Out(version)) && !service.updates.file.exists());
        // GitHub not answering is nobody's problem.
        service.update_at = Instant::now();
        service.update(false);
        looked(&mut service, &inbox);
        assert!(service.newer == Some(Newer::Out(version)) && service.problem.is_none() && !service.looking);
    }

    #[test]
    fn sleeps_without_asking_anyone_until_there_is_a_game() {
        let (mut service, got) = service("asleep", &[(200, OFFLINE)]);
        assert_eq!(service.step(false), What::NoGame);
        assert!(got.try_recv().is_err() && service.reader.is_none());
        assert_eq!(service.step(true), What::NotLive);
        assert!(got.try_recv().is_ok() && service.reader.is_none());
        // Not asked again yet: there's no second answer.
        assert_eq!(service.step(true), What::NotLive);
        assert_eq!(service.problem, None);
    }

    #[test]
    fn paused_or_without_a_login_it_does_nothing() {
        let (mut service, got) = service("paused", &[]);
        service.obey(Command::Pause(true));
        assert_eq!(service.step(true), What::Paused);
        service.obey(Command::Pause(false));
        service.obey(Command::Disconnect);
        assert_eq!(service.step(true), What::NotConnected);
        assert!(service.store.login().is_none() && got.try_recv().is_err());
    }

    #[test]
    fn can_be_tried_without_streaming() {
        let (mut service, got) = service("offline-too", &[]);
        service.offline_too = true;
        assert_eq!((service.now(true), service.now(false)), (What::Sending, What::NoGame));
        assert!(got.try_recv().is_err());
    }

    /// The whole way for real: this user's login, a pass from the website, a message with nothing in it.
    /// `cargo test -- --ignored`, with the app not running (a login can only be renewed once).
    #[test]
    #[ignore = "needs the login the app saved, and the internet"]
    fn the_website_and_its_backup_give_a_pass_twitch_takes() {
        for server in crate::twitch::SERVERS {
            let (twitch, store) = (Twitch::new(Some(server.into())).unwrap(), Store::open().unwrap());
            let mut service = Service::new(twitch, Updates::new(None).unwrap(), store, std::sync::mpsc::channel().0);
            service.try_to_send(&nothing()).unwrap();
            assert!(service.pass.is_some(), "{server}");
        }
    }

    #[test]
    fn stays_paused_after_a_restart() {
        let store = temporary("restart");
        store.save_settings(&crate::store::Settings { paused: true, ..Default::default() }).unwrap();
        store.save_login(Some(&login())).unwrap();
        let mut service = Service::new(fake(&[]).0, Updates::new(None).unwrap(), store, std::sync::mpsc::channel().0);
        assert_eq!(service.step(true), What::Paused);
    }

    #[test]
    fn renews_the_login_and_keeps_the_new_one() {
        let renewed = r#"{"access_token":"access2","refresh_token":"refresh2"}"#;
        let expired = r#"{"status":401,"message":"Invalid OAuth token"}"#;
        let (mut service, got) = service("renew", &[(401, expired), (200, renewed), (200, LIVE)]);
        assert_eq!(service.now(true), What::Sending);
        let asked: Vec<String> = got.try_iter().collect();
        assert!(asked[1].contains("refresh_token=refresh1") && asked[2].contains("Bearer access2"), "{asked:?}");
        let kept = serde_json::to_string(&service.store.login().unwrap()).unwrap();
        assert!(kept.contains("refresh2") && kept.contains("sleepy"));
    }

    #[test]
    fn asks_to_connect_again_when_the_login_is_gone() {
        let refused = r#"{"status":400,"message":"Invalid refresh token"}"#;
        let (mut service, _got) = service("gone", &[(401, "{}"), (400, refused)]);
        assert_eq!(service.now(true), What::NotConnected);
        assert!(service.problem.unwrap().contains("connect again") && service.store.login().is_none());
    }

    #[test]
    fn a_moment_without_internet_changes_nothing() {
        let (mut service, _got) = service("offline", &[(200, LIVE), (500, "")]);
        assert_eq!(service.now(true), What::Sending);
        service.live = Some((true, Instant::now()));
        assert_eq!(service.now(true), What::Sending);
        assert!(service.problem.is_some());
    }

    #[test]
    fn sends_changes_at_once_and_repeats_the_rest() {
        let start = Instant::now();
        assert!(!due(None, &nothing(), start));
        assert!(due(None, &playing(), start));
        let sent = (playing(), start);
        assert!(!due(Some(&sent), &playing(), start + TICK));
        assert!(due(Some(&sent), &nothing(), start + TICK));
        assert!(due(Some(&sent), &playing(), start + REPEAT));
    }

    #[test]
    fn sends_the_loading_screen_and_takes_it_back() {
        let (mut service, got) = service("loading", &[(200, PASS), (204, ""), (204, "")]);
        service.send(State { hero: Some(15), bar: Some(deadlock_detector::Bar::Loading), ..nothing() });
        assert!(service.sent.is_some() && service.problem.is_none());
        service.stop();
        assert_eq!(got.try_iter().count(), 3);
    }

    #[test]
    fn says_whose_skills_viewers_have() {
        let (mut service, _got) = service("hero", &[(200, PASS), (204, ""), (204, ""), (500, "")]);
        let bebop = Hero { id: 15, name: "Bebop".into() };
        service.hero = Some(bebop.clone());
        assert_eq!(service.shown(), None);
        service.send(State { hero: Some(15), bar: Some(deadlock_detector::Bar::Match), ..playing() });
        assert_eq!(service.shown(), Some(&bebop));
        // Dead, say: the skills aren't on screen.
        service.send(State { hero: Some(15), ..playing() });
        assert_eq!(service.shown(), None);
        service.send(State { hero: Some(15), bar: Some(deadlock_detector::Bar::Match), ..playing() });
        assert!(service.problem.is_some() && service.shown().is_none());
        service.stop();
        assert_eq!(service.hero, None);
    }

    #[test]
    fn one_pass_does_for_many_messages_and_stopping_takes_them_back() {
        let (mut service, got) = service("send", &[(200, PASS), (204, ""), (204, ""), (204, "")]);
        service.send(playing());
        service.send(State { hero: Some(15), ..playing() });
        assert_eq!(service.problem, None);
        assert_eq!(service.step(false), What::NoGame);
        let asked: Vec<String> = got.try_iter().collect();
        let lines: Vec<&str> = asked.iter().map(|asked| asked.split(' ').nth(1).unwrap()).collect();
        assert_eq!(lines, ["/pass", "/extensions/pubsub", "/extensions/pubsub", "/extensions/pubsub"]);
        assert!(asked[3].contains(r#"\"layout\":null"#), "{}", asked[3]);
    }
}
