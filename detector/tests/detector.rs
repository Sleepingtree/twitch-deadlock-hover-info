//! Needs the icons: `bun run fetch:icons` in extension/.
use deadlock_detector::{Bar, Detector, EVENT_SLOTS, Frame, Guess, Layout, Reading, SLOTS, Screen, Skills, Slot, State, Tracker};
use std::path::Path;

fn root(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// A 2560x1440 frame that is black but for the fixture: x 0..540, y 1200..1440 of a real one.
fn frame(fixture: &str) -> Frame {
    frame_at(fixture, 0, 1200)
}

fn frame_at(fixture: &str, left: usize, top: usize) -> Frame {
    let crop = image::open(root(&format!("tests/fixtures/{fixture}.png"))).unwrap().to_rgb8();
    let mut rgb = vec![0; 2560 * 1440 * 3];
    for (x, y, pixel) in crop.enumerate_pixels() {
        let at = ((y as usize + top) * 2560 + x as usize + left) * 3;
        rgb[at..at + 3].copy_from_slice(&pixel.0);
    }
    Frame::new(2560, 1440, rgb)
}

/// The match's HUD on it.
fn read(detector: &Detector, frame: &Frame) -> Option<Reading> {
    detector.read(frame).map(|screen| match screen {
        Screen::Match(reading) => *reading,
        Screen::Loading(skills) => panic!("the loading screen, {skills:?}"),
    })
}

fn see(tracker: &mut Tracker, reading: Option<&Reading>) -> Option<State> {
    tracker.update(reading.cloned().map(|reading| Screen::Match(Box::new(reading))).as_ref())
}

fn names(detector: &Detector, reading: &Reading) -> Vec<String> {
    let name = |g: &Guess| match g.slot {
        Slot::Item(id) => detector.name(id).to_string(),
        _ => String::new(),
    };
    reading.guesses.iter().map(name).collect()
}

#[test]
fn the_apps_fingerprints_are_up_to_date_and_read_the_same() {
    let detector = Detector::load(&root("../data")).unwrap();
    let packed = std::fs::read(root("../data/fingerprints.bin")).unwrap();
    assert!(packed == detector.pack(), "run `cargo run --release -- pack`");
    let unpacked = Detector::unpack(&packed).unwrap();
    for (fixture, left, top) in [("shop", 0, 1200), ("match", 0, 1200), ("skills-match", 1000, 1240)] {
        let frame = frame_at(fixture, left, top);
        let (a, b) = (read(&detector, &frame), read(&unpacked, &frame));
        let slots = |r: &Option<Reading>| r.as_ref().map(|r| r.guesses.map(|g| g.slot));
        assert_eq!(slots(&a), slots(&b), "{fixture}");
        for (a, b) in a.iter().flat_map(|r| &r.guesses).zip(b.iter().flat_map(|r| &r.guesses)) {
            assert!((a.similarity - b.similarity).abs() < 1e-3 && (a.lead - b.lead).abs() < 1e-3, "{fixture}");
        }
    }
    assert!(Detector::unpack(&packed[..packed.len() / 2]).is_err() && Detector::unpack(b"").is_err());
}

#[test]
fn reads_a_full_build_with_the_shop_open() {
    let detector = Detector::load(&root("../data")).unwrap();
    let reading = read(&detector, &frame("shop")).unwrap();
    assert_eq!(reading.layout, Layout::Shop);
    assert_eq!(
        names(&detector, &reading),
        [
            "Close Quarters", "Weakening Headshot", "Bullet Resist Shredder", "Spirit Snatch",
            "Rapid Recharge", "Escalating Resilience", "Battle Vest", "Melee Charge",
            "Cultist Sacrifice", "Spirit Resilience", "Lifestrike", "Plated Armor",
        ]
    );
}

/// Spirit Snatch, Mystic Reverb and Tankbuster are darkened by their cooldowns here.
#[test]
fn reads_items_on_cooldown_and_leaves_empty_and_locked_slots_out() {
    let detector = Detector::load(&root("../data")).unwrap();
    let reading = read(&detector, &frame("match")).unwrap();
    assert_eq!(reading.layout, Layout::Match);
    assert_eq!(
        names(&detector, &reading),
        [
            "Trophy Collector", "Enduring Speed", "Spirit Snatch", "Mystic Reverb", "", "",
            "Enchanter's Emblem", "Tankbuster", "Boundless Spirit", "Spirit Burn", "", "",
        ]
    );
}

/// Fixtures: x 0..652, y 1200..1440. Slots by tier. The eggs' icon is also that of the hatched ones.
#[test]
fn reads_the_events_items_in_their_own_slots() {
    let detector = Detector::load(&root("../data")).unwrap();
    for (fixture, layout, items) in [
        ("event-match", Layout::Match, ["Sugar Cookie", "Icicle Drop", "Scrooge's Ledger", "Candy Cane Hook"]),
        ("event-shop", Layout::Shop, ["Stocking Stuffer", "Snow Shovel", "Jolly Old Elf", "Krampusnacht"]),
        ("event-geese", Layout::Match, ["Christmas Cracker", "Six Geese A-Laying", "Santa's Sleigh", ""]),
    ] {
        let reading = read(&detector, &frame(fixture)).unwrap();
        assert_eq!(reading.layout, layout, "{fixture}");
        let seen = reading.event.map(|g| if let Slot::Item(id) = g.slot { detector.name(id) } else { "" });
        assert_eq!(seen, items, "{fixture}");
    }
}

#[test]
fn an_event_item_reaches_the_state_like_any_other() {
    let mut tracker = Tracker::default();
    let mut seen = reading(Slot::Item(7));
    seen.event[1].slot = Slot::Item(9);
    see(&mut tracker, Some(&seen));
    assert_eq!(see(&mut tracker, Some(&seen)).unwrap().event, [None, Some(9), None, None]);
}

#[test]
fn sees_nothing_when_the_hud_is_not_there() {
    let detector = Detector::load(&root("../data")).unwrap();
    assert!(read(&detector, &Frame::new(2560, 1440, vec![40; 2560 * 1440 * 3])).is_none());
}

fn reading(first: Slot) -> Reading {
    let guess = Guess { slot: Slot::Empty, best: 0, similarity: 0.0, lead: 0.0, contrast: 0.0 };
    let mut guesses = [guess; SLOTS];
    guesses[0].slot = first;
    let skills = Skills { bar: Bar::Match, hero: 0, alternate: false, similarity: 0.0, lead: 0.0, discs: 1.0 };
    Reading { layout: Layout::Match, guesses, event: [guess; EVENT_SLOTS], skills }
}

#[test]
fn a_covered_slot_keeps_its_item_and_one_odd_reading_changes_nothing() {
    let mut tracker = Tracker::default();
    let item = reading(Slot::Item(7));
    see(&mut tracker, Some(&item));
    assert_eq!(see(&mut tracker, Some(&item)).unwrap().items[0], Some(7));
    for _ in 0..5 {
        assert_eq!(see(&mut tracker, Some(&reading(Slot::Unknown))), None);
    }
    assert_eq!(see(&mut tracker, Some(&reading(Slot::Item(8)))), None);
    assert_eq!(see(&mut tracker, Some(&item)), None);
    assert_eq!(see(&mut tracker, None), None);
}

#[test]
fn a_sold_item_goes_and_so_does_the_grid_after_the_match() {
    let mut tracker = Tracker::default();
    let item = reading(Slot::Item(7));
    see(&mut tracker, Some(&item));
    see(&mut tracker, Some(&item));
    let empty = reading(Slot::Empty);
    see(&mut tracker, Some(&empty));
    assert_eq!(see(&mut tracker, Some(&empty)).unwrap().items[0], None);
    let last = (0..10).filter_map(|_| see(&mut tracker, None)).last().unwrap();
    assert_eq!(last.layout, None);
}

#[test]
fn the_state_is_what_the_overlay_expects() {
    let sample = std::fs::read_to_string(root("../data/state.sample.json")).unwrap();
    let mut items = [None; SLOTS];
    items[0] = Some(2095565695);
    let mut event = [None; EVENT_SLOTS];
    event[1] = Some(528063619);
    let state = State { v: 1, layout: Some(Layout::Match), hero: Some(15), bar: Some(Bar::MatchFestive), alternate: false, items, event };
    assert_eq!(serde_json::to_string(&state).unwrap(), sample.trim());
}

/// Fixtures: x 1000..1560, y 1240..1440.
#[test]
fn knows_the_hero_by_the_skills_wherever_the_bar_is() {
    let detector = Detector::load(&root("../data")).unwrap();
    for (fixture, hero, layout, bar) in [
        ("skills-match", "Venator", Layout::Match, Bar::Match),
        ("skills-match-festive", "Bebop", Layout::Match, Bar::MatchFestive),
        ("skills-shop", "Venator", Layout::Shop, Bar::Shop),
        ("skills-shop-festive", "Silver", Layout::Shop, Bar::ShopFestive),
    ] {
        let reading = read(&detector, &frame_at(fixture, 1000, 1240)).expect(fixture);
        assert_eq!(detector.hero_name(reading.skills.hero), hero, "{fixture}");
        assert_eq!((reading.layout, reading.skills.bar), (layout, bar), "{fixture}");
    }
}

#[test]
fn the_hero_stays_while_the_skills_are_unreadable_and_the_bar_follows_the_shop() {
    let mut tracker = Tracker::default();
    let mut seen = reading(Slot::Item(7));
    seen.skills = Skills { bar: Bar::MatchFestive, hero: 15, alternate: false, similarity: 0.6, lead: 0.3, discs: 1.0 };
    let states: Vec<_> = (0..3).filter_map(|_| see(&mut tracker, Some(&seen))).collect();
    assert_eq!(states.last().unwrap().hero, Some(15));
    seen.skills.similarity = 0.1;
    assert!((0..30).all(|_| see(&mut tracker, Some(&seen)).is_none()));
    seen.layout = Layout::Shop;
    see(&mut tracker, Some(&seen));
    let state = see(&mut tracker, Some(&seen)).unwrap();
    assert_eq!((state.hero, state.bar), (Some(15), Some(Bar::ShopFestive)));
}

/// Dead: no skill bar, but the items are there.
#[test]
fn tells_skills_that_are_not_there_from_skills_it_cannot_read() {
    let detector = Detector::load(&root("../data")).unwrap();
    for (fixture, there) in
        [("skills-none", false), ("skills-all-cooldown", true), ("skills-faint", true), ("skills-locked", true)]
    {
        let mut frame = frame_at(fixture, 1000, 1240);
        // Some items, so that there's a reading at all.
        let items = self::frame("match");
        for row in 1200..1440 {
            let at = row * 2560 * 3;
            frame.rgb[at..at + 540 * 3].copy_from_slice(&items.rgb[at..at + 540 * 3]);
        }
        let skills = read(&detector, &frame).expect(fixture).skills;
        assert_eq!((skills.sure(), skills.on_screen()), (false, there), "{fixture} {skills:?}");
    }
}

#[test]
fn only_the_items_stay_while_the_skill_bar_is_gone() {
    let mut tracker = Tracker::default();
    let mut seen = reading(Slot::Item(7));
    seen.skills = Skills { bar: Bar::Match, hero: 15, alternate: false, similarity: 0.6, lead: 0.3, discs: 1.0 };
    let alive = (0..3).filter_map(|_| see(&mut tracker, Some(&seen))).last().unwrap();
    let mut dead = seen.clone();
    dead.skills = Skills { similarity: 0.1, discs: 0.3, ..seen.skills };
    // A tooltip over the bar for a moment changes nothing.
    assert!((0..3).all(|_| see(&mut tracker, Some(&dead)).is_none()));
    let state = see(&mut tracker, Some(&dead)).unwrap();
    assert_eq!((state.bar, state.items[0]), (None, Some(7)));
    assert_eq!((0..2).filter_map(|_| see(&mut tracker, Some(&seen))).last(), Some(alive));
}

#[test]
fn the_hero_is_kept_until_the_match_is_over() {
    let mut tracker = Tracker::default();
    let mut seen = reading(Slot::Item(7));
    seen.skills = Skills { bar: Bar::Match, hero: 15, alternate: true, similarity: 0.6, lead: 0.3, discs: 1.0 };
    for _ in 0..3 {
        see(&mut tracker, Some(&seen));
    }
    let mut unreadable = seen.clone();
    unreadable.skills.similarity = 0.1;
    // The HUD is away for a while (the scoreboard), and the skills are on cooldown when it's back.
    for _ in 0..30 {
        see(&mut tracker, None);
    }
    let state = (0..2).filter_map(|_| see(&mut tracker, Some(&unreadable))).last().unwrap();
    assert_eq!((state.hero, state.bar, state.alternate), (Some(15), Some(Bar::Match), true));
    for _ in 0..60 {
        see(&mut tracker, None);
    }
    let state = (0..2).filter_map(|_| see(&mut tracker, Some(&unreadable))).last().unwrap();
    assert_eq!((state.hero, state.bar, state.alternate), (None, None, false));
}

#[cfg(windows)]
#[test]
fn a_title_bar_is_cut_off_and_row_padding_skipped() {
    use deadlock_detector::capture::game_picture;
    let (width, height, pitch) = (640, 390, 640 * 4 + 64);
    let mut rgba = vec![9; pitch * height];
    rgba[30 * pitch..30 * pitch + 4].copy_from_slice(&[1, 2, 3, 255]);
    let frame = game_picture(width, height, pitch, &rgba).unwrap();
    assert_eq!((frame.width, frame.height, &frame.rgb[..3]), (640, 360, &[1, 2, 3][..]));
    assert!(game_picture(640, 300, pitch, &rgba).is_none());
}

#[test]
fn tells_silvers_two_forms_apart() {
    let detector = Detector::load(&root("../data")).unwrap();
    for (fixture, alternate) in
        [("skills-shop-festive", false), ("skills-wolf-festive", true), ("skills-wolf-cooldown", true)]
    {
        let skills = read(&detector, &frame_at(fixture, 1000, 1240)).expect(fixture).skills;
        assert_eq!((detector.hero_name(skills.hero), skills.alternate), ("Silver", alternate), "{fixture}");
    }
}

/// Fixtures: x 300..900, y 740..900. "fading" is one that's still coming up.
#[test]
fn knows_the_hero_on_the_loading_screen() {
    let detector = Detector::load(&root("../data")).unwrap();
    for (fixture, hero) in [("loading-mcginnis", "McGinnis"), ("loading-silver", "Silver"), ("loading-fading", "Bebop")] {
        let Some(Screen::Loading(skills)) = detector.read(&frame_at(fixture, 300, 740)) else { panic!("{fixture}") };
        assert_eq!((detector.hero_name(skills.hero), skills.alternate), (hero, false), "{fixture}");
    }
}

#[test]
fn the_loading_screens_skills_go_when_the_match_starts() {
    let mut tracker = Tracker::default();
    // The match before it, with an item.
    let mut before = reading(Slot::Item(7));
    before.skills = Skills { bar: Bar::Match, hero: 15, alternate: true, similarity: 0.6, lead: 0.3, discs: 1.0 };
    for _ in 0..3 {
        see(&mut tracker, Some(&before));
    }
    let loading = Screen::Loading(Skills { bar: Bar::Loading, hero: 8, alternate: false, ..before.skills });
    assert_eq!(tracker.update(Some(&loading)), None);
    let state = tracker.update(Some(&loading)).unwrap();
    assert_eq!((state.layout, state.hero, state.bar, state.alternate), (None, Some(8), Some(Bar::Loading), false));
    assert_eq!(state.items, [None; SLOTS]);
    // Something over it for a moment changes nothing.
    assert!((0..3).all(|_| tracker.update(None).is_none()));
    assert_eq!(tracker.update(Some(&loading)), None);
    // The skills are still locked: the hero may have been swapped, so there's none until they're made out.
    let started = reading(Slot::Empty);
    let state = (0..2).filter_map(|_| see(&mut tracker, Some(&started))).last().unwrap();
    assert_eq!((state.layout, state.hero, state.bar), (Some(Layout::Match), None, None));
}
