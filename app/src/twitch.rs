//! Logging in with Twitch and sending to the viewers' tooltips. The app holds no secret: messages are
//! signed with a pass that the website gives out for the login (`tooltipPass.ts` in its repo).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use deadlock_detector::State;
use reqwest::Url;
use reqwest::blocking::{Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The extension's: messages go to it. Neither id is a secret.
const EXTENSION_ID: &str = "1oxri5kd12ukurifresx8dsg6ny7j0";
/// The app's own, of client type Public: only those can renew a login without a secret. The website
/// only takes logins to this one (`tooltipPass.ts`).
const LOGIN_ID: &str = "ukmenfg3xjjn54cn0et1j0wi2o2xtz";
/// Where Twitch sends the browser back to. Registered with Twitch as http://localhost:43917.
const PORT: u16 = 43917;
/// Where to get passes: the website, then its backup, which works without the website.
pub const SERVERS: [&str; 2] = ["https://sleepingtree.tv/tooltips/pass", "https://tooltips.sleepingtree.tv/pass"];
/// How long the streamer has to approve it.
const PATIENCE: Duration = Duration::from_secs(600);

pub struct Twitch {
    http: Client,
    id: String,
    helix: String,
    servers: Vec<String>,
    port: u16,
}

/// A login waiting for the streamer to approve it in the browser.
pub struct Started {
    /// Twitch's page that asks them, by the app's name.
    pub address: String,
    listener: TcpListener,
    redirect: String,
    /// Proves that whoever takes the login is who asked for it.
    verifier: String,
    /// Tells Twitch's answer from anything else that opens our address.
    state: String,
}

// No Debug on these two, so they can't end up in a message or a log.
#[derive(Clone, Deserialize, Serialize)]
pub struct Login {
    access_token: String,
    /// Works once: renewing gives a new one.
    refresh_token: String,
    // Twitch doesn't say these with the login: `who` asks.
    #[serde(default)]
    user_id: String,
    /// The channel's name.
    #[serde(default)]
    pub account: String,
}

#[derive(Deserialize)]
pub struct Pass {
    channel: String,
    pass: String,
    /// Unix time, in seconds.
    pub expires_at: u64,
}

impl Twitch {
    /// `server`: where to get passes, if not from the website.
    pub fn new(server: Option<String>) -> Result<Twitch, String> {
        if LOGIN_ID.is_empty() {
            return Err("LOGIN_ID is still empty: register the app on dev.twitch.tv".into());
        }
        let http = Client::builder().timeout(Duration::from_secs(10)).build().map_err(|err| err.to_string())?;
        Ok(Twitch {
            http,
            id: "https://id.twitch.tv/oauth2".into(),
            helix: "https://api.twitch.tv/helix".into(),
            servers: server.map_or_else(|| SERVERS.map(String::from).into(), |server| vec![server]),
            port: PORT,
        })
    }

    /// Asks for no permissions: it only has to say whose channel it is. Twitch always shows its page,
    /// also to someone who approved it before, so they see which account it is and can switch.
    pub fn start(&self) -> Result<Started, String> {
        let taken = |err| format!("another program is using port {}: {err}", self.port);
        let listener = TcpListener::bind(("127.0.0.1", self.port)).map_err(taken)?;
        let port = listener.local_addr().map_err(|err| err.to_string())?.port();
        let redirect = format!("http://localhost:{port}");
        let (verifier, state) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let query = [
            ("response_type", "code"),
            ("client_id", LOGIN_ID),
            ("redirect_uri", &redirect),
            ("scope", ""),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("force_verify", "true"),
        ];
        let address = Url::parse_with_params(&format!("{}/authorize", self.id), query).map_err(|err| err.to_string())?;
        Ok(Started { address: address.into(), listener, redirect, verifier, state })
    }

    /// Until Twitch sends the browser back with the streamer's answer, or too long has passed.
    pub fn wait(&self, started: &Started) -> Result<Login, String> {
        started.listener.set_nonblocking(true).map_err(|err| err.to_string())?;
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            let Ok((mut browser, _)) = started.listener.accept() else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            match asked_for(&browser).and_then(|address| answer_in(&address, &started.state)) {
                Some(Ok(code)) => {
                    let login = self.take(started, &code);
                    show(&mut browser, if login.is_ok() { CONNECTED } else { FAILED });
                    return login;
                }
                Some(Err(why)) => {
                    show(&mut browser, FAILED);
                    return Err(why);
                }
                // The browser wanting an icon, or another program.
                None => show(&mut browser, NOTHING),
            }
        }
        Err("nobody approved the login in time".into())
    }

    fn take(&self, started: &Started, code: &str) -> Result<Login, String> {
        let form = [
            ("client_id", LOGIN_ID),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", &started.verifier),
            ("redirect_uri", &started.redirect),
        ];
        let login = read(self.http.post(format!("{}/token", self.id)).form(&form)).map_err(Refused::text)?;
        self.who(login).map_err(Refused::text)
    }

    fn who(&self, login: Login) -> Result<Login, Refused> {
        #[derive(Deserialize)]
        struct Who {
            user_id: String,
            login: String,
        }
        let request = self.http.get(format!("{}/validate", self.id));
        let who: Who = read(request.header("Authorization", format!("OAuth {}", login.access_token)))?;
        Ok(Login { user_id: who.user_id, account: who.login, ..login })
    }

    pub fn renew(&self, login: &Login) -> Result<Login, Refused> {
        let form = [("client_id", LOGIN_ID), ("grant_type", "refresh_token"), ("refresh_token", &login.refresh_token)];
        let new: Login = read(self.http.post(format!("{}/token", self.id)).form(&form))?;
        Ok(Login { user_id: login.user_id.clone(), account: login.account.clone(), ..new })
    }

    /// Whether the channel is live.
    pub fn live(&self, login: &Login) -> Result<bool, Refused> {
        let request = self.http.get(format!("{}/streams?user_id={}", self.helix, login.user_id));
        let answer: Value = read(request.header("Client-Id", LOGIN_ID).bearer_auth(&login.access_token))?;
        Ok(answer["data"].as_array().is_some_and(|streams| !streams.is_empty()))
    }

    pub fn pass(&self, login: &Login) -> Result<Pass, Refused> {
        let mut refused = Refused::NoAnswer("nowhere to ask".into());
        for server in &self.servers {
            match read(self.http.post(server).bearer_auth(&login.access_token)) {
                // Down, or it can't reach Twitch. Any other refusal is about the login: the next
                // one would say the same.
                Err(why @ (Refused::NoAnswer(_) | Refused::Answer(500.., _))) => refused = why,
                answer => return answer,
            }
        }
        Err(refused)
    }

    pub fn send(&self, pass: &Pass, state: &State) -> Result<(), Refused> {
        let message = json!(state).to_string();
        let body = json!({
            "target": ["broadcast"],
            "broadcaster_id": pass.channel,
            "is_global_broadcast": false,
            "message": message,
        });
        let request = self.http.post(format!("{}/extensions/pubsub", self.helix));
        ask(request.header("Client-Id", EXTENSION_ID).bearer_auth(&pass.pass).json(&body)).map(drop)
    }
}

/// The status and what the page says. Never anything from the request.
type Page = (&'static str, &'static str, &'static str);
const CONNECTED: Page = ("200 OK", "Connected", "Deadlock tooltips can now reach your viewers. You can close this page.");
const FAILED: Page = ("200 OK", "Not connected", "Nothing was changed. You can close this page and try again in the app.");
const NOTHING: Page = ("404 Not Found", "Nothing here", "");

fn show(browser: &mut TcpStream, (status, title, text): Page) {
    let page = format!(
        "<!doctype html><html lang=en><meta charset=utf-8><title>{title}</title>\
        <body style='font:18px system-ui;background:#18181b;color:#efeff1;text-align:center;padding-top:20vh'>\
        <h1>{title}</h1><p>{text}</p>"
    );
    let length = page.len();
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    // A browser that's gone doesn't matter.
    let _ = browser.write_all((head + &page).as_bytes());
}

/// The address a browser asks for. None when it's not a request, or none comes: browsers also open
/// connections they don't use.
fn asked_for(browser: &TcpStream) -> Option<Url> {
    browser.set_nonblocking(false).ok()?;
    browser.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut lines = BufReader::new(browser.take(16_384)).lines();
    let first = lines.next()?.ok()?;
    // To the end: closing with something unread makes Windows drop our answer.
    while !lines.next()?.ok()?.is_empty() {}
    let path = first.strip_prefix("GET ")?.split(' ').next()?;
    Url::parse("http://localhost").ok()?.join(path).ok()
}

/// Twitch's answer in the address it sent the browser to: the code to get the login with, or why
/// not. None when it isn't the answer to our question.
fn answer_in(address: &Url, state: &str) -> Option<Result<String, String>> {
    let get = |name: &str| address.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
    if get("state")? != state {
        return None;
    }
    match (get("code"), get("error")) {
        (Some(code), _) => Some(Ok(code)),
        (None, Some(error)) if error == "access_denied" => Some(Err("the login was declined".into())),
        (None, Some(_)) => Some(Err("Twitch couldn't do the login".into())),
        (None, None) => None,
    }
}

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|err| err.to_string())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[derive(Debug)]
pub enum Refused {
    NoAnswer(String),
    /// The status and what it said.
    Answer(u16, String),
}

impl Refused {
    pub fn text(self) -> String {
        match self {
            Refused::NoAnswer(why) => format!("no answer: {why}"),
            Refused::Answer(status, why) => format!("refused: {status} {why}"),
        }
    }
}

fn ask(request: RequestBuilder) -> Result<String, Refused> {
    let answer = request.send().map_err(|err| Refused::NoAnswer(err.to_string()))?;
    let status = answer.status();
    let text = answer.text().map_err(|err| Refused::NoAnswer(err.to_string()))?;
    if status.is_success() {
        return Ok(text);
    }
    // Twitch says why in "message", the website in "error".
    let json: Value = serde_json::from_str(&text).unwrap_or_default();
    let why = json["message"].as_str().or(json["error"].as_str()).unwrap_or("(no reason given)");
    Err(Refused::Answer(status.as_u16(), why.into()))
}

fn read<T: serde::de::DeserializeOwned>(request: RequestBuilder) -> Result<T, Refused> {
    // Without the text itself: it may hold a login.
    serde_json::from_str(&ask(request)?).map_err(|err| Refused::NoAnswer(format!("not understood ({err})")))
}

#[cfg(test)]
pub mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    /// Answers one request after another with these, and hands over what was asked: the first line,
    /// the headers and the body.
    pub fn fake(answers: &[(u16, &str)]) -> (Twitch, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let answers: Vec<(u16, String)> = answers.iter().map(|(status, body)| (*status, body.to_string())).collect();
        let (asked, got) = channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut text, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    text += &line;
                }
                let mut sent = vec![0; length];
                reader.read_exact(&mut sent).unwrap();
                asked.send(text + &String::from_utf8(sent).unwrap()).unwrap();
                let length = body.len();
                write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}").unwrap();
            }
        });
        let twitch = Twitch { http: Client::new(), id: base.clone(), helix: base.clone(), servers: vec![format!("{base}/pass")], port: 0 };
        (twitch, got)
    }

    impl Twitch {
        pub fn address(&self) -> String {
            self.id.clone()
        }
    }

    const LOGIN: &str = r#"{"access_token":"access1","refresh_token":"refresh1","expires_in":14000}"#;

    pub fn login() -> Login {
        Login { user_id: "42".into(), account: "sleepy".into(), ..serde_json::from_str(LOGIN).unwrap() }
    }

    /// Opens an address of the app like a browser and gives back the page.
    fn browse(started: &Started, path: &str) -> std::thread::JoinHandle<String> {
        let address = format!("{}{path}", started.redirect.replace("localhost", "127.0.0.1"));
        std::thread::spawn(move || Client::new().get(address).send().unwrap().text().unwrap())
    }

    #[test]
    fn logs_in_through_the_browser() {
        let (twitch, got) = fake(&[(200, LOGIN), (200, r#"{"client_id":"app","login":"sleepy","user_id":"42"}"#)]);
        let started = twitch.start().unwrap();
        let address = Url::parse(&started.address).unwrap();
        let query: std::collections::HashMap<_, _> = address.query_pairs().into_owned().collect();
        assert_eq!((address.path(), &query["redirect_uri"], &query["state"]), ("/authorize", &started.redirect, &started.state));

        // Not Twitch's answer: goes on waiting.
        let icon = browse(&started, "/favicon.ico");
        let forged = browse(&started, "/?code=bad&state=guessed");
        std::thread::sleep(Duration::from_millis(200));
        let page = browse(&started, &format!("/?code=code1&scope=&state={}", started.state));
        // Whichever of the three comes first, only the last ends it.
        let login = twitch.wait(&started).unwrap();
        assert_eq!((&*login.access_token, &*login.user_id, &*login.account), ("access1", "42", "sleepy"));
        assert!(page.join().unwrap().contains("<h1>Connected</h1>"));
        assert!(icon.join().unwrap().contains("Nothing here") && forged.join().unwrap().contains("Nothing here"));

        let asked = got.recv().unwrap();
        assert!(asked.starts_with("POST /token ") && asked.contains("code=code1") && !asked.contains("secret"), "{asked}");
        // What Twitch checks: the question had the hash of what the app now shows.
        let verifier = asked.split("code_verifier=").nth(1).unwrap().split('&').next().unwrap();
        assert_eq!(query["code_challenge"], URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)));
    }

    #[test]
    fn declining_ends_the_login() {
        let (twitch, _got) = fake(&[]);
        let started = twitch.start().unwrap();
        let page = browse(&started, &format!("/?error=access_denied&error_description=no&state={}", started.state));
        assert_eq!(twitch.wait(&started).err().unwrap(), "the login was declined");
        assert!(page.join().unwrap().contains("Not connected"));
    }

    #[test]
    fn renews_without_a_secret() {
        let (twitch, got) = fake(&[(200, r#"{"access_token":"access2","refresh_token":"refresh2"}"#)]);
        let login = twitch.renew(&login()).unwrap();
        assert_eq!((&*login.access_token, &*login.refresh_token, &*login.account), ("access2", "refresh2", "sleepy"));
        let asked = got.recv().unwrap();
        assert!(asked.contains("refresh_token=refresh1") && !asked.contains("secret"), "{asked}");
    }

    #[test]
    fn sends_with_the_pass_and_never_with_the_login() {
        let pass = r#"{"channel":"42","pass":"signed","expires_at":1800003600}"#;
        let (twitch, got) = fake(&[(200, pass), (204, "")]);
        let pass = twitch.pass(&login()).unwrap();
        twitch.send(&pass, &crate::service::nothing()).unwrap();
        let asked = got.recv().unwrap();
        assert!(asked.starts_with("POST /pass ") && asked.contains("Bearer access1"), "{asked}");
        let sent = got.recv().unwrap();
        assert!(sent.starts_with("POST /extensions/pubsub ") && sent.contains("Bearer signed") && !sent.contains("access1"), "{sent}");
        let body: Value = serde_json::from_str(&sent[sent.find("\r\n{").unwrap()..]).unwrap();
        assert_eq!((&body["broadcaster_id"], &body["target"]), (&json!("42"), &json!(["broadcast"])));
        let message: Value = serde_json::from_str(body["message"].as_str().unwrap()).unwrap();
        assert_eq!((&message["v"], &message["layout"]), (&json!(1), &Value::Null));
    }

    #[test]
    fn says_why_the_website_refused() {
        let (twitch, _got) = fake(&[(401, r#"{"error":"login expired"}"#)]);
        assert_eq!(twitch.pass(&login()).err().unwrap().text(), "refused: 401 login expired");
    }

    #[test]
    fn asks_the_backup_when_the_website_is_down() {
        let pass = r#"{"channel":"42","pass":"signed","expires_at":1800003600}"#;
        let (mut twitch, got) = fake(&[(503, "Back soon"), (200, pass), (200, pass)]);
        let base = twitch.id.clone();
        twitch.servers = vec![format!("{base}/pass"), format!("{base}/backup")];
        assert_eq!(twitch.pass(&login()).unwrap().pass, "signed");
        assert!(got.recv().unwrap().starts_with("POST /pass "));
        assert!(got.recv().unwrap().starts_with("POST /backup "));

        // Nothing listens there, like when the internet at home is out.
        twitch.servers[0] = "http://127.0.0.1:1/pass".into();
        assert_eq!(twitch.pass(&login()).unwrap().pass, "signed");
        assert!(got.recv().unwrap().starts_with("POST /backup "));
    }

    #[test]
    fn a_refused_login_is_not_tried_at_the_backup() {
        let (mut twitch, got) = fake(&[(401, r#"{"error":"login expired"}"#)]);
        twitch.servers.push(format!("{}/backup", twitch.id));
        assert_eq!(twitch.pass(&login()).err().unwrap().text(), "refused: 401 login expired");
        assert_eq!(got.iter().count(), 1);
    }

    #[test]
    fn knows_whether_the_channel_is_live() {
        let (twitch, got) = fake(&[(200, r#"{"data":[{"type":"live"}]}"#), (200, r#"{"data":[]}"#)]);
        assert!(twitch.live(&login()).unwrap());
        assert!(!twitch.live(&login()).unwrap());
        assert!(got.recv().unwrap().starts_with("GET /streams?user_id=42 "));
    }
}
