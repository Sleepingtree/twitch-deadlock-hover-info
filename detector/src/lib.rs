//! Works out which hero the player is on and which items they own from a picture of the game. Pictures only: see the
//! anti-cheat rules in CLAUDE.md.

#[cfg(windows)]
pub mod capture;
mod frame;
mod layout;
mod matcher;
mod pack;
mod skills;
mod tracker;

pub use frame::{Frame, Square};
pub use layout::{EVENT_SLOTS, Layout, SLOTS};
pub use skills::{Bar, Skills};
pub use tracker::{State, Tracker};
use matcher::Print;
use serde::{Deserialize, Serialize};
use skills::Shape;
use std::path::Path;

/// Below this contrast a slot is empty.
const EMPTY: f32 = 0.035;
/// An item counts when its similarity is at least this. Over two whole streams, scenery behind empty
/// slots reached 0.82 and real items (cooldowns included) stayed above 0.86...
const SURE: f32 = 0.85;
/// ...and beats the second-best item by this.
const LEAD: f32 = 0.08;
/// In an event slot, which only has its own tier's items to choose from, less similarity also counts if
/// the lead is large: dark icons on cooldown reach only 0.75. Scenery with such a lead stayed below 0.7.
const EVENT_SURE: f32 = 0.74;
const EVENT_LEAD: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Empty,
    /// Something is there (a lock, an effect passing behind the HUD, an item we don't know).
    Unknown,
    Item(u32),
}

/// The best guess for a slot, also when it's not good enough to count.
#[derive(Clone, Copy, Debug)]
pub struct Guess {
    pub slot: Slot,
    pub best: u32,
    pub similarity: f32,
    pub lead: f32,
    pub contrast: f32,
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub layout: Layout,
    pub guesses: [Guess; SLOTS],
    /// The seasonal event's slots, by tier.
    pub event: [Guess; EVENT_SLOTS],
    /// The best guess, also when it's not good enough to count: see `Skills::sure`.
    pub skills: Skills,
}

/// What a picture of the game shows.
#[derive(Clone, Debug)]
pub enum Screen {
    Match(Box<Reading>),
    /// The loading screen's page with the player's hero and their skills. It never shows the other heroes.
    Loading(Skills),
}

impl Reading {
    pub fn items(&self) -> usize {
        self.guesses.iter().filter(|g| matches!(g.slot, Slot::Item(_))).count()
    }
}

#[derive(Deserialize)]
struct Snapshot {
    items: Vec<Item>,
    heroes: Vec<Hero>,
}

#[derive(Deserialize)]
struct Hero {
    id: u32,
    name: String,
    abilities: [Skill; 4],
}

#[derive(Deserialize)]
struct Skill {
    id: u32,
    alternate: Option<Box<Skill>>,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Item {
    pub id: u32,
    pub name: String,
    tier: usize,
    /// From this seasonal event: only in the event's slots, one per tier.
    event: Option<String>,
}

pub struct Detector {
    pub items: Vec<Item>,
    prints: Vec<Print>,
    skills: Vec<skills::Set>,
    hero_names: Vec<(u32, String)>,
}

impl Detector {
    /// `data`: this repo's data/ folder, filled by `bun run fetch:data`.
    pub fn load(data: &Path) -> Result<Self, String> {
        let read = |path: &Path| std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
        let snapshot: Snapshot =
            serde_json::from_slice(&read(&data.join("snapshot.json"))?).map_err(|e| e.to_string())?;
        let icon = |folder: &str, id: u32| {
            let path = data.join(format!("icons/{folder}/{id}.png"));
            image::load_from_memory(&read(&path)?).map_err(|e| format!("{}: {e}", path.display()))
        };
        let prints = snapshot
            .items
            .iter()
            .map(|item| {
                let icon = icon("items", item.id)?.to_rgb8();
                let (width, height) = (icon.width() as usize, icon.height() as usize);
                let whole = Square { x: 0.0, y: 0.0, size: width.min(height) as f32 };
                Ok(Print::new(&Frame::new(width, height, icon.into_raw()), whole))
            })
            .collect::<Result<_, String>>()?;
        let mut skills = vec![];
        for hero in &snapshot.heroes {
            let mut add = |alternate: bool| {
                let shape = |skill: &Skill| {
                    let other = skill.alternate.as_deref().filter(|_| alternate);
                    Ok::<_, String>(Shape::from_icon(&icon("abilities", other.unwrap_or(skill).id)?))
                };
                let [a, b, c, d] = &hero.abilities;
                let icons = [shape(a)?, shape(b)?, shape(c)?, shape(d)?];
                skills.push(skills::Set { hero: hero.id, alternate, icons });
                Ok::<_, String>(())
            };
            add(false)?;
            if hero.abilities.iter().any(|a| a.alternate.is_some()) {
                add(true)?;
            }
        }
        let hero_names = snapshot.heroes.into_iter().map(|h| (h.id, h.name)).collect();
        Ok(Self { items: snapshot.items, prints, skills, hero_names })
    }

    pub fn name(&self, id: u32) -> &str {
        self.items.iter().find(|i| i.id == id).map_or("?", |i| &i.name)
    }

    pub fn hero_name(&self, id: u32) -> &str {
        self.hero_names.iter().find(|h| h.0 == id).map_or("?", |h| &h.1)
    }

    /// What the frame shows, or None when neither items nor skills can be made out.
    pub fn read(&self, frame: &Frame) -> Option<Screen> {
        self.read_match(frame).map(|reading| Screen::Match(Box::new(reading))).or_else(|| {
            let skills = skills::read_loading(frame, &self.skills);
            skills.sure_loading().then_some(Screen::Loading(skills))
        })
    }

    fn read_match(&self, frame: &Frame) -> Option<Reading> {
        Layout::ALL
            .into_iter()
            .map(|layout| self.read_as(frame, layout))
            .max_by_key(|r| (r.items(), r.skills.sure()))
            .filter(|r| r.items() > 0 || r.skills.sure())
    }

    fn read_as(&self, frame: &Frame, layout: Layout) -> Reading {
        Reading {
            layout,
            skills: skills::read(frame, layout, &self.skills),
            guesses: std::array::from_fn(|i| {
                self.guess(frame, layout.slot(i, frame.height), |item| item.event.is_none())
            }),
            event: std::array::from_fn(|i| {
                let guess = self.guess(frame, layout.event_slot(i, frame.height), |item| {
                    item.event.is_some() && item.tier == i + 1
                });
                let clear = guess.similarity >= EVENT_SURE && guess.lead >= EVENT_LEAD;
                if clear && guess.slot == Slot::Unknown { Guess { slot: Slot::Item(guess.best), ..guess } } else { guess }
            }),
        }
    }

    fn guess(&self, frame: &Frame, square: Square, fits: impl Fn(&Item) -> bool) -> Guess {
        let seen = Print::new(frame, square);
        let (mut best, mut first, mut second) = (0, f32::MIN, f32::MIN);
        for (item, print) in self.items.iter().zip(&self.prints).filter(|(item, _)| fits(item)) {
            let similarity = seen.similarity(print);
            if similarity > first {
                (best, second, first) = (item.id, first, similarity);
            } else if similarity > second {
                second = similarity;
            }
        }
        let (contrast, lead) = (seen.contrast(), first - second);
        let slot = if contrast < EMPTY {
            Slot::Empty
        } else if first >= SURE && lead >= LEAD {
            Slot::Item(best)
        } else {
            Slot::Unknown
        };
        Guess { slot, best, similarity: first, lead, contrast }
    }
}
