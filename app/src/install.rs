//! The app keeps itself in its own folder, so that Windows still finds it there when the download is
//! moved or deleted. Opening a newer download replaces it.

use std::path::Path;
use std::process::Command;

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
    fn runs_on_a_pc_without_microsofts_runtime() {
        const { assert!(cfg!(target_feature = "crt-static"), "app/.cargo/config.toml puts it in the exe") }
    }
}
