//! The tray icon and the settings window (settings.html). The window's web page costs memory, so it
//! only exists while it's open.

use std::path::PathBuf;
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
use crate::service::{Command, Service, Status, What};
use crate::store::{Settings, Store};
use crate::twitch::Twitch;
use crate::{NAME, win};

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
    if !win::only_copy(NAME) {
        return Err(format!("{NAME} is already running: its icon is next to the clock."));
    }
    let store = Store::open()?;
    let mut settings = store.settings();
    let mut problem = apply(&settings).err();
    let twitch = Twitch::new(std::env::var("TOOLTIPS_SERVER").ok())?;

    let events = EventLoopBuilder::<Happened>::with_user_event().build();
    let (commands, inbox) = channel();
    let service = Service::new(twitch, store.clone(), data(), commands.clone());
    let proxy = events.create_proxy();
    std::thread::spawn(move || {
        service.run(inbox, move |status| {
            let _ = proxy.send_event(Happened::Status(status));
        });
    });

    let text = |err: &dyn std::fmt::Display| err.to_string();
    let line = MenuItem::new("Starting…", false, None);
    let open = MenuItem::new("Settings", true, None);
    let pause = CheckMenuItem::new("Pause", true, false, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[&line, &PredefinedMenuItem::separator(), &open, &pause, &PredefinedMenuItem::separator(), &quit])
        .map_err(|err| text(&err))?;
    let (rgba, width, height) = picture(include_bytes!("../../store/taskbar.png"))?;
    let icon = tray_icon::Icon::from_rgba(rgba, width, height).map_err(|err| text(&err))?;
    let tray = TrayIconBuilder::new().with_tooltip(NAME).with_icon(icon).with_menu(Box::new(menu));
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
    if opens_by_itself(&store) {
        window = Some(SettingsWindow::open(&events, &store, proxy.clone())?);
    }
    events.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        let mut wanted = false;
        match event {
            Event::UserEvent(Happened::Status(new)) => {
                line.set_text(title(&new));
                pause.set_checked(new.paused);
                if let Some(tray) = &tray {
                    let _ = tray.set_tooltip(Some(format!("{NAME}: {}", title(&new))));
                }
                if settings.paused != new.paused {
                    settings.paused = new.paused;
                    problem = store.save_settings(&settings).err();
                }
                status = Some(new);
            }
            Event::UserEvent(Happened::Menu(event)) if event.id == *quit.id() => {
                // Or a dead icon stays until the mouse passes over it.
                tray.take();
                window = None;
                *flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(Happened::Menu(event)) if event.id == *pause.id() => {
                let _ = commands.send(Command::Pause(pause.is_checked()));
            }
            Event::UserEvent(Happened::Menu(event)) => wanted = event.id == *open.id(),
            Event::UserEvent(Happened::Clicked) => wanted = true,
            Event::UserEvent(Happened::Button(name)) => {
                if let Some(on) = start_with_windows(&name) {
                    settings.start_with_windows = on;
                    problem = store.save_settings(&settings).and_then(|()| apply(&settings)).err();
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
    })
}

/// Whether the window opens when the app starts: only when the streamer has to connect. Otherwise
/// it's in the tray. Never later on either: that could be over the game.
fn opens_by_itself(store: &Store) -> bool {
    store.login().is_none()
}

/// The detector's data. Until the app brings its own (PLAN.md), this repo's.
fn data() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../data"))
}

/// A build from this repo isn't where Windows should start the app from.
const TEST_BUILD: bool = cfg!(debug_assertions);

fn apply(settings: &Settings) -> Result<(), String> {
    if TEST_BUILD {
        return Ok(());
    }
    let app = std::env::current_exe().map_err(|err| err.to_string())?;
    let command = format!("\"{}\"", app.display());
    win::start_with_windows(NAME, settings.start_with_windows.then_some(&command))
        .map_err(|err| format!("Start with Windows couldn't be changed: {err}"))
}

fn start_with_windows(button: &str) -> Option<bool> {
    match button {
        "start with windows" => Some(true),
        "don't start with windows" => Some(false),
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

/// The hero's picture as an address for the page. None without the file.
fn portrait(hero: &Hero) -> Option<String> {
    let png = std::fs::read(data().join(format!("heroes/{}.png", hero.id))).ok()?;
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
            .with_inner_size(LogicalSize::new(440.0, 430.0))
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
            "startWithWindows": settings.start_with_windows,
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
        assert!(opens_by_itself(&store));
        store.save_login(Some(&crate::twitch::tests::login())).unwrap();
        assert!(!opens_by_itself(&store));
    }

    #[test]
    fn says_when_no_hero_is_detected() {
        let status = Status { what: What::Sending, account: None, problem: None, paused: false, hero: None };
        assert_eq!(title(&status), "On, no hero detected");
        let hero = Some(Hero { id: 15, name: "Bebop".into() });
        assert_eq!(title(&Status { hero, ..status.clone() }), "Showing Bebop's skills");
        assert_eq!(title(&Status { problem: Some("refused".into()), ..status }), "On");
    }

    #[test]
    fn every_hero_has_a_picture() {
        let snapshot = std::fs::read(data().join("snapshot.json")).unwrap();
        let snapshot: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
        for hero in snapshot["heroes"].as_array().unwrap() {
            let hero = Hero { id: hero["id"].as_u64().unwrap() as u32, name: hero["name"].as_str().unwrap().into() };
            assert!(portrait(&hero).is_some(), "{}: `bun run fetch:data` in extension/", hero.name);
        }
    }

    #[test]
    fn the_icons_load() {
        for png in [&include_bytes!("../../store/taskbar.png")[..], include_bytes!("../../store/icon.png")] {
            let (rgba, width, height) = picture(png).unwrap();
            assert!(tray_icon::Icon::from_rgba(rgba, width, height).is_ok());
        }
    }

    #[test]
    fn the_pages_buttons_all_do_something() {
        let (commands, inbox) = channel();
        let names = PAGE.split("press('").skip(1).map(|rest| rest.split('\'').next().unwrap());
        for name in names.filter(|name| *name != "ready") {
            press(name, &commands);
            assert!(inbox.try_recv().is_ok() || start_with_windows(name).is_some(), "{name}");
        }
        assert!(start_with_windows("don't start with windows") == Some(false) && PAGE.contains("don't start with windows"));
    }
}
