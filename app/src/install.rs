//! Puts a new version in place of the running one, and the old one back if the new one doesn't start.
//! The first one comes from the installer (../installer.iss).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::update::Version;
use crate::{NAME, win};

/// Tells the app that it was started by an update and not by the streamer.
pub const UPDATED: &str = "--updated";
/// How long a new version has to start.
const PATIENCE: Duration = Duration::from_secs(60);

/// Puts the download at `new` where this app is, which a running program allows, and keeps this one
/// beside it for `back`.
pub fn swap(app: &Path, new: &Path) -> std::io::Result<()> {
    std::fs::rename(app, old(app))?;
    std::fs::rename(new, app).inspect_err(|_| {
        let _ = std::fs::rename(old(app), app);
    })
}

/// Whether the new version starts and is the one it should be: it says so with `started`. If not, it's
/// ended.
pub fn starts(app: &Path, version: Version) -> bool {
    let word = app.with_extension("started");
    let _ = std::fs::remove_file(&word);
    let Ok(mut new) = Command::new(app).arg(UPDATED).spawn() else { return false };
    let until = Instant::now() + PATIENCE;
    let mut said = None;
    while said.is_none() && Instant::now() < until && matches!(new.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(100));
        said = std::fs::read_to_string(&word).ok().filter(|said| !said.is_empty());
    }
    let _ = std::fs::remove_file(&word);
    let right = said == Some(version.to_string());
    if !right {
        let _ = new.kill();
        let _ = new.wait();
    }
    right
}

/// After an update: says so to the old version, which is waiting for it, and to Windows' list of
/// installed apps.
pub fn started(app: &Path) {
    win::installed_version(NAME, &Version::own().to_string());
    let _ = std::fs::write(app.with_extension("started"), Version::own().to_string());
}

/// Puts the version from before `swap` back and starts it.
pub fn back(app: &Path) -> std::io::Result<()> {
    // Windows may need a moment to let go of a program that just ended.
    for _ in 0..20 {
        if std::fs::rename(old(app), app).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Command::new(app).arg(UPDATED).spawn().map(drop)
}

/// Deletes what an update left. Not right after one: the version from before is still running then.
pub fn tidy(app: &Path) {
    let _ = std::fs::remove_file(old(app));
    let _ = std::fs::remove_file(app.with_extension("started"));
}

fn old(app: &Path) -> PathBuf {
    app.with_extension("old.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_that_does_not_start_makes_way_for_the_old_one() {
        let folder = crate::store::temporary("swap").folder;
        let (app, new) = (folder.join("Some App.exe"), folder.join("Some App.update"));
        // Two programs of Windows' own that end by themselves without saying that they started.
        let windows = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32");
        std::fs::copy(windows.join("whoami.exe"), &app).unwrap();
        std::fs::copy(windows.join("hostname.exe"), &new).unwrap();
        let (before, after) = (std::fs::read(&app).unwrap(), std::fs::read(&new).unwrap());
        swap(&app, &new).unwrap();
        assert!(std::fs::read(&app).unwrap() == after && !new.exists());
        assert!(!starts(&app, Version::own()));
        back(&app).unwrap();
        assert!(std::fs::read(&app).unwrap() == before && !old(&app).exists());
        // Nothing to put in place: stays as it was.
        assert!(swap(&app, &new).is_err() && std::fs::read(&app).unwrap() == before);
    }

    #[test]
    fn runs_on_a_pc_without_microsofts_runtime() {
        const { assert!(cfg!(target_feature = "crt-static"), "app/.cargo/config.toml puts it in the exe") }
    }
}
