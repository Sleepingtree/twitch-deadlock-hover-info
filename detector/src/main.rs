//! Tries the detector:
//!   check <video or png> [--from s] [--to s] [--every s] [--sheet out.png]
//!     Prints every reading. The sheet has a row per frame: each slot as seen, with the matched icon
//!     under it (dark red = unknown, black = empty).
//!   track <video> [--from s] [--to s]
//!     The states the overlay would get, one reading a second: a JSON line {"at", "state"} for each.
//!   live [--title Deadlock] [--picture out.jpg]
//!     The same from the running game, as JSON lines {"state"}. --picture keeps the last picture there.
//!   pack
//!     Writes data/fingerprints.bin, which the app (../app) carries. After every fetch:data.
//! check and track need ffmpeg.
use deadlock_detector::{Detector, EVENT_SLOTS, Frame, SLOTS, Screen, Slot, Square, Tracker};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const TILE: usize = 48;
/// Of the sheet: the grid's slots, then the event's.
const COLUMNS: usize = SLOTS + EVENT_SLOTS;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            options.input = arg;
            continue;
        }
        let value = args.next().ok_or(format!("{arg} needs a value"))?;
        let number = || value.parse::<f64>().map_err(|e| format!("{arg}: {e}"));
        match arg.as_str() {
            "--from" => options.from = number()?,
            "--to" => options.to = Some(number()?),
            "--every" => options.every = number()?.max(0.1),
            "--sheet" => options.sheet = Some(PathBuf::from(value)),
            "--picture" => options.picture = Some(PathBuf::from(value)),
            "--title" => options.title = value,
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let detector = Detector::load(&data)?;
    match mode.as_str() {
        "check" => check(&detector, &options, &data),
        "track" => track(&detector, &options),
        "pack" => std::fs::write(data.join("fingerprints.bin"), detector.pack()).map_err(|e| e.to_string()),
        #[cfg(windows)]
        "live" => live(detector, options),
        _ => Err("usage: check <video or png> | track <video> | live | pack (see src/main.rs)".into()),
    }
}

struct Options {
    input: String,
    from: f64,
    to: Option<f64>,
    every: f64,
    sheet: Option<PathBuf>,
    picture: Option<PathBuf>,
    title: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            input: String::new(),
            from: 0.0,
            to: None,
            every: 60.0,
            sheet: None,
            picture: None,
            title: "Deadlock".into(),
        }
    }
}

fn track(detector: &Detector, options: &Options) -> Result<(), String> {
    let length = options.to.unwrap_or(options.from + 120.0) - options.from;
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-v", "error", "-hwaccel", "auto", "-ss", &options.from.to_string(), "-t", &length.to_string()])
        .args(["-i", &options.input, "-an", "-vf", "fps=1", "-f", "image2pipe", "-c:v", "ppm", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let mut pictures = BufReader::new(ffmpeg.stdout.take().unwrap());
    let mut tracker = Tracker::default();
    let mut at = 0;
    while let Some(frame) = next_ppm(&mut pictures)? {
        if let Some(state) = tracker.update(detector.read(&frame).as_ref()) {
            println!("{}", serde_json::json!({ "at": at, "state": state }));
        }
        at += 1;
    }
    if at == 0 { Err("no frames there".into()) } else { Ok(()) }
}

/// "P6\n<width> <height>\n255\n", then the pixels.
fn next_ppm(from: &mut impl BufRead) -> Result<Option<Frame>, String> {
    let mut header = String::new();
    for _ in 0..3 {
        if from.read_line(&mut header).map_err(|e| e.to_string())? == 0 {
            return Ok(None);
        }
    }
    let mut numbers = header.split_whitespace().skip(1).map(|n| n.parse::<usize>());
    let (Some(Ok(width)), Some(Ok(height))) = (numbers.next(), numbers.next()) else {
        return Err(format!("not a PPM: {header:?}"));
    };
    let mut rgb = vec![0; width * height * 3];
    from.read_exact(&mut rgb).map_err(|e| e.to_string())?;
    Ok(Some(Frame::new(width, height, rgb)))
}

#[cfg(windows)]
fn live(detector: Detector, options: Options) -> Result<(), String> {
    use deadlock_detector::capture::{Seen, follow};
    let Options { title, picture, .. } = options;
    let (mut waiting, wanted) = (false, title.clone());
    follow(detector, &title, move |seen| {
        let state = match seen {
            Seen::Picture(frame, state) => {
                waiting = false;
                if let Some(path) = &picture
                    && let Err(e) = save(frame, path)
                {
                    eprintln!("{}: {e}", path.display());
                }
                state
            }
            Seen::NoWindow(why, state) => {
                if !waiting {
                    eprintln!("Waiting for a window called {wanted:?} ({why})");
                    waiting = true;
                }
                state
            }
        };
        if let Some(state) = state {
            println!("{}", serde_json::json!({ "state": state }));
        }
    })
}

/// Half size, and moved into place whole, as the preview page reads it at any time.
#[cfg(windows)]
fn save(frame: &Frame, path: &Path) -> Result<(), String> {
    let (width, height) = (frame.width / 2, frame.height / 2);
    let mut rgb = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let at = (y * 2 * frame.width + x * 2) * 3;
            rgb.extend_from_slice(&frame.rgb[at..at + 3]);
        }
    }
    let next = path.with_extension("next.jpg");
    image::save_buffer(&next, &rgb, width as u32, height as u32, image::ColorType::Rgb8).map_err(|e| e.to_string())?;
    std::fs::rename(&next, path).map_err(|e| e.to_string())
}

fn check(detector: &Detector, options: &Options, data: &Path) -> Result<(), String> {
    let Options { input, from, to, every, sheet, .. } = options;
    let to = if input.ends_with(".png") { *from } else { to.unwrap_or(from + 600.0) };
    let mut rows: Vec<Vec<u8>> = vec![];
    let mut at = *from;
    while at <= to {
        let Some(frame) = grab(input, at)? else { break };
        let started = std::time::Instant::now();
        let reading = detector.read(&frame);
        let took = started.elapsed().as_millis();
        match &reading {
            None => println!("{at:>7.0}s  -  ({took} ms)"),
            Some(Screen::Loading(s)) => println!(
                "{at:>7.0}s  Loading: {} {:.2} lead {:.2} discs {:.2} ({took} ms)",
                detector.hero_name(s.hero),
                s.similarity,
                s.lead,
                s.discs,
            ),
            Some(Screen::Match(r)) => {
                println!("{at:>7.0}s  {:?}: {} items ({took} ms)", r.layout, r.items());
                let s = r.skills;
                println!(
                    "          hero {:<8} {:<16} {:.2} lead {:.2} {:?} discs {:.2}{}",
                    if s.sure() { "" } else if s.on_screen() { "unknown" } else { "no bar" },
                    detector.hero_name(s.hero),
                    s.similarity,
                    s.lead,
                    s.bar,
                    s.discs,
                    if s.alternate { " other form" } else { "" },
                );
                let slots = r.guesses.iter().chain(&r.event).enumerate();
                for (i, g) in slots.filter(|(_, g)| g.slot != Slot::Empty) {
                    println!(
                        "          {:>3} {:<8} {:<24} {:.2} lead {:.2} contrast {:.3}",
                        if i < SLOTS { (i + 1).to_string() } else { format!("E{}", i + 1 - SLOTS) },
                        if g.slot == Slot::Unknown { "unknown" } else { "" },
                        detector.name(g.best),
                        g.similarity,
                        g.lead,
                        g.contrast,
                    );
                }
                if sheet.is_some() {
                    rows.push(sheet_row(&frame, r, data)?);
                }
            }
        }
        at += every;
    }
    if let Some(path) = sheet {
        let (w, h) = (TILE * COLUMNS, rows.len() * TILE * 2);
        image::save_buffer(path, &rows.concat(), w as u32, h as u32, image::ColorType::Rgb8)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// One frame of the input, or None past its end.
fn grab(input: &str, at: f64) -> Result<Option<Frame>, String> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-ss", &at.to_string(), "-i", input])
        .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    if out.stdout.is_empty() {
        return Ok(None);
    }
    let picture = image::load_from_memory(&out.stdout).map_err(|e| e.to_string())?.to_rgb8();
    Ok(Some(Frame::new(picture.width() as usize, picture.height() as usize, picture.into_raw())))
}

fn sheet_row(frame: &Frame, reading: &deadlock_detector::Reading, data: &Path) -> Result<Vec<u8>, String> {
    let mut row = vec![0u8; TILE * COLUMNS * TILE * 2 * 3];
    let mut put = |slot: usize, below: usize, tile: Vec<[f32; 3]>| {
        for (i, colour) in tile.iter().enumerate() {
            let at = ((below * TILE + i / TILE) * TILE * COLUMNS + slot * TILE + i % TILE) * 3;
            row[at..at + 3].copy_from_slice(&colour.map(|v| (v * 255.0) as u8));
        }
    };
    for (i, guess) in reading.guesses.iter().chain(&reading.event).enumerate() {
        let square = match i.checked_sub(SLOTS) {
            None => reading.layout.slot(i, frame.height),
            Some(tier) => reading.layout.event_slot(tier, frame.height),
        };
        put(i, 0, frame.sample(square, TILE));
        match guess.slot {
            Slot::Empty => {}
            Slot::Unknown => put(i, 1, vec![[0.35, 0.0, 0.0]; TILE * TILE]),
            Slot::Item(id) => {
                let icon = image::open(data.join(format!("icons/items/{id}.png"))).map_err(|e| e.to_string())?.to_rgb8();
                let size = icon.width() as f32;
                let icon = Frame::new(icon.width() as usize, icon.height() as usize, icon.into_raw());
                put(i, 1, icon.sample(Square { x: 0.0, y: 0.0, size }, TILE));
            }
        }
    }
    Ok(row)
}
