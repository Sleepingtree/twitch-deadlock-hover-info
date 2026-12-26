//! The app streamers run: reads their Deadlock HUD (../detector) and sends it to their viewers'
//! tooltips. A tray icon and a settings window; the work is on a thread of its own (service.rs).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod reader;
mod service;
mod store;
mod twitch;
mod ui;
mod update;
mod win;

const NAME: &str = "Deadlock Tooltips";
/// A build from this repo isn't where Windows should start the app from, nor one to update.
const TEST_BUILD: bool = cfg!(debug_assertions);

fn main() {
    if let Err(why) = ui::run() {
        win::message_box(NAME, &why);
        std::process::exit(1);
    }
}
