//! Newer versions of the app, from this repo's releases. The app only installs what's signed with the key
//! that its maker keeps off GitHub (../sign.ts): getting into the GitHub account isn't enough to
//! send something to everybody.

use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};

/// The public half of the key.
const KEY: &str = "A/aRzDvRYxjm84IWzNzTYiaX74QBInArgjUTSdDuvzU=";
/// Built into every app out there: keep the repo's name and the files' names.
const RELEASES: &str = "https://github.com/Sleepingtree/twitch-deadlock-hover-info/releases";
/// The app itself, not its installer.
const EXE: &str = "update.exe";
/// The app is about 6 MB.
const LARGEST: u64 = 100_000_000;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Version(u32, u32, u32);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|part| part.parse().ok());
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// This app's.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// For people: the newest version.
pub fn page() -> String {
    format!("{RELEASES}/latest")
}

pub struct Updates {
    http: Client,
    releases: String,
    key: String,
    /// Where a new version waits to be put in place: beside the app.
    pub file: PathBuf,
}

/// What a release's update.txt says, once its signature is right.
#[derive(Debug, PartialEq)]
pub struct Update {
    pub version: Version,
    /// The exe's SHA-256, in hex.
    hash: String,
}

impl Updates {
    /// `releases`: where to look, if not on GitHub.
    pub fn new(releases: Option<String>) -> Result<Updates, String> {
        let http = Client::builder().timeout(Duration::from_secs(300)).build().map_err(|err| err.to_string())?;
        let file = std::env::current_exe().map_err(|err| err.to_string())?.with_extension("update");
        Ok(Updates { http, file, releases: releases.unwrap_or_else(|| RELEASES.into()), key: KEY.into() })
    }

    /// The newest release, if it's newer than this app.
    pub fn look(&self) -> Result<Option<Update>, String> {
        let text = self.get("latest/download/update.txt", 1000)?;
        let update = read(&String::from_utf8_lossy(&text), &self.key).ok_or("its signature is wrong")?;
        Ok(Some(update).filter(|update| update.version > Version::own()))
    }

    /// Puts it in `file`, if it's the one that was signed.
    pub fn download(&self, update: &Update) -> Result<(), String> {
        let exe = self.get(&format!("download/v{}/{EXE}", update.version), LARGEST)?;
        let hash: String = Sha256::digest(&exe).iter().map(|byte| format!("{byte:02x}")).collect();
        if hash != update.hash {
            return Err("it isn't the one that was signed".into());
        }
        std::fs::write(&self.file, exe).map_err(|err| err.to_string())
    }

    fn get(&self, path: &str, most: u64) -> Result<Vec<u8>, String> {
        let answer = self.http.get(format!("{}/{path}", self.releases)).send().and_then(|answer| answer.error_for_status());
        let mut bytes = Vec::new();
        answer.map_err(|err| err.to_string())?.take(most).read_to_end(&mut bytes).map_err(|err| err.to_string())?;
        Ok(bytes)
    }
}

/// None unless the signature is right. The version is signed too: an old app of ours can't be passed off
/// as a new one.
fn read(text: &str, key: &str) -> Option<Update> {
    let (signature, message) = text.trim_end().split_once('\n')?;
    let key = VerifyingKey::from_bytes(&STANDARD.decode(key).ok()?.try_into().ok()?).ok()?;
    let signature = Signature::from_bytes(&STANDARD.decode(signature.trim_end()).ok()?.try_into().ok()?);
    key.verify_strict(message.as_bytes(), &signature).ok()?;
    let mut words = message.split(' ');
    let (app, version, hash) = (words.next()?, words.next()?, words.next()?);
    let update = Update { version: Version::parse(version)?, hash: hash.into() };
    (app == "deadlock-tooltips" && words.next().is_none()).then_some(update)
}

#[cfg(test)]
pub mod tests {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;
    use crate::store::temporary;

    /// Looks at this server, for what's signed with a key of the tests' own.
    pub fn updates(releases: String) -> Updates {
        let key = STANDARD.encode(SigningKey::from_bytes(&[7; 32]).verifying_key().as_bytes());
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = temporary("update").folder.join(format!("{count}.update"));
        Updates { releases, key, file, ..Updates::new(None).unwrap() }
    }

    pub fn signed(version: &str, exe: &str) -> String {
        let hash: String = Sha256::digest(exe).iter().map(|byte| format!("{byte:02x}")).collect();
        let message = format!("deadlock-tooltips {version} {hash}");
        let signature = SigningKey::from_bytes(&[7; 32]).sign(message.as_bytes());
        format!("{}\n{message}\n", STANDARD.encode(signature.to_bytes()))
    }

    #[test]
    fn compares_versions_as_numbers() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("0.10.0") > version("0.9.9") && version("1.0.0") > version("0.10.0"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
        for wrong in ["", "1.2", "1.2.3.4", "1.2.x", "v1.2.3"] {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_believes_what_was_signed_with_the_key() {
        let key = updates(String::new()).key;
        let good = signed("9.0.0", "exe");
        assert_eq!(read(&good, &key).unwrap().version, Version(9, 0, 0));
        // Windows' line ends change nothing that's signed.
        assert!(read(&good.replace('\n', "\r\n"), &key).is_some());
        assert_eq!(read(&good.replace("9.0.0", "9.0.1"), &key), None);
        assert_eq!(read(&good, KEY), None);
        for wrong in ["", "\n", "Not Found", "AAAA\ndeadlock-tooltips 9.0.0 ab"] {
            assert_eq!(read(wrong, &key), None, "{wrong}");
        }
    }

    #[test]
    fn downloads_a_newer_version_and_nothing_else() {
        let newer = signed("999.0.0", "the new exe");
        let own = signed(&Version::own().to_string(), "exe");
        let answers = [(200, &*newer), (200, "the new exe"), (200, "something else"), (200, &*own), (404, "Not Found")];
        let (twitch, got) = crate::twitch::tests::fake(&answers);
        let updates = updates(twitch.address());
        let file = &updates.file;
        let update = updates.look().unwrap().unwrap();
        updates.download(&update).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "the new exe");
        std::fs::remove_file(file).unwrap();
        assert!(updates.download(&update).is_err() && !file.exists());
        assert_eq!(updates.look(), Ok(None));
        assert!(updates.look().is_err());
        let asked: Vec<String> = got.try_iter().map(|asked| asked.split(' ').nth(1).unwrap().into()).collect();
        assert_eq!(asked[..2], ["/latest/download/update.txt", "/download/v999.0.0/update.exe"]);
    }
}
