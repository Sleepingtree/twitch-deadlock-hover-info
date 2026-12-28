//! The tray icon and the settings window (settings.html). The window's web page costs memory, so it
//! only exists while it's open.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::json;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use wry::{WebContext, WebView, WebViewBuilder};

use crate::reader::Hero;
use crate::service::{Command, Newer, Service, Status, What};
use crate::store::{Settings, Store};
use crate::twitch::Twitch;
use crate::update::{self, Updates};
use crate::{NAME, TEST_BUILD, install, win};

const PAGE: &str = include_str!("settings.html");

enum Happened {
    Status(Status),
    Menu(MenuEvent),
    /// The tray icon was clicked.
    Clicked,
    /// A button in the settings window, by its name there.
    Button(String),
}

pub fn run() -> Result<(), String> {
    let Some(only) = win::only_copy(NAME) else {
        return Err(format!("{NAME} is already running: its icon is next to the clock. For a new version, quit that one first."));
    };
    let mut only = Some(only);
    let store = Store::open()?;
    let mut settings = store.settings();
    let mut problem = None;
    let twitch = Twitch::new(std::env::var("TOOLTIPS_SERVER").ok())?;
    let updates = Updates::new(std::env::var("TOOLTIPS_RELEASES").ok())?;
    let update_file = updates.file.clone();
    let app = std::env::current_exe().map_err(|err| err.to_string())?;
    let mut updated = std::env::args().any(|arg| arg == install::UPDATED);
    if !updated {
        install::tidy(&app);
    }

    let events = EventLoopBuilder::<Happened>::with_user_event().build();
    let (commands, inbox) = channel();
    let service = Service::new(twitch, updates, store.clone(), commands.clone());
    let proxy = events.create_proxy();
    let mut service = Some(std::thread::spawn(move || {
        service.run(inbox, move |status| {
            let _ = proxy.send_event(Happened::Status(status));
        });
    }));

    let text = |err: &dyn std::fmt::Display| err.to_string();
    let line = MenuItem::new("Starting…", false, None);
    let open = MenuItem::new("Settings", true, None);
    let pause = CheckMenuItem::new("Pause", true, false, None);
    let quit = MenuItem::new("Quit", true, None);
    let newer = MenuItem::new("", true, None);
    let menu = Menu::new();
    menu.append_items(&[&line, &PredefinedMenuItem::separator(), &open, &pause, &PredefinedMenuItem::separator(), &quit])
        .map_err(|err| text(&err))?;
    let tray = TrayIconBuilder::new().with_tooltip(NAME).with_icon(Light::Gray.icon()?).with_menu(Box::new(menu.clone()));
    let mut tray = Some(tray.with_menu_on_left_click(false).build().map_err(|err| text(&err))?);
    let proxy = events.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(Happened::Menu(event));
    })));
    let proxy = events.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            let _ = proxy.send_event(Happened::Clicked);
        }
    }));

    let mut status = None;
    let proxy = events.create_proxy();
    let mut window = None;
    if opens_by_itself(&store, updated) {
        window = Some(SettingsWindow::open(&events, &store, proxy.clone())?);
    }
    events.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        let mut wanted = false;
        let quits = match &event {
            Event::UserEvent(Happened::Menu(event)) => event.id == *quit.id(),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => !settings.minimize_on_exit,
            _ => false,
        };
        if quits {
            // Or a dead icon stays until the mouse passes over it.
            tray.take();
            window = None;
            *flow = ControlFlow::Exit;
            return;
        }
        match event {
            Event::UserEvent(Happened::Status(new)) => {
                line.set_text(title(&new));
                pause.set_checked(new.paused);
                if let Some(tray) = &tray {
                    let _ = tray.set_tooltip(Some(format!("{NAME}: {}", title(&new))));
                    if status.as_ref().map(light).unwrap_or(Light::Gray) != light(&new) {
                        let _ = tray.set_icon(light(&new).icon().ok());
                    }
                }
                if settings.paused != new.paused {
                    settings.paused = new.paused;
                    problem = store.save_settings(&settings).err();
                }
                match new.newer {
                    Some(Newer::Out(version)) => {
                        newer.set_text(format!("Get version {version}"));
                        // Only the first time: it's in there once.
                        if status.as_ref().is_none_or(|old: &Status| !matches!(old.newer, Some(Newer::Out(_)))) {
                            let _ = menu.insert(&newer, 2);
                        }
                    }
                    _ => _ = menu.remove(&newer),
                }
                status = Some(new);
                // The version from before is waiting for this.
                if std::mem::take(&mut updated) {
                    install::started(&app);
                }
            }
            Event::UserEvent(Happened::Menu(event)) if event.id == *pause.id() => {
                let _ = commands.send(Command::Pause(pause.is_checked()));
            }
            Event::UserEvent(Happened::Menu(event)) if event.id == *newer.id() => problem = win::open(&update::page()).err(),
            Event::UserEvent(Happened::Menu(event)) => wanted = event.id == *open.id(),
            Event::UserEvent(Happened::Clicked) => wanted = true,
            Event::UserEvent(Happened::Button(name)) => {
                if let Some(on) = start_with_windows(&name) {
                    problem = change_start(&app, on).err();
                } else if let Some(on) = update_by_itself(&name) {
                    settings.update_by_itself = on;
                    problem = store.save_settings(&settings).err();
                    let _ = commands.send(Command::UpdateByItself(on));
                } else if let Some(on) = minimize_on_exit(&name) {
                    settings.minimize_on_exit = on;
                    problem = store.save_settings(&settings).err();
                } else if name == "get update" {
                    problem = win::open(&update::page()).err();
                } else {
                    press(&name, &commands);
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => window = None,
            _ => return,
        }
        if wanted {
            match &window {
                Some(window) => window.window.set_focus(),
                None => match SettingsWindow::open(target, &store, proxy.clone()) {
                    Ok(opened) => window = Some(opened),
                    Err(why) => win::message_box(NAME, &why),
                },
            }
        }
        if let (Some(window), Some(status)) = (&window, &status) {
            window.show(status, &settings, problem.as_deref());
        }
        // Not under someone's hands: with the window open it waits until that closes.
        if let (None, Some(Newer::Ready { version, now: true })) = (&window, status.as_ref().and_then(|status| status.newer)) {
            if install::swap(&app, &update_file).is_err() {
                let _ = commands.send(Command::UpdateFailed(version));
                return;
            }
            // Everything ends before the new version starts: it needs the login and the icon's place.
            let _ = commands.send(Command::Stop);
            let _ = service.take().map(|service| service.join());
            tray.take();
            only.take();
            if !install::starts(&app, version) {
                settings.failed_update = Some(version.to_string());
                let _ = store.save_settings(&settings);
                if let Err(why) = install::back(&app) {
                    win::message_box(NAME, &format!("An update went wrong. Download the app again to repair it: {why}"));
                }
            }
            *flow = ControlFlow::Exit;
        }
    })
}

/// Whether the window opens when the app starts: only when the streamer has to connect. Otherwise
/// it's in the tray. Never later on either, nor after an update: that could be over the game.
fn opens_by_itself(store: &Store, updated: bool) -> bool {
    store.login().is_none() && !updated
}

/// The heroes' pictures (PNG), by id. From build.rs.
const PORTRAITS: &[(u32, &[u8])] = include!(concat!(env!("OUT_DIR"), "/heroes.rs"));

/// Only when the streamer switches it: at first it's as they chose in the installer.
fn change_start(app: &Path, on: bool) -> Result<(), String> {
    if TEST_BUILD {
        return Ok(());
    }
    let command = format!("\"{}\"", app.display());
    win::start_with_windows(NAME, on.then_some(&command))
        .map_err(|err| format!("Start with Windows couldn't be changed: {err}"))
}

fn start_with_windows(button: &str) -> Option<bool> {
    match button {
        "start with windows" => Some(true),
        "don't start with windows" => Some(false),
        _ => None,
    }
}

fn update_by_itself(button: &str) -> Option<bool> {
    match button {
        "update by itself" => Some(true),
        "don't update by itself" => Some(false),
        _ => None,
    }
}

fn minimize_on_exit(button: &str) -> Option<bool> {
    match button {
        "minimize on exit" => Some(true),
        "don't minimize on exit" => Some(false),
        _ => None,
    }
}

fn press(button: &str, commands: &Sender<Command>) {
    let command = match button {
        "connect" => Command::Connect,
        "disconnect" => Command::Disconnect,
        "pause" => Command::Pause(true),
        "resume" => Command::Pause(false),
        // "ready": the page only wants to be told the status.
        _ => return,
    };
    let _ = commands.send(command);
}

/// What's going on, in a few words and in a sentence.
fn words(status: &Status) -> (&'static str, &'static str) {
    match status.what {
        What::NotConnected => ("Not connected", "Connect your Twitch account to start."),
        What::Connecting => ("Waiting for Twitch", "Approve it on the page that opened in your browser."),
        What::Paused => ("Paused", "Viewers don't get tooltips."),
        What::NoGame => ("Sleeping", "Wakes up by itself when Deadlock starts."),
        What::NotLive => ("Waiting for your stream", "Deadlock is running. Starts when you go live."),
        What::WrongShape => ("Can't read this resolution", "Deadlock has to run in a 16:9 resolution, such as 1920×1080."),
        What::Sending if status.hero.is_some() => ("On", "Viewers can hover your items and skills."),
        // Then the hero isn't what's missing.
        What::Sending if status.problem.is_some() => ("On", "Something isn't working. It keeps trying."),
        What::Sending => ("On, no hero detected", "Shows your hero once your skills are on screen."),
    }
}

/// The same few words, or whose skills viewers have.
fn title(status: &Status) -> String {
    match &status.hero {
        Some(hero) => format!("Showing {}'s skills", hero.name),
        None => words(status).0.into(),
    }
}

/// The tray icon's color.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Light {
    /// Nothing to do: no game, paused or not connected.
    Gray,
    /// The game runs, but viewers don't have the hero's skills.
    Yellow,
    Green,
}

impl Light {
    /// store/taskbar.svg, smaller, with a dot at its corner.
    fn png(self) -> &'static [u8] {
        match self {
            Light::Gray => include_bytes!("../tray/gray.png"),
            Light::Yellow => include_bytes!("../tray/yellow.png"),
            Light::Green => include_bytes!("../tray/green.png"),
        }
    }

    fn icon(self) -> Result<tray_icon::Icon, String> {
        let (rgba, width, height) = picture(self.png())?;
        tray_icon::Icon::from_rgba(rgba, width, height).map_err(|err| err.to_string())
    }
}

fn light(status: &Status) -> Light {
    match status.what {
        What::NotConnected | What::Connecting | What::Paused | What::NoGame => Light::Gray,
        What::Sending if status.hero.is_some() && status.problem.is_none() => Light::Green,
        What::NotLive | What::WrongShape | What::Sending => Light::Yellow,
    }
}

/// The hero's picture as an address for the page.
fn portrait(hero: &Hero) -> Option<String> {
    let (_, png) = PORTRAITS.iter().find(|(id, _)| *id == hero.id)?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

/// An icon's pixels.
fn picture(png: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    let picture = image::load_from_memory(png).map_err(|err| err.to_string())?.into_rgba8();
    let (width, height) = picture.dimensions();
    Ok((picture.into_raw(), width, height))
}

struct SettingsWindow {
    // Dropped in this order: the page goes before its window.
    page: WebView,
    window: Window,
    _files: WebContext,
}

impl SettingsWindow {
    fn open(target: &EventLoopWindowTarget<Happened>, store: &Store, proxy: EventLoopProxy<Happened>) -> Result<Self, String> {
        let (rgba, width, height) = picture(include_bytes!("../../store/icon.png"))?;
        let window = WindowBuilder::new()
            .with_title(NAME)
            .with_window_icon(tao::window::Icon::from_rgba(rgba, width, height).ok())
            .with_inner_size(LogicalSize::new(440.0, 568.0))
            .with_resizable(false)
            .with_maximizable(false)
            .build(target)
            .map_err(|err| err.to_string())?;
        // Beside the exe by default, which may be anywhere.
        let mut files = WebContext::new(Some(store.folder.join("window")));
        let page = WebViewBuilder::new_with_web_context(&mut files)
            .with_background_color((24, 24, 27, 255))
            .with_html(PAGE)
            .with_ipc_handler(move |request| {
                let _ = proxy.send_event(Happened::Button(request.body().clone()));
            })
            .build(&window)
            .map_err(|err| format!("the settings window needs Microsoft's WebView2: {err}"))?;
        Ok(SettingsWindow { page, window, _files: files })
    }

    fn show(&self, status: &Status, settings: &Settings, problem: Option<&str>) {
        let (title, text) = words(status);
        let shown = json!({
            "title": title,
            "text": text,
            "hero": status.hero.as_ref().map(|hero| json!({ "name": hero.name, "picture": portrait(hero) })),
            "on": status.what == What::Sending,
            "connecting": status.what == What::Connecting,
            "account": status.account,
            "paused": status.paused,
            "problem": problem.or(status.problem.as_deref()),
            "startWithWindows": win::starts_with_windows(NAME),
            "updateByItself": settings.update_by_itself,
            "minimizeOnExit": settings.minimize_on_exit,
            "newer": match status.newer {
                Some(Newer::Out(version) | Newer::Ready { version, .. }) => Some(version.to_string()),
                None => None,
            },
            "installs": matches!(status.newer, Some(Newer::Ready { .. })),
            "version": env!("CARGO_PKG_VERSION"),
            "testBuild": TEST_BUILD,
        });
        let _ = self.page.evaluate_script(&format!("show({shown})"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_only_opens_by_itself_to_connect() {
        let store = crate::store::temporary("window");
        assert!(opens_by_itself(&store, false));
        assert!(!opens_by_itself(&store, true));
        store.save_login(Some(&crate::twitch::tests::login())).unwrap();
        assert!(!opens_by_itself(&store, false));
    }

    #[test]
    fn says_when_no_hero_is_detected() {
        let status = Status { what: What::Sending, account: None, problem: None, paused: false, hero: None, newer: None };
        assert_eq!(title(&status), "On, no hero detected");
        let hero = Some(Hero { id: 15, name: "Bebop".into() });
        assert_eq!(title(&Status { hero, ..status.clone() }), "Showing Bebop's skills");
        assert_eq!(title(&Status { problem: Some("refused".into()), ..status }), "On");
    }

    #[test]
    fn every_hero_has_a_picture() {
        let snapshot: serde_json::Value = serde_json::from_str(include_str!("../../data/snapshot.json")).unwrap();
        for hero in snapshot["heroes"].as_array().unwrap() {
            let hero = Hero { id: hero["id"].as_u64().unwrap() as u32, name: hero["name"].as_str().unwrap().into() };
            assert!(portrait(&hero).is_some(), "{}: `bun run fetch:data` in extension/", hero.name);
        }
    }

    #[test]
    fn the_icons_load() {
        for light in [Light::Gray, Light::Yellow, Light::Green] {
            assert!(light.icon().is_ok());
        }
        let (rgba, width, height) = picture(include_bytes!("../../store/icon.png")).unwrap();
        assert!(tao::window::Icon::from_rgba(rgba, width, height).is_ok());
    }

    #[test]
    fn the_tray_icon_is_only_green_when_viewers_have_a_hero() {
        let hero = Some(Hero { id: 15, name: "Bebop".into() });
        let status = |what| Status { what, account: None, problem: None, paused: false, hero: None, newer: None };
        for what in [What::NotConnected, What::Connecting, What::Paused, What::NoGame] {
            assert_eq!(light(&status(what)), Light::Gray);
        }
        for what in [What::NotLive, What::WrongShape, What::Sending] {
            assert_eq!(light(&status(what)), Light::Yellow);
        }
        let works = Status { hero, ..status(What::Sending) };
        assert_eq!(light(&works), Light::Green);
        assert_eq!(light(&Status { problem: Some("refused".into()), ..works }), Light::Yellow);
    }

    #[test]
    fn the_pages_buttons_all_do_something() {
        let (commands, inbox) = channel();
        let names = PAGE.split("press('").skip(1).map(|rest| rest.split('\'').next().unwrap());
        for name in names.filter(|name| !["ready", "get update"].contains(name)) {
            press(name, &commands);
            let switch = [start_with_windows(name), update_by_itself(name), minimize_on_exit(name)];
            assert!(inbox.try_recv().is_ok() || switch.iter().any(Option::is_some), "{name}");
        }
        assert!(start_with_windows("don't start with windows") == Some(false) && PAGE.contains("don't start with windows"));
        assert!(update_by_itself("don't update by itself") == Some(false) && PAGE.contains("don't update by itself"));
        assert!(minimize_on_exit("don't minimize on exit") == Some(false) && PAGE.contains("don't minimize on exit"));
    }
}
