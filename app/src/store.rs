//! What the app keeps, in %LOCALAPPDATA%\Deadlock Tooltips: the settings, and the login, encrypted for
//! the Windows user.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::twitch::Login;
use crate::{NAME, win};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub paused: bool,
    pub update_by_itself: bool,
    /// What the window's X does: leaves the app in the tray, or quits it.
    pub minimize_on_exit: bool,
    /// A version that didn't start: not tried again.
    pub failed_update: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { paused: false, update_by_itself: true, minimize_on_exit: true, failed_update: None }
    }
}

#[derive(Clone)]
pub struct Store {
    pub folder: PathBuf,
}

impl Store {
    pub fn open() -> Result<Store, String> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows doesn't say where apps keep their data")?;
        let folder = PathBuf::from(local).join(NAME);
        std::fs::create_dir_all(&folder).map_err(|err| format!("{}: {err}", folder.display()))?;
        Ok(Store { folder })
    }

    pub fn settings(&self) -> Settings {
        let text = std::fs::read(self.folder.join("settings.json")).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(settings).map_err(|err| err.to_string())?;
        std::fs::write(self.folder.join("settings.json"), text).map_err(|err| format!("settings not saved: {err}"))
    }

    pub fn login(&self) -> Option<Login> {
        let locked = std::fs::read(self.folder.join("login")).ok()?;
        serde_json::from_slice(&win::unlock(&locked)?).ok()
    }

    /// None forgets it.
    pub fn save_login(&self, login: Option<&Login>) -> Result<(), String> {
        let path = self.folder.join("login");
        let Some(login) = login else {
            let _ = std::fs::remove_file(path);
            return Ok(());
        };
        let text = serde_json::to_vec(login).map_err(|err| err.to_string())?;
        let locked = win::lock(&text).ok_or("Windows couldn't encrypt the login")?;
        // Whole or not at all: the login before this one no longer works.
        let new = self.folder.join("login.new");
        std::fs::write(&new, locked).and_then(|()| std::fs::rename(&new, path)).map_err(|err| format!("login not saved: {err}"))
    }
}

#[cfg(test)]
pub fn temporary(name: &str) -> Store {
    let folder = std::env::temp_dir().join(format!("deadlock-tooltips-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    Store { folder }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_by_itself_unless_switched_off() {
        let store = temporary("settings");
        assert!(store.settings().update_by_itself);
        store.save_settings(&Settings { update_by_itself: false, ..Default::default() }).unwrap();
        assert!(!store.settings().update_by_itself);
        std::fs::write(store.folder.join("settings.json"), "broken").unwrap();
        assert!(store.settings().update_by_itself);
    }

    #[test]
    fn settings_from_before_the_x_could_quit_keep_it_running() {
        let store = temporary("minimize");
        std::fs::write(store.folder.join("settings.json"), r#"{ "paused": true }"#).unwrap();
        assert!(store.settings().paused && store.settings().minimize_on_exit);
    }

    #[test]
    fn keeps_the_login_encrypted() {
        let store = temporary("login");
        assert!(store.login().is_none());
        store.save_login(Some(&crate::twitch::tests::login())).unwrap();
        let file = std::fs::read(store.folder.join("login")).unwrap();
        assert!(!String::from_utf8_lossy(&file).contains("refresh1"));
        assert_eq!(store.login().unwrap().account, "sleepy");
        store.save_login(None).unwrap();
        assert!(store.login().is_none());
    }
}
