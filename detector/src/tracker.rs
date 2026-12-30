use crate::{Bar, EVENT_SLOTS, Guess, Layout, Reading, SLOTS, Screen, Slot};
use serde::Serialize;

/// Readings in a row that must agree before a change counts.
const AGREE: u32 = 2;
/// The same for the hero, which hardly ever changes.
const AGREE_HERO: u32 = 3;
/// Unreadable for this many readings in a row = gone. Shorter gaps (a popup over the HUD, an
/// animation) keep what was there.
const FORGET: u32 = 8;
/// The skill bar missing from this many readings in a row = gone (dead), not covered by a tooltip.
const HIDE: u32 = 4;
/// No HUD for this many readings in a row = the match is over.
const OVER: u32 = 60;

/// What the overlay is told. The TypeScript side is extension/src/state.ts; data/state.sample.json
/// is tested on both.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct State {
    pub v: u32,
    /// None = the item grid isn't on screen, as on the loading screen.
    pub layout: Option<Layout>,
    /// The last one made out in this match. None = not yet.
    pub hero: Option<u32>,
    /// None = the skills aren't on screen, or not made out yet.
    pub bar: Option<Bar>,
    /// The hero is in their other form (Silver as a wolf), with other skills.
    pub alternate: bool,
    pub items: [Option<u32>; SLOTS],
    /// The seasonal event's items, by tier.
    pub event: [Option<u32>; EVENT_SLOTS],
}

/// A value that changes only once readings agree on it.
#[derive(Clone, Copy)]
struct Steady<T> {
    now: T,
    next: T,
    seen: u32,
}

impl<T: Copy + PartialEq> Steady<T> {
    fn new(now: T) -> Self {
        Self { now, next: now, seen: 0 }
    }

    fn see(&mut self, value: T, needed: u32) {
        self.seen = if value == self.next { self.seen + 1 } else { 1 };
        self.next = value;
        if self.seen >= needed {
            self.now = value;
        }
    }
}

impl Steady<Slot> {
    fn item(self) -> Option<u32> {
        match self.now {
            Slot::Item(id) => Some(id),
            Slot::Empty | Slot::Unknown => None,
        }
    }
}

fn see_slots<const N: usize>(slots: &mut [Steady<Slot>; N], guesses: Option<&[Guess; N]>) {
    for (i, slot) in slots.iter_mut().enumerate() {
        let seen = guesses.map_or(Slot::Unknown, |g| g[i].slot);
        slot.see(seen, if seen == Slot::Unknown { FORGET } else { AGREE });
    }
}

/// Turns readings, a second or so apart, into a state that doesn't flicker.
pub struct Tracker {
    layout: Steady<Option<Layout>>,
    hero: Steady<Option<u32>>,
    bar: Steady<Option<Bar>>,
    alternate: Steady<bool>,
    /// The hero on the loading screen, while that's on.
    loading: Steady<Option<u32>>,
    /// Whether the skill bar is on screen.
    shown: Steady<bool>,
    /// Readings in a row without a HUD.
    missing: u32,
    slots: [Steady<Slot>; SLOTS],
    event: [Steady<Slot>; EVENT_SLOTS],
    sent: Option<State>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            layout: Steady::new(None),
            hero: Steady::new(None),
            bar: Steady::new(None),
            alternate: Steady::new(false),
            loading: Steady::new(None),
            shown: Steady::new(false),
            missing: 0,
            slots: [Steady::new(Slot::Empty); SLOTS],
            event: [Steady::new(Slot::Empty); EVENT_SLOTS],
            sent: None,
        }
    }
}

impl Tracker {
    /// The new state if this reading changed it.
    pub fn update(&mut self, screen: Option<&Screen>) -> Option<State> {
        let (reading, loading) = match screen {
            Some(Screen::Match(reading)) => (Some(&**reading), None),
            Some(Screen::Loading(skills)) => (None, Some(skills.hero)),
            None => (None, None),
        };
        self.loading.see(loading, if screen.is_some() { AGREE } else { HIDE });
        self.layout.see(reading.map(|r| r.layout), if reading.is_some() { AGREE } else { FORGET });
        if let Some(Reading { skills, .. }) = reading {
            self.missing = 0;
            let shown = skills.on_screen();
            self.shown.see(shown, if shown { AGREE } else { HIDE });
            // Skills that can't be made out (all on cooldown) keep the last ones.
            if skills.sure() {
                self.hero.see(Some(skills.hero), AGREE_HERO);
                self.bar.see(Some(skills.bar), AGREE);
                self.alternate.see(skills.alternate, AGREE);
            }
        } else {
            self.missing += 1;
            // The loading screen is also the end of the match before it.
            if self.missing == OVER || self.loading.now.is_some() {
                self.hero = Steady::new(None);
                self.bar = Steady::new(None);
                self.alternate = Steady::new(false);
            }
        }
        see_slots(&mut self.slots, reading.map(|r| &r.guesses));
        see_slots(&mut self.event, reading.map(|r| &r.event));
        let in_match = State {
            v: 1,
            layout: self.layout.now,
            hero: self.hero.now,
            // The bar moves along when the shop opens, also before its icons are made out there.
            bar: (self.bar.now.zip(self.layout.now))
                .filter(|_| self.shown.now)
                .map(|(bar, layout)| bar.moved_to(layout)),
            alternate: self.alternate.now,
            items: self.slots.map(Steady::item),
            event: self.event.map(Steady::item),
        };
        let state = match self.loading.now {
            Some(hero) => State {
                v: 1,
                layout: None,
                hero: Some(hero),
                bar: Some(Bar::Loading),
                alternate: false,
                items: [None; SLOTS],
                event: [None; EVENT_SLOTS],
            },
            None => in_match,
        };
        if self.sent.as_ref() == Some(&state) {
            return None;
        }
        self.sent = Some(state.clone());
        Some(state)
    }
}
