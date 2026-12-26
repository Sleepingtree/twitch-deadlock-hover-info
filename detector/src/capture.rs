//! Pictures of the game's window from Windows itself (Windows Graphics Capture). Anti-cheat rules:
//! the window is found by its title and the game's process is never opened, so don't use
//! windows-capture's `process_name`.
use crate::{Detector, Frame, State, Tracker};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows_capture::capture::{Context, GraphicsCaptureApiHandler};
use windows_capture::graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl};
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings, MinimumUpdateIntervalSettings,
    SecondaryWindowSettings, Settings,
};
use windows_capture::window::Window;

pub type OnFrame = Box<dyn FnMut(Frame) + Send>;
/// Gets None for a picture that isn't 16:9. False = stop watching.
type OnPicture = Box<dyn FnMut(Option<Frame>) -> bool + Send>;

struct Handler {
    every: Duration,
    last: Option<Instant>,
    on_picture: OnPicture,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = (Duration, OnPicture);
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(context: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let (every, on_picture) = context.flags;
        Ok(Self { every, last: None, on_picture })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut windows_capture::frame::Frame,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        // Windows only promises "about" the interval asked for. Copying the picture is what costs.
        if self.last.is_some_and(|t| t.elapsed() < self.every.mul_f32(0.8)) {
            return Ok(());
        }
        self.last = Some(Instant::now());
        let (width, height) = (frame.width() as usize, frame.height() as usize);
        let mut buffer = frame.buffer()?;
        let pitch = buffer.row_pitch() as usize;
        if !(self.on_picture)(game_picture(width, height, pitch, buffer.as_raw_buffer())) {
            control.stop();
        }
        Ok(())
    }
}

/// The 16:9 picture at the bottom of a window's RGBA pixels: a title bar, if any, is above it. None
/// when the window isn't at least that tall (another aspect ratio, minimised).
pub fn game_picture(width: usize, height: usize, pitch: usize, rgba: &[u8]) -> Option<Frame> {
    let tall = width * 9 / 16;
    if width < 640 || height < tall {
        return None;
    }
    let mut rgb = Vec::with_capacity(width * tall * 3);
    for row in rgba.chunks(pitch).skip(height - tall).take(tall) {
        rgb.extend(row[..width * 4].as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]));
    }
    Some(Frame::new(width, tall, rgb))
}

/// Hands over a picture of the window with exactly this title about every `every`, until it closes.
/// Err when there's no such window.
pub fn watch(title: &str, every: Duration, mut on_frame: OnFrame) -> Result<(), String> {
    watch_while(title, every, move |picture| {
        if let Some(frame) = picture {
            on_frame(frame);
        }
        true
    })
}

/// The same until `on_picture` says false. It gets None for a picture that isn't 16:9.
pub fn watch_while(
    title: &str,
    every: Duration,
    on_picture: impl FnMut(Option<Frame>) -> bool + Send + 'static,
) -> Result<(), String> {
    let window = Window::from_name(title).map_err(|e| e.to_string())?;
    // Older Windows refuses what it doesn't know. There the game has a yellow border while it's read,
    // and pictures come faster than asked for: `on_frame_arrived` skips those.
    let cursor = GraphicsCaptureApi::is_cursor_settings_supported().unwrap_or(false);
    let border = GraphicsCaptureApi::is_border_settings_supported().unwrap_or(false);
    let interval = GraphicsCaptureApi::is_minimum_update_interval_supported().unwrap_or(false);
    let settings = Settings::new(
        window,
        if cursor { CursorCaptureSettings::WithoutCursor } else { CursorCaptureSettings::Default },
        if border { DrawBorderSettings::WithoutBorder } else { DrawBorderSettings::Default },
        SecondaryWindowSettings::Default,
        if interval { MinimumUpdateIntervalSettings::Custom(every) } else { MinimumUpdateIntervalSettings::Default },
        DirtyRegionSettings::Default,
        ColorFormat::Rgba8,
        (every, Box::new(on_picture) as OnPicture),
    );
    Handler::start(settings).map_err(|e| e.to_string())
}

/// What `follow` reports, with the overlay's state if it changed.
pub enum Seen<'a> {
    Picture(&'a Frame, Option<State>),
    /// No window with that title (why), or it closed. Asked again every 2 seconds.
    NoWindow(&'a str, Option<State>),
}

/// Reads the window with this title once a second for as long as the program runs, also when the
/// window opens later or again.
pub fn follow(detector: Detector, title: &str, report: impl FnMut(Seen) + Send + 'static) -> ! {
    let shared = Arc::new(Mutex::new((detector, Tracker::default(), report)));
    loop {
        let inside = shared.clone();
        let watched = watch(
            title,
            Duration::from_secs(1),
            Box::new(move |frame| {
                let (detector, tracker, report) = &mut *inside.lock().unwrap_or_else(PoisonError::into_inner);
                let state = tracker.update(detector.read(&frame).as_ref());
                report(Seen::Picture(&frame, state));
            }),
        );
        {
            let (_, tracker, report) = &mut *shared.lock().unwrap_or_else(PoisonError::into_inner);
            let why = watched.err().unwrap_or_else(|| "it closed".into());
            report(Seen::NoWindow(&why, tracker.update(None)));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}
