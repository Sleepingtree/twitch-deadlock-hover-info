//! The app keeps itself in its own folder, so that Windows still finds it there when the download is
//! moved or deleted. Opening a newer download replaces it.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::update::Version;

/// Tells the app that it was started by an update and not by the streamer.
pub const UPDATED: &str = "--updated";
/// How long a new version has to start.
const PATIENCE: Duration = Duration::from_secs(60);

/// Puts this program in `folder` under `name` and starts it there. False if this already is that one.
pub fn move_in(folder: &Path, name: &str) -> Result<bool, String> {
    let here = std::env::current_exe().map_err(|err| err.to_string())?;
    let there = folder.join(format!("{name}.exe"));
    if !place(&here, &there).map_err(|err| format!("{name} couldn't copy itself to {}: {err}", folder.display()))? {
        return Ok(false);
    }
    Command::new(&there).spawn().map_err(|err| format!("{} didn't start: {err}", there.display()))?;
    Ok(true)
}

/// False if they're the same file.
fn place(here: &Path, there: &Path) -> std::io::Result<bool> {
    if there.exists() && here.canonicalize()? == there.canonicalize()? {
        return Ok(false);
    }
    // Whole or not at all: a half-written program wouldn't start with Windows.
    let new = there.with_extension("new");
    std::fs::write(&new, std::fs::read(here)?)?;
    std::fs::rename(new, there)?;
    Ok(true)
}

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

/// For the old version, which is waiting for it.
pub fn started(app: &Path) {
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
    fn moves_in_once_and_replaces_an_older_one() {
        let folder = crate::store::temporary("install").folder;
        let (download, there) = (folder.join("download.exe"), folder.join("app.exe"));
        std::fs::write(&download, "version 1").unwrap();
        assert!(place(&download, &there).unwrap());
        assert!(!place(&there, &there).unwrap());
        std::fs::write(&download, "version 2").unwrap();
        assert!(place(&download, &there).unwrap());
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "version 2");
        assert!(!there.with_extension("new").exists());
    }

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
